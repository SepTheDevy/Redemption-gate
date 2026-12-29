//! What the styles of the gem colours share: which stones count, when a style
//! sleeps and what a save keeps. The rules themselves are tested beside them.
use super::super::styles::{Manner, Memory};
use super::*;
use inventory::gems::Family;
use resume::tests::{refused, reloaded};

const SWORD: Kind = Kind::Resident(Resident::BoneSword);

/// Two stones of each colour that leave the dice of a sword fight alone.
fn quiet(family: Family) -> [Item; 2] {
    match family {
        Family::Emerald => [Item::Vine, Item::ThornKing],
        Family::Ruby => [Item::Fletching, Item::Cinder],
        Family::Sapphire => [Item::Mirror, Item::Silence],
        Family::Diamond => [Item::Sextant, Item::Canticle],
        Family::Bloodstone => [Item::Harvest, Item::Court],
    }
}

/// Hangs these stones on a hero who wears plain gloves, boots, a coat and a cap
/// for them, nine sockets in all. The first four go to four different pieces,
/// so no two of them form a pair. Everything else he has stays as it is.
pub(in crate::gate) fn stones(g: &mut Gate, h: &Handle, i: usize, stones: &[Item]) {
    const GEAR: [Item; 4] = [Item::Gloves, Item::Treads, Item::Cloth, Item::Helm];
    let bag = g.kit_bag_mut(i);
    for (n, item) in GEAR.into_iter().enumerate() {
        let mark = 0x57_0000 + n as u64;
        if bag.by_mark(mark).is_none() {
            bag.add(item, 1);
            bag.pieces.0.push(Piece {
                mark,
                edition: 0,
                slots: item.capacity(),
                stones: [None; 4],
                ..Piece::roll(item, District::Mines, mark)
            });
        }
        let own = bag.pieces.0.iter_mut().find(|p| p.mark == mark).unwrap();
        own.stones = [None; 4];
        if !own.worn {
            assert!(bag.wear_piece(mark));
        }
    }
    for &stone in stones {
        let least = |bag: &inventory::Bag| {
            let free = |n: &usize| {
                let p = bag.by_mark(0x57_0000 + *n as u64).unwrap();
                let used = p.stones.iter().flatten().count();
                used < usize::from(p.slots) && !p.stones.contains(&Some(stone))
            };
            let used = |n: &usize| {
                let p = bag.by_mark(0x57_0000 + *n as u64).unwrap();
                p.stones.iter().flatten().count()
            };
            (0..GEAR.len()).filter(free).min_by_key(used)
        };
        let n = least(bag).expect("no socket left");
        bag.add(stone, 1);
        assert!(bag.socket(0x57_0000 + n as u64, stone), "{stone:?}");
    }
    assert!(bag.valid());
    g.refit(h, i);
}

/// So many stones of one colour, see `stones`.
pub(in crate::gate) fn style(g: &mut Gate, h: &Handle, i: usize, family: Family, n: usize) {
    let [a, b] = quiet(family);
    stones(g, h, i, &[a, a, a, b, b][..n]);
}
/// One stone of each colour.
pub(in crate::gate) fn rosary(g: &mut Gate, h: &Handle, i: usize) {
    stones(g, h, i, &Family::ALL.map(|f| quiet(f)[0]));
}

#[test]
fn three_stones_of_a_colour_wake_a_style_and_five_make_it_whole() {
    let (mut g, h) = fight(&[SWORD]);
    for family in Family::ALL {
        for n in 0..=5 {
            style(&mut g, &h, 1, family, n);
            let c = g.colours(1);
            assert_eq!(usize::from(c.count(family)), n, "{family:?}");
            let awake = [c.three(family), c.any(), g.stone(1, family).is_some()];
            assert_eq!(awake, [n >= 3; 3], "{family:?} {n}");
            assert_eq!([c.five(family), g.whole(1, family)], [n >= 5; 2]);
            for other in Family::ALL {
                let own = other == family;
                assert_eq!(g.stone(1, other).is_some(), own && n >= 3);
            }
        }
        let stone = g.stone(1, family).unwrap();
        assert_eq!(stone.rule_name(), family.style().name);
        assert_eq!(stone.rule_cue(), Some(family.style().cue));
        assert_eq!(stone.promises(), family == Family::Ruby);
        assert!(g.relics_about() && !g.colours(0).any() && !g.colours(2).any());
    }
    style(&mut g, &h, 1, Family::Ruby, 2);
    assert!(!g.colours(1).any() && !g.kit_bag(1).colours().rosary());
}

