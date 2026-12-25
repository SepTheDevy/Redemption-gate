// A test picture of the G-buffer: what the passes after the world read of a pixel's surface, as colours in place of the
// finished image. The functions surface_… come from surface.rs.

@group(0) @binding(0) var normals: texture_2d<f32>;
@group(0) @binding(1) var albedos: texture_2d<f32>;

// The directions, else the kinds.
override NORMALS: bool = false;

struct Corner {
    @builtin(position) pos: vec4<f32>,
    // 0 to 1 over the whole image.
    @location(0) at: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Corner {
    let at = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Corner(vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0), at);
}

@fragment
fn fs(in: Corner) -> @location(0) vec4<f32> {
    let texel = vec2<i32>(in.at * vec2<f32>(textureDimensions(normals)));
    let n = textureLoad(normals, texel, 0).xyz;
    let stored = textureLoad(albedos, texel, 0).a;
    let faces = dot(n, n) > 0.25;
    if (NORMALS) {
        return vec4<f32>(select(vec3<f32>(0.0), n * 0.5 + 0.5, faces), 1.0);
    }
    // No surface: the sky, or a draw of the exact path.
    if (!faces && stored == 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    // A little shade from one side keeps the shapes of a room readable.
    var colour = surface_colour(surface_kind(stored));
    if (faces) {
        colour *= 0.78 + 0.22 * dot(n, vec3<f32>(0.36, 0.48, 0.8));
    }
    if (fract((in.pos.x + in.pos.y) / 16.0) < 0.3) {
        if (surface_glows(stored)) {
            colour = vec3<f32>(1.0);
        } else if (surface_covers(stored)) {
            colour = vec3<f32>(0.0);
        }
    }
    return vec4<f32>(colour, 1.0);
}
