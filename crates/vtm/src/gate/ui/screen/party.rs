//! The cards of the party at the left edge.
use super::{
    super::{
        look::{Paint, hue::*, plain, sign::Sign, strong, title},
        spot::{Rect, Traits},
        view::{
            bits::{self, Level, Mark},
            party::{Card, Link, MARKS, view},
        },
    },
    place::{CARD, CARD_PITCH, PARTY_ENDS, Place},
};
use crate::gate::{Gate, Lasts, portrait::Face};

/// The strip with the name at the lower end of a card.
const NAME: f32 = 21.;
/// Squares of the lasting effects: side and distance.
const SQUARE: f32 = 22.;
const STEP: f32 = 25.;
/// Between a card and its squares.
const SIDE: f32 = 5.;
/// So far a member that stands and waits is moved away from the others.
const AWAY: f32 = 5.;
const ROUND: f32 = 34.;
/// Height of the points that count the rounds of an effect.
const POINT: f32 = 2.;

/// Where the second column of squares beside so many cards stands, in pixels.
/// It lies outside the part, so it is only used while nothing else is there.
pub(super) fn second(at: Place, heads: usize) -> Rect {
    let x = CARD[0] + SIDE + STEP;
    let tall = heads as f32 * CARD_PITCH - (CARD_PITCH - CARD[1]);
    [
        at.rect[0] + x * at.unit,
        at.rect[1] + PARTY_ENDS * at.unit,
        (AWAY + SQUARE) * at.unit,
        tall * at.unit,
    ]
}

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, _at: Place) {
    p.ui.screen.hover = bits::pointed(g, p.ui.hot.map(|h| h.0));
    let v = view(g, &p.ui.screen);
    let [wide, high] = CARD;
    let feel = p.feel(v.party.id);
    let ink = title(22., if feel.hot > 0.5 { IVORY } else { SILVER });
    let head = [0., 2., wide, 28.];
    p.put(head, v.party.id, Traits::TIP | Traits::MENU);
    p.say(head, "Party", ink.center().dark());
    for (n, c) in v.cards.iter().enumerate() {
        let x = if c.waiting { AWAY } else { 0. };
        let y = PARTY_ENDS + n as f32 * CARD_PITCH;
        card(p, [x, y, wide, high], c);
        // The chain hangs beside the gap to the next card, below the states.
        if let Some(l) = &c.link {
            chain(p, [wide + SIDE, y + CARD_PITCH - 22.], l);
        }
        for (k, m) in c.marks.iter().enumerate() {
            let (column, row) = ((k / MARKS) as f32, (k % MARKS) as f32);
            let at = [x + wide + SIDE + column * STEP, y + row * STEP];
            square(p, [at[0], at[1], SQUARE, SQUARE], m);
        }
    }
    let y = PARTY_ENDS + v.cards.len() as f32 * CARD_PITCH - (CARD_PITCH - high) + 7. + ROUND / 2.;
    let knobs = [(&v.group, Sign::Group), (&v.sneak, Sign::Sneak)];
    let shown = knobs
        .into_iter()
        .filter_map(|(k, s)| Some((k.as_ref()?, s)));
    for (n, (k, sign)) in shown.enumerate() {
        let at = [ROUND / 2. + n as f32 * 44., y];
        p.round(at, ROUND, k.id, sign, k.on, k.off.as_deref());
    }
}

fn chain(p: &mut Paint<'_, '_>, [x, y]: [f32; 2], l: &Link) {
    let feel = p.feel(l.knob.id);
    p.put([x - 3., y - 3., 28., 28.], l.knob.id, Traits::TIP);
    let sign = if l.linked { Sign::Link } else { Sign::Parted };
    let tint = match feel.hot > 0.5 {
        true => IVORY,
        false if l.knob.off.is_some() => OFF,
        false => LABEL,
    };
    dark_sign(p, sign, [x, y, 22., 22.], tint);
}

