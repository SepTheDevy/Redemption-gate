//! The fast path on the wgpu device: the level
//! geometry in a vertex and an index buffer made once per location, the draw state of a fast draw as the constants of a
//! pipeline made per used combination ([`FastKey`]), the per-draw values as a record ([`REC_WORDS`] words) and the
//! hardware's samplers. `wgpu_device.rs` records fast draws among the exact ones and carries them out in the same
//! render passes; this module holds what is the fast path's own.
//!
//! Performance phase G2 (m10-fast-models): a draw's geometry may also be this frame's (models, particles, marks, the
//! sky, shadows): its vertices and indices go into the segment's frame vertex and index lists ([`FastSrc::Frame`]),
//! written to the GPU once per segment. Phase G4's shadow part: [`SilGpu`] draws shadow silhouettes into an atlas in
//! one render pass and copies each into its shadow texture.

use std::collections::HashMap;

use crate::device::{
    Address, Blend, CmpFunc, Cull, FastVertex, Filter, FogMode, MAX_ACTIVE_STAGES, MipFilter,
    Shade, TextureId, ZEnable,
};
use crate::fixed_function::{FfState, StageConfig};

/// 32-bit words of a fast draw's record (`shaders/fast.wgsl` `FastRec`: two matrices and six vectors).
pub const REC_WORDS: usize = 60;

/// The G-buffer targets of ray tracing, after the colour (and DLSS's) targets: the
/// unit normal with the fog amount, the linear eye depth, the albedo and the G-buffer word (class, thing id).
pub const RT_NORMAL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub const RT_DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;
pub const RT_ALBEDO_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const RT_ID_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Uint;
pub const RT_GBUFFER_FORMATS: [wgpu::TextureFormat; 4] = [
    RT_NORMAL_FORMAT,
    RT_DEPTH_FORMAT,
    RT_ALBEDO_FORMAT,
    RT_ID_FORMAT,
];

/// How a draw in a pass with ray tracing's G-buffer writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum RtWrite {
    /// No G-buffer in the pass (ray tracing off, or a pass after the world view).
    #[default]
    None,
    /// An opaque draw of a traced surface (depth write on, no blending): the whole G-buffer.
    All,
    /// A draw of a traced surface that multiplies the colour by its texture (DESTCOLOR / ZERO): the albedo only.
    Albedo,
    /// Every other draw in such a pass: the targets are there, nothing is written to them.
    Masked,
}

impl RtWrite {
    /// The write of a draw with `blend` and depth writes `depth_write` that shows a traced surface (`traced`), in a
    /// pass with the G-buffer (`gbuffer`).
    pub fn of(
        gbuffer: bool,
        traced: bool,
        blend: Option<(Blend, Blend)>,
        depth_write: bool,
    ) -> RtWrite {
        if !gbuffer {
            RtWrite::None
        } else if traced && blend.is_none() && depth_write {
            RtWrite::All
        } else if traced && blend == Some((Blend::DestColor, Blend::Zero)) {
            RtWrite::Albedo
        } else {
            RtWrite::Masked
        }
    }

    /// The G-buffer targets of a pipeline of this write (none without a G-buffer in the pass).
    pub fn targets(self) -> Vec<Option<wgpu::ColorTargetState>> {
        let mask = |k: usize| match self {
            RtWrite::None | RtWrite::Masked => wgpu::ColorWrites::empty(),
            RtWrite::All => wgpu::ColorWrites::ALL,
            RtWrite::Albedo if k == 2 => wgpu::ColorWrites::ALL,
            RtWrite::Albedo => wgpu::ColorWrites::empty(),
        };
        if self == RtWrite::None {
            return Vec::new();
        }
        RT_GBUFFER_FORMATS
            .iter()
            .enumerate()
            .map(|(k, &format)| {
                Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: mask(k),
                })
            })
            .collect()
    }
}

/// Bytes of a vertex of the level geometry: position (12), diffuse (4), two coordinate sets (16).
pub const VERTEX_BYTES: u64 = 32;

