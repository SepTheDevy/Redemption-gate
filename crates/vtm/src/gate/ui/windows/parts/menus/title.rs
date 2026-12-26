//! The start menu. The marble picture and the logo are drawn as they were, the
//! rows lie on them.
use super::rows::{Mark, Row, Which, row};
use super::*;
use crate::gate::ui::{field::Code, look::hue::*, look::strong};

/// The rows of today, with "Continue" first when there is a save.
pub(super) fn rows(g: &Gate) -> Vec<Row> {
    let mut all = Vec::with_capacity(5);
    let act = |a| Does::Act(a);
    match g.desk.slots.newest() {
        Some(save) if save.slot != 0 || !g.has_save => {
            all.push(row("Continue", deed(Deed::Load(save.slot))));
        }
        _ if g.has_save => all.push(row("Continue", act(Action::Continue))),
        _ => {}
    }
    let new = if g.menu.story {
        Action::Story
    } else {
        Action::New
    };
    all.extend([
        row("New game", act(new)),
        row("Load game", act(Action::Open(Panel::Saves))),
        row("Settings", act(Action::Open(Panel::Options))),
        row("Quit game", act(Action::Open(Panel::Quit))),
    ]);
    all
}
pub(super) fn deed(d: Deed) -> Does {
    Does::Order(Order::Deed(super::super::Deed::Menus(d)))
}

/// Draws the rows where the old ones stood, in the units of the logo above
/// them: one and a half for each of the old picture.
pub(in crate::gate) fn title(g: &Gate, p: &mut Paint<'_, '_>) {
    // A window over the start picture has the screen for itself.
    if p.ui.windows.front().is_some() {
        return;
    }
    let layout = g.layout();
    let (w, h) = layout.pixels;
    let (cx, cy) = layout.center();
    let rows = rows(g);
    let mid = (cx + 302) as f32 * 1.5;
    let top = (cy + 310) as f32 * 1.5 + 10.;
    p.part([0., 0., w as f32, h as f32], layout.scale / 1.5, |p| {
        rows::list(p, Which::Title, &rows, [mid, top], [480., rows::HIGH]);
        let failed = p.ui.screen.windows.menus.failed.clone();
        if !failed.is_empty() {
            let at = top + rows.len() as f32 * rows::HIGH + 10.;
            let line = [mid - 280., at, 560., 60.];
            p.lines(
                [line[0], line[1], line[2]],
                &failed,
                2,
                strong(17., RED).center(),
            );
        }
    });
}

pub(super) fn press(g: &Gate, s: &mut State, k: Dik, m: Mods) -> Option<Vec<Does>> {
    if Code::of(k) == Some(Code::Esc) {
        return Some(vec![Does::Act(Action::Open(Panel::Quit))]);
    }
    let rows = rows(g);
    s.mark.on(Which::Title, 0);
    let fire = Mark::key(&mut s.mark, k, m, &rows)?;
    Some(match rows.get(s.mark.at) {
        Some(row) if fire => vec![row.does],
        _ => vec![],
    })
}
