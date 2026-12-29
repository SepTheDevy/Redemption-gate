//! The Armoury's buttons, pressed through the same function as in the game.
use super::*;
use Edit as E;
use Item::*;
use inventory::{Bag, District, affix::Curse};
use vtm_game::rpg::dark_ages::Edge;
use wonders::{Cue, Gift};
mod moving;

/// An open Armoury between two encounters. The pack holds nothing yet.
fn armoury() -> (Gate, Handle) {
    let mut g = Gate::new(1, Campaign::default(), None);
    g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
    g.phase = Phase::Explore;
    g.campaign.bag = Bag::empty();
    g.open_bench(None);
    (g, Handle(crate::live::Live::new(Default::default())))
}

/// A copy with empty sockets.
fn copy(item: Item, mark: u64, slots: u8) -> Piece {
    let mut p = Piece::example(item, mark, Thorn);
    p.slots = slots;
    p.stones = [None; 4];
    // Such a mark has no line of its own by the old rules.
    p.edition = 0;
    p
}

fn own(g: &mut Gate, p: Piece) {
    g.campaign.bag.add(p.item, 1);
    g.campaign.bag.pieces.0.push(p);
}

/// The marks in the list on the left, from top to bottom.
fn listed(g: &Gate) -> Vec<u64> {
    let v = g.campaign.by_shelf(&g.hud.bench);
    v.into_iter().map(|p| p.mark).collect()
}

fn search(g: &mut Gate, query: &str) -> Vec<u64> {
    g.hud.bench.query = query.into();
    g.search_bench();
    listed(g)
}

/// The first old copy without sockets that rolls what a test needs.
fn rolled(item: Item, wanted: impl Fn(&Piece) -> bool) -> Piece {
    let old = |k| Piece {
        edition: 0,
        ..Piece::roll(item, District::Prague, k)
    };
    (1..100_000)
        .map(old)
        .find(|p| p.slots == 0 && wanted(p))
        .unwrap()
}

#[test]
fn a_bargain_is_found_by_its_kind_its_name_and_its_words() {
    let (mut g, _) = armoury();
    own(&mut g, copy(Mail, 11, 1));
    let p = relics::Bargain::Muzzle.piece();
    own(&mut g, p);
    for query in ["bargain", "bargains", "red muzzle", "first wound"] {
        assert_eq!(search(&mut g, query), [p.mark], "{query}");
    }
}

#[test]
fn fitting_a_gem_under_a_search_keeps_the_piece_selected() {
    let (mut g, h) = armoury();
    own(&mut g, copy(Mail, 11, 1));
    own(&mut g, copy(Mail, 12, 1));
    g.campaign.bag.add(Rain, 1);
    g.hud.bench.query = "open".into();
    g.edit_bench(&h, E::Select(11));
    g.edit_bench(&h, E::Set(11, Rain));
    assert_eq!(
        g.campaign.bag.by_mark(11).unwrap().stones[0],
        Some(Rain),
        "{}",
        g.hud.bench.message
    );
    assert_eq!(g.hud.bench.mark, Some(11), "the next click acts on this");
    assert_eq!(listed(&g), [12, 11]);
    let p = g.hud.bench.mark.unwrap();
    g.edit_bench(&h, E::Wear(p));
    assert!(g.campaign.bag.by_mark(11).unwrap().worn);
}

#[test]
fn taking_gear_off_under_a_search_keeps_it_selected() {
    let (mut g, h) = armoury();
    own(&mut g, copy(Mail, 11, 1));
    own(&mut g, copy(Sword, 12, 1));
    assert!(g.campaign.bag.wear_piece(11) && g.campaign.bag.wear_piece(12));
    g.hud.bench.query = "worn".into();
    g.edit_bench(&h, E::Select(11));
    g.edit_bench(&h, E::Wear(11));
    assert!(!g.campaign.bag.by_mark(11).unwrap().worn);
    assert_eq!(g.hud.bench.mark, Some(11));
}

