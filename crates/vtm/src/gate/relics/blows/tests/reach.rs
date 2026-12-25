//! The halberd, the shotguns and what the cards say about all of these.
use super::*;
use Attack::*;
use Person::{Christof, Wilhem};
use vtm_game::rpg::dark_ages::{Technique, Trade};
use vtm_game::rpg::firearms::{Fire, Gun, Mode};

const POINT: &str = "Pump shotgun: a wound drives it up to 2 m back.";

#[test]
fn a_halberd_reaches_three_metres_in_the_hands_of_a_hero() {
    let (g, _h) = with(1, Item::Halberd, &[SWORD]);
    let arm = Called(Delivery::Melee, Location::Arm, false);
    for k in [
        Strike, Great, Sweep, Disarm, Riposte, Head, Limb, Precise, Bypass, arm,
    ] {
        for who in [0, 1] {
            assert_eq!(g.attack_range(who, k, Weapon::Halberd), 3., "{k:?}");
            assert_eq!(g.range_cost(who, k, Weapon::Halberd, 3.), Some(0));
            assert_eq!(g.range_cost(who, k, Weapon::Halberd, 3.01), None);
        }
        let short = k.range(Weapon::Halberd);
        assert_eq!(g.attack_range(2, k, Weapon::Halberd), short, "{k:?}");
        assert_eq!(g.range_cost(2, k, Weapon::Halberd, 2.5), None);
        // Every other weapon is as long as ever.
        for w in [Weapon::Sword, Weapon::Spear, Weapon::Scythe] {
            assert_eq!(g.attack_range(0, k, w), k.range(w));
            for m in [0.5, 1.5, 2.5] {
                assert_eq!(g.range_cost(0, k, w, m), k.range_penalty(w, m));
            }
        }
    }
    // Hands, feet, teeth and things that fly.
    for k in [
        Clinch, Hold, Kick, Punch, Tackle, Bite, Crush, Stake, Throw, Vial, Jet,
    ] {
        assert_eq!(
            g.attack_range(0, k, Weapon::Halberd),
            k.range(Weapon::Halberd),
            "{k:?}"
        );
        for m in [0.5, 1.5, 2.5, 8.] {
            let plain = k.range_penalty(Weapon::Halberd, m);
            assert_eq!(g.range_cost(0, k, Weapon::Halberd, m), plain, "{k:?}");
        }
    }
}

#[test]
fn the_walk_the_forecast_and_the_blow_agree_on_the_reach() {
    let _blow = hits::<1>();
    for (item, reach) in [(Item::Halberd, 3.), (Item::Claymore, 2.)] {
        let (mut g, h) = with(0, item, &[SWORD]);
        place(&mut g, 2, 6.);
        begin(&mut g, Christof);
        assert_eq!(g.reach(HERO), reach * METRE);
        let shown = g.hint(Action::Plan(Plan::Single(Strike))).join("\n");
        assert!(shown.contains(&format!("{reach:.1} m")), "{shown}");
        // Whole steps end a little closer than the reach.
        let ahead = g.arrival(2, reach * METRE);
        let gap = distance(ahead, g.units[2].at) / METRE;
        assert!((reach - 0.5..=reach).contains(&gap), "{gap}");
        g.attack(&h, Strike);
        settle(&mut g, &h);
        assert_eq!(hurt(&g, 2), 1);
        let off = distance(ahead, g.hero().at) / METRE;
        assert!(off < 0.05, "{item:?} {off}");
    }
}

