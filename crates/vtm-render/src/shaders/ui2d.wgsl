// The interface list of ui2d. The formulas are the same as in ui2d/soft.rs: change both.

struct Globals {
    size: vec2f,
    pad: vec2f,
}
struct Shape {
    size: vec4f,
    edge: f32,
    kind: u32,
    limit: vec2u,
}
struct Round {
    centre: vec2f,
    half: vec2f,
    radius: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
}

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var<storage, read> shapes: array<Shape>;
@group(0) @binding(2) var<storage, read> rounds: array<Round>;
@group(1) @binding(0) var sheet: texture_2d<f32>;
@group(1) @binding(1) var sheet_sampler: sampler;

const TEXTURED: u32 = 0x80000000u;
const OPAQUE: u32 = 0x40000000u;
const SHAPE_MASK: u32 = 0x3fffffffu;
const DIAMOND: u32 = 1u;
const ARC: u32 = 2u;
const STRIP: u32 = 3u;
const GLOW: u32 = 4u;
const PART: u32 = 5u;

struct Corner {
    @location(0) pos: vec2f,
    @location(1) uv: vec2f,
    @location(2) local: vec2f,
    @location(3) colour: vec4f,
    @location(4) shape: u32,
}
struct Inter {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) local: vec2f,
    @location(2) colour: vec4f,
    @location(3) @interpolate(flat) shape: u32,
    @location(4) @interpolate(flat) round: u32,
}

// The instance number carries the entry of the rounded clip.
@vertex
fn vs_ui(in: Corner, @builtin(instance_index) round: u32) -> Inter {
    var out: Inter;
    let p = in.pos / globals.size;
    out.pos = vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
    out.uv = in.uv;
    out.local = in.local;
    out.colour = in.colour;
    out.shape = in.shape;
    out.round = round;
    return out;
}

fn rounded_box(p: vec2f, half: vec2f, radius: f32) -> f32 {
    let q = abs(p) - half + radius;
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2f(0.0))) - radius;
}

fn arc(p: vec2f, s: vec4f) -> f32 {
    let x = abs(p.x);
    let q = vec2f(s.z * x - s.w * p.y, s.w * x + s.z * p.y);
    let ends = length(vec2f(q.x, max(abs(s.x - q.y) - s.y, 0.0)));
    return max(abs(length(q) - s.x) - s.y, select(ends, -ends, q.x < 0.0));
}

fn strip(p: vec2f, along: f32, s: vec4f) -> f32 {
    let side = abs(p.x) - p.y;
    if s.x <= 0.0 {
        return side;
    }
    let t = along - s.z - s.y * 0.5;
    return max(side, abs(t - s.x * floor(t / s.x + 0.5)) - s.y * 0.5);
}

fn soft(t: f32) -> f32 {
    return t * t * (3.0 - 2.0 * t);
}

// The nearest place a shape may read. Two numbers in a word, in eighths of a pixel, the highest 0: anywhere.
fn limited(uv: vec2f, limit: vec2u) -> vec2f {
    let low = vec2f(f32(limit.x & 0xffffu), f32(limit.x >> 16u)) / 8.0;
    let high = vec2f(f32(limit.y & 0xffffu), f32(limit.y >> 16u)) / 8.0;
    return select(uv, max(min(uv, high), low), high > vec2f(0.0));
}

fn coverage(s: Shape, p: vec2f, along: f32) -> f32 {
    var d: f32;
    switch s.kind {
        case PART: {
            return 1.0;
        }
        case DIAMOND: {
            let h = s.size.xy;
            d = (abs(p.x) * h.y + abs(p.y) * h.x - h.x * h.y) / max(length(h), 1e-6);
        }
        case ARC: {
            d = arc(p, s.size);
        }
        case STRIP: {
            d = strip(p, along, s.size);
        }
        default: {
            d = rounded_box(p, s.size.xy, s.size.z);
        }
    }
    if s.kind == GLOW {
        return soft(clamp(1.0 - d / s.edge, 0.0, 1.0)) * clamp(0.5 + d, 0.0, 1.0);
    }
    if s.size.w > 0.0 && s.kind != ARC && s.kind != STRIP {
        d = max(d, -(d + s.size.w));
    }
    let t = clamp(0.5 - d / s.edge, 0.0, 1.0);
    return select(t, soft(t), s.edge > 1.0);
}

@fragment
fn fs_ui(in: Inter) -> @location(0) vec4f {
    var colour = in.colour;
    let shape = in.shape & SHAPE_MASK;
    if (in.shape & TEXTURED) != 0u {
        let size = vec2f(textureDimensions(sheet));
        var uv = in.uv;
        if shape != 0u {
            uv = limited(uv, shapes[shape].limit);
        }
        var texel = textureSampleLevel(sheet, sheet_sampler, uv / size, 0.0);
        if (in.shape & OPAQUE) != 0u {
            texel.a = 1.0;
        }
        colour *= texel;
    }
    if shape != 0u {
        colour *= coverage(shapes[shape], in.local, in.uv.x);
    }
    if in.round != 0u {
        let r = rounds[in.round];
        colour *= clamp(0.5 - rounded_box(in.pos.xy - r.centre, r.half, r.radius), 0.0, 1.0);
    }
    return colour;
}