/// The words of the level geometry's vertices ([`VERTEX_BYTES`] each: position, diffuse word, coordinate sets).
pub fn vertex_words(vertices: &[FastVertex], out: &mut Vec<u32>) {
    out.clear();
    push_vertex_words(vertices, out);
}

/// [`vertex_words`] appended to `out`.
pub fn push_vertex_words(vertices: &[FastVertex], out: &mut Vec<u32>) {
    out.reserve(vertices.len() * 8);
    for v in vertices {
        out.extend(v.pos.map(f32::to_bits));
        out.push(v.diffuse);
        out.extend(v.uv.iter().flatten().map(|c| c.to_bits()));
    }
}

/// Bytes of a previous position (DLSS, the second vertex buffer of `vs_fast_dlss`).
pub const PREV_BYTES: u64 = 12;

/// Where a fast draw's vertices and indices are: the level geometry's buffers ([`FastSrc::Level`]), the level
/// geometry's vertices with the segment's own copy of the polygons' indices ([`FastSrc::LevelList`]), or the segment's
/// frame vertices and indices ([`FastSrc::Frame`], phase G2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FastSrc {
    Level,
    LevelList,
    Frame,
}

/// The level geometry's index list: each polygon (the vertices up to its end in `ends`) fanned from its first corner,
/// and the first index of each polygon (one more entry: the end). A polygon of fewer than three corners, or with a
/// position that is not finite, has no triangles.
pub fn fan_indices(vertices: &[FastVertex], ends: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let mut idx = Vec::new();
    let mut first = Vec::with_capacity(ends.len() + 1);
    let mut start = 0u32;
    for &end in ends {
        first.push(idx.len() as u32);
        let end = end.min(vertices.len() as u32);
        let finite = (start..end).all(|i| vertices[i as usize].pos.iter().all(|c| c.is_finite()));
        if finite && end >= start + 3 {
            for i in start + 1..end - 1 {
                idx.extend_from_slice(&[start, i, i + 1]);
            }
        }
        start = end.max(start);
    }
    first.push(idx.len() as u32);
    (idx, first)
}

/// One stage of a fast pipeline: the colour and alpha operations and arguments (codes of `common.wgsl`), the
/// coordinate set it reads and whether a texture is bound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FastStage {
    pub cop: u8,
    pub c1: u8,
    pub c2: u8,
    pub aop: u8,
    pub a1: u8,
    pub a2: u8,
    pub tci: u8,
    pub tex: bool,
}

/// The draw state of a fast pipeline (everything that does not vary within it; `fast path` §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FastKey {
    pub blend: Option<(Blend, Blend)>,
    pub depth_cmp: CmpFunc,
    pub depth_write: bool,
    pub cull: Cull,
    pub zbias: u32,
    pub nstages: u8,
    pub stages: [FastStage; MAX_ACTIVE_STAGES],
    pub specular: bool,
    /// The fog's table mode code (0 vertex fog, 1 EXP, 2 EXP2, 3 LINEAR) when fog is on.
    pub fog: Option<u8>,
    /// The alpha test's function and reference when it is on.
    pub alpha: Option<(CmpFunc, u32)>,
    /// The DLSS variant (render-size scene target, motion vectors and depth copy).
    pub dlss: bool,
    /// Ray tracing's G-buffer in the pass and what the draw writes to it (`RtWrite::None` while ray tracing is off).
    pub rt: RtWrite,
}

impl FastKey {
    /// Depth-writing DLSS surfaces and opaque RT receivers use previous vertex positions.
    pub fn needs_previous(self) -> bool {
        self.dlss || self.rt == RtWrite::All
    }

