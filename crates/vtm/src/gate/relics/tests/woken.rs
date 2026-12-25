//! What the older gear shares with the relics: finds that have woken and plain
//! weapons with a habit. Their own rules are tested beside them.
use super::*;
use vtm_game::rpg::dark_ages::Damage;

const SWORD: Kind = Kind::Resident(Resident::BoneSword);

/// Puts an ordinary find or weapon on a hero, new and without a stone.
fn arm(g: &mut Gate, h: &Handle, i: usize, item: Item) {
    let bag = g.kit_bag_mut(i);
    bag.add(item, 1);
    assert!(bag.equip(item) && bag.worn(item) && bag.valid(), "{item:?}");
    g.refit(h, i);
}

#[test]
fn a_find_with_a_rule_works_like_a_relic_and_has_no_price() {
    let (mut g, h) = fight(&[SWORD]);
    assert!(!g.relic(0, Item::Boar));
    arm(&mut g, &h, 0, Item::Boar);
    assert!(g.relics_about() && g.relic(0, Item::Boar) && g.burdened(0, Item::Boar));
    g.round_start();
    assert!(g.units[0].condition.relics.price.is_empty());
    let ring = g.kit_bag_mut(0);
    assert!(ring.equip(Item::Boar) && !ring.worn(Item::Boar));
    assert!(!g.relic(0, Item::Boar) && !g.burdened(0, Item::Boar));
    // Not everything has woken, and what has woken is no relic.
    assert!(!Item::Star.woken() && !Item::Sword.woken());
    assert!(Item::RELICS.iter().all(|r| !r.woken()));
}

#[test]
fn a_weapon_works_in_the_hand_only() {
    let (mut g, h) = fight(&[SWORD]);
    arm(&mut g, &h, 0, Item::Spear);
    assert!(g.relic(0, Item::Spear));
    g.kit_bag_mut(0).sheathed = true;
    assert!(!g.relic(0, Item::Spear));
    g.kit_bag_mut(0).sheathed = false;
    arm(&mut g, &h, 0, Item::Shotgun);
    let bag = g.kit_bag(0);
    assert!(bag.ranged && !g.relic(0, Item::Spear) && g.relic(0, Item::Shotgun));
    g.kit_bag_mut(0).ranged = false;
    assert!(g.relic(0, Item::Spear) && !g.relic(0, Item::Shotgun));
    // A beast has no use for either.
    g.units[0].f.injure(Damage::Lethal, 99);
    assert!(!g.units[0].alive() && !g.relic(0, Item::Spear));
}

#[test]
fn whoever_goes_last_ties_with_nobody_and_it_ends_with_the_round() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    arm(&mut g, &h, 0, Item::Hammer);
    let watch = probe(Script {
        last: &[3, 2],
        ..Default::default()
    });
    g.round_start();
    assert_eq!(g.order[2..], [3, 2]);
    assert!(g.went_last(2) && g.went_last(3) && !g.went_last(0));
    for u in &mut g.units {
        (u.score, u.rating) = (10, 5);
    }
    assert!(g.tied(0, 1) && !g.tied(1, 2) && !g.tied(2, 3));
    assert!(g.units[2].condition.relics.valid(g.round, false));
    assert!(!g.units[2].condition.relics.valid(g.round - 1, false));
    drop(watch);
    g.round_start();
    assert!(!g.went_last(2) && !g.went_last(3));
}

#[test]
fn a_way_past_the_armour_shows_and_counts() {
    let (mut g, h) = fight(&[SWORD]);
    arm(&mut g, &h, 0, Item::Dagger);
    g.units[2].f.armor = 3;
    let foe = g.units[2].f;
    let bare = g.attack_profile(Attack::Strike, 2);
    assert!(!bare.mods.relic.bypass && !dice::bypassed(Attack::Strike, bare, foe));
    let _watch = probe(Script {
        dice: Some(|_, _, d| d.bypass()),
        ..Default::default()
    });
    let f = g.attack_profile(Attack::Strike, 2);
    assert!(f.mods.relic.bypass && dice::bypassed(Attack::Strike, f, foe));
    let naked = Fighter { armor: 0, ..foe };
    let soak = |a, v| Attack::Strike.soak_pool(a, v);
    assert_eq!(soak(f, foe), soak(f, naked));
    assert!(soak(bare, foe) > soak(f, foe));
}

/// How far the first foe went when it was driven back this many metres.
fn driven(g: &mut Gate, h: &Handle, metres: f32) -> f32 {
    let from = g.units[HERO].at;
    let start = g.units[2].at;
    let went = g.shove(h, from, 2, metres);
    let gone = distance(start, g.units[2].at) / METRE;
    assert!((gone - went).abs() < 0.01, "{gone} against {went}");
    assert_eq!(g.map.locate(g.units[2].at).0, g.units[2].cell);
    went
}

#[test]
fn a_body_is_driven_back_until_something_stops_it() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    g.units[3].at = [0., 250., 0.];
    let moved = g.units[2].condition.moved;
    let went = driven(&mut g, &h, 3.);
    assert!((went - 3.).abs() < 0.01, "{went}");
    assert_eq!(g.units[2].condition.moved, moved);
    assert!(g.units[2].at[0] > 200. && g.units[2].at[1].abs() < 0.01);
    // The floor ends at 300.
    let went = driven(&mut g, &h, 3.);
    assert!(went > 1. && went < 2. && g.units[2].at[0] <= 300., "{went}");
    assert_eq!(driven(&mut g, &h, 3.), 0.);

    // Another body stops it, a dead one does not.
    g.units[2].at = [40., 0., 0.];
    g.units[3].at = [150., 0., 0.];
    let went = driven(&mut g, &h, 3.);
    assert!(went > 0.5 && went < 1.5, "{went}");
    g.units[2].at = [40., 0., 0.];
    g.units[3].f.injure(Damage::Lethal, 99);
    assert!((driven(&mut g, &h, 3.) - 3.).abs() < 0.01);
}

#[test]
fn nobody_in_a_hold_is_driven_back() {
    let (mut g, h) = fight(&[SWORD]);
    g.rules.grip = choice::tests::hold(2, false, HERO);
    assert_eq!(driven(&mut g, &h, 3.), 0.);
    assert!(g.landing(&h, g.units[2].at, HERO, 2.).is_none());
}
