//! Marks and queued effects of `world` revision 6 as CPU geometry: mark pieces with their turn,
//! clipping, raise and fade, the walk-target marker, lens-flare twinkles (item 2) and halo
//! fades (item 3). The shell pass is §8.1 pass 2 (its level and ramps are `natives thing` §9.1, [`Shell`]).
//!
//! All of this is D (no golden draws it, world open point 11).

use super::splat::{cross, dot, frame_of};
use super::trig;

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: [f64; 3], k: f64) -> [f64; 3] {
    a.map(|x| x * k)
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = dot(a, a).sqrt();
    if l > 0.0 { scale(a, 1.0 / l) } else { a }
}

/// A vertex of a mark piece or marker: position, texture coordinates and diffuse (A, R, G, B word).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectVertex {
    pub pos: [f64; 3],
    pub uv: [f32; 2],
    pub diffuse: u32,
}

/// Mark lifetime of a projectile hit.
pub const MARK_LIFE_MS: f64 = 20_000.0;
/// A mark piece is raised this far above its polygon's plane.
pub const MARK_RAISE: f64 = 0.2;

/// The mark square of size s turned by θ: corners (x, z) in (a, c) coordinates with their texture
/// coordinates, each corner turned to (x·cos θ + z·sin θ, −x·sin θ + z·cos θ) with the game sine and cosine.
pub fn mark_square(s: f64, theta: f32) -> [([f64; 2], [f32; 2]); 4] {
    let h = s / 2.0;
    let (sn, cs) = trig::sin_cos(theta);
    let (sn, cs) = (f64::from(sn), f64::from(cs));
    let turn = |x: f64, z: f64| [x * cs + z * sn, -x * sn + z * cs];
    [
        (turn(h, -h), [0.0, 0.0]),
        (turn(-h, -h), [1.0, 0.0]),
        (turn(-h, h), [1.0, 1.0]),
        (turn(h, h), [0.0, 1.0]),
    ]
}

/// The turned frame (a′, c′) of a receiving polygon with unit normal m for a mark made with normal n: the
/// frame of m relative to (a, n, c), the second form only when m × c is exactly zero or not a number.
pub fn turned_frame(n: [f64; 3], m: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let (a, c) = frame_of(n);
    let mc = cross(m, c);
    if dot(mc, mc) > 0.0 {
        let a2 = unit(mc);
        (a2, cross(a2, m))
    } else {
        let c2 = unit(cross(a, m));
        (cross(m, c2), c2)
    }
}

/// Clips a convex polygon (with texture coordinates) to the half-space where `inside` ≥ 0.
fn clip_half(
    poly: &[([f64; 3], [f32; 2])],
    inside: impl Fn([f64; 3]) -> f64,
) -> Vec<([f64; 3], [f32; 2])> {
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let (p, pu) = poly[i];
        let (q, qu) = poly[(i + 1) % poly.len()];
        let (dp, dq) = (inside(p), inside(q));
        if dp >= 0.0 {
            out.push((p, pu));
        }
        if (dp >= 0.0) != (dq >= 0.0) {
            let t = dp / (dp - dq);
            let lerp = |a: f64, b: f64| a + (b - a) * t;
            out.push((
                [lerp(p[0], q[0]), lerp(p[1], q[1]), lerp(p[2], q[2])],
                [
                    lerp(f64::from(pu[0]), f64::from(qu[0])) as f32,
                    lerp(f64::from(pu[1]), f64::from(qu[1])) as f32,
                ],
            ));
        }
    }
    out
}

/// One mark piece on a receiving polygon: the square of size s turned by θ, made with plane normal n at
/// point P, laid in the polygon's turned frame around Q + ((P − Q)·a) a′ + ((P − Q)·c) c′ (Q the polygon's point
/// nearest to P), clipped to the (convex) polygon in its plane and raised 0.2 along its unit normal m; `None` when
/// fewer than 3 corners are left. Corners start white (diffuse 0xFFFFFFFF).
pub fn mark_piece(
    s: f64,
    theta: f32,
    n: [f64; 3],
    p: [f64; 3],
    polygon: &[[f64; 3]],
    m: [f64; 3],
    q: [f64; 3],
) -> Option<Vec<EffectVertex>> {
    let (a, c) = frame_of(n);
    let (a2, c2) = turned_frame(n, m);
    let pq = sub(p, q);
    let centre = add(add(q, scale(a2, dot(pq, a))), scale(c2, dot(pq, c)));
    let poly: Vec<([f64; 3], [f32; 2])> = mark_square(s, theta)
        .iter()
        .map(|&([x, z], uv)| (add(add(centre, scale(a2, x)), scale(c2, z)), uv))
        .collect();
    let poly = clip_to_polygon(poly, polygon, m)?;
    Some(
        poly.into_iter()
            .map(|(pos, uv)| EffectVertex {
                pos: add(pos, scale(m, MARK_RAISE)),
                uv,
                diffuse: 0xffff_ffff,
            })
            .collect(),
    )
}