#[test]
fn recovering_the_gem_that_was_searched_for_keeps_the_piece_selected() {
    let (mut g, h) = armoury();
    own(&mut g, Piece::example(Mail, 11, Rain));
    own(&mut g, Piece::example(Sword, 12, Rain));
    g.hud.bench.query = Rain.name().into();
    g.edit_bench(&h, E::Select(11));
    g.edit_bench(&h, E::Lift(11, 0));
    assert_eq!(g.campaign.bag.count(Rain), 1);
    assert_eq!(g.hud.bench.mark, Some(11));
}

#[test]
fn clearing_the_search_keeps_the_piece_selected() {
    let (mut g, h) = armoury();
    for mark in 1..=20 {
        own(&mut g, copy(Mail, mark, 1));
    }
    own(&mut g, copy(Sword, 21, 1));
    g.hud.bench.query = "sword".into();
    g.edit_bench(&h, E::Select(21));
    for mark in 22..=40 {
        own(&mut g, copy(Mail, mark, 1));
    }
    g.edit_bench(&h, E::Clear);
    assert_eq!(g.hud.bench.mark, Some(21));
    let first = g.hud.bench.left * ROWS;
    assert!(
        listed(&g)[first..first + ROWS].contains(&21),
        "on this page"
    );
}

#[test]
fn a_search_finds_the_names_written_on_the_card() {
    let gaps = rolled(Sword, |p| {
        p.quality == inventory::forge::Quality::Rare
            && p.stats.iter().flatten().any(|l| l.stat == Edge::Gap)
    });
    let cue = |c| move |p: &Piece| p.inscription().is_some_and(|r| r.cue == c);
    let hall = rolled(Sword, |p| {
        p.inscription().is_some_and(|r| r.gift == Gift::Daze)
    });
    let mut link = copy(Boots, 11, 2);
    link.stones = [Some(Ward), Some(Rain), None, None];
    let mut pair = copy(Boots, 12, 2);
    pair.stones = [Some(Ford), Some(Rain), None, None];
    let mut answer = copy(Boots, 13, 1);
    answer.stones[0] = Some(Hedge);
    let cases: [(Piece, &[&str]); 8] = [
        (
            gaps,
            &[
                "gaps",
                "armour gaps",
                "Armour  GAPS ",
                "armor gaps",
                "rare armour gaps sword",
                "sword armour gaps rare",
            ],
        ),
        (hall, &["empty hall", "mind empty hall"]),
        (rolled(Gloves, cue(Cue::Break)), &["break armour"]),
        (
            rolled(Ring, cue(Cue::Arm)),
            &["weapon arm", "hit the weapon arm"],
        ),
        (link, &["cursed link"]),
        (pair, &["sapphire pair"]),
        (
            answer,
            &[
                "disruption",
                "stop an attack",
                "loses 1d on their next attack",
            ],
        ),
        (
            rolled(Sword, |p| p.curse == Some(Curse::Glass)),
            &["glass", "curse of glass"],
        ),
    ];
    let mut missed = vec![];
    for (p, queries) in cases {
        for query in queries {
            let (mut g, _) = armoury();
            // Plain armour with an open socket. None of the names is on it.
            own(&mut g, copy(Mail, 1, 1));
            own(&mut g, p);
            if search(&mut g, query) != [p.mark] {
                missed.push(*query);
            }
        }
    }
    assert!(missed.is_empty(), "{missed:?}");
}

