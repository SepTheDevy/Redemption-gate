//! The floor of both maps, painted in small tiles that stay on the graphics
//! card. Walking only paints the tiles at the edge of the map.
use crate::gate::{Pos, canvas::shade, nav::Map};
use render::ui2d::{UiTexture, UiTextures};

const TILE: i32 = 64;
/// Tiles painted again in one frame when only the light on them is old.
const FEW: usize = 6;
/// From here on several threads paint.
const MANY: usize = 12;
/// The floor changes its look with the height of the player, in these steps.
const STEP: f32 = 24.;
/// Floors nearer than this to the height of the player are light.
const NEAR: f32 = 150.;

/// What the pixels of a tile were made from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Look {
    map: u64,
    /// Bits of the pixels for one step in the world.
    scale: u32,
    height: i32,
    flood: u64,
}

/// One walkable face as it is painted. The nearest come last.
struct Patch {
    face: usize,
    colour: u32,
    /// Its box in pixels of the map: left, top, right, bottom.
    bounds: [f32; 4],
}

#[derive(Default)]
pub(in crate::gate) struct Ground {
    texture: Option<UiTexture>,
    /// Tiles in a row and in a column of the texture.
    side: [i32; 2],
    tiles: Vec<Option<([i32; 2], Look)>>,
    look: Look,
    patches: Vec<Patch>,
}

impl Ground {
    /// Makes sure the floor is painted from pixel `from` of the map on, `size`
    /// pixels wide and high. `scale`: pixels for one step in the world. The
    /// pixel `p` of the map lies at `p` modulo the size of the texture.
    pub fn show(
        &mut self,
        textures: &mut UiTextures,
        map: &Map,
        player: Pos,
        scale: f32,
        from: [i32; 2],
        size: [i32; 2],
    ) -> Option<UiTexture> {
        let side = size.map(|n| (n + TILE - 1) / TILE + 1);
        if self.texture.is_none() || side.iter().zip(self.side).any(|(n, old)| *n > old) {
            let (w, h) = ((side[0] * TILE) as u32, (side[1] * TILE) as u32);
            if let Some(old) = self.texture.take() {
                textures.remove(old);
            }
            self.texture = Some(textures.create_empty(w, h).ok()?);
            self.side = side;
            self.tiles = vec![None; (side[0] * side[1]) as usize];
        }
        let texture = self.texture?;
        let look = Look {
            map: map.serial,
            scale: scale.to_bits(),
            height: (player[2] / STEP).round() as i32,
            flood: flooded(map),
        };
        if look != self.look {
            self.look = look;
            self.patches = patches(map, look.height as f32 * STEP, scale);
        }
        let jobs = self.missing(from, size);
        let paint = |at: &[i32; 2]| tile(map, &self.patches, scale, *at);
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
        let done: Vec<Vec<u8>> = if jobs.len() < MANY || threads == 1 {
            jobs.iter().map(paint).collect()
        } else {
            let part = jobs.len().div_ceil(threads);
            std::thread::scope(|s| {
                let work: Vec<_> = jobs
                    .chunks(part)
                    .map(|jobs| s.spawn(move || jobs.iter().map(paint).collect::<Vec<_>>()))
                    .collect();
                work.into_iter()
                    .flat_map(|w| w.join().unwrap_or_default())
                    .collect()
            })
        };
        for (at, pixels) in jobs.iter().zip(done) {
            let [x, y] = [0, 1].map(|k| (at[k].rem_euclid(self.side[k]) * TILE) as u32);
            let part = [x, y, TILE as u32, TILE as u32];
            if textures.write(texture, part, &pixels).is_ok() {
                let slot = self.slot(*at);
                self.tiles[slot] = Some((*at, look));
            }
        }
        Some(texture)
    }
    fn slot(&self, at: [i32; 2]) -> usize {
        let [x, y] = [0, 1].map(|k| at[k].rem_euclid(self.side[k]));
        (x + y * self.side[0]) as usize
    }
    /// The tiles to paint now: all that would show something wrong, and some
    /// that are only lit for another height.
    fn missing(&self, from: [i32; 2], size: [i32; 2]) -> Vec<[i32; 2]> {
        let first = from.map(|v| v.div_euclid(TILE));
        let last = [0, 1].map(|k| (from[k] + size[k] - 1).div_euclid(TILE));
        let (mut now, mut later) = (vec![], vec![]);
        for y in first[1]..=last[1] {
            for x in first[0]..=last[0] {
                match self.tiles[self.slot([x, y])] {
                    Some((at, look)) if at == [x, y] && look == self.look => {}
                    Some((at, look))
                        if at == [x, y]
                            && look.map == self.look.map
                            && look.scale == self.look.scale =>
                    {
                        later.push([x, y]);
                    }
                    _ => now.push([x, y]),
                }
            }
        }
        let shown = ((last[0] - first[0] + 1) * (last[1] - first[1] + 1)) as usize;
        let few = FEW.max(shown / 12).saturating_sub(now.len());
        now.extend(later.into_iter().take(few));
        now
    }
}

/// Which faces stand under water or behind a lock, as one number.
fn flooded(map: &Map) -> u64 {
    (0..map.faces.len())
        .filter(|&i| map.flood(i))
        .fold(1, |sum, i| (sum ^ i as u64).wrapping_mul(0x0100_0000_01b3))
}

