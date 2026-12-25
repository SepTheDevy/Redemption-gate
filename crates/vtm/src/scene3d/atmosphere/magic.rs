//! What magic throws into the place around it. Every nature of magic has a light with a colour
//! and a rhythm of its own, or a veil that takes light and colour away. One row of a table says
//! all about it, so a nature can be tuned without the code that follows the spells.
//!
//! Everything depends on game time alone: the same moment always looks the same.
use render::{
    lights::Light,
    magic::Veil,
    style::{METRE, Mood},
};

/// All that magic adds to the light of one frame, the most important veils first.
#[derive(Clone, Debug, Default)]
pub struct Magic {
    pub lights: Vec<Light>,
    pub veils: Vec<Veil>,
}

/// How magic shines where the party is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Manner {
    /// The place has a look of its own. Elsewhere magic shines as it always did.
    pub dressed: bool,
    /// London and New York, where magic has the hard colours of neon and burns out quickly.
    /// In the older places it breathes like a fire.
    pub modern: bool,
    /// The player wants every flash at full strength.
    pub full_show: bool,
    /// How strongly the look turns violet into teal, between zero and one. Violet light is redder
    /// there, or it would break up into patches of cyan and pink.
    pub teal: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nature {
    Blood,
    /// Fire that bursts, and fire that is held in a hand or flies.
    Fire,
    Bolt,
    Storm,
    Frost,
    Sorcery,
    Healing,
    Presence,
    /// Terror: the red of Presence with the light sucked out of its middle.
    Terror,
    /// These two shine in the colour of the spell itself.
    Mind,
    Beast,
    Decay,
    Acid,
    Serpent,
    Death,
    Shadow,
    Hiding,
    Powder,
    Sparks,
    /// These four cling to a body: Obtenebration worn as a cloak, flames, the end of a vampire
    /// and the slow breath of dark around the strongest foes.
    Shroud,
    Burning,
    Passing,
    Breath,
}

/// What happens to a light while it stays.
#[derive(Clone, Copy)]
enum Life {
    Calm,
    /// Restless like a flame, by this share.
    Flame(f32),
    /// Beats like a heart and sinks by this share in between.
    Heart(f32),
    /// Comes and goes as slowly as the breath of a sleeper.
    Breath(f32),
}

struct Glow {
    /// Linear light. Without one the spell gives its own.
    colour: Option<[f32; 3]>,
    /// Colour of the brightest moment, and how far it takes over there.
    core: [f32; 3],
    heat: f32,
    /// When each stroke begins, in milliseconds, and how strong it is.
    strokes: &'static [(f32, f32)],
    /// Milliseconds of swelling, staying and dying away.
    course: [f32; 3],
    life: Life,
    power: f32,
    /// How far it shines and how large its source is, in metres.
    reach: f32,
    size: f32,
    /// Share of the reach that is still missing when it begins. The light then runs outwards.
    spread: f32,
    /// How fast it fades on its way. A low number fills a room more evenly.
    fall: f32,
    halo: f32,
    /// A sudden stroke counts as a flash.
    sudden: bool,
    shadow: bool,
}
const GLOW: Glow = Glow {
    colour: None,
    core: [1., 0.95, 0.86],
    heat: 0.,
    strokes: &[(0., 1.)],
    course: [120., 180., 560.],
    life: Life::Calm,
    power: 1.2,
    reach: 5.,
    size: 0.14,
    spread: 0.,
    fall: 9.,
    halo: 1.,
    sudden: false,
    shadow: false,
};

struct Gloom {
    dark: f32,
    drain: f32,
    hue: [f32; 3],
    course: [f32; 3],
    /// Metres.
    reach: f32,
    spread: f32,
    arms: f32,
    life: Life,
}
const GLOOM: Gloom = Gloom {
    dark: 0.,
    drain: 0.,
    hue: [1.; 3],
    course: [180., 420., 580.],
    reach: 4.,
    spread: 0.3,
    arms: 0.,
    life: Life::Calm,
};

