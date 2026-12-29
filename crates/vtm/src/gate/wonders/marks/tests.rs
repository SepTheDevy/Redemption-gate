//! The newer triggers and gifts. Christof starts in slot 0 and Wilhem in slot
//! 1, the foes follow. Whoever acts moves to slot 0, so heroes go by name.
use super::super::tests::{hit, lend};
use super::*;
use crate::gate::choice::tests::{hold, read, step};
use crate::gate::relics::tests::{fight, logged};
use crate::gate::resume::tests::{holds, reloaded};

const SWORD: Kind = Kind::Resident(Resident::BoneSword);
const C: Person = Person::Christof;
const W: Person = Person::Wilhem;
const FAR: Pos = [3900., 0., 0.];

fn slot(g: &Gate, who: Person) -> usize {
    (0..g.team()).find(|&i| g.called(i) == who).unwrap()
}
fn ready(g: &Gate, who: Person, gift: Gift) -> bool {
    g.units[slot(g, who)].condition.imprint.has(gift)
}
/// The gift is still in the piece.
fn kept(g: &Gate, who: Person, gift: Gift) -> bool {
    let c = &g.units[slot(g, who)].condition;
    c.imprint.allows(gift, g.round)
}
fn blow(who: usize, to: usize) -> Effect {
    let mut e = Effect {
        who,
        to,
        ..hit(Attack::Strike)
    };
    // A hit without a wound, so nobody falls in the middle of a test.
    e.s.lost = 0;
    e
}
/// The one who was struck at struck back and hit.
fn answer(who: usize, to: usize) -> Effect {
    let mut e = blow(who, to);
    e.s.counter = true;
    e.s.defense = Roll {
        successes: 4,
        dice: vec![9, 9, 8, 8],
        ..Default::default()
    };
    e.s.defended_by = Some(Defense::Parry(0));
    e
}
/// A blow of a foe that the hero stopped himself.
fn halted(who: usize, to: usize) -> Effect {
    let mut e = answer(who, to);
    (e.s.counter, e.s.connected, e.s.lost) = (false, false, 0);
    e
}
/// The blow counts, with everything that hangs on it.
fn land(g: &mut Gate, h: &Handle, e: Effect) {
    if e.who < g.team() && !e.s.counter {
        g.units[e.who].acted = true;
    }
    g.rules.effects.push(e);
    g.apply_effects(h);
    g.timer = 0;
}
/// A long hall, so that this hero is out of everybody's reach.
fn send_off(g: &mut Gate, i: usize) {
    g.map = nav::Map::rooms(&[(-300., 4000., 300.)], &[]);
    g.units[i].at = FAR;
}
/// Heroes pass and foes act until this is true.
fn until(g: &mut Gate, h: &Handle, done: impl Fn(&Gate) -> bool) {
    for _ in 0..900 {
        if done(g) {
            return;
        }
        if g.phase == Phase::Player {
            g.end_turn();
        } else {
            step(g, h);
        }
    }
    panic!("stuck in {:?}, round {}", g.phase, g.round);
}
/// Both foes act before Wilhem.
fn late_ally() -> (Gate, Handle) {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    g.units[1].score = 10;
    g.order = vec![0, 2, 3, 1];
    (g, h)
}
/// Whom the first foe picked in this round.
fn goal(g: &mut Gate) -> choice::Reason {
    let rows = read(g, Ask::Target);
    rows.last().expect("nobody was picked")[0]
}

#[test]
fn reel_asks_for_the_balance_before_the_blow() {
    let mut woke = 0;
    for shaky in [false, true] {
        for seed in 1..40 {
            let (mut g, h) = fight(&[SWORD]);
            let _worn = lend(C, Cue::Reel, Gift::Swap);
            g.rng = seed;
            g.units[2].condition.stumble = shaky;
            g.attack(&h, Attack::Strike);
            until(&mut g, &h, |g| {
                // The blow may end the fight.
                g.phase == Phase::Explore || g.units[slot(g, C)].acted && g.phase != Phase::Resolve
            });
            let fired = ready(&g, C, Gift::Swap);
            assert!(shaky || !fired, "{seed}");
            woke += u32::from(fired);
        }
    }
    assert!(woke > 4, "{woke}");
}

#[test]
fn reel_counts_each_way_of_being_off_balance_and_not_this_very_blow() {
    type Shake = fn(&mut Condition);
    let shake: [(Shake, bool); 4] = [
        (|_| {}, false),
        (|c| c.stumble = true, true),
        (|c| c.unbalance(1), true),
        (|c| c.distract(1), false),
    ];
    for (n, (f, counts)) in shake.into_iter().enumerate() {
        let (mut g, _) = fight(&[SWORD]);
        f(&mut g.units[2].condition);
        assert_eq!(g.off_balance(2), counts, "{n}");
    }
    let (mut g, h) = fight(&[SWORD]);
    let _worn = lend(C, Cue::Reel, Gift::Swap);
    let mut e = blow(0, 2);
    e.s.defense.botch = true;
    land(&mut g, &h, e);
    assert!(g.units[2].condition.stumble);
    assert!(!ready(&g, C, Gift::Swap));
}

