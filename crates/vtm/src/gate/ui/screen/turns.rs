//! The order of the turns at the upper edge.
use super::{
    super::{
        look::{Paint, hue::*, sign::Sign, strong},
        spot::{Rect, Traits},
        view::{
            bits,
            turns::{self, MARKS, Side, Tile, view},
        },
    },
    party::{dark_sign, head, square},
    place::Place,
};
use crate::gate::{Gate, marks::Stance};

const PLATE: [f32; 2] = [78., 46.];
const BIG: [f32; 2] = [66., 94.];
const USUAL: [f32; 2] = [52., 74.];
const SMALL: [f32; 2] = [38., 54.];
const GAP: f32 = 4.;
const BAR: f32 = 7.;
/// The words for tiles that found no room.
const MORE: f32 = 40.;

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, at: Place) {
    let wide = at.units()[0];
    let room = (wide - PLATE[0] - 8. - BIG[0] - 2. * (MORE + GAP)) / (USUAL[0] + GAP);
    p.ui.screen.turns.room = room.max(1.) as usize + 1;
    p.ui.screen.hover = bits::pointed(g, p.ui.hot.map(|h| h.0));
    let Some(v) = view(g, &p.ui.screen) else {
        return;
    };
    let more = v.hidden.map(|n| if n > 0 { MORE + GAP } else { 0. });
    let tiles: f32 = v.tiles.iter().map(|t| size(t)[0] + GAP).sum();
    let all = PLATE[0] + 8. + more[0] + tiles - GAP + more[1];
    let mut x = ((wide - all) / 2.).max(0.);
    plate(p, x, &v.round);
    if !v.status.is_empty() {
        // A long name begins further left, never under the tiles.
        let ink = strong(15., AMBER).dark();
        let long = p.wide(&v.status, ink) + 2.;
        let from = (x + (PLATE[0] - long) / 2.).min(x + PLATE[0] + 4. - long);
        p.say([from.max(0.), 64., long, 22.], &v.status, ink);
    }
    x += PLATE[0] + 8.;
    hidden(p, x, v.hidden[0], Sign::Left);
    x += more[0];
    for t in &v.tiles {
        let [w, h] = size(t);
        tile(p, [x, if t.acting { 6. } else { 8. }, w, h], t);
        x += w + GAP;
    }
    hidden(p, x, v.hidden[1], Sign::Right);
}

fn size(t: &Tile) -> [f32; 2] {
    match () {
        () if t.acting => BIG,
        () if t.small => SMALL,
        () => USUAL,
    }
}
/// `Round 3` in two lines.
fn plate(p: &mut Paint<'_, '_>, x: f32, round: &str) {
    let r = [x, 14., PLATE[0], PLATE[1]];
    p.put(r, turns::PLATE, Traits::MENU);
    p.panel(r);
    let (word, number) = round.split_once(' ').unwrap_or(("", round));
    p.say([x, 18., PLATE[0], 18.], word, strong(14., LABEL).center());
    p.say([x, 33., PLATE[0], 24.], number, strong(20., IVORY).center());
}
/// How many are out of sight at one end.
fn hidden(p: &mut Paint<'_, '_>, x: f32, n: usize, sign: Sign) {
    if n > 0 {
        dark_sign(p, sign, [x + 11., 20., 18., 18.], SILVER);
        let ink = strong(15., SILVER).center().dark();
        p.say([x, 40., MORE, 18.], &format!("+{n}"), ink);
    }
}

fn tile(p: &mut Paint<'_, '_>, r: Rect, t: &Tile) {
    let [x, y, w, h] = r;
    let one = p.one();
    let feel = p.feel(t.id);
    p.put(r, t.id, t.traits);
    let (line, ground) = match t.side {
        Side::Foe => (0xffa02a42, [0xff5a1a28, 0xff1d0c13]),
        Side::Party => (0xff7f8fae, [0xff2b3040, 0xff12141b]),
        Side::Ally => (SEA, [0xff1d3f3c, 0xff0d1a19]),
    };
    p.fall(r, &[(0., ground[0]), (1., ground[1])]);
    let bar = if t.life.is_some() { BAR } else { 0. };
    let face = [x + one, y + one, w - 2. * one, h - 2. * one - bar];
    match t.face {
        Some(f) => head(p, face, f, t.done),
        None => {
            p.say(face, "?", strong(30., SILVER).center().dark());
        }
    }
    if t.done {
        p.fill(face, 0x66060509);
    }
    if let Some(l) = &t.life {
        let at = [x + one, y + h - one - bar, w - 2. * one, bar];
        p.fill(at, 0xff0b0a10);
        let left = at[2] * (1. - l.lost());
        let colours = if t.side == Side::Ally {
            [0xff4f9a90, 0xff1b4440]
        } else {
            [0xffe0304f, 0xff7d1229]
        };
        p.fall(
            [at[0], at[1], left, bar],
            &[(0., colours[0]), (1., colours[1])],
        );
        if left > 0. && l.lost() > 0. {
            p.fill([at[0] + left - one, at[1], one, bar], 0xffffc3cd);
        }
    }
    if let Some(s) = t.stance {
        let at = [x, y, 20., 20.];
        p.fill(at, 0xe60a080e);
        p.border(at, line);
        p.c.sign(sign(s), [x + 2.5, y + 2.5, 15., 15.], s.colour());
    }
    let ink = strong(15., IVORY).right().dark();
    let low = y + h - bar - 19.;
    if let Some(n) = t.number {
        p.say([x, low, w - 4., 18.], &n.to_string(), ink);
    }
    let tall = if t.acting { 18. } else { 16. };
    for (n, m) in t.marks.iter().take(MARKS).enumerate() {
        let step = tall + 1.;
        let at = [x + 2., y + 22. + n as f32 * step, tall, tall];
        if at[1] + tall < y + h - bar {
            square(p, at, m);
        }
    }
    p.around(r, 0., 1., NIGHT);
    if t.acting {
        p.around(r, 0., 1., 0xffc22a47);
        p.around(r, 1., 1., 0xffc22a47);
        p.border(r, IVORY);
        p.garnet(x + w / 2., y + h, 6.5);
    } else {
        p.border(r, line);
    }
    if t.target {
        p.around(r, 0., 2., 0xffff8993);
    } else if t.hot || feel.hot > 0. {
        p.around(r, 0., 1., IVORY);
    }
    // A foe is told by its shape too: a point at the upper edge.
    if t.side == Side::Foe {
        let u = [
            p.c.at(x + w / 2. - 5., y - one),
            p.c.at(x + w / 2. + 5., y - one),
        ];
        let tip = p.c.at(x + w / 2., y + 6.);
        let c = if t.target { 0xffff8993 } else { 0xffd0364f };
        p.c.frame().polygon(&[u[0], u[1], tip], c);
    }
}

/// What somebody is about to do, as a small sign.
pub(in crate::gate) fn sign(s: Stance) -> Sign {
    match s {
        Stance::Power(_) => Sign::Star,
        Stance::Attack => Sign::Blade,
        Stance::Circle => Sign::Turns,
        Stance::Guard | Stance::Shield => Sign::Shield,
        Stance::Earth => Sign::Down,
        Stance::Mend => Sign::Heart,
        Stance::Rise => Sign::Rise,
        Stance::Open => Sign::Clock,
        Stance::Hold | Stance::Exit => Sign::Lock,
        Stance::Pin => Sign::Hand,
        Stance::Block => Sign::Group,
        Stance::Fall | Stance::Flee => Sign::Flee,
        Stance::Yield => Sign::Disarm,
        Stance::Wild => Sign::Kick,
    }
}
