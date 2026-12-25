//! One more strike at the end of a round and a turn that goes on. Who gets
//! them, what they cost and what happens when they cannot be used.
use super::*;
use Item::*;
use resume::tests::reloaded;
use tactics::Plan;

const SWORD: Kind = Kind::Resident(Resident::BoneSword);

/// Everybody has acted, so the round comes to its queued strikes.
fn close(g: &mut Gate) {
    for u in &mut g.units {
        u.acted = true;
    }
    g.turn = g.order.len();
    g.rules.effects.clear();
    g.phase = Phase::Player;
    g.end_turn();
}

/// Lets blows and their wounds run out, until somebody has to decide.
fn settle(g: &mut Gate, h: &Handle) {
    for _ in 0..60 {
        if !matches!(g.phase, Phase::Resolve) && g.pending.is_none() {
            return;
        }
        choice::tests::step(g, h);
    }
    panic!("the blow never ends, {:?}", g.phase);
}

/// Christof has just hit with a relic that gives turns back.
fn kept() -> (Gate, Handle, Watch) {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, Wraps);
    let watch = probe(Script {
        keeps: Some(Wraps),
        strike: Some(|_, _, s| s.lost = 0),
        ..Default::default()
    });
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    (g, h, watch)
}

fn person(g: &Gate, i: usize) -> Option<Person> {
    g.units[i].person
}

#[test]
fn the_strike_comes_at_the_end_of_the_round_and_costs_a_second_action() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, Femur);
    let plain = g.attack_profile(Attack::Strike, 2);
    assert!(g.earn(0, Femur, 2, false));
    assert!(g.rules.extra.is_none() && g.phase == Phase::Player);
    close(&mut g);
    let a = g.rules.extra.expect("the strike is due");
    assert_eq!((a.relic, a.step, g.target), (Some(Femur), 2, Some(2)));
    assert!(g.phase == Phase::Player && !g.units[HERO].acted);
    assert!(logged(&g, "One more strike") && g.note.contains(Femur.name()));
    assert_eq!(g.round, 2);
    let f = g.attack_profile(Attack::Strike, 2);
    assert_eq!(
        plain.attack_pool(Attack::Strike) - f.attack_pool(Attack::Strike),
        2
    );
    let hard = |f: Fighter| Attack::Strike.difficulty(f, g.profile(2));
    assert_eq!(hard(f), hard(plain) + 2);
    assert!(g.possible(Attack::Strike, 2) && !g.possible(Attack::Kick, 2));
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    assert!(g.units[HERO].acted);
    g.end_turn();
    assert!(g.rules.extra.is_none() && g.round == 3);
}

#[test]
fn a_free_strike_looks_for_another_foe_and_a_fixed_one_does_not() {
    for (fixed, spoil) in [(false, 0), (true, 0), (false, 1), (true, 1)] {
        let (mut g, h) = fight(&[SWORD, SWORD]);
        wear(&mut g, &h, 0, HeartShield);
        assert!(g.earn(0, HeartShield, 2, fixed));
        let u = &mut g.units[2];
        match spoil {
            0 => u.f.wounds = u.f.health(),
            _ => u.at = [2000., 0., 0.],
        }
        close(&mut g);
        let due = g.rules.extra.is_some();
        assert_eq!(due, !fixed, "fixed {fixed}, spoiled {spoil}");
        assert_eq!(logged(&g, "The extra strike is lost"), fixed);
        if due {
            assert_eq!(g.target, Some(3));
        } else {
            assert_eq!(g.round, 3, "the round goes on without it");
        }
    }
}

#[test]
fn everybody_out_of_reach_ends_the_round_without_a_strike() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, Femur);
    assert!(g.earn(0, Femur, 2, false));
    g.units[2].at = [3000., 0., 0.];
    close(&mut g);
    assert!(g.round == 3 && g.rules.extra.is_none() && g.rules.queue.is_empty());
}

#[test]
fn a_guard_stands_through_the_strike() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, HeartShield);
    g.guard = Defense::Block(0);
    g.rules.guard_step = 0;
    assert!(g.earn(0, HeartShield, 2, true));
    close(&mut g);
    assert!(g.rules.extra.is_some() && g.guard == Defense::Block(0));
    assert_eq!(g.rules.guard_step, 0);
}