#[test]
fn a_rosary_wants_every_colour_and_no_three_alike() {
    let (mut g, h) = fight(&[SWORD]);
    rosary(&mut g, &h, 0);
    let c = g.colours(0);
    assert!(c.rosary() && c.any() && g.relics_about());
    assert!(Family::ALL.iter().all(|&f| g.stone(0, f).is_none()));
    let one = Family::ALL.map(|f| quiet(f)[0]);
    // A second stone of a colour does no harm. A third one is another style.
    let two = [&one[..], &[one[0], one[1]]].concat();
    stones(&mut g, &h, 0, &two);
    assert!(g.colours(0).rosary() && !g.colours(0).three(Family::ALL[0]));
    let three = [&one[..], &[one[0]; 2]].concat();
    stones(&mut g, &h, 0, &three);
    assert!(!g.colours(0).rosary() && g.colours(0).three(Family::ALL[0]));
    stones(&mut g, &h, 0, &one[1..]);
    assert!(!g.colours(0).any());
}

#[test]
fn stones_count_wherever_they_are_worn() {
    let (mut g, _) = fight(&[SWORD]);
    let bag = g.kit_bag_mut(0);
    let mut put = |item: Item, stone: Item| {
        let mark = 900 + item as u64;
        if bag.count(item) == 0 || bag.pieces.0.iter().any(|p| p.item == item) {
            bag.add(item, 1);
        }
        bag.pieces.0.push(Piece::example(item, mark, stone));
        mark
    };
    let sword = put(Item::Sword, Item::Duelist);
    let bow = put(Item::Bow, Item::Fletching);
    put(Item::Dagger, Item::Duelist);
    put(Item::Mace, Item::Duelist);
    assert!(bag.wear_piece(sword) && bag.wear_piece(bow));
    // Sword and bow count together, whichever is in the hand. What lies in the
    // bag does not.
    let without = bag.colours().count(Family::Ruby);
    for (ranged, sheathed) in [(false, false), (true, false), (false, true)] {
        (bag.ranged, bag.sheathed) = (ranged, sheathed);
        assert_eq!(bag.colours().count(Family::Ruby), without);
    }
    (bag.ranged, bag.sheathed) = (false, false);
    // So does the dagger in the other hand.
    assert_eq!(without, 2);
    assert!(bag.dagger_fits());
    bag.hold_dagger(true);
    assert_eq!(bag.colours().count(Family::Ruby), 3);
    assert_eq!(bag.stone(Family::Ruby).map(Item::promises), Some(true));
}

#[test]
fn no_style_works_for_a_beast_or_somebody_in_the_earth() {
    let (mut g, h) = fight(&[SWORD]);
    style(&mut g, &h, 0, Family::Diamond, 5);
    assert!(g.whole(0, Family::Diamond));
    let calm = g.units[0].wild().clone();
    g.units[0].wild_mut().wolf = true;
    assert!(!g.colours(0).any() && g.stone(0, Family::Diamond).is_none());
    // The stones are still worn, so nobody forgets the fight.
    assert!(g.kit_bag(0).colours().five(Family::Diamond));
    *g.units[0].wild_mut() = calm;
    assert!(g.whole(0, Family::Diamond));
    g.units[0]
        .f
        .injure(vtm_game::rpg::dark_ages::Damage::Lethal, 99);
    assert!(!g.units[0].alive() && !g.colours(0).any());
}

#[test]
fn a_ruby_can_promise_a_strike_and_a_save_keeps_it() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    style(&mut g, &h, 1, Family::Ruby, 3);
    let ruby = g.stone(1, Family::Ruby).unwrap();
    assert!(g.earn(1, ruby, 3, true));
    // One promise a round, whatever it comes from.
    assert!(!g.may_earn(1) && !g.earn(1, ruby, 2, true));
    reloaded(&mut g);
    let kept = g.rules_of(1).queue[0];
    assert_eq!((kept.relic, kept.target), (Some(ruby), 3));
    assert!(!g.may_earn(1));
    // No other stone can have made one.
    let emerald = quiet(Family::Emerald)[0];
    assert!(!refused(&g));
    g.turns[0].rules.queue[0].relic = Some(emerald);
    assert!(refused(&g));
}

#[test]
fn a_save_keeps_what_a_style_remembers_and_refuses_what_none_could() {
    let (mut g, h) = fight(&[SWORD]);
    style(&mut g, &h, 0, Family::Diamond, 3);
    let text = String::from_utf8(g.turn_snapshot().unwrap()).unwrap();
    assert!(!text.contains("\"styles\""));
    let full = Memory {
        met: 1,
        told: 2,
        walk: 2,
        dodge: 1,
        dice: 2,
        last: Some(Manner::Guard),
    };
    g.units[0].condition.relics.styles = full.clone();
    reloaded(&mut g);
    assert_eq!(g.units[0].condition.relics.styles, full);
    assert!(full.valid(2, true) && !full.valid(1, true) && !full.valid(2, false));
    assert!(Memory::default().valid(0, false));
    let more = Memory { dice: 3, ..full };
    assert!(!more.valid(2, true));
}
