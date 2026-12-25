//! Six old finds and weapons: holds, a guard for a friend, a wide sweep.
use super::super::tests::{fight, logged};
use super::*;
use crate::gate::choice::tests::{hold, step};
use crate::gate::pack::tests::{field, turn};
use Resident::*;
use resume::tests::reloaded;
use series::Moment;

const SWORD: Kind = Kind::Resident(BoneSword);
/// Far from everybody on the practice floor.
const AWAY: Pos = [-250., -250., 0.];

/// Puts an ordinary find or weapon on a hero, new and without a stone.
fn arm(g: &mut Gate, h: &Handle, i: usize, item: Item) {
    let bag = g.kit_bag_mut(i);
    bag.add(item, 1);
    assert!(bag.equip(item) && bag.worn(item) && bag.valid(), "{item:?}");
    g.refit(h, i);
}
fn damage(g: &Gate, who: usize, kind: Attack, to: usize) -> Option<(&'static str, u8)> {
    g.offense(who, kind, to).mods.relic.damage
}
/// Walks to the end.
fn walk(g: &mut Gate, h: &Handle, to: Pos) {
    g.act(h, Action::Move(to));
    for _ in 0..400 {
        if g.walk.is_none() {
            return;
        }
        g.advance(h, 40);
    }
    panic!("the walk never ends");
}
fn settle(g: &mut Gate, h: &Handle) {
    for _ in 0..60 {
        if g.phase != Phase::Resolve && g.pending.is_none() {
            return;
        }
        step(g, h);
    }
    panic!("the blow never ends, {:?}", g.phase);
}
/// The foe in this slot strikes the hero in control. Whom does it aim at?
fn struck(g: &mut Gate, h: &Handle, who: usize) -> Option<usize> {
    (g.turn, g.phase) = (who, Phase::Enemy);
    g.units[who].acted = false;
    g.enemy_attack(h);
    g.pending.as_ref().map(|p| p.to)
}

#[test]
fn the_notes_tell_the_trade_and_the_rule() {
    use Item::*;
    for (i, rule) in [
        (Gallows, "Walk up to 3 m"),
        (Wrestler, "first blow aimed at you"),
        (Fang, "ally is holding"),
        (Warden, "within 2 m"),
        (Bell, "2 more foes within 2 m"),
    ] {
        let (note, t) = (i.note(), i.trade().expect("a trade"));
        assert!(note.contains(rule), "{note}");
        assert!(note.contains(&format!("+{} di", t.dice)), "{note}");
        assert!(note.contains("-1"), "{note}");
        assert!(i.woken());
    }
    assert!(Dagger.note().contains("held foe it ignores armour"));
}

#[test]
fn a_dagger_finds_the_gaps_of_a_held_foe() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    let bare = g.offense(0, Attack::Strike, 2).mods.relic;
    assert!(!bare.bypass && bare.damage.is_none());
    arm(&mut g, &h, 0, Item::Dagger);
    let gap = |g: &Gate, who, kind, to| {
        let r = g.offense(who, kind, to).mods.relic;
        assert_eq!(r.bypass, r.damage == Some(("Dagger in the hold", 1)));
        r.bypass
    };
    assert!(!gap(&g, 0, Attack::Strike, 2));
    // His own hold or that of an ally, a plain hold or a clinch.
    for (i, clinch) in [(0, false), (1, false), (1, true)] {
        g.rules_mut(i).grip = hold(2, clinch, HERO);
        assert!(gap(&g, 0, Attack::Strike, 2) && !gap(&g, 0, Attack::Strike, 3));
        assert!(!gap(&g, 1, Attack::Strike, 2), "no dagger in this hand");
        assert!(!gap(&g, 0, Attack::Kick, 2) && !gap(&g, 0, Attack::Shot, 2));
        g.rules_mut(i).grip = None;
    }
    // Held by the foe is not holding it.
    g.rules_mut(1).grip = hold(2, false, 2);
    assert!(!gap(&g, 0, Attack::Strike, 2));
    g.rules_mut(1).grip = hold(2, false, HERO);
    g.kit_bag_mut(0).sheathed = true;
    let mut a = Aimed {
        who: 0,
        to: 2,
        kind: Attack::Strike,
        now: Moment::default(),
    };
    assert!(!g.stabs(&a));
    a.now.drawn = true;
    assert!(g.stabs(&a), "drawn earlier in the plan");
}

