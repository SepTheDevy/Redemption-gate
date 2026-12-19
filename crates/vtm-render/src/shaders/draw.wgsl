// Draw and clear shaders (ffp §4 to §12). Appended to common.wgsl.
//
// Triangle record (raster.rs, TRI_WORDS words): snapped positions x0 y0 x1 y1 x2 y2 in pixels (pixel centres at
// integers), the plane origin ox oy (= vertex 0), the draw index, the depth-bias offset in z units, then the
// attribute planes (c, A, B) with value = c + A·(x − ox) + B·(y − oy): 0 rhw, 1 z, 2..5 diffuse RGBA·rhw,
// 6..9 specular RGBA·rhw, then (u·rhw, v·rhw) per active stage.
//
// Draw parameters (wgpu_device.rs, PARAM_WORDS words per draw): see the P_* offsets below.

struct Tri {
    p: array<f32, 6>,
    ox: f32,
    oy: f32,
    draw: u32,
    zbias: f32,
    pl: array<f32, TRI_PLANE_WORDS>,
}

struct Globals {
    size: vec2<f32>,
    jitter: vec2<f32>,
}

@group(0) @binding(0) var<storage, read> tris: array<Tri>;
@group(0) @binding(1) var<storage, read> params: array<u32>;
@group(0) @binding(2) var<uniform> globals: Globals;
@group(1) @binding(0) var tex0: texture_2d<f32>;
@group(1) @binding(1) var tex1: texture_2d<f32>;

const P_FLAGS: u32 = 0u;       // bit 0 specular add, bit 1 fog, bit 2 alpha test, bit 3 depth test on
const P_FOGMODE: u32 = 1u;     // 0 vertex fog, 1 EXP, 2 EXP2, 3 LINEAR
const P_FOGSTART: u32 = 2u;
const P_FOGEND: u32 = 3u;
const P_FOGDENSITY: u32 = 4u;
const P_FOGCOLOR: u32 = 5u;    // 3 floats
const P_TFACTOR: u32 = 8u;     // 4 floats
const P_ALPHAFUNC: u32 = 12u;
const P_ALPHAREF: u32 = 13u;
const P_NSTAGES: u32 = 14u;
const P_STAGE0: u32 = 16u;
const STAGE_WORDS: u32 = 24u;
// Per stage: 0 colour op, 1 alpha op, 2..5 args (colour 1, 2, alpha 1, 2), 6 address U, 7 address V,
// 8 mag filter, 9 min filter (0 point, 1 linear), 10 mip filter (0 none, 1 point, 2 linear), 11 levels,
// 12 width, 13 height (level 0), 14 texture bound, 16..19 border RGBA.

fn pu(d: u32, i: u32) -> u32 {
    return params[d * PARAM_WORDS + i];
}

fn pf(d: u32, i: u32) -> f32 {
    return bitcast<f32>(params[d * PARAM_WORDS + i]);
}

fn pv4(d: u32, i: u32) -> vec4<f32> {
    return vec4<f32>(pf(d, i), pf(d, i + 1u), pf(d, i + 2u), pf(d, i + 3u));
}

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) tri: u32,
}

@vertex
fn vs_draw(@builtin(vertex_index) vi: u32) -> VOut {
    let t = vi / 3u;
    let c = vi - 3u * t;
    let p = vec2<f32>(tris[t].p[2u * c], tris[t].p[2u * c + 1u]);
    // Pixel centres are at integer positions in the stream and at +0.5 in the framebuffer.
    let fb = p + vec2<f32>(0.5) + globals.jitter;
    var out: VOut;
    out.pos = vec4<f32>(fb.x / globals.size.x * 2.0 - 1.0, 1.0 - fb.y / globals.size.y * 2.0, 0.5, 1.0);
    out.tri = t;
    return out;
}

fn plane(t: u32, k: u32, d: vec2<f32>) -> f32 {
    let b = 3u * k;
    return tris[t].pl[b] + tris[t].pl[b + 1u] * d.x + tris[t].pl[b + 2u] * d.y;
}

fn uv_at(t: u32, s: u32, d: vec2<f32>) -> vec2<f32> {
    let k = 10u + 2u * s;
    return vec2<f32>(plane(t, k, d), plane(t, k + 1u, d)) / plane(t, 0u, d);
}

