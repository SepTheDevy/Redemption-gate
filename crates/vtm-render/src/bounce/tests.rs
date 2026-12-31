use super::*;
use crate::style::flicker::Flicker;

const ROOM: f32 = 6. * METRE;

/// Six walls seen from inside, two triangles each: left, right, front, back, floor, ceiling.
fn room(lo: Vec3, hi: Vec3) -> Vec<Vec3> {
    let mut corners = Vec::new();
    for k in 0..3 {
        for end in [lo, hi] {
            let (i, j) = ((k + 1) % 3, (k + 2) % 3);
            let at = |a: bool, b: bool| {
                let mut p = [0.; 3];
                p[k] = end[k];
                p[i] = if a { hi[i] } else { lo[i] };
                p[j] = if b { hi[j] } else { lo[j] };
                p
            };
            let mut quad = [
                at(false, false),
                at(true, false),
                at(true, true),
                at(false, true),
            ];
            if end[k] == hi[k] {
                quad.reverse();
            }
            let [a, b, c, d] = quad;
            corners.extend([a, b, c, a, c, d]);
        }
    }
    corners
}

fn lamp(at: Vec3, power: f32) -> Light {
    Light {
        at,
        reach: 12. * METRE,
        colour: [1.; 3],
        power,
        cone: None,
        flicker: Flicker::Steady,
        seed: 0.,
        halo: 0.,
        size: 0.1 * METRE,
        fall: 8.,
        shadow: false,
        brief: 0.,
        faces: false,
    }
}

fn baked(corners: &[Vec3], faces: &[Face], lamps: Vec<Light>) -> Probes {
    let table = Table::new([[-500.; 3], [1500.; 3]], lamps);
    bake(&Place {
        corners,
        faces,
        walls: &Walls::new(corners),
        lamps: &table,
        painted: &|_, _| [0.; 3],
        sky: [[0.; 3]; 2],
    })
}

/// In a closed room whose walls all glow alike, light is the same everywhere: what they send
/// out divided by the share they swallow.
#[test]
fn a_glowing_box_is_evenly_lit() {
    let corners = room([0.; 3], [ROOM; 3]);
    let face = Face {
        colour: [0.5, 0.2, 0.],
        glow: [0.1, 0.1, 0.3],
    };
    let probes = baked(&corners, &[face; 12], Vec::new());
    for (p, n) in [
        ([100., 120., 0.], [0., 0., 1.]),
        ([0., 200., 150.], [1., 0., 0.]),
        ([160., 160., 160.], [0., -1., 0.]),
    ] {
        let light = probes.at(p, n, n).unwrap();
        for (got, want) in light.into_iter().zip([0.2, 0.125, 0.3]) {
            assert!((got - want).abs() < 0.005, "{light:?}");
        }
    }
}

#[test]
fn a_red_wall_tints_the_floor_beside_it() {
    let corners = room([0.; 3], [ROOM; 3]);
    let grey = Face {
        colour: [0.4; 3],
        glow: [0.; 3],
    };
    let mut faces = [grey; 12];
    faces[..2].fill(Face {
        colour: [0.7, 0.03, 0.03],
        glow: [0.; 3],
    });
    let middle = ROOM / 2.;
    let probes = baked(
        &corners,
        &faces,
        vec![lamp([middle, middle, 0.8 * ROOM], 2.)],
    );
    let up = [0., 0., 1.];
    let tint = |x: f32| {
        let [r, g, _] = probes.at([x, middle, 0.], up, up).unwrap();
        r / g
    };
    assert!(tint(25.) > 1.5, "beside {}", tint(25.));
    assert!(
        tint(ROOM - 25.) < 0.75 * tint(25.),
        "across {}",
        tint(ROOM - 25.)
    );
}

