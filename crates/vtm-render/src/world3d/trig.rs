//! Game trigonometry: quarter-wave tables of sine and tangent rounded to 6
//! decimals, read with linear interpolation, and the angle normalisations.
//!
//! The projection uses the game tangent for the focal length. The camera of the game
//! crate keeps its own copy of these readers (`camera::trig`), which the render crate cannot depend on; both follow
//! the same spec text and the vectors check both.
//!
//! The game's sine and cosine of one angle are not an exact pair: the cosine is read one table step further than the
//! sine. Every camera quantity that the spec computes with "the game's sine and cosine" uses [`sin_cos`].

use std::sync::OnceLock;

/// Table length: a quarter wave in 4096 steps.
const STEPS: usize = 4096;
/// The single nearest 4096 / 90.
pub const STEPS_PER_DEGREE: f32 = 45.511112;

struct Tables {
    sin: Vec<f32>,
    tan: Vec<f32>,
}

fn round6(x: f64) -> f32 {
    ((x * 1e6).round() / 1e6) as f32
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let angle = |k: usize| (k as f64 * 90.0 / STEPS as f64).to_radians();
        Tables {
            sin: (0..STEPS).map(|k| round6(angle(k).sin())).collect(),
            tan: (0..STEPS).map(|k| round6(angle(k).tan())).collect(),
        }
    })
}

/// normalise360: `a` moved into [0, 360) by multiples of 360; a single result of exactly 360 becomes 0.
pub fn normalise360(a: f32) -> f32 {
    if (0.0..360.0).contains(&a) {
        return a;
    }
    if !a.is_finite() {
        return a;
    }
    let k = (f64::from(a) / 360.0).floor();
    let mut r = (f64::from(a) - k * 360.0) as f32;
    if r < 0.0 {
        r += 360.0;
    }
    if r >= 360.0 {
        r -= 360.0;
    }
    r
}

/// normalise180: normalise360, minus 360 when above 180.
pub fn normalise180(a: f32) -> f32 {
    let r = normalise360(a);
    if r > 180.0 { r - 360.0 } else { r }
}

/// The table position of an angle: quadrant q, table index j within the quadrant and fraction φ.
fn position(a: f32) -> (u32, usize, f64) {
    let a = normalise360(a);
    let q = if a < 90.0 {
        0
    } else if a < 180.0 {
        1
    } else if a < 270.0 {
        2
    } else {
        3
    };
    // The product of two singles is exact in a double.
    let w = f64::from(a) * f64::from(STEPS_PER_DEGREE);
    let i = w.floor();
    let phi = f64::from(w as f32) - i;
    let j = (i as i64 - STEPS as i64 * i64::from(q)).clamp(0, STEPS as i64 - 1) as usize;
    (q, j, phi)
}

/// The game's (sine, cosine) of `a` degrees.
pub fn sin_cos(a: f32) -> (f32, f32) {
    let s = &tables().sin;
    let (q, j, phi) = position(a);
    let (p, c) = if j + 1 == STEPS {
        (1.0f32, 0.0f32)
    } else {
        let lerp = |x: f32, y: f32| (f64::from(x) + phi * (f64::from(y) - f64::from(x))) as f32;
        (
            lerp(s[j], s[j + 1]),
            lerp(s[STEPS - 1 - j], s[STEPS - 2 - j]),
        )
    };
    match q {
        0 => (p, c),
        1 => (c, -p),
        2 => (-p, -c),
        _ => (-c, p),
    }
}

/// The game's sine.
pub fn sin(a: f32) -> f32 {
    sin_cos(a).0
}

/// The game's cosine.
pub fn cos(a: f32) -> f32 {
    sin_cos(a).1
}

/// The game's tangent tan_g; `None` at the last step of a quadrant, where the scheme reads past the table
/// (the camera never asks for it).
pub fn tan(a: f32) -> Option<f32> {
    let t = &tables().tan;
    let (q, j, phi) = position(a);
    let lerp = |x: f64, y: f64| (x + phi * (y - x)) as f32;
    if j + 1 >= STEPS {
        None
    } else if q % 2 == 0 {
        Some(lerp(f64::from(t[j]), f64::from(t[j + 1])))
    } else {
        let k = STEPS - 1 - j;
        Some(lerp(-f64::from(t[k]), -f64::from(t[k - 1])))
    }
}
