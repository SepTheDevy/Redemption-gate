//! Hardware ray tracing (engine extension, `raytracing`; built only with the cargo feature
//! `raytracing`). One vendor-neutral path: Vulkan with `VK_KHR_acceleration_structure` and `VK_KHR_ray_query` through
//! wgpu's ray queries (`Features::EXPERIMENTAL_RAY_QUERY`), inline ray queries in compute shaders only (rules V1–V7 of
//! §3). NVIDIA (RTX 20 and later) and AMD (RDNA 2 and later) run the same code.
//!
//! The raster pass stays the renderer. While a step is in force, the world view's fast draws also write a G-buffer
//! (`fast.rs` `RtWrite`, `shaders/fast.wgsl`), the device gathers the frame's opaque things' triangles, and at the end
//! of the world view [`RtGpu::encode`] builds the scene for rays (the level's bottom-level structure once per location,
//! one per distinct rigid mesh or pose, the top level per frame), traces (`shaders/rt_trace.wgsl`), denoises
//! (`shaders/rt_denoise.wgsl`) and composites over the scene colour (`shaders/rt_composite.wgsl`). With the step Off the
//! device holds none of it.
//!
//! All `unsafe` of the feature is [`experimental_token`].

mod acceleration;
mod composite;
mod denoise;
mod hits;
mod pipelines;
mod scene;
pub mod selftest;
mod targets;

use crate::gputime::RtMark;
use acceleration::{MeshCache, WorldAs};
pub use targets::GBuffer;
use targets::{Targets, Tv};

use std::collections::HashMap;

use crate::device::{RayTracing, RtDebug, RtLight, RtShadow, TextureId};
use crate::fast::{RT_ALBEDO_FORMAT, RT_DEPTH_FORMAT, RT_ID_FORMAT, RT_NORMAL_FORMAT};

const TRACE: &str = include_str!("../shaders/rt_trace.wgsl");
const DENOISE: &str = include_str!("../shaders/rt_denoise.wgsl");
const COMPOSITE: &str = include_str!("../shaders/rt_composite.wgsl");

/// The device features ray tracing asks for.
pub const FEATURES: wgpu::Features = wgpu::Features::EXPERIMENTAL_RAY_QUERY;

/// At most this many shadows and lights are traced in a frame (§8.4, §8.5: the nearest to the camera first; the
/// scene pass orders them).
pub const MAX_SHADOWS: usize = 64;
pub const MAX_LIGHTS: usize = 64;
/// The occlusion ray's length and the occlusion's strength.
pub const AO_LENGTH: f32 = 48.0;
pub const AO_STRENGTH: f32 = 0.6;
/// The shadow rays' cone half angle, radians.
pub const SHADOW_CONE: f32 = 0.03;
/// How much of a reflective group's pixel the reflection takes.
pub const MIRROR_STRENGTH: f64 = 0.6;
/// Instance masks.
pub const MASK_WORLD: u8 = 0x01;
pub const MASK_THINGS: u8 = 0x02;
/// Keep the player visible to every ray except their own travelling fill light.
const MASK_CARRIER: u8 = 0x04;

fn light_mask(light: &RtLight, carrier: Option<u32>) -> u32 {
    let mut mask = MASK_WORLD | MASK_THINGS;
    if carrier.is_none() || light.carrier != carrier {
        mask |= MASK_CARRIER;
    }
    mask.into()
}

/// The traced terms' format.
const TERM_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The bytes of `RtParams` (`shaders/rt_trace.wgsl`): three matrices, six vectors and the noise ranks.
const PARAM_BYTES: u64 = size_of::<scene::Params>() as u64;
const FACTOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// The denoiser's guide: depth, then normal and G-buffer word.
const GUIDE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Uint;

