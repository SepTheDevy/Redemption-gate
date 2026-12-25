//! What the kit asks the game, answered from one place. Every part answers from
//! its own file. Nothing here decides anything a second time.
use super::{
    carry::{Load, Verdict},
    flow::Game,
    look::Held,
    menu::Line,
    older,
    pick::Picked,
    screen::hand,
    spot::{Grid, Id, Key},
    tip::Tip,
    view::{State, bar},
    window::Win,
};
use crate::gate::{Gate, inventory::Slot, party::Person};

/// The game and what the screen remembers, for reading only.
pub struct Eyes<'a> {
    pub g: &'a Gate,
    pub s: &'a State,
}
impl Game for Eyes<'_> {
    fn worn(&self, who: Person, slot: Slot) -> Option<Key> {
        self.g.bag_worn(who, slot)
    }
    fn order(&self, grid: Grid) -> Vec<Key> {
        self.g.bag_order(grid)
    }
    fn count(&self, grid: Grid, key: Key) -> u16 {
        self.g.bag_count(grid, key)
    }
    fn verdict(&self, load: Load, picked: &Picked, onto: Id) -> Verdict {
        hand::verdict(self.g, load, picked, onto)
            .or_else(|| self.g.bag_verdict(load, picked, onto))
            .unwrap_or_else(|| Verdict::No("That does not go there.".into()))
    }
    fn menu(&self, id: Id, _picked: &Picked) -> Option<(String, Vec<Line>)> {
        hand::menu(self.g, self.s, id)
    }
    fn tip(&self, id: Id, long: bool) -> Option<Tip> {
        hand::tip(self.g, self.s, id, long)
    }
    fn load(&self, id: Id) -> Option<Load> {
        match id {
            Id::Act(_) => Some(Load::Old),
            id => bar::load(id),
        }
    }
    fn held(&self, load: Load, picked: &Picked) -> Held {
        match load {
            Load::Items(grid) => self.g.bag_held(grid, picked),
            load => hand::held(self.g, load),
        }
    }
    fn stands(&self, win: Win, page: u8) -> bool {
        older::panel(win, page).is_none()
    }
}