#[test]
fn pinned_asks_for_the_hold_of_somebody_else() {
    // Who holds, whether both are locked, and who holds whom.
    for (holder, clinch, by, counts) in [
        (0, true, HERO, false),
        (1, true, HERO, true),
        (1, false, HERO, true),
        // The foe holds the friend from behind. That is no hold of his.
        (1, false, 2, false),
        (1, true, 2, true),
    ] {
        let (mut g, h) = fight(&[SWORD]);
        let _worn = lend(C, Cue::Pinned, Gift::Swap);
        g.rules_mut(holder).grip = hold(2, clinch, by);
        land(&mut g, &h, blow(0, 2));
        assert_eq!(ready(&g, C, Gift::Swap), counts, "{holder} {clinch} {by}");
    }
    let (mut g, h) = fight(&[SWORD, SWORD]);
    let _worn = lend(C, Cue::Pinned, Gift::Swap);
    g.rules_mut(1).grip = hold(3, true, HERO);
    land(&mut g, &h, blow(0, 2));
    assert!(!ready(&g, C, Gift::Swap), "another foe is held");
}

/// Whether a hit of Christof on the first foe is a joined one after this.
fn joins(before: impl Fn(&mut Gate, &Handle)) -> bool {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    let _worn = lend(C, Cue::Joined, Gift::Swap);
    before(&mut g, &h);
    let i = slot(&g, C);
    land(&mut g, &h, blow(i, 2));
    ready(&g, C, Gift::Swap)
}

#[test]
fn joined_asks_for_a_rolled_hit_of_an_ally_in_this_round() {
    let with = |k: Attack, dice: Vec<u8>| {
        move |g: &mut Gate, h: &Handle| {
            let mut e = blow(1, 2);
            e.kind = k;
            e.s.attack.dice = dice.clone();
            land(g, h, e);
        }
    };
    let some = || vec![9, 8, 7];
    assert!(joins(with(Attack::Strike, some())));
    assert!(joins(with(Attack::Shot, some())), "each arrow of a volley");
    assert!(joins(with(Gun::Smg.shot(FireMode::Burst), some())));
    assert!(joins(with(Gun::Smg.shot(FireMode::Strafe), vec![])));
    assert!(joins(|g, h| land(g, h, answer(2, 1))), "a counter");
    assert!(joins(|g, h| {
        land(g, h, blow(1, 2));
        reloaded(g);
        g.take_control(1);
    }));
    for k in [Attack::Water, Attack::Vial, Attack::Hold, Attack::Crush] {
        assert!(!joins(with(k, some())), "{k:?}");
    }
    assert!(!joins(|_, _| ()));
    assert!(!joins(|g, h| land(g, h, blow(0, 2))), "his own hit");
    assert!(!joins(|g, h| land(g, h, blow(1, 3))), "another foe");
    assert!(!joins(|g, h| {
        let mut e = blow(1, 2);
        e.s.connected = false;
        land(g, h, e);
    }));
    assert!(!joins(|g, h| {
        land(g, h, blow(1, 2));
        g.round += 1;
    }));
}

#[test]
fn a_burst_that_meets_a_foe_twice_joins_nobody_to_himself() {
    let (mut g, h) = fight(&[SWORD]);
    let _worn = lend(C, Cue::Joined, Gift::Swap);
    for _ in 0..3 {
        g.rules.effects.push(blow(0, 2));
    }
    g.apply_effects(&h);
    assert!(!ready(&g, C, Gift::Swap));
    // In one and the same moment the friend's hit has to come first.
    g.rules.effects.extend([blow(1, 2), blow(0, 2)]);
    g.apply_effects(&h);
    assert!(ready(&g, C, Gift::Swap));
}

#[test]
fn twice_fires_at_the_second_stopped_blow_and_only_there() {
    for last in [halted(2, 0), answer(2, 0)] {
        let (mut g, h) = fight(&[SWORD]);
        let _worn = lend(W, Cue::Twice, Gift::Swap);
        g.take_control(1);
        land(&mut g, &h, halted(2, 0));
        assert!(!ready(&g, W, Gift::Swap));
        // A plain miss and a hit are no stopped blows.
        let mut miss = halted(2, 0);
        (miss.s.attack.successes, miss.s.defense.successes) = (0, 0);
        land(&mut g, &h, miss);
        land(&mut g, &h, blow(2, 0));
        assert!(!ready(&g, W, Gift::Swap));
        g.order = vec![0, 1, 2];
        reloaded(&mut g);
        g.take_control(1);
        g.take_control(1);
        land(&mut g, &h, last);
        assert!(ready(&g, W, Gift::Swap));
        // The third is none, not even for a gift that is new.
        let _more = lend(W, Cue::Twice, Gift::Spread);
        let i = slot(&g, W);
        g.units[i].condition.imprint = Default::default();
        land(&mut g, &h, halted(2, 0));
        assert!(!ready(&g, W, Gift::Swap));
    }
    let (mut g, h) = fight(&[SWORD]);
    let _worn = lend(C, Cue::Twice, Gift::Swap);
    land(&mut g, &h, halted(2, 0));
    g.round += 1;
    land(&mut g, &h, halted(2, 0));
    assert!(!ready(&g, C, Gift::Swap), "a new round counts anew");
}

