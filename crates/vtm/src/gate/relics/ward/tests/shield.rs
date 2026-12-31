//! Who steps in front of whom, and what it earns him.
use super::*;
use choice::tests::{hold, wall};
use series::{Series, Step};

const PARRY: Option<Step> = Some(Step::Guard(Defense::Parry(0)));
const BLOCK: Option<Step> = Some(Step::Guard(Defense::Block(0)));
const STRIKE: Option<Step> = Some(Step::Attack(Attack::Strike, None));
const COBRA: Kind = Kind::Resident(Resident::Cobra);
const STEPS: &str = "steps in front of";
const PROMISE: &str = "One strike when the round ends";
const COVERS: &str = "Close blows at Wilhem meet this guard.";
const EARNS: &str = "Stop one and you strike a foe in reach when the round ends, as a second \
    action. At difficulty 10 it is lost.";
const NOBODY: &str = "No ally within 2 m to guard.";
const OVER: &str = "No blow is left to meet in this round.";
/// A planned round of nothing but defences.
const GUARDS: Plan = Plan::Series(Series([PARRY, BLOCK, None, None]));

/// Clubs for the foes. Two swords beside the wearer take his second action to
/// difficulty 10, and the strike he has earned is lost.
fn clubs(g: &mut Gate) {
    let team = g.team();
    for u in &mut g.units[team..] {
        (u.f.weapon, u.f.shield) = (Weapon::Club, false);
    }
}
/// This hero has the shield and declares a full defence on his own turn. The
/// other one does nothing, and the foes come next.
fn guarded(wearer: usize, foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = fight(foes);
    sword(&mut g, &h, wearer);
    wear(&mut g, &h, wearer, HeartShield);
    if wearer > 0 {
        pass(&mut g);
    }
    assert!(g.can_plan(FULL));
    g.declare(&h, FULL);
    if wearer == 0 {
        pass(&mut g);
    }
    assert_eq!((g.phase, g.round), (Phase::Enemy, 2));
    (g, h)
}
/// Wilhem stands in full defence in slot 1, Christof is in control.
fn beside(foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = guarded(1, foes);
    g.take_control(1);
    assert_eq!(person(&g, HERO), CHRISTOF);
    assert_eq!(g.turns[0].guard, Defense::Parry(0));
    (g, h)
}
/// Who has the shield, and who stands beside him.
fn pair(wearer: usize) -> (Option<Person>, Option<Person>) {
    match wearer {
        0 => (CHRISTOF, WILHEM),
        _ => (WILHEM, CHRISTOF),
    }
}
/// Pink joins them with a sword, between the heroes and the foes.
fn third(g: &mut Gate, h: &Handle, at: Pos) {
    g.campaign.recruit_pink();
    let sheet = g.campaign.sheet(2);
    let mut u = Unit::new(9, 9, Kind::Christof, at, 0);
    u.f = Gate::equipped_fighter(&sheet, 0);
    u.person = Some(Person::Pink);
    (u.engaged, u.score) = (true, 17);
    u.rating = u.f.initiative(1).1;
    g.units.insert(2, u);
    g.turns.push(Default::default());
    g.order = (0..g.units.len()).collect();
    g.hud.views.visible = vec![true; g.units.len()];
    g.target = Some(3);
    sword(g, h, 2);
}

#[test]
fn a_blow_at_an_ally_meets_the_shield_and_earns_a_strike() {
    for wearer in [0, 1] {
        let (mut g, h) = guarded(wearer, &[SWORD]);
        let (me, ally) = pair(wearer);
        let _watch = stopped();
        comes_at(&mut g, &h, 2, ally);
        // The blow is on its way to the wearer, and his guard answers it.
        assert_eq!(person(&g, HERO), me);
        let hit = g.pending.as_ref().expect("a blow");
        assert_eq!((hit.who, hit.to), (2, HERO));
        assert_eq!(hit.defense, Defense::Parry(0));
        let line = format!("Heart Shield > {STEPS} {}", g.units[1].name());
        assert_eq!(count(&g, &line), 1);
        settle(&mut g, &h);
        assert_eq!((wounds(&g, me), wounds(&g, ally)), (0, 0));
        assert_eq!((count(&g, PROMISE), memory(&g, HERO).guarded), (1, 2));
        // Everybody has acted, so the strike is due in the same round.
        assert_eq!((person(&g, HERO), g.phase, g.round), (me, Phase::Player, 2));
        let a = g.rules.extra.expect("the strike is due");
        assert_eq!((a.relic, a.target), (Some(HeartShield), 2));
        assert_eq!((a.attack, a.step), (Attack::Strike, 2));
        g.attack(&h, Attack::Strike);
        settle(&mut g, &h);
        assert!(g.units[HERO].acted);
        g.end_turn();
        assert_eq!((g.round, g.rules.extra), (3, None));
        assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (1, 1));
    }
}

#[test]
fn a_blow_that_gets_through_wounds_the_wearer_alone_and_earns_nothing() {
    for wearer in [0, 1] {
        let (mut g, h) = guarded(wearer, &[SWORD]);
        let (me, ally) = pair(wearer);
        let _watch = landed();
        comes_at(&mut g, &h, 2, ally);
        settle(&mut g, &h);
        assert_eq!((wounds(&g, me), wounds(&g, ally)), (1, 0));
        assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (1, 0));
        assert_eq!((g.round, g.rules.extra), (3, None));
    }
}