    /// The key of the device's state `s` with textures bound to the stages as in `bound`, `None` when the fast shader
    /// does not cover the state: flat shading, more than [`MAX_ACTIVE_STAGES`] active stages, a stage reading a
    /// coordinate set other than 0 or 1, or a bound stage with the border address mode.
    pub fn of(
        s: &FfState,
        bound: [bool; MAX_ACTIVE_STAGES],
        dlss: bool,
        rt: (bool, bool),
    ) -> Option<FastKey> {
        if s.shade == Shade::Flat {
            return None;
        }
        let active = s.active_stages();
        if active > MAX_ACTIVE_STAGES {
            return None;
        }
        let mut stages = [FastStage::default(); MAX_ACTIVE_STAGES];
        for (k, st) in stages.iter_mut().enumerate().take(active) {
            let c = &s.stages[k];
            if c.tex_coord_index > 1
                || (bound[k] && (c.address_u == Address::Border || c.address_v == Address::Border))
            {
                return None;
            }
            *st = FastStage {
                cop: c.color_op.code() as u8,
                c1: c.color_arg1.code() as u8,
                c2: c.color_arg2.code() as u8,
                aop: c.alpha_op.code() as u8,
                a1: c.alpha_arg1.code() as u8,
                a2: c.alpha_arg2.code() as u8,
                tci: c.tex_coord_index as u8,
                tex: bound[k],
            };
        }
        let (depth_cmp, depth_write) = match s.z_enable {
            ZEnable::False => (CmpFunc::Always, false),
            ZEnable::True | ZEnable::UseW => (s.z_func, s.z_write),
        };
        Some(FastKey {
            blend: s.blend_enable.then(|| s.blend_factors()),
            depth_cmp,
            depth_write,
            cull: s.cull,
            zbias: s.z_bias,
            nstages: active as u8,
            stages,
            specular: s.specular_enable,
            fog: s.fog_enable.then_some(match s.fog_table_mode {
                FogMode::None => 0,
                FogMode::Exp => 1,
                FogMode::Exp2 => 2,
                FogMode::Linear => 3,
            }),
            alpha: s.alpha_test.then_some((s.alpha_func, s.alpha_ref)),
            dlss,
            rt: RtWrite::of(
                rt.0,
                rt.1,
                s.blend_enable.then(|| s.blend_factors()),
                depth_write,
            ),
        })
    }

    /// The pipeline-overridable constants of the key (`shaders/fast.wgsl`).
    pub fn constants(&self) -> Vec<(&'static str, f64)> {
        const NAMES: [[&str; 8]; MAX_ACTIVE_STAGES] = [
            [
                "S0_COP", "S0_C1", "S0_C2", "S0_AOP", "S0_A1", "S0_A2", "S0_TCI", "S0_TEX",
            ],
            [
                "S1_COP", "S1_C1", "S1_C2", "S1_AOP", "S1_A1", "S1_A2", "S1_TCI", "S1_TEX",
            ],
        ];
        let mut c = vec![("NSTAGES", f64::from(self.nstages))];
        for (st, names) in self.stages.iter().zip(NAMES) {
            let vals = [
                st.cop,
                st.c1,
                st.c2,
                st.aop,
                st.a1,
                st.a2,
                st.tci,
                u8::from(st.tex),
            ];
            c.extend(names.iter().zip(vals).map(|(n, v)| (*n, f64::from(v))));
        }
        c.push(("SPECULAR", f64::from(u8::from(self.specular))));
        c.push(("FOG", f64::from(u8::from(self.fog.is_some()))));
        c.push(("FOG_MODE", f64::from(self.fog.unwrap_or(0))));
        c.push(("ALPHA_TEST", f64::from(u8::from(self.alpha.is_some()))));
        let (func, reference) = self.alpha.unwrap_or((CmpFunc::Always, 0));
        c.push(("ALPHA_FUNC", f64::from(func.code())));
        c.push(("ALPHA_REF", f64::from(reference)));
        c
    }

    /// The hardware cull mode of the key's cull state. The exact path's `Cw` discards triangles that are clockwise on
    /// the y-down screen (`raster::culled`); wgpu decides the facing in framebuffer coordinates (y down), so with
    /// counter-clockwise front faces those are the back faces (`fast_tests::culling_matches_the_exact_path`).
    pub fn cull_mode(&self) -> Option<wgpu::Face> {
        match self.cull {
            Cull::None => None,
            Cull::Cw => Some(wgpu::Face::Back),
            Cull::Ccw => Some(wgpu::Face::Front),
        }
    }