/// The Armoury shows the rule of a named relic instead of the bonuses that it
/// does not have, and finds it by its words.
#[test]
fn a_named_relic_shows_its_rule_and_takes_gems_like_any_piece() {
    let (mut g, h) = armoury();
    for (n, &item) in Item::RELICS.iter().enumerate() {
        own(&mut g, copy(item, 1 + n as u64, item.capacity()));
    }
    let coat = Item::RELICS.len() as u64 + 1;
    own(&mut g, copy(Mail, coat, 4));
    for (n, &item) in Item::RELICS.iter().enumerate() {
        let mark = 1 + n as u64;
        let (p, card) = (g.campaign.bag.by_mark(mark).unwrap(), item.card().unwrap());
        assert!(p.summary().starts_with("Named relic"), "{}", p.summary());
        assert!(!p.summary().contains("stat"), "{}", p.summary());
        for text in [card.rule, card.price]
            .into_iter()
            .filter(|s| !s.is_empty())
        {
            assert!(p.lines().iter().any(|l| l == text), "{text}");
        }
        for query in [item.name(), card.cue, card.result] {
            let found = search(&mut g, query);
            assert!(found.contains(&mark), "{query}");
            assert!(!found.contains(&coat), "{query}");
        }
    }
    for query in ["named relic", "trigger"] {
        assert_eq!(search(&mut g, query).len(), Item::RELICS.len(), "{query}");
    }
    search(&mut g, "");
    for _ in 0..5 {
        assert_eq!(listed(&g).len(), Item::RELICS.len() + 1);
        g.edit_bench(&h, E::Sort);
    }
    // Into every socket, and out of it again.
    for (n, &item) in Item::RELICS.iter().enumerate() {
        let mark = 1 + n as u64;
        let fits = Item::STONES.iter().filter(|i| i.cut().unwrap().fits(item));
        let gems = fits
            .copied()
            .take(item.capacity().into())
            .collect::<Vec<_>>();
        assert_eq!(gems.len(), usize::from(item.capacity()));
        for &gem in &gems {
            g.campaign.bag.add(gem, 1);
            g.edit_bench(&h, E::Set(mark, gem));
        }
        let p = g.campaign.bag.by_mark(mark).unwrap();
        assert_eq!(p.stones.iter().flatten().count(), gems.len(), "{item:?}");
        assert!(g.campaign.valid());
        for (socket, &gem) in gems.iter().enumerate() {
            g.edit_bench(&h, E::Lift(mark, socket));
            assert!(g.campaign.bag.take(gem));
            assert_eq!(g.campaign.bag.count(gem), 0);
        }
        assert_eq!(
            g.campaign.bag.by_mark(mark),
            Some(copy(item, mark, item.capacity()))
        );
    }
    // Five of a kind can be cut into one. That is only for loose gems.
    let before = g.campaign.clone();
    for &item in Item::RELICS {
        g.edit_bench(&h, E::Recut(item, Rain));
    }
    assert_eq!(g.campaign, before);
}

#[test]
fn a_single_word_of_the_search_keeps_its_own_meaning() {
    let (mut g, _) = armoury();
    let gaps = rolled(Sword, |p| {
        p.curse.is_none()
            && p.inscription().is_none()
            && p.stats.iter().flatten().any(|l| l.stat == Edge::Gap)
    });
    let mut link = copy(Boots, 11, 2);
    link.stones = [Some(Ward), Some(Rain), None, None];
    assert!(link.curse.is_none());
    let glass = rolled(Mail, |p| p.curse == Some(Curse::Glass));
    let open = copy(Shield, 12, 1);
    for p in [gaps, link, glass, open] {
        own(&mut g, p);
    }
    for (query, wanted) in [
        ("armour", glass),
        ("armor", glass),
        ("weapon", gaps),
        ("cursed", glass),
        ("linked", link),
        ("open", open),
        ("cursed armour", glass),
        ("open shield", open),
    ] {
        assert_eq!(search(&mut g, query), [wanted.mark], "{query}");
    }
    for query in [
        "open sword",
        "armour gaps shield",
        "gaps armour",
        "cursed weapon",
    ] {
        assert!(search(&mut g, query).is_empty(), "{query}");
    }
}

/// A new find of Prague. Edition 0 of the same copy is an old one.
fn found(item: Item, wanted: impl Fn(&Piece) -> bool) -> Piece {
    (1..=100_000)
        .map(|k| Piece::roll(item, District::Prague, k))
        .find(|p| wanted(p))
        .unwrap()
}

