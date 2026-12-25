//! The Pit fighter's wraps: when a Kick keeps the turn, and what the next
//! action costs then.
use super::*;

const ONE: &str = "A hit keeps your turn. Next action: 2 dice fewer, difficulty +2.";
const NONE: &str = "This Kick does not keep your turn.";

/// Christof wears the wraps and has the first foe before him.
fn wrapped(foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = facing(foes);
    wear(&mut g, &h, 0, Wraps);
    (g, h)
}
/// Kicks the foe that is aimed at. True if the turn goes on. The log, the state
/// and the note say the same.
fn kick(g: &mut Gate, h: &Handle) -> bool {
    g.history.clear();
    g.attack(h, Attack::Kick);
    settle(g, h);
    assert!(logged(g, "   Kick   "), "no Kick. {}", g.note);
    let on = g.goes_on();
    let said = line(g, Wraps);
    assert_eq!(said.as_deref(), on.then_some("The turn goes on"));
    let over = g.hero().acted || g.current() != HERO;
    assert!(on != over, "{:?} {}", g.phase, g.note);
    on
}

#[test]
fn a_kick_that_lands_keeps_the_turn_once_a_round() {
    let (mut kept, mut hurt) = (0, 0);
    for seed in 1..=60 {
        // It has no sword, so a second Kick is not too hard.
        let (mut g, h) = wrapped(&[Kind::Resident(Resident::WarBeast)]);
        g.rng = seed;
        // It has to live through both.
        let _watch = probe(Script {
            strike: Some(|_, _, s| s.lost = s.lost.min(1)),
            ..Default::default()
        });
        assert!(told(&g, KICK).contains(ONE));
        let on = kick(&mut g, &h);
        let wounded = g.units[2].f.wounds > 0;
        assert!(on || !wounded, "seed {seed} hit and lost the turn");
        kept += u32::from(on);
        hurt += u32::from(wounded);
        if on {
            assert!(told(&g, KICK).contains(NONE));
            assert!(!kick(&mut g, &h), "twice in a round");
        }
        // The next round is a new one.
        let _watch = lands();
        turn_after(&mut g, &h);
        assert!(told(&g, KICK).contains(ONE));
    }
    assert!((10..60).contains(&kept) && hurt > 5, "{kept} {hurt}");
}
/// Christof's turn in the next round.
fn turn_after(g: &mut Gate, h: &Handle) {
    let round = g.round;
    rest(g, h);
    turn_of(g, h, Person::Christof);
    assert_eq!(g.round, round + 1);
}

#[test]
fn a_kick_that_misses_ends_the_turn() {
    let (mut g, h) = wrapped(&[SWORD]);
    let _watch = misses();
    assert!(!kick(&mut g, &h));
    // Turned back on him it has landed, but not where it should.
    let (mut g, h) = wrapped(&[SWORD]);
    let _watch = probe(Script {
        strike: Some(|_, _, s| (s.connected, s.counter, s.lost) = (true, true, 0)),
        ..Default::default()
    });
    assert!(!kick(&mut g, &h));
}

#[test]
fn only_a_kick_does_it() {
    for k in [Attack::Strike, Attack::Punch, Attack::Tackle, Attack::Sweep] {
        let (mut g, h) = wrapped(&[SWORD]);
        assert!(!told(&g, Plan::Single(k)).contains("keep"), "{k:?}");
        let _watch = lands();
        g.attack(&h, k);
        settle(&mut g, &h);
        assert!(!g.goes_on() && line(&g, Wraps).is_none(), "{k:?}");
    }
}

