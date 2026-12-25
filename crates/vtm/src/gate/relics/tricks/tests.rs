//! The three relics in play. What their words promise is what then happens.
use super::super::tests::{Script, Watch, fight, logged, probe, wear};
use super::*;
use Item::{Femur, GiantsBlood, Wraps};
use choice::tests::{hold, step, wall};
use resume::tests::reloaded;
use vtm_game::rpg::dark_ages::Damage;
mod blood;
mod bone;
mod wraps;

const SWORD: Kind = Kind::Resident(Resident::BoneSword);
const KICK: Plan = Plan::Single(Attack::Kick);
const SWEEP: Plan = Plan::Single(Attack::Sweep);
/// What a case does to the field before the blow.
type Change = fn(&mut Gate);

/// Every blow of the party lands and none of its foes. Nobody is hurt.
fn lands() -> Watch {
    probe(Script {
        strike: Some(|g, hit, s| {
            (s.connected, s.counter, s.lost) = (hit.who < g.team(), false, 0);
            (s.broken, s.dazed) = (false, false);
        }),
        ..Default::default()
    })
}
/// Every blow of the party kills and none of its foes lands.
fn kills() -> Watch {
    probe(Script {
        strike: Some(|g, hit, s| {
            let ours = hit.who < g.team();
            (s.connected, s.counter) = (ours, false);
            (s.lost, s.damage_type) = (if ours { 30 } else { 0 }, Damage::Lethal);
        }),
        ..Default::default()
    })
}
/// No blow gets through.
fn misses() -> Watch {
    probe(Script {
        strike: Some(|_, _, s| (s.connected, s.counter, s.lost) = (false, false, 0)),
        ..Default::default()
    })
}

/// The first foe stands before Christof, everybody else far away from them.
fn facing(foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = fight(foes);
    put(&mut g, 1, [-200., 250., 0.]);
    for i in 3..g.units.len() {
        put(&mut g, i, [60. * (i - 3) as f32, -250., 0.]);
    }
    (g, h)
}
fn put(g: &mut Gate, i: usize, at: Pos) {
    (g.units[i].cell, g.units[i].at) = g.map.locate(at);
    assert!(distance(g.units[i].at, at) < 1., "off the floor");
}

/// This hero stands before the first foe with these relics on, everybody else
/// far away, and has the turn.
fn hand_over(g: &mut Gate, h: &Handle, wearer: usize, items: &[Item]) {
    put(g, wearer, [0.; 3]);
    put(g, 1 - wearer, [-200., 250., 0.]);
    for &item in items {
        wear(g, h, wearer, item);
    }
    if wearer > 0 {
        g.units[HERO].acted = true;
        g.end_turn();
    }
    let him = [Person::Christof, Person::Wilhem][wearer];
    assert_eq!(g.hero().person, Some(him));
}
/// How much blood this hero has. Nothing at all makes him a mortal.
fn bled(g: &mut Gate, wearer: usize, pool: Option<u8>) {
    let vitae = if wearer == 0 {
        &mut g.campaign.journey.vitae
    } else {
        &mut g.campaign.party.others[0].vitality
    };
    match pool {
        None => *vitae = None,
        Some(n) => vitae.as_mut().unwrap().pool = n,
    }
}
/// Before the fight. The foe looks away.
fn unaware(g: &mut Gate, seed: u64) {
    (g.rng, g.wits) = (seed, wits::Wits::from_dice(seed));
    (g.round, g.phase) = (0, Phase::Explore);
    g.order.clear();
    for u in &mut g.units {
        u.engaged = false;
    }
    g.units[2].condition.facing = [1., 0.];
}

/// Lets a walk, a blow and its wounds run out, until somebody has to decide.
fn settle(g: &mut Gate, h: &Handle) {
    for _ in 0..600 {
        if g.phase != Phase::Resolve && g.pending.is_none() && g.walk.is_none() {
            return;
        }
        step(g, h);
    }
    panic!("the blow never ends, {:?}", g.phase);
}
/// Plays on until an extra strike is due or the round is over. Nobody in the
/// party does anything by himself.
fn to_the_strike(g: &mut Gate, h: &Handle) -> bool {
    let round = g.round;
    for _ in 0..2000 {
        if g.rules.extra.is_some() {
            return true;
        }
        if g.round != round || matches!(g.phase, Phase::Explore | Phase::Defeat) {
            return false;
        }
        if g.phase == Phase::Player {
            g.end_turn();
        } else {
            step(g, h);
        }
    }
    panic!("the round never ends, {:?}", g.phase);
}
/// Plays on to the next round.
fn rest(g: &mut Gate, h: &Handle) {
    while to_the_strike(g, h) {
        g.end_turn();
    }
}

/// Lets everybody else have his turn until the fight is over.
fn finish(g: &mut Gate, h: &Handle) {
    for _ in 0..2000 {
        if g.phase == Phase::Explore {
            return;
        }
        if g.phase == Phase::Player {
            g.end_turn();
        } else {
            step(g, h);
        }
    }
    panic!("the fight never ends, {:?}", g.phase);
}
/// Plays on until it is his turn.
fn turn_of(g: &mut Gate, h: &Handle, who: Person) {
    for _ in 0..4000 {
        let free = g.phase == Phase::Player && !g.hero().acted && g.rules.extra.is_none();
        if free && g.hero().person == Some(who) {
            return;
        }
        if g.phase == Phase::Player {
            g.end_turn();
        } else {
            step(g, h);
        }
    }
    panic!("his turn never comes, {:?}", g.phase);
}

/// All that a tooltip says about this command.
fn told(g: &Gate, p: Plan) -> String {
    g.hint(Action::Plan(p)).join(" ")
}
/// What the log says about this relic, the newest line of it.
fn line(g: &Gate, item: Item) -> Option<String> {
    let mark = format!("{} > ", item.name());
    let told = |l: &String| Some(l.split_once(&mark)?.1.to_string());
    g.history.iter().find_map(told)
}

fn number(text: &str) -> u32 {
    let end = text.find(|c: char| !c.is_ascii_digit());
    text[..end.unwrap_or(text.len())].parse().unwrap()
}
/// Dice and difficulty in the tooltip of an attack.
fn forecast(g: &Gate, k: Attack) -> (u32, u32) {
    let text = told(g, Plan::Single(k));
    let hard = text.split_once("Difficulty ").expect(&text).1;
    (number(&text), number(hard))
}
/// Dice and difficulty of the same attack in the log.
fn rolled(g: &Gate, k: Attack) -> (u32, u32) {
    let head = format!("   {}   ", Step::Attack(k, None).label());
    let row = g.history.iter().find(|l| l.contains(&head));
    let (_, row) = row.expect("no such attack").split_once(&head).unwrap();
    (number(row), number(row.split_once(" vs ").unwrap().1))
}
