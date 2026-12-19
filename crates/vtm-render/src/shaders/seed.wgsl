// Anti-aliasing (engine addition): copies the single-sampled back buffer into every sample of the multisampled scene
// target before a scene pass, so that what the scene does not cover resolves to the back buffer's own pixels.

@group(0) @binding(0) var src: texture_2d<f32>;

@vertex
fn vs_seed(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let x = f32((vi << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vi & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.5, 1.0);
}

@fragment
fn fs_seed(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(src, vec2<i32>(floor(pos.xy)), 0);
}
