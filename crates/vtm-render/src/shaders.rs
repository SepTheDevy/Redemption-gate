//! WGSL shader sources: the fixed-function emulation (draws and clears), the gamma post-pass and the stage-maths
//! self-test. Pipeline variants differ only in fixed-function blend and depth state (see `wgpu_device.rs`); the
//! per-draw texture-stage, fog and alpha-test state is data read by one shader.

use crate::raster::{MOTION_WORDS, PLANES};

/// 32-bit words of per-draw parameters.
pub const PARAM_WORDS: usize = 64;

const COMMON: &str = include_str!("shaders/common.wgsl");
const DRAW: &str = include_str!("shaders/draw.wgsl");
const POST: &str = include_str!("shaders/post.wgsl");
const SELFTEST: &str = include_str!("shaders/selftest.wgsl");
const SEED: &str = include_str!("shaders/seed.wgsl");
const OVERLAY: &str = include_str!("shaders/overlay.wgsl");
const FAST: &str = include_str!("shaders/fast.wgsl");

fn header() -> String {
    format!(
        "const PARAM_WORDS: u32 = {PARAM_WORDS}u;\nconst TRI_PLANE_WORDS: u32 = {}u;\n",
        3 * PLANES
    )
}

/// Draw and clear shaders.
pub fn draw_source() -> String {
    format!("{}{COMMON}\n{DRAW}", header())
}

/// The draw shader of the scene with anisotropic filtering (anti-aliasing on; engine addition): [`draw_source`] with
/// two samplers and, in a stage whose word 15 is set (all filters linear, an address mode a sampler has), the
/// hardware's anisotropic sample in place of the rules of ffp §5.3 / §5.4. Off uses [`draw_source`] unchanged.
pub fn draw_source_anisotropic() -> String {
    let src = draw_source();
    let decl = "@group(1) @binding(1) var tex1: texture_2d<f32>;\n";
    let at = "    let uv = uv_at(t, s, px - o);\n";
    assert!(src.contains(decl) && src.contains(at), "draw.wgsl anchors");
    src.replacen(
        decl,
        &format!(
            "{decl}@group(1) @binding(2) var samp0: sampler;\n@group(1) @binding(3) var samp1: sampler;\n"
        ),
        1,
    )
    .replacen(at, &format!("{at}{ANISOTROPIC_SAMPLE}"), 1)
}

/// Word 15 of a stage set: the stage's texture through its anisotropic sampler, the gradients one pixel right and
/// one pixel down from the triangle's planes.
const ANISOTROPIC_SAMPLE: &str = "    if (pu(d, b + 15u) != 0u) {
        let gx = uv_at(t, s, px - o + vec2<f32>(1.0, 0.0)) - uv;
        let gy = uv_at(t, s, px - o + vec2<f32>(0.0, 1.0)) - uv;
        if (s == 0u) {
            return textureSampleGrad(tex0, samp0, uv, gx, gy);
        }
        return textureSampleGrad(tex1, samp1, uv, gx, gy);
    }
";