#[test]
fn everybody_else_strikes_harder_into_the_gallows_grip_once_a_round() {
    let (mut g, h) = fight(&[Kind::Resident(Vozhd), SWORD]);
    g.rules_mut(1).grip = hold(2, false, HERO);
    assert_eq!(damage(&g, 0, Attack::Strike, 2), None);
    arm(&mut g, &h, 1, Item::Gallows);
    let more = Some(("Gallows grip", 2));
    assert_eq!(damage(&g, 0, Attack::Strike, 2), more);
    assert_eq!(damage(&g, 1, Attack::Strike, 2), None, "not the holder");
    assert_eq!(damage(&g, 0, Attack::Strike, 3), None);
    assert_eq!(damage(&g, 0, Attack::Shot, 2), None);
    g.units[2].f.wounds = 0;
    g.attack(&h, Attack::Strike);
    assert_eq!(g.pending.as_ref().map(|p| p.to), Some(2), "{}", g.note);
    settle(&mut g, &h);
    assert!(g.units[2].alive(), "a giant takes more than one blow");
    g.take_control(0);
    assert_eq!(damage(&g, 0, Attack::Strike, 2), None, "used up");
    let saved = g.units[2].condition.relics.clone();
    assert!(saved.holds.struck == 2 && saved.valid(2, false));
    g.round += 1;
    assert_eq!(damage(&g, 0, Attack::Strike, 2), more);
}

/// Christof holds the only foe with the grip, everybody else is far away.
fn towing(foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = fight(foes);
    g.units[1].at = AWAY;
    g.rules.grip = hold(2, false, HERO);
    (g, h)
}

#[test]
fn nobody_walks_with_a_foe_without_the_grip() {
    let (mut g, h) = towing(&[SWORD]);
    g.activate();
    assert!(!g.movable() && g.drags(0).is_none());
    walk(&mut g, &h, [-100., 0., 0.]);
    assert_eq!((g.units[0].at, g.units[2].at), ([0.; 3], [40., 0., 0.]));
}

#[test]
fn the_grip_drags_a_foe_three_metres_a_turn() {
    // A clinch, a giant and somebody with a name come along as well.
    for (kind, clinch) in [
        (SWORD, false),
        (SWORD, true),
        (Kind::Resident(Vozhd), false),
        (Kind::Resident(BlackKnight), false),
    ] {
        let (mut g, h) = towing(&[kind]);
        g.rules.grip = hold(2, clinch, HERO);
        arm(&mut g, &h, 0, Item::Gallows);
        g.activate();
        assert!(g.movable() && g.remaining > 100., "{kind:?}");
        let budget = g.remaining;
        assert!(budget <= 3. * METRE + 0.01);
        walk(&mut g, &h, [-80., 0., 0.]);
        assert!(distance(g.units[0].at, [-80., 0., 0.]) < 1., "{}", g.note);
        assert!((distance(g.units[0].at, g.units[2].at) - 40.).abs() < 2.);
        assert!(!g.units[0].acted && logged(&g, "drags"));
        assert_eq!(g.units[2].condition.relics.holds.towed, 2);
        // The rest of the way, and not a step more.
        walk(&mut g, &h, [-290., 0., 0.]);
        let gone = -g.units[0].at[0];
        assert!((gone - budget).abs() < 2., "{gone} of {budget}");
        assert!((distance(g.units[0].at, g.units[2].at) - 40.).abs() < 2.);
        walk(&mut g, &h, [-290., 0., 0.]);
        assert!((-g.units[0].at[0] - gone).abs() < 1.);
        assert_eq!(g.rules.grip.map(|x| x.foe), Some(2));
        assert_eq!(g.units[2].cell, g.map.locate(g.units[2].at).0);
        // Running and waiting stay as they are in any hold.
        assert!(!g.usable(Action::Sprint) && !g.can_plan(Plan::Delay));
    }
}

