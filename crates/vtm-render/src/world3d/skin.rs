//! Skinning blend of an animated model vertex.
//!
//! A vertex with weight `w` on bone `b` is placed by the bone's skin transform when `w >= 1` (any weight of 1 or more
//! acts as 1), and otherwise by the weighted blend with the parent bone's transform, without clamping: `w = 0` gives
//! the parent alone and a negative weight extrapolates beyond it. The blend is linear in the position, so it is the
//! same in eye coordinates and in clip coordinates.
//!
//! A NaN weight fails `w >= 1` and takes the blend, so the vertex position is NaN. The scene pass drops every triangle
//! with a non-finite vertex (`scene::device_triangles`), as §8.2 recommends.

/// An affine map `p -> M p + t` given as three rows `[m_x, m_y, m_z, t]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub rows: [[f64; 4]; 3],
}

impl Affine {
    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        self.rows
            .map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3])
    }
}

/// The skinned position of a rest-pose point `p` with weight `w` on the bone `own` and its parent `parent`.
///
/// `w` at or above 1 uses `own` alone. Any other weight, including NaN, takes the unclamped blend; a NaN weight
/// therefore gives a NaN position.
pub fn skin_position(p: [f64; 3], w: f64, own: &Affine, parent: &Affine) -> [f64; 3] {
    if w >= 1.0 {
        return own.apply(p);
    }
    let a = own.apply(p);
    let b = parent.apply(p);
    [0, 1, 2].map(|i| w * a[i] + (1.0 - w) * b[i])
}
