//! Fixed-function state (D3D7-style texture stages, fog, alpha test, depth, blending) and a CPU reference of the
//! per-pixel maths of `ffp`. The GPU evaluates the same rules in WGSL (`shaders.rs`); the reference
//! here is what the unit tests check against the vectors, and what the device uses for texel expansion.

use crate::device::{
    Address, ArgSource, Argb, Blend, CmpFunc, Cull, Filter, FogMode, MAX_STAGE_STATES, MipFilter,
    RenderState, Shade, StageState, TexArg, TexOp, TexelFormat, Viewport, ZEnable,
};

// ---------------------------------------------------------------------------------------------------------------
// Texels (ffp §5.1)

/// Expands an n-bit channel value to 8 bits by bit replication.
pub fn expand_channel(v: u32, bits: u32) -> u8 {
    match bits {
        0 => 255,
        1 => {
            if v & 1 == 1 {
                255
            } else {
                0
            }
        }
        8 => v as u8,
        n => {
            let v = v & ((1 << n) - 1);
            let mut out = v << (8 - n);
            let mut shift = 8 - n;
            // Repeat the value's top bits below until 8 bits are filled.
            while shift > 0 {
                let take = shift.min(n);
                out |= (v >> (n - take)) << (shift - take);
                shift -= take;
            }
            out as u8
        }
    }
}

/// One texel (little-endian bytes in `format`) as RGBA 8-bit.
pub fn expand_texel(format: TexelFormat, b: &[u8]) -> [u8; 4] {
    match format {
        TexelFormat::R5G6B5 => {
            let w = u32::from(u16::from_le_bytes([b[0], b[1]]));
            [
                expand_channel(w >> 11, 5),
                expand_channel(w >> 5, 6),
                expand_channel(w, 5),
                255,
            ]
        }
        TexelFormat::A1R5G5B5 => {
            let w = u32::from(u16::from_le_bytes([b[0], b[1]]));
            [
                expand_channel(w >> 10, 5),
                expand_channel(w >> 5, 5),
                expand_channel(w, 5),
                expand_channel(w >> 15, 1),
            ]
        }
        TexelFormat::A4R4G4B4 => {
            let w = u32::from(u16::from_le_bytes([b[0], b[1]]));
            [
                expand_channel(w >> 8, 4),
                expand_channel(w >> 4, 4),
                expand_channel(w, 4),
                expand_channel(w >> 12, 4),
            ]
        }
        TexelFormat::A8R8G8B8 => [b[2], b[1], b[0], b[3]],
        TexelFormat::X8R8G8B8 => [b[2], b[1], b[0], 255],
    }
}

/// Expands `w × h` texels (rows tightly packed) into RGBA 8-bit rows.
pub fn expand_texels(format: TexelFormat, data: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    expand_texels_into(format, data, w, h, &mut out);
    out
}

/// [`expand_texels`] into `out` (its old contents replaced, its capacity kept).
pub fn expand_texels_into(format: TexelFormat, data: &[u8], w: u32, h: u32, out: &mut Vec<u8>) {
    let n = (w as usize) * (h as usize);
    let bpt = format.bytes();
    out.clear();
    out.reserve(n * 4);
    for t in data.chunks_exact(bpt).take(n) {
        out.extend_from_slice(&expand_texel(format, t));
    }
    out.resize(n * 4, 0);
}

// ---------------------------------------------------------------------------------------------------------------
// State

/// One texture stage's state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StageConfig {
    pub color_op: TexOp,
    pub color_arg1: TexArg,
    pub color_arg2: TexArg,
    pub alpha_op: TexOp,
    pub alpha_arg1: TexArg,
    pub alpha_arg2: TexArg,
    pub tex_coord_index: u32,
    pub address_u: Address,
    pub address_v: Address,
    pub mag_filter: Filter,
    pub min_filter: Filter,
    pub mip_filter: MipFilter,
    pub border: Argb,
}