#[test]
fn the_next_action_costs_what_the_forecast_says() {
    use Attack::*;
    for next in [Strike, Punch, Sweep, Tackle, Kick] {
        for armed in [true, false] {
            let (mut g, h) = wrapped(&[Kind::Rat]);
            if !armed {
                g.campaign.bag.sheathed = true;
                g.refit(&h, HERO);
            }
            let plain = forecast(&g, next);
            let _watch = lands();
            assert!(kick(&mut g, &h));
            let now = forecast(&g, next);
            assert_eq!(now, (plain.0 - 2, plain.1 + 2), "{next:?} {armed}");
            g.history.clear();
            g.attack(&h, next);
            settle(&mut g, &h);
            assert_eq!(rolled(&g, next), now, "{next:?} {armed}");
            // That was all, and the round goes on.
            assert!(!g.goes_on() && g.hero().acted);
            rest(&mut g, &h);
            assert_eq!(g.round, 3);
        }
    }
}

#[test]
fn a_late_action_of_celerity_goes_on_as_well() {
    let (mut g, h) = wrapped(&[Kind::Rat]);
    let p = &mut g.units[HERO].condition.powers;
    (p.speed, p.pending) = (1, 1);
    let _watch = lands();
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    g.end_turn();
    turn_of(&mut g, &h, Person::Christof);
    assert!(g.round == 2 && g.hero().condition.powers.late);
    put(&mut g, 2, [40., 0., 0.]);
    put(&mut g, 0, [0.; 3]);
    g.target = Some(2);
    assert!(told(&g, KICK).contains(ONE));
    assert!(kick(&mut g, &h));
    let now = forecast(&g, Attack::Strike);
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    assert_eq!(rolled(&g, Attack::Strike), now);
    rest(&mut g, &h);
    assert_eq!(g.round, 3);
}

#[test]
fn the_kept_turn_can_be_passed() {
    let (mut g, h) = wrapped(&[SWORD]);
    let _watch = lands();
    assert!(kick(&mut g, &h));
    g.end_turn();
    assert!(!g.goes_on() && g.round == 2);
    rest(&mut g, &h);
    assert_eq!(g.round, 3);
}

#[test]
fn no_turn_comes_back_in_a_series() {
    use series::{Series, Step};
    let guard = Step::Guard(Defense::Dodge(0));
    let kick = Step::Attack(Attack::Kick, None);
    let plan = Plan::Series(Series([Some(guard), Some(kick), None, None]));
    let (mut g, h) = wrapped(&[Kind::Rat]);
    let words = "Kick   /   In a series it does not keep your turn.";
    assert_eq!(g.relic_words(plan, Some(2)), [words]);
    let _watch = lands();
    // It would step out of reach before the Kick comes.
    g.units[2].acted = true;
    g.declare(&h, plan);
    assert!(to_the_strike(&mut g, &h), "{}", g.note);
    assert_eq!(g.rules.extra.unwrap().attack, Attack::Kick);
    assert!(told(&g, KICK).contains(NONE));
    g.attack(&h, Attack::Kick);
    settle(&mut g, &h);
    assert!(logged(&g, "   Kick   ") && line(&g, Wraps).is_none());
    assert!(!g.goes_on());
    // The planner says it while the series is put together.
    let (mut g, h) = wrapped(&[Kind::Rat]);
    g.panel = Panel::Planner;
    g.start_draft();
    assert!(told(&g, KICK).contains(ONE));
    g.edit_draft(&h, planner::Edit::Add(guard));
    g.edit_draft(&h, planner::Edit::Add(kick));
    assert!(told(&g, KICK).contains("In a series it does not keep your turn."));
}

#[test]
fn an_ambush_keeps_no_turn_and_says_so() {
    let words = "A hit keeps your turn, but not in an ambush.";
    let mut seen = [0; 3];
    for seed in 1..=512 {
        if seen.iter().all(|&n| n > 0) {
            break;
        }
        let (mut g, h) = wrapped(&[SWORD]);
        unaware(&mut g, seed);
        assert!(told(&g, KICK).contains(words));
        let _watch = lands();
        g.open_attack(&h, 2, Attack::Kick);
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
        // An ambush that failed is an ordinary attack.
        assert_eq!(line(&g, Wraps).is_some(), how == 2, "seed {seed}");
        rest(&mut g, &h);
    }
    assert!(seen.iter().all(|&n| n > 0), "{seen:?}");
}

