// Ray tracing's denoiser (raytracing.md §8.8; engine extension, vendor-neutral: no NRD, no Ray
// Reconstruction). Workgroups of 8 × 8, no subgroup operation (rule V2). No ray query here.
//
// cs_temporal: each pixel's traced terms blended with the history reprojected into the previous frame (object and
// camera motion; a pixel whose previous depth, normal or class differ is taken as new). It also packs what the
// smoothing compares, depth, normal and G-buffer word, into one texel: the guide.
//
// The smoothing works on a grid of half the frame's size. What the rays find changes slowly along a surface; only the
// edges need every pixel. A cell of the grid belongs to the surface that the first of its 2 × 2 pixels shows.
// cs_gather: each cell's terms from the 5 × 5 pixels around that first one.
// cs_wide: two à-trous iterations between the cells, the second with holes.
// cs_fill: every pixel from the cells next to it, or from the pixels around it where no cell lies on its surface.
// Depth, normal and G-buffer word cut the weights everywhere, so nothing is carried over an edge. The light keeps its
// thin lines there.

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
@group(0) @binding(1) var in_a: texture_2d<f32>;
@group(0) @binding(2) var in_l: texture_2d<f32>;
@group(0) @binding(3) var out_a: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(4) var out_l: texture_storage_2d<rgba16float, write>;
// The guide of what `in_a` and `in_l` hold: the frame's, in cs_wide the cells'.
@group(0) @binding(5) var guide: texture_2d<u32>;
@group(0) @binding(6) var out_guide: texture_storage_2d<rg32uint, write>;
// cs_fill: the cells.
@group(0) @binding(7) var cell_guide: texture_2d<u32>;
@group(0) @binding(8) var cell_a: texture_2d<f32>;
@group(0) @binding(9) var cell_l: texture_2d<f32>;
// cs_temporal: the G-buffer, the history and the previous frame's G-buffer.
@group(0) @binding(10) var gb_normal: texture_2d<f32>;
@group(0) @binding(11) var gb_depth: texture_2d<f32>;
@group(0) @binding(12) var gb_id: texture_2d<u32>;
@group(0) @binding(13) var hist_a: texture_2d<f32>;
@group(0) @binding(14) var hist_l: texture_2d<f32>;
@group(0) @binding(15) var prev_normal: texture_2d<f32>;
@group(0) @binding(16) var prev_depth: texture_2d<f32>;
@group(0) @binding(17) var prev_id: texture_2d<u32>;
@group(0) @binding(18) var motion: texture_2d<f32>;

// cs_wide: false for the first iteration, true for the one with holes.
override HOLES: bool = false;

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
fn save(px: vec2<u32>, a: vec4<f32>, l: vec3<f32>) {
    textureStore(out_a, px, a);
    if (p.counts.z >= 2u) { textureStore(out_l, px, vec4<f32>(l, 1.0)); }
}

fn light_at(q: vec2<u32>) -> vec3<f32> {
    if (p.counts.z >= 2u) { return textureLoad(in_l, q, 0).rgb; }
    return vec3<f32>(0.0);
}

// Three halves in two words, for the shared memory. The textures hold halves too, so nothing is lost.
fn pack_halves(v: vec3<f32>) -> vec2<u32> {
    return vec2<u32>(pack2x16float(v.xy), pack2x16float(vec2<f32>(v.z, 0.0)));
}

fn unpack_halves(h: vec2<u32>) -> vec3<f32> {
    return vec3<f32>(unpack2x16float(h.x), unpack2x16float(h.y).x);
}

// The guide holds the depth, and above the normal (folded onto an octahedron, 10 bits an axis) the tag of the G-buffer
// word. A pixel no ray is traced for has tag 0. The tag keeps the class and folds the thing's number to 10 bits: if two
// things ever share one, depth and normal still part them.
fn tag_of(id: u32) -> u32 {
    let cls = id >> 24u;
    if (cls == 0u || cls > 3u) { return 0u; }
    return (cls << 10u) | ((id ^ (id >> 10u)) & 1023u);
}

fn pack_guide(z: f32, n: vec3<f32>, id: u32) -> vec2<u32> {
    let fold = n.xy / max(abs(n.x) + abs(n.y) + abs(n.z), 0.000001);
    let side = select(vec2<f32>(-1.0), vec2<f32>(1.0), fold >= vec2<f32>(0.0));
    let oct = select((1.0 - abs(fold.yx)) * side, fold, n.z >= 0.0);
    let e = vec2<u32>(round((oct * 0.5 + 0.5) * 1023.0));
    return vec2<u32>(bitcast<u32>(z), (tag_of(id) << 20u) | (e.x << 10u) | e.y);
}

