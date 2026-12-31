//! The warhammer, the greatsword and the war scythe.
use super::*;
use crate::gate::badges::tests::mark;
use Attack::Great;
use Item::{Claymore, Hammer, Scythe};
use Person::{Christof, Wilhem};

const LATE: &str = "Warhammer: a wound makes it act last next round.";
const DOWN: &str = "War scythe: a wound also knocks it down.";
const GREAT: Kind = Kind::Resident(Resident::BoneGreat);

fn slowed(g: &Gate, i: usize) -> bool {
    memory(g, i).slowed == g.round
}
/// The dead are taken out of the fight, and the turn is still Christof's.
fn carry_off(g: &mut Gate, h: &Handle) {
    g.phase = Phase::Resolve;
    g.finish(h);
    g.timer = 0;
}

#[test]
fn a_great_blow_with_the_hammer_sends_the_foe_to_the_end_of_the_line() {
    for seed in 1..30 {
        let (mut g, h) = with(0, Hammer, &[SWORD, SWORD]);
        assert_eq!(words(&g, Great, 2), [LATE]);
        deal(&mut g, &h, 0, 2, Great, 1);
        let line = "Christof / Warhammer > Bone guard 1 acts last in the next round.";
        assert!(logged(&g, line) && !g.units[2].acted && !g.went_last(2));
        let told = |g: &Gate| mark(g, 2, "Slowed").map(|m| m.1);
        assert_eq!(told(&g), Some(Lasts::Next));
        reloaded(&mut g);
        // It is a promise. It holds when the hammer is put away.
        g.kit_bag_mut(0).sheathed = true;
        g.rng = seed;
        close(&mut g);
        assert!(g.order.last() == Some(&2) && g.went_last(2), "{seed}");
        assert!(!g.units[2].acted, "it loses nothing");
        assert_eq!(told(&g), Some(Lasts::Rounds(1)));
        reloaded(&mut g);
        // One round, and then it is over.
        close(&mut g);
        assert!(!g.went_last(2));
        assert_eq!(told(&g), None);
    }
}

#[test]
fn two_such_foes_keep_their_order() {
    for seed in 1..30 {
        let (mut g, h) = with(0, Hammer, &[SWORD, SWORD, SWORD]);
        deal(&mut g, &h, 0, 4, Great, 1);
        deal(&mut g, &h, 0, 2, Great, 1);
        g.rng = seed;
        close(&mut g);
        let end = [g.order[3], g.order[4]];
        let score = |i: usize| (g.units[i].score, g.units[i].rating);
        assert!(end == [2, 4] || end == [4, 2], "{:?}", g.order);
        assert!(score(end[0]) >= score(end[1]), "{:?}", g.order);
        assert!(!g.tied(3, 4) && !g.tied(2, 3));
    }
}

#[test]
fn only_a_great_blow_that_wounds_does_it_and_only_with_the_hammer() {
    for (kind, lost) in [
        (Attack::Strike, 2),
        (Attack::Head, 1),
        (Attack::Sweep, 1),
        (Great, 0),
    ] {
        let (mut g, h) = with(0, Hammer, &[SWORD]);
        assert_eq!(words(&g, kind, 2).is_empty(), kind != Great);
        deal(&mut g, &h, 0, 2, kind, lost);
        assert!(!slowed(&g, 2), "{kind:?}");
    }
    // Wilhem has no hammer.
    let (mut g, h) = with(0, Hammer, &[SWORD]);
    deal(&mut g, &h, 1, 2, Great, 1);
    assert!(!slowed(&g, 2));
    // Christof has put his away.
    g.kit_bag_mut(0).sheathed = true;
    g.refit(&h, 0);
    assert!(words(&g, Great, 2).is_empty());
    deal(&mut g, &h, 0, 2, Great, 1);
    assert!(!slowed(&g, 2));
    // A foe that dies has no next turn.
    let (mut g, h) = with(0, Hammer, &[SWORD, SWORD]);
    deal(&mut g, &h, 0, 2, Great, 30);
    assert!(!slowed(&g, 2) && !logged(&g, "acts last"));
}

