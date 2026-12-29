//! Who stands in the light of which lamp, and where in the sheet of `movers.wgsl` the shadow of
//! that goes.
//!
//! The shadows of the walls come from the sight maps, so only what moves is drawn anew for every
//! frame. Its triangles are gathered in small blocks, and each block is asked for the lamps that
//! light it. The strongest of these lamps get a place in the sheet: one tile for every side of
//! the cube round the lamp where a block is to be seen, cut down to the part that the blocks
//! fill. A lamp that is carried about has no sight map, so it gets the walls into its tiles as
//! well: the strongest of them into large tiles, the others into small ones.
use std::ops::Range;

use crate::lights::{LAMPS, Light, MOVING, Table};
use crate::sight::Sights;

mod tile;
use tile::{Rect, Tile, seen};

type Vec3 = [f32; 3];

/// Takes the place of lanterns.wgsl where a place has a look of its own.
pub const WGSL: &str = include_str!("shaders/movers.wgsl");

/// Fixed lamps with a place in the sheet. Every lamp on the move may have one besides.
const STILL: usize = 16;
const SLOTS: usize = MOVING + STILL;
/// Tiles side by side and one above the other. The same numbers stand in movers.wgsl.
pub const ACROSS: usize = 8;
pub const DOWN: usize = 4;
const TILES: usize = ACROSS * DOWN;
/// Tiles that stay free, so that a lamp keeps its own while its shadow fades.
const SPARE: usize = 6;
/// So many small tiles share the width of a large one.
const SPLIT: usize = 4;
/// What is nearer to a flame than this belongs to its candle.
const NEAR: f32 = 9.;

/// A lamp that gives a smaller share of the light around a block throws no shadow of it, and one
/// that gives more than the second number throws it in full.
const FAINT: f32 = 0.03;
const CLEAR: f32 = 0.09;
/// Blocks that a lamp lights less than this are left out of its tiles.
const LEAST: f32 = 0.012;
/// Light that is there without any lamp.
const REST: f32 = 0.05;
/// Shadows farther away than this from the lens and the hero count less.
const CLOSE: f32 = 800.;
/// Seconds in which a shadow fades in or out.
const FADE: f32 = 0.25;
/// Another lamp on the move has to be this much stronger to take the large tiles over.
const STRONGER: f32 = 1.5;

/// Width of a block of people and things, and the most of them.
const BODY: f32 = 130.;
const BODIES: usize = 160;

/// A soft contact under the lowest part of a moving figure. Lamp shadows
/// alone cannot ground the feet in a room lit mainly by indirect light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footprint {
    centre: Vec3,
    radius: [f32; 2],
    opacity: f32,
}

impl Footprint {
    /// Use the actual pose. An outstretched sword or cloak should not pull the
    /// shadow away from the feet, and an airborne figure leaves the ground.
    pub fn from_pose(points: &[Vec3], opacity: f32) -> Option<Self> {
        let mut bottom = f32::INFINITY;
        let mut top = f32::NEG_INFINITY;
        for &p in points {
            bottom = bottom.min(p[2]);
            top = top.max(p[2]);
        }
        if top - bottom < 6. || opacity <= 0. {
            return None;
        }
        let ankle = bottom + ((top - bottom) * 0.14).clamp(3., 14.);
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        for p in points.iter().filter(|p| p[2] <= ankle) {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        Some(Self {
            centre: [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, bottom],
            radius: [0, 1].map(|k| (0.55 * (hi[k] - lo[k]) + 10.).min(43.)),
            opacity: opacity.min(1.),
        })
    }

    fn distance_squared(&self, eye: Vec3) -> f32 {
        (0..3).map(|k| (self.centre[k] - eye[k]).powi(2)).sum()
    }
}
/// The same for the walls of a level.
const WALL: f32 = 320.;
const WALLS: usize = 4096;
/// Two runs of vertices with a smaller gap between them are drawn as one.
const GAP: u32 = 384;

/// Triangles that follow each other and stand close together.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub lo: Vec3,
    pub hi: Vec3,
    /// Their vertices.
    pub range: Range<u32>,
}