    /// The hardware depth bias of the key's z-bias k: the exact path's `k · (slope + 1/65535)` towards the eye
    /// (`fixed_function::zbias_offset`) as −k units of the 16-bit depth and −k times the slope.
    pub fn depth_bias(&self) -> wgpu::DepthBiasState {
        let k = self.zbias.min(16);
        wgpu::DepthBiasState {
            constant: -(k as i32),
            slope_scale: -(k as f32),
            clamp: 0.0,
        }
    }
}

/// What a hardware sampler of a stage is made with: address modes, filters and anisotropy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SamplerKey {
    pub address_u: Address,
    pub address_v: Address,
    pub mag: Filter,
    pub min: Filter,
    pub mip: MipFilter,
    pub anisotropy: u16,
}

impl SamplerKey {
    /// Match the exact path by applying the requested anisotropy only
    /// when all three stage filters are linear.
    pub fn of(c: &StageConfig, anisotropy: u16) -> SamplerKey {
        let linear = c.mag_filter == Filter::Linear
            && c.min_filter == Filter::Linear
            && c.mip_filter == MipFilter::Linear;
        SamplerKey {
            address_u: c.address_u,
            address_v: c.address_v,
            mag: c.mag_filter,
            min: c.min_filter,
            mip: c.mip_filter,
            anisotropy: if linear { anisotropy } else { 1 },
        }
    }

    fn descriptor(&self) -> wgpu::SamplerDescriptor<'static> {
        let address = |a: Address| match a {
            Address::Wrap => wgpu::AddressMode::Repeat,
            Address::Mirror => wgpu::AddressMode::MirrorRepeat,
            Address::Clamp | Address::Border => wgpu::AddressMode::ClampToEdge,
        };
        let filter = |f: Filter| match f {
            Filter::Point => wgpu::FilterMode::Nearest,
            Filter::Linear => wgpu::FilterMode::Linear,
        };
        wgpu::SamplerDescriptor {
            label: Some("fast stage"),
            address_mode_u: address(self.address_u),
            address_mode_v: address(self.address_v),
            mag_filter: filter(self.mag),
            min_filter: filter(self.min),
            mipmap_filter: match self.mip {
                MipFilter::Linear => wgpu::MipmapFilterMode::Linear,
                MipFilter::Point | MipFilter::None => wgpu::MipmapFilterMode::Nearest,
            },
            // No mip filter: level 0 only (ffp §5.4).
            lod_max_clamp: if self.mip == MipFilter::None {
                0.0
            } else {
                32.0
            },
            anisotropy_clamp: self.anisotropy,
            ..Default::default()
        }
    }
}

/// The textures of a fast draw's stages and their samplers (indices of [`FastGpu::samplers`]).
pub type FastTexKey = ([TextureId; MAX_ACTIVE_STAGES], [u16; MAX_ACTIVE_STAGES]);

/// The level geometry the device holds.
pub struct FastWorld {
    pub id: u64,
    pub origin: [f64; 3],
    pub vertices: wgpu::Buffer,
    /// The vertices' positions again ([`PREV_BYTES`] each): their previous positions for DLSS (the level does not
    /// move).
    pub prev: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    /// The first index of each polygon, and the end.
    pub first: Vec<u32>,
    /// The index list as uploaded (a draw of polygons that are not one range copies theirs from it).
    pub cpu_indices: Vec<u32>,
}