#[test]
fn only_the_first_blow_stopped_in_a_round_earns_a_strike() {
    let (mut g, h) = guarded(0, &[SWORD; 2]);
    clubs(&mut g);
    let _watch = stopped();
    // The first of them has a second action.
    for (n, foe) in [2, 2, 3].into_iter().enumerate() {
        means(&mut g, foe, Attack::Strike);
        comes_at(&mut g, &h, foe, WILHEM);
        settle(&mut g, &h);
        assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (n + 1, 1));
    }
    let a = g.rules.extra.expect("the strike is due");
    assert_eq!((person(&g, HERO), a.target), (CHRISTOF, 2));
    g.units[HERO].acted = true;
    g.end_turn();
    assert_eq!(
        (g.round, g.rules.extra),
        (3, None),
        "one strike and no more"
    );
    // The next round has a first one again. The guard ended with the last.
    in_line(&mut g);
    up(&mut g, CHRISTOF);
    assert_eq!(g.meets(2, 1, Attack::Strike), None);
    g.declare(&h, FULL);
    means(&mut g, 2, Attack::Strike);
    comes_at(&mut g, &h, 2, WILHEM);
    settle(&mut g, &h);
    assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (4, 2));
}

#[test]
fn a_blow_that_got_through_leaves_the_strike_to_the_next_one() {
    let (mut g, h) = guarded(0, &[SWORD; 2]);
    clubs(&mut g);
    for (foe, promises) in [(2, 0), (3, 1)] {
        let _watch = if promises == 0 { landed() } else { stopped() };
        means(&mut g, foe, Attack::Strike);
        comes_at(&mut g, &h, foe, WILHEM);
        settle(&mut g, &h);
        assert_eq!(count(&g, PROMISE), promises);
    }
    assert_eq!(g.rules.extra.map(|a| a.target), Some(3));
}

#[test]
fn a_hit_that_is_soaked_is_not_stopped_and_a_parry_that_hits_back_is() {
    type Fate = fn(&Gate, &Impact, &mut Strike);
    let soaked: Fate = |_, _, s| (s.connected, s.counter, s.lost) = (true, false, 0);
    let answered: Fate = |_, _, s| (s.connected, s.counter, s.lost) = (true, true, 0);
    for (strike, promises) in [(soaked, 0), (answered, 1)] {
        let (mut g, h) = guarded(0, &[SWORD]);
        let _watch = probe(Script {
            strike: Some(strike),
            ..Default::default()
        });
        comes_at(&mut g, &h, 2, WILHEM);
        settle(&mut g, &h);
        assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (1, promises));
    }
}

#[test]
fn a_strike_that_cannot_be_made_is_lost_and_the_log_says_why() {
    type Spoil = fn(&mut Gate, usize);
    let cases: [(Spoil, &str); 6] = [
        (|_, _| {}, ""),
        // Two swords beside him are too much for a second action.
        (
            |g, _| g.units[3].at = [40., 58., 0.],
            "The attack would reach difficulty 10.",
        ),
        (
            |g, _| g.units[2].at = [300., 0., 0.],
            "No foe is within reach.",
        ),
        (
            |g, i| g.units[i].f.wounds = 6,
            "Christof has no attack dice left.",
        ),
        (
            |g, i| g.units[i].condition.prone = true,
            "Christof is prone.",
        ),
        (
            |g, i| g.rules_mut(i).grip = hold(2, false, 2),
            "Christof is in a grapple.",
        ),
    ];
    for (spoil, why) in cases {
        let (mut g, h) = fight(&[SWORD; 2]);
        wear(&mut g, &h, 0, HeartShield);
        (g.units[3].at, g.units[3].acted) = ([900., 0., 0.], true);
        g.order = vec![0, 2, 1, 3];
        assert!(told(&g, FULL).contains(EARNS));
        g.declare(&h, FULL);
        let _watch = stopped();
        comes_at(&mut g, &h, 2, WILHEM);
        settle(&mut g, &h);
        // It is promised, and Wilhem is still to act before it is due.
        assert_eq!((person(&g, HERO), count(&g, PROMISE)), (WILHEM, 1));
        let me = slot(&g, CHRISTOF);
        spoil(&mut g, me);
        pass(&mut g);
        let lost = format!("Christof / Heart Shield > The extra strike is lost. {why}");
        let kept = why.is_empty();
        assert_eq!(count(&g, &lost), usize::from(!kept), "{why}");
        assert_eq!(count(&g, "One more strike"), usize::from(kept), "{why}");
        assert_eq!(g.rules.extra.is_some(), kept, "{why}");
        assert_eq!(g.round, if kept { 2 } else { 3 }, "{why}");
    }
}

#[test]
fn the_strike_goes_to_another_foe_when_the_stopped_one_is_gone() {
    let gone: [SetUnit; 2] = [|u| u.f.wounds = u.f.health(), |u| u.at = [900., 0., 0.]];
    for gone in gone {
        let (mut g, h) = fight(&[SWORD; 2]);
        wear(&mut g, &h, 0, HeartShield);
        clubs(&mut g);
        g.units[3].acted = true;
        g.order = vec![0, 2, 1, 3];
        g.declare(&h, FULL);
        let _watch = stopped();
        means(&mut g, 2, Attack::Strike);
        comes_at(&mut g, &h, 2, WILHEM);
        settle(&mut g, &h);
        assert_eq!((person(&g, HERO), count(&g, PROMISE)), (WILHEM, 1));
        gone(&mut g.units[2]);
        pass(&mut g);
        let due = g.rules.extra.map(|a| a.relic);
        assert_eq!((person(&g, HERO), due), (CHRISTOF, Some(Some(HeartShield))));
        assert_eq!(g.target, Some(3));
        g.attack(&h, Attack::Strike);
        assert_eq!(g.pending.as_ref().map(|hit| hit.to), Some(3));
    }
}

#[test]
fn a_strike_at_one_body_alone_does_not_blame_another_foe() {
    let cases: [(SetUnit, &str); 2] = [
        (
            |u| u.f.wounds = u.f.health(),
            "Nobody it may hit is within reach.",
        ),
        (|u| u.at = [900., 0., 0.], "No foe is within reach."),
    ];
    for (gone, why) in cases {
        let (mut g, h) = fight(&[SWORD; 2]);
        wear(&mut g, &h, 0, HeartShield);
        clubs(&mut g);
        assert!(g.earn(HERO, HeartShield, 2, true));
        for u in &mut g.units[1..] {
            u.acted = true;
        }
        gone(&mut g.units[2]);
        assert!(g.possible(Attack::Strike, 3));
        pass(&mut g);
        let line = format!("The extra strike is lost. {why}");
        assert_eq!(count(&g, &line), 1, "{:?}", g.history);
        assert_eq!((g.round, g.rules.extra), (3, None));
    }
}

