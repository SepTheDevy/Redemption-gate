//! The UI quad and the full-screen tint quad: vertices, texture coordinates, diffuse colour and device states.

use crate::device::{
    Address, ArgSource, Argb, Blend, CmpFunc, Cull, Filter, MipFilter, Primitive, RenderState,
    Shade, StageState, TexArg, TexOp, VertexFormat, ZEnable,
};

use super::mapping::{Output, Shift, VRect};

/// Depth of every UI quad vertex.
pub const UI_Z: f32 = 0.1;
/// Depth of the tint quad.
pub const TINT_Z: f32 = 0.0;
/// Diffuse R = G = B of the shadow pass.
pub const SHADOW_GREY: u8 = 16;
/// Offset of the shadow pass in layout space: left and down.
pub const SHADOW_OFFSET: f32 = -1.5;
/// Bytes per vertex of `XYZRHW | DIFFUSE | TEX1`.
pub const STRIDE: usize = 28;
/// Vertices of every 2D draw (a triangle fan, §4.1, §11).
pub const VERTICES: usize = 4;
/// The primitive of every 2D draw.
pub const PRIMITIVE: Primitive = Primitive::TriangleFan;

/// `D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX1`.
pub fn vertex_format() -> VertexFormat {
    VertexFormat {
        xyzrhw: true,
        diffuse: true,
        tex_sizes: vec![2],
        ..Default::default()
    }
}

/// One pre-transformed vertex.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rhw: f32,
    pub diffuse: Argb,
    pub u: f32,
    pub v: f32,
}

/// The vertex bytes of a draw (x, y, z, rhw, the diffuse word, u, v; little-endian).
pub fn encode(vs: &[UiVertex]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vs.len() * STRIDE);
    encode_into(vs, &mut out);
    out
}

/// [`encode`] into a kept list (cleared first; performance phase 2d: the 2D pass allocates nothing per draw).
pub fn encode_into(vs: &[UiVertex], out: &mut Vec<u8>) {
    out.clear();
    for v in vs {
        for f in [v.x, v.y, v.z, v.rhw] {
            out.extend_from_slice(&f.to_le_bytes());
        }
        let d = v.diffuse;
        let word =
            u32::from(d.a) << 24 | u32::from(d.r) << 16 | u32::from(d.g) << 8 | u32::from(d.b);
        out.extend_from_slice(&word.to_le_bytes());
        out.extend_from_slice(&v.u.to_le_bytes());
        out.extend_from_slice(&v.v.to_le_bytes());
    }
}

/// A colour component computed as a real 0 .. 255, rounded to the nearest integer, ties to even.
pub fn component(v: f64) -> u8 {
    v.clamp(0.0, 255.0).round_ties_even() as u8
}

/// The image a 2D draw shows: a caller-chosen identifier (see `frame::ImageSource`).
pub type ImageId = u64;

/// One UI quad: an image shown on a virtual-screen rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiQuad {
    pub image: ImageId,
    pub rect: VRect,
    /// Texture coordinates u at the left and right edges.
    pub u0: f32,
    pub u1: f32,
    /// Texture coordinate v at the top edge (v = 0 at the bottom edge).
    pub v1: f32,
    pub diffuse: Argb,
    pub shift: Shift,
}

impl UiQuad {
    /// A quad of `w × h` units showing texels 0 .. |w| − 1 by 0 .. h − 1 of a `tw × th` texture at one texel per unit,
    /// its bottom left corner at layout position `(x, y)`. A negative `w` shows the texture mirrored
    /// (u0 = |w| / tw, u1 = 0, §17 item 4). `None` for an empty quad (w = 0 or h ≤ 0: no shipped quad has one; a
    /// non-positive height is implementation-defined in `nui` §5 and not drawn here).
    pub fn layout(
        image: ImageId,
        x: f32,
        y: f32,
        w: i32,
        h: i32,
        tex: (u32, u32),
        alpha: u8,
    ) -> Option<UiQuad> {
        if w == 0 || h <= 0 || tex.0 == 0 || tex.1 == 0 {
            return None;
        }
        let aw = w.unsigned_abs();
        let span = aw as f32 / tex.0 as f32;
        let (u0, u1) = if w < 0 { (span, 0.0) } else { (0.0, span) };
        Some(UiQuad {
            image,
            rect: VRect::from_layout(x, y, aw as f32, h as f32),
            u0,
            u1,
            v1: h as f32 / tex.1 as f32,
            diffuse: Argb::new(alpha, 255, 255, 255),
            shift: Shift::HalfPixel,
        })
    }

    /// The shadow pass of this quad: moved by −1.5, −1.5 in layout space, diffuse R = G = B = 16, same alpha.
    pub fn shadow(&self) -> UiQuad {
        UiQuad {
            rect: self.rect.moved_layout(SHADOW_OFFSET, SHADOW_OFFSET),
            diffuse: Argb::new(self.diffuse.a, SHADOW_GREY, SHADOW_GREY, SHADOW_GREY),
            ..*self
        }
    }

    /// The same quad drawn without the half-pixel shift (icons of active powers, §3.2 exception).
    pub fn unshifted(self) -> UiQuad {
        UiQuad {
            shift: Shift::None,
            ..self
        }
    }

