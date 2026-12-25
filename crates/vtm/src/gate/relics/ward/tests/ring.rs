//! The Feint that costs no turn, and what the ring takes for it.
use super::*;
use choice::tests::hold;
use series::{Series, Step};

const FEINT: Plan = Plan::Feint;
const STRIKE: Plan = Plan::Single(Attack::Strike);
const FREE: &str = "Your turn goes on. Once a round with the Ring of Manipulation.";
const USED: &str = "The free one of this round is used. This one ends your turn.";
const FAR: &str = "Free only within 10 m. From here it ends your turn.";
const DEAR: &str = "Not fooled this round, 2 dice fewer.";
const DEARER: &str = "2 dice fewer against a foe not fooled this round.";
const OFFER: &str = "A Diversion is free.";
const NONE: &str = "No dice left. You have not fooled this foe.";
const ROW: Option<(&str, i8)> = Some(("Not fooled", -2));

/// This hero has the ring, and it is his turn.
fn ring(wearer: usize) -> (Gate, Handle) {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    wear(&mut g, &h, wearer, Manipulation);
    up(&mut g, [CHRISTOF, WILHEM][wearer]);
    g.target = Some(2);
    (g, h)
}
/// Whoever is up feints at this foe, with the first dice that end this way.
fn feint_at(foe: usize, fooled: bool, start: impl Fn() -> (Gate, Handle)) -> (Gate, Handle) {
    for seed in 1..400 {
        let (mut g, h) = start();
        (g.rng, g.target) = (seed, Some(foe));
        assert!(g.can_plan(FEINT), "{}", g.plan_reason(FEINT));
        g.history.clear();
        g.feed.clear();
        g.declare(&h, FEINT);
        if logged(&g, "+2 to their defenses") == fooled {
            return (g, h);
        }
    }
    panic!("no dice end this way");
}
fn feint(fooled: bool, start: impl Fn() -> (Gate, Handle)) -> (Gate, Handle) {
    feint_at(2, fooled, start)
}
/// The dice of a strike at this foe, as every forecast counts them.
fn dice(g: &Gate, to: usize) -> u8 {
    g.attack_profile(Attack::Strike, to)
        .attack_pool(Attack::Strike)
}
/// What this foe's guard has to roll against the hero in control.
fn guard(g: &Gate, foe: usize) -> u8 {
    g.defending(HERO, foe, Defense::Parry(0)).mods.difficulty
}
/// Everything the detailed log says.
fn rows(g: &Gate) -> String {
    format!("{:?}", g.feed)
}

#[test]
fn a_free_feint_rolls_like_any_other_and_the_turn_goes_on() {
    for fooled in [true, false] {
        let (plain, _) = feint(fooled, || fight(&[SWORD, SWORD]));
        let (g, _) = feint(fooled, || ring(0));
        // The same dice came to the same end.
        assert_eq!(g.rng, plain.rng);

        // Without the ring it takes the turn and waits for the next round.
        assert_eq!(person(&plain, HERO), WILHEM);
        assert!(plain.units[slot(&plain, CHRISTOF)].acted);
        let foe = &plain.units[2].condition;
        assert!(!foe.distracted_in(2) && foe.distracted_in(3) == fooled);
        assert!(!logged(&plain, "this round") && !logged(&plain, "Ring of Manipulation"));
        assert_eq!(
            rows(&plain).contains("+2 defense difficulty next turn."),
            fooled
        );
        assert!(plain.units.iter().all(|u| u.condition.relics.empty()));

        // With it he goes on, and it holds from now to the end of the round.
        assert_eq!((person(&g, HERO), g.phase), (CHRISTOF, Phase::Player));
        assert!(!g.units[HERO].acted && !g.goes_on() && g.rules.extra.is_none());
        let foe = &g.units[2].condition;
        assert!(foe.distracted_in(2) == fooled && !foe.distracted_in(3));
        assert!(!logged(&g, "next turn"));
        assert_eq!(
            rows(&g).contains("+2 defense difficulty this round."),
            fooled
        );
        assert_eq!(count(&g, "Christof / Ring of Manipulation >"), 1);
        let at_once = "It takes hold at once. The turn goes on";
        assert_eq!(count(&g, at_once), usize::from(fooled));
        assert_eq!(count(&g, "> The turn goes on"), usize::from(!fooled));
        let how = if fooled {
            "is distracted"
        } else {
            "sees through it"
        };
        let note = format!("{} {how}. Your turn goes on.", g.units[2].name());
        assert_eq!(g.note, note);
        let marks = (memory(&g, HERO).feint, memory(&g, 2).fooled);
        assert_eq!(marks, (2, if fooled { 2 } else { 0 }));
    }
}