/// The fast path's GPU objects (made the first time a level geometry is set).
pub struct FastGpu {
    pub module: wgpu::ShaderModule,
    pub bgl: wgpu::BindGroupLayout,
    pub layout: wgpu::PipelineLayout,
    pub pipelines: HashMap<(FastKey, u32), wgpu::RenderPipeline>,
    pub samplers: Vec<wgpu::Sampler>,
    pub sampler_index: HashMap<SamplerKey, u16>,
    pub tex_bgs: HashMap<FastTexKey, wgpu::BindGroup>,
    /// The draws' records of a segment, and their bind group.
    pub records: wgpu::Buffer,
    pub bg: Option<wgpu::BindGroup>,
    /// The index lists of the segment's draws whose polygons are not one range.
    pub dyn_indices: wgpu::Buffer,
    /// The segment's frame geometry (phase G2): vertices, their previous positions (DLSS) and indices.
    pub frame_vertices: wgpu::Buffer,
    pub frame_prev: wgpu::Buffer,
    pub frame_indices: wgpu::Buffer,
    pub world: Option<FastWorld>,
    /// The silhouettes' objects (made at the first silhouette).
    pub sil: Option<SilGpu>,
}

/// What a segment's fast draws need written to the GPU: bytes of records, of level index lists, of frame vertices, of
/// their previous positions and of frame indices.
#[derive(Clone, Copy, Debug, Default)]
pub struct FastSizes {
    pub records: u64,
    pub level_indices: u64,
    pub frame_vertices: u64,
    pub frame_prev: u64,
    pub frame_indices: u64,
}

