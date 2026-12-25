//! Checks with small pictures and levels that are made up here. They need no game files.

use vtm_formats::world::nil::{LightmapRef, Plane};

use super::PanelKind::*;
use super::table::Part;
use super::*;

const ORANGE: [u8; 4] = [255, 128, 0, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const SIDE: usize = 32;

/// Corners as white and as solid as they can be.
const BRIGHT: u32 = 0xffff_ffff;

/// A picture painted texel by texel from its top left corner.
fn picture(part: Part, cut_out: bool, paint: fn(usize, usize) -> [u8; 4]) -> Option<Picture> {
    let texels: Vec<u8> = (0..SIDE * SIDE)
        .flat_map(|i| paint(i % SIDE, i / SIDE))
        .collect();
    Picture::new(SIDE, SIDE, &texels, part, cut_out)
}

fn source(kind: PanelKind, gate: Gate, paint: fn(usize, usize) -> [u8; 4]) -> Rc<Source> {
    Rc::new(Source {
        light: Rc::new(Light {
            kind,
            style: None,
            material: format!("{kind:?}"),
        }),
        picture: picture(Part::Whole, false, paint).unwrap(),
        gate,
        own: gate == Gate::Full,
        open: false,
    })
}

/// The corners of a wall that looks towards -y: its lower left corner, width and height in metres.
fn upright([x, y, z]: [f64; 3], wide: f64, high: f64) -> [[f64; 3]; 4] {
    [
        [x, y, z],
        [x + wide, y, z],
        [x + wide, y, z + high],
        [x, y, z + high],
    ]
}

/// A level with one sector and walls of four corners. Each shows its picture once, the lower left corner first.
fn level(walls: &[(usize, [[f64; 3]; 4], u32)]) -> Level {
    let mut s = Sector::default();
    for &(material, corners, colour) in walls {
        let corners = corners.map(|c| c.map(|v| v * METRE));
        let normal = cross(sub(corners[1], corners[0]), sub(corners[3], corners[0]));
        let long = len(normal);
        for (corner, uv) in corners
            .into_iter()
            .zip([[0., 0.], [1., 0.], [1., 1.], [0., 1.]])
        {
            s.surface_vertices.push(SurfaceVertex {
                vertex: s.vertices.len() as u16,
                colour,
                uv,
                ..SurfaceVertex::default()
            });
            s.vertices.push(corner.map(|v| v as f32));
        }
        s.surfaces.push(Surface {
            plane: s.planes.len() as u16,
            vertex_count: 4,
            path_node: -1,
        });
        s.planes.push(Plane {
            normal: normal.map(|v| (v / long) as f32),
            d: 0.0,
        });
        s.groups.push(Group {
            surface_count: 1,
            material: material as i32,
            ..Group::default()
        });
    }
    Level {
        materials: vec![Vec::new(); 1 + walls.iter().map(|w| w.0).max().unwrap()],
        sectors: vec![s],
        ..Level::default()
    }
}

/// The lights of a level whose first materials are these; the others are plain walls.
fn lights(level: &Level, sources: &[Rc<Source>]) -> Vec<Panel> {
    walls(level, false, &mut |m, _| sources.get(m).cloned())
}

/// Whether two numbers or places agree to a centimetre, `b` in metres.
fn near<const N: usize>(a: [f64; N], b: [f64; N]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a / METRE - b).abs() < 0.01)
}

#[test]
fn colour_and_size_come_from_the_bright_part() {
    let half = |x, _| if x < SIDE / 2 { ORANGE } else { BLACK };
    let wall = level(&[(0, upright([0., 0., 1.], 2., 1.), BRIGHT)]);
    let found = lights(&wall, &[source(Lamp, Gate::Full, half)]);
    let [p] = &found[..] else { panic!("{found:?}") };
    assert!(near(p.centre, [0.5, 0., 1.5]), "{p:?}");
    assert!(near(p.half, [0.5, 0.5]), "{p:?}");
    assert!((p.area - 1.0).abs() < 0.01, "{p:?}");
    assert_eq!(p.normal, [0., -1., 0.]);
    assert!(!p.round);
    // The stored 128 of 255 is a quarter of the light.
    assert_eq!(p.power, 1.0);
    assert_eq!(p.colour[0], 1.0);
    assert!((p.colour[1] - 0.25).abs() < 0.01);
    assert_eq!(p.colour[2], 0.0);
}