#[test]
fn a_blow_that_another_relic_passed_on_earns_nothing() {
    let (mut g, h) = fight(&[SWORD]);
    // The shield is on the one who was meant, not on the one who took it.
    wear(&mut g, &h, 0, HeartShield);
    let _watch = probe(Script {
        meets: Some((1, LongCount)),
        strike: Some(miss),
        ..Default::default()
    });
    comes_at(&mut g, &h, 2, CHRISTOF);
    assert_eq!((person(&g, HERO), count(&g, STEPS)), (WILHEM, 1));
    if g.phase == Phase::React {
        g.enemy_swing(&h);
    }
    settle(&mut g, &h);
    assert_eq!(count(&g, PROMISE), 0);
    assert!((0..2).all(|i| memory(&g, i).guarded == 0));
}

#[test]
fn a_blow_at_the_wearer_himself_earns_nothing() {
    for wearer in [0, 1] {
        let (mut g, h) = guarded(wearer, &[SWORD]);
        let _watch = stopped();
        comes_at(&mut g, &h, 2, pair(wearer).0);
        assert_eq!(g.guard, Defense::Parry(0));
        settle(&mut g, &h);
        assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (0, 0));
        assert_eq!((g.round, g.rules.extra), (3, None));
    }
}

#[test]
fn whoever_has_his_extra_action_already_is_promised_no_second_one() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, HeartShield);
    let said = told(&g, FULL);
    assert!(said.contains(COVERS) && said.contains(EARNS), "{said}");
    assert!(g.earn(HERO, HeartShield, 2, false));
    let said = told(&g, FULL);
    assert!(said.contains(COVERS) && !said.contains(EARNS), "{said}");
    g.declare(&h, FULL);
    pass(&mut g);
    let _watch = stopped();
    comes_at(&mut g, &h, 2, WILHEM);
    settle(&mut g, &h);
    assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (1, 0));
    assert!(g.rules.extra.is_some() && g.rules.queue.is_empty());
}

#[test]
fn only_a_full_defence_covers_and_a_planned_round_of_defences_is_one() {
    let guard = Plan::Guard(Defense::Block(0));
    let pair = Plan::Pair(Defense::Parry(0), Attack::Strike);
    let mixed = Plan::Series(Series([STRIKE, PARRY, None, None]));
    let full = Plan::Series(Series([PARRY, BLOCK, PARRY, None]));
    for (plan, covers) in [
        (None, false),
        (Some(FULL), true),
        (Some(guard), true),
        (Some(pair), false),
        (Some(mixed), false),
        (Some(full), true),
    ] {
        let (mut g, h) = fight(&[SWORD]);
        wear(&mut g, &h, 0, HeartShield);
        let _watch = stopped();
        if let Some(p) = plan {
            assert!(g.can_plan(p), "{p:?}: {}", g.plan_reason(p));
            for said in [told(&g, p), brief(&g, p)] {
                assert_eq!(said.contains(COVERS), covers, "{p:?}: {said}");
            }
            g.declare(&h, p);
            settle(&mut g, &h);
        }
        if person(&g, HERO) == CHRISTOF {
            pass(&mut g);
        }
        assert_eq!(person(&g, HERO), WILHEM);
        let met = g.meets(2, HERO, Attack::Strike);
        assert_eq!(met, covers.then_some(1), "{plan:?}");
        g.units[HERO].acted = true;
        comes_at(&mut g, &h, 2, WILHEM);
        assert_eq!(count(&g, STEPS), usize::from(covers), "{plan:?}");
        assert_eq!(person(&g, HERO), if covers { CHRISTOF } else { WILHEM });
    }
}

#[test]
fn every_defence_of_a_planned_round_covers_in_its_turn() {
    let (mut g, h) = fight(&[SWORD; 3]);
    g.units[4].at = [-40., 0., 0.];
    wear(&mut g, &h, 0, HeartShield);
    g.declare(&h, Plan::Series(Series([PARRY, BLOCK, None, None])));
    pass(&mut g);
    let _watch = stopped();
    let mut guards = Vec::new();
    for foe in [2, 3, 4] {
        means(&mut g, foe, Attack::Strike);
        comes_at(&mut g, &h, foe, WILHEM);
        guards.push(g.pending.as_ref().map(|hit| hit.defense));
        settle(&mut g, &h);
    }
    assert_eq!(count(&g, STEPS), 3);
    let expected = [Defense::Parry(0), Defense::Block(1), Defense::Block(2)];
    assert_eq!(guards, expected.map(Some));
}

#[test]
fn a_guard_without_dice_covers_nobody() {
    let (mut g, h) = beside(&[SWORD]);
    assert_eq!(g.meets(2, HERO, Attack::Strike), Some(1));
    g.turns[0].guard = Defense::Parry(40);
    assert_eq!(g.meets(2, HERO, Attack::Strike), None);
    // Wounds take the dice as well. Ignoring pain gives them back.
    g.turns[0].guard = Defense::Parry(0);
    let f = &mut g.units[1].f;
    (f.dex, f.skill) = (1, 1);
    while f.penalty() < 5 {
        f.wounds += 1;
    }
    assert!(g.units[1].alive());
    assert_eq!(g.meets(2, HERO, Attack::Strike), None);
    let _watch = stopped();
    comes_at(&mut g, &h, 2, CHRISTOF);
    assert_eq!((person(&g, HERO), count(&g, STEPS)), (CHRISTOF, 0));
    settle(&mut g, &h);
    let (mut g, h) = beside(&[SWORD]);
    let f = &mut g.units[1].f;
    (f.dex, f.skill) = (1, 1);
    while f.penalty() < 5 {
        f.wounds += 1;
    }
    g.turns[0].rules.pain = true;
    assert_eq!(g.meets(2, HERO, Attack::Strike), Some(1));
    comes_at(&mut g, &h, 2, CHRISTOF);
    assert_eq!((person(&g, HERO), count(&g, STEPS)), (WILHEM, 1));
    assert!(!logged(&g, "unavailable against"));
}