impl Nature {
    fn glow(self) -> Option<Glow> {
        Some(match self {
            // Dark red that beats twice a second and never gets bright.
            Self::Blood => Glow {
                colour: Some([1., 0.029, 0.019]),
                course: [110., 420., 620.],
                life: Life::Heart(0.42),
                power: 1.25,
                reach: 5.5,
                halo: 0.8,
                ..GLOW
            },
            // Orange with a white core that cools down to red.
            Self::Fire => Glow {
                colour: Some([1., 0.3, 0.045]),
                core: [1., 0.86, 0.6],
                heat: 0.2,
                course: [165., 50., 560.],
                life: Life::Flame(0.1),
                power: 2.,
                reach: 9.,
                size: 0.3,
                spread: 0.25,
                halo: 1.1,
                sudden: true,
                shadow: true,
                ..GLOW
            },
            // The glow in the air stays thin, or whoever it flies at would vanish in it.
            Self::Bolt => Glow {
                colour: Some([1., 0.3, 0.045]),
                core: [1., 0.86, 0.6],
                heat: 0.25,
                course: [60., 120., 260.],
                life: Life::Flame(0.12),
                power: 1.9,
                reach: 7.,
                size: 0.2,
                halo: 0.8,
                shadow: true,
                ..GLOW
            },
            // Three hard strokes, blue-white.
            Self::Storm => Glow {
                colour: Some([0.27, 0.5, 1.]),
                core: [0.72, 0.86, 1.],
                heat: 0.3,
                strokes: &[(0., 1.), (125., 0.6), (270., 0.85)],
                course: [28., 16., 105.],
                power: 2.5,
                reach: 9.5,
                fall: 7.,
                sudden: true,
                shadow: true,
                ..GLOW
            },
            Self::Frost => Glow {
                colour: Some([0.18, 0.7, 1.]),
                course: [160., 260., 600.],
                power: 1.5,
                reach: 6.5,
                fall: 6.,
                ..GLOW
            },
            Self::Sorcery => Glow {
                colour: Some([0.5, 0.15, 1.]),
                core: [0.86, 0.5, 1.],
                heat: 0.2,
                course: [110., 160., 560.],
                life: Life::Flame(0.07),
                power: 2.,
                reach: 6.5,
                ..GLOW
            },
            Self::Healing => Glow {
                colour: Some([1., 0.6, 0.17]),
                course: [240., 220., 620.],
                power: 1.3,
                reach: 5.5,
                fall: 6.,
                ..GLOW
            },
            // A wave that runs outwards over the crowd.
            Self::Presence => Glow {
                colour: Some([1., 0.2, 0.34]),
                course: [180., 200., 640.],
                power: 1.8,
                reach: 8.5,
                spread: 0.62,
                fall: 5.,
                ..GLOW
            },
            Self::Terror => Glow {
                colour: Some([1., 0.05, 0.07]),
                course: [90., 160., 620.],
                power: 1.1,
                reach: 6.,
                spread: 0.4,
                ..GLOW
            },
            Self::Mind => Glow {
                power: 1.15,
                reach: 5.,
                ..GLOW
            },
            Self::Beast => Glow {
                course: [140., 220., 560.],
                life: Life::Flame(0.08),
                power: 1.2,
                reach: 5.,
                ..GLOW
            },
            Self::Decay => Glow {
                colour: Some([0.62, 0.68, 0.09]),
                life: Life::Flame(0.12),
                power: 1.1,
                reach: 5.,
                ..GLOW
            },
            Self::Acid => Glow {
                colour: Some([0.36, 1., 0.12]),
                life: Life::Flame(0.12),
                power: 1.2,
                reach: 5.,
                ..GLOW
            },
            // Olive like old brass, the green of the temples.
            Self::Serpent => Glow {
                colour: Some([0.45, 0.9, 0.2]),
                course: [150., 240., 560.],
                power: 1.,
                reach: 5.5,
                halo: 0.7,
                ..GLOW
            },
            // A cold light from below, slow to come and slow to go.
            Self::Death => Glow {
                colour: Some([0.26, 0.56, 0.6]),
                course: [220., 300., 640.],
                power: 1.,
                reach: 5.5,
                fall: 5.,
                halo: 1.6,
                ..GLOW
            },
            // The flash of a gun lights a room for two frames.
            // It fills the room rather than its own place, or the shooter would vanish in it.
            Self::Powder => Glow {
                colour: Some([1., 0.6, 0.25]),
                core: [1., 0.88, 0.66],
                heat: 0.2,
                course: [15., 22., 62.],
                power: 1.35,
                reach: 10.,
                size: 0.3,
                fall: 5.,
                halo: 0.45,
                sudden: true,
                shadow: true,
                ..GLOW
            },
            Self::Sparks => Glow {
                colour: Some([1., 0.6, 0.24]),
                course: [0., 24., 110.],
                power: 0.9,
                reach: 1.9,
                size: 0.05,
                halo: 0.4,
                ..GLOW
            },
            // The same holds for somebody in flames: the ground shines more than the air.
            Self::Burning => Glow {
                colour: Some([1., 0.3, 0.045]),
                core: [1., 0.86, 0.6],
                heat: 0.35,
                course: [90., 260., 900.],
                life: Life::Flame(0.16),
                power: 2.1,
                reach: 6.5,
                size: 0.35,
                halo: 0.8,
                shadow: true,
                ..GLOW
            },
            // The last ember in the ash.
            Self::Passing => Glow {
                colour: Some([1., 0.05, 0.02]),
                course: [60., 240., 1150.],
                life: Life::Flame(0.2),
                power: 0.9,
                reach: 3.6,
                ..GLOW
            },
            Self::Shadow | Self::Hiding | Self::Shroud | Self::Breath => return None,
        })
    }

