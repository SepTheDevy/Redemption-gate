//! Boar signet, Surgeon's grip and Pilgrim's cord.
use super::*;
use crate::gate::badges::tests::mark;
use Item::{Boar, FineCut, Mercy};
use Person::{Christof, Wilhem};

const RUN: &str = "Boar signet: a wound also knocks it down.";
const TORN: &str = "tears the wound open.";
const ARM: Attack = Attack::Called(Delivery::Melee, Location::Arm, false);

/// Christof wears the signet and one foe stands so far off.
fn charge(metres: f32) -> (Gate, Handle) {
    let (mut g, h) = with(0, Boar, &[SWORD, SWORD]);
    place(&mut g, 2, metres);
    g.units[3].at = [900., 500., 0.];
    begin(&mut g, Christof);
    (g, h)
}
fn down(g: &Gate, i: usize) -> bool {
    g.units[i].condition.grounded(g.round)
}

#[test]
fn a_run_of_four_metres_brings_the_foe_down_and_costs_its_turn() {
    let (mut g, h) = charge(6.);
    assert_eq!(memory(&g, 0).far, [2, 3]);
    assert_eq!(words(&g, Attack::Strike, 2), [RUN]);
    reloaded(&mut g);
    let _blow = hits::<1>();
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    assert!(down(&g, 2) && g.units[2].acted && hurt(&g, 2) == 1);
    assert!(logged(&g, "Christof / Boar signet > Bone guard 1 falls."));
    assert!(logged(
        &g,
        "Bone guard is on the ground and loses its next turn."
    ));
    assert_eq!(
        (memory(&g, 0).charged, memory(&g, 0).far.len()),
        (g.round, 0)
    );
    reloaded(&mut g);
}

#[test]
fn the_run_has_to_begin_four_metres_off() {
    let _blow = hits::<1>();
    for (metres, falls) in [(3.9, false), (4., true), (4.1, true)] {
        let (mut g, h) = charge(metres);
        assert_eq!(!words(&g, Attack::Strike, 2).is_empty(), falls, "{metres}");
        // Where he stands when he strikes does not matter.
        walk(&mut g, &h, [-60., 0., 0.]);
        assert_eq!(!words(&g, Attack::Strike, 2).is_empty(), falls, "{metres}");
        g.attack(&h, Attack::Strike);
        settle(&mut g, &h);
        assert_eq!((hurt(&g, 2), down(&g, 2)), (1, falls), "{metres}");
        assert_eq!(g.units[2].acted, falls, "{metres}");
    }
}

#[test]
fn a_run_cut_short_can_be_saved_and_finished() {
    let (mut g, h) = charge(6.);
    walk(&mut g, &h, [2. * METRE, 0., 0.]);
    assert!(distance(g.hero().at, g.units[2].at) < 4.1 * METRE);
    reloaded(&mut g);
    assert_eq!(memory(&g, 0).far, [2, 3]);
    let _blow = hits::<1>();
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    assert!(down(&g, 2));
}

#[test]
fn a_foe_that_notices_him_on_the_way_falls_as_well() {
    let (mut g, h) = with(0, Boar, &[SWORD, SWORD]);
    place(&mut g, 2, -9.);
    place(&mut g, 3, 8.);
    g.units[3].engaged = false;
    g.order.retain(|&i| i != 3);
    begin(&mut g, Christof);
    assert_eq!(memory(&g, 0).far, [2, 3]);
    reloaded(&mut g);
    walk(&mut g, &h, [6. * METRE, 0., 0.]);
    assert!(
        g.units[3].engaged && g.range(3) < 6. * METRE,
        "{:?}",
        g.note
    );
    g.target = Some(3);
    assert_eq!(words(&g, Attack::Strike, 3), [RUN]);
    let _blow = hits::<1>();
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    assert!(down(&g, 3) && g.units[3].acted);
}

