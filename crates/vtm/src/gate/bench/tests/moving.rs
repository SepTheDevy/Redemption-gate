//! Gear on the move: into storage and back, to a companion and back, and the
//! searched and sorted lists it is picked from.
use super::*;
use party::Partner;
use std::collections::BTreeSet;

/// The Armoury with three companions who carry their own gear.
fn company() -> (Gate, Handle) {
    let (mut g, h) = armoury();
    g.campaign.party.others = Partner::cast(false);
    g.turns = vec![Default::default(); g.team() - 1];
    for k in 1..g.team() {
        let mut u = Unit::new(1 + k as i32, k, Kind::Christof, [0.; 3], 0);
        u.person = Some(g.campaign.party.others[k - 1].person);
        g.units.push(u);
    }
    (g, h)
}

/// A cursed coat with rolled stats and a gem in each of its four sockets.
fn treasure() -> Piece {
    Piece {
        slots: 4,
        stones: [Some(Rain), Some(Ford), Some(Thorn), Some(Ward)],
        ..rolled(Mail, |p| p.curse.is_some())
    }
}

/// Everything the company owns, wherever it is: each rolled copy without its
/// gems, and how many there are of every item. Gems in sockets and rounds in
/// guns count as well.
fn estate(c: &Campaign) -> (Vec<Piece>, Vec<usize>) {
    use ballistics::Equipment;
    let bags = || std::iter::once(&c.bag).chain(c.party.others.iter().map(|m| &m.bag));
    let mut total = c.stash.map(usize::from).to_vec();
    for b in bags() {
        for &i in Item::ALL {
            total[i as usize] += usize::from(b.count(i));
        }
        for gun in Gun::ALL {
            total[gun.ammo() as usize] += usize::from(b.load(gun).total());
        }
    }
    let mut pieces = bags()
        .flat_map(|b| &b.pieces.0)
        .chain(&c.stored.0)
        .copied()
        .collect::<Vec<_>>();
    for p in &mut pieces {
        for gem in p.stones.iter_mut().filter_map(Option::take) {
            total[gem as usize] += 1;
        }
        p.worn = false;
    }
    pieces.sort_by_key(|p| p.mark);
    (pieces, total)
}

/// Whether every copy is counted where it lies and exists only once.
fn sound(c: &Campaign) -> bool {
    c.bag.valid()
        && c.party.others.iter().all(|m| m.bag.valid())
        && c.stored.valid(|i| c.stash[i as usize], |_| false)
        && c.unique_pieces()
}

#[test]
fn a_stored_piece_comes_back_as_it_was() {
    let (mut g, h) = armoury();
    let p = treasure();
    assert!(p.stats[0].is_some() && p.curse.is_some());
    // An ordinary coat and another rolled one lie beside it.
    let other = copy(Mail, 1_000_000, 2);
    g.campaign.bag.add(Mail, 1);
    own(&mut g, other);
    own(&mut g, p);
    // The first save fills the bar and numbers what is owned. Moving a thing
    // about does not make it a new find.
    g.save(false);
    let before = g.campaign.clone();
    g.edit_bench(&h, E::Select(p.mark));
    g.edit_bench(&h, E::Store(p.mark));
    assert_eq!(g.hud.bench.message, "Chain mail  /  Stored with its gems");
    let c = &g.campaign;
    assert_eq!((c.bag.count(Mail), c.stash[Mail as usize]), (2, 1));
    assert_eq!(c.bag.pieces.0, [other]);
    assert_eq!(c.stored.0, [p]);
    assert_eq!(estate(c), estate(&before));
    let loaded = Campaign::decode(&serde_json::to_vec(c).unwrap()).unwrap();
    assert_eq!(loaded, *c, "a saved game keeps it in storage");
    g.edit_bench(&h, E::Shelf(Shelf::Store));
    assert_eq!(listed(&g), [p.mark]);
    g.edit_bench(&h, E::Store(p.mark));
    assert_eq!(g.hud.bench.message, "Chain mail  /  Retrieved");
    assert_eq!(g.campaign, before);
    let shown = (g.hud.bench.shelf, g.hud.bench.mark);
    assert_eq!(shown, (Shelf::Pack, Some(p.mark)), "ready to be worn");
}

