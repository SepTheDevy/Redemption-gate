//! The `RenderDevice` trait (the engine's interface to the renderer) and the resource and state types it uses.
//!
//! The interface follows the device command stream of `device stream`: textures with mip levels and
//! 16-bit texel formats, render and texture-stage states, a viewport, clears, draws of pre-transformed vertices,
//! CPU writes into the back buffer, a gamma ramp and presents. What a device does with them is `ffp`.

use std::fmt;

use crate::surface::{Surface, SurfaceView};

/// Texture identifier, chosen by the caller (the stream's `tex` ids: 1, 2, ... never reused).
pub type TextureId = u32;

/// Number of texture stages whose state a device keeps (the documented maximum).
pub const MAX_STAGE_STATES: usize = 8;

/// Number of texture stages a device evaluates; a chain that would go on beyond is cut here (the game uses two).
pub const MAX_ACTIVE_STAGES: usize = 2;

/// A texel format (bit layouts: ffp §5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TexelFormat {
    R5G6B5,
    A1R5G5B5,
    A4R4G4B4,
    A8R8G8B8,
    X8R8G8B8,
}

impl TexelFormat {
    /// Bytes per texel.
    pub fn bytes(self) -> usize {
        match self {
            TexelFormat::R5G6B5 | TexelFormat::A1R5G5B5 | TexelFormat::A4R4G4B4 => 2,
            TexelFormat::A8R8G8B8 | TexelFormat::X8R8G8B8 => 4,
        }
    }

    /// Whether the format stores an alpha channel.
    pub fn has_alpha(self) -> bool {
        !matches!(self, TexelFormat::R5G6B5 | TexelFormat::X8R8G8B8)
    }

    /// The descriptive name used by the stream (`A1R5G5B5`, ...).
    pub fn name(self) -> &'static str {
        match self {
            TexelFormat::R5G6B5 => "R5G6B5",
            TexelFormat::A1R5G5B5 => "A1R5G5B5",
            TexelFormat::A4R4G4B4 => "A4R4G4B4",
            TexelFormat::A8R8G8B8 => "A8R8G8B8",
            TexelFormat::X8R8G8B8 => "X8R8G8B8",
        }
    }

    pub fn from_name(name: &str) -> Option<TexelFormat> {
        Some(match name {
            "R5G6B5" => TexelFormat::R5G6B5,
            "A1R5G5B5" => TexelFormat::A1R5G5B5,
            "A4R4G4B4" => TexelFormat::A4R4G4B4,
            "A8R8G8B8" => TexelFormat::A8R8G8B8,
            "X8R8G8B8" => TexelFormat::X8R8G8B8,
            _ => return None,
        })
    }
}

/// How a texture is created.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureDesc {
    pub width: u32,
    pub height: u32,
    /// Number of mip levels (level `l` is `max(1, w >> l) x max(1, h >> l)`).
    pub levels: u32,
    pub format: TexelFormat,
}

/// A rectangle `x, y, w, h` in pixels or texels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// A `D3DCOLOR` as `[A, R, G, B]` bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub struct Argb {
    pub a: u8,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Argb {
    pub const WHITE: Argb = Argb {
        a: 255,
        r: 255,
        g: 255,
        b: 255,
    };

    pub fn new(a: u8, r: u8, g: u8, b: u8) -> Argb {
        Argb { a, r, g, b }
    }

    /// From the 32-bit word A·2^24 + R·2^16 + G·2^8 + B.
    pub fn from_word(w: u32) -> Argb {
        Argb {
            a: (w >> 24) as u8,
            r: (w >> 16) as u8,
            g: (w >> 8) as u8,
            b: w as u8,
        }
    }

    /// RGBA in 0..1 (each value v/255).
    pub fn to_rgba(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a].map(|v| f32::from(v) / 255.0)
    }
}

/// Comparison functions (`D3DCMP_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CmpFunc {
    Never,
    Less,
    Equal,
    LessEqual,
    Greater,
    NotEqual,
    GreaterEqual,
    Always,
}

impl CmpFunc {
    /// `left OP right`.
    pub fn test<T: PartialOrd>(self, left: T, right: T) -> bool {
        match self {
            CmpFunc::Never => false,
            CmpFunc::Less => left < right,
            CmpFunc::Equal => left == right,
            CmpFunc::LessEqual => left <= right,
            CmpFunc::Greater => left > right,
            CmpFunc::NotEqual => left != right,
            CmpFunc::GreaterEqual => left >= right,
            CmpFunc::Always => true,
        }
    }

    pub(crate) fn code(self) -> u32 {
        self as u32
    }
}

/// Blend factors (`D3DBLEND_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Blend {
    Zero,
    One,
    SrcColor,
    InvSrcColor,
    SrcAlpha,
    InvSrcAlpha,
    DestAlpha,
    InvDestAlpha,
    DestColor,
    InvDestColor,
    SrcAlphaSat,
    BothSrcAlpha,
    BothInvSrcAlpha,
}

/// `D3DCULL_*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cull {
    None,
    /// Discard clockwise triangles (screen space, y down).
    Cw,
    /// Discard counter-clockwise triangles.
    Ccw,
}

/// `D3DSHADE_*` (PHONG behaves as GOURAUD).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shade {
    Flat,
    Gouraud,
}

/// `D3DFOG_*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FogMode {
    None,
    Exp,
    Exp2,
    Linear,
}

/// `D3DZB_*` (`USEW` is treated as TRUE: the reference device's w-buffer behaviour is not specified).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZEnable {
    False,
    True,
    UseW,
}

/// Render states with an effect on pixels (ffp §1 to §12). Every other render state is [`RenderState::Inert`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RenderState {
    ZEnable(ZEnable),
    ZWriteEnable(bool),
    ZFunc(CmpFunc),
    /// 0..16.
    ZBias(u32),
    AlphaTestEnable(bool),
    AlphaFunc(CmpFunc),
    AlphaRef(u32),
    AlphaBlendEnable(bool),
    SrcBlend(Blend),
    DestBlend(Blend),
    CullMode(Cull),
    ShadeMode(Shade),
    FogEnable(bool),
    FogTableMode(FogMode),
    FogVertexMode(FogMode),
    FogStart(f32),
    FogEnd(f32),
    FogDensity(f32),
    FogColor(Argb),
    SpecularEnable(bool),
    TextureFactor(Argb),
    /// A state without observable effect on the device of ffp (dithering, clipping, lighting with
    /// pre-transformed vertices, ...).
    Inert,
}