fn buffer(
    device: &wgpu::Device,
    label: &str,
    size: u64,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl FastGpu {
    /// The module, bind group layout and pipeline layout (group 0 the records, group 1 the textures of `bgl_tex`).
    pub fn new(device: &wgpu::Device, bgl_tex: &wgpu::BindGroupLayout) -> FastGpu {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fast path"),
            source: wgpu::ShaderSource::Wgsl(crate::shaders::fast_source().into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fast records"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fast path"),
            bind_group_layouts: &[Some(&bgl), Some(bgl_tex)],
            immediate_size: 0,
        });
        FastGpu {
            module,
            bgl,
            layout,
            pipelines: HashMap::new(),
            samplers: Vec::new(),
            sampler_index: HashMap::new(),
            tex_bgs: HashMap::new(),
            records: buffer(
                device,
                "fast records",
                (REC_WORDS * 4 * 256) as u64,
                wgpu::BufferUsages::STORAGE,
            ),
            bg: None,
            dyn_indices: buffer(device, "fast indices", 1 << 16, wgpu::BufferUsages::INDEX),
            frame_vertices: buffer(
                device,
                "frame vertices",
                1 << 16,
                wgpu::BufferUsages::VERTEX,
            ),
            frame_prev: buffer(
                device,
                "frame previous positions",
                1 << 16,
                wgpu::BufferUsages::VERTEX,
            ),
            frame_indices: buffer(device, "frame indices", 1 << 16, wgpu::BufferUsages::INDEX),
            world: None,
            sil: None,
        }
    }

    /// The index of the sampler of `key` (made at first use).
    pub fn sampler(&mut self, device: &wgpu::Device, key: SamplerKey) -> u16 {
        if let Some(&i) = self.sampler_index.get(&key) {
            return i;
        }
        let i = self.samplers.len() as u16;
        self.samplers.push(device.create_sampler(&key.descriptor()));
        self.sampler_index.insert(key, i);
        i
    }

    /// Grows the record, index and frame buffers to the segment's sizes, the bind group made anew when the record
    /// buffer is.
    pub fn ensure_capacity(&mut self, device: &wgpu::Device, sizes: FastSizes) {
        if sizes.records > self.records.size() {
            self.records = buffer(
                device,
                "fast records",
                sizes.records.next_power_of_two(),
                wgpu::BufferUsages::STORAGE,
            );
            self.bg = None;
        }
        let grow = |b: &mut wgpu::Buffer, need: u64, label: &str, usage| {
            if need > b.size() {
                *b = buffer(device, label, need.next_power_of_two(), usage);
            }
        };
        grow(
            &mut self.dyn_indices,
            sizes.level_indices,
            "fast indices",
            wgpu::BufferUsages::INDEX,
        );
        grow(
            &mut self.frame_vertices,
            sizes.frame_vertices,
            "frame vertices",
            wgpu::BufferUsages::VERTEX,
        );
        grow(
            &mut self.frame_prev,
            sizes.frame_prev,
            "frame previous positions",
            wgpu::BufferUsages::VERTEX,
        );
        grow(
            &mut self.frame_indices,
            sizes.frame_indices,
            "frame indices",
            wgpu::BufferUsages::INDEX,
        );
        if self.bg.is_none() {
            self.bg = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fast records"),
                layout: &self.bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.records.as_entire_binding(),
                }],
            }));
        }
    }

    /// Makes the pipeline of `key` at `samples` samples when it is not there. `motion_target`: the device's own
    /// motion-vector target (a test hook) is attached to its passes.
    pub fn ensure_pipeline(
        &mut self,
        device: &wgpu::Device,
        key: FastKey,
        samples: u32,
        motion_target: bool,
        formats: TargetFormats,
    ) {
        if self.pipelines.contains_key(&(key, samples)) {
            return;
        }
        let blend = key.blend.map(|(s, d)| wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: crate::wgpu_device::blend_factor_of(s),
                dst_factor: crate::wgpu_device::blend_factor_of(d),
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::REPLACE,
        });
        // As the exact pipelines: only R, G, B are written; with DLSS the motion vector and depth copy of what writes
        // depth.
        let mut targets = vec![Some(wgpu::ColorTargetState {
            format: formats.color,
            blend,
            write_mask: wgpu::ColorWrites::COLOR,
        })];
        let writes = |m: wgpu::ColorWrites| {
            if key.depth_write && key.rt != RtWrite::Albedo {
                m
            } else {
                wgpu::ColorWrites::empty()
            }
        };
        if key.dlss {
            targets.push(Some(wgpu::ColorTargetState {
                format: formats.motion,
                blend: None,
                write_mask: writes(wgpu::ColorWrites::RED | wgpu::ColorWrites::GREEN),
            }));
            targets.push(Some(wgpu::ColorTargetState {
                format: formats.zcopy,
                blend: None,
                write_mask: writes(wgpu::ColorWrites::RED),
            }));
        } else if motion_target || key.rt != RtWrite::None {
            // Reserve location 1 throughout an RT pass, including the albedo-only and masked
            // draws. Only the surface that owns the G-buffer pixel supplies its motion.
            targets.push(Some(wgpu::ColorTargetState {
                format: formats.motion,
                blend: None,
                write_mask: if key.rt == RtWrite::All {
                    wgpu::ColorWrites::RED | wgpu::ColorWrites::GREEN
                } else {
                    wgpu::ColorWrites::empty()
                },
            }));
        }
        // Ray tracing's G-buffer after them.
        targets.extend(key.rt.targets());
        let fragment = match (key.dlss, key.rt) {
            (false, RtWrite::All) => "fs_fast_rt",
            (false, RtWrite::Albedo) => "fs_fast_rt_albedo",
            (true, RtWrite::All) => "fs_fast_dlss_rt",
            (true, RtWrite::Albedo) => "fs_fast_dlss_rt_albedo",
            (true, _) => "fs_fast_dlss",
            (false, _) => "fs_fast",
        };
        let constants = key.constants();
        let attributes = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Unorm8x4,
                offset: 12,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 16,
                shader_location: 2,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 24,
                shader_location: 3,
            },
        ];
        // DLSS: the previous positions in a second buffer (`vs_fast_dlss`).
        let prev_attr = [wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x3,
            offset: 0,
            shader_location: 4,
        }];
        let main = Some(wgpu::VertexBufferLayout {
            array_stride: VERTEX_BYTES,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        });
        let prev = Some(wgpu::VertexBufferLayout {
            array_stride: PREV_BYTES,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &prev_attr,
        });
        let buffers = [main, prev];
        let p = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fast path"),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &self.module,
                entry_point: Some(if key.needs_previous() {
                    "vs_fast_dlss"
                } else {
                    "vs_fast"
                }),
                compilation_options: Default::default(),
                buffers: if key.needs_previous() {
                    &buffers
                } else {
                    &buffers[..1]
                },
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: key.cull_mode(),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: formats.depth,
                depth_write_enabled: Some(key.depth_write),
                depth_compare: Some(crate::wgpu_device::compare_of(key.depth_cmp)),
                stencil: Default::default(),
                bias: key.depth_bias(),
            }),
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: Some(fragment),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &constants,
                    ..Default::default()
                },
                targets: &targets,
            }),
            multiview_mask: None,
            cache: None,
        });
        self.pipelines.insert((key, samples), p);
    }
}