#[test]
fn a_won_diversion_is_a_deed_for_whoever_did_it() {
    let (mut won, mut lost) = (0, 0);
    for seed in 1..60 {
        for who in [C, W] {
            let (mut g, h) = fight(&[SWORD]);
            let _worn = lend(who, Cue::Ruse, Gift::Swap);
            if who == W {
                g.take_control(1);
                g.order = vec![0, 1, 2];
            }
            g.rng = seed;
            let round = g.round;
            g.declare(&h, Plan::Feint);
            let fooled = g.units[2].condition.distracted > round;
            assert_eq!(ready(&g, who, Gift::Swap), fooled, "{seed} {who:?}");
            *if fooled { &mut won } else { &mut lost } += 1;
        }
    }
    assert!(won > 5 && lost > 5, "{won} {lost}");
}

#[test]
fn a_deed_fires_one_gift_and_keeps_to_the_budget() {
    let (mut g, _) = fight(&[SWORD]);
    let _a = lend(C, Cue::Wait, Gift::Swap);
    let _b = lend(C, Cue::Wait, Gift::Taunt);
    g.deed(0, Cue::Ruse, Some(2));
    assert!(kept(&g, C, Gift::Swap) && kept(&g, C, Gift::Taunt));
    g.deed(0, Cue::Wait, Some(2));
    let fired = |g: &Gate| {
        usize::from(ready(g, C, Gift::Swap))
            + usize::from(g.units[2].condition.marks.rival.is_some())
    };
    assert_eq!(fired(&g), 1);
    g.deed(0, Cue::Wait, Some(2));
    assert_eq!(fired(&g), 1, "one gift in a round");
    g.round += 1;
    g.deed(0, Cue::Wait, Some(2));
    assert_eq!(fired(&g), 2);
    // Without a foe only a gift that needs none can come.
    let (mut g, _) = fight(&[SWORD]);
    g.deed(0, Cue::Wait, None);
    assert!(ready(&g, C, Gift::Swap));
}

#[test]
fn a_delay_answers_only_when_it_happens() {
    let (mut g, _) = fight(&[SWORD, SWORD]);
    let _worn = lend(C, Cue::Wait, Gift::Swap);
    g.delay_after(0);
    assert!(!ready(&g, C, Gift::Swap));
    g.delay();
    assert!(ready(&g, C, Gift::Swap));
    let (mut g, _) = fight(&[SWORD, SWORD]);
    g.turn = 3;
    g.order = vec![1, 2, 3, 0];
    g.delay();
    assert!(!ready(&g, C, Gift::Swap), "nobody is left to wait for");
    // The nearest foe is the one a delay means.
    let (mut g, _) = fight(&[SWORD, SWORD]);
    let _dare = lend(W, Cue::Wait, Gift::Taunt);
    g.take_control(1);
    g.order = vec![0, 1, 2, 3];
    assert_eq!(g.nearest_foe(0), Some(3));
    g.delay_after(1);
    assert_eq!(g.units[3].condition.marks.rival, Some(W));
}

#[test]
fn turn_its_head_opens_the_back_until_its_own_turn() {
    let mut whole = 0;
    'seed: for seed in 1..13 {
        let (mut g, h) = fight(&[SWORD]);
        let _worn = lend(C, Cue::Touch, Gift::Face);
        g.units[1].at = [90., 0., 0.];
        g.units[2].condition.facing = [1., 0.];
        g.units[1].score = 19;
        assert_eq!(g.open_side(1, 2), 0);
        land(&mut g, &h, blow(0, 2));
        assert!(logged(&g, "faces Christof until its next turn"));
        assert_eq!(g.open_side(1, 2), 2);
        assert!(g.units[2].condition.imprint.has(Gift::Face));
        g.finish(&h);
        until(&mut g, &h, |g| {
            g.phase == Phase::Player && g.called(HERO) == W
        });
        reloaded(&mut g);
        g.rng = seed;
        // Blows from behind do not turn it round again.
        for _ in 0..3 {
            g.units[HERO].acted = false;
            g.phase = Phase::Player;
            g.target = Some(2);
            g.attack(&h, Attack::Strike);
            for _ in 0..80 {
                if !g.units[2].alive() {
                    continue 'seed;
                }
                if g.phase != Phase::Resolve || g.up_now(2) {
                    break;
                }
                assert_eq!(g.units[2].condition.marks.gaze, Some(C));
                assert_eq!(g.open_side(slot(&g, W), 2), 2);
                g.advance(&h, 200);
            }
            if g.phase != Phase::Player || g.called(HERO) != W {
                break;
            }
            if g.units[2].f.health().saturating_sub(g.units[2].f.wounds) <= 3 {
                break;
            }
        }
        until(&mut g, &h, |g| g.units[2].acted || g.up_now(2));
        assert_eq!(g.units[2].condition.marks.gaze, None);
        assert!(!g.units[2].condition.imprint.has(Gift::Face));
        whole += 1;
    }
    assert!(whole > 0);
}