#[test]
fn a_companion_drags_just_the_same() {
    let (mut g, h) = towing(&[SWORD]);
    g.rules.grip = None;
    (g.units[0].at, g.units[1].at) = (AWAY, [0.; 3]);
    g.rules_mut(1).grip = hold(2, false, HERO);
    arm(&mut g, &h, 1, Item::Gallows);
    assert!(!g.drags(0).is_some() && g.drags(1) == Some(2));
    g.take_control(1);
    g.turn = g.order.iter().position(|&i| i == HERO).unwrap();
    g.activate();
    walk(&mut g, &h, [-60., 0., 0.]);
    assert!(g.units[2].at[0] < 0. && logged(&g, "drags"), "{}", g.note);
}

#[test]
fn a_foe_that_dies_on_the_way_stays_there() {
    let (mut g, h) = towing(&[SWORD]);
    arm(&mut g, &h, 0, Item::Gallows);
    g.activate();
    g.act(&h, Action::Move([-140., 0., 0.]));
    while g.units[0].at[0] > -40. {
        assert!(g.walk.is_some());
        g.advance(&h, 40);
    }
    g.units[2]
        .f
        .injure(vtm_game::rpg::dark_ages::Damage::Lethal, 99);
    let there = g.units[2].at;
    assert!(there[0] < 20.);
    for _ in 0..200 {
        if g.walk.is_none() {
            break;
        }
        g.advance(&h, 40);
    }
    assert!(g.walk.is_none() && g.units[0].at[0] < -130.);
    assert_eq!(g.units[2].at, there);
    assert!(g.drags(0).is_none());
}

#[test]
fn no_room_for_the_foe_means_no_step() {
    let (mut g, h) = towing(&[SWORD]);
    arm(&mut g, &h, 0, Item::Gallows);
    // A corridor too narrow to swing it round, and its end is behind it.
    g.map = nav::Map::rooms(&[(-300., 45., 20.)], &[]);
    g.activate();
    walk(&mut g, &h, [30., 0., 0.]);
    assert_eq!(g.units[0].at, [0.; 3]);
    assert!(
        g.note.contains("no room that way for you and"),
        "{}",
        g.note
    );
    walk(&mut g, &h, [-30., 0., 0.]);
    assert!(distance(g.units[0].at, [-30., 0., 0.]) < 1.);
    // Two heroes on one foe stand still.
    g.units[1].at = [-30., 60., 0.];
    g.rules_mut(1).grip = hold(2, false, HERO);
    assert!(g.drags(0).is_none() && !g.movable());
}

#[test]
fn the_knot_turns_the_first_blow_of_a_round_on_the_held_foe() {
    for wearer in [0, 1] {
        let (mut g, h) = fight(&[SWORD, SWORD, SWORD]);
        // Both the knot and the grip on one person.
        arm(&mut g, &h, wearer, Item::Wrestler);
        arm(&mut g, &h, wearer, Item::Gallows);
        g.units[1].at = [0., 50., 0.];
        g.units[4].at = [-40., 0., 0.];
        g.rules_mut(wearer).grip = hold(2, false, HERO);
        g.take_control(wearer);
        let before = g.units[HERO].f;
        assert_eq!(struck(&mut g, &h, 3), Some(2));
        let hit = g.pending.as_ref().unwrap();
        assert!(hit.defense == Defense::None && g.phase == Phase::Resolve);
        assert!(logged(&g, "instead"));
        assert_eq!(g.hero().condition.relics.holds.knot, 2);
        g.advance(&h, 10_000);
        assert_eq!(g.units[HERO].f.wounds, before.wounds);
        // The second one finds its target.
        let wearer = (0..2)
            .find(|&i| g.units[i].condition.relics.holds.knot == 2)
            .unwrap();
        g.take_control(wearer);
        g.pending = None;
        g.rules.grip = hold(2, false, HERO);
        assert!(g.tangled(HERO, 4, Attack::Strike).is_none());
        assert_ne!(struck(&mut g, &h, 4), Some(2));
    }
}

