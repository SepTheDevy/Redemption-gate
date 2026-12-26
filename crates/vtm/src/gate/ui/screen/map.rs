//! The small map: a round window in silver with its buttons on the rim.
use super::{
    super::{
        gesture::Ms,
        look::{Paint, hue::*, sign::Sign, strong},
        spot::{Rect, Traits},
        view::bits,
        view::map::{Mark, Sign as Thing, View, refresh, view},
    },
    place::Place,
};
use crate::gate::{Gate, HERO};
use render::ui2d::{Dash, UiFrame};

const MIDDLE: [f32; 2] = [150., 146.];
const RADIUS: f32 = 118.;
const EDGE_WIDE: f32 = 9.;
const KNOB: f32 = 34.;
/// Where the buttons sit, in degrees from the top, clockwise. In the order of
/// `View::rim`: from the character over the storage to the menu of the game.
const ANGLES: [f32; 10] = [208., 230., 252., 274., 296., 46., 68., 112., 134., 156.];
const SIGNS: [Sign; 10] = [
    Sign::Person,
    Sign::Bag,
    Sign::Book,
    Sign::Map,
    Sign::Chest,
    Sign::North,
    Sign::Eye,
    Sign::Plus,
    Sign::Minus,
    Sign::Menu,
];
/// Floors this far above or below belong to another storey.
const STOREY: f32 = 110.;
const NIGHT_EDGE: u32 = 0xff0a0810;

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, _at: Place) {
    refresh(g, &mut p.ui.screen.map);
    p.ui.screen.hover = bits::pointed(g, p.ui.hot.map(|h| h.0));
    let v = view(g, &p.ui.screen);
    let [x, y] = MIDDLE;
    let feel = p.feel(v.map.id);
    // The silver ring first: the window lies inside of it.
    p.disc(MIDDLE, RADIUS + EDGE_WIDE, [0xff141118; 2], feel.hot * 0.6);
    let inner = [x - RADIUS, y - RADIUS, 2. * RADIUS, 2. * RADIUS];
    p.put(inner, v.map.id, Traits::TIP | Traits::MENU);
    world(p, &v, g.units[HERO].at[2]);
    for (dx, dy) in [(0., -1.), (1., 0.), (0., 1.), (-1., 0.)] {
        let way = RADIUS + EDGE_WIDE / 2.;
        p.garnet(x + dx * way, y + dy * way, 6.);
    }
    plate(p, v.title);
    let r = RADIUS + 5.;
    for ((k, angle), sign) in v.rim().into_iter().zip(ANGLES).zip(SIGNS) {
        let (s, c) = angle.to_radians().sin_cos();
        let at = [x + r * s, y - r * c];
        p.round(at, KNOB, k.id, sign, k.on, k.off.as_deref());
    }
}

/// Everything inside the ring, in real pixels.
fn world(p: &mut Paint<'_, '_>, v: &View, high: f32) {
    let (u, middle) = (p.c.unit(), p.c.at(MIDDLE[0], MIDDLE[1]));
    let r = RADIUS * u;
    let time = p.now;
    let at = |[x, y]: [f32; 2]| [middle[0] + x * r, middle[1] - y * r];
    let point = |q: [f32; 2]| at(v.place(q));
    let f = p.c.frame();
    f.push_round_clip(middle, r);
    if let Some(g) = &v.ground {
        let mut corners = Vec::with_capacity(8);
        for floor in g.floors.iter().filter(|f| v.seen.has(f.face)) {
            corners.clear();
            corners.extend(floor.corners.iter().map(|&c| point(c)));
            if away(&corners, middle, r) {
                continue;
            }
            let here = (floor.high - high).abs() < STOREY;
            let c = match (floor.water, here) {
                (true, true) => 0xff2c4a5c,
                (true, false) => 0xff1c2c38,
                (false, true) => 0xff403b4a,
                (false, false) => 0xff25212c,
            };
            f.polygon(&corners, c);
        }
        for wall in g.walls.iter().filter(|w| v.seen.has(w.face)) {
            let [a, b] = wall.ends.map(point);
            if away(&[a, b], middle, r) {
                continue;
            }
            let here = (wall.high - high).abs() < STOREY;
            let (c, w) = if here {
                (0xffc9c6d8, 2.6)
            } else {
                (0xff57536a, 1.6)
            };
            f.line(a, b, w * u, 1., c);
        }
    }
    if v.way.len() > 1 {
        let way: Vec<_> = v.way.iter().map(|&q| at(q)).collect();
        let dash = Dash {
            on: 6. * u,
            off: 5. * u,
            shift: 0.,
        };
        f.path(&way, 2.2 * u, IVORY, Some(dash));
    }
    for m in v.marks.iter().filter(|m| !m.rim) {
        mark(f, at(m.at), u, m, time);
    }
    // Where the camera looks: a faint light with a round end that fades away
    // from the leader. Where the leader looks: the point on the disc.
    let [cx, cy] = v.camera;
    for far in [0.5, 0.36, 0.22] {
        let side = |k: f32| {
            let (s, c) = (k * 0.45_f32).sin_cos();
            at([(cx * c - cy * s) * far, (cx * s + cy * c) * far])
        };
        let [a, b, c, d, e] = [-1., -0.5, 0., 0.5, 1.].map(side);
        f.polygon(&[at([0., 0.]), a, b, c, d, e], 0x14f4f1ea);
    }
    leader(f, middle, [v.facing[0], -v.facing[1]], u);
    f.pop_clip();
    f.ring(middle, r + 2. * u, 1.6 * u, 0xff77758a);
    for m in v.marks.iter().filter(|m| m.rim) {
        let [x, y] = m.at;
        let q = |a: f32, b: f32| {
            let k = RADIUS - 12. + a;
            [
                middle[0] + (x * k - y * b) * u,
                middle[1] - (y * k + x * b) * u,
            ]
        };
        f.polygon(&[q(9., 0.), q(-7., 9.), q(-7., -9.)], NIGHT_EDGE);
        f.polygon(&[q(6., 0.), q(-5., 6.), q(-5., -6.)], AMBER);
    }
}

