//! Toomler's Femur: one more strike for a foe that is swept off its feet.
use super::*;

const FALLS: &str = "If it falls, one extra strike at round's end: 2 dice fewer, difficulty +2.";
const NONE: &str = "No extra strike. You get one extra action a round.";
const PROMISE: &str = "One extra strike when the round ends";

/// Christof has the bone and the first foe before him, who cannot stay on his
/// feet.
fn boned(foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = facing(foes);
    wear(&mut g, &h, 0, Femur);
    topple(&mut g, 2);
    (g, h)
}
fn topple(g: &mut Gate, i: usize) {
    let f = &mut g.units[i].f;
    (f.athletics, f.dex) = (0, 0);
}
/// Sweeps the foe that is aimed at. True if that earned a strike. The log and
/// the state say the same.
fn sweep(g: &mut Gate, h: &Handle) -> bool {
    let who = g.hero().person;
    g.history.clear();
    g.attack(h, Attack::Sweep);
    settle(g, h);
    assert!(logged(g, "   Sweep   "), "no Sweep. {}", g.note);
    let earned = line(g, Femur).is_some();
    if earned {
        assert_eq!(line(g, Femur).as_deref(), Some(PROMISE));
    }
    let i = g.units.iter().position(|u| u.person == who).unwrap();
    let due = |a: &tactics::Follow| a.relic == Some(Femur);
    assert_eq!(g.rules_of(i).queue.iter().any(due), earned);
    earned
}

#[test]
fn a_foe_that_falls_earns_one_strike_at_the_end_of_the_round() {
    let (mut g, h) = boned(&[SWORD]);
    let plain = forecast(&g, Attack::Strike);
    assert!(told(&g, SWEEP).contains(FALLS));
    let _watch = lands();
    assert!(sweep(&mut g, &h));
    assert!(logged(&g, "knocked down"));
    // Everybody else has his turn before that.
    assert!(to_the_strike(&mut g, &h) && g.round == 2);
    assert!(g.units.iter().skip(1).all(|u| u.acted));
    let a = g.rules.extra.unwrap();
    assert_eq!(
        (a.relic, a.attack, a.step),
        (Some(Femur), Attack::Strike, 2)
    );
    assert_eq!(
        (g.target, g.hero().person),
        (Some(2), Some(Person::Christof))
    );
    assert!(logged(&g, "Christof / Toomler's Femur > One more strike"));
    let now = forecast(&g, Attack::Strike);
    assert_eq!(now, (plain.0 - 2, plain.1 + 2));
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    assert_eq!(rolled(&g, Attack::Strike), now);
    // There is no second one, and the round ends.
    g.end_turn();
    assert!(g.round == 3 && g.rules.extra.is_none() && g.rules.queue.is_empty());
    turn_of(&mut g, &h, Person::Christof);
    assert!(told(&g, SWEEP).contains("one extra strike"));
}

#[test]
fn only_a_fall_earns_it() {
    let mut seen = [0; 3];
    for seed in 1..=120 {
        let (mut g, h) = facing(&[SWORD]);
        wear(&mut g, &h, 0, Femur);
        g.rng = seed;
        let earned = sweep(&mut g, &h);
        let fell = logged(&g, "knocked down");
        assert_eq!(earned, fell, "seed {seed} {:#?}", g.history);
        let stood = logged(&g, "regains footing");
        assert!(!(fell && stood));
        seen[if fell { 0 } else { 1 + usize::from(stood) }] += 1;
    }
    assert!(seen.iter().all(|&n| n > 3), "{seen:?}");
    // Without the bone nobody earns anything.
    let (mut g, h) = facing(&[SWORD]);
    topple(&mut g, 2);
    assert!(!told(&g, SWEEP).contains("strike at round's end"));
    let _watch = lands();
    assert!(!sweep(&mut g, &h));
    assert!(logged(&g, "knocked down") && !to_the_strike(&mut g, &h));
}

#[test]
fn a_miss_a_counter_or_a_death_earns_nothing() {
    let scripts: [fn(&Gate, &Impact, &mut Strike); 3] = [
        |_, _, s| (s.connected, s.counter, s.lost) = (false, false, 0),
        |_, _, s| (s.connected, s.counter, s.lost) = (true, true, 0),
        |_, _, s| {
            (s.connected, s.counter, s.lost) = (true, false, 30);
            s.damage_type = Damage::Lethal;
        },
    ];
    for (n, strike) in scripts.into_iter().enumerate() {
        let (mut g, h) = boned(&[SWORD, SWORD]);
        let _watch = probe(Script {
            strike: Some(strike),
            ..Default::default()
        });
        assert!(!sweep(&mut g, &h), "case {n}");
        assert_eq!(g.units[2].alive(), n < 2);
    }
}

