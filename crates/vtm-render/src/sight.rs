//! What the light of every fixed lamp meets in each direction. Worked out once beside the
//! running game, so on the graphics card every lamp of a level throws the shadows of the walls,
//! soft edges included, for the price of a few texture reads.
//!
//! A texel keeps the plane of the wall it looks at instead of a distance. However coarse the
//! sheet, a wall then never shades itself. `edge.rs` adds how the light fades near a rim.
use crate::bounce::{fold, spread, unfold};
use crate::cast::{Hit, Walls};
use crate::lights::Light;
use crate::style::mood::half;

mod edge;

/// Put this in front of a shader that uses the sights, after the lamps.
pub const WGSL: &str = include_str!("shaders/sight.wgsl");

/// Distance of what is not there.
const OPEN: f32 = 65504.;
/// Small parts this near to the flame belong to its bracket, candle or lantern.
const HOUSING: f32 = 22.;
const PART: f32 = 70.;
/// A lamp may be sunk this deep into the wall that carries it.
const SUNK: f32 = 40.;
/// With more of its view blocked by the backs of walls a lamp stands inside of one.
const BURIED: f32 = 0.5;
/// Ground may bend by this much on the way to a point before it shades it. The same number
/// stands in sight.wgsl.
const RISE: f32 = 3.;

type Vec3 = [f32; 3];

/// One square for each lamp, holding all directions unfolded as the probes do it.
#[derive(Clone, Debug, Default)]
pub struct Sights {
    /// Width of a square. Its outermost texels repeat those across the fold.
    pub side: usize,
    /// Squares in a row, and rows.
    pub across: usize,
    pub down: usize,
    /// The walls the texels look at, row by row through the whole sheet: `lamp_sight` in
    /// sight.wgsl, as half floats.
    pub walls: Vec<[u16; 4]>,
    /// How the light fades across the texels near a rim: `lamp_edges` in sight.wgsl.
    pub edges: Vec<[u32; 2]>,
}

impl Sights {
    /// `corners` are those the walls were made from.
    pub fn new(lamps: &[Light], corners: &[[f32; 3]], walls: &Walls) -> Self {
        if lamps.is_empty() {
            return Self::default();
        }
        let side = match lamps.len() {
            0..=128 => 128,
            129..=512 => 96,
            _ => 64,
        };
        let across = (lamps.len() as f32).sqrt().ceil() as usize;
        let down = lamps.len().div_ceil(across);
        let scene = Scene { corners, walls };
        let square = Square::new(side - 2);
        let mut squares: Vec<_> = lamps.iter().map(|l| (l, Vec::new())).collect();
        spread(&mut squares, |(lamp, texels)| {
            *texels = square.pack(&look(&scene, lamp, &square));
        });
        let mut sheet = Self {
            side,
            across,
            down,
            walls: vec![[0; 4]; across * side * down * side],
            edges: vec![[0; 2]; across * side * down * side],
        };
        for (i, (_, texels)) in squares.iter().enumerate() {
            let corner = (i / across * side * across + i % across) * side;
            for (v, row) in texels.chunks(side).enumerate() {
                let at = corner + v * across * side;
                for (u, (wall, edge)) in row.iter().enumerate() {
                    (sheet.walls[at + u], sheet.edges[at + u]) = (*wall, *edge);
                }
            }
        }
        sheet
    }

    /// Whether the walls keep the light of a lamp from a point, without the soft edges.
    /// `lamp_sees_air` in sight.wgsl asks the same.
    pub fn hides(&self, number: usize, lamp: Vec3, p: Vec3) -> bool {
        if number >= self.across * self.down {
            return false;
        }
        let d = sub(p, lamp);
        let inner = self.side - 2;
        let [u, v] =
            fold(d).map(|c| (((c * 0.5 + 0.5) * inner as f32) as usize).min(inner - 1) + 1);
        let row = number / self.across * self.side + v;
        let at = row * self.across * self.side + number % self.across * self.side + u;
        let [x, y, z, _] = self.walls[at];
        let wall = [x, y, z].map(whole);
        dot(d, wall) - 1. > (RISE * long(wall)).min(0.1)
    }
}

