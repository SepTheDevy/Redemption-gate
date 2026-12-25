//! The colour mood of a place. A handful of numbers is worked out once into a small colour
//! cube, so the picture pays one lookup per pixel however rich the mood is.

/// Steps along each side of the colour cube.
pub const SIDE: usize = 33;

/// A colour that shadows, middle tones or lights lean towards, and how far they lean.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lean {
    /// As seen on screen.
    pub colour: [f32; 3],
    pub amount: f32,
}

/// Moves one family of hues towards another. Angles are degrees on the OKLab wheel:
/// red 29, orange 57, yellow 110, green 142, cyan 195, blue 264, violet 300, magenta 328.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull {
    pub from: f32,
    pub width: f32,
    pub to: f32,
    pub strength: f32,
    /// What is left of the colour's strength once it has moved.
    pub chroma: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mood {
    pub exposure: f32,
    /// Slope of the curve through the pivot, and the brightness that stays put.
    pub contrast: [f32; 2],
    /// The darkest colour on screen.
    pub black: [f32; 3],
    /// Opens the deepest shadows.
    pub toe: f32,
    /// Strength of colour in shadows, middle tones and lights.
    pub saturation: [f32; 3],
    pub lean: [Lean; 3],
    pub pulls: Vec<Pull>,
    /// The eye loses colour and turns slightly blue where there is hardly any light.
    pub night: f32,
    /// Light that spills around bright things: strength, and the brightness where it starts.
    pub glow: [f32; 2],
    pub glow_tint: [f32; 3],
    pub vignette: f32,
}

impl Default for Mood {
    /// Leaves every colour as it is.
    fn default() -> Self {
        Self {
            exposure: 1.,
            contrast: [1., 0.45],
            black: [0.; 3],
            toe: 0.,
            saturation: [1.; 3],
            lean: [Lean::default(); 3],
            pulls: Vec::new(),
            night: 0.,
            glow: [0., 0.7],
            glow_tint: [1.; 3],
            vignette: 0.,
        }
    }
}