fn guide_tag(g: vec2<u32>) -> u32 { return g.y >> 20u; }

// The lowest bit of the depth says whether the pixel lies at an edge: another surface begins right next to it, or the
// frame ends there.
fn at_edge(g: vec2<u32>) -> bool { return (g.x & 1u) == 1u; }

fn guide_depth(g: vec2<u32>) -> f32 { return bitcast<f32>(g.x); }

fn guide_normal(g: vec2<u32>) -> vec3<f32> {
    let e = vec2<f32>(vec2<u32>((g.y >> 10u) & 1023u, g.y & 1023u)) / 1023.0 * 2.0 - 1.0;
    let z = 1.0 - abs(e.x) - abs(e.y);
    let t = max(-z, 0.0);
    return normalize(vec3<f32>(e + select(vec2<f32>(t), vec2<f32>(-t), e >= vec2<f32>(0.0)), z));
}

// Only the level's own surfaces take the traced light.
fn is_lit(tag: u32) -> bool { return p.counts.z >= 2u && (tag >> 10u) == 1u; }

// Pixels the filter hands on as they are: sky and mirrors, and everything while the ray counts are shown.
fn untouched(tag: u32) -> bool { return tag == 0u || p.flags.x == 9u; }

// The size of the grid.
fn cells() -> vec2<i32> { return (vec2<i32>(p.size.xy) + 1) / 2; }

// How far `g` belongs to the surface with depth `z` and normal `n`. `iz` is one over the depth step that counts.
fn surface(z: f32, n: vec3<f32>, iz: f32, g: vec2<u32>) -> f32 {
    return exp(-abs(guide_depth(g) - z) * iz - 64.0 * (1.0 - dot(n, guide_normal(g))));
}

// How alike shadow and AO of `a` and `b` are, measured by the noise of the noisier one.
fn alike(a: vec4<f32>, b: vec4<f32>) -> vec2<f32> {
    return exp(-abs(a.xy - b.xy) / (vec2<f32>(0.035) + 2.0 * max(a.zw, b.zw)));
}

// The same for the light: one over the difference that counts around `l`.
fn light_step(l: vec3<f32>) -> f32 { return 1.0 / (0.08 + 0.25 * length(l)); }

fn binomial3(o: vec2<i32>) -> f32 { return f32((2 - abs(o.x)) * (2 - abs(o.y))); }

fn binomial5(i: i32) -> f32 {
    let k = array<f32, 5>(1.0, 4.0, 6.0, 4.0, 1.0);
    return k[i + 2];
}

// cs_temporal's 8 × 8 pixels with the ring around them, loaded once for all: depth, G-buffer word and normal; shadow
// and AO; light.
var<workgroup> ring_g: array<vec4<u32>, 100>;
var<workgroup> ring_a: array<vec2<f32>, 100>;
var<workgroup> ring_l: array<vec2<u32>, 100>;

