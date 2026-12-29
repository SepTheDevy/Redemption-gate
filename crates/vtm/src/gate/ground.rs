//! Player drops are not authored containers. Keep their room, coordinates and
//! remaining stacks in the campaign, separate from scene IDs and quest flags.
use super::{canvas::*, *};
use serde::{Deserialize, Serialize};

mod trophies;

pub(super) const KEEP_ONE: &str = "You can keep only one of these.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Transfer {
    Store,
    Retrieve,
    Drop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Pile {
    pub(super) room: prague::Room,
    pub(super) floor: u8,
    pub(super) at: Pos,
    pub(super) stacks: Vec<(Item, u16)>,
    /// Three rolled alternatives. Taking a single mark settles the choice.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) one: bool,
    #[serde(default, skip_serializing_if = "inventory::Stock::is_empty")]
    pub(super) pieces: inventory::Stock,
}

impl Pile {
    pub(super) fn name(&self) -> &'static str {
        if self.one {
            "Keep one of three"
        } else {
            "Dropped items"
        }
    }

    pub(super) fn contents(&self) -> Vec<(Item, u16)> {
        if self.one {
            self.pieces.0.iter().map(|p| (p.item, 1)).collect()
        } else {
            self.stacks.clone()
        }
    }

    fn valid_stock(&self) -> bool {
        if self.one {
            let pieces = &self.pieces.0;
            self.stacks.is_empty()
                && pieces.len() == 3
                && self.pieces.valid(|_| 1, |_| false)
                && pieces.iter().enumerate().all(|(i, p)| {
                    p.curse.is_none()
                        && !p.item.relic()
                        && pieces[..i].iter().all(|q| q.item.slot() != p.item.slot())
                })
        } else {
            !self.stacks.is_empty()
                && self.pieces.valid(
                    |i| self.stacks.iter().find(|(k, _)| *k == i).map_or(0, |p| p.1),
                    |_| false,
                )
        }
    }
    pub(super) fn here(&self, c: &Campaign) -> bool {
        self.room == c.journey.room && (self.room != prague::Room::Mines || self.floor == c.floor)
    }
    pub(super) fn site(&self, cell: usize) -> Site {
        Site {
            stand: None,
            container: true,
            key: usize::MAX,
            id: 0,
            at: self.at,
            cell,
            kind: SiteKind::Dropped,
            name: self.name(),
            loot: self.contents(),
            used: false,
        }
    }
    pub(super) fn add(&mut self, item: Item, n: u16) -> bool {
        if self.one {
            return false;
        }
        if let Some((_, count)) = self.stacks.iter_mut().find(|(i, _)| *i == item) {
            let Some(sum) = count.checked_add(n) else {
                return false;
            };
            *count = sum;
        } else {
            self.stacks.push((item, n));
        }
        true
    }
}

