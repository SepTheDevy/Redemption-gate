//! What a blow is worth, from the dice and difficulties the game shows before
//! a roll. Rounded where a person would round: no exploding tens, no charms.
use super::*;
use vtm_game::rpg::dark_ages::Damage;

const MOST: usize = 24;
/// Chance of each number of successes.
pub(super) type Odds = [f32; MOST];

/// Ones cancel successes and the count stops at zero. `sure` ones are added.
fn successes(dice: u8, difficulty: u8, sure: u8) -> Odds {
    let n = usize::from(dice).min(MOST - 1);
    let win = f32::from(11 - difficulty.clamp(2, 10)) / 10.;
    let mut net = vec![0.; 2 * n + 1];
    net[n] = 1.;
    for _ in 0..n {
        let old = net.clone();
        for (i, p) in net.iter_mut().enumerate() {
            let below = if i > 0 { old[i - 1] } else { 0. };
            let above = old.get(i + 1).copied().unwrap_or(0.);
            *p = old[i] * (0.9 - win) + below * win + above * 0.1;
        }
    }
    let mut odds = [0.; MOST];
    for (i, p) in net.into_iter().enumerate() {
        odds[(i.saturating_sub(n) + usize::from(sure)).min(MOST - 1)] += p;
    }
    odds
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Blow {
    /// Chance to land at all.
    pub hit: f32,
    /// Expected health boxes lost, never more than the victim has.
    pub harm: f32,
    /// Chance to take the victim out.
    pub kill: f32,
    /// Chance to cost a standing victim the next turn.
    pub daze: f32,
    /// Chance of three wounds or more, enough for a stake.
    pub deep: f32,
}

impl Blow {
    /// Halfway between two guesses, for a target that may or may not defend.
    pub fn even(self, o: Self) -> Self {
        let mid = |a: f32, b: f32| (a + b) / 2.;
        Self {
            hit: mid(self.hit, o.hit),
            harm: mid(self.harm, o.harm),
            kill: mid(self.kill, o.kill),
            daze: mid(self.daze, o.daze),
            deep: mid(self.deep, o.deep),
        }
    }
}

/// Chance of at least one success.
pub(super) fn chance(dice: u8, difficulty: u8) -> f32 {
    1. - successes(dice, difficulty, 0)[0]
}

/// The same where every ten brings one more die, as in `Roll::action`.
pub(super) fn exploding_chance(dice: u8, difficulty: u8) -> f32 {
    let win = f32::from(11 - difficulty.clamp(2, 10)) / 10.;
    // One die with all that follow it, from one below zero upwards. Every ten
    // is a success, and the last die of the row is no ten.
    let mut row = [0.; 10];
    let mut tens = 1.;
    for k in 0..8 {
        for (i, p) in [0.1, 0.9 - win, win - 0.1].into_iter().enumerate() {
            row[k + i] += tens * p;
        }
        tens *= 0.1;
    }
    let mut net = vec![1.];
    for _ in 0..dice {
        let mut sum = vec![0.; net.len() + row.len() - 1];
        for (i, a) in net.iter().enumerate() {
            for (k, b) in row.iter().enumerate() {
                sum[i + k] += a * b;
            }
        }
        net = sum;
    }
    net.iter().skip(usize::from(dice) + 1).sum()
}

/// How many successes of the attack get past the guard, from none upward.
/// `guard` is the defence's dice, difficulty and automatic successes.
fn nets(a: Fighter, v: Fighter, k: Attack, guard: Option<(u8, u8, u8)>) -> [f32; MOST] {
    let attack = if k == Attack::Crush || v.mods.immobile {
        successes(0, 6, 1)
    } else {
        let strong = if k.uses_strength() {
            a.automatic_strength()
        } else {
            0
        };
        let sure = strong + u8::from(a.mods.willpower);
        successes(a.attack_pool(k), k.difficulty(a, v), sure)
    };
    let defence = guard.map_or(successes(0, 6, 0), |(n, d, sure)| successes(n, d, sure));
    let mut nets = [0.; MOST];
    for (x, p) in attack.iter().enumerate() {
        for (y, q) in defence.iter().enumerate() {
            nets[x.saturating_sub(y)] += p * q;
        }
    }
    nets
}
/// The chance alone to land at all: `Blow::hit` without the damage.
pub(super) fn hit(a: Fighter, v: Fighter, k: Attack, guard: Option<(u8, u8, u8)>) -> f32 {
    if !v.conscious() || k.hit_chance(a, v) == 0 {
        return 0.;
    }
    nets(a, v, k, guard)[1..].iter().sum()
}

/// `guard` is the defence's dice and difficulty. What the computer goes by when
/// it chooses: a paid Endurance does not count here.
pub(super) fn blow(a: Fighter, v: Fighter, k: Attack, guard: Option<(u8, u8)>) -> Blow {
    reckon(a, v, k, guard, 0).0
}

/// What the player reads: with the successes a paid Endurance is sure of, and
/// with the chance of each number of wounds, zero for a miss.
pub(super) fn weigh(a: Fighter, v: Fighter, k: Attack, guard: Option<(u8, u8)>) -> (Blow, Odds) {
    reckon(a, v, k, guard, dice::sure_soak(k, v))
}

fn reckon(a: Fighter, v: Fighter, k: Attack, guard: Option<(u8, u8)>, endured: u8) -> (Blow, Odds) {
    let mut b = Blow::default();
    let mut wounds = [0.; MOST];
    if !v.conscious() || k.hit_chance(a, v) == 0 {
        return (b, wounds);
    }
    let left = usize::from(v.health().saturating_sub(v.wounds));
    // Bruises alone never fell a vampire. The next wound does.
    let bruised = v.vampire && v.wounds == v.bashing;
    let nets = nets(a, v, k, guard.map(|(n, d)| (n, d, 0)));
    b.hit = nets[1..].iter().sum();
    for (net, p) in nets.into_iter().enumerate().skip(1) {
        if p < 0.002 {
            continue;
        }
        let net = net as u8;
        let kind = k.enchanted_damage(a, v, net);
        let (damage, soak) = if k == Attack::Jet {
            (successes(0, 6, 1), successes(v.fortitude, 5, 0))
        } else {
            let sure = k.automatic_damage(a, net);
            (
                successes(k.damage_pool(a, net).saturating_sub(sure), 6, sure),
                successes(k.soak_as(a, v, kind), k.soak_difficulty(v), endured),
            )
        };
        for (x, q) in damage.iter().enumerate() {
            for (y, r) in soak.iter().enumerate().take(x) {
                let mut lost = x - y;
                if k.halved(a, v, kind) {
                    lost /= 2;
                }
                let odds = p * q * r;
                b.harm += odds * lost.min(left.max(1)) as f32;
                wounds[lost.min(MOST - 1)] += odds;
                if lost >= 3 {
                    b.deep += odds;
                }
                let stands = lost == left && bruised && kind == Damage::Bashing;
                if lost > 0 && lost >= left && !stands {
                    b.kill += odds;
                } else if lost > usize::from(v.stamina + 2 * u8::from(v.vampire)) {
                    b.daze += odds;
                }
            }
        }
    }
    wounds[0] = (1. - wounds[1..].iter().sum::<f32>()).max(0.);
    (b, wounds)
}
