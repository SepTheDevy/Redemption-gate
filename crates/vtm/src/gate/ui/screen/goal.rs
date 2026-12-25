//! The present goal below the small map.
use super::{
    super::{
        look::{Ink, Paint, hue::*, sign::Sign, strong, stud::Stud},
        spot::Traits,
        view::goal::view,
    },
    place::Place,
};
use crate::gate::Gate;

/// The diamond, the words and the arrow behind them.
const WORDS: f32 = 22.;
const ARROW: f32 = 28.;
const LINES: usize = 2;

/// The longest row of the words, so that the arrow stands close behind them.
fn longest(p: &Paint<'_, '_>, text: &str, room: f32, ink: Ink) -> f32 {
    let (mut most, mut from, mut end) = (0_f32, 0, 0);
    for (at, _) in text.match_indices(' ').chain([(text.len(), "")]) {
        if p.wide(&text[from..at], ink) > room && end > from {
            from = end + 1;
        }
        most = most.max(p.wide(&text[from..at], ink));
        end = at;
    }
    most.min(room)
}

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, at: Place) {
    let v = view(g);
    let [wide, high] = at.units();
    let end = wide - 20.;
    let room = end - WORDS - if v.go.is_some() { ARROW + 4. } else { 0. };
    let feel = p.feel(v.goal.id);
    let ink = strong(17., if v.done { AMBER } else { IVORY }).dark();
    let tall = p
        .tall(&v.goal.text, room, ink)
        .min(p.lead(ink) * LINES as f32);
    // Short words stand at the right edge, below the map.
    let long = if tall > p.lead(ink) * 1.5 {
        longest(p, &v.goal.text, room, ink)
    } else {
        p.wide(&v.goal.text, ink).min(room)
    };
    let x = (end - long - WORDS - if v.go.is_some() { ARROW + 4. } else { 0. }).max(0.);
    let y = 6.;
    let box_ = [x, y - 2., WORDS + long, (tall + 4.).min(high - 4.).max(28.)];
    p.put(box_, v.goal.id, Traits::TIP | Traits::MENU);
    p.c.stud(Stud::Garnet, [x, y + p.lead(ink) / 2. - 6., 12., 12.]);
    p.lines([x + WORDS, y, long + 1.], &v.goal.text, LINES, ink);
    if feel.hot > 0.5 {
        p.fill([x + WORDS, y + tall + 1., long, 1.], IVORY);
    }
    if let Some(k) = &v.go {
        let at = [end - ARROW, y - 3., ARROW, ARROW];
        p.square(at, k.id, Sign::Right, false, k.off.as_deref());
    }
}
