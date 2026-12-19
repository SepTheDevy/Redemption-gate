//! The level of detail of models with a detail block (`world` rev 12 §8.1 "Level of detail",
//! `nod` §6.6): one detail value per model instance that follows the depth term of the model origin,
//! and the triangles of a group at the level that value gives.

/// The render settings of the level of detail (`config` §1.3 `[render]`: `modelLODScale`, `modelLODMinDist`,
/// `modelLODMin`, `modelLODMax`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub scale: f32,
    pub min_dist: f32,
    pub min: f32,
    pub max: f32,
}

impl Default for Settings {
    /// The reference's `[render]` values (0.01, 200, 0, 1).
    fn default() -> Self {
        Settings {
            scale: 0.01,
            min_dist: 200.0,
            min: 0.0,
            max: 1.0,
        }
    }
}

/// How far the depth term must move from the reference depth before the value is recomputed (§8.1; O: the draws fix
/// the 10).
pub const REFERENCE_STEP: f64 = 10.0;

/// The detail state of one model instance (thing): its value d and the reference depth it was computed at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detail {
    pub d: f32,
    pub reference: f64,
}

impl Default for Detail {
    /// A new model instance: d = 1, reference depth 0.
    fn default() -> Self {
        Detail {
            d: 1.0,
            reference: 0.0,
        }
    }
}

impl Detail {
    /// The model is drawn (it passed the box test of §5.3) with depth term `depth` = Q · (z − n) of its origin: when
    /// that differs from the reference depth by more than [`REFERENCE_STEP`], d is recomputed and the depth becomes
    /// the reference. True when it was recomputed.
    pub fn drawn(&mut self, depth: f64, s: &Settings) -> bool {
        if (depth - self.reference).abs() > REFERENCE_STEP {
            self.d = value(depth, s);
            self.reference = depth;
            true
        } else {
            false
        }
    }

    /// The model is drawn by a camera in a cinematic shot: d = 1, clamped, the reference depth kept.
    pub fn shot(&mut self, s: &Settings) {
        self.d = clamp(1.0, s);
    }
}

fn clamp(d: f32, s: &Settings) -> f32 {
    d.max(s.min).min(s.max)
}

/// The detail value of depth term `depth`: with x = (D − m) · s, 1 / (1 + x) for x > 0, else 1, clamped to
/// [`modelLODMin`, `modelLODMax`].
pub fn value(depth: f64, s: &Settings) -> f32 {
    let x = (depth as f32 - s.min_dist) * s.scale;
    clamp(if x > 0.0 { 1.0 / (1.0 + x) } else { 1.0 }, s)
}

/// The level L of a group with minimum vertex count `min` and `count` vertices at detail `d`:
/// ⌊min + (count − min) · d⌋, at least `min` and at most `count`.
pub fn level(min: u16, count: u16, d: f32) -> usize {
    let (min, count) = (f32::from(min.min(count)), f32::from(count));
    let l = (min + (count - min) * d).floor();
    (l.max(min).min(count)) as usize
}

/// The triangles of a group at level `level`: in file order, every index at or above the level replaced by its
/// collapse target (`collapse`, group-local, one entry per vertex of the group), repeatedly, up to the first triangle
/// that becomes degenerate. A target that does not lead below the level ends the walk there.
pub fn faces_at(faces: &[[u16; 3]], collapse: &[u16], level: usize) -> Vec<[u16; 3]> {
    let mut out = Vec::with_capacity(faces.len());
    faces_at_into(faces, collapse, level, &mut out);
    out
}

/// [`faces_at`] into `out` (its old contents replaced, its capacity kept).
pub fn faces_at_into(faces: &[[u16; 3]], collapse: &[u16], level: usize, out: &mut Vec<[u16; 3]>) {
    out.clear();
    let lower = |mut i: u16| {
        let mut steps = 0;
        while usize::from(i) >= level {
            let &next = collapse.get(usize::from(i))?;
            if next >= i || steps > collapse.len() {
                return None;
            }
            i = next;
            steps += 1;
        }
        Some(i)
    };
    for f in faces {
        let (Some(a), Some(b), Some(c)) = (lower(f[0]), lower(f[1]), lower(f[2])) else {
            break;
        };
        if a == b || b == c || a == c {
            break;
        }
        out.push([a, b, c]);
    }
}