    fn gloom(self) -> Option<Gloom> {
        Some(match self {
            // While blood flows the world around it has no other colour.
            Self::Blood => Gloom {
                dark: 0.18,
                drain: 0.88,
                hue: [1.14, 0.95, 0.93],
                reach: 4.6,
                ..GLOOM
            },
            Self::Frost => Gloom {
                drain: 0.35,
                hue: [0.9, 1.01, 1.12],
                reach: 4.2,
                ..GLOOM
            },
            Self::Terror => Gloom {
                dark: 0.45,
                drain: 0.5,
                hue: [1.12, 0.95, 0.94],
                reach: 3.4,
                arms: 0.3,
                ..GLOOM
            },
            Self::Decay => Gloom {
                dark: 0.12,
                drain: 0.5,
                hue: [1.02, 1.03, 0.82],
                reach: 3.2,
                ..GLOOM
            },
            Self::Death => Gloom {
                dark: 0.3,
                drain: 0.6,
                hue: [0.9, 1.02, 1.1],
                reach: 4.,
                arms: 0.25,
                ..GLOOM
            },
            // Ink that runs over the ground.
            Self::Shadow => Gloom {
                dark: 0.97,
                drain: 0.5,
                hue: [0.94, 0.98, 1.2],
                course: [260., 330., 590.],
                reach: 4.2,
                spread: 0.6,
                arms: 1.,
                ..GLOOM
            },
            Self::Hiding => Gloom {
                dark: 0.5,
                drain: 0.4,
                hue: [0.94, 1., 1.1],
                course: [200., 260., 560.],
                reach: 2.6,
                spread: -0.3,
                arms: 0.4,
                ..GLOOM
            },
            Self::Shroud => Gloom {
                dark: 0.7,
                drain: 0.3,
                hue: [0.94, 0.98, 1.2],
                course: [500., 0., 700.],
                reach: 2.4,
                arms: 0.7,
                ..GLOOM
            },
            // The dark closes over the place where the vampire was.
            Self::Passing => Gloom {
                dark: 0.65,
                drain: 0.75,
                hue: [1.14, 0.95, 0.93],
                course: [130., 320., 1250.],
                reach: 3.,
                spread: 0.6,
                arms: 0.5,
                ..GLOOM
            },
            Self::Breath => Gloom {
                dark: 0.3,
                drain: 0.4,
                hue: [1.1, 0.96, 0.95],
                course: [900., 0., 1200.],
                reach: 3.4,
                spread: 0.2,
                arms: 0.35,
                life: Life::Breath(0.8),
            },
            _ => return None,
        })
    }
}