/// Clips a convex polygon with texture coordinates, lying in the plane of the convex `polygon` (unit normal m), to
/// that polygon's outline (either winding); `None` when fewer than 3 corners are left.
pub(crate) fn clip_to_polygon(
    mut poly: Vec<([f64; 3], [f32; 2])>,
    polygon: &[[f64; 3]],
    m: [f64; 3],
) -> Option<Vec<([f64; 3], [f32; 2])>> {
    for i in 0..polygon.len() {
        let (e0, e1) = (polygon[i], polygon[(i + 1) % polygon.len()]);
        // Inside: on the polygon's side of the edge (its normal m, counter-clockwise or clockwise alike).
        let edge = sub(e1, e0);
        let inward = cross(m, edge);
        let centre_side = dot(sub(polygon_centre(polygon), e0), inward);
        let sign = if centre_side < 0.0 { -1.0 } else { 1.0 };
        poly = clip_half(&poly, |x| sign * dot(sub(x, e0), inward));
        if poly.len() < 3 {
            return None;
        }
    }
    Some(poly)
}

fn polygon_centre(poly: &[[f64; 3]]) -> [f64; 3] {
    let k = 1.0 / poly.len().max(1) as f64;
    poly.iter().fold([0.0; 3], |acc, &v| add(acc, scale(v, k)))
}

/// A mark piece's remaining fraction after a frame of game step Δ ms with lifetime L; `None` when it is
/// removed (f ≤ 0).
pub fn mark_age(f: f64, step_ms: f64, life_ms: f64) -> Option<f64> {
    let f = f - step_ms / life_ms;
    (f > 0.0).then_some(f)
}

/// A mark piece's diffuse at remaining fraction f: white, fading to black (alpha 255) during the last 2 s.
pub fn mark_diffuse(f: f64, life_ms: f64) -> u32 {
    let left = f * life_ms;
    if left >= 2000.0 {
        return 0xffff_ffff;
    }
    let g = (left / 2000.0 * 255.0).clamp(0.0, 255.0) as u32;
    0xff00_0000 | (g << 16) | (g << 8) | g
}

/// The walk-target marker quad at age `age_s` (real seconds) on a polygon with unit normal n at `point` (§13.5 item
/// 1): `None` from age 1 on.
pub fn walk_marker(point: [f64; 3], n: [f64; 3], age_s: f64) -> Option<[EffectVertex; 4]> {
    let t = age_s.min(1.0);
    if t >= 1.0 {
        return None;
    }
    let s = 31.8 * (1.0 - t) + 0.2;
    let (a, c) = frame_of(n);
    let g = (255.0 * (1.0 - t)) as u32;
    let diffuse = 0xff00_0000 | (g << 16) | (g << 8) | g;
    let v = |x: f64, z: f64, uv: [f32; 2]| EffectVertex {
        pos: add(add(point, scale(a, x)), scale(c, z)),
        uv,
        diffuse,
    };
    Some([
        v(-s, s, [0.0, 1.0]),
        v(s, s, [0.0, 0.0]),
        v(s, -s, [1.0, 0.0]),
        v(-s, -s, [1.0, 1.0]),
    ])
}

/// Every 5,000 ms of game time since the scene began (the first at 5,000 ms) a twinkle of 500 ms:
/// its weight w at scene time `scene_ms` in a frame whose previous frame was at `prev_ms`, `None` outside twinkles.
/// Rev 8: τ counts from the scheduled start; the twinkle is noticed in the first frame at or after it and has w = 0
/// in that frame; it lasts while the time is at most start + 500; w is the game sine of the single
/// angle τ × 0.002 × 180 (0.002 as a single, the product taken exactly, then rounded to a single).
pub fn twinkle_weight(scene_ms: i64, prev_ms: i64) -> Option<f32> {
    if scene_ms < 5000 {
        return None;
    }
    let start = scene_ms - scene_ms % 5000;
    let tau = scene_ms - start;
    if tau > 500 {
        return None;
    }
    if prev_ms < start {
        return Some(0.0);
    }
    // τ ≤ 500 and the single 0.002 have 9 and 24 significant bits: the product with 180 is exact in a double.
    let a = (tau as f64 * f64::from(0.002f32) * 180.0) as f32;
    Some(super::trig::sin(a))
}

