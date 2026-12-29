//! Who can hold things, and the one rule that moves them.
use super::*;
use ground::Pile;
use inventory::{Bag, Piece, Stock};

/// Everyone and everything that holds items. People are named, never counted:
/// their place in the company changes with the leader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) enum Holder {
    Person(Person),
    Storage,
    /// A pile at this spot of the current level.
    Ground(Pos),
    /// A chest, a body or another place of the current level.
    Site(usize),
    Merchant(prague::Visit),
}
impl From<Person> for Holder {
    fn from(p: Person) -> Self {
        Self::Person(p)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Pick {
    /// So many of a kind, ordinary copies first. A full stack or more means
    /// all of it, including rounds that come out of a gun on the way.
    Kind(Item, u16),
    /// Exactly the rolled copy with this mark.
    Exact(u64),
}

/// One stack or copy that arrived.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Line {
    pub pick: Pick,
    pub item: Item,
    pub n: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Refusal {
    pub pick: Pick,
    pub item: Option<Item>,
    /// How many stayed where they were.
    pub n: u16,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::gate) struct Moved {
    pub done: Vec<Line>,
    pub refused: Vec<Refusal>,
}
impl Moved {
    pub fn picks(&self) -> Vec<Pick> {
        self.done.iter().map(|l| l.pick).collect()
    }
    /// How many of a kind arrived, ordinary and rolled together.
    pub fn count(&self, i: Item) -> u32 {
        let own = self.done.iter().filter(|l| l.item == i);
        own.map(|l| u32::from(l.n)).sum()
    }
    /// Short text for the line at the bottom: what went, then what stayed.
    pub fn note(&self, to: &str) -> String {
        let mut kinds: Vec<Item> = self.done.iter().map(|l| l.item).collect();
        kinds.dedup();
        kinds.sort_by_key(|&i| i as usize);
        kinds.dedup();
        let mut s = match kinds[..] {
            [] => String::new(),
            [i] if self.count(i) == 1 => format!("{to}: {}", i.name()),
            [i] => format!("{to}: {} x{}", i.name(), self.count(i)),
            // Counted as the windows count them: a stack is one item.
            _ => format!("{to}: {} items", self.done.len()),
        };
        if let Some(r) = self.refused.first() {
            if !s.is_empty() {
                s += ".   ";
            }
            s += &r.reason;
            if self.refused.len() > 1 {
                s += &format!(" {} kinds stay behind.", self.refused.len());
            }
        }
        s
    }
}

/// Take a place empty by the same two rules as the buttons: worn things come
/// off with `equip`, the second blade is put away.
pub(super) fn take_off(b: &mut Bag, s: Slot) {
    if let Some(i) = b.get(s) {
        b.equip(i);
    } else if s == Slot::Off && b.dual {
        b.hold_dagger(false);
    }
}

/// Ordinary copies of a kind: all of them, and those nobody wears or holds.
pub(in crate::gate) fn ordinary(b: &Bag, i: Item) -> (u16, u16) {
    let own = b.pieces.0.iter().filter(|p| p.item == i);
    let (all, idle) = (own.clone().count(), own.filter(|p| !p.in_use(b)).count());
    (
        b.count(i).saturating_sub(all as u16),
        b.spare(i).saturating_sub(idle as u16),
    )
}
/// The last ordinary copy goes before any rolled one, even when it is worn.
fn free_ordinary(b: &mut Bag, i: Item) {
    if matches!(ordinary(b, i), (1.., 0)) || b.spare(i) == 0 {
        let_go(b, i);
    }
}
/// The copy in use comes off or is put away.
pub(in crate::gate) fn let_go(b: &mut Bag, i: Item) {
    let off = (i == Item::Dagger && b.dual).then_some(Slot::Off);
    if let Some(s) = off.or(i.slot()).filter(|_| b.in_use(i)) {
        take_off(b, s);
    }
}

/// The rounds of the last gun of a type stay with its old owner, and need
/// room there.
pub(in crate::gate) fn holds_rounds(b: &Bag, i: Item, n: u16) -> bool {
    let Some(gun) = i.gun().filter(|_| n >= b.count(i)) else {
        return true;
    };
    let loaded = u16::from(b.load(gun).total());
    b.count(gun.ammo()).checked_add(loaded).is_some()
}

/// Rolled copies go last, as everywhere else in the game.
fn split(stock: &mut Stock, count: u16, i: Item, n: u16) -> Vec<Piece> {
    let own = stock.0.iter().filter(|p| p.item == i).count();
    let mut rolled = usize::from(n).saturating_sub(usize::from(count).saturating_sub(own));
    let mut out = Vec::new();
    stock.0.retain(|&p| {
        if p.item != i || rolled == 0 {
            return true;
        }
        rolled -= 1;
        out.push(p);
        false
    });
    out
}

impl Campaign {
    pub(in crate::gate) fn bag_of(&self, p: Person) -> Option<&Bag> {
        if p == self.party.lead {
            return Some(&self.bag);
        }
        let m = self.party.others.iter().find(|m| m.person == p)?;
        Some(&m.bag)
    }
    pub(in crate::gate) fn bag_of_mut(&mut self, p: Person) -> Option<&mut Bag> {
        if p == self.party.lead {
            return Some(&mut self.bag);
        }
        let m = self.party.others.iter_mut().find(|m| m.person == p)?;
        Some(&mut m.bag)
    }
    /// The leader first, then the others in their order.
    pub(in crate::gate) fn people(&self) -> Vec<Person> {
        std::iter::once(self.party.lead)
            .chain(self.party.others.iter().map(|m| m.person))
            .collect()
    }
    fn pile(&self, at: Pos) -> Option<&Pile> {
        self.ground.iter().find(|p| p.here(self) && p.at == at)
    }
    /// A pile this close takes what is dropped beside it.
    pub(super) fn pile_near(&self, at: Pos) -> Option<&Pile> {
        let mut near = self.ground.iter().filter(|p| !p.one && p.here(self));
        near.find(|p| distance(p.at, at) < 35.)
    }

    pub(in crate::gate) fn count_in(&self, h: Holder, i: Item) -> u16 {
        match h {
            Holder::Person(p) => self.bag_of(p).map_or(0, |b| b.count(i)),
            Holder::Storage => self.stash[i as usize],
            Holder::Ground(at) => self.pile(at).map_or(0, |p| {
                if p.one {
                    u16::from(p.pieces.0.iter().any(|q| q.item == i))
                } else {
                    p.stacks.iter().find(|s| s.0 == i).map_or(0, |s| s.1)
                }
            }),
            Holder::Site(_) | Holder::Merchant(_) => 0,
        }
    }
    pub(in crate::gate) fn pieces_in(&self, h: Holder) -> &[Piece] {
        match h {
            Holder::Person(p) => self.bag_of(p).map_or(&[], |b| &b.pieces.0),
            Holder::Storage => &self.stored.0,
            Holder::Ground(at) => self.pile(at).map_or(&[], |p| &p.pieces.0),
            Holder::Site(_) | Holder::Merchant(_) => &[],
        }
    }
    pub(in crate::gate) fn exact(&self, h: Holder, mark: u64) -> Option<Piece> {
        self.pieces_in(h).iter().find(|p| p.mark == mark).copied()
    }

    /// How many more of a kind this holder takes. People stop at twice the
    /// weight they carry with ease. Weightless things always fit.
    pub(in crate::gate) fn room_for(&self, h: Holder, i: Item) -> u16 {
        let free = u16::MAX - self.count_in(h, i);
        let Holder::Person(p) = h else { return free };
        let (Some(b), Some(limit)) = (self.bag_of(p), self.capacity_of(p)) else {
            return 0;
        };
        let weight = u32::from(i.weight());
        if weight == 0 {
            return free;
        }
        let left = (2 * limit).saturating_sub(b.weight_tenths() + 1);
        free.min((left / weight).try_into().unwrap_or(u16::MAX))
    }

    fn pull(&mut self, h: Holder, i: Item, n: u16) -> Result<Vec<Piece>, &'static str> {
        match h {
            Holder::Person(p) => {
                let b = self.bag_of_mut(p).ok_or("Nobody there.")?;
                if !holds_rounds(b, i, n) {
                    return Err("Make room for the ammunition first.");
                }
                let mut out = Stock::default();
                for _ in 0..n {
                    free_ordinary(b, i);
                    if !b.move_one(i, &mut out) {
                        return Err("That stack has changed.");
                    }
                }
                Ok(out.0)
            }
            Holder::Storage => {
                let count = &mut self.stash[i as usize];
                let out = split(&mut self.stored, *count, i, n);
                *count = count.checked_sub(n).ok_or("That stack has changed.")?;
                Ok(out)
            }
            Holder::Ground(at) => {
                let k = self
                    .ground
                    .iter()
                    .position(|p| p.here(self) && p.at == at)
                    .ok_or("Nothing lies there.")?;
                let pile = &mut self.ground[k];
                let stack = pile.stacks.iter_mut().find(|s| s.0 == i);
                let stack = stack.ok_or("That stack has changed.")?;
                let out = split(&mut pile.pieces, stack.1, i, n);
                stack.1 = stack.1.checked_sub(n).ok_or("That stack has changed.")?;
                pile.stacks.retain(|s| s.1 > 0);
                Ok(out)
            }
            Holder::Site(_) | Holder::Merchant(_) => Err("Nothing to take there."),
        }
    }

    fn pull_exact(&mut self, h: Holder, piece: Piece) -> Result<Vec<Piece>, &'static str> {
        const GONE: &str = "That item is no longer there.";
        if let Holder::Ground(at) = h
            && let Some(n) = self
                .ground
                .iter()
                .position(|p| p.one && p.at == at && p.here(self))
        {
            let selected = self.ground[n]
                .pieces
                .0
                .iter()
                .find(|p| p.mark == piece.mark)
                .copied()
                .ok_or(GONE)?;
            self.ground.remove(n);
            return Ok(vec![selected]);
        }
        if let Holder::Person(p) = h {
            let b = self.bag_of_mut(p).ok_or("Nobody there.")?;
            if !holds_rounds(b, piece.item, 1) {
                return Err("Make room for the ammunition first.");
            }
            if piece.in_use(b) {
                let_go(b, piece.item);
            }
            let mut out = Stock::default();
            b.send_piece(piece.mark, &mut out)?;
            return Ok(out.0);
        }
        let stock = match h {
            Holder::Storage => &mut self.stored,
            Holder::Ground(at) => {
                let k = self.ground.iter().position(|p| p.here(self) && p.at == at);
                &mut self.ground[k.ok_or(GONE)?].pieces
            }
            _ => return Err(GONE),
        };
        let k = stock.0.iter().position(|p| p.mark == piece.mark);
        let own = stock.0.remove(k.ok_or(GONE)?);
        match h {
            Holder::Storage => self.stash[piece.item as usize] -= 1,
            Holder::Ground(at) => {
                let k = self.ground.iter().position(|p| p.here(self) && p.at == at);
                let stacks = &mut self.ground[k.ok_or(GONE)?].stacks;
                if let Some(s) = stacks.iter_mut().find(|s| s.0 == piece.item) {
                    s.1 -= 1;
                }
                stacks.retain(|s| s.1 > 0);
            }
            _ => (),
        }
        Ok(vec![own])
    }

