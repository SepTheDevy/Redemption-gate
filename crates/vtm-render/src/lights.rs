//! Every light of a place in one list, and which of them can reach a given spot.
//!
//! The space is cut into cells, and each cell names up to sixteen lamps, strongest first. A
//! pixel asks only the lamps around it, so a street can have hundreds. The cells are filled
//! once on arrival. Lights that move are few. They follow the fixed ones in the same list and
//! are tried everywhere.
use crate::atmosphere::{Cone, Lamp};
use crate::style::{self, Flicker};

pub const FIXED: usize = 1023;
pub const MOVING: usize = 16;
pub const PER_CELL: usize = 16;
/// Layout of `Lamps` and `Lamp` in lamps.wgsl.
const HEADER: usize = 16;
const FLOATS: usize = 20;
pub const BYTES: u64 = ((HEADER + (FIXED + MOVING) * FLOATS) * 4) as u64;

/// Put this in front of a shader that uses the lamps.
pub const WGSL: &str = include_str!("shaders/lamps.wgsl");

const SMALLEST: f32 = 1.6 * style::METRE;
const CELLS: f32 = 200_000.;
/// Most cells along one side, a size every graphics card can hold.
const LONGEST: f32 = 256.;

/// Strength of a lamp that the level or a look calls one. Dark wood throws back only a twentieth
/// of what it gets, so a candle on a table has to be far stronger than the table is bright.
pub const LAMPS: f32 = 4.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub at: [f32; 3],
    /// Nothing is lit beyond this distance.
    pub reach: f32,
    pub colour: [f32; 3],
    /// Below zero the light darkens what it touches.
    pub power: f32,
    pub cone: Option<Cone>,
    pub flicker: Flicker,
    /// Lamps with different seeds do not flicker in step.
    pub seed: f32,
    /// Glow in the air around it.
    pub halo: f32,
    /// Radius of the flame, the bulb or the pane itself.
    pub size: f32,
    /// How fast the light fades on the way to its reach.
    pub fall: f32,
    pub shadow: bool,
    /// Zero for every lamp that stays. A light that is gone in a moment gets by with a rough
    /// shadow, and this is the share of it.
    pub brief: f32,
    /// Falls on people and nothing else, and only where the light painted on them is weak.
    pub faces: bool,
}
impl Default for Light {
    fn default() -> Self {
        Self {
            at: [0.; 3],
            reach: 5. * style::METRE,
            colour: [1.; 3],
            power: 1.,
            cone: None,
            flicker: Flicker::Steady,
            seed: 0.,
            halo: 0.,
            size: 0.06 * style::METRE,
            fall: 12.,
            shadow: true,
            brief: 0.,
            faces: false,
        }
    }
}
impl From<Lamp> for Light {
    fn from(lamp: Lamp) -> Self {
        Self {
            at: lamp.at,
            reach: lamp.radius,
            colour: lamp.colour,
            power: lamp.power,
            cone: lamp.cone,
            flicker: if lamp.wick {
                Flicker::Flame
            } else {
                Flicker::Steady
            },
            seed: seed(lamp.at),
            ..Self::default()
        }
    }
}
impl From<&style::Light> for Light {
    fn from(l: &style::Light) -> Self {
        Self {
            at: l.at,
            reach: l.reach,
            colour: l.colour,
            power: l.power,
            cone: l.cone.map(|(direction, half)| {
                let half = half.to_radians();
                Cone {
                    direction: unit(direction),
                    inner_cos: (half * 0.72).cos(),
                    outer_cos: half.cos(),
                    spill: 0.02,
                    gain: 0.98,
                }
            }),
            flicker: l.flicker,
            seed: seed(l.at),
            halo: l.halo,
            shadow: l.shadow,
            ..Self::default()
        }
    }
}
impl Light {
    /// What reaches a wall right beside the lamp.
    pub fn strength(&self) -> f32 {
        self.power * LAMPS
    }
    /// Strength at a distance, one at the lamp and zero at its reach. `lamp_fade` in
    /// lamps.wgsl is the same curve.
    pub fn fade(&self, distance: f32) -> f32 {
        let q = (distance / self.reach).powi(2);
        (1. - q).max(0.).powi(2) / (1. + self.fall * q)
    }
    /// What a cone lets through towards `d`, a direction away from the lamp.
    pub fn aim(&self, d: [f32; 3]) -> f32 {
        let Some(cone) = self.cone else { return 1. };
        let t = ((dot(unit(d), cone.direction) - cone.outer_cos)
            / (cone.inner_cos - cone.outer_cos).max(1e-4))
        .clamp(0., 1.);
        cone.spill + cone.gain * t * t * (3. - 2. * t)
    }
    pub fn weight(&self) -> f32 {
        let [r, g, b] = self.colour;
        self.power.abs() * (0.25 * r + 0.64 * g + 0.11 * b)
    }
    fn write(&self, out: &mut Vec<f32>, (time, gentle): (f32, bool), slot: Option<f32>) {
        let level = if gentle {
            self.flicker.gentle(time, self.seed)
        } else {
            self.flicker.at(time, self.seed)
        };
        let tint = self.flicker.colour(level);
        let cone = self.cone.unwrap_or(Cone {
            direction: [0., 0., -1.],
            // Below every cosine, so the lamp shines all round.
            inner_cos: -2.,
            outer_cos: -3.,
            spill: 0.,
            gain: 1.,
        });
        out.extend(self.at);
        out.push(self.reach);
        out.extend((0..3).map(|i| self.colour[i] * self.strength() * level * tint[i]));
        out.push(self.halo);
        out.extend(cone.direction);
        out.push(cone.outer_cos);
        out.extend([cone.inner_cos, cone.spill, cone.gain]);
        out.push(slot.unwrap_or(-1.));
        let brief = if self.faces { -1. } else { self.brief };
        out.extend([level - 1., brief, self.fall, self.size]);
    }
}

