// Ray tracing's trace pass. One invocation per pixel of
// the G-buffer, workgroups of 8 × 8 (rule V2: no subgroup operation, no assumption on the subgroup size). Inline ray
// queries only (rule V4), only cutouts non-opaque (rule V5). Positions are relative to the eye (the frame origin, §8.3).
//
// Outputs per pixel: the shadow factor V and the occlusion factor AO (out_a.x, out_a.y; out_a.z the rays traced, the
// heat view), the light the traced splats add before the material's texture multiplies it (out_l.rgb), and the
// reflection of a reflective group's pixel (out_r.rgb).

enable wgpu_ray_query;

struct RtParams {
    // Back-buffer clip space -> position relative to the eye.
    inv: mat4x4<f32>,
    // Position relative to the eye -> back-buffer clip space.
    view: mat4x4<f32>,
    // Position relative to the eye now -> the previous frame's clip space (the denoiser's reprojection).
    prev: mat4x4<f32>,
    // Target width, height and their inverses.
    size: vec4<f32>,
    // clip z = zmap.x * clip w + zmap.y (the view's lens).
    zmap: vec4<f32>,
    // Shadows, lights, the step, the frame number.
    counts: vec4<u32>,
    // The fog colour; w > 0: the history is reset.
    fog: vec4<f32>,
    // AO ray length, AO strength, tangent of the shadow cone half angle, defer AO.
    misc: vec4<f32>,
    // Debug view code (0 none), shadow rays per shadow, world present in slot zero, cutout offset.
    flags: vec4<u32>,
    ranks: array<vec4<u32>,16>,
}

struct RtShadowGpu {
    // The light point; w the bits of the casting thing's id.
    lp: vec3<f32>,
    caster: u32,
    // The unit direction d from the light point to the thing; w the fade / 255.
    d: vec4<f32>,
    // The point P 4 units above the thing; w the reach r.
    pa: vec4<f32>,
    // Projection axes, radius and projected height.
    a: vec4<f32>,
    c: vec4<f32>,
}

struct RtLightGpu {
    // The position; w the current intensity R.
    pos: vec4<f32>,
    // The colour on the 0..255 scale.
    colour: vec3<f32>,
    mask: u32,
}

@group(0) @binding(0) var tlas: acceleration_structure;
@group(0) @binding(1) var gb_normal: texture_2d<f32>;
@group(0) @binding(2) var gb_depth: texture_2d<f32>;
@group(0) @binding(3) var gb_id: texture_2d<u32>;
@group(0) @binding(4) var out_a: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(5) var out_l: texture_storage_2d<rgba16float, write>;
@group(0) @binding(6) var out_r: texture_storage_2d<rgba16float, write>;
@group(0) @binding(7) var<uniform> p: RtParams;
@group(0) @binding(8) var<storage, read> shadows: array<RtShadowGpu>;
@group(0) @binding(9) var<storage, read> lights: array<RtLightGpu>;
@group(0) @binding(10) var splat_tex: texture_2d<f32>;
@group(0) @binding(11) var splat_samp: sampler;
@group(0) @binding(12) var scene: texture_2d<f32>;

// One record per triangle, in BLAS primitive order. The second world
// geometry (if present) contains the alpha-tested groups.
struct Surface {
    uv: array<vec4<f32>,3>,
    colours: vec4<u32>,
    normal: vec4<f32>,
    rects: vec4<u32>,
}
@group(0) @binding(13) var atlas: texture_2d<f32>;
@group(0) @binding(14) var<storage, read> surfaces: array<Surface>;
@group(0) @binding(15) var<storage, read> bases: array<u32>;

fn unpack_pair(word:u32) -> vec2<u32> {
    return vec2<u32>(word & 65535u, word >> 16u);
}

fn texel(rect:vec2<u32>, uv:vec2<f32>) -> vec4<f32> {
    if (rect.y == 0u) { return vec4<f32>(1.0); }
    let extent = unpack_pair(rect.y);
    let at = min(vec2<u32>(fract(uv)*vec2<f32>(extent)),extent-1u);
    return textureLoad(atlas,unpack_pair(rect.x)+at,0);
}

fn coords(s: Surface, bary: vec2<f32>) -> vec4<f32> {
    let origin = s.uv[0];
    let edges = mat2x4<f32>(s.uv[1] - origin, s.uv[2] - origin);
    return origin + edges * bary;
}

