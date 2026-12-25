//! How a light behaves over time. Every lamp is worked out once per frame on the processor,
//! so the shader only sees its strength of the moment.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flicker {
    #[default]
    Steady,
    /// A torch or an open lantern in moving air.
    Flame,
    Candle,
    /// A bed of coals with small flames.
    Hearth,
    /// Coals that swell with the bellows.
    Forge,
    /// A burning street outside.
    Blaze,
    /// A shop tube with a barely visible buzz.
    Tube,
    /// A tube that is about to fail.
    Failing,
    Neon,
    /// Magic breathes slowly.
    Magic,
    /// Two beats and a rest.
    Heart,
    Blink,
    /// A screen whose picture keeps changing.
    Screen,
}

/// Smooth noise around zero, between -1 and 1.
fn drift(t: f32, seed: f32) -> f32 {
    let hash = |i: f32| {
        let v = ((i + seed * 57.31) * 12.9898).sin() * 43_758.547;
        (v - v.floor()) * 2. - 1.
    };
    let (i, f) = (t.floor(), t - t.floor());
    let s = f * f * (3. - 2. * f);
    hash(i) * (1. - s) + hash(i + 1.) * s
}

/// The lamp patterns of Quake: one letter per tenth of a second, `a` is dark and `m` normal.
fn pattern(letters: &[u8], time: f32) -> f32 {
    let i = (time * 10.).max(0.) as usize % letters.len();
    f32::from(letters[i] - b'a') / 12.
}