#[test]
fn two_people_each_get_their_strike_in_one_round() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, Femur);
    wear(&mut g, &h, 1, HeartShield);
    g.units[2].at = [40., 25., 0.];
    let (one, two) = (person(&g, 0), person(&g, 1));
    assert!(g.earn(0, Femur, 2, false) && g.earn(1, HeartShield, 2, true));
    close(&mut g);
    assert_eq!(person(&g, HERO), one);
    reloaded(&mut g);
    g.units[HERO].acted = true;
    g.end_turn();
    assert_eq!(person(&g, HERO), two);
    assert_eq!(g.rules.extra.and_then(|a| a.relic), Some(HeartShield));
    reloaded(&mut g);
    g.units[HERO].acted = true;
    g.end_turn();
    assert_eq!(g.round, 3);
}

#[test]
fn a_forced_strike_falls_on_a_friend_by_itself() {
    for wearer in [0, 1] {
        let (mut g, h) = fight(&[SWORD]);
        wear(&mut g, &h, wearer, EvilAxe);
        let friend = 1 - wearer;
        let (me, him) = (person(&g, wearer), person(&g, friend));
        // He is hurt already and would fall to any wound.
        g.units[friend].f.wounds = g.units[friend].f.health() - 1;
        let _watch = probe(Script {
            strike: Some(|_, _, s| (s.connected, s.lost) = (true, 9)),
            ..Default::default()
        });
        assert!(g.earn(wearer, EvilAxe, friend, true));
        close(&mut g);
        assert_eq!(person(&g, HERO), me);
        let to = g.friend_due().expect("the friend is due");
        assert_eq!(person(&g, to), him);
        assert_eq!(g.target, Some(2), "a friend is never the target");
        assert!(g.compelled() && g.note.contains("strikes at"));
        reloaded(&mut g);
        assert_eq!(g.friend_due(), Some(to));
        assert!(!g.possible(g.rules.extra.unwrap().attack, 2));
        choice::tests::step(&mut g, &h);
        assert!(g.pending.as_ref().is_some_and(|p| p.to == to));
        settle(&mut g, &h);
        assert!(g.units[HERO].acted && g.units[to].alive());
        assert_eq!(g.units[to].f.wounds, g.units[to].f.health() - 1);
        assert_ne!(g.phase, Phase::Defeat);
        assert!(!logged(&g, "Luck"));
    }
}

#[test]
fn a_friend_takes_a_wound_that_leaves_him_standing() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, EvilAxe);
    let _watch = probe(Script {
        strike: Some(|_, _, s| (s.connected, s.lost) = (true, 2)),
        ..Default::default()
    });
    assert!(g.earn(0, EvilAxe, 1, true));
    close(&mut g);
    choice::tests::step(&mut g, &h);
    settle(&mut g, &h);
    let f = g.units[1].f;
    assert_eq!(f.wounds + f.bashing, 2);
    reloaded(&mut g);
}

#[test]
fn a_forced_strike_that_finds_no_way_ends_the_turn() {
    let spoil: [fn(&mut Gate); 3] = [
        |g| g.units[1].at = [2000., 0., 0.],
        |g| g.units[HERO].condition.prone = true,
        |g| {
            g.rules.grip = Some(tactics::Grip {
                foe: 2,
                clinch: false,
                holder: HERO,
            })
        },
    ];
    for (n, spoil) in spoil.into_iter().enumerate() {
        let (mut g, h) = fight(&[SWORD]);
        wear(&mut g, &h, 0, EvilAxe);
        assert!(g.earn(0, EvilAxe, 1, true));
        // Once before it is due and once while it is.
        let mut late = g.units[1].f;
        spoil(&mut g);
        close(&mut g);
        assert!(g.rules.extra.is_none() && g.round == 3, "case {n}");
        let (mut g, h) = fight(&[SWORD]);
        wear(&mut g, &h, 0, EvilAxe);
        assert!(g.earn(0, EvilAxe, 1, true));
        close(&mut g);
        spoil(&mut g);
        std::mem::swap(&mut late, &mut g.units[1].f);
        choice::tests::step(&mut g, &h);
        assert!(g.rules.extra.is_none() && g.round == 3, "late case {n}");
        assert!(g.units[1].f.wounds == 0);
    }
}

