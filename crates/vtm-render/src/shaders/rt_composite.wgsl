// Ray tracing's composite: full-screen draws over the scene
// colour, blended by the hardware (the scene colour is never a storage texture, so its target and usage are those of
// the rendering without ray tracing). With every modifier neutral each draw leaves the colour unchanged.
//
// MODE 0 (blend ONE / ONE): the traced light × the albedo, faded by the fog (world pixels).
// MODE 1 (blend ZERO / SRC, a multiply): V · AO faded toward 1 by the fog (world and thing pixels).
// MODE 2 (blend CONSTANT / ONE_MINUS_CONSTANT): the reflection on a reflective group's pixels (others discarded).
// MODE 3 (no blending): the debug view of `--rt-debug`.
//
// So C = (C_raster + L · A) · V · AO on world pixels, C_raster · V · AO on things, mix(C, R, k) on reflective groups.

struct RtParams {
    inv: mat4x4<f32>,
    view: mat4x4<f32>,
    prev: mat4x4<f32>,
    size: vec4<f32>,
    zmap: vec4<f32>,
    counts: vec4<u32>,
    fog: vec4<f32>,
    misc: vec4<f32>,
    flags: vec4<u32>,
}

@group(0) @binding(0) var<uniform> p: RtParams;
@group(0) @binding(1) var gb_normal: texture_2d<f32>;
@group(0) @binding(2) var gb_depth: texture_2d<f32>;
@group(0) @binding(3) var gb_id: texture_2d<u32>;
@group(0) @binding(4) var gb_albedo: texture_2d<f32>;
@group(0) @binding(5) var term_a: texture_2d<f32>;
@group(0) @binding(6) var term_l: texture_2d<f32>;
@group(0) @binding(7) var term_r: texture_2d<f32>;

override MODE: u32 = 0u;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn class_colour(cls: u32) -> vec3<f32> {
    switch (cls) {
        case 1u: { return vec3<f32>(0.2, 0.6, 1.0); }
        case 2u: { return vec3<f32>(1.0, 0.6, 0.2); }
        case 3u: { return vec3<f32>(1.0, 1.0, 0.2); }
        case 5u: { return vec3<f32>(0.8, 0.2, 1.0); }
        default: { return vec3<f32>(0.0); }
    }
}

@fragment
fn fs_composite(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<u32>(pos.xy);
    let id = textureLoad(gb_id, px, 0).r;
    let cls = id >> 24u;
    let gn = textureLoad(gb_normal, px, 0);
    let keep = 1.0 - gn.w;
    let a = textureLoad(term_a, px, 0);
    if (MODE == 0u) {
        if (cls != 1u) {
            return vec4<f32>(0.0, 0.0, 0.0, 1.0);
        }
        let l = textureLoad(term_l, px, 0).rgb;
        let alb = textureLoad(gb_albedo, px, 0).rgb;
        return vec4<f32>(l * alb * keep, 1.0);
    }
    if (MODE == 1u) {
        if (cls == 0u || cls > 3u) {
            return vec4<f32>(1.0);
        }
        // The atmospheric renderer combines both visibility estimates in
        // linear space. Leave the old composite intact for other views.
        let ao = select(a.y, 1.0, p.misc.w > 0.0);
        let m = (1.0 - (1.0 - a.x) * keep) * (1.0 - (1.0 - ao) * keep);
        return vec4<f32>(vec3<f32>(m), 1.0);
    }
    if (MODE == 2u) {
        if (cls != 5u) {
            discard;
        }
        return vec4<f32>(textureLoad(term_r, px, 0).rgb, 1.0);
    }
    // MODE 3: the debug views (`RtDebug::code`).
    switch (p.flags.x) {
        case 1u: { return vec4<f32>(gn.xyz * 0.5 + 0.5, 1.0); }
        case 2u: {
            let z = textureLoad(gb_depth, px, 0).r;
            return vec4<f32>(vec3<f32>(clamp(z / 4000.0, 0.0, 1.0)), 1.0);
        }
        case 3u: { return vec4<f32>(textureLoad(gb_albedo, px, 0).rgb, 1.0); }
        case 4u: { return vec4<f32>(class_colour(cls), 1.0); }
        case 5u: { return vec4<f32>(vec3<f32>(a.x), 1.0); }
        case 6u: { if (p.counts.z < 2u) {return vec4<f32>(0.0);} return vec4<f32>(textureLoad(term_l, px, 0).rgb, 1.0); }
        case 7u: { return vec4<f32>(vec3<f32>(a.y), 1.0); }
        case 8u: { if (p.counts.z < 4u) {return vec4<f32>(0.0);} return vec4<f32>(textureLoad(term_r, px, 0).rgb, 1.0); }
        default: {
            let heat = clamp(a.z * 255.0 / 64.0, 0.0, 1.0);
            return vec4<f32>(heat, 1.0 - abs(heat - 0.5) * 2.0, 1.0 - heat, 1.0);
        }
    }
}
