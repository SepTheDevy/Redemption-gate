//! Taking back the last batch, for as long as its things are still there.
use super::*;
use inventory::{Bag, Stock};

/// All bags at one moment. Small enough to keep twice.
#[derive(Clone, PartialEq)]
pub(in crate::gate) struct Kept {
    room: prague::Room,
    floor: u8,
    bags: Vec<(Person, Bag)>,
    stash: Vec<u16>,
    stored: Stock,
    ground: Vec<ground::Pile>,
}
impl Kept {
    pub fn of(c: &Campaign) -> Self {
        let own = |p: Person| c.bag_of(p).map(|b| (p, b.clone()));
        let mut bags: Vec<_> = c.people().into_iter().filter_map(own).collect();
        // The order of the company may change in between.
        bags.sort_by_key(|b| b.0 as u8);
        Self {
            room: c.journey.room,
            floor: c.floor,
            bags,
            stash: c.stash.to_vec(),
            stored: c.stored.clone(),
            ground: c.ground.clone(),
        }
    }
    /// Whether these are still the things of the company, without a copy.
    pub fn same(&self, c: &Campaign) -> bool {
        let bag = |b: &(Person, Bag)| c.bag_of(b.0) == Some(&b.1);
        (self.room, self.floor) == (c.journey.room, c.floor)
            && self.bags.len() == c.people().len()
            && self.bags.iter().all(bag)
            && self.stash[..] == c.stash[..]
            && self.stored == c.stored
            && self.ground == c.ground
    }
    pub fn restore(self, c: &mut Campaign) {
        for (p, bag) in self.bags {
            if let Some(b) = c.bag_of_mut(p) {
                *b = bag;
            }
        }
        for (a, b) in c.stash.iter_mut().zip(self.stash) {
            *a = b;
        }
        c.stored = self.stored;
        c.ground = self.ground;
    }
}

pub(super) struct Last {
    before: Kept,
    after: Kept,
    done: Vec<Line>,
    from: Holder,
    to: Holder,
    bought: Option<Box<Counter>>,
}
/// What a purchase changes besides the bags. The next rolled copy of a shop
/// stays the same, so nobody can buy and undo until a better one comes.
struct Counter {
    shop: prague::Visit,
    deals: inventory::rewards::Ledger,
    city: chronicle::Return,
}
impl Last {
    pub fn new(before: Kept, c: &Campaign, done: Vec<Line>, from: Holder, to: Holder) -> Self {
        Self {
            before,
            after: Kept::of(c),
            done,
            from,
            to,
            bought: None,
        }
    }
    /// A purchase. It can be taken back in the same shop for as long as nothing
    /// else has changed.
    pub fn bought(
        before: &Campaign,
        shop: prague::Visit,
        c: &Campaign,
        done: Vec<Line>,
        to: Person,
    ) -> Self {
        let to = Holder::Person(to);
        let counter = Counter {
            shop,
            deals: before.armoury.clone(),
            city: before.journey.story.city.clone(),
        };
        Self {
            bought: Some(Box::new(counter)),
            ..Self::new(Kept::of(before), c, done, to, to)
        }
    }
    pub fn at_the_counter(&self) -> bool {
        self.bought.is_some()
    }
}

impl Campaign {
    /// Put everything back. Nothing changes when a part of it is gone, worn
    /// or would no longer fit.
    fn take_back(&mut self, last: &Last) -> Result<(), &'static str> {
        const GONE: &str = "These items are no longer where they were put.";
        // A trophy is a decision, not a transfer between two containers.
        // This covers drag, wear, send to a companion and direct pickup.
        if let Holder::Ground(at) = last.from
            && last
                .before
                .ground
                .iter()
                .any(|p| p.one && p.at == at && p.here(self))
        {
            return Err(ground::KEEP_ONE);
        }
        let now = Kept::of(self);
        if now == last.after {
            last.before.clone().restore(self);
            if let Some(b) = &last.bought {
                self.armoury = b.deals.clone();
                self.journey.story.city = b.city.clone();
            }
            return Ok(());
        }
        if (now.room, now.floor) != (last.after.room, last.after.floor) || last.done.is_empty() {
            return Err(GONE);
        }
        if last.at_the_counter() {
            return Err("Your bags have changed since you bought this.");
        }
        let cells = self.cells(last.to);
        let there = |l: &Line| {
            cells.iter().any(|c| match (l.pick, c.pick) {
                (Pick::Exact(a), Pick::Exact(b)) => a == b && !c.worn,
                (Pick::Kind(i, n), Pick::Kind(k, m)) => {
                    i == k && m.saturating_sub(u16::from(c.worn)) >= n
                }
                _ => false,
            })
        };
        if !last.done.iter().all(there) {
            return Err(GONE);
        }
        let picks: Vec<Pick> = last.done.iter().map(|l| l.pick).collect();
        let mut next = self.clone();
        let back = next.move_items(&picks, last.to, last.from);
        if !back.is_ok_and(|m| m.refused.is_empty()) {
            return Err("There is no more room where these items came from.");
        }
        *self = next;
        Ok(())
    }
}

impl Gate {
    /// The button is shown while this is true.
    pub(in crate::gate) fn can_undo(&self) -> bool {
        self.undone().is_ok()
    }
    fn undone(&self) -> Result<Campaign, String> {
        let last = self.shelf.last.as_ref().ok_or("Nothing to undo.")?;
        self.may_move_now()?;
        if last
            .bought
            .as_ref()
            .is_some_and(|b| self.story.shop != Some(b.shop))
        {
            return Err("Nothing to undo.".into());
        }
        for h in [last.from, last.to] {
            if let Holder::Ground(at) = h
                && !self.within_reach(at)
            {
                return Err("That is too far away.".into());
            }
        }
        let mut c = self.campaign.clone();
        c.take_back(last)?;
        c.bags_valid()
            .then_some(c)
            .ok_or_else(|| "Nothing to undo.".into())
    }
    /// The last batch began with these: something was taken off for it.
    pub(in crate::gate) fn began_with(&mut self, before: Kept) {
        if let Some(last) = &mut self.shelf.last {
            last.before = before;
        }
    }
    /// Take the last batch back. It can only be done once. At the merchant's a
    /// sale is one too, for the coins it brought.
    pub(in crate::gate) fn undo(&mut self, h: &Handle) -> Result<(), String> {
        if self.shelf.last.is_none()
            && let Some(rows) = self.last_sale()
        {
            return self.buy_back_some(h, &rows, None).map(drop);
        }
        let c = self.undone().inspect_err(|e| self.note = e.clone())?;
        self.campaign = c;
        self.shelf.last = None;
        self.settle(h, "Undone.".into());
        Ok(())
    }
}