#[test]
fn a_fooled_foe_guards_worse_and_is_fought_with_all_dice() {
    for wearer in [0, 1] {
        let (before, _) = ring(wearer);
        let (all, ease) = (dice(&before, 2), guard(&before, 2));
        let said = told(&before, STRIKE);
        assert!(said.contains(DEAR) && said.contains(OFFER), "{said}");
        for said in [told(&before, FEINT), brief(&before, FEINT)] {
            assert!(said.contains("Distract this round, for free"), "{said}");
            assert!(said.contains(FREE), "{said}");
        }
        let said = brief(&before, STRIKE);
        assert!(said.contains(DEAR) && said.contains(OFFER), "{said}");

        let (mut g, _) = feint(true, || ring(wearer));
        assert_eq!((dice(&g, 2), guard(&g, 2)), (all + 2, ease + 2));
        assert_eq!((dice(&g, 3), guard(&g, 3)), (dice(&before, 3), ease));
        let said = told(&g, STRIKE);
        assert!(!said.contains(DEAR) && !said.contains(OFFER), "{said}");
        g.target = Some(3);
        let said = told(&g, STRIKE);
        assert!(said.contains(DEAR) && !said.contains(OFFER), "{said}");

        // It ends with the round, and the next round has a free one again.
        g.round_start();
        up(&mut g, [CHRISTOF, WILHEM][wearer]);
        g.target = Some(2);
        assert_eq!((g.round, guard(&g, 2)), (3, ease));
        assert_eq!(
            g.attack_profile(Attack::Strike, 2).mods.relic.attack[0],
            ROW
        );
        assert!(told(&g, STRIKE).contains(OFFER) && told(&g, FEINT).contains(FREE));
    }
}

#[test]
fn a_foe_who_saw_through_it_keeps_the_price_and_there_is_no_second_free_one() {
    let (before, _) = ring(0);
    let (g, h) = feint(false, || ring(0));
    assert_eq!(
        (dice(&g, 2), guard(&g, 2)),
        (dice(&before, 2), guard(&before, 2))
    );
    let said = told(&g, STRIKE);
    assert!(said.contains(DEAR) && !said.contains(OFFER), "{said}");
    drop((g, h));

    // The second one is the usual Feint, with the usual words.
    for fooled in [true, false] {
        let again = || {
            let (g, h) = feint(false, || ring(0));
            let said = told(&g, FEINT);
            assert!(said.contains(USED) && !said.contains(FREE), "{said}");
            assert!(said.contains("Distract for the next round"), "{said}");
            (g, h)
        };
        let (g, _) = feint(fooled, again);
        assert_eq!(person(&g, HERO), WILHEM);
        assert!(g.units[slot(&g, CHRISTOF)].acted);
        let foe = &g.units[2].condition;
        assert!(!foe.distracted_in(2) && foe.distracted_in(3) == fooled);
        assert!(!logged(&g, "Ring of Manipulation"));
        assert_eq!(logged(&g, "next turn"), fooled);
        // Whoever falls for that one is fooled as well.
        assert_eq!(memory(&g, 2).fooled, if fooled { 2 } else { 0 });
        let me = slot(&g, CHRISTOF);
        let row = g.offense(me, Attack::Strike, 2).mods.relic.attack[0];
        assert_eq!(row, if fooled { None } else { ROW });
    }
}

#[test]
fn the_free_feint_carries_ten_metres_and_no_further() {
    for (x, free) in [(550., true), (551., false)] {
        let start = || {
            let (mut g, h) = ring(0);
            g.units[2].at = [x, 0., 0.];
            (g, h)
        };
        let (g, _) = start();
        assert_eq!(g.free_feint(2), free);
        let said = told(&g, FEINT);
        assert_eq!(
            (said.contains(FREE), said.contains(FAR)),
            (free, !free),
            "{said}"
        );
        assert_eq!(said.contains("for free"), free);
        let said = told(&g, STRIKE);
        assert!(
            said.contains(DEAR) && said.contains(OFFER) == free,
            "{said}"
        );
        let (g, _) = feint(true, start);
        assert_eq!(person(&g, HERO), if free { CHRISTOF } else { WILHEM });
        let foe = &g.units[2].condition;
        assert_eq!((foe.distracted_in(2), foe.distracted_in(3)), (free, !free));
    }
}

