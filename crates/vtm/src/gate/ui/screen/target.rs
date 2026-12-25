//! Whoever is pointed at or aimed at, below the order of the turns.
use super::{
    super::{
        look::{Bar, Paint, Pour, hue::*, strong},
        spot::{Rect, Traits},
        view::{
            bits,
            target::{View, view},
        },
    },
    party::{square, tint},
    place::{Place, TARGET},
};
use crate::gate::Gate;

const LEFT: f32 = 20.;
const WIDE: f32 = TARGET[0] - 2. * LEFT;
/// The plates below the bar.
const PILL: [f32; 2] = [45., 25.];

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, _at: Place) {
    p.ui.screen.hover = bits::pointed(g, p.ui.hot.map(|h| h.0));
    let Some(v) = view(g, &p.ui.screen) else {
        return;
    };
    let was = p.ui.screen.target.fresh(v.unit, 1. - v.life.lost(), p.now);
    let ground = [LEFT - 8., 0., WIDE + 16., TARGET[1]];
    p.put(ground, v.id, Traits::TIP | Traits::MENU);
    let name = strong(19., IVORY).dark();
    let count = strong(18., tint(v.life.level)).dark().right();
    let long = p.wide(&v.life.text, count) + 4.;
    let marks = v.marks.len() as f32 * 21.;
    let line = [LEFT, 6., WIDE - long - marks - 12., 23.];
    let end = p.say(line, &v.name, name);
    for (n, m) in v.marks.iter().enumerate() {
        square(p, [end + 8. + n as f32 * 21., 7., 20., 20.], m);
    }
    p.say([LEFT + WIDE - long, 6., long, 23.], &v.life.text, count);
    let (left, lost) = (
        1. - v.life.lost(),
        v.loss.map_or(0., |(to, from)| from - to),
    );
    let bar = Bar {
        part: left,
        loss: lost,
        was,
        pour: if v.friend { Pour::Friend } else { Pour::Health },
        ..Bar::default()
    };
    p.meter([LEFT, 31., WIDE, 13.], &bar);
    pills(p, &v);
}

/// Wound, chance and the reasons, as many as have room. The tooltip has all.
fn pills(p: &mut Paint<'_, '_>, v: &View) {
    let mut all: Vec<(String, u32)> = Vec::with_capacity(5);
    if let Some(s) = &v.strike {
        if let Some(why) = &s.off {
            all.push((why.clone(), OFF));
        } else if let Some(n) = s.chance {
            all.push((format!("{n} % to hit"), IVORY));
        }
    }
    if v.life.left < v.life.most {
        all.push((v.life.word.clone(), AMBER));
    }
    if let Some(s) = v.strike.as_ref().filter(|s| s.off.is_none()) {
        for (good, text) in &s.reasons {
            let sign = if *good { "+" } else { "-" };
            all.push((format!("{sign} {text}"), if *good { MINT } else { RED }));
        }
    }
    let ink = strong(15., IVORY);
    let need = |p: &Paint<'_, '_>, s: &str| (p.wide(s, ink) + 24.).ceil().min(WIDE);
    let (mut sizes, mut sum) = (Vec::with_capacity(all.len()), 0.);
    for (s, _) in &all {
        let w = need(p, s);
        if sum + w > TARGET[0] {
            break;
        }
        sizes.push(w);
        sum += w + 10.;
    }
    let mut x = (TARGET[0] - sum + 10.) / 2.;
    for (w, (s, c)) in sizes.into_iter().zip(&all) {
        pill(p, [x, PILL[0], w, PILL[1]], s, *c);
        x += w + 10.;
    }
}
fn pill(p: &mut Paint<'_, '_>, r: Rect, text: &str, c: u32) {
    let (area, one) = (p.c.area(r), p.c.hair());
    let round = area[3] / 2.;
    p.c.frame().rounded(area, round, 0xe00c0a11, one, c);
    p.say(
        [r[0] + 10., r[1], r[2] - 20., r[3]],
        text,
        strong(15., c).center(),
    );
}
