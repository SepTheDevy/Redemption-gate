//! `RenderDevice` implementation on top of wgpu (Vulkan on Linux, D3D12 / Vulkan on Windows, Metal on macOS).
//!
//! Design: the CPU does primitive assembly, the 1/256 snap, culling and the attribute planes (`raster.rs`); the GPU
//! rasterises each snapped triangle (pixel centres shifted by +0.5, the rasteriser's top-left rule on the 1/256
//! grid) and a single fragment shader evaluates every per-pixel rule of ffp from the triangle's planes and the
//! draw's parameters. Depth (16-bit, compare, write) and blending use the fixed-function hardware with the
//! fragment's quantised depth. Requests are recorded into a segment and executed in order when a read-back, an
//! upload into a texture the segment uses, a present, or the segment size requires it.
//!
//! Anti-aliasing (engine addition, [`AntiAlias`]; off by default): with a step other than Off the requests of the
//! scene layer ([`Layer::Scene`]) are drawn into a multisampled colour and depth target that is resolved into the back
//! buffer at the end of each scene pass; before a scene pass that follows a change of the back buffer (a UI pass, a
//! back-buffer write, a new size) the back buffer is copied into every sample, so that what the scene does not cover
//! keeps its pixels. The UI layer draws into the single-sampled back buffer as without it. Off draws exactly as
//! before: no multisampled target, no extra pass.
//!
//! DLSS (engine extension, [`Dlss`], `dlss`; off by default and never available without the DLSS SDK at
//! build time): with a mode chosen the requests of the scene layer are drawn into a render-size colour, depth, depth
//! copy and motion-vector target by a variant of the draw shader (positions scaled and jittered, motion records of
//! the draws' previous positions, [`crate::raster::setup_draw_motion`]); when the scene layer ends, NGX evaluates
//! colour, depth, motion and jitter into an output-size image whose part under the scene's viewport is copied into the
//! back buffer before the UI layer draws. A frame that announces the added lights ([`RenderDevice::expect_atmosphere`])
//! gets them at the render size, before the evaluation. Off never makes any of it: no target, no pipeline, no pass, no
//! NGX call.

mod air;
#[cfg(test)]
mod ask;
mod atmosphere;
mod bounce;
mod glow;
mod lamps;
mod later;
mod outline;
mod picture;
mod quality;
mod relight;
mod shadows;
mod surfaces;
mod ui2d;
mod weather;
mod windows;

pub use surfaces::SurfaceViews;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::future::Future;

use std::pin::pin;
use std::sync::mpsc;
use std::task::{Context, Poll, Waker};

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use crate::device::GpuTimes;
use crate::device::{
    Address, AntiAlias, Argb, Blend, ClearFlags, ClearRect, CmpFunc, DeviceError, DeviceOptions,
    Dlss, DrawCall, FastDraw, FastPolys, FastVertex, Filter, FogMode, GammaRamp, Layer,
    MAX_ACTIVE_STAGES, MAX_STAGE_STATES, MipFilter, OutputOverlay, Primitive, RayTracing, Rect,
    RenderDevice, RenderState, RgbImage, RtFrame, RtSurface, StageState, TextureDesc, TextureId,
    VSync, Viewport, ZEnable, dlss_jitter, dlss_mip_bias, dlss_phase_count,
};
use crate::fast::{
    DlssRec, FastGpu, FastKey, FastSizes, FastSrc, FastTexKey, FastWorld, GBuffer, REC_WORDS,
    RtWrite, SIL_COLUMNS, SamplerKey, Shown, SilGpu, SilJob, TargetFormats, fan_indices,
    push_record, push_silhouette, push_vertex_words, vertex_words,
};
use crate::fixed_function::{FfState, depth16, expand_texels_into};
use crate::gputime::GpuTimer;
use crate::perf;
use crate::raster::{MOTION_WORDS, SetupScratch, TRI_WORDS, setup_draw, setup_draw_motion};
use crate::shaders::{
    PARAM_WORDS, draw_source, draw_source_anisotropic, draw_source_dlss, overlay_source,
    post_source, seed_source,
};

pub(crate) const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth16Unorm;
/// The texture addressing modes a hardware sampler can take, in the order of the sampler table (index u × 3 + v).
const SAMPLER_MODES: [Address; 3] = [Address::Wrap, Address::Mirror, Address::Clamp];
/// The sample counts anti-aliasing can use above 1.
const AA_COUNTS: [u32; 3] = [2, 4, 8];
/// Triangles recorded before a segment is executed.
const SEGMENT_TRIS: usize = 200_000;

/// The present mode of a window's surface: without waiting for the vertical blank (`AutoNoVsync`) when the options
/// ask for no vsync (`vtm play` with `optionFlags` value 8, `perf hud` rev 4 §6; test-mode runs), else
/// with vsync (`Fifo`).
pub fn present_mode(options: &DeviceOptions) -> wgpu::PresentMode {
    vsync_present_mode(!options.no_vsync)
}

/// The present mode of `vsync`: `Fifo` on, `AutoNoVsync` off.
pub fn vsync_present_mode(vsync: bool) -> wgpu::PresentMode {
    if vsync {
        wgpu::PresentMode::Fifo
    } else {
        wgpu::PresentMode::AutoNoVsync
    }
}

/// The present mode of a choice, with what the display offers (`modes`).
fn sync_present_mode(sync: VSync, modes: &[wgpu::PresentMode]) -> wgpu::PresentMode {
    let wanted = match sync {
        VSync::On | VSync::Off => return vsync_present_mode(sync == VSync::On),
        VSync::Adaptive => wgpu::PresentMode::FifoRelaxed,
        VSync::Newest => wgpu::PresentMode::Mailbox,
    };
    if modes.contains(&wanted) {
        wanted
    } else {
        wgpu::PresentMode::Fifo
    }
}

/// Runs a future that wgpu resolves without an event loop (native backends).
pub(crate) fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::yield_now();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    Draw,
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PipeKey {
    kind: Kind,
    blend: Option<(Blend, Blend)>,
    depth_cmp: CmpFunc,
    depth_write: bool,
    color_write: bool,
    /// The draw shader with the anisotropic samplers (anti-aliasing on, scene layer); Off never uses it.
    anisotropic: bool,
    /// The DLSS variant drawing into the render-size scene target (DLSS on, scene layer); Off never uses it.
    dlss: bool,
    /// The G-buffer the pass holds: the draw has its targets, masked.
    gbuffer: GBuffer,
}

#[derive(Clone, Copy, Debug)]
enum Cmd {
    Draw {
        key: PipeKey,
        tex: TexKey,
        scissor: [u32; 4],
        first: u32,
        count: u32,
    },
    Clear {
        key: PipeKey,
        scissor: [u32; 4],
        slot: u32,
    },
    /// End the render pass and start a new one for the following requests of this layer (layer change, ffp §17).
    Break(Layer),
    /// DLSS: the scene layer's following requests draw within this back-buffer rectangle (`[x, y, w, h]`), part of the
    /// image DLSS makes that is copied into the back buffer at the end of the scene layer.
    SceneRect([u32; 4]),
    /// Ray tracing: the world view starts; the following passes of the scene layer
    /// hold the G-buffer until [`Cmd::RtEnd`].
    #[cfg_attr(not(feature = "raytracing"), allow(dead_code))]
    RtBegin,
    /// The world view ends: the frame is traced, denoised and composited into the scene colour before what follows.
    RtEnd,
    /// A fast draw: indices `first .. first + count` of the index list of `src` with
    /// record `rec`.
    Fast {
        key: FastKey,
        tex: FastTexKey,
        scissor: [u32; 4],
        first: u32,
        count: u32,
        src: FastSrc,
        rec: u32,
    },
}

/// Performance phase 5f: whether a render pass whose requests are `cmds` (up to the next layer break) overwrites the
/// whole of its attachment of size `size` before anything reads it — the depth (`depth`) or the main colour — so
/// that the pass need not load it: the first request that touches it is a clear of the whole attachment (every
/// sample written; the clear is still drawn, so the result is the same as after a load).
fn pass_clears_first(cmds: &[Cmd], size: (u32, u32), depth: bool) -> bool {
    for c in cmds {
        match *c {
            Cmd::Break(_) | Cmd::RtBegin | Cmd::RtEnd => return false,
            Cmd::SceneRect(_) => {}
            Cmd::Clear { key, scissor, .. } => {
                let writes = if depth {
                    key.depth_write
                } else {
                    key.color_write
                };
                if writes {
                    return scissor == [0, 0, size.0, size.1];
                }
            }
            Cmd::Draw { key, .. } => {
                let touches = if depth {
                    key.depth_write || key.depth_cmp != CmpFunc::Always
                } else {
                    key.color_write
                };
                if touches {
                    return false;
                }
            }
            Cmd::Fast { key, .. } => {
                if !depth || key.depth_write || key.depth_cmp != CmpFunc::Always {
                    return false;
                }
            }
        }
    }
    false
}

/// The layer's number in the stream checksum of the bench (`perf`): 0 scene, 1 UI.
fn layer_code(layer: Layer) -> u8 {
    match layer {
        Layer::Scene => 0,
        Layer::Ui => 1,
    }
}

/// The stream checksum's encoding of a pipeline key: kind, blend (0, or 1 and both factors), depth compare, depth
/// write, colour write, anisotropic, DLSS (one little-endian `u32` each).
fn encode_key(out: &mut Vec<u8>, k: &PipeKey) {
    // The G-buffer only when there is one: the stream of a frame without it is as before.
    match k.gbuffer {
        GBuffer::None => {}
        GBuffer::Traced => out.push(b'g'),
        GBuffer::Surfaces => out.push(b's'),
    }
    let (has_blend, src, dst) = match k.blend {
        Some((s, d)) => (1, s as u32, d as u32),
        None => (0, 0, 0),
    };
    for w in [
        match k.kind {
            Kind::Draw => 0,
            Kind::Clear => 1,
        },
        has_blend,
        src,
        dst,
        k.depth_cmp.code(),
        u32::from(k.depth_write),
        u32::from(k.color_write),
        u32::from(k.anisotropic),
        u32::from(k.dlss),
    ] {
        out.extend_from_slice(&w.to_le_bytes());
    }
}

/// The stream checksum's encoding of a flush's commands (`perf`, `bench`): per command a tag byte (`D`
/// draw, `X` clear, `B` layer break, `R` scene rectangle), then its fields as little-endian `u32`s in declaration
/// order (a draw: key, the stages' textures, the stages' samplers, scissor, first triangle, count; a clear: key,
/// scissor, slot; a break: the layer; a rectangle: its four values).
fn encode_cmds(cmds: &[Cmd], out: &mut Vec<u8>) {
    let words = |out: &mut Vec<u8>, ws: &[u32]| {
        for w in ws {
            out.extend_from_slice(&w.to_le_bytes());
        }
    };
    for c in cmds {
        match *c {
            Cmd::Draw {
                key,
                tex,
                scissor,
                first,
                count,
            } => {
                out.push(b'D');
                encode_key(out, &key);
                words(out, &tex.0);
                words(out, &tex.1.map(u32::from));
                words(out, &scissor);
                words(out, &[first, count]);
            }
            Cmd::Clear { key, scissor, slot } => {
                out.push(b'X');
                encode_key(out, &key);
                words(out, &scissor);
                words(out, &[slot]);
            }
            Cmd::Break(layer) => {
                out.push(b'B');
                words(out, &[u32::from(layer_code(layer))]);
            }
            Cmd::SceneRect(r) => {
                out.push(b'R');
                words(out, &r);
            }
            // Ray tracing's markers (never in a stream without it).
            Cmd::RtBegin => out.push(b'['),
            Cmd::RtEnd => out.push(b']'),
            // The fast path (never in the exact path's stream): its state, textures, samplers, scissor and range.
            Cmd::Fast {
                key,
                tex,
                scissor,
                first,
                count,
                src: geometry,
                rec,
            } => {
                out.push(b'G');
                let (has_blend, src, dst) = match key.blend {
                    Some((s, d)) => (1, s as u32, d as u32),
                    None => (0, 0, 0),
                };
                words(
                    out,
                    &[
                        has_blend,
                        src,
                        dst,
                        key.depth_cmp.code(),
                        u32::from(key.depth_write),
                        key.cull as u32,
                        key.zbias,
                        u32::from(key.nstages),
                    ],
                );
                for st in key.stages {
                    out.extend_from_slice(&[
                        st.cop,
                        st.c1,
                        st.c2,
                        st.aop,
                        st.a1,
                        st.a2,
                        st.tci,
                        u8::from(st.tex),
                    ]);
                }
                let (alpha, alpha_func, alpha_ref) = match key.alpha {
                    Some((f, r)) => (1, f.code(), r),
                    None => (0, 0, 0),
                };
                words(
                    out,
                    &[
                        u32::from(key.specular),
                        key.fog.map_or(u32::MAX, u32::from),
                        alpha,
                        alpha_func,
                        alpha_ref,
                        u32::from(key.dlss),
                    ],
                );
                if key.gbuffer == GBuffer::Surfaces {
                    out.push(b's');
                }
                if key.rt != RtWrite::None {
                    words(out, &[key.rt as u32 + 1]);
                }
                words(out, &tex.0);
                words(out, &tex.1.map(u32::from));
                words(out, &scissor);
                words(out, &[first, count, geometry as u32, rec]);
            }
        }
    }
}

/// The textures of a draw's stages and the anisotropic sampler of each (an index of the sampler table; 0 when the
/// stage does not use one).
type TexKey = ([TextureId; MAX_ACTIVE_STAGES], [u8; MAX_ACTIVE_STAGES]);

#[derive(Default)]
struct Segment {
    tris: Vec<u32>,
    /// The motion records of the triangles (`MOTION_WORDS` each, one per triangle), only while DLSS is on.
    motion: Vec<u32>,
    params: Vec<u32>,
    cmds: Vec<Cmd>,
    used: HashSet<TextureId>,
    /// The layer of the first requests (until the first [`Cmd::Break`]).
    start_layer: Layer,
    /// The fast draws' records ([`REC_WORDS`] each) and the index lists of those whose polygons are not one range.
    fast_recs: Vec<u32>,
    fast_idx: Vec<u32>,
    /// The fast draws' triangles (the segment's size, with the exact path's).
    fast_tris: usize,
    /// The fast draws' frame geometry (phase G2): vertices (8 words each), their previous positions (3 words each,
    /// only from the first DLSS draw on; zeros before it) and indices.
    fast_verts: Vec<u32>,
    fast_prev: Vec<u32>,
    fast_fidx: Vec<u32>,
    /// The silhouettes to draw before the segment's passes (phase G4) and their vertices (2 words each).
    sil_jobs: Vec<SilJob>,
    sil_verts: Vec<u32>,
}

impl Segment {
    fn is_empty(&self) -> bool {
        self.cmds.is_empty() && self.sil_jobs.is_empty()
    }

    /// The triangles recorded (both paths).
    fn triangles(&self) -> usize {
        self.tris.len() / TRI_WORDS + self.fast_tris
    }
}

pub(crate) struct Tex {
    desc: TextureDesc,
    pub(crate) texture: wgpu::Texture,
    view: wgpu::TextureView,
}

struct SurfaceState {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    /// The present modes the display offers.
    modes: Vec<wgpu::PresentMode>,
    /// The next picture, waited for at the start of the frame ([`RenderDevice::await_picture`]).
    held: Option<wgpu::SurfaceTexture>,
    /// That wait took this long; the present adds it to its own.
    waited: std::time::Duration,
}

impl SurfaceState {
    /// Applies the configuration. A picture taken from the old one cannot be shown any more.
    fn configure(&mut self, device: &wgpu::Device) {
        self.held = None;
        self.surface.configure(device, &self.config);
    }

    /// Waits for the next picture. `None`: this frame has none, and the surface is made anew for the next.
    fn acquire(&mut self, device: &wgpu::Device) -> Option<wgpu::SurfaceTexture> {
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => Some(f),
            other => {
                self.configure(device);
                log::debug!("vtm-render: frame skipped ({other:?})");
                None
            }
        }
    }
}

/// The usage of the back buffer (and of the spare one of anti-aliasing, [`Msaa`]).
const BACK_BUFFER_USAGE: wgpu::TextureUsages = wgpu::TextureUsages::RENDER_ATTACHMENT
    .union(wgpu::TextureUsages::COPY_SRC)
    .union(wgpu::TextureUsages::COPY_DST)
    .union(wgpu::TextureUsages::TEXTURE_BINDING);

/// The size-bound targets of a device: the back buffer, the depth buffer and the optional motion-vector target.
struct Targets {
    target: wgpu::Texture,
    target_view: wgpu::TextureView,
    depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
    motion: Option<(wgpu::Texture, wgpu::TextureView)>,
}

impl Targets {
    fn texture(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        label: &str,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    fn motion(device: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let t = Self::texture(
            device,
            w,
            h,
            "motion vectors",
            MOTION_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let v = t.create_view(&Default::default());
        (t, v)
    }

    fn new(device: &wgpu::Device, w: u32, h: u32, motion_vectors: bool) -> Targets {
        let mk_target = |label, format, usage| Self::texture(device, w, h, label, format, usage);
        let target = mk_target("back buffer", TARGET_FORMAT, BACK_BUFFER_USAGE);
        // Depth is kept sampleable (ffp §17 hook) with the 16-bit behaviour of §10.
        let depth = mk_target(
            "depth",
            DEPTH_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let motion = motion_vectors.then(|| Self::motion(device, w, h));
        let target_view = target.create_view(&Default::default());
        let depth_view = depth.create_view(&Default::default());
        Targets {
            target,
            target_view,
            depth,
            depth_view,
            motion,
        }
    }
}

/// The multisampled scene targets of anti-aliasing (colour, depth and, with motion vectors, the motion target), and
/// the spare back buffer (performance phase 5f): the first scene pass after a change of the back buffer draws the back
/// buffer into every sample of the colour as its first draw (the seed) and resolves into the spare, which then becomes
/// the back buffer (the two are swapped; a pass cannot sample the texture it resolves into, and this needs no copy).
struct Msaa {
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    motion: Option<wgpu::TextureView>,
    spare: wgpu::Texture,
    spare_view: wgpu::TextureView,
    /// The seed's bind groups: the back buffer's (`target`) and the spare's, swapped with the textures.
    seed_target: wgpu::BindGroup,
    seed_spare: wgpu::BindGroup,
}

impl Msaa {
    fn new(
        device: &wgpu::Device,
        (w, h): (u32, u32),
        samples: u32,
        motion: bool,
        bgl_seed: &wgpu::BindGroupLayout,
        target_view: &wgpu::TextureView,
    ) -> Msaa {
        let mk = |label, format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: if format == DEPTH_FORMAT {
                        wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING
                    } else {
                        wgpu::TextureUsages::RENDER_ATTACHMENT
                    },
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default())
        };
        let spare = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("back buffer (spare)"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: BACK_BUFFER_USAGE,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let spare_view = spare.create_view(&Default::default());
        let seed_bg = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("scene seed"),
                layout: bgl_seed,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                }],
            })
        };
        Msaa {
            color: mk("scene colour (multisampled)", TARGET_FORMAT),
            depth: mk("scene depth (multisampled)", DEPTH_FORMAT),
            motion: motion.then(|| {
                mk(
                    "motion vectors (multisampled)",
                    wgpu::TextureFormat::Rg16Float,
                )
            }),
            seed_target: seed_bg(target_view),
            seed_spare: seed_bg(&spare_view),
            spare,
            spare_view,
        }
    }
}

/// The depth copy of the DLSS scene target (a colour target the depth input of DLSS is read from).
pub(crate) const ZCOPY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;
/// The motion-vector format (DLSS guide §3.6.1).
pub(crate) const MOTION_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;

/// The targets of the DLSS scene: colour, depth, depth copy and motion vectors at the render
/// size, and the output-size image DLSS writes.
#[cfg_attr(not(vtm_dlss), allow(dead_code))]
pub(crate) struct DlssTargets {
    pub(crate) render: (u32, u32),
    pub(crate) output: (u32, u32),
    pub(crate) color: wgpu::Texture,
    pub(crate) color_view: wgpu::TextureView,
    pub(crate) depth_view: wgpu::TextureView,
    pub(crate) zcopy: wgpu::Texture,
    pub(crate) zcopy_view: wgpu::TextureView,
    pub(crate) motion: wgpu::Texture,
    pub(crate) motion_view: wgpu::TextureView,
    pub(crate) out: wgpu::Texture,
    pub(crate) out_view: wgpu::TextureView,
    /// The motion vectors as the scene drew them, while `motion` holds the completed ones of a lit frame.
    drawn: (wgpu::Texture, wgpu::TextureView),
    /// The depth copy of the frame before.
    before: (wgpu::Texture, wgpu::TextureView),
}