/// What a frame has to offer.
pub struct Scene<'a> {
    pub table: &'a Table,
    pub moving: &'a [Light],
    pub sights: Option<&'a Sights>,
    /// Three corners for each triangle of people and things.
    pub actors: &'a [Vec3],
    /// The walls of the level, from `walls`.
    pub walls: &'a [Block],
    /// Where the lens and the hero are.
    pub eyes: [Vec3; 2],
    pub time: f32,
    /// Texels along a large tile.
    pub side: f32,
}

/// Where a tile lies in the sheet, in texels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: [f32; 2],
    pub side: f32,
}

/// What the card has to do for a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// The lamps with a place in the sheet, each with the share of its shadow.
    pub slots: Vec<(usize, f32)>,
    pub draws: Vec<Draw>,
    /// Large tiles in use from the first one on, those of the fixed lamps. Only they need the
    /// smaller copies.
    pub used: usize,
    tiles: Vec<(usize, Tile, Spot)>,
}

/// One run of vertices in one tile.
#[derive(Clone, Debug, PartialEq)]
pub struct Draw {
    pub spot: Spot,
    /// Slot of the lamp times six, and the side of the cube round it.
    pub index: u32,
    pub range: Range<u32>,
    /// The vertices are those of the level.
    pub walls: bool,
}

/// What has to be known of the last frame. A new one goes with every place.
#[derive(Default)]
pub struct Memory {
    time: Option<f32>,
    shares: Vec<(usize, f32)>,
    /// Where the lamp on the move was that had the large tiles.
    lead: Option<Vec3>,
}

/// Blocks of triangles that follow each other. They grow where there would be more than `most`.
fn blocks(corners: &[Vec3], mut wide: f32, most: usize) -> Vec<Block> {
    let joined = |a: &Block, b: &Block| {
        let lo: Vec3 = std::array::from_fn(|k| a.lo[k].min(b.lo[k]));
        let hi: Vec3 = std::array::from_fn(|k| a.hi[k].max(b.hi[k]));
        Block {
            lo,
            hi,
            range: a.range.start..b.range.end,
        }
    };
    let add = |list: &mut Vec<Block>, next: Block, wide: f32| {
        if let Some(last) = list.last_mut() {
            let both = joined(last, &next);
            if (0..3).all(|k| both.hi[k] - both.lo[k] <= wide) {
                *last = both;
                return;
            }
        }
        list.push(next);
    };
    let mut list = Vec::new();
    for (i, [a, b, c]) in (0_u32..).zip(corners.as_chunks::<3>().0) {
        let next = Block {
            lo: std::array::from_fn(|k| a[k].min(b[k]).min(c[k])),
            hi: std::array::from_fn(|k| a[k].max(b[k]).max(c[k])),
            range: 3 * i..3 * i + 3,
        };
        add(&mut list, next, wide);
    }
    while list.len() > most {
        wide *= 2.;
        let mut fewer = Vec::new();
        for block in list {
            add(&mut fewer, block, wide);
        }
        list = fewer;
    }
    list
}

/// The walls of a level in blocks, from three corners for each triangle.
pub fn walls(corners: &[Vec3]) -> Vec<Block> {
    blocks(corners, WALL, WALLS)
}

impl Block {
    fn centre(&self) -> Vec3 {
        std::array::from_fn(|k| 0.5 * (self.lo[k] + self.hi[k]))
    }

    /// Its box as a lamp has it around itself.
    fn around(&self, lamp: Vec3) -> [Vec3; 2] {
        [sub(self.lo, lamp), sub(self.hi, lamp)]
    }

    fn reached(&self, lamp: &Light) -> bool {
        let near: Vec3 = std::array::from_fn(|k| lamp.at[k].clamp(self.lo[k], self.hi[k]));
        apart(near, lamp.at) < lamp.reach
    }

