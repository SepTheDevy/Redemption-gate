use super::super::super::tests::{fight, logged, styles};
use super::*;
use crate::gate::badges::tests::mark;
use resume::tests::reloaded;
use series::{Series, Step};
use tactics::{Follow, Plan};

const SWORD: Kind = Kind::Resident(Resident::BoneSword);
const PARRY: Step = Step::Guard(Defense::Parry(0));

fn scene() -> (Gate, Handle) {
    let (mut g, h) = fight(&[SWORD]);
    styles::rosary(&mut g, &h, 0);
    g.timer = 0;
    (g, h)
}
fn paid(f: Fighter) -> bool {
    let row = f.mods.relic.attack.into_iter().flatten().next();
    assert!(row.is_none_or(|r| r == ("Rosary", 2)), "{row:?}");
    row.is_some()
}
fn pays(g: &Gate, kind: Attack) -> bool {
    paid(g.attack_profile(kind, 2))
}
/// Whoever wears it. Turns go round between the two heroes.
fn wearer(g: &Gate) -> usize {
    (0..g.team())
        .find(|&i| g.colours(i).rosary())
        .unwrap_or(HERO)
}
fn last(g: &Gate) -> Option<Manner> {
    g.units[wearer(g)].condition.relics.styles.last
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
/// His turn once more.
fn again(g: &mut Gate) {
    if let i @ 1.. = wearer(g) {
        g.take_control(i);
    }
    for u in &mut g.units[2..] {
        (u.f.wounds, u.f.bashing) = (0, 0);
        u.condition.prone = false;
    }
    g.rules = Default::default();
    g.guard = Defense::None;
    g.units[HERO].acted = false;
    g.order = (0..g.units.len()).collect();
    g.turn = 0;
    (g.phase, g.target, g.timer) = (Phase::Player, Some(2), 0);
}
fn plan(steps: &[Step]) -> Series {
    let mut s = Series::default();
    for (slot, &step) in s.0.iter_mut().zip(steps) {
        *slot = Some(step);
    }
    s
}

#[test]
fn every_attack_has_its_kind() {
    use Attack::*;
    let kinds = [
        (
            Manner::Blow,
            &[Strike, Great, Riposte, Head, Limb, Stake][..],
        ),
        (Manner::Shot, &[Shot, Suppress, Impale, Throw, Water, Vial]),
        (Manner::Grip, &[Hold, Clinch, Tackle, Crush, Bite, Feed(2)]),
        (Manner::Trick, &[Kick, Sweep, Disarm]),
    ];
    for (manner, attacks) in kinds {
        for &kind in attacks {
            assert_eq!(Manner::of(kind), manner, "{kind:?}");
        }
    }
}

#[test]
fn another_kind_than_last_time_rolls_two_more_dice() {
    let (mut g, h) = scene();
    // A fatal first strike ends combat and clears the previous action.
    let _watch = crate::gate::relics::tests::probe(crate::gate::relics::tests::Script {
        strike: Some(|_, _, s| (s.connected, s.lost, s.counter) = (true, 1, false)),
        ..Default::default()
    });
    assert!(!pays(&g, Attack::Strike), "nothing before the first action");
    let plain = g.attack_profile(Attack::Kick, 2);
    g.attack(&h, Attack::Strike);
    assert!(g.pending.is_some(), "{}", g.note);
    settle(&mut g, &h);
    again(&mut g);
    assert_eq!(last(&g), Some(Manner::Blow));
    assert!(!pays(&g, Attack::Strike) && !pays(&g, Attack::Great));
    let f = g.attack_profile(Attack::Kick, 2);
    let pool = |f: Fighter| f.attack_pool(Attack::Kick);
    assert!(paid(f) && pool(f) == pool(plain) + 2);
    // The tooltip names it, and a save keeps it over the round.
    let hint = g
        .dice_hint(Action::Plan(Plan::Single(Attack::Kick)), true)
        .unwrap();
    assert!(hint.iter().any(|l| l.contains("Rosary")), "{hint:?}");
    reloaded(&mut g);
    g.round = 3;
    assert!(pays(&g, Attack::Kick));
    // The kick that was paid for makes the next kick the same again.
    g.attack(&h, Attack::Kick);
    settle(&mut g, &h);
    again(&mut g);
    assert!(!pays(&g, Attack::Kick) && pays(&g, Attack::Strike));
    // With a gem missing it sleeps.
    let four = Family::ALL.map(|f| g.kit_bag(0).stone(f).unwrap());
    styles::stones(&mut g, &h, 0, &four[1..]);
    assert!(!pays(&g, Attack::Strike));
}

#[test]
fn guards_and_feints_count_and_idle_turns_change_nothing() {
    let (mut g, h) = scene();
    let told = |g: &Gate| mark(g, wearer(g), "Rosary").map(|m| m.0);
    assert_eq!(told(&g), None);
    g.declare(&h, Plan::Guard(Defense::Dodge(0)));
    assert_eq!(last(&g), Some(Manner::Guard), "{}", g.note);
    again(&mut g);
    assert!(pays(&g, Attack::Strike) && pays(&g, Attack::Kick));
    let guard = "Last action full defense. Your next attack gets 2 more dice";
    assert_eq!(told(&g).as_deref(), Some(guard));
    g.declare(&h, Plan::Delay);
    assert_ne!(
        g.order[0],
        wearer(&g),
        "{} phase {:?}, {:?}",
        g.note,
        g.phase,
        g.order
    );
    assert_eq!(last(&g), Some(Manner::Guard), "{}", g.note);
    again(&mut g);
    g.declare(&h, Plan::Feint);
    assert_eq!(last(&g), Some(Manner::Trick));
    let trick = "Last action a trick. Any other kind of attack gets 2 more dice";
    assert_eq!(told(&g).as_deref(), Some(trick));
    again(&mut g);
    assert!(!pays(&g, Attack::Kick) && pays(&g, Attack::Hold));
    g.units[HERO].condition.relics.styles.last = Some(Manner::Grip);
    assert!(!pays(&g, Attack::Hold) && pays(&g, Attack::Strike));
}

#[test]
fn a_reserved_guard_leaves_the_last_attack_and_each_step_looks_back() {
    // A foe without a sword leaves a plan of two its dice.
    let (mut g, h) = fight(&[Kind::Szlachta]);
    styles::rosary(&mut g, &h, 0);
    g.units[HERO].condition.relics.styles.last = Some(Manner::Blow);
    let strike = Step::Attack(Attack::Strike, None);
    let shot = Step::Attack(Attack::Shot, None);
    let kick = Step::Attack(Attack::Kick, None);
    let before = |s: Series, i| g.moment(s, i).manner;
    assert_eq!(before(plan(&[PARRY, strike]), 1), None);
    let four = plan(&[kick, shot, shot, strike]);
    let steps = (0..4).map(|i| before(four, i)).collect::<Vec<_>>();
    let (trick, shot) = (Some(Manner::Trick), Some(Manner::Shot));
    assert_eq!(steps, [None, trick, shot, shot]);
    g.declare(&h, Plan::Pair(Defense::Parry(0), Attack::Strike));
    assert!(logged(&g, "Parry"), "{}", g.note);
    assert_eq!(last(&g), Some(Manner::Blow));
}

#[test]
fn a_planned_step_is_paid_and_a_given_strike_is_not() {
    let (mut g, h) = scene();
    g.units[HERO].condition.relics.styles.last = Some(Manner::Trick);
    let follow = |forecast, relic| Follow {
        attack: Attack::Strike,
        step: 2,
        target: 2,
        fixed: true,
        forecast,
        relic,
    };
    g.rules.extra = Some(follow(Some((4, 6)), None));
    assert!(pays(&g, Attack::Strike));
    for given in [follow(None, None), follow(None, Some(Item::Femur))] {
        again(&mut g);
        g.rules.extra = Some(given);
        assert!(!pays(&g, Attack::Strike));
        g.attack(&h, Attack::Strike);
        settle(&mut g, &h);
        assert_eq!(last(&g), Some(Manner::Trick), "it changes nothing");
    }
}

#[test]
fn an_answer_outside_the_own_turn_changes_nothing() {
    let (mut g, h) = scene();
    g.units[HERO].condition.relics.styles.last = Some(Manner::Trick);
    g.units[HERO].acted = true;
    g.turn = 2;
    g.open_turn(2);
    g.phase = Phase::Enemy;
    g.enemy_attack(&h);
    settle(&mut g, &h);
    assert_eq!(last(&g), Some(Manner::Trick));
    // Nor does a volley that waits for the foe's own turn get dice.
    again(&mut g);
    assert!(!pays(&g, Attack::Suppress) && !pays(&g, Attack::Crush));
}

#[test]
fn it_goes_with_the_companion_who_wears_it() {
    let (mut g, h) = fight(&[SWORD]);
    styles::rosary(&mut g, &h, 1);
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    assert_eq!(last(&g), None, "the other one struck");
    again(&mut g);
    assert_eq!(g.units[HERO].person, Some(Person::Wilhem));
    assert!(!pays(&g, Attack::Kick));
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    let kept = |g: &Gate| {
        let of = |i: usize| g.units[i].condition.relics.styles.last;
        let i = wearer(g);
        (of(i), of(1 - i))
    };
    assert_eq!(kept(&g), (Some(Manner::Blow), None));
    again(&mut g);
    assert!(pays(&g, Attack::Kick) && !pays(&g, Attack::Strike));
    // It stays with him while the other one is at the controls.
    g.take_control(1);
    assert_eq!(kept(&g), (Some(Manner::Blow), None));
    assert!(!pays(&g, Attack::Kick));
}