#[test]
fn turn_its_head_stays_in_the_piece_when_it_helps_nobody() {
    let spent = |f: fn(&mut Gate)| {
        let (mut g, h) = fight(&[SWORD]);
        let _worn = lend(C, Cue::Touch, Gift::Face);
        f(&mut g);
        land(&mut g, &h, blow(0, 2));
        assert_eq!(kept(&g, C, Gift::Face), !logged(&g, "faces Christof"));
        !kept(&g, C, Gift::Face)
    };
    assert!(spent(|_| ()));
    assert!(!spent(|g| g.rules_mut(1).grip = hold(2, true, HERO)));
    assert!(!spent(|g| g.units[2].condition.marks.gaze = Some(C)));
    // The foe turns back before the friend can use it.
    assert!(!spent(|g| g.order = vec![0, 2, 1]));
    assert!(!spent(|g| g.units[1].acted = true));
    assert!(!spent(|g| g.units[1].f.wounds = g.units[1].f.health()));
    // After its own turn there is a whole round to come.
    assert!(spent(|g| {
        g.order = vec![2, 0, 1];
        (g.turn, g.units[2].acted, g.units[1].acted) = (1, true, true);
    }));
}

#[test]
fn a_foe_that_dies_or_leaves_drops_what_lay_on_it() {
    let leave: [fn(&mut Unit); 3] = [
        |u| u.f.wounds = u.f.health(),
        |u| {
            u.f.wounds = u.f.health();
            u.condition.nerve.gone = Some(nerve::Way::Run);
        },
        |u| {
            u.f.wounds = u.f.health();
            u.condition.nerve.gone = Some(nerve::Way::Yield);
        },
    ];
    for f in leave {
        let (mut g, h) = fight(&[SWORD, SWORD]);
        let _worn = lend(C, Cue::Touch, Gift::Face);
        let _more = lend(W, Cue::Touch, Gift::Taunt);
        land(&mut g, &h, blow(0, 2));
        land(&mut g, &h, blow(1, 2));
        g.units[1].acted = false;
        let m = &g.units[2].condition.marks;
        assert_eq!((m.gaze, m.rival), (Some(C), Some(W)));
        f(&mut g.units[2]);
        g.hold_gazes(&h);
        let c = &g.units[2].condition;
        assert_eq!((c.marks.gaze, c.marks.rival), (None, None));
        assert!(!c.imprint.has(Gift::Face) && !c.imprint.has(Gift::Taunt));
        // Up again it owes nobody anything, and the fight goes on.
        g.units[2].f.wounds = 0;
        g.units[2].condition.nerve.gone = None;
        g.units[2].condition.quarry = None;
        assert!(!g.answering(2));
        g.finish(&h);
        until(&mut g, &h, |g| g.round > 2);
    }
}

#[test]
fn call_the_next_brings_one_ally_forward_for_one_round() {
    let (mut g, h) = late_ally();
    let _worn = lend(C, Cue::Touch, Gift::Relay);
    land(&mut g, &h, blow(0, 2));
    assert_eq!(g.order, vec![0, 1, 2, 3]);
    assert!(logged(&g, "Wilhem acts next"));
    assert!(!kept(&g, C, Gift::Relay));
    g.finish(&h);
    until(&mut g, &h, |g| {
        g.phase == Phase::Player && g.called(HERO) == W
    });
    assert!(!g.units[2].acted && !g.units[3].acted);
    reloaded(&mut g);
    g.end_turn();
    // He had his turn. The rest of the round belongs to the foes.
    let (at, ends) = (g.round, std::cell::Cell::new(0));
    until(&mut g, &h, |g| {
        ends.set(ends.get() + u32::from(g.phase == Phase::Player && g.round == at));
        g.round > at
    });
    assert_eq!(ends.get(), 0);
    // The next round goes by initiative again.
    let scores: Vec<_> = g.order.iter().map(|&i| g.units[i].score).collect();
    assert!(scores.is_sorted_by(|a, b| a >= b), "{scores:?}");
    assert!(!g.called_up(slot(&g, W)));
}