/// What was worked out beside the game for the lamps of a place, and how far it has faded in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Thrown {
    /// Width of a square in the sheet of `sight.rs`, and squares in a row.
    pub side: f32,
    pub across: f32,
    /// Shares from zero to one: shadows of the walls and light bounced off them.
    pub sight: f32,
    pub bounce: f32,
}

/// The fixed lamps of a place and the cells they reach.
#[derive(Clone, Debug)]
pub struct Table {
    pub lights: Vec<Light>,
    pub corner: [f32; 3],
    /// Width of a cell in world units.
    pub cell: f32,
    pub size: [u32; 3],
    /// Lamp numbers counted from one, zero after the last. x runs fastest, then y, then z.
    pub cells: Vec<[u16; PER_CELL]>,
}

impl Table {
    pub fn new([lo, hi]: [[f32; 3]; 2], mut lights: Vec<Light>) -> Self {
        lights.retain(|l| l.reach > 0. && l.weight() > 0.);
        if lights.len() > FIXED {
            log::warn!("{} lamps, the {FIXED} strongest are used", lights.len());
            let worth = |l: &Light| l.weight() * l.reach * l.reach;
            lights.sort_by(|a, b| worth(b).total_cmp(&worth(a)));
            lights.truncate(FIXED);
        }
        let span: [f32; 3] = std::array::from_fn(|i| (hi[i] - lo[i]).max(1.));
        let cell = (span.iter().product::<f32>() / CELLS)
            .cbrt()
            .max(SMALLEST)
            .max(span.into_iter().fold(0., f32::max) / LONGEST);
        let size = span.map(|s| (s / cell).ceil().clamp(1., LONGEST) as u32);
        let mut table = Self {
            corner: lo,
            cell,
            size,
            cells: vec![[0; PER_CELL]; size.iter().product::<u32>() as usize],
            lights,
        };
        let mut scores = vec![[0_f32; PER_CELL]; table.cells.len()];
        for (number, light) in (1_u16..).zip(&table.lights) {
            let from: [u32; 3] = std::array::from_fn(|i| {
                ((light.at[i] - light.reach - lo[i]) / cell).max(0.) as u32
            });
            let to: [u32; 3] = std::array::from_fn(|i| {
                let last = ((light.at[i] + light.reach - lo[i]) / cell).floor();
                (last + 1.).clamp(0., size[i] as f32) as u32
            });
            for z in from[2]..to[2] {
                for y in from[1]..to[1] {
                    for x in from[0]..to[0] {
                        let score = light.weight() * reaching(light, lo, cell, [x, y, z]);
                        if score <= 0. {
                            continue;
                        }
                        let at = (x + size[0] * (y + size[1] * z)) as usize;
                        let rank = scores[at].partition_point(|s| *s >= score);
                        if rank < PER_CELL {
                            scores[at].copy_within(rank..PER_CELL - 1, rank + 1);
                            table.cells[at].copy_within(rank..PER_CELL - 1, rank + 1);
                            scores[at][rank] = score;
                            table.cells[at][rank] = number;
                        }
                    }
                }
            }
        }
        table
    }

    /// Lamp numbers for a point, as `lamp_cell` in lamps.wgsl finds them.
    pub fn near(&self, p: [f32; 3]) -> impl Iterator<Item = &Light> {
        self.around(p).map(|i| &self.lights[i])
    }