#[test]
fn the_shield_reaches_two_metres_and_no_further() {
    for (y, covers) in [(110., true), (111., false)] {
        for wearer in [0, 1] {
            let (mut g, h) = fight(&[SWORD]);
            wear(&mut g, &h, wearer, HeartShield);
            g.units[1].at = [0., y, 0.];
            g.units[2].at = [40., 55., 0.];
            let (me, ally) = pair(wearer);
            up(&mut g, me);
            let said = told(&g, FULL);
            assert_eq!(said.contains("meet this guard."), covers, "{said}");
            assert_eq!(said.contains(NOBODY), !covers, "{said}");
            g.declare(&h, FULL);
            let _watch = stopped();
            means(&mut g, 2, Attack::Strike);
            comes_at(&mut g, &h, 2, ally);
            assert_eq!(logged(&g, STEPS), covers);
            assert_eq!(person(&g, HERO), if covers { me } else { ally });
        }
    }
}

#[test]
fn a_foe_that_cannot_reach_the_wearer_strikes_the_ally() {
    // Too far for a sword, too far for teeth, and a wall in between.
    let spoil: [(Kind, Set); 3] = [
        (SWORD, |g| g.units[2].at = [0., 140., 0.]),
        (Kind::Rat, |g| g.units[2].at = [50., 50., 0.]),
        (SWORD, |g| {
            let mut leaf = wall(20.);
            leaf.hi[1] = 10.;
            g.map.doors.push(leaf);
        }),
    ];
    for (n, (kind, spoil)) in spoil.into_iter().enumerate() {
        let (mut g, h) = guarded(0, &[kind]);
        spoil(&mut g);
        // The attack is legal, only the wearer is out of its way.
        let strike = Attack::Strike;
        assert!(g.can_hit(&h, 2, slot(&g, WILHEM), strike), "{n}");
        assert!(!g.can_hit(&h, 2, slot(&g, CHRISTOF), strike), "{n}");
        // The forecast knows how far it reaches. Only the turn looks for walls.
        let met = g.meets(2, slot(&g, WILHEM), strike);
        assert_eq!(met.is_some(), n == 2, "{n}");
        let _watch = landed();
        means(&mut g, 2, strike);
        comes_at(&mut g, &h, 2, WILHEM);
        assert_eq!((person(&g, HERO), count(&g, STEPS)), (WILHEM, 0), "{n}");
        settle(&mut g, &h);
        assert_eq!((wounds(&g, CHRISTOF), wounds(&g, WILHEM)), (0, 1), "{n}");
    }
}

#[test]
fn one_shield_never_passes_a_blow_on_to_another_and_the_nearest_steps_in() {
    for (y, nearest) in [(80., PINK), (120., CHRISTOF)] {
        for aimed in [CHRISTOF, WILHEM, PINK] {
            let (mut g, h) = fight(&[SWORD]);
            third(&mut g, &h, [0., y, 0.]);
            g.units[3].at = [40., 50., 0.];
            for (i, p) in [(0, CHRISTOF), (2, PINK)] {
                wear(&mut g, &h, i, HeartShield);
                up(&mut g, p);
                assert!(g.can_plan(FULL), "{}", g.plan_reason(FULL));
                g.declare(&h, FULL);
            }
            // Two shields are up. A blow at one of them stays where it is.
            let taker = if aimed == WILHEM { nearest } else { aimed };
            let met = g.meets(3, slot(&g, aimed), Attack::Strike);
            let passed = taker != aimed;
            assert_eq!(met, passed.then(|| slot(&g, taker)));
            let _watch = stopped();
            means(&mut g, 3, Attack::Strike);
            comes_at(&mut g, &h, 3, aimed);
            let steps = usize::from(passed);
            assert_eq!((person(&g, HERO), count(&g, STEPS)), (taker, steps));
            assert_eq!(g.guard, Defense::Parry(0));
            settle(&mut g, &h);
            assert_eq!(count(&g, PROMISE), steps);
        }
    }
}

#[test]
fn whoever_is_down_dazed_held_or_hidden_covers_nobody() {
    let states: [(&str, Set, bool); 13] = [
        ("ready", |_| {}, true),
        ("prone", |g| g.units[1].condition.prone = true, false),
        ("dazed", |g| g.units[1].condition.dazed = 2, false),
        ("dazed next", |g| g.units[1].condition.dazed = 3, false),
        (
            "up at once",
            |g| {
                let c = &mut g.units[1].condition;
                (c.dazed, c.denied) = (3, 2);
            },
            true,
        ),
        ("held", |g| g.turns[0].rules.grip = hold(3, false, 3), false),
        (
            "clinched",
            |g| g.turns[0].rules.grip = hold(3, true, 3),
            false,
        ),
        (
            "holding",
            |g| g.turns[0].rules.grip = hold(3, false, HERO),
            false,
        ),
        (
            "hidden",
            |g| g.units[1].thought_mut().hidden = CHRISTOF,
            false,
        ),
        ("a wolf", |g| g.units[1].wild_mut().wolf = true, false),
        (
            "mist",
            |g| g.units[1].wild_mut().shelter = Some(discipline::Art::Mist),
            false,
        ),
        (
            "dead",
            |g| g.units[1].f.wounds = g.units[1].f.health(),
            false,
        ),
        (
            "without the shield",
            |g| {
                g.kit_bag_mut(1).equip(HeartShield);
            },
            false,
        ),
    ];
    for (name, set, covers) in states {
        let (mut g, h) = beside(&[SWORD; 2]);
        set(&mut g);
        let met = g.meets(2, HERO, Attack::Strike);
        assert_eq!(met, covers.then_some(1), "{name}");
        means(&mut g, 2, Attack::Strike);
        comes_at(&mut g, &h, 2, CHRISTOF);
        assert_eq!(count(&g, STEPS), usize::from(covers), "{name}");
        assert_eq!(
            person(&g, HERO),
            if covers { WILHEM } else { CHRISTOF },
            "{name}"
        );
    }
    // A guard that is still up means nothing once the fight is over.
    let (mut g, _) = beside(&[SWORD]);
    (g.phase, g.round) = (Phase::Explore, 0);
    assert_eq!(g.meets(2, HERO, Attack::Strike), None);
}

