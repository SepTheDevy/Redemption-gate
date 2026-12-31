//! The ground beyond the built floors of a place under the open sky. The levels have no floor below a house that
//! cannot be entered and none past the last wall. Where nobody means harm the view shows no black there
//! ([`super::SceneState::calm`]), so the paving of the place goes on: the same materials in the same size, a finger's
//! breadth below the real floors.
//!
//! The plan of the level is surveyed in squares of half a metre ([`Survey`]). A square without a floor takes its
//! height from the floors around it and its material from the nearest one, unless something lower is built there or
//! the nearest thing is water. The squares are drawn as few large tiles where the ground is even ([`Cover`]).

use std::collections::BTreeMap;

use render::surface::SurfaceKind;
use render::world3d::arena::{FrameArena, Polys};
use render::world3d::scene::{WorldVertex, WorldView, polygon_culled};
use vtm_formats::world::nil;

use super::atmosphere::{probe, water_material};
use super::location::solid;
use super::reuse::{MatName, mat_name};
use super::{
    GROUP_NO_BACKFACE, GROUP_NOT_NORMAL, GROUP_SKY_WINDOW, GROUP_TRANSPARENT, f64v, surfaces,
};

/// Half a metre.
const TAP: f64 = 27.5;
/// The ground goes on for fifty metres past the last floor.
const MARGIN: usize = 100;
/// One draw covers at most this many squares in each direction.
const TILE: usize = 64;
/// More squares than this in one direction are not surveyed.
const SIDE: usize = 1600;
/// The ground lies this much below the floors.
const BELOW: f32 = 2.;
/// What is built less than this above the ground still belongs to it.
const SAME: f32 = 30.;
/// Kerbs, steps and boards lie this close to the paving around them. A roof people walk on does not.
const STEP: f32 = 120.;
/// How much the ground rises over a length, seen from a floor that lies lower. More of it would hide the people there.
const RISE: f32 = 0.5;
/// Less water than this share of the floors is a fountain. More of it has a bank, and the ground ends there.
const RIVER: f64 = 0.05;
/// The least share of the floors a material must cover to go on beyond them.
const COMMON: f64 = 0.08;
/// Out of the lamplight the ground is a little darker than the floors people walk on.
const DIM: f32 = 0.7;

/// The ground of one tile in one material.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub polygons: Polys,
    pub material: Option<MatName>,
    /// The corners of the box around it.
    pub bounds: [[f64; 3]; 2],
}

impl Piece {
    /// Whether the box around it reaches into the view.
    pub fn seen(&self, view: &WorldView) -> bool {
        let corners: [WorldVertex; 8] = std::array::from_fn(|i| WorldVertex {
            pos: std::array::from_fn(|k| self.bounds[i >> k & 1][k]),
            diffuse: 0,
            uv: [[0.; 2]; 2],
        });
        !polygon_culled(view, None, &corners)
    }
}

/// A surface one could stand on.
struct Face<'a> {
    corners: Vec<[f64; 3]>,
    vertices: &'a [nil::SurfaceVertex],
    group: &'a nil::Group,
    /// Its height at x, y is `z + slope · (x, y)`.
    z: f64,
    slope: [f64; 2],
    /// The area in the plan. It is negative if the corners run clockwise.
    area: f64,
    walked: bool,
    water: bool,
}

impl<'a> Face<'a> {
    fn of(
        sector: &'a nil::Sector,
        group: &'a nil::Group,
        surface: &nil::Surface,
        vertices: &'a [nil::SurfaceVertex],
        water: bool,
    ) -> Option<Self> {
        let corners: Vec<[f64; 3]> = vertices
            .iter()
            .filter_map(|v| sector.vertices.get(usize::from(v.vertex)))
            .map(|p| f64v(*p))
            .collect();
        if corners.len() < 3 || corners.len() != vertices.len() {
            return None;
        }
        let next = corners.iter().cycle().skip(1);
        let mut n = [0.; 3];
        for (a, b) in corners.iter().zip(next) {
            for (k, n) in n.iter_mut().enumerate() {
                let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                *n += (a[i] - b[i]) * (a[j] + b[j]) / 2.;
            }
        }
        // No steeper than sixty degrees.
        let whole = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if n[2].abs() < 0.5 * whole || n[2].abs() < 1. {
            return None;
        }
        let seen_from_below = sector
            .planes
            .get(usize::from(surface.plane))
            .is_some_and(|p| p.normal[2] < 0.);
        if seen_from_below && group.flags & GROUP_NO_BACKFACE == 0 {
            return None;
        }
        let slope = [-n[0] / n[2], -n[1] / n[2]];
        let count = corners.len() as f64;
        let z = corners
            .iter()
            .map(|c| c[2] - slope[0] * c[0] - slope[1] * c[1])
            .sum::<f64>()
            / count;
        Some(Self {
            corners,
            vertices,
            group,
            z,
            slope,
            area: n[2],
            walked: !water && group.flags & nil::GROUP_WALKABLE != 0,
            water,
        })
    }

    fn height(&self, x: f64, y: f64) -> f64 {
        self.z + self.slope[0] * x + self.slope[1] * y
    }

    fn material(&self) -> Option<u16> {
        u16::try_from(self.group.material).ok()
    }

    /// Where the picture of the material lies on the plan: its coordinates are `k[0]·x + k[1]·y + k[2]`.
    fn mapping(&self) -> Option<[[f64; 3]; 2]> {
        let (a, b) = (self.corners.first()?, self.corners.get(1)?);
        let e = [b[0] - a[0], b[1] - a[1]];
        // The third corner that makes the largest triangle.
        let (third, det) = (2..self.corners.len())
            .map(|i| {
                let c = self.corners[i];
                (i, e[0] * (c[1] - a[1]) - e[1] * (c[0] - a[0]))
            })
            .max_by(|p, q| p.1.abs().total_cmp(&q.1.abs()))?;
        if det.abs() < 1. {
            return None;
        }
        let f = [self.corners[third][0] - a[0], self.corners[third][1] - a[1]];
        let uv = |i: usize, k: usize| f64::from(self.vertices[i].uv[k]);
        Some(std::array::from_fn(|k| {
            let (p, q) = (uv(1, k) - uv(0, k), uv(third, k) - uv(0, k));
            let along = [(p * f[1] - q * e[1]) / det, (q * e[0] - p * f[0]) / det];
            [
                along[0],
                along[1],
                uv(0, k) - along[0] * a[0] - along[1] * a[1],
            ]
        }))
    }