    /// The same as places in the list.
    pub fn around(&self, p: [f32; 3]) -> impl Iterator<Item = usize> {
        let mut at = 0;
        let mut inside = true;
        for i in (0..3).rev() {
            let k = ((p[i] - self.corner[i]) / self.cell).floor();
            inside &= k >= 0. && k < self.size[i] as f32;
            at = at * self.size[i] as usize + k.max(0.) as usize;
        }
        let cell = if inside {
            self.cells[at]
        } else {
            [0; PER_CELL]
        };
        cell.into_iter()
            .take_while(|n| *n > 0)
            .map(|n| usize::from(n) - 1)
    }

    /// The buffer behind `lamps` in lamps.wgsl for one frame. `slot` gives the shadow map of a
    /// lamp by its place in the list, where the moving ones follow the fixed. Behind the point
    /// stands how far that map has faded in, 0.99 for all of it. `gentle` spares the eyes strong flashes.
    pub fn pack(
        &self,
        time: f32,
        gentle: bool,
        moving: &[Light],
        thrown: &Thrown,
        slot: impl Fn(usize) -> Option<f32>,
    ) -> Vec<f32> {
        let moving = &moving[..moving.len().min(MOVING)];
        let mut out = Vec::with_capacity(HEADER + (self.lights.len() + moving.len()) * FLOATS);
        out.extend(self.corner);
        out.push(1. / self.cell);
        out.extend(self.size.map(|s| s as f32));
        out.push(self.lights.len() as f32);
        out.push(moving.len() as f32);
        out.extend([thrown.side, thrown.across, thrown.sight, thrown.bounce]);
        out.resize(HEADER, 0.);
        for (i, light) in self.lights.iter().chain(moving).enumerate() {
            light.write(&mut out, (time, gentle), slot(i));
        }
        out
    }
}

/// The most of a lamp's light that can arrive anywhere in a cell.
fn reaching(light: &Light, lo: [f32; 3], cell: f32, at: [u32; 3]) -> f32 {
    let mut near = 0.;
    let mut centre = [0.; 3];
    for i in 0..3 {
        let from = lo[i] + at[i] as f32 * cell;
        near += (light.at[i].clamp(from, from + cell) - light.at[i]).powi(2);
        centre[i] = from + 0.5 * cell - light.at[i];
    }
    let near = light.fade(near.sqrt());
    let Some(cone) = light.cone else { return near };
    if near <= 0. {
        return 0.;
    }
    // Widen the cone by the angle under which the lamp sees the cell.
    let far = dot(centre, centre).sqrt();
    let radius = 0.5 * cell * 3_f32.sqrt();
    let seen = if far <= radius {
        1.
    } else {
        let off = (dot(centre, cone.direction) / far).clamp(-1., 1.).acos();
        let aside = (off - (radius / far).asin()).max(0.);
        let t = ((aside.cos() - cone.outer_cos) / (cone.inner_cos - cone.outer_cos).max(1e-4))
            .clamp(0., 1.);
        cone.spill + cone.gain * t * t * (3. - 2. * t)
    };
    if seen < 0.004 { 0. } else { near * seen }
}

