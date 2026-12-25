//! Each rule once as it is meant, once at its limit, and where it could go
//! wrong.
use super::*;
use crate::gate::choice::tests::{hold, read, wall};
use crate::gate::relics::tests::{Script, Watch, fight, logged, probe};
use crate::gate::resume::tests::reloaded;
use choice::Ask;
use vtm_game::rpg::dark_ages::Damage;
mod fights;
mod guards;
mod plans;
mod waiting;

const SWORD: Kind = Kind::Resident(Resident::BoneSword);

/// Puts a ring on somebody or a weapon in his hand, new and without a stone.
fn arm(g: &mut Gate, h: &Handle, i: usize, item: Item) {
    let bag = g.kit_bag_mut(i);
    bag.add(item, 1);
    if !bag.worn(item) {
        assert!(bag.equip(item), "{item:?}");
    }
    assert!(bag.worn(item) && bag.valid(), "{item:?}");
    g.refit(h, i);
}
/// The seal, a drawn bow and three arrows.
fn archer(g: &mut Gate, h: &Handle, i: usize) {
    arm(g, h, i, Item::Yew);
    arm(g, h, i, Item::Bow);
    let bag = g.kit_bag_mut(i);
    let has = bag.count(Item::Arrow);
    (0..has).for_each(|_| assert!(bag.take(Item::Arrow)));
    bag.add(Item::Arrow, 3);
    (bag.ranged, bag.sheathed) = (true, false);
    g.refit(h, i);
}

/// Where this person stands in the list. Whoever is in control comes first.
fn find(g: &Gate, p: Person) -> usize {
    let team = 0..g.team();
    team.into_iter()
        .find(|&i| g.units[i].person == Some(p))
        .unwrap()
}
fn body(g: &Gate, p: Person) -> &Unit {
    &g.units[find(g, p)]
}
/// The foe that is due wants this person.
fn wants(g: &mut Gate, p: Person) {
    let i = find(g, p);
    g.take_control(i);
}

/// Plays on until somebody has to decide something or the fight is over.
fn run(g: &mut Gate, h: &Handle) {
    until(g, h, |g| {
        matches!(
            g.phase,
            Phase::Player | Phase::React | Phase::Explore | Phase::Defeat
        )
    });
}
/// Plays on until this is so. Nobody ever waits for good.
fn until(g: &mut Gate, h: &Handle, done: impl Fn(&Gate) -> bool) {
    for _ in 0..400 {
        if done(g) {
            return;
        }
        crate::gate::choice::tests::step(g, h);
    }
    panic!("{:?} {:#?}", g.phase, g.history);
}
/// The first foe goes for the hero in control, who may still defend.
fn attacked(g: &mut Gate, h: &Handle) {
    g.order.retain(|&i| i != 2);
    g.order.insert(0, 2);
    (g.turn, g.phase, g.timer) = (0, Phase::Enemy, 1);
    run(g, h);
    assert_eq!((g.phase, g.current()), (Phase::React, 2));
}

/// How often the log says so.
fn lines(g: &Gate, text: &str) -> usize {
    g.history.iter().filter(|x| x.contains(text)).count()
}
/// Who struck at whom since the last look. Whoever is in control is 0.
fn strikes(w: &Watch) -> Vec<String> {
    let calls = w.calls().into_iter();
    calls
        .filter_map(|c| c.strip_prefix("strike ").map(String::from))
        .collect()
}

/// So many successes for the attack and for the defense, and no wound.
fn rolled<const HIT: u8, const GUARD: u8>(_: &Gate, _: &Impact, s: &mut Strike) {
    (s.attack.botch, s.defense.botch) = (false, false);
    (s.attack.successes, s.defense.successes) = (HIT, GUARD);
    (s.connected, s.counter, s.lost) = (HIT > GUARD, false, 0);
}
/// Every blow of a foe leaves one wound, the heroes leave none.
fn scratched(_: &Gate, hit: &Impact, s: &mut Strike) {
    (s.attack.botch, s.defense.botch) = (false, false);
    (s.connected, s.counter) = (true, false);
    s.damage_type = Damage::Lethal;
    s.lost = u8::from(hit.who != HERO);
}
/// Whoever a hero hits is dead, and no foe hits.
fn deadly(_: &Gate, hit: &Impact, s: &mut Strike) {
    let ours = hit.who == HERO;
    (s.attack.botch, s.defense.botch) = (false, false);
    (s.connected, s.counter) = (ours, false);
    s.damage_type = Damage::Lethal;
    s.lost = if ours { 50 } else { 0 };
}
fn script(strike: fn(&Gate, &Impact, &mut Strike)) -> Script {
    Script {
        strike: Some(strike),
        ..Default::default()
    }
}