#[test]
fn only_the_first_close_blow_has_the_run_behind_it() {
    use Attack::*;
    // What it was and what became of it does not matter.
    for (first, lost) in [(Strike, 0), (Kick, 0), (Great, 0), (Sweep, 0), (Head, 0)] {
        let (mut g, h) = charge(6.);
        walk(&mut g, &h, [4.8 * METRE, 0., 0.]);
        deal(&mut g, &h, 0, 2, first, lost);
        assert!(memory(&g, 0).far.is_empty() && words(&g, Strike, 2).is_empty());
        deal(&mut g, &h, 0, 2, Strike, 1);
        assert!(!down(&g, 2), "{first:?}");
    }
    // Neither a shot nor a hold is a blow. They leave the run as it was.
    let thrown = Called(Delivery::Throw, Location::Body, false);
    for other in [Shot, thrown, Throw, Hold, Clinch, Disarm] {
        let (mut g, h) = charge(6.);
        walk(&mut g, &h, [4.8 * METRE, 0., 0.]);
        assert!(words(&g, other, 2).is_empty(), "{other:?}");
        deal(&mut g, &h, 0, 2, other, 1);
        assert!(!down(&g, 2), "{other:?}");
        deal(&mut g, &h, 0, 2, Strike, 1);
        assert!(down(&g, 2), "{other:?}");
    }
}

#[test]
fn bare_hands_do_as_well_and_a_blow_turned_back_does_nothing() {
    for kind in [Attack::Punch, Attack::Kick, Attack::Tackle] {
        let (mut g, h) = charge(6.);
        walk(&mut g, &h, [5.2 * METRE, 0., 0.]);
        assert_eq!(words(&g, kind, 2), [RUN], "{kind:?}");
        deal(&mut g, &h, 0, 2, kind, 1);
        assert!(down(&g, 2) && g.units[2].acted, "{kind:?}");
    }
    let (mut g, h) = charge(6.);
    walk(&mut g, &h, [4.8 * METRE, 0., 0.]);
    let mut back = effect(0, 2, Attack::Strike, 1);
    back.s.counter = true;
    g.rules.effects.push(back);
    g.phase = Phase::Resolve;
    g.finish(&h);
    assert!(!down(&g, 0) && !down(&g, 2) && memory(&g, 0).charged == 0);
    assert_eq!((hurt(&g, 0), hurt(&g, 2)), (1, 0));
}

#[test]
fn the_signet_works_once_a_round() {
    let (mut g, h) = charge(6.);
    walk(&mut g, &h, [4.8 * METRE, 0., 0.]);
    deal(&mut g, &h, 0, 2, Attack::Strike, 1);
    assert!(down(&g, 2));
    // Celerity gives him another turn in the same round.
    place(&mut g, 3, 10.8);
    begin(&mut g, Christof);
    assert_eq!(memory(&g, 0).far, [3]);
    assert!(words(&g, Attack::Strike, 3).is_empty());
    walk(&mut g, &h, [9.5 * METRE, 0., 0.]);
    deal(&mut g, &h, 0, 3, Attack::Strike, 1);
    assert!(!down(&g, 3) && hurt(&g, 3) == 1);
    // The next round is another matter.
    close(&mut g);
    begin(&mut g, Christof);
    g.units[3].at[0] += 6. * METRE;
    begin(&mut g, Christof);
    let near = [g.units[3].at[0] - 1.5 * METRE, 0., 0.];
    walk(&mut g, &h, near);
    deal(&mut g, &h, 0, 3, Attack::Strike, 1);
    assert!(down(&g, 3));
}

