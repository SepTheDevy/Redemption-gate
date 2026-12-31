//! An environment is built once per location. Directional visibility, nearby
//! point lights, the ground under the mist and moving geometry use one space.
use crate::air::Confines;
use crate::bounce::Probes;
use crate::lights::Light;
use crate::magic::Veil;
use crate::sight::Sights;
use crate::weather::{Moment, Roofs};
use crate::world3d::scene::WorldView;
use std::sync::{Arc, OnceLock};

pub const MAX_FLAMES: usize = 16;
pub const MAX_WINDOWS: usize = 8;
pub const LOCAL_SHADOWS: usize = 6;
pub const TERRAIN: usize = 192;
/// Outdoor material, floor and roof heights. Built once on arrival.
pub const STREET: usize = 1024;
pub const MAX_PLUMES: usize = 4;
pub const PARAM_BYTES: u64 = ((25 + 64 + MAX_PLUMES + MAX_WINDOWS + MAX_FLAMES * 4) * 16) as u64;

/// Distinct emitter shapes for the coals, the open air and the apothecary.
/// Discriminants are the plume identifiers in atmosphere.wgsl.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Plume {
    Hearth = 1,
    Campfire = 2,
    Brazier = 3,
    Chimney = 4,
    Steam = 5,
}

/// Basis of the incoming light. Exterior rays start with the whole sky open.
/// Window rays start at the pane and sealed rooms receive local light only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Window,
    West,
    Roof,
    Sun,
    Enclosed,
}
impl Source {
    pub fn from_wall(self, p: [f32; 3]) -> [f32; 3] {
        let [x, y, z] = p;
        match self {
            Self::West => [y, -x, z],
            Self::Sun | Self::Roof => [x, z, y],
            _ => p,
        }
    }
}

/// Angular falloff shared by a fixture's direct light and its visible shaft.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    pub direction: [f32; 3],
    pub inner_cos: f32,
    pub outer_cos: f32,
    pub spill: f32,
    pub gain: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Lamp {
    pub cone: Option<Cone>,
    pub at: [f32; 3],
    pub radius: f32,
    pub colour: [f32; 3],
    pub power: f32,
    /// A visible flame produces a hot core. Reflected light does not.
    pub wick: bool,
    /// A flame inside a thick lantern frame needs a wider shadow near plane.
    pub enclosed: bool,
}
impl Lamp {
    fn weight(self, eye: [f32; 3], facing: [f32; 3]) -> f32 {
        let d = [
            self.at[0] - eye[0],
            self.at[1] - eye[1],
            self.at[2] - eye[2],
        ];
        let along = d[0] * facing[0] + d[1] * facing[1] + d[2] * facing[2];
        let near = (1. + along / self.radius).clamp(0., 1.);
        let mid = along.clamp(120., 600.);
        let d2 = d
            .into_iter()
            .zip(facing)
            .map(|(a, b)| (a - mid * b).powi(2))
            .sum::<f32>();
        let r = self.radius + 300.;
        self.power * near / (1. + d2 / (r * r)).powi(2)
    }
}