    /// The four vertices in the order of §4.1: (L, B), (R, B), (R, T), (L, T).
    pub fn vertices(&self, out: &Output) -> [UiVertex; 4] {
        let r = self.rect;
        let corner = |x: f32, y: f32, u: f32, v: f32| {
            let [px, py] = out.vertex(x, y, self.shift);
            UiVertex {
                x: px,
                y: py,
                z: UI_Z,
                rhw: 1.0,
                diffuse: self.diffuse,
                u,
                v,
            }
        };
        [
            corner(r.left, r.bottom, self.u0, 0.0),
            corner(r.right, r.bottom, self.u1, 0.0),
            corner(r.right, r.top, self.u1, self.v1),
            corner(r.left, r.top, self.u0, self.v1),
        ]
    }
}

/// The full-screen tint quad: darkens the frame to dest · (1 − g / 255).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TintQuad {
    /// The white texture (`materials/General/shellSprite_white.tga`, 8 x 8 `R5G6B5`, 4 levels).
    pub image: ImageId,
    /// The grey level g of the diffuse colour (g, g, g, g).
    pub grey: u8,
}

impl TintQuad {
    /// Vertices (0, 0), (0, H), (W, H), (W, 0) in output pixels, no scaling and no shift, z = 0, rhw = 1, texture
    /// coordinates (0, 0), (0, 1), (1, 1), (1, 0).
    pub fn vertices(&self, out: &Output) -> [UiVertex; 4] {
        let (w, h) = (out.width as f32, out.height as f32);
        let g = self.grey;
        let corner = |x: f32, y: f32, u: f32, v: f32| UiVertex {
            x,
            y,
            z: TINT_Z,
            rhw: 1.0,
            diffuse: Argb::new(g, g, g, g),
            u,
            v,
        };
        [
            corner(0.0, 0.0, 0.0, 0.0),
            corner(0.0, h, 0.0, 1.0),
            corner(w, h, 1.0, 1.0),
            corner(w, 0.0, 1.0, 0.0),
        ]
    }
}

/// The full-screen flash quad of a camera flash: the material
/// `materials/General/whiteFlash.nam` (mode *addblend*, texture `white.tga`; `nam` §5.2: mode
/// `addparticle`, `world` §6: T·D added with ONE/ONE) with diffuse ARGB = (⌊ℓ⌋, ⌊R·ℓ/255⌋, ⌊G·ℓ/255⌋,
/// ⌊B·ℓ/255⌋), at the place and in the geometry of the tint quad (`2d` §11: the camera's other full-screen
/// overlays are drawn at the same point of the frame), before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlashQuad {
    /// A white texture (`white.tga`; the tint quad's white texture serves, T·D = D either way).
    pub image: ImageId,
    /// The diffuse colour.
    pub argb: Argb,
}

impl FlashQuad {
    /// The tint quad's vertices with the flash colour as diffuse.
    pub fn vertices(&self, out: &Output) -> [UiVertex; 4] {
        TintQuad {
            image: self.image,
            grey: 0,
        }
        .vertices(out)
        .map(|v| UiVertex {
            diffuse: self.argb,
            ..v
        })
    }
}

/// Which state set a 2D draw uses (`ui_states.tsv` classes U and F; `Flash` the camera flash of camera §9.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateClass {
    Ui,
    Tint,
    Flash,
}

/// The render states of a class. `TEXTUREFACTOR`, the alpha-test reference and function and the fog
/// parameters are left as they are (no UI stage reads them, alpha test is off, fog has no effect at z = 0).
pub fn render_states(class: StateClass) -> [RenderState; 12] {
    let (src, dst, zfunc) = match class {
        StateClass::Ui => (Blend::SrcAlpha, Blend::InvSrcAlpha, CmpFunc::Always),
        StateClass::Tint => (Blend::Zero, Blend::InvSrcColor, CmpFunc::LessEqual),
        // `world` §6 `addparticle`: ONE/ONE, LESSEQUAL, no depth write, cull NONE.
        StateClass::Flash => (Blend::One, Blend::One, CmpFunc::LessEqual),
    };
    [
        RenderState::AlphaBlendEnable(true),
        RenderState::SrcBlend(src),
        RenderState::DestBlend(dst),
        RenderState::AlphaTestEnable(false),
        RenderState::ZEnable(ZEnable::True),
        RenderState::ZFunc(zfunc),
        RenderState::ZWriteEnable(false),
        RenderState::ZBias(0),
        RenderState::CullMode(Cull::None),
        RenderState::FogEnable(false),
        RenderState::SpecularEnable(false),
        RenderState::ShadeMode(Shade::Gouraud),
    ]
}

/// The texture-stage states of a class: `(stage, state)`.
pub fn stage_states(class: StateClass) -> [(usize, StageState); 13] {
    let mip = match class {
        StateClass::Ui => MipFilter::None,
        StateClass::Tint | StateClass::Flash => MipFilter::Point,
    };
    let tex = TexArg::plain(ArgSource::Texture);
    let dif = TexArg::plain(ArgSource::Diffuse);
    [
        (0, StageState::ColorOp(TexOp::Modulate)),
        (0, StageState::ColorArg1(tex)),
        (0, StageState::ColorArg2(dif)),
        (0, StageState::AlphaOp(TexOp::Modulate)),
        (0, StageState::AlphaArg1(tex)),
        (0, StageState::AlphaArg2(dif)),
        (0, StageState::AddressU(Address::Clamp)),
        (0, StageState::AddressV(Address::Clamp)),
        (0, StageState::MagFilter(Filter::Linear)),
        (0, StageState::MinFilter(Filter::Linear)),
        (0, StageState::MipFilter(mip)),
        (0, StageState::TexCoordIndex(0)),
        (1, StageState::ColorOp(TexOp::Disable)),
    ]
}
