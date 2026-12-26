//! The moves of a combined turn in one low strip above the bar, so that the
//! foes stay in sight: what was chosen, what comes next, and the start.
use super::{
    super::look::{Button, Paint, Size, hue::*, plain, sign::Sign, strong},
    super::spot::{Rect, Traits},
    super::view::choice::{ChoiceView, GROUND, Row, row},
};
use crate::gate::{Bind, Gate, Step};

pub const HIGH: f32 = 92.;
const EDGE: f32 = 12.;
const PLACES: usize = 4;
const CHIP: f32 = 44.;
const GAP: f32 = 8.;

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, r: Rect, v: &ChoiceView) {
    p.put(r, GROUND, Traits::NONE);
    p.panel(r);
    let [x, y, w, _] = r;
    let n = v.rows.len() - 2;
    let key = g.keys.hint(Bind::Proceed);
    let (go, stop) = (&v.rows[n], &v.rows[n + 1]);
    let top = y + 6.;
    let b = Button::new(row(n + 1), &stop.name).size(Size::Small);
    let mut right = p.button_left_of([x + w - EDGE, top], b) - 6.;
    let b = Button::new(row(n), &go.name)
        .size(Size::Small)
        .key(&key)
        .main()
        .off(go.off.as_deref());
    right = p.button_left_of([right, top], b) - 10.;
    let from = p.say([x + EDGE + 2., top, 200., 30.], &v.name, strong(18., IVORY));
    let head = plain(16., LABEL);
    p.say([from + 10., top, right - from - 10., 30.], &v.head, head);

    let wide = (w - 2. * EDGE - GAP * (PLACES - 1) as f32) / PLACES as f32;
    let place = |i: usize| [x + EDGE + (wide + GAP) * i as f32, y + 41., wide, CHIP];
    for (i, r) in v.rows[..n].iter().enumerate() {
        chip(p, place(i), i, r);
    }
    if n < PLACES {
        let s = Step::Attack(g.weapon_for(None), None);
        next(p, place(n), n, s.icon());
    }
}

/// The number of a move, like the one over the head of the foe.
fn number(p: &mut Paint<'_, '_>, [x, y, _, h]: Rect, n: usize) -> f32 {
    let r = [x + 6., y + (h - 20.) / 2., 18., 20.];
    p.fill(r, 0xff8a1a33);
    p.border(r, IVORY);
    p.say(r, &(n + 1).to_string(), strong(15., IVORY).center());
    r[0] + 23.
}
fn chip(p: &mut Paint<'_, '_>, r: Rect, n: usize, v: &Row) {
    let feel = p.row(r, row(n), Traits::NONE, false, None);
    p.border(r, if feel.hot > 0. { SILVER } else { RIM });
    let [x, y, w, h] = r;
    let from = number(p, r, n);
    let end = x + w - 5.;
    let ink = strong(15., IVORY);
    // The kind of foe and its number stand at the end of a name.
    let mut name = v.name.as_ref();
    while p.wide(name, ink) > end - from
        && let Some((_, rest)) = name.split_once(' ')
    {
        name = rest;
    }
    p.say([from, y + 3., end - from, 21.], name, ink);

    let mut right = end;
    let low = [y + 22., 19.];
    if feel.hot > 0. {
        // A click takes it out.
        right -= 16.;
        p.c.sign(Sign::Close, [right, y + h - 21., 16., 16.], IVORY);
        right -= 4.;
    } else if let Some(c) = v.chance {
        let (text, ink) = (format!("{c}%"), strong(16., IVORY));
        right -= p.wide(&text, ink) + 1.;
        p.say([right, low[0], end + 1. - right, low[1]], &text, ink);
        right -= 4.;
    }
    p.say(
        [from, low[0], right - from, low[1]],
        &v.note,
        plain(14., LABEL),
    );
}
/// The place the next click fills.
fn next(p: &mut Paint<'_, '_>, r: Rect, n: usize, icon: &str) {
    p.border(r, OFF);
    let from = number(p, r, n);
    let [x, y, w, h] = r;
    let side = 26.;
    p.c.icon(icon, [from, y + (h - side) / 2., side, side], 1.);
    let left = from + side + 6.;
    p.say(
        [left, y, x + w - 6. - left, h],
        "Click a foe",
        plain(15., LABEL),
    );
}
