//! The Long Count, the Evil Axe and the Sister Blades in a fight.
use super::super::tests::{Script, Watch, fight, logged, probe, wear};
use super::*;
use Item::{EvilAxe, Femur, LongCount, SisterBlades};
use resume::tests::reloaded;
mod axe;
mod blades;
mod count;
mod soak;

const SWORD: Kind = Kind::Resident(Resident::BoneSword);
/// Only two of the others live in the cellar where a fight can be saved.
const CORPSE: Kind = Kind::Resident(Resident::Corpse);

fn person(g: &Gate, i: usize) -> Option<Person> {
    g.units[i].person
}
/// Where this hero stands now. Whoever is in control has slot 0.
fn slot(g: &Gate, p: Option<Person>) -> usize {
    (0..g.team()).find(|&i| person(g, i) == p).unwrap()
}
fn memory(g: &Gate, i: usize) -> &Memory {
    &g.units[i].condition.relics.steel
}

/// Whoever is up has used the turn and is through with it.
fn spend(g: &mut Gate) {
    g.rules.over = Some(Turn::Regular);
    g.end_turn();
    // A foe thinks for a moment first. Nobody can wait for that here.
    g.timer = 0;
}
/// The player ends a turn without using it.
fn pass(g: &mut Gate) {
    g.relic_pass();
    g.end_turn();
    g.timer = 0;
}
/// Lets blows and their wounds run out, until somebody has to decide.
fn settle(g: &mut Gate, h: &Handle) {
    for _ in 0..60 {
        if !matches!(g.phase, Phase::Resolve) && g.pending.is_none() {
            return;
        }
        choice::tests::step(g, h);
    }
    panic!("the blow never ends, {:?}", g.phase);
}
/// One blow of whoever is up, with everything it does.
fn blow(g: &mut Gate, h: &Handle, k: Attack, to: usize) {
    g.target = Some(to);
    g.attack(h, k);
    assert!(g.pending.is_some(), "{k:?} at {to}: {}", g.note);
    settle(g, h);
}
/// Everybody still to come uses the turn for nothing much, until a strike is due
/// or the next round begins.
fn to_the_swing(g: &mut Gate) {
    let round = g.round;
    until(g, |g| g.rules.extra.is_some() || g.round != round);
}
/// Everybody uses the turn for nothing much until this is so.
fn until(g: &mut Gate, there: impl Fn(&Gate) -> bool) {
    for _ in 0..40 {
        if there(g) {
            return;
        }
        spend(g);
    }
    panic!("round {}, {:?}: {}", g.round, g.phase, g.note);
}
/// Saves at the next decision of the player and goes on from the save.
fn saved(g: &mut Gate) {
    until(g, Gate::can_save_turn);
    reloaded(g);
}

/// Blows of heroes kill, and no foe hits.
fn deadly() -> Watch {
    probe(Script {
        strike: Some(|g, hit, s| {
            let ours = hit.who < g.team();
            (s.connected, s.lost) = (ours, 60 * u8::from(ours));
        }),
        ..Default::default()
    })
}
/// Blows of heroes take one health level, and no foe hits.
fn light() -> Watch {
    probe(Script {
        strike: Some(|g, hit, s| {
            let ours = hit.who < g.team();
            (s.connected, s.lost) = (ours, u8::from(ours));
            s.damage.dice = vec![7; 2 * usize::from(ours)];
        }),
        ..Default::default()
    })
}
/// Everything a tooltip says about this command.
fn told(g: &Gate, p: Plan) -> Vec<String> {
    g.hint(Action::Plan(p))
}
fn single(k: Attack) -> Plan {
    Plan::Single(k)
}

#[test]
fn a_party_without_them_hears_nothing_of_these_rules() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    // A plain dagger has a habit of its own, so the rules are asked.
    let bag = g.kit_bag_mut(0);
    bag.add(Item::Dagger, 1);
    assert!(bag.equip(Item::Dagger));
    g.refit(&h, 0);
    assert!(g.relics_about());
    let plans = [
        Plan::Delay,
        single(Attack::Strike),
        single(Attack::Throw),
        Plan::Guard(Defense::Parry(0)),
        Plan::Pair(Defense::Parry(0), Attack::Strike),
    ];
    for p in plans {
        let mut out = Vec::new();
        Steel.words(&g, p, Some(2), &mut out);
        assert!(out.is_empty(), "{p:?} {out:?}");
        assert!(Steel.refuses(&g, p, Some(2)).is_none(), "{p:?}");
    }
    let _watch = deadly();
    let before = g.history.len();
    blow(&mut g, &h, Attack::Strike, 2);
    until(&mut g, |g| g.round > 2);
    assert!(g.units.iter().all(|u| u.condition.relics.steel.empty()));
    assert!(g.rules.queue.is_empty() && !g.went_first(0) && !g.went_first(1));
    let names = [LongCount, EvilAxe, SisterBlades].map(Item::name);
    let new = &g.history[before.min(g.history.len())..];
    assert!(!new.iter().any(|l| names.iter().any(|n| l.contains(n))));
}