#[test]
fn whoever_has_acted_or_may_not_lose_a_turn_only_falls() {
    // It has acted already.
    let (mut g, h) = charge(6.);
    g.units[2].acted = true;
    walk(&mut g, &h, [4.8 * METRE, 0., 0.]);
    deal(&mut g, &h, 0, 2, Attack::Strike, 1);
    assert!(down(&g, 2) && g.units[2].condition.dazed == 0);
    assert!(logged(&g, "Boar signet > Bone guard 1 falls."));
    assert!(!logged(&g, "loses its next turn"));
    // It has lost one in the last round.
    let (mut g, h) = charge(6.);
    g.units[2].condition.denied = g.round - 1;
    walk(&mut g, &h, [4.8 * METRE, 0., 0.]);
    deal(&mut g, &h, 0, 2, Attack::Strike, 1);
    assert!(down(&g, 2) && !g.units[2].acted);
    assert!(logged(&g, "Bone guard 1 falls, but keeps its turn."));
    assert!(!logged(&g, "loses its next turn"));
    // It is on the ground, so there is nothing left to bring down.
    let (mut g, h) = charge(6.);
    g.units[2].condition.prone = true;
    assert!(words(&g, Attack::Strike, 2).is_empty());
    walk(&mut g, &h, [4.8 * METRE, 0., 0.]);
    deal(&mut g, &h, 0, 2, Attack::Strike, 1);
    assert!(!g.units[2].acted && memory(&g, 0).charged == 0);
}

#[test]
fn a_named_foe_loses_one_turn_in_a_fight_and_falls_every_time() {
    let (mut g, h) = with(0, Boar, &[NAMED]);
    for (n, robbed) in [true, false].into_iter().enumerate() {
        place(&mut g, 2, 6.);
        g.units[HERO].at = [0.; 3];
        begin(&mut g, Christof);
        assert_eq!(words(&g, Attack::Strike, 2), [RUN]);
        walk(&mut g, &h, [4.8 * METRE, 0., 0.]);
        deal(&mut g, &h, 0, 2, Attack::Strike, 1);
        assert!(down(&g, 2), "{n}");
        assert_eq!(g.units[2].acted, robbed, "{n}");
        close(&mut g);
        // Two rounds later it is still the same fight.
        close(&mut g);
    }
}

#[test]
fn the_signet_works_for_a_companion_and_only_for_its_wearer() {
    let _blow = hits::<1>();
    for (who, falls) in [(Wilhem, true), (Christof, false)] {
        let (mut g, h) = with(1, Boar, &[SWORD]);
        place(&mut g, 2, 6.);
        g.units[1].at = [0., 40., 0.];
        begin(&mut g, who);
        assert_eq!(!words(&g, Attack::Strike, 2).is_empty(), falls);
        reloaded(&mut g);
        g.attack(&h, Attack::Strike);
        settle(&mut g, &h);
        assert_eq!((hurt(&g, 2), down(&g, 2)), (1, falls));
        assert_eq!(logged(&g, "Wilhem / Boar signet >"), falls);
    }
}

#[test]
fn a_blow_without_the_signet_rolls_the_same_dice() {
    let play = |ring: bool| {
        let (mut g, h) = hall(&[SWORD, SWORD]);
        if ring {
            arm(&mut g, &h, 1, Boar);
        }
        place(&mut g, 2, 6.);
        begin(&mut g, Christof);
        g.attack(&h, Attack::Strike);
        settle(&mut g, &h);
        trace_of(&g)
    };
    assert_eq!(play(false), play(true));
}

#[test]
fn a_plan_of_several_blows_and_a_blow_that_waits_say_what_is_true() {
    let (mut g, _h) = charge(6.);
    g.panel = Panel::Planner;
    let first = "Boar signet: the first blow also knocks it down if it wounds.";
    assert_eq!(words(&g, Attack::Strike, 2), [first]);
    g.panel = Panel::World;
    // His first blow has fallen, and a tie keeps its wound open.
    g.rules.effects.push(effect(0, 2, Attack::Strike, 1));
    assert!(words(&g, Attack::Strike, 2).is_empty());
    g.rules.effects.clear();
    assert_eq!(words(&g, Attack::Strike, 2), [RUN]);
    g.units[2].f.wounds = g.units[2].f.health();
    assert!(words(&g, Attack::Strike, 2).is_empty());
}

