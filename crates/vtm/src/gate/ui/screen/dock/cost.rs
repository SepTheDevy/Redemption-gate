//! What there is to spend, above the bar, and the one line of words above it.
use super::Dock;
use crate::gate::{
    Gate,
    ui::{
        look::{Button, Paint, Points, Size, hue::*, plain, sign::Sign, strong, stud::Stud},
        spot::Traits,
        view::{
            Toll,
            cost::{Part, Want, view},
            line,
        },
    },
};

const SIGN: f32 = 25.;
const STONE: f32 = 21.;
const GAP: f32 = 7.;

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, dock: &Dock) {
    if g.units.is_empty() {
        return;
    }
    let v = view(g, &p.ui.screen);
    let unit = p.c.unit();
    let widths: Vec<f32> = v.parts.iter().map(|c| wide(p, c) * unit).collect();
    let places = dock.group.cost_places(&widths);
    for (c, at) in v.parts.iter().zip(places) {
        part(p, dock.inside(at), c);
    }
    words(g, p, dock);
}

/// How far the picture of a cost goes.
fn mark(c: &Part) -> f32 {
    match c.toll {
        Toll::Will => STONE * (0.86 * (c.most - 1.) + 0.72),
        _ => SIGN,
    }
}
fn wide(p: &Paint<'_, '_>, c: &Part) -> f32 {
    let note = if c.note.is_empty() {
        0.
    } else {
        GAP + p.wide(&c.note, strong(15., LABEL))
    };
    mark(c) + GAP + p.wide(&c.text, strong(18., IVORY)) + note + 2.
}

fn part(p: &mut Paint<'_, '_>, r: [f32; 4], c: &Part) {
    let [x, y, w, h] = r;
    let id = c.toll.id();
    let feel = p.feel(id);
    p.put([x - 3., y, w + 6., h], id, Traits::TIP);
    let ground = [x - 7., y + 2., w + 14., h - 4.];
    let short = matches!(c.want, Want::Short(_));
    if let Want::Enough(_) = c.want {
        p.run(ground, &[(0., 0xd0531125), (1., 0xd02a0c18)]);
        p.border(ground, 0xffd12a49);
    } else if short {
        p.fill(ground, 0xc00b0a10);
        p.border(ground, RED);
    }
    if c.chosen {
        p.border(ground, IVORY);
    } else if feel.hot > 0. {
        p.faded(feel.hot, |p| p.border(ground, SILVER));
    }
    let middle = y + h / 2.;
    let sign = [x, middle - SIGN / 2., SIGN, SIGN];
    let empty = c.have < 0.05;
    let need = match c.want {
        Want::Enough(n) => n,
        _ => 0.,
    };
    let flat = |p: &mut Paint<'_, '_>, s, tint| {
        let one = p.one();
        p.c.sign(s, [sign[0] + one, sign[1] + one, SIGN, SIGN], 0xd0000000);
        p.c.sign(s, sign, if short { RED } else { tint });
    };
    match c.toll {
        Toll::Action => {
            let points = Points {
                have: c.have as u8,
                spend: need as u8,
                most: 1,
                ..Points::default()
            };
            p.actions([x, middle - SIGN / 2.], SIGN, points);
        }
        Toll::Will => {
            let points = Points {
                have: c.have as u8,
                spend: need as u8,
                most: c.most as u8,
                ..Points::default()
            };
            p.stones([x, middle - STONE / 2.], STONE, points);
        }
        Toll::Blood if empty || short => flat(p, Sign::BloodRim, SILVER),
        Toll::Blood => {
            p.c.sign(Sign::BloodRim, sign, 0xffffb3c0);
            p.c.sign(Sign::Blood, sign, 0xffd12a49);
        }
        Toll::Move => flat(p, Sign::Run, if empty { OFF } else { SILVER }),
        Toll::Arrows => flat(p, Sign::Arrow, if empty { OFF } else { SILVER }),
    }
    if short {
        // What lacks is not told by the colour alone.
        let at = [x + SIGN - 9., middle + 1., 12., 12.];
        p.c.stud(Stud::Hollow, at);
        p.c.sign(Sign::Close, at, IVORY);
    }
    let tint = match () {
        () if short => RED,
        () if empty => LABEL,
        () => IVORY,
    };
    let from = x + mark(c) + GAP;
    let room = x + w - from;
    let end = p.say([from, y, room, h], &c.text, strong(18., tint).dark());
    if !c.note.is_empty() {
        let ink = strong(15., LABEL).dark();
        p.say([end + GAP, y, x + w - end - GAP, h], &c.note, ink);
    }
}

/// One line: what is in the way, else what is aimed.
fn words(g: &Gate, p: &mut Paint<'_, '_>, dock: &Dock) {
    let [x, y, w, h] = dock.inside(dock.group.line());
    let mut room = w;
    let v = line::view(g, &p.ui.screen);
    if v.plan {
        let b = Button::new(line::PLAN, "Combine").size(Size::Small);
        let wide = p.button_wide(&b);
        p.button_in([x, y, wide, h], b);
        // The words stay in the middle of the bar.
        room -= 2. * (wide + 10.);
    }
    if v.text.is_empty() {
        return;
    }
    let ink = match v.kind {
        line::Kind::Note => plain(18., LABEL),
        _ => strong(18., IVORY),
    };
    let stop = v.kind == line::Kind::Block;
    let mut before = if stop { 20. + GAP } else { 0. };
    if !v.key.is_empty() {
        before += p.cap_wide(&v.key) + GAP;
    }
    let long = (p.wide(&v.text, ink) + 1.).min(room - before);
    let mut at = x + (w - before - long) / 2.;
    p.put([at, y, before + long, h], line::ID, Traits::TIP);
    if stop {
        p.c.sign(Sign::No, [at + 1., y + h / 2. - 9., 20., 20.], NIGHT);
        p.c.sign(Sign::No, [at, y + h / 2. - 10., 20., 20.], RED);
        at += 20. + GAP;
    }
    if !v.key.is_empty() {
        at += p.cap(at, y + h / 2., &v.key) + GAP;
    }
    p.say([at, y, long, h], &v.text, ink.dark());
}
