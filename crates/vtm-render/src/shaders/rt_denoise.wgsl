// Ray tracing's denoiser (raytracing.md §8.8; engine extension, vendor-neutral: no NRD, no Ray
// Reconstruction). Workgroups of 8 × 8, no subgroup operation (rule V2). No ray query here.
//
// cs_temporal: each pixel's traced terms blended with the history reprojected into the previous frame (object and camera
// motion; a pixel whose previous depth, normal or class differ is taken as new). cs_atrous: one à-trous iteration of a
// 5 × 5 B3 kernel with holes of `step` pixels, the weights cut by depth, normal and G-buffer word.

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

struct Step {
    step: vec4<u32>,
}

@group(0) @binding(0) var<uniform> p: RtParams;
@group(0) @binding(1) var gb_normal: texture_2d<f32>;
@group(0) @binding(2) var gb_depth: texture_2d<f32>;
@group(0) @binding(3) var gb_id: texture_2d<u32>;
@group(0) @binding(4) var in_a: texture_2d<f32>;
@group(0) @binding(5) var in_l: texture_2d<f32>;
@group(0) @binding(6) var out_a: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(7) var out_l: texture_storage_2d<rgba16float, write>;
// cs_temporal: the history and the previous frame's G-buffer.
@group(1) @binding(0) var hist_a: texture_2d<f32>;
@group(1) @binding(1) var hist_l: texture_2d<f32>;
@group(1) @binding(2) var prev_normal: texture_2d<f32>;
@group(1) @binding(3) var prev_depth: texture_2d<f32>;
@group(1) @binding(4) var prev_id: texture_2d<u32>;
// cs_atrous: the iteration's hole size.
@group(2) @binding(0) var<uniform> st: Step;

@group(1) @binding(5) var motion: texture_2d<f32>;

fn eye_pos(px: vec2<u32>, w: f32) -> vec3<f32> {
    let ndc = vec2<f32>(
        (f32(px.x) + 0.5) * p.size.z * 2.0 - 1.0,
        1.0 - (f32(px.y) + 0.5) * p.size.w * 2.0,
    );
    let clip = vec4<f32>(ndc * w, p.zmap.x * w + p.zmap.y, w);
    let q = p.inv * clip;
    return q.xyz / q.w;
}

// The first pair holds shadow and AO. The second pair carries their local
// standard deviations to the spatial filter. In heat mode z keeps ray count.
fn save(px: vec2<u32>, a: vec4<f32>, l: vec4<f32>) {
    textureStore(out_a, px, a);
    if (p.counts.z >= 2u) { textureStore(out_l, px, l); }
}

fn light_at(q: vec2<u32>) -> vec4<f32> {
    if (p.counts.z >= 2u) { return textureLoad(in_l, q, 0); }
    return vec4<f32>(0.0);
}