/// The violet that stays what it is in looks that know no violet.
const WINE: [f32; 3] = [1., 0.08, 0.6];
const VIOLET: f32 = 304.;

/// How strongly a look turns violet into teal. See [`Manner::teal`].
pub fn teal(mood: &Mood) -> f32 {
    let turns = mood
        .pulls
        .iter()
        .filter(|p| (p.from - VIOLET).abs() < p.width);
    turns
        .map(|p| p.strength * ((p.to - VIOLET).abs() / 90.).min(1.))
        .fold(0., f32::max)
}

/// Strength between zero and one, `t` milliseconds after a stroke began.
fn course([swell, hold, die]: [f32; 3], t: f32) -> f32 {
    if t < 0. {
        0.
    } else if t < swell {
        ease(t / swell)
    } else {
        let left = 1. - ((t - swell - hold).max(0.) / die).min(1.);
        left * left
    }
}
pub(crate) fn ease(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

/// What a flash becomes when too many follow each other: weaker, and slow enough that the eye
/// takes it for a glow.
const SOFTENED: f32 = 0.35;
const SLOWEST: [f32; 3] = [170., 60., 420.];

/// One place where magic comes out, and how far it has got.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub nature: Nature,
    /// Colour of the spell in linear light, for natures that have none.
    pub tone: [f32; 3],
    pub at: [f32; 3],
    /// Milliseconds since it began.
    pub age: f32,
    /// Shares of full strength and full reach, and how much of its glow hangs in the air.
    pub power: f32,
    pub reach: f32,
    pub haze: f32,
    /// Sources with different seeds do not move in step.
    pub seed: f32,
    /// Milliseconds for which something kept it up, such as a power that lasts for rounds.
    pub held: f32,
    /// How many strokes follow each other, as in a burst, and the milliseconds between them.
    pub rounds: (u8, f32),
}

impl Source {
    pub fn new(nature: Nature, at: [f32; 3], age: f32) -> Self {
        Self {
            nature,
            tone: [1.; 3],
            at,
            age,
            power: 1.,
            reach: 1.,
            haze: 1.,
            seed: 0.,
            held: 0.,
            rounds: (1, 0.),
        }
    }

    /// Its course in this place, held up for as long as something keeps it.
    fn paced(&self, manner: Manner, course: [f32; 3]) -> [f32; 3] {
        let [swell, hold, die] = manner.pace(course);
        [swell, hold.max(self.held - swell), die]
    }

    /// Its light, or nothing while it is dark. `full` says of each stroke whether it may flash.
    pub fn light(&self, manner: Manner, mut full: impl FnMut(f32) -> bool) -> Option<Light> {
        let glow = self.nature.glow()?;
        let [swell, hold, die] = self.paced(manner, glow.course);
        let (rounds, gap) = self.rounds;
        let more = (1..rounds).map(|k| (f32::from(k) * gap, 1.));
        let mut level = 0_f32;
        for (begin, strength) in glow.strokes.iter().copied().chain(more) {
            let t = self.age - begin;
            if t < 0. {
                continue;
            }
            level = level.max(if !glow.sudden || full(begin) {
                strength * course([swell, hold, die], t)
            } else {
                let [a, b, c] = SLOWEST;
                SOFTENED * strength * course([swell.max(a), hold.max(b), die.max(c)], t)
            });
        }
        let power = self.power * glow.power * level * glow.life.beat(self.age, self.seed);
        if power < 0.01 {
            return None;
        }
        let white = glow.heat * level.powi(3);
        let own = manner.colour(glow.colour.unwrap_or(self.tone));
        // The last of a light is deeper in colour than its height, as embers are.
        let deep = own.map(|c| c.powf(1.6 - 0.6 * level));
        let out = 1. - glow.spread * (1. - ease(self.age / (swell + hold)));
        Some(Light {
            at: self.at,
            reach: glow.reach * METRE * self.reach * out,
            colour: std::array::from_fn(|c| deep[c] + (glow.core[c] - deep[c]) * white),
            power,
            seed: self.seed,
            halo: glow.halo * self.haze * if manner.modern { 1.4 } else { 1. },
            size: glow.size * METRE,
            fall: glow.fall,
            shadow: glow.shadow,
            ..Light::default()
        })
    }

