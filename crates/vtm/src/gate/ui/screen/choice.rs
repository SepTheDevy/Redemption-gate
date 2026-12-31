//! The question box above the group at the lower edge. It stands on the lower
//! edge of its place and grows upwards with its rows, never into the target.
use super::{
    super::look::{Button, Paint, Size, hue::*, inner, plain, sign::Sign, strong, stud::Stud},
    super::spot::{Rect, Traits},
    super::view::choice::{ChoiceView, EVERY, GROUND, Kind, MORE, Row, row, view},
    called, chain,
    place::{Part, Place},
};
use crate::gate::{Action, Gate, canvas::Scope};

/// Comfortable rows with two lines, and rows with one where the picture is low.
const ROWS: [f32; 2] = [50., 36.];
const EDGE: f32 = 10.;
const FOOT: f32 = 44.;
const STRIP: f32 = 46.;
const GAP: f32 = 8.;
/// The room for the words above the chances.
const HEADING: f32 = 148.;
/// The answers in two columns: one row, and the line below them.
const CELL: f32 = 36.;
const LOW: f32 = 38.;

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, at: Place) {
    let Some(v) = view(g, &p.ui.screen) else {
        return;
    };
    let [w, h] = at.units();
    let one = at.unit;
    if v.kind == Kind::Chain {
        chain::show(g, p, [0., h - chain::HIGH, w, chain::HIGH], &v);
        return;
    }
    if v.kind == Kind::Aim {
        let high = called::high(&v);
        called::show(g, p, [0., h - high, w, high], &v);
        return;
    }
    if v.flat {
        strip(p, [0., h - STRIP, w, STRIP], &v);
        return;
    }
    if let Some(at) = v.split() {
        let rows = at.max(v.rows.len() - at) as f32;
        let all = 2. * EDGE - 4. + head(p, &v, w).1 + rows * CELL + LOW;
        covers(p, &v, all * one);
        table(p, [0., h - all, w, all], at, &v);
        return;
    }
    let screen = g.arranged(p.c.size());
    let top = screen.at(Part::Target).bottom();
    let room = (at.bottom() - top) / at.unit - GAP;
    let need = |row: f32| {
        let foot = if v.foot.is_empty() { 0. } else { FOOT };
        2. * EDGE + head(p, &v, w).1 + row * v.rows.len() as f32 + foot
    };
    let high = ROWS.into_iter().find(|&r| need(r) <= room);
    let high = high.unwrap_or(ROWS[1]);
    let (all, times) = (need(high), (room / need(high)).clamp(0.5, 1.));
    covers(p, &v, all * times * one);
    let scope = Scope {
        unit: Some(p.c.unit() * times),
        ..Scope::default()
    };
    let (w, h) = (w / times, h / times);
    p.within(scope, |p| boxed(p, [0., h - all, w, all], high, &v));
}

/// The camera makes room for the questions of a fight.
fn covers(p: &mut Paint<'_, '_>, v: &ChoiceView, pixels: f32) {
    if matches!(v.kind, Kind::React | Kind::Follow | Kind::Beast) {
        p.ui.screen.choice.tall = pixels / p.c.size().1.max(1) as f32;
    }
}

/// The first line, what comes below it, and how high all are. A warning that
/// has no room in the second line gets a third.
fn head<'v>(p: &Paint<'_, '_>, v: &'v ChoiceView, w: f32) -> ([&'v str; 3], f32) {
    let ink = strong(18., IVORY);
    let free = w
        - 2. * EDGE
        - 40.
        - if v.column.is_empty() {
            0.
        } else {
            HEADING + 8.
        };
    let long = p.wide(&v.name, ink) + p.wide(joint(v), ink) + p.wide(&v.head, ink);
    let two = long > free || matches!(v.kind, Kind::React | Kind::Beast);
    let Some(at) = v.head.find(". ").filter(|_| two) else {
        return ([&v.head, "", ""], 40.);
    };
    let (first, rest) = (&v.head[..=at], &v.head[at + 2..]);
    let wide = p.wide(rest, plain(16., LABEL)) > w - 2. * EDGE - 44.;
    match rest.rfind(". ").filter(|_| wide) {
        Some(at) => ([first, &rest[..=at], &rest[at + 2..]], 78.),
        None => ([first, rest, ""], 58.),
    }
}
/// The head goes on after the name, or it is a sentence of its own.
fn joint(v: &ChoiceView) -> &'static str {
    match v.head.chars().next() {
        Some(c) if c.is_uppercase() && !v.name.is_empty() => ". ",
        _ => " ",
    }
}
/// What has no picture of its own in the game gets a sign.
fn sign(kind: Kind, r: &Row) -> Option<Sign> {
    Some(match (kind, r.act) {
        (Kind::React, Action::End) => Sign::Heart,
        (Kind::Follow, Action::End) => Sign::Step,
        (_, Action::Close) => Sign::Close,
        _ => return None,
    })
}