#[test]
fn a_called_wound_tears_when_the_foe_walks() {
    let bow = Attack::Called(Delivery::Bow, Location::Head, false);
    let thrown = Attack::Called(Delivery::Throw, Location::Leg, false);
    for kind in [Attack::Head, LEG, Attack::Bypass, ARM, bow, thrown] {
        let (mut g, h) = with(0, FineCut, &[SWORD]);
        g.units[2].f.wounds = 0;
        assert_eq!(
            words(&g, kind, 2),
            ["Surgeon's grip: a wound costs it 1 health when it next walks."]
        );
        deal(&mut g, &h, 0, 2, kind, 1);
        assert_eq!(memory(&g, 2).cut, Some((2, Christof)), "{kind:?}");
        let told = |g: &Gate| mark(g, 2, FineCut.name()).map(|m| m.0);
        assert_eq!(told(&g).unwrap(), "Loses 1 health when it next walks");
        reloaded(&mut g);
        stroll(&mut g, &h, 2, 1.5, Goal::Ground);
        assert_eq!(hurt(&g, 2), 2, "{kind:?}");
        assert!(memory(&g, 2).cut.is_none() && logged(&g, TORN));
        assert_eq!(told(&g), None);
        assert_eq!(g.units[2].condition.grudge, Some(Christof));
        // It tears once.
        stroll(&mut g, &h, 2, 1.5, Goal::Ground);
        assert_eq!(hurt(&g, 2), 2);
    }
}

#[test]
fn other_blows_and_clean_cuts_leave_no_open_wound() {
    use vtm_game::rpg::firearms::{Fire, Gun, Mode};
    let shot = Attack::Called(
        Delivery::Bullet(Fire {
            gun: Gun::Pistol,
            mode: Mode::Single,
            off: false,
        }),
        Location::Head,
        false,
    );
    let (mut g, h) = with(0, FineCut, &[SWORD]);
    for kind in [
        Attack::Strike,
        Attack::Great,
        Attack::Shot,
        Attack::Sweep,
        shot,
    ] {
        assert!(words(&g, kind, 2).is_empty(), "{kind:?}");
        g.units[2].f.wounds = 0;
        deal(&mut g, &h, 0, 2, kind, 1);
        assert!(memory(&g, 2).cut.is_none(), "{kind:?}");
    }
    deal(&mut g, &h, 0, 2, Attack::Head, 0);
    assert!(memory(&g, 2).cut.is_none());
    // Nor does somebody without the gloves.
    deal(&mut g, &h, 1, 2, Attack::Head, 1);
    assert!(memory(&g, 2).cut.is_none());
}

#[test]
fn less_than_a_metre_and_a_push_leave_it_closed() {
    let (mut g, h) = with(0, FineCut, &[SWORD]);
    deal(&mut g, &h, 0, 2, Attack::Head, 1);
    stroll(&mut g, &h, 2, 0.9, Goal::Ground);
    assert!(g.shove(&h, [0.; 3], 2, 2.) > 1.9);
    assert_eq!(hurt(&g, 2), 1);
    assert!(memory(&g, 2).cut.is_some());
    stroll(&mut g, &h, 2, 1., Goal::Ground);
    assert_eq!(hurt(&g, 2), 2);
}

#[test]
fn the_wound_closes_after_the_next_round_and_without_the_gloves() {
    let (mut g, h) = with(0, FineCut, &[SWORD]);
    deal(&mut g, &h, 0, 2, Attack::Head, 1);
    close(&mut g);
    assert!(memory(&g, 2).cut.is_some() && g.walk_price(2) > 0.);
    reloaded(&mut g);
    // A new wound begins the time anew.
    deal(&mut g, &h, 0, 2, Attack::Head, 1);
    close(&mut g);
    assert_eq!(memory(&g, 2).cut, Some((3, Christof)));
    close(&mut g);
    assert!(memory(&g, 2).cut.is_none() && g.walk_price(2) == 0.);
    deal(&mut g, &h, 0, 2, Attack::Head, 1);
    assert!(g.kit_bag_mut(0).equip(FineCut) && !g.kit_bag(0).worn(FineCut));
    let was = hurt(&g, 2);
    assert!(g.walk_price(2) == 0. && !g.stays_put(2));
    stroll(&mut g, &h, 2, 2., Goal::Ground);
    assert_eq!(hurt(&g, 2), was);
}