#[test]
fn the_knot_turns_single_blows_and_shots_only() {
    use FireMode::*;
    let (mut g, h) = fight(&[SWORD, SWORD]);
    g.rules.grip = hold(2, false, HERO);
    let turns = |g: &Gate, k| g.tangled(HERO, 3, k) == Some(2);
    assert!(!turns(&g, Attack::Strike), "without the ring");
    arm(&mut g, &h, 0, Item::Wrestler);
    for k in [
        Attack::Strike,
        Attack::Kick,
        Attack::Shot,
        Attack::StakeBolt,
    ] {
        assert!(turns(&g, k), "{k:?}");
    }
    use Attack::*;
    for k in [
        Grenade, Vial, Jet, Water, Suppress, Hold, Tackle, Bite, Crush,
    ] {
        assert!(!turns(&g, k), "{k:?}");
    }
    let shot = |mode| {
        single(Attack::Called(
            Delivery::Bullet(Fire {
                gun: Gun::Pistol,
                mode,
                off: false,
            }),
            Location::Head,
            false,
        ))
    };
    assert!(shot(Single) && !shot(Burst));
    assert!(
        g.tangled(HERO, 2, Strike).is_none(),
        "not the held one itself"
    );
    g.rules.grip = hold(2, false, 2);
    assert!(!turns(&g, Strike), "only his own hold");
    g.rules.grip = None;
    assert!(!turns(&g, Strike));
}

#[test]
fn a_foe_knows_what_the_knot_does_to_its_friend() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    g.rules.grip = hold(2, false, HERO);
    let worth = |g: &Gate| {
        let rows = g.rate_heroes(3);
        let row = *rows.iter().find(|r| r.0 == HERO).unwrap();
        (row.1, row.3)
    };
    let plain = worth(&g).0;
    arm(&mut g, &h, 0, Item::Wrestler);
    let (less, why) = worth(&g);
    assert!(
        less < plain * 0.8 && why == choice::Why::Tangled,
        "{less} {plain}"
    );
    g.units[0].condition.relics.holds.knot = 2;
    assert!(worth(&g).0 > less);
}

#[test]
fn a_stray_blow_stuns_only_within_the_limit() {
    for named in [false, true] {
        let kind = if named {
            Kind::Resident(BlackKnight)
        } else {
            SWORD
        };
        let (mut g, _h) = fight(&[kind, SWORD]);
        let b = Blow {
            who: 3,
            to: 2,
            kind: Attack::Strike,
            s: Strike {
                connected: true,
                lost: 30,
                ..Default::default()
            },
            follow: false,
            by: None,
            fell: false,
            killed: false,
            meant: None,
            spare: 0,
            away: 1.,
            stays: false,
        };
        g.stagger(&b);
        assert!(g.units[2].acted && g.units[2].condition.denied == 2);
        g.round = 3;
        g.units[2].acted = false;
        g.stagger(&b);
        assert!(!g.units[2].acted, "never two running");
        g.round = 5;
        g.stagger(&b);
        assert_eq!(g.units[2].acted, !named);
    }
}

#[test]
fn a_vampire_bites_what_an_ally_holds() {
    let (mut g, h) = fight(&[SWORD, Kind::Resident(Adept)]);
    g.units[3].at = [30., 30., 0.];
    g.units[2].at = [200., 0., 0.];
    g.units[3].blood = 6;
    g.target = Some(3);
    g.rules_mut(1).grip = hold(3, false, HERO);
    let old = "First hold, clinch or tackle your target.";
    assert!(!g.bite_ready(3));
    assert_eq!(g.bite_reason(), Some(old));
    arm(&mut g, &h, 0, Item::Fang);
    assert!(g.bite_ready(3) && !g.bite_ready(2) && g.borrows(3));
    assert_eq!(g.bite_reason(), None);
    let words = g.relic_words(Plan::Single(Attack::Bite), Some(3));
    assert_eq!(words, ["Wolf tooth: your ally keeps the hold."]);
    // Too far, then a mortal, then a foe that nobody holds.
    g.units[0].at = [-150., 0., 0.];
    let far = "Come within 1 m of the foe your ally holds.";
    assert_eq!((g.bite_ready(3), g.bite_reason()), (false, Some(far)));
    g.units[0].at = [0.; 3];
    g.units[0].f.vampire = false;
    assert!(!g.bite_ready(3) && g.bite_reason() == Some(old));
    g.units[0].f.vampire = true;
    g.rules_mut(1).grip = hold(3, false, 3);
    assert!(!g.bite_ready(3), "it holds him, not the other way round");
}

