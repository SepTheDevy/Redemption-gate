//! Cells and worn places: what the kit asks about things. Every answer comes
//! from `transfer.rs`, nothing here decides who may have what. The windows full
//! of things bring their own lists later and then take over from here.
use super::{
    ask::{Ask, Reply, Then},
    carry::{Load, Verdict},
    gesture::Mods,
    look::Held,
    pick::Picked,
    spot::{Grid, Id, Key},
    tip::Tone,
};
use crate::{
    gate::{
        Gate,
        inventory::Slot,
        party::Person,
        transfer::{self, Halt, Holder, Pick},
    },
    live::Handle,
};

/// What a drop there would mean.
enum Goal {
    Give(Holder),
    Wear(Person, Slot),
}
/// A drop that has to be done now.
#[derive(Clone, Copy)]
pub struct Drop {
    pub load: Load,
    pub onto: Id,
    pub mods: Mods,
    pub count: Option<u16>,
}

/// Whose things a grid shows. Places on the floor and the trader are numbered
/// by the windows that show them.
fn holder(grid: Grid) -> Option<Holder> {
    match grid {
        Grid::Bag(p) | Grid::Worn(p) => Some(Holder::Person(p)),
        Grid::Storage => Some(Holder::Storage),
        Grid::Found(_) | Grid::Goods | Grid::Trader => None,
    }
}
fn known(key: transfer::Key) -> Key {
    match key {
        transfer::Key::Kind(i) => Key::Kind(i),
        transfer::Key::Exact(m) => Key::Exact(m),
    }
}

impl Gate {
    pub(super) fn bag_order(&self, grid: Grid) -> Vec<Key> {
        let all = holder(grid).map(|h| self.campaign.grid(h, transfer::Filter::All, ""));
        let mut all = all.unwrap_or_default();
        if matches!(grid, Grid::Worn(_)) {
            all.retain(|c| c.worn);
        }
        all.iter().map(|c| known(c.key())).collect()
    }
    pub(super) fn bag_count(&self, grid: Grid, key: Key) -> u16 {
        match (holder(grid), key) {
            (Some(h), Key::Kind(i)) => {
                let rolled = self.campaign.pieces_in(h).iter().filter(|p| p.item == i);
                self.campaign.count_in(h, i) - rolled.count() as u16
            }
            (Some(h), Key::Exact(mark)) => self.campaign.exact(h, mark).is_some().into(),
            (None, _) => 0,
        }
    }
    pub(super) fn bag_worn(&self, who: Person, slot: Slot) -> Option<Key> {
        let bag = self.campaign.bag_of(who)?;
        let item = bag.get(slot)?;
        let rolled = bag
            .pieces
            .0
            .iter()
            .find(|p| p.item == item && p.in_use(bag));
        Some(rolled.map_or(Key::Kind(item), |p| Key::Exact(p.mark)))
    }
    fn goal(&self, onto: Id) -> Option<Goal> {
        Some(match onto {
            Id::Cell(grid, _) => Goal::Give(holder(grid)?),
            Id::Face(p) => Goal::Give(Holder::Person(p)),
            Id::World => Goal::Give(Holder::Ground(self.hero().at)),
            Id::Worn(p, slot) => Goal::Wear(p, slot),
            _ => return None,
        })
    }
    /// The selection as the bags name it.
    fn picks(&self, grid: Grid, picked: &Picked, count: Option<u16>) -> Vec<Pick> {
        let one = |&key: &Key| match key {
            Key::Kind(i) => Pick::Kind(i, count.unwrap_or(self.bag_count(grid, key))),
            Key::Exact(mark) => Pick::Exact(mark),
        };
        picked.keys.iter().map(one).collect()
    }
    /// How the selection looks at the pointer.
    pub(super) fn bag_held(&self, grid: Grid, picked: &Picked) -> Held {
        let mut held = Held::default();
        let Some(from) = holder(grid) else {
            return held;
        };
        let list = self.picks(grid, picked, None);
        for (icon, pick) in held.icons.iter_mut().zip(&list) {
            let item = self.campaign.item_of(from, *pick);
            *icon = item.map(|i| (i.icon(), Tone::Common));
        }
        let many = |key: &Key| u32::from(self.bag_count(grid, *key));
        held.count = picked.keys.iter().map(many).sum();
        held
    }
    /// None when it is no business of the bags.
    pub(super) fn bag_verdict(&self, load: Load, picked: &Picked, onto: Id) -> Option<Verdict> {
        let Load::Items(grid) = load else {
            return None;
        };
        let (from, goal) = (holder(grid)?, self.goal(onto)?);
        let (free, yes) = match goal {
            Goal::Give(to) if to == from => (Err("It is already there.".into()), ""),
            Goal::Give(to) => {
                let word = match to {
                    Holder::Person(p) => p.name(),
                    Holder::Storage => "Storage",
                    _ => "Drop it",
                };
                (self.may_move(from, to), word)
            }
            Goal::Wear(p, slot) => {
                let [one] = self.picks(grid, picked, None)[..] else {
                    return Some(Verdict::No("Take one thing at a time.".into()));
                };
                let item = self.campaign.item_of(from, one);
                if !item.is_some_and(|i| transfer::fits(i, slot)) {
                    return Some(Verdict::No("That does not fit there.".into()));
                }
                (self.may_wear(from, item, p), "Wear")
            }
        };
        Some(match free {
            Ok(()) => Verdict::Yes(yes.into()),
            Err(why) => Verdict::No(why.into()),
        })
    }
    /// Carries a drop out. `sure` is the answer to the question about a
    /// favourite on its way to the floor.
    pub(super) fn bag_drop(&mut self, h: &Handle, d: Drop, picked: &Picked, sure: bool) {
        let Load::Items(grid) = d.load else { return };
        let (Some(from), Some(goal)) = (holder(grid), self.goal(d.onto)) else {
            return;
        };
        let list = self.picks(grid, picked, d.count);
        match goal {
            Goal::Give(to) if to == from => {}
            Goal::Give(to) => {
                if let Err(Halt::Ask(text)) = self.transfer_batch(h, &list, from, to, sure) {
                    let then = Then::Drop(d.load, d.onto, d.mods);
                    let ask = Ask::confirm("Drop", &text, "Drop", "Keep", then);
                    self.ui.question(ask);
                }
            }
            Goal::Wear(p, slot) => {
                let [one] = list[..] else { return };
                if let Err(why) = self.wear(h, from, one, p, slot) {
                    self.note = why;
                }
            }
        }
    }
    /// The answer to a question of the bags.
    pub(super) fn bag_reply(&mut self, h: &Handle, then: Then, reply: Reply, picked: &Picked) {
        if let (Then::Drop(load, onto, mods), Reply::Yes) = (then, reply) {
            let count = None;
            let drop = Drop {
                load,
                onto,
                mods,
                count,
            };
            self.bag_drop(h, drop, picked, true);
        }
    }
}
