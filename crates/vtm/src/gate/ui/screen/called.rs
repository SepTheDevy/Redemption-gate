//! The parts of a body in one strip above the bar, each with its chance, so
//! that the foe stays in sight while the place is chosen.
use super::{
    super::look::{Button, Paint, Size, hue::*, plain, strong},
    super::spot::{Rect, Traits},
    super::view::choice::{
        ChoiceView, GROUND, Row,
        called::{self, BARE, Facts, PARTS},
        row,
    },
};
use crate::gate::{Bind, Gate};

const EDGE: f32 = 12.;
const GAP: f32 = 6.;
const HEAD: f32 = 42.;
const LINE: f32 = 27.;

/// A line of its own for the armour, if the foe has any.
fn cell(v: &ChoiceView) -> f32 {
    let armour = v.rows.iter().any(|r| !r.note.is_empty());
    if armour { 78. } else { 60. }
}
fn parts(v: &ChoiceView) -> &[Row] {
    if v.rows.len() > PARTS {
        &v.rows[..PARTS]
    } else {
        &[]
    }
}
pub fn high(v: &ChoiceView) -> f32 {
    let row = if parts(v).is_empty() {
        0.
    } else {
        cell(v) + 6.
    };
    HEAD + row + 2. * LINE + 6.
}

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, r: Rect, v: &ChoiceView) {
    p.put(r, GROUND, Traits::NONE);
    p.panel(r);
    let Some(facts) = called::facts(g) else {
        return;
    };
    head(g, p, r, v);
    let [x, y, w, _] = r;
    let mut top = y + HEAD;
    let all = parts(v);
    if !all.is_empty() {
        let high = cell(v);
        let wide = (w - 2. * EDGE - GAP * (PARTS - 1) as f32) / PARTS as f32;
        for (n, part) in all.iter().enumerate() {
            let at = [x + EDGE + (wide + GAP) * n as f32, top, wide, high];
            place(p, at, n, part, v.hot == Some(n));
        }
        top += high + 6.;
    }
    lines(p, [x + EDGE + 2., top, w - 2. * EDGE - 4., LINE], v, &facts);
}

/// Whom it is about on the left, the way back on the right.
fn head(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, _]: Rect, v: &ChoiceView) {
    let top = y + 6.;
    let last = v.rows.len() - 1;
    let b = Button::new(row(last), &v.rows[last].name)
        .size(Size::Small)
        .key("Esc");
    let mut right = p.button_left_of([x + w - EDGE, top], b) - 6.;
    if parts(v).is_empty() {
        let (fire, key) = (&v.rows[0], g.keys.hint(Bind::Proceed));
        let b = Button::new(row(0), &fire.name)
            .size(Size::Small)
            .key(&key)
            .main()
            .off(fire.off.as_deref());
        right = p.button_left_of([right, top], b) - 4.;
    }
    right -= 6.;
    let ink = strong(18., IVORY);
    let (left, name) = (x + EDGE + 2., ink.color(RED));
    let words = [("Aim at ", ink), (&*v.name, name), (".", ink)];
    let from = 10. + p.mixed([left, top, right - left, 30.], &words);
    p.say([from, top, right - from, 30.], &v.head, plain(16., LABEL));
}

/// One part of the body: its key, its name, the chance and what covers it.
fn place(p: &mut Paint<'_, '_>, r: Rect, n: usize, v: &Row, on: bool) {
    let off = v.off.as_deref();
    let feel = p.row(r, row(n), Traits::TIP, on, off);
    p.border(r, if on || feel.hot > 0. { SILVER } else { RIM });
    let [x, y, w, _] = r;
    let (x, w) = (x + 3., w - 6.);
    let key = format!("{} ", v.key);
    let ink = strong(15., if off.is_some() { OFF } else { IVORY });
    let words = [(&*key, plain(14., LABEL).center()), (&*v.name, ink)];
    p.mixed([x, y + 4., w, 20.], &words);
    let (text, color) = match v.chance.filter(|_| off.is_none()) {
        Some(c @ 0..40) => (format!("{c}%"), RED),
        Some(c @ 75..) => (format!("{c}%"), MINT),
        Some(c) => (format!("{c}%"), IVORY),
        None => ("-".into(), OFF),
    };
    p.say([x, y + 24., w, 30.], &text, strong(22., color).center());
    if !v.note.is_empty() {
        let color = if v.note == BARE { LABEL } else { AMBER };
        let ink = plain(13., color).center();
        p.say([x, y + 54., w, 18.], &v.note, ink);
    }
}

/// The dice of the marked part, then what speaks for or against it.
fn lines(p: &mut Paint<'_, '_>, r: Rect, v: &ChoiceView, facts: &Facts) {
    let (word, value) = (plain(16., LABEL), plain(16., IVORY));
    let words = [
        (facts.name, strong(16., IVORY)),
        ("   ", word),
        (&*facts.dice, value),
        ("   Damage ", word),
        (&*facts.damage, value),
        ("   Soak ", word),
        (&*facts.soak, value),
    ];
    p.mixed(r, &words);
    let [x, top, w, high] = [r[0], r[1] + LINE, r[2], LINE];
    let mut end = x + w;
    let gap = v.rows.get(PARTS).filter(|_| v.rows.len() == PARTS + 2);
    if let Some(gap) = gap {
        end -= p.cap_wide("G");
        p.cap(end, top + high / 2., "G");
        let ink = plain(15., LABEL);
        let long = p.wide(&gap.name, ink) + 1.;
        end -= 8. + long;
        p.say([end, top, long, high], &gap.name, ink);
        end -= 8. + 48.;
        let at = [end, top + (high - 26.) / 2.];
        p.switch(at, row(PARTS), gap.on, gap.off.as_deref());
        end -= 12.;
    }
    let (text, color) = match &facts.warn {
        Some((why, true)) => (why, RED),
        Some((why, false)) => (why, AMBER),
        None => (&facts.effect, LABEL),
    };
    p.say([x, top, end - x, high], text, plain(15., color));
}