#[test]
fn call_the_next_is_kept_when_it_would_change_nothing() {
    let spent = |f: fn(&mut Gate)| {
        let (mut g, h) = late_ally();
        let _worn = lend(C, Cue::Touch, Gift::Relay);
        f(&mut g);
        let old = g.order.clone();
        land(&mut g, &h, blow(0, 2));
        assert_eq!(g.order != old, !kept(&g, C, Gift::Relay));
        !kept(&g, C, Gift::Relay)
    };
    assert!(spent(|_| ()));
    assert!(!spent(|g| g.order = vec![0, 1, 2, 3]));
    assert!(!spent(|g| g.units[1].acted = true));
    assert!(!spent(|g| g.units[1].f.wounds = g.units[1].f.health()));
    assert!(!spent(|g| {
        g.units[2].acted = true;
        g.units[3].acted = true;
    }));
    // The ally already had his turn and only a bought one is left.
    assert!(!spent(|g| g.units[1].condition.powers.late = true));
    // A strike out of turn hands nothing on.
    assert!(!spent(|g| g.rules.interrupt = true));
}

#[test]
fn call_the_next_breaks_a_tie_and_waits_for_the_same_moment() {
    // Wilhem shares his moment with the second foe.
    let (mut g, h) = late_ally();
    let _worn = lend(C, Cue::Touch, Gift::Relay);
    (g.units[1].score, g.units[1].rating) = (g.units[3].score, g.units[3].rating);
    assert!(g.tied(2, 3));
    land(&mut g, &h, blow(0, 2));
    assert_eq!(g.order, vec![0, 1, 2, 3]);
    assert!((0..3).all(|n| !g.tied(n, n + 1)));
    g.finish(&h);
    until(&mut g, &h, |g| g.round > 2);
    // Christof shares his with the first foe. Both of them come first.
    let (mut g, h) = late_ally();
    (g.units[0].score, g.units[0].rating) = (g.units[2].score, g.units[2].rating);
    assert!(g.tied(0, 1));
    g.rules.effects.push(blow(0, 2));
    g.units[0].acted = true;
    g.finish(&h);
    until(&mut g, &h, |g| {
        g.phase == Phase::Player && g.called(HERO) == W
    });
    assert!(g.units[2].acted && !g.units[3].acted);
    until(&mut g, &h, |g| g.round > 2);
}

#[test]
fn call_the_next_in_the_free_strike_of_an_ambush_and_with_a_second_action() {
    let (mut g, h) = late_ally();
    let _worn = lend(C, Cue::Touch, Gift::Relay);
    g.rules.surprise = Some((2, true));
    g.order = vec![0, 0, 2, 3, 1];
    land(&mut g, &h, blow(0, 2));
    assert_eq!(g.order, vec![0, 1, 0, 2, 3]);
    g.finish(&h);
    until(&mut g, &h, |g| {
        g.phase == Phase::Player && g.called(HERO) == W
    });
    reloaded(&mut g);
    // The ambusher still has his own turn after that.
    g.end_turn();
    until(&mut g, &h, |g| g.phase == Phase::Player || g.round > 2);
    assert_eq!((g.round, g.called(HERO)), (2, C));
    until(&mut g, &h, |g| g.round > 2);
    // Everybody acted and Christof bought a second one.
    let (mut g, h) = late_ally();
    for u in &mut g.units {
        u.acted = true;
    }
    g.units[0].condition.powers.late = true;
    land(&mut g, &h, blow(0, 2));
    assert_eq!(g.order, vec![0, 2, 3, 1]);
    assert!(kept(&g, C, Gift::Relay));
}

#[test]
fn a_companion_calls_the_other_hero() {
    let (mut g, h) = fight(&[SWORD]);
    let _worn = lend(W, Cue::Touch, Gift::Relay);
    g.take_control(1);
    // Wilhem is up, then the foe, then Christof.
    g.order = vec![0, 2, 1];
    g.units[1].score = 5;
    land(&mut g, &h, blow(0, 2));
    assert_eq!(g.order, vec![0, 1, 2]);
    assert!(logged(&g, "Christof acts next"));
    g.finish(&h);
    until(&mut g, &h, |g| {
        g.phase == Phase::Player && g.called(HERO) == C
    });
    assert!(!g.units[2].acted);
}

/// The foe dares not choose anybody else, whatever its whims are.
#[test]
fn a_challenged_foe_goes_for_the_wearer_on_its_next_turn() {
    for who in [C, W] {
        for (seed, late) in (1..13).flat_map(|s| [(s, false), (s, true)]) {
            let (mut g, h) = fight(&[SWORD]);
            let other = if who == C { W } else { C };
            let _worn = lend(who, Cue::Touch, Gift::Taunt);
            g.wits = wits::Wits::from_dice(seed);
            let i = slot(&g, who);
            // Struck back in its own turn it has to wait for the next round.
            if late {
                g.units[0].acted = true;
                g.units[1].acted = true;
                g.turn = 2;
                g.phase = Phase::Enemy;
                g.take_control(i);
                g.units[2].acted = true;
                land(&mut g, &h, answer(2, 0));
            } else {
                g.order = if i == 0 { vec![0, 1, 2] } else { vec![1, 0, 2] };
                g.turn = 0;
                land(&mut g, &h, blow(i, 2));
            }
            assert!(logged(
                &g,
                &format!("goes for {} on its next turn", who.name())
            ));
            g.units[2].condition.grudge = Some(other);
            g.choices.drain();
            let round = 2 + u32::from(late);
            until(&mut g, &h, |g| {
                g.round > round || g.round == round && g.answering(2)
            });
            assert!(g.answering(2), "{who:?} {seed} {late}");
            until(&mut g, &h, |g| g.units[2].acted || !g.units[2].alive());
            assert_eq!(goal(&mut g), Pick::Hero(who).why(Why::Dared));
            assert_eq!(g.units[2].condition.marks.rival, None);
            until(&mut g, &h, |g| !g.answering(2));
        }
    }
}