/// A half float as a whole one. The sheet holds none that are infinite.
fn whole(h: u16) -> f32 {
    let (exponent, rest) = (i32::from(h >> 10 & 31), f32::from(h & 1023));
    let v = if exponent == 0 {
        rest * 2_f32.powi(-24)
    } else {
        (1024. + rest) * 2_f32.powi(exponent - 25)
    };
    if h & 0x8000 == 0 { v } else { -v }
}

struct Scene<'a> {
    corners: &'a [Vec3],
    walls: &'a Walls,
}

/// The directions of the texels of one square, without the rim.
struct Square {
    inner: usize,
    ways: Vec<Vec3>,
}

/// What a lamp sees in one direction.
#[derive(Clone, Copy, Debug)]
struct Texel {
    /// The plane of the first wall: its product with any point of it, seen from the lamp, is
    /// one. Zero where the light gets away.
    plane: Vec3,
    /// How far away that wall is, and the front of the next one behind it, zero for none.
    far: f32,
    next: f32,
    /// Light across the texel on both walls, for texels near a rim.
    steps: Option<[edge::Step; 2]>,
    /// Distance of the rims that shade the first wall, as a share of its own.
    rim: f32,
}

const NOTHING: Texel = Texel {
    plane: [0.; 3],
    far: OPEN,
    next: 0.,
    steps: None,
    rim: 0.,
};

/// The square of one lamp.
fn look(scene: &Scene, lamp: &Light, square: &Square) -> Vec<Texel> {
    let mut texels = vec![NOTHING; square.ways.len()];
    if !lamp.shadow {
        return texels;
    }
    let (mut met, mut backs) = (0., 0.);
    for (texel, way) in texels.iter_mut().zip(&square.ways) {
        if lamp.aim(*way) < 0.004 {
            continue;
        }
        if let Some(hit) = scene.first(lamp, *way) {
            met += 1.;
            backs += f32::from(!hit.front);
            texel.far = hit.distance;
            texel.plane = plane(hit.normal, scaled(*way, hit.distance));
        }
    }
    if backs > BURIED * met {
        return vec![NOTHING; square.ways.len()];
    }
    edge::soften(scene, lamp, square, &mut texels);
    texels
}

impl Scene<'_> {
    /// The first wall that stops the light on its way out of a lamp.
    fn first(&self, lamp: &Light, way: Vec3) -> Option<Hit> {
        self.onward(lamp, way, 0., |hit| {
            if hit.front {
                hit.distance >= HOUSING || breadth(self.corners, hit.triangle) >= PART
            } else {
                hit.distance >= SUNK
            }
        })
    }

    /// The front of the next wall behind one at `far`.
    fn next(&self, lamp: &Light, way: Vec3, far: f32) -> Option<Hit> {
        self.onward(lamp, way, far + 0.5, |hit| hit.front)
    }

    fn onward(
        &self,
        lamp: &Light,
        way: Vec3,
        mut from: f32,
        stops: impl Fn(&Hit) -> bool,
    ) -> Option<Hit> {
        for _ in 0..8 {
            let at = std::array::from_fn(|k| lamp.at[k] + way[k] * from);
            let mut hit = self.walls.hit(at, way, lamp.reach - from)?;
            hit.distance += from;
            if stops(&hit) {
                return Some(hit);
            }
            from = hit.distance + 0.5;
        }
        None
    }
}

impl Square {
    fn new(inner: usize) -> Self {
        let mut square = Self {
            inner,
            ways: Vec::new(),
        };
        square.ways = (0..inner * inner)
            .map(|i| square.place((i % inner) as f32, (i / inner) as f32))
            .collect();
        square
    }

    /// The direction of a place in the square, counted from the middle of its first texel.
    fn place(&self, u: f32, v: f32) -> Vec3 {
        let mut at = [u, v].map(|c| (c + 0.5) / self.inner as f32 * 2. - 1.);
        // Over an edge the unfolded sphere goes on at the mirrored place of the same edge.
        for k in 0..2 {
            if at[k].abs() > 1. {
                at[k] = 2_f32.copysign(at[k]) - at[k];
                at[1 - k] = -at[1 - k];
            }
        }
        unfold(at)
    }

