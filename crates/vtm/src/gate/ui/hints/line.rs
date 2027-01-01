//! The line of a hint on the screen: beside what it speaks of, with a garnet
//! on the edge that points at it, and a cross to put it away.
use super::super::{
    super::{Gate, Phase},
    look::{Ink, Paint, hue::*, sign::Sign, strong, stud::Stud},
    screen::place::{Part, Screen},
    spot::{Button, Id, Surface, Traits},
    view::{State, choice, target},
    windows::parts::help::{CROSS, LINE, WIN},
};
use super::{KEY_OPEN, KEY_SHUT, Sight};

const HIGH: f32 = 44.;
/// Room left and right of a cap inside a line of words.
const BESIDE: f32 = 6.;
/// Room between two caps.
const BETWEEN: f32 = 3.;

/// Words and keys in turn.
fn pieces(text: &str) -> Vec<(bool, &str)> {
    let mut parts = text.split(KEY_OPEN);
    let mut all = vec![(false, parts.next().unwrap_or_default())];
    for part in parts {
        let (key, words) = part.split_once(KEY_SHUT).unwrap_or((part, ""));
        all.push((true, key));
        all.push((false, words));
    }
    all.iter_mut().for_each(|(_, s)| *s = s.trim());
    all.retain(|(_, s)| !s.is_empty());
    all
}
/// The room between two pieces. A full stop stays with what it ends.
fn gap(before: Option<bool>, key: bool, s: &str) -> f32 {
    match before {
        None => 0.,
        Some(true) if key => BETWEEN,
        Some(true) if s.starts_with([',', '.']) => 1.,
        Some(_) => BESIDE,
    }
}

/// How wide a line with keys is, and how much of that is words.
fn measured(p: &Paint<'_, '_>, text: &str, ink: Ink) -> (f32, f32) {
    let (mut all, mut words, mut before) = (0., 0., None);
    for (key, s) in pieces(text) {
        let w = if key { p.cap_wide(s) } else { p.wide(s, ink) };
        if !key {
            words += w;
        }
        all += w + gap(before, key, s);
        before = Some(key);
    }
    (all, words)
}

/// One line of words with keys drawn as keys. Words that do not fit get
/// smaller. Returns where it ends.
pub(in crate::gate) fn keyed(
    p: &mut Paint<'_, '_>,
    [x, y, w, h]: [f32; 4],
    text: &str,
    ink: Ink,
) -> f32 {
    let (all, words) = measured(p, text, ink);
    let share = if all > w && words > 0. {
        ((words - (all - w)) / words).max(0.1)
    } else {
        1.
    };
    let (mut at, mut before) = (x, None);
    for (key, s) in pieces(text) {
        at += gap(before, key, s);
        before = Some(key);
        if key {
            at += p.cap(at, y + h / 2., s);
        } else {
            let room = (p.wide(s, ink) * share).min(x + w - at);
            at = p.say([at, y, room, h], s, ink);
        }
    }
    at
}

/// Where the garnet of the line sits.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Points {
    Up,
    Down,
    Left,
    Right,
}

/// The places it may stand in, in units, the best first.
fn places(
    (g, state): (&Gate, &State),
    sight: &Sight,
    screen: &Screen,
    unit: f32,
    wide: f32,
) -> Vec<([f32; 2], Points, f32)> {
    let size = g.layout().pixels;
    let [sw, sh] = [size.0 as f32 / unit, size.1 as f32 / unit];
    let at = |part: Part| screen.at(part).rect.map(|v| v / unit);
    let shown = |part: Part| g.settings.screen.shows(part);
    let fit = |[x, y]: [f32; 2]| [x.min(sw - 8. - wide).max(8.), y.min(sh - 8. - HIGH).max(8.)];
    let [dx, dy, dw, _] = at(Part::Dock);
    let above = |middle: f32| {
        let p = fit([middle - wide / 2., dy - 4. - HIGH]);
        (p, Points::Down, middle)
    };
    let below = |part: Part| {
        let [_, y, _, h] = at(part);
        (fit([(sw - wide) / 2., y + h + 8.]), Points::Up, sw / 2.)
    };
    // A share of the width of the bottom group, the other way round when the
    // player has swapped its ends.
    let along = |share: f32| {
        let share = if g.settings.screen.swapped {
            1. - share
        } else {
            share
        };
        dx + share * dw
    };
    let first = match sight.at.filter(|&part| shown(part)) {
        Some(Part::Party) => {
            let [x, y, w, h] = at(Part::Party);
            // Portraits are high in the column, its buttons at the foot.
            let y = match sight.id {
                "leader" | "heal" => y + 50.,
                _ => y + h - 40.,
            };
            (fit([x + w + 12., y]), Points::Left, 0.)
        }
        Some(part @ (Part::Map | Part::Goal)) => {
            let [x, y, _, h] = at(part);
            let y = match part {
                Part::Map => y + 80.,
                _ => y + (h - HIGH) / 2.,
            };
            (fit([x - 12. - wide, y]), Points::Right, 0.)
        }
        Some(Part::Log) => {
            let [x, y, w, _] = at(Part::Log);
            let left = x + w - wide;
            (fit([left, y - 8. - HIGH]), Points::Down, x + w / 2.)
        }
        Some(part @ (Part::Turns | Part::Target)) => below(part),
        Some(Part::Dock) => above(along(match sight.id {
            "end" => 0.88,
            "swap" => 0.15,
            _ => 0.5,
        })),
        // It speaks of the world: in the middle, pointing up at it.
        None if sight.at.is_none() => {
            let (p, _, middle) = above(sw / 2.);
            (p, Points::Up, middle)
        }
        _ => above(sw / 2.),
    };
    let mut all = vec![first, below(Part::Target)];
    // Close below the turns stands the plate of a foe, with the chance.
    if target::view(g, state).is_none() {
        all.push(below(Part::Turns));
    }
    // At small sizes the end-turn prompt sits directly over the last
    // lines of the fight log, including how to feed after a grapple.
    // Keep it by the bar if we can slide it clear of the log.
    if shown(Part::Log) {
        let [left, top, width, height] = at(Part::Log);
        if sight.at == Some(Part::Dock) && first.1 == Points::Down && first.0[0] + wide > left {
            let ([x, y], dir, middle) = first;
            let shifted = fit([x.min(left - 8. - wide), y]);
            all.insert(1, (shifted, dir, middle));
        }
        all.retain(|&([x, y], ..)| {
            x + wide + 4. <= left
                || x >= left + width + 4.
                || y + HIGH + 4. <= top
                || y >= top + height + 4.
        });
    }
    all
}

