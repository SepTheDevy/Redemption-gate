//! The Sister Blades: one is thrown and an ally pulls it out.
use super::*;
use crate::gate::badges::tests::mark;
use series::{Moment, Series};
use vtm_game::rpg::dark_ages::Location;

const ROW: (&str, u8) = ("Blade in the wound", 2);
const HIT: &str = "Hit: the next ally up close this round deals 2 more dice.";
const BACK: &str = "The blade is back in your hand next round.";
const PULL: &str = "Pulls the blade out: 2 more damage dice.";
const NOBODY: &str = "No ally acts after you this round to pull it out.";
const THROW: Attack = Attack::Throw;
type Rolled = Strike;

/// One hero has the blades and is up, the other one comes after him.
fn scene(thrower: usize, foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = fight(foes);
    wear(&mut g, &h, thrower, SisterBlades);
    if thrower == 1 {
        g.take_control(1);
        g.order = (0..g.units.len()).collect();
        (g.units[0].score, g.units[1].score) = (20, 18);
    }
    (g, h)
}
/// The rows of the relics in the forecast of a blow at this foe.
fn extra(g: &Gate, k: Attack, to: usize) -> Option<(&'static str, u8)> {
    g.attack_profile(k, to).mods.relic.damage
}
/// The lines of the blades in a tooltip.
fn lines(g: &Gate, p: Plan) -> Vec<String> {
    let own = [HIT, BACK, PULL, NOBODY, BLADE_OUT];
    let mut all = told(g, p);
    all.retain(|l| own.contains(&&**l));
    all
}
/// The thrower is through and the ally is up.
fn ally_up(g: &mut Gate, ally: Option<Person>) {
    if person(g, HERO) != ally {
        spend(g);
    }
    assert_eq!((g.phase, person(g, HERO)), (Phase::Player, ally));
    g.target = Some(2);
}
fn next_round(g: &mut Gate) {
    let round = g.round;
    until(g, |g| g.round != round);
}

#[test]
fn a_thrown_blade_stays_and_the_next_ally_pulls_it_out() {
    for thrower in [0, 1] {
        let (mut g, h) = scene(thrower, &[SWORD, SWORD]);
        let (me, ally) = (person(&g, 0), person(&g, 1));
        let _watch = light();
        assert_eq!(lines(&g, single(THROW)), [HIT, BACK]);
        blow(&mut g, &h, THROW, 2);
        // Its sister stays in the hand, and nothing goes into storage.
        let i = slot(&g, me);
        let bag = g.kit_bag(i);
        assert!(bag.worn(SisterBlades) && bag.count(SisterBlades) == 1 && bag.valid());
        assert_eq!(g.campaign.stash[SisterBlades as usize], 0);
        assert_eq!((memory(&g, 2).blade, memory(&g, i).threw), (me, 2));
        assert!(logged(&g, "The blade stays in"));
        assert!(!g.may_pull(i, 2) && g.may_pull(1 - i, 2) && !g.may_pull(1 - i, 3));
        ally_up(&mut g, ally);
        assert_eq!(extra(&g, Attack::Strike, 2), Some(ROW));
        assert_eq!(extra(&g, Attack::Strike, 3), None);
        assert_eq!(lines(&g, single(Attack::Strike)), [PULL]);
        let shown = g.attack_hint(Attack::Strike, Some(2), 0, true).join(" ");
        assert!(shown.contains(ROW.0), "{shown}");
        blow(&mut g, &h, Attack::Strike, 2);
        assert_eq!((memory(&g, 2).blade, memory(&g, 2).bled), (None, 2));
        assert!(logged(&g, "Pulls the blade out of"));
        g.units[HERO].acted = false;
        assert_eq!(extra(&g, Attack::Strike, 2), None);
        assert!(lines(&g, single(Attack::Strike)).is_empty());
    }
}

