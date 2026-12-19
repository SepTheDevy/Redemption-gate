//! The rolls of `combat` §7 and the values computed from their draws: damage dice, the melee hit margin
//! and the projectile quality, their probabilities, the soak and the ranged spread.
//!
//! The functions take their draws from a closure that returns the next draw u (`types::unit` of the next generator
//! value), so the same code serves the engine (shared generator) and the vectors (fixed values).

/// The dice count n = ⌊D · 0.1⌋ of a damage D. Never below 0.
pub fn dice_count(d: f32) -> i32 {
    ((d * 0.1f32).floor() as i32).max(0)
}

/// The damage roll of §7.1: Σ_{i=1..n} (1 + 9 u_i) + u_{n+1} · (D − 10 n) + bonus, with n + 1 draws in this order (the
/// last always made), rounded to a single after each term.
pub fn damage_roll(d: f32, bonus: f32, mut draw: impl FnMut() -> f64) -> f32 {
    let n = dice_count(d);
    let mut sum = 0.0f32;
    for _ in 0..n {
        sum = (f64::from(sum) + (1.0 + 9.0 * draw())) as f32;
    }
    let rest = f64::from(d) - 10.0 * f64::from(n);
    sum = (f64::from(sum) + draw() * rest) as f32;
    (f64::from(sum) + f64::from(bonus)) as f32
}

/// Mean and variance of the damage roll without bonus.
pub fn damage_moments(d: f32) -> (f64, f64) {
    let n = f64::from(dice_count(d));
    let rest = f64::from(d) - 10.0 * n;
    (5.5 * n + rest / 2.0, 6.75 * n + rest * rest / 12.0)
}

/// Result class of a margin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    Miss,
    Hit,
    /// Margin above 60: a critical hit (melee) or a great hit (projectile).
    Critical,
}

/// A hit roll: attack value, defence value and the margin or quality.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitRoll {
    /// A, kept as a single.
    pub attack: f32,
    pub defence: f64,
    /// A − V truncated toward zero.
    pub margin: i32,
}

impl HitRoll {
    /// The difference A − V.
    pub fn difference(&self) -> f64 {
        f64::from(self.attack) - self.defence
    }

    /// Hit when the margin is above 0, critical above 60.
    pub fn grade(&self) -> Grade {
        if self.margin > 60 {
            Grade::Critical
        } else if self.margin > 0 {
            Grade::Hit
        } else {
            Grade::Miss
        }
    }
}

/// The hit roll of two draws: A = u1 · attack scale + attack bonus (kept as a single), V = u2 · defence
/// scale + defence offset, margin = A − V truncated toward zero.
pub fn hit_roll(
    u1: f64,
    u2: f64,
    attack_scale: f32,
    attack_bonus: f32,
    defence_scale: f32,
    defence_offset: f32,
) -> HitRoll {
    let attack = (u1 * f64::from(attack_scale) + f64::from(attack_bonus)) as f32;
    let defence = u2 * f64::from(defence_scale) + f64::from(defence_offset);
    let margin = (f64::from(attack) - defence).trunc() as i32;
    HitRoll {
        attack,
        defence,
        margin,
    }
}

/// P(a u1 − d u2 + c ≥ k) for independent u1, u2 uniform on [0, 1), a, d ≥ 0.
pub fn probability_at_least(a: f64, d: f64, c: f64, k: f64) -> f64 {
    let t = k - c;
    // P(a x − d y ≥ t) = ∫_0^1 P(y ≤ (a x − t)/d) dx.
    if d <= 0.0 {
        // a x ≥ t.
        return if a <= 0.0 {
            f64::from(u8::from(0.0 >= t))
        } else {
            (1.0 - (t / a).clamp(0.0, 1.0)).clamp(0.0, 1.0)
        };
    }
    if a <= 0.0 {
        return (-t / d).clamp(0.0, 1.0);
    }
    // g(x) = clamp((a x − t)/d, 0, 1): 0 below x0 = t/a, linear up to x1 = (t + d)/a, then 1.
    let x0 = (t / a).clamp(0.0, 1.0);
    let x1 = ((t + d) / a).clamp(0.0, 1.0);
    let linear = a / (2.0 * d) * (x1 * x1 - x0 * x0) - t / d * (x1 - x0);
    linear + (1.0 - x1)
}

/// The probabilities of a melee hit and a critical: a = accuracy + attacker dexterity, d = target dexterity,
/// c = E11 − E12 − the defence modifiers of §4.2.
pub fn melee_probabilities(a: f64, d: f64, c: f64) -> (f64, f64) {
    (
        probability_at_least(a, d, c, 1.0),
        probability_at_least(a, d, c, 61.0),
    )
}

/// The soak of §8.3 and §7.3: no draw when B = 0 and F = 0 (result 0); otherwise two draws u1, u2 (the second also
/// when F = 0) give u1 · B + u2 · F.
pub fn soak_roll(base: f32, extra: f32, mut draw: impl FnMut() -> f64) -> f64 {
    if base == 0.0 && extra == 0.0 {
        return 0.0;
    }
    let u1 = draw();
    let u2 = draw();
    u1 * f64::from(base) + u2 * f64::from(extra)
}

/// The spread of a ranged shot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    /// s = 100 − (100 u + accuracy + DEX).
    pub s: f32,
    /// a_z (degrees) from the second draw, when s > 0.
    pub yaw: f32,
    /// a_x (degrees) from the third draw, when s > 0.
    pub pitch: f32,
    /// Whether the shot turns (s > 0).
    pub turned: bool,
}

/// The spread roll: one draw for s; when s > 0 two more draws u_z then u_x give a_z = (30 u_z − 15) · s/100 and
/// a_x = (30 u_x − 15) · s/100 degrees.
pub fn spread_roll(accuracy: f32, dexterity: f32, mut draw: impl FnMut() -> f64) -> Spread {
    let u = draw();
    let s = (100.0 - (100.0 * u + f64::from(accuracy) + f64::from(dexterity))) as f32;
    if s > 0.0 {
        let uz = draw();
        let ux = draw();
        let k = f64::from(s) / 100.0;
        Spread {
            s,
            yaw: ((30.0 * uz - 15.0) * k) as f32,
            pitch: ((30.0 * ux - 15.0) * k) as f32,
            turned: true,
        }
    } else {
        Spread {
            s,
            yaw: 0.0,
            pitch: 0.0,
            turned: false,
        }
    }
}

/// The chance of a spread, min(1, max(0, (100 − accuracy − DEX)/100)).
pub fn spread_chance(accuracy: f32, dexterity: f32) -> f32 {
    ((100.0 - accuracy - dexterity) / 100.0).clamp(0.0, 1.0)
}