fn covered(geometry:u32, primitive:u32, b:vec2<f32>) -> bool {
    let index = select(0u,p.flags.w,geometry != 0u) + primitive;
    if (index >= arrayLength(&surfaces)) { return false; }
    let s = surfaces[index];
    // Match the raster maskedwall point sample and GREATER 128 comparison.
    return s.rects.y != 0u && round(texel(s.rects.xy,coords(s,b).xy).a*255.0)>128.0;
}

// Instance masks.
const MASK_WORLD: u32 = 0x01u;
const MASK_CARRIER: u32 = 0x04u;
const MASK_THINGS: u32 = 0x02u | MASK_CARRIER;
// A ray starts this far off its surface along the normal.
const EPS: f32 = 0.5;

// The position relative to the eye of pixel `px` whose linear eye depth is `w` (§8.2: the inverse of the view's
// transform; pixel centres at +½).
fn eye_pos(px: vec2<u32>, w: f32) -> vec3<f32> {
    let ndc = vec2<f32>(
        (f32(px.x) + 0.5) * p.size.z * 2.0 - 1.0,
        1.0 - (f32(px.y) + 0.5) * p.size.w * 2.0,
    );
    let clip = vec4<f32>(ndc * w, p.zmap.x * w + p.zmap.y, w);
    let q = p.inv * clip;
    return q.xyz / q.w;
}

// The frame (a, c) of a unit direction e: a = (e × Z) / |e × Z|,
// c = a × e; for a vertical e, c = (X × e) / |X × e| and a = e × c.
fn frame_of(e: vec3<f32>) -> array<vec3<f32>, 2> {
    let ez = cross(e, vec3<f32>(0.0, 0.0, 1.0));
    let l = length(ez);
    if (l < 1e-6) {
        let c = normalize(cross(vec3<f32>(1.0, 0.0, 0.0), e));
        return array<vec3<f32>, 2>(cross(e, c), c);
    }
    let a = ez / l;
    return array<vec3<f32>, 2>(a, cross(a, e));
}

// Rotate each blue-noise sample stream through a low-discrepancy temporal
// sequence. The two coordinates advance at different rates.
fn rand01(px: vec2<u32>, frame: u32, stream: u32) -> f32 {
    let offset = stream * 0x9e3779b9u;
    let q = (px + vec2<u32>(offset >> 16u,offset >> 24u)) & vec2<u32>(15u);
    let word = p.ranks[q.y][q.x / 4u];
    let rank = (word >> (8u * (q.x % 4u))) & 255u;
    let phase = frame * select(0xc13fa9a9u,0x91e10da5u,(stream & 1u) != 0u) + offset;
    return fract((f32(rank) + 0.5) / 256.0 + f32(phase >> 8u) / 16777216.0);
}

// A workgroup covers one 8x8 tile. Build the AABB of its visible receivers
// in eye-relative world space, including their depth range. Each lane tests
// one bounded light and caster. Two bit sets preserve the original order.
var<workgroup> lower: array<atomic<u32>,3>;
var<workgroup> upper: array<atomic<u32>,3>;
var<workgroup> shadow_bits: array<atomic<u32>,2>;
var<workgroup> light_bits: array<atomic<u32>,2>;

fn ordered(v: f32) -> u32 {
    let bits = bitcast<u32>(v);
    return bits ^ select(0x80000000u,0xffffffffu,(bits >> 31u) != 0u);
}

fn unordered(bits: u32) -> f32 {
    return bitcast<f32>(bits ^ select(0xffffffffu,0x80000000u,(bits >> 31u) != 0u));
}

fn tile_lists(lane:u32, cls:u32, x:vec3<f32>) {
    if (cls >= 1u && cls <= 3u) {
        for (var k=0u;k<3u;k++) {
            atomicMax(&lower[k],~ordered(x[k]));
            atomicMax(&upper[k],ordered(x[k]));
        }
    }
    workgroupBarrier();
    if (atomicLoad(&upper[0]) != 0u && lane < max(p.counts.x,p.counts.y)) {
        var lo: vec3<f32>;
        var hi: vec3<f32>;
        for (var k=0u;k<3u;k++) {
            lo[k] = unordered(~atomicLoad(&lower[k]));
            hi[k] = unordered(atomicLoad(&upper[k]));
        }
        let bit = 1u << (lane % 32u);
        if (lane < p.counts.x) {
            let s = shadows[lane].pa;
            if (distance(s.xyz,clamp(s.xyz,lo,hi)) <= s.w + 0.01) {
                atomicOr(&shadow_bits[lane/32u], bit);
            }
        }
        if (lane < p.counts.y) {
            let l = lights[lane].pos;
            // The splat is square, including the corners outside its inscribed circle.
            if (distance(l.xyz,clamp(l.xyz,lo,hi)) <= 1.415*l.w + 0.01) {
                atomicOr(&light_bits[lane/32u], bit);
            }
        }
    }
    workgroupBarrier();
}