/// Why an adapter cannot ray trace, `Ok` when it can: the Vulkan backend, the ray-query feature and colour
/// attachment limits that hold the scene pass with the G-buffer ([`attachments_fit`]).
pub fn adapter_supports(adapter: &wgpu::Adapter) -> Result<(), String> {
    let info = adapter.get_info();
    if info.backend != wgpu::Backend::Vulkan {
        return Err(format!(
            "the adapter runs on {:?}, not Vulkan",
            info.backend
        ));
    }
    if !adapter.features().contains(FEATURES) {
        return Err(
            "the driver has no ray queries (VK_KHR_acceleration_structure, VK_KHR_ray_query)"
                .into(),
        );
    }
    attachments_fit(&adapter.limits())
}

/// The colour targets of the scene pass that holds the most of them while ray tracing is on (§8.2, rev 3 §15 item
/// 12), in pass order: the scene colour, DLSS's motion vector and depth copy, the four G-buffer targets. A pass with
/// the device's own motion target omits the DLSS depth copy.
pub fn scene_pass_formats() -> Vec<wgpu::TextureFormat> {
    let mut formats = vec![
        crate::wgpu_device::TARGET_FORMAT,
        crate::wgpu_device::MOTION_FORMAT,
        crate::wgpu_device::ZCOPY_FORMAT,
    ];
    formats.extend(crate::fast::RT_GBUFFER_FORMATS);
    formats
}

/// The bytes per sample of colour targets of `formats` (in pass order) as wgpu counts them against
/// `Limits::max_color_attachment_bytes_per_sample`: each target starts at the next multiple of its format's component
/// alignment and adds its render-target byte cost.
pub fn color_bytes_per_sample(formats: &[wgpu::TextureFormat]) -> u32 {
    formats.iter().fold(0, |total, f| {
        total.next_multiple_of(f.target_component_alignment().unwrap_or(1))
            + f.target_pixel_byte_cost().unwrap_or(0)
    })
}

/// The device limits ray tracing asks for (V3: the adapter's own values, never constants): `base` with the adapter's
/// acceleration-structure limits, colour-attachment count and colour-attachment bytes per sample (wgpu's default of
/// 32 bytes does not hold [`scene_pass_formats`]). Only for an adapter [`adapter_supports`] accepts.
pub fn device_limits(base: wgpu::Limits, adapter: &wgpu::Limits) -> wgpu::Limits {
    let mut limits = base.using_acceleration_structure_values(adapter.clone());
    limits.max_color_attachments = adapter.max_color_attachments;
    limits.max_color_attachment_bytes_per_sample = adapter.max_color_attachment_bytes_per_sample;
    limits
}

/// Why an adapter with `limits` cannot hold the scene pass's colour targets while ray tracing is on
/// ([`scene_pass_formats`]), `Ok` when it can.
pub fn attachments_fit(limits: &wgpu::Limits) -> Result<(), String> {
    let formats = scene_pass_formats();
    let count = formats.len() as u32;
    let bytes = color_bytes_per_sample(&formats);
    if limits.max_color_attachments < count {
        return Err(format!(
            "the adapter allows {} colour attachments; the scene pass with the G-buffer needs {count}",
            limits.max_color_attachments
        ));
    }
    if limits.max_color_attachment_bytes_per_sample < bytes {
        return Err(format!(
            "the adapter allows {} colour attachment bytes per sample; the scene pass with the G-buffer needs {bytes}",
            limits.max_color_attachment_bytes_per_sample
        ));
    }
    Ok(())
}

/// The token that lets the device be opened with `EXPERIMENTAL_RAY_QUERY` (the one `unsafe` of ray tracing).
pub fn experimental_token() -> wgpu::ExperimentalFeatures {
    // SAFETY: wgpu asks the caller to accept that its experimental features may have bugs; the engine uses only
    // `EXPERIMENTAL_RAY_QUERY` through wgpu's safe API (no hal, no unchecked builds), never on the exact path, and turns
    // ray tracing off when the start-up self-test (`rt::selftest`) does not give the CPU's answers.
    unsafe { wgpu::ExperimentalFeatures::enabled() }
}

/// The opaque triangles of one thing in this frame: positions relative to the eye and indices into them.
#[derive(Default)]
pub struct ThingGeom {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    hit_triangles: Vec<hits::Triangle>,
}