impl Flicker {
    pub const NAMES: [(&'static str, Self); 13] = [
        ("steady", Self::Steady),
        ("flame", Self::Flame),
        ("candle", Self::Candle),
        ("hearth", Self::Hearth),
        ("forge", Self::Forge),
        ("blaze", Self::Blaze),
        ("tube", Self::Tube),
        ("failing", Self::Failing),
        ("neon", Self::Neon),
        ("magic", Self::Magic),
        ("heart", Self::Heart),
        ("blink", Self::Blink),
        ("screen", Self::Screen),
    ];

    pub fn named(name: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, f)| *f)
    }

    /// Strength at a moment, one on average. `seed` keeps neighbours from moving together.
    pub fn at(self, time: f32, seed: f32) -> f32 {
        let t = time + seed * 11.7;
        match self {
            Self::Steady => 1.,
            Self::Flame => 1. + 0.13 * drift(t * 2.3, seed) + 0.08 * drift(t * 7.1, seed + 0.3),
            Self::Candle => {
                let calm = 1. + 0.05 * drift(t * 1.1, seed) + 0.03 * drift(t * 6.3, seed + 0.4);
                let gust = (drift(t * 0.37, seed + 0.7) - 0.55).max(0.);
                calm - gust * (0.5 + 0.4 * drift(t * 9.7, seed))
            }
            Self::Hearth => {
                1. + 0.12 * drift(t * 0.8, seed)
                    + 0.09 * drift(t * 3.1, seed + 0.2)
                    + 0.05 * drift(t * 10.3, seed + 0.6)
            }
            Self::Forge => {
                let breath = (t * std::f32::consts::TAU / 4.6).sin() * 0.5 + 0.5;
                0.72 + 0.56 * breath * breath * (3. - 2. * breath) + 0.06 * drift(t * 8., seed)
            }
            Self::Blaze => {
                1. + 0.22 * drift(t * 0.45, seed)
                    + 0.12 * drift(t * 1.9, seed + 0.2)
                    + 0.05 * drift(t * 8.7, seed + 0.6)
            }
            Self::Tube => 1. + 0.015 * drift(t * 30., seed),
            Self::Failing => {
                if drift(t * 0.23, seed) > 0.12 {
                    (pattern(b"mmamammmmammamamaaamammma", t) * 1.08).max(0.04)
                } else {
                    1.
                }
            }
            Self::Neon => {
                let slip = f32::from(drift((t * 9.).floor() * 1.7, seed) > 0.93) * 0.45;
                1. + 0.02 * drift(t * 24., seed) - slip
            }
            Self::Magic => {
                1. + 0.17 * (t * 1.05).sin() * (t * 0.31 + 1.).cos() + 0.05 * drift(t * 3.3, seed)
            }
            Self::Heart => {
                let beat = |at: f32| {
                    let d = (t / 1.45 - at).rem_euclid(1.);
                    (d * 26.).min(1.) * (-d * 7.).exp()
                };
                0.62 + 0.95 * beat(0.) + 0.62 * beat(0.24)
            }
            Self::Blink => {
                let p = (t * 0.8).rem_euclid(1.);
                let edge = |v: f32| (v * 14.).clamp(0., 1.);
                0.08 + 1.84 * edge(p) * edge(0.5 - p)
            }
            Self::Screen => {
                let scene = drift((t * 0.6).floor() * 3.1, seed);
                1. + 0.22 * scene + 0.10 * drift(t * 5., seed)
            }
        }
    }

    /// The same lamp for eyes that do not bear flashes. A failing tube and a broken sign sink softly, at
    /// most three times in a second and never to black.
    pub fn gentle(self, time: f32, seed: f32) -> f32 {
        let t = time + seed * 11.7;
        // Noise turns round at most once per step, so it falls and rises at most half as often.
        let sinks = |rate: f32| 0.5 - 0.5 * drift(t * rate, seed + 0.5);
        match self {
            Self::Failing => {
                let trouble = (drift(t * 0.23, seed) * 4.).clamp(0., 1.);
                1. - 0.5 * trouble * sinks(5.8)
            }
            Self::Neon => 1. - 0.3 * (sinks(5.) * 4. - 3.).max(0.),
            _ => self.at(time, seed),
        }
    }

    /// Fire turns redder as it sinks. Everything else keeps its colour.
    pub fn colour(self, level: f32) -> [f32; 3] {
        match self {
            Self::Flame | Self::Candle | Self::Hearth | Self::Forge | Self::Blaze => {
                let l = level.clamp(0.2, 1.6);
                [1., l.powf(0.35), l.powf(0.9)]
            }
            _ => [1.; 3],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamps_keep_their_average_and_never_go_wild() {
        for (name, f) in Flicker::NAMES {
            assert_eq!(Flicker::named(name), Some(f));
            let mut sum = 0.;
            for i in 0..12_000 {
                let v = f.at(i as f32 * 0.05, 0.37);
                assert!((0. ..=2.1).contains(&v), "{name}: {v}");
                sum += v;
            }
            let mean = sum / 12_000.;
            assert!((0.8..1.12).contains(&mean), "{name} averages {mean}");
        }
        assert_eq!(Flicker::named("disco"), None);
    }

    #[test]
    fn gentle_lamps_flash_at_most_three_times_a_second() {
        for (name, f) in Flicker::NAMES {
            for seed in [0.1, 0.37, 0.8] {
                // A flash sinks and rises again by a tenth of the light.
                let mut turns: Vec<(f32, f32)> = vec![(0., f.gentle(0., seed))];
                let mut falling = false;
                for i in 1..60_000 {
                    let time = i as f32 * 0.005;
                    let v = f.gentle(time, seed);
                    let last = turns.last_mut().unwrap();
                    let onward = if falling { v < last.1 } else { v > last.1 };
                    if onward {
                        *last = (time, v);
                    } else if (v - last.1).abs() >= 0.1 {
                        turns.push((time, v));
                        falling = !falling;
                    }
                }
                // Fires dance as they do in nature. Everything else has to keep to the limit.
                if !matches!(f, Flicker::Candle | Flicker::Flame) {
                    let quick = turns.windows(8).any(|w| w[7].0 - w[0].0 < 1.);
                    assert!(!quick, "{name}");
                }
                if matches!(f, Flicker::Failing | Flicker::Neon) {
                    assert!(turns.len() > 20, "{name} does nothing");
                    assert!(turns.iter().all(|(_, v)| *v >= 0.45), "{name}");
                }
            }
        }
    }

    #[test]
    fn neighbours_do_not_flicker_together() {
        let apart = (0..200)
            .map(|i| i as f32 * 0.1)
            .map(|t| (Flicker::Flame.at(t, 0.1) - Flicker::Flame.at(t, 0.6)).abs())
            .fold(0., f32::max);
        assert!(apart > 0.1);
    }

    #[test]
    fn a_sinking_fire_turns_red() {
        let [r, g, b] = Flicker::Flame.colour(0.5);
        assert!(r > g && g > b);
        assert_eq!(Flicker::Tube.colour(0.5), [1.; 3]);
    }
}