@compute @workgroup_size(8, 8, 1)
fn cs_temporal(@builtin(global_invocation_id) gid: vec3<u32>) {
    let px = gid.xy;
    if (any(px >= vec2<u32>(p.size.xy))) { return; }
    let raw = textureLoad(in_a, px, 0);
    let light = light_at(px);
    let id = textureLoad(gb_id, px, 0).r;
    let cls = id >> 24u;
    if (cls == 0u || cls > 3u || p.flags.x == 9u) {
        save(px, raw, light);
        return;
    }
    let z = textureLoad(gb_depth, px, 0).r;
    let n = textureLoad(gb_normal, px, 0).xyz;
    let lit = cls == 1u && p.counts.z >= 2u;
    // Clip history to the current surface's range. A moving shadow on a
    // stationary floor is invisible to geometric disocclusion tests alone.
    var lo = raw.xy;
    var hi = lo;
    var lo_l = light.rgb;
    var hi_l = lo_l;
    var sum = vec2<f32>(0.0);
    var sq = sum;
    var count = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let at = vec2<i32>(px) + vec2<i32>(x, y);
            if (any(at < vec2<i32>(0)) || any(at >= vec2<i32>(p.size.xy))) { continue; }
            let q = vec2<u32>(at);
            if (textureLoad(gb_id,q,0).r != id || abs(textureLoad(gb_depth,q,0).r-z) > 0.02*z ||
                dot(n,textureLoad(gb_normal,q,0).xyz) < 0.9) { continue; }
            let sample = textureLoad(in_a,q,0).xy;
            sum += sample;
            sq += sample * sample;
            count += 1.0;
            lo = min(lo,sample);
            hi = max(hi,sample);
            if (lit) {
                let v = light_at(q).rgb;
                lo_l = min(lo_l,v);
                hi_l = max(hi_l,v);
            }
        }
    }
    let inv_count = 1.0 / max(1.0,count);
    let mean = sum * inv_count;
    let sigma = sqrt(max(sq * inv_count - mean * mean,vec2<f32>(0.0)));
    var a = raw.xy;
    var l = light.rgb;
    // Motion excludes raster jitter. Add previous minus current jitter exactly once.
    let mv = textureLoad(motion,px,0).xy;
    let q = vec2<f32>(px) + vec2<f32>(0.5) + mv + p.zmap.zw;
    if (p.fog.w <= 0.0 && all(q >= vec2<f32>(0.0)) && all(q < p.size.xy)) {
        let qp = vec2<u32>(q);
        let c = p.prev * vec4<f32>(eye_pos(px,z),1.0);
        if (c.w > 0.0 && textureLoad(prev_id,qp,0).r == id &&
            abs(textureLoad(prev_depth,qp,0).r - c.w) <= 0.02*c.w &&
            dot(n, textureLoad(prev_normal,qp,0).xyz) >= 0.9) {
            let old = textureLoad(hist_a,qp,0).xy;
            let speed = min(length(mv)*0.02,0.35);
            let clipped = clamp(old,lo,hi);
            let alpha = clamp(vec2<f32>(0.12 + speed) + 2.0*abs(clipped-old),vec2<f32>(0.12),vec2<f32>(1.0));
            a = mix(clipped,a,alpha);
            if (lit) {
                let hl = clamp(textureLoad(hist_l,qp,0).rgb,lo_l,hi_l);
                l = mix(hl,l,min(1.0,0.25 + speed + length(l-hl)));
            }
        }
    }
    save(px,vec4<f32>(a,sigma),vec4<f32>(l,1.0));
}

@compute @workgroup_size(8, 8, 1)
fn cs_atrous(@builtin(global_invocation_id) gid: vec3<u32>) {
    let px = gid.xy;
    if (any(px >= vec2<u32>(p.size.xy))) { return; }
    let id = textureLoad(gb_id, px, 0).r;
    let ca = textureLoad(in_a, px, 0);
    let cl = light_at(px);
    let cls = id >> 24u;
    if (cls == 0u || cls > 3u || p.flags.x == 9u) {
        save(px, ca, cl);
        return;
    }
    let lit = cls == 1u && p.counts.z >= 2u;
    let z = textureLoad(gb_depth, px, 0).r;
    let n = textureLoad(gb_normal, px, 0).xyz;
    let kernel = array<f32, 5>(1.0, 4.0, 6.0, 4.0, 1.0);
    let h = i32(st.step.x);
    var sum_a = vec2<f32>(0.0);
    var sum_l = vec3<f32>(0.0);
    var weights = vec3<f32>(0.0);
    let maxp = vec2<i32>(p.size.xy) - 1;
    for (var j = -2; j <= 2; j++) {
        for (var i = -2; i <= 2; i++) {
            let q = vec2<u32>(clamp(vec2<i32>(px) + vec2<i32>(i, j)*h,vec2<i32>(0),maxp));
            if (textureLoad(gb_id,q,0).r != id) { continue; }
            let qz = textureLoad(gb_depth,q,0).r;
            let qn = textureLoad(gb_normal,q,0).xyz;
            let wz = exp(-abs(qz-z)/(max(0.01*z,0.001)*f32(h)));
            let wn = pow(max(dot(n,qn),0.0),64.0);
            let w = kernel[i+2]*kernel[j+2]*wz*wn;
            let sample = textureLoad(in_a,q,0);
            let wa = w * exp(-abs(ca.xy-sample.xy)/(vec2<f32>(0.035)+2.0*max(ca.zw,sample.zw)));
            sum_a += wa*sample.xy;
            var wl = 0.0;
            if (lit) {
                let l = light_at(q).rgb;
                wl = w * exp(-length(l-cl.rgb)/(0.08+0.25*length(cl.rgb)));
                sum_l += wl*l;
            }
            weights += vec3<f32>(wa,wl);
        }
    }
    let norm = 1.0/max(weights,vec3<f32>(0.00001));
    save(px,vec4<f32>(sum_a*norm.xy,ca.zw),vec4<f32>(sum_l*norm.z,1.0));
}
