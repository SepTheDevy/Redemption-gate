//! Which find a chest, jewel or tome of the later chapters holds. They share
//! one deal, so a find turns up again only after all the others.
use super::*;

/// Every place with a keepsake, in the order of the story. The place alone
/// picks the card, whatever is opened first. Part of the save format, append
/// only.
const PLACES: [(&str, &[u32]); 35] = [
    // The convent's catacombs, Josef's tunnels and the chantry in Prague.
    ("mon1_8_2", &[15]),
    ("mon2_8_2", &[14, 28]),
    ("mon3_8_3", &[20, 63]),
    ("jos1_15_1", &[4, 10]),
    ("jos2_15_1", &[6, 7]),
    ("jos3_15_1", &[1]),
    (
        "arc1_17_1",
        &[
            1, 2, 7, 54, 55, 56, 62, 63, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95,
        ],
    ),
    ("arc2_17_1", &[3, 4, 6, 10, 12, 15, 17, 51, 60, 61, 62]),
    ("arc3_17_1", &[2, 3, 21, 22]),
    // Vienna. The way through the Teutonic base leads up from the cells.
    ("ste1_21_1", &[15, 23, 24, 25]),
    ("ste2_21_1", &[11, 13, 50]),
    ("ste3_21_1", &[10]),
    ("teu4_22_1", &[15]),
    ("teu3_22_1", &[1, 7, 87]),
    ("teu2_22_1", &[2, 3]),
    ("teu1_22_1", &[10, 12, 14, 15, 19]),
    ("hhx2_23_1", &[17]),
    ("hhx3_23_1", &[2, 10, 14, 20, 21, 82]),
    ("hhx4_23_1", &[2, 14, 15, 21, 22, 70]),
    // Vyšehrad.
    ("vyc1_25_1", &[14, 25]),
    ("vyc2_25_1", &[10, 35]),
    ("vyc3_25_1", &[19]),
    // London.
    ("soc2_27_2", &[3, 12]),
    ("l1_soc1", &[30]),
    ("soc1_27_2", &[20, 21, 38, 40]),
    ("set1_29_2", &[0, 3, 5]),
    ("set2_29_2", &[1, 9, 109]),
    ("set3_29_2", &[1, 73, 74]),
    ("set4_29_2", &[0, 5, 25]),
    ("tol3_30_1", &[7]),
    // New York.
    ("sew1_35_1", &[1]),
    ("sew2_35_1", &[3, 5, 85, 86]),
    ("war3_36_1", &[5]),
    ("fac2_37_4", &[2]),
    ("fls1_40_1", &[4]),
];

fn place(id: &str) -> Option<usize> {
    let (scene, thing) = id.split_once('#')?;
    let thing = thing.parse::<u32>().ok()?;
    let mut before = 0;
    for (stem, things) in PLACES {
        if stem == scene {
            return Some(before + things.iter().position(|&k| k == thing)?);
        }
        before += things.len();
    }
    None
}

/// How each place drew before they shared a deal.
fn alone(id: &str, seed: u64) -> Item {
    let mark = id
        .bytes()
        .fold(seed, |x, b| x.wrapping_mul(257).wrapping_add(u64::from(b)));
    inventory::finds::draw(seed ^ mark.rotate_left(21), (mark % 24) as usize)
}
pub(super) fn find(id: &str, seed: u64) -> Item {
    place(id).map_or_else(|| alone(id, seed), |i| inventory::finds::later(seed, i))
}

impl Campaign {
    /// The find in this chest. A chest that an older save has opened keeps the
    /// one it had, or an emptied chest would pay out twice.
    pub(super) fn keepsake(&self, id: &str) -> Item {
        let older = self.searched.contains_key(id) && !self.armoury.dealt.iter().any(|d| d == id);
        if older {
            alone(id, self.loot_seed)
        } else {
            find(id, self.loot_seed)
        }
    }
    /// Write down what was taken from here.
    pub(in crate::gate) fn search(&mut self, id: &str, item: Item) {
        if !self.searched.contains_key(id) && place(id).is_some() {
            self.armoury.dealt.push(id.into());
        }
        self.searched.entry(id.into()).or_default().push(item);
    }
}

