//! Taking back the last batch, for as long as its things are still there.
use super::*;
use inventory::{Bag, Stock};

/// All bags at one moment. Small enough to keep twice.
#[derive(Clone, PartialEq)]
pub(super) struct Kept {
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
    fn restore(self, c: &mut Campaign) {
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
}
impl Last {
    pub fn new(before: Kept, c: &Campaign, done: Vec<Line>, from: Holder, to: Holder) -> Self {
        Self {
            before,
            after: Kept::of(c),
            done,
            from,
            to,
        }
    }
}

impl Campaign {
    /// Put everything back. Nothing changes when a part of it is gone, worn
    /// or would no longer fit.
    fn take_back(&mut self, last: &Last) -> Result<(), &'static str> {
        const GONE: &str = "These things are no longer where they were put.";
        let now = Kept::of(self);
        if now == last.after {
            last.before.clone().restore(self);
            return Ok(());
        }
        if (now.room, now.floor) != (last.after.room, last.after.floor) || last.done.is_empty() {
            return Err(GONE);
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
            return Err("There is no more room where these things came from.");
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
    /// Take the last batch back. It can only be done once.
    pub(in crate::gate) fn undo(&mut self, h: &Handle) -> Result<(), String> {
        let c = self.undone().inspect_err(|e| self.note = e.clone())?;
        self.campaign = c;
        self.shelf.last = None;
        self.settle(h, "Undone.".into());
        Ok(())
    }
}