#[derive(Clone, Debug)]
pub struct Palette {
    pub base: [f32; 3],
    pub haze: [f32; 3],
    pub density: f32,
    pub scatter: f32,
    pub floor: f32,
    pub stained_glass: bool,
    pub classic: bool,
    /// Underground locations may also have an open entrance shaft.
    pub underground: bool,
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            base: [1., 0.983, 0.956],
            haze: [0.087, 0.089, 0.098],
            density: 0.00029,
            scatter: 3.60,
            floor: 0.,
            stained_glass: false,
            classic: true,
            underground: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Interior {
    /// How this place should look. The controls of the look panel multiply it.
    pub style: Arc<crate::style::Style>,
    pub snow: bool,
    /// Triangle soup, first the window apertures, then the opaque structure.
    pub triangles: Vec<[f32; 3]>,
    pub aperture_vertices: u32,
    pub windows: Vec<[f32; 4]>,
    /// Distance to the glazing, min horizontal, max vertical, depth range.
    pub plane: [f32; 4],
    pub extent: [f32; 2],
    pub bounds: [[f32; 3]; 2],
    pub lamps: Vec<Lamp>,
    /// Every light that stays where it is, dressed by the look.
    pub lights: Vec<Light>,
    /// The windows of its houses, lit and dark.
    pub homes: crate::windows::Homes,
    /// Light that walls and floors throw on. A thread fills it in while the place is shown.
    pub bounce: Arc<OnceLock<Probes>>,
    /// How far the light of every lamp gets, filled in the same way.
    pub sights: Arc<OnceLock<Sights>>,
    /// Where walls stop the shafts, beams and clouds of the look, filled in the same way.
    pub air: Arc<OnceLock<Confines>>,
    /// How far down the sky is open, for rain, snow and ash. Filled in the same way.
    pub roofs: Arc<OnceLock<Roofs>>,
    pub source: Source,
    pub palette: Palette,
    pub plumes: Vec<(Plume, [f32; 3])>,
    /// Up to four overlapping floors per column. Stored as signed world units.
    pub terrain: Vec<[i16; 4]>,
    /// Occluded, diffuse bounce from the environment, in linear light.
    pub fill: f32,
    /// Damp maps use three mineral floor layers plus the water mask. Prague
    /// daylight uses street height/material, highest solid and river height.
    pub damp: bool,
    /// Large horizontal sheets first, to intersect translucent surfaces
    /// whose original materials do not write depth.
    pub water: Vec<i16>,
    pub streets: Vec<[i16; 4]>,
}

impl Interior {
    fn lamp_controls(&self) -> bool {
        self.source == Source::Enclosed || self.palette.underground
    }
    pub fn has_sun(&self) -> bool {
        self.source == Source::Sun || self.aperture_vertices > 0
    }
    pub fn shadow_size(&self, quality: usize) -> (u32, u32) {
        if self.palette.classic {
            (2048, 320)
        } else if !self.has_sun() {
            (1, 1)
        } else {
            let resolution = if self.source == Source::Sun {
                [1536, 2560, 3584][quality.min(2)]
            } else {
                1536
            };
            (resolution, resolution)
        }
    }
}

/// What the lens of a filmed take shows sharp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focus {
    /// Along the view direction, in world units.
    pub distance: f32,
    /// How soft the rest is: 0 for not at all, 1 for the background of a close face.
    pub softness: f32,
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub room: Arc<Interior>,
    pub actors: Vec<[f32; 3]>,
    /// Contacts of the visible figures with the ground, taken from this pose.
    pub contacts: Vec<crate::movers::Footprint>,
    pub moving_flame: Option<Lamp>,
    /// Observer relative to the lens, plus the range of full vision.
    pub sight: [f32; 4],
    pub horizon: [f32; 256],
    /// One where nobody has to fear anything under the open sky. What the observer cannot see is only black and
    /// white there and never sinks into the dark.
    pub calm: f32,
    /// Torches held by additional party members.
    pub carried: [Option<Lamp>; 4],
    /// A temporary world light can coexist with the player’s torch.
    pub event_light: Option<Lamp>,
    /// Every light that moves or comes and goes, the most important ones first.
    pub moving: Vec<Light>,
    /// Where dark magic takes light and colour away.
    pub veils: Vec<Veil>,
    pub time: f32,
    pub bearing: f32,
    pub elevation: f32,
    pub intensity: f32,
    pub warmth: f32,
    pub softness: f32,
    pub density: f32,
    pub shafts: f32,
    pub low_mist: f32,
    pub fire: f32,
    pub exposure: f32,
    /// Flames, sun or moon and exposure as the player has set them, one for what the place came
    /// with.
    pub turned: [f32; 3],
    /// Fog, light in the air and mist on the floor in the same way.
    pub air_turned: [f32; 3],
    /// Global ambient occlusion strength. Zero bypasses the contact pass.
    pub occlusion: f32,
    pub cloud_cover: f32,
    pub wetness: f32,
    pub night: bool,
    pub dust: bool,
    pub quality: usize,
    pub finish: Finish,
    /// What the scene asks of rain, snow and ash.
    pub weather: Moment,
    /// Only a filmed take has one.
    pub focus: Option<Focus>,
}