#[test]
fn a_search_finds_a_bargain_and_both_lines_of_a_pair() {
    let bargain = found(Boots, |p| p.bargain().is_some());
    let judas = bargain.bargain().unwrap();
    assert_eq!(judas.name(), "Judas Hand");
    let card = judas.card();
    let pair = found(Mail, |p| {
        p.paired() && p.inscriptions().nth(1).is_some_and(|r| r.gift.rare())
    });
    let [first, last] = [0, 1].map(|n| pair.inscriptions().nth(n).unwrap());
    // Beside them an old sword with one line, and a new one without any.
    let old = rolled(Sword, |p| {
        p.inscription()
            .is_some_and(|r| r.cue == Cue::Eye && !r.gift.rare())
    });
    let plain = found(Sword, |p| {
        p.rules().next().is_none() && p.bargain().is_none()
    });
    let (mut g, _) = armoury();
    for p in [bargain, pair, old, plain] {
        own(&mut g, p);
    }
    for query in ["bargain", "bargains", "judas hand", card.cue, card.result] {
        assert_eq!(search(&mut g, query), [bargain.mark], "{query}");
    }
    for query in ["pair", "pairs", "wonder"] {
        assert_eq!(search(&mut g, query), [pair.mark], "{query}");
    }
    for r in [first, last] {
        for query in [r.gift.name(), r.cue.label(), r.gift.effect()] {
            assert!(search(&mut g, query).contains(&pair.mark), "{query}");
        }
    }
    assert_eq!(search(&mut g, "trigger").len(), 3);
    assert_eq!(search(&mut g, "hit an eye"), [old.mark]);
}

/// Old and new gear in one bag. Every order of the list holds all of it, and
/// what was owned before reads as it always did.
#[test]
fn old_and_new_gear_lie_in_one_bag() {
    let (mut g, h) = armoury();
    let single = found(Mail, |p| {
        p.writing() == inventory::forge::Writing::Line { wonder: false }
    });
    let line = rolled(Gloves, |p| p.inscription().is_some());
    let blank = rolled(Gloves, |p| p.rules().next().is_none());
    let gear = [
        single,
        found(Boots, |p| p.bargain().is_some()),
        found(Mail, |p| p.paired()),
        Piece::roll(Femur, District::Prague, 7),
        line,
        blank,
    ];
    for p in gear {
        own(&mut g, p);
    }
    assert!(g.campaign.bag.valid());
    let mut all = gear.map(|p| p.mark);
    all.sort_unstable();
    for _ in 0..5 {
        let mut shown = listed(&g);
        shown.sort_unstable();
        assert_eq!(shown, all, "{}", g.hud.bench.sort_label());
        g.edit_bench(&h, E::Sort);
    }
    let r = line.inscription().unwrap();
    let text = format!("{} / {}", r.kind(), r.text());
    assert_eq!(line.lines().iter().filter(|l| **l == text).count(), 1);
    let motto = format!("{}  /  {}", r.kind(), r.text());
    assert_eq!(line.motto(), Some(motto));
    assert_eq!((blank.motto(), blank.inscription()), (None, None));
    // The same copies come back from a save, each with its own rules.
    let text = serde_json::to_string(&g.campaign.bag).unwrap();
    let bag: Bag = serde_json::from_str(&text).unwrap();
    for p in gear {
        let q = bag.by_mark(p.mark).unwrap();
        assert_eq!(q.edition, p.edition);
        assert!(q.rules().eq(p.rules()) && q.bargain() == p.bargain());
    }
}

#[test]
fn choosing_another_piece_keeps_a_gem_that_fits_it() {
    let (mut g, h) = armoury();
    own(&mut g, copy(Mail, 11, 1));
    own(&mut g, copy(Mail, 12, 1));
    g.campaign.bag.add(Thorn, 1);
    g.campaign.bag.add(Rain, 1);
    let gem = *g.campaign.loose().last().unwrap();
    g.open_bench(Some(gem));
    let other = if g.hud.bench.mark == Some(11) { 12 } else { 11 };
    g.edit_bench(&h, E::Select(other));
    assert_eq!(g.hud.bench.gem, Some(gem));
}

#[test]
fn a_new_search_only_lists_gear_that_fits_it() {
    let (mut g, h) = armoury();
    own(&mut g, copy(Mail, 11, 1));
    own(&mut g, copy(Mail, 12, 1));
    g.campaign.bag.add(Rain, 1);
    g.hud.bench.query = "mail".into();
    g.edit_bench(&h, E::Select(11));
    g.edit_bench(&h, E::Set(11, Rain));
    assert_eq!(listed(&g), [12, 11]);
    g.hud.bench.query = "open".into();
    g.search_bench();
    assert_eq!(listed(&g), [12]);
    assert_eq!(g.hud.bench.mark, Some(12));
}

