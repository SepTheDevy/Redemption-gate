//! What a blow is worth. The player reads `hit`, `weigh`, `beats` and
//! `reaches`: they follow the rules die for die, so what they say is what the
//! dice give. The computer chooses by `blow` and `chance`, rounded where a
//! person would round: no exploding tens, no charms, no paid Endurance.
use super::*;
use vtm_game::rpg::{
    dark_ages::{Damage, FIRE_SOAK, Strike},
    firearms,
};

const MOST: usize = 24;
/// Chance of each number of successes.
pub(super) type Odds = [f32; MOST];

/// One roll as the rules make it: its dice, and what comes without them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Throw {
    pub dice: u8,
    pub difficulty: u8,
    /// Successes added at the end. Below zero they take some away.
    pub sure: i8,
    /// Every ten brings one more die, as in `Roll::action`.
    pub bursts: bool,
    /// Every ten counts twice. The rules use that only where tens do not burst.
    pub twice: bool,
}

impl Throw {
    /// Damage and soak: no ten is worth more than another success.
    const fn plain(dice: u8, difficulty: u8, sure: u8) -> Self {
        Self {
            dice,
            difficulty,
            sure: if sure > 99 { 99 } else { sure as i8 },
            bursts: false,
            twice: false,
        }
    }
    /// The roll to hit, as `strike` makes it.
    pub fn attack(a: Fighter, v: Fighter, k: Attack) -> Self {
        Self {
            dice: a.attack_pool(k),
            difficulty: k.difficulty(a, v),
            sure: k.sure_successes_in(a, &mut ()) as i8,
            bursts: a.mods.exploding,
            twice: false,
        }
    }
    /// The defence against it. None where the rules allow none.
    pub fn guard(v: Fighter, d: Defense, k: Attack, a: Fighter) -> Option<Self> {
        (d != Defense::None && v.can_defend(d, k, a) && !a.mods.charm.dispel)
            .then(|| Self::defense(v, d, k))
    }
    /// The same before anybody has struck.
    pub fn defense(v: Fighter, d: Defense, k: Attack) -> Self {
        Self {
            dice: v.defense_pool(d),
            difficulty: v.defense_difficulty(d, k),
            sure: (u8::from(v.mods.willpower) + v.mods.charm.guard) as i8,
            bursts: v.mods.exploding,
            twice: v.defense_specialty(d),
        }
    }
    /// The chance of each number of successes. Ones cancel successes and the
    /// count stops at zero, then the sure ones are added.
    pub fn odds(self) -> Odds {
        let mut odds = [0.; MOST];
        if self.dice == 0 {
            odds[usize::from(self.sure.max(0) as u8).min(MOST - 1)] = 1.;
            return odds;
        }
        let n = usize::from(self.dice);
        let win = f32::from(11 - self.difficulty.clamp(2, 10)) / 10.;
        let mut net = vec![0.; n + MOST + 1];
        net[n] = 1.;
        for _ in 0..n {
            // What stood one and two places below before this die, and what
            // stands one below after it: there a ten that bursts goes on.
            let (mut one, mut two, mut after) = (0., 0., 0.);
            for i in 0..net.len() {
                let here = net[i];
                let above = net.get(i + 1).copied().unwrap_or(0.);
                let ten = match (self.bursts, self.twice) {
                    (true, _) => after,
                    (_, true) => two,
                    _ => one,
                };
                net[i] = here * (0.9 - win) + above * 0.1 + one * (win - 0.1) + ten * 0.1;
                (two, one, after) = (one, here, net[i]);
            }
        }
        let mut rest = 1.;
        for (i, p) in net.into_iter().enumerate() {
            let sum = i.saturating_sub(n) as i16 + i16::from(self.sure);
            odds[(sum.max(0) as usize).min(MOST - 1)] += p;
            rest -= p;
        }
        odds[MOST - 1] += f32::max(rest, 0.);
        odds
    }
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

/// What else stands between the dice and the wounds.
#[derive(Clone, Copy, Debug)]
pub(super) struct Terms {
    /// Bodies that share the successes of a strafe. Zero: nothing is shared.
    pub group: usize,
    /// The part of a wound that gets past the guard of a boss.
    pub share: f32,
    /// A stake finds the heart where it should be.
    pub heart: bool,
}
#[cfg(test)]
impl Terms {
    pub const PLAIN: Self = Self {
        group: 0,
        share: 1.,
        heart: true,
    };
}

/// Chance of at least one success.
pub(super) fn chance(dice: u8, difficulty: u8) -> f32 {
    1. - successes(dice, difficulty, 0)[0]
}

/// The same where every ten brings one more die.
pub(super) fn exploding_chance(dice: u8, difficulty: u8) -> f32 {
    let roll = Throw {
        bursts: true,
        ..Throw::plain(dice, difficulty, 0)
    };
    1. - roll.odds()[0]
}

/// The chance that a roll brings at least so many successes.
pub(super) fn reaches(own: Throw, least: usize) -> f32 {
    let sum: f32 = own.odds()[least.min(MOST - 1)..].iter().sum();
    sum.min(1.)
}

/// The chance that one roll brings more successes than another.
pub(super) fn beats(own: Throw, foe: Throw) -> f32 {
    rest(&past(&own.odds(), Some(foe)))
}

/// Everything but nothing. Many small parts can add up to a hair above one.
fn rest(nets: &Odds) -> f32 {
    (1. - nets[0]).max(0.)
}

/// How many successes of the attack get past the guard, from none upward.
fn past(attack: &Odds, guard: Option<Throw>) -> Odds {
    let Some(guard) = guard else {
        return *attack;
    };
    let guard = guard.odds();
    let mut nets = [0.; MOST];
    for (x, p) in attack.iter().enumerate() {
        for (y, q) in guard.iter().enumerate() {
            nets[x.saturating_sub(y)] += p * q;
        }
    }
    nets
}

/// Whether `strike` rolls at all.
fn lands(a: Fighter, v: Fighter, k: Attack) -> bool {
    v.conscious()
        && k.legal_roll(a, v)
        && (v.mods.immobile || k == Attack::Crush || a.attack_pool(k) > 0)
}

/// The successes of the attack before anybody defends. `group` bodies share
/// those of a strafe, and the one that was aimed at gets the first part.
fn thrown(a: Fighter, v: Fighter, k: Attack, group: usize) -> Odds {
    let roll = Throw::attack(a, v, k);
    if group == 0 {
        return if k == Attack::Crush || v.mods.immobile {
            Throw::plain(0, 6, 1).odds()
        } else {
            roll.odds()
        };
    }
    let all = Throw {
        sure: i8::from(a.mods.willpower),
        ..roll
    };
    let mut share = [0.; MOST];
    for (n, p) in all.odds().into_iter().enumerate() {
        let own = firearms::sweep(n as u8, group, 0).saturating_add_signed(a.mods.charm.attack);
        share[usize::from(own).min(MOST - 1)] += p;
    }
    share
}

/// The chance alone to land at all: `Blow::hit` without the damage.
pub(super) fn hit(a: Fighter, v: Fighter, k: Attack, guard: Option<Throw>) -> f32 {
    if lands(a, v, k) {
        rest(&past(&thrown(a, v, k, 0), guard))
    } else {
        0.
    }
}

/// What the player reads: the blow, and the chance of each number of wounds,
/// zero for a miss.
pub(super) fn weigh(
    a: Fighter,
    v: Fighter,
    k: Attack,
    guard: Option<Throw>,
    on: Terms,
) -> (Blow, Odds) {
    let mut b = Blow::default();
    let mut wounds = [0.; MOST];
    wounds[0] = 1.;
    if !lands(a, v, k) {
        return (b, wounds);
    }
    let nets = past(&thrown(a, v, k, on.group), guard);
    b.hit = rest(&nets);
    // These take hold of somebody or of something. They never wound.
    if matches!(k, Attack::Hold | Attack::Feed(_) | Attack::Disarm) || k.drives(a) {
        return (b, wounds);
    }
    let left = v.health().saturating_sub(v.wounds).max(1);
    let stake = matches!(k, Attack::Stake | Attack::Impale | Attack::StakeBolt);
    // What becomes of so many wounds that got through the soak: how many stay,
    // whether they fell the victim and whether they daze.
    let end = |raw: usize, damage_type: Damage| {
        let mut s = Strike {
            damage_type,
            lost: raw as u8,
            ..Default::default()
        };
        if k.halved(a, v, damage_type) {
            s.lost /= 2;
        }
        s.reduce_harm(v, stake);
        if on.share <= 0. {
            return (0, false, false);
        }
        let dazed = k != Attack::Jet && s.dazes(v);
        s.staked &= on.heart;
        if on.share < 1. && s.lost > 1 {
            s.lost = (f32::from(s.lost) * on.share).ceil() as u8;
        }
        let falls = s.fells(v);
        (s.lost, falls, dazed && !falls)
    };
    let mut ends = (None, [(0, false, false); MOST]);
    for (net, p) in nets.into_iter().enumerate().skip(1) {
        if p < 1e-6 {
            continue;
        }
        let net = net as u8;
        let kind = k.enchanted_damage(a, v, net);
        if ends.0 != Some(kind) {
            ends = (Some(kind), std::array::from_fn(|raw| end(raw, kind)));
        }
        let endured = k.sure_soak(v);
        let (damage, soak) = if k == Attack::Jet {
            (
                Throw::plain(0, 6, 1),
                Throw::plain(v.fortitude, FIRE_SOAK, 0),
            )
        } else {
            let damage = if v.mods.immobile {
                Throw::plain(0, 6, k.damage_pool(a, 0))
            } else {
                let sure = k.automatic_damage(a, net);
                Throw::plain(k.damage_pool(a, net).saturating_sub(sure), 6, sure)
            };
            let dice = if k == Attack::Water {
                0
            } else {
                k.soak_as(a, v, kind)
            };
            (damage, Throw::plain(dice, k.soak_difficulty(v), endured))
        };
        let (damage, soak) = (damage.odds(), soak.odds());
        for (x, q) in damage.iter().enumerate() {
            for (y, r) in soak.iter().enumerate().take(x) {
                let odds = p * q * r;
                let (lost, falls, dazed) = ends.1[x - y];
                if lost > 0 {
                    b.harm += odds * f32::from(lost.min(left));
                    wounds[usize::from(lost).min(MOST - 1)] += odds;
                }
                if lost >= 3 {
                    b.deep += odds;
                }
                if falls {
                    b.kill += odds;
                }
                if dazed {
                    b.daze += odds;
                }
            }
        }
    }
    wounds[0] = (1. - wounds[1..].iter().sum::<f32>()).max(0.);
    (b, wounds)
}

/// The dice alone, as the computer counts them.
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

/// What the computer goes by when it chooses. `guard` is the defence's dice
/// and difficulty.
pub(super) fn blow(a: Fighter, v: Fighter, k: Attack, guard: Option<(u8, u8)>) -> Blow {
    let mut b = Blow::default();
    if !v.conscious() || k.hit_chance(a, v) == 0 {
        return b;
    }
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
    let defence = guard.map_or(successes(0, 6, 0), |(n, d)| successes(n, d, 0));
    let mut nets = [0.; MOST];
    for (x, p) in attack.iter().enumerate() {
        for (y, q) in defence.iter().enumerate() {
            nets[x.saturating_sub(y)] += p * q;
        }
    }
    let left = usize::from(v.health().saturating_sub(v.wounds));
    // Bruises alone never fell a vampire. The next wound does.
    let bruised = v.vampire && v.wounds == v.bashing;
    b.hit = nets[1..].iter().sum();
    for (net, p) in nets.into_iter().enumerate().skip(1) {
        if p < 0.002 {
            continue;
        }
        let net = net as u8;
        let kind = k.enchanted_damage(a, v, net);
        let (damage, soak) = if k == Attack::Jet {
            (successes(0, 6, 1), successes(v.fortitude, FIRE_SOAK, 0))
        } else {
            let damage = if v.mods.immobile {
                successes(0, 6, k.damage_pool(a, 0))
            } else {
                let sure = k.automatic_damage(a, net);
                successes(k.damage_pool(a, net).saturating_sub(sure), 6, sure)
            };
            (
                damage,
                successes(k.soak_as(a, v, kind), k.soak_difficulty(v), k.sure_soak(v)),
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
    b
}

#[cfg(test)]
mod tests;