    fn texel(&self, way: Vec3) -> usize {
        let last = self.inner as i32 - 1;
        let [u, v] = fold(way)
            .map(|c| (((c * 0.5 + 0.5) * self.inner as f32) as i32).clamp(0, last) as usize);
        v * self.inner + u
    }

    /// The texel at a place that may lie across an edge, and whether it stands upside down
    /// there.
    fn across(&self, mut u: i32, mut v: i32) -> (usize, bool) {
        let last = self.inner as i32 - 1;
        let mut turned = false;
        if !(0..=last).contains(&u) {
            u = if u < 0 { -1 - u } else { 2 * last + 1 - u };
            v = last - v;
            turned = !turned;
        }
        if !(0..=last).contains(&v) {
            v = if v < 0 { -1 - v } else { 2 * last + 1 - v };
            u = last - u;
            turned = !turned;
        }
        let [u, v] = [u, v].map(|c| c.clamp(0, last) as usize);
        (v * self.inner + u, turned)
    }

    /// The square as the sheet holds it, with a rim that repeats the texels across the fold.
    fn pack(&self, texels: &[Texel]) -> Vec<([u16; 4], [u32; 2])> {
        let side = self.inner as i32 + 2;
        (0..side * side)
            .map(|i| {
                let (u, v) = (i % side - 1, i / side - 1);
                let (texel, turned) = self.across(u, v);
                let (mut wall, edge) = texels[texel].pack(turned);
                if u < side - 2 && v < side - 2 && self.plain(texels, u, v) {
                    wall[3] = wall[3].max(half(1.)) | 0x8000;
                }
                (wall, edge)
            })
            .collect()
    }

    /// Whether a texel and those to its right, below and between look at one wall that no rim
    /// shades. For what lies on it or in front of it the first of them can then speak for all,
    /// and behind it too if none of them knows of a second wall.
    fn plain(&self, texels: &[Texel], u: i32, v: i32) -> bool {
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(du, dv)| {
            let (texel, _) = self.across(u + du, v + dv);
            (&texels[texel], self.ways[texel])
        });
        let further = four.iter().any(|(t, _)| t.next > 0.);
        if four.iter().any(|(t, _)| t.shaded()) || further && four[0].0.next <= 0. {
            return false;
        }
        if four.iter().any(|(t, _)| t.far >= OPEN) {
            return four.iter().all(|(t, _)| t.far >= OPEN);
        }
        // Each of them has to find the places that the others see on its own plane.
        four.iter().all(|(a, way)| {
            let at = scaled(*way, a.far);
            four.iter().all(|(b, _)| {
                (dot(at, b.plane) - 1.).abs() < (0.5 * RISE * long(b.plane)).min(0.03)
            })
        })
    }

    /// Angle that a texel covers across its narrower side.
    fn breadth(&self, i: usize) -> f32 {
        let (u, v) = ((i % self.inner) as f32, (i / self.inner) as f32);
        let wide =
            |du: f32, dv: f32| long(sub(self.place(u + du, v + dv), self.place(u - du, v - dv)));
        wide(0.5, 0.).min(wide(0., 0.5))
    }
}

impl Texel {
    /// Whether a rim shades part of its first wall.
    fn shaded(&self) -> bool {
        self.steps.is_some_and(|[first, _]| !edge::lit(first))
    }

    /// The way sight.wgsl reads it. `turned` for a copy in the rim, where the square goes on
    /// upside down.
    fn pack(&self, turned: bool) -> ([u16; 4], [u32; 2]) {
        let [x, y, z] = self.plane.map(half);
        let Some(steps) = self.steps else {
            return ([x, y, z, 0], [0; 2]);
        };
        // Fine steps near zero, coarse ones where all is light or dark anyway.
        let nine = |v: f32| {
            let root = (v.abs() / 8.).sqrt().min(1.).copysign(v);
            (root * 255. + 256.).round() as u32
        };
        let rim = (self.rim.clamp(0., 1.) * 1023.).round() as u32;
        let word = |[c, u, v]: edge::Step, rest: u32| {
            let way = if turned { -1. } else { 1. };
            nine(c) | nine(u * way) << 9 | nine(v * way) << 18 | rest << 27
        };
        (
            [x, y, z, half(self.next + 1.)],
            [word(steps[0], rim & 31), word(steps[1], rim >> 5)],
        )
    }
}