/// Two rooms, one with a lamp, for the test on the graphics card.
pub(crate) fn two_rooms() -> (Probes, Vec3) {
    let gap = 0.1 * METRE;
    let mut corners = room([0.; 3], [ROOM; 3]);
    let hi = [2. * ROOM + gap, ROOM, ROOM];
    corners.extend(room([ROOM + gap, 0., 0.], hi));
    let mut faces = [Face {
        colour: [0.5, 0.4, 0.3],
        glow: [0.; 3],
    }; 24];
    faces[14..16].fill(Face {
        colour: [0.2, 0.5, 0.2],
        glow: [0.02, 0.1, 0.05],
    });
    let lamps = vec![lamp([ROOM / 3., ROOM / 2., 0.7 * ROOM], 3.)];
    (baked(&corners, &faces, lamps), hi)
}

/// Two rooms share a wall that is ten centimetres thick, only one has a lamp.
#[test]
fn no_light_gets_through_a_wall() {
    let gap = 0.1 * METRE;
    for shift in [0., 0.3 * METRE, 0.7 * METRE, 1.1 * METRE] {
        let edge = ROOM + shift;
        let mut corners = room([0.; 3], [edge, ROOM, ROOM]);
        corners.extend(room([edge + gap, 0., 0.], [edge + gap + ROOM, ROOM, ROOM]));
        let face = Face {
            colour: [0.5; 3],
            glow: [0.; 3],
        };
        let probes = baked(
            &corners,
            &[face; 24],
            vec![lamp([ROOM / 2., ROOM / 2., ROOM / 2.], 3.)],
        );
        let mean = |x: f32, n: Vec3| {
            let mut sum = 0.;
            for i in 0..36 {
                let p = [
                    x,
                    (0.5 + (i % 6) as f32) * ROOM / 6.,
                    (0.5 + (i / 6) as f32) * ROOM / 6.,
                ];
                sum += luma(probes.at(p, n, n).unwrap_or_default()) / 36.;
            }
            sum
        };
        let bright = mean(edge, [-1., 0., 0.]);
        let dark = mean(edge + gap, [1., 0., 0.]);
        assert!(bright > 0.05, "lit side {bright}");
        assert!(dark < 0.02 * bright, "{shift}: {dark} of {bright}");
    }
}

#[test]
fn folding_and_unfolding_agree() {
    for d in directions(500) {
        let back = unfold(fold(d));
        assert!(dot(d, back) > 0.999_99, "{d:?} {back:?}");
    }
}

#[test]
fn a_big_place_keeps_to_its_share() {
    // Four hundred metres of ground with a wall every eight metres.
    let far = 400. * METRE;
    let mut corners = vec![
        [0., 0., 0.],
        [far, 0., 0.],
        [far, far, 0.],
        [0., 0., 0.],
        [far, far, 0.],
        [0., far, 0.],
    ];
    for i in 0..50 {
        let x = i as f32 * 8. * METRE;
        corners.extend([[x, 0., 0.], [x, far, 0.], [x, far, 5. * METRE]]);
    }
    let (_, cell, size, wanted) = grid(&corners);
    let count = wanted.iter().filter(|w| **w).count();
    assert!(count <= MOST && count > MOST / 3, "{count} of {size:?}");
    assert!(cell > SPACING);
}

#[test]
fn the_shader_reads_what_we_write() {
    let source = format!(
        "{WGSL}
@group(0) @binding(0) var<storage,read> bounce: Bounce;
@group(0) @binding(1) var bounce_index: texture_3d<u32>;
@group(0) @binding(2) var bounce_sight: texture_2d<f32>;
@group(0) @binding(3) var bounce_smooth: sampler;
@group(0) @binding(4) var<storage,read_write> found: array<vec4f>;
@compute @workgroup_size(1) fn main(@builtin(global_invocation_id) id:vec3u){{
    found[id.x]=bounce_at(vec3f(id),vec3f(0.,0.,1.),vec3f(0.,0.,1.));
}}"
    );
    use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};
    let module = wgpu::naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    let size = |name: &str| {
        let (_, t) = module
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some(name))
            .unwrap();
        t.inner.size(module.to_ctx())
    };
    assert_eq!(size("BounceProbe") as usize, size_of::<Rows>());
}
