//! The rounded direction of a model's corners on its way to the light.
//!
//! Bodies are built from few flat triangles. Lit triangle by triangle they look cut from plastic. A model knows which
//! way its surface faces at every corner, and its light map coordinates lie idle, so the direction travels in them.

/// Keeps a folded direction far away from every place on a light map. `fast.wgsl` has the same number.
const APART: f64 = 64.0;

/// A direction of any length folded into the light map coordinates of a corner, none without a direction.
pub fn pack(n: [f64; 3]) -> [f32; 2] {
    let sum: f64 = n.iter().map(|c| c.abs()).sum();
    if !(sum > 0.0 && sum.is_finite()) {
        return [0.0; 2];
    }
    let [x, y, z] = n.map(|c| c / sum);
    // The lower half of the ball folds over the edges of the square that the upper half fills.
    let (x, y) = if z < 0.0 {
        ((1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y))
    } else {
        (x, y)
    };
    [(x + APART) as f32, (y + APART) as f32]
}

/// The place on the light map, the first corner of it where a direction lies there instead.
pub fn light_map(uv: [f32; 2]) -> [f32; 2] {
    if f64::from(uv[0]) > APART - 2.0 {
        [0.0; 2]
    } else {
        uv
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `rounded` in `fast.wgsl` does.
    fn unpack(uv: [f32; 2]) -> [f64; 3] {
        let [x, y] = uv.map(|c| f64::from(c) - APART);
        let z = 1.0 - x.abs() - y.abs();
        let back = (-z).max(0.0);
        let n = [x - back.copysign(x), y - back.copysign(y), z];
        let long = n.iter().map(|c| c * c).sum::<f64>().sqrt();
        n.map(|c| c / long)
    }

    #[test]
    fn every_direction_comes_back() {
        for i in 0..40 {
            for j in 0..80 {
                let (up, round) = (f64::from(i) * 0.08 - 1.56, f64::from(j) * 0.0785);
                let n = [up.cos() * round.cos(), up.cos() * round.sin(), up.sin()];
                let uv = pack(n.map(|c| c * 3.7));
                let m = unpack(uv);
                let same: f64 = (0..3).map(|k| n[k] * m[k]).sum();
                assert!(same > 0.999_999, "{n:?} came back as {m:?}");
                assert_eq!(light_map(uv), [0.0; 2]);
            }
        }
    }

    #[test]
    fn light_maps_stay_as_they_are() {
        assert_eq!(pack([0.0; 3]), [0.0; 2]);
        assert_eq!(pack([f64::NAN, 1.0, 0.0]), [0.0; 2]);
        for uv in [[0.0, 0.0], [0.25, 0.75], [1.0, 1.0], [-3.0, 12.0]] {
            assert_eq!(light_map(uv), uv);
        }
        assert!(include_str!("../shaders/fast.wgsl").contains("const APART: f32 = 64.0;"));
    }
}
