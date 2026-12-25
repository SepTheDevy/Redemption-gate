//! One of the five faces of the interface: which shapes it uses, how large
//! they are, and how wide the same text was in the pictures of the game.
use super::source::{Cell, Sign, Source, bytes};
use vtm_formats::nfd;

/// Words of the kind the windows show. The size of a face is chosen so that
/// this text becomes as long as it is in the game's own pictures.
const SAMPLE: &str = "Each weapon costs vitae and two actions. Damage 3 to 12, range 24 m, \
    armour lowers it by one level. The guard walks past the gate at night and hears every \
    step you take. Christof, Wilhelm and Serena follow, 105 of 160 Blood, Initiative 13.";
/// Other typefaces run a little smaller, so that few texts need squeezing.
const OTHER: f32 = 0.97;

/// A character with its way to the next one, in units of the windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Step {
    pub sign: Option<Sign>,
    pub natural: f32,
    /// How far today's picture of it goes. A text never gets longer than that.
    pub limit: f32,
}

pub(super) struct Face {
    pub source: usize,
    /// Units of the windows per unit of the source.
    pub size: f32,
    /// Height of small letters and of capitals, in units of the source.
    pub small: f32,
    pub capital: f32,
    /// How far round letters pass the lines, in units of the source.
    pub beyond: f32,
    limits: Option<Vec<f32>>,
    steps: Vec<Step>,
    /// The widest digit, for numbers in columns.
    pub digit: Step,
}

fn limit(limits: &[f32], c: char) -> f32 {
    let (codes, n) = bytes(c);
    codes[..n].iter().map(|b| limits[usize::from(*b)]).sum()
}

impl Face {
    /// `today` is the picture font this face stands for, `nominal` its size in
    /// case the game data lacks it.
    pub fn new(
        (index, source): (usize, &Source),
        today: Option<&nfd::Font>,
        nominal: f32,
        same: bool,
    ) -> Self {
        let limits: Option<Vec<f32>> = today.map(|f| {
            let of = |c| (f.glyph(c), f.glyph(c).present());
            (0..=255)
                .map(|c| {
                    if of(c).1 {
                        of(c).0.advance.max(0) as f32
                    } else {
                        0.
                    }
                })
                .collect()
        });
        let mut size = nominal;
        if let Some(l) = &limits {
            let sum = |f: &dyn Fn(char) -> f32| SAMPLE.chars().map(f).sum::<f32>();
            let natural = sum(&|c| source.cell(c).advance);
            let wanted = sum(&|c| limit(l, c));
            if natural > 0. && wanted > 0. {
                size = wanted / natural * if same { 1. } else { OTHER };
            }
        }
        let round = -source.lowest('o').min(0.);
        let mut face = Self {
            source: index,
            size,
            small: source.height('x'),
            capital: source.height('H'),
            beyond: round * 1.3,
            limits,
            steps: vec![],
            digit: Step {
                sign: None,
                natural: 0.,
                limit: 0.,
            },
        };
        face.steps = (0..=255u8).map(|c| face.find(source, c.into())).collect();
        let digits = &face.steps[usize::from(b'0')..=usize::from(b'9')];
        let most = |f: fn(&Step) -> f32| digits.iter().map(f).fold(0., f32::max);
        face.digit.natural = most(|s| s.natural);
        face.digit.limit = most(|s| s.limit);
        face
    }

    fn find(&self, source: &Source, c: char) -> Step {
        let (sign, natural) = if c.is_control() {
            (None, 0.)
        } else {
            let Cell { sign, advance } = source.cell(c);
            (Some(sign), advance * self.size)
        };
        Step {
            sign,
            natural,
            limit: match &self.limits {
                Some(l) => limit(l, c),
                None => natural,
            },
        }
    }

    pub fn step(&self, source: &Source, c: char) -> Step {
        match self.steps.get(c as usize) {
            Some(s) => *s,
            None => self.find(source, c),
        }
    }
}

/// Moves the lines on which letters stand and end to whole pixels, so that
/// small text has clean edges above and below. Only heights change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rise {
    /// Pixels per unit of the source.
    pub scale: f32,
    /// Height of small letters and capitals, in units of the source.
    pub from: [f32; 2],
    /// The same in pixels.
    pub to: [f32; 2],
    /// How far a round letter may pass a line and still end on it.
    pub beyond: f32,
}

/// Small letters higher than this many pixels are sharp enough by themselves.
const LARGE: f32 = 26.;

impl Rise {
    pub fn new(face: &Face, scale: f32) -> Self {
        let from = [face.small, face.capital.max(face.small)];
        let exact = from.map(|v| v * scale);
        let snap = from[0] > 0. && (3. ..LARGE).contains(&exact[0]);
        Self {
            scale,
            from,
            to: if snap { exact.map(f32::round) } else { exact },
            beyond: if snap && face.beyond * scale < 0.6 {
                face.beyond
            } else {
                0.
            },
        }
    }

    pub fn y(&self, y: f32) -> f32 {
        let ([small, capital], [s, c], b) = (self.from, self.to, self.beyond);
        if y < -b {
            return y * self.scale;
        }
        if y <= 0. || small <= 0. {
            return if b > 0. { y.max(0.) } else { y } * self.scale;
        }
        let between = |y: f32, (y0, y1): (f32, f32), (p0, p1): (f32, f32)| {
            p0 + (p1 - p0) * ((y - y0) / (y1 - y0).max(1e-6)).clamp(0., 1.)
        };
        if y <= small + b {
            between(y, (0., small), (0., s))
        } else if y <= capital + b {
            between(y, (small + b, capital), (s, c))
        } else {
            c + (y - capital - b) * self.scale
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rise(scale: f32) -> Rise {
        let face = Face {
            source: 0,
            size: 1.,
            small: 5.38,
            capital: 7.36,
            beyond: 0.2,
            limits: None,
            steps: vec![],
            digit: Step {
                sign: None,
                natural: 0.,
                limit: 0.,
            },
        };
        Rise::new(&face, scale)
    }

    #[test]
    fn small_text_ends_on_whole_pixels_and_keeps_its_order() {
        let r = rise(1.);
        assert_eq!(
            [r.y(0.), r.y(-0.1), r.y(5.38), r.y(5.5), r.y(7.4)],
            [0., 0., 5., 5., 7.]
        );
        assert_eq!(r.y(-2.), -2., "tails keep their length");
        for r in [rise(1.), rise(1.5), rise(2.), rise(9.)] {
            let all: Vec<f32> = (-300..1000).map(|i| r.y(i as f32 / 100.)).collect();
            assert!(all.windows(2).all(|w| w[1] >= w[0]), "{r:?}");
        }
        let large = rise(9.);
        assert!((large.y(5.) - 45.).abs() < 1e-3, "large letters stay exact");
        assert!((large.y(9.) - 81.).abs() < 1e-3);
    }
}