#[test]
fn drinking_from_an_allys_catch_leaves_the_hold() {
    let (mut fed, mut missed) = (0, 0);
    for seed in 1..40 {
        let (mut g, h) = fight(&[Kind::Resident(Adept)]);
        g.rng = seed;
        g.units[2].at = [30., 30., 0.];
        g.units[2].blood = 6;
        arm(&mut g, &h, 0, Item::Fang);
        g.campaign.journey.vitae.as_mut().unwrap().pool = 3;
        g.rules_mut(1).grip = hold(2, false, HERO);
        g.act(&h, Action::Blood(vitae::Power::Feed));
        assert_eq!(g.panel, Panel::Feeding(feeding::Source::Opponent(2)));
        g.act(&h, Action::Drink(2));
        assert_eq!(g.pending.as_ref().map(|p| p.kind), Some(Attack::Feed(2)));
        g.advance(&h, 10_000);
        let him = (0..2).find(|&i| g.units[i].condition.bite_foe == Some(2));
        assert!(him.is_none());
        let holder = (0..2).filter(|&i| g.holding(i) == Some(2)).count();
        assert_eq!(holder, 1, "the ally keeps it");
        if logged(&g, "stays held") {
            assert_eq!(g.units[2].blood, 4);
            fed += 1;
        } else {
            assert_eq!(g.units[2].blood, 6);
            missed += 1;
        }
    }
    assert!(fed > 0 && missed > 0);
}

/// Wilhem at the end of the way, Christof beside it.
fn passage(foes: &[(Resident, Pos)]) -> (Gate, Handle) {
    let (mut g, h) = field([[150., 60., 0.], [0.; 3]], foes);
    g.round = 2;
    for u in &mut g.units[2..] {
        u.condition.intent = Intent::Press;
    }
    (g, h)
}

#[test]
fn the_fists_stop_a_foe_on_its_way_to_a_friend() {
    let foes = [(BoneSword, [260., 0., 0.])];
    let (mut g, h) = passage(&foes);
    assert_eq!(g.bodyguard(2, 1), None);
    arm(&mut g, &h, 0, Item::Warden);
    assert_eq!((g.bodyguard(2, 1), g.bodyguard(2, 0)), (Some(0), None));
    let (lead, friend) = (g.called(0), g.called(1));
    assert_eq!(g.heads_for(2, friend), lead);
    // Whomever it picks, it goes for the wearer. Once in a round.
    let mut stopped = 0;
    for seed in 1..60 {
        let (mut g, h) = passage(&foes);
        arm(&mut g, &h, 0, Item::Warden);
        g.wits = wits::Wits::from_dice(seed);
        g.turn = 2;
        let dice = g.rng;
        g.focus_next_actor();
        assert_eq!((g.called(HERO), g.rng), (lead, dice));
        assert_eq!(g.units[2].condition.quarry, Some((2, lead)));
        let drawn = g.units[2].condition.relics.holds.drawn == 2;
        assert_eq!(drawn, logged(&g, "on the way to"));
        stopped += usize::from(drawn);
        assert!(!drawn || g.bodyguard(2, 1).is_none());
        assert_eq!(g.heads_for(2, lead), lead);
    }
    assert!(stopped > 0);
}

#[test]
fn a_companion_with_the_fists_stops_it_for_whoever_is_in_control() {
    let (mut g, h) = passage(&[(BoneSword, [260., 0., 0.])]);
    let (a, b) = (g.units[0].at, g.units[1].at);
    (g.units[0].at, g.units[1].at) = (b, a);
    arm(&mut g, &h, 1, Item::Warden);
    let (friend, guard) = (g.called(0), g.called(1));
    assert_eq!(g.bodyguard(2, 0), Some(1));
    g.stand_in_way(2);
    assert_eq!((g.called(HERO), g.called(1)), (guard, friend));
    assert!(g.relic(HERO, Item::Warden));
}

