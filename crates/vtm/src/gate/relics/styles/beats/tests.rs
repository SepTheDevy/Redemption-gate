use super::super::super::tests::{Script, Watch, fight, logged, probe, styles::style};
use super::*;
use resume::tests::reloaded;
use tactics::Follow;

const SWORD: Kind = Kind::Resident(Resident::BoneSword);
const GREAT: Kind = Kind::Resident(Resident::BoneGreat);
/// No sword of his own makes a riposte harder than it has to be.
const RAT: Kind = Kind::Szlachta;

/// Every blow wounds for one level, or none does.
fn wounds(lost: bool) -> Watch {
    probe(Script {
        strike: Some(if lost {
            |_, _, s| (s.connected, s.lost, s.counter, s.dazed) = (true, 1, false, false)
        } else {
            |_, _, s| (s.connected, s.lost, s.counter, s.dazed) = (false, 0, false, false)
        }),
        ..Default::default()
    })
}
fn settle(g: &mut Gate, h: &Handle) {
    for _ in 0..60 {
        if !matches!(g.phase, Phase::Resolve) && g.pending.is_none() {
            return;
        }
        choice::tests::step(g, h);
    }
    panic!("the blow never ends, {:?}", g.phase);
}
/// Everybody has acted and the planned riposte of the hero in control is due.
/// He wears so many rubies.
fn answer(wearer: usize, stones: usize, foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = fight(foes);
    if wearer == 1 {
        // Wilhem normally brings a halberd. Its extra difficulty would
        // make this second move illegal even without a sword guard.
        let b = g.kit_bag_mut(wearer);
        b.add(Item::Sword, 1);
        b.equip(Item::Sword);
    }
    style(&mut g, &h, wearer, Family::Ruby, stones);
    // Keep the reserve foe outside the melee. Its flanking pressure and
    // a sword guard would push a two-move riposte to difficulty ten.
    if g.units.len() > 3 {
        g.units[3].at = [8. * METRE, 0., 0.];
    }
    if wearer > 0 {
        g.take_control(wearer);
    }
    for u in &mut g.units {
        u.acted = true;
    }
    g.turn = g.order.len();
    g.rules.riposte_ok = true;
    g.rules.extra = Some(Follow {
        attack: Attack::Riposte,
        step: 2,
        target: 2,
        fixed: true,
        forecast: Some((5, 6)),
        relic: None,
    });
    g.units[HERO].acted = false;
    (g.phase, g.target, g.timer) = (Phase::Player, Some(2), 0);
    (g, h)
}
fn riposte(g: &mut Gate, h: &Handle) {
    g.attack(h, Attack::Riposte);
    assert!(g.pending.is_some(), "{}", g.note);
    settle(g, h);
    next(g);
}
/// The strike has done its work and whatever is due comes.
fn next(g: &mut Gate) {
    if g.phase == Phase::Player && g.units[HERO].acted {
        g.end_turn();
    }
    g.timer = 0;
}

#[test]
fn a_riposte_that_wounds_earns_a_strike_at_the_end_of_the_round() {
    for wearer in [0, 1] {
        let (mut g, h) = answer(wearer, 3, &[GREAT, SWORD]);
        let _watch = wounds(true);
        riposte(&mut g, &h);
        assert!(logged(&g, "One more strike when the round ends"));
        let a = g.rules.extra.expect("the strike is due");
        assert!(a.relic.is_some_and(ruby));
        assert_eq!((a.target, a.fixed, a.step), (2, true, 2));
        assert!(!g.possible(Attack::Strike, 3), "at that foe and no other");
        reloaded(&mut g);
        // Three stones do no more than that, and it happens once.
        g.attack(&h, Attack::Strike);
        settle(&mut g, &h);
        next(&mut g);
        assert_eq!(g.round, 3);
        assert_eq!(g.units[2].condition.denied, 0);
        assert!(g.rules.queue.is_empty());
    }
}

#[test]
fn without_a_wound_or_a_third_stone_nothing_is_earned() {
    for (stones, lost) in [(5, false), (2, true)] {
        let (mut g, h) = answer(0, stones, &[GREAT]);
        let _watch = wounds(lost);
        riposte(&mut g, &h);
        assert_eq!(g.round, 3, "{stones} stones");
        assert_ne!(g.units[0].condition.relics.earned, 2);
    }
}

/// A riposte or another blow that has just done its work.
fn blow(kind: Attack, by: Option<Item>, counter: bool) -> Blow {
    Blow {
        who: 0,
        to: 2,
        kind,
        s: Strike {
            lost: 1,
            connected: true,
            counter,
            ..Default::default()
        },
        follow: true,
        by,
        fell: false,
        killed: false,
        meant: None,
        spare: 0,
        away: 0.,
        stays: false,
    }
}

#[test]
fn a_free_counter_a_fallen_foe_or_a_strike_already_given_earn_nothing() {
    let earned = |spoil: fn(&mut Gate), kind, counter| {
        let (mut g, h) = answer(0, 5, &[SWORD, SWORD]);
        spoil(&mut g);
        let before = g.rules.queue.len();
        Beats.settled(&mut g, &h, &blow(kind, None, counter));
        g.rules.queue.len() > before
    };
    let riposte = Attack::Riposte;
    assert!(earned(|_| (), riposte, false));
    assert!(!earned(|_| (), riposte, true));
    assert!(!earned(|_| (), Attack::Strike, false));
    let spoil: [fn(&mut Gate); 6] = [
        |g| g.units[2].f.wounds = g.units[2].f.health(),
        |g| {
            g.units[2].condition.nerve.gone = Some(nerve::Way::Yield);
            g.units[2].engaged = false;
        },
        |g| {
            assert!(g.earn(0, Item::Femur, 2, false));
        },
        |g| g.units[0].condition.relics.earned = 2,
        |g| g.units[0].condition.relics.swung = 2,
        |g| g.units[0].wild_mut().wolf = true,
    ];
    for (n, spoil) in spoil.into_iter().enumerate() {
        assert!(!earned(spoil, riposte, false), "case {n}");
    }
}

