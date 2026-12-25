//! What dark magic takes out of a picture. A veil is a soft ball in the room: walls and people
//! inside it lose light, the haze inside it swallows what lies behind, and colours go to grey.
//! Whatever glows is a lamp instead and belongs into the moving lights of the frame. The sums
//! are in `magic.wgsl`.

/// More at once would look like one large dark, and every veil costs a little at each pixel.
pub const VEILS: usize = 6;
/// Layout of `Magic` in magic.wgsl: one row that counts, then three for each veil.
const ROWS: usize = 1 + 3 * VEILS;
pub const BYTES: u64 = (ROWS * 16) as u64;

/// Put this in front of a shader that shows veils.
pub const WGSL: &str = include_str!("shaders/magic.wgsl");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Veil {
    pub at: [f32; 3],
    /// Where it ends, in world units.
    pub reach: f32,
    /// How much light it takes in its middle, up to one. A rest always stays, so that nobody
    /// gets lost in it.
    pub dark: f32,
    /// How far colours go to grey in its middle, up to one. Pure red resists, and people keep
    /// most of their colour.
    pub drain: f32,
    /// What that grey leans to, ones for a plain grey.
    pub hue: [f32; 3],
    /// How far its dark reaches out along the ground in fingers, up to one.
    pub arms: f32,
    /// Veils with different seeds do not move in step.
    pub seed: f32,
}
impl Default for Veil {
    fn default() -> Self {
        Self {
            at: [0.; 3],
            reach: 0.,
            dark: 0.,
            drain: 0.,
            hue: [1.; 3],
            arms: 0.,
            seed: 0.,
        }
    }
}
impl Veil {
    fn shows(&self) -> bool {
        self.reach > 1. && (self.dark > 0.004 || self.drain > 0.004)
    }
}

/// The rows for the graphics card. Those beyond the limit are left out, so the most important
/// veils belong first.
pub fn pack(veils: &[Veil]) -> [[f32; 4]; ROWS] {
    let mut rows = [[0.; 4]; ROWS];
    let (count, places) = rows.split_at_mut(1);
    let seen = veils.iter().filter(|v| v.shows());
    for (row, v) in places.chunks_exact_mut(3).zip(seen) {
        let ([x, y, z], [r, g, b]) = (v.at, v.hue);
        row[0] = [x, y, z, v.reach];
        row[1] = [r, g, b, v.dark.clamp(0., 1.)];
        row[2] = [v.drain.clamp(0., 1.), v.arms.clamp(0., 1.), v.seed, 0.];
        count[0][0] += 1.;
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_veils_that_show_reach_the_shader() {
        let veil = |x: f32, dark: f32| Veil {
            at: [x, 2., 3.],
            reach: 100.,
            dark,
            ..Veil::default()
        };
        assert_eq!(pack(&[])[0], [0.; 4]);
        let rows = pack(&[veil(1., 0.), veil(5., 0.5), veil(9., 7.)]);
        assert_eq!(rows[0][0], 2.);
        assert_eq!(rows[1], [5., 2., 3., 100.]);
        assert_eq!(rows[2], [1., 1., 1., 0.5]);
        assert_eq!(rows[5][3], 1.);
        let crowd: Vec<_> = (0..40).map(|k| veil(k as f32, 0.4)).collect();
        assert_eq!(pack(&crowd)[0][0], VEILS as f32);
        assert_eq!(std::mem::size_of_val(&pack(&crowd)) as u64, BYTES);
    }
}