#[test]
fn stored_gear_leaves_the_pack_even_under_a_search() {
    let (mut g, h) = armoury();
    own(&mut g, copy(Mail, 11, 1));
    own(&mut g, copy(Mail, 12, 1));
    g.campaign.bag.add(Rain, 1);
    g.hud.bench.query = "open".into();
    g.edit_bench(&h, E::Select(11));
    g.edit_bench(&h, E::Set(11, Rain));
    g.edit_bench(&h, E::Store(11));
    assert_eq!(listed(&g), [12]);
    assert_eq!(g.hud.bench.mark, Some(12));
    g.edit_bench(&h, E::Shelf(Shelf::Store));
    assert!(listed(&g).is_empty(), "no open socket in storage");
}

#[test]
fn another_gem_is_only_suggested_when_the_piece_needs_one() {
    let (mut g, h) = armoury();
    own(&mut g, copy(Mail, 11, 1));
    own(&mut g, copy(Sword, 12, 1));
    own(&mut g, copy(Sword, 13, 0));
    g.campaign.bag.add(Rain, 1);
    g.campaign.bag.add(Ward, 1);
    g.open_bench(Some(Ward));
    assert_eq!(g.hud.bench.mark, Some(11));
    g.edit_bench(&h, E::Select(13));
    assert_eq!(g.hud.bench.gem, Some(Ward), "it takes no gem at all");
    g.edit_bench(&h, E::Select(12));
    assert_eq!(g.hud.bench.gem, Some(Rain), "a sword does not take Ward");
}

#[test]
fn the_sort_button_names_the_order_of_the_list() {
    use inventory::forge::Quality::{self, *};
    let (mut g, h) = armoury();
    let line = (1..)
        .find_map(|k| Piece::example(Mail, k, Thorn).stats[0])
        .unwrap();
    let piece = |item, mark, quality: Quality, slots, stats| Piece {
        quality,
        stats: std::array::from_fn(|k| (k < stats).then_some(line)),
        ..copy(item, mark, slots)
    };
    // No two of the five orders are the same for these three.
    let gear = [
        piece(Helm, 1, Epic, 1, 2),
        piece(Mail, 2, Fine, 4, 1),
        piece(Sword, 3, Rare, 2, 3),
    ];
    for p in gear {
        own(&mut g, p);
    }
    let check = |g: &mut Gate, shelf: Shelf, presses: usize| {
        g.edit_bench(&h, E::Shelf(shelf));
        let (first, all) = (g.hud.bench.sort_label(), listed(g));
        for n in 1..=presses {
            let (label, order) = (g.hud.bench.sort_label(), listed(g));
            let expected = match label {
                "Newest" => [3, 2, 1],
                "Rarity" => [1, 3, 2],
                "Sockets" => [2, 3, 1],
                "Stats" => [3, 1, 2],
                "Slot" => [1, 2, 3],
                _ => unreachable!(),
            };
            assert_eq!(order, expected, "{label} on {shelf:?}");
            g.edit_bench(&h, E::Sort);
            assert_ne!(listed(g), order, "press {n} on {shelf:?} does nothing");
        }
        assert_eq!((g.hud.bench.sort_label(), listed(g)), (first, all));
    };
    check(&mut g, Shelf::Pack, 5);
    for mark in 1..=3 {
        g.edit_bench(&h, E::Shelf(Shelf::Pack));
        g.edit_bench(&h, E::Wear(mark));
    }
    check(&mut g, Shelf::Worn, 4);
    for mark in 1..=3 {
        g.edit_bench(&h, E::Shelf(Shelf::Pack));
        g.edit_bench(&h, E::Wear(mark));
        g.edit_bench(&h, E::Store(mark));
    }
    check(&mut g, Shelf::Store, 5);
}