/// The ground and the first lines. Gives back where the rows begin.
fn opened(p: &mut Paint<'_, '_>, r: Rect, v: &ChoiceView) -> f32 {
    p.put(r, GROUND, Traits::NONE);
    p.panel(r);
    let [x, y, w, _] = inner(r, EDGE);
    let ([first, second, third], tall) = head(p, v, r[2]);
    p.c.stud(Stud::Garnet, [x + 6., y + 10., 20., 20.]);
    let side = if v.column.is_empty() { 0. } else { HEADING };
    let ink = strong(18., IVORY);
    let line = [x + 36., y + 6., w - 44. - side, 28.];
    let parts = [
        (&*v.name, ink.color(if v.foe { RED } else { AMBER })),
        (joint(v), ink),
        (first, ink),
    ];
    p.mixed(line, &parts);
    if !second.is_empty() {
        p.say([x + 36., y + 32., w - 44., 22.], second, plain(16., LABEL));
    }
    if !third.is_empty() {
        p.say([x + 36., y + 52., w - 44., 22.], third, plain(16., AMBER));
    }
    if side > 0. {
        // Above the numbers it explains.
        let at = [x + w - 12. - side, y + 6., side - 34., 28.];
        p.say(at, v.column, plain(15., LABEL).right());
    }
    p.hair_line(x + 4., y + tall - 2., w - 8.);
    y + tall
}

/// All answers side by side: what the pointer looks at stays in sight above.
fn table(p: &mut Paint<'_, '_>, r: Rect, split: usize, v: &ChoiceView) {
    let top = opened(p, r, v) + 2.;
    let [x, _, w, _] = inner(r, EDGE);
    let wide = (w - 8. - GAP) / 2.;
    for (n, row) in v.rows.iter().enumerate() {
        let (column, line) = if n < split { (0., n) } else { (1., n - split) };
        let at = [
            x + 4. + column * (wide + GAP),
            top + line as f32 * CELL,
            wide,
            CELL - 2.,
        ];
        let on = v.hot == Some(n) && row.off.is_none();
        cell(p, at, n, (row, sign(v.kind, row)), on);
    }
    let middle = r[1] + r[3] - LOW / 2. - 2.;
    let mut left = x + 6.;
    if let Some(on) = v.every {
        p.switch([left, middle - 13.], EVERY, on, None);
        let say = [left + 58., middle - 14., 190., 28.];
        left = p.say(say, "Do this every time", strong(16., IVORY)) + 22.;
    }
    if v.more {
        left = p.link([left, middle - 14., 160., 28.], MORE, "Combine moves") + 16.;
    }
    // All answers have the same price, so it stands here once.
    let quiet = plain(16., LABEL);
    let mut right = x + w - 10.;
    let mut costs = v.rows.iter().filter(|r| !r.cost.is_empty() && !r.apart);
    if let Some(r) = costs.next() {
        right -= p.wide(&r.cost, quiet) + 1.;
        let at = [right, middle - 14., x + w - 8. - right, 28.];
        p.say(at, &r.cost, quiet);
        if let Some(cost) = r.price {
            right -= 24.;
            p.costs([right, middle - 9.], 18., &[cost], false);
        }
        let at = [left, middle - 14., right - 8. - left, 28.];
        p.say(at, "Costs", quiet.right());
    }
}
/// One answer: picture, name, dice, chance and key in one line.
fn cell(p: &mut Paint<'_, '_>, r: Rect, n: usize, (v, shape): (&Row, Option<Sign>), on: bool) {
    let [x, y, w, h] = r;
    let off = v.off.as_deref();
    p.row(r, row(n), Traits::TIP, on || v.on, off);
    let (middle, side) = (y + h / 2., h - 8.);
    let icon = [x + 8., middle - side / 2., side, side];
    p.faded(if off.is_some() { 0.38 } else { 1. }, |p| match shape {
        Some(s) => p.c.sign(s, inner(icon, side * 0.14), IVORY),
        None => p.c.icon(v.icon, icon, 1.),
    });
    let mut right = x + w - 8.;
    if v.key > 0 {
        let key = v.key.to_string();
        right -= p.cap_wide(&key);
        p.cap(right, middle, &key);
        right -= 10.;
    }
    if let Some(c) = v.chance {
        let ink = strong(19., if v.best { MINT } else { IVORY }).right();
        p.say([right - 60., y, 60., h], &format!("{c}%"), ink);
        right -= 62.;
    }
    let left = icon[0] + side + 8.;
    let name = strong(17., if off.is_some() { OFF } else { IVORY });
    let end = p.say([left, y, right - left, h], &v.name, name) + 10.;
    if v.best {
        let word = strong(15., MINT);
        p.say([end, y, (right - end).max(0.), h], "best", word);
        return;
    }
    // The note as far as it has room: whole, or its first part.
    let (quiet, room) = (plain(15., LABEL), right - end);
    let short = v.note.split([',', '.']).next().unwrap_or_default();
    let mut fits = [v.note.as_str(), short].into_iter();
    if let Some(s) = fits.find(|s| p.wide(s, quiet) < room)
        && off.is_none()
    {
        p.say([end, y, room, h], s, quiet);
    }
}