fn patches(map: &Map, height: f32, scale: f32) -> Vec<Patch> {
    let tall = (map.max[2] - map.min[2]).max(1.);
    let mut all: Vec<_> = map
        .faces
        .iter()
        .enumerate()
        .filter(|(_, f)| !f.corners.is_empty())
        .collect();
    all.sort_by_key(|(_, f)| std::cmp::Reverse((f.centre[2] - height).abs() as i32));
    all.into_iter()
        .map(|(face, f)| {
            let colour = if map.flood(face) {
                0xff285873
            } else if (f.centre[2] - height).abs() < NEAR {
                0xff907051
            } else {
                shade(0xff6d615a, 0.65 + 0.5 * (f.centre[2] - map.min[2]) / tall)
            };
            let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for c in &f.corners {
                let (x, y) = (c[0] * scale, -c[1] * scale);
                bounds = [
                    bounds[0].min(x),
                    bounds[1].min(y),
                    bounds[2].max(x),
                    bounds[3].max(y),
                ];
            }
            Patch {
                face,
                colour,
                bounds,
            }
        })
        .collect()
}

/// The pixels of one tile. Edges are smoothed with four places per pixel.
fn tile(map: &Map, patches: &[Patch], scale: f32, at: [i32; 2]) -> Vec<u8> {
    const N: usize = 2 * TILE as usize;
    let [left, top] = at.map(|v| (v * TILE) as f32);
    let far = TILE as f32 + 1.;
    // Which patch is seen at each place, counted from 1.
    let mut seen = vec![0u16; N * N];
    for (n, patch) in patches.iter().enumerate() {
        let [l, t, r, b] = patch.bounds;
        if r < left - 1. || b < top - 1. || l > left + far || t > top + far {
            continue;
        }
        let corners = &map.faces[patch.face].corners;
        let place = |p: &Pos| ((p[0] * scale - left) * 2., (-p[1] * scale - top) * 2.);
        let first = ((t - top) * 2. - 0.5).ceil().clamp(0., N as f32) as usize;
        let end = ((b - top) * 2. + 0.5).ceil().clamp(0., N as f32) as usize;
        for y in first..end {
            let line = y as f32 + 0.5;
            let (mut from, mut to) = (f32::MAX, f32::MIN);
            for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                let ((ax, ay), (bx, by)) = (place(a), place(b));
                if (ay <= line) != (by <= line) {
                    let x = ax + (bx - ax) * (line - ay) / (by - ay);
                    (from, to) = (from.min(x), to.max(x));
                }
            }
            // One place more than the face, so that no gap is left to the next.
            let (from, to) = (from.floor().max(0.), to.floor().min(N as f32 - 1.));
            if from <= to {
                seen[y * N + from as usize..=y * N + to as usize].fill(n as u16 + 1);
            }
        }
    }
    let mut out = Vec::with_capacity(N * N);
    for y in 0..TILE as usize {
        let north = -(top + y as f32 + 0.5) / scale;
        for x in 0..TILE as usize {
            let i = 2 * y * N + 2 * x;
            let four = [seen[i], seen[i + 1], seen[i + N], seen[i + N + 1]];
            let east = (left + x as f32 + 0.5) / scale;
            let colour = |n: u16| {
                let Some(p) = patches.get(usize::from(n).wrapping_sub(1)) else {
                    return [0; 4];
                };
                let light = map.terrain.light(p.face, east, north);
                let [b, g, r, _] = shade(p.colour, light).to_le_bytes();
                [r, g, b, 255].map(u32::from)
            };
            if four[1..].iter().all(|&n| n == four[0]) {
                out.extend(colour(four[0]).map(|v| v as u8));
            } else {
                let all = four.map(colour);
                let mean = |k: usize| (all.iter().map(|c| c[k]).sum::<u32>() + 2) / 4;
                out.extend([0, 1, 2, 3].map(|k| mean(k) as u8));
            }
        }
    }
    out
}

#[test]
fn a_floor_is_painted_where_it_lies_and_only_once() {
    let map = Map::practice_floor();
    let (mut ground, mut textures) = (Ground::default(), UiTextures::new());
    let floor = tile(&map, &patches(&map, 0., 1.), 1., [0, 0]);
    // The room reaches 300 to the east and to the south.
    assert_eq!(&floor[..4], &[0x90, 0x70, 0x51, 255]);
    let edge = tile(&map, &patches(&map, 0., 1.), 1., [4, 0]);
    let alpha = |x: usize| edge[x * 4 + 3];
    assert_eq!((alpha(40), alpha(43), alpha(46)), (255, 255, 0));

    let mut show = |from| {
        let jobs = ground.missing_after(&mut textures, &map, from);
        (jobs, ground.look)
    };
    assert_eq!(show([0, 0]).0, 9);
    assert_eq!(show([3, 5]).0, 0, "a small step needs nothing");
    assert_eq!(show([64, 0]).0, 3, "one column is new");
}

#[cfg(test)]
impl Ground {
    /// Shows 130 x 130 pixels and counts the tiles painted for it.
    fn missing_after(&mut self, textures: &mut UiTextures, map: &Map, from: [i32; 2]) -> usize {
        let old = self.tiles.clone();
        self.show(textures, map, [0.; 3], 1., from, [130, 130]);
        if old.len() != self.tiles.len() {
            return self.tiles.iter().flatten().count();
        }
        (0..old.len()).filter(|&i| old[i] != self.tiles[i]).count()
    }
}
