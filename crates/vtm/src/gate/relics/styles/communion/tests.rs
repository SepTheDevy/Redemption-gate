use super::*;
use feeding::Source;
use relics::tests::{Script, Watch, fight, logged, probe, styles::style};
use resume::tests::reloaded;
use tactics::Grip;
use vitae::Power;

const SWORD: Kind = Kind::Resident(Resident::BoneSword);
const LIVING: Kind = Kind::Resident(Resident::Adept);

fn settle(g: &mut Gate, h: &Handle) {
    for _ in 0..60 {
        if !matches!(g.phase, Phase::Resolve) && g.pending.is_none() {
            return;
        }
        choice::tests::step(g, h);
    }
    panic!("the blow never ends, {:?}", g.phase);
}
/// Every bite of these tests lands or misses as told and draws no wound.
fn told(hit: bool) -> Watch {
    probe(Script {
        strike: Some(if hit {
            |_, _, s| (s.connected, s.counter, s.lost) = (true, false, 0)
        } else {
            |_, _, s| (s.connected, s.counter, s.lost) = (false, false, 0)
        }),
        ..Default::default()
    })
}
/// Christof, a vampire with so many bloodstones, has lost half his health.
fn hungry(stones: usize, foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = fight(foes);
    g.campaign.journey.vitae.as_mut().unwrap().pool = 4;
    style(&mut g, &h, 0, Family::Bloodstone, stones);
    let f = &mut g.units[HERO].f;
    f.vampire = true;
    f.wounds = f.health().div_ceil(2);
    g.campaign.wounds = g.units[HERO].f.wounds;
    g.units[2].at = [40., 0., 0.];
    (g, h)
}