/// What the world view of the current frame gave ray tracing (`RenderDevice::rt_world_begin`) and what its fast draws
/// added (the things' triangles).
#[derive(Default)]
pub struct FrameCpu {
    pub eye: [f64; 3],
    pub transform: [[f64; 4]; 4],
    pub shadows: Vec<RtShadow>,
    pub lights: Vec<RtLight>,
    pub splat: Option<TextureId>,
    pub fog: [f32; 3],
    pub defer_occlusion: bool,
    pub reset: bool,
    /// The things' triangles by thing id, in the order of their first draw.
    pub things: Vec<(u32, ThingGeom)>,
    pub thing_at: HashMap<u32, usize>,
    spare: Vec<ThingGeom>,
}

impl FrameCpu {
    /// A single player can carry a fill light. Other lights use normal occlusion.
    fn light_carrier(&self) -> Option<u32> {
        self.lights.iter().take(MAX_LIGHTS).find_map(|l| l.carrier)
    }

    /// Adds a fast draw's triangles (`vertices` relative to the eye, `indices` into them) to thing `id`.
    pub fn add_thing(&mut self, id: u32, vertices: &[[f32; 3]], indices: &[u32]) {
        let k = *self.thing_at.entry(id).or_insert_with(|| {
            self.things.push((id, self.spare.pop().unwrap_or_default()));
            self.things.len() - 1
        });
        let g = &mut self.things[k].1;
        let base = g.positions.len() as u32;
        g.positions.extend_from_slice(vertices);
        g.indices.extend(indices.iter().map(|&i| i + base));
    }

    /// [`FrameCpu::add_thing`] with a fast draw's vertices.
    pub fn add_thing_vertices(
        &mut self,
        id: u32,
        vertices: &[crate::device::FastVertex],
        indices: &[u32],
    ) {
        let k = *self.thing_at.entry(id).or_insert_with(|| {
            self.things.push((id, self.spare.pop().unwrap_or_default()));
            self.things.len() - 1
        });
        let g = &mut self.things[k].1;
        let base = g.positions.len() as u32;
        g.positions.extend(vertices.iter().map(|v| v.pos));
        g.indices.extend(indices.iter().map(|&i| i + base));
    }

    /// Empties the frame's lists (kept for the next frame).
    pub fn clear(&mut self) {
        self.shadows.clear();
        self.lights.clear();
        for (_, mut g) in self.things.drain(..).rev() {
            g.positions.clear();
            g.indices.clear();
            g.hit_triangles.clear();
            self.spare.push(g);
        }
        self.thing_at.clear();
        self.reset = false;
    }
}

/// The level geometry the fast path holds, as ray tracing reads it (`fast.rs` `FastWorld`): its id, origin, positions
/// (`f32` × 3, made with `BLAS_INPUT`), vertex count and each polygon's index range.
pub struct WorldSource<'a> {
    pub id: u64,
    pub origin: [f64; 3],
    pub positions: &'a wgpu::Buffer,
    pub vertex_count: u32,
    pub first: &'a [u32],
    pub indices: &'a [u32],
}

/// The scene colour the composite draws over and its size.
pub struct SceneTarget<'a> {
    pub timing: crate::gputime::RtTimer<'a>,
    pub jitter: [f32; 2],
    pub motion: &'a wgpu::TextureView,
    pub(crate) textures: &'a HashMap<TextureId, crate::wgpu_device::Tex>,
    pub view: &'a wgpu::TextureView,
    pub size: (u32, u32),
}

type PreviousView = ([[f64; 4]; 4], [f64; 3], [f32; 2]);