/// Nothing of these points can be inside the ring.
/// The one who leads, on both maps. Round like everybody of the group: an
/// arrow looks like the pointer.
pub(in crate::gate) fn leader(f: &mut UiFrame, at: [f32; 2], [dx, dy]: [f32; 2], u: f32) {
    let point = |tip: f32, side: f32| {
        let q = |a: f32, b: f32| {
            let (a, b) = (a * u, b * u);
            [at[0] + dx * a - dy * b, at[1] + dy * a + dx * b]
        };
        [q(tip, 0.), q(4., side), q(4., -side)]
    };
    f.polygon(&point(15.5, 7.2), NIGHT_EDGE);
    f.disc(at, 8. * u, NIGHT_EDGE);
    f.polygon(&point(13., 4.8), IVORY);
    f.disc(at, 6.4 * u, IVORY);
    f.disc(at, 3.2 * u, 0xff9e1b32);
}
fn away(all: &[[f32; 2]], [x, y]: [f32; 2], r: f32) -> bool {
    let out = |f: &dyn Fn(&[f32; 2]) -> bool| all.iter().all(f);
    out(&|q| q[0] < x - r)
        || out(&|q| q[0] > x + r)
        || out(&|q| q[1] < y - r)
        || out(&|q| q[1] > y + r)
}

/// One thing on the map. Everything has its own shape beside its colour.
fn mark(f: &mut UiFrame, [x, y]: [f32; 2], u: f32, m: &Mark, now: Ms) {
    let around = |a: f32, b: f32| [x - a * u, y - b * u, 2. * a * u, 2. * b * u];
    let soft = |c: u32| {
        if m.dim {
            (c & 0x00ff_ffff) | 0x8800_0000
        } else {
            c
        }
    };
    let line = 1.6 * u;
    if m.goal {
        f.ring([x, y], 12. * u, 4. * u, NIGHT_EDGE);
        f.ring([x, y], 11. * u, 2. * u, AMBER);
    }
    if m.target {
        f.ring([x, y], 12. * u, 2. * u, 0xffff8993);
    }
    let big = if m.large { 1.35 } else { 1. };
    match m.sign {
        Thing::Member => {
            f.disc([x, y], 6.2 * u, NIGHT_EDGE);
            f.disc([x, y], 4.8 * u, 0xff9cc0f2);
        }
        Thing::Foe | Thing::Idle => {
            let c = if m.sign == Thing::Foe {
                0xffef4460
            } else {
                0xff8d3a48
            };
            f.diamond(around(6.5 * big, 7.5 * big), soft(c), line, NIGHT_EDGE);
        }
        Thing::Person => {
            f.disc([x, y], 6. * u, NIGHT_EDGE);
            f.ring([x, y], 4.8 * u, 2. * u, SEA);
        }
        Thing::Chest => {
            f.rounded(around(6., 5.), 1. * u, soft(0xffffc274), line, NIGHT_EDGE);
        }
        Thing::Lever => {
            f.rounded(around(3.2, 7.), 1. * u, soft(0xffffc274), line, NIGHT_EDGE);
        }
        Thing::Way => {
            let q = |k: f32| {
                [
                    [x, y - 8. * k * u],
                    [x + 7. * k * u, y + 5. * k * u],
                    [x - 7. * k * u, y + 5. * k * u],
                ]
            };
            f.polygon(&q(1.), NIGHT_EDGE);
            f.polygon(&q(0.68), soft(MINT));
        }
        Thing::Place => {
            f.diamond(around(5.5, 5.5), soft(AMBER), line, NIGHT_EDGE);
        }
        Thing::Ping => {
            let k = (now % 700) as f32 / 700.;
            let faint = ((1. - k) * 220.) as u32;
            f.ring(
                [x, y],
                (4. + 14. * k) * u,
                2. * u,
                (faint << 24) | 0x00f4_f1ea,
            );
        }
        Thing::Door | Thing::Shut => {
            let c = if m.sign == Thing::Door {
                0xffb9884f
            } else {
                0xffd9d6e2
            };
            f.rounded(around(3.4, 3.4), 0., c, 1.2 * u, NIGHT_EDGE);
        }
    }
}

/// The name of the place, on a small dark plate left of the top garnet.
fn plate(p: &mut Paint<'_, '_>, name: &str) {
    let ink = strong(16., IVORY);
    // Long names grow to the right, between the edge and the highest knob.
    let wide = (p.wide(name, ink) + 28.).min(296.);
    let r: Rect = [(MIDDLE[0] - 52. - wide / 2.).max(0.), 8., wide, 26.];
    p.fall(r, &[(0., 0xf5211e29), (1., 0xf50f0d13)]);
    p.around(r, 0., 1., NIGHT);
    p.border(r, 0xff8a8897);
    p.say([r[0] + 12., r[1], r[2] - 24., r[3]], name, ink.center());
}