    /// Whether the walls keep all the light of a lamp from it.
    fn hidden(&self, sights: Option<&Sights>, number: usize, lamp: Vec3) -> bool {
        let Some(sights) = sights else { return false };
        let centre = self.centre();
        let corner = |x: f32, y: f32, z: f32| {
            let half = |k: usize| 0.35 * (self.hi[k] - self.lo[k]);
            [
                centre[0] + x * half(0),
                centre[1] + y * half(1),
                centre[2] + z * half(2),
            ]
        };
        [
            centre,
            corner(1., 1., 1.),
            corner(-1., -1., 1.),
            corner(1., -1., -1.),
            corner(-1., 1., -1.),
        ]
        .into_iter()
        .all(|p| sights.hides(number, lamp, p))
    }
}

/// A lamp and the blocks in its light.
struct Lit {
    lamp: usize,
    score: f32,
    blocks: Vec<usize>,
}

impl Memory {
    pub fn plan(&mut self, scene: &Scene) -> Plan {
        let fresh = self.time.is_none();
        let passed = (scene.time - self.time.unwrap_or(scene.time)).clamp(0., 0.1);
        self.time = Some(scene.time);
        let moving = &scene.moving[..scene.moving.len().min(MOVING)];
        let fixed = scene.table.lights.len();
        let bodies = blocks(scene.actors, BODY, BODIES);

        let mut plan = Plan::default();
        let mut left = TILES;
        for (rank, number) in self.ranked(moving, scene.eyes).into_iter().enumerate() {
            // They fill the sheet from the end.
            let first = 6 * rank.saturating_sub(1);
            left = TILES
                - if rank == 0 {
                    6
                } else {
                    6 + (first + 6).div_ceil(SPLIT * SPLIT)
                };
            let spot = |side| match rank {
                0 => large(TILES - 1 - side, scene.side),
                _ => small(TILES - 7, first + side, scene.side),
            };
            plan.light(scene, &bodies, &moving[number], fixed + number, spot);
        }

        let shares = std::mem::take(&mut self.shares);
        let last = |lamp: usize| {
            let share = shares.iter().find(|(number, _)| *number == lamp);
            share.map_or(0., |(_, share)| *share)
        };
        let mut lit = lit(scene, moving, &bodies, &shares);
        lit.retain(|one| one.score > FAINT || last(one.lamp) > 0.);
        lit.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.lamp.cmp(&b.lamp)));
        let sides: Vec<_> = lit
            .iter()
            .map(|one| sides(&bodies, one, scene.table.lights[one.lamp], scene.side))
            .collect();
        // The score of the first lamp that finds no place. Those near it fade out, so nothing
        // jumps when two of them change places.
        let mut least = 0.;
        let mut taken = 0;
        for (i, one) in lit.iter().enumerate() {
            taken += sides[i].len();
            if taken + SPARE > left || i == STILL {
                least = one.score;
                break;
            }
        }
        // Those that are there already come first and keep their tiles until they have faded.
        let mut order: Vec<_> = lit.iter().zip(sides).collect();
        order.sort_by_key(|(one, _)| last(one.lamp) <= 0.);
        for (one, sides) in order {
            let room = ((one.score - least) / (0.25 * least + 0.01)).clamp(0., 1.);
            let mut share = room * smoothstep(FAINT, CLEAR, one.score);
            if !fresh {
                let last = last(one.lamp);
                share = last + (share - last).clamp(-passed / FADE, passed / FADE);
            }
            let fits = plan.used + sides.len() <= left && self.shares.len() < STILL;
            if share > 0. && fits && !sides.is_empty() {
                self.shares.push((one.lamp, share));
                plan.shade(&bodies, one, share, sides, scene.side);
            }
        }
        plan
    }

    /// The lamps on the move that throw shadows. The first one has the large tiles, and keeps
    /// them until another one is clearly stronger.
    fn ranked(&mut self, moving: &[Light], eyes: [Vec3; 2]) -> Vec<usize> {
        let worth = |i: usize| {
            let lamp = &moving[i];
            let far = eyes.map(|eye| apart(eye, lamp.at));
            lamp.weight() * (lamp.reach / far[0].min(far[1]).max(300.)).powi(2)
        };
        let mut list: Vec<_> = (0..moving.len())
            .filter(|i| moving[*i].shadow && worth(*i) > 0.)
            .collect();
        let near = |i: usize| self.lead.map_or(f32::MAX, |at| apart(moving[i].at, at));
        let last = list
            .iter()
            .copied()
            .filter(|i| near(*i) < JUMP)
            .min_by(|a, b| near(*a).total_cmp(&near(*b)));
        let best = list
            .iter()
            .copied()
            .max_by(|a, b| worth(*a).total_cmp(&worth(*b)));
        let lead = match (last, best) {
            (Some(last), Some(best)) if worth(best) < STRONGER * worth(last) => Some(last),
            _ => best,
        };
        list.sort_by_key(|i| Some(*i) != lead);
        self.lead = lead.map(|i| moving[i].at);
        list
    }
}