/// Ray tracing's GPU objects while a step is in force.
pub struct RtGpu {
    trace_bgl: wgpu::BindGroupLayout,
    trace: wgpu::ComputePipeline,
    denoiser: denoise::Denoiser,
    comp_bgl: wgpu::BindGroupLayout,
    /// The composite's pipelines by mode (add light, multiply, mirror, debug).
    composite: [wgpu::RenderPipeline; 4],
    samp: wgpu::Sampler,
    hits: hits::HitData,
    ranks: [[u32; 4]; 16],
    params: wgpu::Buffer,
    shadows: wgpu::Buffer,
    lights: wgpu::Buffer,
    targets: Option<Targets>,
    /// The G-buffer set the current frame writes (the other is the previous frame's).
    cur: usize,
    world: Option<WorldAs>,
    /// The kinds of the level geometry's polygons, by geometry id.
    kinds: Option<(u64, Vec<u8>)>,
    things: MeshCache,
    thing_pos: Option<(wgpu::Buffer, u64)>,
    thing_idx: Option<(wgpu::Buffer, u64)>,
    tlas: Option<(wgpu::Tlas, u32)>,
    /// The previous frame's transform and eye (the denoiser's reprojection); `None`: no history.
    prev: Option<PreviousView>,
    frame_no: u32,
}

use pipelines::{res, tv};

/// A row-major 4 × 4 product.
pub fn mat_mul(a: &[[f64; 4]; 4], b: &[[f64; 4]; 4]) -> [[f64; 4]; 4] {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
}

/// The inverse of a row-major 4 × 4 matrix (Gauss–Jordan with partial pivoting); `None` when it is singular.
pub fn mat_inverse(m: &[[f64; 4]; 4]) -> Option<[[f64; 4]; 4]> {
    let mut a = *m;
    let mut inv: [[f64; 4]; 4] =
        std::array::from_fn(|r| std::array::from_fn(|c| f64::from(u8::from(r == c))));
    for col in 0..4 {
        let pivot = (col..4).max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs()))?;
        if a[pivot][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, pivot);
        inv.swap(col, pivot);
        let d = a[col][col];
        for k in 0..4 {
            a[col][k] /= d;
            inv[col][k] /= d;
        }
        for r in 0..4 {
            if r != col {
                let f = a[r][col];
                for k in 0..4 {
                    a[r][k] -= f * a[col][k];
                    inv[r][k] -= f * inv[col][k];
                }
            }
        }
    }
    Some(inv)
}

