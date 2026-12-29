//! Where the engine asks and what it does with the answer. The probe stands in
//! for a rule, so these tests hold whatever the eight relics do.
use super::*;
use tactics::Plan;

const SWORD: Kind = Kind::Resident(Resident::BoneSword);

/// Ends the turn the way the player does.
fn end(g: &mut Gate) {
    g.relic_pass();
    g.end_turn();
}

/// Plays on until this hero is up, or for a while.
fn until(g: &mut Gate, h: &Handle, done: impl Fn(&Gate) -> bool) {
    for _ in 0..400 {
        if done(g) {
            return;
        }
        if g.phase == Phase::Player {
            end(g);
        } else {
            choice::tests::step(g, h);
        }
    }
    panic!("never came about, {:?}", g.phase);
}

#[test]
fn without_a_relic_nobody_is_asked() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    // Some plain weapons have a habit of their own. A sword has none.
    for i in 0..2 {
        let bag = g.kit_bag_mut(i);
        bag.add(Item::Sword, 1);
        assert!(bag.equip(Item::Sword) && bag.ruled().next().is_none());
        g.refit(&h, i);
    }
    let watch = probe(Script::default());
    g.attack(&h, Attack::Strike);
    let round = g.round;
    until(&mut g, &h, |g| g.round > round || g.phase == Phase::Defeat);
    g.relics_over();
    assert_eq!(watch.calls(), [""; 0]);
    assert!(g.relic_words(Plan::Delay, None).is_empty());
}

#[test]
fn a_round_a_blow_and_the_end_of_a_turn_reach_the_rules() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 1, Item::LongCount);
    let watch = probe(Script::default());
    g.attack(&h, Attack::Strike);
    choice::tests::step(&mut g, &h);
    choice::tests::step(&mut g, &h);
    let calls = watch.calls();
    let at = |what: &str| {
        let found = calls.iter().position(|c| c == what);
        found.unwrap_or_else(|| panic!("{what} is missing in {calls:?}"))
    };
    assert!(at("strike 0 2") < at("settled 0 2"), "{calls:?}");
    assert!(g.current() == HERO || at("settled 0 2") < at("turn 0 Regular"));
    until(&mut g, &h, |g| g.round == 3 || g.phase == Phase::Defeat);
    let calls = watch.calls();
    let round = calls.iter().position(|c| c == "round 3");
    let order = calls.iter().position(|c| c == "order 3");
    assert!(round.is_some() && round < order, "{calls:?}");
    g.relics_over();
    assert!(watch.calls().contains(&"over".into()));
}

#[test]
fn every_kind_of_turn_has_its_name() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, Item::LongCount);
    let watch = probe(Script::default());
    // Given away, spent, late, an ambush and a second swing.
    end(&mut g);
    assert!(watch.calls().contains(&"turn 0 Passed".into()));
    let ended = |change: fn(&mut Gate)| g_with(change, &watch);
    assert_eq!(ended(|g| g.units[HERO].acted = true), "turn 0 Regular");
    assert_eq!(
        ended(|g| g.units[HERO].condition.powers.late = true),
        "turn 0 Late"
    );
    assert_eq!(
        ended(|g| g.rules.surprise = Some((2, true))),
        "turn 0 Ambush"
    );
    assert_eq!(ended(|g| g.turn = g.order.len()), "turn 0 Extra");
}
/// One turn of the hero in control ends after this change.
fn g_with(change: fn(&mut Gate), watch: &Watch) -> String {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, Item::LongCount);
    change(&mut g);
    watch.calls();
    g.end_turn();
    let calls = watch.calls();
    calls.into_iter().find(|c| c.starts_with("turn")).unwrap()
}

#[test]
fn a_turn_that_closes_a_tie_is_reported_once_and_after_its_wounds() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, Item::LongCount);
    let watch = probe(Script::default());
    let blow = tactics::Effect {
        reeled: false,
        follow: false,
        who: 1,
        to: 2,
        kind: Attack::Strike,
        s: Strike::default(),
    };
    g.rules.effects.push(blow);
    end(&mut g);
    assert!(g.phase == Phase::Resolve && g.rules.ending_tie);
    assert!(!watch.calls().iter().any(|c| c.starts_with("turn")));
    g.finish(&h);
    g.finish(&h);
    let calls = watch.calls();
    let told = calls
        .iter()
        .filter(|c| c.starts_with("turn 0") || c.starts_with("settled"))
        .collect::<Vec<_>>();
    assert_eq!(told, ["settled 1 2", "turn 0 Passed"]);
}

#[test]
fn an_enemy_that_loses_sight_did_not_act() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, Item::LongCount);
    let watch = probe(Script::default());
    end(&mut g);
    end(&mut g);
    assert_eq!(g.current(), 2);
    g.turned(2, choice::Act::Lost, choice::Why::Hidden);
    g.end_turn();
    assert!(watch.calls().contains(&"turn 2 Passed".into()));
}

#[test]
fn whoever_goes_first_comes_after_an_ambusher_only_and_ties_with_nobody() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    wear(&mut g, &h, 1, Item::LongCount);
    let _watch = probe(Script {
        first: Some(1),
        ..Default::default()
    });
    g.round_start();
    assert_eq!(g.order[0], 1);
    assert!(g.went_first(1) && !g.went_first(0));
    for i in 0..4 {
        g.units[i].score = 10;
        g.units[i].rating = 5;
    }
    assert!(!g.tied(0, 1) && g.tied(1, 2));
    g.rules.surprise = Some((2, true));
    g.round_start();
    assert_eq!(g.order[..2], [HERO, 1]);
    // It belongs to that round and to that person.
    g.round += 1;
    assert!(!g.went_first(1));
}