/// A twinkle square's half side 28·w (a single) and its colour bytes 255·w rounded to the nearest integer, ties to
/// even.
pub fn twinkle_look(w: f32) -> (f32, u32) {
    let b = (255.0 * f64::from(w)).round_ties_even().clamp(0.0, 255.0) as u32;
    (28.0 * w, (b << 24) | (b << 16) | (b << 8) | b)
}

/// At most this many twinkles and halos are drawn per frame.
pub const MAX_QUEUED: usize = 32;

/// A halo's fade value F after a frame with real step `dt_s`: up by 500·dt while the line of sight is
/// clear, down while blocked, kept in [0, 255].
pub fn halo_fade(f: f64, clear: bool, dt_s: f64) -> f64 {
    let d = 500.0 * dt_s;
    if clear {
        (f + d).min(255.0)
    } else {
        (f - d).max(0.0)
    }
}

/// A halo's colour word (A, R, G, B) from its colour (r, g, b, a on the 0..255 scale) and fade F:
/// each byte × F/255, rounded to the nearest integer, ties to even.
pub fn halo_colour(rgba: [f32; 4], f: f64) -> u32 {
    let byte = |x: f32| {
        (f64::from(x) * f / 255.0)
            .round_ties_even()
            .clamp(0.0, 255.0) as u32
    };
    (byte(rgba[3]) << 24) | (byte(rgba[0]) << 16) | (byte(rgba[1]) << 8) | byte(rgba[2])
}

/// The shell pass's texture factor alpha ⌊level × 255⌋; `None` while the level is 0 or not a number.
pub fn shell_alpha(level: f32) -> Option<u8> {
    (level.is_finite() && level != 0.0).then(|| (level * 255.0).clamp(0.0, 255.0) as u8)
}

/// `SHELL_FLAG_SHELLONLY`: the model's base pass is not drawn, only the shell.
pub const SHELL_ONLY: i32 = 128;
/// `SHELL_FLAG_BOUNCESHELL`: at the end of the ramp `from` and `to` swap once.
pub const SHELL_BOUNCE: i32 = 16384;
/// `SHELL_FLAG_LOOPSHELL`: they swap at every end of the ramp.
pub const SHELL_LOOP: i32 = 32768;

/// The shell of a model: its material, flags and level with
/// the running ramp. The priority bits have no effect (the last `SetShell` wins).
#[derive(Clone, Debug, PartialEq)]
pub struct Shell {
    pub material: String,
    pub flags: i32,
    pub level: f32,
    from: f32,
    to: f32,
    /// The ramp's length in seconds and the time run so far; `None`: no ramp (the level holds).
    ramp: Option<(f32, f32)>,
    /// A swap of `from` and `to` is still due (BOUNCESHELL; LOOPSHELL keeps it).
    bounce: bool,
}

impl Shell {
    /// `SetShell(material, flags, from, to, seconds)`: `seconds` > 0 ramps the level from `from` to `to` (both
    /// clamped to 0..1) over that many seconds; otherwise the level is `to` at once (not clamped) and no swap is due.
    pub fn new(material: &str, flags: i32, from: f32, to: f32, seconds: f32) -> Shell {
        if seconds > 0.0 {
            let (from, to) = (from.clamp(0.0, 1.0), to.clamp(0.0, 1.0));
            Shell {
                material: material.to_owned(),
                flags,
                level: from,
                from,
                to,
                ramp: Some((seconds, 0.0)),
                bounce: flags & (SHELL_BOUNCE | SHELL_LOOP) != 0,
            }
        } else {
            Shell {
                material: material.to_owned(),
                flags,
                level: to,
                from,
                to,
                ramp: None,
                bounce: false,
            }
        }
    }

    /// Whether the base pass of the model is left out (SHELLONLY).
    pub fn shell_only(&self) -> bool {
        self.flags & SHELL_ONLY != 0
    }

    /// One model update of `dt_s` seconds of game time. Returns `false` when the shell ends: a ramp that ends without
    /// a due swap leaves the level at `to`, and a `to` of 0 ends the shell as `EndShell` does.
    pub fn advance(&mut self, dt_s: f32) -> bool {
        let Some((len, t)) = self.ramp else {
            return true;
        };
        let t = t + dt_s.max(0.0);
        if t < len {
            self.level = self.from + (self.to - self.from) * (t / len);
            self.ramp = Some((len, t));
            return true;
        }
        self.level = self.to;
        if self.bounce {
            std::mem::swap(&mut self.from, &mut self.to);
            self.bounce = self.flags & SHELL_LOOP != 0;
            self.ramp = Some((len, 0.0));
            return true;
        }
        self.ramp = None;
        self.to != 0.0
    }
}
