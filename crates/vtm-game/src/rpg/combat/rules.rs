//! Pure rules of `combat`: who takes damage, the soak terms, the modifiers, wound levels and
//! their effects, the frenzy gain, the stagger chance, the reach test, the strike frames,
//! the reload, the area-damage fall-off and the explosion script timing.

use super::types::{ActorKind, DamageType, HitKind};
use super::world::Shape;

/// Whether an actor takes a damage at all: health at least 1, not invulnerable, not invulnerable to physical
/// damage against normal / lethal / aggravated, sun and faith only on vampires, amount above 0.
pub fn takes_damage(
    health: f32,
    invul: bool,
    invul_physical: bool,
    kind: ActorKind,
    t: DamageType,
    amount: f32,
) -> bool {
    if health < 1.0 || health.is_nan() || invul {
        return false;
    }
    if invul_physical && t.is_physical() {
        return false;
    }
    if kind != ActorKind::Vampire && matches!(t, DamageType::Sun | DamageType::Faith) {
        return false;
    }
    amount > 0.0
}

/// The soak base B and extra F of a damage type: soak(type), STA, E14, E16 of the actor.
pub fn soak_terms(
    t: DamageType,
    soak: f32,
    stamina: f32,
    human: bool,
    e14: f32,
    e16: f32,
) -> (f32, f32) {
    use DamageType as D;
    match t {
        D::Normal => (soak + stamina + e14, e16),
        D::Lethal => (soak + if human { 0.0 } else { stamina } + e14, e16),
        D::Aggravated => (soak + e14, e16),
        D::Electric | D::Fire | D::Sun | D::Faith | D::Cold => (soak / 2.0 + e14, e16 / 2.0),
        D::Poison | D::Disease => (soak + e14, 0.0),
    }
}

/// The modifiers of §8.4: × 0.75 for a player character hit by a projectile, × 1.5 for faith on a Cappadocian.
pub fn modified_amount(
    amount: f32,
    t: DamageType,
    kind: HitKind,
    victim_is_player: bool,
    cappadocian: bool,
) -> f32 {
    let mut a = amount;
    if victim_is_player && kind == HitKind::Projectile {
        a *= 0.75;
    }
    if t == DamageType::Faith && cappadocian {
        a *= 1.5;
    }
    a
}

/// The wound level of health h of maximum H: 0, 1, 2, 4 or 5 (there is no level 3).
pub fn wound_level(h: f32, max: f32) -> u8 {
    let exact = f64::from(h) / f64::from(max);
    if exact > f64::from(0.69f32) {
        return 0;
    }
    let q = h / max;
    if q > 0.39f32 {
        1
    } else if q > 0.19f32 {
        2
    } else if q > 0.0 {
        4
    } else {
        5
    }
}

/// One wound effect start: name, level, duration in ms (0: the definition's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WoundEffect {
    pub name: &'static str,
    pub level: i32,
    pub duration_ms: i32,
}

/// The effects a wound level starts.
pub fn wound_effects(level: u8) -> Vec<WoundEffect> {
    use super::types::effect::{DMG_DEXTERITY, DMG_MOVESPEED, DMG_STRENGTH};
    let e = |name, level, duration_ms| WoundEffect {
        name,
        level,
        duration_ms,
    };
    match level {
        1 => vec![e(DMG_DEXTERITY, 1, 0)],
        2 => vec![
            e(DMG_DEXTERITY, 2, 0),
            e(DMG_STRENGTH, 2, 0),
            e(DMG_MOVESPEED, 2, 8000),
        ],
        4 => vec![
            e(DMG_DEXTERITY, 3, 0),
            e(DMG_STRENGTH, 3, 0),
            e(DMG_MOVESPEED, 4, 50_000),
        ],
        _ => Vec::new(),
    }
}

/// The frenzy gain of a vampire or ghoul that took amount d:
/// (FR · 0.015 + 0.5) · (2 − 0.015 · BLOOD) · d, × 1.25 for fire, × (1 − 0.008 · WITS) when WITS > 20.
pub fn frenzy_gain(frenzy_rating: f32, blood: f32, wits: f32, t: DamageType, d: f32) -> f32 {
    let mut g = (frenzy_rating * 0.015 + 0.5) * (2.0 - 0.015 * blood) * d;
    if t == DamageType::Fire {
        g *= 1.25;
    }
    if wits > 20.0 {
        g *= 1.0 - 0.008 * wits;
    }
    g
}

/// The stagger chance p = 8 · amount − STA percent, limited to [5, 95]; a stagger happens when p ≥ 100 u.
pub fn stagger_chance(amount: f32, stamina: f32) -> f32 {
    (8.0 * amount - stamina).clamp(5.0, 95.0)
}

/// The reaction throttle: no damage foley and no stagger draw within 3500 ms of the last reaction.
pub const REACTION_THROTTLE_MS: u64 = 3500;

/// Whether a reaction may start at `now` after the last one at `last`.
pub fn reaction_allowed(last: Option<u64>, now: u64) -> bool {
    match last {
        None => true,
        Some(l) => now.saturating_sub(l) >= REACTION_THROTTLE_MS,
    }
}