/// Texture-stage operations (`D3DTOP_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TexOp {
    Disable,
    SelectArg1,
    SelectArg2,
    Modulate,
    Modulate2x,
    Modulate4x,
    Add,
    AddSigned,
    AddSigned2x,
    Subtract,
    AddSmooth,
    BlendDiffuseAlpha,
    BlendTextureAlpha,
    BlendFactorAlpha,
    BlendTextureAlphaPm,
    BlendCurrentAlpha,
    PreModulate,
    ModulateAlphaAddColor,
    ModulateColorAddAlpha,
    ModulateInvAlphaAddColor,
    ModulateInvColorAddAlpha,
    BumpEnvMap,
    BumpEnvMapLuminance,
    DotProduct3,
}

impl TexOp {
    pub(crate) fn code(self) -> u32 {
        self as u32
    }
}

/// Argument sources (`D3DTA_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArgSource {
    Diffuse,
    Current,
    Texture,
    TFactor,
    Specular,
}

/// A texture-stage argument: source and modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TexArg {
    pub source: ArgSource,
    pub complement: bool,
    pub alpha_replicate: bool,
}

impl TexArg {
    pub const fn plain(source: ArgSource) -> TexArg {
        TexArg {
            source,
            complement: false,
            alpha_replicate: false,
        }
    }

    pub(crate) fn code(self) -> u32 {
        let s = match self.source {
            ArgSource::Diffuse => 0,
            ArgSource::Current => 1,
            ArgSource::Texture => 2,
            ArgSource::TFactor => 3,
            ArgSource::Specular => 4,
        };
        s | u32::from(self.complement) << 4 | u32::from(self.alpha_replicate) << 5
    }
}

/// Texture addressing (`D3DTADDRESS_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Address {
    Wrap,
    Mirror,
    Clamp,
    Border,
}

/// Magnification / minification filter. The cubic and anisotropic filters of the SDK are not specified by
/// ffp; a device treats them as `Linear`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Filter {
    Point,
    Linear,
}

/// Mip filter (`D3DTFP_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MipFilter {
    None,
    Point,
    Linear,
}

/// Texture-stage states with an effect on pixels. Every other stage state is [`StageState::Inert`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StageState {
    ColorOp(TexOp),
    ColorArg1(TexArg),
    ColorArg2(TexArg),
    AlphaOp(TexOp),
    AlphaArg1(TexArg),
    AlphaArg2(TexArg),
    /// Coordinate set index (only pass-through generation is supported).
    TexCoordIndex(u32),
    AddressU(Address),
    AddressV(Address),
    MagFilter(Filter),
    MinFilter(Filter),
    MipFilter(MipFilter),
    BorderColor(Argb),
    Inert,
}

/// Primitive types (`D3DPT_*`). Only the triangle types are rasterised (ffp §4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Primitive {
    PointList,
    LineList,
    LineStrip,
    TriangleList,
    TriangleStrip,
    TriangleFan,
}

/// The vertex layout of a draw (`D3DFVF_*`, SDK order).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct VertexFormat {
    /// Pre-transformed positions (`XYZRHW`); the only kind ffp specifies.
    pub xyzrhw: bool,
    pub normal: bool,
    pub diffuse: bool,
    pub specular: bool,
    /// Number of floats of each texture-coordinate set (2 unless `TEXCOORDSIZEn` says otherwise).
    pub tex_sizes: Vec<u8>,
}

impl VertexFormat {
    /// Bytes per vertex implied by the layout.
    pub fn size(&self) -> usize {
        let pos = if self.xyzrhw { 16 } else { 12 };
        pos + if self.normal { 12 } else { 0 }
            + if self.diffuse { 4 } else { 0 }
            + if self.specular { 4 } else { 0 }
            + self
                .tex_sizes
                .iter()
                .map(|&n| 4 * usize::from(n))
                .sum::<usize>()
    }
}

/// One draw call with user-memory vertices (and 16-bit indices for indexed draws).
#[derive(Clone, Copy, Debug)]
pub struct DrawCall<'a> {
    pub primitive: Primitive,
    pub format: &'a VertexFormat,
    pub stride: usize,
    pub vertex_count: usize,
    pub vertices: &'a [u8],
    pub indices: Option<&'a [u16]>,
}

/// The viewport: drawing and clearing are limited to this rectangle (ffp §3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub min_z: f32,
    pub max_z: f32,
}

/// What a clear writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ClearFlags {
    pub target: bool,
    pub zbuffer: bool,
    pub stencil: bool,
}

/// A clear rectangle `x1, y1, x2, y2` (right and bottom exclusive).
pub type ClearRect = [i32; 4];

/// A gamma ramp: three tables of 256 entries 0..65535 (ffp §13).
#[derive(Clone, PartialEq, Eq)]
pub struct GammaRamp {
    pub red: [u16; 256],
    pub green: [u16; 256],
    pub blue: [u16; 256],
}

impl GammaRamp {
    /// The identity ramp (entry i = i·257).
    pub fn identity() -> GammaRamp {
        let t: [u16; 256] = std::array::from_fn(|i| (i * 257) as u16);
        GammaRamp {
            red: t,
            green: t,
            blue: t,
        }
    }

    /// The gamma view of one 8-bit value of channel `c` (0 R, 1 G, 2 B): floor((ramp·255 + 32767) / 65535).
    pub fn view(&self, c: usize, v: u8) -> u8 {
        let t = match c {
            0 => &self.red,
            1 => &self.green,
            _ => &self.blue,
        };
        ((u32::from(t[usize::from(v)]) * 255 + 32767) / 65535) as u8
    }
}

impl fmt::Debug for GammaRamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GammaRamp").finish_non_exhaustive()
    }
}

/// An 8-bit RGB image, rows top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// Which part of the frame the following requests draw (ffp §17 design hook). With
/// [`DeviceOptions::split_layers`] off (the default) the hint has no effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Layer {
    #[default]
    Scene,
    Ui,
}