// Texture addressing of an integer texel index (-1 = outside, read the border colour).
fn address(i: i32, n: i32, mode: u32) -> i32 {
    switch (mode) {
        case 0u: {
            return ((i % n) + n) % n;
        }
        case 1u: {
            let m = ((i % (2 * n)) + 2 * n) % (2 * n);
            return select(m, 2 * n - 1 - m, m >= n);
        }
        case 2u: {
            return clamp(i, 0, n - 1);
        }
        default: {
            return select(i, -1, i < 0 || i >= n);
        }
    }
}

fn texel(s: u32, d: u32, i: i32, j: i32, lvl: u32, w: i32, h: i32) -> vec4<f32> {
    let b = P_STAGE0 + s * STAGE_WORDS;
    let ii = address(i, w, pu(d, b + 6u));
    let jj = address(j, h, pu(d, b + 7u));
    if (ii < 0 || jj < 0) {
        return pv4(d, b + 16u);
    }
    if (s == 0u) {
        return textureLoad(tex0, vec2<i32>(ii, jj), i32(lvl));
    }
    return textureLoad(tex1, vec2<i32>(ii, jj), i32(lvl));
}

fn to_index(x: f32) -> i32 {
    return i32(clamp(floor(x), -16777216.0, 16777216.0));
}

// Point or bilinear sample of one level (ffp §5.3).
fn sample_level(s: u32, d: u32, uv: vec2<f32>, lvl: u32, linear: bool) -> vec4<f32> {
    let b = P_STAGE0 + s * STAGE_WORDS;
    let w = max(1, i32(pu(d, b + 12u) >> lvl));
    let h = max(1, i32(pu(d, b + 13u) >> lvl));
    let st = uv * vec2<f32>(f32(w), f32(h));
    if (!linear) {
        return texel(s, d, to_index(st.x), to_index(st.y), lvl, w, h);
    }
    let q = st - vec2<f32>(0.5);
    let f = floor(q);
    let fr = q - f;
    let i0 = to_index(f.x);
    let j0 = to_index(f.y);
    let t00 = texel(s, d, i0, j0, lvl, w, h);
    let t10 = texel(s, d, i0 + 1, j0, lvl, w, h);
    let t01 = texel(s, d, i0, j0 + 1, lvl, w, h);
    let t11 = texel(s, d, i0 + 1, j0 + 1, lvl, w, h);
    return mix(mix(t00, t10, fr.x), mix(t01, t11, fr.x), fr.y);
}

// The stage's texture sample at pixel `px` (ffp §5.3, §5.4): λ from the 2x2 block whose top-left pixel has even
// column and row, from the block's right and lower neighbours of that pixel.
fn sample_stage(s: u32, d: u32, t: u32, px: vec2<f32>, o: vec2<f32>) -> vec4<f32> {
    let b = P_STAGE0 + s * STAGE_WORDS;
    if (pu(d, b + 14u) == 0u) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let uv = uv_at(t, s, px - o);
    let blk = floor(px * 0.5) * 2.0 - o;
    let u0 = uv_at(t, s, blk);
    let ux = uv_at(t, s, blk + vec2<f32>(1.0, 0.0));
    let uy = uv_at(t, s, blk + vec2<f32>(0.0, 1.0));
    let size = vec2<f32>(f32(pu(d, b + 12u)), f32(pu(d, b + 13u)));
    let dx = (ux - u0) * size;
    let dy = (uy - u0) * size;
    let rho = max(length(dx), length(dy));
    let lambda = log2(rho);
    let last = f32(max(pu(d, b + 11u), 1u) - 1u);
    if (!(lambda > 0.0)) {
        return sample_level(s, d, uv, 0u, pu(d, b + 8u) != 0u);
    }
    let lin = pu(d, b + 9u) != 0u;
    switch (pu(d, b + 10u)) {
        case 1u: {
            let l = min(floor(lambda + 0.5), last);
            return sample_level(s, d, uv, u32(l), lin);
        }
        case 2u: {
            let l0 = floor(lambda);
            let wgt = lambda - l0;
            let a = sample_level(s, d, uv, u32(min(l0, last)), lin);
            let c = sample_level(s, d, uv, u32(min(l0 + 1.0, last)), lin);
            return mix(a, c, wgt);
        }
        default: {
            return sample_level(s, d, uv, 0u, lin);
        }
    }
}