// Two unit vectors perpendicular to the unit vector w.
fn basis(w: vec3<f32>) -> array<vec3<f32>, 2> {
    var t = vec3<f32>(1.0, 0.0, 0.0);
    if (abs(w.x) > 0.9) {
        t = vec3<f32>(0.0, 1.0, 0.0);
    }
    let u = normalize(cross(t, w));
    return array<vec3<f32>, 2>(u, cross(w, u));
}

// Whether anything of `mask` lies on the ray from `o` along the unit `dir` within `tmax`.
fn occluded(o: vec3<f32>, dir: vec3<f32>, tmax: f32, mask: u32) -> bool {
    if (tmax <= 0.0) {
        return false;
    }
    var rq: ray_query;
    rayQueryInitialize(
        &rq,
        tlas,
        RayDesc(RAY_FLAG_TERMINATE_ON_FIRST_HIT, mask, 0.0, tmax, o, dir),
    );
    while (rayQueryProceed(&rq)) {
        let c = rayQueryGetCandidateIntersection(&rq);
        if (covered(c.geometry_index,c.primitive_index,c.barycentrics)) {
            rayQueryConfirmIntersection(&rq);
        }
    }
    return rayQueryGetCommittedIntersection(&rq).kind != RAY_QUERY_INTERSECTION_NONE;
}

struct Hit {
    // The distance along the ray; negative: no hit.
    t: f32,
    // The instance's id (a thing's id; 0 for the world).
    id: u32,
    world: bool,
    surface: u32,
    bary: vec2<f32>,
}

// The closest hit of the ray of `mask` within `tmax`.
fn closest(o: vec3<f32>, dir: vec3<f32>, tmax: f32, mask: u32) -> Hit {
    if (tmax <= 0.0) {
        return Hit(-1.0, 0u, false,0u,vec2<f32>(0.0));
    }
    var rq: ray_query;
    rayQueryInitialize(&rq, tlas, RayDesc(0u, mask, 0.0, tmax, o, dir));
    while (rayQueryProceed(&rq)) {
        let c = rayQueryGetCandidateIntersection(&rq);
        if (covered(c.geometry_index,c.primitive_index,c.barycentrics)) {
            rayQueryConfirmIntersection(&rq);
        }
    }
    let hit = rayQueryGetCommittedIntersection(&rq);
    if (hit.kind == RAY_QUERY_INTERSECTION_NONE) {
        return Hit(-1.0, 0u, false,0u,vec2<f32>(0.0));
    }
    var index = 0u;
    if (p.counts.z >= 4u && hit.instance_index < arrayLength(&bases)) {
        index = bases[hit.instance_index] + hit.primitive_index + select(0u,p.flags.w,hit.geometry_index != 0u);
    }
    return Hit(hit.t,hit.instance_custom_data,p.flags.z != 0u && hit.instance_index == 0u,index,hit.barycentrics);
}