/// What the player and the kind of the run decide about the finished picture, beyond the look of the place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finish {
    /// Strength of the glow, one as the look has it.
    pub glow: f32,
    /// How much of the colours of the look to use, up to one.
    pub colour: f32,
    /// Whether the eyes need a moment behind a door and close a little beside a fire. A picture that has to come out
    /// the same every time does without.
    pub eyes: bool,
    /// Lamps that fail or flash do so softly and at most three times a second.
    pub gentle: bool,
}

impl Default for Finish {
    fn default() -> Self {
        Self {
            glow: 1.,
            colour: 1.,
            eyes: false,
            gentle: true,
        }
    }
}

/// The pixels a pass covers. Every length is one of the finished image on the screen, so that a shadow or a layer of
/// mist keeps its size there when the pass itself runs with fewer pixels before the image is enlarged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Raster {
    /// The finished image.
    pub size: (u32, u32),
    /// How far this frame's sample points are moved within it.
    pub shift: [f32; 2],
    /// The covered part: left, top, right and bottom edge.
    pub clip: [f32; 4],
    /// The step of the grain. Zero lets it stand still, for a picture that no DLSS smooths.
    pub phase: f32,
}

impl Raster {
    /// One sample in the middle of every pixel of the image.
    pub fn screen(view: &WorldView, size: (u32, u32)) -> Self {
        let r = view.rect.device_viewport();
        Self {
            size,
            shift: [0.; 2],
            clip: [r.x, r.y, r.x + r.w, r.y + r.h].map(|v| v as f32),
            phase: 0.,
        }
    }
}

pub(crate) struct Uniforms {
    pub values: Vec<f32>,
    pub shadows: u32,
}

impl Uniforms {
    // The rows that depend on the raster, as numbered in atmosphere.wgsl.
    const IMAGE: usize = 4;
    const AIR: usize = 13;
    const CLIP: usize = 18;
    const WEATHER: usize = 19;
    const SURFACE: usize = 20;
    // The rows of the lamps and of their beams, two of these for each.
    const FLAMES: usize = 35;
    const BEAMS: usize = 67;

    /// Whether this is Prague by day, which has a sun, a sky and a river of its own.
    pub fn prague(&self) -> bool {
        self.values[4 * Self::WEATHER + 2] > 0.
    }

    /// Gives the air another colour, and how much of the view it hides per world unit.
    pub fn air(&mut self, row: [f32; 4]) {
        self.values[4 * Self::AIR..][..4].copy_from_slice(&row);
    }

    /// Tells the number of every lamp in the table of `lights.rs`, found by where it stands.
    /// They count from one, zero stands for none.
    pub fn number(&mut self, find: impl Fn([f32; 3]) -> Option<usize>) {
        for i in 0..MAX_FLAMES {
            let row = 4 * (Self::FLAMES + i);
            let lamp = &self.values[row..row + 4];
            let number = if lamp[3] > 0. {
                find([lamp[0], lamp[1], lamp[2]])
            } else {
                None
            };
            self.values[4 * (Self::BEAMS + 2 * i + 1) + 3] = number.map_or(0., |n| n as f32 + 1.);
        }
    }

    /// Fills the rows that depend on the raster. The same lights can then be drawn a second time with other pixels.
    pub fn place(&mut self, view: &WorldView, raster: &Raster) {
        let (x, y) = view.rect.centre();
        let (w, h) = raster.size;
        self.values[4 * Self::IMAGE..][..4].copy_from_slice(&[
            x as f32 + 0.5 + raster.shift[0],
            y as f32 + 0.5 + raster.shift[1],
            w as f32,
            h as f32,
        ]);
        self.values[4 * Self::CLIP..][..4].copy_from_slice(&raster.clip);
        self.values[4 * Self::SURFACE + 3] = raster.phase;
    }
}