impl DlssTargets {
    fn new(device: &wgpu::Device, render: (u32, u32), output: (u32, u32)) -> DlssTargets {
        let mk = |label, (w, h): (u32, u32), format, usage| {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let v = t.create_view(&Default::default());
            (t, v)
        };
        let rt = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let (color, color_view) = mk(
            "dlss scene colour",
            render,
            TARGET_FORMAT,
            rt | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
        );
        let (_, depth_view) = mk("dlss scene depth", render, DEPTH_FORMAT, rt);
        let (zcopy, zcopy_view) = mk("dlss scene depth copy", render, ZCOPY_FORMAT, rt);
        let before = mk("dlss former depth", render, ZCOPY_FORMAT, rt);
        let [(motion, motion_view), drawn] = ["dlss motion vectors", "dlss drawn motion vectors"]
            .map(|label| {
                mk(
                    label,
                    render,
                    MOTION_FORMAT,
                    rt | wgpu::TextureUsages::COPY_SRC,
                )
            });
        let (out, out_view) = mk(
            "dlss output",
            output,
            TARGET_FORMAT,
            wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
        );
        DlssTargets {
            render,
            output,
            color,
            color_view,
            depth_view,
            zcopy,
            zcopy_view,
            motion,
            motion_view,
            out,
            out_view,
            drawn,
            before,
        }
    }

    /// Sets the motion the scene drew aside and leaves `motion` free for the completed one.
    fn free_motion(&mut self) {
        std::mem::swap(&mut self.motion, &mut self.drawn.0);
        std::mem::swap(&mut self.motion_view, &mut self.drawn.1);
    }

    /// Repeats the outermost pixels of the part `[x, y, w, h]` of the scene beside it. DLSS also looks a little beyond
    /// the edge of a view that leaves some of the screen free, and it must not take in the black there. The output,
    /// which DLSS writes anew, holds them on the way.
    #[cfg(vtm_dlss)]
    fn widen(&self, enc: &mut wgpu::CommandEncoder, [x, y, w, h]: [u32; 4]) {
        const REACH: u32 = 4;
        if w == 0 || h == 0 {
            return;
        }
        let at = |texture, [x, y]: [u32; 2]| wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d { x, y, z: 0 },
            aspect: wgpu::TextureAspect::All,
        };
        let (right, bottom) = (x + w, y + h);
        for (line, [width, height], room, outwards) in [
            ([x, y], [1, h], x, [-1, 0]),
            ([right - 1, y], [1, h], self.render.0 - right, [1, 0]),
            ([x, y], [w, 1], y, [0, -1]),
            ([x, bottom - 1], [w, 1], self.render.1 - bottom, [0, 1]),
        ] {
            if room == 0 {
                continue;
            }
            let size = wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            };
            enc.copy_texture_to_texture(at(&self.color, line), at(&self.out, line), size);
            for n in 1..=room.min(REACH) as i32 {
                let to = [0, 1].map(|k| line[k].saturating_add_signed(n * outwards[k]));
                enc.copy_texture_to_texture(at(&self.out, line), at(&self.color, to), size);
            }
        }
    }

    /// Sets the depth of the last frame aside before a new one is drawn.
    fn keep_depth(&mut self) {
        std::mem::swap(&mut self.zcopy, &mut self.before.0);
        std::mem::swap(&mut self.zcopy_view, &mut self.before.1);
    }
}

/// The pipelines' shared parts of the DLSS variant, made the first time DLSS is turned on.
struct DlssPipes {
    module: wgpu::ShaderModule,
    af_module: wgpu::ShaderModule,
    bgl: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    motion_buf: wgpu::Buffer,
    globals_buf: wgpu::Buffer,
    bg: Option<wgpu::BindGroup>,
}

/// DLSS in effect: the mode, the targets, the NGX feature and the per-frame state.
struct DlssState {
    mode: Dlss,
    targets: DlssTargets,
    /// Render size over output size, per axis.
    scale: [f64; 2],
    phases: u32,
    frame: u64,
    jitter: [f32; 2],
    /// The next evaluation starts DLSS's history anew.
    reset: bool,
    /// Scene requests were drawn into the targets since the last evaluation.
    pending: bool,
    /// The next scene pass clears the motion vectors and the depth copy first (each frame starts without motion).
    clear_motion: bool,
    /// The jitter changed at the last evaluation and is written before the next segment's submission.
    globals_due: bool,
    /// The union of the scene layer's viewports since the last evaluation (back-buffer pixels `[x, y, w, h]`): the
    /// part of the DLSS output copied into the back buffer (gathered from the [`Cmd::SceneRect`] the passes carry out).
    rect: Option<[u32; 4]>,
    /// The last [`Cmd::SceneRect`] recorded in this frame's scene layer (recorded again only when it changes).
    recorded: Option<[u32; 4]>,
    /// The frame announced lights ([`RenderDevice::expect_atmosphere`]): the evaluation waits until they are drawn.
    held: bool,
    /// The history was gathered from lit pictures.
    lit: bool,
    /// The number of the last lit frame and its view, to find its pixels again.
    seen: Option<picture::Seen>,
    #[cfg(vtm_dlss)]
    feature: Option<crate::ngx::Feature>,
}

impl DlssState {
    /// A back-buffer rectangle `[x, y, w, h]` in render-target pixels: the left and top edges rounded down, the right
    /// and bottom edges up, within the target.
    fn scale_rect(&self, r: [u32; 4]) -> [u32; 4] {
        let (rw, rh) = self.targets.render;
        let x0 = ((f64::from(r[0]) * self.scale[0]).floor() as u32).min(rw);
        let y0 = ((f64::from(r[1]) * self.scale[1]).floor() as u32).min(rh);
        let x1 = ((f64::from(r[0] + r[2]) * self.scale[0]).ceil() as u32).min(rw);
        let y1 = ((f64::from(r[1] + r[3]) * self.scale[1]).ceil() as u32).min(rh);
        [x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0)]
    }

    /// The draw shader's DLSS globals: scale, jitter, render size and the texture level bias.
    fn globals(&self) -> [f32; 8] {
        [
            self.scale[0] as f32,
            self.scale[1] as f32,
            self.jitter[0],
            self.jitter[1],
            self.targets.render.0 as f32,
            self.targets.render.1 as f32,
            dlss_mip_bias(self.targets.render.0, self.targets.output.0),
            0.0,
        ]
    }
}

/// The union of two rectangles `[x, y, w, h]`.
fn union_rect(a: Option<[u32; 4]>, b: [u32; 4]) -> [u32; 4] {
    match a {
        None => b,
        Some(a) => {
            let x0 = a[0].min(b[0]);
            let y0 = a[1].min(b[1]);
            let x1 = (a[0] + a[2]).max(b[0] + b[2]);
            let y1 = (a[1] + a[3]).max(b[1] + b[3]);
            [x0, y0, x1 - x0, y1 - y0]
        }
    }
}

/// The sample counts above 1 the adapter allows for every target format in use (colour and motion: rendered and
/// resolved; depth: rendered). Without the adapter-specific format features only the counts WebGPU guarantees.
fn allowed_sample_counts(adapter: &wgpu::Adapter, specific: bool, motion: bool) -> Vec<u32> {
    let mut formats = vec![(TARGET_FORMAT, true), (DEPTH_FORMAT, false)];
    if motion {
        formats.push((wgpu::TextureFormat::Rg16Float, true));
    }
    AA_COUNTS
        .into_iter()
        .filter(|&n| {
            formats.iter().all(|&(f, resolve)| {
                let flags = if specific {
                    adapter.get_texture_format_features(f).flags
                } else {
                    f.guaranteed_format_features(wgpu::Features::empty()).flags
                };
                flags.sample_count_supported(n)
                    && (!resolve
                        || flags.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE))
            })
        })
        .collect()
}

/// The highest allowed sample count not above `want` (1 when none is).
fn clamp_samples(want: u32, allowed: &[u32]) -> u32 {
    allowed
        .iter()
        .copied()
        .filter(|&n| n <= want)
        .max()
        .unwrap_or(1)
}

/// The wgpu render device.
pub struct WgpuDevice {
    _instance: wgpu::Instance,
    adapter_info: wgpu::AdapterInfo,
    software: bool,
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
    options: DeviceOptions,
    state: FfState,
    bound: [Option<TextureId>; MAX_STAGE_STATES],
    textures: HashMap<TextureId, Tex>,
    target: wgpu::Texture,
    target_view: wgpu::TextureView,
    depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
    motion: Option<(wgpu::Texture, wgpu::TextureView)>,
    gamma_target: Option<(wgpu::Texture, wgpu::TextureView)>,
    later: Option<later::Waiting>,
    draw_module: wgpu::ShaderModule,
    draw_af_module: wgpu::ShaderModule,
    post_module: wgpu::ShaderModule,
    bgl_tex: wgpu::BindGroupLayout,
    bgl_main: wgpu::BindGroupLayout,
    draw_layout: wgpu::PipelineLayout,
    bgl_post: wgpu::BindGroupLayout,
    post_layout: wgpu::PipelineLayout,
    /// Draw and clear pipelines by key and sample count.
    pipelines: HashMap<(PipeKey, u32), wgpu::RenderPipeline>,
    post_pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    tri_buf: wgpu::Buffer,
    param_buf: wgpu::Buffer,
    globals_buf: wgpu::Buffer,
    ramp_buf: wgpu::Buffer,
    post_globals_buf: wgpu::Buffer,
    main_bg: Option<wgpu::BindGroup>,
    tex_bgs: HashMap<TexKey, wgpu::BindGroup>,
    /// Linear sampler banks for 16×, 2×, 4× and 8×, each indexed by u × 3 + v of [`SAMPLER_MODES`].
    samplers: Vec<wgpu::Sampler>,
    /// The anti-aliasing setting, the sample counts the adapter allows above 1, and the count in effect.
    aa: AntiAlias,
    quality: vtm_formats::config::ImageQuality,
    world_image: Option<quality::WorldImage>,
    world_resolution: Option<(u32, u32)>,
    fast_lighting: bool,
    atmosphere: Option<atmosphere::AirGpu>,
    /// The interface lists, from the first one on.
    ui: Option<Box<ui2d::UiGpu>>,
    outline: outline::State,
    aa_counts: Vec<u32>,
    samples: u32,
    /// The multisampled scene targets while `samples` > 1.
    msaa: Option<Msaa>,
    /// The back buffer changed since the multisampled colour last matched it: copy it in before the next scene pass.
    msaa_stale: bool,
    seed_module: wgpu::ShaderModule,
    bgl_seed: wgpu::BindGroupLayout,
    seed_layout: wgpu::PipelineLayout,
    seed_pipelines: HashMap<u32, wgpu::RenderPipeline>,
    dummy_view: wgpu::TextureView,
    seg: Segment,
    ramp: GammaRamp,
    surface: Option<SurfaceState>,
    /// The part of the surface that shows the back buffer (`[x, y, width, height]`); `None`: the whole surface.
    output_rect: Option<[u32; 4]>,
    /// The output overlay (engine extension, `perf hud` §5), made when one is first set and dropped when
    /// it is taken away: without one the output pass is as before.
    overlay: Option<OverlayGpu>,
    /// The time the last present was blocked on the display ([`RenderDevice::display_wait`]).
    display_wait: std::time::Duration,
    /// The device was opened with timestamp queries (a window's device, when the adapter has them; `perf hud`
    /// rev 4 §3 "GPU" bracket).
    timestamps: bool,
    /// The timing of the frames' GPU work while the F12 overlay is on ([`RenderDevice::set_gpu_timing`]); `None`
    /// otherwise, and then nothing of it is made or recorded.
    gpu_timer: RefCell<Option<GpuTimer>>,
    warned: HashSet<&'static str>,
    layer: Layer,
    /// DLSS while a mode is in effect; `None` with Off.
    dlss: Option<DlssState>,
    dlss_pipes: Option<DlssPipes>,
    /// The previous positions the next draw takes ([`RenderDevice::set_motion`]), only while DLSS is on and
    /// `motion_set` holds; the list is kept from draw to draw (refilled, not made anew). The scene pass hands its
    /// positions with the draw instead ([`RenderDevice::draw_with_motion`]: read where they are, no copy).
    motion_prev: Vec<[f32; 3]>,
    /// Whether the next draw takes `motion_prev` (set by [`RenderDevice::set_motion`], taken by the draw).
    motion_set: bool,
    /// The triangle setup's memory, kept from draw to draw ([`SetupScratch`]).
    setup_scratch: SetupScratch,
    /// The RGBA texels of the last texture upload (kept, performance phase 1c).
    texel_scratch: Vec<u8>,
    /// NGX on this device's Vulkan device, when it initialised and supports DLSS.
    #[cfg(vtm_dlss)]
    ngx: Option<crate::ngx::Ngx>,
    /// Why DLSS is not available on this device, when it was asked for ([`DeviceOptions::dlss`]).
    dlss_reason: Option<String>,
    /// The fast path's GPU objects and level geometry, made at the first
    /// [`RenderDevice::set_fast_world`]; `None` on the exact path.
    fast: Option<FastGpu>,
    /// The device was opened with ray queries and passed the self-test.
    rt_capable: bool,
    /// Why ray tracing is not available, when it was asked for ([`DeviceOptions::ray_tracing`]).
    rt_reason: Option<String>,
    /// The ray-tracing step in effect.
    rt_step: RayTracing,
    /// Ray tracing's GPU objects while a step is in force; `None` with Off.
    #[cfg(feature = "raytracing")]
    rt: Option<crate::rt::RtGpu>,
    /// The current frame's data for rays (the world view's start and its things' triangles).
    #[cfg(feature = "raytracing")]
    rt_frame: crate::rt::FrameCpu,
    /// Only allocated while tracing without DLSS or a device motion target.
    #[cfg(feature = "raytracing")]
    rt_motion: Option<(wgpu::Texture, wgpu::TextureView)>,
    /// Retained colour for views that draw over the previous frame without a colour clear.
    #[cfg(feature = "raytracing")]
    rt_backup: Option<wgpu::Texture>,
    #[cfg(feature = "raytracing")]
    rt_error: Option<String>,
    /// What the following fast draws show.
    rt_surface: RtSurface,
    /// Recording: the requests between [`RenderDevice::rt_world_begin`] and [`RenderDevice::rt_world_end`].
    rt_open: bool,
    /// Carrying out: the passes between [`Cmd::RtBegin`] and [`Cmd::RtEnd`] (across segments) hold the G-buffer; the
    /// first of a frame clears it.
    rt_in_world: bool,
    rt_clear_gbuffer: bool,
    /// The denoiser's history is reset at the next encode.
    rt_reset_next: bool,
    /// The surfaces of the world view for the passes after it.
    surfaces: surfaces::Surfaces,
}

impl Drop for WgpuDevice {
    /// DLSS's feature is released and NGX shut down before the wgpu device goes.
    fn drop(&mut self) {
        self.drop_dlss();
        #[cfg(vtm_dlss)]
        {
            self.ngx = None;
        }
    }
}

/// The output overlay on the GPU: its image, where it lies, and the pipeline that draws it (per surface format).
struct OverlayGpu {
    module: wgpu::ShaderModule,
    bgl: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    globals: wgpu::Buffer,
    /// The image texture and its size.
    image: Option<(wgpu::Texture, wgpu::TextureView, (u32, u32))>,
    pos: (u32, u32),
}

/// The usage of a texture of [`RenderDevice::create_texture`] (the tests also read textures back).
const TEXTURE_USAGE: wgpu::TextureUsages =
    wgpu::TextureUsages::TEXTURE_BINDING.union(wgpu::TextureUsages::COPY_DST);

/// The hardware compare function of `f` (also the fast path's, `fast.rs`).
pub(crate) fn compare_of(f: CmpFunc) -> wgpu::CompareFunction {
    compare(f)
}

/// The hardware blend factor of `b` (also the fast path's, `fast.rs`).
pub(crate) fn blend_factor_of(b: Blend) -> wgpu::BlendFactor {
    blend_factor(b)
}

fn compare(f: CmpFunc) -> wgpu::CompareFunction {
    match f {
        CmpFunc::Never => wgpu::CompareFunction::Never,
        CmpFunc::Less => wgpu::CompareFunction::Less,
        CmpFunc::Equal => wgpu::CompareFunction::Equal,
        CmpFunc::LessEqual => wgpu::CompareFunction::LessEqual,
        CmpFunc::Greater => wgpu::CompareFunction::Greater,
        CmpFunc::NotEqual => wgpu::CompareFunction::NotEqual,
        CmpFunc::GreaterEqual => wgpu::CompareFunction::GreaterEqual,
        CmpFunc::Always => wgpu::CompareFunction::Always,
    }
}

/// Blend factor on a target whose stored alpha is 1 (ffp §11; BOTH* already resolved).
fn blend_factor(b: Blend) -> wgpu::BlendFactor {
    match b {
        Blend::Zero | Blend::InvDestAlpha | Blend::SrcAlphaSat => wgpu::BlendFactor::Zero,
        Blend::One | Blend::DestAlpha => wgpu::BlendFactor::One,
        Blend::SrcColor => wgpu::BlendFactor::Src,
        Blend::InvSrcColor => wgpu::BlendFactor::OneMinusSrc,
        Blend::SrcAlpha | Blend::BothSrcAlpha => wgpu::BlendFactor::SrcAlpha,
        Blend::InvSrcAlpha | Blend::BothInvSrcAlpha => wgpu::BlendFactor::OneMinusSrcAlpha,
        Blend::DestColor => wgpu::BlendFactor::Dst,
        Blend::InvDestColor => wgpu::BlendFactor::OneMinusDst,
    }
}

fn storage_entry(binding: u32, vis: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn uniform_entry(binding: u32, vis: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    texture_entry_of(binding, false)
}

fn texture_entry_of(binding: u32, filterable: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn address_mode(a: Address) -> wgpu::AddressMode {
    match a {
        Address::Wrap => wgpu::AddressMode::Repeat,
        Address::Mirror => wgpu::AddressMode::MirrorRepeat,
        Address::Clamp | Address::Border => wgpu::AddressMode::ClampToEdge,
    }
}

// The GPU buffers take little-endian words, and every target of the engine (Linux and Windows on x86-64, macOS on
// Apple Silicon) is little-endian: a word's bytes in memory are already its little-endian bytes, so a list of words
// is handed over as bytes as it is, without a copy. A big-endian target would stop the build here.
const _: () = assert!(
    u32::from_ne_bytes([1, 0, 0, 0]) == 1,
    "the GPU records are written as the words' bytes in memory: a little-endian target is required"
);

/// The little-endian bytes of `w` (its memory, see the assertion above; no copy).
fn words_to_bytes(w: &[u32]) -> &[u8] {
    bytemuck::cast_slice(w)
}

/// The little-endian bytes of `w` (its memory, see the assertion above; no copy).
fn f32s_to_bytes(w: &[f32]) -> &[u8] {
    bytemuck::cast_slice(w)
}

/// Creates the instance and picks an adapter: a hardware adapter first, wgpu's software fallback if none.
pub(crate) fn request_adapter(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
    force_fallback: bool,
) -> Result<(wgpu::Adapter, bool), DeviceError> {
    let ask = |fallback: bool| {
        block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: fallback,
            compatible_surface: surface,
            ..Default::default()
        }))
    };
    if !force_fallback && let Ok(a) = ask(false) {
        let sw = a.get_info().device_type == wgpu::DeviceType::Cpu;
        return Ok((a, sw));
    }
    ask(true)
        .map(|a| (a, true))
        .map_err(|e| DeviceError::NoAdapter(e.to_string()))
}

impl WgpuDevice {
    /// An offscreen device with a `w × h` back buffer.
    pub fn new_offscreen(
        w: u32,
        h: u32,
        options: DeviceOptions,
    ) -> Result<WgpuDevice, DeviceError> {
        let (instance, ngx_instance) = make_instance(&options);
        let (adapter, software) = request_adapter(&instance, None, options.force_fallback_adapter)?;
        WgpuDevice::build(
            instance,
            ngx_instance,
            adapter,
            software,
            None,
            w,
            h,
            options,
        )
    }