/// Device options. Apart from the adapter choice and the present mode, every field is an enhancement hook of
/// ffp §17 and OFF by default, so that the output equals the rules of ffp.
#[derive(Clone, Debug, Default)]
pub struct DeviceOptions {
    /// Force wgpu's software fallback adapter.
    pub force_fallback_adapter: bool,
    /// Present without waiting for the display's vertical blank (windowed replays).
    pub no_vsync: bool,
    /// Draw the scene and the UI layers in separate render passes (record order is kept).
    pub split_layers: bool,
    /// Sub-pixel jitter added to every vertex position after snapping, in pixels (`None` = off).
    pub jitter: Option<[f32; 2]>,
    /// Allocate a per-pixel motion-vector target (`Rg16Float`, cleared to zero; pre-transformed vertices carry no
    /// motion, so it stays zero until an engine supplies previous positions).
    pub motion_vectors: bool,
    /// Try to make NVIDIA DLSS available ([`Dlss`], `dlss` §2): a build with the DLSS SDK creates the
    /// device on Vulkan with the extensions NGX asks for and initialises NGX. Off (test mode, reference runs, a build
    /// without the SDK, macOS) the device is made exactly as without it.
    pub dlss: bool,
    /// Log NGX's version, the render size chosen and each reset of DLSS (`--dlss`, `dlss` §8).
    pub dlss_log: bool,
    /// Try to make hardware ray tracing available ([`RayTracing`], `raytracing` §2): a build with the
    /// `raytracing` feature creates the device on Vulkan with `EXPERIMENTAL_RAY_QUERY` when the adapter has it and runs
    /// the start-up self-test. Off (test mode, reference runs, `--no-rt`, a build without the feature) the device is made
    /// exactly as without it.
    pub ray_tracing: bool,
    /// The ray-tracing debug view (`--rt-debug`, §9); `None`: the scene colour.
    pub rt_debug: Option<RtDebug>,
    /// A test picture of what the device keeps of each pixel's surface in place of the world (`--show-surfaces`);
    /// `None`: the scene colour.
    pub show_surfaces: Option<SurfaceView>,
}

/// The anti-aliasing setting of the advanced display page (engine extension, `anti alias` rev 1 §3–§4; the
/// original has none): steps 0 Off, 1 2x, 2 4x, 3 8x. Any step but Off draws the 3D scene into a multisampled target of that
/// many samples (resolved before the 2D layer, which stays single-sampled) and turns on anisotropic filtering for the
/// scene's texture stages whose filters are all linear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct AntiAlias {
    /// The step 0..3 (a larger value is taken as 0, as the configuration reads it).
    pub step: u32,
}

impl AntiAlias {
    pub const OFF: AntiAlias = AntiAlias { step: 0 };

    pub fn new(step: u32) -> AntiAlias {
        AntiAlias {
            step: if step <= 3 { step } else { 0 },
        }
    }

    /// The samples per pixel the step asks for: 1, 2, 4, 8.
    pub fn samples(self) -> u32 {
        1 << self.step.min(3)
    }

    /// Whether anisotropic filtering (clamp 16) is on: every step but Off.
    pub fn anisotropic(self) -> bool {
        self.step != 0
    }

    /// The caption text of the step (`off`, `2x`, `4x`, `8x`).
    pub fn label(self) -> &'static str {
        ["off", "2x", "4x", "8x"][self.step.min(3) as usize]
    }
}

/// The DLSS setting of the advanced display page (engine extension, `dlss` rev 2 §3–§5; the original has
/// none): steps 0 Off, 1 DLAA, 2 Quality, 3 Balanced, 4 Performance. Any step but Off draws the 3D scene at the render
/// size NGX recommends for the mode (DLAA: the output size) with a sub-pixel jitter and per-pixel motion vectors, and
/// has DLSS make the output-size scene image the 2D layer is drawn over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Dlss {
    /// The step 0..4 (a larger value is taken as 0, as the configuration reads it).
    pub step: u32,
}

/// The highest DLSS step (Performance).
pub const DLSS_MAX_STEP: u32 = 4;

/// The base phase count of the jitter sequence (DLSS guide §3.7.1.1: 8 samples cover an output pixel).
pub const DLSS_BASE_PHASES: f64 = 8.0;

impl Dlss {
    pub const OFF: Dlss = Dlss { step: 0 };

    pub fn new(step: u32) -> Dlss {
        Dlss {
            step: if step <= DLSS_MAX_STEP { step } else { 0 },
        }
    }

    /// Whether a mode is chosen (every step but Off).
    pub fn is_on(self) -> bool {
        self.step != 0
    }

    /// The mode's name as NVIDIA's UI guidelines write it (`DLAA`, `Quality`, `Balanced`, `Performance`), `off`.
    pub fn label(self) -> &'static str {
        ["off", "DLAA", "Quality", "Balanced", "Performance"][self.step.min(DLSS_MAX_STEP) as usize]
    }

    /// NGX's performance / quality value of the mode (`NVSDK_NGX_PerfQuality_Value`: 0 MaxPerf, 1 Balanced,
    /// 2 MaxQuality, 5 DLAA); `None` for Off.
    pub fn perf_quality(self) -> Option<i32> {
        match self.step.min(DLSS_MAX_STEP) {
            1 => Some(5),
            2 => Some(2),
            3 => Some(1),
            4 => Some(0),
            _ => None,
        }
    }

    /// The output-to-render scaling ratio of the mode as the DLSS guide lists it (§3.7.1.1: DLAA 1.0, Quality 1.5,
    /// Balanced 1.724, Performance 2.0); `None` for Off. NGX's own render size ([`Dlss::nominal_render_size`] stands in
    /// for it where NGX is not there) is what the device uses.
    pub fn nominal_ratio(self) -> Option<f64> {
        match self.step.min(DLSS_MAX_STEP) {
            1 => Some(1.0),
            2 => Some(1.5),
            3 => Some(1.724),
            4 => Some(2.0),
            _ => None,
        }
    }

    /// The render size of an output size at the mode's nominal ratio, each side rounded to the nearest pixel and at
    /// least 1; `None` for Off.
    pub fn nominal_render_size(self, out: (u32, u32)) -> Option<(u32, u32)> {
        let r = self.nominal_ratio()?;
        let side = |v: u32| ((f64::from(v) / r).round() as u32).max(1);
        Some((side(out.0), side(out.1)))
    }
}