#[test]
fn a_challenge_waits_in_a_save_and_holds_for_one_turn() {
    let (mut g, h) = fight(&[SWORD]);
    let _worn = lend(C, Cue::Wait, Gift::Taunt);
    // Whoever waits still has his action for a defence.
    g.delay();
    until(&mut g, &h, |g| {
        g.phase == Phase::Player && g.called(HERO) == W
    });
    reloaded(&mut g);
    assert_eq!(g.units[2].condition.marks.rival, Some(C));
    g.end_turn();
    until(&mut g, &h, |g| g.phase == Phase::React || g.units[2].acted);
    assert_eq!(g.phase, Phase::React);
    assert_eq!(g.called(HERO), C);
    reloaded(&mut g);
    until(&mut g, &h, |g| g.round > 2);
    assert!(!g.answering(2));
    assert_eq!(g.units[2].condition.marks.rival, None);
}

#[test]
fn a_challenge_out_of_reach_is_not_made_or_ends_with_a_word() {
    let (mut g, h) = fight(&[SWORD]);
    let _worn = lend(C, Cue::Touch, Gift::Taunt);
    send_off(&mut g, 0);
    land(&mut g, &h, blow(0, 2));
    assert!(kept(&g, C, Gift::Taunt));
    let (mut g, h) = fight(&[SWORD]);
    land(&mut g, &h, blow(0, 2));
    assert!(!kept(&g, C, Gift::Taunt));
    send_off(&mut g, 0);
    g.finish(&h);
    until(&mut g, &h, |g| g.units[2].acted);
    assert!(logged(&g, "cannot reach Christof. The challenge is over."));
    assert_eq!(goal(&mut g).pick, Pick::Hero(W));
    until(&mut g, &h, |g| g.round > 3);
}

#[test]
fn a_bound_foe_is_not_challenged_and_the_first_challenge_holds() {
    let spent = |f: fn(&mut Gate)| {
        let (mut g, h) = fight(&[SWORD]);
        let _worn = lend(C, Cue::Touch, Gift::Taunt);
        f(&mut g);
        land(&mut g, &h, blow(0, 2));
        assert_eq!(kept(&g, C, Gift::Taunt), !logged(&g, "goes for Christof"));
        !kept(&g, C, Gift::Taunt)
    };
    assert!(spent(|_| ()));
    assert!(!spent(|g| g.rules_mut(0).grip = hold(2, true, HERO)));
    assert!(!spent(|g| g.units[2].wild_mut().rage = 2));
    assert!(!spent(|g| {
        let omen = serde_json::json!({"omen": "Word", "round": 2, "at": [0., 0., 0.],
            "to": [0., 0., 0.], "wounds": 0});
        g.units[2].condition.boss.portent = Some(serde_json::from_value(omen).unwrap());
    }));
    assert!(!spent(|g| g.units[2].condition.marks.rival = Some(W)));
    assert!(!spent(|g| g.units[1].f.wounds = g.units[1].f.health()));
    // One blow over two foes challenges one of them.
    let (mut g, h) = fight(&[SWORD, SWORD]);
    let _worn = lend(C, Cue::Touch, Gift::Taunt);
    g.rules.effects.extend([blow(0, 2), blow(0, 3)]);
    g.apply_effects(&h);
    let dared = (2..4).filter(|&t| g.units[t].condition.marks.rival.is_some());
    assert_eq!(dared.count(), 1);
}

#[test]
fn a_dazed_foe_keeps_the_challenge_for_its_next_free_turn() {
    let (mut g, h) = fight(&[SWORD]);
    let _worn = lend(C, Cue::Touch, Gift::Taunt);
    land(&mut g, &h, blow(0, 2));
    (g.units[2].condition.dazed, g.units[2].acted) = (2, true);
    g.finish(&h);
    until(&mut g, &h, |g| g.round == 3);
    assert_eq!(g.units[2].condition.marks.rival, Some(C));
    until(&mut g, &h, |g| g.answering(2));
    until(&mut g, &h, |g| g.units[2].acted);
    assert_eq!(goal(&mut g), Pick::Hero(C).why(Why::Dared));
}

