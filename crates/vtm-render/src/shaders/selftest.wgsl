// Self-test of the stage maths (appended to common.wgsl): evaluates up to two stages per sample.
// Input per sample (32 words): 0..12 configuration (stage 0: cop c1 c2 aop a1 a2, stage 1: the same; a colour op
// of DISABLE ends the chain), 12..16 diffuse, 16..20 specular, 20..24 tfactor, 24..28 texture 0, 28..32 texture 1
// (floats, RGBA 0..1). Output per sample: RGBA.

@group(0) @binding(0) var<storage, read> st_in: array<u32>;
@group(0) @binding(1) var<storage, read_write> st_out: array<vec4<f32>>;

fn st_v4(b: u32) -> vec4<f32> {
    return vec4<f32>(bitcast<f32>(st_in[b]), bitcast<f32>(st_in[b + 1u]), bitcast<f32>(st_in[b + 2u]),
        bitcast<f32>(st_in[b + 3u]));
}

@compute @workgroup_size(64)
fn cs_stages(@builtin(global_invocation_id) gid: vec3<u32>) {
    let n = arrayLength(&st_out);
    let k = gid.x;
    if (k >= n) {
        return;
    }
    let b = k * 32u;
    var si: StageIn;
    si.diffuse = st_v4(b + 12u);
    si.specular = st_v4(b + 16u);
    si.tfactor = st_v4(b + 20u);
    si.current = si.diffuse;
    for (var s = 0u; s < 2u; s++) {
        let c = b + 6u * s;
        if (st_in[c] == OP_DISABLE) {
            break;
        }
        si.tex = st_v4(b + 24u + 4u * s);
        si.current = ff_stage(st_in[c], st_in[c + 1u], st_in[c + 2u], st_in[c + 3u], st_in[c + 4u], st_in[c + 5u], si);
    }
    st_out[k] = si.current;
}