    /// A device that presents into a window (SDL3 or any other handle provider) whose drawable size is
    /// `surface_size`, with a `w × h` back buffer.
    ///
    /// # Safety
    /// The window and display handles must stay valid for the whole life of the device.
    pub unsafe fn new_with_window<W: HasWindowHandle + HasDisplayHandle>(
        window: &W,
        surface_size: (u32, u32),
        w: u32,
        h: u32,
        options: DeviceOptions,
    ) -> Result<WgpuDevice, DeviceError> {
        let (instance, ngx_instance) = make_instance(&options);
        // SAFETY: the caller guarantees the handles outlive the device (and so the surface).
        let target = unsafe { wgpu::SurfaceTargetUnsafe::from_display_and_window(window, window) }
            .map_err(|e| DeviceError::Surface(e.to_string()))?;
        // SAFETY: as above.
        let surface = unsafe { instance.create_surface_unsafe(target) }
            .map_err(|e| DeviceError::Surface(e.to_string()))?;
        let (adapter, software) =
            request_adapter(&instance, Some(&surface), options.force_fallback_adapter)?;
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| {
                matches!(
                    f,
                    wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
                )
            })
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| DeviceError::Surface("no surface format".into()))?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: surface_size.0.max(1),
            height: surface_size.1.max(1),
            present_mode: present_mode(&options),
            desired_maximum_frame_latency: 2,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: vec![],
            color_space: Default::default(),
        };
        WgpuDevice::build(
            instance,
            ngx_instance,
            adapter,
            software,
            Some(SurfaceState {
                surface,
                config,
                modes: caps.present_modes,
                held: None,
                waited: std::time::Duration::ZERO,
            }),
            w,
            h,
            options,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        instance: wgpu::Instance,
        ngx_instance: Result<(), String>,
        adapter: wgpu::Adapter,
        software: bool,
        surface: Option<SurfaceState>,
        w: u32,
        h: u32,
        options: DeviceOptions,
    ) -> Result<WgpuDevice, DeviceError> {
        if w == 0 || h == 0 {
            return Err(DeviceError::Invalid("zero-sized back buffer".into()));
        }
        let adapter_info = adapter.get_info();
        let limits = wgpu::Limits {
            max_storage_buffer_binding_size: adapter
                .limits()
                .max_storage_buffer_binding_size
                .min(256 << 20),
            max_buffer_size: adapter.limits().max_buffer_size.min(256 << 20),
            ..wgpu::Limits::default()
        };
        // The adapter's own sample counts (anti-aliasing 2x and 8x) need its format features.
        let specific = adapter
            .features()
            .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES);
        let aa_counts = allowed_sample_counts(&adapter, specific, options.motion_vectors);
        // The F12 overlay's GPU time: a window's device is opened with timestamp
        // queries when the adapter has them; no query is made until the overlay is turned on.
        let timestamps = adapter.features().contains(GpuTimer::FEATURES);
        let mut required_features = if specific {
            wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
        } else {
            wgpu::Features::empty()
        };
        if timestamps {
            required_features |= GpuTimer::FEATURES;
        }
        // Ray tracing: only when asked for (never in test mode, reference
        // runs or with `--no-rt`), in a build with the feature, on a Vulkan adapter with ray queries; otherwise the
        // device is opened exactly as without it.
        #[cfg_attr(not(feature = "raytracing"), allow(unused_mut))]
        let mut rt_reason: Option<String> = Some(if cfg!(feature = "raytracing") {
            "not asked for".into()
        } else {
            "this build has no ray tracing (cargo feature `raytracing`)".into()
        });
        #[cfg_attr(not(feature = "raytracing"), allow(unused_mut))]
        let mut limits = limits;
        #[cfg_attr(not(feature = "raytracing"), allow(unused_mut))]
        let mut experimental_features = wgpu::ExperimentalFeatures::disabled();
        #[cfg(feature = "raytracing")]
        if options.ray_tracing {
            match crate::rt::adapter_supports(&adapter) {
                Ok(()) => {
                    rt_reason = None;
                    required_features |= crate::rt::FEATURES;
                    experimental_features = crate::rt::experimental_token();
                    // The scene pass with the G-buffer (and DLSS's targets) needs more colour attachment bytes per
                    // sample than wgpu's default limit (rev 3 §15 item 12): the adapter's own limits are asked for.
                    limits = crate::rt::device_limits(limits, &adapter.limits());
                }
                Err(e) => rt_reason = Some(e),
            }
        }
        let desc = wgpu::DeviceDescriptor {
            label: Some("vtm-render"),
            required_limits: limits,
            required_features,
            experimental_features,
            ..Default::default()
        };
        // DLSS: on a Vulkan adapter of the NGX instance the device is opened with the device
        // extensions NGX asks for; anything else (and every build without the SDK) opens it as without DLSS.
        // Why DLSS is not available, when it was asked for (logged once below).
        #[cfg_attr(not(vtm_dlss), allow(unused_mut))]
        let mut dlss_reason = ngx_instance.err();
        #[cfg(vtm_dlss)]
        let opened = if dlss_reason.is_none() && options.dlss {
            if adapter.get_info().backend != wgpu::Backend::Vulkan {
                dlss_reason = Some("the adapter is not a Vulkan adapter".into());
                None
            } else {
                match crate::ngx::open_device(&adapter, &desc) {
                    Ok(dq) => Some(dq),
                    Err(e) => {
                        dlss_reason = Some(e);
                        None
                    }
                }
            }
        } else {
            None
        };
        #[cfg(not(vtm_dlss))]
        let opened: Option<(wgpu::Device, wgpu::Queue)> = None;
        #[cfg(vtm_dlss)]
        let ngx_opened = opened.is_some();
        let (device, queue) = match opened {
            Some(dq) => dq,
            None => block_on(adapter.request_device(&desc))
                .map_err(|e| DeviceError::RequestDevice(e.to_string()))?,
        };
        #[cfg(vtm_dlss)]
        let ngx = if ngx_opened {
            match crate::ngx::Ngx::init(&instance, &adapter, &device, options.dlss_log) {
                Ok(n) => Some(n),
                Err(e) => {
                    dlss_reason = Some(e);
                    None
                }
            }
        } else {
            None
        };
        if options.dlss
            && let Some(why) = &dlss_reason
        {
            log::warn!("vtm-render: NVIDIA DLSS unavailable: {why}");
        }
        // The start-up self-test: ray tracing is available only when it passes.
        #[cfg_attr(not(feature = "raytracing"), allow(unused_mut))]
        let mut rt_capable = false;
        #[cfg(feature = "raytracing")]
        if rt_reason.is_none() {
            match crate::rt::selftest::run(&device, &queue, &adapter_info) {
                Ok(r) if r.passed() => {
                    rt_capable = true;
                    log::info!(
                        "vtm-render: ray tracing available on {} (vendor 0x{:04x}, {}); self-test {} / {} shadow, {} / {} occlusion",
                        r.adapter,
                        r.vendor,
                        r.driver,
                        r.shadow_equal,
                        r.cells,
                        r.ao_equal,
                        r.cells
                    );
                }
                Ok(r) => {
                    rt_reason = Some(format!(
                        "the self-test failed ({} / {} shadow, {} / {} occlusion rays equal to the CPU)",
                        r.shadow_equal, r.cells, r.ao_equal, r.cells
                    ))
                }
                Err(e) => rt_reason = Some(format!("the self-test could not run: {e}")),
            }
        }
        if options.ray_tracing
            && let Some(why) = &rt_reason
        {
            log::warn!(
                "vtm-render: ray tracing unavailable on {} (vendor 0x{:04x}, {:?}): {why}",
                adapter_info.name,
                adapter_info.vendor,
                adapter_info.backend
            );
        }
        if let Some(s) = &surface {
            s.surface.configure(&device, &s.config);
        }

        let targets = Targets::new(&device, w, h, options.motion_vectors);

        let draw_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ffp draw"),
            source: wgpu::ShaderSource::Wgsl(draw_source().into()),
        });
        let draw_af_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ffp draw (anisotropic)"),
            source: wgpu::ShaderSource::Wgsl(draw_source_anisotropic().into()),
        });
        let post_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gamma post-pass"),
            source: wgpu::ShaderSource::Wgsl(post_source().into()),
        });
        let vf = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let bgl_main = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ffp main"),
            entries: &[
                storage_entry(0, vf),
                storage_entry(1, vf),
                uniform_entry(2, vf),
            ],
        });
        let bgl_tex = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ffp textures"),
            entries: &[
                texture_entry_of(0, true),
                texture_entry_of(1, true),
                sampler_entry(2),
                sampler_entry(3),
            ],
        });
        let samplers = [16, 2, 4, 8]
            .into_iter()
            .flat_map(|clamp| {
                SAMPLER_MODES
                    .iter()
                    .flat_map(|&u| SAMPLER_MODES.iter().map(move |&v| (u, v)))
                    .map(move |(u, v)| (u, v, clamp))
            })
            .map(|(u, v, clamp)| {
                device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("anisotropic"),
                    address_mode_u: address_mode(u),
                    address_mode_v: address_mode(v),
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    mipmap_filter: wgpu::MipmapFilterMode::Linear,
                    anisotropy_clamp: clamp,
                    ..Default::default()
                })
            })
            .collect();
        let seed_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene seed"),
            source: wgpu::ShaderSource::Wgsl(seed_source().into()),
        });
        let bgl_seed = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene seed"),
            entries: &[texture_entry(0)],
        });
        let seed_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene seed"),
            bind_group_layouts: &[Some(&bgl_seed)],
            immediate_size: 0,
        });
        let draw_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ffp"),
            bind_group_layouts: &[Some(&bgl_main), Some(&bgl_tex)],
            immediate_size: 0,
        });
        let bgl_post = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post"),
            entries: &[
                texture_entry(0),
                storage_entry(1, wgpu::ShaderStages::FRAGMENT),
                uniform_entry(2, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let post_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post"),
            bind_group_layouts: &[Some(&bgl_post)],
            immediate_size: 0,
        });

        let buf = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let tri_buf = buf("triangles", 1 << 20, wgpu::BufferUsages::STORAGE);
        let param_buf = buf("draw params", 1 << 18, wgpu::BufferUsages::STORAGE);
        let globals_buf = buf("globals", 16, wgpu::BufferUsages::UNIFORM);
        let ramp_buf = buf("gamma ramp", 768 * 4, wgpu::BufferUsages::STORAGE);
        let post_globals_buf = buf("post globals", 32, wgpu::BufferUsages::UNIFORM);

        let dummy = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("no texture"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let dummy_view = dummy.create_view(&Default::default());

        let want_dlss = options.dlss;
        let want_rt = options.ray_tracing;
        crate::marks::open(&device, &queue);
        let mut dev = WgpuDevice {
            _instance: instance,
            adapter_info,
            software,
            device,
            queue,
            width: w,
            height: h,
            options,
            state: FfState::new(w, h),
            bound: [None; MAX_STAGE_STATES],
            textures: HashMap::new(),
            target: targets.target,
            target_view: targets.target_view,
            depth: targets.depth,
            depth_view: targets.depth_view,
            motion: targets.motion,
            gamma_target: None,
            later: None,
            draw_module,
            draw_af_module,
            post_module,
            bgl_tex,
            bgl_main,
            draw_layout,
            bgl_post,
            post_layout,
            pipelines: HashMap::new(),
            post_pipelines: HashMap::new(),
            tri_buf,
            param_buf,
            globals_buf,
            ramp_buf,
            post_globals_buf,
            main_bg: None,
            tex_bgs: HashMap::new(),
            samplers,
            aa: AntiAlias::OFF,
            quality: Default::default(),
            world_image: None,
            world_resolution: None,
            fast_lighting: false,
            atmosphere: None,
            ui: None,
            outline: Default::default(),
            aa_counts,
            samples: 1,
            msaa: None,
            msaa_stale: false,
            seed_module,
            bgl_seed,
            seed_layout,
            seed_pipelines: HashMap::new(),
            dummy_view,
            seg: Segment::default(),
            ramp: GammaRamp::identity(),
            surface,
            output_rect: None,
            overlay: None,
            display_wait: std::time::Duration::ZERO,
            timestamps,
            gpu_timer: RefCell::new(None),
            warned: HashSet::new(),
            layer: Layer::Scene,
            dlss: None,
            dlss_pipes: None,
            motion_prev: Vec::new(),
            motion_set: false,
            setup_scratch: SetupScratch::default(),
            texel_scratch: Vec::new(),
            #[cfg(vtm_dlss)]
            ngx,
            dlss_reason: dlss_reason.filter(|_| want_dlss),
            fast: None,
            rt_capable,
            rt_reason: rt_reason.filter(|_| want_rt),
            rt_step: RayTracing::OFF,
            #[cfg(feature = "raytracing")]
            rt: None,
            #[cfg(feature = "raytracing")]
            rt_frame: Default::default(),
            #[cfg(feature = "raytracing")]
            rt_motion: None,
            #[cfg(feature = "raytracing")]
            rt_backup: None,
            #[cfg(feature = "raytracing")]
            rt_error: None,
            rt_surface: RtSurface::None,
            rt_open: false,
            rt_in_world: false,
            rt_clear_gbuffer: false,
            rt_reset_next: true,
            surfaces: Default::default(),
        };
        dev.write_globals();
        dev.write_ramp();
        dev.initial_clear();
        Ok(dev)
    }

    /// The adapter in use.
    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter_info
    }

    /// Whether the adapter is a software (CPU) implementation.
    pub fn is_software(&self) -> bool {
        self.software
    }

    /// The depth buffer as a sampleable texture (ffp §17 hook).
    pub fn depth_texture(&self) -> &wgpu::Texture {
        &self.depth
    }

    /// The single motion attachment outside DLSS. Only the RT world pass may use
    /// the temporary RT target. Other passes keep the original device layout.
    fn motion_attachment(&self, rt_pass: bool) -> Option<&(wgpu::Texture, wgpu::TextureView)> {
        #[cfg(feature = "raytracing")]
        if rt_pass && self.motion.is_none() {
            return self.rt_motion.as_ref();
        }
        #[cfg(not(feature = "raytracing"))]
        let _ = rt_pass;
        self.motion.as_ref()
    }

    /// The motion-vector target when enabled by the device, RT or DLSS.
    pub fn motion_vector_texture(&self) -> Option<&wgpu::Texture> {
        match &self.dlss {
            Some(st) => Some(&st.targets.motion),
            None => self.motion_attachment(self.rt_step.is_on()).map(|m| &m.0),
        }
    }

    /// Why ray tracing is not available on this device, when it was asked for.
    pub fn rt_unavailable_reason(&self) -> Option<&str> {
        self.rt_reason.as_deref()
    }

    /// Why DLSS is not available, when [`DeviceOptions::dlss`] asked for it and it is not.
    pub fn dlss_unavailable_reason(&self) -> Option<&str> {
        self.dlss_reason.as_deref()
    }

    /// The render size of DLSS now, `None` with Off.
    pub fn dlss_render_size(&self) -> Option<(u32, u32)> {
        self.dlss.as_ref().map(|st| st.targets.render)
    }

    /// The jitter of the frame being drawn (render pixels), `None` with DLSS off.
    pub fn dlss_jitter_now(&self) -> Option<[f32; 2]> {
        self.dlss.as_ref().map(|st| st.jitter)
    }

    /// The render size NGX recommends for mode `d` at the back-buffer size (DLAA: the back-buffer size), `None` when
    /// DLSS cannot run.
    fn dlss_size_for(&self, d: Dlss) -> Option<(u32, u32)> {
        let out = (self.width, self.height);

        #[cfg(vtm_dlss)]
        if let Some(n) = &self.ngx {
            return n.optimal_render_size(d, out);
        }
        let _ = (d, out);
        None
    }

    /// Makes DLSS anew for mode `d` at the back-buffer size (`dlss` §5: a step change, a resolution change or
    /// a toggle rebuilds the feature and the targets at once): the old feature is released after the GPU is done with
    /// it, the targets are made at the render size, the feature is created and the next evaluation is a reset. Returns
    /// whether DLSS is on afterwards.
    fn make_dlss(&mut self, d: Dlss) -> bool {
        self.drop_dlss();
        let Some(render) = self.dlss_size_for(d) else {
            return false;
        };
        let output = (self.width, self.height);
        if render.0 == 0 || render.1 == 0 || output.0 < 32 || output.1 < 32 {
            self.warn_once(
                "NVIDIA DLSS needs an output of at least 32 x 32 pixels; scene drawn without it",
            );
            return false;
        }
        self.dlss_pipes();
        let targets = DlssTargets::new(&self.device, render, output);
        // NGX writes the output behind wgpu's back: written once here, wgpu takes it as initialised and never clears
        // it before a copy.
        self.write_tex(
            wgpu::TexelCopyTextureInfo {
                texture: &targets.out,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &vec![0u8; (output.0 * output.1 * 4) as usize],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(output.0 * 4),
                rows_per_image: Some(output.1),
            },
            wgpu::Extent3d {
                width: output.0,
                height: output.1,
                depth_or_array_layers: 1,
            },
        );
        #[cfg(vtm_dlss)]
        let feature = match &self.ngx {
            Some(n) => match n.create_feature(&self.device, &self.queue, d, render, output) {
                Ok(f) => Some(f),
                Err(e) => {
                    log::error!("NVIDIA DLSS {}: {e}; scene drawn without it", d.label());
                    return false;
                }
            },
            None => None,
        };
        let phases = dlss_phase_count(render.0, output.0);
        let st = DlssState {
            mode: d,
            scale: [
                f64::from(render.0) / f64::from(output.0),
                f64::from(render.1) / f64::from(output.1),
            ],
            targets,
            phases,
            frame: 0,
            jitter: dlss_jitter(0, phases),
            reset: true,
            pending: false,
            clear_motion: true,
            globals_due: false,
            rect: None,
            recorded: None,
            held: false,
            lit: false,
            seen: None,
            #[cfg(vtm_dlss)]
            feature,
        };
        if let Some(p) = &self.dlss_pipes {
            self.write_buf(&p.globals_buf, 0, f32s_to_bytes(&st.globals()));
        }
        let msg = format!(
            "NVIDIA DLSS {}: render size {}x{} for {}x{}, {phases} jitter phases",
            d.label(),
            render.0,
            render.1,
            output.0,
            output.1
        );
        if self.options.dlss_log {
            log::info!("vtm-render: {msg}");
        } else {
            log::debug!("vtm-render: {msg}");
        }
        self.dlss = Some(st);
        // The scene is not multisampled while DLSS is on.
        if self.samples != 1 {
            self.samples = 1;
            self.make_msaa();
        }
        true
    }

    /// Ends DLSS: waits for the GPU, releases the feature and drops the targets.
    fn drop_dlss(&mut self) {
        #[allow(unused_mut)]
        let Some(mut st) = self.dlss.take() else {
            return;
        };
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        #[cfg(vtm_dlss)]
        if let (Some(n), Some(f)) = (&self.ngx, st.feature.take()) {
            n.release_feature(f);
        }
        drop(st);
        self.motion_set = false;
        self.pipelines.retain(|(k, _), _| !k.dlss);
        if let Some(f) = self.fast.as_mut() {
            f.pipelines.retain(|(k, _), _| !k.dlss);
        }
    }

    /// The shader modules, bind group layout and buffers of the DLSS variant (made once).
    fn dlss_pipes(&mut self) {
        if self.dlss_pipes.is_some() {
            return;
        }
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("ffp draw (dlss)"),
                source: wgpu::ShaderSource::Wgsl(draw_source_dlss(&draw_source()).into()),
            });
        let af_module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("ffp draw (dlss, anisotropic)"),
                source: wgpu::ShaderSource::Wgsl(
                    draw_source_dlss(&draw_source_anisotropic()).into(),
                ),
            });
        let vf = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let bgl = self
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("dlss"),
                entries: &[storage_entry(0, vf), uniform_entry(1, vf)],
            });
        let layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("ffp (dlss)"),
                bind_group_layouts: &[Some(&self.bgl_main), Some(&self.bgl_tex), Some(&bgl)],
                immediate_size: 0,
            });
        let buf = |label, size, usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let motion_buf = buf("dlss motion records", 1 << 20, wgpu::BufferUsages::STORAGE);
        let globals_buf = buf("dlss globals", 32, wgpu::BufferUsages::UNIFORM);
        self.dlss_pipes = Some(DlssPipes {
            module,
            af_module,
            bgl,
            layout,
            motion_buf,
            globals_buf,
            bg: None,
        });
    }

    /// The end of a frame's scene layer with DLSS on: when scene requests were drawn since the
    /// last evaluation, the work recorded so far in `enc` is submitted with the scene targets made readable and the
    /// output writable, NGX evaluates colour, depth, motion and jitter into the output image, and a new encoder,
    /// returned for the requests that follow, copies the output under the scene's viewport into the back buffer. The
    /// next frame takes the next jitter of the sequence.
    fn dlss_evaluate(&mut self, enc: wgpu::CommandEncoder) -> wgpu::CommandEncoder {
        let Some(st) = self.dlss.as_mut() else {
            return enc;
        };
        if !st.pending {
            return enc;
        }
        // The F12 overlay's GPU time: the evaluation's submissions (NGX's own among them) are one span, closed by the
        // submission of the copy that follows.
        if let Some(t) = self.gpu_timer.borrow_mut().as_mut() {
            t.open_span(&self.device, &self.queue);
        }
        #[allow(unused_mut)]
        let mut enc = enc;
        #[cfg(vtm_dlss)]
        if let (Some(n), Some(f)) = (&self.ngx, &st.feature) {
            let t = &st.targets;
            if let Some(view) = st.rect {
                t.widen(&mut enc, st.scale_rect(view));
            }
            enc.transition_resources(
                std::iter::empty(),
                [
                    (&t.color, wgpu::TextureUses::RESOURCE),
                    (&t.zcopy, wgpu::TextureUses::RESOURCE),
                    (&t.motion, wgpu::TextureUses::RESOURCE),
                    (&t.out, wgpu::TextureUses::STORAGE_READ_WRITE),
                ]
                .into_iter()
                .map(|(texture, state)| wgpu::TextureTransition {
                    texture,
                    selector: None,
                    state,
                }),
            );
            self.queue.submit([enc.finish()]);
            let ok = match n.evaluate(&self.device, &self.queue, f, t, st.jitter, st.reset) {
                Ok(()) => true,
                Err(e) => {
                    log::error!("NVIDIA DLSS evaluation: {e}");
                    false
                }
            };
            if st.reset && self.options.dlss_log {
                log::info!("vtm-render: NVIDIA DLSS reset (frame {})", st.frame);
            }
            enc = self.device.create_command_encoder(&Default::default());
            if ok && let Some(r) = st.rect {
                let r = [
                    r[0].min(t.output.0),
                    r[1].min(t.output.1),
                    r[2].min(t.output.0.saturating_sub(r[0])),
                    r[3].min(t.output.1.saturating_sub(r[1])),
                ];
                if r[2] > 0 && r[3] > 0 {
                    let origin = wgpu::Origin3d {
                        x: r[0],
                        y: r[1],
                        z: 0,
                    };
                    enc.copy_texture_to_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &t.out,
                            mip_level: 0,
                            origin,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::TexelCopyTextureInfo {
                            texture: &self.target,
                            mip_level: 0,
                            origin,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::Extent3d {
                            width: r[2],
                            height: r[3],
                            depth_or_array_layers: 1,
                        },
                    );
                }
            }
        }
        crate::marks::mark(&mut enc, "dlss");
        st.pending = false;
        st.held = false;
        st.reset = false;
        st.clear_motion = true;
        st.rect = None;
        st.frame += 1;
        st.jitter = dlss_jitter(st.frame, st.phases);
        // The next frame's jitter is written when the next segment is carried out, before it is submitted (a buffer
        // write lands before the next submission, which must not hold this frame's scene passes): the requests that
        // follow go on in `enc`, submitted with them (performance phase 5f / T1: no submission of its own).
        st.globals_due = true;
        enc
    }

    /// DLSS: writes the jitter of the frame whose scene passes are carried out next, when an evaluation changed it
    /// (before anything of the segment is submitted).
    fn write_due_dlss_globals(&mut self) {
        let Some(st) = self.dlss.as_mut().filter(|st| st.globals_due) else {
            return;
        };
        st.globals_due = false;
        let g = st.globals();
        if let Some(p) = &self.dlss_pipes {
            self.write_buf(&p.globals_buf, 0, f32s_to_bytes(&g));
        }
    }

    /// Carries out the pending requests and, when the scene layer drew since the last evaluation, evaluates DLSS
    /// (before a present or a read-back).
    fn flush_all(&mut self) {
        self.flush();
        if self.dlss.as_ref().is_some_and(|st| st.pending) {
            let enc = self.device.create_command_encoder(&Default::default());
            let enc = self.dlss_evaluate(enc);
            self.submit(enc);
        }
    }

    /// Submits the work recorded in `enc`. In bench mode ([`crate::perf`]) it then waits until the GPU has done all
    /// submitted work and books the wait as the GPU time ([`perf::Step::GpuWait`]): the same measurement on every
    /// backend, without a timestamp query or a vendor library.
    ///
    /// While the F12 overlay times the GPU ([`GpuTimer`]) the submission is a span: a start timestamp before it, an
    /// end timestamp as its last command.
    fn submit(&self, enc: wgpu::CommandEncoder) {
        let mut timer = self.gpu_timer.borrow_mut();
        match timer.as_mut() {
            None => self.queue.submit([enc.finish()]),
            Some(t) => {
                let mut enc = enc;
                let start = t.start(&self.device);
                t.end(&mut enc);
                self.queue.submit(start.into_iter().chain([enc.finish()]))
            }
        };
        drop(timer);
        if perf::enabled() {
            self.wait_gpu();
        }
    }

    /// The end of a presented frame's GPU work for the F12 overlay's timer, when it runs: the frame's timestamps go
    /// to their read-back and the frames whose read-backs are done are taken in, without waiting.
    fn end_gpu_frame(&self) {
        if let Some(t) = self.gpu_timer.borrow_mut().as_mut() {
            t.end_frame(&self.device, &self.queue);
        }
    }

    /// Waits until the GPU has done the work submitted so far (`on_submitted_work_done` + poll).
    fn wait_gpu(&self) {
        let _wait = perf::scope(perf::Step::GpuWait);
        let (tx, rx) = mpsc::channel();
        self.queue.on_submitted_work_done(move || {
            let _ = tx.send(());
        });
        for _ in 0..1000 {
            if let Err(e) = self.device.poll(wgpu::PollType::wait_indefinitely()) {
                log::warn!("vtm-render: waiting for the GPU: {e}");
                return;
            }
            if rx.try_recv().is_ok() {
                return;
            }
        }
        log::warn!("vtm-render: the GPU did not report the submitted work done");
    }

    /// A buffer write (counted by the bench, [`perf::Counter::BufferBytes`]).
    fn write_buf(&self, buffer: &wgpu::Buffer, offset: u64, data: &[u8]) {
        perf::count(perf::Counter::BufferBytes, data.len() as u64);
        self.queue.write_buffer(buffer, offset, data);
    }

    /// A texture write (counted by the bench, [`perf::Counter::TextureUploads`] and
    /// [`perf::Counter::TextureBytes`]).
    fn write_tex(
        &self,
        texture: wgpu::TexelCopyTextureInfo<'_>,
        data: &[u8],
        layout: wgpu::TexelCopyBufferLayout,
        size: wgpu::Extent3d,
    ) {
        perf::count(perf::Counter::TextureUploads, 1);
        perf::count(perf::Counter::TextureBytes, data.len() as u64);
        self.queue.write_texture(texture, data, layout, size);
    }

    /// The wgpu device and queue (for an engine's own passes).
    pub fn wgpu(&self) -> (&wgpu::Device, &wgpu::Queue) {
        (&self.device, &self.queue)
    }

    /// The sample counts above 1 the adapter allows for anti-aliasing (with the formats in use).
    pub fn anti_alias_counts(&self) -> &[u32] {
        &self.aa_counts
    }

    /// The samples per pixel of the scene now (1: anti-aliasing off or not possible).
    pub fn scene_samples(&self) -> u32 {
        self.samples
    }

    /// Makes the multisampled scene targets anew for the current size and sample count (none at 1 sample); the
    /// next scene pass starts from a copy of the back buffer.
    fn make_msaa(&mut self) {
        self.pipelines
            .retain(|(_, n), _| *n == 1 || *n == self.samples);
        if let Some(f) = self.fast.as_mut() {
            f.pipelines
                .retain(|(_, n), _| *n == 1 || *n == self.samples);
        }
        if self.samples <= 1 {
            self.msaa = None;
            self.msaa_stale = false;
            return;
        }
        let m = Msaa::new(
            &self.device,
            (self.width, self.height),
            self.samples,
            self.motion.is_some(),
            &self.bgl_seed,
            &self.target_view,
        );
        // Depth starts at 1 as the back buffer's does; the colour is copied in before the first scene pass.
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            perf::count(perf::Counter::RenderPasses, 1);
            let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene depth clear"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &m.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
        }
        self.submit(enc);
        self.msaa = Some(m);
        self.msaa_stale = true;
    }

    /// The pipeline that copies the back buffer (its seed copy) into every sample of the multisampled scene colour, as
    /// the first draw of a scene pass: it tests and writes no depth, and writes no motion vector.
    fn seed_pipeline(&mut self, samples: u32) {
        if self.seed_pipelines.contains_key(&samples) {
            return;
        }
        let mut targets = vec![Some(wgpu::ColorTargetState {
            format: TARGET_FORMAT,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })];
        if self.motion.is_some() {
            targets.push(Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rg16Float,
                blend: None,
                write_mask: wgpu::ColorWrites::empty(),
            }));
        }
        let p = self
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("scene seed"),
                layout: Some(&self.seed_layout),
                vertex: wgpu::VertexState {
                    module: &self.seed_module,
                    entry_point: Some("vs_seed"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.seed_module,
                    entry_point: Some("fs_seed"),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            });
        self.seed_pipelines.insert(samples, p);
    }

    // Explicit filtering also promotes the world's point mip selection
    // to linear. Leave no-mip surfaces and the legacy Auto path untouched.
    fn scene_stage(&self, st: usize) -> crate::fixed_function::StageConfig {
        let mut c = self.state.stages[st];
        if self.quality.filtering >= 2
            && c.mip_filter == MipFilter::Point
            && c.mag_filter == Filter::Linear
            && c.min_filter == Filter::Linear
        {
            c.mip_filter = MipFilter::Linear;
        }
        c
    }

    /// Select a hardware sampler for eligible scene textures. Other stages
    /// keep the sampling rules of ffp §5.3 / §5.4.
    fn stage_sampler(&self, st: usize) -> Option<u8> {
        let bank = match self.anisotropy() {
            16 => 0,
            2 => 1,
            4 => 2,
            8 => 3,
            _ => return None,
        };
        if self.layer != Layer::Scene {
            return None;
        }
        let c = self.scene_stage(st);
        if c.mag_filter != Filter::Linear
            || c.min_filter != Filter::Linear
            || c.mip_filter != MipFilter::Linear
        {
            return None;
        }
        self.bound[st].filter(|id| self.textures.contains_key(id))?;
        let u = SAMPLER_MODES.iter().position(|&m| m == c.address_u)?;
        let v = SAMPLER_MODES.iter().position(|&m| m == c.address_v)?;
        Some((bank * 9 + u * 3 + v) as u8)
    }

    /// DLSS: notes that the scene layer's next requests draw within back-buffer rectangle `r` (recorded once per
    /// change within a frame's scene layer).
    fn scene_rect(&mut self, r: [u32; 4]) {
        let Some(st) = self.dlss.as_mut() else {
            return;
        };
        if st.recorded != Some(r) {
            st.recorded = Some(r);
            self.push_cmd(Cmd::SceneRect(r));
        }
    }

    /// Records a request; the first of a segment sets the segment's layer.
    fn push_cmd(&mut self, c: Cmd) {
        if self.seg.cmds.is_empty() {
            self.seg.start_layer = self.layer;
        }
        self.seg.cmds.push(c);
    }

    /// The draw globals: the back-buffer size and the jitter.
    fn write_globals(&mut self) {
        let jitter = self.options.jitter.unwrap_or([0.0, 0.0]);
        self.write_buf(
            &self.globals_buf,
            0,
            f32s_to_bytes(&[self.width as f32, self.height as f32, jitter[0], jitter[1]]),
        );
    }

    /// A new back-buffer size (`RenderDevice::resize`): the pending draws are carried out on the old buffer, then
    /// the back buffer, the depth buffer and the motion-vector target are made anew at `w × h` and cleared (black,
    /// depth 1) and the viewport becomes the whole new buffer. Textures, the gamma ramp, the other states and the
    /// window surface are kept.
    pub fn resize_back_buffer(&mut self, w: u32, h: u32) -> Result<(), DeviceError> {
        if w == 0 || h == 0 {
            return Err(DeviceError::Invalid("zero-sized back buffer".into()));
        }
        self.close_ui_target();
        if (w, h) == (self.width, self.height) {
            return Ok(());
        }
        self.flush();
        self.world_image = None;
        let t = Targets::new(&self.device, w, h, self.options.motion_vectors);
        self.target = t.target;
        self.target_view = t.target_view;
        self.depth = t.depth;
        self.depth_view = t.depth_view;
        self.motion = t.motion;
        #[cfg(feature = "raytracing")]
        {
            self.rt_motion = None;
            self.rt_backup = None;
            self.rt_reset_next = true;
        }
        self.gamma_target = None;
        self.width = w;
        self.height = h;
        self.state.viewport = Viewport {
            x: 0,
            y: 0,
            w,
            h,
            ..self.state.viewport
        };
        self.write_globals();
        self.initial_clear();
        if self.samples > 1 {
            self.make_msaa();
        }
        // DLSS follows the new size: feature and targets anew, the next evaluation a reset.
        if let Some(mode) = self.dlss.as_ref().map(|st| st.mode)
            && !self.make_dlss(mode)
        {
            let samples = if self.rt_step.is_on() || self.scaled_world() {
                1
            } else {
                clamp_samples(self.aa.samples(), &self.aa_counts)
            };
            if samples != self.samples {
                self.samples = samples;
                self.make_msaa();
            }
        }
        Ok(())
    }

    /// New drawable size of the window.
    pub fn resize_surface(&mut self, w: u32, h: u32) {
        if let Some(s) = &mut self.surface {
            s.config.width = w.max(1);
            s.config.height = h.max(1);
            s.configure(&self.device);
        }
    }

    fn warn_once(&mut self, what: &'static str) {
        if self.warned.insert(what) {
            log::warn!("vtm-render: {what}");
        }
    }

    fn initial_clear(&mut self) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut colors = vec![Some(wgpu::RenderPassColorAttachment {
                view: &self.target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })];
            if let Some((_, v)) = &self.motion {
                colors.push(Some(wgpu::RenderPassColorAttachment {
                    view: v,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                }));
            }
            perf::count(perf::Counter::RenderPasses, 1);
            let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("initial clear"),
                color_attachments: &colors,
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
        }
        self.submit(enc);
    }

    fn write_ramp(&mut self) {
        let mut w = Vec::with_capacity(768);
        for t in [&self.ramp.red, &self.ramp.green, &self.ramp.blue] {
            w.extend(t.iter().map(|&x| u32::from(x)));
        }
        self.write_buf(&self.ramp_buf, 0, words_to_bytes(&w));
    }

    fn pipeline(&mut self, key: PipeKey, samples: u32) -> &wgpu::RenderPipeline {
        if !self.pipelines.contains_key(&(key, samples)) {
            let p = self.create_pipeline(key, samples);
            self.pipelines.insert((key, samples), p);
        }
        &self.pipelines[&(key, samples)]
    }

    fn create_pipeline(&self, key: PipeKey, samples: u32) -> wgpu::RenderPipeline {
        let blend = key.blend.map(|(s, d)| wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: blend_factor(s),
                dst_factor: blend_factor(d),
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::REPLACE,
        });
        // The target stores no alpha (ffp §3): only R, G, B are ever written; its alpha stays 1.
        let mut targets = vec![Some(wgpu::ColorTargetState {
            format: TARGET_FORMAT,
            blend,
            write_mask: if key.color_write {
                wgpu::ColorWrites::COLOR
            } else {
                wgpu::ColorWrites::empty()
            },
        })];
        if key.dlss {
            // DLSS: the motion vector and the depth copy of what writes depth.
            let writes = |m: wgpu::ColorWrites| {
                if key.depth_write {
                    m
                } else {
                    wgpu::ColorWrites::empty()
                }
            };
            targets.push(Some(wgpu::ColorTargetState {
                format: MOTION_FORMAT,
                blend: None,
                write_mask: if key.kind == Kind::Draw {
                    writes(wgpu::ColorWrites::RED | wgpu::ColorWrites::GREEN)
                } else {
                    wgpu::ColorWrites::empty()
                },
            }));
            targets.push(Some(wgpu::ColorTargetState {
                format: ZCOPY_FORMAT,
                blend: None,
                write_mask: writes(wgpu::ColorWrites::RED),
            }));
        } else if key.gbuffer == GBuffer::Traced || self.motion.is_some() {
            targets.push(Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rg16Float,
                blend: None,
                write_mask: wgpu::ColorWrites::empty(),
            }));
        } else if key.gbuffer == GBuffer::Surfaces {
            targets.push(None);
        }
        // The G-buffer in the pass: the exact path writes none of it.
        targets.extend(RtWrite::Masked.targets(key.gbuffer));
        let (vs, fs) = match key.kind {
            Kind::Draw => ("vs_draw", "fs_draw"),
            Kind::Clear => ("vs_clear", "fs_clear"),
        };
        let pipes = self.dlss_pipes.as_ref().filter(|_| key.dlss);
        let (module, layout) = match (pipes, key.anisotropic) {
            (Some(p), true) => (&p.af_module, &p.layout),
            (Some(p), false) => (&p.module, &p.layout),
            (None, true) => (&self.draw_af_module, &self.draw_layout),
            (None, false) => (&self.draw_module, &self.draw_layout),
        };
        self.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("ffp"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(key.depth_write),
                    depth_compare: Some(compare(key.depth_cmp)),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
    }

    fn post_pipeline(&mut self, format: wgpu::TextureFormat) -> &wgpu::RenderPipeline {
        if !self.post_pipelines.contains_key(&format) {
            let p = self
                .device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("gamma post-pass"),
                    layout: Some(&self.post_layout),
                    vertex: wgpu::VertexState {
                        module: &self.post_module,
                        entry_point: Some("vs_post"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &self.post_module,
                        entry_point: Some("fs_post"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                });
            self.post_pipelines.insert(format, p);
        }
        &self.post_pipelines[&format]
    }

    /// The checks of a draw before its triangles are set up (a draw that fails one is skipped with a warning or, with
    /// no viewport, silently): the active stage count and the scissor of the viewport.
    fn draw_checks(&mut self, call: &DrawCall<'_>) -> Option<(usize, [u32; 4])> {
        if !call.format.xyzrhw {
            self.warn_once("draw with untransformed vertices skipped (only XYZRHW is specified)");
            return None;
        }
        if !matches!(
            call.primitive,
            Primitive::TriangleList | Primitive::TriangleStrip | Primitive::TriangleFan
        ) {
            self.warn_once("point and line primitives are unsupported and will be skipped");
            return None;
        }
        if call.stride < call.format.size() {
            self.warn_once("draw with a stride below its vertex size skipped");
            return None;
        }
        let active = self.state.active_stages();
        if active > MAX_ACTIVE_STAGES {
            self.warn_once("texture stages beyond the second are not evaluated");
        }
        Some((active, self.viewport_rect()?))
    }

    /// A checked draw ([`WgpuDevice::draw_checks`]): its triangle records (with DLSS also their motion records, from
    /// `prev`, the previous positions the draw takes) and its command.
    fn draw_checked(
        &mut self,
        call: &DrawCall<'_>,
        active: usize,
        scissor: [u32; 4],
        prev: Option<&[[f32; 3]]>,
    ) {
        let draw_id = (self.seg.params.len() / PARAM_WORDS) as u32;
        let first = (self.seg.tris.len() / TRI_WORDS) as u32;
        let scene = self.layer == Layer::Scene;
        let n = if self.dlss.is_some() {
            // DLSS: every triangle gets a motion record (no motion outside the scene layer or without previous
            // positions), so that the records stay aligned with the triangles of the segment.
            let prev = prev.filter(|_| scene);
            setup_draw_motion(
                call,
                &self.state,
                draw_id,
                &mut self.seg.tris,
                Some((prev, &mut self.seg.motion)),
                &mut self.setup_scratch,
            )
        } else {
            setup_draw(
                call,
                &self.state,
                draw_id,
                &mut self.seg.tris,
                &mut self.setup_scratch,
            )
        };
        perf::count(perf::Counter::Triangles, n as u64);
        if n == 0 {
            return;
        }
        if scene && self.dlss.is_some() {
            self.scene_rect(scissor);
        }
        let scissor = match self.dlss.as_ref().filter(|_| scene) {
            Some(st) => {
                let sc = st.scale_rect(scissor);
                if sc[2] == 0 || sc[3] == 0 {
                    // Nothing of the draw can show in the scene target (its records stay, unused).
                    return;
                }
                sc
            }
            None => scissor,
        };
        let p = self.pack_params();
        self.seg.params.extend_from_slice(&p);
        let mut tex = [0; MAX_ACTIVE_STAGES];
        let mut samp = [0u8; MAX_ACTIVE_STAGES];
        for (s, t) in tex
            .iter_mut()
            .enumerate()
            .take(active.min(MAX_ACTIVE_STAGES))
        {
            if let Some(id) = self.bound[s].filter(|id| self.textures.contains_key(id)) {
                *t = id;
                self.seg.used.insert(id);
                samp[s] = self.stage_sampler(s).unwrap_or(0);
            }
        }
        let key = self.draw_key(Kind::Draw);
        self.push_cmd(Cmd::Draw {
            key,
            tex: (tex, samp),
            scissor,
            first,
            count: n as u32,
        });
        if self.seg.triangles() >= SEGMENT_TRIS {
            self.flush();
        }
    }

    /// The scissor rectangle of the viewport clipped to the target, or `None` when empty.
    fn viewport_rect(&self) -> Option<[u32; 4]> {
        let v = self.state.viewport;
        let x0 = v.x.min(self.width);
        let y0 = v.y.min(self.height);
        let x1 = v.x.saturating_add(v.w).min(self.width);
        let y1 = v.y.saturating_add(v.h).min(self.height);
        (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
    }

    fn pack_params(&self) -> [u32; PARAM_WORDS] {
        let s = &self.state;
        let mut w = [0u32; PARAM_WORDS];
        let f = |x: f32| x.to_bits();
        w[0] = u32::from(s.specular_enable)
            | u32::from(s.fog_enable) << 1
            | u32::from(s.alpha_test) << 2
            // ffp rev 3 §10 "Depth range": the [0, 1] limit applies only with the depth test on.
            | u32::from(s.z_enable != ZEnable::False) << 3;
        w[1] = match s.fog_table_mode {
            FogMode::None => 0,
            FogMode::Exp => 1,
            FogMode::Exp2 => 2,
            FogMode::Linear => 3,
        };
        w[2] = f(s.fog_start);
        w[3] = f(s.fog_end);
        w[4] = f(s.fog_density);
        let fc = s.fog_color.to_rgba();
        w[5] = f(fc[0]);
        w[6] = f(fc[1]);
        w[7] = f(fc[2]);
        for (i, v) in s.texture_factor.to_rgba().iter().enumerate() {
            w[8 + i] = f(*v);
        }
        w[12] = s.alpha_func.code();
        w[13] = s.alpha_ref;
        w[14] = s.active_stages().min(MAX_ACTIVE_STAGES) as u32;
        for st in 0..MAX_ACTIVE_STAGES {
            let c = &s.stages[st];
            let b = 16 + 24 * st;
            w[b] = c.color_op.code();
            w[b + 1] = c.alpha_op.code();
            w[b + 2] = c.color_arg1.code();
            w[b + 3] = c.color_arg2.code();
            w[b + 4] = c.alpha_arg1.code();
            w[b + 5] = c.alpha_arg2.code();
            let addr = |a: Address| match a {
                Address::Wrap => 0,
                Address::Mirror => 1,
                Address::Clamp => 2,
                Address::Border => 3,
            };
            w[b + 6] = addr(c.address_u);
            w[b + 7] = addr(c.address_v);
            w[b + 8] = u32::from(c.mag_filter == Filter::Linear);
            w[b + 9] = u32::from(c.min_filter == Filter::Linear);
            w[b + 10] = match c.mip_filter {
                MipFilter::None => 0,
                MipFilter::Point => 1,
                MipFilter::Linear => 2,
            };
            if let Some(t) = self.bound[st].and_then(|id| self.textures.get(&id)) {
                w[b + 11] = t.desc.levels.max(1);
                w[b + 12] = t.desc.width;
                w[b + 13] = t.desc.height;
                w[b + 14] = 1;
            }
            w[b + 15] = u32::from(self.stage_sampler(st).is_some());
            for (i, v) in c.border.to_rgba().iter().enumerate() {
                w[b + 16 + i] = f(*v);
            }
        }
        w
    }

    fn draw_key(&self, kind: Kind) -> PipeKey {
        let s = &self.state;
        let (depth_cmp, depth_write) = match s.z_enable {
            ZEnable::False => (CmpFunc::Always, false),
            ZEnable::True | ZEnable::UseW => (s.z_func, s.z_write),
        };
        PipeKey {
            kind,
            blend: s.blend_enable.then(|| s.blend_factors()),
            depth_cmp,
            depth_write,
            color_write: true,
            anisotropic: kind == Kind::Draw && self.anisotropy() > 1 && self.layer == Layer::Scene,
            dlss: self.dlss.is_some() && self.layer == Layer::Scene,
            gbuffer: self.recorded_gbuffer(),
        }
    }

    fn ensure_capacity(&mut self) {
        let need_t = (self.seg.tris.len() * 4) as u64;
        let need_p = (self.seg.params.len() * 4) as u64;
        let grow = |cur: &wgpu::Buffer, need: u64, label| -> Option<wgpu::Buffer> {
            (need > cur.size()).then(|| {
                self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: need.next_power_of_two(),
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            })
        };
        let nt = grow(&self.tri_buf, need_t, "triangles");
        let np = grow(&self.param_buf, need_p, "draw params");
        if let Some(b) = nt {
            self.tri_buf = b;
            self.main_bg = None;
        }
        if let Some(b) = np {
            self.param_buf = b;
            self.main_bg = None;
        }
        if self.main_bg.is_none() {
            self.main_bg = Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ffp main"),
                layout: &self.bgl_main,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.tri_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.param_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.globals_buf.as_entire_binding(),
                    },
                ],
            }));
        }
    }

    fn tex_bind_group(&mut self, key: TexKey) {
        if self.tex_bgs.contains_key(&key) {
            return;
        }
        let (ids, samp) = key;
        let views: Vec<&wgpu::TextureView> = ids
            .iter()
            .map(|id| {
                self.textures
                    .get(id)
                    .map(|t| &t.view)
                    .unwrap_or(&self.dummy_view)
            })
            .collect();
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ffp textures"),
            layout: &self.bgl_tex,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(views[0]),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(views[1]),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.samplers[usize::from(samp[0])]),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.samplers[usize::from(samp[1])]),
                },
            ],
        });
        self.tex_bgs.insert(key, bg);
    }

    /// Executes the recorded segment.
    fn flush(&mut self) {
        if self.seg.is_empty() {
            return;
        }
        let _submit = perf::scope(perf::Step::Submit);
        // Include lazy scene pipelines, clears and target construction in validation. A large
        // world may span several segments, all before rt_world_end decides whether to retry.
        #[cfg(feature = "raytracing")]
        let scope = self
            .rt_open
            .then(|| self.device.push_error_scope(wgpu::ErrorFilter::Validation));
        self.write_due_dlss_globals();
        let seg = std::mem::take(&mut self.seg);
        self.seg.tris = seg.tris;
        self.seg.motion = seg.motion;
        self.seg.params = seg.params;
        self.seg.fast_recs = seg.fast_recs;
        self.seg.fast_idx = seg.fast_idx;
        self.seg.fast_verts = seg.fast_verts;
        self.seg.fast_prev = seg.fast_prev;
        self.seg.fast_fidx = seg.fast_fidx;
        self.seg.sil_verts = seg.sil_verts;
        let sil_jobs = seg.sil_jobs;
        if perf::streaming() && !seg.cmds.is_empty() {
            perf::stream_flush(
                layer_code(seg.start_layer),
                &self.seg.tris,
                &self.seg.motion,
                &self.seg.params,
                |out| encode_cmds(&seg.cmds, out),
            );
        }
        self.ensure_capacity();
        if !self.seg.tris.is_empty() {
            self.write_buf(&self.tri_buf, 0, words_to_bytes(&self.seg.tris));
        }
        if self.dlss.is_some() {
            self.ensure_motion_capacity();
            if !self.seg.motion.is_empty()
                && let Some(p) = &self.dlss_pipes
            {
                self.write_buf(&p.motion_buf, 0, words_to_bytes(&self.seg.motion));
            }
        }
        self.write_buf(&self.param_buf, 0, words_to_bytes(&self.seg.params));
        // The fast draws' records, index lists and frame geometry: written once
        // per segment.
        let bytes = |v: &Vec<u32>| (v.len() * 4) as u64;
        let sizes = FastSizes {
            records: bytes(&self.seg.fast_recs),
            level_indices: bytes(&self.seg.fast_idx),
            frame_vertices: bytes(&self.seg.fast_verts),
            frame_prev: bytes(&self.seg.fast_prev),
            frame_indices: bytes(&self.seg.fast_fidx),
        };
        if let Some(f) = self.fast.as_mut() {
            f.ensure_capacity(&self.device, sizes);
        }
        if let Some(f) = &self.fast {
            for (buf, words) in [
                (&f.records, &self.seg.fast_recs),
                (&f.dyn_indices, &self.seg.fast_idx),
                (&f.frame_vertices, &self.seg.fast_verts),
                (&f.frame_prev, &self.seg.fast_prev),
                (&f.frame_indices, &self.seg.fast_fidx),
            ] {
                if !words.is_empty() {
                    self.write_buf(buf, 0, words_to_bytes(words));
                }
            }
        }
        // The sample count of each layer's passes: the scene's with anti-aliasing on, else 1.
        let ms_samples = self.samples;
        let samples_of = |layer: Layer, msaa: bool| {
            if msaa && layer == Layer::Scene {
                ms_samples
            } else {
                1
            }
        };
        let msaa = self.msaa.is_some();
        let mut layer = seg.start_layer;
        for c in &seg.cmds {
            match *c {
                Cmd::Draw { key, tex, .. } => {
                    self.pipeline(key, samples_of(layer, msaa));
                    self.tex_bind_group(tex);
                }
                Cmd::Clear { key, .. } => {
                    self.pipeline(key, samples_of(layer, msaa));
                }
                Cmd::Fast { key, tex, .. } => {
                    self.fast_pipeline(key, samples_of(layer, msaa));
                    self.fast_tex_bind_group(tex);
                }
                Cmd::Break(next) => layer = next,
                Cmd::SceneRect(_) | Cmd::RtBegin | Cmd::RtEnd => {}
            }
        }
        self.tex_bind_group(([0; MAX_ACTIVE_STAGES], [0; MAX_ACTIVE_STAGES]));
        if msaa {
            self.seed_pipeline(ms_samples);
        }

        let mut enc = self.device.create_command_encoder(&Default::default());
        crate::marks::mark(&mut enc, "idle");
        // The silhouettes first (phase G4): the segment's draws sample them.
        if !sil_jobs.is_empty() {
            self.encode_silhouettes(&mut enc, &sil_jobs);
        }
        let mut i = 0;
        let mut layer = seg.start_layer;
        while i < seg.cmds.len() {
            // Ray tracing's markers end the pass before them and are carried out
            // between passes: the world view's start makes the G-buffer (cleared by the next pass), its end traces,
            // denoises and composites into the scene colour.
            match seg.cmds[i] {
                Cmd::RtBegin => {
                    i += 1;
                    self.rt_begin_targets();
                    continue;
                }
                Cmd::RtEnd => {
                    i += 1;
                    self.rt_in_world = false;
                    // Keep the scene submission separate from tracing for the GPU timer.
                    #[cfg(feature = "raytracing")]
                    {
                        let done = std::mem::replace(
                            &mut enc,
                            self.device.create_command_encoder(&Default::default()),
                        );
                        self.submit(done);
                        let mut rt_enc = self.device.create_command_encoder(&Default::default());
                        self.rt_encode(&mut rt_enc);
                        self.submit(rt_enc);
                        crate::marks::mark(&mut enc, "idle");
                    }
                    continue;
                }
                _ => {}
            }
            let samples = samples_of(layer, msaa);
            let ms = samples > 1;
            // Performance phase 5f: a multisampled scene pass after a change of the back buffer draws the back buffer
            // into every sample first (the seed) and resolves into the spare back buffer, which then becomes the back
            // buffer (instead of a seed pass of its own; no copy).
            let seed = ms && self.msaa_stale && self.msaa.is_some();
            if seed {
                self.msaa_stale = false;
            }
            // The multisampled colour is not read again when a single-sampled pass follows in this segment: that pass
            // changes the back buffer, so the next scene pass seeds the colour anew (it is resolved all the same).
            let ms_store = if ms
                && seg.cmds[i..]
                    .iter()
                    .position(|c| matches!(c, Cmd::Break(_)))
                    .is_some_and(|j| i + j + 1 < seg.cmds.len())
            {
                wgpu::StoreOp::Discard
            } else {
                wgpu::StoreOp::Store
            };
            // DLSS: the scene layer's passes draw into the render-size scene target.
            let dlss_pass = layer == Layer::Scene && self.dlss.is_some();
            let scene_pass = layer == Layer::Scene;
            // Its first pass clears the depth copy, and the next lit picture still compares itself with the last one.
            if let Some(st) = self.dlss.as_mut()
                && dlss_pass
                && st.clear_motion
            {
                st.targets.keep_depth();
            }
            // Ray tracing: the pass holds the G-buffer (the world view's passes, §8.2).
            let rt_pass = layer == Layer::Scene && self.rt_in_world;
            let gbuffer = self.pass_gbuffer(layer);
            let mut drew = false;
            let mut pass_rect: Option<[u32; 4]> = None;
            {
                let m = self.msaa.as_ref().filter(|_| ms);
                let d = self.dlss.as_ref().filter(|_| dlss_pass);
                let (view, resolve, depth) = match (m, d) {
                    (_, Some(d)) => (&d.targets.color_view, None, &d.targets.depth_view),
                    (Some(m), None) if seed => (&m.color, Some(&m.spare_view), &m.depth),
                    (Some(m), None) => (&m.color, Some(&self.target_view), &m.depth),
                    (None, None) => (&self.target_view, None, &self.depth_view),
                };
                // What the pass overwrites entirely before reading it is not loaded: a seeded colour (the seed draws
                // over all of it) and an attachment whose first request is a clear of the whole of it.
                let size = d.map_or((self.width, self.height), |d| d.targets.render);
                let fresh_color =
                    (seed && m.is_some()) || pass_clears_first(&seg.cmds[i..], size, false);
                let fresh_depth = pass_clears_first(&seg.cmds[i..], size, true);
                let mut colors = vec![Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: if fresh_color {
                            wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: if m.is_some() {
                            ms_store
                        } else {
                            wgpu::StoreOp::Store
                        },
                    },
                })];
                if let Some(d) = d {
                    let fresh = d.clear_motion;
                    for (v, clear) in [
                        (&d.targets.motion_view, wgpu::Color::TRANSPARENT),
                        (&d.targets.zcopy_view, wgpu::Color::WHITE),
                    ] {
                        colors.push(Some(wgpu::RenderPassColorAttachment {
                            view: v,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: if fresh {
                                    wgpu::LoadOp::Clear(clear)
                                } else {
                                    wgpu::LoadOp::Load
                                },
                                store: wgpu::StoreOp::Store,
                            },
                        }));
                    }
                } else if let Some((_, v)) = self.motion_attachment(rt_pass) {
                    let (mv, mr) = match m.and_then(|m| m.motion.as_ref()) {
                        Some(mm) => (mm, Some(v)),
                        None => (v, None),
                    };
                    colors.push(Some(wgpu::RenderPassColorAttachment {
                        view: mv,
                        depth_slice: None,
                        resolve_target: mr,
                        ops: wgpu::Operations {
                            load: if rt_pass && self.rt_clear_gbuffer {
                                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                            } else {
                                wgpu::LoadOp::Load
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    }));
                } else if gbuffer == GBuffer::Surfaces {
                    colors.push(None);
                }
                // The G-buffer while the world view draws: after the other targets.
                colors.extend(self.gbuffer_attachments(gbuffer));
                perf::count(perf::Counter::RenderPasses, 1);
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("ffp"),
                    color_attachments: &colors,
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth,
                        depth_ops: Some(wgpu::Operations {
                            load: if fresh_depth {
                                wgpu::LoadOp::Clear(1.0)
                            } else {
                                wgpu::LoadOp::Load
                            },
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                if seed && let Some(m) = m {
                    pass.set_pipeline(&self.seed_pipelines[&samples]);
                    pass.set_bind_group(0, &m.seed_target, &[]);
                    pass.draw(0..3, 0..1);
                }
                pass.set_bind_group(0, self.main_bg.as_ref(), &[]);
                let dlss_bg = d.and(self.dlss_pipes.as_ref()).and_then(|p| p.bg.as_ref());
                if let Some(bg) = dlss_bg {
                    pass.set_bind_group(2, bg, &[]);
                }
                let mut cur_key: Option<PipeKey> = None;
                let mut cur_tex: Option<TexKey> = None;
                let mut cur_sc: Option<[u32; 4]> = None;
                // The fast path's state in the pass: its pipeline, textures and geometry (`None` while the exact
                // path's bind groups are set).
                let mut cur_fast: Option<(FastKey, FastTexKey, FastSrc)> = None;
                while i < seg.cmds.len() {
                    let c = seg.cmds[i];
                    i += 1;
                    let (key, tex, sc) = match c {
                        Cmd::Break(next) => {
                            layer = next;
                            break;
                        }
                        // Carried out by the outer loop, after this pass.
                        Cmd::RtBegin | Cmd::RtEnd => {
                            i -= 1;
                            break;
                        }
                        Cmd::SceneRect(r) => {
                            pass_rect = Some(union_rect(pass_rect, r));
                            continue;
                        }
                        Cmd::Fast {
                            key,
                            tex,
                            scissor,
                            first,
                            count,
                            src,
                            rec,
                        } => {
                            let Some(f) = self.fast.as_ref() else {
                                continue;
                            };
                            // The vertices, previous positions (DLSS) and indices of the draw's geometry.
                            let (vb, pb, ib) = match (src, f.world.as_ref()) {
                                (FastSrc::Frame, _) => {
                                    (&f.frame_vertices, &f.frame_prev, &f.frame_indices)
                                }
                                (FastSrc::Level, Some(w)) => (&w.vertices, &w.prev, &w.indices),
                                (FastSrc::LevelList, Some(w)) => {
                                    (&w.vertices, &w.prev, &f.dyn_indices)
                                }
                                (_, None) => continue,
                            };
                            let was = cur_fast;
                            if was.is_none() {
                                // From the exact path's bind groups to the fast path's.
                                pass.set_bind_group(0, f.bg.as_ref(), &[]);
                                cur_key = None;
                                cur_tex = None;
                            }
                            if was.map(|c| c.0) != Some(key) {
                                pass.set_pipeline(&f.pipelines[&(key, samples)]);
                            }
                            if was.map(|c| c.1) != Some(tex) {
                                pass.set_bind_group(1, &f.tex_bgs[&tex], &[]);
                            }
                            if was.map(|c| c.2) != Some(src) {
                                pass.set_vertex_buffer(0, vb.slice(..));
                                pass.set_vertex_buffer(1, pb.slice(..));
                                pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                            }
                            cur_fast = Some((key, tex, src));
                            if cur_sc != Some(scissor) {
                                pass.set_scissor_rect(
                                    scissor[0], scissor[1], scissor[2], scissor[3],
                                );
                                cur_sc = Some(scissor);
                            }
                            drew = true;
                            pass.draw_indexed(first..first + count, 0, rec..rec + 1);
                            continue;
                        }
                        Cmd::Draw {
                            key, tex, scissor, ..
                        } => (key, tex, scissor),
                        Cmd::Clear { key, scissor, .. } => (
                            key,
                            ([0; MAX_ACTIVE_STAGES], [0; MAX_ACTIVE_STAGES]),
                            scissor,
                        ),
                    };
                    if cur_fast.take().is_some() {
                        // Back from the fast path: the exact path's bind groups again.
                        pass.set_bind_group(0, self.main_bg.as_ref(), &[]);
                        if let Some(bg) = dlss_bg {
                            pass.set_bind_group(2, bg, &[]);
                        }
                    }
                    if cur_key != Some(key) {
                        pass.set_pipeline(&self.pipelines[&(key, samples)]);
                        cur_key = Some(key);
                    }
                    if cur_tex != Some(tex) {
                        pass.set_bind_group(1, &self.tex_bgs[&tex], &[]);
                        cur_tex = Some(tex);
                    }
                    if cur_sc != Some(sc) {
                        pass.set_scissor_rect(sc[0], sc[1], sc[2], sc[3]);
                        cur_sc = Some(sc);
                    }
                    match c {
                        Cmd::Draw { first, count, .. } => {
                            drew = true;
                            pass.draw(first * 3..(first + count) * 3, 0..1)
                        }
                        Cmd::Clear { slot, .. } => pass.draw(0..3, slot..slot + 1),
                        Cmd::Break(_)
                        | Cmd::SceneRect(_)
                        | Cmd::Fast { .. }
                        | Cmd::RtBegin
                        | Cmd::RtEnd => {}
                    }
                }
            }
            crate::marks::mark(
                &mut enc,
                if gbuffer != GBuffer::None {
                    "world"
                } else if scene_pass {
                    "after tracing"
                } else {
                    "interface"
                },
            );
            // A single-sampled pass changed the back buffer under the multisampled scene colour.
            if msaa && !ms {
                self.msaa_stale = true;
            }
            self.gbuffer_drawn(gbuffer);
            // A seeded pass resolved into the spare back buffer: it is the back buffer now.
            if seed && let Some(m) = self.msaa.as_mut() {
                std::mem::swap(&mut self.target, &mut m.spare);
                std::mem::swap(&mut self.target_view, &mut m.spare_view);
                std::mem::swap(&mut m.seed_target, &mut m.seed_spare);
            }
            if dlss_pass && let Some(st) = self.dlss.as_mut() {
                st.clear_motion = false;
                st.pending |= drew;
                if let Some(r) = pass_rect {
                    st.rect = Some(union_rect(st.rect, r));
                }
            }
            // The scene layer ends: DLSS makes the scene image before the UI layer draws over it.
            if dlss_pass && layer == Layer::Ui {
                enc = self.dlss_evaluate(enc);
            }
        }
        self.submit(enc);
        #[cfg(feature = "raytracing")]
        if let Some(scope) = scope
            && let Some(e) = block_on(scope.pop())
        {
            self.rt_error
                .get_or_insert_with(|| format!("the traced world was rejected: {e}"));
        }
        self.seg.tris.clear();
        self.seg.motion.clear();
        self.seg.params.clear();
        self.seg.fast_recs.clear();
        self.seg.fast_idx.clear();
        self.seg.fast_tris = 0;
        self.seg.fast_verts.clear();
        self.seg.fast_prev.clear();
        self.seg.fast_fidx.clear();
        self.seg.sil_verts.clear();
        let mut sil_jobs = sil_jobs;
        if self.seg.sil_jobs.is_empty() {
            sil_jobs.clear();
            self.seg.sil_jobs = sil_jobs;
        }
        // The command list and the texture set go back to the next segment, emptied (kept, not made anew).
        let (mut cmds, mut used) = (seg.cmds, seg.used);
        if self.seg.cmds.is_empty() {
            cmds.clear();
            self.seg.cmds = cmds;
        }
        if self.seg.used.is_empty() {
            used.clear();
            self.seg.used = used;
        }
    }

    /// The size of the scene colour the world view draws into: DLSS's render size, else the back buffer's.
    fn scene_size(&self) -> (u32, u32) {
        self.dlss
            .as_ref()
            .map_or((self.width, self.height), |d| d.targets.render)
    }

    /// Ray tracing's [`Cmd::RtBegin`] carried out: the targets for the scene's size (made at the first frame and at a
    /// size change), the following passes hold the G-buffer and the first of them clears it.
    fn rt_begin_targets(&mut self) {
        #[cfg(feature = "raytracing")]
        {
            let size = self.scene_size();
            if let Some(rt) = self.rt.as_mut() {
                rt.ensure_targets(&self.device, size, self.rt_step);
                if self.dlss.is_none() && self.motion.is_none() && self.rt_motion.is_none() {
                    self.rt_motion = Some(Targets::motion(&self.device, size.0, size.1));
                }
                self.rt_in_world = true;
                self.rt_clear_gbuffer = true;
            }
        }
    }

    /// The G-buffer views of the current frame (`None` without ray tracing).
    fn rt_gbuffer_views(&self) -> Option<[&wgpu::TextureView; 4]> {
        #[cfg(feature = "raytracing")]
        {
            self.rt
                .as_ref()
                .and_then(|r| r.gbuffer())
                .map(|g| g.views())
        }
        #[cfg(not(feature = "raytracing"))]
        {
            None
        }
    }

    /// The ray-tracing part of a fast draw's record: the geometry's origin relative to the eye (the level geometry's;
    /// this frame's geometry is relative to the eye already) and the G-buffer word of the surface it shows. Zeros while
    /// the world view is not being traced.
    fn rt_record(&self, level: bool) -> ([f32; 3], u32) {
        if !self.rt_open {
            return ([0.0; 3], 0);
        }
        #[cfg(feature = "raytracing")]
        {
            let eye = self.rt_frame.eye;
            let off = match self.fast.as_ref().and_then(|f| f.world.as_ref()) {
                Some(w) if level => std::array::from_fn(|k| (w.origin[k] - eye[k]) as f32),
                _ => [0.0; 3],
            };
            (off, self.rt_surface.word())
        }
        #[cfg(not(feature = "raytracing"))]
        {
            let _ = level;
            ([0.0; 3], 0)
        }
    }

    /// Ray tracing's [`Cmd::RtEnd`] carried out: the scene for rays, the
    /// trace, the denoiser and the composite over the scene colour, in `enc` after the world view's passes.
    #[cfg(feature = "raytracing")]
    fn rt_encode(&mut self, enc: &mut wgpu::CommandEncoder) {
        let Some(mut rt) = self.rt.take() else {
            return;
        };
        let mut frame = std::mem::take(&mut self.rt_frame);
        {
            let world =
                self.fast
                    .as_ref()
                    .and_then(|f| f.world.as_ref())
                    .map(|w| crate::rt::WorldSource {
                        id: w.id,
                        origin: w.origin,
                        positions: &w.prev,
                        vertex_count: (w.prev.size() / 12) as u32,
                        first: &w.first,
                        indices: &w.cpu_indices,
                    });
            let splat = frame
                .splat
                .and_then(|id| self.textures.get(&id))
                .map_or(&self.dummy_view, |t| &t.view);
            let (view, size) = match &self.dlss {
                Some(d) => (&d.targets.color_view, d.targets.render),
                None => (&self.target_view, (self.width, self.height)),
            };
            let motion = match &self.dlss {
                Some(d) => &d.targets.motion_view,
                None => {
                    let Some((_, view)) = self.motion_attachment(true) else {
                        self.rt_error = Some("missing motion target for ray tracing".into());
                        return;
                    };
                    view
                }
            };
            let mut timer = self.gpu_timer.borrow_mut();
            rt.encode(
                &self.device,
                &self.queue,
                enc,
                &frame,
                self.rt_step,
                self.options.rt_debug,
                world,
                splat,
                crate::rt::SceneTarget {
                    timing: timer.as_mut().map(GpuTimer::rt_timer).unwrap_or_default(),
                    jitter: self
                        .dlss_jitter_now()
                        .or(self.options.jitter)
                        .unwrap_or_default(),
                    motion,
                    textures: &self.textures,
                    view,
                    size,
                },
            );
        }
        frame.clear();
        self.rt_frame = frame;
        self.rt = Some(rt);
    }

    #[cfg(feature = "raytracing")]
    fn copy_scene_colour(&self, from: &wgpu::Texture, to: &wgpu::Texture) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_texture(from.as_image_copy(), to.as_image_copy(), from.size());
        self.submit(enc);
    }

    /// Ray tracing failed on this device: it is turned off for
    /// the rest of the session and every resource of it released (the frame goes on as with Off); the reason is
    /// logged.
    #[cfg(feature = "raytracing")]
    fn rt_fail(&mut self, why: &str) {
        log::error!("vtm-render: ray tracing turned off: {why}");
        self.rt = None;
        self.rt_frame = Default::default();
        self.rt_motion = None;
        self.rt_backup = None;
        self.rt_capable = false;
        self.rt_reason = Some(why.to_string());
        self.rt_step = RayTracing::OFF;
        self.rt_open = false;
        self.rt_in_world = false;
        self.rt_surface = RtSurface::None;
        self.drop_traced_surfaces();
        let samples = if self.dlss.is_some() || self.scaled_world() {
            1
        } else {
            clamp_samples(self.aa.samples(), &self.aa_counts)
        };
        if samples != self.samples {
            self.samples = samples;
            self.make_msaa();
        }
    }

    /// The fast path's GPU objects, made when they are not there yet.
    fn fast_gpu(&mut self) -> &mut FastGpu {
        self.fast
            .get_or_insert_with(|| FastGpu::new(&self.device, &self.bgl_tex))
    }

    /// Draws the silhouettes `jobs` (vertices from the silhouette buffer, written by the caller) into the atlas in one
    /// render pass, [`SIL_COLUMNS`] slots per row, then copies each slot into its shadow texture (`fast path`
    /// §7). More silhouettes than the atlas holds take further passes. A job whose texture is gone is left out.
    fn encode_silhouettes(&mut self, enc: &mut wgpu::CommandEncoder, jobs: &[SilJob]) {
        let side = crate::world3d::shadow::IMAGE_SIDE as u32;
        let max_rows = (self.device.limits().max_texture_dimension_2d / side).max(1);
        let rows = (jobs.len() as u32).div_ceil(SIL_COLUMNS);
        let vbytes = (self.seg.sil_verts.len() * 4) as u64;
        let device = self.device.clone();
        let module_missing = self.fast.as_ref().is_none_or(|f| f.sil.is_none());
        if module_missing {
            let f = self.fast_gpu();
            let sil = SilGpu::new(&device, &f.module, side);
            f.sil = Some(sil);
        }
        let Some(sil) = self.fast.as_mut().and_then(|f| f.sil.as_mut()) else {
            return;
        };
        let rows = sil.ensure(&device, rows, max_rows, vbytes);
        let Some(sil) = self.fast.as_ref().and_then(|f| f.sil.as_ref()) else {
            return;
        };
        if !self.seg.sil_verts.is_empty() {
            self.write_buf(&sil.vertices, 0, words_to_bytes(&self.seg.sil_verts));
        }
        let per_pass = (rows * SIL_COLUMNS) as usize;
        for chunk in jobs.chunks(per_pass) {
            perf::count(perf::Counter::RenderPasses, 1);
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("silhouettes"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &sil.atlas_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                pass.set_pipeline(&sil.pipeline);
                pass.set_vertex_buffer(0, sil.vertices.slice(..));
                for (k, j) in chunk.iter().enumerate() {
                    if j.count == 0 {
                        continue;
                    }
                    let (x, y) = (k as u32 % SIL_COLUMNS * side, k as u32 / SIL_COLUMNS * side);
                    pass.set_viewport(x as f32, y as f32, side as f32, side as f32, 0.0, 1.0);
                    pass.set_scissor_rect(x, y, side, side);
                    pass.draw(j.first..j.first + j.count, 0..1);
                }
            }
            for (k, j) in chunk.iter().enumerate() {
                let Some(t) = self.textures.get(&j.id) else {
                    continue;
                };
                let (x, y) = (k as u32 % SIL_COLUMNS * side, k as u32 / SIL_COLUMNS * side);
                enc.copy_texture_to_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &sil.atlas,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x, y, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::TexelCopyTextureInfo {
                        texture: &t.texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::Extent3d {
                        width: side,
                        height: side,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
    }

    /// The fast pipeline of `key` at `samples` samples (made at first use).
    fn fast_pipeline(&mut self, key: FastKey, samples: u32) {
        let motion = self.motion.is_some();
        if let Some(f) = self.fast.as_mut() {
            f.ensure_pipeline(
                &self.device,
                key,
                samples,
                motion,
                TargetFormats {
                    color: TARGET_FORMAT,
                    depth: DEPTH_FORMAT,
                    motion: MOTION_FORMAT,
                    zcopy: ZCOPY_FORMAT,
                },
            );
        }
    }

    /// The fast path's texture bind group of `key` (made at first use; textures that are gone read as the dummy).
    fn fast_tex_bind_group(&mut self, key: FastTexKey) {
        let Some(f) = self.fast.as_ref() else {
            return;
        };
        if f.tex_bgs.contains_key(&key) {
            return;
        }
        let (ids, samp) = key;
        let view = |id: &TextureId| {
            self.textures
                .get(id)
                .map(|t| &t.view)
                .unwrap_or(&self.dummy_view)
        };
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fast textures"),
            layout: &self.bgl_tex,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view(&ids[0])),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(view(&ids[1])),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&f.samplers[usize::from(samp[0])]),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&f.samplers[usize::from(samp[1])]),
                },
            ],
        });
        if let Some(f) = self.fast.as_mut() {
            f.tex_bgs.insert(key, bg);
        }
    }

    /// Grows the motion-record buffer of DLSS to the segment's records and makes its bind group anew when needed.
    fn ensure_motion_capacity(&mut self) {
        let need = ((self.seg.motion.len() * 4) as u64).max(MOTION_WORDS as u64 * 4);
        let Some(p) = self.dlss_pipes.as_mut() else {
            return;
        };
        if need > p.motion_buf.size() {
            p.motion_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("dlss motion records"),
                size: need.next_power_of_two(),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            p.bg = None;
        }
        if p.bg.is_none() {
            p.bg = Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("dlss"),
                layout: &p.bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: p.motion_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: p.globals_buf.as_entire_binding(),
                    },
                ],
            }));
        }
    }

    fn texture_used(&self, id: TextureId) -> bool {
        self.seg.used.contains(&id)
    }

    fn read_texture(&mut self, tex: &wgpu::Texture) -> Result<RgbImage, DeviceError> {
        self.read_texture_sized(tex, self.width, self.height)
    }

    /// The `w` × `h` corner of level 0 of `tex` as RGB.
    fn read_texture_sized(
        &mut self,
        tex: &wgpu::Texture,
        w: u32,
        h: u32,
    ) -> Result<RgbImage, DeviceError> {
        let row = (w * 4).div_ceil(256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read-back"),
            size: u64::from(row) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.submit(enc);
        let (tx, rx) = mpsc::channel();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| DeviceError::Readback(e.to_string()))?;
        rx.recv()
            .map_err(|e| DeviceError::Readback(e.to_string()))?
            .map_err(|e| DeviceError::Readback(e.to_string()))?;
        let data = buf
            .slice(..)
            .get_mapped_range()
            .map_err(|e| DeviceError::Readback(format!("{e:?}")))?;
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h as usize {
            let r = &data[y * row as usize..y * row as usize + (w * 4) as usize];
            for px in r.chunks_exact(4) {
                rgb.extend_from_slice(&px[..3]);
            }
        }
        drop(data);
        buf.unmap();
        Ok(RgbImage {
            width: w,
            height: h,
            rgb,
        })
    }

    /// Takes `o` as the output overlay: its image uploaded (a texture made anew when the size changes), its place kept.
    fn put_overlay(&mut self, o: &OutputOverlay) {
        let (w, h) = (o.width, o.height);
        if w == 0 || h == 0 || o.rgba.len() != (w as usize) * (h as usize) * 4 {
            self.overlay = None;
            return;
        }
        let device = &self.device;
        let ov = self.overlay.get_or_insert_with(|| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("output overlay"),
                source: wgpu::ShaderSource::Wgsl(overlay_source().into()),
            });
            let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("output overlay"),
                entries: &[
                    texture_entry(0),
                    uniform_entry(1, wgpu::ShaderStages::FRAGMENT),
                ],
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("output overlay"),
                bind_group_layouts: &[Some(&bgl)],
                immediate_size: 0,
            });
            let globals = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("output overlay"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            OverlayGpu {
                module,
                bgl,
                layout,
                pipelines: HashMap::new(),
                globals,
                image: None,
                pos: (0, 0),
            }
        });
        if ov.image.as_ref().is_none_or(|(_, _, size)| *size != (w, h)) {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("output overlay"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let v = t.create_view(&Default::default());
            ov.image = Some((t, v, (w, h)));
        }
        let (t, _, _) = ov.image.as_ref().expect("overlay image");
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: t,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &o.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        ov.pos = (o.x, o.y);
    }

    /// Makes ready the drawing of the output overlay, if one is set, over a target of `format` and `size` pixels
    /// (with premultiplied alpha): its pipeline, position and bind group, and the scissor of its part inside the
    /// target. `None`: no overlay, or none of it inside.
    fn prepare_overlay(
        &mut self,
        format: wgpu::TextureFormat,
        size: (u32, u32),
    ) -> Option<(wgpu::BindGroup, [u32; 4])> {
        let ov = self.overlay.as_mut()?;
        let (_, img_view, (w, h)) = ov.image.as_ref()?;
        let (w, h) = (*w, *h);
        // The part of the overlay inside the surface; nothing to draw when it lies outside.
        let (x0, y0) = ov.pos;
        if x0 >= size.0 || y0 >= size.1 {
            return None;
        }
        let (sw, sh) = (w.min(size.0 - x0), h.min(size.1 - y0));
        if !ov.pipelines.contains_key(&format) {
            let blend = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            };
            let p = self
                .device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("output overlay"),
                    layout: Some(&ov.layout),
                    vertex: wgpu::VertexState {
                        module: &ov.module,
                        entry_point: Some("vs_overlay"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &ov.module,
                        entry_point: Some("fs_overlay"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend: Some(wgpu::BlendState {
                                color: blend,
                                alpha: blend,
                            }),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                });
            ov.pipelines.insert(format, p);
        }
        self.queue.write_buffer(
            &ov.globals,
            0,
            f32s_to_bytes(&[x0 as f32, y0 as f32, w as f32, h as f32]),
        );
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("output overlay"),
            layout: &ov.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(img_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: ov.globals.as_entire_binding(),
                },
            ],
        });
        Some((bg, [x0, y0, sw, sh]))
    }

    /// Runs the gamma post-pass from the back buffer into `view` (`format`), onto its rectangle `rect`
    /// (`[x, y, width, height]`; the rest of `view` is black), and with `overlay` (the size of `view`) the output
    /// overlay over it in the same render pass (performance phase 5f).
    fn run_post(
        &mut self,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        rect: [u32; 4],
        overlay: Option<(u32, u32)>,
    ) {
        let overlay = overlay.and_then(|size| self.prepare_overlay(format, size));
        let [x, y, w, h] = rect.map(|v| v as f32);
        self.write_buf(
            &self.post_globals_buf,
            0,
            f32s_to_bytes(&[
                self.width as f32,
                self.height as f32,
                x,
                y,
                w.max(1.0),
                h.max(1.0),
                0.0,
                0.0,
            ]),
        );
        self.post_pipeline(format);
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post"),
            layout: &self.bgl_post,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&self.target_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.ramp_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.post_globals_buf.as_entire_binding(),
                },
            ],
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            perf::count(perf::Counter::RenderPasses, 1);
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gamma post-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.post_pipelines[&format]);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..3, 0..1);
            if let (Some((obg, [x, y, w, h])), Some(ov)) = (&overlay, &self.overlay) {
                pass.set_pipeline(&ov.pipelines[&format]);
                pass.set_bind_group(0, obg, &[]);
                pass.set_scissor_rect(*x, *y, *w, *h);
                pass.draw(0..3, 0..1);
            }
        }
        self.submit(enc);
    }
}