    /// The ball in which it takes light and colour away.
    pub fn veil(&self, manner: Manner) -> Option<Veil> {
        let gloom = self.nature.gloom()?;
        let level = self.power
            * course(self.paced(manner, gloom.course), self.age)
            * gloom.life.beat(self.age, self.seed);
        if level < 0.01 {
            return None;
        }
        let out = 1. - gloom.spread * (1. - level.min(1.));
        Some(Veil {
            at: self.at,
            reach: gloom.reach * METRE * self.reach * out,
            dark: gloom.dark * level,
            drain: gloom.drain * level,
            hue: gloom.hue,
            arms: gloom.arms,
            seed: self.seed,
        })
    }
}

impl Life {
    fn beat(self, age: f32, seed: f32) -> f32 {
        let s = age * 0.001;
        match self {
            Self::Calm => 1.,
            Self::Flame(much) => {
                1. + much * (0.6 * (17. * s + seed).sin() + 0.4 * (29. * s + 2.3 * seed).sin())
            }
            Self::Breath(much) => {
                let x = std::f32::consts::TAU * s / 5.6 + seed;
                1. - much * (0.5 + 0.5 * x.cos())
            }
            // Two beats a second, each with a quick rise and a slow fall.
            Self::Heart(much) => {
                let x = (s * 2.).fract();
                1. - much
                    * if x < 0.2 {
                        1. - ease(x / 0.2)
                    } else {
                        ease((x - 0.2) / 0.8)
                    }
            }
        }
    }
}