#[test]
fn a_piece_handed_to_a_companion_and_back_is_as_it_was() {
    let (mut g, h) = company();
    let p = treasure();
    own(&mut g, copy(Mail, 1_000_000, 1));
    own(&mut g, p);
    g.save(false);
    let before = g.campaign.clone();
    g.edit_bench(&h, E::Select(p.mark));
    for asking in [true, false, true] {
        g.edit_bench(&h, E::Give(p.mark));
        assert_eq!(g.hud.bench.giving, asking, "the same button cancels");
        assert_eq!(g.campaign, before);
    }
    g.edit_bench(&h, E::Hand(p.mark, Person::Serena));
    assert_eq!(g.hud.bench.message, "Sent to Serena");
    assert!(!g.hud.bench.giving);
    let c = &g.campaign;
    assert!(sound(c));
    assert_eq!(estate(c), estate(&before));
    assert_eq!(c.bag.count(Mail), 1);
    assert_eq!(c.bag.by_mark(p.mark), None);
    for (now, old) in c.party.others.iter().zip(&before.party.others) {
        if now.person == Person::Serena {
            assert_eq!(now.bag.by_mark(p.mark), Some(p));
            assert_eq!(now.bag.count(Mail), old.bag.count(Mail) + 1);
        } else {
            assert_eq!(now.bag, old.bag, "{:?} got nothing", now.person);
        }
    }
    // She puts it on and off again, then returns it.
    let serena = c.party.index(Person::Serena).unwrap();
    g.take_control(serena);
    g.open_bench(None);
    g.edit_bench(&h, E::Wear(p.mark));
    let worn = Piece { worn: true, ..p };
    assert_eq!(g.campaign.bag.by_mark(p.mark), Some(worn));
    g.edit_bench(&h, E::Wear(p.mark));
    g.edit_bench(&h, E::Hand(p.mark, Person::Christof));
    assert_eq!(g.hud.bench.message, "Sent to Christof");
    g.take_control(serena);
    // Only her note of the coat that came off last is new.
    let mut others = g.campaign.party.others.iter_mut();
    let bag = &mut others.find(|o| o.person == Person::Serena).unwrap().bag;
    assert_eq!(std::mem::take(&mut bag.last_worn), [(Mail, p.mark)]);
    g.campaign.bars = before.bars.clone(); // hers came when she took the lead
    assert_eq!(g.campaign, before);
}

#[test]
fn the_storage_window_and_the_pack_move_the_same_gear() {
    let (mut g, h) = company();
    let p = treasure();
    own(&mut g, p);
    g.campaign.bag.add(Mail, 1);
    g.save(false);
    let before = g.campaign.clone();
    g.panel = Panel::Camp;
    g.storage(&h, Mail, 1, true);
    assert_eq!(g.campaign.bag.pieces.0, [p], "the ordinary coat goes first");
    g.storage(&h, Mail, 1, true);
    assert_eq!(g.campaign.bag.count(Mail), 0);
    assert_eq!(g.campaign.stored.0, [p]);
    assert_eq!(estate(&g.campaign), estate(&before));
    g.storage(&h, Mail, 2, false);
    assert_eq!(g.campaign, before);
    g.panel = Panel::Inventory;
    let serena = g.campaign.party.index(Person::Serena).unwrap();
    for to in [Person::Serena, Person::Christof] {
        g.transfer(&h, to, Mail);
        assert_eq!(g.campaign.bag.pieces.0, [p], "the ordinary coat goes first");
        g.transfer(&h, to, Mail);
        assert_eq!(g.campaign.bag.pieces.0, []);
        let ally = &g.campaign.party.others[serena - 1];
        assert_eq!((ally.person, ally.bag.by_mark(p.mark)), (to, Some(p)));
        assert!(sound(&g.campaign));
        assert_eq!(estate(&g.campaign), estate(&before));
        g.take_control(serena);
    }
    g.campaign.bars = before.bars.clone(); // hers came when she took the lead
    assert_eq!(g.campaign, before);
}

#[test]
fn a_refused_move_says_why_and_leaves_every_bag_alone() {
    use Person::{Pink, Serena};
    let none: fn(&mut Gate) = |_| ();
    let worn: fn(&mut Gate) = |g| assert!(g.campaign.bag.wear_piece(11));
    let fight: fn(&mut Gate) = |g| g.phase = Phase::Player;
    let stored: fn(&mut Gate) = |g| g.campaign.bank_piece(11, false).map(|_| ()).unwrap();
    let heavy: fn(&mut Gate) = |g| {
        g.campaign.bank_piece(11, false).unwrap();
        g.campaign.bag.add(Arrow, 599);
        g.hud.bench.shelf = Shelf::Store;
    };
    let full: fn(&mut Gate) = |g| {
        g.campaign.stash[Mail as usize] = u16::MAX;
        for m in &mut g.campaign.party.others {
            m.bag.add(Mail, u16::MAX);
        }
    };
    let combat = "Change equipment, fit gems and read scrolls between fights.";
    for (change, button, reason) in [
        (worn, E::Hand(11, Serena), "Unequip it first."),
        (worn, E::Store(11), "Unequip it first."),
        (none, E::Hand(99, Serena), "Select an item."),
        (none, E::Store(99), "Select an item."),
        (stored, E::Hand(11, Serena), "Select an item."),
        (none, E::Hand(11, Pink), "Choose a companion."),
        (full, E::Hand(11, Serena), "Pack full."),
        (full, E::Store(11), "Storage full."),
        (heavy, E::Store(11), "Too heavy. Store another item first."),
        (fight, E::Hand(11, Serena), combat),
        (fight, E::Store(11), combat),
    ] {
        let (mut g, h) = company();
        own(&mut g, Piece::example(Mail, 11, Rain));
        change(&mut g);
        let before = g.campaign.clone();
        g.edit_bench(&h, button);
        assert_eq!(g.hud.bench.message, reason, "{button:?}");
        assert_eq!(g.campaign, before, "{button:?}: {reason}");
    }
}

