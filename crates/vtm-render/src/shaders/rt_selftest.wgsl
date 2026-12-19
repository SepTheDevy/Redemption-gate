// Ray tracing's self-test: parallel rays over a 64 × 64 grid
// against a synthetic scene (a floor, a box on it, a second box placed by its instance transform, and a two-bone strip
// skinned on the CPU), one shadow ray and one occlusion ray per cell. The CPU computes the same answers from the same
// triangles (`rt::selftest`).

enable wgpu_ray_query;

@group(0) @binding(0) var tlas: acceleration_structure;
@group(0) @binding(1) var<storage, read_write> result: array<u32>;

const N: u32 = 64u;

// The cell's point on the floor (z = 0) of the square −2 .. 2.
fn cell(c: vec2<u32>) -> vec3<f32> {
    return vec3<f32>(-2.0 + 4.0 * (f32(c.x) + 0.5) / f32(N), -2.0 + 4.0 * (f32(c.y) + 0.5) / f32(N), 0.0);
}

fn hit(o: vec3<f32>, dir: vec3<f32>, tmax: f32) -> u32 {
    var rq: ray_query;
    rayQueryInitialize(&rq, tlas, RayDesc(RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_TERMINATE_ON_FIRST_HIT, 0xffu, 0.0, tmax, o, dir));
    rayQueryProceed(&rq);
    if (rayQueryGetCommittedIntersection(&rq).kind != RAY_QUERY_INTERSECTION_NONE) {
        return 1u;
    }
    return 0u;
}

@compute @workgroup_size(8, 8, 1)
fn cs_selftest(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= N || gid.y >= N) {
        return;
    }
    let o = cell(gid.xy) + vec3<f32>(0.0, 0.0, 0.01);
    // The shadow ray: towards a light up and to the side; the occlusion ray: straight up, 1.5 long.
    let shadow = hit(o, normalize(vec3<f32>(0.4, 0.3, 1.0)), 100.0);
    let ao = hit(o, vec3<f32>(0.0, 0.0, 1.0), 1.5);
    result[gid.y * N + gid.x] = shadow | (ao << 1u);
}