fn card(p: &mut Paint<'_, '_>, r: Rect, c: &Card) {
    let [x, y, w, h] = r;
    let one = p.one();
    let feel = p.feel(c.id);
    let hand = Traits::TIP | Traits::TAKES | Traits::MENU | Traits::LIFT;
    p.put(r, c.id, hand);
    let face = [x + one, y + one, w - 2. * one, h - NAME - one];
    p.fall(face, &[(0., 0xff211e29), (1., 0xff100e15)]);
    head(p, face, c.face, c.down);
    p.veil(face, 1. - c.life.lost());
    let strip = [x, y + h - NAME, w, NAME];
    p.fall(strip, &[(0., 0xff1d1a24), (1., 0xff0f0d13)]);
    p.fill([x, strip[1], w, one], RIM);
    let ink = strong(15., if c.down { OFF } else { IVORY });
    p.say([x + 3., strip[1], w - 6., NAME], c.name, ink.center());
    // The tube takes a part of the width, the number stands beside it.
    let mut room = w;
    if let Some(b) = &c.blood {
        let at = [x + w - 10., y + 5., 6., h - NAME - 11.];
        let part = f32::from(b.pool) / f32::from(b.most.max(1));
        // With a thing in the hand the whole card is there to take it.
        if p.ui.carry.is_none() {
            p.put(
                [at[0] - 4., y, 14., h - NAME],
                b.id,
                Traits::TIP | Traits::MENU,
            );
        }
        p.tube(at, part, 0.);
        if b.low {
            p.around(at, 0., 1., AMBER);
        }
        room -= 11.;
    }
    let number = [x + 2., y + h - NAME - 21., room - 2., 20.];
    p.say(
        number,
        &c.life.text,
        strong(16., tint(c.life.level)).center().dark(),
    );
    p.around(r, 0., 1., NIGHT);
    if c.selected {
        p.border(r, IVORY);
        p.around(r, 1., 1., IVORY);
        p.garnet(x + w / 2., y - 1., 6.5);
    } else if c.hot || feel.hot > 0. {
        p.border(r, IVORY);
    } else {
        p.border(r, if c.ready { SILVER } else { RIM });
        if c.ready {
            p.fill([x + w / 2. - 9., y - one, 18., 3.], SILVER);
        }
    }
    if c.leader {
        dark_sign(p, Sign::Ankh, [x + w - 32., y + 4., 18., 18.], SILVER);
    }
    if let Some(k) = &c.learn {
        let feel = p.feel(k.id);
        p.put([x, y, 28., 28.], k.id, Traits::TIP);
        let tint = if feel.hot > 0.5 { IVORY } else { AMBER };
        dark_sign(p, Sign::Up, [x + 3., y + 3., 18., 18.], tint);
    }
}

/// The colour of a health number.
pub(super) fn tint(l: Level) -> u32 {
    match l {
        Level::Good => IVORY,
        Level::Worn => AMBER,
        Level::Low => RED,
    }
}
/// A head that fills a box: the middle of the square picture.
pub(super) fn head(p: &mut Paint<'_, '_>, r: Rect, who: Face, dim: bool) {
    let [x, y, w, h] = r;
    let side = w.max(h);
    let at = [x + (w - side) / 2., y + (h - side) / 2., side, side];
    p.cut(r, |p| p.c.bust(who, at.map(|v| v.round() as i32), dim));
}
/// A sign on a picture, with a dark edge.
pub(super) fn dark_sign(p: &mut Paint<'_, '_>, sign: Sign, [x, y, w, h]: Rect, tint: u32) {
    let d = p.one();
    for [a, b] in [[-d, 0.], [d, 0.], [0., -d], [0., d]] {
        p.c.sign(sign, [x + a, y + b, w, h], 0xd0000000);
    }
    p.c.sign(sign, [x, y, w, h], tint);
}
/// A small square with a lasting effect.
pub(super) fn square(p: &mut Paint<'_, '_>, r: Rect, m: &Mark) {
    let feel = p.feel(m.id);
    p.put(r, m.id, Traits::TIP | Traits::MENU);
    p.fill(r, 0xf00a080e);
    let [x, y, w, h] = r;
    if !m.icon.is_empty() {
        let k = w * 0.08;
        p.c.icon(
            m.icon,
            [x + k, y + k, w - 2. * k, h - 2. * k],
            if m.active { 1. } else { 0.8 },
        );
    }
    if m.broken {
        dark_sign(
            p,
            Sign::No,
            [x + w * 0.35, y + h * 0.35, w * 0.65, h * 0.65],
            RED,
        );
    }
    let line = match (feel.hot > 0., m.active) {
        (true, _) => IVORY,
        (_, true) => 0xff77758a,
        _ => 0xff3a3845,
    };
    p.border(r, line);
    if m.icon.is_empty() {
        p.say(r, &m.text, plain(14., SILVER).center());
    } else {
        number(p, r, &m.text, m.lasts);
    }
    time(p, r, m.lasts);
}
/// How strong an effect is, in the lower corner of its square above the time.
pub(super) fn number(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, text: &str, lasts: Lasts) {
    let up = if lasts.points() > 0 { POINT + 1. } else { 0. };
    let ink = strong(13., IVORY).right().dark();
    p.say([x, y + h - 14. - up, w - 2., 14.], text, ink);
}
/// How long an effect stays, on the lower edge of its square: one point for
/// every round. Amber in the last one, grey for what only comes with the next.
pub(super) fn time(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, lasts: Lasts) {
    let many = lasts.points();
    if many == 0 {
        return;
    }
    let one = p.one();
    let most = f32::from(Lasts::POINTS);
    // Whole pixels, or some points would look wider than others.
    let wide = ((w - (most + 1.) * one) / most / one).floor() * one;
    let high = (POINT / one).round().max(1.) * one;
    let top = y + h - one - high;
    p.fill([x + one, top - one, w - 2. * one, high + one], NIGHT);
    let tint = match lasts {
        Lasts::Next => DIM,
        _ if lasts.ending() => AMBER,
        _ => IVORY,
    };
    for n in 0..many {
        let at = x + one + f32::from(n) * (wide + one);
        p.fill([at, top, wide, high], tint);
    }
}

#[cfg(test)]
mod tests;