#[test]
fn the_price_is_on_every_attack_at_a_foe_and_on_nothing_else() {
    let kinds = [
        Attack::Strike,
        Attack::Great,
        Attack::Head,
        Attack::Kick,
        Attack::Punch,
        Attack::Tackle,
        Attack::Clinch,
        Attack::Bite,
        Attack::Throw,
        Attack::Water,
        Attack::Shot,
        Attack::Riposte,
    ];
    for wearer in [0, 1] {
        let (with, _) = ring(wearer);
        let (mut without, _) = fight(&[SWORD, SWORD]);
        up(&mut without, [CHRISTOF, WILHEM][wearer]);
        let row = |g: &Gate, who, kind, to| {
            let m = g.offense(who, kind, to).mods;
            (m.relic.attack[0], m.attack_penalty)
        };
        for kind in kinds {
            for foe in [2, 3] {
                let (none, least) = row(&without, HERO, kind, foe);
                assert_eq!(none, None);
                assert_eq!(row(&with, HERO, kind, foe), (ROW, least + 2), "{kind:?}");
            }
            // The other hero, a foe, and an ally as the target.
            for (who, to) in [(1, 2), (2, HERO), (HERO, 1)] {
                let same = row(&without, who, kind, to);
                assert_eq!(row(&with, who, kind, to), same, "{kind:?}");
            }
        }
        assert_eq!(row(&with, HERO, Attack::Crush, 2).0, None);
        let words = with.relic_words(Plan::Single(Attack::Crush), Some(2));
        assert!(words.is_empty(), "{words:?}");
    }
}

#[test]
fn the_dice_that_fall_are_the_dice_that_were_shown() {
    let mut shown = Vec::new();
    for fooled in [true, false] {
        let (mut g, h) = feint(fooled, || ring(0));
        let _watch = probe(Script {
            settled: Some(|g, _, b| g.log(format!("{} dice fell", b.s.attack.dice.len()))),
            ..Default::default()
        });
        shown.push(dice(&g, 2));
        g.attack(&h, Attack::Strike);
        settle(&mut g, &h);
        let line = format!("{} dice fell", shown[shown.len() - 1]);
        assert_eq!(count(&g, &line), 1, "{:?}", g.history);
    }
    assert_eq!(shown[0], shown[1] + 2);
}

#[test]
fn the_first_attack_of_a_fight_pays_too_and_nothing_is_free_before_it() {
    let (mut g, _) = ring(0);
    (g.phase, g.round) = (Phase::Explore, 0);
    assert_eq!(
        g.attack_profile(Attack::Strike, 2).mods.relic.attack[0],
        ROW
    );
    assert_eq!(g.relic_words(STRIKE, Some(2)), [DEAR]);
    assert!(!g.free_feint(2) && g.relic_words(FEINT, Some(2)).is_empty());
    // A mark can not outlive its fight.
    assert_eq!(memory(&g, 2).fooled, 0);
}

#[test]
fn taken_off_it_gives_nothing_and_still_takes_its_price() {
    for wearer in [0, 1] {
        let (mut g, h) = ring(wearer);
        let all = dice(&g, 2) + 2;
        g.act(&h, Action::Item(Manipulation));
        g.units[HERO].acted = false;
        g.target = Some(2);
        assert!(!g.relic(HERO, Manipulation) && !g.free_feint(2));
        assert!(g.can_plan(FEINT) && g.relic_words(FEINT, Some(2)).is_empty());
        let said = told(&g, STRIKE);
        assert!(said.contains(DEAR) && !said.contains(OFFER), "{said}");
        assert_eq!(dice(&g, 2) + 2, all);
        g.relics_over();
        assert_eq!(dice(&g, 2), all);
        assert!(!told(&g, STRIKE).contains(DEAR));

        // Until then only a Feint helps him, and it takes his turn.
        let (g, _) = feint(true, || {
            let (mut g, h) = ring(wearer);
            g.act(&h, Action::Item(Manipulation));
            g.units[HERO].acted = false;
            (g, h)
        });
        let me = slot(&g, [CHRISTOF, WILHEM][wearer]);
        assert!(g.units[me].acted && memory(&g, 2).fooled == 2);
        let row = g.offense(me, Attack::Strike, 2).mods.relic.attack[0];
        assert_eq!(row, None);
    }
}