@compute @workgroup_size(8, 8, 1)
fn cs_temporal(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_id) local: vec3<u32>,
    @builtin(local_invocation_index) index: u32,
) {
    let corner = vec2<i32>(group.xy) * 8 - 1;
    for (var i = index; i < 100u; i += 64u) {
        let at = corner + vec2<i32>(i32(i % 10u), i32(i / 10u));
        if (any(at < vec2<i32>(0)) || any(at >= vec2<i32>(p.size.xy))) {
            // Word 0 is no surface, so nothing reads the rest of a pixel outside the frame.
            ring_g[i] = vec4<u32>(0u);
            continue;
        }
        let q = vec2<u32>(at);
        let depth = bitcast<u32>(textureLoad(gb_depth, q, 0).r);
        let word = textureLoad(gb_id, q, 0).r;
        ring_g[i] = vec4<u32>(depth, word, pack_halves(textureLoad(gb_normal, q, 0).xyz));
        ring_a[i] = textureLoad(in_a, q, 0).xy;
        ring_l[i] = pack_halves(light_at(q));
    }
    workgroupBarrier();
    let px = gid.xy;
    if (any(px >= vec2<u32>(p.size.xy))) { return; }
    let me = (local.y + 1u) * 10u + local.x + 1u;
    let id = ring_g[me].y;
    let z = bitcast<f32>(ring_g[me].x);
    let n = unpack_halves(ring_g[me].zw);
    var g = pack_guide(z, n, id);
    if (untouched(guide_tag(g))) {
        textureStore(out_guide, px, vec4<u32>(g, 0u, 0u));
        save(px, textureLoad(in_a, px, 0), light_at(px));
        return;
    }
    let raw = ring_a[me];
    let light = unpack_halves(ring_l[me]);
    let lit = is_lit(guide_tag(g));
    // Clip history to the current surface's range. A moving shadow on a
    // stationary floor is invisible to geometric disocclusion tests alone.
    var lo = raw;
    var hi = lo;
    var lo_l = light;
    var hi_l = lo_l;
    var sum = vec2<f32>(0.0);
    var sq = sum;
    var count = 0.0;
    for (var y = 0u; y < 3u; y++) {
        for (var x = 0u; x < 3u; x++) {
            let q = (local.y + y) * 10u + local.x + x;
            let s = ring_g[q];
            if (s.y != id || abs(bitcast<f32>(s.x) - z) > 0.02 * z || dot(n, unpack_halves(s.zw)) < 0.9) { continue; }
            let sample = ring_a[q];
            sum += sample;
            sq += sample * sample;
            count += 1.0;
            lo = min(lo, sample);
            hi = max(hi, sample);
            if (lit) {
                let v = unpack_halves(ring_l[q]);
                lo_l = min(lo_l, v);
                hi_l = max(hi_l, v);
            }
        }
    }
    g.x = (g.x & ~1u) | select(0u, 1u, count < 9.0);
    textureStore(out_guide, px, vec4<u32>(g, 0u, 0u));
    let inv_count = 1.0 / max(1.0, count);
    let mean = sum * inv_count;
    let sigma = sqrt(max(sq * inv_count - mean * mean, vec2<f32>(0.0)));
    var a = raw;
    var l = light;
    // Motion excludes raster jitter. Add previous minus current jitter exactly once.
    let mv = textureLoad(motion, px, 0).xy;
    let q = vec2<f32>(px) + vec2<f32>(0.5) + mv + p.zmap.zw;
    if (p.fog.w <= 0.0 && all(q >= vec2<f32>(0.0)) && all(q < p.size.xy)) {
        let qp = vec2<u32>(q);
        let c = p.prev * vec4<f32>(eye_pos(px, z), 1.0);
        if (c.w > 0.0 && textureLoad(prev_id, qp, 0).r == id &&
            abs(textureLoad(prev_depth, qp, 0).r - c.w) <= 0.02 * c.w &&
            dot(n, textureLoad(prev_normal, qp, 0).xyz) >= 0.9) {
            let old = textureLoad(hist_a, qp, 0).xy;
            let speed = min(length(mv) * 0.02, 0.35);
            let clipped = clamp(old, lo, hi);
            let alpha = clamp(vec2<f32>(0.12 + speed) + 2.0 * abs(clipped - old), vec2<f32>(0.12), vec2<f32>(1.0));
            a = mix(clipped, a, alpha);
            if (lit) {
                let hl = clamp(textureLoad(hist_l, qp, 0).rgb, lo_l, hi_l);
                l = mix(hl, l, min(1.0, 0.25 + speed + length(l - hl)));
            }
        }
    }
    save(px, vec4<f32>(a, sigma), l);
}

// The 19 × 19 pixels that 8 × 8 cells look at, loaded once for all: guide, shadow and AO, light.
var<workgroup> under_g: array<vec2<u32>, 361>;
var<workgroup> under_a: array<u32, 361>;
var<workgroup> under_l: array<vec2<u32>, 361>;

