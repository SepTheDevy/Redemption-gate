//! Cinematic shot geometry.
//!
//! The shot directions are verified against the goldens; rev 5: the head points of the shots set up in a location's
//! start tick (the target's standard motion at frame 0, `animation` §8.5) give the dumped eyes
//! (`shot_heads.tsv`); the shots built after the first update stay unverified (open point 3).

use super::pose::{Vec3, add, cross, length, lerp, normalise, scale, sub};
use super::trig::{sin, sin_cos, tan};

/// α and β of §8.4.
pub const ALPHA: f32 = 16.917294;
#[allow(clippy::excessive_precision)] // the spec's value, as written
pub const BETA: f32 = 22.556391;
/// The vertical component ε of the eye direction per rise 0…4.
pub const RISE: [f32; 5] = [-0.3, -0.25, 0.1, 0.5, 0.7];

/// The inputs of one target: its position and head point H; for a one-target shot also its right and
/// forward axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub pos: Vec3,
    pub head: Vec3,
    pub right: Vec3,
    pub forward: Vec3,
}

/// The geometry of one shot kind: aim Q, centre C, camera direction ŵ, near N, far F and the ramp R.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub fov: f32,
    pub aim: Vec3,
    pub centre: Vec3,
    pub dir: Vec3,
    pub near: f32,
    pub far: f32,
    pub ramp: [f32; 5],
}

/// τ(a) = 2·tan_g(a).
fn tau(a: f32) -> f32 {
    2.0 * tan(a).unwrap_or(f32::INFINITY)
}

/// rot_z(v, θ): v turned by θ degrees counter-clockwise seen from above, with the game's sine and cosine.
pub fn rot_z(v: Vec3, theta: f32) -> Vec3 {
    let (s, c) = sin_cos(theta);
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
}

fn quarter(n: f32, f: f32) -> [f32; 5] {
    [n, n + (f - n) / 4.0, n + (f - n) / 2.0, f, 2.0 * f]
}

fn mid(a: Vec3, b: Vec3) -> Vec3 {
    scale(add(a, b), 0.5)
}

fn up(h: f32) -> Vec3 {
    [0.0, 0.0, h]
}

/// The geometry of a two-target shot of kind 1–9.
pub fn two_targets(kind: u8, a: &Target, b: &Target) -> Option<Geometry> {
    let (pa, pb, ha, hb) = (a.pos, b.pos, a.head, b.head);
    let h_a = 1.2 * (ha[2] - pa[2]);
    let h_b = 1.2 * (hb[2] - pb[2]);
    let h_m = (h_a + h_b) / 2.0;
    let m1 = mid(ha, hb);
    let m2 = mid(pa, pb);
    let lambda = length(sub(pb, pa));
    let sigma = normalise(cross(sub(pb, pa), [0.0, 0.0, 1.0]));
    // `camera` rev 6 §8.4: the game sines, the products rounded to singles in this order.
    let v = lambda * sin(97.5) / sin(45.0);
    let w = v * sin(22.5) / sin(120.0);
    let w_far = w * sin(37.5) / sin(22.5);
    // A + (B − A)(Λ − w)/Λ: the point at distance w before B on the segment from A.
    let along = |from: Vec3, to: Vec3| {
        if lambda > 0.0 {
            lerp(from, to, (lambda - w) / lambda)
        } else {
            from
        }
    };
    let ta = tau(ALPHA);
    let tb = tau(BETA);
    let (fov, theta, aim, centre, near, far, ramp): (
        f32,
        f32,
        Vec3,
        Vec3,
        f32,
        f32,
        Option<[f32; 5]>,
    ) = match kind {
        1 => {
            let c = add(along(pa, pb), up(h_m / 2.0));
            let n = 0.2 * h_a / ta;
            let f = w_far;
            (
                45.0,
                -60.0,
                hb,
                c,
                n,
                f,
                Some([n, (n + f) / 2.0, f, 1.5 * f, 2.0 * f]),
            )
        }
        2 => {
            let q = mid(m1, m2);
            let n = 1.2 * lambda / tau(27.5);
            (55.0, 0.0, q, q, n, 4.0 * n, None)
        }
        3 => {
            let q = add(along(pb, pa), up(h_m / 2.0));
            (45.0, 60.0, q, q, w_far, 2.0 * w_far, None)
        }
        4 => (45.0, -60.0, ha, m1, 0.2 * h_a / ta, h_a / ta, None),
        5 => (45.0, 60.0, hb, m1, 0.2 * h_b / ta, h_b / ta, None),
        6 => (
            60.0,
            90.0,
            ha,
            add(pa, up(h_a / 2.0)),
            0.2 * h_a / tb,
            h_a / tb,
            None,
        ),
        7 => (60.0, -90.0, hb, mid(hb, pb), 0.2 * h_b / tb, h_b / tb, None),
        8 => {
            let q = add(ha, scale(normalise(sub(hb, ha)), 0.2 * h_a));
            (45.0, 0.0, q, mid(ha, pa), 0.2 * h_a / ta, h_a / ta, None)
        }
        9 => (45.0, 0.0, hb, mid(hb, pb), 0.2 * h_a / ta, h_a / ta, None),
        _ => return None,
    };
    Some(Geometry {
        fov,
        aim,
        centre,
        dir: rot_z(sigma, theta),
        near,
        far,
        ramp: ramp.unwrap_or_else(|| quarter(near, far)),
    })
}

