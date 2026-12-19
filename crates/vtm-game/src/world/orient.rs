//! Orientation: the table sine and cosine, the rotation matrix of modifier id 1, and the reported angles.

use std::sync::OnceLock;

/// Table entries per quadrant.
const STEPS: usize = 4096;
/// δ = 90° / 4096 (exact in single precision).
const DELTA: f32 = 90.0 / STEPS as f32;

/// The rows r0, r1, r2 of a thing's rotation.
pub type Matrix = [[f32; 3]; 3];

/// The identity rotation.
pub const IDENTITY: Matrix = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// t_k = sin(k·δ) rounded to 6 decimal places, stored as single precision, k = 0 .. 4095.
fn table() -> &'static [f32; STEPS] {
    static TABLE: OnceLock<[f32; STEPS]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = [0.0f32; STEPS];
        for (k, slot) in t.iter_mut().enumerate() {
            let s = crate::maths::sin((k as f64 * (90.0 / STEPS as f64)).to_radians());
            *slot = ((s * 1e6).round() / 1e6) as f32;
        }
        t
    })
}

/// The table sine and cosine of an angle in degrees.
pub fn sin_cos(a: f32) -> (f32, f32) {
    let t = table();
    let mut a = a % 360.0;
    if a < 0.0 {
        a += 360.0;
    }
    if a >= 360.0 {
        a -= 360.0;
    }
    let q = ((a / 90.0).floor() as i32).clamp(0, 3);
    let u = a / DELTA;
    let fl = u.floor();
    let f = u - fl;
    let i = (fl as i32 - STEPS as i32 * q).clamp(0, STEPS as i32 - 1) as usize;
    let last = i == STEPS - 1;
    // L(i) and the q = 0 cosine expression (one table step ahead).
    let (l, c0) = if last {
        (1.0, 0.0)
    } else {
        let l = t[i] + (t[i + 1] - t[i]) * f;
        let j = STEPS - 1 - i;
        let c0 = t[j] + (t[j - 1] - t[j]) * f;
        (l, c0)
    };
    match q {
        0 => (l, c0),
        1 => (c0, -l),
        2 => (-l, -c0),
        _ => (-c0, l),
    }
}

/// The rotation of Euler angles (x, y, z) in degrees, modifier id 1.
pub fn matrix_of_euler(angles: [f32; 3]) -> Matrix {
    let (sx, cx) = sin_cos(angles[0]);
    let (sy, cy) = sin_cos(angles[1]);
    let (sz, cz) = sin_cos(angles[2]);
    let [sx, cx, sy, cy, sz, cz] = [sx, cx, sy, cy, sz, cz].map(f64::from);
    let m = [
        [cy * cz, cy * sz, -sy],
        [sy * sx * cz - cx * sz, sy * sx * sz + cx * cz, cy * sx],
        [sy * cx * cz + sx * sz, sy * cx * sz - sx * cz, cx * cy],
    ];
    m.map(|r| r.map(|v| v as f32))
}

/// The rotation stored in a place record (nine reals: r0, r1, r2), used as stored.
pub fn matrix_of_rows(v: [f32; 9]) -> Matrix {
    [[v[0], v[1], v[2]], [v[3], v[4], v[5]], [v[6], v[7], v[8]]]
}

/// The series arcsine A(x) in degrees.
fn series_asin(x: f64) -> f64 {
    fn p(v: f64) -> f64 {
        v + v.powi(3) / 6.0 + 0.075 * v.powi(5) + 0.066797 * v.powi(7)
    }
    let ax = x.abs();
    let a = if ax <= f64::from(0.707_106_77f32) {
        p(ax).to_degrees()
    } else {
        90.0 - p((1.0 - x * x).max(0.0).sqrt()).to_degrees()
    };
    if x < 0.0 { -a } else { a }
}

fn reduce(a: f64) -> f64 {
    let r = a.rem_euclid(360.0);
    if r >= 360.0 { 0.0 } else { r }
}

/// The reported angles (pitch, roll, yaw) of a rotation, each in [0°, 360°).
pub fn reported(m: &Matrix) -> [f64; 3] {
    let [fx, fy, fz] = m[1].map(f64::from);
    let [nx, ny, nz] = m[0].map(|v| -f64::from(v));
    let h = (fx * fx + fy * fy).sqrt();
    let (mut pitch, roll, yaw);
    if h >= 0.001 {
        let y = 90.0 - series_asin(fy / h);
        yaw = if fx > 0.0 { -y } else { y };
        pitch = if h >= 1.0 { 0.0 } else { 90.0 - series_asin(h) };
        let k = (-fy * nx + fx * ny) / h;
        let r = if k >= 1.0 {
            0.0
        } else if k <= -1.0 {
            180.0
        } else {
            90.0 - series_asin(k)
        };
        roll = if nz < 0.0 { -r } else { r };
    } else {
        pitch = 90.0;
        yaw = 0.0;
        let r = 90.0 - series_asin(-nx);
        roll = if (ny > 0.0 && fz > 0.0) || (ny < 0.0 && fz < 0.0) {
            -r
        } else {
            r
        };
    }
    if fz < 0.0 {
        pitch = -pitch;
    }
    [reduce(pitch), reduce(roll), reduce(yaw)]
}

/// The rotation of reported angles (pitch, roll, yaw) written back through the `camera` §1.2 composition (rows:
/// right, forward, up): R_rt of `load` §8.3 rev 8 when the angles are the reported angles of an actor's
/// bring-alive rotation (e.g. (0, 0, 315) reports 1.121, 1.121, 315.023 and its R_rt 1.602, 1.602, 315.045).
pub fn matrix_of_composition(angles: [f32; 3]) -> Matrix {
    let b = crate::camera::pose::Basis::from_euler(crate::camera::pose::Angles::new(
        angles[0], angles[1], angles[2],
    ));
    [b.right, b.forward, b.up]
}

/// R_rt of `load` §8.3 rev 8: the composition of the reported angles of a rotation (one round trip).
pub fn round_trip(m: &Matrix) -> Matrix {
    matrix_of_composition(reported(m).map(|v| v as f32))
}