/// The draw shader of the scene with DLSS on (engine extension, `dlss` §5): `base` ([`draw_source`] or
/// [`draw_source_anisotropic`]) drawing into the render-size scene target. A stream position `p` (back-buffer pixels,
/// centres at integers) is placed at `(p + ½) · scale + jitter` of the render target; a fragment's attributes are
/// those of the stream point under its sample, `(⌊pos⌋ + ½ − jitter) / scale − ½`. The texture level is the one ffp
/// §5.4 chooses at the render size (its 2 x 2 block of render pixels) plus the mip bias of the DLSS guide,
/// log2(render width / output width) − 1 (rev 2 §5; −1 for DLAA), in every stage, the anisotropic one included.
/// Besides the colour it writes the motion vector (location 1, render pixels: the previous position of the same
/// surface point minus its position now, without the jitter) and its depth as a colour (location 2, the depth input
/// of DLSS). Off never uses it.
pub fn draw_source_dlss(base: &str) -> String {
    let decl = "@group(1) @binding(1) var tex1: texture_2d<f32>;\n";
    let vs = "    let fb = p + vec2<f32>(0.5) + globals.jitter;\n    var out: VOut;\n    out.pos = vec4<f32>(fb.x / globals.size.x * 2.0 - 1.0, 1.0 - fb.y / globals.size.y * 2.0, 0.5, 1.0);\n";
    let px = "    let px = floor(in.pos.xy);\n";
    let fout = "    @location(0) color: vec4<f32>,\n";
    let fs_end =
        "    out.depth = depth16(clamp(z - tris[t].zbias, 0.0, 1.0)) / 65535.0;\n    return out;\n";
    // `dlss` rev 2 §5: the texture level at the render size, with the guide's bias.
    let block = "    let blk = floor(px * 0.5) * 2.0 - o;\n    let u0 = uv_at(t, s, blk);\n    let ux = uv_at(t, s, blk + vec2<f32>(1.0, 0.0));\n    let uy = uv_at(t, s, blk + vec2<f32>(0.0, 1.0));\n";
    let lambda = "    let lambda = log2(rho);\n";
    let clear_end = "    out.depth = pf(in.slot, 4u);\n    return out;\n";
    for a in [decl, vs, px, fout, fs_end, clear_end, block, lambda] {
        assert!(base.contains(a), "draw.wgsl anchor {a:?}");
    }
    // The anisotropic sample's gradients (anti-aliasing step on): one render pixel right and down, with the bias.
    let base = if ANISOTROPIC_GRADIENTS.iter().all(|(a, _)| base.contains(a)) {
        ANISOTROPIC_GRADIENTS
            .iter()
            .fold(base.to_string(), |b, (a, r)| b.replacen(a, r, 1))
    } else {
        base.to_string()
    };
    base.replacen(block, DLSS_BLOCK, 1)
        .replacen(lambda, "    let lambda = log2(rho) + dlss.bias;\n", 1)
        .replacen(
        decl,
        &format!("{decl}const MOTION_WORDS: u32 = {MOTION_WORDS}u;\n{DLSS_DECL}"),
        1,
    )
        .replacen(vs, DLSS_VS, 1)
        .replacen(px, DLSS_PX, 1)
        .replacen(
            fout,
            &format!("{fout}    @location(1) motion: vec4<f32>,\n    @location(2) zcopy: vec4<f32>,\n"),
            1,
        )
        .replacen(
            fs_end,
            "    out.depth = depth16(clamp(z - tris[t].zbias, 0.0, 1.0)) / 65535.0;\n    out.motion = vec4<f32>(dlss_motion(t, dd, px), 0.0, 0.0);\n    out.zcopy = vec4<f32>(out.depth, 0.0, 0.0, 0.0);\n    return out;\n",
            1,
        )
        .replacen(
            clear_end,
            "    out.depth = pf(in.slot, 4u);\n    out.motion = vec4<f32>(0.0);\n    out.zcopy = vec4<f32>(out.depth, 0.0, 0.0, 0.0);\n    return out;\n",
            1,
        )
}

/// The 2 x 2 block of the texture level (ffp §5.4) taken at the render size: the block of
/// render pixels holding the fragment's, its top-left pixel and that pixel's right and lower neighbours as stream
/// points.
const DLSS_BLOCK: &str =
    "    let rp = round((px + vec2<f32>(0.5)) * dlss.scale + dlss.jitter - vec2<f32>(0.5));
    let rb = floor(rp * 0.5) * 2.0;
    let blk = (rb + vec2<f32>(0.5) - dlss.jitter) / dlss.scale - vec2<f32>(0.5) - o;
    let u0 = uv_at(t, s, blk);
    let ux = uv_at(t, s, blk + vec2<f32>(1.0 / dlss.scale.x, 0.0));
    let uy = uv_at(t, s, blk + vec2<f32>(0.0, 1.0 / dlss.scale.y));
";

