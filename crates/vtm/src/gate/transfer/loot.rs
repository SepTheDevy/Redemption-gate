//! Everything lying about within reach, as one list, and taking from all of
//! it at once. A closed chest has to be opened first, a sealed one stays shut.
use super::*;
use crate::gate::ui::sounds::{Sound as Heard, Stuff};

/// One chest, pile or single thing on the floor.
#[derive(Clone, Debug)]
pub(in crate::gate) struct Place {
    pub from: Holder,
    /// The heading above its things.
    pub name: &'static str,
    pub goods: Vec<Cell>,
    /// Still shut. Walking up to it with `use_site` opens it.
    pub closed: bool,
}

impl Shelf {
    /// Called when the player looks into a place.
    pub fn open(&mut self, site: usize) {
        if !self.opened.contains(&site) {
            self.opened.push(site);
        }
    }
}

impl Campaign {
    /// Write down that a stack is gone, so that it never comes back. The old
    /// window and the new one share this.
    pub(in crate::gate) fn note_looted(&mut self, id: Option<&str>, key: usize, i: Item) {
        match id {
            Some(id) => self.search(id, i),
            None => self.level_mut().taken.push((key, i)),
        }
    }
    /// After the last stack of this visit: half taken, or empty for good.
    pub(in crate::gate) fn note_visit(&mut self, id: Option<&str>, key: usize, left: &[Item]) {
        if let Some(id) = id {
            let partial = &mut self.armoury.partial;
            // A chest with nothing but its relic left counts as emptied. The
            // relic is found again without this, and old stacks stay gone.
            if left.iter().all(|i| i.relic()) {
                partial.retain(|p| p != id);
            } else if !partial.iter().any(|p| p == id) {
                partial.push(id.to_owned());
            }
        } else if left.is_empty() {
            let level = self.level_mut();
            level.taken.retain(|(k, _)| *k != key);
            level.opened.push(key);
        }
    }

    /// Coins are of use only in the purse, and the purse is the leader's.
    /// Everything else goes where it was sent.
    fn lands(&self, to: Holder, i: Item) -> Holder {
        match i {
            Item::Silver | Item::Gold => Holder::Person(self.party.lead),
            _ => to,
        }
    }
    /// What was found goes to one holder, rolled the same as ever. Into the
    /// storage it passes through the hands of the leader.
    fn receive_at(&mut self, to: Holder, source: &str, i: Item, n: u16) -> Vec<Line> {
        if let Holder::Person(p) = to {
            return self.receive_for(p, source, i, n);
        }
        let lead = self.party.lead;
        let lines = self.receive_for(lead, source, i, n);
        let picks: Vec<Pick> = lines.iter().map(|l| l.pick).collect();
        match self.move_items(&picks, Holder::Person(lead), to) {
            Ok(moved) if moved.refused.is_empty() => moved.done,
            // Never lost: at worst it stays with the leader.
            _ => lines,
        }
    }
    fn receive_for(&mut self, p: Person, source: &str, i: Item, n: u16) -> Vec<Line> {
        let Some(k) = self.party.index(p) else {
            return Vec::new();
        };
        self.swap_sheet(k);
        let old = self.bag.pieces.0.len();
        self.receive(source, i, n);
        let marks: Vec<u64> = self.bag.pieces.0[old..].iter().map(|p| p.mark).collect();
        self.swap_sheet(k);
        let plain = n - marks.len() as u16;
        let kind = (plain > 0).then_some(Line {
            pick: Pick::Kind(i, plain),
            item: i,
            n: plain,
        });
        let own = marks.into_iter().map(|m| Line {
            pick: Pick::Exact(m),
            item: i,
            n: 1,
        });
        kind.into_iter().chain(own).collect()
    }
}

impl Gate {
    fn shut(&self, k: usize) -> bool {
        let s = &self.sites[k];
        let id = self.map.pickups.get(&s.key).map(|p| &p.id);
        let half = id.is_some_and(|id| self.campaign.armoury.partial.contains(id));
        s.container && !half && !self.shelf.opened.contains(&k)
    }
    /// A place with things in it that nothing keeps shut. Papers are read,
    /// not taken.
    fn lootable(&self, k: usize) -> bool {
        self.sites.get(k).is_some_and(|s| {
            let paper = self.map.pickups.get(&s.key);
            s.kind == SiteKind::Loot
                && !s.loot.is_empty()
                && self.available(s)
                && !self.map.control_links.contains_key(&k)
                && !paper.is_some_and(|p| p.document.is_some())
        })
    }