#[test]
fn shots_throws_and_squeezes_are_not_passed_on_and_grabs_are() {
    let (mut g, _) = beside(&[SWORD]);
    g.units[2].at = [30., 25., 0.];
    // A Block could stop an arrow, a Parry never does.
    g.units[1].f.fortitude = 1;
    for guard in [Defense::Parry(0), Defense::Block(0)] {
        g.turns[0].guard = guard;
        for kind in [
            Attack::Strike,
            Attack::Great,
            Attack::Head,
            Attack::Kick,
            Attack::Punch,
            Attack::Tackle,
            Attack::Sweep,
            Attack::Clinch,
            Attack::Hold,
            Attack::Bite,
        ] {
            let met = g.meets(2, HERO, kind);
            assert_eq!(met, Some(1), "{kind:?} against {guard:?}");
        }
        for kind in [
            Attack::Shot,
            Attack::Throw,
            Attack::Water,
            Attack::Jet,
            Attack::Vial,
            Attack::StakeBolt,
            Attack::Grenade,
            Attack::Crush,
        ] {
            let met = g.meets(2, HERO, kind);
            assert_eq!(met, None, "{kind:?} against {guard:?}");
        }
    }
}

#[test]
fn an_arrow_flies_past_the_shield() {
    let (mut g, h) = beside(&[BOW]);
    g.units[2].at = [400., 25., 0.];
    let _watch = landed();
    comes_at(&mut g, &h, 2, CHRISTOF);
    let hit = g.pending.as_ref().expect("a shot");
    assert!(hit.kind.ranged());
    assert_eq!((person(&g, HERO), count(&g, STEPS)), (CHRISTOF, 0));
    settle(&mut g, &h);
    assert_eq!((wounds(&g, CHRISTOF), wounds(&g, WILHEM)), (1, 0));
}

#[test]
fn a_grab_takes_the_wearer_and_he_covers_nobody_while_he_is_held() {
    let (mut g, h) = beside(&[SWORD; 2]);
    for foe in [2, 3] {
        g.units[foe].at = [30., 25., 0.];
    }
    let _watch = probe(Script {
        strike: Some(|_, _, s| (s.connected, s.counter, s.lost) = (true, false, 0)),
        ..Default::default()
    });
    means(&mut g, 2, Attack::Clinch);
    comes_at(&mut g, &h, 2, CHRISTOF);
    assert_eq!((person(&g, HERO), count(&g, STEPS)), (WILHEM, 1));
    assert_eq!(g.pending.as_ref().map(|hit| hit.kind), Some(Attack::Clinch));
    settle(&mut g, &h);
    let me = slot(&g, WILHEM);
    assert!(g.rules_of(me).grip.is_some_and(|grip| grip.foe == 2));
    assert!(g.rules_of(slot(&g, CHRISTOF)).grip.is_none());
    means(&mut g, 3, Attack::Strike);
    comes_at(&mut g, &h, 3, CHRISTOF);
    assert_eq!((person(&g, HERO), count(&g, STEPS)), (CHRISTOF, 1));
}

#[test]
fn a_foe_in_the_grip_of_an_ally_stays_with_him() {
    for clinch in [false, true] {
        let (mut g, h) = beside(&[SWORD]);
        g.units[2].at = [30., 25., 0.];
        g.rules.grip = hold(2, clinch, HERO);
        assert_eq!(g.meets(2, HERO, Attack::Strike), None);
        let _watch = landed();
        comes_at(&mut g, &h, 2, CHRISTOF);
        assert_eq!((person(&g, HERO), count(&g, STEPS)), (CHRISTOF, 0));
        settle(&mut g, &h);
        assert_eq!(wounds(&g, WILHEM), 0, "clinch {clinch}");
    }
}

#[test]
fn a_foe_on_the_ground_gets_up_first_and_strikes_a_round_later() {
    let (mut g, h) = beside(&[SWORD]);
    g.units[2].condition.prone = true;
    let _watch = stopped();
    let at = g.order.iter().position(|&i| i == 2).unwrap();
    pack::tests::turn(&mut g, &h, at);
    settle(&mut g, &h);
    assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (0, 0));
    assert!(!g.units[2].condition.prone && g.round == 3);
    in_line(&mut g);
    up(&mut g, WILHEM);
    g.declare(&h, FULL);
    means(&mut g, 2, Attack::Strike);
    comes_at(&mut g, &h, 2, CHRISTOF);
    assert_eq!((person(&g, HERO), count(&g, STEPS)), (WILHEM, 1));
}

#[test]
fn what_a_boss_announced_gets_past_the_shield_and_its_other_blows_do_not() {
    for announced in [true, false] {
        let (mut g, h) = fight(&[COBRA]);
        wear(&mut g, &h, 0, HeartShield);
        g.units[2].at = [40., 25., 0.];
        if announced {
            g.portend();
        }
        assert_eq!(g.omens().count(), usize::from(announced));
        let line = format!("What {} announced gets past it.", g.units[2].name());
        let said = told(&g, FULL);
        assert!(said.contains(COVERS), "{said}");
        assert_eq!(said.contains(&line), announced, "{said}");
        g.declare(&h, FULL);
        pass(&mut g);
        assert_eq!((g.phase, person(&g, HERO)), (Phase::Enemy, WILHEM));
        let _watch = stopped();
        if announced {
            let at = g.order.iter().position(|&i| i == 2).unwrap();
            pack::tests::turn(&mut g, &h, at);
        } else {
            comes_at(&mut g, &h, 2, WILHEM);
        }
        settle(&mut g, &h);
        let done = usize::from(!announced);
        assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (done, done));
        assert!(g.units[2].condition.relics.passed.is_none());
    }
}