fn step(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn turn(from: f32, to: f32) -> f32 {
    (to - from + 540.).rem_euclid(360.) - 180.
}

/// Screen colour, where light is the square of the value, to OKLab.
pub fn lab(c: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = c.map(|v| v * v);
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn light(c: [f32; 3]) -> [f32; 3] {
    let l = (c[0] + 0.396_337_78 * c[1] + 0.215_803_76 * c[2]).powi(3);
    let m = (c[0] - 0.105_561_346 * c[1] - 0.063_854_17 * c[2]).powi(3);
    let s = (c[0] - 0.089_484_18 * c[1] - 1.291_485_5 * c[2]).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

/// Back to the screen. Colours it cannot show give up strength, never brightness. They give up no more than they
/// must: if they lost it in steps, the light of a torch would lie in rings on the wall.
fn screen([l, a, b]: [f32; 3]) -> [f32; 3] {
    let at = |strength: f32| light([l, a * strength, b * strength]);
    let shown = |rgb: &[f32; 3]| rgb.iter().all(|v| (-0.0005..=1.0005).contains(v));
    let mut rgb = at(1.);
    if !shown(&rgb) {
        let (mut fits, mut over) = (0., 1.);
        for _ in 0..12 {
            let middle = (fits + over) * 0.5;
            if shown(&at(middle)) {
                fits = middle;
            } else {
                over = middle;
            }
        }
        rgb = at(fits);
    }
    rgb.map(|v| v.clamp(0., 1.).sqrt())
}

impl Mood {
    /// One screen colour through the mood. Exposure, glow and vignette belong to the picture
    /// and are applied there.
    pub fn grade(&self, rgb: [f32; 3]) -> [f32; 3] {
        let rgb = rgb.map(|v| v.clamp(0., 1.));
        let [l, a, b] = lab(rgb);
        // Paint and fire are told from a mere tinge of the light by how much of the colour is pure. Yellow
        // paint in the shade has little strength left, but it is as pure as in the sun.
        let (least, most) = (0..3).fold((1_f32, 0_f32), |(lo, hi), i| {
            (lo.min(rgb[i]), hi.max(rgb[i]))
        });
        let pure = step(0.55, 0.85, (most - least) / (most + 0.04));
        let [slope, pivot] = self.contrast;
        let mut l = if l < pivot {
            pivot * (l / pivot).max(0.).powf(slope)
        } else {
            pivot + (1. - pivot) * (1. - (1. - (l - pivot) / (1. - pivot)).max(0.).powf(slope))
        };
        l += self.toe * (1. - step(0., 0.35, l)) * 0.12;
        let (mut hue, mut chroma) = (b.atan2(a).to_degrees(), a.hypot(b));
        for p in &self.pulls {
            let w = (1. - step(p.width * 0.45, p.width, turn(p.from, hue).abs())) * p.strength;
            hue += turn(hue, p.to) * w;
            chroma *= 1. + (p.chroma - 1.) * w;
        }
        let (dark, high) = (1. - step(0.18, 0.5, l), step(0.55, 0.88, l));
        let range = [dark, 1. - dark - high, high];
        chroma *= (0..3).map(|i| self.saturation[i] * range[i]).sum::<f32>();
        let (sin, cos) = hue.to_radians().sin_cos();
        let (mut a, mut b) = (chroma * cos, chroma * sin);
        // Strong colours keep their own hue: a red cape stays red under any moon.
        let plain = 1. - 0.92 * step(0.045, 0.13, chroma).max(pure);
        for (lean, weight) in self.lean.iter().zip(range) {
            if lean.amount <= 0. {
                continue;
            }
            let target = lab(lean.colour);
            let k = (l / target[0].max(0.05)).clamp(0., 1.6);
            let f = weight * lean.amount * plain;
            a += (target[1] * k - a) * f;
            b += (target[2] * k - b) * f;
        }
        if self.night > 0. {
            let plain = 1. - 0.8 * step(0.06, 0.14, chroma).max(pure);
            let n = self.night * (1. - step(0.05, 0.42, l)) * plain;
            a += (-0.036 * l - a) * n;
            b += (-0.09 * l - b) * n;
        }
        let c = screen([l, a, b]);
        std::array::from_fn(|i| self.black[i] + c[i] * (1. - self.black[i]))
    }

    /// Whether the cube would change nothing.
    pub fn plain(&self) -> bool {
        let still = Self {
            exposure: self.exposure,
            glow: self.glow,
            glow_tint: self.glow_tint,
            vignette: self.vignette,
            ..Self::default()
        };
        *self == still
    }

    /// The colour cube, red fastest, as half floats with an unused fourth channel. Several threads share the work, so
    /// that the first frame of a place does not wait for it.
    pub fn table(&self) -> Vec<[u16; 4]> {
        const LAYER: usize = SIDE * SIDE;
        let hands = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
        let layers = SIDE.div_ceil(hands);
        let mut cube = vec![[0; 4]; SIDE * LAYER];
        std::thread::scope(|scope| {
            for (part, cells) in cube.chunks_mut(layers * LAYER).enumerate() {
                scope.spawn(move || {
                    for (i, cell) in cells.iter_mut().enumerate() {
                        let i = part * layers * LAYER + i;
                        let place = [i % SIDE, i / SIDE % SIDE, i / LAYER];
                        let [r, g, b] = self.grade(place.map(|v| v as f32 / (SIDE - 1) as f32));
                        *cell = [half(r), half(g), half(b), half(1.)];
                    }
                });
            }
        });
        cube
    }
}

/// A 16-bit float, rounded to nearest. Values here are small and never infinite.
pub fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32 - 112;
    let mantissa = bits & 0x007f_ffff;
    if exponent >= 31 {
        return sign | 0x7bff;
    }
    if exponent <= 0 {
        if exponent < -10 {
            return sign;
        }
        let m = (mantissa | 0x0080_0000) >> (1 - exponent);
        return sign | ((m + 0x1000) >> 13) as u16;
    }
    sign | (((exponent as u32) << 10) + ((mantissa + 0x1000) >> 13)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhalf(h: u16) -> f32 {
        let (e, m) = ((h >> 10) & 31, f32::from(h & 1023));
        let v = if e == 0 {
            m * 2f32.powi(-24)
        } else {
            (1. + m / 1024.) * 2f32.powi(i32::from(e) - 15)
        };
        if h & 0x8000 == 0 { v } else { -v }
    }

    fn prague() -> Mood {
        let hex = |v: u32| [(v >> 16) & 255, (v >> 8) & 255, v & 255].map(|c| c as f32 / 255.);
        Mood {
            contrast: [1.18, 0.40],
            black: hex(0x05_06_05),
            toe: 0.30,
            saturation: [0.95, 1.05, 1.20],
            lean: [
                Lean {
                    colour: hex(0x1c_21_1d),
                    amount: 0.60,
                },
                Lean {
                    colour: hex(0x75_77_6a),
                    amount: 0.22,
                },
                Lean {
                    colour: hex(0xff_d5_9a),
                    amount: 0.30,
                },
            ],
            pulls: vec![Pull {
                from: 268.,
                width: 80.,
                to: 185.,
                strength: 0.85,
                chroma: 0.42,
            }],
            night: 0.20,
            ..Mood::default()
        }
    }

    #[test]
    fn a_plain_mood_changes_no_colour() {
        let mood = Mood::default();
        assert!(mood.plain() && !prague().plain());
        for c in [
            [0.; 3],
            [1.; 3],
            [0.5; 3],
            [0.8, 0.1, 0.1],
            [0.1, 0.3, 0.9],
            [0.02, 0.05, 0.03],
        ] {
            let out = mood.grade(c);
            for i in 0..3 {
                assert!((out[i] - c[i]).abs() < 0.004, "{c:?} became {out:?}");
            }
        }
    }

    #[test]
    fn greys_never_swap_order() {
        let mood = prague();
        let mut last = -1.;
        for i in 0..=255 {
            let l = lab(mood.grade([i as f32 / 255.; 3]))[0];
            assert!(l >= last - 1e-4, "grey {i} is darker than the one before");
            last = l;
        }
    }

    #[test]
    fn a_red_cape_stays_red_and_a_blue_night_does_not_stay_blue() {
        let hue = |c: [f32; 3]| {
            let [_, a, b] = lab(prague().grade(c));
            (b.atan2(a).to_degrees(), a.hypot(b))
        };
        let (cape, strength) = hue([0.62, 0.10, 0.10]);
        assert!(
            (0. ..50.).contains(&cape) && strength > 0.12,
            "{cape} {strength}"
        );
        let before = lab([0.20, 0.26, 0.45]);
        let (_, left) = hue([0.20, 0.26, 0.45]);
        assert!(left < before[1].hypot(before[2]) * 0.6, "{left}");
    }

    #[test]
    fn yellow_paint_stays_yellow_in_the_shade() {
        let mut mood = prague();
        // The violet night of a street with neon signs.
        mood.pulls.clear();
        for lean in &mut mood.lean {
            *lean = Lean {
                colour: [0.30, 0.22, 0.42],
                amount: 0.5,
            };
        }
        let polar = |[_, a, b]: [f32; 3]| (b.atan2(a).to_degrees(), a.hypot(b));
        for taxi in [[0.66, 0.52, 0.10], [0.33, 0.26, 0.05]] {
            let (hue, strength) = polar(lab(taxi));
            let (seen, left) = polar(lab(mood.grade(taxi)));
            assert!(turn(hue, seen).abs() < 15., "{hue} became {seen}");
            // The contrast of the look makes it darker, which leaves less room for colour.
            assert!(left > strength * 0.7, "{strength} became {left}");
        }
        // The grey wall behind it takes the colour of the night.
        let [_, a, b] = lab(mood.grade([0.33, 0.32, 0.31]));
        assert!(b < -0.01 && a > 0., "{a} {b}");
    }

    #[test]
    fn firelight_fades_without_rings() {
        let mood = prague();
        // From the dark wall to the brightest orange: the screen cannot show the last part of the way.
        let at = |k: usize| mood.grade([1., 0.58, 0.18].map(|v| v * k as f32 / 2000.));
        for k in 0..2000 {
            let (here, next) = (at(k), at(k + 1));
            for i in 0..3 {
                let jump = (next[i] - here[i]).abs();
                assert!(jump < 0.004, "{here:?} is followed by {next:?} at {k}");
            }
        }
    }

    #[test]
    fn the_cube_holds_the_same_colours() {
        let mood = prague();
        let cube = mood.table();
        assert_eq!(cube.len(), SIDE * SIDE * SIDE);
        let c = cube[(20 * SIDE + 12) * SIDE + 7];
        let want = mood.grade([7. / 32., 12. / 32., 20. / 32.]);
        for i in 0..3 {
            assert!((unhalf(c[i]) - want[i]).abs() < 0.001);
        }
        for v in [0., 1e-7, 6e-5, 0.1, 0.5, 1., 1.5, 60000.] {
            assert!((unhalf(half(v)) - v).abs() <= v * 0.0006 + 6e-8, "{v}");
        }
    }
}