    /// The light painted on the floor, as the game shows it: 0 to 255 for each colour.
    fn painted(&self, level: &nil::Level) -> [f32; 3] {
        let count = self.vertices.len() as f32;
        let maps: Vec<_> = self
            .group
            .lightmaps
            .iter()
            .filter(|l| matches!(l.reserved, 0..10 | 16..24))
            .filter_map(|l| level.lightmaps.get(usize::try_from(l.index).ok()?))
            .collect();
        let mut light = [0.; 3];
        if maps.is_empty() {
            for v in self.vertices {
                for (k, light) in light.iter_mut().enumerate() {
                    *light += (v.colour >> (16 - 8 * k) & 0xff) as f32 / count;
                }
            }
            return light;
        }
        // Half way from the middle to every corner.
        let middle: [f32; 2] = std::array::from_fn(|k| {
            self.vertices.iter().map(|v| v.lightmap_uv[k]).sum::<f32>() / count
        });
        for v in self.vertices {
            let uv = std::array::from_fn(|k| (v.lightmap_uv[k] + middle[k]) / 2.);
            for map in &maps {
                let here = probe::sample(map, uv);
                for (light, here) in light.iter_mut().zip(here) {
                    *light += here / count;
                }
            }
        }
        light.map(|l| l.min(255.))
    }
}

/// Every surface of a level that looks up and is drawn.
fn faces(level: &nil::Level) -> Vec<Face<'_>> {
    let mut out = Vec::new();
    for sector in &level.sectors {
        let (mut surface, mut corner) = (0, 0);
        for group in &sector.groups {
            let name = usize::try_from(group.material)
                .ok()
                .and_then(|m| level.materials.get(m))
                .map(|m| own_name(m));
            let water = name.is_some_and(|n| water_material(&n));
            let hidden = GROUP_SKY_WINDOW | GROUP_NOT_NORMAL;
            let clear = solid(group.flags).0 & GROUP_TRANSPARENT != 0 && !water;
            for _ in 0..group.surface_count {
                let Some(sf) = sector.surfaces.get(surface) else {
                    break;
                };
                let run = corner..corner + usize::from(sf.vertex_count);
                (surface, corner) = (surface + 1, run.end);
                if group.flags & hidden != 0 || clear {
                    continue;
                }
                if let Some(vertices) = sector.surface_vertices.get(run) {
                    out.extend(Face::of(sector, group, sf, vertices, water));
                }
            }
        }
    }
    out
}