/// The anisotropic sample's gradients in the DLSS variant: over one render pixel, scaled by 2^bias (the same level
/// bias as [`DLSS_BLOCK`]'s).
const ANISOTROPIC_GRADIENTS: [(&str, &str); 2] = [
    (
        "        let gx = uv_at(t, s, px - o + vec2<f32>(1.0, 0.0)) - uv;\n",
        "        let gx = (uv_at(t, s, px - o + vec2<f32>(1.0 / dlss.scale.x, 0.0)) - uv) * exp2(dlss.bias);\n",
    ),
    (
        "        let gy = uv_at(t, s, px - o + vec2<f32>(0.0, 1.0)) - uv;\n",
        "        let gy = (uv_at(t, s, px - o + vec2<f32>(0.0, 1.0 / dlss.scale.y)) - uv) * exp2(dlss.bias);\n",
    ),
];

/// The DLSS variant's bindings: the motion records (`raster::MOTION_WORDS` words per triangle) and the scene target's
/// scale, jitter, size and texture level bias.
const DLSS_DECL: &str = "struct DlssGlobals {
    scale: vec2<f32>,
    jitter: vec2<f32>,
    rsize: vec2<f32>,
    bias: f32,
    pad: f32,
}
@group(2) @binding(0) var<storage, read> mrec: array<u32>;
@group(2) @binding(1) var<uniform> dlss: DlssGlobals;

// The motion vector at stream point `px` (`dd` = px - plane origin) of triangle `t`, in render pixels: the previous
// homogeneous position interpolated perspective-correctly (`raster::MOTION_WORDS`), divided by its w, minus `px`.
fn dlss_motion(t: u32, dd: vec2<f32>, px: vec2<f32>) -> vec2<f32> {
    let b = t * MOTION_WORDS;
    if (mrec[b + 9u] == 0u) {
        return vec2<f32>(0.0);
    }
    let qx = bitcast<f32>(mrec[b]) + bitcast<f32>(mrec[b + 1u]) * dd.x + bitcast<f32>(mrec[b + 2u]) * dd.y;
    let qy = bitcast<f32>(mrec[b + 3u]) + bitcast<f32>(mrec[b + 4u]) * dd.x + bitcast<f32>(mrec[b + 5u]) * dd.y;
    let qw = bitcast<f32>(mrec[b + 6u]) + bitcast<f32>(mrec[b + 7u]) * dd.x + bitcast<f32>(mrec[b + 8u]) * dd.y;
    if (!(qw > 0.0)) {
        return vec2<f32>(0.0);
    }
    return (vec2<f32>(qx, qy) / qw - px) * dlss.scale;
}
";

const DLSS_VS: &str = "    let fb = (p + vec2<f32>(0.5)) * dlss.scale + dlss.jitter;
    var out: VOut;
    out.pos = vec4<f32>(fb.x / dlss.rsize.x * 2.0 - 1.0, 1.0 - fb.y / dlss.rsize.y * 2.0, 0.5, 1.0);
";

const DLSS_PX: &str = "    let px = (floor(in.pos.xy) + vec2<f32>(0.5) - dlss.jitter) / dlss.scale - vec2<f32>(0.5);\n";

/// The fast path's draw shader: the stage maths of [`draw_source`]
/// (`common.wgsl`, one source, R1) with the fast path's vertex and fragment entry points (`fast.wgsl`): the draw state
/// as pipeline-overridable constants, attributes, depth and texture filtering by the hardware. `fs_fast` draws the
/// scene without DLSS, `fs_fast_dlss` with it (and `vs_fast_dlss` reads each vertex's previous position);
/// `vs_silhouette` / `fs_silhouette` draw shadow silhouettes (`SIL_SIDE` the image side,
/// [`crate::world3d::shadow::IMAGE_SIDE`]).
pub fn fast_source() -> String {
    format!(
        "{}const SIL_SIDE: f32 = {}.0;\n{COMMON}\n{FAST}",
        header(),
        crate::world3d::shadow::IMAGE_SIDE
    )
}

/// Gamma post-pass.
pub fn post_source() -> String {
    POST.to_string()
}

/// The copy of the back buffer into the multisampled scene target (anti-aliasing).
pub fn seed_source() -> String {
    SEED.to_string()
}

/// The output overlay of the window (engine extension, `perf hud` §5).
pub fn overlay_source() -> String {
    OVERLAY.to_string()
}

/// Stage-maths self-test (compute).
pub fn selftest_source() -> String {
    format!("{}{COMMON}\n{SELFTEST}", header())
}