#[test]
fn a_foe_that_loses_its_turn_anyway_is_not_sent_back() {
    let (mut g, h) = with(0, Hammer, &[NAMED]);
    g.units[2].condition.dazed = g.round + 1;
    assert!(words(&g, Great, 2).is_empty());
    deal(&mut g, &h, 0, 2, Great, 1);
    // The one time in this fight is not wasted.
    assert_eq!(memory(&g, 2).slowed, 0);
}

#[test]
fn a_named_foe_is_sent_back_once_in_a_fight_and_an_ordinary_one_every_round() {
    for (kind, again) in [(NAMED, false), (SWORD, true)] {
        let (mut g, h) = with(0, Hammer, &[kind]);
        deal(&mut g, &h, 0, 2, Great, 1);
        assert!(slowed(&g, 2));
        // A second blow in the same round changes nothing more.
        let told = g.history.iter().filter(|l| l.contains("acts last")).count();
        deal(&mut g, &h, 0, 2, Great, 1);
        let now = g.history.iter().filter(|l| l.contains("acts last")).count();
        assert_eq!((told, now), (1, 1));
        close(&mut g);
        assert!(g.went_last(2));
        g.units[2].f.wounds = 0;
        assert_eq!(!words(&g, Great, 2).is_empty(), again);
        deal(&mut g, &h, 0, 2, Great, 1);
        assert_eq!(slowed(&g, 2), again);
        assert!(sound(&g));
        close(&mut g);
        assert_eq!(g.went_last(2), again);
    }
}

#[test]
fn a_hammer_works_for_a_companion() {
    let (mut g, h) = with(1, Hammer, &[SWORD, SWORD]);
    assert!(words(&g, Great, 2).is_empty());
    begin(&mut g, Wilhem);
    assert_eq!(words(&g, Great, 2), [LATE]);
    deal(&mut g, &h, 0, 2, Great, 1);
    g.take_control(1);
    decide(&mut g);
    reloaded(&mut g);
    close(&mut g);
    assert!(g.order.last() == Some(&2) && g.went_last(2));
}

/// The hammer has worked on the first foe. Now it is Christof's turn, and the
/// others come in this order.
fn after_the_hammer(order: &[usize]) -> (Gate, Handle) {
    let (mut g, h) = with(0, Hammer, &[SWORD, SWORD]);
    deal(&mut g, &h, 0, 2, Great, 1);
    close(&mut g);
    assert!(g.went_last(2));
    if g.hero().person != Some(Christof) {
        g.take_control(1);
    }
    g.order = order.to_vec();
    (g.turn, g.phase) = (0, Phase::Player);
    for u in &mut g.units {
        u.acted = false;
    }
    (g, h)
}

#[test]
fn whoever_waits_still_acts_before_the_one_the_hammer_struck() {
    let (mut g, _h) = after_the_hammer(&[0, 3, 1, 2]);
    let line = "Warhammer: Bone guard 1 still acts after you.";
    assert_eq!(g.relic_words(Plan::Delay, None), [line]);
    assert!(g.usable(Action::Delay) && g.can_plan(Plan::Delay));
    assert!(g.can_wait_for(3) && g.can_wait_for(1) && !g.can_wait_for(2));
    let me = g.hero().person;
    // Somebody who is told to wait for it stays where he is.
    g.delay_after(2);
    assert!(g.order == [0, 3, 1, 2] && g.turn == 0 && !g.rules.delayed);
    let note = "Bone guard 1 acts last this round. Nobody can wait for it.";
    assert_eq!(g.note, note);
    g.delay();
    let place = |g: &Gate, p| g.order.iter().position(|&i| g.units[i].person == p);
    assert_eq!(place(&g, me), Some(2));
    assert!(g.order[0] == 3 && g.order[3] == 2, "{:?}", g.order);
    assert!(g.phase == Phase::Enemy && g.current() == 3);
}

