//! The Long Count: last in one round, first in the next.
use super::*;

/// One hero wears the ring. The foes are quick, so no die puts a hero first.
fn scene(wearer: usize) -> (Gate, Handle, Option<Person>) {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    for u in &mut g.units[2..] {
        u.f.wits = 30;
    }
    wear(&mut g, &h, wearer, LongCount);
    let me = person(&g, wearer);
    (g, h, me)
}
/// Plays this round to its end. This hero waits and acts after all others.
fn act_last(g: &mut Gate, me: Option<Person>) {
    let round = g.round;
    for _ in 0..40 {
        if g.round != round {
            return;
        }
        if person(g, g.current()) == me && g.usable(Action::Delay) {
            g.delay();
        } else {
            spend(g);
        }
    }
    panic!("round {round} never ends, {:?}: {}", g.phase, g.note);
}
fn first(g: &Gate) -> Option<Person> {
    person(g, g.order[0])
}

#[test]
fn whoever_acts_last_acts_first_in_the_next_round() {
    for wearer in [0, 1] {
        let (mut g, _h, me) = scene(wearer);
        act_last(&mut g, me);
        assert_eq!((g.round, first(&g)), (3, me));
        assert!(g.current() == HERO && person(&g, HERO) == me);
        assert!(logged(&g, "Acts first in this round") && g.went_first(HERO));
        // Nobody shares the place, whatever the dice say.
        for u in &mut g.units {
            (u.score, u.rating) = (10, 5);
        }
        assert!(!g.tied(0, 1) && g.tied(1, 2));
        // Without the ring the quick ones go first.
        let (mut g, h, me) = scene(wearer);
        assert!(g.kit_bag_mut(wearer).equip(LongCount));
        g.refit(&h, wearer);
        act_last(&mut g, me);
        assert!(g.round == 3 && g.order[0] >= g.team());
        assert!(!logged(&g, "Acts first in this round"));
    }
}

#[test]
fn it_never_works_two_rounds_running() {
    for wearer in [0, 1] {
        let (mut g, _h, me) = scene(wearer);
        let mut seen = Vec::new();
        for _ in 0..5 {
            act_last(&mut g, me);
            seen.push(first(&g) == me);
        }
        assert_eq!(seen, [true, false, true, false, true]);
    }
}

#[test]
fn only_a_place_in_the_line_that_was_used_counts() {
    use Turn::*;
    for t in [Regular, Passed, Late, Extra, Ambush] {
        let (mut g, ..) = scene(0);
        g.relic_turn_over(0, t);
        assert_eq!(memory(&g, 0).lasted, 2 * u32::from(t == Regular), "{t:?}");
        // The same kinds take the place away from him, or leave it to him.
        for other in [1, 2] {
            let (mut g, ..) = scene(0);
            g.relic_turn_over(0, Regular);
            g.relic_turn_over(other, t);
            let kept = memory(&g, 0).lasted == 2;
            assert_eq!(kept, t != Regular, "{t:?} of {other}");
        }
    }
    // Waiting for nothing is not worth a place.
    let (mut g, _h, me) = scene(0);
    until(&mut g, |g| person(g, g.current()) == me);
    g.delay();
    until(&mut g, |g| person(g, g.current()) == me);
    assert!(g.round == 2 && !g.usable(Action::Delay));
    pass(&mut g);
    assert_eq!(g.round, 3);
    assert_ne!(first(&g), me);
}

#[test]
fn a_foe_that_never_got_to_act_leaves_him_the_last_place() {
    // Dazed, dead, or it had nothing to do.
    for case in 0..3 {
        let (mut g, _h, me) = scene(0);
        g.order = vec![1, 2, 0, 3];
        g.turn = 2;
        match case {
            0 => {
                g.units[3].condition.dazed = 2;
                g.units[3].acted = true;
            }
            1 => g.units[3].f.wounds = g.units[3].f.health(),
            _ => {}
        }
        assert_eq!(g.last_already(), case < 2);
        spend(&mut g);
        if case == 2 {
            assert_eq!(g.current(), 3);
            g.rules.over = Some(Turn::Passed);
            g.end_turn();
        }
        assert_eq!((g.round, first(&g)), (3, me), "case {case}");
    }
}

