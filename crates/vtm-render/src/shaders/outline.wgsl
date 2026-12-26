// The line around what the pointer is on. First the objects go into a mask of
// their own, then the line is drawn around the mask into the finished picture.
struct Outline {
    viewport: vec4f, // origin and size in the output
    region: vec4f,   // origin of the mask in the viewport, size of the mask texture
    lens: vec4f,     // near, q, line width, reach
    output: vec4f,   // size of the output
    colors: array<vec4f, 4>,
}
@group(0) @binding(0) var<uniform> u: Outline;
@group(0) @binding(1) var scene_depth: texture_depth_2d;
@group(0) @binding(1) var mask: texture_2d<f32>;

const HIDDEN = 0.42;
const DARK_ALPHA = 0.6;

struct MaskOut {
    @builtin(position) pos: vec4f,
    @location(0) distance: f32,
    @location(1) @interpolate(flat) mark: vec2f,
}

@vertex
fn vs_mask(@location(0) at: vec3f, @location(1) mark: u32) -> MaskOut {
    let size = u.region.zw;
    let scale = u.viewport.zw / size;
    let shift = (u.viewport.zw - 2.0 * u.region.xy) / size - 1.0;
    var out: MaskOut;
    out.pos = vec4f(at.x * scale.x + shift.x * at.z, at.y * scale.y - shift.y * at.z, at.z - u.lens.x, at.z);
    out.distance = at.z;
    out.mark = vec2f(f32(mark & 255u) * 0.25, f32(mark >> 8u) / 255.0);
    return out;
}

// The farthest scene point around this pixel. The scene has the size and the
// sub-pixel shift of the scaler's input: looking at four pixels covers both.
fn scene_distance(pixel: vec2f) -> f32 {
    let size = vec2f(textureDimensions(scene_depth));
    let corner = vec2i(floor(pixel / u.output.xy * size - 0.5));
    var far = 0.0;
    for (var i = 0; i < 4; i++) {
        let p = clamp(corner + vec2i(i & 1, i >> 1), vec2i(0), vec2i(size) - 1);
        far = max(far, textureLoad(scene_depth, p, 0));
    }
    return u.lens.y * u.lens.x / max(1e-6, u.lens.y - far);
}

// Coverage, coverage in sight, kind, strength. Blended with max.
@fragment
fn fs_mask(in: MaskOut) -> @location(0) vec4f {
    let scene = scene_distance(in.pos.xy + u.region.xy + u.viewport.xy);
    // Two and a half steps of the 16-bit depth, and a hand's breadth.
    let slack = 5.0 + 2.5 * in.distance * in.distance / (65536.0 * u.lens.x);
    let seen = select(0.0, 1.0, in.distance <= scene + slack);
    return vec4f(1.0, seen, in.mark);
}

struct LineOut {
    @builtin(position) pos: vec4f,
    @location(0) at: vec2f,
}

@vertex
fn vs_line(@builtin(vertex_index) i: u32, @location(0) area: vec4f) -> LineOut {
    let at = mix(area.xy, area.zw, vec2f(f32(i & 1u), f32(i >> 1u)));
    let ndc = (at + u.viewport.xy) / u.output.xy * 2.0 - 1.0;
    var out: LineOut;
    out.pos = vec4f(ndc.x, -ndc.y, 0.0, 1.0);
    out.at = at - u.region.xy;
    return out;
}

@fragment
fn fs_line(in: LineOut) -> @location(0) vec4f {
    let pixel = vec2i(floor(in.at));
    let size = vec2i(u.region.zw);
    let own = textureLoad(mask, pixel, 0).r;
    if own >= 1.0 {
        discard;
    }
    let width = u.lens.z;
    let reach = i32(u.lens.w);
    var line = 0.0;
    var seen = 0.0;
    var dark = 0.0;
    var mark = vec2f(0.0);
    for (var y = -reach; y <= reach; y++) {
        for (var x = -reach; x <= reach; x++) {
            let p = pixel + vec2i(x, y);
            if any(p < vec2i(0)) || any(p >= size) {
                continue;
            }
            let m = textureLoad(mask, p, 0);
            if m.r <= 0.0 {
                continue;
            }
            let away = length(vec2f(f32(x), f32(y)));
            let near = clamp(width + 1.0 - away, 0.0, 1.0);
            line = max(line, m.r * near);
            let edge = clamp((u.lens.w + 0.5 - away) / (u.lens.w - width), 0.0, 1.0);
            dark = max(dark, m.r * edge);
            seen = max(seen, m.g * edge);
            if edge > 0.0 {
                mark = max(mark, m.ba / m.r);
            }
        }
    }
    if dark <= 0.0 {
        discard;
    }
    let sight = mix(HIDDEN, 1.0, clamp(seen / dark, 0.0, 1.0));
    let outside = (1.0 - own) * min(mark.y, 1.0);
    let color = u.colors[u32(clamp(round(mark.x * 4.0), 1.0, 4.0)) - 1u].rgb;
    let a = line * sight * outside;
    let under = dark * dark * DARK_ALPHA * sight * outside;
    return vec4f(color * a, a + under * (1.0 - a));
}