/// The name of a material without its folder.
fn own_name(material: &[u8]) -> String {
    let name = String::from_utf8_lossy(material).to_ascii_lowercase();
    name.rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// Whether the ground of a town can be made of it. The boards of a landing stage or a stall end where they end.
fn paves(material: &[u8]) -> bool {
    use SurfaceKind::*;
    let kind = surfaces::kind_of(&String::from_utf8_lossy(material), 0);
    matches!(
        kind,
        Plain
            | Stone
            | Cobble
            | Brick
            | Concrete
            | Asphalt
            | Marble
            | Tile
            | Earth
            | Foliage
            | Snow
            | Ice
    )
}

/// What the plan shows in one square.
#[derive(Clone, Copy)]
struct Square {
    /// The lowest floor people walk on, at its lowest point within the square, and its material.
    floor: Option<(f32, u16)>,
    /// The lowest surface of any kind.
    lowest: f32,
    /// Whether that is water.
    water: bool,
}

const EMPTY: Square = Square {
    floor: None,
    lowest: f32::INFINITY,
    water: false,
};

/// The plan of a level in squares.
struct Survey {
    width: usize,
    height: usize,
    /// The place of the first corner, in squares.
    first: [f64; 2],
    squares: Vec<Square>,
    /// The height of the ground in every square, with a floor or without.
    ground: Vec<f32>,
    /// How far the nearest floor or water is, in squares.
    away: Vec<f32>,
    /// The material the ground goes on with where it does, 0 for none and the number of the material plus one.
    laid: Vec<u16>,
}

impl Survey {
    fn of(level: &nil::Level, faces: &[Face]) -> Option<Self> {
        let floors = || faces.iter().filter(|f| f.walked);
        let mut bounds = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
        for c in floors().flat_map(|f| &f.corners) {
            for k in 0..2 {
                bounds[0][k] = bounds[0][k].min(c[k]);
                bounds[1][k] = bounds[1][k].max(c[k]);
            }
        }
        let first = bounds[0].map(|c| (c / TAP).floor() - MARGIN as f64);
        let last = bounds[1].map(|c| (c / TAP).ceil() + MARGIN as f64);
        let [width, height] = std::array::from_fn(|k| (last[k] - first[k]).max(0.) as usize);
        if !(1..=SIDE).contains(&width) || !(1..=SIDE).contains(&height) {
            return None;
        }
        let mut survey = Self {
            width,
            height,
            first,
            squares: vec![EMPTY; width * height],
            ground: Vec::new(),
            away: Vec::new(),
            laid: Vec::new(),
        };
        for f in faces {
            survey.enter(f);
        }
        // At first only the paving tells how high the ground lies, then every floor close to that.
        let paving = common(level, faces);
        let rough = survey.carried_on(&|_, (_, material)| paving.contains(&material));
        survey.ground = survey.carried_on(&|i, (z, _)| (z - rough[i]).abs() <= STEP);
        survey.keep_low();
        survey.lay(&paving);
        Some(survey)
    }

    /// Marks the squares whose middle lies on the face.
    fn enter(&mut self, f: &Face) {
        let at = |c: &[f64; 3], k: usize| c[k] / TAP - self.first[k] - 0.5;
        let corners: Vec<[f64; 2]> = f.corners.iter().map(|c| [at(c, 0), at(c, 1)]).collect();
        let span = |k: usize| {
            corners
                .iter()
                .fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], c| {
                    [a.min(c[k]), b.max(c[k])]
                })
        };
        let [low, high] = span(1);
        let within = |from: f64, to: f64, end: usize| {
            let from = from.ceil().max(0.) as usize;
            let to = (to.floor() + 1.).clamp(0., end as f64) as usize;
            from..to
        };
        let droop = (f.slope[0].abs() + f.slope[1].abs()) * TAP / 2.;
        for y in within(low, high, self.height) {
            let row = y as f64;
            let mut run = [f64::INFINITY, f64::NEG_INFINITY];
            for (i, a) in corners.iter().enumerate() {
                let b = corners[(i + 1) % corners.len()];
                if (a[1] - row) * (b[1] - row) > 0. {
                    continue;
                }
                let ends = if a[1] == b[1] {
                    [a[0], b[0]]
                } else {
                    [a[0] + (b[0] - a[0]) * (row - a[1]) / (b[1] - a[1]); 2]
                };
                run = [
                    run[0].min(ends[0]).min(ends[1]),
                    run[1].max(ends[0]).max(ends[1]),
                ];
            }
            for x in within(run[0], run[1], self.width) {
                let place = |i: usize, k: usize| (i as f64 + self.first[k] + 0.5) * TAP;
                let z = f.height(place(x, 0), place(y, 1));
                let square = &mut self.squares[y * self.width + x];
                if (z as f32) < square.lowest {
                    square.lowest = z as f32;
                    square.water = f.water;
                }
                let low = (z - droop) as f32;
                if f.walked
                    && square.floor.is_none_or(|(z, _)| low < z)
                    && let Some(material) = f.material()
                {
                    square.floor = Some((low, material));
                }
            }
        }
    }

    /// Carries the heights of the floors that lie on the ground on into all other squares: roughly at first, from
    /// ever larger squares, and then smoothed until every slope begins at the floors themselves.
    fn carried_on(&self, on_the_ground: &dyn Fn(usize, (f32, u16)) -> bool) -> Vec<f32> {
        let floors = self.squares.iter().enumerate();
        let known: Vec<[f32; 2]> = floors
            .map(|(i, s)| {
                let floor = s.floor.filter(|f| on_the_ground(i, *f));
                floor.map_or([0.; 2], |(z, _)| [z, 1.])
            })
            .collect();
        let mut sizes = vec![[self.width, self.height]];
        let mut levels = vec![known.clone()];
        while let Some(&[w, h]) = sizes.last()
            && w.max(h) > 1
        {
            let half = [w.div_ceil(2), h.div_ceil(2)];
            let mut next = vec![[0f32; 2]; half[0] * half[1]];
            for (i, [z, weight]) in levels[levels.len() - 1].iter().enumerate() {
                let sum = &mut next[i / w / 2 * half[0] + i % w / 2];
                *sum = [sum[0] + z * weight, sum[1] + weight];
            }
            for [z, weight] in &mut next {
                *z /= weight.max(f32::MIN_POSITIVE);
                *weight = weight.min(1.);
            }
            sizes.push(half);
            levels.push(next);
        }
        let mut rough: Vec<f32> = levels
            .pop()
            .unwrap_or_default()
            .iter()
            .map(|l| l[0])
            .collect();
        sizes.pop();
        while let (Some(own), Some([w, h])) = (levels.pop(), sizes.pop()) {
            let from = [w.div_ceil(2), h.div_ceil(2)];
            rough = own
                .iter()
                .enumerate()
                .map(|(i, [z, weight])| {
                    if *weight >= 1. {
                        return *z;
                    }
                    z * weight + between(&rough, from, [i % w, i / w]) * (1. - weight)
                })
                .collect();
        }
        for round in 0..12 {
            for i in 0..rough.len() {
                let i = if round % 2 == 0 {
                    i
                } else {
                    rough.len() - 1 - i
                };
                if known[i][1] == 0. {
                    let around = self.beside(i).map(|j| rough[j]);
                    rough[i] += 1.6 * (around.iter().sum::<f32>() / 4. - rough[i]);
                }
            }
        }
        rough
    }

    /// Keeps the ground low enough around every floor that the camera sees the people there from all sides. No
    /// ground lies above a floor. A cellar far below the streets would have it around its pillars, up to the ceiling.
    fn keep_low(&mut self) {
        let floors = self.squares.iter().zip(&self.ground);
        let mut most: Vec<f32> = floors
            .map(|(s, ground)| match s.floor {
                Some((z, _)) if z < *ground => z,
                Some((z, _)) => z + SAME,
                None => f32::INFINITY,
            })
            .collect();
        let (w, h) = (self.width as isize, self.height as isize);
        let straight = RISE * TAP as f32;
        let across = straight * std::f32::consts::SQRT_2;
        let before = [
            (-1, 0, straight),
            (0, -1, straight),
            (-1, -1, across),
            (1, -1, across),
        ];
        for turn in [1, -1] {
            for i in 0..w * h {
                let i = if turn > 0 { i } else { w * h - 1 - i };
                let (x, y) = (i % w, i / w);
                for (dx, dy, more) in before {
                    let (x, y) = (x + turn * dx, y + turn * dy);
                    if (0..w).contains(&x) && (0..h).contains(&y) {
                        let there = most[(y * w + x) as usize] + more;
                        most[i as usize] = most[i as usize].min(there);
                    }
                }
            }
        }
        for ((ground, most), square) in self.ground.iter_mut().zip(most).zip(&self.squares) {
            *ground = ground.min(square.floor.map_or(most, |(z, _)| z));
        }
    }

    /// The four squares next to a square. At the edge of the plan it is its own neighbour.
    fn beside(&self, i: usize) -> [usize; 4] {
        let (x, y) = (i % self.width, i / self.width);
        [
            i - usize::from(x > 0),
            i + usize::from(x + 1 < self.width),
            if y > 0 { i - self.width } else { i },
            if y + 1 < self.height {
                i + self.width
            } else {
                i
            },
        ]
    }

    /// Decides where the ground goes on and with what.
    fn lay(&mut self, common: &[u16]) {
        let floors = self.squares.iter().filter(|s| s.floor.is_some()).count();
        let water = self.squares.iter().filter(|s| s.water).count();
        let river = water as f64 >= RIVER * floors as f64;
        let built = nearest(
            self.width,
            self.squares
                .iter()
                .map(|s| s.floor.is_some() || river && s.water),
        );
        let paved = nearest(
            self.width,
            self.squares
                .iter()
                .map(|s| s.floor.is_some_and(|(_, m)| common.contains(&m))),
        );
        let away = |i: usize, seed: [u16; 2]| {
            let d = |a: usize, b: u16| a as f32 - f32::from(b);
            d(i % self.width, seed[0]).hypot(d(i / self.width, seed[1]))
        };
        let index = |seed: [u16; 2]| usize::from(seed[1]) * self.width + usize::from(seed[0]);
        self.away = built.iter().enumerate().map(|(i, s)| away(i, *s)).collect();
        let bare = |i: usize| {
            self.squares[i].lowest > self.ground[i] + SAME
                && self.away[i] <= MARGIN as f32
                && !(river && self.squares[index(built[i])].water)
        };
        let bare: Vec<bool> = (0..self.squares.len()).map(bare).collect();
        let near = |i: usize| {
            let (x, y) = (i % self.width, i / self.width);
            (y.max(1) - 1..=(y + 1).min(self.height - 1)).any(|y| {
                (x.max(1) - 1..=(x + 1).min(self.width - 1)).any(|x| bare[y * self.width + x])
            })
        };
        self.laid = (0..self.squares.len())
            .map(|i| {
                let floor = self.squares[i].floor.is_some();
                if paved[i] == NOWHERE || !(bare[i] || floor && near(i)) {
                    return 0;
                }
                self.squares[index(paved[i])]
                    .floor
                    .map_or(0, |(_, m)| m + 1)
            })
            .collect();
    }

    /// The material the ground goes on with in a square, 0 outside the plan as well.
    fn laid_at(&self, [x, y]: [usize; 2]) -> u16 {
        if x < self.width && y < self.height {
            self.laid[y * self.width + x]
        } else {
            0
        }
    }

    /// The height of the ground at a corner of the squares: below everything that belongs to it around there.
    fn corner(&self, x: usize, y: usize) -> f32 {
        let mut low = f32::INFINITY;
        for y in y.max(1) - 1..(y + 1).min(self.height) {
            for x in x.max(1) - 1..(x + 1).min(self.width) {
                let i = y * self.width + x;
                let (ground, lowest) = (self.ground[i], self.squares[i].lowest);
                low = low.min(if lowest > ground - SAME {
                    ground.min(lowest)
                } else {
                    ground
                });
            }
        }
        low - BELOW
    }
}

