//! The start menu, the pause, the questions on leaving, a defeat and the end of
//! a chapter.
use super::*;
use crate::{gate::Action, gate::Phase, gate::lighting};

mod ask;
mod end;
mod pause;
mod rows;
mod title;

pub(in crate::gate) use ask::{asks, holds, question};
pub(in crate::gate) use end::{end, ends};
pub(in crate::gate) use pause::pause;
pub(in crate::gate) use title::title;

/// Whether this window has taken over from the old one.
pub const READY: bool = true;

/// Whether the title here stands in for the old rows.
pub(in crate::gate) fn titled(g: &Gate) -> bool {
    g.backdrop() == Some(Behind::Title)
}

/// What it remembers between two pictures.
#[derive(Default)]
pub struct State {
    mark: rows::Mark,
    /// The pause menu opened something that closes back to it.
    back: bool,
    ask: ask::State,
    end: end::State,
    /// Why "Continue" did not work.
    failed: String,
}

/// What it does itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Something of the pause menu that returns to it.
    Visit(Visit),
    /// Loads this save.
    Load(usize),
    /// Goes on after a chapter.
    Stay,
    /// Dismiss the results before setting the route out of the crypt.
    ReturnToPrague,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Visit {
    Saves,
    Settings,
    Help,
}
pub(in crate::gate) fn run(g: &mut Gate, h: &Handle, d: Deed) {
    state(g).failed.clear();
    match d {
        Deed::Visit(to) => pause::visit(g, h, to),
        Deed::Load(slot) => match g.load_slot(slot) {
            Ok(()) => {}
            Err(e) => g.ui.screen.windows.menus.failed = e,
        },
        Deed::Stay => end::stay(g),
        Deed::ReturnToPrague => {
            end::stay(g);
            g.act(h, Action::Route);
        }
    }
}

fn state(g: &mut Gate) -> &mut State {
    &mut g.ui.screen.windows.menus
}

pub struct Own;
impl Page for Own {
    fn touch(&self, g: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
        let s = &mut s.windows.menus;
        match (t.kind, rows::index(t.id)) {
            (Kind::Click(1), Some(n)) => {
                let rows = rows_of(g, s);
                let Some(row) = rows.get(n).filter(|r| r.off.is_none()) else {
                    return vec![];
                };
                s.mark.at = n;
                vec![row.does]
            }
            _ => vec![],
        }
    }
    fn tip(&self, g: &Gate, s: &view::State, id: Id, _long: bool) -> Option<Tip> {
        let s = &s.windows.menus;
        // Which save a row loads.
        if let Some(row) = rows::index(id).and_then(|n| rows_of(g, s).into_iter().nth(n)) {
            return match row.does {
                Does::Order(Order::Deed(super::Deed::Menus(Deed::Load(slot)))) => {
                    let save = g.desk.slots.get(slot).filter(|_| row.off.is_none())?;
                    Some(super::saves::told(save, std::time::SystemTime::now()))
                }
                _ => None,
            };
        }
        end::tip(g, s, id)
    }
    fn press(&self, g: &Gate, s: &mut view::State, k: Dik, m: Mods) -> Option<Vec<Does>> {
        let s = &mut s.windows.menus;
        match s.mark.which {
            rows::Which::Title => title::press(g, s, k, m),
            rows::Which::Pause => pause::press(g, s, k, m),
            rows::Which::End => end::press(g, s, k, m),
        }
    }
    fn watch(&self, g: &mut Gate, _: &Handle) {
        ask::watch(g);
        pause::watch(g);
        end::watch(g);
    }
    fn called(&self, g: &mut Gate, old: Panel) {
        if old == Panel::Victory {
            state(g).end.won();
        } else {
            // A pause opened anew starts on its first row. One that comes back
            // from an old window keeps the mark.
            let s = state(g);
            if !s.back {
                s.mark = rows::Mark::default();
            }
            s.back = false;
        }
    }
    fn reply(&self, g: &mut Gate, h: &Handle, n: u16, reply: &Reply) {
        ask::reply(g, h, n, reply);
    }
}

/// The rows of the menu that was drawn last.
/// Script readout must use the menu currently painted. The same row IDs
/// serve the title, pause, defeat and chapter-end screens.
pub(in crate::gate) fn displayed_row(g: &Gate, id: Id) -> Option<Does> {
    let n = rows::index(id)?;
    let menu = &g.ui.screen.windows.menus;
    let r = rows_of(g, menu).into_iter().nth(n)?;
    Some(if r.off.is_none() {
        r.does
    } else {
        Does::Act(Action::Block)
    })
}

fn rows_of(g: &Gate, s: &State) -> Vec<rows::Row> {
    match s.mark.which {
        rows::Which::Title => title::rows(g),
        rows::Which::Pause => pause::rows(g),
        rows::Which::End => end::rows(g, &s.end),
    }
}