// §8.4: the shadow factor of the pixel at `x` (normal `n`, G-buffer word `id`): the product of 1 − strength over the
// shadows it receives. `rays` counts the rays traced.
fn shadow_factor(px: vec2<u32>, x: vec3<f32>, n: vec3<f32>, id: u32, rays: ptr<function, u32>) -> f32 {
    var v = 1.0;
    let cls = id >> 24u;
    let per = max(p.flags.y, 1u);
    for (var word=0u;word<2u;word++) {
        var bits = atomicLoad(&shadow_bits[word]);
        while (bits != 0u) {
            let i = word * 32u + firstTrailingBit(bits);
            bits &= bits - 1u;
            let s = shadows[i];
            let tid = s.caster;
            // 1. X faces the light, and is not on T itself.
            if (cls == 2u && (id & 0xffffffu) == tid) {
                continue;
            }
            let d = s.d.xyz;
            if (dot(n, d) > 0.0) {
                continue;
            }
            // 2. Within the reach of P.
            if (distance(x, s.pa.xyz) > s.pa.w) {
                continue;
            }
            // 4. Within the quad of §13.1 in the frame of d (a parallel projection keeps a and c).
            let r = x - s.lp.xyz;
            let ca = dot(s.a.xyz, r);
            let cc = dot(s.c.xyz, r);
            let rho = s.a.w;
            let hh = s.c.w;
            if (rho <= 0.0 || hh <= 0.0 || abs(ca) > 2.0 * rho || cc < -rho || cc > hh - rho) {
                continue;
            }
            let along = dot(r, d);
            if (along <= 0.0) {
                continue;
            }
            // The grey of §13.1 at X: f at the foot edge falling to f/3 at the top edge.
            let strength = s.d.w * mix(1.0, 1.0 / 3.0, clamp((cc + rho) / hh, 0.0, 1.0));
            // 3. Rays along −d (jittered within the cone) hit T before any world geometry.
            let o = x + n * EPS;
            let b = array<vec3<f32>,2>(s.a.xyz,s.c.xyz);
            var hits = 0u;
            for (var k = 0u; k < per; k = k + 1u) {
                let u1 = rand01(px, p.counts.w, 2u * k + 1u + i * 8u);
                let u2 = rand01(px, p.counts.w, 2u * k + 2u + i * 8u);
                let rr = p.misc.z * sqrt(u1);
                let phi = 6.2831853 * u2;
                let dir = normalize(-d + rr * (cos(phi) * b[0] + sin(phi) * b[1]));
                let tmax = along / max(dot(dir, -d), 0.5);
                let hit = closest(o, dir, tmax, MASK_THINGS | MASK_WORLD);
                *rays += 1u;
                if (hit.t >= 0.0 && !hit.world && hit.id == tid) {
                    hits += 1u;
                }
            }
            v = v * (1.0 - strength * f32(hits) / f32(per));
        }
    }
    return v;
}

// §8.5: the light the traced splats add at a world pixel (before the material's texture multiplies it).
fn splat_light(x: vec3<f32>, n: vec3<f32>, reflected:bool, rays: ptr<function, u32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    let fr = frame_of(-n);
    for (var word=0u;word<2u;word++) {
        // The reflected point can be outside this workgroup's receiver bounds.
        var bits = atomicLoad(&light_bits[word]);
        if (reflected) { bits=0xffffffffu; }
        while (bits != 0u) {
            let i = word * 32u + firstTrailingBit(bits);
            bits &= bits - 1u;
            if (i>=p.counts.y) { break; }
            let l = lights[i];
            let lp = l.pos.xyz;
            let big_r = l.pos.w;
            let s = dot(n, lp - x);
            if (s < -0.1 || s > big_r - 50.0) {
                continue;
            }
            let rho = sqrt(max(big_r * big_r - s * s, 0.0));
            if (rho <= 0.0) {
                continue;
            }
            let foot = lp - s * n;
            let uv = vec2<f32>(
                0.5 + dot(fr[0], x - foot) / (2.0 * rho),
                0.5 + dot(fr[1], x - foot) / (2.0 * rho),
            );
            if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
                continue;
            }
            let texel = textureSampleLevel(splat_tex, splat_samp, uv, 0.0).rgb;
            let diffuse = min(round(l.colour.rgb * (big_r - s) / 392.0), vec3<f32>(255.0)) / 255.0;
            let add = texel * diffuse;
            if (max(add.r, max(add.g, add.b)) <= 0.0) {
                continue;
            }
            let o = x + n * EPS;
            let to = lp - o;
            let dist = length(to);
            *rays = *rays + 1u;
            if (dist <= 1.0 || !occluded(o, to / dist, dist - 1.0, l.mask)) {
                sum = sum + add;
            } else if ((l.mask & MASK_CARRIER) == 0u) {
                // The personal fill approximates scattered light in the caves.
                // Retain a little detail behind actors, never through rock.
                *rays += 1u;
                if (!occluded(o, to / dist, dist - 1.0, MASK_WORLD)) {
                    sum += 0.30 * add;
                }
            }
        }
    }
    return sum;
}

// §8.6: one cosine-weighted ray in the hemisphere of n, 48 units, at most 0.6 of occlusion.
fn ambient_occlusion(px: vec2<u32>, x: vec3<f32>, n: vec3<f32>, rays: ptr<function, u32>) -> f32 {
    let u1 = rand01(px, p.counts.w, 101u);
    let u2 = rand01(px, p.counts.w, 102u);
    let r = sqrt(u1);
    let phi = 6.2831853 * u2;
    let b = basis(n);
    let dir = normalize(r * cos(phi) * b[0] + r * sin(phi) * b[1] + sqrt(max(1.0 - u1, 0.0)) * n);
    *rays = *rays + 1u;
    if (occluded(x + n * EPS, dir, p.misc.x, MASK_WORLD | MASK_THINGS)) {
        return 1.0 - p.misc.y;
    }
    return 1.0;
}