#[test]
fn only_a_free_wearer_near_the_way_of_a_walking_foe_counts() {
    let (mut g, h) = passage(&[(BoneSword, [260., 0., 0.])]);
    arm(&mut g, &h, 0, Item::Warden);
    let stops = |g: &Gate| g.bodyguard(2, 1) == Some(0);
    type Set = fn(&mut Gate);
    let sets: [(&str, Set); 9] = [
        ("holds", |g| g.rules.grip = hold(2, false, HERO)),
        ("held", |g| g.rules.grip = hold(2, false, 2)),
        ("down", |g| g.units[0].condition.prone = true),
        ("dazed", |g| g.units[0].condition.dazed = 2),
        ("blind", |g| g.units[0].condition.blinded = 1),
        ("away", |g| g.units[0].at = [150., 160., 0.]),
        ("it was drawn", |g| {
            g.units[2].condition.relics.holds.drawn = 2;
        }),
        ("it lies", |g| g.units[2].condition.prone = true),
        ("in reach already", |g| g.units[2].at = [60., 0., 0.]),
    ];
    for (why, set) in sets {
        let (units, rules) = (
            [g.units[0].condition.clone(), g.units[2].condition.clone()],
            g.rules.clone(),
        );
        let at = [g.units[0].at, g.units[2].at];
        assert!(stops(&g), "before {why}");
        set(&mut g);
        assert!(!stops(&g), "{why}");
        let [a, b] = units;
        (g.units[0].condition, g.units[2].condition) = (a, b);
        g.rules = rules;
        [g.units[0].at, g.units[2].at] = at;
    }
    // Between two rooms there is a wall.
    g.map = nav::Map::rooms(&[(-300., 100., 100.), (140., 500., 100.)], &[]);
    assert!(!stops(&g));
}

#[test]
fn the_first_of_two_with_the_fists_is_struck() {
    let (mut g, h) = passage(&[(BoneSword, [260., 0., 0.])]);
    let mut third = Unit::new(10, 10, Kind::Knight, [80., -60., 0.], 0);
    third.person = Some(Person::Serena);
    third.engaged = true;
    g.campaign
        .party
        .others
        .push(g.campaign.party.others[0].clone());
    g.campaign.party.others[1].person = Person::Serena;
    g.units.insert(2, third);
    g.turns.push(Default::default());
    g.order = (0..g.units.len()).collect();
    assert_eq!(g.team(), 3);
    arm(&mut g, &h, 0, Item::Warden);
    arm(&mut g, &h, 2, Item::Warden);
    // Christof stands at 150, Serena at 80, the foe comes from 260.
    assert_eq!(g.bodyguard(3, 1), Some(0));
    assert_eq!((g.bodyguard(3, 0), g.bodyguard(3, 2)), (None, Some(0)));
    (g.units[0].at[0], g.units[2].at[0]) = (80., 150.);
    assert_eq!(g.bodyguard(3, 1), Some(2));
}

#[test]
fn a_foe_values_whoever_stands_behind_the_fists_like_their_wearer() {
    let (mut g, h) = passage(&[(BoneSword, [260., 0., 0.])]);
    arm(&mut g, &h, 0, Item::Warden);
    let rows = g.rate_heroes(2);
    let friend = rows.iter().find(|r| r.0 == 1).unwrap();
    assert!(friend.3 == choice::Why::Guarded && !friend.4);
}

#[test]
fn a_whole_turn_past_the_fists_ends_at_their_wearer() {
    for seed in 1..12 {
        let (mut g, h) = passage(&[(BoneSword, [260., 0., 0.])]);
        arm(&mut g, &h, 0, Item::Warden);
        let lead = g.called(0);
        g.wits = wits::Wits::from_dice(seed);
        g.turn = 2;
        g.focus_next_actor();
        turn(&mut g, &h, 2);
        assert_eq!(g.called(HERO), lead);
        assert!(g.range(2) < 3. * METRE, "{}", g.range(2));
    }
}

/// Christof with the Bell keeper and three foes around him.
fn crowd() -> (Gate, Handle) {
    let (mut g, h) = fight(&[SWORD, SWORD, SWORD, SWORD]);
    for (i, at) in [
        (2, [45., 0., 0.]),
        (3, [-90., 0., 0.]),
        (4, [0., -60., 0.]),
        (5, [-70., -70., 0.]),
    ] {
        g.units[i].at = at;
    }
    (g, h)
}