#[test]
fn foes_look_past_a_hero_who_slipped_away() {
    for who in [C, W] {
        let other = if who == C { W } else { C };
        for seed in 1..13 {
            let (mut g, h) = fight(&[SWORD]);
            let _worn = lend(who, Cue::Touch, Gift::Fade);
            g.wits = wits::Wits::from_dice(seed);
            let i = slot(&g, who);
            g.order = if i == 0 { vec![0, 1, 2] } else { vec![1, 0, 2] };
            land(&mut g, &h, blow(i, 2));
            assert!(ready(&g, who, Gift::Fade));
            g.units[2].condition.grudge = Some(who);
            g.choices.drain();
            until(&mut g, &h, |g| g.units[2].acted);
            assert_eq!(goal(&mut g).pick, Pick::Hero(other), "{who:?} {seed}");
            // It ends when his next turn starts.
            assert!(ready(&g, who, Gift::Fade));
            until(&mut g, &h, |g| {
                g.round > 2 && g.phase == Phase::Player && g.called(HERO) == who
            });
            assert!(!ready(&g, who, Gift::Fade));
        }
    }
}

#[test]
fn somebody_is_attacked_when_everybody_or_the_only_one_in_reach_slipped_away() {
    for far in [false, true] {
        let (mut g, h) = fight(&[SWORD]);
        let _a = lend(C, Cue::Touch, Gift::Fade);
        let _b = lend(W, Cue::Touch, Gift::Fade);
        land(&mut g, &h, blow(0, 2));
        if far {
            send_off(&mut g, 1);
        } else {
            land(&mut g, &h, blow(1, 2));
            assert!(ready(&g, W, Gift::Fade));
        }
        assert!(ready(&g, C, Gift::Fade));
        g.units[1].acted = true;
        g.finish(&h);
        until(&mut g, &h, |g| g.units[2].acted);
        let picked = goal(&mut g).pick;
        assert!(!far || picked == Pick::Hero(C), "{picked:?}");
        let turns = g.history.iter().filter(|x| x.contains("cannot reach"));
        assert_eq!(turns.count(), 0);
        until(&mut g, &h, |g| g.round > 3);
    }
}

#[test]
fn slip_away_stays_in_the_piece_when_no_foe_could_notice() {
    let spent = |f: fn(&mut Gate)| {
        let (mut g, h) = fight(&[SWORD]);
        let _worn = lend(C, Cue::Touch, Gift::Fade);
        f(&mut g);
        land(&mut g, &h, blow(0, 2));
        !kept(&g, C, Gift::Fade)
    };
    assert!(spent(|_| ()));
    assert!(!spent(|g| g.units[1].f.wounds = g.units[1].f.health()));
    assert!(!spent(|g| {
        g.rules.surprise = Some((2, true));
        g.order = vec![0, 0, 1, 2];
    }));
}

#[test]
fn a_challenge_beats_slipping_away() {
    let (mut g, h) = fight(&[SWORD]);
    let _a = lend(C, Cue::Touch, Gift::Taunt);
    let _b = lend(C, Cue::Second, Gift::Fade);
    land(&mut g, &h, blow(0, 2));
    g.units[0].condition.imprint.keep(Gift::Fade);
    g.finish(&h);
    until(&mut g, &h, |g| g.units[2].acted);
    assert_eq!(goal(&mut g), Pick::Hero(C).why(Why::Dared));
}

#[test]
fn contagion_passes_on_what_the_other_foe_lacks() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    let _worn = lend(C, Cue::Touch, Gift::Spread);
    g.units[2].condition.hobbled = true;
    g.units[2].condition.distract(1);
    // The stumble comes from this very blow.
    let mut e = blow(0, 2);
    e.s.defense.botch = true;
    land(&mut g, &h, e);
    let (from, to) = (&g.units[2].condition, &g.units[3].condition);
    assert!(to.stumble && to.hobbled && to.distracted_in(2) && !to.distracted_in(3));
    assert!(from.stumble && from.hobbled && from.distracted_in(2));
    assert!(!g.units[3].acted && to.dazed == 0);
    assert!(logged(&g, "also takes stumble, half speed, distraction"));
}

#[test]
fn contagion_stays_in_the_piece_without_anything_or_anybody_to_pass_it_to() {
    let spent = |f: fn(&mut Gate)| {
        let (mut g, h) = fight(&[SWORD, SWORD]);
        let _worn = lend(C, Cue::Touch, Gift::Spread);
        g.units[2].condition.stumble = true;
        f(&mut g);
        land(&mut g, &h, blow(0, 2));
        assert_eq!(kept(&g, C, Gift::Spread), !logged(&g, "also takes stumble"));
        !kept(&g, C, Gift::Spread)
    };
    assert!(spent(|_| ()));
    assert!(!spent(|g| g.units[2].condition.stumble = false));
    assert!(!spent(|g| g.units[3].condition.stumble = true));
    assert!(spent(|g| g.units[3].at[1] = 3. * METRE));
    assert!(!spent(|g| g.units[3].at[1] = 3.1 * METRE));
    assert!(!spent(|g| g.units[3].f.wounds = g.units[3].f.health()));
}