fn breadth(corners: &[Vec3], triangle: u32) -> f32 {
    let at = triangle as usize * 3;
    let [a, b, c] = [0, 1, 2].map(|k| corners[at + k]);
    [(a, b), (b, c), (c, a)]
        .map(|(p, q)| long(sub(p, q)))
        .into_iter()
        .fold(0., f32::max)
}

/// The plane through a point with this normal, as a `Texel` keeps it.
fn plane(normal: Vec3, at: Vec3) -> Vec3 {
    let off = dot(normal, at);
    // The normal looks towards the lamp, so this is below zero.
    scaled(normal, 1. / off.min(-1e-4))
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|k| a[k] - b[k])
}
fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn scaled(a: Vec3, by: f32) -> Vec3 {
    a.map(|c| c * by)
}
fn long(a: Vec3) -> f32 {
    dot(a, a).sqrt()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Two triangles whose front looks along (b - a) x (c - a).
    fn sheet(out: &mut Vec<[f32; 3]>, [a, b, c, d]: [[f32; 3]; 4]) {
        out.extend([a, b, c, a, c, d]);
    }

    /// A box, or a room if it is seen from inside.
    fn solid(out: &mut Vec<[f32; 3]>, lo: [f32; 3], hi: [f32; 3], inside: bool) {
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for far in [false, true] {
                let point = |s: f32, t: f32| {
                    let mut p = [0.; 3];
                    p[axis] = if far { hi[axis] } else { lo[axis] };
                    p[u] = lo[u] + s * (hi[u] - lo[u]);
                    p[v] = lo[v] + t * (hi[v] - lo[v]);
                    p
                };
                let mut face = [point(0., 0.), point(1., 0.), point(1., 1.), point(0., 1.)];
                if far == inside {
                    face.reverse();
                }
                sheet(out, face);
            }
        }
    }

    /// A hall seen from inside with a free wall in the middle and a post beside it.
    pub(crate) fn hall() -> Vec<[f32; 3]> {
        let mut out = Vec::new();
        solid(&mut out, [-900., -600., 0.], [900., 600., 330.], true);
        solid(&mut out, [-20., -600., 0.], [20., 150., 330.], false);
        solid(&mut out, [300., 200., 0.], [360., 260., 330.], false);
        out
    }

    #[test]
    fn a_wall_stops_the_light_and_a_bracket_does_not() {
        let mut corners = hall();
        // A small plate just under the flame, facing up at it.
        sheet(
            &mut corners,
            [
                [-410., -10., 140.],
                [-390., -10., 140.],
                [-390., 10., 140.],
                [-410., 10., 140.],
            ],
        );
        let walls = Walls::new(&corners);
        let lamp = Light {
            at: [-400., 0., 150.],
            reach: 1500.,
            ..Light::default()
        };
        let scene = Scene {
            corners: &corners,
            walls: &walls,
        };
        let far = |d: [f32; 3]| scene.first(&lamp, d).unwrap().distance;
        assert_eq!(far([1., 0., 0.]), 380.);
        assert!((far([0., 0., -1.]) - 150.).abs() < 0.01);
        assert_eq!(far([-1., 0., 0.]), 500.);
    }

    #[test]
    fn a_lamp_sunk_into_its_wall_still_lights_the_room() {
        let corners = hall();
        let walls = Walls::new(&corners);
        // Behind the left wall, whose front looks into the hall.
        let lamp = |x: f32| Light {
            at: [x, 0., 150.],
            reach: 3000.,
            ..Light::default()
        };
        let scene = Scene {
            corners: &corners,
            walls: &walls,
        };
        let met = |x: f32| {
            let hit = scene.first(&lamp(x), [1., 0., 0.]).unwrap();
            (hit.distance, hit.front)
        };
        assert_eq!(met(-915.), (895., true));
        // Too deep to be a mistake of a hand's breadth.
        assert_eq!(met(-960.), (60., false));
        let sights = Sights::new(&[lamp(-960.)], &corners, &walls);
        let blocked = sights.walls.iter().filter(|w| w[..3] != [0; 3]).count();
        assert_eq!(blocked, 0, "a buried lamp must not go dark");
    }

    #[test]
    fn the_rim_repeats_the_far_side() {
        let corners = hall();
        let walls = Walls::new(&corners);
        let lamp = Light {
            at: [-300., 90., 120.],
            reach: 2500.,
            ..Light::default()
        };
        let sights = Sights::new(&[lamp], &corners, &walls);
        let side = sights.side;
        let plane = |at: usize| &sights.walls[at][..3];
        // Half a texel beyond the edge lies the same direction as half a texel inside it at the
        // mirrored place, so neighbours across the fold differ no more than neighbours elsewhere.
        for i in 1..side - 1 {
            assert_eq!(plane(i * side), plane((side - 1 - i) * side + 1));
            assert_eq!(plane(i), plane(side + side - 1 - i));
        }
        assert_eq!(plane(0), plane((side - 2) * side + side - 2));
    }

    #[test]
    fn one_texel_speaks_for_four_only_on_an_open_wall() {
        let corners = hall();
        let walls = Walls::new(&corners);
        let lamp = Light {
            at: [-300., 90., 120.],
            reach: 2500.,
            size: 14.,
            ..Light::default()
        };
        let sights = Sights::new(&[lamp], &corners, &walls);
        let (side, square) = (sights.side, Square::new(sights.side - 2));
        let mut marked = 0;
        for (i, texel) in sights.walls.iter().enumerate() {
            let [x, y, z, w] = texel.map(whole);
            if w >= 0. {
                continue;
            }
            marked += 1;
            let wall = [x, y, z];
            for (du, dv) in [
                (0.05, 0.05),
                (0.95, 0.05),
                (0.5, 0.5),
                (0.05, 0.95),
                (0.95, 0.95),
            ] {
                let (u, v) = ((i % side) as f32 + du - 1., (i / side) as f32 + dv - 1.);
                let way = square.place(u, v);
                let off = |by: f32| {
                    let far = (1. + by * long(wall)) / dot(way, wall);
                    std::array::from_fn(|k| lamp.at[k] + way[k] * far)
                };
                assert!(walls.open(off(-RISE), lamp.at), "{u} {v}: {wall:?}");
                assert!(w < -1. || !walls.open(off(RISE), lamp.at), "{u} {v}");
            }
        }
        let share = marked as f32 / (side * side) as f32;
        assert!(share > 0.6 && share < 0.98, "{share}");
    }

    #[test]
    fn places_beyond_an_edge_are_found_on_the_other_side() {
        let square = Square::new(30);
        for (u, v) in [(-1, 4), (30, 11), (7, -1), (22, 30), (-1, -1), (30, 30)] {
            let (texel, _) = square.across(u, v);
            let [a, b] = [square.ways[texel], square.place(u as f32, v as f32)];
            assert!(long(sub(a, b)) < 1e-4, "{u} {v}: {a:?} {b:?}");
            assert_eq!(square.texel(b), texel);
        }
    }

    #[test]
    fn a_beam_that_carries_a_flame_shades_the_floor() {
        // Half the width of the beam, and what it may leave of the light on both sides of it.
        for (half, least, most) in [(30., 0., 0.35), (8., 0.05, 0.55)] {
            let mut corners = Vec::new();
            solid(&mut corners, [-500., -500., 0.], [500., 500., 900.], true);
            solid(&mut corners, [-75., -half, 100.], [75., half, 110.], false);
            let walls = Walls::new(&corners);
            let lamp = Light {
                at: [0., 0., 110.5],
                reach: 460.,
                size: 16.5,
                ..Light::default()
            };
            let scene = Scene {
                corners: &corners,
                walls: &walls,
            };
            let square = Square::new(126);
            let texels = look(&scene, &lamp, &square);
            let mut asked = 0;
            for (texel, way) in texels.iter().zip(&square.ways) {
                let floor = scaled(*way, lamp.at[2] / -way[2]);
                if way[2] > -0.5 || floor[0].abs() > 40. || floor[1].abs() < 20. {
                    continue;
                }
                asked += 1;
                let light = match texel.steps {
                    Some([_, [c, ..]]) if texel.next > 0. => 1. / (1. + (-4. * c).exp()),
                    _ => 0.,
                };
                assert!((least..=most).contains(&light), "{half} {floor:?}: {light}");
            }
            assert!(asked > 500, "{asked}");
        }
    }
}