fn seed(at: [f32; 3]) -> f32 {
    (at[0] * 0.0137 + at[1] * 0.0813 + at[2] * 0.0129).rem_euclid(97.)
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(v: [f32; 3]) -> [f32; 3] {
    let long = dot(v, v).sqrt().max(1e-6);
    v.map(|c| c / long)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALL: [[f32; 3]; 2] = [[-2000., -900., 0.], [2600., 1500., 500.]];

    /// A repeatable spread of points and lamps.
    fn scatter(n: usize) -> impl Iterator<Item = [f32; 3]> {
        (1..=n).map(|i| {
            let t = i as f32;
            std::array::from_fn(|k| {
                let share = (t * [0.754_88, 0.569_84, 0.430_16][k]).fract();
                HALL[0][k] + share * (HALL[1][k] - HALL[0][k])
            })
        })
    }

    #[test]
    fn a_cell_names_every_lamp_that_reaches_it() {
        let lights: Vec<_> = scatter(60)
            .enumerate()
            .map(|(i, at)| Light {
                at,
                reach: 180. + 7. * (i % 30) as f32,
                cone: (i % 3 == 0).then(|| Cone {
                    direction: unit([0.3, -0.2, -1.]),
                    inner_cos: 0.8,
                    outer_cos: 0.6,
                    spill: 0.,
                    gain: 1.,
                }),
                ..Light::default()
            })
            .collect();
        let table = Table::new(HALL, lights.clone());
        for p in scatter(4000) {
            let near: Vec<_> = table.near(p).collect();
            for light in &lights {
                let d: [f32; 3] = std::array::from_fn(|i| p[i] - light.at[i]);
                let level = light.fade(dot(d, d).sqrt()) * light.aim(d);
                assert!(
                    level < 0.005 || near.len() == PER_CELL || near.contains(&light),
                    "{p:?} misses the lamp at {:?} with {level}",
                    light.at
                );
            }
        }
        assert_eq!(table.near([-5000., 0., 0.]).count(), 0);
    }

    #[test]
    fn a_crowded_cell_keeps_the_strongest() {
        let crowd = (1..=40).map(|i| Light {
            at: [300., 200., 100.],
            power: i as f32,
            ..Light::default()
        });
        let table = Table::new(HALL, crowd.collect());
        let kept: Vec<_> = table.near([310., 205., 90.]).map(|l| l.power).collect();
        assert_eq!(kept, (25..=40).rev().map(|i| i as f32).collect::<Vec<_>>());
    }

    #[test]
    fn a_large_level_stays_small_in_memory() {
        let city = [[-20_000.; 3], [20_000., 20_000., 4000.]];
        let lights = (0..1200).map(|i| Light {
            at: [i as f32 * 30. - 18_000., 0., 200.],
            power: 0.5 + (i % 7) as f32,
            ..Light::default()
        });
        let table = Table::new(city, lights.collect());
        assert_eq!(table.lights.len(), FIXED);
        assert!(table.cells.len() < 300_000 && table.size.iter().all(|s| *s <= 256));
    }

    #[test]
    fn a_frame_fits_the_buffer() {
        let table = Table::new(
            HALL,
            scatter(FIXED + 9)
                .map(|at| Light {
                    at,
                    ..Light::default()
                })
                .collect(),
        );
        let mut moving = [Light::default(); 20];
        moving[1].brief = 0.5;
        moving[2].faces = true;
        let thrown = Thrown {
            side: 64.,
            across: 7.,
            sight: 0.5,
            bounce: 1.,
        };
        let data = table.pack(3.2, false, &moving, &thrown, |i| {
            (i % 2 == 0).then_some(i as f32)
        });
        assert_eq!(data.len() as u64 * 4, BYTES);
        assert_eq!(data[7..9], [FIXED as f32, MOVING as f32]);
        assert_eq!(data[9..13], [64., 7., 0.5, 1.]);
        // The first lamp: reach, light, then the shadow map of the first and none for the second.
        assert_eq!(data[HEADER + 3], 5. * style::METRE);
        assert_eq!(data[HEADER + 15], 0.);
        assert_eq!(data[HEADER + FLOATS + 15], -1.);
        // A light that stays, one that is gone in a moment and one for faces only.
        let brief = |n: usize| data[HEADER + (FIXED + n) * FLOATS + 17];
        assert_eq!([0, 1, 2].map(brief), [0., 0.5, -1.]);
    }

    #[test]
    fn the_shader_is_valid() {
        use wgpu::naga::{front::wgsl, valid};
        let text = format!(
            "{WGSL}
            @group(0) @binding(0) var<storage,read> lamps: Lamps;
            @group(0) @binding(1) var lamp_cells: texture_3d<u32>;
            @fragment fn main(@builtin(position) p:vec4f)->@location(0) vec4f {{
                return vec4f(lamps_at(p.xyz),1.);
            }}"
        );
        let module =
            wgsl::parse_str(&text).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&text)));
        let size = |name: &str| {
            let (_, t) = module
                .types
                .iter()
                .find(|(_, t)| t.name.as_deref() == Some(name))
                .unwrap();
            t.inner.size(module.to_ctx())
        };
        assert_eq!(size("Lamp"), FLOATS as u32 * 4);
        assert_eq!(size("Lamps"), (HEADER + FLOATS) as u32 * 4);
        valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::empty())
            .validate(&module)
            .unwrap();
    }

    #[test]
    fn written_lamps_become_lights() {
        let mut looks = std::collections::BTreeMap::new();
        let text = "look x\n lamp 10 20 30 #ff8000 4m 1.5 candle cone 0 0 -2 30 halo 0.7\n";
        style::read(text, &mut looks).unwrap();
        let light = Light::from(&looks["x"].lights[0]);
        assert_eq!((light.reach, light.halo), (4. * style::METRE, 0.7));
        assert_eq!(light.flicker, Flicker::Candle);
        assert!(light.aim([0., 0., -5.]) > 0.99 && light.aim([1., 0., 0.]) < 0.03);
        assert!((light.fade(0.), light.fade(light.reach)) == (1., 0.));
    }
}