#[test]
fn searching_and_sorting_show_every_match_once_and_move_nothing() {
    let (mut g, h) = armoury();
    // One for each place on the body, so that all of it can be worn.
    let gear = [
        copy(Helm, 1_000_001, 1),
        treasure(),
        Piece::example(Boots, 1_000_002, Rain),
        copy(Sword, 1_000_003, 2),
        copy(Shield, 1_000_004, 0),
        copy(Ring, 1_000_005, 0),
    ];
    for p in gear {
        own(&mut g, p);
    }
    type Wanted = fn(&Piece) -> bool;
    let queries: [(&str, Wanted); 5] = [
        ("", |_| true),
        ("chain", |p| p.item == Mail),
        ("open", |p| {
            p.stones.iter().flatten().count() < p.slots.into()
        }),
        (Rain.name(), |p| p.stones.contains(&Some(Rain))),
        ("no such gear", |_| false),
    ];
    let check = |g: &mut Gate, shelf: Shelf| {
        let before = g.campaign.clone();
        g.edit_bench(&h, E::Shelf(shelf));
        for (query, wanted) in queries {
            let marks = gear.iter().filter(|p| wanted(p)).map(|p| p.mark);
            let marks = marks.collect::<BTreeSet<_>>();
            search(g, query);
            for _ in 0..5 {
                let label = g.hud.bench.sort_label();
                let list = listed(g);
                assert_eq!(list.len(), marks.len(), "{query} by {label} on {shelf:?}");
                assert!(list.iter().all(|m| marks.contains(m)), "{query} by {label}");
                g.edit_bench(&h, E::Sort);
            }
        }
        g.edit_bench(&h, E::Clear);
        assert_eq!(listed(g).len(), gear.len());
        assert_eq!(g.campaign, before);
    };
    check(&mut g, Shelf::Pack);
    for p in gear {
        g.edit_bench(&h, E::Wear(p.mark));
    }
    check(&mut g, Shelf::Worn);
    for p in gear {
        g.edit_bench(&h, E::Shelf(Shelf::Pack));
        g.edit_bench(&h, E::Wear(p.mark));
        g.edit_bench(&h, E::Store(p.mark));
    }
    check(&mut g, Shelf::Store);
}

#[test]
fn nothing_is_lost_or_doubled_however_the_buttons_are_pressed() {
    // What the window says when a button has done something.
    const DONE: [&str; 10] = [
        "Equipped",
        "Removed",
        "Stored with its gems",
        "Retrieved",
        "Sent to Christof",
        "Sent to Wilhem",
        "Sent to Serena",
        "Sent to Erik",
        " fitted ",
        " returned to your pack",
    ];
    let gems = [Rain, Ford, Thorn, Ward];
    let (mut g, h) = company();
    let mut marks = 0;
    for item in [
        Helm, Mail, Quilted, Boots, Sword, Dagger, Shield, Bow, Ring, Revolver,
    ] {
        g.campaign.bag.add(item, 1);
        for slots in [0, item.capacity()] {
            marks += 1;
            own(&mut g, copy(item, marks, slots));
        }
    }
    for &item in Item::RELICS {
        marks += 1;
        own(&mut g, copy(item, marks, item.capacity()));
    }
    for gem in gems {
        g.campaign.bag.add(gem, 3);
    }
    g.campaign.bag.add(Cartridges, 20);
    assert!(g.campaign.bag.reload(Gun::Revolver) > 0);
    let all = estate(&g.campaign);
    let mut told = BTreeSet::new();
    let mut seed = 1_u32;
    let mut pick = |n: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % n
    };
    for _ in 0..4000 {
        let mark = 1 + pick(marks as usize) as u64;
        let gem = gems[pick(4)];
        let button = match pick(15) {
            0 => E::Shelf([Shelf::Pack, Shelf::Worn, Shelf::Store][pick(3)]),
            1 => E::Select(mark),
            2 => E::Sort,
            3 => E::Page(pick(2) == 0, [1, -1][pick(2)]),
            4 => E::Give(mark),
            5 | 6 => E::Hand(mark, g.campaign.party.others[pick(3)].person),
            7 | 8 => E::Store(mark),
            9 => E::Wear(mark),
            10 | 11 => E::Set(mark, gem),
            12 => E::Lift(mark, pick(4)),
            13 => [E::Compare, E::Trial, E::Triggers, E::Clear, E::Choose(gem)][pick(5)],
            _ => {
                g.take_control(pick(4));
                g.open_bench(None);
                search(&mut g, ["", "chain", "open", "worn"][pick(4)]);
                continue;
            }
        };
        let old = g.campaign.clone();
        g.edit_bench(&h, button);
        let c = &g.campaign;
        let said = &g.hud.bench.message;
        assert!(sound(c), "{button:?}: {said}");
        assert_eq!(estate(c), all, "{button:?}: {said}");
        let done = DONE.iter().any(|d| said.contains(d));
        assert_eq!(done, *c != old, "{button:?}: {said}");
        let list = listed(&g);
        assert_eq!(list.iter().collect::<BTreeSet<_>>().len(), list.len());
        match g.hud.bench.mark {
            Some(m) => assert!(list.contains(&m), "{button:?} selects hidden gear"),
            None => assert!(list.is_empty(), "{button:?} selects nothing"),
        }
        told.insert(said.clone());
    }
    for d in DONE {
        assert!(told.iter().any(|m| m.contains(d)), "{d} never happened");
    }
}