/// The damage dice of the first blow that connects, with and without a blade
/// in the foe. Everything else about the two is the same.
fn rolled(kind: Attack, seed: u64, blade: bool) -> Option<usize> {
    let (mut g, h) = scene(0, &[SWORD]);
    g.units[2].at = [40., 50., 0.];
    g.rng = seed;
    let me = person(&g, 0);
    let _watch = probe(Script {
        settled: Some(|g, _, b| g.log(format!("dice {}", b.s.damage.dice.len()))),
        ..Default::default()
    });
    if blade {
        g.units[2].condition.relics.steel.blade = me;
    }
    spend(&mut g);
    g.units[2].f.athletics = 0;
    let shown = g.attack_profile(kind, 2);
    assert_eq!(shown.mods.relic.damage, blade.then_some(ROW));
    blow(&mut g, &h, kind, 2);
    let line = g.history.iter().find(|l| l.contains("dice "));
    let n = line.and_then(|l| l.split("dice ").nth(1)?.trim().parse().ok());
    n.filter(|&n| n > 0)
}
#[test]
fn the_two_dice_of_the_forecast_are_rolled() {
    for kind in [Attack::Strike, Attack::Kick] {
        let mut seen = 0;
        for seed in 1..60 {
            let (with, without) = (rolled(kind, seed, true), rolled(kind, seed, false));
            assert_eq!(with.is_some(), without.is_some(), "{kind:?} {seed}");
            if let (Some(a), Some(b)) = (with, without) {
                assert_eq!(a, b + 2, "{kind:?} {seed}");
                seen += 1;
            }
        }
        assert!(seen > 5, "{kind:?} hit {seen} times");
    }
}

#[test]
fn a_miss_leaves_nothing_behind_and_costs_the_throw() {
    let (mut g, h) = scene(0, &[SWORD]);
    let ally = person(&g, 1);
    let watch = probe(Script {
        strike: Some(|_, _, s| (s.connected, s.lost) = (false, 0)),
        ..Default::default()
    });
    blow(&mut g, &h, THROW, 2);
    let i = slot(&g, Some(Person::Christof));
    assert_eq!((memory(&g, 2).blade, memory(&g, i).threw), (None, 2));
    assert!(logged(&g, "The blade is back in the hand next round"));
    assert!(g.kit_bag(i).worn(SisterBlades));
    ally_up(&mut g, ally);
    assert_eq!(extra(&g, Attack::Strike, 2), None);
    drop(watch);
}

#[test]
fn one_blade_flies_in_a_round() {
    let (mut g, h) = scene(0, &[SWORD, SWORD]);
    let me = person(&g, 0);
    let _watch = light();
    blow(&mut g, &h, THROW, 2);
    // A late action of Celerity comes in the same round.
    let late = |g: &mut Gate| {
        assert_eq!(person(g, HERO), me);
        g.phase = Phase::Player;
        g.units[HERO].acted = false;
        g.units[HERO].condition.powers.late = true;
        g.target = Some(3);
    };
    if person(&g, HERO) != me {
        let n = slot(&g, me);
        g.turn = g.order.iter().position(|&i| i == n).unwrap();
        g.take_control(n);
    }
    late(&mut g);
    let aimed = Attack::Called(Delivery::Throw, Location::Head, false);
    let queue = Series([
        Some(Step::Guard(Defense::Parry(0))),
        Some(Step::Attack(THROW, Some(3))),
        None,
        None,
    ]);
    for k in [THROW, aimed] {
        assert!(!g.possible(k, 3), "{k:?}");
        assert_eq!(g.plan_reason(single(k)), BLADE_OUT);
        assert!(told(&g, single(k)).join(" ").contains(BLADE_OUT), "{k:?}");
    }
    assert!(!g.can_plan(Plan::Series(queue)));
    assert!(g.possible(Attack::Strike, 3) && g.possible(Attack::Kick, 3));
    // Putting them away and taking them again gives no second throw.
    for _ in 0..2 {
        assert!(g.kit_bag_mut(HERO).equip(SisterBlades));
        g.refit(&h, HERO);
    }
    assert!(g.relic(HERO, SisterBlades) && !g.possible(THROW, 3));
    g.units[HERO].condition.powers.late = false;
    next_round(&mut g);
    assert!(
        g.units
            .iter()
            .all(|u| u.condition.relics.steel.blade.is_none())
    );
    let n = slot(&g, me);
    if n != HERO {
        g.take_control(n);
    }
    g.phase = Phase::Player;
    g.turn = g.order.iter().position(|&i| i == HERO).unwrap();
    g.units[HERO].acted = false;
    assert!(g.possible(THROW, 3) && g.possible(THROW, 2));
}