/// The value of a grid half as fine at the middle of a square of the finer one.
fn between(coarse: &[f32], size: [usize; 2], at: [usize; 2]) -> f32 {
    let [x, y]: [[(usize, f32); 2]; 2] = std::array::from_fn(|k| {
        let (own, last) = (at[k] / 2, size[k] - 1);
        let other = if at[k].is_multiple_of(2) {
            own.max(1) - 1
        } else {
            (own + 1).min(last)
        };
        [(own, 0.75), (other, 0.25)]
    });
    y.iter()
        .flat_map(|(y, b)| x.iter().map(move |(x, a)| coarse[y * size[0] + x] * a * b))
        .sum()
}

const NOWHERE: [u16; 2] = [u16::MAX; 2];

/// For every square the nearest of the marked ones, found in two sweeps over the plan.
fn nearest(width: usize, marked: impl Iterator<Item = bool>) -> Vec<[u16; 2]> {
    let mut out: Vec<[u16; 2]> = marked
        .enumerate()
        .map(|(i, m)| {
            if m {
                [(i % width) as u16, (i / width) as u16]
            } else {
                NOWHERE
            }
        })
        .collect();
    let height = out.len() / width;
    let far = |seed: [u16; 2], x: usize, y: usize| {
        if seed == NOWHERE {
            return i64::MAX;
        }
        let (dx, dy) = (i64::from(seed[0]) - x as i64, i64::from(seed[1]) - y as i64);
        dx * dx + dy * dy
    };
    let mut look = |x: usize, y: usize, dx: isize, dy: isize| {
        let (Some(a), Some(b)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else {
            return;
        };
        if a >= width || b >= height {
            return;
        }
        let (own, other) = (out[y * width + x], out[b * width + a]);
        if far(other, x, y) < far(own, x, y) {
            out[y * width + x] = other;
        }
    };
    for back in [false, true] {
        let step = if back { 1 } else { -1 };
        for row in 0..height {
            let y = if back { height - 1 - row } else { row };
            for x in 0..width {
                let x = if back { width - 1 - x } else { x };
                for (dx, dy) in [(step, 0), (0, step), (step, step), (-step, step)] {
                    look(x, y, dx, dy);
                }
            }
            for x in 0..width {
                look(if back { x } else { width - 1 - x }, y, -step, 0);
            }
        }
    }
    out
}

/// The materials that cover much of the floors and can pave a town, or the one that covers the most of all.
fn common(level: &nil::Level, faces: &[Face]) -> Vec<u16> {
    let mut areas: BTreeMap<u16, f64> = BTreeMap::new();
    for f in faces.iter().filter(|f| f.walked) {
        if let Some(m) = f.material() {
            *areas.entry(m).or_default() += f.area.abs();
        }
    }
    let whole: f64 = areas.values().sum();
    areas.retain(|m, _| {
        level
            .materials
            .get(usize::from(*m))
            .is_some_and(|m| paves(m))
    });
    let most = areas.values().copied().fold(0., f64::max);
    areas.retain(|_, area| *area >= most.min(COMMON * whole));
    areas.into_keys().collect()
}

/// How the ground is drawn in one of the materials.
struct Paving {
    name: MatName,
    colour: u32,
    /// The mapping of most of its floors ([`Face::mapping`]).
    mapping: [[f64; 3]; 2],
}

impl Paving {
    fn of(level: &nil::Level, faces: &[Face], material: u16) -> Option<Self> {
        let mut light = [0.; 3];
        let mut whole = 0.;
        // For every way the picture lies: the area, and the largest floor with its mapping.
        let mut ways = BTreeMap::new();
        for f in faces
            .iter()
            .filter(|f| f.walked && f.material() == Some(material))
        {
            let area = f.area.abs();
            whole += area;
            for (sum, l) in light.iter_mut().zip(f.painted(level)) {
                *sum += f64::from(l) * area;
            }
            if let Some(m) = f.mapping() {
                let way = [m[0][0], m[0][1], m[1][0], m[1][1]].map(|k| (k * 65536.).round() as i64);
                let (sum, largest, own) = ways.entry(way).or_insert((0., 0., m));
                *sum += area;
                if area > *largest {
                    (*largest, *own) = (area, m);
                }
            }
        }
        let (_, _, mapping) = ways.into_values().max_by(|a, b| a.0.total_cmp(&b.0))?;
        let colour = light.iter().fold(0xff, |colour, l| {
            colour << 8 | (l / whole * f64::from(DIM)).round() as u32
        });
        Some(Self {
            name: mat_name(level.materials.get(usize::from(material))?),
            colour,
            mapping,
        })
    }
}

/// Some squares drawn as one.
struct Quad {
    at: [usize; 2],
    size: usize,
    laid: u16,
}

/// The ground as few quads: large ones where it is even, small ones along the walls and on slopes.
struct Cover<'a> {
    survey: &'a Survey,
    /// The heights of the corners of the squares.
    heights: Vec<f32>,
    /// The corners at which a quad ends. A larger one beside it bends there as well, so no crack opens between them.
    ends: Vec<bool>,
    /// The quads of every tile, one material after the other.
    tiles: Vec<Vec<Quad>>,
}

