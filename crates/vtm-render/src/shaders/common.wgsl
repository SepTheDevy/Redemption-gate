// Fixed-function maths shared by the draw shader and the self-test.
// Operation codes follow the order of `TexOp` in device.rs; argument codes are source | complement << 4 |
// alpha-replicate << 5 with sources DIFFUSE 0, CURRENT 1, TEXTURE 2, TFACTOR 3, SPECULAR 4.

const OP_DISABLE: u32 = 0u;
const OP_SELECTARG1: u32 = 1u;
const OP_SELECTARG2: u32 = 2u;
const OP_MODULATE: u32 = 3u;
const OP_MODULATE2X: u32 = 4u;
const OP_MODULATE4X: u32 = 5u;
const OP_ADD: u32 = 6u;
const OP_ADDSIGNED: u32 = 7u;
const OP_ADDSIGNED2X: u32 = 8u;
const OP_SUBTRACT: u32 = 9u;
const OP_ADDSMOOTH: u32 = 10u;
const OP_BLENDDIFFUSEALPHA: u32 = 11u;
const OP_BLENDTEXTUREALPHA: u32 = 12u;
const OP_BLENDFACTORALPHA: u32 = 13u;
const OP_BLENDTEXTUREALPHAPM: u32 = 14u;
const OP_BLENDCURRENTALPHA: u32 = 15u;
const OP_PREMODULATE: u32 = 16u;
const OP_MODULATEALPHA_ADDCOLOR: u32 = 17u;
const OP_MODULATECOLOR_ADDALPHA: u32 = 18u;
const OP_MODULATEINVALPHA_ADDCOLOR: u32 = 19u;
const OP_MODULATEINVCOLOR_ADDALPHA: u32 = 20u;
const OP_DOTPRODUCT3: u32 = 23u;

struct StageIn {
    diffuse: vec4<f32>,
    specular: vec4<f32>,
    tfactor: vec4<f32>,
    current: vec4<f32>,
    tex: vec4<f32>,
}

fn ff_arg(code: u32, i: StageIn) -> vec4<f32> {
    var v: vec4<f32>;
    switch (code & 15u) {
        case 0u: { v = i.diffuse; }
        case 1u: { v = i.current; }
        case 2u: { v = i.tex; }
        case 3u: { v = i.tfactor; }
        default: { v = i.specular; }
    }
    if ((code & 16u) != 0u) {
        v = vec4<f32>(1.0) - v;
    }
    if ((code & 32u) != 0u) {
        v = vec4<f32>(v.a);
    }
    return v;
}

// The blend alpha of the BLEND*ALPHA operations. As an alpha operation BLENDFACTORALPHA uses the texture's alpha
// (the device deviation of ffp §6.2).
fn ff_blend_alpha(op: u32, i: StageIn, for_alpha: bool) -> f32 {
    switch (op) {
        case 11u: { return i.diffuse.a; }
        case 12u: { return i.tex.a; }
        case 13u: { return select(i.tfactor.a, i.tex.a, for_alpha); }
        case 15u: { return i.current.a; }
        default: { return 0.0; }
    }
}

// One operation, component-wise (`a1a` = the alpha of argument 1, `al` = blend alpha, `ta` = texture alpha).
fn ff_op(op: u32, a1: vec3<f32>, a2: vec3<f32>, a1a: f32, al: f32, ta: f32) -> vec3<f32> {
    switch (op) {
        case 0u, 1u: { return a1; }
        case 2u, 16u: { return a2; }
        case 3u: { return a1 * a2; }
        case 4u: { return 2.0 * a1 * a2; }
        case 5u: { return 4.0 * a1 * a2; }
        case 6u: { return a1 + a2; }
        case 7u: { return a1 + a2 - vec3<f32>(0.5); }
        case 8u: { return 2.0 * (a1 + a2 - vec3<f32>(0.5)); }
        case 9u: { return a1 - a2; }
        case 10u: { return a1 + a2 - a1 * a2; }
        case 11u, 12u, 13u, 15u: { return a1 * al + a2 * (1.0 - al); }
        case 14u: { return a1 + a2 * (1.0 - ta); }
        case 17u: { return a1 + a1a * a2; }
        case 18u: { return a1 * a2 + vec3<f32>(a1a); }
        case 19u: { return a1 + (1.0 - a1a) * a2; }
        case 20u: { return (vec3<f32>(1.0) - a1) * a2 + vec3<f32>(a1a); }
        default: { return a1; }
    }
}

// One active stage (colour op not DISABLE): returns the clamped RGBA that becomes CURRENT.
fn ff_stage(cop: u32, c1c: u32, c2c: u32, aop: u32, a1c: u32, a2c: u32, i: StageIn) -> vec4<f32> {
    let c1 = ff_arg(c1c, i);
    let c2 = ff_arg(c2c, i);
    if (cop == OP_DOTPRODUCT3) {
        let d = 4.0 * dot(c1.rgb - vec3<f32>(0.5), c2.rgb - vec3<f32>(0.5));
        return clamp(vec4<f32>(d), vec4<f32>(0.0), vec4<f32>(1.0));
    }
    let rgb = ff_op(cop, c1.rgb, c2.rgb, c1.a, ff_blend_alpha(cop, i, false), i.tex.a);
    var a = i.current.a;
    if (aop != OP_DISABLE) {
        let x1 = ff_arg(a1c, i).a;
        let x2 = ff_arg(a2c, i).a;
        a = ff_op(aop, vec3<f32>(x1), vec3<f32>(x2), x1, ff_blend_alpha(aop, i, true), i.tex.a).x;
    }
    return clamp(vec4<f32>(rgb, a), vec4<f32>(0.0), vec4<f32>(1.0));
}

// Comparison `l OP r` with the D3DCMP order NEVER 0 .. ALWAYS 7.
fn ff_cmp(func: u32, l: u32, r: u32) -> bool {
    switch (func) {
        case 0u: { return false; }
        case 1u: { return l < r; }
        case 2u: { return l == r; }
        case 3u: { return l <= r; }
        case 4u: { return l > r; }
        case 5u: { return l != r; }
        case 6u: { return l >= r; }
        default: { return true; }
    }
}

// The alpha test: whether a pixel of alpha `a` is cut away. Bit 8 of the reference asks for the alpha from before the
// vertices' alpha `fade` thinned it, so a cut-out model keeps its outline while it fades.
fn ff_cut(func: u32, a: f32, fade: f32, reference: u32) -> bool {
    let whole = select(a, a / max(fade, 0.001), (reference & 256u) != 0u);
    let a8 = u32(floor(clamp(whole, 0.0, 1.0) * 255.0 + 0.5));
    return !ff_cmp(func, a8, reference & 255u);
}

// Table fog factor (modes: 1 EXP, 2 EXP2, 3 LINEAR), not clamped.
fn ff_table_fog(mode: u32, d: f32, start: f32, end: f32, density: f32) -> f32 {
    switch (mode) {
        case 1u: { return exp(-density * d); }
        case 2u: { return exp(-(density * d) * (density * d)); }
        case 3u: {
            if (end == start) {
                return select(0.0, 1.0, d < end);
            }
            return (end - d) / (end - start);
        }
        default: { return 1.0; }
    }
}