#[test]
fn two_foes_who_strike_at_once_do_not_confuse_who_stopped_what() {
    let (mut g, h) = guarded(0, &[SWORD, BOW]);
    let (score, rating) = (g.units[2].score, g.units[2].rating);
    (g.units[3].score, g.units[3].rating) = (score, rating);
    g.units[3].at = [400., 25., 0.];
    let _watch = stopped();
    comes_at(&mut g, &h, 2, WILHEM);
    assert_eq!(person(&g, HERO), CHRISTOF);
    settle(&mut g, &h);
    // Nothing has happened yet. The bow shoots in the same moment.
    assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (1, 0));
    assert_eq!((g.phase, g.current()), (Phase::Enemy, 3));
    comes_at(&mut g, &h, 3, WILHEM);
    assert_eq!(person(&g, HERO), WILHEM);
    settle(&mut g, &h);
    assert_eq!(
        count(&g, &format!("Christof / Heart Shield > {PROMISE}")),
        1
    );
    let a = g.rules.extra.expect("the strike is due");
    assert_eq!((person(&g, HERO), a.target), (CHRISTOF, 2));
    assert_eq!(memory(&g, HERO).guarded, 2);
    assert_eq!(memory(&g, 1).guarded, 0);
}

#[test]
fn a_wearer_who_falls_is_promised_nothing() {
    // The first blow kills him, the second one, struck at once, was stopped.
    let (mut g, h) = guarded(0, &[SWORD; 2]);
    let (score, rating) = (g.units[2].score, g.units[2].rating);
    (g.units[3].score, g.units[3].rating) = (score, rating);
    let _watch = probe(Script {
        strike: Some(|_, hit, s| {
            let deadly = hit.who == 2;
            (s.connected, s.counter) = (deadly, false);
            s.lost = if deadly { 30 } else { 0 };
        }),
        ..Default::default()
    });
    for foe in [2, 3] {
        means(&mut g, foe, Attack::Strike);
        comes_at(&mut g, &h, foe, WILHEM);
        settle(&mut g, &h);
    }
    assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (2, 0));
    assert!(!g.units[slot(&g, CHRISTOF)].alive());
    assert_eq!(g.phase, Phase::Defeat);
}

#[test]
fn a_hard_blow_on_the_shield_ends_the_cover_for_this_round() {
    let (mut g, h) = guarded(0, &[SWORD; 2]);
    let watch = probe(Script {
        strike: Some(|_, _, s| {
            (s.connected, s.counter, s.lost) = (true, false, 1);
            (s.dazed, s.broken) = (true, false);
        }),
        ..Default::default()
    });
    means(&mut g, 2, Attack::Strike);
    comes_at(&mut g, &h, 2, WILHEM);
    settle(&mut g, &h);
    assert_eq!(g.units[slot(&g, CHRISTOF)].condition.dazed, 3);
    drop(watch);
    let _watch = stopped();
    means(&mut g, 3, Attack::Strike);
    comes_at(&mut g, &h, 3, WILHEM);
    assert_eq!((person(&g, HERO), count(&g, STEPS)), (WILHEM, 1));
}

#[test]
fn a_guard_in_response_covers_from_then_on() {
    let (mut g, h) = fight(&[SWORD; 2]);
    wear(&mut g, &h, 0, HeartShield);
    clubs(&mut g);
    g.order = vec![2, 3, 0, 1];
    let _watch = stopped();
    means(&mut g, 2, Attack::Strike);
    comes_at(&mut g, &h, 2, CHRISTOF);
    assert_eq!(g.phase, Phase::React);
    let said = told(&g, FULL);
    assert!(said.contains(COVERS) && said.contains(EARNS), "{said}");
    g.declare(&h, FULL);
    settle(&mut g, &h);
    // This one was meant for him.
    assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (0, 0));
    assert_eq!((g.phase, g.current()), (Phase::Enemy, 3));
    means(&mut g, 3, Attack::Strike);
    comes_at(&mut g, &h, 3, WILHEM);
    // Wilhem is not asked how he defends. The shield is in front of him.
    assert_eq!((person(&g, HERO), g.phase), (CHRISTOF, Phase::Resolve));
    settle(&mut g, &h);
    assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (1, 1));
    // His own turn still comes. The strike waits for the end of the round.
    assert_eq!((person(&g, HERO), g.phase), (WILHEM, Phase::Player));
    assert!(g.rules.extra.is_none());
    pass(&mut g);
    assert_eq!(person(&g, HERO), CHRISTOF);
    assert_eq!(g.rules.extra.and_then(|a| a.relic), Some(HeartShield));
}

#[test]
fn a_guard_after_the_foes_have_acted_promises_nothing() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, HeartShield);
    g.order = vec![2, 0, 1];
    // He has not declared anything yet, so the ally takes this one.
    let _watch = landed();
    comes_at(&mut g, &h, 2, WILHEM);
    assert_eq!((person(&g, HERO), g.phase), (WILHEM, Phase::React));
    g.enemy_swing(&h);
    settle(&mut g, &h);
    assert_eq!((count(&g, STEPS), wounds(&g, WILHEM)), (0, 1));
    assert_eq!((person(&g, HERO), g.phase), (CHRISTOF, Phase::Player));
    let said = told(&g, FULL);
    assert!(said.contains(OVER) && !said.contains(COVERS), "{said}");
    // A foe with a second action left is one more blow.
    g.units[2].condition.powers.pending = 1;
    assert!(told(&g, FULL).contains(COVERS));
    g.units[2].condition.powers.pending = 0;
    g.declare(&h, FULL);
    pass(&mut g);
    assert_eq!((g.round, count(&g, PROMISE)), (3, 0));
}