#[test]
fn it_comes_once_a_round() {
    let (mut g, h) = boned(&[SWORD]);
    let p = &mut g.units[HERO].condition.powers;
    (p.speed, p.pending) = (1, 1);
    let _watch = lands();
    assert!(sweep(&mut g, &h));
    assert!(to_the_strike(&mut g, &h));
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    // Celerity gives him one more action, and the foe falls once more.
    turn_of(&mut g, &h, Person::Christof);
    assert!(g.round == 2 && g.hero().condition.powers.late);
    put(&mut g, 2, [40., 0., 0.]);
    g.target = Some(2);
    assert!(told(&g, SWEEP).contains(NONE));
    assert!(!sweep(&mut g, &h));
    assert!(logged(&g, "knocked down"));
    assert!(!to_the_strike(&mut g, &h));
    assert_eq!(g.round, 3);
}

#[test]
fn whoever_got_an_action_already_earns_nothing() {
    let (mut g, h) = boned(&[SWORD]);
    g.note_swing(HERO);
    assert!(told(&g, SWEEP).contains(NONE));
    let _watch = lands();
    assert!(!sweep(&mut g, &h));
    // The wraps have given the turn back.
    let (mut g, h) = boned(&[Kind::Rat]);
    wear(&mut g, &h, 0, Wraps);
    assert!(told(&g, SWEEP).contains(FALLS));
    let _watch = lands();
    g.attack(&h, Attack::Kick);
    settle(&mut g, &h);
    assert!(g.goes_on() && told(&g, SWEEP).contains(NONE));
    assert!(!sweep(&mut g, &h));
    assert!(logged(&g, "knocked down"));
}

#[test]
fn a_foe_that_lies_already_has_to_stay_down() {
    let (mut g, h) = boned(&[SWORD]);
    let u = &mut g.units[2];
    (u.condition.floored, u.acted) = (2, true);
    let words = "If it stays down, one extra strike at round's end";
    assert!(told(&g, SWEEP).contains(words));
    let _watch = lands();
    assert!(sweep(&mut g, &h));
    assert!(to_the_strike(&mut g, &h));
}

#[test]
fn a_companion_a_mortal_and_an_empty_vampire_earn_it_too() {
    for wearer in [0, 1] {
        for blood in [None, Some(0), Some(9)] {
            let (mut g, h) = facing(&[SWORD]);
            topple(&mut g, 2);
            bled(&mut g, wearer, blood);
            hand_over(&mut g, &h, wearer, &[Femur]);
            let him = g.hero().person;
            assert!(told(&g, SWEEP).contains(FALLS));
            let _watch = lands();
            // No save takes a mortal who has company.
            let saved = |g: &mut Gate| {
                if blood.is_some() {
                    reloaded(g);
                }
            };
            assert!(sweep(&mut g, &h));
            saved(&mut g);
            assert!(to_the_strike(&mut g, &h));
            assert_eq!((g.hero().person, g.target), (him, Some(2)));
            assert_eq!(g.hero().f.vampire, blood.is_some());
            saved(&mut g);
            let now = forecast(&g, Attack::Strike);
            g.attack(&h, Attack::Strike);
            settle(&mut g, &h);
            assert_eq!(rolled(&g, Attack::Strike), now);
            g.end_turn();
            assert_eq!(g.round, 3);
        }
    }
}

#[test]
fn a_sweep_at_the_end_of_a_series_earns_it_as_well() {
    use series::{Series, Step};
    let guard = Step::Guard(Defense::Dodge(0));
    let last = Step::Attack(Attack::Sweep, None);
    let plan = Plan::Series(Series([Some(guard), Some(last), None, None]));
    let (mut g, h) = boned(&[Kind::Rat]);
    let words = format!("Sweep   /   {FALLS}");
    assert_eq!(g.relic_words(plan, Some(2)), [words]);
    let _watch = lands();
    // It would step out of reach before the Sweep comes.
    g.units[2].acted = true;
    g.declare(&h, plan);
    assert!(to_the_strike(&mut g, &h), "{}", g.note);
    assert_eq!(g.rules.extra.unwrap().attack, Attack::Sweep);
    assert!(sweep(&mut g, &h));
    g.end_turn();
    assert!(to_the_strike(&mut g, &h));
    assert_eq!(g.rules.extra.unwrap().relic, Some(Femur));
    assert_eq!(g.round, 2);
}