@compute @workgroup_size(8, 8, 1)
fn cs_gather(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_id) local: vec3<u32>,
    @builtin(local_invocation_index) index: u32,
) {
    let corner = vec2<i32>(group.xy) * 16 - 2;
    let last = vec2<i32>(p.size.xy) - 1;
    for (var i = index; i < 361u; i += 64u) {
        let q = vec2<u32>(clamp(corner + vec2<i32>(i32(i % 19u), i32(i / 19u)), vec2<i32>(0), last));
        under_g[i] = textureLoad(guide, q, 0).xy;
        under_a[i] = pack4x8unorm(textureLoad(in_a, q, 0));
        under_l[i] = pack_halves(light_at(q));
    }
    workgroupBarrier();
    let cell = gid.xy;
    if (any(vec2<i32>(cell) >= cells())) { return; }
    let me = i32((local.y * 2u + 2u) * 19u + local.x * 2u + 2u);
    let g = under_g[me];
    let tag = guide_tag(g);
    textureStore(out_guide, cell, vec4<u32>(g, 0u, 0u));
    // No pixel reads such a cell.
    if (untouched(tag)) { return; }
    let lit = is_lit(tag);
    let z = guide_depth(g);
    let n = guide_normal(g);
    let iz = 1.0 / max(0.01 * z, 0.001);
    // The rays of neighbouring pixels differ on purpose. The others are compared with the mean of the nearest ones, not
    // with the cell's own pixel; otherwise all cells would lean to the pixels of one kind.
    var mean = vec4<f32>(0.0);
    var mean_l = vec3<f32>(0.0);
    var weight = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = me + y * 19 + x;
            let qg = under_g[q];
            if (guide_tag(qg) != tag) { continue; }
            let w = binomial3(vec2<i32>(x, y)) * surface(z, n, iz, qg);
            mean += w * unpack4x8unorm(under_a[q]);
            if (lit) { mean_l += w * unpack_halves(under_l[q]); }
            weight += w;
        }
    }
    mean /= weight;
    mean_l /= weight;
    let il = light_step(mean_l);
    var sum_a = vec2<f32>(0.0);
    var sum_l = vec3<f32>(0.0);
    var weights = vec3<f32>(0.0);
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let q = me + y * 19 + x;
            let qg = under_g[q];
            if (guide_tag(qg) != tag) { continue; }
            let w = binomial5(x) * binomial5(y) * surface(z, n, iz, qg);
            let sample = unpack4x8unorm(under_a[q]);
            let wa = w * alike(mean, sample);
            sum_a += wa * sample.xy;
            var wl = 0.0;
            if (lit) {
                let l = unpack_halves(under_l[q]);
                wl = w * exp(-length(l - mean_l) * il);
                sum_l += wl * l;
            }
            weights += vec3<f32>(wa, wl);
        }
    }
    let norm = 1.0 / max(weights, vec3<f32>(0.00001));
    save(cell, vec4<f32>(sum_a * norm.xy, mean.zw), sum_l * norm.z);
}

// The first iteration takes the 3 × 3 cells, the one with holes the 13 cells of a diamond two cells apart.
fn wide_weight(o: vec2<i32>) -> f32 {
    if (!HOLES) { return binomial3(o); }
    let a = abs(o);
    let r = a.x + a.y;
    if (r == 0) { return 1.0; }
    if (r == 1) { return 0.9; }
    return select(0.5, 0.75, a.x == 1);
}

@compute @workgroup_size(8, 8, 1)
fn cs_wide(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (any(vec2<i32>(gid.xy) >= cells())) { return; }
    let g = textureLoad(guide, gid.xy, 0).xy;
    let tag = guide_tag(g);
    if (untouched(tag)) { return; }
    let ca = textureLoad(in_a, gid.xy, 0);
    let lit = is_lit(tag);
    var cl = vec3<f32>(0.0);
    if (lit) { cl = light_at(gid.xy); }
    let il = light_step(cl);
    // How far the kernel reaches and how far apart its cells are: both one, or both two.
    let h = select(1, 2, HOLES);
    let z = guide_depth(g);
    let n = guide_normal(g);
    let iz = 1.0 / (max(0.01 * z, 0.001) * f32(2 * h));
    var sum_a = vec2<f32>(0.0);
    var sum_l = vec3<f32>(0.0);
    var weights = vec3<f32>(0.0);
    for (var y = -h; y <= h; y++) {
        let reach = select(1, 2 - abs(y), HOLES);
        for (var x = -reach; x <= reach; x++) {
            let q = vec2<u32>(clamp(vec2<i32>(gid.xy) + vec2<i32>(x, y) * h, vec2<i32>(0), cells() - 1));
            let qg = textureLoad(guide, q, 0).xy;
            if (guide_tag(qg) != tag) { continue; }
            let w = wide_weight(vec2<i32>(x, y)) * surface(z, n, iz, qg);
            let sample = textureLoad(in_a, q, 0);
            let wa = w * alike(ca, sample);
            sum_a += wa * sample.xy;
            var wl = 0.0;
            if (lit) {
                let l = light_at(q);
                wl = w * exp(-length(l - cl) * il);
                sum_l += wl * l;
            }
            weights += vec3<f32>(wa, wl);
        }
    }
    let norm = 1.0 / max(weights, vec3<f32>(0.00001));
    save(gid.xy, vec4<f32>(sum_a * norm.xy, ca.zw), sum_l * norm.z);
}

