// The output overlay (engine extension, perf_hud.md §5): an image with premultiplied alpha drawn over the
// window's output after the gamma post-pass, one image texel per window pixel, its top-left corner at `origin`.

struct OverlayGlobals {
    origin: vec2<f32>,
    size: vec2<f32>,
}

@group(0) @binding(0) var img: texture_2d<f32>;
@group(0) @binding(1) var<uniform> overlay: OverlayGlobals;

@vertex
fn vs_overlay(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let x = f32((vi << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vi & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.5, 1.0);
}

@fragment
fn fs_overlay(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = floor(pos.xy) - overlay.origin;
    if any(p < vec2<f32>(0.0)) || any(p >= overlay.size) {
        discard;
    }
    return textureLoad(img, vec2<i32>(p), 0);
}