#[test]
fn the_gloves_work_for_a_companion_whoever_is_in_control() {
    let (mut g, h) = with(1, FineCut, &[SWORD]);
    begin(&mut g, Wilhem);
    deal(&mut g, &h, 0, 2, LEG, 1);
    assert_eq!(memory(&g, 2).cut, Some((2, Wilhem)));
    g.take_control(1);
    decide(&mut g);
    assert!(g.hero().person == Some(Christof) && g.walk_price(2) > 0.);
    reloaded(&mut g);
    stroll(&mut g, &h, 2, 1.5, Goal::Ground);
    assert_eq!(
        (hurt(&g, 2), g.units[2].condition.grudge),
        (2, Some(Wilhem))
    );
    assert!(logged(
        &g,
        "Wilhem / Surgeon's grip > Bone guard tears the wound open."
    ));
}

/// A foe with an open wound and one level of health left runs for its life.
fn last_steps(foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = with(0, FineCut, foes);
    deal(&mut g, &h, 0, 2, Attack::Head, 1);
    weaken(&mut g, 2, 1);
    broken(&mut g, 2, nerve::Way::Run);
    g.units[HERO].acted = true;
    g.units[1].acted = true;
    stroll(&mut g, &h, 2, 3., Goal::Flee);
    assert!(!g.units[2].alive() && memory(&g, 2).bled());
    assert!(logged(&g, TORN));
    (g, h)
}

#[test]
fn a_wound_that_kills_in_the_middle_of_a_flight_ends_the_turn() {
    let (mut g, h) = last_steps(&[SWORD, SWORD]);
    for _ in 0..60 {
        if g.current() == 3 || g.phase == Phase::Player {
            break;
        }
        step(&mut g, &h);
    }
    assert!(!g.units[2].engaged && logged(&g, "Bone guard 1 defeated."));
    // It counts as a kill and not as a flight.
    let (level, key) = (g.campaign.level(), g.units[2].key);
    assert!(level.defeated.contains(&key) && !level.left.contains(&key));
    assert!(g.current() == 3 && g.phase == Phase::Enemy);
}

#[test]
fn the_last_foe_can_die_of_its_wound() {
    let (mut g, h) = last_steps(&[SWORD]);
    for _ in 0..60 {
        if g.phase == Phase::Explore {
            break;
        }
        step(&mut g, &h);
    }
    assert!(g.phase == Phase::Explore && g.round == 0 && g.order.is_empty());
    assert!(logged(&g, "Bone guard defeated.") && !logged(&g, "escapes"));
}

#[test]
fn a_death_in_a_tie_waits_for_the_blows_of_that_instant() {
    let (mut g, h) = with(0, FineCut, &[SWORD, SWORD]);
    deal(&mut g, &h, 0, 2, Attack::Head, 1);
    weaken(&mut g, 2, 1);
    for i in [0, 2, 3] {
        (g.units[i].score, g.units[i].rating) = (12, 5);
    }
    g.order = vec![3, 2, 0, 1];
    g.units[3].acted = true;
    g.rules.effects.push(effect(3, 0, Attack::Strike, 1));
    stroll(&mut g, &h, 2, 3., Goal::Flee);
    assert!(!g.units[2].alive() && g.units[2].engaged);
    settle(&mut g, &h);
    assert!(g.phase == Phase::Player && g.pending_wounds() && g.current() == HERO);
    assert_eq!(g.order.get(g.turn), Some(&HERO));
    reloaded(&mut g);
    g.end_turn();
    settle(&mut g, &h);
    assert!(!g.pending_wounds() && hurt(&g, 1) + hurt(&g, 0) == 1);
    assert!(!g.units[2].engaged && logged(&g, "Bone guard 1 defeated."));
    reloaded(&mut g);
}