#[test]
fn an_ambusher_a_daze_and_an_empty_finger_come_before_the_ring() {
    let ready = |wearer| {
        let (mut g, h, me) = scene(wearer);
        g.units[wearer].condition.relics.steel.lasted = 2;
        (g, h, me)
    };
    let (mut g, ..) = ready(1);
    g.rules.surprise = Some((2, true));
    g.round_start();
    assert_eq!(g.order[..2], [HERO, 1]);
    let (mut g, ..) = ready(1);
    g.units[1].condition.dazed = 3;
    g.round_start();
    assert!(g.order[0] >= g.team() && !g.went_first(1));
    let (mut g, h, _) = ready(1);
    assert!(g.kit_bag_mut(1).equip(LongCount));
    g.refit(&h, 1);
    g.round_start();
    assert!(g.order[0] >= g.team() && !g.went_first(1));
    // Two rounds later nobody remembers it.
    let (mut g, ..) = ready(1);
    g.round = 3;
    g.round_start();
    assert!(g.order[0] >= g.team());
}

#[test]
fn a_save_keeps_the_last_place_and_the_first() {
    let (mut g, h, _) = scene(1);
    wear(&mut g, &h, 0, Femur);
    // In a crowd a second action would be too hard.
    g.units[3].at = [400., 0., 0.];
    let (one, two) = (person(&g, 0), person(&g, 1));
    // Christof still has a strike to come when Wilhem has acted last.
    assert!(g.earn(0, Femur, 2, false));
    until(&mut g, |g| person(g, g.current()) == two);
    g.delay();
    to_the_swing(&mut g);
    assert_eq!((g.round, person(&g, HERO)), (2, one));
    let i = slot(&g, two);
    assert_eq!(memory(&g, i).lasted, 2);
    reloaded(&mut g);
    assert_eq!(memory(&g, i).lasted, 2);
    g.end_turn();
    assert_eq!((g.round, first(&g)), (3, two));
    reloaded(&mut g);
    assert!(g.went_first(HERO) && person(&g, HERO) == two);
    // And it still rests in the round after.
    act_last(&mut g, two);
    assert!(g.round == 4 && first(&g) != two);
}

#[test]
fn delay_says_what_the_ring_makes_of_it() {
    // The long tooltip and both cards say it.
    let here = |g: &Gate, text: &str| {
        let mut all = vec![told(g, Plan::Delay)];
        for more in [false, true] {
            let mut tip = canvas::Tooltip {
                source: [0; 4],
                title: String::new(),
                lines: Vec::new(),
                badge: None,
                accent: 0,
                more: None,
                peek: None,
            };
            g.finish_tip(Action::Plan(Plan::Delay), &mut tip, more);
            all.push(tip.lines);
        }
        for lines in all {
            let n = lines.iter().filter(|l| l.contains(text)).count();
            assert_eq!(n, 1, "{lines:?}");
        }
    };
    let (mut g, _h, me) = scene(0);
    here(&g, "Act last and you act first in the next round.");
    g.delay();
    until(&mut g, |g| person(g, g.current()) == me);
    // Now nobody is left to wait for, and the ring says that this is enough.
    assert!(g.last_already() && !g.usable(Action::Delay));
    assert!(!g.can_plan(Plan::Delay));
    assert_eq!(g.plan_reason(Plan::Delay), LAST_ALREADY);
    here(&g, LAST_ALREADY);
    assert!(!told(&g, Plan::Delay).join(" ").contains("Act last and"));
    let round = g.round;
    spend(&mut g);
    assert_eq!((g.round, first(&g)), (round + 1, me));
    here(&g, "It rests in the next one.");
    assert!(g.usable(Action::Delay));
    act_last(&mut g, me);
    assert_ne!(first(&g), me);
    // Somebody else has nothing to say about it.
    let (g, ..) = scene(1);
    assert!(g.relic_words(Plan::Delay, None).is_empty());
}