#[test]
fn a_picture_stands_upright_on_its_wall() {
    let top = |_, y| if y < SIDE / 4 { ORANGE } else { BLACK };
    let wall = level(&[(0, upright([0., 0., 0.], 1., 4.), BRIGHT)]);
    let found = lights(&wall, &[source(Lamp, Gate::Full, top)]);
    assert_eq!(found.len(), 1);
    // A wall is measured in pieces of up to 30 centimetres, so the edge of its light may be off by a part of that.
    assert!((found[0].centre[2] / METRE - 3.5).abs() < 0.05, "{found:?}");
}

#[test]
fn clear_and_plain_texels_give_no_light() {
    let holes = |x, _| [255, 128, 0, if x < SIDE / 2 { 255 } else { 0 }];
    let drawn = |cut_out| picture(Part::Whole, cut_out, holes).unwrap().all().flow;
    assert_eq!((drawn(false), drawn(true)), (1.0, 0.5));
    // Yellow panes in a bright wall: only the panes count.
    let house = |x, _| {
        if x < SIDE / 4 {
            [255, 200, 40, 255]
        } else {
            [180, 170, 160, 255]
        }
    };
    let panes = picture(Part::Panes(0.12), false, house).unwrap();
    assert_eq!(panes.all().flow, 0.25);
    assert!(picture(Part::Whole, false, |_, _| BLACK).is_none());
}

#[test]
fn an_even_wall_does_not_look_like_a_light() {
    let looks = |paint| picture(Part::Whole, false, paint).unwrap().looks_lit();
    assert!(!looks(|_, _| [240, 235, 230, 255]));
    assert!(!looks(|x, _| [60 + x as u8, 0, 0, 255]));
    assert!(looks(|_, _| ORANGE));
    // A white tube on a dark case.
    assert!(looks(|_, y| {
        if y % 8 < 2 {
            [250, 250, 255, 255]
        } else {
            [40, 40, 40, 255]
        }
    }));
}

#[test]
fn windows_in_a_row_are_one_light_and_distant_ones_are_not() {
    let window = |x| (0, upright([x, 0., 1.], 1., 1.), BRIGHT);
    let street = level(&[0., 2., 4., 14.].map(window));
    let found = lights(&street, &[source(Window, Gate::Full, |_, _| ORANGE)]);
    let [row, single] = &found[..] else {
        panic!("{found:?}")
    };
    assert!(near(row.centre, [2.5, 0., 1.5]), "{row:?}");
    assert!((row.area - 3.0).abs() < 0.01, "{row:?}");
    assert!(near(single.centre, [14.5, 0., 1.5]), "{single:?}");
}

#[test]
fn windows_far_above_the_street_are_fewer_lights() {
    let street = [
        [-20., -9., 0.],
        [20., -9., 0.],
        [20., 0., 0.],
        [-20., 0., 0.],
    ];
    let house = |floor: f64| {
        let windows = [-12., -6., 0., 6.].map(|x| (0, upright([x, 0., floor], 1., 1.), BRIGHT));
        let mut l = level(&[&windows[..], &[(1, street, BRIGHT)]].concat());
        // The street is the only place to stand on.
        l.sectors[0].surfaces[4].path_node = 0;
        lights(&l, &[source(Window, Gate::Full, |_, _| ORANGE)])
    };
    let (low, high) = (house(2.), house(40.));
    assert_eq!((low.len(), high.len()), (4, 1), "{high:?}");
    // The light itself stays the same, but it matters less.
    let sum = |l: &[Panel], of: fn(&Panel) -> f64| l.iter().map(of).sum::<f64>();
    assert!((sum(&low, Panel::strength) - sum(&high, Panel::strength)).abs() < 0.01);
    assert!(near([high[0].floor], [40.5]), "{high:?}");
    assert!(sum(&high, Panel::weight) < 0.1 * sum(&low, Panel::weight));
}