/// In a fight nothing may lie on a figure or a thing that can be pressed.
fn on_a_target(p: &Paint<'_, '_>, [x, y, w, h]: [f32; 4], unit: f32, screen: [f32; 2]) -> bool {
    let [x, y, w, h] = [x * unit, y * unit, w * unit, h * unit];
    p.spots.list.iter().any(|s| {
        let [a, b, c, d] = s.rect;
        // Ground that covers much of the screen is nobody in particular.
        let someone =
            !matches!(s.id, Id::World | Id::Block(_)) && c * d < screen[0] * screen[1] / 6.;
        s.on == Surface::World && someone && a < x + w && x < a + c && b < y + h && y < b + d
    })
}

/// Draws the hint that is due, if there is a free place for it.
pub(in crate::gate) fn line(g: &Gate, p: &mut Paint<'_, '_>, screen: &Screen) {
    let Some(sight) = p.ui.screen.windows.help.hint.clone() else {
        p.ui.screen.windows.help.hidden = false;
        return;
    };
    let hidden = !draw(g, p, screen, &sight);
    p.ui.screen.windows.help.hidden = hidden;
}

fn draw(g: &Gate, p: &mut Paint<'_, '_>, screen: &Screen, sight: &Sight) -> bool {
    // The question box stands where the line would, and the open help page
    // marks the hint of now in its list.
    if choice::view(g, &p.ui.screen).is_some() || p.ui.windows.open(WIN) {
        return false;
    }
    let unit = p.ui.unit.scale;
    let pixels = g.layout().pixels;
    let size = [pixels.0 as f32, pixels.1 as f32];
    let ink = strong(18., IVORY);
    let fixed = 12. + 20. + 10. + 14. + 1. + 8. + 28. + 6.;
    let wide = (fixed + measured(p, &sight.text, ink).0.ceil()).min(size[0] / unit - 16.);
    let fighting = g.phase != Phase::Explore;
    let free = places((g, &p.ui.screen), sight, screen, unit, wide)
        .into_iter()
        .filter(|&([x, _], ..)| x + wide <= size[0] / unit - 8.)
        .find(|&([x, y], _, _)| !fighting || !on_a_target(p, [x, y, wide, HIGH], unit, size));
    let Some(([x, y], points, middle)) = free else {
        return false;
    };
    let r = [x.round(), y.round(), wide.ceil(), HIGH];
    let [x, y, w, h] = r;
    p.put(r, Id::Button(Button::Other(LINE)), Traits::NONE);
    p.panel(r);
    p.c.sign(sight.icon, [x + 12., y + 12., 20., 20.], IVORY);
    keyed(p, [x + 42., y, w - fixed + 1., h], &sight.text, ink);
    p.fill([x + w - 43., y + 9., 1., h - 18.], 0xff57546a);
    let cross = [x + w - 36., y + 8., 28., 28.];
    p.row(
        cross,
        Id::Button(Button::Other(CROSS)),
        Traits::TIP,
        false,
        None,
    );
    p.c.sign(
        Sign::Close,
        [cross[0] + 7., cross[1] + 7., 14., 14.],
        SILVER,
    );
    let along = |v: f32| v.clamp(x + 16., x + w - 16.);
    let [cx, cy] = match points {
        Points::Up => [along(middle), y],
        Points::Down => [along(middle), y + h],
        Points::Left => [x, y + h / 2.],
        Points::Right => [x + w, y + h / 2.],
    };
    p.c.stud(Stud::Garnet, [cx - 7., cy - 7., 14., 14.]);
    true
}
