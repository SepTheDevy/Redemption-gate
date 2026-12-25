//! Small coloured ornaments: diamonds, dots, coins. Painted once for each
//! number of pixels, with the light from the upper left.
use render::ui2d::premultiply;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::gate) enum Stud {
    /// Garnet in a silver edge: headings, tabs, rules, groups.
    Garnet,
    /// The same without light, for what is spent.
    Hollow,
    /// Garnet in a thin pale edge: an action.
    Action,
    /// Blue stone: willpower.
    Will,
    WillGone,
    /// Large silver diamond below the gem at the top of a chief window.
    Crest,
    /// A round point of a value.
    Dot,
    DotGone,
    /// A point that a thing or a power adds.
    DotMore,
    /// Silver coin.
    Coin,
    /// Something new.
    New,
    /// The knob of a switch that is off.
    Knob,
}

type Rgb = [f32; 3];
fn rgb(c: u32) -> Rgb {
    [c >> 16 & 255, c >> 8 & 255, c & 255].map(|v| v as f32)
}
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t.clamp(0., 1.))
}
/// Colours along a way from 0 to 1.
fn along(stops: &[(f32, u32)], t: f32) -> Rgb {
    let after = stops.iter().position(|s| s.0 >= t);
    match after {
        Some(0) | None => {
            let end = if after.is_some() {
                stops.first()
            } else {
                stops.last()
            };
            rgb(end.map_or(0, |s| s.1))
        }
        Some(i) => {
            let (a, b) = (stops[i - 1], stops[i]);
            mix(rgb(a.1), rgb(b.1), (t - a.0) / (b.0 - a.0).max(0.001))
        }
    }
}

/// How a stud is made: its form, the edge and the light inside. Lengths are
/// parts of half its side.
struct Make {
    round: bool,
    /// Dark line around it.
    dark: f32,
    edge: (f32, &'static [(f32, u32)]),
    inside: &'static [(f32, u32)],
    /// Strength of what is inside, 1 is solid.
    fill: f32,
}

impl Stud {
    fn make(self) -> Make {
        const SILVER: &[(f32, u32)] = &[(0., 0xf3f2f8), (1., 0xcfceda)];
        const DULL: &[(f32, u32)] = &[(0., 0x8e8d9d), (1., 0x8e8d9d)];
        const NIGHT: &[(f32, u32)] = &[(0., 0x0c0b11), (1., 0x0b0a10)];
        const RUBY: &[(f32, u32)] = &[(0., 0xf0657f), (0.45, 0xa51733), (1., 0x5d0c1e)];
        let diamond = |edge, inside| Make {
            round: false,
            dark: 0.,
            edge: (0.2, edge),
            inside,
            fill: 1.,
        };
        let dot = |edge, inside| Make {
            round: true,
            dark: 0.,
            edge: (0.2, edge),
            inside,
            fill: 1.,
        };
        match self {
            Self::Garnet => diamond(SILVER, RUBY),
            Self::Hollow => diamond(DULL, NIGHT),
            Self::Action => Make {
                edge: (0.12, &[(0., 0xffb9c5), (1., 0xd9788b)]),
                ..diamond(SILVER, RUBY)
            },
            Self::Will => Make {
                edge: (0.12, &[(0., 0xdfeaff), (1., 0x8ba5cc)]),
                ..diamond(SILVER, &[(0., 0xc6dcff), (0.45, 0x5f86bd), (1., 0x2f4a78)])
            },
            Self::WillGone => Make {
                edge: (0.12, &[(0., 0x5b6b85), (1., 0x5b6b85)]),
                ..diamond(DULL, NIGHT)
            },
            Self::Crest => Make {
                round: false,
                dark: 0.07,
                edge: (0., SILVER),
                inside: &[
                    (0., 0xf3f2f8),
                    (0.45, 0x7a7889),
                    (0.6, 0xc9c7d4),
                    (1., 0x55535f),
                ],
                fill: 1.,
            },
            Self::Dot => dot(
                &[(0., 0xf2f0f8), (1., 0xf2f0f8)],
                &[(0., 0xffffff), (0.5, 0xc5c3d1), (1., 0x8c8a9b)],
            ),
            Self::DotGone => dot(&[(0., 0x9d9bab), (1., 0x9d9bab)], NIGHT),
            Self::DotMore => dot(&[(0., 0xffb9c5), (1., 0xffb9c5)], RUBY),
            Self::Coin => Make {
                dark: 0.12,
                edge: (0.17, &[(0., 0xf0eff6), (1., 0xf0eff6)]),
                ..dot(SILVER, &[(0., 0xffffff), (0.55, 0xb4b2c1), (1., 0x6b6978)])
            },
            Self::New => Make {
                dark: 0.24,
                edge: (0., SILVER),
                ..dot(SILVER, &[(0., 0xffe2b8), (0.5, 0xffc274), (1., 0xe09a45)])
            },
            Self::Knob => Make {
                dark: 0.08,
                edge: (0.12, &[(0., 0xc9c7d6), (1., 0x6b6978)]),
                ..dot(SILVER, &[(0., 0xa9a7b6), (0.6, 0x6b6978), (1., 0x4a4856)])
            },
        }
    }

    /// The picture, premultiplied, `side` pixels square.
    pub(in crate::gate) fn picture(self, side: u32) -> Vec<u8> {
        const FINE: u32 = 4;
        let make = self.make();
        let half = side as f32 / 2.;
        let mut out = Vec::with_capacity((side * side) as usize);
        // At least one pixel of edge, or it would only look dirty.
        let edge = |v: f32| if v > 0. { v.max(1. / half) } else { 0. };
        let (dark, rim) = (edge(make.dark), edge(make.edge.0));
        for i in 0..side * side {
            let (mut sum, mut there) = ([0.; 3], 0.);
            for k in 0..FINE * FINE {
                let part = |n: u32| (n as f32 + 0.5) / FINE as f32;
                let x = ((i % side) as f32 + part(k % FINE)) / half - 1.;
                let y = ((i / side) as f32 + part(k / FINE)) / half - 1.;
                let far = if make.round {
                    x.hypot(y)
                } else {
                    x.abs() + y.abs()
                };
                // The way of the light: from the upper left, or from above.
                let light = if make.round {
                    ((x + 0.28).hypot(y + 0.4)) / 1.35
                } else {
                    (y + 1.) / 2.
                };
                // A diamond is measured along its corner, its edge is not.
                let wide = if make.round { 1. } else { 1.414 };
                let (colour, strong) = if far > 1. {
                    continue;
                } else if far > 1. - dark * wide {
                    (rgb(0x05040a), 1.)
                } else if far > 1. - (dark + rim) * wide {
                    (along(make.edge.1, light), 1.)
                } else {
                    (along(make.inside, light), make.fill)
                };
                sum = [0, 1, 2].map(|c| sum[c] + colour[c] * strong);
                there += strong;
            }
            let [r, g, b] = sum.map(|v| (v / f32::max(there, 0.01)).round() as u32);
            let a = (there / (FINE * FINE) as f32 * 255.).round() as u32;
            out.push(a << 24 | r << 16 | g << 8 | b);
        }
        premultiply(&out)
    }
}
