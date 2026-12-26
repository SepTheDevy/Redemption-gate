//! What lies above the main screen and above every window, in this order: what
//! the hand carries, the sign beside the pointer, the tooltip, the menu with its
//! submenu, the question. Only the last two own places that can be clicked. A
//! click on a tooltip belongs to the thing below it.
use super::{
    game::Eyes,
    look::Paint,
    screen::place::{Part, Screen},
    world::pointer,
};
use crate::gate::Gate;

/// Parts whose words a tooltip leaves alone if there is room elsewhere.
const KEPT: [Part; 6] = [
    Part::Party,
    Part::Turns,
    Part::Target,
    Part::Map,
    Part::Log,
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
    pointer::show(g, p, screen);
    // What the screen remembers is asked while the rest is being drawn.
    let s = std::mem::take(&mut p.ui.screen);
    p.overlay(&Eyes { g, s: &s }, &free);
    p.ui.screen = s;
}