#[test]
fn there_is_nothing_to_wait_for_when_only_the_last_one_is_left() {
    let (mut g, _h) = after_the_hammer(&[3, 1, 0, 2]);
    g.turn = 2;
    (g.units[3].acted, g.units[1].acted) = (true, true);
    assert!(!g.usable(Action::Delay) && !g.can_plan(Plan::Delay));
    assert_eq!(
        g.plan_reason(Plan::Delay),
        "Whoever is still to come acts last this round."
    );
    g.delay();
    assert!(g.order == [3, 1, 0, 2] && g.turn == 2);
    // The turn itself goes on as ever.
    assert!(g.phase == Phase::Player && g.usable(Action::End));
    g.end_turn();
    assert!(g.phase == Phase::Enemy && g.current() == 2);
}

#[test]
fn the_spare_damage_of_a_killing_blow_goes_on_into_the_next_foe() {
    // The greater guard is the first in the list, and the second one is nearer.
    let (mut g, h) = with(0, Claymore, &[SWORD, GREAT, SWORD]);
    for (i, x) in [(2, 1.), (3, 1.9), (4, 1.4)] {
        place(&mut g, i, x);
        bare(&mut g, i);
    }
    let line = "Greatsword: spare damage goes on into Bone guard 2.";
    assert_eq!(words(&g, Great, 2), [line]);
    weaken(&mut g, 2, 3);
    deal(&mut g, &h, 0, 2, Great, 5);
    // Two levels were left over, and the nearest one takes them.
    assert!(!g.units[2].alive());
    assert_eq!((hurt(&g, 4), hurt(&g, 3)), (2, 0));
    let line = "Christof / Greatsword > the swing goes on into Bone guard 2.";
    assert!(logged(&g, line) && logged(&g, "2 of 2 lethal"));
    assert_eq!(g.units[4].condition.grudge, Some(Christof));
    carry_off(&mut g, &h);
    reloaded(&mut g);
}

#[test]
fn the_next_foe_soaks_what_it_can() {
    let mut stopped = 0;
    for seed in 1..40 {
        let (mut g, h) = with(0, Claymore, &[SWORD, SWORD]);
        weaken(&mut g, 2, 1);
        g.units[3].f.armor = 4;
        g.rng = seed;
        deal(&mut g, &h, 0, 2, Great, 4);
        assert!(hurt(&g, 3) <= 3 && logged(&g, "Bone guard 2 soaks"));
        stopped += u32::from(hurt(&g, 3) < 3);
    }
    assert!(stopped > 20, "{stopped}");
}

#[test]
fn a_blow_without_spare_damage_or_a_second_foe_ends_where_it_is() {
    // Exactly enough, not enough, nobody near, no greatsword, no great blow.
    let sword = Attack::Strike;
    for (n, (kind, lost, near, item)) in [
        (Great, 3, 1.5, Claymore),
        (Great, 2, 1.5, Claymore),
        (Great, 9, 2.1, Claymore),
        (Great, 9, 1.5, Hammer),
        (sword, 9, 1.5, Claymore),
        (Attack::Sweep, 9, 1.5, Claymore),
    ]
    .into_iter()
    .enumerate()
    {
        let (mut g, h) = with(0, item, &[SWORD, SWORD]);
        place(&mut g, 2, 1.);
        place(&mut g, 3, near);
        weaken(&mut g, 2, 3);
        let shown = kind == Great && near < 2. && item == Claymore;
        let words = words(&g, kind, 2);
        assert_eq!(words.iter().any(|l| l.starts_with("Greatsword")), shown);
        let dice = g.rng;
        deal(&mut g, &h, 0, 2, kind, lost);
        assert!(hurt(&g, 3) == 0 && !logged(&g, "the swing goes on"), "{n}");
        assert_eq!(g.rng, dice, "{n} rolls nothing");
    }
}

