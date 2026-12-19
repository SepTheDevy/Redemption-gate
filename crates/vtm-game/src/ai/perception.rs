//! Perception and judgement: sight, hiding and detection, friend or foe, ignored targets, threat
//! and power, health and blood thresholds.

use crate::rpg::combat::types::ActorKind;
use crate::rpg::combat::world::Shape;

use super::config::AiConfig;
use super::consts::{Stance, TEAM_NONE, effect};
use super::world::{ActionKind, AiFlag, AiWorld, Id};

/// The 3-D distance of two points.
pub fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The horizontal distance of two points.
pub fn hdist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// The collision radius of a shape (0 without one): the thing's radius of a sphere, cylinder or box.
fn radius(s: &Shape) -> f32 {
    s.radius()
}

/// The gap of two things: the distance minus both collision radii (conventions).
pub fn gap<W: AiWorld + ?Sized>(w: &W, a: Id, b: Id) -> f32 {
    dist(w.position(a), w.position(b)) - radius(&w.shape(a)) - radius(&w.shape(b))
}

/// The eye point of an observer: its position raised by 0.7 × its collision height, or 0.7 × its radius for a
/// shape that is not a cylinder.
pub fn eye<W: AiWorld + ?Sized>(w: &W, a: Id) -> [f32; 3] {
    let p = w.position(a);
    let h = match w.shape(a) {
        Shape::Cylinder { height, .. } => 0.7 * height,
        s => 0.7 * radius(&s),
    };
    [p[0], p[1], p[2] + h]
}

/// The middle of a thing: its position raised by half its height, or half its radius.
pub fn middle<W: AiWorld + ?Sized>(w: &W, t: Id) -> [f32; 3] {
    let p = w.position(t);
    let h = match w.shape(t) {
        Shape::Cylinder { height, .. } => 0.5 * height,
        s => 0.5 * radius(&s),
    };
    [p[0], p[1], p[2] + h]
}

/// A living (`THING_AF_DEAD` clear) actor or player of the observer's world.
pub fn living_actor<W: AiWorld + ?Sized>(w: &W, of: Id, t: Id) -> bool {
    t != 0 && w.exists(t) && w.is_actor(t) && !w.flag(t, AiFlag::Dead) && w.same_world(of, t)
}

/// The detection level of an actor: the combined value of effect type 20 (0..255).
pub fn detection<W: AiWorld + ?Sized>(w: &W, a: Id) -> f32 {
    w.effect_value(a, effect::DETECT)
}

/// The effective hiding level of an actor: h − 5 while it swings an attack or feeds, h − 3 while it casts a
/// discipline (rev 30, Q883: not while it uses an item), h − 1 while it moves, else h; not below 0; 0 for h = 0.
pub fn effective_hiding<W: AiWorld + ?Sized>(w: &W, t: Id) -> f32 {
    let h = w.effect_value(t, effect::HIDE);
    if h <= 0.0 {
        return 0.0;
    }
    let less = match w.action(t).kind {
        ActionKind::Attack | ActionKind::Feed => 5.0,
        ActionKind::Cast => 3.0,
        _ if w.walking(t) => 1.0,
        _ => 0.0,
    };
    (h - less).max(0.0)
}

/// The observer's detection is at least the thing's effective hiding.
pub fn detects<W: AiWorld + ?Sized>(w: &W, a: Id, t: Id) -> bool {
    detection(w, a) >= effective_hiding(w, t)
}

/// Sight: a living actor of the same world, within `range` when given (the range test of the searches),
/// detected, and with line of sight from the eye point to the middle (points less than 0.1 apart always see each
/// other).
pub fn sees<W: AiWorld + ?Sized>(w: &W, a: Id, t: Id, range: Option<f32>) -> bool {
    if !living_actor(w, a, t) {
        return false;
    }
    if let Some(r) = range
        && dist(w.position(a), w.position(t)) > r
    {
        return false;
    }
    if !detects(w, a, t) {
        return false;
    }
    let from = eye(w, a);
    let to = middle(w, t);
    dist(from, to) < 0.1 || w.line_of_sight(from, to)
}

/// The team value an actor shows through effect type 35: its combined value, `TEAM_NONE` without one.
fn team_effect<W: AiWorld + ?Sized>(w: &W, b: Id) -> i32 {
    if w.has_effect(b, effect::TEAM) {
        w.effect_value(b, effect::TEAM) as i32
    } else {
        TEAM_NONE
    }
}