impl Campaign {
    /// Every rolled copy within reach: all bags, storage and the ground.
    pub(super) fn live_pieces(&self) -> impl Iterator<Item = &inventory::Piece> {
        std::iter::once(&self.bag.pieces)
            .chain(std::iter::once(&self.stored))
            .chain(self.party.others.iter().map(|m| &m.bag.pieces))
            .chain(self.ground.iter().map(|pile| &pile.pieces))
            .flat_map(|stock| &stock.0)
    }
    /// Rolled copies that can come back later with their old marks: what was
    /// left behind on the way to London and the bag of a companion who left.
    pub(super) fn away_pieces(&self) -> impl Iterator<Item = &inventory::Piece> {
        let story = &self.journey.story;
        story
            .legacy
            .iter()
            .flat_map(|old| {
                [&old.pack.pieces, &old.stored]
                    .into_iter()
                    .chain(old.companions.iter().map(|m| &m.bag.pieces))
            })
            .chain(story.hex.erik.iter().map(|m| &m.bag.pieces))
            .flat_map(|stock| &stock.0)
    }
    /// This named relic is somewhere: in a bag, in storage, on the ground, left
    /// behind on the way to London or gone with Erik. Each exists once, so a
    /// second place gives what it always gave.
    pub(super) fn owns_relic(&self, item: Item) -> bool {
        let story = &self.journey.story;
        let old = story.legacy.as_deref();
        let mut bags = std::iter::once(&self.bag)
            .chain(self.party.others.iter().map(|m| &m.bag))
            .chain(old.map(|l| &l.pack))
            .chain(old.iter().flat_map(|l| &l.companions).map(|m| &m.bag))
            .chain(story.hex.erik.iter().map(|m| &m.bag));
        let kept = [Some(&self.stash), old.map(|l| &l.stash)];
        bags.any(|b| b.count(item) > 0)
            || kept.into_iter().flatten().any(|s| s[item as usize] > 0)
            || self
                .ground
                .iter()
                .any(|p| p.stacks.iter().any(|&(i, n)| i == item && n > 0))
            || self
                .live_pieces()
                .chain(self.away_pieces())
                .any(|p| p.item == item)
    }
    /// The same for what the party can still get at. Nobody returns to the
    /// rooms before London, nor from New York to London. What Wilhem kept comes
    /// back with him.
    pub(super) fn at_hand(&self, item: Item) -> bool {
        use prague::Room::Place;
        let first = match self.journey.room {
            Place(n) if n >= 93 => 93,
            _ => 75,
        };
        let old = self.journey.story.legacy.iter();
        let wilhem = old
            .flat_map(|l| &l.companions)
            .filter(|m| m.person == Person::Wilhem);
        std::iter::once(&self.bag)
            .chain(self.party.others.iter().chain(wilhem).map(|m| &m.bag))
            .any(|b| b.count(item) > 0)
            || self.stash[item as usize] > 0
            || self.ground.iter().any(|p| {
                matches!(p.room, Place(n) if n >= first)
                    && p.stacks.iter().any(|&(i, n)| i == item && n > 0)
            })
    }
    pub(super) fn unique_pieces(&self) -> bool {
        // Historical snapshots are receipts, not live copies. Only usable
        // inventories and the floor participate in this check.
        let mut ids = std::collections::BTreeSet::new();
        self.live_pieces().all(|p| ids.insert(p.mark))
    }
    pub(super) fn valid_ground(&self) -> bool {
        self.ground.iter().enumerate().all(|(k, p)| {
            (1..=3).contains(&p.floor)
                && p.at.iter().all(|v| v.is_finite())
                && p.valid_stock()
                && p.stacks.len() <= Item::ALL.len()
                && p.stacks
                    .iter()
                    .enumerate()
                    .all(|(j, (item, n))| *n > 0 && !p.stacks[..j].iter().any(|(i, _)| i == item))
                && !self.ground[..k].iter().any(|q| {
                    q.room == p.room
                        && q.at == p.at
                        && (p.room != prague::Room::Mines || q.floor == p.floor)
                })
        })
    }