#[test]
fn the_swing_can_end_the_fight_and_goes_no_further_than_one_foe() {
    let (mut g, h) = with(0, Claymore, &[SWORD, SWORD]);
    for i in [2, 3] {
        place(&mut g, i, 1.);
        bare(&mut g, i);
        weaken(&mut g, i, 1);
    }
    deal(&mut g, &h, 0, 2, Great, 9);
    assert!(!g.units[2].alive() && !g.units[3].alive());
    carry_off(&mut g, &h);
    assert!(g.phase == Phase::Explore && g.round == 0);
    let fallen = g.history.iter().filter(|l| l.contains("defeated.")).count();
    assert_eq!(fallen, 2);
    // A third one stands beside them and is safe.
    let (mut g, h) = with(0, Claymore, &[SWORD, SWORD, SWORD]);
    for (i, x) in [(2, 1.), (3, 1.1), (4, 1.2)] {
        place(&mut g, i, x);
        bare(&mut g, i);
        weaken(&mut g, i, 1);
    }
    deal(&mut g, &h, 0, 2, Great, 9);
    assert!(!g.units[3].alive() && g.units[4].alive());
    assert_eq!(hurt(&g, 4), g.units[4].f.health() - 1);
}

#[test]
fn the_swing_meets_an_elder_who_rises() {
    let (mut g, h) = with(0, Claymore, &[SWORD, ELDER]);
    for i in [2, 3] {
        place(&mut g, i, 1.);
        bare(&mut g, i);
        weaken(&mut g, i, 1);
    }
    deal(&mut g, &h, 0, 2, Great, 9);
    assert!(!g.units[2].alive() && g.units[3].alive() && g.units[3].risen(g.round));
    carry_off(&mut g, &h);
    assert!(g.phase == Phase::Player && !g.units[2].engaged && sound(&g));
    // He takes the blow himself, rises, and nothing goes on from there.
    let (mut g, h) = with(0, Claymore, &[ELDER, SWORD]);
    weaken(&mut g, 2, 1);
    bare(&mut g, 3);
    deal(&mut g, &h, 0, 2, Great, 20);
    assert!(g.units[2].risen(g.round) && hurt(&g, 3) == 0);
    assert!(!logged(&g, "the swing goes on"));
}

#[test]
fn the_swing_does_not_go_through_a_door_or_into_a_friend() {
    for shut in [true, false] {
        let (mut g, h) = with(0, Claymore, &[SWORD, SWORD]);
        place(&mut g, 2, -1.);
        place(&mut g, 3, 1.5);
        g.units[1].at = [0., 20., 0.];
        for i in [2, 3] {
            bare(&mut g, i);
        }
        if shut {
            g.map.doors.push(wall(40.));
        }
        weaken(&mut g, 2, 1);
        deal(&mut g, &h, 0, 2, Great, 4);
        assert_eq!(hurt(&g, 3), if shut { 0 } else { 3 });
        assert_eq!((hurt(&g, 1), hurt(&g, 0)), (0, 0));
        assert_eq!(logged(&g, "the swing goes on"), !shut);
    }
}

#[test]
fn the_forecast_knows_where_the_walk_will_end() {
    let (mut g, _h) = with(0, Claymore, &[SWORD, SWORD]);
    place(&mut g, 2, 5.);
    place(&mut g, 3, 4.5);
    begin(&mut g, Christof);
    assert_eq!(words(&g, Great, 2).len(), 1);
    place(&mut g, 3, 8.);
    assert!(words(&g, Great, 2).is_empty());
    // From here he reaches the second one, but the blow is struck over there.
    place(&mut g, 3, -1.);
    assert!(words(&g, Great, 2).is_empty());
}

#[test]
fn a_greatsword_works_for_a_companion_and_only_for_him() {
    for (who, goes) in [(Wilhem, true), (Christof, false)] {
        let (mut g, h) = with(1, Claymore, &[SWORD, SWORD]);
        for (i, y) in [(0, 0.), (1, 10.), (2, 20.), (3, 30.)] {
            g.units[i].at = [30., y, 0.];
        }
        begin(&mut g, who);
        bare(&mut g, 3);
        weaken(&mut g, 2, 1);
        assert_eq!(words(&g, Great, 2).len(), usize::from(goes));
        deal(&mut g, &h, 0, 2, Great, 3);
        assert_eq!(hurt(&g, 3), if goes { 2 } else { 0 });
    }
}