#[test]
fn it_sticks_in_every_foe_once() {
    let (mut g, h) = scene(0, &[SWORD, SWORD]);
    let ally = person(&g, 1);
    g.units[2].condition.relics.steel.bled = 1;
    g.target = Some(2);
    assert_eq!(lines(&g, single(THROW)), [BACK]);
    g.target = Some(3);
    assert_eq!(lines(&g, single(THROW)), [HIT, BACK]);
    let _watch = light();
    blow(&mut g, &h, THROW, 2);
    assert_eq!((memory(&g, 2).blade, memory(&g, 2).bled), (None, 1));
    assert!(logged(&g, "The blade is back in the hand next round"));
    ally_up(&mut g, ally);
    assert_eq!(extra(&g, Attack::Strike, 2), None);
}

#[test]
fn nobody_pulls_it_out_and_it_comes_back() {
    let (mut g, h) = scene(0, &[SWORD]);
    let me = person(&g, 0);
    let _watch = light();
    blow(&mut g, &h, THROW, 2);
    assert_eq!(memory(&g, 2).blade, me);
    next_round(&mut g);
    assert_eq!((memory(&g, 2).blade, memory(&g, 2).bled), (None, 0));
    // It never bled, so it may stick there again.
    let n = slot(&g, me);
    if n != HERO {
        g.take_control(n);
    }
    g.target = Some(2);
    assert!(
        g.blade_after(memory(&g, 2).clone(), HERO, THROW, &hit())
            .blade
            == me
    );
}
fn hit() -> Strike {
    let mut s = Strike {
        connected: true,
        lost: 1,
        ..Default::default()
    };
    s.damage.dice = vec![7, 7];
    s
}

#[test]
fn only_a_close_blow_of_an_ally_that_wounds_pulls_it_out() {
    use Attack::*;
    let (g, _h) = scene(0, &[SWORD]);
    let stuck = Memory {
        blade: person(&g, 0),
        ..Default::default()
    };
    let after = |who, k, s: &Rolled| g.blade_after(stuck.clone(), who, k, s);
    for k in [Strike, Kick, Clinch, Crush, Sweep, Bite, Tackle, Riposte] {
        let m = after(1, k, &hit());
        assert!(m.blade.is_none() && m.bled == 2, "{k:?}");
        // Not the one who threw it, and no foe.
        assert_eq!(after(0, k, &hit()), stuck, "{k:?}");
        assert_eq!(after(2, k, &hit()), stuck, "{k:?}");
    }
    for k in [Hold, Disarm, Throw, Shot] {
        assert_eq!(after(1, k, &hit()), stuck, "{k:?}");
    }
    let spoil: [fn(&mut Rolled); 3] = [
        |s| s.connected = false,
        |s| s.counter = true,
        |s| s.damage = Default::default(),
    ];
    for (n, spoil) in spoil.into_iter().enumerate() {
        let mut s = hit();
        spoil(&mut s);
        assert_eq!(after(1, Strike, &s), stuck, "case {n}");
    }
    // Somebody who cannot move takes the damage without a roll.
    let mut s = hit();
    s.damage.dice.clear();
    s.damage.successes = 4;
    assert!(after(1, Strike, &s).blade.is_none());
}