impl Frame {
    // Match the projected level bounds, keeping the sun fixed in the world
    // when the camera pans. A horizontal light plane also fits roof openings.
    fn projection(&self) -> ([f32; 4], [f32; 4]) {
        let r = &self.room;
        let (az, el) = if r.palette.underground {
            // The high entrance of the first mine admits raking daylight.
            // Underground bearing/elevation instead change lamp reach and mist.
            (-88_f32.to_radians(), 57_f32.to_radians())
        } else {
            (
                self.bearing.to_radians(),
                self.elevation.clamp(8., 85.).to_radians(),
            )
        };
        let mut plane = r.plane;
        let mut extent = r.extent;
        let slope = match r.source {
            Source::Roof | Source::Sun => {
                let slope = [az.sin() / el.tan(), az.cos() / el.tan()];
                if r.source == Source::Sun {
                    let [lo, hi] = r.bounds;
                    let depth = (hi[2] - lo[2]).max(10.);
                    let shift = slope.map(|v| v * depth);
                    plane = [
                        hi[2],
                        lo[0] + shift[0].min(0.) - 8.,
                        hi[1] + shift[1].max(0.) + 8.,
                        depth,
                    ];
                    extent =
                        std::array::from_fn(|i| (hi[i] - lo[i]).max(10.) + shift[i].abs() + 16.);
                }
                slope
            }
            Source::Enclosed => [0., 1.],
            _ => [az.tan(), el.tan() / az.cos().max(0.20)],
        };
        (
            plane,
            [
                slope[0],
                slope[1],
                1. / extent[0].max(1.),
                1. / extent[1].max(1.),
            ],
        )
    }
    /// How far the lamps shine, as set in the lighting panel.
    pub(crate) fn lamp_reach(&self) -> f32 {
        if self.room.lamp_controls() {
            1. + 0.01 * self.bearing
        } else {
            1.
        }
    }
    fn lights(&self, view: &WorldView) -> Vec<Lamp> {
        self.shaded(view)
            .into_iter()
            .map(|(lamp, _)| lamp)
            .collect()
    }
    /// The lamps with a shadow map of their own in the order of these maps, each with the share
    /// of its power left near the end of the list.
    pub(crate) fn shaded(&self, view: &WorldView) -> Vec<(Lamp, f32)> {
        if self.fire <= 0. {
            return vec![];
        }
        if self.room.palette.classic {
            return self
                .moving_flame
                .iter()
                .chain(self.carried.iter().flatten())
                .chain(&self.event_light)
                .chain(&self.room.lamps)
                .take(MAX_FLAMES)
                .map(|lamp| (*lamp, 1.))
                .collect();
        }
        let eye = view.camera.pos.map(|p| p as f32);
        let facing = view.camera.forward.map(|p| p as f32);
        let reach = self.lamp_reach();
        let mut lamps = Vec::with_capacity(self.room.lamps.len() + 2);
        for mut lamp in self
            .moving_flame
            .iter()
            .chain(self.carried.iter().flatten())
            .chain(&self.event_light)
            .chain(&self.room.lamps)
            .copied()
        {
            lamp.radius *= reach;
            let score = lamp.weight(eye, facing);
            if score > 0.004 {
                lamps.push((score, lamp));
            }
        }
        // A rank change must not flash the light on a wall. Taper sources
        // close to the cutoff and keep their flicker keyed to world position.
        lamps.sort_by(|a, b| b.0.total_cmp(&a.0));
        let min = lamps.get(LOCAL_SHADOWS).map_or(0.004, |v| v.0);
        lamps
            .into_iter()
            .take(LOCAL_SHADOWS)
            .map(|(s, mut l)| {
                let left = ((s - min) / (0.02 + 0.20 * min)).clamp(0., 1.);
                l.power *= left;
                (l, left)
            })
            .collect()
    }
    pub(crate) fn uniforms(&self, view: &WorldView, raster: &Raster, traced: bool) -> Uniforms {
        let r = &self.room;
        let c = &view.camera;
        let axis = |a: [f64; 3], w| [a[0] as f32, a[1] as f32, a[2] as f32, w];
        let packed = |a: [f32; 3], w| [a[0], a[1], a[2], w];
        let q = view.lens.q() as f32;
        let mut lights = [[0.; 4]; MAX_FLAMES];
        let mut colours = [[0.; 4]; MAX_FLAMES];
        let lamps = self.lights(view);
        let mut wicks = 0u32;
        let mut enclosed = 0u32;
        let mut beams = [[[0.; 4]; 2]; MAX_FLAMES];
        for (i, l) in lamps.iter().enumerate() {
            wicks |= u32::from(l.wick) << i;
            enclosed |= u32::from(l.enclosed) << i;
            if let Some(c) = l.cone {
                beams[i] = [
                    packed(c.direction, c.outer_cos),
                    [c.inner_cos, c.spill, c.gain, 0.],
                ];
            }
            lights[i] = packed(l.at, l.power);
            colours[i] = packed(l.colour, l.radius);
        }
        let shadows = if r.palette.classic || self.fire <= 0. {
            0
        } else {
            lamps.len() as u32
        };
        let [lo, hi] = r.bounds;
        let mut windows = [[0.; 4]; MAX_WINDOWS];
        let count = r.windows.len().min(MAX_WINDOWS);
        windows[..count].copy_from_slice(&r.windows[..count]);
        let (plane, slope) = self.projection();
        let pal = &r.palette;
        let mode = match r.source {
            Source::Window => 0.,
            Source::West => 1.,
            Source::Roof => 2.,
            Source::Sun => 3.,
            Source::Enclosed => 4.,
        };
        let mut plumes = [[0.; 4]; MAX_PLUMES];
        let mut sources = r.plumes.clone();
        if sources.len() > MAX_PLUMES {
            let origin = view.camera.pos;
            let dist = |v: &(Plume, [f32; 3])| {
                v.1.into_iter()
                    .zip(origin)
                    .map(|(x, y)| (f64::from(x) - y).powi(2))
                    .sum::<f64>()
            };
            sources.sort_by(|a, b| dist(a).total_cmp(&dist(b)));
        }
        for (&(kind, at), pl) in sources.iter().zip(&mut plumes) {
            *pl = packed(at, kind as u8 as f32);
        }
        let data = [
            axis(c.pos, self.time),
            axis(c.forward, q),
            axis(c.right, view.lens.focal(&view.rect).recip()),
            axis(c.up, q * view.lens.near),
            [0.; 4], // the image, see Uniforms::place
            plane,
            slope,
            packed(lo, self.softness),
            packed(hi, self.intensity),
            [self.density, self.shafts, self.low_mist, self.fire],
            [
                self.exposure,
                f32::from(self.night),
                lamps.len() as f32,
                [20., 36., 64.][self.quality.min(2)],
            ],
            [self.warmth, count as f32, mode, shadows as f32],
            packed(pal.base, pal.floor),
            packed(pal.haze, pal.density),
            [
                pal.scatter,
                f32::from(pal.classic),
                f32::from(pal.stained_glass),
                f32::from(!r.terrain.is_empty()),
            ],
            [
                self.bearing,
                self.elevation,
                if r.lamp_controls() {
                    self.elevation * 0.03
                } else {
                    1.
                },
                f32::from(r.has_sun()),
            ],
            [
                f32::from(r.lamp_controls()),
                f32::from(pal.underground),
                wicks as f32,
                sources.len().min(MAX_PLUMES) as f32,
            ],
            // Same world scale as the cosine-weighted rays. The game uses
            // 55 units per metre. The last lane is the lens' far plane.
            [
                self.occlusion.clamp(0., 2.),
                48.,
                f32::from(traced),
                view.lens.far,
            ],
            [0.; 4], // the covered part, see Uniforms::place
            [
                self.cloud_cover.clamp(0., 1.),
                self.wetness.clamp(0., 1.),
                if r.snow {
                    -1.
                } else {
                    f32::from(!r.streets.is_empty() && !r.damp)
                },
                enclosed as f32,
            ],
            [
                r.fill,
                if r.damp {
                    self.wetness.clamp(0., 1.)
                } else {
                    0.
                },
                r.water.len().min(8) as f32,
                0.,
            ],
            std::array::from_fn(|i| f32::from(r.water.get(i).copied().unwrap_or(i16::MIN))),
            std::array::from_fn(|i| f32::from(r.water.get(i + 4).copied().unwrap_or(i16::MIN))),
        ];
        let values: Vec<_> = data
            .into_iter()
            .chain(plumes)
            .chain(windows)
            .chain(lights)
            .chain(colours)
            .chain(beams.into_iter().flatten())
            .chain([self.sight])
            .flatten()
            .chain(self.horizon)
            .chain([self.calm.clamp(0., 1.), 0., 0., 0.])
            .collect();
        debug_assert_eq!(values.len() * 4, PARAM_BYTES as usize);
        let mut data = Uniforms { values, shadows };
        data.place(view, raster);
        data
    }
}