#[test]
fn windows_stand_upright_and_strokes_of_light_may_slant() {
    // One pane lies above and beside the other.
    let panes = [[0., 0., 1.], [1.5, 0., 2.5]].map(|at| (0, upright(at, 1., 1.), BRIGHT));
    let light = |walls: &[_], source| {
        let found = lights(&level(walls), &[source]);
        assert_eq!(found.len(), 1, "{found:?}");
        found[0].clone()
    };
    let straight = |p: &Panel| p.axis.iter().any(|c| c.abs() > 0.999);
    let window = light(&panes, source(Window, Gate::Full, |_, _| ORANGE));
    assert!(straight(&window), "{window:?}");
    assert!((window.half[0] - window.half[1]).abs() < 0.01 * METRE);
    let stroke = light(&panes, source(Neon, Gate::Full, |_, _| ORANGE));
    assert!((stroke.axis[2].abs() - 0.5f64.sqrt()).abs() < 0.01);
    assert!(stroke.half[0] > 3.0 * stroke.half[1], "{stroke:?}");
    // A square lamp with one dark corner has no long side.
    let corner = |x: usize, y| if x.max(y) < SIDE / 2 { BLACK } else { ORANGE };
    let whole = [(0, upright([0., 0., 1.], 1., 1.), BRIGHT)];
    let lamp = light(&whole, source(Lamp, Gate::Full, corner));
    assert!(straight(&lamp), "{lamp:?}");
}

#[test]
fn the_narrow_sides_of_a_window_belong_to_its_front() {
    let front = upright([0., 0., 1.], 1., 1.5);
    let side = [[1., 0., 1.], [1., 0.05, 1.], [1., 0.05, 2.5], [1., 0., 2.5]];
    let window = level(&[(0, front, BRIGHT), (0, side, BRIGHT)]);
    let found = lights(&window, &[source(Window, Gate::Full, |_, _| ORANGE)]);
    let [p] = &found[..] else { panic!("{found:?}") };
    assert_eq!(p.normal, [0., -1., 0.]);
    assert!((p.area - 1.5).abs() < 0.01, "{p:?}");
}

/// The six sides of a closed box, seen from inside: its lowest corner and its size in metres.
fn inside([x, y, z]: [f64; 3], [w, d, h]: [f64; 3]) -> [[[f64; 3]; 4]; 6] {
    // One corner of each side, and its two neighbours on the same side.
    [
        [[0., 0., 0.], [0., d, 0.], [0., 0., h]],
        [[w, 0., 0.], [0., 0., 0.], [w, 0., h]],
        [[0., 0., 0.], [w, 0., 0.], [0., d, 0.]],
        [[w, d, h], [w, d, 0.], [w, 0., h]],
        [[w, d, h], [0., d, h], [w, d, 0.]],
        [[w, d, h], [w, 0., h], [0., d, h]],
    ]
    .map(|[a, b, c]| {
        let last = std::array::from_fn(|i| b[i] + c[i] - a[i]);
        [a, b, last, c].map(|p| [p[0] + x, p[1] + y, p[2] + z])
    })
}

#[test]
fn a_closed_box_behind_a_window_is_no_light() {
    // The pane is much darker than the box, which must not make it an echo of the box.
    let pane = (0, upright([0., -0.3, 1.], 1.5, 2.), 0xff40_4040);
    let sides = inside([-0.2, 0., 1.], [1.9, 1.1, 2.6]).map(|side| (0, side, BRIGHT));
    let window = level(&[&[pane][..], &sides].concat());
    let found = lights(&window, &[source(Window, Gate::Corners, |_, _| ORANGE)]);
    let [p] = &found[..] else { panic!("{found:?}") };
    assert_eq!(p.normal, [0., -1., 0.]);
    assert!(near(p.centre, [0.75, -0.3, 2.]), "{p:?}");
}

#[test]
fn windows_that_look_at_each_other_across_a_lane_stay() {
    let row = |[x, y, z]: [f64; 3]| (0, upright([x, y, z], 1.5, 2.), BRIGHT);
    let turned = |x| {
        let (_, [a, b, c, d], colour) = row([x, -2., 1.]);
        (0, [b, a, d, c], colour)
    };
    let lane = [row([0., 0., 1.]), row([2., 0., 1.]), turned(0.), turned(2.)];
    let found = lights(&level(&lane), &[source(Window, Gate::Full, |_, _| ORANGE)]);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(dot(found[0].normal, found[1].normal), -1.0);
}

