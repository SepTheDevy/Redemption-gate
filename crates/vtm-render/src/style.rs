//! What a place should look like: its colours, the light painted into the level, its lamps,
//! its air and its weather. A look is plain text with one block per place, so a place can be
//! tuned without touching code:
//!
//! ```text
//! look prague-night                    // a base for other looks
//!   contrast 1.18 0.40
//!   mist #8a9a94 0.5 1.1m
//! look p1_oldt from prague-night       // the map this one belongs to
//!   lamp -1200 340 96 #ffb45e 9m 1.2 candle halo 0.8
//! ```
//!
//! Positions are world units and z points up. Lengths may carry an `m` for metres. Colours are
//! written as they appear on screen and kept as linear light, the square of the screen value.
pub mod flicker;
pub mod manner;
pub mod mood;
mod read;

pub use flicker::Flicker;
pub use mood::Mood;
pub use read::read;

/// World units in one metre.
pub const METRE: f32 = 55.;

/// A light colour and its strength.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub colour: [f32; 3],
    pub power: f32,
}

/// Changes lights the level already has. A colour replaces their own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gain {
    pub power: f32,
    pub reach: f32,
    pub colour: Option<[f32; 3]>,
    pub flicker: Option<Flicker>,
}
impl Default for Gain {
    fn default() -> Self {
        Self {
            power: 1.,
            reach: 1.,
            colour: None,
            flicker: None,
        }
    }
}

/// The light that was painted into the level in 2000. Holding it back leaves room for lamps,
/// and leaning its colour takes away a wash that covers every wall alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Painted {
    pub keep: f32,
    pub colour: [f32; 3],
    pub lean: f32,
    /// Above one, painted pools of light stand out more from the dark around them.
    pub contrast: f32,
}

impl Painted {
    /// What the look makes of painted light, as the light pass does it for every pixel.
    pub fn shown(&self, light: [f32; 3]) -> [f32; 3] {
        let [r, g, b] = light;
        let luma = 0.25 * r + 0.64 * g + 0.11 * b;
        let stands = (luma.max(1e-4) / manner::PIVOT).powf(self.contrast - 1.);
        std::array::from_fn(|k| {
            let lean = light[k] + (luma * self.colour[k] - light[k]) * self.lean;
            lean * self.keep * stands
        })
    }
}

/// The sun or the moon.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Key {
    pub tone: Option<Tone>,
    /// Bearing and elevation in degrees.
    pub from: Option<[f32; 2]>,
}

/// Air that thins out with height: mist from the floor up, smoke from the ceiling down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub ceiling: bool,
    pub colour: [f32; 3],
    /// How much of the view one metre of the thickest part hides.
    pub density: f32,
    /// Height over which most of it is gone.
    pub depth: f32,
    /// Height of the floor or the ceiling where the place itself does not say.
    pub level: Option<f32>,
    pub patches: f32,
    pub drift: f32,
}

/// A box with air of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    pub lo: [f32; 3],
    pub hi: [f32; 3],
    pub colour: [f32; 3],
    pub density: f32,
    pub edge: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub at: [f32; 3],
    pub colour: [f32; 3],
    pub reach: f32,
    pub power: f32,
    pub flicker: Flicker,
    /// Direction and half angle in degrees of a lamp that does not shine all round.
    pub cone: Option<([f32; 3], f32)>,
    pub halo: f32,
    pub shadow: bool,
}

/// Light that falls through an opening. The opening is a rectangle around `at`, standing
/// upright and facing `bearing`, or lying flat when the light falls from above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaft {
    pub at: [f32; 3],
    pub toward: [f32; 3],
    pub length: f32,
    pub size: [f32; 2],
    pub facing: Option<f32>,
    pub colour: [f32; 3],
    pub power: f32,
    /// Upright and level bars across the opening.
    pub bars: [f32; 2],
    pub soft: f32,
    pub flicker: Flicker,
}