#[test]
fn half_health_and_three_stones_bite_without_a_hold() {
    let (g, _) = hungry(3, &[LIVING]);
    assert!(g.communes(HERO) && g.bite_ready(2) && !g.bite_won(2));
    assert_eq!((g.prey(), g.bite_reason()), (Some(2), None));
    assert!(g.possible(Attack::Bite, 2) && g.possible(Attack::Feed(1), 2));
    let tip = g.blood_tip(Power::Feed);
    assert_eq!(tip.last().unwrap(), "Communion bites without a hold.");
    // One wound less, two stones, a mortal or a foe out of reach.
    type Spoil = (fn(&mut Gate), &'static str);
    let spoil: [Spoil; 3] = [
        (
            |g| g.units[HERO].f.wounds -= 1,
            "First hold, clinch or tackle your target.",
        ),
        (
            |g| g.units[HERO].f.vampire = false,
            "First hold, clinch or tackle your target.",
        ),
        (
            |g| g.units[2].at = [1.2 * METRE, 0., 0.],
            "Step within 1 m of your target to bite.",
        ),
    ];
    for (n, (spoil, why)) in spoil.into_iter().enumerate() {
        let (mut g, _) = hungry(3, &[LIVING]);
        spoil(&mut g);
        assert!(!g.bite_ready(2) && !g.possible(Attack::Bite, 2), "case {n}");
        assert_eq!(g.bite_reason(), Some(why), "case {n}");
        assert_eq!(g.blood_tip(Power::Feed).len(), 1);
    }
    assert!(!hungry(2, &[LIVING]).0.bite_ready(2));
}

#[test]
fn a_free_drink_gives_blood_and_a_miss_gives_none() {
    let mut fed = [false; 2];
    for seed in 1..60 {
        for hit in [false, true] {
            let (mut g, h) = hungry(3, &[LIVING]);
            g.rng = seed;
            let _w = told(hit);
            g.act(&h, Action::Blood(Power::Feed));
            assert_eq!(g.panel, Panel::Feeding(Source::Opponent(2)), "{}", g.note);
            g.act(&h, Action::Drink(2));
            settle(&mut g, &h);
            let gain = g.campaign.vitae().unwrap().pool - 4;
            fed[usize::from(hit)] |= gain == 2;
            assert!(gain == 0 || hit);
            assert!(logged(&g, "Bites without a hold"));
            assert!(g.hero().acted && !g.bite_ready(2));
            assert!(g.hero().condition.bite_foe.is_none());
        }
    }
    assert_eq!(fed, [false, true]);
}

#[test]
fn a_bite_that_lands_lets_him_drink_in_the_next_turn_even_when_healed() {
    let (mut g, h) = hungry(3, &[SWORD]);
    let _w = told(true);
    g.attack(&h, Attack::Bite);
    settle(&mut g, &h);
    let c = &g.hero().condition;
    assert_eq!((c.bite_foe, c.bite), (Some(2), 3));
    reloaded(&mut g);
    (g.round, g.turn, g.phase) = (3, 0, Phase::Player);
    g.units[HERO].acted = false;
    g.units[HERO].f.wounds = 0;
    assert!(!g.communes(HERO) && g.bite_ready(2) && g.bite_won(2));
    assert_eq!(g.blood_tip(Power::Feed).len(), 1);
    // The foe has got away.
    g.units[2].at = [3. * METRE, 0., 0.];
    assert!(!g.bite_ready(2));
    assert_eq!(g.bite_reason(), Some("No hold or target within reach."));
    // A bite that misses leaves no mark.
    let (mut g, h) = hungry(3, &[LIVING]);
    let _w = told(false);
    g.attack(&h, Attack::Bite);
    settle(&mut g, &h);
    assert_eq!(g.hero().condition.bite_foe, None);
}

#[test]
fn a_hold_on_somebody_else_and_a_bloodless_foe_stay_what_they_were() {
    let (mut g, _) = hungry(3, &[LIVING, LIVING]);
    let grip = |foe, holder| {
        Some(Grip {
            foe,
            holder,
            clinch: false,
        })
    };
    g.rules.grip = grip(3, HERO);
    assert!(!g.bite_ready(2));
    assert_eq!(
        g.bite_reason(),
        Some("First hold, clinch or tackle your target.")
    );
    // Whoever holds him comes close enough to be bitten.
    g.rules.grip = grip(2, 2);
    assert!(g.bite_ready(2));
    g.units[2].f.wounds = g.units[2].f.health();
    assert!(!g.bite_ready(2));
    // Bones can be bitten as before, and there is nothing in them to drink.
    let (g, _) = hungry(3, &[SWORD]);
    assert!(g.bite_ready(2) && !g.possible(Attack::Feed(1), 2));
}

#[test]
fn five_stones_take_the_wounds_out_of_every_attack_and_of_nothing_else() {
    for mortal in [false, true] {
        for (i, stones) in [(0, 5), (0, 4), (1, 5)] {
            let (mut g, h) = fight(&[SWORD]);
            style(&mut g, &h, i, Family::Bloodstone, stones);
            g.units[2].at = [40., 25., 0.];
            if i == 1 {
                g.end_turn();
            }
            g.units[HERO].f.vampire = !mortal;
            let whole = g
                .attack_profile(Attack::Strike, 2)
                .attack_pool(Attack::Strike);
            let f = &mut g.units[HERO].f;
            f.wounds = f.health().div_ceil(2);
            let lost = f.penalty();
            assert!(lost > 0);
            let f = g.attack_profile(Attack::Strike, 2);
            let same = f.attack_pool(Attack::Strike) == whole;
            assert_eq!(same, stones == 5, "{mortal} {i} {stones}");
            assert_eq!(g.defending(2, HERO, Defense::Block(0)).penalty(), lost);
            assert!(!g.profile(HERO).mods.ignore_pain);
            // Shown and rolled are the same, in every step of a plan too.
            let now = series::Moment {
                step: 2,
                ..Default::default()
            };
            let near = g.planned(Attack::Strike, Some(2), now);
            assert_eq!(near.mods.ignore_pain, stones == 5);
            let none = g.planned(Attack::Strike, None, now);
            assert_eq!(none.mods.ignore_pain, stones == 5);
            // The way there costs no dice either.
            g.units[HERO].condition.moved = 2. * METRE;
            g.units[HERO].f.wounds = g.units[HERO].f.health() * 5 / 7;
            let f = g.attack_profile(Attack::Strike, 2);
            assert_eq!(f.attack_pool(Attack::Strike) == whole, stones == 5);
            assert!(stones < 5 || !g.spent_by_walking(Attack::Strike, 2));
            // Healed, the wounds that are left count again.
            let f = &mut g.units[HERO].f;
            f.wounds = f.health().div_ceil(2) - 1;
            assert!(!g.attack_profile(Attack::Strike, 2).mods.ignore_pain);
            let _w = told(true);
            let f = &mut g.units[HERO].f;
            f.wounds = f.health().div_ceil(2);
            g.units[HERO].condition.moved = 0.;
            g.target = Some(2);
            g.attack(&h, Attack::Strike);
            settle(&mut g, &h);
            let line = "Wounds take no dice from the attack";
            assert_eq!(logged(&g, line), stones == 5);
        }
    }
}