#[test]
fn the_bell_keeper_sweeps_two_more() {
    let sweep = Plan::Single(Attack::Sweep);
    let (mut fell, mut stood) = (0, 0);
    for seed in 1..60 {
        let (mut g, h) = crowd();
        g.rng = seed;
        assert!(g.relic_words(sweep, Some(2)).is_empty());
        arm(&mut g, &h, 0, Item::Bell);
        assert_eq!(g.chimes(Some(2), g.hero().at), [4, 3]);
        let words = g.relic_words(sweep, Some(2)).join("");
        let named = format!("also sweeps {} and {}.", g.log_name(4), g.log_name(3));
        assert!(words.contains(&named), "{words}");
        // One has had its turn, the other lost its last one to a relic.
        g.units[4].acted = true;
        g.units[3].condition.denied = 1;
        g.attack(&h, Attack::Sweep);
        assert!(g.pending.is_some(), "{}", g.note);
        g.advance(&h, 10_000);
        for i in 3..6 {
            assert_eq!(g.units[i].f.wounds, 0, "it only fells them");
        }
        assert!(!g.units[5].condition.grounded(2), "no more than two");
        assert!(!g.units[3].condition.grounded(2) && !g.units[3].acted);
        stood += usize::from(logged(&g, "keeps its feet"));
        if g.units[4].condition.grounded(2) {
            assert!(logged(&g, "is swept off its feet"));
            assert_eq!(g.units[4].condition.dazed, 0, "nothing was robbed");
            fell += 1;
        }
    }
    assert!(fell > 0 && stood > 0, "{fell} {stood}");
}

#[test]
fn a_foe_swept_before_its_turn_loses_it_and_a_named_one_only_once() {
    for kind in [SWORD, Kind::Resident(BlackKnight)] {
        let (mut g, _h) = fight(&[kind]);
        g.topple(2, "is swept off its feet");
        assert!(g.units[2].acted && g.units[2].condition.floored == 2);
        g.round = 4;
        g.units[2].acted = false;
        g.topple(2, "is swept off its feet");
        assert_eq!(g.units[2].acted, kind == SWORD);
        assert_eq!(logged(&g, "keeps its feet"), kind != SWORD);
    }
}

#[test]
fn with_nobody_near_the_glove_rolls_no_die_more() {
    let run = |glove: bool| {
        let (mut g, h) = crowd();
        for i in 3..6 {
            g.units[i].at = [250., 60. * i as f32 - 200., 0.];
        }
        if glove {
            arm(&mut g, &h, 0, Item::Bell);
            assert!(g.chimes(Some(2), g.hero().at).is_empty());
            assert!(
                g.relic_words(Plan::Single(Attack::Sweep), Some(2))
                    .is_empty()
            );
            // The same dice for both, without its trade.
            g.units[0].f = fight(&[SWORD]).0.units[0].f;
        }
        g.attack(&h, Attack::Sweep);
        settle(&mut g, &h);
        g.rng
    };
    assert_eq!(run(false), run(true));
}

#[test]
fn the_ground_takes_a_foe_that_was_dragged_onto_it() {
    let place = [[0., 0., 0.], [0., 500., 0.]];
    let foes = [(Cobra, [80., 0., 0.]), (BoneSword, [40., 60., 0.])];
    let (mut hurt, mut spared) = (0, 0);
    for seed in 1..40 {
        for grip in [true, false] {
            let (mut g, h) = field(place, &foes);
            g.round = 2;
            arm(&mut g, &h, 0, Item::Gallows);
            if grip {
                g.rules.grip = hold(3, false, HERO);
            }
            g.portend();
            assert!(g.omens().next().is_some());
            g.rng = seed;
            assert_eq!(g.brought(2, |_| true), if grip { vec![3] } else { vec![] });
            assert!(turn(&mut g, &h, 2));
            let wounds = g.units[3].f.wounds;
            hurt += usize::from(grip && wounds > 0);
            spared += usize::from(!grip && wounds == 0);
            assert!(grip || wounds == 0);
        }
    }
    assert!(hurt > 0 && spared == 39);
}