#[test]
fn one_socket_or_round_is_not_written_as_several() {
    let (mut g, _) = armoury();
    for slots in 1..=4 {
        let sockets = ["1 socket", "2 sockets", "3 sockets", "4 sockets"][usize::from(slots) - 1];
        let mut worn = copy(Mail, u64::from(slots), slots);
        worn.stats = [None; 5];
        assert!(worn.lines()[0].ends_with(sockets), "{}", worn.lines()[0]);
        let title = format!("{}  /  0 stats  /  {sockets}", worn.quality.name());
        assert_eq!(worn.summary(), title);
        g.campaign.bag = Bag::empty();
        own(&mut g, worn);
        own(&mut g, copy(Quilted, 9, 1));
        assert!(g.campaign.bag.wear_piece(worn.mark));
        let other = g.campaign.bag.by_mark(9).unwrap();
        let (note, on) = g.socket_note(other).unwrap();
        assert!(
            note.starts_with("Worn") && note.ends_with(sockets),
            "{note}"
        );
        assert_eq!(on.map(|q| q.mark), Some(worn.mark));
    }
    let active = |rank| display::stat_tip(rank, "", false)[1].clone();
    assert_eq!(active(1), "Active 1 round in every five.");
    assert_eq!(active(2), "Active 2 rounds in every five.");
}

#[test]
fn recovering_a_gem_is_only_suggested_when_a_click_does_it() {
    let (mut g, h) = armoury();
    let hint = |g: &Gate, mark| {
        let c = &g.campaign;
        let mut gear = c.bag.pieces.0.iter().chain(&c.stored.0);
        let p = *gear.find(|p| p.mark == mark).unwrap();
        g.socket_note(p).map(|(note, _)| note)
    };
    let told = Some("Click a fitted gem to recover it.".to_owned());
    own(&mut g, copy(Mail, 1, 2));
    own(&mut g, Piece::example(Sword, 2, Rain));
    assert_eq!(hint(&g, 1), None, "two empty sockets");
    assert_eq!(hint(&g, 2), told);
    g.edit_bench(&h, E::Wear(1));
    g.edit_bench(&h, E::Wear(2));
    assert_eq!(hint(&g, 1), None, "two empty sockets, worn");
    assert_eq!(hint(&g, 2), told);
    g.phase = Phase::Player;
    assert_eq!(hint(&g, 2), None, "gems stay where they are during a fight");
    g.phase = Phase::Explore;
    g.edit_bench(&h, E::Lift(2, 0));
    assert_eq!(hint(&g, 2), None, "the gem is back in the pack");
    g.edit_bench(&h, E::Set(2, Rain));
    g.edit_bench(&h, E::Wear(2));
    g.edit_bench(&h, E::Store(2));
    g.edit_bench(&h, E::Shelf(Shelf::Store));
    assert_eq!(listed(&g), [2]);
    assert_eq!(
        hint(&g, 2),
        None,
        "a stored piece has to be retrieved first"
    );
}

#[test]
fn the_wheel_pages_the_list_under_the_mouse_on_a_wide_screen() {
    let (mut g, h) = armoury();
    g.display.pixels = (3360, 1440);
    for mark in 1..=20 {
        own(&mut g, copy(Mail, mark, 0));
    }
    for &gem in Item::STONES.iter().take(45) {
        g.campaign.bag.add(gem, 1);
    }
    g.open_bench(None);
    let pages = |g: &Gate| (g.hud.bench.left, g.hud.bench.right);
    assert_eq!(pages(&g), (0, 0));
    // The window stands in the middle of the screen. Its gem column starts at
    // 863 and the details of the chosen piece reach from 405 to there.
    let (left, _) = g.layout().center();
    let turn = |g: &mut Gate, x: i32, way: i32| {
        g.pointer(&h, (left + x, 400), MouseEventKind::Wheel(way));
        pages(g)
    };
    assert_eq!(turn(&mut g, 250, -1), (1, 0));
    assert_eq!(turn(&mut g, 700, -1), (2, 0));
    assert_eq!(turn(&mut g, 1000, -1), (2, 1));
    assert_eq!(turn(&mut g, 700, 1), (1, 1));
    assert_eq!(turn(&mut g, 1000, 1), (1, 0));
}