#[test]
fn the_tooltip_says_why_a_full_defence_guards_nobody_else() {
    let own = |why: &str| format!("{why}, you guard only yourself.");
    let cases: [(Set, String); 6] = [
        (
            |g| g.rules.grip = hold(2, false, HERO),
            "With a foe in your hold you guard only yourself.".into(),
        ),
        (|g| g.units[HERO].condition.dazed = 3, own("Dazed")),
        (
            |g| g.units[HERO].thought_mut().hidden = WILHEM,
            own("Hidden"),
        ),
        (
            |g| g.units[1].f.wounds = g.units[1].f.health(),
            NOBODY.into(),
        ),
        (|g| g.units[2].acted = true, OVER.into()),
        (
            |g| g.turns[0].rules.grip = hold(2, false, HERO),
            OVER.into(),
        ),
    ];
    for (set, line) in cases {
        let (mut g, h) = fight(&[SWORD]);
        wear(&mut g, &h, 0, HeartShield);
        set(&mut g);
        assert!(g.can_plan(FULL), "{line}");
        for p in [FULL, GUARDS] {
            if !g.can_plan(p) {
                continue;
            }
            let said = told(&g, p);
            assert!(said.contains(&line) && !said.contains(COVERS), "{said}");
        }
        // And so it is.
        g.declare(&h, FULL);
        let ally = slot(&g, WILHEM);
        if g.units[ally].alive() && !g.units[2].acted {
            assert_eq!(g.meets(2, ally, Attack::Strike), None, "{line}");
        }
    }
    // A refused guard says why, and nothing about the ally.
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, HeartShield);
    g.units[HERO].condition.prone = true;
    for p in [FULL, GUARDS] {
        assert!(!g.can_plan(p), "{p:?}");
        assert!(g.relic_words(p, None).is_empty(), "{p:?}");
        let said = told(&g, p);
        assert!(
            !said.contains("guard only") && !said.contains(COVERS),
            "{said}"
        );
    }
}

#[test]
fn a_foe_that_strikes_no_more_in_this_round_is_no_blow_to_meet() {
    let spent = |g: &Gate, name| {
        let said = told(g, FULL);
        assert!(
            said.contains(OVER) && !said.contains(COVERS),
            "{name}: {said}"
        );
    };
    // The only foe is striking at him now, and that was its action.
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, HeartShield);
    g.order = vec![2, 0, 1];
    comes_at(&mut g, &h, 2, CHRISTOF);
    assert_eq!(g.phase, Phase::React);
    spent(&g, "striking");
    g.units[2].condition.powers.pending = 1;
    assert!(told(&g, FULL).contains(COVERS));

    let states: [(&str, SetUnit); 3] = [
        ("dead", |u| u.f.wounds = u.f.health()),
        ("not in the fight", |u| u.engaged = false),
        ("dazed", |u| u.condition.dazed = 2),
    ];
    for (name, set) in states {
        let (mut g, h) = fight(&[SWORD; 2]);
        wear(&mut g, &h, 0, HeartShield);
        g.units[2].acted = true;
        assert!(told(&g, FULL).contains(COVERS), "{name}");
        set(&mut g.units[3]);
        spent(&g, name);
    }
}

#[test]
fn the_tooltip_names_whoever_is_near_and_has_no_such_guard_himself() {
    let (mut g, h) = fight(&[SWORD]);
    third(&mut g, &h, [0., 80., 0.]);
    for i in [0, 2] {
        wear(&mut g, &h, i, HeartShield);
    }
    up(&mut g, CHRISTOF);
    let said = told(&g, FULL);
    let both = "Close blows at Wilhem and Pink meet this guard.";
    assert!(said.contains(both), "{said}");
    g.declare(&h, FULL);
    // Christof guards himself now. One shield never helps the other.
    up(&mut g, PINK);
    let said = told(&g, FULL);
    assert!(said.contains(COVERS), "{said}");
}

#[test]
fn a_guard_in_a_turn_that_was_given_back_is_only_his_own() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, HeartShield);
    wear(&mut g, &h, 0, Wraps);
    let watch = probe(Script {
        keeps: Some(Wraps),
        strike: Some(|_, _, s| (s.lost, s.broken) = (0, false)),
        ..Default::default()
    });
    g.attack(&h, Attack::Kick);
    settle(&mut g, &h);
    assert!(g.goes_on() && person(&g, HERO) == CHRISTOF);
    let said = told(&g, FULL);
    assert!(
        said.contains("As a second action it guards only you."),
        "{said}"
    );
    g.declare(&h, FULL);
    drop(watch);
    let _watch = stopped();
    pass(&mut g);
    assert_eq!(g.meets(2, HERO, Attack::Strike), None);
    comes_at(&mut g, &h, 2, WILHEM);
    assert_eq!((person(&g, HERO), count(&g, STEPS)), (WILHEM, 0));
}

#[test]
fn a_plain_shield_covers_nobody_and_says_nothing() {
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 1, LongCount);
    let said = told(&g, FULL);
    assert!(
        !said.contains("guard only") && !said.contains(COVERS),
        "{said}"
    );
    g.declare(&h, FULL);
    pass(&mut g);
    assert_eq!(g.meets(2, slot(&g, WILHEM), Attack::Strike), None);
    comes_at(&mut g, &h, 2, WILHEM);
    assert_eq!(count(&g, STEPS), 0);
}