#[test]
fn a_boss_that_runs_down_a_dragged_foe_does_not_crash() {
    let mut down = 0;
    for seed in 1..30 {
        let foes = [(Zulo, [400., 0., 0.]), (BoneSword, [200., 0., 0.])];
        let (mut g, h) = field([[0.; 3], [0., 500., 0.]], &foes);
        g.round = 1;
        arm(&mut g, &h, 0, Item::Gallows);
        g.portend();
        assert!(g.omens().next().is_some());
        // He dragged it into the line and stands beside it.
        g.units[0].at = [200., 80., 0.];
        g.rules.grip = hold(3, false, HERO);
        g.rng = seed;
        assert!(turn(&mut g, &h, 2));
        assert_eq!(g.units[2].condition.dazed, 0);
        assert!(!logged(&g, "crashes and will lose"));
        assert_eq!(g.units[0].f.wounds, 0);
        down += usize::from(logged(&g, "is run down"));
    }
    assert!(down > 0);
}

#[test]
fn a_fight_can_be_saved_with_all_of_it() {
    let dead = [SWORD, Kind::Resident(Corpse)];
    let (mut g, h) = fight(&dead);
    arm(&mut g, &h, 0, Item::Wrestler);
    arm(&mut g, &h, 0, Item::Gallows);
    arm(&mut g, &h, 1, Item::Warden);
    g.rules.grip = hold(2, false, HERO);
    g.units[0].condition.relics.holds.knot = 2;
    g.take_offer(1, 2);
    g.units[2].condition.relics.holds.towed = 1;
    g.units[3].condition.relics.holds.drawn = 2;
    let all = |g: &Gate| {
        let of = |u: &Unit| u.condition.relics.clone();
        g.units.iter().map(of).collect::<Vec<_>>()
    };
    let before = all(&g);
    reloaded(&mut g);
    assert_eq!(all(&g), before);
    assert!(g.tangled(0, 3, Attack::Strike).is_none());
    assert!(!g.offered(1, 2) && g.drags(0) == Some(2));
    // Nothing is written for a fight without any of it.
    let (g, _h) = fight(&dead);
    let text = String::from_utf8(g.turn_snapshot().unwrap()).unwrap();
    assert!(!text.contains("\"holds\""));
}

#[test]
fn a_memory_no_fight_could_leave_is_refused() {
    let (hero, foe) = (true, false);
    let ok = |m: &Memory, h| m.valid(3, h);
    let base = Memory::default;
    let a = Person::Christof;
    assert!(ok(&base(), hero) && ok(&base(), foe));
    let knot = Memory { knot: 3, ..base() };
    assert!(ok(&knot, hero) && !ok(&knot, foe) && !knot.valid(2, hero));
    for m in [
        Memory { drawn: 3, ..base() },
        Memory { towed: 3, ..base() },
        Memory {
            struck: 3,
            by: vec![a, Person::Wilhem],
            ..base()
        },
    ] {
        assert!(ok(&m, foe) && !ok(&m, hero) && !m.valid(2, foe));
    }
    for m in [
        Memory {
            struck: 3,
            ..base()
        },
        Memory {
            by: vec![a],
            ..base()
        },
        Memory {
            struck: 3,
            by: vec![a, a],
            ..base()
        },
    ] {
        assert!(!ok(&m, foe), "{m:?}");
    }
}

#[test]
fn a_held_foe_that_dies_by_a_stray_blow_ends_the_hold_and_nothing_hangs() {
    let mut killed = 0;
    for seed in 1..40 {
        let (mut g, h) = fight(&[SWORD, SWORD]);
        g.rng = seed;
        arm(&mut g, &h, 0, Item::Wrestler);
        arm(&mut g, &h, 0, Item::Gallows);
        g.rules.grip = hold(2, false, HERO);
        let last = g.units[2].f.health() - 1;
        g.units[2].f.wounds += last;
        assert_eq!(struck(&mut g, &h, 3), Some(2));
        settle(&mut g, &h);
        for _ in 0..20 {
            if g.phase == Phase::Player {
                break;
            }
            step(&mut g, &h);
        }
        if g.units[2].alive() {
            continue;
        }
        assert!((0..2).all(|i| g.holding(i).is_none() && g.drags(i).is_none()));
        assert!(g.units[3].alive() && g.phase != Phase::Resolve);
        killed += 1;
    }
    assert!(killed > 0);
}