#[test]
fn in_a_tie_the_ally_has_the_dice_already() {
    for thrower in [0, 1] {
        let (mut g, h) = scene(thrower, &[SWORD]);
        let (me, ally) = (person(&g, 0), person(&g, 1));
        for i in 0..2 {
            (g.units[i].score, g.units[i].rating) = (20, 5);
        }
        assert!(g.tied(0, 1));
        let _watch = light();
        blow(&mut g, &h, THROW, 2);
        ally_up(&mut g, ally);
        // The wound waits for the end of the tie, the blade does not.
        assert!(g.pending_wounds() && memory(&g, 2).blade.is_none());
        assert_eq!(g.blade_in(2), me);
        let told = mark(&g, 2, Item::SisterBlades.name()).unwrap();
        let text = "A close hit by another ally deals 2 more damage dice";
        assert_eq!(told, (text.to_string(), Lasts::Rounds(1)));
        assert_eq!(extra(&g, Attack::Strike, 2), Some(ROW));
        assert_eq!(lines(&g, single(Attack::Strike)), [PULL]);
        reloaded(&mut g);
        assert_eq!(extra(&g, Attack::Strike, 2), Some(ROW));
        g.target = Some(2);
        g.attack(&h, Attack::Strike);
        assert!(g.pending.is_some());
        // Once the second blow waits as well, nobody else gets them.
        for _ in 0..60 {
            if g.rules.effects.len() == 2 {
                assert_eq!(g.blade_in(2), None);
            }
            if memory(&g, 2).bled == 2 {
                break;
            }
            choice::tests::step(&mut g, &h);
        }
        assert_eq!((memory(&g, 2).blade, memory(&g, 2).bled), (None, 2));
        assert!(logged(&g, "The blade stays in") && logged(&g, "Pulls the blade out of"));
    }
}

#[test]
fn a_foe_killed_by_the_throw_keeps_no_blade() {
    let (mut g, h) = scene(0, &[SWORD, SWORD]);
    let _watch = deadly();
    blow(&mut g, &h, THROW, 2);
    assert!(!g.units[2].alive() && memory(&g, 2).empty());
    assert!(logged(&g, "The blade is back in the hand next round"));
    assert!(!logged(&g, "The blade stays in"));
    // The last one falls and the fight is over. Both blades are there.
    next_round(&mut g);
    let n = slot(&g, Some(Person::Christof));
    if n != HERO {
        g.take_control(n);
    }
    g.phase = Phase::Player;
    g.turn = g.order.iter().position(|&i| i == HERO).unwrap();
    g.units[HERO].acted = false;
    blow(&mut g, &h, THROW, 3);
    assert_eq!(g.phase, Phase::Explore);
    let bag = &g.campaign.bag;
    assert!(bag.worn(SisterBlades) && bag.count(SisterBlades) == 1);
    assert_eq!(g.campaign.stash[SisterBlades as usize], 0);
    assert!(g.units.iter().all(|u| u.condition.relics.empty()));
}

#[test]
fn a_save_keeps_the_blade_in_the_wound() {
    for thrower in [0, 1] {
        let (mut g, h) = scene(thrower, &[SWORD, SWORD]);
        let (me, ally) = (person(&g, 0), person(&g, 1));
        let _watch = light();
        blow(&mut g, &h, THROW, 2);
        saved(&mut g);
        assert_eq!(memory(&g, 2).blade, me);
        assert_eq!(memory(&g, slot(&g, me)).threw, 2);
        ally_up(&mut g, ally);
        saved(&mut g);
        g.target = Some(2);
        assert_eq!(extra(&g, Attack::Strike, 2), Some(ROW));
        blow(&mut g, &h, Attack::Strike, 2);
        saved(&mut g);
        assert_eq!((memory(&g, 2).blade, memory(&g, 2).bled), (None, 2));
        next_round(&mut g);
        saved(&mut g);
        assert_eq!(memory(&g, 2).bled, 2);
    }
}