/// The four long sides of a tube of 30 metres that is 10 centimetres thick.
fn tube() -> [(usize, [[f64; 3]; 4], u32); 4] {
    let (l, t) = (30., 0.1);
    [
        [[0., 0., 0.], [l, 0., 0.], [l, 0., t], [0., 0., t]],
        [[l, t, 0.], [0., t, 0.], [0., t, t], [l, t, t]],
        [[0., t, 0.], [l, t, 0.], [l, 0., 0.], [0., 0., 0.]],
        [[0., 0., t], [l, 0., t], [l, t, t], [0., t, t]],
    ]
    .map(|corners| (0, corners, BRIGHT))
}

#[test]
fn a_long_tube_is_a_few_round_lights() {
    let neon = [source(Neon, Gate::Full, |_, _| ORANGE)];
    let mut sides = tube();
    let found = lights(&level(&sides), &neon);
    assert_eq!(found.len(), 5, "{found:?}");
    for p in &found {
        assert!(p.round);
        assert!(p.axis[0].abs() > 0.999, "{p:?}");
        assert!((2.5..3.5).contains(&(p.half[0] / METRE)), "{p:?}");
        assert!(p.half[1] < 0.1 * METRE, "{p:?}");
    }
    assert!((found.iter().map(|p| p.area).sum::<f64>() - 12.0).abs() < 0.1);
    // The same level gives the same list, and the order of its walls does not matter.
    assert_eq!(found, lights(&level(&sides), &neon));
    sides.reverse();
    let mut again = lights(&level(&sides), &neon);
    let mut found = found;
    for list in [&mut found, &mut again] {
        list.sort_by(|a, b| a.centre[0].total_cmp(&b.centre[0]));
    }
    assert_eq!(found.len(), again.len());
    for (a, b) in found.iter().zip(&again) {
        assert!(len(sub(a.centre, b.centre)) < 1e-6, "{a:?} {b:?}");
    }
}

#[test]
fn a_sign_seen_from_both_sides_is_one_light() {
    let front = upright([0., 0., 3.], 1., 0.5);
    let back = [[1., 0.1, 3.], [0., 0.1, 3.], [0., 0.1, 3.5], [1., 0.1, 3.5]];
    let sign = level(&[(0, front, BRIGHT), (0, back, BRIGHT)]);
    let found = lights(&sign, &[source(Neon, Gate::Full, |_, _| ORANGE)]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].round);
    assert!(near(found[0].centre, [0.5, 0.05, 3.25]), "{found:?}");
    // The two sides of a wall with a window in it are two.
    let found = lights(&sign, &[source(Window, Gate::Full, |_, _| ORANGE)]);
    assert_eq!(found.len(), 2, "{found:?}");
}

#[test]
fn a_lamp_without_baked_light_is_off() {
    let lamp = [source(Lamp, Gate::Baked, |_, _| ORANGE)];
    let lit = |colour| lights(&level(&[(0, upright([0.; 3], 1., 1.), colour)]), &lamp);
    assert!(lit(0xff0a_0a0a).is_empty());
    // A quarter of the light at half of the stored value.
    let half = lit(0xff80_8080);
    assert_eq!(half.len(), 1);
    assert!((half[0].drawn - 0.25).abs() < 0.01, "{half:?}");
}

#[test]
fn the_light_on_a_picture_colours_it() {
    let shown = |paint, colour| {
        let wall = level(&[(0, upright([0.; 3], 1., 1.), colour)]);
        let found = lights(&wall, &[source(Neon, Gate::Baked, paint)]);
        found.first().map(|p| (p.colour, p.power, p.drawn))
    };
    // The tubes of a sign are painted white and stand in green light.
    let (colour, power, drawn) = shown(|_, _| [255; 4], 0xff80_ff80).unwrap();
    assert!(
        (colour[0] - 0.25).abs() < 0.01 && colour[1] == 1.0,
        "{colour:?}"
    );
    assert_eq!((power, drawn), (1.0, 1.0));
    // Of the light of an orange picture only the green quarter is left.
    let (colour, _, drawn) = shown(|_, _| ORANGE, 0xff00_ff00).unwrap();
    assert_eq!(colour, [0.0, 1.0, 0.0]);
    assert!((drawn - 0.25).abs() < 0.01, "{drawn}");
    // It has no blue light to show at all.
    assert_eq!(shown(|_, _| ORANGE, 0xff00_00ff), None);
}