#[test]
fn an_ambush_earns_it_for_the_first_round() {
    let mut seen = [0; 3];
    for seed in 1..=512 {
        if seen.iter().all(|&n| n > 0) {
            break;
        }
        let (mut g, h) = boned(&[SWORD]);
        unaware(&mut g, seed);
        assert!(told(&g, SWEEP).contains(FALLS));
        let _watch = lands();
        g.open_attack(&h, 2, Attack::Sweep);
        if g.rules.opening.is_some() {
            continue;
        }
        let how = match g.rules.surprise {
            Some((_, true)) => 0,
            Some(_) => 1,
            None => 2,
        };
        seen[how] += 1;
        settle(&mut g, &h);
        assert_eq!(line(&g, Femur).as_deref(), Some(PROMISE), "seed {seed}");
        assert!(to_the_strike(&mut g, &h) && g.round == 1);
    }
    assert!(seen.iter().all(|&n| n > 0), "{seen:?}");
}

#[test]
fn a_strike_that_would_fail_is_not_promised() {
    const HARD: &str = "No extra strike at this foe. It would reach difficulty 10.";
    const HURT: &str = "No extra strike at this foe. It would have no dice.";
    // A second sword is within reach of him, here or where the Sweep takes him,
    // or his wounds leave him no dice for a second action.
    let cases: [(Change, &str); 3] = [
        (|g| put(g, 3, [0., -40., 0.]), HARD),
        (
            |g| {
                put(g, 2, [140., 0., 0.]);
                put(g, 3, [100., -50., 0.]);
            },
            HARD,
        ),
        (|g| g.units[HERO].f.injure(Damage::Lethal, 6), HURT),
    ];
    for (n, (set, words)) in cases.into_iter().enumerate() {
        let (mut g, h) = boned(&[SWORD, SWORD]);
        g.remaining = 300.;
        assert!(told(&g, SWEEP).contains(FALLS));
        set(&mut g);
        assert!(told(&g, SWEEP).contains(words), "{n} {}", told(&g, SWEEP));
        // Nobody walks about before it is due.
        for i in [2, 3] {
            g.units[i].acted = true;
        }
        let _watch = lands();
        assert!(sweep(&mut g, &h));
        g.history.clear();
        assert!(!to_the_strike(&mut g, &h), "case {n}");
        assert!(logged(&g, "The extra strike is lost."));
        assert!(g.round == 3 && g.rules.queue.is_empty());
    }
    // Somebody else within reach is easier to hit, so the strike goes there.
    let (mut g, h) = boned(&[SWORD, Kind::Rat]);
    put(&mut g, 3, [0., -40., 0.]);
    assert!(told(&g, SWEEP).contains(HARD));
    g.units[3].acted = true;
    let _watch = lands();
    assert!(sweep(&mut g, &h) && to_the_strike(&mut g, &h));
    assert_eq!(g.target, Some(3));
}

#[test]
fn the_bone_stays_in_his_hands_until_its_strike() {
    let (mut g, h) = boned(&[SWORD]);
    let _watch = lands();
    assert!(sweep(&mut g, &h) && to_the_strike(&mut g, &h));
    g.act(&h, Action::Item(Femur));
    assert_eq!(g.note, "Wait for a free action.");
    assert!(g.relic(HERO, Femur) && g.rules.extra.is_some());
}

#[test]
fn nobody_left_to_strike_at_ends_the_fight_as_ever() {
    let (mut g, h) = boned(&[SWORD]);
    let watch = lands();
    assert!(sweep(&mut g, &h));
    drop(watch);
    // Wilhem finishes it first.
    let _watch = kills();
    turn_of(&mut g, &h, Person::Wilhem);
    put(&mut g, 2, [-160., 250., 0.]);
    g.target = Some(2);
    g.attack(&h, Attack::Strike);
    finish(&mut g, &h);
    let queues = [0, 1].map(|i| g.rules_of(i).queue.len());
    assert_eq!(queues, [0, 0]);
}