#[test]
fn it_stays_in_the_wound_when_its_owner_takes_up_something_else() {
    let (mut g, h) = scene(0, &[SWORD]);
    let (me, ally) = (person(&g, 0), person(&g, 1));
    let _watch = light();
    blow(&mut g, &h, THROW, 2);
    let i = slot(&g, me);
    assert!(g.kit_bag_mut(i).equip(SisterBlades));
    g.refit(&h, i);
    assert!(!g.relic(i, SisterBlades) && g.kit_bag(i).count(SisterBlades) == 1);
    ally_up(&mut g, ally);
    assert_eq!(extra(&g, Attack::Strike, 2), Some(ROW));
    blow(&mut g, &h, Attack::Strike, 2);
    assert_eq!(memory(&g, 2).bled, 2);
}

#[test]
fn a_parry_after_the_throw_has_the_other_blade() {
    let d = Defense::Parry(0);
    for (item, kept) in [(SisterBlades, true), (Item::Dagger, false)] {
        let (mut g, h) = fight(&[SWORD]);
        let bag = g.kit_bag_mut(0);
        if item == SisterBlades {
            wear(&mut g, &h, 0, item);
        } else {
            bag.add(item, 1);
            assert!(bag.equip(item));
            g.refit(&h, 0);
        }
        assert_eq!(g.profile(HERO).weapon, Weapon::Dagger);
        let two = Series([
            Some(Step::Attack(THROW, Some(2))),
            Some(Step::Guard(d)),
            None,
            None,
        ]);
        let now = Moment {
            thrown: true,
            ..Default::default()
        };
        let dagger = |g: &Gate| g.stance_at(now).weapon == Weapon::Dagger;
        assert_eq!(dagger(&g), kept, "{item:?}");
        let _watch = light();
        if kept {
            assert!(
                g.can_plan(Plan::Series(two)),
                "{}",
                g.plan_reason(Plan::Series(two))
            );
            g.declare(&h, Plan::Series(two));
            settle(&mut g, &h);
        } else {
            assert!(!g.can_plan(Plan::Series(two)));
            blow(&mut g, &h, THROW, 2);
        }
        let n = slot(&g, Some(Person::Christof));
        assert_eq!(g.kit_bag(n).worn(item), kept);
        assert_eq!(g.campaign.stash[item as usize], u16::from(!kept));
        assert_eq!(g.units[n].f.weapon == Weapon::Dagger, kept);
    }
}

#[test]
fn a_throw_says_who_can_still_pull_it_out() {
    // Alone there is nobody, and nothing is said about one.
    let (mut g, h) = choice::tests::scene(&[SWORD]);
    wear(&mut g, &h, 0, SisterBlades);
    assert_eq!(lines(&g, single(THROW)), [BACK]);
    // The ally has had his turn.
    let (mut g, _h) = scene(0, &[SWORD]);
    g.units[1].acted = true;
    assert_eq!(lines(&g, single(THROW)), [NOBODY, BACK]);
    // A quick action or a strike still to come is enough.
    g.units[1].condition.powers.pending = 1;
    assert_eq!(lines(&g, single(THROW)), [HIT, BACK]);
    g.units[1].condition.powers.pending = 0;
    let strike = tactics::Follow {
        attack: Attack::Strike,
        step: 2,
        target: 2,
        fixed: false,
        forecast: None,
        relic: None,
    };
    g.rules_mut(1).queue.push_back(strike);
    assert_eq!(lines(&g, single(THROW)), [HIT, BACK]);
    // In a longer plan the throw comes when nobody is left.
    let two = Series([
        Some(Step::Guard(Defense::Parry(0))),
        Some(Step::Attack(THROW, Some(2))),
        None,
        None,
    ]);
    assert_eq!(lines(&g, Plan::Series(two)), [BACK]);
    // Before a fight it is the rule that counts.
    g.round = 0;
    g.phase = Phase::Explore;
    g.order.clear();
    g.turn = 0;
    assert_eq!(lines(&g, single(THROW)), [HIT, BACK]);
}