/// The geometry of a one-target shot of kind 1–9.
pub fn one_target(kind: u8, a: &Target) -> Option<Geometry> {
    let (pa, ha) = (a.pos, a.head);
    let h_a = 1.25 * (ha[2] - pa[2]);
    let sigma = a.right;
    let phi = a.forward;
    let c = mid(ha, pa);
    let ta = tau(ALPHA);
    let tb = tau(BETA);
    let (n1, f1) = (0.2 * h_a / ta, h_a / ta);
    let (fov, dir, aim, centre, near, far) = match kind {
        1 => (45.0, rot_z(sigma, -50.0), ha, c, n1, f1),
        2 => {
            let t = tau(22.5);
            (45.0, sigma, ha, c, h_a / t, 4.0 * h_a / t)
        }
        3 => (45.0, rot_z(sigma, 50.0), ha, c, n1, f1),
        4 => (45.0, rot_z(sigma, -60.0), ha, ha, n1, f1),
        5 => (45.0, rot_z(sigma, 60.0), ha, ha, n1, f1),
        6 => {
            let (n, f) = (0.25 * h_a / tb, h_a / tb);
            return Some(Geometry {
                fov: 60.0,
                aim: ha,
                centre: c,
                dir: rot_z(sigma, 90.0),
                near: n,
                far: f,
                ramp: [n, n + 0.35 * (f - n), n + 0.75 * (f - n), f, 2.0 * f],
            });
        }
        7 => (60.0, scale(phi, -1.0), ha, c, 0.2 * h_a / tb, h_a / tb),
        8 => (45.0, sigma, add(ha, scale(phi, 0.2 * h_a)), c, n1, f1),
        9 => (45.0, sigma, sub(ha, scale(phi, 0.2 * h_a)), c, n1, f1),
        _ => return None,
    };
    Some(Geometry {
        fov,
        aim,
        centre,
        dir,
        near,
        far,
        ramp: quarter(near, far),
    })
}

impl Geometry {
    /// The target look point P and eye E of a shot for a ramp step, rise and mirror flag.
    pub fn look_and_eye(&self, step: u8, rise: u8, mirror: bool) -> (Vec3, Vec3) {
        let r = self.ramp[usize::from(step.min(4))];
        let nu = r.clamp(self.near.min(self.far), self.far.max(self.near));
        let look = if self.far != self.near {
            lerp(
                self.aim,
                self.centre,
                (nu - self.near) / (self.far - self.near),
            )
        } else {
            self.aim
        };
        let w = if mirror {
            scale(self.dir, -1.0)
        } else {
            self.dir
        };
        let d = normalise(add(w, [0.0, 0.0, RISE[usize::from(rise.min(4))]]));
        (look, add(look, scale(d, r)))
    }
}