#[test]
fn a_wounded_leg_brings_the_foe_down_before_the_scythe() {
    let (mut g, h) = with(0, Scythe, &[SWORD]);
    assert_eq!(words(&g, LEG, 2), [DOWN]);
    deal(&mut g, &h, 0, 2, LEG, 1);
    assert!(g.units[2].condition.grounded(g.round) && g.units[2].acted);
    assert!(logged(&g, "Christof / War scythe > Bone guard falls."));
    assert!(logged(
        &g,
        "Bone guard is on the ground and loses its next turn."
    ));
    // It is down already.
    assert!(words(&g, LEG, 2).is_empty());
    reloaded(&mut g);
}

#[test]
fn the_scythe_needs_the_leg_a_wound_and_a_blow() {
    let thrown = Attack::Called(Delivery::Throw, Location::Leg, false);
    let arm = Attack::Called(Delivery::Melee, Location::Arm, false);
    for (kind, lost, who) in [
        (LEG, 0, 0),
        (arm, 1, 0),
        (Attack::Strike, 1, 0),
        (thrown, 1, 0),
        (LEG, 1, 1),
    ] {
        let (mut g, h) = with(0, Scythe, &[SWORD]);
        assert_eq!(words(&g, kind, 2).is_empty(), kind != LEG);
        deal(&mut g, &h, who, 2, kind, lost);
        assert!(!g.units[2].condition.grounded(g.round), "{kind:?}");
        assert!(!g.units[2].acted && !logged(&g, "falls"));
    }
}

#[test]
fn a_named_foe_falls_before_the_scythe_as_long_as_it_can_lose_a_turn() {
    let (mut g, h) = with(0, Scythe, &[NAMED]);
    for falls in [true, false] {
        assert_eq!(!words(&g, LEG, 2).is_empty(), falls);
        deal(&mut g, &h, 0, 2, LEG, 1);
        assert_eq!(g.units[2].condition.grounded(g.round), falls);
        assert_eq!(g.units[2].acted, falls);
        assert!(sound(&g));
        close(&mut g);
        close(&mut g);
    }
}

#[test]
fn an_elder_who_rises_from_the_blow_stands() {
    for (item, kind) in [(Scythe, LEG), (Hammer, Great)] {
        let (mut g, h) = with(0, item, &[ELDER]);
        weaken(&mut g, 2, 1);
        deal(&mut g, &h, 0, 2, kind, 5);
        let c = &g.units[2].condition;
        assert!(g.units[2].risen(g.round) && !c.grounded(g.round));
        assert!(!slowed(&g, 2) && !logged(&g, &format!("{} >", item.name())));
        // For the rest of this round no wound stays on him.
        assert!(words(&g, kind, 2).is_empty());
    }
}

#[test]
fn a_scythe_works_for_a_companion_and_leaves_the_signet_for_another_blow() {
    let (mut g, h) = with(1, Scythe, &[SWORD, SWORD]);
    arm(&mut g, &h, 1, Item::Boar);
    place(&mut g, 2, 6.);
    g.units[1].at = [0.; 3];
    begin(&mut g, Wilhem);
    assert_eq!(words(&g, LEG, 2), [DOWN]);
    walk(&mut g, &h, [4.8 * METRE, 0., 0.]);
    deal(&mut g, &h, 0, 2, LEG, 1);
    assert!(g.units[2].condition.grounded(g.round));
    assert!(memory(&g, 0).charged == 0 && !logged(&g, "Boar signet"));
}

#[test]
fn a_fight_without_these_weapons_rolls_the_same_dice() {
    for kind in [Great, LEG, Attack::Strike] {
        let play = |item: Option<Item>| {
            let (mut g, h) = hall(&[SWORD, SWORD]);
            if let Some(item) = item {
                arm(&mut g, &h, 1, item);
            }
            weaken(&mut g, 2, 1);
            // Christof strikes, Wilhem has the weapon.
            g.attack(&h, kind);
            settle(&mut g, &h);
            trace_of(&g)
        };
        for item in [Hammer, Claymore, Scythe, Item::Halberd] {
            assert_eq!(play(None), play(Some(item)), "{kind:?} {item:?}");
        }
    }
}