#[test]
fn a_foe_can_be_distracted_now_and_in_the_next_round() {
    let mut c = Condition::default();
    c.distract_now(2);
    assert!(c.distracted_in(2) && !c.distracted_in(3));
    c.distract(2);
    assert!(c.distracted_in(2) && c.distracted_in(3) && !c.distracted_in(4));
    // The other way round nothing gets lost either.
    let mut c = Condition::default();
    c.distract(2);
    c.distract_now(2);
    assert!(c.distracted_in(2) && c.distracted_in(3) && !c.distracted_in(4));
}

#[test]
fn only_the_wearer_himself_can_fool_a_foe_for_the_ring() {
    // Christof has no ring. His Feint ends his turn and holds next round.
    let first = || {
        feint(true, || {
            let (mut g, h) = fight(&[SWORD, SWORD]);
            wear(&mut g, &h, 1, Manipulation);
            assert!(!told(&g, STRIKE).contains(DEAR) && !told(&g, FEINT).contains(FREE));
            (g, h)
        })
    };
    let (mut g, _) = first();
    assert_eq!((person(&g, HERO), memory(&g, 2).fooled), (WILHEM, 0));
    g.target = Some(2);
    assert_eq!(
        g.attack_profile(Attack::Strike, 2).mods.relic.attack[0],
        ROW
    );
    let said = told(&g, STRIKE);
    assert!(said.contains(DEAR) && said.contains(OFFER), "{said}");
    // Wilhem's own one holds at once, and Christof's stays for the next round.
    let (g, _) = feint(true, first);
    assert_eq!((person(&g, HERO), g.phase), (WILHEM, Phase::Player));
    assert_eq!((memory(&g, HERO).feint, memory(&g, 2).fooled), (2, 2));
    let foe = &g.units[2].condition;
    assert!(foe.distracted_in(2) && foe.distracted_in(3));
    assert_eq!(count(&g, "Wilhem / Ring of Manipulation >"), 1);
}

#[test]
fn a_save_after_the_free_feint_brings_no_second_one() {
    for wearer in [0, 1] {
        for fooled in [true, false] {
            let (mut g, h) = feint(fooled, || ring(wearer));
            let (all, ease) = (dice(&g, 2), guard(&g, 2));
            reloaded(&mut g);
            assert_eq!(person(&g, HERO), [CHRISTOF, WILHEM][wearer]);
            assert_eq!((dice(&g, 2), guard(&g, 2)), (all, ease));
            assert!(!g.free_feint(2) && told(&g, FEINT).contains(USED));
            let marks = (memory(&g, HERO).feint, memory(&g, 2).fooled);
            assert_eq!(marks, (2, if fooled { 2 } else { 0 }));
            // The turn still has its one attack.
            g.attack(&h, Attack::Strike);
            settle(&mut g, &h);
            assert!(g.units[slot(&g, [CHRISTOF, WILHEM][wearer])].acted);
        }
    }
}

#[test]
fn whoever_cannot_feint_is_offered_nothing_and_loses_nothing() {
    let states: [(&str, Set); 7] = [
        ("a strike at the round's end", |g| {
            assert!(g.earn(HERO, HeartShield, 2, false));
            g.rules.extra = g.rules.queue.pop_front();
        }),
        ("a turn given back", |g| {
            let r = &mut g.units[HERO].condition.relics;
            (r.kept, r.earned) = (2, 2);
        }),
        ("clinched", |g| g.rules.grip = hold(2, true, 2)),
        ("held", |g| g.rules.grip = hold(3, false, 3)),
        ("from an ambush", |g| g.rules.surprise = Some((2, false))),
        ("a late action", |g| {
            g.units[HERO].condition.powers.late = true
        }),
        ("has acted", |g| g.units[HERO].acted = true),
    ];
    for (name, set) in states {
        let (mut g, h) = ring(0);
        set(&mut g);
        assert!(!g.can_plan(FEINT), "{name}");
        assert!(g.relic_words(FEINT, Some(2)).is_empty(), "{name}");
        let said = told(&g, FEINT) + &told(&g, STRIKE);
        assert!(
            !said.contains(OFFER) && !said.contains("for free"),
            "{name}: {said}"
        );
        let rng = g.rng;
        g.declare(&h, FEINT);
        assert_eq!((g.rng, memory(&g, HERO).feint), (rng, 0), "{name}");
        assert!(!logged(&g, "Ring of Manipulation"), "{name}");
    }
}