impl StageConfig {
    /// The documented default of stage `s`.
    pub fn default_for(s: usize) -> StageConfig {
        let first = s == 0;
        StageConfig {
            color_op: if first {
                TexOp::Modulate
            } else {
                TexOp::Disable
            },
            color_arg1: TexArg::plain(ArgSource::Texture),
            color_arg2: TexArg::plain(ArgSource::Current),
            alpha_op: if first {
                TexOp::SelectArg1
            } else {
                TexOp::Disable
            },
            alpha_arg1: TexArg::plain(ArgSource::Texture),
            alpha_arg2: TexArg::plain(ArgSource::Current),
            tex_coord_index: s as u32,
            address_u: Address::Wrap,
            address_v: Address::Wrap,
            mag_filter: Filter::Point,
            min_filter: Filter::Point,
            mip_filter: MipFilter::None,
            border: Argb::default(),
        }
    }

    pub fn apply(&mut self, st: StageState) {
        match st {
            StageState::ColorOp(v) => self.color_op = v,
            StageState::ColorArg1(v) => self.color_arg1 = v,
            StageState::ColorArg2(v) => self.color_arg2 = v,
            StageState::AlphaOp(v) => self.alpha_op = v,
            StageState::AlphaArg1(v) => self.alpha_arg1 = v,
            StageState::AlphaArg2(v) => self.alpha_arg2 = v,
            StageState::TexCoordIndex(v) => self.tex_coord_index = v,
            StageState::AddressU(v) => self.address_u = v,
            StageState::AddressV(v) => self.address_v = v,
            StageState::MagFilter(v) => self.mag_filter = v,
            StageState::MinFilter(v) => self.min_filter = v,
            StageState::MipFilter(v) => self.mip_filter = v,
            StageState::BorderColor(v) => self.border = v,
            StageState::Inert => {}
        }
    }
}

/// The whole fixed-function state of a device.
#[derive(Clone, Debug, PartialEq)]
pub struct FfState {
    pub z_enable: ZEnable,
    pub z_write: bool,
    pub z_func: CmpFunc,
    pub z_bias: u32,
    pub alpha_test: bool,
    pub alpha_func: CmpFunc,
    pub alpha_ref: u32,
    pub blend_enable: bool,
    pub src_blend: Blend,
    pub dest_blend: Blend,
    pub cull: Cull,
    pub shade: Shade,
    pub fog_enable: bool,
    pub fog_table_mode: FogMode,
    pub fog_vertex_mode: FogMode,
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_density: f32,
    pub fog_color: Argb,
    pub specular_enable: bool,
    pub texture_factor: Argb,
    pub stages: [StageConfig; MAX_STAGE_STATES],
    pub viewport: Viewport,
}

impl FfState {
    /// The documented Direct3D 7 default state for a `w × h` target.
    pub fn new(w: u32, h: u32) -> FfState {
        FfState {
            z_enable: ZEnable::True,
            z_write: true,
            z_func: CmpFunc::LessEqual,
            z_bias: 0,
            alpha_test: false,
            alpha_func: CmpFunc::Always,
            alpha_ref: 0,
            blend_enable: false,
            src_blend: Blend::One,
            dest_blend: Blend::Zero,
            cull: Cull::Ccw,
            shade: Shade::Gouraud,
            fog_enable: false,
            fog_table_mode: FogMode::None,
            fog_vertex_mode: FogMode::None,
            fog_start: 0.0,
            fog_end: 1.0,
            fog_density: 1.0,
            fog_color: Argb::default(),
            specular_enable: false,
            texture_factor: Argb::WHITE,
            stages: std::array::from_fn(StageConfig::default_for),
            viewport: Viewport {
                x: 0,
                y: 0,
                w,
                h,
                min_z: 0.0,
                max_z: 1.0,
            },
        }
    }

