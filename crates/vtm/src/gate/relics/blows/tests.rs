//! The three finds and the five kinds of weapons, each with its limits.
use super::super::tests::{Script, Watch, fight, logged, probe};
use super::*;
use choice::tests::{hold, step, wall};
use nerve::tests::broken;
use resume::tests::reloaded;
mod finds;
mod play;
mod reach;
mod weapons;

const SWORD: Kind = Kind::Resident(Resident::BoneSword);
/// Somebody with a name, who never dies twice.
const NAMED: Kind = Kind::Captain;
/// This one rises again when he falls.
const ELDER: Kind = Kind::Resident(Resident::Underprince);
const LEG: Attack = Attack::Limb;

/// Christof, Wilhem and these foes with room to walk in.
fn hall(foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = fight(foes);
    g.map = nav::Map::rooms(&[(-1500., 1500., 800.)], &[]);
    (g, h)
}
/// The same with this in the hands or on the body of one of the two.
fn with(who: usize, item: Item, foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = hall(foes);
    arm(&mut g, &h, who, item);
    (g, h)
}
fn arm(g: &mut Gate, h: &Handle, i: usize, item: Item) {
    let bag = g.kit_bag_mut(i);
    // Wilhem brings a halberd of his own.
    if !bag.worn(item) {
        bag.add(item, 1);
        assert!(bag.equip(item), "{item:?}");
    }
    assert!(bag.worn(item) && bag.valid(), "{item:?}");
    g.refit(h, i);
}
/// Puts somebody so many metres in front of the first hero.
fn place(g: &mut Gate, i: usize, metres: f32) {
    g.units[i].at = [metres * METRE, 0., 0.];
}

fn land<const LOST: u8>(_: &Gate, _: &Impact, s: &mut Strike) {
    (s.connected, s.damage_type, s.lost) = (true, Damage::Lethal, LOST);
}
/// Every blow does this much damage from now on.
fn hits<const LOST: u8>() -> Watch {
    probe(Script {
        strike: Some(land::<LOST>),
        ..Default::default()
    })
}
fn effect(who: usize, to: usize, kind: Attack, lost: u8) -> tactics::Effect {
    tactics::Effect {
        reeled: false,
        follow: false,
        who,
        to,
        kind,
        s: Strike {
            connected: true,
            damage_type: Damage::Lethal,
            lost,
            ..Default::default()
        },
    }
}
/// This blow has landed and its wound counts now.
fn deal(g: &mut Gate, h: &Handle, who: usize, to: usize, kind: Attack, lost: u8) {
    g.rules.effects.push(effect(who, to, kind, lost));
    let phase = std::mem::replace(&mut g.phase, Phase::Resolve);
    g.finish(h);
    assert!(g.rules.effects.is_empty() && g.phase == Phase::Resolve);
    (g.phase, g.timer) = (phase, 0);
}

/// Lets walks, blows and wounds run out until somebody has to decide.
fn settle(g: &mut Gate, h: &Handle) {
    for _ in 0..400 {
        if g.walk.is_none() && g.phase != Phase::Resolve && g.pending.is_none() {
            return;
        }
        step(g, h);
    }
    panic!("it never ends, {:?} {:?}", g.phase, g.note);
}
/// His turn begins as in play, right after the other one's.
fn begin(g: &mut Gate, who: Person) {
    if g.units[HERO].person == Some(who) {
        g.take_control(1);
    }
    g.order.retain(|&i| i > 1);
    g.order.splice(0..0, [0, 1]);
    (g.turn, g.phase) = (0, Phase::Player);
    (g.units[0].acted, g.units[1].acted) = (false, false);
    g.end_turn();
    assert!(g.hero().person == Some(who) && g.phase == Phase::Player);
    g.target = Some(2);
}
/// Everybody has acted, so the round ends. In the next one it is the turn of
/// the same hero, wherever he stands in the line.
fn close(g: &mut Gate) {
    let (round, who) = (g.round, g.hero().person);
    for u in &mut g.units {
        u.acted = true;
    }
    g.turn = g.order.len();
    g.phase = Phase::Player;
    g.end_turn();
    assert_eq!(g.round, round + 1);
    if g.hero().person != who {
        g.take_control(1);
    }
    decide(g);
}
/// Now the hero in control has the turn.
fn decide(g: &mut Gate) {
    let turn = g.order.iter().position(|&i| i == HERO).unwrap();
    (g.turn, g.phase, g.timer) = (turn, Phase::Player, 0);
}
/// What everybody remembers may stand in a save. Those with a name do not live
/// in the room of these tests, so there is nothing to load them into.
fn sound(g: &Gate) -> bool {
    let ok = |(i, u): (usize, &Unit)| u.condition.relics.valid(g.round, i < g.team());
    g.units.iter().enumerate().all(ok)
}
/// The hero in control walks to this place and stands again.
fn walk(g: &mut Gate, h: &Handle, to: Pos) {
    g.walk_to(h, HERO, to, Goal::Ground);
    settle(g, h);
}
/// This foe's turn, spent on a walk of so many metres straight away.
fn stroll(g: &mut Gate, h: &Handle, foe: usize, metres: f32, goal: Goal) {
    g.turn = g.order.iter().position(|&i| i == foe).unwrap();
    g.phase = Phase::Enemy;
    g.remaining = 20. * METRE;
    let [x, y, z] = g.units[foe].at;
    g.walk_to(h, foe, [x + metres * METRE, y, z], goal);
    for _ in 0..200 {
        if g.walk.is_none() {
            return;
        }
        step(g, h);
    }
    panic!("the walk never ends");
}

