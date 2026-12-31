//! Pose conventions: the orientation built from Euler angles with the
//! game's sine and cosine, the look-at frame of shot mode, the view transform and the approximate-arcsine extraction
//! of the Euler angles that the dump writes.

use super::trig::{normalise360, sin_cos};

/// A world vector (world units, z up).
pub type Vec3 = [f32; 3];

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: Vec3, k: f32) -> Vec3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// a + (b − a)·k.
pub fn lerp(a: Vec3, b: Vec3, k: f32) -> Vec3 {
    add(a, scale(sub(b, a), k))
}

pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn length(a: Vec3) -> f32 {
    dot(a, a).sqrt()
}

/// `a` scaled to unit length; the zero vector stays zero.
pub fn normalise(a: Vec3) -> Vec3 {
    let l = length(a);
    if l > 0.0 { scale(a, 1.0 / l) } else { a }
}

/// Euler angles in degrees, each in [0, 360): x = pitch, y = roll, z = yaw.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Angles {
    pub pitch: f32,
    pub roll: f32,
    pub yaw: f32,
}

impl Angles {
    pub fn new(pitch: f32, roll: f32, yaw: f32) -> Angles {
        Angles { pitch, roll, yaw }
    }

    /// Each component rounded to 1/1000 as the dump writes it.
    pub fn rounded(&self) -> [f64; 3] {
        [
            round3(self.pitch.into()),
            round3(self.roll.into()),
            round3(self.yaw.into()),
        ]
    }
}

/// `x` rounded to the nearest multiple of 1/1000, ties to even.
pub fn round3(x: f64) -> f64 {
    let r = (x * 1000.0).round_ties_even() / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// The camera's own axes in world directions (the columns of the orientation, §1.2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Basis {
    pub right: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
}

impl Default for Basis {
    fn default() -> Basis {
        Basis::IDENTITY
    }
}

impl Basis {
    /// Yaw, pitch and roll 0: forward +y, right +x, up +z.
    pub const IDENTITY: Basis = Basis {
        right: [1.0, 0.0, 0.0],
        forward: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    };

    /// The orientation R = Rz(z)·Rx(x)·Ry(y) with the game's sine and cosine. Not re-orthonormalised.
    ///
    /// Precision (not pinned by the spec; the one that reproduces `ori_extract.tsv`): every product of two sines or
    /// cosines is rounded to a single; the multiplication of such a product by a third factor and the sum of the two
    /// terms are exact, rounded once.
    pub fn from_euler(a: Angles) -> Basis {
        let (sx, cx) = sin_cos(a.pitch);
        let (sy, cy) = sin_cos(a.roll);
        let (sz, cz) = sin_cos(a.yaw);
        let p = |a: f32, b: f32| f64::from(a * b);
        let x = f64::from(sx);
        Basis {
            right: [
                (p(cz, cy) - p(sz, sy) * x) as f32,
                (p(sz, cy) + p(cz, sy) * x) as f32,
                -sy * cx,
            ],
            forward: [-sz * cx, cz * cx, sx],
            up: [
                (p(sz, cy) * x + p(cz, sy)) as f32,
                (p(sz, sy) - p(cz, cy) * x) as f32,
                cy * cx,
            ],
        }
    }

    /// The look-at frame from `eye` towards `target`; `None` when the two points coincide.
    pub fn look_at(eye: Vec3, target: Vec3) -> Option<Basis> {
        let d = sub(target, eye);
        if d == [0.0; 3] {
            return None;
        }
        let f = normalise(d);
        let reference = if f[2].abs() > 0.999 {
            if f[2] > 0.0 {
                [0.0, -1.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            }
        } else {
            [0.0, 0.0, 1.0]
        };
        let right = normalise(cross(f, reference));
        let up = normalise(cross(right, f));
        Some(Basis {
            right,
            forward: f,
            up,
        })
    }

    /// The same view with a tilted horizon. A positive roll lowers the right side of the camera.
    pub fn rolled(self, degrees: f32) -> Basis {
        if degrees == 0. {
            return self;
        }
        let (s, c) = degrees.to_radians().sin_cos();
        Basis {
            right: sub(scale(self.right, c), scale(self.up, s)),
            up: add(scale(self.up, c), scale(self.right, s)),
            ..self
        }
    }

    /// The Euler angles extracted from forward and right, each normalised to [0, 360), not rounded.
    pub fn angles(&self) -> Angles {
        let [rx, ry, rz] = self.right;
        let [fx, fy, fz] = self.forward;
        // h, f_y / h and c are each evaluated in double precision from the single components and rounded once to a
        // single. The spec does not pin this precision; it is the one that reproduces `ori_extract.tsv` and every
        // golden record (the roll near 0 is quantised by the rounding of c, e.g. `lv_otdy` level_loaded: 0.355).
        let (dfx, dfy) = (f64::from(fx), f64::from(fy));
        let h = (dfx * dfx + dfy * dfy).sqrt() as f32;
        let (pitch, roll, yaw);
        if h >= 0.001 {
            let dh = f64::from(h);
            let mut y = acos_approx((dfy / dh) as f32);
            if fx > 0.0 {
                y = -y;
            }
            let mut p = if h >= 1.0 { 0.0 } else { acos_approx(h) };
            if fz < 0.0 {
                p = -p;
            }
            // s = (−f_y, f_x, 0); c = s·(−r) / |s|.
            let c = ((dfy * f64::from(rx) - dfx * f64::from(ry)) / dh) as f32;
            let mut r = if c >= 1.0 {
                0.0
            } else if c <= -1.0 {
                180.0
            } else {
                acos_approx(c)
            };
            if rz > 0.0 {
                r = -r;
            }
            (pitch, roll, yaw) = (p, r, y);
        } else {
            let p = if fz < 0.0 { -90.0 } else { 90.0 };
            let mut r = acos_approx(rx);
            if (-ry > 0.0 && fz > 0.0) || (-ry < 0.0 && fz < 0.0) {
                r = -r;
            }
            (pitch, roll, yaw) = (p, r, 0.0);
        }
        Angles {
            pitch: normalise360(pitch),
            roll: normalise360(roll),
            yaw: normalise360(yaw),
        }
    }

    /// The view transform of a world point: (right, up, depth) coordinates relative to the eye.
    pub fn to_view(&self, eye: Vec3, p: Vec3) -> Vec3 {
        let d = sub(p, eye);
        [dot(d, self.right), dot(d, self.up), dot(d, self.forward)]
    }
}

/// The approximate arcsine A(v) in degrees; intermediate sums are singles.
pub fn asin_approx(v: f32) -> f32 {
    const LIMIT: f32 = 0.707_106_77;
    if v.abs() <= LIMIT {
        let v2 = v * v;
        let v3 = v2 * v;
        let v5 = v3 * v2;
        let v7 = v5 * v2;
        let mut s = v + v3 / 6.0;
        s += 0.075 * v5;
        s += 0.066797 * v7;
        s * (180.0 / std::f32::consts::PI)
    } else {
        let a = 90.0 - asin_approx((1.0 - v * v).max(0.0).sqrt());
        if v < 0.0 { -a } else { a }
    }
}

/// acos′(v) = 90 − A(v).
pub fn acos_approx(v: f32) -> f32 {
    90.0 - asin_approx(v)
}
