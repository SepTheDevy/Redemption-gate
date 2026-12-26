//! The menu of a running game, and the way back to it.
use super::rows::{Row, Which, row};
use super::title::deed;
use super::*;
use crate::gate::ui::{field::Code, look::hue::*, look::strong, look::title};

pub(super) fn rows(g: &Gate) -> Vec<Row> {
    let act = |a| Does::Act(a);
    let mut all = Vec::with_capacity(7);
    all.push(row("Resume", Does::Order(Order::Close(Win::Pause))));
    all.push(row("Save and load", deed(Deed::Visit(Visit::Saves))));
    all.push(row("Settings", deed(Deed::Visit(Visit::Settings))));
    if g.lab.available() {
        all.push(row(
            "World lighting",
            act(Action::Light(lighting::Edit::Open)),
        ));
    }
    if super::super::help::READY {
        all.push(row("Help", deed(Deed::Visit(Visit::Help))));
    }
    let leave = if g.phase == Phase::Explore {
        Action::Title
    } else {
        Action::Open(Panel::ReturnToTitle)
    };
    all.push(row("Main menu", act(leave)));
    all.push(row("Quit game", act(Action::Open(Panel::Quit))));
    all
}

/// Where one is, how long it has been and when it was saved last.
fn facts(g: &Gate) -> [String; 2] {
    let mut here = g.campaign.title().to_string();
    if let Some(played) = crate::gate::slots::span(g.campaign.played.0 / 1000) {
        here = format!("{here}, played {played}");
    }
    let saved = g.desk.slots.newest().map_or(String::new(), |s| {
        let when = s.since(std::time::SystemTime::now());
        if s.place.is_empty() {
            format!("Last save {when}")
        } else {
            format!("Last save {when}, {}", s.place)
        }
    });
    [here, saved]
}

pub(in crate::gate) fn pause(g: &Gate, p: &mut Paint<'_, '_>) {
    let rows = rows(g);
    let [here, saved] = facts(g);
    p.menu_window(Win::Pause, |p, [x, y, w, h]| {
        let mid = x + w / 2.;
        // A low picture moves everything up and the rows together.
        let [head, rule, first] = if h < 668. {
            [42., 98., 112.]
        } else {
            [74., 142., 171.]
        };
        p.say(
            [x + 40., y + head, w - 80., 52.],
            "Paused",
            title(44., IVORY).center(),
        );
        p.cross_rule([mid, y + rule], 230.);
        // Seven rows fill the room down to the two lines at the foot, fewer
        // stand in its middle.
        let step = ((h - first - 95.) / 7.).floor().min(rows::HIGH);
        let spare = 7usize.saturating_sub(rows.len()) as f32 * step;
        let top = y + first + spare / 2.;
        rows::list(p, Which::Pause, &rows, [mid, top], [480., step]);
        let ink = strong(16., LABEL).center();
        p.say([x + 40., y + h - 60., w - 80., 22.], &here, ink);
        p.say([x + 40., y + h - 38., w - 80., 22.], &saved, ink);
    });
}

/// Opens what closes back to the pause menu.
pub(super) fn visit(g: &mut Gate, h: &Handle, to: Visit) {
    let now = g.ui.wire.now;
    g.ui.windows.close(Win::Pause, now);
    match to {
        Visit::Saves => g.act(h, Action::Open(Panel::Saves)),
        Visit::Settings => g.act(h, Action::Open(Panel::Options)),
        Visit::Help => g.ui.windows.show(Win::Help, 0, now),
    }
    state(g).back = true;
}

/// Opens the pause menu again when what it opened is closed, and takes it away
/// when the game is left.
pub(super) fn watch(g: &mut Gate) {
    let now = g.ui.wire.now;
    if g.startup {
        state(g).back = false;
        g.ui.windows.close(Win::Pause, now);
        return;
    }
    let visited = [Win::Saves, Win::Settings, Win::Help];
    let visited = |g: &Gate| visited.into_iter().any(|w| g.ui.windows.open(w));
    // A key opened it, and the menu would show its empty frame behind it.
    if g.ui.windows.open(Win::Pause) && visited(g) {
        g.ui.windows.close(Win::Pause, now);
        state(g).back = true;
    }
    if !state(g).back || g.panel != Panel::World {
        return;
    }
    // A pinned tooltip in front of such a window does not end the visit.
    let other = g.ui.windows.page().is_some_and(|w| w.large());
    if visited(g) {
        return;
    }
    state(g).back = false;
    // Somebody went elsewhere by a key: he stays there.
    if !other {
        g.ui.windows.show(Win::Pause, 0, now);
    }
}

pub(super) fn press(g: &Gate, s: &mut State, k: Dik, m: Mods) -> Option<Vec<Does>> {
    if Code::of(k) == Some(Code::Esc) {
        return None;
    }
    let rows = rows(g);
    s.mark.on(Which::Pause, 0);
    let fire = s.mark.key(k, m, &rows)?;
    Some(match rows.get(s.mark.at) {
        Some(row) if fire => vec![row.does],
        _ => vec![],
    })
}
