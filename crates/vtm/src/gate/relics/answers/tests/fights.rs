//! Whole fights with all six at once. The heroes do whatever comes to mind.
use super::*;

const PARRY: Defense = Defense::Parry(0);
const DODGE: Defense = Defense::Dodge(0);
/// What the log says when one of them has done something.
const SIGNS: [&str; 5] = [
    "Wind knot > stands behind",
    "Raven signet > Riposte may",
    "Yew seal > shoots first",
    "Spear > strikes first",
    "Quarterstaff > ",
];

/// One fight to its end, or to round twelve. With `saves` it is written and
/// read again wherever that is possible.
fn battle(foes: &[Kind], gear: [&[Item]; 2], seed: u64, saves: bool) -> (String, [usize; 5]) {
    let (mut g, h) = fight(foes);
    g.rng = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    // A sword less, or no Riposte would ever go through.
    if foes[0] == SWORD {
        g.units[2].condition.disarmed = true;
    }
    for (i, items) in gear.into_iter().enumerate() {
        for &item in items {
            if item == Item::Yew {
                archer(&mut g, &h, i);
                g.kit_bag_mut(i).add(Item::Arrow, 20);
            } else {
                arm(&mut g, &h, i, item);
            }
        }
    }
    let mut dice = seed | 1;
    let mut any = move |n: u64| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        dice % n
    };
    let mut seen = [0; 5];
    let mut place = (0, 0, Phase::Explore);
    let mut stays = 0;
    let mut newest = String::new();
    for _ in 0..6_000 {
        if g.round > 12 || matches!(g.phase, Phase::Explore | Phase::Defeat) {
            let end: Vec<_> = g
                .units
                .iter()
                .map(|u| (u.key, u.at, u.f.wounds, u.blood))
                .collect();
            return (format!("{:#?}", (g.rng, g.round, end, &g.history)), seen);
        }
        let now = (g.round, g.turn, g.phase);
        stays = if now == place { stays + 1 } else { 0 };
        place = now;
        assert!(stays < 150, "stuck at {now:?} {:#?}", g.history);
        if saves && matches!(g.phase, Phase::Player | Phase::React) && g.can_save_turn() {
            reloaded(&mut g);
        }
        let foes: Vec<usize> = (g.team()..g.units.len())
            .filter(|&i| g.units[i].alive() && g.units[i].engaged)
            .collect();
        let pick = foes.get(any(8) as usize % foes.len().max(1)).copied();
        let pick = pick.unwrap_or(g.team());
        if g.give_in(&h) {
            continue;
        }
        match g.phase {
            _ if g.walk.is_some() => g.advance(&h, 10_000),
            Phase::Player if g.rules.extra.is_some() => {
                let k = g.rules.extra.unwrap().attack;
                match foes
                    .iter()
                    .find(|&&i| (i == pick || any(2) == 0) && g.possible(k, i))
                {
                    Some(&i) => {
                        g.target = Some(i);
                        g.attack(&h, k);
                    }
                    None => g.end_turn(),
                }
            }
            Phase::Player if g.hero().acted => g.end_turn(),
            Phase::Player if g.can_plan(Plan::Escape) => g.declare(&h, Plan::Escape),
            Phase::Player if g.can_plan(Plan::Rise(false)) => g.declare(&h, Plan::Rise(false)),
            Phase::Player => {
                g.target = Some(pick);
                match any(6) {
                    0..3 if g.can_plan(Plan::Delay) => g.delay(),
                    3 => g.end_turn(),
                    _ if g.possible(g.primary(), pick) => g.attack(&h, g.primary()),
                    4 => g.declare(&h, Plan::Pair(PARRY, Attack::Strike)),
                    _ => g.end_turn(),
                }
            }
            Phase::React => {
                let plan = match any(5) {
                    0 | 1 => Plan::Pair(PARRY, Attack::Riposte),
                    2 => Plan::Pair(DODGE, Attack::Strike),
                    3 => Plan::Guard(DODGE),
                    _ => Plan::Guard(PARRY),
                };
                if g.can_plan(plan) {
                    g.declare(&h, plan);
                } else if g.can_guard(DODGE, 0) {
                    g.defend(&h, DODGE);
                } else {
                    g.enemy_swing(&h);
                }
            }
            _ => crate::gate::choice::tests::step(&mut g, &h),
        }
        // What is new in the log, the newest line first.
        let old = g.history.iter().position(|x| *x == newest);
        let fresh = old.unwrap_or(g.history.len());
        for x in g.history.iter().take(fresh) {
            for (n, sign) in seen.iter_mut().zip(SIGNS) {
                *n += usize::from(x.contains(sign));
            }
        }
        newest = g.history.first().cloned().unwrap_or_default();
    }
    panic!("no end: {:?} {:#?}", g.phase, g.history);
}

#[test]
fn no_fight_gets_stuck_and_a_save_never_changes_one() {
    use Item::*;
    let resident = Kind::Resident;
    // Only the first three packs belong to this place, so only they can be
    // written down.
    let packs: [&[Kind]; 5] = [
        &[SWORD, SWORD, resident(Resident::Corpse)],
        &[
            resident(Resident::BoneBow),
            Kind::Rat,
            resident(Resident::BoneGreat),
        ],
        &[resident(Resident::Curator), SWORD],
        &[resident(Resident::Vukodlak), Kind::Szlachta],
        &[Kind::Ahzra, Kind::Szlachta, Kind::Captain],
    ];
    let gear: [[&[Item]; 2]; 3] = [
        [&[Raven, Spear], &[Yew]],
        [&[Wind, Staff], &[Sentinel, Spear]],
        [&[Yew], &[Raven, Staff]],
    ];
    let mut seen = [0; 5];
    for (n, foes) in packs.into_iter().enumerate() {
        for (m, gear) in gear.into_iter().enumerate() {
            for seed in 1..=12 {
                let (end, signs) = battle(foes, gear, seed * 7919, false);
                if n < 3 {
                    let (again, _) = battle(foes, gear, seed * 7919, true);
                    assert!(end == again, "pack {n}, gear {m}, seed {seed}");
                }
                for (a, b) in seen.iter_mut().zip(signs) {
                    *a += b;
                }
            }
        }
    }
    assert!(seen.iter().all(|&n| n > 0), "{seen:?}");
}