fn words(g: &Gate, k: Attack, to: usize) -> Vec<String> {
    g.relic_words(Plan::Single(k), Some(to))
}
fn memory(g: &Gate, i: usize) -> &Memory {
    &g.units[i].condition.relics.blows
}
/// Levels of health this one has lost.
fn hurt(g: &Gate, i: usize) -> u8 {
    g.units[i].f.wounds
}
/// So many levels are left.
fn weaken(g: &mut Gate, i: usize, left: u8) {
    let f = &mut g.units[i].f;
    f.wounds = f.health() - left;
}
/// No wound of this one is ever soaked.
fn bare(g: &mut Gate, i: usize) {
    let f = &mut g.units[i].f;
    (f.stamina, f.fortitude, f.armor, f.innate_soak) = (0, 0, 0, 0);
}
/// Everything that would show if a rule were at work for the wrong one.
fn trace_of(g: &Gate) -> (u64, Vec<String>, Vec<(Pos, u8, bool)>) {
    let body = |u: &Unit| (u.at, u.f.wounds, u.acted);
    (g.rng, g.history.clone(), g.units.iter().map(body).collect())
}

#[test]
fn a_party_without_any_of_this_remembers_nothing() {
    let (mut g, h) = hall(&[SWORD, SWORD]);
    place(&mut g, 2, 6.);
    let _blow = hits::<1>();
    begin(&mut g, Person::Christof);
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    close(&mut g);
    assert!(g.units.iter().all(|u| u.condition.relics.blows.empty()));
    let text = String::from_utf8(g.turn_snapshot().unwrap()).unwrap();
    assert!(!text.contains("\"blows\":"));
    for k in [Attack::Strike, Attack::Great, Attack::Head, LEG] {
        assert!(words(&g, k, 2).is_empty(), "{k:?}");
    }
    assert!(g.relic_words(Plan::Delay, None).is_empty());
}

#[test]
fn a_record_that_no_fight_could_leave_is_refused() {
    let (me, him) = (Person::Christof, Person::Wilhem);
    let hero = Memory {
        far: vec![2, 4],
        charged: 3,
        freed: vec![him, me],
        ..Default::default()
    };
    let foe = Memory {
        cut: Some((2, him)),
        slowed: 3,
        ..Default::default()
    };
    assert!(hero.valid(3, true) && !hero.valid(3, false) && !hero.valid(2, true));
    assert!(foe.valid(3, false) && !foe.valid(3, true) && !foe.valid(2, false));
    let wrong: [fn(&mut Memory); 3] = [
        |m| m.far = vec![4, 2],
        |m| m.far = vec![2, 2],
        |m| m.freed.push(Person::Wilhem),
    ];
    for (n, change) in wrong.into_iter().enumerate() {
        let mut m = hero.clone();
        change(&mut m);
        assert!(!m.valid(3, true), "{n}");
    }
    // The mark is of this round or of the last one.
    for (n, good) in [(0, false), (1, false), (2, true), (3, true), (4, false)] {
        let m = Memory {
            cut: Some((n, me)),
            ..Default::default()
        };
        assert_eq!(m.valid(3, false), good, "{n}");
    }
}