pub(crate) fn new_instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}

/// The instance of a device: with [`DeviceOptions::dlss`] in a build with the DLSS SDK, a Vulkan-only instance with the
/// instance extensions NGX asks for (`dlss` §2: Vulkan is preferred so that DLSS can run, Windows
/// included); otherwise (and when that instance cannot be made) the usual one. `Ok` when it is the NGX instance, else
/// why not.
fn make_instance(options: &DeviceOptions) -> (wgpu::Instance, Result<(), String>) {
    #[cfg(vtm_dlss)]
    if options.dlss {
        return match crate::ngx::vulkan_instance() {
            Ok(i) => (i, Ok(())),
            Err(e) => (new_instance(), Err(e)),
        };
    }
    let why = if cfg!(target_os = "macos") {
        "DLSS is not built for macOS"
    } else {
        "this build has no DLSS SDK"
    };
    // Ray tracing: on Windows the engine prefers Vulkan when a Vulkan adapter has ray
    // queries (the usual instance may give DX12 there); elsewhere the usual instance already picks Vulkan.
    #[cfg(all(feature = "raytracing", windows))]
    if options.ray_tracing {
        let vk = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapters = block_on(vk.enumerate_adapters(wgpu::Backends::VULKAN));
        if adapters
            .iter()
            .any(|a| crate::rt::adapter_supports(a).is_ok())
        {
            return (vk, Err(why.to_string()));
        }
    }
    let _ = options;
    (new_instance(), Err(why.to_string()))
}