#[test]
fn quick_hands_pays_for_one_change_of_weapon() {
    let (mut g, h) = fight(&[SWORD]);
    let bag = g.kit_bag_mut(0);
    bag.add(Item::Bow, 1);
    if bag.get(Slot::Ranged).is_none() {
        bag.equip(Item::Bow);
    }
    bag.ranged = false;
    g.refit(&h, 0);
    let _worn = lend(C, Cue::Wait, Gift::Swap);
    g.deed(0, Cue::Wait, None);
    assert!(g.free_swap(Plan::Swap) && !g.free_swap(Plan::Feint));
    assert!(g.plan_odds(Plan::Swap).contains("Free"));
    reloaded(&mut g);
    // What a wolf may not do costs nothing either.
    g.units[0].wild_mut().wolf = true;
    assert!(!g.can_plan(Plan::Swap));
    g.declare(&h, Plan::Swap);
    assert!(ready(&g, C, Gift::Swap));
    g.units[0].wild_mut().wolf = false;
    assert!(g.can_plan(Plan::Swap), "{}", g.plan_reason(Plan::Swap));
    g.declare(&h, Plan::Swap);
    assert!(g.campaign.bag.ranged && !g.units[0].acted);
    assert_eq!(g.phase, Phase::Player);
    assert!(g.action_free());
    assert!(!ready(&g, C, Gift::Swap) && !g.free_swap(Plan::Swap));
    assert!(!g.plan_odds(Plan::Swap).contains("Free"));
    // The second one costs the turn as ever, and the gift is spent for good.
    g.round += 1;
    g.deed(0, Cue::Wait, None);
    assert!(!ready(&g, C, Gift::Swap));
    g.declare(&h, Plan::Sheathe);
    assert!(g.units[slot(&g, C)].acted);
}

#[test]
fn quick_hands_needs_a_weapon_and_ends_with_the_fight() {
    let (mut g, h) = fight(&[SWORD]);
    let _worn = lend(W, Cue::Wait, Gift::Swap);
    let bag = g.kit_bag_mut(1);
    bag.clear_slot(Slot::Main);
    bag.clear_slot(Slot::Ranged);
    g.deed(1, Cue::Wait, None);
    assert!(!ready(&g, W, Gift::Swap) && kept(&g, W, Gift::Swap));
    let (mut g, _) = fight(&[SWORD]);
    g.deed(1, Cue::Wait, None);
    assert!(ready(&g, W, Gift::Swap));
    // Control goes to him and the gift goes with him.
    assert!(!g.free_swap(Plan::Swap));
    g.take_control(1);
    g.order = vec![0, 1, 2];
    assert!(g.free_swap(Plan::Swap));
    reloaded(&mut g);
    g.units[2].f.wounds = g.units[2].f.health();
    g.units[0].acted = true;
    g.finish(&h);
    until(&mut g, &h, |g| g.phase == Phase::Explore);
    assert!(!ready(&g, W, Gift::Swap));
}

#[test]
fn nothing_is_written_down_for_a_party_without_such_gear() {
    let (mut g, h) = fight(&[SWORD]);
    for e in [blow(1, 2), answer(2, 0), halted(2, 0), blow(0, 2)] {
        land(&mut g, &h, e);
    }
    g.finish(&h);
    until(&mut g, &h, |g| g.phase == Phase::Player);
    assert!(g.units.iter().all(|u| u.condition.marks.empty()));
    let saved = String::from_utf8(g.turn_snapshot().unwrap()).unwrap();
    assert!(!saved.contains("\"marks\"") && !saved.contains("\"reeled\""));
}

#[test]
fn a_save_takes_no_marks_that_play_cannot_make() {
    let (mut g, _) = fight(&[SWORD]);
    let ok = |g: &Gate| g.turn_snapshot().is_ok_and(|s| holds(&s));
    let marks = |f: fn(&mut Marks)| {
        let mut m = Marks::default();
        f(&mut m);
        m
    };
    for (i, m, fine) in [
        (0, marks(|m| (m.round, m.stopped) = (2, 2)), true),
        (0, marks(|m| m.forward = 2), true),
        (0, marks(|m| m.forward = 3), false),
        (0, marks(|m| m.gaze = Some(C)), false),
        (2, marks(|m| (m.round, m.hitters) = (2, vec![C, W])), true),
        (2, marks(|m| (m.round, m.hitters) = (2, vec![C, C])), false),
        (2, marks(|m| (m.round, m.hitters) = (3, vec![C])), false),
        (2, marks(|m| (m.gaze, m.rival) = (Some(C), Some(W))), true),
        (2, marks(|m| m.forward = 1), false),
        (2, marks(|m| (m.round, m.stopped) = (2, 1)), false),
    ] {
        g.units[i].condition.marks = m.clone();
        assert_eq!(ok(&g), fine, "{i} {m:?}");
        g.units[i].condition.marks = Marks::default();
    }
}