/// A lamp on the move goes no farther than this from one frame to the next.
const JUMP: f32 = 120.;

fn large(place: usize, side: f32) -> Spot {
    Spot {
        at: [place % ACROSS, place / ACROSS].map(|n| n as f32 * side),
        side,
    }
}

/// The n-th of the small tiles that lie in the large ones from `last` on backwards.
fn small(last: usize, n: usize, side: f32) -> Spot {
    let whole = large(last - n / (SPLIT * SPLIT), side);
    let part = [n % SPLIT, n / SPLIT % SPLIT];
    let side = side / SPLIT as f32;
    Spot {
        at: std::array::from_fn(|k| whole.at[k] + part[k] as f32 * side),
        side,
    }
}

/// The fixed lamps that light a block of people or things. Those that had a shadow in the last
/// frame, `last`, come along until it has faded.
fn lit(scene: &Scene, moving: &[Light], bodies: &[Block], last: &[(usize, f32)]) -> Vec<Lit> {
    let mut list: Vec<Lit> = Vec::new();
    let mut add = |lamp: usize, score: f32, block: usize| {
        if let Some(one) = list.iter_mut().find(|one| one.lamp == lamp) {
            one.score = one.score.max(score);
            one.blocks.push(block);
        } else {
            let blocks = vec![block];
            list.push(Lit {
                lamp,
                score,
                blocks,
            });
        }
    };
    let mut around = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        let centre = body.centre();
        let far = scene.eyes.map(|eye| apart(eye, centre));
        let near = (CLOSE / far[0].min(far[1]).max(CLOSE)).powi(2);
        if near < FAINT {
            continue;
        }
        let level = |lamp: &Light| {
            let d = sub(centre, lamp.at);
            lamp.weight() * LAMPS * lamp.fade(dot(d, d).sqrt()) * lamp.aim(d)
        };
        around.clear();
        around.extend(scene.table.around(centre).filter_map(|number| {
            let lamp = &scene.table.lights[number];
            let light = level(lamp);
            (light > 0. && !body.hidden(scene.sights, number, lamp.at)).then_some((number, light))
        }));
        let all = REST
            + around.iter().map(|(_, light)| light).sum::<f32>()
            + moving.iter().map(level).sum::<f32>();
        for (number, light) in &around {
            let part = light / all;
            if part >= LEAST && scene.table.lights[*number].shadow {
                add(*number, part * near, i);
            }
        }
        for (number, _) in last {
            let there = around.iter().any(|(other, _)| other == number);
            if !there && level(&scene.table.lights[*number]) > 0. {
                add(*number, 0., i);
            }
        }
    }
    list
}

/// The sides of the cube round a lamp where one of its blocks is to be seen.
fn sides(bodies: &[Block], one: &Lit, lamp: Light, side: f32) -> Vec<(usize, Tile)> {
    (0..6)
        .filter_map(|k| {
            let boxes = one.blocks.iter().map(|i| bodies[*i].around(lamp.at));
            Some((k, Tile::new(lamp.at, lamp.size, side, k, boxes)?))
        })
        .collect()
}