/// The jitter phase count for a render width and an output width (DLSS guide §3.7.1.1): ⌈8 × (output / render)²⌉, at
/// least 1.
pub fn dlss_phase_count(render_w: u32, out_w: u32) -> u32 {
    let ratio = f64::from(out_w.max(1)) / f64::from(render_w.max(1));
    // A hair below the exact value so that a ratio of 1.5 gives 18, not 19, after the float division.
    ((DLSS_BASE_PHASES * ratio * ratio - 1e-9).ceil() as u32).max(1)
}

/// The texture level bias while DLSS is on: log2(render width /
/// output width) − 1, added to the level ffp §5.4 chooses at the render size (DLAA −1, Quality about −1.58,
/// Performance −2).
pub fn dlss_mip_bias(render_w: u32, out_w: u32) -> f32 {
    ((f64::from(render_w.max(1)) / f64::from(out_w.max(1))).log2() - 1.0) as f32
}

/// Element `index` (from 1) of the Halton sequence of `base`: the radical inverse of `index` in that base, in 0..1.
pub fn halton(mut index: u32, base: u32) -> f64 {
    let mut f = 1.0;
    let mut r = 0.0;
    while index > 0 {
        f /= f64::from(base);
        r += f * f64::from(index % base);
        index /= base;
    }
    r
}

/// The sub-pixel jitter of frame `frame` (from 0) in render pixels, x right and y down: the
/// Halton (2, 3) point of index `frame mod phases + 1`, minus ½ on each axis, so within −½..+½.
pub fn dlss_jitter(frame: u64, phases: u32) -> [f32; 2] {
    let i = (frame % u64::from(phases.max(1))) as u32 + 1;
    [(halton(i, 2) - 0.5) as f32, (halton(i, 3) - 0.5) as f32]
}

/// The ray-tracing setting of the advanced display page (engine extension, `raytracing` rev 1 §7):
/// steps 0 Off, 1 Shadows, 2 Lights, 3 High, 4 Ultra; each includes the ones before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub struct RayTracing {
    step: u32,
}

/// The highest ray-tracing step (Ultra).
pub const RT_MAX_STEP: u32 = 4;

impl RayTracing {
    pub const OFF: RayTracing = RayTracing { step: 0 };

    /// The step of a stored value: 0..4 as it is, anything else Off.
    pub fn new(step: u32) -> RayTracing {
        RayTracing {
            step: if step <= RT_MAX_STEP { step } else { 0 },
        }
    }

    pub fn step(self) -> u32 {
        self.step
    }

    pub fn is_on(self) -> bool {
        self.step > 0
    }

    /// The name of the step in the F9 message (`Ray tracing: <step>`, §6) and the logs.
    pub fn label(self) -> &'static str {
        ["off", "shadows", "lights", "high", "ultra"][self.step as usize]
    }

    /// Step 1 on: traced thing shadows replace the silhouette shadow draws.
    pub fn shadows(self) -> bool {
        self.step >= 1
    }

    /// Step 2 on: traced dynamic lights replace the light-splat fans.
    pub fn lights(self) -> bool {
        self.step >= 2
    }

    /// Step 3 on: ambient occlusion.
    pub fn ambient_occlusion(self) -> bool {
        self.step >= 3
    }

    /// Step 4: reflections on the reflective groups and two shadow rays per shadow.
    pub fn reflections(self) -> bool {
        self.step >= 4
    }

    /// The shadow rays per pixel and shadow.
    pub fn shadow_rays(self) -> u32 {
        if self.step >= 4 { 2 } else { 1 }
    }
}

/// The ray-tracing debug views (`--rt-debug`, `raytracing` §9): a buffer or term shown instead of the
/// scene colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RtDebug {
    Normal,
    Depth,
    Albedo,
    Class,
    Shadow,
    Light,
    Ao,
    Refl,
    Heat,
}

impl RtDebug {
    pub const ALL: [RtDebug; 9] = [
        RtDebug::Normal,
        RtDebug::Depth,
        RtDebug::Albedo,
        RtDebug::Class,
        RtDebug::Shadow,
        RtDebug::Light,
        RtDebug::Ao,
        RtDebug::Refl,
        RtDebug::Heat,
    ];

    pub fn name(self) -> &'static str {
        match self {
            RtDebug::Normal => "normal",
            RtDebug::Depth => "depth",
            RtDebug::Albedo => "albedo",
            RtDebug::Class => "class",
            RtDebug::Shadow => "shadow",
            RtDebug::Light => "light",
            RtDebug::Ao => "ao",
            RtDebug::Refl => "refl",
            RtDebug::Heat => "heat",
        }
    }

    pub fn from_name(name: &str) -> Option<RtDebug> {
        RtDebug::ALL.into_iter().find(|d| d.name() == name)
    }

    /// The code the composite shader reads (`shaders/rt_composite.wgsl`).
    pub fn code(self) -> u32 {
        RtDebug::ALL.iter().position(|d| *d == self).unwrap_or(0) as u32 + 1
    }
}

/// What the following draws of the world view show, for the G-buffer of ray tracing (`raytracing`
/// §8.2): the device writes it only for draws that are opaque (depth write on, no blending) or that multiply the
/// colour by a texture (the albedo of a lit world polygon, §8.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum RtSurface {
    /// Not part of the traced scene (sky, particles, marks, UI, head views): no G-buffer write.
    #[default]
    None,
    /// The level's world geometry (class 1).
    World,
    /// A thing's model (class 2), with its thing id (the instance's id in the scene for rays).
    Thing(u32),
    /// A reflective group at Ultra (class 5, §8.7).
    Mirror,
}

impl RtSurface {
    /// The G-buffer word: class in the top 8 bits, the thing id in the low 24.
    pub fn word(self) -> u32 {
        match self {
            RtSurface::None => 0,
            RtSurface::World => 1 << 24,
            RtSurface::Thing(id) => (2 << 24) | (id & 0x00ff_ffff),
            RtSurface::Mirror => 5 << 24,
        }
    }
}