impl RenderDevice for WgpuDevice {
    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn resize(&mut self, w: u32, h: u32) -> Result<(), DeviceError> {
        self.resize_back_buffer(w, h)
    }

    fn create_texture(&mut self, id: TextureId, desc: TextureDesc) -> Result<(), DeviceError> {
        let _setup = perf::scope(perf::Step::DeviceSetup);
        if desc.width == 0 || desc.height == 0 {
            return Err(DeviceError::Invalid(format!("texture {id}: zero size")));
        }
        let max_levels = 32 - desc.width.max(desc.height).leading_zeros();
        let levels = desc.levels.clamp(1, max_levels);
        if self.texture_used(id) {
            self.flush();
        }
        #[cfg(feature = "raytracing")]
        if let Some(rt) = self.rt.as_mut() {
            rt.invalidate_image(id);
        }
        // A silhouette waiting for the texture this one replaces is not drawn.
        self.seg.sil_jobs.retain(|j| j.id != id);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("texture"),
            size: wgpu::Extent3d {
                width: desc.width,
                height: desc.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: if self.rt_capable {
                TEXTURE_USAGE | wgpu::TextureUsages::COPY_SRC
            } else {
                TEXTURE_USAGE
            },
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        self.tex_bgs.retain(|k, _| !k.0.contains(&id));
        if let Some(f) = self.fast.as_mut() {
            f.tex_bgs.retain(|k, _| !k.0.contains(&id));
        }
        self.textures.insert(
            id,
            Tex {
                desc: TextureDesc { levels, ..desc },
                texture,
                view,
            },
        );
        Ok(())
    }

    fn upload_texture(
        &mut self,
        id: TextureId,
        level: u32,
        rect: Rect,
        data: &[u8],
    ) -> Result<(), DeviceError> {
        let _setup = perf::scope(perf::Step::DeviceSetup);
        let Some(t) = self.textures.get(&id) else {
            return Err(DeviceError::Invalid(format!(
                "upload into unknown texture {id}"
            )));
        };
        if level >= t.desc.levels {
            return Err(DeviceError::Invalid(format!(
                "texture {id}: no level {level}"
            )));
        }
        let lw = (t.desc.width >> level).max(1);
        let lh = (t.desc.height >> level).max(1);
        if rect.w == 0 || rect.h == 0 || rect.x + rect.w > lw || rect.y + rect.h > lh {
            return Err(DeviceError::Invalid(format!(
                "texture {id}: upload rectangle outside level {level}"
            )));
        }
        let format = t.desc.format;
        if self.texture_used(id) || self.seg.sil_jobs.iter().any(|j| j.id == id) {
            // A draw recorded earlier samples the previous content; a silhouette still
            // waiting for this texture is drawn before the upload.
            self.flush();
        }
        #[cfg(feature = "raytracing")]
        if let Some(rt) = self.rt.as_mut() {
            rt.invalidate_image(id);
        }
        let mut rgba = std::mem::take(&mut self.texel_scratch);
        expand_texels_into(format, data, rect.w, rect.h, &mut rgba);
        let t = &self.textures[&id];
        self.write_tex(
            wgpu::TexelCopyTextureInfo {
                texture: &t.texture,
                mip_level: level,
                origin: wgpu::Origin3d {
                    x: rect.x,
                    y: rect.y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(rect.w * 4),
                rows_per_image: Some(rect.h),
            },
            wgpu::Extent3d {
                width: rect.w,
                height: rect.h,
                depth_or_array_layers: 1,
            },
        );
        self.texel_scratch = rgba;
        Ok(())
    }

    fn release_texture(&mut self, id: TextureId) {
        if self.texture_used(id) {
            self.flush();
        }
        self.seg.sil_jobs.retain(|j| j.id != id);
        #[cfg(feature = "raytracing")]
        if let Some(rt) = self.rt.as_mut() {
            rt.invalidate_image(id);
        }
        self.textures.remove(&id);
        self.tex_bgs.retain(|k, _| !k.0.contains(&id));
        if let Some(f) = self.fast.as_mut() {
            f.tex_bgs.retain(|k, _| !k.0.contains(&id));
        }
        for b in &mut self.bound {
            if *b == Some(id) {
                *b = None;
            }
        }
    }

    fn set_texture(&mut self, stage: usize, id: Option<TextureId>) {
        if let Some(b) = self.bound.get_mut(stage) {
            *b = id;
        }
    }

    fn set_render_state(&mut self, state: RenderState) {
        self.state.apply(state);
    }

    fn set_stage_state(&mut self, stage: usize, state: StageState) {
        if let Some(s) = self.state.stages.get_mut(stage) {
            s.apply(state);
        }
    }

    fn set_viewport(&mut self, viewport: Viewport) {
        self.state.viewport = viewport;
    }

    fn clear(
        &mut self,
        rects: Option<&[ClearRect]>,
        flags: ClearFlags,
        color: Argb,
        z: f32,
        _stencil: u32,
    ) {
        let _setup = perf::scope(perf::Step::DeviceSetup);
        if !flags.target && !flags.zbuffer {
            return;
        }
        let Some(vp) = self.viewport_rect() else {
            return;
        };
        // The first world clear always clears depth. When it leaves colour intact, preserve
        // the starting pixels separately from the submission that may fail validation.
        #[cfg(feature = "raytracing")]
        if self.rt_open && flags.zbuffer {
            if flags.target {
                self.rt_backup = None;
            } else {
                let colour = self
                    .dlss
                    .as_ref()
                    .map_or(&self.target, |d| &d.targets.color);
                let backup = self
                    .rt_backup
                    .get_or_insert_with(|| {
                        Targets::texture(
                            &self.device,
                            colour.width(),
                            colour.height(),
                            "rt retained colour",
                            TARGET_FORMAT,
                            wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
                        )
                    })
                    .clone();
                self.copy_scene_colour(colour, &backup);
            }
        }
        let slot = (self.seg.params.len() / PARAM_WORDS) as u32;
        let mut p = [0u32; PARAM_WORDS];
        for (i, v) in color.to_rgba().iter().enumerate() {
            p[i] = v.to_bits();
        }
        p[4] = (depth16(z) as f32 / 65535.0).to_bits();
        self.seg.params.extend_from_slice(&p);
        let key = PipeKey {
            kind: Kind::Clear,
            blend: None,
            depth_cmp: CmpFunc::Always,
            depth_write: flags.zbuffer,
            color_write: flags.target,
            anisotropic: false,
            dlss: self.dlss.is_some() && self.layer == Layer::Scene,
            gbuffer: self.recorded_gbuffer(),
        };
        let (vx0, vy0, vx1, vy1) = (
            i64::from(vp[0]),
            i64::from(vp[1]),
            i64::from(vp[0] + vp[2]),
            i64::from(vp[1] + vp[3]),
        );
        // The area of the viewport, or of each rectangle within it (in order; an empty one clears nothing).
        let area = |k: usize| -> Option<[u32; 4]> {
            let Some(rs) = rects else {
                return Some(vp);
            };
            let r = rs[k];
            let x0 = i64::from(r[0]).max(vx0);
            let y0 = i64::from(r[1]).max(vy0);
            let x1 = i64::from(r[2]).min(vx1);
            let y1 = i64::from(r[3]).min(vy1);
            (x1 > x0 && y1 > y0).then_some([
                x0 as u32,
                y0 as u32,
                (x1 - x0) as u32,
                (y1 - y0) as u32,
            ])
        };
        if key.dlss {
            self.scene_rect(vp);
        }
        for k in 0..rects.map_or(1, <[ClearRect]>::len) {
            let Some(a) = area(k) else {
                continue;
            };
            let scissor = match self.dlss.as_ref().filter(|_| key.dlss) {
                // DLSS: a scene clear clears the render-size scene target.
                Some(st) => {
                    let sc = st.scale_rect(a);
                    if sc[2] == 0 || sc[3] == 0 {
                        continue;
                    }
                    sc
                }
                None => a,
            };
            self.push_cmd(Cmd::Clear { key, scissor, slot });
        }
    }

    fn draw(&mut self, call: &DrawCall<'_>) {
        let _setup = perf::scope(perf::Step::DeviceSetup);
        perf::count(perf::Counter::Draws, 1);
        let Some((active, scissor)) = self.draw_checks(call) else {
            return;
        };
        let has_prev = std::mem::take(&mut self.motion_set);
        // The kept positions of `set_motion` are lent to the draw (and put back for the next refill).
        let kept = std::mem::take(&mut self.motion_prev);
        self.draw_checked(call, active, scissor, has_prev.then_some(kept.as_slice()));
        self.motion_prev = kept;
    }

    fn draw_with_motion(&mut self, call: &DrawCall<'_>, prev: &[[f32; 3]]) {
        let _setup = perf::scope(perf::Step::DeviceSetup);
        perf::count(perf::Counter::Draws, 1);
        let Some((active, scissor)) = self.draw_checks(call) else {
            // A skipped draw leaves the positions to the next draw, as `set_motion` before it did.
            self.set_motion(Some(prev));
            return;
        };
        // Read where they are, no copy; as `set_motion`, only while DLSS is on.
        self.motion_set = false;
        let prev = self.dlss.is_some().then_some(prev);
        self.draw_checked(call, active, scissor, prev);
    }

    fn write_back_buffer(&mut self, rect: Rect, data: &[u8]) -> Result<(), DeviceError> {
        let _setup = perf::scope(perf::Step::DeviceSetup);
        if rect.w == 0
            || rect.h == 0
            || rect.x + rect.w > self.width
            || rect.y + rect.h > self.height
        {
            return Err(DeviceError::Invalid(
                "back-buffer write outside the target".into(),
            ));
        }
        self.flush();
        let n = (rect.w * rect.h) as usize;
        let mut rgba = Vec::with_capacity(n * 4);
        for px in data.chunks_exact(4).take(n) {
            rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
        rgba.resize(n * 4, 0);
        if self.msaa.is_some() {
            self.msaa_stale = true;
        }
        self.write_tex(
            wgpu::TexelCopyTextureInfo {
                texture: &self.target,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: rect.x,
                    y: rect.y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(rect.w * 4),
                rows_per_image: Some(rect.h),
            },
            wgpu::Extent3d {
                width: rect.w,
                height: rect.h,
                depth_or_array_layers: 1,
            },
        );
        Ok(())
    }

    fn set_gamma_ramp(&mut self, ramp: &GammaRamp) {
        // The ramp acts on the display only; queued draws are unaffected by it.
        self.ramp = ramp.clone();
        self.write_ramp();
    }

    fn set_layer(&mut self, layer: Layer) {
        // A frame that announced lights and never drew them is enlarged without them.
        if layer != Layer::Scene && self.dlss.as_ref().is_some_and(|st| st.held) {
            self.flush_all();
        }
        // With anti-aliasing or DLSS on the scene and the UI layers draw into different targets.
        if (self.options.split_layers || self.msaa.is_some() || self.dlss.is_some())
            && layer != self.layer
            && !self.seg.cmds.is_empty()
        {
            self.seg.cmds.push(Cmd::Break(layer));
        }
        if layer != Layer::Scene
            && let Some(st) = self.dlss.as_mut()
        {
            st.recorded = None;
        }
        self.layer = layer;
    }

    fn set_image_quality(&mut self, settings: vtm_formats::config::ImageQuality) {
        self.configure_image(settings);
    }

    fn set_world_resolution(&mut self, size: Option<(u32, u32)>) {
        let size = size.filter(|&(w, h)| {
            w > 0 && h > 0 && w <= self.width && h <= self.height && (w, h) != self.size()
        });
        if self.world_resolution != size {
            self.flush_all();
            self.world_resolution = size;
            self.world_image = None;
            self.set_anti_alias(self.aa);
        }
    }

    fn set_fast_lighting(&mut self, enabled: bool) {
        if self.fast_lighting != enabled {
            self.flush_all();
            self.fast_lighting = enabled;
            self.atmosphere = None;
        }
    }

    fn begin_world_image(&mut self) {
        self.begin_image();
    }

    fn expect_atmosphere(&mut self, on: bool) {
        if on && self.dlss.is_some() {
            // What was asked for before this frame is carried out first, a scene among it enlarged as it is.
            self.flush_all();
        }
        let Some(st) = self.dlss.as_mut() else {
            return;
        };
        st.held = on;
        // The lit and the plain picture must not blend into each other over several frames.
        if st.lit != on {
            st.lit = on;
            st.reset = true;
        }
    }

    fn illuminate_room(
        &mut self,
        air: &crate::atmosphere::Frame,
        view: &crate::world3d::scene::WorldView,
    ) {
        self.draw_air(air, view);
    }

    fn surfaces_begin(&mut self) {
        self.open_surfaces();
    }

    fn finish_world_image(&mut self, rect: [u32; 4]) {
        self.close_surfaces();
        self.finish_image(rect);
        self.finish_surfaces(rect);
    }

    fn set_anti_alias(&mut self, aa: AntiAlias) -> u32 {
        let want = aa.samples();
        // DLSS on: the step is kept (its anisotropic filtering applies) but the scene is not multisampled.
        let samples = if self.dlss.is_some() || self.rt_step.is_on() || self.scaled_world() {
            1
        } else {
            clamp_samples(want, &self.aa_counts)
        };
        if samples != want {
            log::warn!(
                "vtm-render: anti-aliasing {}: {want} samples asked, the adapter allows {:?} with the formats in use \
                 (1 with DLSS, supersampling or ray tracing); {samples} used",
                aa.label(),
                self.aa_counts
            );
        }
        // The pending requests are carried out with the setting they were recorded with.
        self.flush();
        self.aa = aa;
        if samples != self.samples {
            self.samples = samples;
            self.make_msaa();
            log::info!(
                "vtm-render: anti-aliasing {} ({samples} samples, anisotropic filtering {})",
                aa.label(),
                if self.anisotropy() > 1 { "on" } else { "off" }
            );
        }
        samples
    }

    fn dlss_available(&self) -> bool {
        #[cfg(vtm_dlss)]
        if self.ngx.is_some() {
            return true;
        }
        false
    }

    fn set_dlss(&mut self, dlss: Dlss) -> Option<(u32, u32)> {
        let dlss = if self.dlss_available() {
            dlss
        } else {
            Dlss::OFF
        };
        if self.dlss.as_ref().map(|st| st.mode) == Some(dlss) {
            return self.dlss_render_size();
        }
        if !dlss.is_on() && self.dlss.is_none() {
            return None;
        }
        // The pending requests are carried out with the setting they were recorded with.
        self.flush_all();
        self.rt_reset_next = true;
        self.world_image = None;
        #[cfg(feature = "raytracing")]
        {
            self.rt_motion = None;
            self.rt_backup = None;
        }
        if !dlss.is_on() || !self.make_dlss(dlss) {
            self.drop_dlss();
            // The anti-aliasing step's sample count again (1 while ray tracing is on, `raytracing`
            // §8.10).
            let samples = if self.rt_step.is_on() || self.scaled_world() {
                1
            } else {
                clamp_samples(self.aa.samples(), &self.aa_counts)
            };
            if samples != self.samples {
                self.samples = samples;
                self.make_msaa();
            }
            return None;
        }
        self.dlss_render_size()
    }

    fn dlss_mode(&self) -> Dlss {
        self.dlss.as_ref().map_or(Dlss::OFF, |st| st.mode)
    }

    fn dlss_input_size(&self) -> Option<(u32, u32)> {
        self.dlss_render_size()
    }

    fn motion_wanted(&self) -> bool {
        self.dlss.is_some() || self.rt_step.is_on()
    }

    fn set_motion(&mut self, prev: Option<&[[f32; 3]]>) {
        // Refills the kept list (it grows to the largest draw once): the positions are borrowed only for this call and
        // the next draw takes them.
        self.motion_set = false;
        if let Some(p) = prev.filter(|_| self.dlss.is_some()) {
            self.motion_prev.clear();
            self.motion_prev.extend_from_slice(p);
            self.motion_set = true;
        }
    }

    fn dlss_reset(&mut self) {
        self.rt_reset_next = true;
        if let Some(st) = self.dlss.as_mut() {
            st.reset = true;
        }
    }

    fn rt_available(&self) -> bool {
        self.rt_capable
    }

    fn set_rt(&mut self, rt: RayTracing) -> RayTracing {
        let rt = if self.rt_capable { rt } else { RayTracing::OFF };
        if rt == self.rt_step {
            return rt;
        }
        // The pending requests are carried out with the setting they were recorded with.
        self.flush_all();
        let was = self.rt_step;
        self.rt_step = rt;
        self.rt_open = false;
        self.rt_in_world = false;
        self.rt_surface = RtSurface::None;
        #[cfg(feature = "raytracing")]
        {
            self.rt_frame = Default::default();
            if rt.is_on() {
                if let Some(gpu) = self.rt.as_mut() {
                    gpu.reset_materials();
                } else {
                    let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
                    let made = crate::rt::RtGpu::new(&self.device, TARGET_FORMAT);
                    match block_on(scope.pop()) {
                        None => self.rt = Some(made),
                        Some(e) => {
                            self.rt_step = was;
                            self.rt_fail(&format!("its pipelines could not be made: {e}"));
                            return RayTracing::OFF;
                        }
                    }
                }
            } else {
                // §1 layer 3: every ray-tracing resource is released, not skipped.
                self.rt = None;
                self.rt_motion = None;
                self.rt_backup = None;
            }
        }
        self.rt_reset_next = true;
        if !rt.is_on() {
            self.drop_traced_surfaces();
        }
        // §8.10: the scene is not multisampled while ray tracing is on (the anti-aliasing step is kept).
        let samples = if self.dlss.is_some() || rt.is_on() || self.scaled_world() {
            1
        } else {
            clamp_samples(self.aa.samples(), &self.aa_counts)
        };
        if samples != self.samples {
            self.samples = samples;
            self.make_msaa();
        }
        log::info!(
            "vtm-render: ray tracing {} (was {})",
            rt.label(),
            was.label()
        );
        rt
    }

    fn rt_mode(&self) -> RayTracing {
        self.rt_step
    }

    fn rt_world_kinds(&mut self, id: u64, kinds: &[u8]) {
        #[cfg(feature = "raytracing")]
        if let Some(rt) = self.rt.as_mut() {
            rt.set_kinds(id, kinds);
        }
        #[cfg(not(feature = "raytracing"))]
        let _ = (id, kinds);
    }

    #[cfg(feature = "raytracing")]
    fn rt_materials(
        &mut self,
        arena: &crate::world3d::arena::FrameArena,
        groups: &[crate::device::RtMaterial],
        mirrors: bool,
    ) {
        if let Some(rt) = self.rt.as_mut() {
            rt.set_materials(arena, groups, mirrors && self.rt_step.reflections());
        }
    }

    fn rt_world_begin(&mut self, frame: &RtFrame<'_>) {
        #[cfg(feature = "raytracing")]
        {
            if self.rt.is_none() || self.layer != Layer::Scene || !self.rt_step.is_on() {
                return;
            }
            // Finish unrelated draws and silhouette uploads first. A rejected world must be
            // replayable with those textures still intact.
            self.flush();
            self.rt_error = None;
            let f = &mut self.rt_frame;
            f.clear();
            f.eye = frame.eye;
            f.transform = frame.transform;
            f.shadows.extend_from_slice(
                &frame.shadows[..frame.shadows.len().min(crate::rt::MAX_SHADOWS)],
            );
            f.lights
                .extend_from_slice(&frame.lights[..frame.lights.len().min(crate::rt::MAX_LIGHTS)]);
            f.splat = frame.splat_texture;
            f.fog = frame.fog_colour;
            f.defer_occlusion = frame.defer_occlusion && self.options.rt_debug.is_none();
            f.reset = frame.reset || self.rt_reset_next;
            self.rt_reset_next = false;
            self.rt_open = true;
            self.rt_surface = RtSurface::None;
            self.push_cmd(Cmd::RtBegin);
        }
        #[cfg(not(feature = "raytracing"))]
        let _ = frame;
    }

    fn rt_surface(&mut self, surface: RtSurface) {
        if self.rt_open {
            self.rt_surface = surface;
        }
    }

    fn rt_world_end(&mut self) {
        if !self.rt_open {
            return;
        }
        self.rt_surface = RtSurface::None;
        self.push_cmd(Cmd::RtEnd);
        // The caller still owns all raster draws here. Resolve validation before the UI and
        // before DLSS consumes this view, so an unsuccessful view can be drawn again.
        self.flush();
        self.rt_open = false;
        #[cfg(feature = "raytracing")]
        if let Some(why) = self.rt_error.take() {
            if let Some(backup) = self.rt_backup.take() {
                let colour = self
                    .dlss
                    .as_ref()
                    .map_or(&self.target, |d| &d.targets.color);
                self.copy_scene_colour(&backup, colour);
            }
            if let Some(st) = self.dlss.as_mut() {
                st.pending = false;
                st.rect = None;
                st.recorded = None;
                st.clear_motion = true;
                st.reset = true;
            }
            self.rt_fail(&why);
            return;
        }
        // The layer break may have no queued commands left to trigger the evaluation. Announced lights come first.
        if self.dlss.as_ref().is_none_or(|st| !st.held) {
            self.flush_all();
        }
    }

    fn rt_reset(&mut self) {
        self.rt_reset_next = true;
        #[cfg(feature = "raytracing")]
        if let Some(rt) = self.rt.as_mut() {
            self.rt_frame = Default::default();
            rt.reset();
        }
    }

    fn fast_world(&self) -> Option<(u64, [f64; 3])> {
        let w = self.fast.as_ref()?.world.as_ref()?;
        Some((w.id, w.origin))
    }

    fn set_fast_world(
        &mut self,
        id: u64,
        origin: [f64; 3],
        vertices: &[FastVertex],
        polygon_ends: &[u32],
    ) -> bool {
        let _setup = perf::scope(perf::Step::DeviceSetup);
        if self.fast_world().is_some_and(|(held, _)| held == id) {
            return true;
        }
        // Recorded fast draws use the geometry held now.
        if self.seg.cmds.iter().any(|c| matches!(c, Cmd::Fast { .. })) {
            self.flush();
        }
        let mut words = Vec::new();
        vertex_words(vertices, &mut words);
        let (indices, first) = fan_indices(vertices, polygon_ends);
        let mk = |label, bytes: usize, usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (bytes as u64).max(4).next_multiple_of(4),
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let vbuf = mk(
            "level vertices",
            words.len() * 4,
            wgpu::BufferUsages::VERTEX,
        );
        let ibuf = mk(
            "level indices",
            indices.len() * 4,
            wgpu::BufferUsages::INDEX,
        );
        // The previous positions of DLSS: the positions (the level does not move).
        let positions: Vec<u32> = vertices
            .iter()
            .flat_map(|v| v.pos.map(f32::to_bits))
            .collect();
        // Ray tracing reads them as its level structure's input on a device that
        // can trace; otherwise the buffer is as before.
        let pbuf = mk(
            "level positions",
            positions.len() * 4,
            if self.rt_capable {
                wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::BLAS_INPUT
            } else {
                wgpu::BufferUsages::VERTEX
            },
        );
        if !words.is_empty() {
            self.write_buf(&vbuf, 0, words_to_bytes(&words));
            self.write_buf(&pbuf, 0, words_to_bytes(&positions));
        }
        if !indices.is_empty() {
            self.write_buf(&ibuf, 0, words_to_bytes(&indices));
        }
        let f = self.fast_gpu();
        f.world = Some(FastWorld {
            id,
            origin,
            vertices: vbuf,
            prev: pbuf,
            indices: ibuf,
            first,
            cpu_indices: indices,
        });
        true
    }

    fn draw_fast(&mut self, d: &FastDraw<'_>) -> bool {
        let _setup = perf::scope(perf::Step::DeviceSetup);
        if self.layer != Layer::Scene {
            return false;
        }
        // The geometry: the level's (the device must hold that one) or this frame's (indices within its vertices).
        match d.polygons {
            FastPolys::Frame {
                vertices,
                indices,
                previous,
            } => {
                if indices.len() % 3 != 0
                    || indices.iter().any(|&i| i as usize >= vertices.len())
                    || previous.is_some_and(|p| p.len() != vertices.len())
                {
                    return false;
                }
                // The fast path's objects (a frame may draw before any level geometry was set).
                self.fast_gpu();
            }
            FastPolys::Range { start, end } => {
                let Some(w) = self.fast.as_ref().and_then(|f| f.world.as_ref()) else {
                    return false;
                };
                if w.id != d.world || start > end || end as usize > w.first.len() - 1 {
                    return false;
                }
            }
            FastPolys::List(l) => {
                let Some(w) = self.fast.as_ref().and_then(|f| f.world.as_ref()) else {
                    return false;
                };
                if w.id != d.world || l.iter().any(|&p| p as usize >= w.first.len() - 1) {
                    return false;
                }
            }
        }
        let active = self.state.active_stages().min(MAX_ACTIVE_STAGES);
        let bound: [bool; MAX_ACTIVE_STAGES] = std::array::from_fn(|s| {
            s < active && self.bound[s].is_some_and(|id| self.textures.contains_key(&id))
        });
        let shown = Shown {
            gbuffer: self.recorded_gbuffer(),
            traced: self.rt_surface != RtSurface::None,
            surface: d.surface.is_some(),
        };
        let Some(key) = FastKey::of(&self.state, bound, self.dlss.is_some(), shown) else {
            return false;
        };
        perf::count(perf::Counter::Draws, 1);
        let Some(vp) = self.viewport_rect() else {
            return true;
        };
        let narrowed = match d.scissor {
            None => Some(vp),
            Some(r) => {
                let x0 = vp[0].max(r[0]);
                let y0 = vp[1].max(r[1]);
                let x1 = (vp[0] + vp[2]).min(r[0].saturating_add(r[2]));
                let y1 = (vp[1] + vp[3]).min(r[1].saturating_add(r[3]));
                (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
            }
        };
        let Some(scissor) = narrowed else {
            return true;
        };
        let dlss = self.dlss.as_ref().map(|st| DlssRec {
            scale: st.scale,
            render: st.targets.render,
            jitter: st.jitter,
            bias: dlss_mip_bias(st.targets.render.0, st.targets.output.0),
        });
        let scissor = match self.dlss.as_ref() {
            Some(st) => {
                let sc = st.scale_rect(scissor);
                if sc[2] == 0 || sc[3] == 0 {
                    return true;
                }
                sc
            }
            None => scissor,
        };
        // The draw's indices: a range of the level's index buffer, the polygons' indices copied into the segment's
        // own list, or this frame's vertices and indices appended to the segment's frame lists.
        let (first, count, src) = match d.polygons {
            FastPolys::Range { start, end } => {
                let Some(w) = self.fast.as_ref().and_then(|f| f.world.as_ref()) else {
                    return false;
                };
                let a = w.first[start as usize];
                (a, w.first[end as usize] - a, FastSrc::Level)
            }
            FastPolys::List(l) => {
                let Some(w) = self.fast.as_ref().and_then(|f| f.world.as_ref()) else {
                    return false;
                };
                let start = self.seg.fast_idx.len() as u32;
                for &p in l {
                    let r = w.first[p as usize] as usize..w.first[p as usize + 1] as usize;
                    self.seg.fast_idx.extend_from_slice(&w.cpu_indices[r]);
                }
                (
                    start,
                    self.seg.fast_idx.len() as u32 - start,
                    FastSrc::LevelList,
                )
            }
            FastPolys::Frame {
                vertices,
                indices,
                previous,
            } => {
                if indices.is_empty() {
                    return true;
                }
                let base = (self.seg.fast_verts.len() / 8) as u32;
                push_vertex_words(vertices, &mut self.seg.fast_verts);
                if key.needs_previous() {
                    // The previous positions run parallel to the vertices (zeros for draws without motion).
                    self.seg.fast_prev.resize(base as usize * 3, 0);
                    match previous {
                        // The positions' bits as they are (one copy; `f32::to_bits` of each coordinate).
                        Some(p) => {
                            self.seg
                                .fast_prev
                                .extend_from_slice(bytemuck::cast_slice::<[f32; 3], u32>(p))
                        }
                        None => self
                            .seg
                            .fast_prev
                            .extend(vertices.iter().flat_map(|v| v.pos.map(f32::to_bits))),
                    }
                }
                let start = self.seg.fast_fidx.len() as u32;
                self.seg.fast_fidx.extend(indices.iter().map(|&i| i + base));
                // Ray tracing: an opaque draw of a thing gives its triangles to the scene for rays.
                #[cfg(feature = "raytracing")]
                if key.rt == RtWrite::All
                    && let RtSurface::Thing(id) = self.rt_surface
                {
                    self.rt_frame.add_thing_vertices(id, vertices, indices);
                    if self.rt.as_ref().is_some_and(|rt| rt.has_mirrors()) {
                        self.rt_frame
                            .add_hit_vertices(id, vertices, indices, self.bound[0]);
                    }
                }
                (start, indices.len() as u32, FastSrc::Frame)
            }
        };
        if count == 0 {
            return true;
        }
        if dlss.is_some() {
            self.scene_rect(vp);
        }
        let rec = (self.seg.fast_recs.len() / REC_WORDS) as u32;
        let mut rt = self.rt_record(src != FastSrc::Frame);
        if (d.sight.actor[3] > 0. || key.gbuffer == GBuffer::Surfaces) && !self.rt_open {
            rt.0 = d.offset;
        }
        let surface = d.surface.map_or(0, |s| match key.rt {
            // Soot, chalk and stains without a kind of their own leave that of the wall under them.
            RtWrite::Blended if s == crate::surface::Surface::default() => 0,
            RtWrite::Kind | RtWrite::Blended => s.covering_code(),
            _ => s.code(),
        });
        push_record(
            &mut self.seg.fast_recs,
            &d.transform,
            d.previous.as_ref().filter(|_| key.needs_previous()),
            &self.state,
            d.uv0,
            (self.width, self.height),
            dlss.as_ref(),
            self.options.jitter,
            rt,
            surface,
            d.sight,
        );
        let aniso = self.anisotropy();
        let mut tex = ([0; MAX_ACTIVE_STAGES], [0u16; MAX_ACTIVE_STAGES]);
        for (s, &on) in bound.iter().enumerate() {
            let sk = SamplerKey::of(&self.scene_stage(s), aniso);
            if let Some(f) = self.fast.as_mut() {
                tex.1[s] = f.sampler(&self.device, sk);
            }
            if on && let Some(id) = self.bound[s] {
                tex.0[s] = id;
                self.seg.used.insert(id);
            }
        }
        let n = count / 3;
        perf::count(perf::Counter::Triangles, u64::from(n));
        self.seg.fast_tris += n as usize;

        self.push_cmd(Cmd::Fast {
            key,
            tex,
            scissor,
            first,
            count,
            src,
            rec,
        });
        if self.seg.triangles() >= SEGMENT_TRIS {
            self.flush();
        }
        true
    }

    fn draw_silhouette(&mut self, id: TextureId, tris: &[[[f64; 2]; 3]]) -> bool {
        let _setup = perf::scope(perf::Step::DeviceSetup);
        let side = crate::world3d::shadow::IMAGE_SIDE as u32;
        let Some(t) = self.textures.get(&id) else {
            return false;
        };
        if t.desc.width != side || t.desc.height != side {
            return false;
        }
        if self.texture_used(id) {
            // A draw recorded earlier samples the previous content.
            self.flush();
        }
        // A silhouette of the same texture still waiting is replaced.
        self.seg.sil_jobs.retain(|j| j.id != id);
        let first = (self.seg.sil_verts.len() / 2) as u32;
        let count = push_silhouette(tris, &mut self.seg.sil_verts);
        self.seg.sil_jobs.push(SilJob { id, first, count });
        true
    }

    fn set_output(&mut self, surface: (u32, u32), image: [u32; 4]) {
        let Some(s) = &self.surface else { return };
        if (s.config.width, s.config.height) != (surface.0.max(1), surface.1.max(1)) {
            log::info!("vtm-render: surface {}x{}", surface.0, surface.1);
            self.resize_surface(surface.0, surface.1);
        }
        self.output_rect = Some(image);
    }

    /// `vsync` §3: the surface is configured anew with the mode; the next present uses it. The same on
    /// Vulkan, Metal and the fallback backend (wgpu picks what `AutoNoVsync` means on each).
    fn set_vsync(&mut self, vsync: bool) {
        self.set_sync(if vsync { VSync::On } else { VSync::Off });
    }

    fn set_sync(&mut self, sync: VSync) {
        let Some(s) = &mut self.surface else { return };
        let mode = sync_present_mode(sync, &s.modes);
        if s.config.present_mode == mode {
            return;
        }
        s.config.present_mode = mode;
        s.configure(&self.device);
    }

    fn offers_sync(&self, sync: VSync) -> bool {
        self.surface.as_ref().is_some_and(|s| {
            matches!(sync, VSync::On | VSync::Off)
                || sync_present_mode(sync, &s.modes) != wgpu::PresentMode::Fifo
        })
    }

    fn await_picture(&mut self) {
        let Some(s) = &mut self.surface else { return };
        // Metal uses latency + 1 drawables. With only two, waiting for the
        // display can stall the next turn of the camera for another refresh.
        let latency = if cfg!(target_os = "macos") { 2 } else { 1 };
        if s.config.desired_maximum_frame_latency != latency {
            s.config.desired_maximum_frame_latency = latency;
            s.configure(&self.device);
        }
        if s.held.is_none() {
            let start = std::time::Instant::now();
            s.held = s.acquire(&self.device);
            s.waited = start.elapsed();
        }
    }

    fn draw_ui(
        &mut self,
        frame: &crate::ui2d::UiFrame,
        textures: &crate::ui2d::UiTextures,
    ) -> bool {
        self.paint_ui(frame, textures)
    }

    fn draw_outlines(&mut self, frame: &crate::outline::OutlineFrame) -> bool {
        self.paint_outlines(frame)
    }

    fn begin_ui_target(
        &mut self,
        texture: crate::ui2d::UiTexture,
        textures: &crate::ui2d::UiTextures,
        clear_argb: u32,
    ) -> bool {
        self.open_ui_target(texture, textures, clear_argb)
    }

    fn end_ui_target(&mut self) {
        self.close_ui_target();
    }

    fn ui_target_ready(&self, texture: crate::ui2d::UiTexture) -> bool {
        self.ui_texture_ready(texture)
    }

    fn set_output_overlay(&mut self, overlay: Option<&OutputOverlay>) {
        if self.surface.is_none() {
            return;
        }
        match overlay {
            Some(o) => self.put_overlay(o),
            None => self.overlay = None,
        }
    }

    fn present(&mut self) -> Result<(), DeviceError> {
        let _submit = perf::scope(perf::Step::Submit);
        self.close_ui_target();
        if self.surface.is_none() {
            // Bench mode: every frame's requests are carried out and waited for at its end (the GPU time of the
            // frame, `bench`).
            if perf::enabled() {
                self.flush_all();
                return Ok(());
            }
            if self.seg.triangles() >= SEGMENT_TRIS / 4 {
                self.flush();
            }
            return Ok(());
        }
        self.flush_all();
        let (frame, format, rect) = {
            let s = self.surface.as_mut().expect("surface");
            // The display wait: getting the next surface texture ... (outside the CPU split's
            // steps: it is the second line's wait, rev 4 §3 "Split", Q1782)
            let acquire = std::time::Instant::now();
            let got = {
                let _wait = perf::scope(perf::Step::Other);
                s.held.take().or_else(|| s.acquire(&self.device))
            };
            self.display_wait = std::mem::take(&mut s.waited) + acquire.elapsed();
            let Some(frame) = got else {
                self.end_gpu_frame();
                return Ok(());
            };
            let whole = [0, 0, s.config.width, s.config.height];
            (frame, s.config.format, self.output_rect.unwrap_or(whole))
        };
        let view = frame.texture.create_view(&Default::default());
        self.run_post(
            &view,
            format,
            rect,
            Some((frame.texture.width(), frame.texture.height())),
        );
        // ... and the present call.
        let present = std::time::Instant::now();
        {
            let _wait = perf::scope(perf::Step::Other);
            self.queue.present(frame);
        }
        self.display_wait += present.elapsed();
        self.end_gpu_frame();
        Ok(())
    }

    fn display_wait(&self) -> std::time::Duration {
        self.display_wait
    }

    fn set_gpu_timing(&mut self, on: bool) {
        let timer = self.gpu_timer.get_mut();
        if !on {
            if let Some(t) = timer.take() {
                log::debug!(
                    "vtm-render: GPU timing off ({} frames not timed for want of a free slot)",
                    t.skipped_frames()
                );
            }
            return;
        }
        if timer.is_some() || self.surface.is_none() {
            return;
        }
        if self.timestamps {
            *timer = GpuTimer::new(&self.device, &self.queue);
        }
        if timer.is_none() {
            log::info!(
                "vtm-render: the adapter has no timestamp queries; the overlay's GPU time is n/a"
            );
        }
    }

    fn gpu_times(&mut self) -> Option<GpuTimes> {
        self.gpu_timer.get_mut().as_mut().map(GpuTimer::take)
    }

    fn ask_scene(&mut self) -> bool {
        self.copy_later()
    }

    fn take_scene(&mut self) -> Option<RgbImage> {
        self.copied()
    }

    fn read_back_buffer(&mut self) -> Result<RgbImage, DeviceError> {
        self.flush_all();
        let t = self.target.clone();
        self.read_texture(&t)
    }

    fn read_gamma_view(&mut self) -> Result<RgbImage, DeviceError> {
        self.flush_all();
        if self.gamma_target.is_none() {
            let t = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("gamma view"),
                size: wgpu::Extent3d {
                    width: self.width,
                    height: self.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: TARGET_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let v = t.create_view(&Default::default());
            self.gamma_target = Some((t, v));
        }
        let (t, v) = self.gamma_target.clone().expect("gamma target");
        self.run_post(&v, TARGET_FORMAT, [0, 0, self.width, self.height], None);
        self.read_texture(&t)
    }
}

/// Runs the stage-maths self-test shader over `input` (32 words per sample, layout in `shaders/selftest.wgsl`)
/// and returns RGBA per sample. `None` when no adapter is available.
pub fn run_stage_selftest(input: &[u32]) -> Option<Result<Vec<[f32; 4]>, DeviceError>> {
    let instance = new_instance();
    let (adapter, _) = request_adapter(&instance, None, false).ok()?;
    Some(stage_selftest_on(&adapter, input))
}

fn stage_selftest_on(adapter: &wgpu::Adapter, input: &[u32]) -> Result<Vec<[f32; 4]>, DeviceError> {
    let (device, queue) = block_on(adapter.request_device(&Default::default()))
        .map_err(|e| DeviceError::RequestDevice(e.to_string()))?;
    let n = input.len() / 32;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("stage self-test"),
        source: wgpu::ShaderSource::Wgsl(crate::shaders::selftest_source().into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("stage self-test"),
        layout: None,
        module: &module,
        entry_point: Some("cs_stages"),
        compilation_options: Default::default(),
        cache: None,
    });
    let in_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (input.len() * 4).max(4) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&in_buf, 0, words_to_bytes(input));
    let out_size = (n * 16).max(16) as u64;
    let out_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: out_size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: out_size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: in_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: out_buf.as_entire_binding(),
            },
        ],
    });
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups((n as u32).div_ceil(64).max(1), 1, 1);
    }
    enc.copy_buffer_to_buffer(&out_buf, 0, &read_buf, 0, out_size);
    queue.submit([enc.finish()]);
    let (tx, rx) = mpsc::channel();
    read_buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| DeviceError::Readback(e.to_string()))?;
    rx.recv()
        .map_err(|e| DeviceError::Readback(e.to_string()))?
        .map_err(|e| DeviceError::Readback(e.to_string()))?;
    let data = read_buf
        .slice(..)
        .get_mapped_range()
        .map_err(|e| DeviceError::Readback(format!("{e:?}")))?;
    let out = (0..n)
        .map(|k| {
            std::array::from_fn(|c| {
                let o = k * 16 + c * 4;
                f32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]])
            })
        })
        .collect();
    Ok(out)
}
