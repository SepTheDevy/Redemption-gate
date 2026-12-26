use super::*;

fn site(k: usize, x: f32, loot: &[(Item, u16)]) -> Site {
    Site {
        stand: None,
        container: loot.len() > 1,
        key: 100 + k,
        id: 90 + k as i32,
        at: [x, 8., 0.],
        cell: 0,
        kind: SiteKind::Loot,
        name: "Supply barrel",
        loot: loot.to_vec(),
        used: false,
    }
}
/// Chests of the installed scenes have a name of their own in the save.
fn chest(k: usize) -> salvage::Pickup {
    salvage::Pickup {
        id: format!("cellar#{k}"),
        target: [80., 8., 0.],
        document: None,
        height: 0.,
    }
}
pub(super) fn chests() -> Vec<Site> {
    vec![
        site(0, 80., &[(Item::Mail, 1), (Item::Silver, 5)]),
        site(1, 40., &[(Item::Minor, 2)]),
        site(2, 200., &[(Item::Gold, 1), (Item::Flask, 1)]),
        site(3, 12. + REACH + 1., &[(Item::Major, 1)]),
    ]
}
pub(in crate::gate) fn cellar() -> (Gate, Handle) {
    let (mut g, h) = gate();
    g.sites = chests();
    for k in 0..4 {
        g.map.pickups.insert(100 + k, chest(k));
    }
    g.shelf.open(0);
    g.shelf.open(2);
    let feet = Holder::Ground(g.units[HERO].at);
    g.campaign
        .move_items(&[Pick::Kind(Item::Arrow, 4)], CHRISTOF, feet)
        .unwrap();
    (g, h)
}

#[test]
fn loot_lists_every_place_in_reach_with_a_heading() {
    let (mut g, h) = cellar();
    let list = g.loot_places();
    let feet = Holder::Ground(g.units[HERO].at);
    let from: Vec<Holder> = list.iter().map(|p| p.from).collect();
    let near = [feet, Holder::Site(1), Holder::Site(0), Holder::Site(2)];
    assert_eq!(from, near);
    assert_eq!(list[0].name, "Dropped items");
    assert_eq!(list[2].goods.len(), 2);
    assert!(list.iter().all(|p| !p.closed));
    // Shut, sealed or emptied.
    g.shelf.opened.clear();
    g.map.control_links.insert(2, 0);
    let list = g.loot_places();
    assert!(list[2].closed && list[2].goods.is_empty() && list.len() == 3);
    g.sites[1].used = true;
    assert_eq!(g.loot_places().len(), 2);
    // A fight lets one look and take nothing.
    g.phase = Phase::Player;
    assert_eq!(g.loot_places().len(), 2);
    let arrows = [(feet, Pick::Kind(Item::Arrow, 4))];
    let no = g.take(&h, &arrows, Person::Christof);
    assert_eq!(no, Err("Not during a fight.".into()));
}

#[test]
fn loot_from_several_places_is_one_save() {
    let (mut g, h) = cellar();
    let feet = Holder::Ground(g.units[HERO].at);
    let gold = g.campaign.bag.count(Item::Gold);
    let list = [
        (Holder::Site(0), Pick::Kind(Item::Mail, 1)),
        (Holder::Site(2), Pick::Kind(Item::Gold, 1)),
        (Holder::Site(2), Pick::Kind(Item::Flask, 1)),
        (feet, Pick::Kind(Item::Arrow, 4)),
    ];
    let mails = g.campaign.bag.count(Item::Mail);
    let m = g.take(&h, &list, Person::Wilhem).unwrap();
    assert_eq!((m.done.len(), m.refused.len(), g.shelf.saves), (4, 0, 1));
    // The coins go into the purse of the leader, the rest to Wilhem.
    assert_eq!(g.campaign.bag.count(Item::Gold), gold + 1);
    assert_eq!(g.campaign.count_in(WILHEM, Item::Gold), 0);
    assert_eq!(g.campaign.bag.count(Item::Mail), mails);
    assert!(g.campaign.valid());
    // One place is empty for good, the other keeps the rest.
    assert!(g.sites[2].used && !g.sites[0].used);
    assert_eq!(g.sites[0].loot, [(Item::Silver, 5)]);
    let c = &g.campaign;
    assert_eq!(c.searched["cellar#0"], [Item::Mail]);
    assert_eq!(c.searched["cellar#2"], [Item::Gold, Item::Flask]);
    assert_eq!(c.armoury.partial, ["cellar#0"]);
    // A chest takes nothing back.
    assert!(!g.can_undo() && g.campaign.ground.is_empty());
}

