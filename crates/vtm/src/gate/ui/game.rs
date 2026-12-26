//! What the kit asks the game, answered from one place. Every part answers from
//! its own file. Nothing here decides anything a second time.
use super::{
    ask::Then,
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
    windows::parts,
};
use crate::gate::{Gate, Item, inventory::Slot, party::Person};

/// The game and what the screen remembers, for reading only.
pub struct Eyes<'a> {
    pub g: &'a Gate,
    pub s: &'a State,
}
impl Game for Eyes<'_> {
    fn worn(&self, who: Person, slot: Slot) -> Option<Key> {
        self.g.items_worn(who, slot)
    }
    fn order(&self, grid: Grid) -> Vec<Key> {
        self.g.items_order(grid)
    }
    fn found(&self, grid: Grid) -> Vec<Key> {
        self.g.items_found(grid)
    }
    fn equipped(&self, grid: Grid, key: Key) -> bool {
        self.g.items_equipped(grid, key)
    }
    fn count(&self, grid: Grid, key: Key) -> u16 {
        self.g.items_count(grid, key)
    }
    fn verdict(&self, load: Load, picked: &Picked, onto: Id) -> Verdict {
        parts::takes(self.g, self.s, load, onto)
            .or_else(|| hand::verdict(self.g, load, picked, onto))
            .or_else(|| self.g.items_verdict(load, picked, onto))
            .unwrap_or_else(|| Verdict::No("That does not go there.".into()))
    }
    fn menu(&self, id: Id, picked: &Picked) -> Option<(String, Vec<Line>)> {
        hand::menu(self.g, self.s, id, picked).or_else(|| self.g.items_menu(id, picked))
    }
    fn tip(&self, id: Id, long: bool) -> Option<Tip> {
        hand::tip(self.g, self.s, id, long).or_else(|| self.g.items_tip(id, long))
    }
    fn load(&self, id: Id) -> Option<Load> {
        match id {
            Id::Act(_) => Some(Load::Old),
            id => bar::load(id).or_else(|| parts::load(self.g, self.s, id)),
        }
    }
    fn item(&self, grid: Grid, key: Key) -> Option<Item> {
        self.g.items_cell(grid, key).map(|c| c.item)
    }
    fn worth(&self, grid: Grid, key: Key, then: &Then, most: u16) -> Vec<String> {
        self.g.trade_asked(grid, key, then, most)
    }
    fn weight(&self, picked: &Picked) -> String {
        self.g.items_weigh(picked)
    }
    fn held(&self, load: Load, picked: &Picked) -> Held {
        let things = self.g.items_held(load, picked);
        things.unwrap_or_else(|| hand::held(self.g, load))
    }
    fn stands(&self, win: Win, page: u8) -> bool {
        older::panel(win, page).is_none()
    }
}