// One bounce. A directly visible hit can reuse the original material passes.
// Otherwise shade the primitive from the two UV sets and the vertex lighting.
fn shade_hit(hit:Hit,h:vec3<f32>,dir:vec3<f32>,rays:ptr<function,u32>) -> vec3<f32> {
    if (hit.surface >= arrayLength(&surfaces)) { return p.fog.rgb; }
    let s=surfaces[hit.surface];
    let b=hit.bary;
    let uv=coords(s,b);
    let base=texel(s.rects.xy,uv.xy).rgb;
    var light=unpack4x8unorm(s.colours.x).bgr*(1.0-b.x-b.y)
        +unpack4x8unorm(s.colours.y).bgr*b.x+unpack4x8unorm(s.colours.z).bgr*b.y;
    if (s.rects.w!=0u) {
        light=texel(s.rects.zw,clamp(uv.zw,vec2<f32>(0.0),vec2<f32>(0.999999))).rgb*f32(s.colours.w)/255.0;
    }
    if (hit.world && dot(s.normal.xyz,s.normal.xyz)>0.5) {
        let n=faceForward(s.normal.xyz,dir,s.normal.xyz);
        light+=splat_light(h,n,true,rays);
    }
    return min(base*light,vec3<f32>(1.0));
}

fn reflection(x: vec3<f32>, n: vec3<f32>, rays: ptr<function, u32>) -> vec3<f32> {
    let v = normalize(x);
    let dir = reflect(v, n);
    *rays = *rays + 1u;
    let hit = closest(x + n * EPS, dir, 100000.0, MASK_WORLD | MASK_THINGS);
    if (hit.t < 0.0) {
        return p.fog.rgb;
    }
    let h = x + n * EPS + dir * hit.t;
    let c = p.view * vec4<f32>(h, 1.0);
    if (c.w > 0.0) {
        let ndc = c.xy / c.w;
        let q = vec2<f32>((ndc.x + 1.0)*0.5*p.size.x, (1.0 - ndc.y)*0.5*p.size.y);
        if (all(q >= vec2<f32>(0.0)) && all(q < p.size.xy)) {
            let at = vec2<u32>(q);
            let id = textureLoad(gb_id,at,0).r;
            let expected = select((2u << 24u) | hit.id, 1u << 24u, hit.world);
            let z = textureLoad(gb_depth,at,0).r;
            if (id == expected && abs(z-c.w) <= 0.03*c.w + 1.0) {
                return textureLoad(scene,at,0).rgb;
            }
        }
    }
    return shade_hit(hit,h,dir,rays);
}

@compute @workgroup_size(8, 8, 1)
fn cs_trace(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
    let px = gid.xy;
    let inside = all(px < vec2<u32>(p.size.xy));
    var id = 0u;
    var x = vec3<f32>(0.0);
    if (inside) {
        id = textureLoad(gb_id,px,0).r;
        if (id != 0u) { x = eye_pos(px,textureLoad(gb_depth,px,0).r); }
    }
    let cls = id >> 24u;
    tile_lists(lane,cls,x);
    if (!inside) { return; }
    var a = vec4<f32>(1.0, 1.0, 0.0, 1.0);
    var l = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    var r = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    if (cls != 0u) {
        let gn = textureLoad(gb_normal, px, 0);
        let n = normalize(gn.xyz);
        var rays = 0u;
        let step = p.counts.z;
        if (step >= 1u && cls <= 3u) {
            a.x = shadow_factor(px, x, n, id, &rays);
        }
        if (step >= 2u && cls == 1u) {
            l = vec4<f32>(splat_light(x, n, false, &rays), 1.0);
        }
        if (step >= 3u && cls <= 3u) {
            a.y = ambient_occlusion(px, x, n, &rays);
        }
        if (step >= 4u && cls == 5u) {
            r = vec4<f32>(reflection(x, n, &rays), 1.0);
        }
        a.z = f32(rays) / 255.0;
    }
    textureStore(out_a, px, a);
    if (p.counts.z >= 2u) { textureStore(out_l, px, l); }
    if (p.counts.z >= 4u) { textureStore(out_r, px, r); }
}
