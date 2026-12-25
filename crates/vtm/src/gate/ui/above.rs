//! What lies above the main screen and above every window, in this order: what
//! the hand carries, the name over a figure, the tooltip, the menu with its
//! submenu, the question. Only the last two own places that can be clicked. A
//! click on a tooltip belongs to the thing below it.
use super::{
    game::Eyes,
    look::{Named, Paint},
    screen::place::{Part, Screen},
    spot::{Id, Point, Rect, within},
    tip::Tone,
    view::bits::Life,
};
use crate::gate::{Action, Gate};

/// Parts whose words a tooltip leaves alone if there is room elsewhere.
const KEPT: [Part; 5] = [
    Part::Party,
    Part::Turns,
    Part::Target,
    Part::Map,
    Part::Dock,
];

/// Draws all of it. The unit of `p` is the one of the whole interface.
pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>, screen: &Screen) {
    let unit = p.ui.unit;
    let mut free = [[0.; 4]; KEPT.len()];
    for (r, part) in free.iter_mut().zip(KEPT) {
        if g.settings.screen.shows(part) {
            *r = unit.design_rect(screen.at(part).rect);
        }
    }
    name(g, p, &free);
    // What the screen remembers is asked while the rest is being drawn.
    let s = std::mem::take(&mut p.ui.screen);
    p.overlay(&Eyes { g, s: &s }, &free);
    p.ui.screen = s;
}

/// Who the figure under the pointer is. Its tile and its card say it already.
fn name(g: &Gate, p: &mut Paint<'_, '_>, taken: &[Rect]) {
    let busy = p.ui.menu.is_some() || p.ui.ask.is_some() || p.ui.carry.is_some();
    let who = match p.ui.hot {
        Some((Id::Act(Action::Target(i)), _)) if !busy => i,
        _ => return,
    };
    let Some((i, at)) = over(g, p, who).map(|at| (who, at)) else {
        return;
    };
    let u = &g.units[i];
    let life = Life::of(u);
    let who = Named {
        name: u.name(),
        under: "",
        tone: if i < g.team() {
            Tone::Friend
        } else {
            Tone::Foe
        },
        health: u.alive().then(|| 1. - life.lost()),
        loss: 0.,
    };
    if !taken.iter().any(|r| within(*r, at)) {
        p.name_plate(at, &who, 1.);
    }
}
/// The place over a head in units of the interface.
fn over(g: &Gate, p: &Paint<'_, '_>, i: usize) -> Option<Point> {
    let u = g.units.get(i)?;
    let mut top = u.at;
    top[2] += u.kind.height();
    let (x, y) = g.hud.views.spot(top)?;
    let old = g.layout().scale;
    Some(p.ui.unit.design([x * old, y * old - 8.]))
}
