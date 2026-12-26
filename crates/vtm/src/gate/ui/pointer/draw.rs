//! The own pictures of the mouse pointer: cold steel with a garnet, and a
//! small sign beside it that says what a press would do. They are outlines, so
//! they are sharp at every size.
use super::Kind;
use crate::gate::ui::{
    look::sign::{
        Part::{self, *},
        Sign, cover,
    },
    picture::Baked,
};

/// The field all outlines here are written for.
const FIELD: f32 = 32.;
/// How far the dark rim stands out on both sides together.
const RIM: f32 = 3.2;

/// A colour from the top to the bottom of the picture.
type Metal = [[f32; 3]; 2];
const STEEL: Metal = [[255., 252., 246.], [172., 178., 196.]];
const SHADE: Metal = [[196., 200., 214.], [112., 116., 138.]];
const GARNET: Metal = [[255., 96., 118.], [178., 22., 54.]];
const MINT: Metal = [[196., 255., 228.], [118., 226., 176.]];
const AMBER: Metal = [[255., 232., 176.], [240., 172., 84.]];
const VIOLET: Metal = [[236., 220., 255.], [176., 142., 255.]];
const GREY: Metal = [[196., 194., 204.], [118., 116., 130.]];
const BLACK: [f32; 3] = [9., 7., 13.];

struct Layer {
    parts: &'static [Part],
    /// Its corner on the field and its size there, 1 for a sign of 24 units.
    at: [f32; 3],
    metal: Metal,
}
fn whole(parts: &'static [Part], metal: Metal) -> Layer {
    Layer {
        parts,
        at: [0., 0., 1.],
        metal,
    }
}

const ARROW: &[Part] = &[Body(
    "M2 2L5 23.5L10.2 17.2L16.5 23.5L23.5 16.5L17.2 10.2L23.5 5Z",
)];
/// The lower half of the blade lies in the shade.
const LOWER: &[Part] = &[Body("M2 2L5 23.5L10.2 17.2L16.5 23.5L20 20Z")];
const STONE: &[Part] = &[Body("M20 15.8L24.2 20L20 24.2L15.8 20Z")];
const SWORD: &[Part] = &[
    Body("M2 2L8 3.6L20.6 16.2L16.2 20.6L3.6 8Z"),
    Line("M19 19L26 26"),
];
const EDGE: &[Part] = &[Body("M2 2L18.4 18.4L16.2 20.6L3.6 8Z")];
const HILT: &[Part] = &[
    Heavy("M13 24.4L24.4 13"),
    Body("M24.6 27.5a2.9 2.9 0 1 0 5.8 0a2.9 2.9 0 1 0 -5.8 0z"),
];
const SHAFT: &[Part] = &[
    Body("M2 2L12.6 5L8.6 8.6L5 12.6Z"),
    Line("M7.5 7.5L27.5 27.5"),
];
const FEATHERS: &[Part] = &[Heavy("M18.5 18.5h7.5M18.5 18.5v7.5M23 23h7M23 23v7")];
const FIST: &[Part] = &[
    Body(
        "M6.5 16.5c0-2.2 1.3-3.4 3.5-3.4V11.4a2.5 2.5 0 0 1 4.7-.9a2.4 2.4 0 0 1 4.6 0a2.4 2.4 0 0 1 4.4 1.1a2.3 2.3 0 0 1 4 1.6V19.5c0 5-3.4 8-8.8 8S7.6 25 6.8 20z",
    ),
    Cut("M14.8 11.5v4.6M19.4 11.5v4.6M23.8 12.6v4"),
];
const TALK: &[Part] = &[
    Body("M2.5 3.5h19v12.5h-9.5l-5.5 5.5v-5.5h-4z"),
    Cut("M7.4 9.8h.1M12 9.8h.1M16.6 9.8h.1"),
];
const DOOR: &[Part] = &[Heavy("M5.5 21V3.5h13V21M2.5 21h19"), Heavy("M14.6 12.4v.3")];