#[test]
fn only_a_forced_strike_may_name_a_friend_and_nobody_himself() {
    let (mut g, h) = fight(&[SWORD]);
    for item in [EvilAxe, Femur] {
        wear(&mut g, &h, 0, item);
    }
    assert!(!g.earn(0, EvilAxe, 1, false) && !g.earn(0, EvilAxe, 0, true));
    g.units[HERO].condition.relics = State::default();
    assert!(!g.earn(0, Femur, 1, true));
    assert!(g.may_earn(0));
    // With nobody left to fight there is nothing to win.
    g.units[2].f.wounds = g.units[2].f.health();
    assert!(!g.may_earn(0) && !g.earn(0, EvilAxe, 1, true));
}

#[test]
fn a_promise_follows_the_friend_when_control_changes() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, EvilAxe);
    assert!(g.earn(0, EvilAxe, 1, true));
    let him = person(&g, 1);
    g.turn = 1;
    g.take_control(1);
    let a = g.rules_of(1).queue[0];
    assert_eq!((a.target, person(&g, 0)), (0, him));
    reloaded(&mut g);
    g.turn = 0;
    g.take_control(1);
    assert_eq!(g.rules_of(0).queue[0].target, 1);
}

#[test]
fn a_promise_at_the_wrong_body_is_refused_in_a_save() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, EvilAxe);
    assert!(g.earn(0, EvilAxe, 1, true));
    reloaded(&mut g);
    let change: [fn(&mut tactics::Follow); 4] = [
        |a| a.target = 0,
        |a| a.fixed = false,
        |a| a.relic = Some(Femur),
        |a| a.relic = Some(Sword),
    ];
    for (n, change) in change.into_iter().enumerate() {
        let mut bad = g.rules.queue[0];
        change(&mut bad);
        let good = std::mem::replace(&mut g.rules.queue[0], bad);
        let kept = g.turn_snapshot();
        let refused = kept.map_or(true, |bytes| !resume::tests::holds(&bytes));
        assert!(refused, "case {n}");
        g.rules.queue[0] = good;
    }
}

#[test]
fn a_blow_can_give_the_turn_back_at_the_price_of_a_second_action() {
    let (g, h) = fight(&[SWORD]);
    let plain = g.attack_profile(Attack::Strike, 2);
    drop((g, h));
    let (mut g, h, watch) = kept();
    assert!(watch.calls().contains(&"keeps 0 2".into()));
    assert!(g.goes_on() && g.phase == Phase::Player && g.current() == HERO);
    assert!(logged(&g, "The turn goes on") && g.note.contains("second one"));
    let f = g.attack_profile(Attack::Strike, 2);
    let pool = |f: Fighter| f.attack_pool(Attack::Strike);
    assert_eq!(pool(plain) - pool(f), 2);
    reloaded(&mut g);
    assert!(g.goes_on());
    assert_eq!(pool(g.attack_profile(Attack::Strike, 2)), pool(f));
    // Once a round, so this one is the last.
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    assert!(!g.goes_on() && g.units[HERO].acted);
    assert!(!g.earn(0, Wraps, 2, false));
    g.end_turn();
    assert_eq!(g.units[HERO].condition.relics.kept, 0);
}

#[test]
fn an_old_gift_that_eases_second_actions_is_spent_on_it() {
    let (mut g, h, _watch) = kept();
    let gift = wonders::Gift::Step;
    assert!(g.units[HERO].condition.imprint.keep(gift));
    let ready = |g: &Gate| g.units[HERO].condition.imprint.has(gift);
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    assert!(!ready(&g));
}

#[test]
fn a_companion_keeps_his_turn_as_well() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 1, Wraps);
    let _watch = probe(Script {
        keeps: Some(Wraps),
        ..Default::default()
    });
    g.units[2].at = [40., 25., 0.];
    g.units[2].f.stamina = 9;
    g.units[HERO].acted = true;
    let him = person(&g, 1);
    g.end_turn();
    assert_eq!(person(&g, HERO), him);
    g.attack(&h, Attack::Kick);
    settle(&mut g, &h);
    assert!(g.goes_on() && person(&g, HERO) == him);
    reloaded(&mut g);
    assert!(g.goes_on());
}

