//! The rules of the Heart Shield and the Ring of Manipulation, played through
//! the same commands and turns as in the game.
use super::super::tests::{Script, Watch, fight, logged, probe, wear};
use super::*;
use Item::*;
use resume::tests::reloaded;

mod ring;
mod shield;

const SWORD: Kind = Kind::Resident(Resident::BoneSword);
const BOW: Kind = Kind::Resident(Resident::BoneBow);
const CHRISTOF: Option<Person> = Some(Person::Christof);
const WILHEM: Option<Person> = Some(Person::Wilhem);
const PINK: Option<Person> = Some(Person::Pink);
const FULL: Plan = Plan::Guard(Defense::Parry(0));

/// Brings the fight, or one body in it, into some state.
type Set = fn(&mut Gate);
type SetUnit = fn(&mut Unit);

fn person(g: &Gate, i: usize) -> Option<Person> {
    g.units[i].person
}
/// Where this person stands now. Whoever is in control stands in slot 0.
fn slot(g: &Gate, p: Option<Person>) -> usize {
    (0..g.team()).find(|&i| person(g, i) == p).unwrap()
}
fn wounds(g: &Gate, p: Option<Person>) -> u8 {
    g.units[slot(g, p)].f.wounds
}
fn memory(g: &Gate, i: usize) -> &Memory {
    &g.units[i].condition.relics.ward
}

/// How many lines of the log say this.
fn count(g: &Gate, text: &str) -> usize {
    g.history.iter().filter(|x| x.contains(text)).count()
}

/// A sword for this hero. Wilhem's halberd needs both hands, and beside a
/// shield his bare ones would not reach far.
fn sword(g: &mut Gate, h: &Handle, i: usize) {
    let bag = g.kit_bag_mut(i);
    if !bag.worn(Sword) {
        bag.add(Sword, 1);
        assert!(bag.equip(Sword));
    }
    g.refit(h, i);
}

/// It is this person's turn.
fn up(g: &mut Gate, p: Option<Person>) {
    let i = slot(g, p);
    if i != HERO {
        g.take_control(i);
    }
    g.turn = g.order.iter().position(|&i| i == HERO).unwrap();
    g.open_turn(HERO);
    (g.phase, g.units[HERO].acted) = (Phase::Player, false);
}
/// A new round has drawn its own order. Heroes and foes stand as before again,
/// and no two of them act at the same moment.
fn in_line(g: &mut Gate) {
    g.order = (0..g.units.len()).collect();
    for (i, u) in g.units.iter_mut().enumerate() {
        u.score = 20 - i as i16;
    }
}
/// The hero in control does nothing with his turn.
fn pass(g: &mut Gate) {
    g.relic_pass();
    g.end_turn();
}
/// Lets a blow and its wounds run out, until somebody else is to act.
fn settle(g: &mut Gate, h: &Handle) {
    for _ in 0..60 {
        if !matches!(g.phase, Phase::Resolve) && g.pending.is_none() {
            return;
        }
        choice::tests::step(g, h);
    }
    panic!("the blow never ends, {:?}", g.phase);
}
/// The foe means to use this attack in its next turn.
fn means(g: &mut Gate, foe: usize, kind: Attack) {
    g.units[foe].condition.settled = Some((g.round, kind));
}
/// This foe has come up to that person and strikes, as in its own turn.
fn comes_at(g: &mut Gate, h: &Handle, foe: usize, meant: Option<Person>) {
    let i = slot(g, meant);
    if i != HERO {
        g.take_control(i);
    }
    g.turn = g.order.iter().position(|&i| i == foe).unwrap();
    g.open_turn(foe);
    g.phase = Phase::Enemy;
    g.enemy_attack(h);
}

/// This one does not get through, and no botched guard costs any armour.
fn miss(_: &Gate, _: &Impact, s: &mut Strike) {
    (s.connected, s.counter, s.lost) = (false, false, 0);
    (s.broken, s.dazed) = (false, false);
}
/// No blow gets through.
fn stopped() -> Watch {
    probe(Script {
        strike: Some(miss),
        ..Default::default()
    })
}
/// Every blow lands and costs one level.
fn landed() -> Watch {
    probe(Script {
        strike: Some(|_, _, s| {
            (s.connected, s.counter, s.lost) = (true, false, 1);
            (s.broken, s.dazed) = (false, false);
        }),
        ..Default::default()
    })
}

/// All that a tooltip says about this command.
fn told(g: &Gate, p: Plan) -> String {
    g.hint(Action::Plan(p)).join(" ")
}
/// The two entries that its short version has room for.
fn brief(g: &Gate, p: Plan) -> String {
    let mut tip = canvas::Tooltip {
        source: [0; 4],
        title: String::new(),
        lines: vec![],
        badge: None,
        accent: 0,
        more: None,
        peek: None,
    };
    g.finish_tip(Action::Plan(p), &mut tip, false);
    tip.lines.join(" ")
}

#[test]
fn names_read_like_a_sentence() {
    let line = |n: &[&str]| together(n);
    assert_eq!(line(&["Wilhem"]), "Wilhem");
    assert_eq!(line(&["Wilhem", "Serena"]), "Wilhem and Serena");
    assert_eq!(
        line(&["Wilhem", "Serena", "Erik"]),
        "Wilhem, Serena and Erik"
    );
}
