//! Every way to move, wear, mark, sort and price things, without any drawing.
//! The rules work on a copy of the campaign and commit once, so a batch is
//! either wholly in the save or not there at all. `Gate` asks whether it may
//! be done now, refreshes the figures and writes a single save.
#![allow(dead_code)] // The new windows call this. The old ones keep their own entry points.
use super::*;

mod buy;
mod fitting;
mod holder;
mod jewels;
mod loot;
mod outfits;
mod price;
mod tags;
#[cfg(test)]
pub(super) mod tests;
mod undo;
mod values;
mod view;
mod wear;

#[allow(unused_imports)]
pub(super) use fitting::{Fitting, Tried};
pub(super) use holder::{Holder, Line, Moved, Pick, Refusal, holds_rounds, let_go, ordinary};
#[allow(unused_imports)]
pub(super) use jewels::refuses;
#[allow(unused_imports)]
pub(super) use loot::Place;
#[allow(unused_imports)]
pub(super) use outfits::{Lack, NUMERALS, OUTFITS, Outfit, Part, Spot, Wardrobe};
#[allow(unused_imports)]
pub(super) use price::{Price, Sale, Sold, of_piece, pay, plain};
pub(super) use tags::{Key, Tags};
pub(super) use undo::Kept;
use undo::Last;
#[allow(unused_imports)]
pub(super) use view::{Cell, Filter, Sort, sort};
#[allow(unused_imports)]
pub(super) use wear::{Choice, FIGURES, Figures, fits, numbers, plain_attack};

/// How far the company reaches for things on the floor.
pub(super) const REACH: f32 = 8. * METRE;
/// A way round a corner is fine, a walk to the next room is not.
const DETOUR: f32 = 2.;
const AWAY: &str = "Items can only be taken out in a haven.";
pub(super) const WORN: &str = "Equipped items are not for sale.";

/// What the windows keep between two frames. A new level starts empty.
#[derive(Default)]
pub(super) struct Shelf {
    /// Sold since the shop was opened.
    sold: Vec<Sold>,
    /// So many rows at the end of it are the last sale, which Ctrl+Z means.
    batch: usize,
    last: Option<Last>,
    /// Places the player has looked into on this level.
    opened: Vec<usize>,
    /// The trophy being shown and the choices already offered on this map.
    pub trophy: Option<Pos>,
    pub offered: Vec<u64>,
    /// Another member is in front for one moment and saves afterwards.
    pub lent: bool,
    #[cfg(test)]
    pub saves: u32,
}
impl Shelf {
    /// The merchant keeps nothing for later.
    pub fn close_shop(&mut self) {
        self.sold.clear();
        self.batch = 0;
        if self.last.as_ref().is_some_and(Last::at_the_counter) {
            self.last = None;
        }
    }
}

/// Why a batch did not start.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Halt {
    No(String),
    /// Ask the player this, then call again with `sure`.
    Ask(String),
}
impl From<String> for Halt {
    fn from(why: String) -> Halt {
        Halt::No(why)
    }
}

impl Campaign {
    /// Rooms where the company has its chests.
    pub(super) fn at_haven(&self) -> bool {
        use prague::Room::*;
        matches!(
            self.journey.room,
            Refuge | Recovery | Convent | Place(17 | 55 | 65 | 84 | 112)
        )
    }
}

impl Gate {
    pub(super) fn fighting(&self) -> bool {
        self.phase != Phase::Explore
    }
    /// Nothing else is going on that a transfer could disturb.
    pub(super) fn may_move_now(&self) -> Result<(), String> {
        if self.fighting() {
            Err("Not during a fight.".into())
        } else if self.startup || self.reload.is_some() || !self.ready() {
            Err("Wait a moment.".into())
        } else {
            Ok(())
        }
    }
    /// Close enough to reach down, by a way that can be walked.
    pub(super) fn within_reach(&self, at: Pos) -> bool {
        if self.shelf.trophy == Some(at) && self.campaign.trophy_at(at).is_some() {
            return true;
        }
        let here = self.hero().at;
        if distance(here, at) > REACH {
            return false;
        }
        distance(here, at) < 1. || self.way_to(&self.map.tree(here), self.map.locate(at).0)
    }
    fn way_to(&self, tree: &nav::Tree, cell: usize) -> bool {
        let cost = tree.cost.get(cell).copied().unwrap_or(u32::MAX);
        cost != u32::MAX && cost as f32 <= REACH * DETOUR
    }
    /// Ask before offering a button. The answer is what the player reads.
    pub(super) fn may_move(&self, from: Holder, to: Holder) -> Result<(), String> {
        use Holder::{Ground, Merchant, Site, Storage};
        let ground = |h: Holder| matches!(h, Ground(_) | Site(_));
        if self.fighting() {
            // The leader may let go of one thing, as before.
            let lead = from == Holder::Person(self.campaign.party.lead);
            let here = matches!(to, Ground(at) if distance(at, self.hero().at) < 1.);
            return if !(lead && here) {
                Err("Not during a fight.".into())
            } else if self.can_drop() {
                Ok(())
            } else {
                Err("Wait for a free action.".into())
            };
        }
        self.may_move_now()?;
        let hands = ground(from) || ground(to) || from == Storage || to == Storage;
        if hands && !self.can_drop() {
            return Err("Wait for a free action.".into());
        }
        if from == Storage && !self.campaign.at_haven() {
            return Err(AWAY.into());
        }
        for h in [from, to] {
            if let Ground(at) = h
                && !self.within_reach(at)
            {
                return Err("That is too far away.".into());
            }
        }
        match (from, to) {
            (_, Site(_) | Merchant(_)) | (Site(_) | Merchant(_), _) => {
                Err("Nothing can be put there.".into())
            }
            _ => Ok(()),
        }
    }