#[test]
fn the_wheel_leaves_the_gear_alone_while_the_scrolls_are_shown() {
    let (mut g, h) = armoury();
    for mark in 1..=20 {
        own(&mut g, copy(Mail, mark, 1));
    }
    for &gem in Item::STONES.iter().take(45) {
        g.campaign.bag.add(gem, 1);
    }
    g.open_bench(None);
    let chosen = |g: &Gate| (g.hud.bench.mark, g.hud.bench.gem);
    let before = chosen(&g);
    assert!(before.0.is_some() && before.1.is_some());
    g.edit_bench(&h, E::Tab(true));
    for x in [250, 1000] {
        g.pointer(&h, (x, 400), MouseEventKind::Wheel(-1));
    }
    assert_eq!(chosen(&g), before);
}

#[test]
fn every_link_of_a_piece_stands_between_its_sockets_and_the_buttons() {
    let mut p = copy(Mail, 11, 4);
    p.stones = [Some(Ward), Some(Rain), Some(Thorn), Some(Ford)];
    let rows = display::link_rows(p);
    assert_eq!(rows.len(), 3, "a cursed link and two pairs");
    for (k, ([x, y, w, height], text, _)) in rows.iter().enumerate() {
        assert!(*y >= 517 && y + height <= 567, "{text} is under a button");
        assert!(*x >= 417 && x + w <= 850, "{text} leaves its column");
        for ([left, above, width, _], other, _) in &rows[..k] {
            assert!(
                y - above >= 19 || *x >= left + width,
                "{text} covers {other}"
            );
        }
    }
}

#[test]
fn the_armoury_names_the_real_reason_when_gear_is_locked() {
    let (g, _) = armoury();
    assert_eq!(g.bench_lock(), None);
    type Change = fn(&mut Gate);
    let cases: [(Change, &str, &str); 3] = [
        (|g| g.phase = Phase::Player, "Combat", "between fights."),
        (
            |g| g.rules.stepping = true,
            "Exploring in turns",
            "Leave turns",
        ),
        (|g| g.timer = 300, "Action in progress", "Close this window"),
    ];
    for (change, label, advice) in cases {
        let (mut g, h) = armoury();
        own(&mut g, copy(Mail, 11, 1));
        g.edit_bench(&h, E::Select(11));
        change(&mut g);
        let (why, when) = g.bench_lock().unwrap();
        assert_eq!(why, label);
        assert!(when.contains(advice), "{label}: {when}");
        g.edit_bench(&h, E::Wear(11));
        assert!(!g.campaign.bag.by_mark(11).unwrap().worn);
        assert_eq!(g.hud.bench.message, when, "a click says the same");
    }
}

#[test]
fn a_click_on_a_fitted_gem_does_what_its_tooltip_says() {
    let (mut g, h) = armoury();
    own(&mut g, Piece::example(Mail, 11, Rain));
    g.edit_bench(&h, E::Store(11));
    g.edit_bench(&h, E::Shelf(Shelf::Store));
    assert_eq!(g.hud.bench.mark, Some(11));
    assert_eq!(g.socket_hint(), "Retrieve this piece first.");
    g.edit_bench(&h, E::Lift(11, 0));
    assert_eq!(g.hud.bench.message, "Retrieve this piece first.");
    assert_eq!(g.campaign.stored.0[0].stones[0], Some(Rain));
    g.edit_bench(&h, E::Store(11));
    g.phase = Phase::Player;
    let hint = g.socket_hint();
    assert_ne!(hint, "Click to return this gem to your pack.");
    g.edit_bench(&h, E::Lift(11, 0));
    assert_eq!(g.hud.bench.message, hint);
    g.phase = Phase::Explore;
    assert_eq!(g.socket_hint(), "Click to return this gem to your pack.");
    g.edit_bench(&h, E::Lift(11, 0));
    assert_eq!(g.campaign.bag.count(Rain), 1);
}