    /// Everything within reach, the nearest first, with one heading each. In
    /// a fight it can be looked at, and `may_move_now` says no to taking.
    pub(in crate::gate) fn loot_places(&self) -> Vec<Place> {
        if let Some(at) = self.shelf.trophy {
            return self
                .campaign
                .trophy_at(at)
                .map(|p| {
                    let from = Holder::Ground(at);
                    Place {
                        from,
                        name: p.name(),
                        goods: self.campaign.cells(from),
                        closed: false,
                    }
                })
                .into_iter()
                .collect();
        }
        let here = self.hero().at;
        let tree = self.map.tree(here);
        let near = |at: Pos, cell: usize| {
            let far = distance(here, at);
            far < 1. || far <= REACH && self.way_to(&tree, cell)
        };
        let mut out = Vec::new();
        for (k, s) in self.sites.iter().enumerate() {
            if !self.lootable(k) || !near(s.at, s.cell) {
                continue;
            }
            let closed = self.shut(k);
            let goods = if closed { &[][..] } else { &s.loot };
            let cell = |&(i, n): &(Item, u16)| self.campaign.cell(Pick::Kind(i, n), i, None, false);
            out.push((
                distance(here, s.at),
                Place {
                    from: Holder::Site(k),
                    name: s.name,
                    goods: goods.iter().map(cell).collect(),
                    closed,
                },
            ));
        }
        for p in self
            .campaign
            .ground
            .iter()
            .filter(|p| p.here(&self.campaign))
        {
            if !near(p.at, self.map.locate(p.at).0) {
                continue;
            }
            let from = Holder::Ground(p.at);
            out.push((
                distance(here, p.at),
                Place {
                    from,
                    name: p.name(),
                    goods: self.campaign.cells(from),
                    closed: false,
                },
            ));
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.into_iter().map(|p| p.1).collect()
    }

    /// Take from several places at once: one check of the weight, one line of
    /// text, one save. A stack in a chest goes as a whole or stays.
    pub(in crate::gate) fn take(
        &mut self,
        h: &Handle,
        list: &[(Holder, Pick)],
        to: impl Into<Holder>,
    ) -> Result<Moved, String> {
        if !self.fighting() && self.walk.is_some() {
            self.stop_player(h);
        }
        let moved = self.gather(h, list, to.into());
        moved.inspect_err(|e| self.note = e.clone())
    }
    /// All of it, for the button that says so.
    pub(in crate::gate) fn take_all(
        &mut self,
        h: &Handle,
        to: impl Into<Holder>,
    ) -> Result<Moved, String> {
        let (one, rest): (Vec<_>, Vec<_>) =
            (self.loot_places().into_iter()).partition(|p| self.keeps_one(p.from));
        let all = rest
            .iter()
            .flat_map(|p| p.goods.iter().map(|c| (p.from, c.pick)));
        let list: Vec<_> = all.collect();
        if list.is_empty() && !one.is_empty() {
            self.note = ground::KEEP_ONE.into();
            return Err(self.note.clone());
        }
        self.take(h, &list, to)
    }
    /// The reward of a boss: one piece of it goes with the hero, so it is
    /// never part of everything.
    pub(in crate::gate) fn keeps_one(&self, from: Holder) -> bool {
        matches!(from, Holder::Ground(at) if self.campaign.trophy_at(at).is_some())
    }
    /// The leader has walked up to a single thing: it is picked up at once.
    /// What cannot be carried stays, and the window says why.
    pub(in crate::gate) fn pick_up(&mut self, h: &Handle, k: usize) {
        if !self.lootable(k) {
            return self.take_loot(h, None);
        }
        let all: Vec<_> = (self.sites[k].loot.iter())
            .map(|&(i, n)| (Holder::Site(k), Pick::Kind(i, n)))
            .collect();
        let to = match self.settings.taste.to_storage {
            true => Holder::Storage,
            false => self.campaign.party.lead.into(),
        };
        match self.take(h, &all, to).map(|moved| moved.done) {
            Ok(done) if !done.is_empty() => {
                self.hear(Heard::Pick(Stuff::of(done[0].item)));
                // Some of it may have stayed.
                self.answer_no();
            }
            _ => self.hear_no(),
        }
    }
    fn gather(&mut self, h: &Handle, list: &[(Holder, Pick)], to: Holder) -> Result<Moved, String> {
        self.may_move_now()?;
        if !self.can_drop() {
            return Err("Wait for a free action.".into());
        }
        let name = match to {
            Holder::Person(p) if self.campaign.bag_of(p).is_none() => {
                return Err(format!("{} is not with you.", p.name()));
            }
            Holder::Person(p) => p.name(),
            _ => "Storage",
        };
        let places = self.loot_places();
        let mut froms: Vec<Holder> = Vec::new();
        for (from, _) in list {
            if !froms.contains(from) {
                froms.push(*from);
            }
        }
        for from in &froms {
            let place = places.iter().find(|p| p.from == *from);
            if place.ok_or("Not everything is in reach.")?.closed {
                return Err("Open it first.".into());
            }
        }
        let mut next = self.campaign.clone();
        let mut out = Moved::default();
        let mut visited: Vec<(usize, Vec<Item>)> = Vec::new();
        for &from in &froms {
            let mine = list.iter().filter(|l| l.0 == from).map(|l| l.1);
            let picks: Vec<Pick> = mine.collect();
            let Holder::Site(k) = from else {
                let purse = |p: &Pick| {
                    let item = self.campaign.item_of(from, *p);
                    item.map_or(to, |i| next.lands(to, i)) != to
                };
                let (coins, rest): (Vec<Pick>, Vec<Pick>) = picks.iter().partition(|p| purse(p));
                let lead = Holder::Person(next.party.lead);
                for (picks, to) in [(rest, to), (coins, lead)] {
                    if !picks.is_empty() {
                        let part = next.move_items(&picks, from, to)?;
                        out.done.extend(part.done);
                        out.refused.extend(part.refused);
                    }
                }
                continue;
            };
            let gone = self.empty_out(&mut next, k, &picks, to, &mut out);
            if !gone.is_empty() {
                visited.push((k, gone));
            }
        }
        if out.done.is_empty() {
            self.note = out.note("");
            return Ok(out);
        }
        next.one_purse();
        if !next.bags_valid() {
            return Err("Nothing was moved.".into());
        }
        let before = Kept::of(&self.campaign);
        self.campaign = next;
        // A chest does not take things back, a single pile does.
        self.shelf.last = match froms[..] {
            [from @ Holder::Ground(_)] => {
                let done = out.done.clone();
                Some(Last::new(before, &self.campaign, done, from, to))
            }
            _ => None,
        };
        for (k, gone) in visited {
            self.leave_place(h, k, &gone);
        }
        if self.in_shadow() {
            self.units[HERO].condition.powers.hidden = false;
            self.rules.sneaking = false;
        }
        self.spend_action();
        self.settle(h, out.note(name));
        Ok(out)
    }
    /// The stacks of one chest that fit, with their entries in the save.
    fn empty_out(
        &self,
        next: &mut Campaign,
        k: usize,
        picks: &[Pick],
        to: Holder,
        out: &mut Moved,
    ) -> Vec<Item> {
        let s = &self.sites[k];
        let id = self.map.pickups.get(&s.key).map(|p| p.id.as_str());
        let source = next.pickup_source(id, s.key);
        let mut gone = Vec::new();
        for &pick in picks {
            let stack = match pick {
                Pick::Kind(i, _) => s.loot.iter().find(|l| l.0 == i),
                Pick::Exact(_) => None,
            };
            let mut refuse = |item, n, reason: String| {
                out.refused.push(Refusal {
                    pick,
                    item,
                    n,
                    reason,
                });
            };
            let Some(&(i, n)) = stack.filter(|l| !gone.contains(&l.0)) else {
                refuse(None, 1, "That item is no longer there.".into());
                continue;
            };
            let to = next.lands(to, i);
            let hands = next.bag.count(i).checked_add(n).is_some();
            if next.room_for(to, i) < n || !hands {
                refuse(Some(i), n, next.full(to));
                continue;
            }
            out.done.extend(next.receive_at(to, &source, i, n));
            next.note_looted(id, s.key, i);
            gone.push(i);
        }
        if !gone.is_empty() {
            let left: Vec<Item> = (s.loot.iter().map(|l| l.0))
                .filter(|i| !gone.contains(i))
                .collect();
            next.note_visit(id, s.key, &left);
        }
        gone
    }
    /// The chest in the level shows what the save says.
    fn leave_place(&mut self, h: &Handle, k: usize, gone: &[Item]) {
        let s = &mut self.sites[k];
        s.loot.retain(|l| !gone.contains(&l.0));
        if !s.loot.is_empty() {
            return;
        }
        s.used = true;
        let place = self.map.pickups.get(&s.key);
        let stays = place.is_some_and(|p| relics::stays(&p.id));
        if !salvage::empty_container(h, s.id, false) && !stays {
            CombatWorld::remove(h, s.id);
        }
        if self.panel == Panel::Loot(k) {
            self.panel = Panel::World;
        }
    }
}