// round(z·65535) (half up) for z in 0..1, in integer arithmetic so that no float rounding (or reassociation by a
// shader compiler) can move a value across a quantisation step: Z = z·2^32 is exact for z >= 2^-8, and
// round(z·65535) = floor((Z·65535 + 2^31) / 2^32) with Z·65535 = (Z << 16) − Z in 64 bits.
fn depth16(z: f32) -> f32 {
    if (z >= 1.0) {
        return 65535.0;
    }
    if (!(z > 0.0)) {
        return 0.0;
    }
    let zi = u32(z * 4294967296.0);
    let lo = zi << 16u;
    let lo2 = lo - zi;
    let hi2 = (zi >> 16u) - select(0u, 1u, lo < zi);
    let lo3 = lo2 + 0x80000000u;
    let hi3 = hi2 + select(0u, 1u, lo3 < lo2);
    return f32(hi3);
}

struct FOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn fs_draw(in: VOut) -> FOut {
    let t = in.tri;
    let d = tris[t].draw;
    let px = floor(in.pos.xy);
    let o = vec2<f32>(tris[t].ox, tris[t].oy);
    let dd = px - o;
    let inv = 1.0 / plane(t, 0u, dd);
    let diffuse = vec4<f32>(plane(t, 2u, dd), plane(t, 3u, dd), plane(t, 4u, dd), plane(t, 5u, dd)) * inv;
    let specular = vec4<f32>(plane(t, 6u, dd), plane(t, 7u, dd), plane(t, 8u, dd), plane(t, 9u, dd)) * inv;
    let z = plane(t, 1u, dd);
    // ffp rev 2 §10 "Depth range": a pixel whose interpolated z (at its centre, before any bias) lies outside [0, 1]
    // is not drawn at all (no colour, no depth); nothing is clamped. This cuts 3-D geometry at the camera's near
    // distance (render world.md rev 20 §4.1). Rev 3: only with the depth test on; with it off every pixel is
    // drawn whatever its z (and the pipeline writes no depth).
    if ((pu(d, P_FLAGS) & 8u) != 0u && (z < 0.0 || z > 1.0)) {
        discard;
    }

    var si: StageIn;
    si.diffuse = diffuse;
    si.specular = specular;
    si.tfactor = pv4(d, P_TFACTOR);
    si.current = diffuse;
    let n = pu(d, P_NSTAGES);
    for (var s = 0u; s < n; s++) {
        let b = P_STAGE0 + s * STAGE_WORDS;
        si.tex = sample_stage(s, d, t, px, o);
        si.current = ff_stage(pu(d, b), pu(d, b + 2u), pu(d, b + 3u), pu(d, b + 1u), pu(d, b + 4u), pu(d, b + 5u), si);
    }
    var rgb = si.current.rgb;
    let a = si.current.a;
    let flags = pu(d, P_FLAGS);
    if ((flags & 1u) != 0u) {
        rgb = rgb + specular.rgb;
    }
    if ((flags & 2u) != 0u) {
        let mode = pu(d, P_FOGMODE);
        var f = specular.a;
        if (mode != 0u) {
            f = ff_table_fog(mode, z, pf(d, P_FOGSTART), pf(d, P_FOGEND), pf(d, P_FOGDENSITY));
        }
        f = clamp(f, 0.0, 1.0);
        let fc = vec3<f32>(pf(d, P_FOGCOLOR), pf(d, P_FOGCOLOR + 1u), pf(d, P_FOGCOLOR + 2u));
        rgb = f * rgb + (1.0 - f) * fc;
    }
    rgb = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    if ((flags & 4u) != 0u) {
        let a8 = u32(floor(clamp(a, 0.0, 1.0) * 255.0 + 0.5));
        if (!ff_cmp(pu(d, P_ALPHAFUNC), a8, pu(d, P_ALPHAREF))) {
            discard;
        }
    }
    var out: FOut;
    out.color = vec4<f32>(rgb, clamp(a, 0.0, 1.0));
    out.depth = depth16(clamp(z - tris[t].zbias, 0.0, 1.0)) / 65535.0;
    return out;
}

// Clears: a full-target triangle limited by the scissor (= viewport ∩ rect); parameters at the instance's slot:
// colour RGBA (4 floats), depth (1 float, already quantised to 16 bits).
struct CVOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) slot: u32,
}

@vertex
fn vs_clear(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> CVOut {
    let x = f32((vi << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vi & 2u) * 2.0 - 1.0;
    var out: CVOut;
    out.pos = vec4<f32>(x, y, 0.5, 1.0);
    out.slot = ii;
    return out;
}

@fragment
fn fs_clear(in: CVOut) -> FOut {
    var out: FOut;
    out.color = pv4(in.slot, 0u);
    out.depth = pf(in.slot, 4u);
    return out;
}