/// The eight named relics move like any other piece. There is one of each
/// before and after, whoever carries it and however often the game is saved.
#[test]
fn a_named_relic_goes_everywhere_and_stays_the_only_one() {
    let (_, h) = armoury();
    let mut g = Gate::new(1, Campaign::with_wilhem(), None);
    for (k, p) in [Person::Christof, Person::Wilhem].into_iter().enumerate() {
        let mut u = Unit::new(1 + k as i32, k, Kind::Christof, [0.; 3], 0);
        u.person = Some(p);
        g.units.push(u);
    }
    g.phase = Phase::Explore;
    for (n, &item) in Item::RELICS.iter().enumerate() {
        // Wilhem already carries his heirloom on joining. Use the same
        // numbered copy as the other test pieces throughout this exercise.
        if item == Item::Conrad {
            let mut gone = inventory::Stock::default();
            assert!(g.campaign.party.others[0].bag.move_one(item, &mut gone));
        }
        own(&mut g, copy(item, 1 + n as u64, item.capacity()));
    }
    g.open_bench(None);
    let all = estate(&g.campaign);
    let check = |g: &Gate| {
        let c = &g.campaign;
        assert!(sound(c) && c.valid());
        assert_eq!(estate(c), all);
        let saved = serde_json::to_vec(c).unwrap();
        assert_eq!(Campaign::decode(&saved).unwrap(), *c);
    };
    for (n, &item) in Item::RELICS.iter().enumerate() {
        let mark = 1 + n as u64;
        // Put on, taken off and laid into the camp storage by the Armoury.
        for button in [E::Wear(mark), E::Wear(mark), E::Store(mark)] {
            g.edit_bench(&h, button);
            check(&g);
        }
        assert_eq!(
            (g.campaign.bag.count(item), g.campaign.stored.0.len()),
            (0, 1)
        );
        g.edit_bench(&h, E::Shelf(Shelf::Store));
        assert_eq!(listed(&g), [mark]);
        // Back through the storage window, then over to Wilhem and back.
        g.panel = Panel::Camp;
        g.storage(&h, item, 1, false);
        check(&g);
        assert_eq!(g.campaign.bag.by_mark(mark).unwrap().item, item);
        g.panel = Panel::Inventory;
        for to in [Person::Wilhem, Person::Christof] {
            g.transfer(&h, to, item);
            check(&g);
            assert_eq!(g.campaign.bag.count(item), 0);
            assert_eq!(g.campaign.party.others[0].bag.count(item), 1);
            g.take_control(1);
        }
        g.open_bench(None);
    }
}

/// Whoever hands pieces out one by one keeps the place in the list.
#[test]
fn a_piece_sent_away_leaves_its_neighbour_selected() {
    let (mut g, h) = company();
    for mark in 1..=40 {
        own(&mut g, copy(Mail, mark, 1));
    }
    let all = listed(&g);
    let at = 3 * ROWS + 2;
    g.hud.bench.left = 3;
    g.edit_bench(&h, E::Select(all[at]));
    let who = g.campaign.party.others[0].person;
    g.edit_bench(&h, E::Hand(all[at], who));
    let b = &g.hud.bench;
    assert_eq!((b.mark, b.left), (Some(all[at + 1]), 3), "{}", b.message);
}