/// The rolled copy is the same whoever takes it and with either window.
#[test]
fn loot_rolls_the_same_as_the_old_window() {
    for i in [Item::Mail, Item::Sword, Item::Kettle] {
        let (mut old, h) = cellar();
        let (mut new, _) = cellar();
        for g in [&mut old, &mut new] {
            g.sites[0].loot = vec![(i, 1), (Item::Silver, 5)];
            g.campaign.bag.pieces.0.clear();
        }
        old.panel = Panel::Loot(0);
        old.take_loot(&h, None);
        let all = [Pick::Kind(i, 1), Pick::Kind(Item::Silver, 5)];
        let list = all.map(|p| (Holder::Site(0), p));
        new.take(&h, &list, Person::Christof).unwrap();
        assert!(old.sites[0].used && new.sites[0].used);
        // The old way puts away what is too heavy. The new one never does.
        assert_eq!(totals(&old.campaign), totals(&new.campaign));
        assert_eq!(old.campaign.searched, new.campaign.searched);
    }
}

#[test]
fn loot_respects_shut_chests_weight_and_distance() {
    let (mut g, h) = cellar();
    g.shelf.opened.clear();
    let mail = (Holder::Site(0), Pick::Kind(Item::Mail, 1));
    let r = g.take(&h, &[mail], Person::Christof);
    assert_eq!(r, Err("Open it first.".into()));
    let far = (Holder::Site(3), Pick::Kind(Item::Major, 1));
    assert!(g.take(&h, &[far], Person::Christof).is_err());
    g.shelf.open(0);
    // Too heavy: the coat stays, the coins go, the storage is untouched.
    let room = g.campaign.room_for(CHRISTOF, Item::Plate);
    g.campaign.bag.add(Item::Plate, room);
    while g.campaign.room_for(CHRISTOF, Item::Mail) > 0 {
        g.campaign.bag.add(Item::Mail, 1);
    }
    let stash = g.campaign.stash;
    let coins = (Holder::Site(0), Pick::Kind(Item::Silver, 5));
    let m = g.take(&h, &[mail, coins], Person::Christof).unwrap();
    assert_eq!((m.done.len(), m.refused.len()), (1, 1));
    assert_eq!(m.refused[0].reason, "Christof cannot carry more.");
    assert_eq!(g.sites[0].loot, [(Item::Mail, 1)]);
    assert!(g.campaign.stash == stash);
    g.shelf.open(2);
    // All of it, for somebody with free hands.
    let m = g.take_all(&h, Person::Wilhem).unwrap();
    assert_eq!(m.refused, []);
    assert!(g.loot_places().is_empty());
}

#[test]
fn loot_half_taken_chests_stay_open_after_a_reload() {
    let (mut g, h) = cellar();
    let mail = (Holder::Site(0), Pick::Kind(Item::Mail, 1));
    let coins = (Holder::Site(0), Pick::Kind(Item::Silver, 5));
    g.take(&h, &[mail], Person::Serena).unwrap();
    assert_eq!(g.campaign.searched["cellar#0"], [Item::Mail]);
    assert_eq!(g.campaign.armoury.partial, ["cellar#0"]);
    // A new level forgets what was opened, the save does not.
    g.shelf.opened.clear();
    g.take(&h, &[coins], Person::Serena).unwrap();
    assert_eq!(g.campaign.searched["cellar#0"], [Item::Mail, Item::Silver]);
    assert!(g.campaign.armoury.partial.is_empty() && g.sites[0].used);
    // Papers are read, not carried off.
    g.map.pickups.get_mut(&101).unwrap().document = Some(1);
    assert!(g.loot_places().iter().all(|p| p.from != Holder::Site(1)));
}

/// Older chests without a name are noted by their number on the level.
#[test]
fn loot_without_a_name_is_noted_on_the_level() {
    let (mut g, h) = cellar();
    g.map.pickups.clear();
    let mail = (Holder::Site(0), Pick::Kind(Item::Mail, 1));
    let coins = (Holder::Site(0), Pick::Kind(Item::Silver, 5));
    g.take(&h, &[mail], Person::Serena).unwrap();
    assert_eq!(g.campaign.level_mut().taken, [(100, Item::Mail)]);
    g.take(&h, &[coins], Person::Serena).unwrap();
    let level = g.campaign.level_mut();
    assert!(level.taken.is_empty() && level.opened == [100]);
}