/// A visible cone from a lamp, a floodlight or a club projector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    pub at: [f32; 3],
    pub toward: [f32; 3],
    /// Half angle in degrees.
    pub angle: f32,
    pub length: f32,
    pub colour: [f32; 3],
    pub power: f32,
    /// Degrees to either side, seconds for the way there and back, and where it starts, 0 to 1.
    pub sweep: [f32; 3],
    pub flicker: Flicker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Rain,
    Snow,
    Ash,
    Sparks,
    Dust,
    Leaves,
    /// Water that drips from ceilings.
    Drops,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    pub kind: Sky,
    pub amount: f32,
    pub wind: [f32; 2],
    pub colour: Option<[f32; 3]>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ground {
    pub wet: f32,
    pub puddles: f32,
    /// Length of the streaks that lamps draw on wet stone.
    pub streaks: f32,
    pub snow: f32,
}

/// Lit rooms behind painted windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Windows {
    pub share: f32,
    pub colour: [f32; 3],
    pub power: f32,
}

/// Changes one kind of lamp or glowing surface, found by part of its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub name: String,
    pub gain: Gain,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub mood: Mood,
    pub painted: Painted,
    pub key: Key,
    /// Light that comes from everywhere: strength, and a colour in place of the palette's.
    pub fill: Gain,
    /// Every lamp found in the level, and every glowing surface that lights its surroundings.
    pub lamps: Gain,
    pub signs: Gain,
    pub kinds: Vec<Kind>,
    /// Places without the lamps found in the level: a point and a distance.
    pub without: Vec<([f32; 3], f32)>,
    pub halos: f32,
    /// Even air: a multiple of the palette's density, and a colour in place of its own.
    pub haze: Gain,
    pub layers: Vec<Layer>,
    pub zones: Vec<Zone>,
    pub lights: Vec<Light>,
    pub shafts: Vec<Shaft>,
    pub beams: Vec<Beam>,
    pub weather: Vec<Weather>,
    pub ground: Ground,
    pub windows: Option<Windows>,
    /// A thin edge of light that lifts characters off a dark background.
    pub rim: Tone,
    /// How far tall things between the camera and the party are darkened.
    pub clearing: f32,
    /// Strength of the light that walls throw on, one for what they really do.
    pub bounce: f32,
}

impl Default for Style {
    /// The light the game had before any look was written.
    fn default() -> Self {
        Self {
            mood: Mood::default(),
            painted: Painted {
                keep: 1.,
                colour: [1.; 3],
                lean: 0.,
                contrast: 1.,
            },
            key: Key::default(),
            fill: Gain::default(),
            lamps: Gain::default(),
            signs: Gain::default(),
            kinds: Vec::new(),
            without: Vec::new(),
            halos: 0.,
            haze: Gain::default(),
            layers: Vec::new(),
            zones: Vec::new(),
            lights: Vec::new(),
            shafts: Vec::new(),
            beams: Vec::new(),
            weather: Vec::new(),
            ground: Ground::default(),
            windows: None,
            rim: Tone {
                colour: [1.; 3],
                power: 0.,
            },
            clearing: 0.,
            bounce: 1.,
        }
    }
}

impl Style {
    /// What a lamp or glowing surface called `name` should do, `base` being the rule for all.
    pub fn gain(&self, base: Gain, name: &str) -> Gain {
        let mut gain = base;
        for kind in self.kinds.iter().filter(|k| name.contains(&k.name)) {
            gain.power *= kind.gain.power;
            gain.reach *= kind.gain.reach;
            gain.colour = kind.gain.colour.or(gain.colour);
            gain.flicker = kind.gain.flicker.or(gain.flicker);
        }
        gain
    }
    pub fn removed(&self, at: [f32; 3]) -> bool {
        self.without
            .iter()
            .any(|(p, r)| (0..3).map(|i| (p[i] - at[i]).powi(2)).sum::<f32>() < r * r)
    }
}