fn boxed(p: &mut Paint<'_, '_>, r: Rect, high: f32, v: &ChoiceView) {
    let mut at = opened(p, r, v);
    let [x, _, w, _] = inner(r, EDGE);
    let side = if v.column.is_empty() { 0. } else { HEADING };
    for (n, r) in v.rows.iter().enumerate() {
        if r.apart && n > 0 {
            p.fill([x + 4., at - 1., w - 8., 1.], RIM);
        }
        let on = v.hot == Some(n) && r.off.is_none();
        let shape = sign(v.kind, r);
        one(p, [x + 4., at, w - 8., high], n, (r, shape), on, side > 0.);
        at += high;
    }
    if v.foot.is_empty() {
        return;
    }
    let mut left = x + 6.;
    let middle = at + FOOT / 2. + 2.;
    if let Some(on) = v.every {
        p.switch([left, middle - 13.], EVERY, on, None);
        left += 58.;
        let say = "Do this every time";
        left = p.say([left, middle - 14., 190., 28.], say, strong(16., IVORY)) + 22.;
    }
    if v.more {
        left = p.link([left, middle - 14., 160., 28.], MORE, "Combine moves") + 16.;
    }
    let rest = [left, middle - 14., x + w - 10. - left, 28.];
    p.say(rest, v.foot, plain(16., LABEL).right());
}

fn one(
    p: &mut Paint<'_, '_>,
    r: Rect,
    n: usize,
    (v, shape): (&Row, Option<Sign>),
    on: bool,
    counts: bool,
) {
    let [x, y, w, h] = r;
    let off = v.off.as_deref();
    p.row(r, row(n), Traits::TIP, on || v.on, off);
    let two = h > 45.;
    let middle = y + h / 2.;
    let side = (h - 12.).min(38.);
    let icon = [x + 12., middle - side / 2., side, side];
    p.faded(if off.is_some() { 0.38 } else { 1. }, |p| match shape {
        Some(s) => p.c.sign(s, inner(icon, side * 0.14), IVORY),
        None => p.c.icon(v.icon, icon, 1.),
    });

    // From the right: key, chance, cost. The words take what is left.
    let mut right = x + w - 10.;
    if v.key > 0 {
        let key = v.key.to_string();
        right -= p.cap_wide(&key);
        p.cap(right, middle, &key);
        right -= 12.;
    }
    if counts {
        if let Some(c) = v.chance {
            let ink = strong(20., IVORY).right();
            p.say([right - 60., y, 60., h], &format!("{c}%"), ink);
        }
        right -= 72.;
    }
    if off.is_none() && !v.cost.is_empty() {
        let ink = plain(15., LABEL);
        let long = p.wide(&v.cost, ink).min(180.) + 1.;
        right -= long;
        p.say([right, y, long, h], &v.cost, ink);
        right -= 8.;
    }
    if let Some(cost) = v.price.filter(|_| off.is_none()) {
        right -= 18.;
        p.costs([right, middle - 9.], 18., &[cost], false);
        right -= 8.;
    }
    let left = x + 60.;
    let name = strong(18., if off.is_some() { OFF } else { IVORY });
    let (upper, lower) = if two {
        ([left, y + 4., right - left, 24.], y + 26.)
    } else {
        ([left, y, right - left, h], y)
    };
    let mut end = p.say(upper, &v.name, name);
    if v.best {
        let at = [end + 10., upper[1], (right - end - 10.).max(0.), upper[3]];
        end = p.say(at, "best", strong(15., MINT));
    }
    let (note, tint) = match off {
        Some(why) => (why, RED),
        None => (v.note.as_str(), LABEL),
    };
    let from = if two { left } else { end + 14. };
    let high = if two { 20. } else { h };
    p.say(
        [from, lower, (right - from).max(0.), high],
        note,
        plain(15., tint),
    );
}

/// What only offers something is one line of buttons.
fn strip(p: &mut Paint<'_, '_>, r: Rect, v: &ChoiceView) {
    p.put(r, GROUND, Traits::NONE);
    p.panel(r);
    let [x, y, w, h] = r;
    let mut right = x + w - 12.;
    for (n, r) in v.rows.iter().enumerate().rev() {
        let b = Button::new(row(n), &r.name)
            .size(Size::Small)
            .on(r.on)
            .off(r.off.as_deref());
        right = p.button_left_of([right, y + (h - 30.) / 2.], b);
        if let Some(cost) = r.price {
            right -= 20.;
            p.costs([right, y + h / 2. - 9.], 18., &[cost], false);
        }
        right -= 6.;
    }
    let left = x + 16.;
    let room = right - left - 6.;
    let (name, head) = (strong(18., IVORY), plain(16., LABEL));
    let both = p.wide(&v.name, name) + 10. + p.wide(&v.head, head) <= room;
    let end = p.say([left, y, room, h], &v.name, name);
    if both || v.rows.len() < 3 {
        p.say([end + 10., y, right - end - 16., h], &v.head, head);
    }
}