#[test]
fn what_only_the_room_lights_has_the_colour_of_its_picture() {
    let glass = source(Lamp, Gate::Baked, |_, _| ORANGE);
    let points = upright([0.; 3], 1., 1.).map(|c| c.map(|v| v * METRE));
    let mut cells = Cells::default();
    cells.add(
        0,
        &glass,
        &Face {
            points: &points,
            uv: &[[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
            normal: [0., -1., 0.],
            drawn: [0.0; 3],
            open: false,
            sector: 0,
        },
    );
    let found = cells.lights(&[Some(glass)], &[]);
    assert_eq!(found.len(), 1);
    let p = found[0].1.panel(&found[0].0).unwrap();
    assert_eq!((p.drawn, p.colour[0]), (0.0, 1.0));
    assert!((p.colour[1] - 0.25).abs() < 0.01, "{p:?}");
}

#[test]
fn a_mask_or_an_alpha_channel_dims_a_part_of_a_thing() {
    let shines = |script: &[&str], alpha| {
        let lines: Vec<_> = script.iter().map(|l| l.as_bytes().to_vec()).collect();
        let m = nam::parse(&lines, &mut Named).material;
        shines_on_things(&m, shown(&m).unwrap().gate, alpha)
    };
    let lamp = "texture lamp.tga";
    assert!(shines(&[lamp, "fullylit"], false));
    assert!(!shines(&[lamp, "fullylit"], true));
    assert!(!shines(&["masked", lamp, "fullylit"], false));
    assert!(!shines(&[lamp], false));
    // A material of several layers draws each of them in the mode that it names.
    assert!(shines(&["pass 0 lamp.tga fullbright"], true));
    assert!(!shines(&["pass 0 lamp.tga rgb_add"], false));
}

#[test]
fn a_lightmap_counts_instead_of_the_corners() {
    // A sign with black corners. The left half of its lightmap is white and the right half black.
    let mut wall = level(&[(0, upright([0.; 3], 1., 1.), 0xff00_0000)]);
    for corner in &mut wall.sectors[0].surface_vertices {
        corner.lightmap_uv = corner.uv;
    }
    wall.lightmaps = vec![Lightmap {
        width: 4,
        height: 4,
        cells: [0xffff, 0xffff, 0, 0].repeat(4),
        encoded_len: 0,
        clipped: false,
    }];
    let drawn = |level: &Level, gate| {
        let found = lights(level, &[source(Lamp, gate, |_, _| ORANGE)]);
        found.first().map(|p| p.drawn)
    };
    assert_eq!(drawn(&wall, Gate::Baked), None);
    let map = |index| LightmapRef { index, reserved: 0 };
    wall.sectors[0].groups[0].lightmaps = vec![map(0)];
    // Five of the nine places that are looked at lie in the dark half, the middle among them.
    let half = drawn(&wall, Gate::Baked).unwrap();
    assert!((half - 4. / 9.).abs() < 0.01, "{half}");
    // A picture that is added to the scene knows nothing of lightmaps, and a missing one gives no light.
    assert_eq!(drawn(&wall, Gate::Corners), None);
    wall.sectors[0].groups[0].lightmaps = vec![map(-1)];
    assert_eq!(drawn(&wall, Gate::Baked), None);
}

#[test]
fn street_windows_are_dark_by_day() {
    let wall = level(&[(0, upright([0.; 3], 1., 1.), BRIGHT)]);
    let lit = |kind, day| {
        let found = source(kind, Gate::Full, |_, _| ORANGE);
        walls(&wall, day, &mut |_, _| Some(Rc::clone(&found))).len()
    };
    assert_eq!((lit(Window, false), lit(Window, true)), (1, 0));
    assert_eq!((lit(Lamp, false), lit(Lamp, true)), (1, 1));
}

#[test]
fn a_liquid_and_its_bright_bed_are_one_light() {
    let floor = |z| [[0., 0., z], [3., 0., z], [3., 3., z], [0., 3., z]];
    let sources = [Lava, Lamp].map(|kind| source(kind, Gate::Full, |_, _| ORANGE));
    let pool = level(&[(0, floor(1.0), BRIGHT), (1, floor(0.9), BRIGHT)]);
    let found = lights(&pool, &sources);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].kind, Lava);
}

