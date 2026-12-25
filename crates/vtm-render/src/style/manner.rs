//! The numbers of a look that the shaders read, in the layout of `Manner` in manner.wgsl.
use super::Style;

/// Put this in front of a shader that uses the look.
pub const WGSL: &str = include_str!("../shaders/manner.wgsl");
const ROWS: usize = 8;
pub const BYTES: u64 = ROWS as u64 * 16;
/// The row with colour and density of the even air.
pub const AIR: usize = 5;

/// People carry their own shading from the engine, so less of it may stay before the lamps
/// around them take over.
const PEOPLE: f32 = 0.85;
/// Brightness of painted light that a change of contrast leaves alone, as linear light.
pub(super) const PIVOT: f32 = 0.18;

/// What a place brings along, for everything its look does not say.
#[derive(Clone, Copy, Debug)]
pub struct Plain {
    /// Colour of the air and how much of the view it hides per world unit.
    pub haze: [f32; 3],
    pub density: f32,
    /// Brightness of the light from everywhere.
    pub fill: f32,
}

impl Style {
    /// Whether a look was written for the place at all.
    pub fn dressed(&self) -> bool {
        *self != Self::default()
    }

    pub fn manner(&self, plain: &Plain) -> [[f32; 4]; ROWS] {
        let row = |[a, b, c]: [f32; 3], d| [a, b, c, d];
        let paint = self.painted;
        let key = self.key.tone.map(|t| t.colour.map(|c| c * t.power));
        // Only the hue counts, the place says how bright it is.
        let fill = self.fill.colour.unwrap_or(plain.haze);
        let bright = plain.fill * self.fill.power / luma(fill).max(1e-4);
        [
            row(paint.colour, paint.lean),
            [paint.keep, paint.keep * PEOPLE, paint.contrast - 1., PIVOT],
            row(key.unwrap_or_default(), f32::from(key.is_some())),
            row(fill.map(|c| c * bright), self.clearing),
            row(
                self.rim.colour.map(|c| c * self.rim.power),
                f32::from(self.dressed()),
            ),
            row(
                self.haze.colour.unwrap_or(plain.haze),
                plain.density * self.haze.power,
            ),
            [
                self.ground.wet,
                self.ground.puddles,
                self.ground.streaks,
                self.ground.snow,
            ],
            [self.halos, 1., 1., self.mood.exposure],
        ]
    }
}

fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{Gain, Key, Tone};

    const PLACE: Plain = Plain {
        haze: [0.1, 0.2, 0.3],
        density: 0.001,
        fill: 0.05,
    };

    #[test]
    fn numbers_match_the_shader() {
        use wgpu::naga;
        let module = naga::front::wgsl::parse_str(WGSL).unwrap();
        let mut layouts = naga::proc::Layouter::default();
        layouts.update(module.to_ctx()).unwrap();
        let (handle, _) = module
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some("Manner"))
            .unwrap();
        assert_eq!(u64::from(layouts[handle].size), BYTES);
    }

    #[test]
    fn a_place_without_a_look_keeps_its_own_light() {
        let [_, _, key, fill, rim, haze, ..] = Style::default().manner(&PLACE);
        assert_eq!(key, [0.; 4]);
        assert_eq!(rim[3], 0.);
        assert_eq!(haze, [0.1, 0.2, 0.3, 0.001]);
        assert!((luma([fill[0], fill[1], fill[2]]) - 0.05).abs() < 1e-6);
        assert!((fill[2] / fill[0] - 3.).abs() < 1e-4);
    }

    #[test]
    fn a_look_replaces_moon_and_fill() {
        let look = Style {
            key: Key {
                tone: Some(Tone {
                    colour: [0.5, 0.25, 1.],
                    power: 2.,
                }),
                from: None,
            },
            fill: Gain {
                power: 3.,
                colour: Some([0.4; 3]),
                ..Gain::default()
            },
            ..Style::default()
        };
        let [_, _, key, fill, rim, ..] = look.manner(&PLACE);
        assert_eq!(key, [1., 0.5, 2., 1.]);
        assert!(
            (fill[0] - 0.15).abs() < 1e-6 && fill[0] == fill[2],
            "{fill:?}"
        );
        assert_eq!(rim[3], 1.);
    }
}