/// The formats of the targets a fast pipeline draws into.
#[derive(Clone, Copy, Debug)]
pub struct TargetFormats {
    pub color: wgpu::TextureFormat,
    pub depth: wgpu::TextureFormat,
    pub motion: wgpu::TextureFormat,
    pub zcopy: wgpu::TextureFormat,
}

/// DLSS's part of a fast draw's record: the render size over the output size per axis, the jitter (render pixels) and
/// the texture level bias.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DlssRec {
    pub scale: [f64; 2],
    pub render: (u32, u32),
    pub jitter: [f32; 2],
    pub bias: f32,
}

/// Appends a fast draw's record (`shaders/fast.wgsl` `FastRec`) to `out`: the transform and the previous one as
/// column-major `f32` matrices, the state's texture factor and fog values, coordinate set 0's change, the back-buffer
/// size `size` and, with `dlss`, its scale, jitter and bias; without it the device's own jitter `jitter` (back-buffer
/// pixels; `DeviceOptions::jitter`).
#[allow(clippy::too_many_arguments)]
pub fn push_record(
    out: &mut Vec<u32>,
    m: &[[f64; 4]; 4],
    prev: Option<&[[f64; 4]; 4]>,
    s: &FfState,
    uv0: [f32; 3],
    size: (u32, u32),
    dlss: Option<&DlssRec>,
    jitter: Option<[f32; 2]>,
    rt: ([f32; 3], u32),
) {
    let f = |x: f32| x.to_bits();
    let mat = |out: &mut Vec<u32>, m: &[[f64; 4]; 4]| {
        for c in 0..4 {
            for row in m {
                out.push(f(row[c] as f32));
            }
        }
    };
    mat(out, m);
    mat(out, prev.unwrap_or(m));
    out.extend(s.texture_factor.to_rgba().map(f));
    let fc = s.fog_color.to_rgba();
    out.extend([
        f(fc[0]),
        f(fc[1]),
        f(fc[2]),
        f(if prev.is_some() { 1.0 } else { 0.0 }),
    ]);
    out.extend([
        f(s.fog_start),
        f(s.fog_end),
        f(s.fog_density),
        f(dlss.map_or(0.0, |d| d.bias)),
    ]);
    out.extend([f(uv0[0]), f(uv0[1]), f(uv0[2]), 0]);
    let (w, h) = (f64::from(size.0.max(1)), f64::from(size.1.max(1)));
    let (sx, sy) = dlss.map_or((1.0, 1.0), |d| (d.scale[0], d.scale[1]));
    out.extend([f(w as f32), f(h as f32), f(sx as f32), f(sy as f32)]);
    // The jitter as clip units per unit of w: 2·j / size on x, −2·j / size on y (clip space is y up).
    let jit = match (dlss, jitter) {
        (Some(d), _) => [
            2.0 * f64::from(d.jitter[0]) / f64::from(d.render.0.max(1)),
            -2.0 * f64::from(d.jitter[1]) / f64::from(d.render.1.max(1)),
        ],
        (None, Some(j)) => [2.0 * f64::from(j[0]) / w, -2.0 * f64::from(j[1]) / h],
        (None, None) => [0.0, 0.0],
    };
    out.extend([f(jit[0] as f32), f(jit[1] as f32), 0, 0]);
    // Ray tracing: the geometry's origin relative to the eye and the G-buffer word (zeros while it is off).
    out.extend([f(rt.0[0]), f(rt.0[1]), f(rt.0[2]), rt.1]);
}