#[test]
fn lava_strengthens_the_light_of_its_bed() {
    let floor = |z| [[0., 0., z], [3., 0., z], [3., 3., z], [0., 3., z]];
    let bed = source(Lamp, Gate::Baked, |_, _| [255; 4]);
    let pool = |kind| {
        let above = source(kind, Gate::Full, |_, _| ORANGE);
        let level = level(&[(0, floor(1.0), BRIGHT), (1, floor(0.9), 0xff40_2000)]);
        let found = lights(&level, &[above, Rc::clone(&bed)]);
        assert_eq!(found.len(), 1, "{found:?}");
        found[0].clone()
    };
    // The bed shows red at a quarter and green at an eighth of the stored range. Two layers of orange make four times as
    // much of the red and two and a quarter times as much of the green.
    let lava = pool(Lava);
    assert_eq!(
        (lava.power, lava.colour[0], lava.colour[2]),
        (1.0, 1.0, 0.0)
    );
    assert!((lava.colour[1] - 0.08).abs() < 0.005, "{lava:?}");
    // Blood hides what lies below it.
    let blood = pool(Blood);
    assert!((blood.colour[1] - 0.25).abs() < 0.01, "{blood:?}");
}

/// The four sides of a wedge that is a metre wide at its opening and falls 3 metres, `aside` metres along y.
fn wedge(x: f64, aside: f64) -> [(usize, [[f64; 3]; 4], u32); 4] {
    let top = [[x, 0.], [x + 1., 0.], [x + 1., 1.], [x, 1.]].map(|[x, y]| [x, y, 3.]);
    let foot = top.map(|[x, y, _]| [x, y + aside, 0.]);
    std::array::from_fn(|i| {
        let k = (i + 1) % 4;
        (0, [foot[i], foot[k], top[k], top[i]], 0x80ff_ff80)
    })
}

#[test]
fn the_sides_of_a_wedge_are_one_beam() {
    let sources = [source(Beam, Gate::Alpha, |_, _| [255, 255, 255, 255])];
    let found = lights(&level(&wedge(0., 1.)), &sources);
    let [p] = &found[..] else { panic!("{found:?}") };
    assert!(near(p.centre, [0.5, 0.5, 3.]), "{p:?}");
    let way = 10f64.sqrt();
    assert!(near([p.reach], [way]), "{p:?}");
    assert!(len(sub(p.normal, [0., 1. / way, -3. / way])) < 0.01);
    assert!((p.colour[2] - 0.25).abs() < 0.01, "{p:?}");
    assert!((p.drawn - 0.25).abs() < 0.01, "{p:?}");
    // Another one crosses it from a window further along.
    let both = [wedge(0., 1.), wedge(0.5, -1.)].concat();
    assert_eq!(lights(&level(&both), &sources).len(), 2);
}

#[test]
fn distance_is_measured_from_the_edge() {
    let wall = level(&[(0, upright([0., 0., 0.], 4., 2.), BRIGHT)]);
    let found = lights(&wall, &[source(Screen, Gate::Full, |_, _| ORANGE)]);
    let from = |at: [f64; 3]| found[0].distance(at.map(|c| c * METRE));
    assert!(near([from([1., 0., 1.])], [0.]));
    assert!(near([from([1., -3., 1.])], [3.]));
    assert!(near([from([7., -4., 1.])], [5.]));
}

#[test]
fn names_give_the_kind() {
    use Entry::*;
    assert_eq!(table::entry("lightvolume"), Lit(Beam, Part::Whole));
    assert_eq!(table::entry("ctneon7_l"), Lit(Neon, Part::Whole));
    assert_eq!(table::entry("signs/ctneon7_l"), Lit(Neon, Part::Whole));
    assert_eq!(table::entry("swwater1_ny"), Dark);
    assert_eq!(table::entry("brick1_p"), Unlisted);
    assert_eq!(table::guess("deskmonitor3"), Some(Screen));
    assert_eq!(table::guess("brick1_p"), None);
    assert_eq!(table::emitter("greenflame"), Some(Flame));
    assert_eq!(table::emitter("steam"), None);
}