@compute @workgroup_size(8, 8, 1)
fn cs_fill(@builtin(global_invocation_id) gid: vec3<u32>) {
    let px = gid.xy;
    if (any(px >= vec2<u32>(p.size.xy))) { return; }
    let g = textureLoad(guide, px, 0).xy;
    let tag = guide_tag(g);
    if (untouched(tag)) {
        save(px, textureLoad(in_a, px, 0), light_at(px));
        return;
    }
    let lit = is_lit(tag);
    let z = guide_depth(g);
    let n = guide_normal(g);
    let iz = 1.0 / (max(0.01 * z, 0.001) * 2.0);
    let own = light_at(px);
    let il = light_step(own);
    // A pixel between the cells has two or four of them next to it, a cell's own pixel only that one.
    let nearest = vec2<i32>(px / 2u);
    let odd = vec2<i32>(px % 2u);
    var sum_a = vec2<f32>(0.0);
    var sum_l = vec3<f32>(0.0);
    var weight = 0.0;
    var weight_l = 0.0;
    for (var y = 0; y <= odd.y; y++) {
        for (var x = 0; x <= odd.x; x++) {
            let c = min(nearest + vec2<i32>(x, y), cells() - 1);
            let cg = textureLoad(cell_guide, c, 0).xy;
            if (guide_tag(cg) != tag) { continue; }
            let w = surface(z, n, iz, cg);
            sum_a += w * textureLoad(cell_a, c, 0).xy;
            weight += w;
            if (lit) {
                // The cell whose light is like the pixel's own counts most, so the edge of a shadow stays where it is.
                let l = textureLoad(cell_l, c, 0).rgb;
                let off = length(l - own) * il;
                let wl = w / (0.1 + off * off);
                sum_l += wl * l;
                weight_l += wl;
            }
        }
    }
    var out = Terms();
    if (weight >= 0.03) {
        out.a = sum_a / weight;
        if (lit) { out.l = sum_l / weight_l; }
    } else {
        // Cells that hardly fit are as good as none.
        out = from_pixels(px, g);
    }
    if (lit && at_edge(g)) {
        // Where a wall meets the floor the light often ends in a dark line one pixel wide, which the smoothing loses.
        // So a pixel at an edge keeps its own light, the more of it the further that is from the smoothed light.
        let share = 8.0 * exp(-length(out.l - own) * il);
        out.l = (own + share * out.l) / (1.0 + share);
    }
    save(px, vec4<f32>(out.a, 0.0, 0.0), out.l);
}

struct Terms {
    a: vec2<f32>,
    l: vec3<f32>,
}

// For a pixel whose surface the cells next to it miss: of a rail narrower than the cells, or seen through the dots of
// a wall that opens. The plain mean of its surface in the 7 × 7 pixels around it. The pixels right next to it mostly
// belong to another surface, so there is no telling how much the terms may differ.
fn from_pixels(px: vec2<u32>, g: vec2<u32>) -> Terms {
    let tag = guide_tag(g);
    let lit = is_lit(tag);
    let z = guide_depth(g);
    let n = guide_normal(g);
    let iz = 1.0 / max(0.03 * z, 0.003);
    let last = vec2<i32>(p.size.xy) - 1;
    var sum = Terms(vec2<f32>(0.0), vec3<f32>(0.0));
    var weight = 0.0;
    for (var y = -3; y <= 3; y++) {
        for (var x = -3; x <= 3; x++) {
            let q = vec2<u32>(clamp(vec2<i32>(px) + vec2<i32>(x, y), vec2<i32>(0), last));
            let qg = textureLoad(guide, q, 0).xy;
            if (guide_tag(qg) != tag) { continue; }
            let w = surface(z, n, iz, qg);
            sum.a += w * textureLoad(in_a, q, 0).xy;
            if (lit) { sum.l += w * light_at(q); }
            weight += w;
        }
    }
    return Terms(sum.a / weight, sum.l / weight);
}