    pub fn apply(&mut self, rs: RenderState) {
        match rs {
            RenderState::ZEnable(v) => self.z_enable = v,
            RenderState::ZWriteEnable(v) => self.z_write = v,
            RenderState::ZFunc(v) => self.z_func = v,
            RenderState::ZBias(v) => self.z_bias = v,
            RenderState::AlphaTestEnable(v) => self.alpha_test = v,
            RenderState::AlphaFunc(v) => self.alpha_func = v,
            RenderState::AlphaRef(v) => self.alpha_ref = v,
            RenderState::AlphaBlendEnable(v) => self.blend_enable = v,
            RenderState::SrcBlend(v) => self.src_blend = v,
            RenderState::DestBlend(v) => self.dest_blend = v,
            RenderState::CullMode(v) => self.cull = v,
            RenderState::ShadeMode(v) => self.shade = v,
            RenderState::FogEnable(v) => self.fog_enable = v,
            RenderState::FogTableMode(v) => self.fog_table_mode = v,
            RenderState::FogVertexMode(v) => self.fog_vertex_mode = v,
            RenderState::FogStart(v) => self.fog_start = v,
            RenderState::FogEnd(v) => self.fog_end = v,
            RenderState::FogDensity(v) => self.fog_density = v,
            RenderState::FogColor(v) => self.fog_color = v,
            RenderState::SpecularEnable(v) => self.specular_enable = v,
            RenderState::TextureFactor(v) => self.texture_factor = v,
            RenderState::Inert => {}
        }
    }

    /// Number of stages in the chain: up to the first stage whose colour operation is DISABLE (ffp §6.3).
    pub fn active_stages(&self) -> usize {
        self.stages
            .iter()
            .take_while(|s| s.color_op != TexOp::Disable)
            .count()
    }

    /// The effective blend factors (source, destination) with the BOTH* forms resolved (ffp §11).
    pub fn blend_factors(&self) -> (Blend, Blend) {
        resolve_blend(self.src_blend, self.dest_blend)
    }
}