/// A traced thing shadow: the casting
/// thing, its light point, the unit direction **d** from the light point to the thing, the fade f (2..255), the
/// thing's collision radius ρ and height h, the receiving reach r = h·`shadowHeight` and the point P 4 units above the
/// thing's position. Positions in world coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RtShadow {
    pub thing: u32,
    pub light_point: [f64; 3],
    pub dir: [f64; 3],
    pub fade: f64,
    pub radius: f64,
    pub height: f64,
    pub reach: f64,
    pub p: [f64; 3],
}

/// A traced dynamic light: its position,
/// current intensity R (its style applied) and colour on the 0..255 scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RtLight {
    pub pos: [f64; 3],
    pub intensity: f64,
    pub colour: [f64; 3],
    /// The player carrying the personal fill light, if any.
    pub carrier: Option<u32>,
}

/// Surface lookup for masked geometry and off-screen ray hits. Texture IDs
/// refer to resident scene resources and never cause a material load.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RtMaterial {
    pub polygons: crate::world3d::arena::Polys,
    pub texture: Option<TextureId>,
    pub lightmap: Option<TextureId>,
    pub level: u8,
    pub offset: [f32; 2],
}

/// What the world view of a frame gives ray tracing at its start (`RenderDevice::rt_world_begin`): the eye, the view's
/// transform from a world position relative to the eye (w = 1) to the back buffer's clip space (the fast path's
/// transform of this frame's geometry, `fast path` §3a), the shadows and lights of the frame, the splat
/// texture (`lightblob`), the fog colour and whether the camera cut (a reset of the denoiser's history).
#[derive(Clone, Copy, Debug)]
pub struct RtFrame<'a> {
    pub eye: [f64; 3],
    pub transform: [[f64; 4]; 4],
    pub shadows: &'a [RtShadow],
    pub lights: &'a [RtLight],
    pub splat_texture: Option<TextureId>,
    pub fog_colour: [f32; 3],
    /// The world lighting pass will resolve the denoised ambient visibility.
    pub defer_occlusion: bool,
    pub reset: bool,
}

/// The engine's own GPU time of presented frames (engine extension, `perf hud` rev 4 §3 "GPU" bracket),
/// from GPU timestamps written around the frames' submissions and read back frames later without waiting.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuTimes {
    /// The frames whose timestamps came back.
    pub frames: u32,
    /// Their GPU time summed, ms: per frame the sum of its submissions' spans, each from a timestamp written before
    /// the submission's work to one written after it (an NVIDIA DLSS evaluation with its own submissions is one span).
    pub busy_ms: f64,
    /// Their whole spans summed, ms: per frame from the start of its first submission to the end of its last
    /// (the GPU's idle time between the submissions included).
    pub span_ms: f64,
    #[cfg(feature = "raytracing")]
    pub rt: RtTimes,
}

/// F12 GPU times from traced views only. The stages are acceleration structures,
/// trace, temporal accumulation, spatial filtering and composite, in milliseconds.
#[cfg(feature = "raytracing")]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RtTimes {
    pub views: u32,
    pub stages_ms: [f64; 5],
}

#[cfg(feature = "raytracing")]
impl RtTimes {
    pub fn means(&self) -> Option<[f64; 5]> {
        (self.views > 0).then(|| self.stages_ms.map(|t| t / f64::from(self.views)))
    }
}

impl GpuTimes {
    /// Adds the frames of `other`.
    pub fn add(&mut self, other: &GpuTimes) {
        self.frames += other.frames;
        self.busy_ms += other.busy_ms;
        self.span_ms += other.span_ms;
        #[cfg(feature = "raytracing")]
        {
            self.rt.views += other.rt.views;
            for (sum, ms) in self.rt.stages_ms.iter_mut().zip(other.rt.stages_ms) {
                *sum += ms;
            }
        }
    }
}

/// An image the window's output pass draws over the presented picture, after the gamma ramp (engine extension,
/// `perf hud` §5: the performance overlay). It is never part of the back buffer, so shots, the gamma view
/// and recorded streams do not contain it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputOverlay {
    /// The top-left corner in window pixels (the drawable surface, y down).
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// Premultiplied-alpha `R, G, B, A` bytes, rows top to bottom, tightly packed (`width × height × 4` bytes).
    pub rgba: Vec<u8>,
}

/// A vertex of the fast path's level geometry: the position relative to
/// the geometry's origin, the diffuse colour as a D3DCOLOR word (A·2²⁴ + R·2¹⁶ + G·2⁸ + B) and the two coordinate sets.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct FastVertex {
    pub pos: [f32; 3],
    pub diffuse: u32,
    pub uv: [[f32; 2]; 2],
}

/// The geometry a fast draw takes: polygons of the fast path's level geometry (polygon numbers of
/// [`RenderDevice::set_fast_world`], each fanned from its first corner), or vertices of this frame (performance phase
/// G2, `fast path` §3a).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FastPolys<'a> {
    /// The polygons `start .. end`.
    Range { start: u32, end: u32 },
    /// These polygons, in this order.
    List(&'a [u32]),
    /// Geometry of this frame (models, particles, marks, the sky, shadows; the draw's [`FastDraw::world`] is not
    /// read): `vertices` relative to the origin the draw's transforms are made for, the triangles as `indices` into
    /// them (three per triangle), and with DLSS each vertex's position in the previous frame relative to the same
    /// origin (`previous`, as many as `vertices`; `None`: the vertices did not move).
    Frame {
        vertices: &'a [FastVertex],
        indices: &'a [u32],
        previous: Option<&'a [[f32; 3]]>,
    },
}

/// Tactical view only. Coordinates are relative to the eye. A zero range
/// leaves the original renderer and all portrait and menu passes untouched.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TacticalSight {
    /// Camera focus and width of the soft opening.
    pub focus: [f32; 4],
    /// Lead character and colour range.
    pub actor: [f32; 4],
}