    fn put(&mut self, h: Holder, i: Item, n: u16, own: Vec<Piece>) -> Result<(), &'static str> {
        let own = own.into_iter().map(|p| Piece { worn: false, ..p });
        match h {
            Holder::Person(p) => {
                let b = self.bag_of_mut(p).ok_or("Nobody there.")?;
                b.add(i, n);
                b.pieces.0.extend(own);
            }
            Holder::Storage => {
                self.stash[i as usize] += n;
                self.stored.0.extend(own);
            }
            Holder::Ground(at) => {
                let near = self.pile_near(at).map(|p| p.at);
                let k = match self
                    .ground
                    .iter()
                    .position(|p| p.here(self) && !p.one && Some(p.at) == near)
                {
                    Some(k) => k,
                    None => {
                        self.ground.push(Pile {
                            room: self.journey.room,
                            floor: self.floor,
                            at: self.free_ground(at),
                            one: false,
                            stacks: vec![],
                            pieces: Default::default(),
                        });
                        self.ground.len() - 1
                    }
                };
                if !self.ground[k].add(i, n) {
                    return Err("That stack is full. Move a few steps away.");
                }
                self.ground[k].pieces.0.extend(own);
            }
            Holder::Site(_) | Holder::Merchant(_) => return Err("Nothing can be put there."),
        }
        Ok(())
    }

    pub(super) fn full(&self, h: Holder) -> String {
        match h {
            Holder::Person(p) => format!("{} cannot carry more.", p.name()),
            Holder::Storage => "No room in storage for that stack.".into(),
            _ => "That stack is full. Move a few steps away.".into(),
        }
    }

    pub(in crate::gate) fn item_of(&self, h: Holder, pick: Pick) -> Option<Item> {
        match pick {
            Pick::Kind(i, _) => Some(i),
            Pick::Exact(m) => self.exact(h, m).map(|p| p.item),
        }
    }

    fn move_kind(
        &mut self,
        (i, n): (Item, u16),
        from: Holder,
        to: Holder,
    ) -> Result<Vec<Line>, &'static str> {
        let own = self.pull(from, i, n)?;
        let plain = n - own.len() as u16;
        let marks: Vec<u64> = own.iter().map(|p| p.mark).collect();
        self.put(to, i, n, own)?;
        let mut done = Vec::new();
        if plain > 0 {
            let pick = Pick::Kind(i, plain);
            done.push(Line {
                pick,
                item: i,
                n: plain,
            });
        }
        done.extend(marks.into_iter().map(|m| Line {
            pick: Pick::Exact(m),
            item: i,
            n: 1,
        }));
        Ok(done)
    }

    /// Move a whole list at once. What does not fit stays where it is and is
    /// named in `refused`. Weight, worn copies, loaded guns and full stacks
    /// are settled here. Where the things may be moved is asked by `Gate`.
    pub(in crate::gate) fn move_items(
        &mut self,
        list: &[Pick],
        from: Holder,
        to: Holder,
    ) -> Result<Moved, String> {
        if let Holder::Ground(at) = from
            && self.trophy_at(at).is_some()
            && (!matches!(list, [Pick::Exact(_)]) || matches!(to, Holder::Ground(_)))
        {
            return Err(ground::KEEP_ONE.into());
        }
        let same = match (from, to) {
            (Holder::Ground(a), Holder::Ground(b)) => {
                a == b || self.pile_near(b).is_some_and(|p| p.at == a)
            }
            _ => from == to,
        };
        if same {
            return Err("It is already there.".into());
        }
        for h in [from, to] {
            if let Holder::Person(p) = h
                && self.bag_of(p).is_none()
            {
                return Err(format!("{} is not with you.", p.name()));
            }
            if matches!(h, Holder::Site(_) | Holder::Merchant(_)) {
                return Err("Nothing can be put there.".into());
            }
        }
        let mut next = self.clone();
        let mut out = Moved::default();
        // A gun gives its rounds back when it leaves. Send guns first, so
        // that a full stack of rounds includes them.
        let mut order: Vec<(Pick, Option<Item>, bool)> = list
            .iter()
            .map(|&pick| {
                let item = self.item_of(from, pick);
                let all = matches!(pick, Pick::Kind(i, n) if n >= self.count_in(from, i));
                (pick, item, all)
            })
            .collect();
        order.sort_by_key(|(_, i, _)| !i.is_some_and(|i| i.gun().is_some()));
        for (pick, item, all) in order {
            let refuse = |n: u16, reason: String| Refusal {
                pick,
                item,
                n,
                reason,
            };
            let mut trial = next.clone();
            let (result, wanted, n) = match (pick, item) {
                (Pick::Kind(_, 0), _) => continue,
                (Pick::Kind(i, n), _) => {
                    let there = next.count_in(from, i);
                    let wanted = if all { there } else { n.min(there) };
                    if wanted == 0 {
                        out.refused
                            .push(refuse(n, "That stack has changed.".into()));
                        continue;
                    }
                    let n = wanted.min(next.room_for(to, i));
                    if n == 0 {
                        out.refused.push(refuse(wanted, next.full(to)));
                        continue;
                    }
                    (trial.move_kind((i, n), from, to), wanted, n)
                }
                (Pick::Exact(m), Some(i)) => {
                    let Some(piece) = next.exact(from, m) else {
                        out.refused
                            .push(refuse(1, "That item is no longer there.".into()));
                        continue;
                    };
                    if next.room_for(to, i) == 0 {
                        out.refused.push(refuse(1, next.full(to)));
                        continue;
                    }
                    let moved = trial
                        .pull_exact(from, piece)
                        .and_then(|own| trial.put(to, i, 1, own));
                    (
                        moved.map(|()| {
                            vec![Line {
                                pick,
                                item: i,
                                n: 1,
                            }]
                        }),
                        1,
                        1,
                    )
                }
                (Pick::Exact(_), None) => {
                    out.refused
                        .push(refuse(1, "That item is no longer there.".into()));
                    continue;
                }
            };
            match result {
                Ok(done) => {
                    next = trial;
                    out.done.extend(done);
                    if n < wanted {
                        out.refused.push(refuse(wanted - n, next.full(to)));
                    }
                }
                Err(reason) => out.refused.push(refuse(wanted, reason.into())),
            }
        }
        next.ground.retain(|p| p.one || !p.stacks.is_empty());
        if !next.bags_valid() {
            return Err("Nothing was moved.".into());
        }
        *self = next;
        Ok(out)
    }

    /// The part of the save check that a transfer can touch.
    pub(in crate::gate) fn bags_valid(&self) -> bool {
        self.bag.valid()
            && self.party.others.iter().all(|m| m.bag.valid())
            && self.stored.valid(|i| self.stash[i as usize], |_| false)
            && self.valid_ground()
            && self.unique_pieces()
    }
}
