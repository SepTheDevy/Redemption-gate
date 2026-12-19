//! Camera path files `.ncp`.
//!
//! Layout: key count K, end time, K key records of 104 bytes. The game refuses a path with 0 or more than 128
//! keys ([`Error::Refused`]).
//!
//! Stale fields: the inverse length and the six coefficient vectors of the last key, and of the
//! first key of every zero-length segment (two consecutive keys at the same position), are left-over values of the
//! writing tool. They are read and kept but carry no meaning ([`Key::stale`]); the accounting books them as reserved.

use super::Error;
use super::bytes::{Accounting, Reader, vec3_at};

/// Key count limit.
pub const MAX_KEYS: u32 = 128;
/// Size of a key record.
pub const KEY_LEN: usize = 104;

/// Labels of the stale fields in the accounting.
pub mod label {
    pub const STALE_LAST: &str = "ncp last key stale fields";
    pub const STALE_ZERO_SEGMENT: &str = "ncp zero-length segment stale fields";
}

/// A key record.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Key {
    pub time: f32,
    pub inv_length: f32,
    pub position: [f32; 3],
    /// Linear, quadratic and cubic terms of the position polynomial.
    pub position_coeffs: [[f32; 3]; 3],
    /// Euler angles in degrees.
    pub angles: [f32; 3],
    pub angle_coeffs: [[f32; 3]; 3],
    /// True when the inverse length and the coefficients are stale (last key, zero-length segment).
    pub stale: bool,
}

/// A parsed camera path.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub end_time: f32,
    pub keys: Vec<Key>,
    pub accounting: Accounting,
}

/// Parses a camera path.
pub fn parse(data: &[u8]) -> Result<Path, Error> {
    let mut r = Reader::new(data);
    let k = r.u32("key count")?;
    if k == 0 || k > MAX_KEYS {
        return Err(Error::Refused(format!("key count {k} (1..{MAX_KEYS})")));
    }
    let end_time = r.f32("end time")?;
    let mut keys = Vec::with_capacity(k as usize);
    for i in 0..k as usize {
        let at = r.pos();
        let last = i + 1 == k as usize;
        // A zero-length segment: the next key's position equals this key's.
        let zero_segment = !last
            && match (r.peek_at(at + 8, 12), r.peek_at(at + KEY_LEN + 8, 12)) {
                (Some(a), Some(b)) => vec3_at(a, 0) == vec3_at(b, 0),
                _ => false,
            };
        let stale = if last {
            Some(label::STALE_LAST)
        } else if zero_segment {
            Some(label::STALE_ZERO_SEGMENT)
        } else {
            None
        };
        let time = r.f32("key time")?;
        let inv = match stale {
            Some(l) => r.reserved(4, l)?,
            None => r.bytes(4, "key inverse length")?,
        };
        let inv_length = super::bytes::f32_at(inv, 0);
        let position = r.vec3("key position")?;
        let coeffs = match stale {
            Some(l) => r.reserved(36, l)?,
            None => r.bytes(36, "key position coefficients")?,
        };
        let position_coeffs = [vec3_at(coeffs, 0), vec3_at(coeffs, 12), vec3_at(coeffs, 24)];
        let angles = r.vec3("key angles")?;
        let coeffs = match stale {
            Some(l) => r.reserved(36, l)?,
            None => r.bytes(36, "key angle coefficients")?,
        };
        let angle_coeffs = [vec3_at(coeffs, 0), vec3_at(coeffs, 12), vec3_at(coeffs, 24)];
        keys.push(Key {
            time,
            inv_length,
            position,
            position_coeffs,
            angles,
            angle_coeffs,
            stale: stale.is_some(),
        });
    }
    Ok(Path {
        end_time,
        keys,
        accounting: r.finish(),
    })
}

impl Path {
    /// Number of zero-length segments.
    pub fn zero_length_segments(&self) -> usize {
        self.keys
            .windows(2)
            .filter(|w| w[0].position == w[1].position)
            .count()
    }

    /// Bounding box of the key positions.
    pub fn position_bbox(&self) -> Option<[f32; 6]> {
        super::bbox(self.keys.iter().map(|k| &k.position))
    }

    /// The data rules of §4 items 1, 2 and 5: key 0 at time 0, times never decrease, the end time equals the last
    /// key's time, no NaN or infinite value; every violation as a message.
    pub fn check_rules(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.keys.first().is_some_and(|k| k.time != 0.0) {
            out.push("key 0 time is not 0".into());
        }
        for (i, w) in self.keys.windows(2).enumerate() {
            if w[1].time < w[0].time {
                out.push(format!("key {} time decreases", i + 1));
            }
        }
        if self.keys.last().is_some_and(|k| k.time != self.end_time) {
            out.push("end time differs from the last key's time".into());
        }
        let finite = |v: &[f32]| v.iter().all(|x| x.is_finite());
        if !self.end_time.is_finite()
            || self.keys.iter().any(|k| {
                !finite(&[k.time, k.inv_length])
                    || !finite(&k.position)
                    || !finite(&k.angles)
                    || !k.position_coeffs.iter().all(|c| finite(c))
                    || !k.angle_coeffs.iter().all(|c| finite(c))
            })
        {
            out.push("NaN or infinite value".into());
        }
        out
    }
}