/// The matrix of a translation by `t`.
pub fn translation(t: [f64; 3]) -> [[f64; 4]; 4] {
    [
        [1.0, 0.0, 0.0, t[0]],
        [0.0, 1.0, 0.0, t[1]],
        [0.0, 0.0, 1.0, t[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// The lens's map from clip w to clip z of a view transform whose eye is its origin: `z = q·w + b`, from the
/// matrix's third and fourth rows (the third row is q times the fourth plus a constant, `fast path` §3).
pub fn zmap(m: &[[f64; 4]; 4]) -> [f64; 2] {
    let r3 = &m[3];
    let ww: f64 = r3[..3].iter().map(|x| x * x).sum();
    if ww <= 0.0 {
        return [0.0, 0.0];
    }
    let q: f64 = (0..3).map(|k| m[2][k] * r3[k]).sum::<f64>() / ww;
    [q, m[2][3] - q * r3[3]]
}

/// The world-geometry index list of the polygons whose kind is opaque (1); every polygon when `kinds` does not fit
/// the geometry.
pub fn world_indices(first: &[u32], indices: &[u32], kinds: Option<&[u8]>) -> Vec<u32> {
    let polys = first.len().saturating_sub(1);
    let kinds = kinds.filter(|k| k.len() == polys);
    let mut out = Vec::new();
    for p in 0..polys {
        if kinds.is_some_and(|k| k[p] != 1) {
            continue;
        }
        let (a, b) = (first[p] as usize, first[p + 1] as usize);
        if a <= b && b <= indices.len() {
            out.extend_from_slice(&indices[a..b]);
        }
    }
    out
}

impl RtGpu {
    /// The polygon kinds of level geometry `id`; the level's structure is built anew with them.
    pub fn set_kinds(&mut self, id: u64, kinds: &[u8]) {
        if self
            .kinds
            .as_ref()
            .is_some_and(|(k, v)| *k == id && v == kinds)
        {
            return;
        }
        self.hits.invalidate_geometry();
        self.prev = None;
        self.kinds = Some((id, kinds.to_vec()));
        if self.world.as_ref().is_some_and(|w| w.id == id) {
            self.world = None;
        }
    }

    /// Forgets the scene for rays and the history.
    pub fn reset(&mut self) {
        self.world = None;
        self.kinds = None;
        self.hits = Default::default();
        self.things.clear();
        self.tlas = None;
        self.prev = None;
    }

    /// Encodes the frame's ray tracing into `enc`: the structures, the trace, the denoiser and the
    /// composite over `scene`. `world` is the fast path's level geometry, `splat` the view of the splat texture (the
    /// device's dummy when the frame names none).
    #[allow(clippy::too_many_arguments)]
    pub fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        frame: &FrameCpu,
        step: RayTracing,
        debug: Option<RtDebug>,
        world: Option<WorldSource<'_>>,
        splat: &wgpu::TextureView,
        scene: SceneTarget<'_>,
    ) {
        self.ensure_targets(device, scene.size, step);
        scene.timing.stamp(enc, RtMark::Start);
        self.build_scene(device, queue, enc, frame, world);
        self.hits.prepare(
            device,
            queue,
            enc,
            frame,
            &scene,
            step,
            self.world.as_ref().is_some_and(|w| w.any),
        );
        self.upload(queue, frame, &scene, step, debug);
        let (Some((tlas, _)), Some(t)) = (&self.tlas, &self.targets) else {
            return;
        };
        let (w, h) = t.size;
        let cur = self.cur;
        let gb = &t.gb[cur];

        let groups = (w.div_ceil(8), h.div_ceil(8));
        scene.timing.stamp(enc, RtMark::Trace);
        let trace_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rt trace"),
            layout: &self.trace_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: tlas.as_binding(),
                },
                tv(1, &gb.normal.v),
                tv(2, &gb.depth.v),
                tv(3, &gb.id.v),
                tv(4, &t.tmp[1][0].v),
                tv(5, &t.tmp[1][1].v),
                tv(6, &t.raw_r.v),
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: res(&self.params),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: res(&self.shadows),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: res(&self.lights),
                },
                tv(10, splat),
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: wgpu::BindingResource::Sampler(&self.samp),
                },
                tv(12, scene.view),
                tv(13, self.hits.view()),
                wgpu::BindGroupEntry {
                    binding: 14,
                    resource: res(self.hits.records()),
                },
                wgpu::BindGroupEntry {
                    binding: 15,
                    resource: res(self.hits.offsets()),
                },
            ],
        });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("rt trace"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.trace);
            pass.set_bind_group(0, &trace_bg, &[]);
            pass.dispatch_workgroups(groups.0, groups.1, 1);
        }
        self.denoiser
            .encode(device, enc, &self.params, &scene, t, cur);
        self.composite_pass(device, enc, &scene, t, step, debug);
        scene.timing.stamp(enc, RtMark::End);
        self.cur = 1 - cur;
        self.frame_no = self.frame_no.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_carriers_own_light_ignores_the_carrier() {
        let ordinary = RtLight {
            pos: [0.; 3],
            intensity: 1.,
            colour: [1.; 3],
            carrier: None,
        };
        let personal = RtLight {
            carrier: Some(0),
            ..ordinary
        };
        let mut frame = FrameCpu::default();
        frame.lights.push(ordinary);
        assert_eq!(frame.light_carrier(), None);
        assert_eq!(light_mask(&ordinary, None), 0x07);
        frame.lights.push(personal);
        let carrier = frame.light_carrier();
        assert_eq!(carrier, Some(0));
        assert_eq!(light_mask(&ordinary, carrier), 0x07);
        assert_eq!(light_mask(&personal, carrier), 0x03);
        assert_eq!(light_mask(&personal, Some(1)), 0x07);
        frame.clear();
        assert_eq!(frame.light_carrier(), None);
    }
}