/// The vertical extent [low, high] of a shape at position z: cylinder [z, z + height], box [z + box bottom,
/// z + box top], sphere [z − radius, z + radius].
pub fn vertical_extent(shape: &Shape, z: f32) -> (f32, f32) {
    match *shape {
        Shape::Cylinder { height, .. } => (z, z + height),
        Shape::Box { min, max, .. } => (z + min[2], z + max[2]),
        Shape::Sphere { radius } => (z - radius, z + radius),
        Shape::None => (z, z),
    }
}

/// The reach test of §3.2: the vertical extents overlap and the horizontal distance minus both radii is at most ρ.
pub fn in_reach(pa: [f32; 3], sa: &Shape, pb: [f32; 3], sb: &Shape, range: f32) -> bool {
    let (a0, a1) = vertical_extent(sa, pa[2]);
    let (b0, b1) = vertical_extent(sb, pb[2]);
    if a1 < b0 || b1 < a0 {
        return false;
    }
    reach_gap(pa, sa, pb, sb) <= range
}

/// The horizontal gap of two things: distance minus both radii.
pub fn reach_gap(pa: [f32; 3], sa: &Shape, pb: [f32; 3], sb: &Shape) -> f32 {
    let dx = pa[0] - pb[0];
    let dy = pa[1] - pb[1];
    (dx * dx + dy * dy).sqrt() - sa.radius() - sb.radius()
}

/// The clip speed of an attack: L / T frames per second for strike time T ≠ 0, else 30; a melee mode is
/// further multiplied by E18.
pub fn attack_fps(frames: f32, strike_time: f32, melee: bool, e18: f32) -> f32 {
    let base = if strike_time != 0.0 {
        frames / strike_time
    } else {
        30.0
    };
    if melee { base * e18 } else { base }
}

/// The update k (1 = the swing frame) in which a clip played at `fps` with frame time `dt` (seconds) reaches tag
/// frame `tag`: the least k with k · fps · dt ≥ tag. The strike falls on tick swing + k − 1.
pub fn tag_update(fps: f32, dt: f32, tag: f32) -> u32 {
    let step = fps * dt;
    if step <= 0.0 {
        return u32::MAX;
    }
    let mut k = ((tag / step).floor() as u32).max(1);
    while (k as f32) * step < tag {
        k += 1;
    }
    while k > 1 && ((k - 1) as f32) * step >= tag {
        k -= 1;
    }
    k
}

/// The next action time after a swing at `now`: now + R for a ranged mode, now + ⌊R / E18⌋ for a melee mode.
pub fn reload_until(now: u64, reload_ms: i32, ranged: bool, e18: f32) -> u64 {
    let r = reload_ms.max(0) as f32;
    let add = if ranged || e18 <= 0.0 {
        r
    } else {
        (r / e18).floor()
    };
    now + add as u64
}

/// The area damage of §11.3 at distance d: (R − d) / R · (max − min) + min.
pub fn blast_damage(radius: f32, d: f32, min: f32, max: f32) -> f32 {
    (radius - d) / radius * (max - min) + min
}

/// Whether a thing of a shape at `p` is reached by a blast sphere of radius R at `c`, and its distance d: the
/// horizontal centre distance for a cylinder, the centre distance for a sphere, 0 for a box.
pub fn blast_reach(c: [f32; 3], radius: f32, p: [f32; 3], shape: &Shape) -> Option<f32> {
    let dx = p[0] - c[0];
    let dy = p[1] - c[1];
    let dz = p[2] - c[2];
    match *shape {
        Shape::Cylinder { radius: r, height } => {
            let h = (dx * dx + dy * dy).sqrt();
            let overlap = c[2] - radius <= p[2] + height && c[2] + radius >= p[2];
            (overlap && h <= radius + r).then_some(h)
        }
        Shape::Sphere { radius: r } => {
            let d = (dx * dx + dy * dy + dz * dz).sqrt();
            (d <= radius + r).then_some(d)
        }
        Shape::Box { min, max, axes, .. } => {
            // `movement` §4.1 (sphere, box): along each box axis the sphere's interval meets the box's interval;
            // the ordering distance of a box is 0.
            let d = [-dx, -dy, -dz];
            let inside = (0..3).all(|k| {
                let a = axes[k];
                let q = d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
                q + radius >= min[k] && q - radius <= max[k]
            });
            inside.then_some(0.0)
        }
        Shape::None => None,
    }
}

/// The frame time of the pinned clock.
pub const FRAME_MS: u64 = 33;

/// The number of frames after its creation frame in which a command at τ ms runs under a fixed frame time, for an
/// explosion first updated in the frame after its creation: ⌈τ / frame⌉, at least 1.
pub fn command_frame(time_ms: i32, frame_ms: u64) -> u64 {
    let t = time_ms.max(0) as u64;
    t.div_ceil(frame_ms).max(1)
}

/// The death motion of §12.1.
pub fn death_motion(staked: bool, fed_on: bool, amount: f32, t: DamageType) -> &'static str {
    if staked {
        "deathstaked"
    } else if fed_on {
        "deathdrained"
    } else if amount > 19.0 {
        "deathquick"
    } else if matches!(t, DamageType::Sun | DamageType::Faith) {
        "deahtsun"
    } else {
        "deathslow"
    }
}

/// The hurt motion key of a weapon class: `hurt` + class (`hurt_onehand` for class 1, …), within the hurt
/// group of the body keys; the caller falls back to `hurt` when the motion set lacks it.
pub fn hurt_key(class: u32) -> u16 {
    super::world::body_key("hurt").unwrap_or(0) + class.min(u32::from(u16::MAX)) as u16
}