impl<'a> Cover<'a> {
    fn of(survey: &'a Survey) -> Self {
        let (across, down) = (survey.width + 1, survey.height + 1);
        let mut cover = Self {
            survey,
            heights: (0..across * down)
                .map(|i| survey.corner(i % across, i / across))
                .collect(),
            ends: vec![false; across * down],
            tiles: Vec::new(),
        };
        for y in (0..survey.height).step_by(TILE) {
            for x in (0..survey.width).step_by(TILE) {
                let mut quads = Vec::new();
                cover.gather([x, y], TILE, &mut quads);
                quads.sort_by_key(|q| q.laid);
                cover.tiles.push(quads);
            }
        }
        cover
    }

    fn index(&self, [x, y]: [usize; 2]) -> usize {
        y * (self.survey.width + 1) + x
    }

    fn gather(&mut self, at: [usize; 2], size: usize, quads: &mut Vec<Quad>) {
        if size > 1 && !self.even(at, size) {
            let half = size / 2;
            for [x, y] in [[0, 0], [half, 0], [0, half], [half, half]] {
                self.gather([at[0] + x, at[1] + y], half, quads);
            }
            return;
        }
        let laid = self.survey.laid_at(at);
        if laid == 0 {
            return;
        }
        for [x, y] in [[0, 0], [size, 0], [0, size], [size, size]] {
            let i = self.index([at[0] + x, at[1] + y]);
            self.ends[i] = true;
        }
        quads.push(Quad { at, size, laid });
    }

    /// Whether one quad can stand for these squares. Far from the floors it need not follow every rise.
    fn even(&self, [x, y]: [usize; 2], size: usize) -> bool {
        let laid = self.survey.laid_at([x, y]);
        let mut squares = (y..y + size).flat_map(|y| (x..x + size).map(move |x| [x, y]));
        if squares.any(|at| self.survey.laid_at(at) != laid) {
            return false;
        }
        if laid == 0 {
            return true;
        }
        let height = |x: usize, y: usize| self.heights[self.index([x, y])];
        let [a, b, c, d] = [
            height(x, y),
            height(x + size, y),
            height(x, y + size),
            height(x + size, y + size),
        ];
        (0..=size).all(|j| {
            let v = j as f32 / size as f32;
            let (left, right) = (a + (c - a) * v, b + (d - b) * v);
            (0..=size).all(|i| {
                let at = (y + j).min(y + size - 1) * self.survey.width + (x + i).min(x + size - 1);
                let slack = 0.75 + 0.02 * TAP as f32 * self.survey.away[at];
                let flat = left + (right - left) * i as f32 / size as f32;
                (height(x + i, y + j) - flat).abs() <= slack
            })
        })
    }

    /// The corners around a quad, counterclockwise on the plan.
    fn around(&self, quad: &Quad) -> Vec<[usize; 2]> {
        let ([x, y], s) = (quad.at, quad.size);
        let sides = (0..s)
            .map(|i| [x + i, y])
            .chain((0..s).map(|i| [x + s, y + i]))
            .chain((0..s).map(|i| [x + s - i, y + s]))
            .chain((0..s).map(|i| [x, y + s - i]));
        sides.filter(|c| self.ends[self.index(*c)]).collect()
    }

    /// Draws one tile in one material.
    fn draw(
        &self,
        quads: &[Quad],
        paving: &Paving,
        clockwise: bool,
        arena: &mut FrameArena,
    ) -> Option<Piece> {
        let place = |c: [usize; 2]| {
            let [x, y] = [0, 1].map(|k| (self.survey.first[k] + c[k] as f64) * TAP);
            [x, y, f64::from(self.heights[self.index(c)])]
        };
        // Whole pictures more or less do not show, and small numbers are exact.
        let first = place(quads.first()?.at);
        let mapped = |k: usize, p: [f64; 3]| {
            let m = paving.mapping[k];
            m[0] * p[0] + m[1] * p[1] + m[2]
        };
        let whole = [0, 1].map(|k| mapped(k, first).floor());
        let mark = arena.mark();
        let mut bounds = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
        for quad in quads {
            let mut around = self.around(quad);
            if clockwise {
                around.reverse();
            }
            let h = |i: usize| self.heights[self.index(around[i])];
            let shapes: Vec<Vec<[usize; 2]>> = if around.len() > 4 {
                let middle = quad.at.map(|c| c + quad.size / 2);
                let next = around.iter().cycle().skip(1);
                around
                    .iter()
                    .zip(next)
                    .map(|(a, b)| vec![middle, *a, *b])
                    .collect()
            } else if (h(0) + h(2) - h(1) - h(3)).abs() < 0.01 {
                vec![around]
            } else {
                vec![around[..3].to_vec(), vec![around[0], around[2], around[3]]]
            };
            for shape in shapes {
                arena.push_polygon(shape.into_iter().map(|c| {
                    let pos = place(c);
                    for k in 0..3 {
                        bounds[0][k] = bounds[0][k].min(pos[k]);
                        bounds[1][k] = bounds[1][k].max(pos[k]);
                    }
                    WorldVertex {
                        pos,
                        diffuse: paving.colour,
                        uv: [[0, 1].map(|k| (mapped(k, pos) - whole[k]) as f32), [0.; 2]],
                    }
                }));
            }
        }
        Some(Piece {
            polygons: arena.since(mark),
            material: Some(paving.name.clone()),
            bounds,
        })
    }
}