#[test]
fn a_hero_whose_last_dice_it_takes_has_to_fool_the_foe_first() {
    let weak = || {
        let (mut g, h) = ring(0);
        let f = &mut g.units[HERO].f;
        (f.dex, f.skill) = (1, 1);
        g.units[2].at = [20., 0., 0.];
        g.units[3].at = [20., 20., 0.];
        (g, h)
    };
    let (mut g, h) = weak();
    assert_eq!(dice(&g, 2), 0);
    assert!(!g.possible(Attack::Strike, 2) && !g.can_plan(STRIKE));
    assert_eq!(g.plan_reason(STRIKE), NONE);
    assert!(told(&g, STRIKE).contains(NONE));
    let rng = g.rng;
    g.declare(&h, STRIKE);
    assert_eq!(
        (g.rng, g.units[HERO].acted, g.note.as_str()),
        (rng, false, NONE)
    );
    // The Feint takes its dice from elsewhere.
    let (g, _) = feint(true, weak);
    assert!(g.possible(Attack::Strike, 2) && !told(&g, STRIKE).contains(NONE));
    assert!(!g.possible(Attack::Strike, 3));
    // Whoever has no dice left anyway is not told about the ring.
    let (mut g, _) = weak();
    g.units[2].rites_mut().ward = 9;
    assert_eq!(dice(&g, 2), 0);
    assert_ne!(g.plan_reason(STRIKE), NONE);
}

#[test]
fn a_planned_round_pays_the_price_too_and_says_so() {
    let steps = |a, b| Plan::Series(Series([Some(a), Some(b), None, None]));
    let parry = Step::Guard(Defense::Parry(0));
    let strike = Step::Attack(Attack::Strike, None);
    let shot = |foe| Step::Attack(Attack::Shot, Some(foe));
    let pair = Plan::Pair(Defense::Parry(0), Attack::Strike);
    let (first, arrows) = (steps(strike, parry), steps(shot(3), shot(2)));
    let start = |wearer: usize| {
        let (mut g, h) = ring(wearer);
        // Two swords beside him are too much for a second action, and so is
        // a halberd.
        g.units[3].at = [300., 0., 0.];
        sword(&mut g, &h, HERO);
        let bag = g.kit_bag_mut(HERO);
        bag.add(Arrow, 2);
        assert!(bag.worn(Bow) || bag.equip(Bow));
        g.refit(&h, HERO);
        (g, h)
    };
    let dice = |g: &Gate, p| {
        let (_, costs) = g.checked_series(p).unwrap();
        [costs[0].0, costs[1].0]
    };
    for wearer in [0, 1] {
        let (before, _) = start(wearer);
        for p in [pair, first, arrows] {
            for said in [told(&before, p), brief(&before, p)] {
                assert!(said.contains(DEARER) && said.contains(OFFER), "{said}");
            }
        }
        let guards = steps(parry, parry);
        assert!(before.can_plan(guards) && !told(&before, guards).contains("dice fewer"));

        // Only the attacks at the fooled one get their dice back.
        let (g, _) = feint(true, || start(wearer));
        for (p, more, pays) in [
            (pair, [0, 2], false),
            (first, [2, 0], false),
            (arrows, [0, 2], true),
        ] {
            let said = told(&g, p);
            assert_eq!(said.contains(DEARER), pays, "{said}");
            assert!(!said.contains(OFFER), "{said}");
            let [a, b] = dice(&before, p);
            assert_eq!(dice(&g, p), [a + more[0], b + more[1]], "{p:?}");
        }
    }
    // Where it takes the last dice, the reason names the ring.
    let weak = |dots| {
        move || {
            let (mut g, h) = start(0);
            let f = &mut g.units[HERO].f;
            (f.dex, f.skill) = (dots, 2);
            (g, h)
        }
    };
    let (g, _) = weak(2)();
    assert!(!g.can_plan(pair));
    assert_eq!(g.plan_reason(pair), NONE);
    assert!(told(&g, pair).contains(NONE));
    let (g, _) = feint(true, weak(2));
    assert!(g.can_plan(pair), "{}", g.plan_reason(pair));
    // Without it there would be none either.
    let (g, _) = weak(0)();
    assert!(!g.can_plan(pair));
    assert_ne!(g.plan_reason(pair), NONE);
}