#[test]
fn a_foe_at_the_end_of_the_pole_is_struck_without_a_step() {
    let (mut g, h) = with(0, Item::Halberd, &[SWORD]);
    place(&mut g, 2, 2.9);
    begin(&mut g, Christof);
    for k in [Strike, Great, Sweep, Disarm, Limb] {
        assert!(g.can_hit(&h, HERO, 2, k), "{k:?}");
        assert_eq!(g.walk_penalty(HERO, k, 2, g.hero().f), 0, "{k:?}");
        assert!(g.lacks(k, Some(2), g.hero().f) != Some("Out of range."));
    }
    for k in [Kick, Punch, Hold, Clinch, Tackle] {
        assert!(!g.can_hit(&h, HERO, 2, k), "{k:?}");
    }
    assert!(!g.can_hit(&h, 2, HERO, Strike));
    let _blow = hits::<1>();
    g.attack(&h, Strike);
    settle(&mut g, &h);
    assert!(hurt(&g, 2) == 1 && g.hero().at == [0.; 3]);
}

#[test]
fn foes_with_halberds_have_to_come_closer() {
    let (mut g, h) = with(0, Item::Halberd, &[SWORD]);
    g.units[2].f.weapon = Weapon::Halberd;
    assert_eq!(g.reach(2), 2. * METRE);
    place(&mut g, 2, 2.5);
    assert!(g.can_hit(&h, HERO, 2, Strike) && !g.can_hit(&h, 2, HERO, Strike));
    // Three metres of reach do not make him stand among more foes.
    g.units[2].f.weapon = Weapon::Sword;
    let with_pole = g.outnumbered_at([0.; 3], Some(2));
    g.kit_bag_mut(0).sheathed = true;
    g.refit(&h, 0);
    assert_eq!(g.outnumbered_at([0.; 3], Some(2)), with_pole);
}

#[test]
fn a_door_between_them_stops_the_pole() {
    let (mut g, h) = with(0, Item::Halberd, &[SWORD]);
    place(&mut g, 2, 2.9);
    begin(&mut g, Christof);
    g.map.doors.push(wall(1.5 * METRE));
    assert!(!g.can_hit(&h, HERO, 2, Strike));
    let _blow = hits::<1>();
    g.attack(&h, Strike);
    settle(&mut g, &h);
    assert_eq!(hurt(&g, 2), 0);
    // He still has his turn.
    assert!(g.phase == Phase::Player && !g.hero().acted);
    reloaded(&mut g);
}

#[test]
fn a_declared_blow_has_the_same_reach() {
    use series::{Series, Step};
    let dodge = Some(Step::Guard(Defense::Dodge(0)));
    let plan = Plan::Series(Series([
        Some(Step::Attack(Strike, Some(2))),
        dodge,
        None,
        None,
    ]));
    for (item, metres, fits) in [
        (Item::Halberd, 2.9, true),
        (Item::Halberd, 3.1, false),
        (Item::Claymore, 2.9, false),
        (Item::Claymore, 1.9, true),
    ] {
        let (mut g, h) = with(0, item, &[SWORD]);
        place(&mut g, 2, metres);
        begin(&mut g, Christof);
        let answer = g.checked_series(plan).map(|_| ());
        let far = Err("Move within reach before declaring this attack.");
        assert_eq!(answer, if fits { Ok(()) } else { far }, "{item:?}");
        if fits {
            let _blow = hits::<1>();
            g.declare(&h, plan);
            settle(&mut g, &h);
            assert_eq!((hurt(&g, 2), g.hero().at), (1, [0.; 3]), "{item:?}");
        }
    }
}

#[test]
fn the_pole_works_for_a_companion_and_not_for_the_other_one() {
    let (mut g, h) = with(1, Item::Halberd, &[SWORD]);
    for who in [Wilhem, Christof] {
        for u in &mut g.units[..2] {
            u.at = [0.; 3];
        }
        place(&mut g, 2, 2.9);
        begin(&mut g, who);
        assert_eq!(g.can_hit(&h, HERO, 2, Strike), who == Wilhem);
        assert_eq!(g.can_hit(&h, 1, 2, Strike), who == Christof);
    }
}