impl Plan {
    /// Gives a fixed lamp the next slot and draws its blocks.
    fn shade(
        &mut self,
        bodies: &[Block],
        one: &Lit,
        share: f32,
        sides: Vec<(usize, Tile)>,
        texels: f32,
    ) {
        let slot = self.slots.len();
        self.slots.push((one.lamp, share));
        for (side, tile) in sides {
            let spot = large(self.used, texels);
            let boxes = one.blocks.iter().map(|i| &bodies[*i]);
            self.draw(slot * 6 + side, tile, spot, boxes, false);
            self.used += 1;
        }
    }

    /// Gives a lamp that is carried about the next slot, with walls, people and things in its
    /// reach on all six sides.
    fn light(
        &mut self,
        scene: &Scene,
        bodies: &[Block],
        lamp: &Light,
        number: usize,
        spot: impl Fn(usize) -> Spot,
    ) {
        let slot = self.slots.len();
        let share = if lamp.brief > 0. { lamp.brief } else { 1. };
        self.slots.push((number, share));
        let reached = |list: &[Block]| -> Vec<Block> {
            let near = list.iter().filter(|b| b.reached(lamp));
            near.cloned().collect()
        };
        let lists = [(reached(scene.walls), true), (reached(bodies), false)];
        for side in 0..6 {
            let spot = spot(side);
            let tile = Tile::whole(lamp.at, spot.side);
            for (list, walls) in &lists {
                self.draw(slot * 6 + side, tile, spot, list.iter(), *walls);
            }
        }
    }

    /// Draws the blocks that are to be seen in a tile. `index` holds its side of the cube.
    fn draw<'a>(
        &mut self,
        index: usize,
        tile: Tile,
        spot: Spot,
        blocks: impl Iterator<Item = &'a Block>,
        walls: bool,
    ) {
        let part = tile.part();
        for block in blocks {
            let rect = Rect::of(seen(block.around(tile.lamp), index % 6));
            if !rect.is_some_and(|r| r.touches(&part)) {
                continue;
            }
            if self.tiles.last().is_none_or(|(last, ..)| *last != index) {
                self.tiles.push((index, tile, spot));
            }
            match self.draws.last_mut() {
                Some(last)
                    if last.index == index as u32
                        && last.walls == walls
                        && block.range.start <= last.range.end + GAP =>
                {
                    last.range.end = block.range.end;
                }
                _ => self.draws.push(Draw {
                    spot,
                    index: index as u32,
                    range: block.range.clone(),
                    walls,
                }),
            }
        }
    }

    /// The slot of a lamp and behind the point the share of its shadow, 0.99 for all of it.
    pub fn slot(&self, lamp: usize) -> Option<f32> {
        let slot = self.slots.iter().position(|(number, _)| *number == lamp)?;
        Some(slot as f32 + 0.99 * self.slots[slot].1)
    }

    /// `Movers` in movers.wgsl.
    pub fn rows(&self, contacts: &[Footprint], eye: Vec3) -> Vec<f32> {
        let mut rows = vec![0.; FLOATS];
        for (index, tile, spot) in &self.tiles {
            rows[index * ROW..][..ROW].copy_from_slice(&tile.row(*spot));
        }
        let mut near;
        let contacts = if contacts.len() > CONTACTS {
            near = contacts.to_vec();
            near.select_nth_unstable_by(CONTACTS, |a, b| {
                a.distance_squared(eye).total_cmp(&b.distance_squared(eye))
            });
            &near[..CONTACTS]
        } else {
            contacts
        };
        for (row, foot) in rows[TILE_FLOATS..].chunks_exact_mut(8).zip(contacts) {
            row[..3].copy_from_slice(&foot.centre);
            row[3] = foot.opacity;
            row[4..6].copy_from_slice(&foot.radius.map(f32::recip));
        }
        rows
    }
}

/// Numbers of a tile in `Movers`.
const ROW: usize = 12;
const TILE_FLOATS: usize = SLOTS * 6 * ROW;
const CONTACTS: usize = 16;
const FLOATS: usize = TILE_FLOATS + 8 * CONTACTS;
pub const BYTES: u64 = (FLOATS * 4) as u64;

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|k| a[k] - b[k])
}
fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn apart(a: Vec3, b: Vec3) -> f32 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

#[cfg(test)]
mod tests;
