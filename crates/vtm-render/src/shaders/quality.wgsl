// World only. The interface and tactical outlines are drawn after this pass.
struct Settings {
    scale: vec2<f32>,
    strength: f32,
    pad: f32,
    lo: vec2<f32>,
    hi: vec2<f32>,
}
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var<uniform> settings: Settings;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u)*2.0-1.0, f32(i & 2u)*2.0-1.0, 0.0, 1.0);
}

fn texel(p: vec2<f32>) -> vec3<f32> {
    let xy = clamp(p, settings.lo, settings.hi);
    return textureSampleLevel(src, linear_sampler, xy / vec2<f32>(textureDimensions(src)), 0.0).rgb;
}

// Five bilinear samples approximate a Catmull-Rom reconstruction. Fold the
// two positive weights together and normalize after dropping the four corners.
fn enlarge(p: vec2f) -> vec3f {
    let base = floor(p - .5) + .5;
    let f = p - base;
    let left = -.5 * f * (1. - f) * (1. - f);
    let right = -.5 * f * f * (1. - f);
    let mid = 1. - left - right;
    let at = base + f * (.5 + f * (2. - 1.5 * f)) / mid;
    let row = texel(vec2f(base.x - 1., at.y)) * left.x
            + texel(vec2f(base.x + 2., at.y)) * right.x;
    let col = texel(vec2f(at.x, base.y - 1.)) * left.y
            + texel(vec2f(at.x, base.y + 2.)) * right.y;
    let colour = texel(at) * mid.x * mid.y + row * mid.y + col * mid.x;
    return colour / (mid.x + mid.y - mid.x * mid.y);
}

fn sample_at(p: vec2<f32>) -> vec3<f32> {
    return texel(p * settings.scale);
}

fn resolve(p: vec2<f32>) -> vec3<f32> {
    if any(settings.scale < vec2f(1.)) { return enlarge(p * settings.scale); }
    if settings.scale.x == 1.0 { return sample_at(p); }
    let d = vec2<f32>(0.25, 0.25);
    let e = vec2<f32>(0.25, -0.25);
    return (sample_at(p-d)+sample_at(p+d)+sample_at(p-e)+sample_at(p+e))*0.25;
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = pos.xy;
    let c = resolve(p);
    if settings.strength == 0.0 { return vec4<f32>(c, 1.0); }
    let dx = vec2<f32>(1.0, 0.0);
    let dy = dx.yx;
    let a = resolve(p-dx);
    let b = resolve(p+dx);
    let d = resolve(p-dy);
    let e = resolve(p+dy);
    let low = min(c,min(min(a,b),min(d,e)));
    let high = max(c,max(max(a,b),max(d,e)));
    let range = high-low;
    let weight = settings.strength / (1.0 + 4.0*range);
    let detail = c-(a+b+d+e)*0.25;
    let limit = min(range*0.12,vec3<f32>(0.035));
    return vec4<f32>(c+clamp(detail*weight,-limit,limit),1.0);
}