pub(super) fn blast(gun: Gun) -> Attack {
    let fire = Fire {
        gun,
        mode: Mode::Single,
        off: false,
    };
    Called(Delivery::Bullet(fire), Location::Body, false)
}
/// One of the two holds a loaded shotgun, and the foe stands so far off.
fn shooter(who: usize, gun: Gun, foe: Kind, metres: f32) -> (Gate, Handle) {
    let (mut g, h) = hall(&[foe]);
    let bag = g.kit_bag_mut(who);
    bag.add(Item::Shells, 6);
    bag.add(gun.item(), 1);
    bag.reload(gun);
    bag.reload(gun);
    assert!(bag.equip(gun.item()) && bag.ranged && bag.load(gun).total() > 0);
    g.refit(&h, who);
    for u in &mut g.units[..2] {
        u.at = [0.; 3];
    }
    place(&mut g, 2, metres);
    begin(&mut g, if who == 0 { Christof } else { Wilhem });
    (g, h)
}

#[test]
fn a_shot_from_close_up_drives_the_foe_two_metres_back() {
    let _blow = hits::<1>();
    for (gun, who) in [
        (Gun::Shotgun, 0),
        (Gun::Shotgun, 1),
        (Gun::AutoShotgun, 0),
        (Gun::AutoShotgun, 1),
    ] {
        let (mut g, h) = shooter(who, gun, SWORD, 2.);
        assert_eq!(words(&g, blast(gun), 2).len(), 1);
        g.attack(&h, blast(gun));
        settle(&mut g, &h);
        let away = distance(g.hero().at, g.units[2].at) / METRE;
        assert!(hurt(&g, 2) == 1 && (away - 4.).abs() < 0.02, "{away}");
        // It stands and has its turn.
        assert!(!g.units[2].acted && !g.units[2].condition.grounded(g.round));
        let line = format!("{} > Bone guard is driven back 2.0 m.", gun.item().name());
        assert!(logged(&g, &line));
        assert_eq!(g.units[2].condition.moved, 0.);
        reloaded(&mut g);
    }
}

#[test]
fn beyond_three_metres_without_a_wound_or_with_another_gun_it_stays() {
    for (gun, metres, lost, moves) in [
        (Gun::Shotgun, 3., 1, true),
        (Gun::Shotgun, 3.1, 1, false),
        (Gun::Shotgun, 2., 0, false),
        (Gun::Pistol, 2., 1, false),
    ] {
        let (mut g, h) = if gun == Gun::Shotgun {
            shooter(0, gun, SWORD, metres)
        } else {
            let (mut g, h) = with(0, gun.item(), &[SWORD]);
            place(&mut g, 2, metres);
            begin(&mut g, Christof);
            (g, h)
        };
        let shown = gun == Gun::Shotgun && metres <= 3.;
        assert_eq!(words(&g, blast(gun), 2) == [POINT], shown);
        deal(&mut g, &h, 0, 2, blast(gun), lost);
        let away = distance(g.hero().at, g.units[2].at) / METRE;
        assert_eq!(away > metres + 0.1, moves, "{gun:?} {metres} {lost}");
    }
}

#[test]
fn a_named_foe_and_a_dead_one_are_not_driven_back() {
    let (mut g, h) = shooter(0, Gun::Shotgun, NAMED, 2.);
    assert!(words(&g, blast(Gun::Shotgun), 2).is_empty());
    deal(&mut g, &h, 0, 2, blast(Gun::Shotgun), 1);
    assert_eq!(g.units[2].at, [2. * METRE, 0., 0.]);
    let (mut g, h) = shooter(0, Gun::Shotgun, SWORD, 2.);
    deal(&mut g, &h, 0, 2, blast(Gun::Shotgun), 30);
    assert!(!g.units[2].alive() && g.units[2].at == [2. * METRE, 0., 0.]);
    assert!(!logged(&g, "driven back"));
}