#[test]
fn no_dodge_and_no_run_with_it_and_the_price_stays_until_the_fight_ends() {
    let dodge = Plan::Guard(Defense::Dodge(0));
    let step = Some(Step::Guard(Defense::Dodge(0)));
    let dodges = [
        dodge,
        Plan::Pair(Defense::Dodge(0), Attack::Strike),
        Plan::Series(Series([PARRY, step, None, None])),
    ];
    for wearer in [0, 1] {
        let (mut g, h) = fight(&[SWORD]);
        let (me, ally) = pair(wearer);
        up(&mut g, me);
        sword(&mut g, &h, HERO);
        assert!(dodges.iter().all(|&p| g.can_plan(p)) && g.can_plan(Plan::Run));
        wear(&mut g, &h, HERO, HeartShield);
        let refused = |g: &mut Gate| {
            for p in dodges {
                assert!(!g.can_plan(p), "{p:?}");
                assert_eq!(g.plan_reason(p), "The Heart Shield cannot dodge.");
                assert!(told(g, p).contains("The Heart Shield cannot dodge."));
                g.declare(&h, p);
                assert_eq!((g.guard, g.units[HERO].acted), (Defense::None, false));
            }
            let run = "The Heart Shield is too heavy to run with.";
            assert!(!g.can_plan(Plan::Run) && !g.usable(Action::Sprint));
            assert_eq!(g.plan_reason(Plan::Run), run);
            assert!(told(g, Plan::Run).contains(run));
        };
        refused(&mut g);
        assert!(g.can_plan(FULL), "{}", g.plan_reason(FULL));
        // Without it the price stays, and only for him.
        g.act(&h, Action::Item(HeartShield));
        g.units[HERO].acted = false;
        assert!(!g.relic(HERO, HeartShield));
        refused(&mut g);
        assert!(!told(&g, FULL).contains(COVERS));
        up(&mut g, ally);
        assert!(g.can_plan(dodge) && g.can_plan(Plan::Run));
        up(&mut g, me);
        g.relics_over();
        assert!(g.can_plan(dodge) && g.can_plan(Plan::Run));
    }
    // Nobody is after him between fights.
    let (mut g, h) = fight(&[SWORD]);
    wear(&mut g, &h, 0, HeartShield);
    let before = g.usable(Action::Sprint);
    (g.phase, g.round) = (Phase::Explore, 0);
    assert!(!before && g.relic_refusal(Plan::Run, None).is_none());
}

#[test]
fn a_save_in_the_middle_keeps_the_guard_the_promise_and_the_strike() {
    let (mut g, h) = fight(&[SWORD; 2]);
    wear(&mut g, &h, 0, HeartShield);
    clubs(&mut g);
    g.order = vec![0, 2, 1, 3];
    g.declare(&h, FULL);
    let _watch = stopped();
    means(&mut g, 2, Attack::Strike);
    comes_at(&mut g, &h, 2, WILHEM);
    settle(&mut g, &h);
    // Wilhem's own turn, with the shield up and a promise made.
    assert_eq!((person(&g, HERO), g.phase), (WILHEM, Phase::Player));
    assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (1, 1));
    reloaded(&mut g);
    assert_eq!(memory(&g, slot(&g, CHRISTOF)).guarded, 2);
    pass(&mut g);
    // It still covers, and it still earns only once.
    means(&mut g, 3, Attack::Strike);
    comes_at(&mut g, &h, 3, WILHEM);
    settle(&mut g, &h);
    assert_eq!((count(&g, STEPS), count(&g, PROMISE)), (2, 1));
    reloaded(&mut g);
    let a = g.rules.extra.expect("the strike is due");
    assert_eq!((person(&g, HERO), a.target), (CHRISTOF, 2));
    assert_eq!((a.relic, a.step), (Some(HeartShield), 2));
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    g.end_turn();
    assert_eq!((g.round, g.rules.extra), (3, None));
}

#[test]
fn whole_rounds_run_through_and_nobody_strikes_twice() {
    let (mut stepped, mut promised, mut lost, mut rounds) = (0, 0, 0, 0);
    for seed in 1..=60 {
        let wearer = seed as usize % 2;
        let (mut g, h) = fight(&[SWORD, SWORD, BOW]);
        wear(&mut g, &h, wearer, HeartShield);
        wear(&mut g, &h, 1 - wearer, Manipulation);
        g.rng = seed;
        g.wits = wits::Wits::from_dice(seed);
        let (mut round, mut here) = (g.round, 0);
        for n in 0.. {
            assert!(n < 4000, "seed {seed} never ends, {:?}", g.phase);
            if g.round > 9 || matches!(g.phase, Phase::Defeat | Phase::Explore) {
                break;
            }
            g.history.clear();
            if g.give_in(&h) {
                continue;
            }
            match g.phase {
                Phase::Player if g.hero().acted => g.end_turn(),
                Phase::Player => {
                    if seed % 5 == 0 && g.can_save_turn() {
                        reloaded(&mut g);
                    }
                    let to = (2..g.units.len()).find(|&i| g.possible(Attack::Strike, i));
                    let promise = g.rules.extra.is_some();
                    if !promise && g.relic(HERO, HeartShield) && g.can_plan(FULL) {
                        g.declare(&h, FULL);
                    } else if !promise && g.target.is_some_and(|to| g.free_feint(to)) {
                        let ready = g.can_plan(Plan::Feint);
                        g.declare(&h, if ready { Plan::Feint } else { FULL });
                        if !ready && !g.hero().acted {
                            pass(&mut g);
                        }
                    } else if let Some(to) = to {
                        g.target = Some(to);
                        g.attack(&h, Attack::Strike);
                        if g.phase == Phase::Player && !g.hero().acted {
                            pass(&mut g);
                        }
                    } else {
                        pass(&mut g);
                    }
                }
                Phase::React if g.relic(HERO, HeartShield) && g.can_plan(FULL) => {
                    g.declare(&h, FULL);
                }
                _ => choice::tests::step(&mut g, &h),
            }
            stepped += count(&g, STEPS);
            here += count(&g, PROMISE);
            promised += count(&g, PROMISE);
            lost += count(&g, "The extra strike is lost");
            assert!(here <= 1, "seed {seed}, round {round}");
            if g.round != round {
                (round, here) = (g.round, 0);
                rounds += 1;
            }
        }
    }
    println!("{rounds} rounds, {stepped} blows met, {promised} strikes promised, {lost} lost");
    assert!(stepped > 40 && promised > 20 && rounds > 200);
}
