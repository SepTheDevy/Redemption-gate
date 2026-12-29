// The fast path's draw shader. Appended to common.wgsl, whose stage
// maths (ffp §6 to §12: ff_stage, ff_cmp, ff_table_fog) it shares with the exact draw shader (draw.wgsl).
//
// Level geometry from a vertex buffer, transformed by the GPU; attributes, depth and texture filtering by the
// hardware. The draw state that does not vary within a pipeline is a pipeline-overridable constant; what varies per
// draw is the draw's record (FastRec), found by its instance index.

struct FastRec {
    // Geometry position (w = 1) -> back-buffer clip space, unjittered.
    m: mat4x4<f32>,
    // The previous frame's transform (DLSS motion vectors).
    prev: mat4x4<f32>,
    tfactor: vec4<f32>,
    // Fog colour RGB; w: 1 when `prev` holds a previous transform.
    fogc: vec4<f32>,
    // Fog start, end, density; w: the DLSS texture level bias.
    fog: vec4<f32>,
    // Coordinate set 0 as drawn: u * x + (y, z).
    uv0: vec4<f32>,
    // Back-buffer width and height; DLSS render size over output size, x and y.
    size: vec4<f32>,
    // The jitter in clip units per unit of w (x, y); z the byte of the surface's kind (surface.rs) as the alpha of
    // the G-buffer's albedo stores it; w unused.
    jit: vec4<f32>,
    // xyz the geometry's origin relative to the eye, for the normals of the G-buffer; w the bits of ray tracing's
    // G-buffer word (class << 24 | thing id). Zero while nothing needs them.
    rt: vec4<f32>,
    focus: vec4<f32>,
    actor: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> frec: array<FastRec>;
@group(1) @binding(0) var tex0: texture_2d<f32>;
@group(1) @binding(1) var tex1: texture_2d<f32>;
@group(1) @binding(2) var samp0: sampler;
@group(1) @binding(3) var samp1: sampler;

// The draw state of the pipeline (the operation and argument codes of common.wgsl).
override NSTAGES: u32 = 0u;
override S0_COP: u32 = 0u;
override S0_C1: u32 = 0u;
override S0_C2: u32 = 0u;
override S0_AOP: u32 = 0u;
override S0_A1: u32 = 0u;
override S0_A2: u32 = 0u;
override S0_TCI: u32 = 0u;
override S0_TEX: bool = false;
override S1_COP: u32 = 0u;
override S1_C1: u32 = 0u;
override S1_C2: u32 = 0u;
override S1_AOP: u32 = 0u;
override S1_A1: u32 = 0u;
override S1_A2: u32 = 0u;
override S1_TCI: u32 = 0u;
override S1_TEX: bool = false;
override SPECULAR: bool = false;
override FOG: bool = false;
// 0 vertex fog (the specular alpha), 1 EXP, 2 EXP2, 3 LINEAR.
override FOG_MODE: u32 = 0u;
override ALPHA_TEST: bool = false;
override ALPHA_FUNC: u32 = 7u;
override ALPHA_REF: u32 = 0u;
// Where a blended surface shows (RtWrite::Blended of fast.rs): 0 everywhere, 1 by its opacity, 2 by its light, 3 by
// both. 0 for every other draw.
override SHOWS: u32 = 0u;

struct FVOut {
    @builtin(position) @invariant pos: vec4<f32>,
    @location(0) diffuse: vec4<f32>,
    @location(1) uv0: vec2<f32>,
    @location(2) uv1: vec2<f32>,
    // The unjittered clip position (x, y, w) and the previous frame's (DLSS).
    @location(3) cur: vec3<f32>,
    @location(4) prev: vec3<f32>,
    @location(5) @interpolate(flat) tfactor: vec4<f32>,
    @location(6) @interpolate(flat) fogc: vec4<f32>,
    @location(7) @interpolate(flat) fog: vec4<f32>,
    @location(8) @interpolate(flat) motion_scale: vec2<f32>,
    // The G-buffer: the position relative to the eye and ray tracing's word.
    @location(9) wpos: vec3<f32>,
    @location(10) @interpolate(flat) rtid: u32,
    @location(11) @interpolate(flat) focus: vec4<f32>,
    @location(12) @interpolate(flat) actor: vec4<f32>,
    @location(13) @interpolate(flat) surface: f32,
    // Which way the rounded surface of a model faces, none for the flat walls of a level.
    @location(14) facing: vec3<f32>,
}

// Models hold the direction of each corner in their idle light map coordinates (`world3d::facing`).
const APART: f32 = 64.0;

fn rounded(t: vec2<f32>) -> vec3<f32> {
    if (t.x <= APART - 2.0) {
        return vec3<f32>(0.0);
    }
    let f = t - APART;
    let z = 1.0 - abs(f.x) - abs(f.y);
    let back = max(-z, 0.0);
    return normalize(vec3<f32>(f - select(vec2<f32>(-back), vec2<f32>(back), f >= vec2<f32>(0.0)), z));
}

// The vertex stage of a fast draw: position `p` and, for the motion vectors, its position `pp` in the previous frame
// (both relative to the geometry's origin).
fn fast_vertex(p: vec3<f32>, pp: vec3<f32>, colour: vec4<f32>, t0: vec2<f32>, t1: vec2<f32>, d: u32) -> FVOut {
    let q = vec4<f32>(p, 1.0);
    let c = frec[d].m * q;
    var out: FVOut;
    out.pos = vec4<f32>(c.xy + frec[d].jit.xy * c.w, c.z, c.w);
    // The diffuse word's bytes are B, G, R, A in memory.
    out.diffuse = colour.zyxw;
    out.uv0 = t0 * frec[d].uv0.x + frec[d].uv0.yz;
    out.facing = rounded(t1);
    out.uv1 = select(vec2<f32>(0.0), t1, t1.x <= APART - 2.0);
    out.cur = c.xyw;
    out.prev = vec3<f32>(0.0);
    if (frec[d].fogc.w > 0.0) {
        out.prev = (frec[d].prev * vec4<f32>(pp, 1.0)).xyw;
    }
    out.tfactor = frec[d].tfactor;
    out.fogc = frec[d].fogc;
    out.fog = frec[d].fog;
    // Clip units of x and y to render pixels: half the back-buffer size (y down) times the DLSS scale.
    out.motion_scale = vec2<f32>(0.5 * frec[d].size.x * frec[d].size.z, -0.5 * frec[d].size.y * frec[d].size.w);
    out.wpos = p + frec[d].rt.xyz;
    out.rtid = bitcast<u32>(frec[d].rt.w);
    out.focus = frec[d].focus;
    out.actor = frec[d].actor;
    out.surface = frec[d].jit.z;
    return out;
}

@vertex
fn vs_fast(
    @location(0) p: vec3<f32>,
    @location(1) colour: vec4<f32>,
    @location(2) t0: vec2<f32>,
    @location(3) t1: vec2<f32>,
    @builtin(instance_index) d: u32,
) -> FVOut {
    return fast_vertex(p, p, colour, t0, t1, d);
}

// DLSS: each vertex also has its previous position (a second vertex buffer; the level
// geometry's are its positions, a moving model's the same vertex's in the previous frame).
@vertex
fn vs_fast_dlss(
    @location(0) p: vec3<f32>,
    @location(1) colour: vec4<f32>,
    @location(2) t0: vec2<f32>,
    @location(3) t1: vec2<f32>,
    @location(4) pp: vec3<f32>,
    @builtin(instance_index) d: u32,
) -> FVOut {
    return fast_vertex(p, pp, colour, t0, t1, d);
}

fn fast_uv(tci: u32, in: FVOut) -> vec2<f32> {
    if (tci == 1u) {
        return in.uv1;
    }
    return in.uv0;
}

// The stages' texture samples (ffp §5 by the hardware's samplers), with a level bias (DLSS).
fn fast_tex0(in: FVOut, bias: f32) -> vec4<f32> {
    if (S0_TEX && NSTAGES > 0u) {
        return textureSampleBias(tex0, samp0, fast_uv(S0_TCI, in), bias);
    }
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}

fn fast_tex1(in: FVOut, bias: f32) -> vec4<f32> {
    if (S1_TEX && NSTAGES > 1u) {
        return textureSampleBias(tex1, samp1, fast_uv(S1_TCI, in), bias);
    }
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}

// The fog's share of the colour (1 − the fog factor of fast_shade; 0 without fog): the G-buffer's fog amount.
fn fast_fog_amount(in: FVOut) -> f32 {
    if (FOG) {
        var f = 1.0;
        if (FOG_MODE != 0u) {
            f = ff_table_fog(FOG_MODE, in.pos.z, in.fog.x, in.fog.y, in.fog.z);
        }
        return 1.0 - clamp(f, 0.0, 1.0);
    }
    return 0.0;
}

// The stage chain, specular add, fog, clamp and alpha test of the exact shader (draw.wgsl fs_draw) with the
// pipeline's constants.
// The camera ray ends at chest height. Open only the intervening
// geometry, preserving the floor at the pivot and everything behind it.
fn aperture(pos: vec3<f32>, focus: vec3<f32>, size: f32, plane: vec3<f32>) -> f32 {
    // Preserve walls on either side of the sight line. A surface can
    // occlude the subject only if the segment crosses its plane.
    let side = dot(pos,plane);
    let farSide = dot(focus-pos,plane);
    if (side*farSide <= 0.0) {return 0.0;}
    let across = smoothstep(0.5,5.5,abs(farSide));
    let span = max(dot(focus,focus),1.0);
    let at = dot(pos,focus)/span;
    let delta = pos-focus*clamp(at,0.0,1.0);
    // At chest height the wide opening used for a roof can also erase a
    // counter or a windowsill beside the subject. Only clear a low ledge
    // inside the silhouette. Keep in step with TacticalSight::cut.
    let wide = size*clamp(0.35+0.65*at,0.35,1.0);
    let ledge = smoothstep(.72,.94,abs(plane.z))*(1.-smoothstep(30.,92.,pos.z-focus.z));
    let width = mix(wide,min(wide,24.),ledge);
    let edge = 1.0-smoothstep(0.845,0.995,length(delta)/width);
    // At a steep, high orbit lift the ceiling as a single piece, leaving
    // the upright walls for context. Keep the low view's local opening.
    let top = smoothstep(0.77,0.88,-focus.z/sqrt(span))*smoothstep(530.,695.,sqrt(span));
    let roof = top*smoothstep(0.58,0.84,abs(plane.z))*smoothstep(138.,176.,pos.z-focus.z);
    let above = smoothstep(-39.0,-21.0,pos.z-focus.z);
    let front = 1.0-smoothstep(-29.0,-3.0,(at-1.0)*sqrt(span));
    return max(edge,roof)*front*above*across;
}

fn fast_shade(in: FVOut, t0: vec4<f32>, t1: vec4<f32>) -> vec4<f32> {
    let dn = cross(dpdx(in.wpos),dpdy(in.wpos));
    let plane = dn/max(length(dn),0.0000001);
    // The level's vertices carry no specular colour: RGB 0, alpha 1 (ffp §6.1).
    let specular = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    var si: StageIn;
    si.diffuse = in.diffuse;
    si.specular = specular;
    si.tfactor = in.tfactor;
    si.current = in.diffuse;
    si.tex = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    if (NSTAGES > 0u) {
        si.tex = t0;
        si.current = ff_stage(S0_COP, S0_C1, S0_C2, S0_AOP, S0_A1, S0_A2, si);
    }
    if (NSTAGES > 1u) {
        si.tex = t1;
        si.current = ff_stage(S1_COP, S1_C1, S1_C2, S1_AOP, S1_A1, S1_A2, si);
    }
    var rgb = si.current.rgb;
    let a = si.current.a;
    if (SPECULAR) {
        rgb = rgb + specular.rgb;
    }
    if (FOG) {
        var f = specular.a;
        if (FOG_MODE != 0u) {
            f = ff_table_fog(FOG_MODE, in.pos.z, in.fog.x, in.fog.y, in.fog.z);
        }
        f = clamp(f, 0.0, 1.0);
        rgb = f * rgb + (1.0 - f) * in.fogc.rgb;
    }
    rgb = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    if (ALPHA_TEST) {
        let a8 = u32(floor(clamp(a, 0.0, 1.0) * 255.0 + 0.5));
        if (!ff_cmp(ALPHA_FUNC, a8, ALPHA_REF)) {
            discard;
        }
    }
    if (in.actor.w > 0.0) {
        if (in.focus.w > 0.0) {
            let focus = aperture(in.wpos,in.focus.xyz,in.focus.w,plane);
            let player = aperture(in.wpos,in.actor.xyz,110.0,plane);
            let cut = max(focus,player);
            if (cut > 0.0) {
                // Screen-stable grain resolves the edge in depth-writing
                // passes, including the DLSS and ray tracing variants.
                let noise = fract(52.982 * fract(dot(floor(in.pos.xy),vec2<f32>(0.06711056,0.00583715))));
                if (cut > noise) {discard;}
                rgb *= 1.0-0.42*cut;
            }
        }
        let d = length(in.wpos.xy - in.actor.xy) / in.actor.w;
        let fog = smoothstep(0.68,1.0,d);
        let grey = dot(rgb,vec3<f32>(0.2126,0.7152,0.0722));
        rgb = mix(rgb,vec3<f32>(grey*0.57),fog);
        rgb *= 1.0-0.85*smoothstep(1.0,1.85,d);
    }
    return vec4<f32>(rgb, clamp(a, 0.0, 1.0));
}

@fragment
fn fs_fast(in: FVOut) -> @location(0) vec4<f32> {
    let t0 = fast_tex0(in, 0.0);
    let t1 = fast_tex1(in, 0.0);
    return fast_shade(in, t0, t1);
}

// Render pixels, previous position minus current position, excluding jitter in both frames.
fn surface_motion(in: FVOut) -> vec4<f32> {
    var mv = vec2<f32>(0.0);
    if (in.prev.z > 0.0 && in.cur.z > 0.0) {
        mv = (in.prev.xy / in.prev.z - in.cur.xy / in.cur.z) * in.motion_scale;
    }
    return vec4<f32>(mv, 0.0, 0.0);
}

struct FastDlssOut {
    @location(0) color: vec4<f32>,
    @location(1) motion: vec4<f32>,
    @location(2) zcopy: vec4<f32>,
}

// DLSS: the texture level with the guide's bias, the motion vector (the previous frame's position
// of the same point minus its position now, render pixels, no jitter; none behind the previous eye) and the depth copy.
@fragment
fn fs_fast_dlss(in: FVOut) -> FastDlssOut {
    let t0 = fast_tex0(in, in.fog.w);
    let t1 = fast_tex1(in, in.fog.w);
    var out: FastDlssOut;
    out.color = fast_shade(in, t0, t1);
    out.motion = surface_motion(in);
    out.zcopy = vec4<f32>(in.pos.z, 0.0, 0.0, 0.0);
    return out;
}

// The G-buffer: the plane normal of the drawn triangle from the screen
// derivatives of the position relative to the eye, turned towards the eye, for models the rounded direction between
// their corners instead, with the fog amount; the linear eye depth
// (clip w); the albedo (stage 0's texel when it reads the material's coordinate set 0, else white) with the kind of
// surface in its alpha (rt_kind); ray tracing's word. Without ray tracing the pass has no targets for the depth, the
// word and the motion.
fn rt_normal(in: FVOut) -> vec4<f32> {
    var n = cross(dpdx(in.wpos), dpdy(in.wpos));
    let l = length(n);
    if (l > 0.0) {
        n = n / l;
    } else {
        n = vec3<f32>(0.0, 0.0, 1.0);
    }
    if (dot(n, in.wpos) > 0.0) {
        n = -n;
    }
    let sure = length(in.facing);
    if (sure > 0.2) {
        // Cloth shows both its sides. Where corners and triangle disagree, a box keeps its flat faces.
        let side = dot(in.facing, n) / sure;
        let round = select(-in.facing, in.facing, side >= 0.0) / sure;
        n = normalize(mix(n, round, smoothstep(0.2, 0.5, abs(side))));
        // Nothing that is seen faces away.
        let dir = normalize(in.wpos);
        n = normalize(n - dir * max(dot(n, dir) + 0.02, 0.0));
    }
    return vec4<f32>(n, fast_fog_amount(in));
}

// The kind of surface a draw leaves behind. Paint, glass and light that lie on something else (`drawn`: their colour and
// opacity) leave none where one hardly sees them: from a quarter on they count.
fn rt_kind(in: FVOut, drawn: vec4<f32>) -> f32 {
    var strength = 1.0;
    if (SHOWS == 1u || SHOWS == 3u) {
        strength = drawn.a;
    }
    if (SHOWS >= 2u) {
        strength = strength * max(drawn.r, max(drawn.g, drawn.b));
    }
    return select(0.0, in.surface, strength >= 0.25);
}

// Pure white stands for a surface without a picture, so the white in a picture stays a step below it.
fn rt_paint(texel: vec3<f32>) -> vec3<f32> {
    return min(texel, vec3<f32>(254.0 / 255.0));
}

fn rt_albedo(in: FVOut, t0: vec4<f32>, drawn: vec4<f32>) -> vec4<f32> {
    if (S0_TEX && NSTAGES > 0u && S0_TCI == 0u) {
        return vec4<f32>(rt_paint(t0.rgb), rt_kind(in, drawn));
    }
    return vec4<f32>(1.0, 1.0, 1.0, rt_kind(in, drawn));
}

struct FastRtOut {
    @location(0) color: vec4<f32>,
    @location(1) motion: vec4<f32>,
    @location(2) normal: vec4<f32>,
    @location(3) depth: vec4<f32>,
    @location(4) albedo: vec4<f32>,
    @location(5) id: u32,
}

// A surface that owns its pixels in the G-buffer: the colour and the whole G-buffer.
@fragment
fn fs_fast_rt(in: FVOut) -> FastRtOut {
    let t0 = fast_tex0(in, 0.0);
    let t1 = fast_tex1(in, 0.0);
    var out: FastRtOut;
    out.color = fast_shade(in, t0, t1);
    out.motion = surface_motion(in);
    out.normal = rt_normal(in);
    out.depth = vec4<f32>(in.cur.z, 0.0, 0.0, 0.0);
    out.albedo = rt_albedo(in, t0, out.color);
    out.id = in.rtid;
    return out;
}

struct FastRtAlbedoOut {
    @location(0) color: vec4<f32>,
    @location(4) albedo: vec4<f32>,
}

// A pass that multiplies the colour by its texture (the material of a lit world polygon, mode fullmodulate): the
// colour and the albedo only.
@fragment
fn fs_fast_rt_albedo(in: FVOut) -> FastRtAlbedoOut {
    let t0 = fast_tex0(in, 0.0);
    let t1 = fast_tex1(in, 0.0);
    var out: FastRtAlbedoOut;
    out.color = fast_shade(in, t0, t1);
    out.albedo = vec4<f32>(rt_paint(t0.rgb), in.surface);
    return out;
}

struct FastDlssRtOut {
    @location(0) color: vec4<f32>,
    @location(1) motion: vec4<f32>,
    @location(2) zcopy: vec4<f32>,
    @location(3) normal: vec4<f32>,
    @location(4) depth: vec4<f32>,
    @location(5) albedo: vec4<f32>,
    @location(6) id: u32,
}

// DLSS and the G-buffer together: the DLSS outputs, then the G-buffer.
@fragment
fn fs_fast_dlss_rt(in: FVOut) -> FastDlssRtOut {
    let t0 = fast_tex0(in, in.fog.w);
    let t1 = fast_tex1(in, in.fog.w);
    var out: FastDlssRtOut;
    out.color = fast_shade(in, t0, t1);
    out.motion = surface_motion(in);
    out.zcopy = vec4<f32>(in.pos.z, 0.0, 0.0, 0.0);
    out.normal = rt_normal(in);
    out.depth = vec4<f32>(in.cur.z, 0.0, 0.0, 0.0);
    out.albedo = rt_albedo(in, t0, out.color);
    out.id = in.rtid;
    return out;
}

struct FastDlssRtAlbedoOut {
    @location(0) color: vec4<f32>,
    @location(5) albedo: vec4<f32>,
}

@fragment
fn fs_fast_dlss_rt_albedo(in: FVOut) -> FastDlssRtAlbedoOut {
    let t0 = fast_tex0(in, in.fog.w);
    let t1 = fast_tex1(in, in.fog.w);
    var out: FastDlssRtAlbedoOut;
    out.color = fast_shade(in, t0, t1);
    out.albedo = vec4<f32>(rt_paint(t0.rgb), in.surface);
    return out;
}

// Shadow silhouettes drawn by the GPU: a triangle of the image in
// image coordinates (x right, y down, 0 .. SIL_SIDE), drawn into its slot of the silhouette atlas (the viewport) white
// on the black the pass clears to; a texel is covered when its centre is (the hardware's rule at the edges). SIL_SIDE
// (the image side) comes from shaders.rs.

@vertex
fn vs_silhouette(@location(0) p: vec2<f32>) -> @builtin(position) vec4<f32> {
    let h = 0.5 * SIL_SIDE;
    return vec4<f32>(p.x / h - 1.0, 1.0 - p.y / h, 0.0, 1.0);
}

@fragment
fn fs_silhouette() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0);
}