#[test]
fn the_fit_button_ignores_gear_that_comes_off_for_the_piece() {
    // Worn with Rain first, then the piece in the pack that Rain should go into.
    for (worn, chosen) in [
        (Mail, Mail),
        (Mail, Riding),
        (Shield, Halberd),
        (Sword, Bow),
        (Bow, Sword),
    ] {
        let (mut g, _) = armoury();
        own(&mut g, Piece::example(worn, 11, Rain));
        assert!(g.campaign.bag.wear_piece(11));
        let p = copy(chosen, 12, 1);
        own(&mut g, p);
        assert_eq!(g.fit_label(p, Rain), "Fit gem", "{worn:?} to {chosen:?}");
    }
}

#[test]
fn the_fit_button_does_not_promise_a_second_link_of_one_family() {
    let (mut g, _) = armoury();
    let mut boots = copy(Boots, 11, 2);
    boots.stones = [Some(Rain), Some(Ford), None, None];
    own(&mut g, boots);
    assert!(g.campaign.bag.wear_piece(11));
    let mut mail = copy(Mail, 12, 2);
    mail.stones[0] = Some(Rain);
    own(&mut g, mail);
    assert_eq!(g.fit_label(mail, Ford), "Fit  /  Link counts once");
    let note = g.pair_note(mail, Ford).unwrap();
    assert_eq!(note, "Pair    Other gear already gives this link");
    // Without the boots the pair in the armour is the only one.
    assert!(g.campaign.bag.wear_piece(11));
    assert_eq!(g.fit_label(mail, Ford), "Fit and link pair");
    let note = g.pair_note(mail, Ford).unwrap();
    assert_eq!(note, "Pair    +1 Move (m)");
    assert_eq!(g.pair_note(mail, Thorn), None);
}

#[test]
fn the_fit_button_warns_about_a_gem_that_is_already_active() {
    let (mut g, _) = armoury();
    own(&mut g, Piece::example(Boots, 11, Rain));
    assert!(g.campaign.bag.wear_piece(11));
    let mail = copy(Mail, 12, 1);
    own(&mut g, mail);
    assert_eq!(g.fit_label(mail, Rain), "Fit  /  No stacking");
    assert_eq!(g.fit_label(mail, Ford), "Fit gem");
}

#[test]
fn the_off_hand_dagger_is_worn_gear_here_too() {
    let (mut g, h) = armoury();
    own(&mut g, copy(Sword, 1, 1));
    own(&mut g, Piece::example(Dagger, 2, Rain));
    own(&mut g, Piece::example(Dagger, 3, Thorn));
    let bag = &mut g.campaign.bag;
    // Dagger 2 is the one worn last. The sword takes the hand from it.
    assert!(bag.wear_piece(2) && bag.wear_piece(1));
    bag.hold_dagger(true);
    assert_eq!(search(&mut g, "worn"), [2, 1]);
    g.edit_bench(&h, E::Shelf(Shelf::Worn));
    assert_eq!(search(&mut g, "").len(), 2);
    let held = g.campaign.bag.by_mark(2).unwrap();
    let (note, _) = g.socket_note(held).unwrap();
    assert_eq!(note, "Click a fitted gem to recover it.");
    // The dagger in the pack does not take its place in this forecast, so
    // neither its gem nor a link of the held one counts as other gear.
    assert_eq!(g.fit_label(held, Thorn), "Fit gem");
    assert_eq!(g.fit_label(held, Ford), "Fit and link pair");
}

#[test]
fn storing_a_piece_selects_its_neighbour_on_the_same_page() {
    let (mut g, h) = armoury();
    for mark in 1..=40 {
        own(&mut g, copy(Mail, mark, 1));
    }
    let all = listed(&g);
    let at = 3 * ROWS + 2;
    g.hud.bench.left = 3;
    g.edit_bench(&h, E::Select(all[at]));
    g.edit_bench(&h, E::Store(all[at]));
    assert_eq!(
        g.hud.bench.mark,
        Some(all[at + 1]),
        "{}",
        g.hud.bench.message
    );
    assert_eq!(g.hud.bench.left, 3);
    // Below the last piece there is nothing. The one above it follows.
    let last = all[all.len() - 1];
    g.edit_bench(&h, E::Select(last));
    g.edit_bench(&h, E::Store(last));
    assert_eq!(g.hud.bench.mark, Some(all[all.len() - 2]));
}