impl Manner {
    fn pace(self, [swell, hold, die]: [f32; 3]) -> [f32; 3] {
        if self.modern {
            [swell * 0.6, hold, die * 0.8]
        } else {
            [swell * 1.25, hold, die * 1.15]
        }
    }
    /// Neon is purer than any flame, and old places have warmer air.
    fn colour(self, own: [f32; 3]) -> [f32; 3] {
        let violet = (2. * (own[0] - own[1])).clamp(0., 1.) * (own[2] - own[1]).clamp(0., 1.);
        let much = (1.3 * self.teal * violet).min(1.);
        let own = std::array::from_fn(|c| own[c] + (WINE[c] - own[c]) * much);
        if self.modern {
            own.map(|c| c.max(0.).powf(1.25))
        } else {
            let aged = [own[0], own[1] * 0.96, own[2] * 0.87];
            let peak = aged.iter().copied().fold(1e-3, f32::max);
            aged.map(|c| c / peak)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: Manner = Manner {
        dressed: true,
        modern: false,
        full_show: false,
        teal: 0.,
    };
    const MODERN: Manner = Manner {
        modern: true,
        ..OLD
    };
    const ALL: [Nature; 23] = [
        Nature::Blood,
        Nature::Fire,
        Nature::Bolt,
        Nature::Storm,
        Nature::Frost,
        Nature::Sorcery,
        Nature::Healing,
        Nature::Presence,
        Nature::Terror,
        Nature::Mind,
        Nature::Beast,
        Nature::Decay,
        Nature::Acid,
        Nature::Serpent,
        Nature::Death,
        Nature::Shadow,
        Nature::Hiding,
        Nature::Powder,
        Nature::Sparks,
        Nature::Shroud,
        Nature::Burning,
        Nature::Passing,
        Nature::Breath,
    ];

    fn at(nature: Nature, age: f32) -> Source {
        // A cloak and a slow breath of dark stay for as long as something keeps them up.
        let lasts = matches!(nature, Nature::Shroud | Nature::Breath);
        Source {
            held: if lasts { 2000. } else { 0. },
            ..Source::new(nature, [0.; 3], age)
        }
    }
    /// The brightest channel of its light, moment by moment, ten milliseconds apart.
    fn powers(source: Source, manner: Manner, may_flash: bool) -> Vec<f32> {
        (0..300)
            .map(|i| {
                let s = Source {
                    age: i as f32 * 10.,
                    ..source
                };
                s.light(manner, |_| may_flash).map_or(0., |l| l.power)
            })
            .collect()
    }
    fn peaks(powers: &[f32]) -> usize {
        let highest = powers.iter().copied().fold(0., f32::max);
        powers
            .windows(3)
            .filter(|w| w[1] > highest * 0.4 && w[1] > w[0] && w[1] >= w[2])
            .count()
    }

    #[test]
    fn every_nature_shows_itself_and_ends() {
        for manner in [OLD, MODERN] {
            for nature in ALL {
                let seen = (0..300).any(|i| {
                    let s = at(nature, i as f32 * 10.);
                    let dark = s.veil(manner).is_some_and(|v| v.dark + v.drain > 0.3);
                    dark || s.light(manner, |_| true).is_some_and(|l| l.power > 0.5)
                });
                assert!(seen, "{nature:?} never shows");
                let late = at(nature, 4000.);
                assert!(
                    late.light(manner, |_| true).is_none() && late.veil(manner).is_none(),
                    "{nature:?} never ends"
                );
            }
        }
        // Only what the discipline itself colours has no colour in the table.
        let borrowed = ALL.map(|n| n.glow().is_some_and(|g| g.colour.is_none()));
        assert_eq!(borrowed.iter().filter(|b| **b).count(), 2);
    }

    #[test]
    fn blood_is_dark_red_and_never_bright() {
        for manner in [OLD, MODERN] {
            for i in 0..200 {
                let Some(l) = at(Nature::Blood, i as f32 * 10.).light(manner, |_| true) else {
                    continue;
                };
                let [r, g, b] = l.colour.map(|c| c * l.power);
                assert!(0.2126 * r + 0.7152 * g + 0.0722 * b < 0.33, "{r} {g} {b}");
                assert!(r > 12. * g.max(b));
            }
        }
    }

    #[test]
    fn lightning_strikes_three_times_and_a_burst_once_for_each_shot() {
        for manner in [OLD, MODERN] {
            assert_eq!(peaks(&powers(at(Nature::Storm, 0.), manner, true)), 3);
        }
        let burst = Source {
            rounds: (5, 100.),
            ..at(Nature::Powder, 0.)
        };
        let shots = powers(burst, OLD, true);
        for k in 0..5 {
            let top = shots[k * 10 + 3];
            assert!(top > 1.3 && shots[k * 10 + 9] < top * 0.3);
        }
    }

    #[test]
    fn a_flash_too_many_becomes_a_glow() {
        for nature in [Nature::Storm, Nature::Powder, Nature::Fire] {
            let hard = powers(at(nature, 0.), OLD, true);
            let soft = powers(at(nature, 0.), OLD, false);
            let height = |p: &[f32]| p.iter().copied().fold(0., f32::max);
            assert!(height(&soft) < 0.45 * height(&hard), "{nature:?}");
            let jump = soft.windows(2).map(|w| w[1] - w[0]).fold(0., f32::max);
            assert!(jump < 0.13 * height(&hard), "{nature:?} jumps by {jump}");
        }
    }

    #[test]
    fn a_power_that_lasts_keeps_its_veil() {
        let worn = |age, held| {
            let s = Source {
                held,
                ..at(Nature::Shroud, age)
            };
            s.veil(OLD).map_or(0., |v| v.dark)
        };
        assert!(worn(9000., 9000.) > 0.6);
        assert!(worn(9300., 9000.) < worn(9000., 9000.));
        assert_eq!(worn(10_500., 9000.), 0.);
    }

    #[test]
    fn violet_turns_to_wine_where_the_look_makes_it_teal() {
        let teal = Manner { teal: 0.8, ..OLD };
        let [r, g, b] = teal.colour([0.5, 0.15, 1.]);
        assert!(r >= b && b > 4. * g, "{r} {g} {b}");
        let [r, _, b] = OLD.colour([0.5, 0.15, 1.]);
        assert!(b > 1.5 * r);
        // Blue, green and orange light stay what they are.
        for own in [[0.27, 0.5, 1.], [0.45, 0.9, 0.2], [1., 0.3, 0.045]] {
            assert_eq!(teal.colour(own), OLD.colour(own));
        }
    }
}