impl TacticalSight {
    /// Stable midpoint of the dithered opening in fast.wgsl. Picking uses
    /// it instead of the grain so a stationary cursor never oscillates.
    pub fn cut(&self, p: [f32; 3], n: [f32; 3]) -> bool {
        if self.actor[3] <= 0. || self.focus[3] <= 0. {
            return false;
        }
        let opens = |q: [f32; 4], radius: f32| {
            // Only a plane between the lens and subject can hide them.
            // Walls flanking the ray must remain solid at wide zoom.
            let eye = n.iter().zip(p).map(|(a, b)| a * b).sum::<f32>();
            let end = n.iter().zip(q).map(|(a, b)| a * b).sum::<f32>() - eye;
            if eye * end <= 0. || end.abs() < 3. {
                return false;
            }
            let span = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).max(1.);
            let t = (p[0] * q[0] + p[1] * q[1] + p[2] * q[2]) / span;
            if p[2] <= q[2] - 30. || (t - 1.) * span.sqrt() >= -16. {
                return false;
            }
            if -q[2] > 0.825 * span.sqrt()
                && span.sqrt() > 612.5
                && n[2].abs() > 0.71
                && p[2] - q[2] > 157.
            {
                return true;
            }
            // Match aperture() in fast.wgsl so a visible ledge can be clicked.
            let smooth = |x: f32| {
                let t = x.clamp(0., 1.);
                t * t * (3. - 2. * t)
            };
            let ledge =
                smooth((n[2].abs() - 0.72) / 0.22) * (1. - smooth((p[2] - q[2] - 30.) / 62.));
            let wide = radius * (0.35 + t * 0.65).clamp(0.35, 1.);
            let width = (wide + (wide.min(24.) - wide) * ledge) * 0.92;
            let d2 = (0..3)
                .map(|i| (p[i] - q[i] * t.clamp(0., 1.)).powi(2))
                .sum::<f32>();
            d2 < width * width
        };
        opens(self.focus, self.focus[3]) || opens(self.actor, 110.)
    }
}

/// A draw of the fast path: polygons of the level geometry the device holds, transformed by
/// the GPU, drawn with the device's current states (as [`RenderDevice::draw`] would draw them) and its textures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FastDraw<'a> {
    pub sight: TacticalSight,
    /// The geometry's origin relative to the eye, used while ray tracing is off (with it on, the frame's own is).
    pub offset: [f32; 3],
    /// The level geometry's id ([`RenderDevice::fast_world`]).
    pub world: u64,
    pub polygons: FastPolys<'a>,
    /// Row-major 4 × 4 matrix from a position of the geometry (relative to its origin, w = 1) to the back buffer's clip
    /// space: `x/w`, `y/w` in −1..1 over the back buffer (y up, pixel centres at +½ of the stream's integer positions),
    /// `z/w` the device z of the exact path.
    pub transform: [[f64; 4]; 4],
    /// The previous frame's transform of the same geometry (DLSS motion vectors; `None`: no motion).
    pub previous: Option<[[f64; 4]; 4]>,
    /// Coordinate set 0 as drawn: `u · scale + offset` (`[scale, offset u, offset v]`).
    pub uv0: [f32; 3],
    /// The narrowed rectangle `[x, y, w, h]` in back-buffer pixels (cut with the viewport); `None`: the viewport.
    pub scissor: Option<[u32; 4]>,
    /// What the surface is made of, `None` for a draw that shows no surface of its own.
    pub surface: Option<Surface>,
}

/// Errors of device creation and read-back.
#[derive(Debug, thiserror::Error)]
pub enum DeviceError {
    #[error("no GPU adapter available: {0}")]
    NoAdapter(String),
    #[error("device request failed: {0}")]
    RequestDevice(String),
    #[error("surface: {0}")]
    Surface(String),
    #[error("read-back failed: {0}")]
    Readback(String),
    #[error("invalid request: {0}")]
    Invalid(String),
}

/// How finished pictures reach the display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VSync {
    /// Wait for the vertical blank.
    #[default]
    On,
    /// Show a picture at once. It can tear.
    Off,
    /// Wait for the vertical blank, but show a late picture at once.
    Adaptive,
    /// Never wait: the newest picture is shown at the vertical blank and older ones are dropped.
    Newest,
}

impl VSync {
    pub const ALL: [Self; 4] = [Self::On, Self::Off, Self::Adaptive, Self::Newest];
}