#[test]
fn a_foe_that_holds_somebody_lets_go_and_is_driven_off() {
    let (mut g, h) = shooter(0, Gun::Shotgun, SWORD, 1.);
    g.turns[0].rules.grip = hold(2, false, 2);
    g.units[1].condition.bite_foe = Some(2);
    assert_eq!(words(&g, blast(Gun::Shotgun), 2), [POINT]);
    deal(&mut g, &h, 0, 2, blast(Gun::Shotgun), 1);
    assert!(g.rules_of(1).grip.is_none() && g.units[1].condition.bite_foe.is_none());
    assert!(logged(&g, "Pump shotgun > Bone guard lets go of Wilhem."));
    assert!(distance([0.; 3], g.units[2].at) > 2.9 * METRE);
    // One that an ally holds on to stays where it is, and nobody is told
    // anything else.
    let (mut g, h) = shooter(0, Gun::Shotgun, SWORD, 1.);
    g.turns[0].rules.grip = hold(2, false, HERO);
    assert!(words(&g, blast(Gun::Shotgun), 2).is_empty());
    deal(&mut g, &h, 0, 2, blast(Gun::Shotgun), 1);
    assert!(g.rules_of(1).grip.is_some());
    assert_eq!(g.units[2].at, [METRE, 0., 0.]);
}

#[test]
fn a_wall_ends_the_way_back() {
    let (mut g, h) = shooter(0, Gun::Shotgun, SWORD, 2.);
    g.map.doors.push(wall(3. * METRE));
    deal(&mut g, &h, 0, 2, blast(Gun::Shotgun), 1);
    let away = distance([0.; 3], g.units[2].at) / METRE;
    assert!(away < 3., "{away}");
    assert!(!logged(&g, "driven back 2.0 m"));
}

#[test]
fn every_shot_of_a_hail_drives_back_its_own_foe() {
    let (mut g, h) = hall(&[SWORD, SWORD]);
    let bag = g.kit_bag_mut(0);
    bag.add(Item::Shells, 6);
    bag.add(Item::AutoShotgun, 1);
    bag.reload(Gun::AutoShotgun);
    assert!(bag.equip(Item::AutoShotgun));
    g.refit(&h, 0);
    g.units[2].at = [METRE, 0., 0.];
    g.units[3].at = [0., -METRE, 0.];
    begin(&mut g, Christof);
    for to in [2, 3] {
        g.rules
            .effects
            .push(effect(0, to, blast(Gun::AutoShotgun), 1));
    }
    deal(&mut g, &h, 0, 2, blast(Gun::AutoShotgun), 1);
    let away = |g: &Gate, i: usize| distance([0.; 3], g.units[i].at) / METRE;
    assert!((away(&g, 3) - 3.).abs() < 0.05, "{}", away(&g, 3));
    // Two hits at once find it at the same distance, so both push.
    assert!((away(&g, 2) - 5.).abs() < 0.05, "{}", away(&g, 2));
}

#[test]
fn the_cards_say_what_the_numbers_do() {
    for (item, gain, cost) in [
        (Item::Boar, "Armed melee", "dodge"),
        (Item::FineCut, "Armour gaps", "plain body attacks"),
        (Item::Mercy, "Dodge", "bow"),
    ] {
        let t = item.trade().unwrap();
        let dice = if t.dice == 1 { "die" } else { "dice" };
        let start = format!("{gain} +{} {dice}, {cost} -1. ", t.dice);
        assert!(item.note().starts_with(&start), "{}", item.note());
    }
    let trade = |dice, gain, cost| Some(Trade { dice, gain, cost });
    use Technique::{Body, Bow, Dodge, Gap};
    assert!(Item::Boar.trade() == trade(1, Technique::Weapon, Dodge));
    assert!(Item::FineCut.trade() == trade(2, Gap, Body));
    assert!(Item::Mercy.trade() == trade(1, Dodge, Bow));
    for item in [
        Item::Boar,
        Item::FineCut,
        Item::Mercy,
        Item::Hammer,
        Item::Claymore,
        Item::Scythe,
        Item::Halberd,
        Item::Shotgun,
        Item::AutoShotgun,
    ] {
        let note = item.note();
        assert!(note.len() <= 106 && note.ends_with('.'), "{note}");
        assert!(!note.contains(['!', '–', '—']), "{note}");
    }
}
