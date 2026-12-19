// The gamma post-pass (ffp §13): maps each displayed 8-bit value v of channel c to
// floor((ramp_c[v]·255 + 32767) / 65535), scaling the back buffer by nearest pixel onto the output rectangle
// (dst_origin, dst_size; the whole output, or the centred image of a letterboxed window). Outside it: black.

struct PostGlobals {
    src_size: vec2<f32>,
    dst_origin: vec2<f32>,
    dst_size: vec2<f32>,
    pad: vec2<f32>,
}

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var<storage, read> ramp: array<u32, 768>;
@group(0) @binding(2) var<uniform> post: PostGlobals;

@vertex
fn vs_post(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let x = f32((vi << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vi & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.5, 1.0);
}

fn view(c: u32, v: u32) -> f32 {
    return f32((ramp[c * 256u + v] * 255u + 32767u) / 65535u) / 255.0;
}

@fragment
fn fs_post(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = floor(pos.xy) - post.dst_origin;
    if any(p < vec2<f32>(0.0)) || any(p >= post.dst_size) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let sp = vec2<i32>(floor(p * post.src_size / post.dst_size));
    let c = textureLoad(src, sp, 0);
    let v = vec3<u32>(floor(clamp(c.rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * 255.0 + vec3<f32>(0.5)));
    return vec4<f32>(view(0u, v.x), view(1u, v.y), view(2u, v.z), 1.0);
}