/// The engine's interface to the renderer. Requests are executed in order; states persist
/// until changed; the back buffer and the depth buffer persist across presents and change only by draws, clears
/// and back-buffer writes.
pub trait RenderDevice {
    /// Back-buffer size.
    fn size(&self) -> (u32, u32);
    /// Changes the back-buffer size (a display mode change at run time, `menus` §10.4.3): the next frame is
    /// drawn whole at `w × h`. The new back buffer and depth buffer start cleared (black, depth 1) and the viewport
    /// covers the whole new buffer; textures and the other states are kept. A device that cannot change its size
    /// returns an error and keeps its size.
    fn resize(&mut self, _w: u32, _h: u32) -> Result<(), DeviceError> {
        Err(DeviceError::Invalid(
            "this device cannot change its back-buffer size".into(),
        ))
    }
    fn create_texture(&mut self, id: TextureId, desc: TextureDesc) -> Result<(), DeviceError>;
    /// Replace a region of one level; `data` holds rows top to bottom, tightly packed, in the texture's format.
    fn upload_texture(
        &mut self,
        id: TextureId,
        level: u32,
        rect: Rect,
        data: &[u8],
    ) -> Result<(), DeviceError>;
    fn release_texture(&mut self, id: TextureId);
    fn set_texture(&mut self, stage: usize, id: Option<TextureId>);
    fn set_render_state(&mut self, state: RenderState);
    fn set_stage_state(&mut self, stage: usize, state: StageState);
    fn set_viewport(&mut self, viewport: Viewport);
    fn begin_scene(&mut self) {}
    fn end_scene(&mut self) {}
    /// `rects` `None` clears the whole viewport.
    fn clear(
        &mut self,
        rects: Option<&[ClearRect]>,
        flags: ClearFlags,
        color: Argb,
        z: f32,
        stencil: u32,
    );
    fn draw(&mut self, call: &DrawCall<'_>);
    /// CPU write into the back buffer: `data` rows top to bottom in `X8R8G8B8` (bytes B, G, R, X).
    fn write_back_buffer(&mut self, rect: Rect, data: &[u8]) -> Result<(), DeviceError>;
    fn set_gamma_ramp(&mut self, ramp: &GammaRamp);
    /// Layer hint (ffp §17).
    fn set_layer(&mut self, _layer: Layer) {}
    /// The world pass may use a larger target. Finish it before any UI draws.
    fn set_image_quality(&mut self, _settings: vtm_formats::config::ImageQuality) {}
    /// Optional lower resolution of the 3D scene. The UI and output still use the back buffer.
    fn set_world_resolution(&mut self, _size: Option<(u32, u32)>) {}

    /// Use the cheaper light passes without resizing the world image.
    fn set_fast_lighting(&mut self, _enabled: bool) {}
    fn begin_world_image(&mut self) {}
    /// Called right after [`RenderDevice::begin_world_image`]: whether [`RenderDevice::illuminate_room`] will light
    /// this frame's world. With DLSS on the lights are then worked out before the scene is enlarged.
    fn expect_atmosphere(&mut self, _on: bool) {}
    /// Light and scatter the scene colour before sharpening or drawing the interface.
    fn illuminate_room(
        &mut self,
        _light: &crate::atmosphere::Frame,
        _view: &crate::world3d::scene::WorldView,
    ) {
    }
    fn finish_world_image(&mut self, _output_rect: [u32; 4]) {}
    /// The anti-aliasing setting ([`AntiAlias`], `anti alias` §4): takes effect at once (the scene's targets and pipelines are made
    /// anew, as at a resize, after the pending requests are carried out). Returns the samples per pixel in effect,
    /// which is lower than asked when the adapter cannot do more. A device without it keeps 1.
    fn set_anti_alias(&mut self, _aa: AntiAlias) -> u32 {
        1
    }
    /// Whether DLSS can be used on this device. A device without it says no.
    fn dlss_available(&self) -> bool {
        false
    }
    /// The DLSS setting ([`Dlss`], `dlss` §5): takes effect at once (the feature and the scene's targets
    /// are made anew, after the pending requests are carried out). Returns the render size in effect, `None` when the
    /// scene is drawn as without DLSS (Off, or DLSS not available).
    fn set_dlss(&mut self, _dlss: Dlss) -> Option<(u32, u32)> {
        None
    }
    /// The DLSS mode the device draws the scene with now ([`Dlss::OFF`] when it draws without DLSS, whatever was
    /// asked: a mode NGX could not make, DLSS unavailable). `dlss` rev 2 §7 names this state.
    fn dlss_mode(&self) -> Dlss {
        Dlss::OFF
    }
    /// Actual size of the 3D input before DLSS reconstructs the output.
    fn dlss_input_size(&self) -> Option<(u32, u32)> {
        None
    }
    /// Whether the device draws the scene with DLSS now, so that scene draws should carry previous positions
    /// ([`RenderDevice::set_motion`]).
    fn motion_wanted(&self) -> bool {
        false
    }
    /// The previous-frame screen positions of the vertices of the next draw, one per vertex index of its vertex data:
    /// x and y in back-buffer pixels (the stream's coordinates) and the
    /// previous rhw (1 / the previous homogeneous w, as the vertex's own rhw), with which the previous position is
    /// interpolated perspective-correctly across a triangle. `None`: the next draw has none (no motion). Taken by the
    /// next draw only. A device without DLSS ignores it.
    fn set_motion(&mut self, _prev: Option<&[[f32; 3]]>) {}
    /// A draw with the previous-frame screen positions of its vertices ([`RenderDevice::set_motion`]): the same as
    /// `set_motion(Some(prev))` followed by `draw(call)`, which is what it does unless a device reads `prev` where it
    /// is instead of keeping a copy for the next draw.
    fn draw_with_motion(&mut self, call: &DrawCall<'_>, prev: &[[f32; 3]]) {
        self.set_motion(Some(prev));
        self.draw(call);
    }
    /// Marks the next DLSS evaluation as a reset (a location change, a load, a camera cut).
    fn dlss_reset(&mut self) {}
    /// Whether hardware ray tracing can be used on this device. A device without it
    /// says no.
    fn rt_available(&self) -> bool {
        false
    }
    /// The ray-tracing setting: takes effect at once; Off releases every ray-tracing resource.
    /// Returns the step in effect ([`RayTracing::OFF`] where ray tracing is unavailable).
    fn set_rt(&mut self, _rt: RayTracing) -> RayTracing {
        RayTracing::OFF
    }
    /// The ray-tracing step the device draws the scene with now.
    fn rt_mode(&self) -> RayTracing {
        RayTracing::OFF
    }
    /// The world view of a frame starts that has passes after it (an atmosphere) but no ray tracing, which keeps a
    /// G-buffer of its own: the device keeps the normal and the kind of the surface at every pixel its fast draws show
    /// until [`RenderDevice::finish_world_image`].
    fn surfaces_begin(&mut self) {}
    /// The kind of each polygon of the fast path's level geometry `id` ([`RenderDevice::set_fast_world`]) for the scene
    /// of rays: 0 left out, 1 opaque, 2 alpha-tested. Kept until the geometry is replaced.
    fn rt_world_kinds(&mut self, _id: u64, _kinds: &[u8]) {}
    /// The static part and resident materials match the polygon order of rt_world_kinds.
    fn rt_materials(
        &mut self,
        _arena: &crate::world3d::arena::FrameArena,
        _groups: &[RtMaterial],
        _mirrors: bool,
    ) {
    }
    /// The world view of a frame starts: its draws until [`RenderDevice::rt_world_end`] write the G-buffer.
    fn rt_world_begin(&mut self, _frame: &RtFrame<'_>) {}
    /// What the following fast draws show.
    fn rt_surface(&mut self, _surface: RtSurface) {}
    /// The world view's draws end: the device traces, denoises and composites into the scene colour
    /// before anything drawn after it (head views, the UI).
    fn rt_world_end(&mut self) {}
    /// Forgets the scene for rays and the denoiser's history (a location change, a load, a removal of things; §8.3).
    fn rt_reset(&mut self) {}
    /// The GPU time of the last frame's ray-tracing passes, ms, while GPU timing is on.
    fn rt_gpu_ms(&self) -> Option<f64> {
        None
    }
    /// The fast path's level geometry the device holds: its id and origin (the world
    /// position its vertices are relative to). `None`: none, or no fast path.
    fn fast_world(&self) -> Option<(u64, [f64; 3])> {
        None
    }
    /// Replaces the fast path's level geometry: `vertices` (relative to `origin`) and the end of each polygon in them
    /// (`polygon_ends`, ascending). Returns whether the device holds it now (a device without a fast path: no).
    fn set_fast_world(
        &mut self,
        _id: u64,
        _origin: [f64; 3],
        _vertices: &[FastVertex],
        _polygon_ends: &[u32],
    ) -> bool {
        false
    }
    /// Draws `draw` on the fast path with the current states and textures. Returns `false`, having drawn nothing, when
    /// the device cannot (no fast path, another geometry, a state the fast shader does not cover): the caller then
    /// draws it on the exact path.
    fn draw_fast(&mut self, _draw: &FastDraw<'_>) -> bool {
        false
    }
    /// Draws a shadow's silhouette image
    /// into texture `id` with the GPU: the texture's level 0 black, white where a triangle of `tris` (image coordinates,
    /// x right, y down, 0 … the texture's side) covers a texel's centre, as [`crate::world3d::shadow::rasterize`] draws
    /// it on the CPU. Draws that sample the texture before this request see its former contents. Returns `false`,
    /// having changed nothing, when the device cannot (no GPU silhouettes, an unknown texture or another size): the
    /// caller then draws the image on the CPU and uploads it.
    fn draw_silhouette(&mut self, _id: TextureId, _tris: &[[[f64; 2]; 3]]) -> bool {
        false
    }
    /// The window's drawable size in pixels and the rectangle `[x, y, width, height]` of it that shows the back
    /// buffer (the rest is black): what the next presents show. Devices without a window ignore it.
    fn set_output(&mut self, _surface: (u32, u32), _image: [u32; 4]) {}
    /// The image the window's output pass draws last over every following present ([`OutputOverlay`]), or none.
    /// Devices without a window ignore it.
    fn set_output_overlay(&mut self, _overlay: Option<&OutputOverlay>) {}
    /// Draws an interface list over everything drawn so far, after DLSS and the world's resolve, at the size of the
    /// output and in the colours of [`Layer::Ui`] (see [`crate::ui2d`]). Captures contain it. Whether the device can.
    fn draw_ui(
        &mut self,
        _frame: &crate::ui2d::UiFrame,
        _textures: &crate::ui2d::UiTextures,
    ) -> bool {
        false
    }
    /// Draws the line around `frame`'s objects into the finished picture, after DLSS and the world's resolve and
    /// below the interface. The world's depth is only read. `false`: this device cannot.
    fn draw_outlines(&mut self, _frame: &crate::outline::OutlineFrame) -> bool {
        false
    }
    /// Makes a texture of [`crate::ui2d::UiTextures::target`] the output, cleared to a straight `0xAARRGGBB` colour,
    /// until [`RenderDevice::end_ui_target`]. `false`: nothing happened (unknown texture, or one is open already).
    fn begin_ui_target(
        &mut self,
        _texture: crate::ui2d::UiTexture,
        _textures: &crate::ui2d::UiTextures,
        _clear_argb: u32,
    ) -> bool {
        false
    }
    /// The screen is the output again. A present and a new size do this by themselves.
    fn end_ui_target(&mut self) {}
    /// Whether this device holds pixels for the texture (a target: that it was drawn once).
    fn ui_target_ready(&self, _texture: crate::ui2d::UiTexture) -> bool {
        false
    }
    /// The window's present mode from the next present on: on the display's vertical blank
    /// with `vsync`, else without waiting for it; the window's surface is configured anew when the mode changes. The
    /// same call on every backend. Devices without a window ignore it.
    fn set_vsync(&mut self, _vsync: bool) {}
    /// Like [`RenderDevice::set_vsync`] with the finer choices of [`VSync`]. One the display cannot do presents on
    /// the vertical blank.
    fn set_sync(&mut self, sync: VSync) {
        self.set_vsync(sync != VSync::Off);
    }
    /// Whether the window's display can present this way.
    fn offers_sync(&self, sync: VSync) -> bool {
        matches!(sync, VSync::On | VSync::Off)
    }
    /// Waits for the window's next picture now instead of in [`RenderDevice::present`], with one frame at most
    /// waiting for the display from then on. The caller reads the input after it, so a frame shows the newest input.
    /// Devices without a window ignore it.
    fn await_picture(&mut self) {}
    /// Ends a frame (shows it, through the gamma ramp, when the device has a window).
    fn present(&mut self) -> Result<(), DeviceError>;
    /// The time the last [`RenderDevice::present`] was blocked on the display: getting the window's next surface
    /// texture and the present call (with vsync, the wait for the vertical blank and the compositor;
    /// `perf hud` rev 4 §3 "wait"). Zero for a device without a window.
    fn display_wait(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
    /// Turns the timing of the frames' GPU work on or off (`perf hud` rev 4 §3 "GPU" bracket, the F12
    /// overlay while it is on). The timestamp queries and their read-back buffers exist only while it is on; off, the
    /// device records and submits exactly what it did without it. Devices without a window, or whose adapter
    /// lacks timestamp queries, ignore it.
    fn set_gpu_timing(&mut self, _on: bool) {}
    /// The GPU times of the frames whose timestamps came back since the last call, never waiting for the GPU; `None`
    /// while timing is off or not possible (no timestamp queries: the overlay shows `n/a`).
    fn gpu_times(&mut self) -> Option<GpuTimes> {
        None
    }
    /// Orders a copy of the back buffer that is read in a later frame. False when none was ordered.
    fn ask_scene(&mut self) -> bool {
        false
    }
    /// The ordered copy once it has arrived. Never waits.
    fn take_scene(&mut self) -> Option<RgbImage> {
        None
    }
    /// The back buffer as it is now (what a shot records; never through the gamma ramp).
    fn read_back_buffer(&mut self) -> Result<RgbImage, DeviceError>;
    /// The back buffer through the current gamma ramp (the gamma view, device stream §6.4).
    fn read_gamma_view(&mut self) -> Result<RgbImage, DeviceError>;
}