#[test]
fn a_turn_given_back_allows_attack_and_defence_only() {
    let (mut g, h, _watch) = kept();
    for p in [
        Plan::Delay,
        Plan::Run,
        Plan::Feint,
        Plan::Hide,
        Plan::Rise(true),
    ] {
        assert!(!g.can_plan(p), "{p:?}");
        assert!(g.kept_refusal(p).is_some());
    }
    assert!(!g.usable(Action::Sprint) && !g.usable(Action::Delay));
    assert!(g.focus_reason().is_some());
    assert!(g.usable(Action::End) && g.possible(Attack::Strike, 2));
    assert!(g.kept_refusal(Plan::Single(Attack::Strike)).is_none());
    let d = Defense::Parry(0);
    assert!(g.can_guard(d, 0));
    let shown = g.guard_glance(d, true);
    assert!(shown[0].starts_with("Second action"));
    assert!(shown.contains(&"This defense applies to one attack.".into()));
    let pool = |g: &Gate| g.defending(2, HERO, d).defense_pool(d);
    let now = pool(&g);
    // Every forecast says the dice that will be rolled.
    let kick = |g: &Gate| g.attack_profile(Attack::Kick, 2).attack_pool(Attack::Kick);
    let few = kick(&g);
    let rows = |g: &Gate, p: Plan| g.hint(Action::Plan(p)).join(" ");
    let shown = rows(&g, Plan::Guard(d));
    assert!(shown.contains(&format!("{now}d10")), "{now} {shown}");
    assert!(rows(&g, Plan::Guard(d)).contains("This defense applies to one attack."));
    assert!(rows(&g, Plan::Single(Attack::Kick)).contains(&format!("{few}d10")));
    g.units[HERO].condition.relics.kept = 0;
    assert_eq!((pool(&g), kick(&g)), (now + 2, few + 2));
    g.units[HERO].condition.relics.kept = g.round;
    g.defend(&h, d);
    // Wilhem is up now and Christof's guard waits for the first attack.
    assert!(g.turns[0].guard == d && g.rules_of(1).guard_step == 2);
    reloaded(&mut g);
}

#[test]
fn ending_a_turn_that_was_given_back_is_no_pass() {
    let (mut g, _h, watch) = kept();
    watch.calls();
    g.relic_pass();
    g.end_turn();
    let calls = watch.calls();
    assert!(calls.contains(&"turn 0 Regular".into()), "{calls:?}");
    assert!(!g.goes_on());
}

#[test]
fn no_turn_comes_back_in_a_series_an_ambush_or_after_another_gift() {
    let spoil: [fn(&mut Gate); 5] = [
        |g| g.rules.surprise = Some((2, false)),
        |g| {
            assert!(g.earn(0, Wraps, 2, false));
        },
        |g| g.note_swing(HERO),
        |g| g.guard = Defense::Block(0),
        |g| g.rules.guards.push_back((Defense::Block(0), 0)),
    ];
    for (n, spoil) in spoil.into_iter().enumerate() {
        let (mut g, h) = fight(&[SWORD]);
        wear(&mut g, &h, 0, Wraps);
        assert!(g.may_keep());
        spoil(&mut g);
        assert!(!g.may_keep(), "case {n}");
    }
    // A late action may, it is a turn like any other.
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, Wraps);
    g.units[HERO].condition.powers.late = true;
    assert!(g.may_keep());
}

#[test]
fn a_turn_goes_on_while_its_wounds_wait_for_a_tie() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, Wraps);
    let _watch = probe(Script {
        keeps: Some(Wraps),
        ..Default::default()
    });
    g.units[2].f.stamina = 9;
    g.order = vec![0, 2, 1];
    for i in 0..3 {
        g.units[i].score = 10;
        g.units[i].rating = 5;
    }
    assert!(g.tied(0, 1));
    g.attack(&h, Attack::Kick);
    settle(&mut g, &h);
    assert!(g.goes_on() && g.current() == HERO && g.phase == Phase::Player);
    assert!(g.pending_wounds());
    reloaded(&mut g);
    assert!(g.goes_on() && g.pending_wounds());
    g.attack(&h, Attack::Strike);
    for _ in 0..200 {
        if g.current() != HERO || g.phase == Phase::Defeat {
            return;
        }
        if g.phase == Phase::Player {
            g.end_turn();
        } else {
            choice::tests::step(&mut g, &h);
        }
    }
    panic!("the tie never ends");
}