/// Whether actor `a` treats `b` as a friend: equal teams, or `b`'s effect-35 value equals `a`'s team. Not
/// symmetric. Pedestrians and lawmen are friends of an actor of the other team only through effect type 35.
pub fn is_friend<W: AiWorld + ?Sized>(w: &W, a: Id, b: Id) -> bool {
    let ta = w.team(a);
    w.team(b) == ta || team_effect(w, b) == ta
}

/// The thresholds of §7.1 for an actor of a class with stance factor taken from `stance` (1 for everyone who is not
/// a party character: pass `None`).
pub struct Thresholds<'a> {
    pub config: &'a AiConfig,
    pub stance: Option<Stance>,
}

impl Thresholds<'_> {
    fn s_health(&self) -> f32 {
        self.stance.map_or(1.0, Stance::health)
    }

    /// health ≤ `verylowhealth` × maximum × s.
    pub fn very_low_health<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        w.health(a) <= self.config.very_low_health * w.max_health(a) * self.s_health()
    }

    /// health ≤ `lowhealth` × maximum × s.
    pub fn low_health<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        w.health(a) <= self.config.low_health * w.max_health(a) * self.s_health()
    }

    /// blood ≤ bloodpool × `lowblood` × s; for a human mana and manapool.
    pub fn low_blood<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        let p = w.pools(a);
        let (v, pool) = if w.actor_kind(a) == ActorKind::Human {
            (p.mana, p.manapool)
        } else {
            (p.blood, p.bloodpool)
        };
        v <= pool * self.config.low_blood * self.s_health()
    }

    /// A hit of damage x is high when x ≥ `highdamage` × current health × s (attack 0.8, defend 1.8).
    pub fn high_damage<W: AiWorld + ?Sized>(&self, w: &W, a: Id, x: f32) -> bool {
        let s = self.stance.map_or(1.0, Stance::high_damage);
        x >= self.config.high_damage * w.health(a) * s
    }
}

/// The power rating of an actor.
pub fn power_rating<W: AiWorld + ?Sized>(w: &W, a: Id) -> i64 {
    let p = w.power_parts(a);
    let mut r = f64::from(
        p.soak_normal + p.soak_lethal + p.strength + p.dexterity + p.stamina + p.max_health,
    )
    .floor();
    if let Some((damage, accuracy)) = p.weapon {
        r += f64::from(damage);
        r = (r + f64::from(accuracy)).floor();
    }
    let mut r = r as i64;
    if w.actor_kind(a) == ActorKind::Vampire && p.generation <= 13 {
        r += i64::from(14 - p.generation) * 50;
    }
    r += p
        .discipline_levels
        .iter()
        .map(|&l| 10 * i64::from(l + 1))
        .sum::<i64>();
    let max = w.max_health(a);
    let h = if max > 0.0 { w.health(a) / max } else { 0.0 };
    r -= health_penalty(h);
    let b = match w.actor_kind(a) {
        ActorKind::Vampire | ActorKind::Ghoul => {
            let q = w.pools(a);
            (q.blood + 1.0) / (q.bloodpool + 1.0)
        }
        ActorKind::Human => {
            let q = w.pools(a);
            (q.mana + 1.0) / (q.manapool + 1.0)
        }
        ActorKind::Monster => h,
    };
    r - blood_penalty(b)
}

/// The penalty by the health ratio.
pub fn health_penalty(h: f32) -> i64 {
    if h >= 0.95 {
        0
    } else if h > 0.9 {
        25
    } else if h > 0.75 {
        50
    } else if h > 0.5 {
        100
    } else if h > 0.25 {
        150
    } else {
        200
    }
}

/// The penalty by the blood ratio.
pub fn blood_penalty(b: f32) -> i64 {
    if b >= 0.95 {
        0
    } else if b > 0.9 {
        20
    } else if b > 0.75 {
        50
    } else if b > 0.5 {
        75
    } else if b > 0.25 {
        100
    } else {
        150
    }
}

/// The threat category of the sums of power ratings: 0 when `enemies` (P_e) is 0, 7 when it is
/// negative, 1 when `friends` (P_f) is negative and P_e positive (quirk), else by q = P_f / P_e.
pub fn threat_category(friends: i64, enemies: i64) -> u8 {
    if enemies == 0 {
        return 0;
    }
    if enemies < 0 {
        return 7;
    }
    if friends < 0 {
        return 1;
    }
    let q = friends as f64 / enemies as f64;
    if q > 3.0 {
        1
    } else if q > 2.0 {
        2
    } else if q > 1.0 {
        3
    } else if q > 0.9 {
        4
    } else if q > 0.8 {
        5
    } else if q > 0.5 {
        6
    } else {
        7
    }
}