#[test]
fn a_foe_who_is_gone_or_out_of_reach_lets_the_strike_lapse() {
    let spoil: [fn(&mut Gate); 2] = [
        |g| g.units[2].f.wounds = g.units[2].f.health(),
        |g| g.units[2].at = [2000., 0., 0.],
    ];
    for (n, spoil) in spoil.into_iter().enumerate() {
        let (mut g, h) = answer(0, 5, &[SWORD, SWORD]);
        Beats.settled(&mut g, &h, &blow(Attack::Riposte, None, false));
        assert_eq!(g.rules.queue.len(), 1);
        spoil(&mut g);
        g.units[HERO].acted = true;
        g.end_turn();
        assert!(logged(&g, "The extra strike is lost."), "case {n}");
        assert!(g.round == 3 && g.rules.extra.is_none(), "case {n}");
    }
}

#[test]
fn five_stones_make_the_second_wound_cost_a_turn() {
    for wearer in [0, 1] {
        let (mut g, h) = answer(wearer, 5, &[GREAT, SWORD]);
        let _watch = wounds(true);
        riposte(&mut g, &h);
        let line = "Two Beats: a wound costs this foe its next turn.";
        let strike = Plan::Single(Attack::Strike);
        assert_eq!(g.relic_words(strike, Some(2)), [line]);
        g.attack(&h, Attack::Strike);
        settle(&mut g, &h);
        next(&mut g);
        assert!(logged(&g, "is struck twice and loses its next turn."));
        assert_eq!(g.units[2].condition.denied, 3);
    }
    // No wound, no price.
    let (mut g, h) = answer(0, 5, &[GREAT]);
    let watch = wounds(true);
    riposte(&mut g, &h);
    drop(watch);
    let _watch = wounds(false);
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    next(&mut g);
    assert_eq!((g.round, g.units[2].condition.denied), (3, 0));
}

#[test]
fn an_ordinary_foe_keeps_every_other_turn_and_a_named_one_all_but_one() {
    let ruby = Item::Cinder;
    let strike = blow(Attack::Strike, Some(ruby), false);
    let strikes = Plan::Single(Attack::Strike);
    let due = |g: &mut Gate| {
        g.rules.extra = Some(Follow {
            attack: Attack::Strike,
            step: 2,
            target: 2,
            fixed: true,
            forecast: None,
            relic: Some(ruby),
        });
    };
    let (mut g, h) = answer(0, 5, &[SWORD]);
    due(&mut g);
    g.units[2].condition.denied = 2;
    assert!(g.relic_words(strikes, Some(2)).is_empty());
    Beats.settled(&mut g, &h, &strike);
    assert_eq!(g.units[2].condition.denied, 2);
    let (mut g, h) = answer(0, 5, &[Kind::Captain]);
    due(&mut g);
    assert_eq!(g.relic_words(strikes, Some(2)).len(), 1);
    g.units[2].condition.denied = 1;
    assert!(g.relic_words(strikes, Some(2)).is_empty());
    Beats.settled(&mut g, &h, &strike);
    assert_eq!(g.units[2].condition.denied, 1);
    // Whoever has just stood up again loses blood and no turn.
    let (mut g, h) = answer(0, 5, &[SWORD]);
    due(&mut g);
    g.units[2].condition.boss = serde_json::from_str(r#"{"rose":3}"#).unwrap();
    assert!(g.relic_words(strikes, Some(2)).is_empty());
    Beats.settled(&mut g, &h, &strike);
    assert_eq!(g.units[2].condition.denied, 0);
    // The riposte that felled him still earns its strike.
    g.rules.extra = None;
    Beats.settled(&mut g, &h, &blow(Attack::Riposte, None, false));
    assert_eq!(g.rules.queue.len(), 1);
}

#[test]
fn a_plan_with_a_riposte_promises_the_strike_as_long_as_one_can_come() {
    let (mut g, h) = fight(&[RAT]);
    style(&mut g, &h, 0, Family::Ruby, 3);
    let pair = Plan::Pair(Defense::Parry(0), Attack::Riposte);
    let line =
        "Two Beats: if the riposte wounds, you strike that foe once more when the round ends.";
    assert_eq!(g.relic_words(pair, Some(2)), [line]);
    let steps = [
        Step::Guard(Defense::Parry(0)),
        Step::Attack(Attack::Riposte, None),
    ];
    let mut series = series::Series::default();
    for (slot, step) in series.0.iter_mut().zip(steps) {
        *slot = Some(step);
    }
    let hint = g.hint(Action::Plan(Plan::Series(series)));
    assert!(hint.iter().any(|l| l == line), "{hint:?}");
    let other = Plan::Pair(Defense::Parry(0), Attack::Strike);
    assert!(g.relic_words(other, Some(2)).is_empty());
    g.units[0].condition.relics.swung = 2;
    assert!(g.relic_words(pair, Some(2)).is_empty());
    let (mut g, h) = fight(&[RAT]);
    style(&mut g, &h, 0, Family::Ruby, 2);
    assert!(g.relic_words(pair, Some(2)).is_empty());
}