/// The place that points, as a share of the side.
pub(super) fn tip(kind: Kind) -> [f32; 2] {
    let at = if kind == Kind::Drag {
        [17., 14.]
    } else {
        [2., 2.]
    };
    at.map(|v: f32| v / FIELD)
}

fn layers(kind: Kind) -> Vec<Layer> {
    match kind {
        Kind::Point => vec![
            whole(ARROW, STEEL),
            whole(LOWER, SHADE),
            whole(STONE, GARNET),
        ],
        Kind::Attack => vec![whole(SWORD, STEEL), whole(EDGE, SHADE), whole(HILT, GARNET)],
        Kind::Shoot => vec![whole(SHAFT, STEEL), whole(FEATHERS, GARNET)],
        Kind::Drag => vec![whole(FIST, STEEL)],
        Kind::Walk => beside(Sign::Boot.parts(), AMBER),
        Kind::Climb => beside(Sign::Rise.parts(), AMBER),
        Kind::Use => beside(Sign::Hand.parts(), AMBER),
        Kind::Take => beside(Sign::Bag.parts(), AMBER),
        Kind::Door => beside(DOOR, AMBER),
        Kind::Talk => beside(TALK, MINT),
        Kind::Magic => beside(Sign::Star.parts(), VIOLET),
        Kind::No => {
            let mut all = beside(Sign::No.parts(), GARNET);
            (all[0].metal, all[1].metal) = (GREY, GREY);
            all
        }
    }
}

/// A smaller arrow and a sign at its lower right.
fn beside(parts: &'static [Part], metal: Metal) -> Vec<Layer> {
    let small = [0.5, 0.5, 0.72];
    vec![
        Layer {
            at: small,
            ..whole(ARROW, STEEL)
        },
        Layer {
            at: small,
            ..whole(LOWER, SHADE)
        },
        Layer {
            parts,
            at: [13., 13., 0.76],
            metal,
        },
    ]
}

/// The picture. While the button is down it is drawn
/// a little smaller towards its tip, as if it was pushed into the world.
pub(super) fn picture(kind: Kind, down: bool, side: u32) -> Baked {
    let tip = tip(kind).map(|v| v * FIELD);
    let push = if down { 0.86 } else { 1. };
    let scale = side as f32 / FIELD;
    let mut ink = vec![[0f32; 4]; (side * side) as usize];
    let all = layers(kind);
    let spot = |[x, y, by]: [f32; 3]| {
        let by = by * push * scale;
        let on = |v: f32, t: f32| (t + (v - t) * push) * scale;
        ([on(x, tip[0]), on(y, tip[1])], by)
    };
    for l in &all {
        let (at, by) = spot(l.at);
        // The rim is as wide around a small sign as around the blade.
        let rim = cover(l.parts, side, at, by, RIM / l.at[2]);
        lay(&mut ink, &rim, side, [BLACK; 2]);
    }
    for l in &all {
        let (at, by) = spot(l.at);
        let mut metal = l.metal;
        if down {
            // Pressed metal glows a little.
            metal[1] = std::array::from_fn(|i| (metal[0][i] + metal[1][i]) / 2.);
        }
        lay(&mut ink, &cover(l.parts, side, at, by, 0.), side, metal);
    }
    let ink = ink.iter().flatten().map(|v| v.round() as u8).collect();
    Baked {
        size: (side, side),
        ink,
    }
}

/// Paints a colour over premultiplied pixels where the parts cover them.
fn lay(ink: &mut [[f32; 4]], cover: &[f32], side: u32, metal: Metal) {
    for (n, (dot, &part)) in ink.iter_mut().zip(cover).enumerate() {
        if part <= 0. {
            continue;
        }
        let down = (n as u32 / side) as f32 / side as f32;
        for (i, v) in dot.iter_mut().enumerate() {
            let new = if i == 3 {
                255.
            } else {
                metal[0][i] + (metal[1][i] - metal[0][i]) * down
            };
            *v = *v * (1. - part) + new * part;
        }
    }
}