#[test]
fn a_foe_on_the_ground_or_in_a_hold_can_be_fooled_and_struck() {
    let states: [(&str, Set); 3] = [
        ("prone", |g| g.units[2].condition.prone = true),
        ("held by him", |g| g.rules.grip = hold(2, false, HERO)),
        ("held by an ally", |g| {
            g.turns[0].rules.grip = hold(2, false, HERO);
        }),
    ];
    for (name, set) in states {
        let (mut g, h) = feint(true, || {
            let (mut g, h) = ring(0);
            set(&mut g);
            (g, h)
        });
        assert_eq!(
            (person(&g, HERO), g.phase),
            (CHRISTOF, Phase::Player),
            "{name}"
        );
        assert!(g.possible(Attack::Strike, 2), "{name}");
        g.attack(&h, Attack::Strike);
        settle(&mut g, &h);
        let me = &g.units[slot(&g, CHRISTOF)];
        assert!(me.acted, "{name}: one attack and no more");
    }
}

#[test]
fn with_both_relics_the_strike_at_the_rounds_end_profits_from_the_feint() {
    let mut dice_left = Vec::new();
    for fooled in [true, false] {
        let (mut g, h) = feint(fooled, || {
            let (mut g, h) = fight(&[SWORD]);
            wear(&mut g, &h, 0, HeartShield);
            wear(&mut g, &h, 0, Manipulation);
            (g, h)
        });
        g.declare(&h, FULL);
        pass(&mut g);
        let _watch = stopped();
        comes_at(&mut g, &h, 2, WILHEM);
        settle(&mut g, &h);
        let a = g.rules.extra.expect("the strike is due");
        assert_eq!((a.target, a.relic, g.round), (2, Some(HeartShield), 2));
        let row = g.attack_profile(Attack::Strike, 2).mods.relic.attack[0];
        assert_eq!(row, if fooled { None } else { ROW });
        dice_left.push(dice(&g, 2));
        let said = told(&g, STRIKE);
        assert!(
            said.contains(DEAR) != fooled && !said.contains(OFFER),
            "{said}"
        );
    }
    assert_eq!(dice_left[0], dice_left[1] + 2);
}

#[test]
fn two_wearers_help_each_other_and_each_pays_his_own_price() {
    let dodge = Plan::Guard(Defense::Dodge(0));
    let mut ease = Vec::new();
    for fooled in [true, false] {
        // Christof has the ring, and Wilhem beside him has the shield.
        let (mut g, h) = feint(fooled, || {
            let (mut g, h) = fight(&[SWORD]);
            wear(&mut g, &h, 0, Manipulation);
            sword(&mut g, &h, 1);
            wear(&mut g, &h, 1, HeartShield);
            (g, h)
        });
        assert_eq!(person(&g, HERO), CHRISTOF);
        assert!(g.can_plan(dodge));
        pass(&mut g);
        assert_eq!(person(&g, HERO), WILHEM);
        reloaded(&mut g);
        g.target = Some(2);
        assert!(!g.can_plan(dodge) && !told(&g, STRIKE).contains("fooled"));
        g.declare(&h, FULL);
        let _watch = stopped();
        comes_at(&mut g, &h, 2, CHRISTOF);
        settle(&mut g, &h);
        // He strikes back with all his dice, and a foe that the ring has fooled
        // guards worse against him too.
        let a = g.rules.extra.expect("the strike is due");
        assert_eq!((person(&g, HERO), a.relic), (WILHEM, Some(HeartShield)));
        let row = g.attack_profile(Attack::Strike, 2).mods.relic.attack[0];
        assert_eq!(row, None);
        ease.push(guard(&g, 2));
    }
    assert_eq!(ease[0], ease[1] + 2);
}

#[test]
fn an_ally_never_carries_the_mark_of_a_foe() {
    let (mut g, _) = ring(0);
    g.target = Some(1);
    assert!(!g.free_feint(1) && g.relic_words(FEINT, Some(1)).is_empty());
    g.feinted(1, false, true);
    assert!(g.units[1].condition.relics.empty());
    assert_eq!(memory(&g, HERO).feint, 0);
}

#[test]
fn a_save_with_marks_in_the_wrong_place_is_refused() {
    let hero = Memory {
        guarded: 2,
        feint: 1,
        ..Default::default()
    };
    let foe = Memory {
        fooled: 2,
        ..Default::default()
    };
    assert!(hero.valid(2, true) && !hero.valid(2, false) && !hero.valid(1, true));
    assert!(foe.valid(2, false) && !foe.valid(2, true) && !foe.valid(1, false));
    let none = Memory::default();
    assert!(none.empty() && none.valid(0, true) && none.valid(0, false));
    assert_eq!(serde_json::to_string(&none).unwrap(), "{}");
    let text = serde_json::to_string(&foe).unwrap();
    assert_eq!(serde_json::from_str::<Memory>(&text).unwrap(), foe);
}