#[test]
fn dice_stay_within_the_limits_and_every_forecast_has_them() {
    let (mut g, h) = fight(&[SWORD]);
    let bare = g.attack_profile(Attack::Strike, 2);
    wear(&mut g, &h, 0, Item::LongCount);
    let plain = g.attack_profile(Attack::Strike, 2);
    let pool = |f: Fighter| f.attack_pool(Attack::Strike);
    assert_eq!(pool(bare), pool(plain));
    let _watch = probe(Script {
        dice: Some(|_, a, d| {
            assert_eq!((a.who, a.to, a.kind), (HERO, 2, Attack::Strike));
            d.attack("Long arm", 3);
            d.attack("Good footing", 3);
            d.attack("Heavy", -1);
            d.damage("Edge", 5);
        }),
        ..Default::default()
    });
    let f = g.attack_profile(Attack::Strike, 2);
    assert_eq!(f.mods.attack_bonus, plain.mods.attack_bonus + 4);
    assert_eq!(f.mods.attack_penalty, plain.mods.attack_penalty + 1);
    let rows = [("Long arm", 3), ("Good footing", 1), ("Heavy", -1)];
    assert_eq!(f.mods.relic.attack, rows.map(Some));
    assert_eq!(f.mods.relic.damage, Some(("Edge", 2)));
    let shown = g.attack_hint(Attack::Strike, Some(2), 0, true).join(" ");
    for word in ["Long arm", "Good footing", "Heavy", "Edge"] {
        assert!(shown.contains(word), "{word} in {shown}");
    }
}

#[test]
fn a_refusal_blocks_the_command_and_gives_its_reason() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, Item::LongCount);
    let parry = Defense::Parry(0);
    assert!(g.can_guard(parry, 0) && g.possible(Attack::Strike, 2));
    assert!(g.usable(Action::Sprint) && g.usable(Action::Delay));
    let _watch = probe(Script {
        refuses: Some("The probe says no."),
        words: Some("The probe has a word."),
        ..Default::default()
    });
    assert!(!g.can_guard(parry, 0) && !g.possible(Attack::Strike, 2));
    assert!(!g.usable(Action::Sprint) && !g.usable(Action::Delay));
    for p in [
        Plan::Guard(parry),
        Plan::Feint,
        Plan::Run,
        Plan::Single(Attack::Kick),
    ] {
        assert!(!g.can_plan(p), "{p:?}");
        assert_eq!(g.plan_reason(p), "The probe says no.");
    }
    for a in [Action::Plan(Plan::Feint), Action::Plan(Plan::Guard(parry))] {
        let hint = g.hint(a);
        assert!(hint.iter().any(|l| l.contains("has a word")), "{hint:?}");
    }
}

#[test]
fn the_neighbour_takes_the_blow_and_its_dice() {
    for wearer in [0, 1] {
        let (mut g, h) = fight(&[SWORD]);
        wear(&mut g, &h, wearer, Item::HeartShield);
        // The other one is the hero in control when the enemy comes.
        if wearer == 0 {
            g.take_control(1);
        }
        let person = |g: &Gate, i: usize| g.units[i].person;
        let (meant, stands_in) = (person(&g, 0), person(&g, 1));
        let watch = probe(Script {
            meets: Some((1, Item::HeartShield)),
            ..Default::default()
        });
        g.turn = g.order.iter().position(|&i| i == 2).unwrap();
        g.open_turn(2);
        g.phase = Phase::Enemy;
        g.enemy_attack(&h);
        assert_eq!(person(&g, HERO), stands_in);
        assert_eq!(g.units[2].condition.relics.passed, meant);
        assert!(logged(&g, "steps in front of"));
        assert!(matches!(g.phase, Phase::React | Phase::Resolve));
        until(&mut g, &h, |g| g.units[2].condition.relics.passed.is_none());
        let calls = watch.calls();
        assert!(calls.contains(&"settled 2 0 meant".into()), "{calls:?}");
        let hurt = |i: usize| g.units[i].f.wounds > 0;
        assert!(!hurt(1), "the one who was meant is unhurt");
    }
}

#[test]
fn nobody_steps_in_who_is_down_held_out_of_reach_or_hidden() {
    let spoil: [fn(&mut Gate); 5] = [
        |g| g.units[1].condition.prone = true,
        |g| g.units[1].at = [900., 0., 0.],
        |g| {
            g.turns[0].rules.grip = Some(tactics::Grip {
                foe: 3,
                clinch: false,
                holder: 3,
            })
        },
        |g| g.rules.enemy_ambush = Some((2, false)),
        |g| {
            g.rules.grip = Some(tactics::Grip {
                foe: 2,
                clinch: false,
                holder: HERO,
            })
        },
    ];
    for (n, spoil) in spoil.into_iter().enumerate() {
        let (mut g, h) = fight(&[SWORD, SWORD]);
        wear(&mut g, &h, 1, Item::HeartShield);
        let _watch = probe(Script {
            meets: Some((1, Item::HeartShield)),
            ..Default::default()
        });
        g.turn = 2;
        g.phase = Phase::Enemy;
        spoil(&mut g);
        let meant = g.units[HERO].person;
        g.pass_blow(&h, 2, Attack::Strike);
        assert_eq!(g.units[HERO].person, meant, "case {n}");
        assert_eq!(g.units[2].condition.relics.passed, None);
        g.pass_blow(&h, 2, Attack::Shot);
        assert_eq!(g.units[HERO].person, meant);
    }
}