    fn put_down(&mut self, at: Pos, item: Item, count: u16) -> Result<usize, &'static str> {
        // Validate both sides before changing the bag or anything on the floor.
        if count == 0 || count > self.bag.count(item) {
            return Err("That stack has changed.");
        }
        let mut bag = self.bag.clone();
        if count > bag.spare(item) {
            transfer::let_go(&mut bag, item);
        }
        if !transfer::holds_rounds(&bag, item, count) {
            return Err("Make room for the ammunition first.");
        }
        let mut moved = inventory::Stock::default();
        if !(0..count).all(|_| bag.move_one(item, &mut moved)) {
            return Err("Unequip this item first.");
        }
        let index = if let Some(i) = self
            .ground
            .iter()
            .position(|p| !p.one && p.here(self) && distance(p.at, at) < 35.)
        {
            if !self.ground[i].add(item, count) {
                return Err("That stack is full. Move a few steps away.");
            }
            i
        } else {
            self.ground.push(Pile {
                room: self.journey.room,
                floor: self.floor,
                at: self.free_ground(at),
                one: false,
                stacks: vec![(item, count)],
                pieces: Default::default(),
            });
            self.ground.len() - 1
        };
        self.ground[index].pieces.0.extend(moved.0);
        self.bag = bag;
        Ok(index)
    }

    fn pick_up(&mut self, at: Pos, choice: Option<Item>) -> Option<(Vec<(Item, u16)>, String)> {
        let ix = self
            .ground
            .iter()
            .position(|p| p.here(self) && p.at == at)?;
        let pile = &mut self.ground[ix];
        if pile.one {
            let item = choice?;
            let piece = *pile.pieces.0.iter().find(|p| p.item == item)?;
            if self.bag.count(item) == u16::MAX {
                return None;
            }
            self.bag.add(item, 1);
            self.bag.pieces.0.push(piece);
            self.ground.remove(ix);
            return Some((vec![], item.name().into()));
        }
        let mut taken = Vec::new();
        pile.stacks.retain_mut(|(i, count)| {
            if choice.is_none_or(|wanted| wanted == *i) {
                let n = (*count).min(u16::MAX - self.bag.count(*i));
                if n > 0 {
                    self.bag.add(*i, n);
                    pile.pieces.transfer(&mut self.bag.pieces, *i, n);
                    *count -= n;
                    taken.push(format!("{} x{n}", i.name()));
                }
            }
            *count > 0
        });
        let left = pile.stacks.clone();
        if left.is_empty() {
            self.ground.remove(ix);
        }
        Some((left, taken.join(", ")))
    }
}

impl Gate {
    pub(super) fn ground_copy(&self, at: Pos, i: Item) -> Option<inventory::Piece> {
        self.campaign
            .ground
            .iter()
            .find(|p| p.here(&self.campaign) && p.at == at)?
            .pieces
            .0
            .iter()
            .find(|p| p.item == i)
            .copied()
    }
    pub(super) fn restore_ground(&mut self) {
        for pile in self
            .campaign
            .ground
            .iter()
            .filter(|p| p.here(&self.campaign))
        {
            self.sites.push(pile.site(self.map.locate(pile.at).0));
        }
    }

    pub(super) fn can_drop(&self) -> bool {
        self.action_free()
            && self.ready()
            && self.rules.surprise.is_none()
            && !self.rules.grip.is_some_and(|g| g.clinch)
    }

    pub(super) fn request_drop(&mut self, item: Item) {
        let n = self.campaign.bag.count(item);
        if self.panel != Panel::Inventory || n == 0 || !self.can_drop() {
            self.note = "Wait for an available action.".into();
            return;
        }
        self.hud.pinned = None;
        self.hud.clear_hover();
        self.hud.split = Some((item, Transfer::Drop, 1, n));
    }

    pub(super) fn drop_stack(&mut self, h: &Handle, item: Item, count: u16) {
        if self.panel != Panel::Inventory || !self.can_drop() {
            return;
        }
        let index = match self.campaign.put_down(self.hero().at, item, count) {
            Ok(i) => i,
            Err(reason) => {
                self.hud.details = None;
                self.note = reason.into();
                return;
            }
        };
        let pile = &self.campaign.ground[index];
        if let Some(existing) = self
            .sites
            .iter_mut()
            .find(|s| s.kind == SiteKind::Dropped && !s.used && s.at == pile.at)
        {
            existing.loot.clone_from(&pile.stacks);
        } else {
            let site = pile.site(self.hero().cell);
            if let Some(empty) = self
                .sites
                .iter_mut()
                .find(|s| s.kind == SiteKind::Dropped && s.used)
            {
                *empty = site;
            } else {
                self.sites.push(site);
            }
        }
        self.hud.details = None;
        self.hud.clear_hover();
        self.armed = None;
        self.aim = None;
        self.refresh(h);
        self.units[HERO].acted = self.phase == Phase::Player || self.rules.stepping;
        self.message(format!("Dropped {} x{count}.", item.name()));
        self.save(false);
    }