/// The identities of all these places.
#[cfg(test)]
pub(super) fn places() -> Vec<String> {
    PLACES
        .into_iter()
        .flat_map(|(stem, things)| things.iter().map(move |k| format!("{stem}#{k}")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::turns::story;
    use inventory::finds::{Stall, later, merchant, placed};
    use std::{cell::RefCell, collections::HashSet};
    use vtm_game::world::{Origin, codex::Codex};

    /// The first halves of the identities in this room. A few things belong to
    /// the level, the others to its scene.
    fn stems(c: &Campaign) -> [String; 2] {
        let (level, scene) = c.scene();
        [level, scene].map(|file| file.split('.').next().unwrap().to_ascii_lowercase())
    }
    /// An ornate chest at this place.
    fn chest(id: &str, seed: u64, relic: Item) -> Hoard {
        let (stem, index) = id.split_once('#').unwrap();
        let key = Key::Scene {
            stem: stem.into(),
            index: index.parse().unwrap(),
            instance: 1,
        };
        let name = "container_fancychest".into();
        let t = Thing::new(key, Origin::LocationScene, 8, name, &Codex::default());
        assert_eq!(identity(&t).unwrap(), id);
        contents(&t, id, "v1_test", seed, relic).unwrap()
    }
    /// What `bind_loot` puts into it for this save.
    fn inside(c: &Campaign, id: &str) -> Vec<(Item, u16)> {
        let hoard = chest(id, c.loot_seed, c.keepsake(id));
        match c.searched.get(id) {
            Some(taken) => hoard.remaining(taken, c.armoury.partial.iter().any(|p| p == id)),
            None => hoard.loot,
        }
    }
    /// The party of this save, with nobody to fight.
    fn party(c: Campaign) -> (Gate, Handle) {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut g = Gate::new(47, c, None);
        g.map = nav::Map::practice_floor();
        for i in 0..=g.campaign.party.others.len() {
            let sheet = g.campaign.sheet(i);
            let at = [0., 50. * i as f32, 0.];
            let mut u = Unit::new(i as i32 + 1, i + 1, Kind::Christof, at, 0);
            u.f = Gate::equipped_fighter(&sheet, 0);
            u.person = Some(sheet.party.lead);
            g.units.push(u);
        }
        assert!(g.snapshot().valid());
        (g, h)
    }
    /// Open this chest and take one thing or everything.
    fn take(g: &mut Gate, h: &Handle, id: &str, choice: Option<Item>) {
        let at = g.hero().at;
        g.sites = vec![Site {
            stand: None,
            container: true,
            key: 0,
            id: 0,
            at,
            cell: 0,
            kind: SiteKind::Loot,
            name: "Ornate chest",
            loot: inside(&g.campaign, id),
            used: false,
        }];
        let pickup = Pickup {
            id: id.into(),
            target: at,
            document: None,
            height: 74.,
        };
        g.map.pickups.insert(0, pickup);
        g.panel = Panel::Loot(0);
        g.take_loot(h, choice);
    }
    /// What an older version did. Every chest drew on its own, and the save
    /// only knows what was taken.
    fn formerly(c: &mut Campaign, id: &str, wanted: impl Fn(Item) -> bool) -> Vec<(Item, u16)> {
        let mut loot = chest(id, c.loot_seed, alone(id, c.loot_seed)).loot;
        let source = c.pickup_source(Some(id), 0);
        loot.retain(|&(item, n)| {
            let take = wanted(item);
            if take {
                c.receive(&source, item, n);
                c.searched.entry(id.into()).or_default().push(item);
            }
            !take
        });
        if !loot.is_empty() && c.searched.contains_key(id) {
            c.armoury.partial.push(id.into());
        }
        loot
    }
    /// A save from the first visit to every scene with such chests.
    fn saves() -> Vec<(String, Campaign)> {
        let saves = RefCell::new(Vec::<(String, Campaign)>::new());
        story(|c| {
            for here in stems(c) {
                let new = |(name, _): &(String, _)| *name != here;
                if PLACES.iter().any(|p| p.0 == here) && saves.borrow().iter().all(new) {
                    saves.borrow_mut().push((here, c.clone()));
                }
            }
            c.journey.room == prague::Room::Place(108)
        });
        let saves = saves.into_inner();
        assert_eq!(saves.len(), PLACES.len());
        saves
    }
    fn reloaded(c: &Campaign) -> Campaign {
        let next = Campaign::decode(&serde_json::to_vec(c).unwrap()).unwrap();
        assert_eq!(&next, c);
        next
    }

    #[test]
    fn every_place_has_its_own_number_and_nothing_else_has_one() {
        let all = places();
        assert_eq!(all.len(), 108);
        for (i, id) in all.iter().enumerate() {
            assert_eq!(place(id), Some(i), "{id}");
            assert_eq!(find(id, 13), later(13, i));
        }
        assert!(valid(&all.iter().map(|id| (id.clone(), vec![])).collect()));
        // A place of the story, a barrel beside a chest and no place at all.
        for id in ["tol1_30_1#2", "mon1_8_2#16", "mon1_8_2", "mon1_8_2#x", ""] {
            assert_eq!(place(id), None, "{id}");
            assert_eq!(find(id, 13), alone(id, 13), "{id}");
        }
    }

    #[test]
    fn the_places_lie_along_the_story() {
        let way = RefCell::new(Vec::new());
        story(|c| {
            for here in stems(c) {
                if !way.borrow().contains(&here) {
                    way.borrow_mut().push(here);
                }
            }
            c.journey.room == prague::Room::Place(108)
        });
        let way = way.into_inner();
        let met = PLACES.map(|(stem, _)| {
            let at = way.iter().position(|w| w == stem);
            at.unwrap_or_else(|| panic!("{stem} is not on the way"))
        });
        assert!(met.is_sorted(), "{met:?}");
    }

    #[test]
    fn a_chest_holds_the_same_find_whatever_was_opened_before() {
        let all = places();
        for seed in [1, 13, u64::MAX] {
            let fresh = Campaign::with_wilhem().with_finds(seed);
            for forwards in [true, false] {
                let mut c = fresh.clone();
                for k in 0..all.len() {
                    let id = &all[if forwards { k } else { all.len() - 1 - k }];
                    let find = c.keepsake(id);
                    assert_eq!(find, fresh.keepsake(id));
                    c.search(id, Item::Gold);
                    // Half emptied it still holds the same.
                    assert_eq!(c.keepsake(id), find);
                    c.search(id, find);
                    assert_eq!(c.keepsake(id), find);
                }
                assert_eq!(c.armoury.dealt.len(), all.len());
                assert!(c.valid());
                reloaded(&c);
            }
        }
    }

    #[test]
    fn nine_chests_bring_what_no_mine_and_no_stall_has() {
        let all = places();
        for seed in 1..=64 {
            let c = Campaign::default().with_finds(seed);
            let stalls = [Stall::Smith, Stall::Unorna, Stall::Orvus].map(|s| merchant(seed, s));
            let mut met: HashSet<_> = placed(seed).chain(stalls).collect();
            assert_eq!(met.len(), 15);
            for id in &all[..9] {
                assert!(met.insert(c.keepsake(id)), "campaign {seed} {id}");
            }
            assert_eq!(met.len(), 24);
        }
    }

    /// A save from every scene with such chests. Behind it the player emptied
    /// some, took one thing from others and only looked into the rest.
    #[test]
    fn an_older_save_keeps_every_chest_it_has_opened() {
        let (all, mut other) = (places(), 0);
        for (here, mut c) in saves() {
            let seed = c.loot_seed;
            let passed = all.iter().take_while(|id| !id.starts_with(&here)).count();
            let mut left = Vec::new();
            for (i, id) in all[..passed].iter().enumerate() {
                left.push(match i % 4 {
                    // Emptied, also by a version without gems and extra gear.
                    0 => formerly(&mut c, id, |_| true),
                    1 => {
                        let old = chest(id, seed, alone(id, seed));
                        let first = old.loot[..old.original].iter().map(|l| l.0);
                        c.searched.insert(id.clone(), first.collect());
                        Vec::new()
                    }
                    2 => formerly(&mut c, id, |item| item == Item::Gold),
                    _ => formerly(&mut c, id, |_| false),
                });
            }
            let json = serde_json::to_string(&c).unwrap();
            assert!(!json.contains("dealt"), "{here}");
            let c = Campaign::decode(json.as_bytes()).unwrap();
            for (i, id) in all.iter().enumerate() {
                let known = i < passed && i % 4 != 3;
                if known {
                    assert_eq!(inside(&c, id), left[i], "{here} {id}");
                    other += usize::from(alone(id, seed) != later(seed, i));
                } else {
                    assert_eq!(c.keepsake(id), later(seed, i), "{here} {id}");
                    assert_eq!(inside(&c, id), chest(id, seed, later(seed, i)).loot);
                }
            }
        }
        // Otherwise the old and the new find were the same and nothing is shown.
        assert!(other > 1000, "{other}");
    }

    /// The old save goes on: what is left can be taken, once.
    #[test]
    fn an_older_save_plays_on_without_a_second_payment() {
        let mut c = story(|c| stems(c)[1] == "ste1_21_1");
        let all = places();
        let [emptied, halved, seen] = [&all[0], &all[1], &all[2]];
        formerly(&mut c, emptied, |_| true);
        let rest = formerly(&mut c, halved, |item| item == Item::Gold);
        formerly(&mut c, seen, |_| false);
        let seed = c.loot_seed;
        let (mut g, h) = party(reloaded(&c));
        let held = |g: &Gate, i: Item| g.campaign.bag.count(i) + g.campaign.stash[i as usize];

        let before = g.campaign.clone();
        take(&mut g, &h, emptied, None);
        assert_eq!(g.campaign, before);

        let old = alone(halved, seed);
        assert!(rest.contains(&(old, 1)) && old != later(seed, 1));
        let had = held(&g, old);
        take(&mut g, &h, halved, None);
        assert_eq!(held(&g, old), had + 1);
        let new = later(seed, 2);
        let had = held(&g, new);
        take(&mut g, &h, seen, None);
        assert_eq!(held(&g, new), had + 1);
        // Only the chest opened now belongs to the deal.
        assert_eq!(g.campaign.armoury.dealt, [seen.as_str()]);
        assert!(g.campaign.armoury.partial.is_empty());
        assert_eq!(g.checkpoint, g.snapshot());
        let c = reloaded(&g.checkpoint);
        for id in [emptied, halved, seen] {
            assert!(inside(&c, id).is_empty(), "{id}");
        }
    }

    #[test]
    fn a_half_emptied_chest_waits_with_the_same_find() {
        let c = Campaign::with_wilhem().with_finds(13);
        let id = &places()[4];
        let find = c.keepsake(id);
        let whole = inside(&c, id);
        let (mut g, h) = party(c);
        take(&mut g, &h, id, Some(Item::Gold));
        assert_eq!(g.campaign.armoury.dealt, [id.as_str()]);
        assert_eq!(g.campaign.armoury.partial, [id.as_str()]);
        let (mut g, h) = party(reloaded(&g.checkpoint));
        assert_eq!(inside(&g.campaign, id), whole[1..]);
        take(&mut g, &h, id, Some(find));
        let (mut g, h) = party(reloaded(&g.checkpoint));
        take(&mut g, &h, id, None);
        // The mark is written once, however often the chest is opened.
        assert_eq!(g.campaign.armoury.dealt, [id.as_str()]);
        assert!(g.campaign.armoury.partial.is_empty());
        assert!(inside(&reloaded(&g.checkpoint), id).is_empty());
        for (item, n) in whole {
            assert!(g.campaign.bag.count(item) + g.campaign.stash[item as usize] >= n);
        }
    }

    #[test]
    fn all_chests_of_a_campaign_can_be_emptied() {
        let all = places();
        let (mut g, h) = party(Campaign::with_wilhem().with_finds(13));
        let mut deal = Vec::new();
        for (i, id) in all.iter().enumerate() {
            deal.push(g.campaign.keepsake(id));
            take(&mut g, &h, id, None);
            assert_eq!(g.checkpoint, g.snapshot(), "{id} cannot be saved");
            if i % 12 == 0 {
                reloaded(&g.checkpoint);
            }
        }
        for round in deal.chunks(24) {
            let kinds: HashSet<_> = round.iter().collect();
            assert_eq!(kinds.len(), round.len());
            assert_eq!(round, &deal[..round.len()]);
        }
        let c = reloaded(&g.checkpoint);
        for id in &all {
            assert!(inside(&c, id).is_empty(), "{id}");
        }
        for item in &deal[..24] {
            let n = deal.iter().filter(|i| *i == item).count();
            let held = c.bag.count(*item) + c.stash[*item as usize];
            assert!(usize::from(held) >= n && n >= 4, "{item:?} {held} of {n}");
        }
    }

    /// The same find may lie at a stall, in storage, with a companion who left
    /// or behind in the Middle Ages. A chest that deals it again gives a copy
    /// of its own, and the order does not change.
    #[test]
    fn a_find_that_is_somewhere_already_comes_as_another_copy() {
        use prague::Room::Place;
        type Hide = fn(&mut Campaign, inventory::Piece);
        let storage: Hide = |c, p| {
            c.stash[p.item as usize] += 1;
            c.stored.0.push(p);
        };
        let pack: Hide = |c, p| {
            c.bag.add(p.item, 1);
            c.bag.pieces.0.push(p);
        };
        let friend: Hide = |c, p| {
            c.party.others[0].bag.add(p.item, 1);
            c.party.others[0].bag.pieces.0.push(p);
        };
        let gone: Hide = |c, p| {
            let erik = c.journey.story.hex.erik.as_mut().unwrap();
            erik.bag.add(p.item, 1);
            erik.bag.pieces.0.push(p);
        };
        let past: Hide = |c, p| {
            let old = c.journey.story.legacy.as_mut().unwrap();
            old.pack.add(p.item, 1);
            old.pack.pieces.0.push(p);
        };
        let left = |c: &Campaign| c.journey.story.hex.erik.is_some();
        for (name, c, hide) in [
            ("storage", story(left), storage),
            ("pack", story(left), pack),
            ("friend", story(left), friend),
            ("gone", story(left), gone),
            ("past", story(|c| c.journey.room == Place(84)), past),
        ] {
            let all = places();
            let mut c = c;
            // The first nine never repeat a stall, so take the tenth's stall mate.
            let bought = merchant(c.loot_seed, Stall::Smith);
            let i = (0..24).find(|&i| later(c.loot_seed, i) == bought).unwrap();
            assert!(i >= 9);
            let id = &all[i];
            assert_eq!(c.keepsake(id), bought);
            let twin = c
                .fresh_piece(&c.pickup_source(Some(id), 0), bought)
                .unwrap();
            hide(&mut c, twin);
            assert!(c.valid(), "{name}");
            assert_eq!(c.keepsake(id), bought, "{name}");
            let (mut g, h) = party(reloaded(&c));
            take(&mut g, &h, id, None);
            assert_eq!(g.checkpoint, g.snapshot(), "{name}");
            let c = reloaded(&g.checkpoint);
            let copies: Vec<_> = c
                .live_pieces()
                .chain(c.away_pieces())
                .filter(|p| p.item == bought)
                .map(|p| p.mark)
                .collect();
            assert!(copies.contains(&twin.mark) && copies.len() >= 2, "{name}");
            assert_eq!(copies.iter().collect::<HashSet<_>>().len(), copies.len());
        }
    }

    /// The real rooms, set up as the game does it after loading a save. In each
    /// one an older version emptied the first chest, took one thing from the
    /// second and only opened the third.
    #[test]
    #[ignore = "uses the local game archives"]
    fn installed_chests_keep_to_the_deal() {
        let root = std::env::var_os("VTM_DATA").unwrap();
        let mut install = Install::open(std::path::Path::new(&root)).unwrap();
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut met = 0;
        for (here, mut c) in saves() {
            let seed = c.loot_seed;
            let level = c.scene().0;
            // The labyrinth is made of closed rooms. Take its passages until
            // the chest is there.
            let mut ways = [2, 10, 11, 12, 13, 14, 15].into_iter();
            while here == "jos3_15_1" && full(&enter(&mut install, &c).0, &here).is_empty() {
                c = c.enter(prague::Room::Place(38), ways.next().unwrap());
            }
            let (g, r) = enter(&mut install, &c);
            let fresh = full(&g, &here);
            let all: Vec<_> = places().into_iter().filter(|id| of(id, &here)).collect();
            assert!(fresh.iter().map(|f| &f.1).eq(&all), "{here} {fresh:?}");
            met += all.len();
            for (_, id, loot) in &fresh {
                let find = later(seed, place(id).unwrap());
                // A relic lies in a chest beside the find. A jewel or a tome
                // gives way to it.
                let relic = !c.relic_at(id, "", &mut Vec::new()).is_empty();
                assert!(relic || loot.contains(&(find, 1)), "{id} {loot:?}");
            }
            let mut rest = Vec::new();
            for ((i, id, _), taken) in fresh.iter().zip([usize::MAX, 1, 0]) {
                let t = &r.world.things[g.sites[*i].key];
                let mut loot = contents(t, id, &level, seed, alone(id, seed)).unwrap().loot;
                let source = inventory::rewards::placed(&level, id);
                for (item, n) in loot.drain(..taken.min(loot.len())) {
                    c.receive(&source, item, n);
                    c.searched.entry(id.clone()).or_default().push(item);
                }
                if taken == 1 && !loot.is_empty() {
                    c.armoury.partial.push(id.clone());
                }
                rest.push(loot);
            }
            // A relic that came to the game later lies on top, also in a chest
            // that was emptied before.
            for ((_, id, _), loot) in fresh.iter().zip(&mut rest) {
                c.relic_at(id, "", loot);
            }
            let (mut g, _) = enter(&mut install, &reloaded(&c));
            let now = full(&g, &here);
            let known = |id: &String| all.iter().position(|a| a == id).filter(|&k| k < 2);
            for (i, id, loot) in &now {
                match known(id) {
                    Some(k) => assert_eq!(*loot, rest[k], "{id}"),
                    None => assert!(fresh.iter().any(|f| f.1 == *id && f.2 == *loot), "{id}"),
                }
                g.panel = Panel::Loot(*i);
                g.take_loot(&h, None);
                assert!(g.sites[*i].used, "{id}");
            }
            let gone = rest.iter().take(2).filter(|r| r.is_empty()).count();
            assert_eq!(now.len() + gone, all.len(), "{here}");
            let (g, _) = enter(&mut install, &reloaded(&g.snapshot()));
            assert!(full(&g, &here).is_empty(), "{here}");
        }
        assert_eq!(met, 108);
    }
    /// This room with everything in it.
    fn enter(install: &mut Install, c: &Campaign) -> (Gate, Running) {
        let (level, scene) = c.scene();
        let mut world = install
            .chronicle_location(level.as_bytes(), Some(scene.as_bytes()), 0, b"christof")
            .unwrap();
        assert!(Gate::new(1, c.clone(), None).stage_company(install, &mut world));
        let mut r = crate::game::rehearsal_unseen(install, world);
        let mut g = Gate::new(1, c.clone(), None);
        g.prepare_unseen(&mut r, install);
        (g, r)
    }
    fn of(id: &str, stem: &str) -> bool {
        id.split('#').next() == Some(stem)
    }
    /// Site, identity and content of a chest.
    type Found = (usize, String, Vec<(Item, u16)>);
    /// The chests from this file that still hold something.
    fn full(g: &Gate, stem: &str) -> Vec<Found> {
        let chest = |(i, s): (usize, &Site)| {
            let id = g.map.pickups.get(&s.key)?.id.clone();
            let ours = s.kind == SiteKind::Loot && of(&id, stem) && place(&id).is_some();
            ours.then(|| (i, id, s.loot.clone()))
        };
        let mut all: Vec<_> = g.sites.iter().enumerate().filter_map(chest).collect();
        all.sort_by_key(|(_, id, _)| place(id));
        all
    }

    #[test]
    fn a_book_with_a_wrong_deal_is_refused() {
        let mut c = Campaign::with_wilhem().with_finds(13);
        assert!(!serde_json::to_string(&c).unwrap().contains("dealt"));
        c.search("mon1_8_2#15", Item::Gold);
        c.search("mon1_8_2#16", Item::Gold);
        // A barrel is no part of the deal.
        assert_eq!(c.armoury.dealt, ["mon1_8_2#15"]);
        assert!(c.valid());
        let mut twice = c.clone();
        twice.armoury.dealt.push("mon1_8_2#15".into());
        assert!(!twice.valid());
        c.armoury.dealt.push("mon2_8_2#14".into());
        assert!(!c.valid());
    }
}