#[test]
fn whoever_would_die_of_a_walk_stays_where_it_is() {
    for (left, walks) in [(1, false), (3, true)] {
        let (mut g, h) = with(0, FineCut, &[SWORD]);
        deal(&mut g, &h, 0, 2, Attack::Head, 1);
        place(&mut g, 2, 6.);
        weaken(&mut g, 2, left);
        assert_eq!(g.stays_put(2), !walks);
        (g.units[0].acted, g.units[1].acted, g.turn) = (true, true, 1);
        let _still = hits::<0>();
        g.end_turn();
        for _ in 0..200 {
            if matches!(g.phase, Phase::Player | Phase::Explore) {
                break;
            }
            step(&mut g, &h);
        }
        assert!(g.phase == Phase::Player && g.round == 3, "{left}");
        assert_eq!(logged(&g, TORN), walks);
        assert_eq!(g.units[2].at == [6. * METRE, 0., 0.], !walks);
        assert!(g.units[2].alive());
    }
}

#[test]
fn an_elder_who_rises_has_no_open_wound_left() {
    let (mut g, h) = with(0, FineCut, &[ELDER]);
    // The wound that fells him closes with the others.
    let all = g.units[2].f.health();
    deal(&mut g, &h, 0, 2, Attack::Head, all);
    assert!(g.units[2].risen(g.round) && memory(&g, 2).cut.is_none());
    assert!(words(&g, Attack::Head, 2).is_empty());
    // An older one does so too.
    let (mut g, h) = with(0, FineCut, &[ELDER]);
    deal(&mut g, &h, 0, 2, Attack::Head, 1);
    assert!(memory(&g, 2).cut.is_some());
    deal(&mut g, &h, 1, 2, Attack::Strike, all);
    assert!(g.units[2].risen(g.round) && memory(&g, 2).cut.is_none());
    // And he can rise after the wound itself has felled him.
    let (mut g, h) = with(0, FineCut, &[ELDER]);
    deal(&mut g, &h, 0, 2, Attack::Head, 1);
    weaken(&mut g, 2, 1);
    assert!(g.stays_put(2));
    stroll(&mut g, &h, 2, 3., Goal::Flee);
    assert!(g.units[2].alive() && g.units[2].risen(g.round));
    assert!(memory(&g, 2).cut.is_none());
}

/// Christof wears the cord and stands three metres from Wilhem.
fn friends(wearer: usize) -> (Gate, Handle) {
    let (mut g, h) = with(wearer, Mercy, &[SWORD]);
    g.units[1 - wearer].at = [-3. * METRE, 0., 0.];
    let who = g.units[wearer].person.unwrap();
    begin(&mut g, who);
    assert_eq!(g.units[1].at, [-3. * METRE, 0., 0.]);
    (g, h)
}
const BY_HIM: Pos = [-1.8 * METRE, 0., 0.];

#[test]
fn a_walk_to_an_ally_frees_him_and_sets_him_on_his_feet() {
    for wearer in [0, 1] {
        let (mut g, h) = friends(wearer);
        let (me, him) = (g.hero().name(), g.units[1].name());
        g.turns[0].rules.grip = hold(2, false, 2);
        g.units[1].condition.bite_foe = Some(2);
        let c = &mut g.units[1].condition;
        (c.prone, c.stumble, c.unbalanced) = (true, true, 2);
        reloaded(&mut g);
        walk(&mut g, &h, BY_HIM);
        assert!(g.rules_of(1).grip.is_none());
        let c = &g.units[1].condition;
        assert!(!c.prone && !c.stumble && !c.still_unbalanced(g.round) && c.bite_foe.is_none());
        assert!(logged(
            &g,
            &format!("{me} / Pilgrim's cord > {him} is free.")
        ));
        // It is no action, and the foe has not lost one.
        assert!(!g.hero().acted && g.phase == Phase::Player);
        assert!(!g.units[2].acted && g.units[2].condition.dazed == 0);
        reloaded(&mut g);
        assert_eq!(memory(&g, 0).freed, [g.units[1].person.unwrap()]);
    }
}