    pub(super) fn take_dropped(&mut self, h: &Handle, idx: usize, choice: Option<Item>) {
        let s = &mut self.sites[idx];
        if choice.is_none() && self.campaign.trophy_at(s.at).is_some() {
            self.note = KEEP_ONE.into();
            return;
        }
        let Some((left, names)) = self.campaign.pick_up(s.at, choice) else {
            return;
        };
        if names.is_empty() {
            self.note = "No room for that stack.".into();
            return;
        }
        s.loot = left;
        s.used = s.loot.is_empty();
        if s.used {
            self.panel = Panel::World;
        }
        self.hud.clear_hover();
        self.message(format!("Picked up {names}."));
        self.units[HERO].acted = self.rules.stepping;
        self.auto_store(h);
        self.save(false);
    }

    // Draw after character hit regions so a pile at the leader's feet can
    // be selected without first moving away from it.
    pub(super) fn ground_marks(&self, c: &mut Canvas) {
        if self.phase != Phase::Explore || self.reload.is_some() {
            return;
        }
        let view = &self.hud.views;
        for (i, s) in self.sites.iter().enumerate() {
            if s.kind != SiteKind::Dropped || s.used || !view.near.get(i).copied().unwrap_or(false)
            {
                continue;
            }
            let Some((x, y)) = view.screen(s.at) else {
                continue;
            };
            let Some(&(item, count)) = s.loot.first() else {
                continue;
            };
            let near = self.nearby() == Some(i);
            let name = if s.loot.len() > 1 {
                format!("{} ({})", s.name, s.loot.len())
            } else {
                item.counted(count)
            };
            let text = if near {
                format!("[{}]  {name}", self.keys.hint(Bind::Slot12))
            } else {
                name
            };
            let shown = near || self.hud.labels || inside([x - 21, y - 20, 42, 42], c.cursor);
            let w = if shown { c.width(BODY, &text) + 44 } else { 33 };
            let r = [x - w / 2, y + 2, w, 32];
            let hot = c.zone(r, Action::Site(i));
            c.rect(r, 0xed151219);
            c.border(r, if hot { IVORY } else { AMBER });
            c.emblem(item.icon(), [r[0] + 3, y + 5, 26, 26], 1.22, AMBER);
            if shown {
                c.txt(r[0] + 34, y + 23, &text, IVORY, BODY);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const AT: Pos = [24., 40., 1.];
    #[test]
    fn armoury_a_dropped_spare_keeps_its_own_stones_through_save() {
        use Item::*;
        let mut c = Campaign::default();
        c.bag.equip(Sword);
        c.bag.add(Sword, 1);
        c.bag.pieces.0.extend([
            inventory::Piece::example(Sword, 3, Quill),
            inventory::Piece::example(Sword, 4, Rain),
        ]);
        c.bag.equip(Sword);
        assert!(c.valid());
        c.put_down(AT, Sword, 1).unwrap();
        assert_eq!(c.ground[0].pieces.0[0].mark, 4);
        assert_eq!(c.bag.pieces.0[0].mark, 3);
        let mut c = Campaign::decode(&serde_json::to_vec(&c).unwrap()).unwrap();
        c.ground[0].pieces.0[0].mark = 3;
        assert!(!c.valid());
        c.ground[0].pieces.0[0].mark = 4;
        c.pick_up(AT, Some(Sword)).unwrap();
        assert_eq!(c.bag.pieces.0[1].stones[0], Some(Rain));
        assert!(c.bag.pieces.0[0].worn && c.valid());
    }
    #[test]
    fn a_site_that_pays_twice_never_repeats_a_copy_still_in_play() {
        use inventory::{Stock, rewards::preview};
        const SITE: &str = "p1_cnvt@trophy/62";
        let named = |site: &str| preview(13, site, Item::Helm).unwrap();
        let first = named(SITE);
        let second = named("p1_cnvt@trophy/62/1");
        let mut start = Campaign::default().with_finds(13);
        start.recruit_wilhem();
        // Without a twin every draw is the one it always was.
        assert_eq!(start.fresh_piece(SITE, Item::Helm), Some(first));
        assert_eq!(start.fresh_piece(SITE, Item::Arrow), None);
        start.receive(SITE, Item::Helm, 1);
        assert_eq!(start.bag.pieces.0, [first]);
        fn lift(c: &mut Campaign) -> Stock {
            let mut held = Stock::default();
            assert!(c.bag.move_one(Item::Helm, &mut held));
            held
        }
        type Hide = fn(&mut Campaign);
        let places: [(&str, Hide); 7] = [
            ("pack", |_| ()),
            ("storage", |c| {
                c.stored = lift(c);
                c.stash[Item::Helm as usize] = 1;
            }),
            ("ground", |c| {
                c.put_down(AT, Item::Helm, 1).unwrap();
            }),
            ("companion", |c| {
                let held = lift(c);
                let bag = &mut c.party.others[0].bag;
                bag.add(Item::Helm, 1);
                bag.pieces = held;
            }),
            ("companion who left", |c| {
                let mut gone = c.party.others[0].clone();
                gone.bag.add(Item::Helm, 1);
                gone.bag.pieces = lift(c);
                c.journey.story.hex.erik = Some(Box::new(gone));
            }),
            ("medieval pack", |c| {
                c.journey.story.legacy = sealed(c, false);
                lift(c);
            }),
            ("medieval storage", |c| {
                c.journey.story.legacy = sealed(c, true);
                lift(c);
            }),
        ];
        fn sealed<T: serde::de::DeserializeOwned>(c: &Campaign, stored: bool) -> T {
            let mut old = serde_json::json!({
                "version": 1, "companions": [], "pack": c.bag,
                "stash": c.stash.to_vec(), "first": false
            });
            if stored {
                old["pack"]["pieces"] = serde_json::json!([]);
                old["stored"] = serde_json::to_value(&c.bag.pieces).unwrap();
            }
            serde_json::from_value(old).unwrap()
        }
        for (place, hide) in places {
            let mut c = start.clone();
            hide(&mut c);
            // The preview shows exactly what the site then hands out.
            assert_eq!(c.fresh_piece(SITE, Item::Helm), Some(second), "{place}");
            c.receive(SITE, Item::Helm, 1);
            assert_eq!(c.bag.pieces.0.last(), Some(&second), "{place}");
            assert!(c.bag.valid() && c.unique_pieces(), "{place}");
        }
        // Several copies from one pile keep the names they always had.
        let mut pile = Campaign::default().with_finds(13);
        pile.receive(SITE, Item::Helm, 3);
        assert_eq!(
            pile.bag.pieces.0,
            [first, second, named("p1_cnvt@trophy/62/2")]
        );
        // A copy that was sold is out of play and may be drawn again.
        assert!(start.bag.take(Item::Helm));
        assert_eq!(start.fresh_piece(SITE, Item::Helm), Some(first));
    }
    #[test]
    fn a_relic_is_owned_wherever_it_lies() {
        use inventory::{Bag, District, Piece};
        type Hide = fn(&mut Campaign, Bag);
        fn sealed<T: serde::de::DeserializeOwned>(c: &Campaign, pack: Bag, part: &str) -> T {
            let mut old = serde_json::json!({
                "version": 1, "companions": [], "pack": Bag::empty(),
                "stash": vec![0; Item::ALL.len()], "first": false
            });
            match part {
                "companions" => {
                    let mut m = c.party.others[0].clone();
                    m.bag = pack;
                    old[part] = serde_json::json!([m]);
                }
                "stash" => {
                    old[part][Item::LongCount as usize] = 1.into();
                    old["stored"] = serde_json::to_value(&pack.pieces).unwrap();
                }
                _ => old[part] = serde_json::to_value(&pack).unwrap(),
            }
            serde_json::from_value(old).unwrap()
        }
        let places: [(&str, Hide); 8] = [
            ("pack", |c, b| c.bag = b),
            ("storage", |c, b| {
                c.stash[Item::LongCount as usize] = 1;
                c.stored = b.pieces;
            }),
            ("ground", |c, b| {
                c.bag = b;
                c.put_down(AT, Item::LongCount, 1).unwrap();
            }),
            ("companion", |c, b| c.party.others[0].bag = b),
            ("companion who left", |c, b| {
                let mut gone = c.party.others[0].clone();
                gone.bag = b;
                c.journey.story.hex.erik = Some(Box::new(gone));
            }),
            ("medieval pack", |c, b| {
                c.journey.story.legacy = sealed(c, b, "pack");
            }),
            ("medieval storage", |c, b| {
                c.journey.story.legacy = sealed(c, b, "stash");
            }),
            ("medieval companion", |c, b| {
                c.journey.story.legacy = sealed(c, b, "companions");
            }),
        ];
        // Wilhem brings his heirloom. This is about the relics one finds.
        let start = Campaign::with_wilhem();
        let found = |r: &&Item| r.heir().is_none();
        assert!(
            Item::RELICS
                .iter()
                .filter(found)
                .all(|&r| !start.owns_relic(r))
        );
        for (place, hide) in places {
            // An old counted copy without a record is one too.
            for known in [true, false] {
                let mut bag = Bag::empty();
                bag.add(Item::LongCount, 1);
                if known {
                    let p = Piece::roll(Item::LongCount, District::Prague, 3);
                    bag.pieces.0.push(p);
                }
                let mut c = start.clone();
                hide(&mut c, bag);
                assert!(c.owns_relic(Item::LongCount), "{place} {known}");
                assert!(!c.owns_relic(Item::Femur), "{place} {known}");
            }
        }
    }
    #[test]
    fn rolled_and_socketed_gear_survives_both_kinds_of_save() {
        use inventory::Piece;
        let mut c = Campaign::with_wilhem().with_finds(13);
        let own = |bag: &mut inventory::Bag, item, mark, stone| {
            let p = Piece::example(item, mark, stone);
            bag.add(item, 1);
            bag.pieces.0.push(p);
            p
        };
        let helm = own(&mut c.bag, Item::Helm, 41, Item::Rain);
        c.put_down(AT, Item::Helm, 1).unwrap();
        let mail = own(&mut c.bag, Item::Mail, 42, Item::Thorn);
        assert!(c.bag.move_one(Item::Mail, &mut c.stored));
        c.stash[Item::Mail as usize] = 1;
        let worn = |bag: &mut inventory::Bag, mark| {
            let p = own(bag, Item::Boots, mark, Item::Rain);
            assert!(bag.wear_piece(mark));
            Piece { worn: true, ..p }
        };
        let hero = worn(&mut c.bag, 43);
        // His heirloom is in the bag already.
        let mut his = c.party.others[0].bag.pieces.0.clone();
        his.push(worn(&mut c.party.others[0].bag, 44));
        assert!(c.valid());
        let mut g = Gate::new(197, c.clone(), None);
        for i in 0..g.team() {
            let mut u = Unit::new(i as i32 + 11, 54 + i, Kind::Christof, AT, 7);
            u.f = Gate::equipped_fighter(&c.sheet(i), 0);
            g.units.push(u);
        }
        // The autosave holds the campaign, F5 and the manual slots the turn.
        let file = |kind| {
            std::env::temp_dir().join(format!("vtm-gear-{}-{kind}.json", std::process::id()))
        };
        let (auto, quick) = (file("auto"), file("quick"));
        c.save(&auto).unwrap();
        g.write_turn(&quick).unwrap();
        for (path, saved, exact) in [(auto, c, false), (quick, g.snapshot(), true)] {
            let read = resume::read_slot(&path);
            std::fs::remove_file(&path).unwrap();
            let (mut c, turn) = read.unwrap();
            assert_eq!(turn.is_some(), exact);
            assert_eq!(c, saved);
            assert_eq!(c.ground[0].pieces.0, [helm]);
            assert_eq!(c.stored.0, [mail]);
            assert_eq!(c.bag.pieces.0, [hero]);
            assert_eq!(c.party.others[0].bag.pieces.0, his);
            // What was put down before the save can still be picked up after it.
            c.pick_up(AT, None).unwrap();
            assert_eq!(c.bag.pieces.0, [hero, helm]);
            assert!(c.valid());
        }
    }
    #[test]
    fn stacks_merge_persist_and_do_not_touch_authored_loot() {
        let mut c = Campaign::default();
        let initial = c.bag.count(Item::Arrow);
        c.put_down(AT, Item::Arrow, 3).unwrap();
        c.put_down(AT, Item::Arrow, 5).unwrap();
        c.put_down(AT, Item::Minor, 1).unwrap();
        assert_eq!(c.ground.len(), 1);
        assert_eq!(c.bag.count(Item::Arrow), initial - 8);
        let mut c = Campaign::decode(&serde_json::to_vec(&c).unwrap()).unwrap();
        c.floor = 2;
        assert!(c.pick_up(AT, None).is_none());
        c.put_down(AT, Item::Minor, 1).unwrap();
        c.floor = 1;
        let (left, _) = c.pick_up(AT, Some(Item::Arrow)).unwrap();
        assert_eq!(left, [(Item::Minor, 1)]);
        assert_eq!(c.bag.count(Item::Arrow), initial);
        assert_eq!(c.ground.len(), 2);
        c.pick_up(AT, None).unwrap();
        assert!(c.pick_up(AT, None).is_none());
        assert_eq!(c.ground.len(), 1);
        c.floor = 2;
        c.pick_up(AT, None).unwrap();
        assert!(c.ground.is_empty());
        assert!(c.level().taken.is_empty() && c.level().opened.is_empty());
    }
    #[test]
    fn spare_before_equipped_and_invalid_stacks_are_atomic() {
        let mut c = Campaign::default();
        c.bag.add(Item::Sword, 1);
        c.put_down(AT, Item::Sword, 1).unwrap();
        assert!(c.bag.worn(Item::Sword));
        let before = c.clone();
        assert!(c.put_down(AT, Item::Sword, 2).is_err());
        assert_eq!(c, before);
        c.put_down(AT, Item::Sword, 1).unwrap();
        assert!(!c.bag.worn(Item::Sword) && c.bag.valid());
        c.pick_up(AT, None).unwrap();
        assert_eq!(c.bag.count(Item::Sword), 2);
        c.bag.lit = true;
        c.put_down(AT, Item::Torch, 1).unwrap();
        assert!(!c.bag.lit && c.bag.valid());
    }
    #[test]
    fn dropping_the_last_loaded_weapon_returns_every_round_to_the_bag() {
        use ballistics::Equipment;
        let mut c = Campaign::default();
        let gun = Gun::Pistol;
        c.bag.add(gun.item(), 1);
        c.bag.equip(gun.item());
        c.bag.add(gun.ammo(), 25);
        assert!(c.bag.reload(gun) > 0);
        c.put_down(AT, gun.item(), 1).unwrap();
        assert_eq!(c.bag.count(gun.ammo()), 25);
        assert_eq!(c.bag.load(gun).total(), 0);
        assert!(c.bag.valid());
        c.pick_up(AT, None).unwrap();
        assert_eq!(c.bag.count(gun.item()), 1);
        assert_eq!(c.bag.count(gun.ammo()), 25);
        assert!(c.bag.valid());
    }

    #[test]
    fn pickup_never_overflows_or_duplicates_a_stack() {
        let mut c = Campaign::default();
        c.put_down(AT, Item::Arrow, 5).unwrap();
        c.bag.add(Item::Arrow, u16::MAX);
        assert!(c.pick_up(AT, None).unwrap().1.is_empty());
        assert_eq!(c.ground[0].stacks[0].1, 5);
        assert!(c.bag.take(Item::Arrow));
        assert_eq!(c.pick_up(AT, None).unwrap().0[0].1, 4);
        let before = c.clone();
        assert!(c.put_down(AT, Item::Arrow, u16::MAX).is_err());
        assert_eq!(c, before);
    }
}