/// Resolves BOTHSRCALPHA / BOTHINVSRCALPHA (ffp §11): as source they set both factors; as destination Fd = 0.
pub fn resolve_blend(src: Blend, dst: Blend) -> (Blend, Blend) {
    match src {
        Blend::BothSrcAlpha => (Blend::SrcAlpha, Blend::InvSrcAlpha),
        Blend::BothInvSrcAlpha => (Blend::InvSrcAlpha, Blend::SrcAlpha),
        s => match dst {
            Blend::BothSrcAlpha | Blend::BothInvSrcAlpha => (s, Blend::Zero),
            d => (s, d),
        },
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Texture stages (ffp §6)

/// The per-pixel inputs of the stage chain, RGBA in 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StageInputs {
    pub diffuse: [f32; 4],
    pub specular: [f32; 4],
    pub tfactor: [f32; 4],
    /// The texture sample of each active stage.
    pub textures: [[f32; 4]; crate::device::MAX_ACTIVE_STAGES],
}

fn arg_value(arg: TexArg, inp: &StageInputs, current: [f32; 4], tex: [f32; 4]) -> [f32; 4] {
    let mut v = match arg.source {
        ArgSource::Diffuse => inp.diffuse,
        ArgSource::Current => current,
        ArgSource::Texture => tex,
        ArgSource::TFactor => inp.tfactor,
        ArgSource::Specular => inp.specular,
    };
    if arg.complement {
        v = v.map(|x| 1.0 - x);
    }
    if arg.alpha_replicate {
        v = [v[3]; 4];
    }
    v
}

/// The blend alpha α of the BLEND*ALPHA operations.
fn blend_alpha(
    op: TexOp,
    inp: &StageInputs,
    current: [f32; 4],
    tex: [f32; 4],
    for_alpha: bool,
) -> f32 {
    match op {
        TexOp::BlendDiffuseAlpha => inp.diffuse[3],
        TexOp::BlendTextureAlpha => tex[3],
        // OBSERVED deviation (ffp §6.2): as an alpha operation BLENDFACTORALPHA uses the texture's alpha.
        TexOp::BlendFactorAlpha if for_alpha => tex[3],
        TexOp::BlendFactorAlpha => inp.tfactor[3],
        TexOp::BlendCurrentAlpha => current[3],
        _ => 0.0,
    }
}

/// One operation on one channel. `a1a` is the alpha of argument 1 (for the colour-only operations).
fn op_channel(op: TexOp, a1: f32, a2: f32, a1a: f32, alpha: f32, tex_a: f32) -> f32 {
    match op {
        TexOp::Disable | TexOp::SelectArg1 => a1,
        TexOp::SelectArg2 | TexOp::PreModulate => a2,
        TexOp::Modulate => a1 * a2,
        TexOp::Modulate2x => 2.0 * a1 * a2,
        TexOp::Modulate4x => 4.0 * a1 * a2,
        TexOp::Add => a1 + a2,
        TexOp::AddSigned => a1 + a2 - 0.5,
        TexOp::AddSigned2x => 2.0 * (a1 + a2 - 0.5),
        TexOp::Subtract => a1 - a2,
        TexOp::AddSmooth => a1 + a2 - a1 * a2,
        TexOp::BlendDiffuseAlpha
        | TexOp::BlendTextureAlpha
        | TexOp::BlendFactorAlpha
        | TexOp::BlendCurrentAlpha => a1 * alpha + a2 * (1.0 - alpha),
        TexOp::BlendTextureAlphaPm => a1 + a2 * (1.0 - tex_a),
        TexOp::ModulateAlphaAddColor => a1 + a1a * a2,
        TexOp::ModulateColorAddAlpha => a1 * a2 + a1a,
        TexOp::ModulateInvAlphaAddColor => a1 + (1.0 - a1a) * a2,
        TexOp::ModulateInvColorAddAlpha => (1.0 - a1) * a2 + a1a,
        // Not specified by ffp (no bump maps): pass the first argument.
        TexOp::BumpEnvMap | TexOp::BumpEnvMapLuminance => a1,
        TexOp::DotProduct3 => a1,
    }
}

/// Evaluates the stage chain (ffp §6.3); returns the clamped RGBA result.
pub fn evaluate_stages(stages: &[StageConfig], inp: &StageInputs) -> [f32; 4] {
    let mut current = inp.diffuse;
    for (s, st) in stages
        .iter()
        .enumerate()
        .take(crate::device::MAX_ACTIVE_STAGES)
    {
        if st.color_op == TexOp::Disable {
            break;
        }
        let tex = inp.textures[s];
        let c1 = arg_value(st.color_arg1, inp, current, tex);
        let c2 = arg_value(st.color_arg2, inp, current, tex);
        let mut out = [0.0f32; 4];
        if st.color_op == TexOp::DotProduct3 {
            let d: f32 = (0..3).map(|i| (c1[i] - 0.5) * (c2[i] - 0.5)).sum::<f32>() * 4.0;
            out = [d; 4];
        } else {
            let alpha = blend_alpha(st.color_op, inp, current, tex, false);
            for (i, o) in out.iter_mut().enumerate().take(3) {
                *o = op_channel(st.color_op, c1[i], c2[i], c1[3], alpha, tex[3]);
            }
            out[3] = if st.alpha_op == TexOp::Disable {
                current[3]
            } else {
                let x1 = arg_value(st.alpha_arg1, inp, current, tex)[3];
                let x2 = arg_value(st.alpha_arg2, inp, current, tex)[3];
                let alpha = blend_alpha(st.alpha_op, inp, current, tex, true);
                op_channel(st.alpha_op, x1, x2, x1, alpha, tex[3])
            };
        }
        current = out.map(|x| x.clamp(0.0, 1.0));
    }
    current
}

// ---------------------------------------------------------------------------------------------------------------
// Specular, fog, alpha test, depth, blending, output (ffp §7 to §12)

/// Table-fog factor for depth `d` (ffp §8.2), not yet clamped. A LINEAR range of zero length gives 1 in front
/// of FOGEND and 0 behind it (not specified by ffp).
pub fn table_fog_factor(mode: FogMode, d: f32, start: f32, end: f32, density: f32) -> f32 {
    match mode {
        FogMode::None => 1.0,
        FogMode::Linear => {
            if end == start {
                if d < end { 1.0 } else { 0.0 }
            } else {
                (end - d) / (end - start)
            }
        }
        FogMode::Exp => (-density * d).exp(),
        FogMode::Exp2 => (-(density * d) * (density * d)).exp(),
    }
}

/// Specular add and fog applied to a stage result (ffp §7, §8.1): returns the clamped RGB.
pub fn specular_and_fog(
    rgb: [f32; 3],
    specular: Option<[f32; 3]>,
    fog: Option<(f32, [f32; 3])>,
) -> [f32; 3] {
    let mut c = rgb;
    if let Some(s) = specular {
        for i in 0..3 {
            c[i] += s[i];
        }
    }
    if let Some((f, fc)) = fog {
        let f = f.clamp(0.0, 1.0);
        for i in 0..3 {
            c[i] = f * c[i] + (1.0 - f) * fc[i];
        }
    }
    c.map(|x| x.clamp(0.0, 1.0))
}

/// An alpha in 0..1 as the 8-bit value the alpha test compares (round half up).
pub fn alpha8(alpha: f32) -> u32 {
    (alpha.clamp(0.0, 1.0) * 255.0 + 0.5).floor() as u32
}

/// The alpha test (ffp §9, the integer rule): whether the pixel is kept.
pub fn alpha_test(func: CmpFunc, alpha: f32, alpha_ref: u32) -> bool {
    func.test(alpha8(alpha), alpha_ref)
}

/// A depth value as stored in the 16-bit depth buffer (ffp §10): round(z·65535), clamped to 0..65535.
pub fn depth16(z: f32) -> u32 {
    (f64::from(z).clamp(0.0, 1.0) * 65535.0 + 0.5).floor() as u32
}

/// Whether a pixel with interpolated z (at its centre, before any bias) is drawn at all (ffp rev 2 §10 "Depth
/// range"): z in [0, 1]; outside it nothing is written, colour or depth, and nothing is clamped.
pub fn depth_drawn(z: f32) -> bool {
    (0.0..=1.0).contains(&z)
}

/// Whether a pixel with interpolated z is drawn under the depth-test state `z_enable` (ffp rev 3 §10 "Depth range",
/// Q342): with the depth test on the rule of [`depth_drawn`]; with it off (`ZENABLE` FALSE) every pixel is drawn
/// whatever its z (and no depth is written).
pub fn pixel_drawn(z: f32, z_enable: ZEnable) -> bool {
    z_enable == ZEnable::False || depth_drawn(z)
}

/// The depth-bias offset of ZBIAS `k` for a triangle with depth slope `slope` (ffp §10), in z units.
pub fn zbias_offset(k: u32, slope: f64) -> f64 {
    if k == 0 {
        0.0
    } else {
        f64::from(k) * (slope + 1.0 / 65535.0)
    }
}

/// One blend factor (ffp §11) for source colour `s` (alpha `sa`) and destination colour `d` (alpha 1).
pub fn blend_factor(f: Blend, s: [f32; 3], sa: f32, d: [f32; 3]) -> [f32; 3] {
    match f {
        Blend::Zero | Blend::InvDestAlpha | Blend::SrcAlphaSat => [0.0; 3],
        Blend::One | Blend::DestAlpha => [1.0; 3],
        Blend::SrcColor => s,
        Blend::InvSrcColor => s.map(|x| 1.0 - x),
        Blend::SrcAlpha | Blend::BothSrcAlpha => [sa; 3],
        Blend::InvSrcAlpha | Blend::BothInvSrcAlpha => [1.0 - sa; 3],
        Blend::DestColor => d,
        Blend::InvDestColor => d.map(|x| 1.0 - x),
    }
}

/// Blending (ffp §11): source·Fs + destination·Fd, clamped.
pub fn blend(src: Blend, dst: Blend, s: [f32; 3], sa: f32, d: [f32; 3]) -> [f32; 3] {
    let (fs, fd) = resolve_blend(src, dst);
    let a = blend_factor(fs, s, sa, d);
    let b = blend_factor(fd, s, sa, d);
    std::array::from_fn(|i| (s[i] * a[i] + d[i] * b[i]).clamp(0.0, 1.0))
}

/// The output conversion (ffp §12): round(value·255).
pub fn output8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5).floor() as u8
}