/// Carries the floors of a level on where nothing is built. The polygons join the level's own in the arena.
pub fn lay(level: &nil::Level, arena: &mut FrameArena) -> Vec<Piece> {
    let faces = faces(level);
    let Some(survey) = Survey::of(level, &faces) else {
        return Vec::new();
    };
    let cover = Cover::of(&survey);
    // Seen from above, the corners run the same way round as those of the floors.
    let turn: f64 = faces.iter().filter(|f| f.walked).map(|f| f.area).sum();
    let mut pavings = BTreeMap::new();
    let mut out = Vec::new();
    for tile in &cover.tiles {
        for quads in tile.chunk_by(|a, b| a.laid == b.laid) {
            let laid = quads[0].laid;
            let paving = pavings
                .entry(laid)
                .or_insert_with(|| Paving::of(level, &faces, laid - 1));
            if let Some(paving) = paving {
                out.extend(cover.draw(quads, paving, turn < 0., arena));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::atmosphere::Place;
    use super::*;
    use vtm_game::world::Install;

    /// A level of flat floors: the corners x, y of each, its height and its material.
    fn level(floors: &[([[f32; 2]; 2], f32, i32)]) -> nil::Level {
        let sectors = floors
            .iter()
            .map(|&([[x, y], [r, t]], z, material)| nil::Sector {
                vertices: vec![[x, y, z], [r, y, z], [r, t, z], [x, t, z]],
                surface_vertices: [[x, y], [r, y], [r, t], [x, t]]
                    .into_iter()
                    .zip(0..)
                    .map(|(at, vertex)| nil::SurfaceVertex {
                        vertex,
                        colour: 0xff64_c832,
                        uv: at.map(|c| c / 128.),
                        ..Default::default()
                    })
                    .collect(),
                surfaces: vec![nil::Surface {
                    vertex_count: 4,
                    ..Default::default()
                }],
                groups: vec![nil::Group {
                    surface_count: 1,
                    material,
                    flags: if material == WATER {
                        0
                    } else {
                        nil::GROUP_WALKABLE
                    },
                    ..Default::default()
                }],
                ..Default::default()
            });
        nil::Level {
            sectors: sectors.collect(),
            materials: [&b"floor4_dirt_p"[..], b"wood5_p", b"judithwater"]
                .map(<[u8]>::to_vec)
                .to_vec(),
            ..Default::default()
        }
    }
    const EARTH: i32 = 0;
    const BOARDS: i32 = 1;
    const WATER: i32 = 2;

    fn laid(level: &nil::Level) -> (Survey, Vec<Piece>, FrameArena) {
        let mut arena = FrameArena::new();
        let pieces = lay(level, &mut arena);
        (Survey::of(level, &faces(level)).unwrap(), pieces, arena)
    }

    /// The material of the ground at a place, 0 for none.
    fn at(survey: &Survey, x: f64, y: f64) -> u16 {
        let [x, y] = [x / TAP - survey.first[0], y / TAP - survey.first[1]];
        survey.laid_at([x as usize, y as usize])
    }

    /// Prints what the ground of every street is made of, and draws the plans: VTM_DATA=<Data> VTM_GROUND=<folder>.
    #[test]
    #[ignore = "needs an installed game"]
    fn ground_of_every_street() {
        let data = std::env::var_os("VTM_DATA").unwrap();
        let plans = std::env::var_os("VTM_GROUND").map(std::path::PathBuf::from);
        let mut install = Install::open(std::path::Path::new(&data)).unwrap();
        let mut faults = Vec::new();
        for level in &install.res.list(&install.fs, b"Levels", b"nil") {
            let name = String::from_utf8_lossy(level).to_ascii_lowercase();
            let Ok(w) = install.developer_start(level, None, 0) else {
                continue;
            };
            if !Place::at(&w).open_air() {
                continue;
            }
            let mut arena = FrameArena::new();
            let start = std::time::Instant::now();
            let pieces = lay(&w.level, &mut arena);
            let took = start.elapsed().as_secs_f64() * 1000.;
            let faces = faces(&w.level);
            let Some(survey) = Survey::of(&w.level, &faces) else {
                println!("{name}: no plan");
                continue;
            };
            if standing(&survey) > 0 {
                faults.push(format!("{name}: {}", standing(&survey)));
            }
            let of = |m: u16| own_name(&w.level.materials[usize::from(m)]);
            let mut share = BTreeMap::<u16, f64>::new();
            for f in faces.iter().filter(|f| f.walked) {
                *share.entry(f.material().unwrap_or(0)).or_default() += f.area.abs();
            }
            let whole: f64 = share.values().sum();
            let mut share: Vec<_> = share.into_iter().collect();
            share.sort_by(|a, b| b.1.total_cmp(&a.1));
            let floors: Vec<_> = share
                .iter()
                .take(6)
                .map(|(m, a)| format!("{} {:.0}%", of(*m), 100. * a / whole))
                .collect();
            let common: Vec<_> = common(&w.level, &faces).into_iter().map(of).collect();
            let count = |test: &dyn Fn(usize) -> bool| {
                (0..survey.squares.len()).filter(|i| test(*i)).count()
            };
            let pit = |i: usize| {
                let s = &survey.squares[i];
                s.floor.is_none() && !s.water && s.lowest <= survey.ground[i] + SAME
            };
            let heights = survey.squares.iter().filter_map(|s| s.floor).map(|f| f.0);
            let [low, high] = heights.fold([f32::MAX, f32::MIN], |[a, b], z| [a.min(z), b.max(z)]);
            println!(
                "{name} {}x{} floors {} laid {} water {} built {} z {low:.0}..{high:.0} polygons {} in {} \
                 draws {took:.0} ms\n    {}\n    goes on with {}",
                survey.width,
                survey.height,
                count(&|i| survey.squares[i].floor.is_some()),
                count(&|i| survey.laid[i] > 0),
                count(&|i| survey.squares[i].water),
                count(&pit),
                arena.polygon_count(),
                pieces.len(),
                floors.join(", "),
                common.join(", "),
            );
            // How steeply the ground rises above the floors within five metres.
            let mut steep = (0, 0f32, [0.; 2]);
            let beside = |i: &usize| {
                survey.laid[*i] > 0 && survey.squares[*i].floor.is_none() && survey.away[*i] <= 10.
            };
            for i in (0..survey.squares.len()).filter(beside) {
                let [x, y] = [i % survey.width, i / survey.width];
                let mut most = 0f32;
                for b in y.max(10) - 10..(y + 11).min(survey.height) {
                    for a in x.max(10) - 10..(x + 11).min(survey.width) {
                        if let Some((z, _)) = survey.squares[b * survey.width + a].floor {
                            let far = (a as f32 - x as f32).hypot(b as f32 - y as f32) * TAP as f32;
                            if far > 0. {
                                most = most.max((survey.ground[i] - z - SAME) / far);
                            }
                        }
                    }
                }
                steep.0 += usize::from(most > 1.1 * RISE);
                if most > steep.1 {
                    let at = [x, y].map(|c| c as f64);
                    steep = (
                        steep.0,
                        most,
                        [0, 1].map(|k| (at[k] + survey.first[k]) * TAP),
                    );
                }
            }
            println!(
                "      too steep {} most {:.1} at {:.0} {:.0}",
                steep.0, steep.1, steep.2[0], steep.2[1]
            );
            // The floors that hang together by steps of half a metre at most.
            let mut part = vec![0usize; survey.squares.len()];
            let mut parts = Vec::new();
            for i in 0..part.len() {
                if part[i] > 0 || survey.squares[i].floor.is_none() {
                    continue;
                }
                let (mut open, mut of_part) = (vec![i], Vec::new());
                part[i] = parts.len() + 1;
                while let Some(i) = open.pop() {
                    of_part.push(i);
                    let z = survey.squares[i].floor.unwrap().0;
                    for j in survey.beside(i) {
                        if part[j] == 0
                            && survey.squares[j]
                                .floor
                                .is_some_and(|f| (f.0 - z).abs() <= 40.)
                        {
                            part[j] = part[i];
                            open.push(j);
                        }
                    }
                }
                parts.push(of_part);
            }
            parts.sort_by_key(|p| std::cmp::Reverse(p.len()));
            for p in parts.iter().filter(|p| p.len() >= 60).take(14) {
                let z = |i: &usize| survey.squares[*i].floor.unwrap().0;
                let [a, b] = p
                    .iter()
                    .map(z)
                    .fold([f32::MAX, f32::MIN], |[a, b], z| [a.min(z), b.max(z)]);
                let mut kinds = BTreeMap::<u16, usize>::new();
                for i in p {
                    *kinds
                        .entry(survey.squares[*i].floor.unwrap().1)
                        .or_default() += 1;
                }
                let most = kinds.iter().max_by_key(|k| k.1).unwrap();
                let (x, y) = p.iter().fold((0, 0), |s, i| {
                    (s.0 + i % survey.width, s.1 + i / survey.width)
                });
                let at =
                    |k: usize, sum: usize| (sum as f64 / p.len() as f64 + survey.first[k]) * TAP;
                println!(
                    "      part {} z {a:.0}..{b:.0} at {:.0} {:.0} mostly {}",
                    p.len(),
                    at(0, x),
                    at(1, y),
                    of(*most.0)
                );
            }
            let Some(plans) = &plans else { continue };
            let mut picture = format!("P6 {} {} 255\n", survey.width, survey.height).into_bytes();
            for y in (0..survey.height).rev() {
                for x in 0..survey.width {
                    let i = y * survey.width + x;
                    let s = &survey.squares[i];
                    let tone = |m: u16, light: f32| {
                        let hue = f32::from(m * 97 % 360) / 60.;
                        [0., 2., 4.].map(|k| {
                            let c = ((hue + k) % 6. - 3.).abs() - 1.;
                            (light * (0.55 + 0.45 * c.clamp(0., 1.)) * 255.) as u8
                        })
                    };
                    picture.extend(match (s.floor, survey.laid[i]) {
                        (Some((_, m)), _) => tone(m, 1.),
                        (None, 0) if s.water => [40, 70, 255],
                        (None, 0) if pit(i) => [255, 0, 0],
                        (None, 0) => [0; 3],
                        (None, m) => tone(m - 1, 0.5),
                    });
                }
            }
            std::fs::write(plans.join(format!("{name}.ppm")), picture).unwrap();
        }
        assert!(faults.is_empty(), "above the floors: {faults:#?}");
    }

    /// Four streets around a house of ten by ten metres.
    fn town() -> nil::Level {
        level(&[
            ([[0., 0.], [1650., 550.]], 10., EARTH),
            ([[0., 1100.], [1650., 1650.]], 10., EARTH),
            ([[0., 550.], [550., 1100.]], 10., EARTH),
            ([[1100., 550.], [1650., 1100.]], 10., EARTH),
        ])
    }

    /// The area of a polygon in the plan, negative if its corners run clockwise.
    fn area(polygon: &[WorldVertex]) -> f64 {
        let next = polygon.iter().cycle().skip(1);
        let sides = polygon.iter().zip(next);
        sides
            .map(|(a, b)| a.pos[0] * b.pos[1] - b.pos[0] * a.pos[1])
            .sum::<f64>()
            / 2.
    }

    #[test]
    fn the_paving_goes_on_below_a_house_and_past_the_last_wall() {
        let (survey, pieces, arena) = laid(&town());
        assert_eq!(at(&survey, 825., 825.), 1);
        assert_eq!(at(&survey, -500., 300.), 1);
        assert_eq!(at(&survey, 275., 275.), 0, "a floor needs no other");
        assert!(!pieces.is_empty());
        for p in &pieces {
            assert_eq!(p.material.as_deref(), Some(&b"floor4_dirt_p"[..]));
            for polygon in arena.polygons(p.polygons) {
                assert!(area(polygon) > 0., "it faces the way the floors do");
                for v in polygon {
                    assert!((v.pos[2] - 8.).abs() < 0.01, "a finger below the floor");
                    assert_eq!(v.diffuse, 0xff46_8c23, "a little darker than the streets");
                    for k in 0..2 {
                        let off = f64::from(v.uv[0][k]) - v.pos[k] / 128.;
                        assert!(
                            (off - off.round()).abs() < 1e-3,
                            "the picture lies as it does there"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_corners_run_the_way_those_of_the_floors_do() {
        let mut level = town();
        for s in &mut level.sectors {
            s.surface_vertices.reverse();
        }
        let (_, pieces, arena) = laid(&level);
        assert!(!pieces.is_empty());
        for polygon in pieces.iter().flat_map(|p| arena.polygons(p.polygons)) {
            assert!(area(polygon) < 0.);
        }
    }

    #[test]
    fn what_is_built_lower_stays_open_and_a_bank_ends_at_the_water() {
        let (survey, ..) = laid(&level(&[
            ([[0., 0.], [1100., 1100.]], 200., EARTH),
            ([[1100., 0.], [2200., 1100.]], 0., WATER),
            ([[0., 1100.], [1100., 1650.]], 200., BOARDS),
        ]));
        assert_eq!(at(&survey, 1650., 550.), 0);
        assert_eq!(
            at(&survey, 2500., 550.),
            0,
            "beyond the river lies no street"
        );
        assert_eq!(at(&survey, -300., 550.), 1);
        assert_eq!(at(&survey, 550., 1950.), 1, "the boards end where they end");
    }

    #[test]
    fn a_roof_people_walk_on_does_not_lift_the_ground() {
        let mut floors = town().sectors;
        floors.extend(level(&[([[600., 600.], [1050., 1050.]], 800., BOARDS)]).sectors);
        let (survey, pieces, arena) = laid(&nil::Level {
            sectors: floors,
            ..town()
        });
        assert_eq!(at(&survey, 825., 825.), 1);
        for polygon in pieces.iter().flat_map(|p| arena.polygons(p.polygons)) {
            assert!(polygon.iter().all(|v| (v.pos[2] - 8.).abs() < 0.01));
        }
    }

    #[test]
    fn the_ground_hides_nobody_in_a_deep_yard() {
        let level = level(&[
            ([[0., 0.], [2000., 400.]], 0., EARTH),
            ([[800., 1000.], [1200., 1400.]], -400., BOARDS),
        ]);
        let (survey, ..) = laid(&level);
        let height = |x: f64, y: f64| {
            let [a, b] = [0, 1].map(|k| ([x, y][k] / TAP - survey.first[k]) as usize);
            survey.ground[b * survey.width + a]
        };
        assert!(height(1000., 950.) < -330., "{}", height(1000., 950.));
        assert!(height(1000., 700.) < -200., "{}", height(1000., 700.));
        assert!(height(100., 500.) > -40., "{}", height(100., 500.));
        assert!(height(1000., 200.) > -1., "{}", height(1000., 200.));
    }

    #[test]
    fn no_ground_stands_up_around_the_pillars_of_a_cellar() {
        let mut floors = town().sectors;
        // Its floor lies far below the streets and leaves out a pillar of two by two metres.
        let deep = [
            [[1650., 0.], [2750., 495.]],
            [[1650., 605.], [2750., 1100.]],
            [[1650., 495.], [2145., 605.]],
            [[2255., 495.], [2750., 605.]],
        ];
        floors.extend(level(&deep.map(|at| (at, -300., BOARDS))).sectors);
        let (survey, pieces, arena) = laid(&nil::Level {
            sectors: floors,
            ..town()
        });
        assert_eq!(
            at(&survey, 2200., 550.),
            1,
            "nothing is built in the pillar"
        );
        let within = |v: &WorldVertex| {
            (1700. ..2700.).contains(&v.pos[0]) && (50. ..1050.).contains(&v.pos[1])
        };
        let highest = pieces
            .iter()
            .flat_map(|p| arena.polygons(p.polygons))
            .flatten()
            .filter(|v| within(v))
            .map(|v| v.pos[2])
            .fold(f64::NEG_INFINITY, f64::max);
        // Inside the pillar it may rise a little, far below the ceiling.
        assert!((-310. ..-250.).contains(&highest), "{highest}");
        assert_eq!(standing(&survey), 0);
    }

    /// The squares in which the ground is drawn above the floor people walk on.
    fn standing(survey: &Survey) -> usize {
        let squares = survey.squares.iter().zip(&survey.ground).zip(&survey.laid);
        let above = |floor: Option<(f32, u16)>, ground: f32| floor.is_some_and(|f| f.0 < ground);
        squares
            .filter(|((s, ground), laid)| **laid > 0 && above(s.floor, **ground))
            .count()
    }

    #[test]
    fn a_fountain_ends_no_ground() {
        let (survey, ..) = laid(&level(&[
            ([[0., 0.], [1650., 800.]], 0., EARTH),
            ([[1450., 800.], [1650., 900.]], 10., WATER),
        ]));
        assert_eq!(at(&survey, 1550., 1500.), 1);
    }

    #[test]
    fn quads_of_different_size_leave_no_crack() {
        let (survey, ..) = laid(&level(&[
            ([[0., 0.], [900., 300.]], 0., EARTH),
            ([[0., 700.], [500., 1200.]], 90., EARTH),
        ]));
        let cover = Cover::of(&survey);
        let mut sizes = std::collections::BTreeSet::new();
        let mut sides = std::collections::BTreeSet::new();
        for quad in cover.tiles.iter().flatten() {
            sizes.insert(quad.size);
            let around = cover.around(quad);
            for (a, b) in around.iter().zip(around.iter().cycle().skip(1)) {
                assert!(sides.insert([*a, *b]), "nothing is drawn twice");
            }
        }
        assert!(sizes.len() > 2, "{sizes:?}");
        for [a, b] in &sides {
            if sides.contains(&[*b, *a]) {
                continue;
            }
            // Where a side has no counterpart, nothing lies beyond it.
            let [x, y] = [0, 1].map(|k| (b[k] as isize - a[k] as isize).signum());
            let steps = a[0].abs_diff(b[0]) + a[1].abs_diff(b[1]);
            for i in 0..steps as isize {
                let beyond = [
                    a[0].wrapping_add_signed(i * x + (x + y).min(0)),
                    a[1].wrapping_add_signed(i * y + (y - x).min(0)),
                ];
                assert_eq!(survey.laid_at(beyond), 0, "{a:?} {b:?}");
            }
        }
    }
}