    /// Move a list in one go: one check, one refresh, one line of text and
    /// one save. Only a favourite on its way to the floor needs `sure`.
    pub(super) fn transfer_batch(
        &mut self,
        h: &Handle,
        list: &[Pick],
        from: Holder,
        to: Holder,
        sure: bool,
    ) -> Result<Moved, Halt> {
        if !self.fighting() && self.walk.is_some() {
            self.stop_player(h);
        }
        let moved = self.batch(h, list, from, to, sure);
        if let Err(Halt::No(why)) = &moved {
            self.note = why.clone();
        }
        moved
    }
    fn batch(
        &mut self,
        h: &Handle,
        list: &[Pick],
        from: Holder,
        to: Holder,
        sure: bool,
    ) -> Result<Moved, Halt> {
        self.may_move(from, to).map_err(Halt::No)?;
        if self.fighting() && list.len() != 1 {
            return Err(Halt::No("Only one stack at a time in a fight.".into()));
        }
        if matches!(to, Holder::Ground(_)) && !sure {
            self.ask_first(list, from)?;
        }
        let before = Kept::of(&self.campaign);
        let moved = self.campaign.move_items(list, from, to).map_err(Halt::No)?;
        if moved.done.is_empty() {
            self.note = moved.note("");
            return Ok(moved);
        }
        let to = self.campaign.settled(to);
        let place = match (from, to) {
            (_, Holder::Person(p)) => p.name(),
            (_, Holder::Storage) => "Storage",
            _ => "Dropped",
        };
        if matches!(from, Holder::Ground(_)) || matches!(to, Holder::Ground(_)) {
            self.spend_action();
        }
        self.shelf.last = (!self.fighting())
            .then(|| Last::new(before, &self.campaign, moved.done.clone(), from, to));
        self.settle(h, moved.note(place));
        Ok(moved)
    }
    fn ask_first(&self, list: &[Pick], from: Holder) -> Result<(), Halt> {
        let mut dear = list.iter().filter(|&&p| self.campaign.dear(from, p));
        let Some(&first) = dear.next() else {
            return Ok(());
        };
        let name = self.campaign.item_of(from, first).map_or("", Item::name);
        Err(Halt::Ask(match dear.count() {
            0 => format!("{name} is a favourite. Drop it?"),
            n => format!("{} of these are favourites. Drop them?", n + 1),
        }))
    }
    /// Bending down takes the action where actions are counted.
    fn spend_action(&mut self) {
        self.units[HERO].acted = self.phase == Phase::Player || self.rules.stepping;
        self.armed = None;
        self.aim = None;
    }

    /// Everything that follows a change of the bags, once: figures and looks
    /// of the whole company, piles on the floor, the line of text, the save.
    /// In a fight only the leader changes, and the figures of the others hold
    /// what the round gave them.
    fn settle(&mut self, h: &Handle, text: String) {
        self.refresh(h);
        if !self.fighting() {
            for i in 1..self.team().min(self.units.len()) {
                self.redress(h, i);
            }
        }
        self.lay_piles();
        self.hud.details = None;
        self.hud.clear_hover();
        self.message(text);
        self.save(false);
    }
    /// The clickable heaps follow the piles of the save.
    pub(super) fn lay_piles(&mut self) {
        let dropped = |s: &Site| s.kind == SiteKind::Dropped && !s.used;
        let piles: Vec<ground::Pile> = {
            let c = &self.campaign;
            c.ground.iter().filter(|p| p.here(c)).cloned().collect()
        };
        for (i, s) in self.sites.iter_mut().enumerate() {
            if !dropped(s) {
                continue;
            }
            match piles.iter().find(|p| p.at == s.at) {
                Some(p) => s.loot = p.contents(),
                None => {
                    s.loot.clear();
                    s.used = true;
                    if self.panel == Panel::Loot(i) {
                        self.panel = Panel::World;
                    }
                }
            }
        }
        for p in &piles {
            if self.sites.iter().any(|s| dropped(s) && s.at == p.at) {
                continue;
            }
            let site = p.site(self.map.locate(p.at).0);
            let free = |s: &&mut Site| s.kind == SiteKind::Dropped && s.used;
            match self.sites.iter_mut().find(free) {
                Some(s) => *s = site,
                None => self.sites.push(site),
            }
        }
    }

    /// Runs inside every save of the game, before the picture is taken.
    pub(super) fn shelve(&mut self) {
        self.campaign.number_goods();
        #[cfg(test)]
        {
            self.shelf.saves += 1;
        }
    }
}

impl Campaign {
    /// This pick would take a favourite with it.
    fn dear(&self, from: Holder, pick: Pick) -> bool {
        let Pick::Kind(i, n) = pick else {
            return self.tags.favourite(pick.into());
        };
        let own = self.pieces_in(from).iter().filter(|p| p.item == i);
        let plain = self
            .count_in(from, i)
            .saturating_sub(own.clone().count() as u16);
        self.tags.favourite(Key::Kind(i)) && plain > 0
            || n > plain
                && own
                    .map(|p| Key::Exact(p.mark))
                    .any(|k| self.tags.favourite(k))
    }
    /// Things dropped beside a pile lie on that pile.
    fn settled(&self, h: Holder) -> Holder {
        match h {
            Holder::Ground(at) => Holder::Ground(self.pile_near(at).map_or(at, |p| p.at)),
            _ => h,
        }
    }
}