#[test]
fn the_cord_works_once_for_each_ally_and_in_every_fight_anew() {
    let (mut g, h) = friends(0);
    g.units[1].condition.prone = true;
    walk(&mut g, &h, BY_HIM);
    assert!(!g.units[1].condition.prone);
    close(&mut g);
    begin(&mut g, Christof);
    g.units[1].condition.prone = true;
    walk(&mut g, &h, [2. * METRE, 0., 0.]);
    walk(&mut g, &h, BY_HIM);
    assert!(g.units[1].condition.prone, "once is all there is");
    // A new fight.
    g.units[2].f.wounds = g.units[2].f.health();
    g.finish(&h);
    assert!(g.round == 0 && memory(&g, 0).empty());
}

#[test]
fn a_step_beside_somebody_is_no_walk_and_far_off_is_not_beside() {
    let (mut g, h) = friends(0);
    g.units[HERO].at = [-1.6 * METRE, 0., 0.];
    g.units[1].condition.prone = true;
    walk(&mut g, &h, [-2.4 * METRE, 0., 0.]);
    assert!(g.units[1].condition.prone);
    // Two short walks of one turn are one walk.
    walk(&mut g, &h, [-2.1 * METRE, 0., 0.]);
    assert!(!g.units[1].condition.prone);
    let (mut g, h) = friends(0);
    g.units[1].condition.prone = true;
    walk(&mut g, &h, [-1.4 * METRE, 0., 0.]);
    assert!(g.units[1].condition.prone);
}

#[test]
fn a_closed_door_between_them_is_in_the_way() {
    for shut in [true, false] {
        let (mut g, h) = friends(0);
        g.units[1].condition.prone = true;
        g.units[HERO].at = [-1.8 * METRE, 2. * METRE, 0.];
        if shut {
            g.map.doors.push(wall(-2.4 * METRE));
        }
        walk(&mut g, &h, BY_HIM);
        assert_eq!(g.units[1].condition.prone, shut);
        assert_eq!(memory(&g, 0).freed.is_empty(), shut);
    }
}

#[test]
fn a_fall_gives_its_turn_back_and_a_daze_does_not() {
    // Knocked down after his turn. The fall alone costs the next one.
    let (mut g, h) = friends(0);
    let next = g.round + 1;
    let c = &mut g.units[1].condition;
    (c.floored, c.dazed) = (next, next);
    walk(&mut g, &h, BY_HIM);
    let c = &g.units[1].condition;
    assert_eq!((c.floored, c.dazed), (0, 0));
    // A stunned man stands. There is nothing to free him from.
    let (mut g, h) = friends(0);
    let c = &mut g.units[1].condition;
    (c.dazed, c.blinded) = (next, 1);
    walk(&mut g, &h, BY_HIM);
    let c = &g.units[1].condition;
    assert_eq!((c.dazed, c.blinded), (next, 1));
    assert!(memory(&g, 0).freed.is_empty() && !logged(&g, "is free."));
}

#[test]
fn nobody_is_freed_from_his_own_hold_or_without_the_cord() {
    let (mut g, h) = friends(0);
    // Wilhem holds the foe himself.
    g.turns[0].rules.grip = hold(2, false, HERO);
    walk(&mut g, &h, BY_HIM);
    assert!(g.rules_of(1).grip.is_some() && memory(&g, 0).freed.is_empty());
    let (mut g, h) = friends(0);
    assert!(g.kit_bag_mut(0).equip(Mercy) && !g.kit_bag(0).worn(Mercy));
    g.units[1].condition.prone = true;
    walk(&mut g, &h, BY_HIM);
    assert!(g.units[1].condition.prone);
}

#[test]
fn a_walk_into_a_blow_ends_beside_an_ally_too() {
    let (mut g, h) = friends(0);
    g.units[1].condition.prone = true;
    g.units[2].at = [-5. * METRE, 0., 0.];
    let _blow = hits::<1>();
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    assert!(hurt(&g, 2) == 1);
    let near = distance(g.hero().at, g.units[1].at) <= 1.5 * METRE;
    assert_eq!(!g.units[1].condition.prone, near);
    assert!(near, "the test wants him beside his friend");
}