#[test]
fn whoever_got_an_action_already_gets_no_turn_back() {
    // An old gift swings again, or the bone has promised a strike.
    let spoil: [Change; 2] = [
        |g| g.note_swing(HERO),
        |g| assert!(g.earn(HERO, Femur, 2, false)),
    ];
    for spoil in spoil {
        let (mut g, h) = wrapped(&[SWORD]);
        spoil(&mut g);
        assert!(told(&g, KICK).contains(NONE));
        let _watch = lands();
        assert!(!kick(&mut g, &h));
    }
}

#[test]
fn before_his_turn_the_words_are_about_the_rule() {
    let (mut g, _h) = wrapped(&[SWORD]);
    g.phase = Phase::Enemy;
    g.turn = 2;
    let words = "Once a round, a hit keeps your turn. Next action: 2 dice fewer, difficulty +2.";
    assert_eq!(g.relic_words(KICK, Some(2)), [words]);
}

#[test]
fn a_companion_a_mortal_and_an_empty_vampire_keep_theirs_too() {
    for wearer in [0, 1] {
        for blood in [None, Some(0), Some(9)] {
            let (mut g, h) = facing(&[SWORD]);
            bled(&mut g, wearer, blood);
            hand_over(&mut g, &h, wearer, &[Wraps]);
            assert_eq!(g.hero().f.vampire, blood.is_some());
            assert!(told(&g, KICK).contains(ONE));
            let him = g.hero().person;
            let _watch = lands();
            assert!(kick(&mut g, &h));
            assert_eq!(g.hero().person, him);
        }
    }
}

#[test]
fn a_save_in_the_kept_turn_gives_nothing_twice() {
    let (mut g, h) = wrapped(&[Kind::Rat]);
    let _watch = lands();
    assert!(kick(&mut g, &h));
    let now = forecast(&g, Attack::Strike);
    reloaded(&mut g);
    assert!(g.goes_on() && told(&g, KICK).contains(NONE));
    assert_eq!(forecast(&g, Attack::Strike), now);
    assert!(!kick(&mut g, &h));
    reloaded(&mut g);
    rest(&mut g, &h);
    assert_eq!(g.round, 3);
}

#[test]
fn with_giants_blood_the_foe_flies_and_he_goes_after_it() {
    let (mut g, h) = wrapped(&[SWORD]);
    wear(&mut g, &h, 0, GiantsBlood);
    g.scout_flights(&h);
    let both = format!("Drives it back 3 m. No damage. {ONE}");
    assert!(told(&g, KICK).contains(&both), "{}", told(&g, KICK));
    let plain = forecast(&g, Attack::Strike);
    let _watch = lands();
    assert!(kick(&mut g, &h));
    assert_eq!(line(&g, GiantsBlood).as_deref(), Some("Driven back 3 m"));
    assert!(distance(g.units[2].at, [205., 0., 0.]) < 0.1);
    // Rooted to the spot he can still end the turn.
    g.remaining = 0.;
    g.attack(&h, Attack::Strike);
    assert!(g.walk.is_none() && g.pending.is_none() && g.goes_on());
    g.remaining = 400.;
    g.history.clear();
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    assert_eq!(rolled(&g, Attack::Strike), (plain.0 - 2, plain.1 + 2));
    assert!(distance(g.hero().at, g.units[2].at) < 2.1 * METRE);
}

#[test]
fn a_foe_that_dies_of_it_leaves_the_turn_for_another() {
    let (mut g, h) = wrapped(&[Kind::Rat, Kind::Rat]);
    put(&mut g, 3, [0., -40., 0.]);
    let _watch = kills();
    assert!(kick(&mut g, &h));
    assert!(!g.units[2].alive());
    g.target = Some(3);
    g.attack(&h, Attack::Strike);
    finish(&mut g, &h);
    // It was the only one.
    let (mut g, h) = wrapped(&[Kind::Rat]);
    g.attack(&h, Attack::Kick);
    finish(&mut g, &h);
    assert!(!g.goes_on() && g.units[HERO].condition.relics == State::default());
}