/// Slots of the silhouette atlas per row ([`SilGpu`]).
pub const SIL_COLUMNS: u32 = 16;

/// Bytes of a silhouette vertex (image x and y as `f32`).
pub const SIL_VERTEX_BYTES: u64 = 8;

/// A silhouette to draw: its shadow texture and its triangles' vertices (a range of the
/// segment's silhouette vertices, three per triangle).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SilJob {
    pub id: TextureId,
    pub first: u32,
    pub count: u32,
}

/// Appends the vertices of the silhouette triangles `tris` (image coordinates) to `out` as `f32` words, leaving out a
/// triangle with a coordinate that is not finite as an `f32` or with no area (the CPU image skips them too,
/// [`crate::world3d::shadow::rasterize`]). Returns the number of vertices appended.
pub fn push_silhouette(tris: &[[[f64; 2]; 3]], out: &mut Vec<u32>) -> u32 {
    let before = out.len();
    out.reserve(tris.len() * 6);
    for t in tris {
        let [p0, p1, p2] = *t;
        let area = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p1[1] - p0[1]) * (p2[0] - p0[0]);
        let v = t.map(|p| p.map(|c| c as f32));
        if area == 0.0 || !area.is_finite() || !v.iter().flatten().all(|c| c.is_finite()) {
            continue;
        }
        out.extend(v.iter().flatten().map(|c| c.to_bits()));
    }
    ((out.len() - before) / 2) as u32
}

/// The GPU objects of the silhouettes (made at the first silhouette): the pipeline, the atlas the pass draws into
/// ([`SIL_COLUMNS`] slots of `side` × `side` per row, as many rows as a flush needs) and the vertex buffer.
pub struct SilGpu {
    pub pipeline: wgpu::RenderPipeline,
    pub atlas: wgpu::Texture,
    pub atlas_view: wgpu::TextureView,
    pub rows: u32,
    pub side: u32,
    pub vertices: wgpu::Buffer,
}

impl SilGpu {
    /// The pipeline (entry points `vs_silhouette` / `fs_silhouette` of `module`, no bind groups) and an atlas of one
    /// row.
    pub fn new(device: &wgpu::Device, module: &wgpu::ShaderModule, side: u32) -> SilGpu {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("silhouettes"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let attributes = [wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x2,
            offset: 0,
            shader_location: 0,
        }];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("silhouettes"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs_silhouette"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: SIL_VERTEX_BYTES,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs_silhouette"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: SIL_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let (atlas, atlas_view) = Self::atlas(device, side, 1);
        SilGpu {
            pipeline,
            atlas,
            atlas_view,
            rows: 1,
            side,
            vertices: buffer(
                device,
                "silhouette vertices",
                1 << 16,
                wgpu::BufferUsages::VERTEX,
            ),
        }
    }

    fn atlas(device: &wgpu::Device, side: u32, rows: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let t = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("silhouette atlas"),
            size: wgpu::Extent3d {
                width: SIL_COLUMNS * side,
                height: rows * side,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SIL_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let v = t.create_view(&Default::default());
        (t, v)
    }

    /// Grows the atlas to `rows` rows (at most `max_rows`, the device's texture size limit) and the vertex buffer to
    /// `vertex_bytes`. Returns the rows the atlas has.
    pub fn ensure(
        &mut self,
        device: &wgpu::Device,
        rows: u32,
        max_rows: u32,
        vertex_bytes: u64,
    ) -> u32 {
        let rows = rows.clamp(1, max_rows.max(1));
        if rows > self.rows {
            (self.atlas, self.atlas_view) = Self::atlas(device, self.side, rows);
            self.rows = rows;
        }
        if vertex_bytes > self.vertices.size() {
            self.vertices = buffer(
                device,
                "silhouette vertices",
                vertex_bytes.next_power_of_two(),
                wgpu::BufferUsages::VERTEX,
            );
        }
        self.rows
    }
}

/// The format of the device's textures, and so of the silhouette atlas (a copy needs the same format).
pub const SIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
