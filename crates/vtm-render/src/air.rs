//! What the walls of a level leave of the air its look asks for: how far the light of a shaft or a beam falls before
//! something stops it, and where a cloud ends. Worked out once beside the running game, like the sights of the lamps.
use crate::atmosphere::Plume;
use crate::cast::Walls;
use crate::style::{Beam, METRE, Shaft, Style, Zone};

type Vec3 = [f32; 3];

/// Lines of light followed across an opening, and as many upwards.
pub const SIDE: usize = 16;
/// Radius of a beam where it leaves its lamp. `AIR_GLASS` in air.wgsl.
pub const GLASS: f32 = 9.;
/// A beam that swings is followed at this many places of its way.
const PLACES: usize = 48;
/// Whatever stands this near to an opening belongs to it: the frame of a window, the housing of a lamp.
const FRAME: f32 = 24.;

/// How far light gets from each part of an opening, row by row upwards, in shares of the length it was given.
pub type Ends = [[u8; SIDE]; SIDE];
/// Nothing stands in the way.
pub const OPEN: Ends = [[255; SIDE]; SIDE];

#[derive(Clone, Debug, Default)]
pub struct Confines {
    /// One for every shaft of the look.
    shafts: Vec<Ends>,
    /// One for every beam that keeps still, all places of one that swings.
    beams: Vec<Vec<Ends>>,
    /// The clouds of the look and those over the fires and vents of the level.
    pub clouds: Vec<Zone>,
}

impl Confines {
    pub fn new(style: &Style, plumes: &[(Plume, Vec3)], walls: &Walls) -> Self {
        let rising = plumes
            .iter()
            .filter_map(|(kind, at)| cloud(*kind, *at, style));
        let clouds = style.zones.iter().copied().chain(rising);
        Self {
            shafts: style.shafts.iter().map(|s| shaft_ends(s, walls)).collect(),
            beams: style.beams.iter().map(|b| beam_ends(b, walls)).collect(),
            clouds: clouds.map(|zone| cut(zone, walls)).collect(),
        }
    }

    /// How far the light of a shaft gets. It is found by its place in the look.
    pub fn shaft(&self, index: usize) -> Ends {
        self.shafts.get(index).copied().unwrap_or(OPEN)
    }

    /// The same for a beam, which is on its way from one side, -1, to the other.
    pub fn beam(&self, index: usize, swing: f32) -> Ends {
        let Some(places) = self.beams.get(index).filter(|p| !p.is_empty()) else {
            return OPEN;
        };
        let at = (swing * 0.5 + 0.5).clamp(0., 1.) * (places.len() - 1) as f32;
        let (from, share) = (&places[at as usize], at.fract());
        let to = &places[(at as usize + 1).min(places.len() - 1)];
        std::array::from_fn(|v| {
            std::array::from_fn(|u| {
                let [a, b] = [from, to].map(|ends| f32::from(ends[v][u]));
                (a + (b - a) * share).round() as u8
            })
        })
    }
}

/// The two directions in which the opening of a shaft spreads: across and up.
pub fn opening(s: &Shaft) -> [Vec3; 2] {
    match s.facing {
        Some(bearing) => {
            let (sin, cos) = bearing.to_radians().sin_cos();
            [[cos, -sin, 0.], [0., 0., 1.]]
        }
        None => [[1., 0., 0.], [0., 1., 0.]],
    }
}

/// The same for the glass of a lamp that shines along `axis`.
pub fn glass(axis: Vec3) -> [Vec3; 2] {
    let [x, y, _] = axis;
    let flat = x.hypot(y);
    let right = if flat < 1e-3 {
        [1., 0., 0.]
    } else {
        [y / flat, -x / flat, 0.]
    };
    let up = [
        right[1] * axis[2],
        -right[0] * axis[2],
        right[0] * y - right[1] * x,
    ];
    [right, up]
}

/// Where a beam is on its way from one side, -1, to the other.
pub fn swing(beam: &Beam, time: f32) -> f32 {
    let [_, seconds, start] = beam.sweep;
    (std::f32::consts::TAU * (time / seconds + start).fract()).sin()
}

/// Where the beam points there.
pub fn aim(beam: &Beam, swing: f32) -> Vec3 {
    let (sin, cos) = (beam.sweep[0].to_radians() * swing).sin_cos();
    let [x, y, z] = beam.toward;
    [x * cos - y * sin, x * sin + y * cos, z]
}

fn shaft_ends(s: &Shaft, walls: &Walls) -> Ends {
    let [right, up] = opening(s);
    ends(|x, y| {
        let (x, y) = (x * s.size[0] * 0.5, y * s.size[1] * 0.5);
        let from = std::array::from_fn(|k| s.at[k] + right[k] * x + up[k] * y);
        follow(walls, from, s.toward, s.length) / s.length
    })
}

fn beam_ends(b: &Beam, walls: &Walls) -> Vec<Ends> {
    let count = if b.sweep[0] == 0. { 1 } else { PLACES };
    let spread = b.angle.to_radians().tan();
    let picture = |k: usize| {
        let axis = aim(b, k as f32 / (PLACES - 1) as f32 * 2. - 1.);
        let [right, up] = glass(axis);
        ends(|x, y| {
            // The corners of the square lie outside of the round beam. Those lines take the way of the rim.
            let (x, y) = {
                let out = x.hypot(y).max(1.);
                (x / out, y / out)
            };
            let off: Vec3 = std::array::from_fn(|k| right[k] * x + up[k] * y);
            let from = std::array::from_fn(|k| b.at[k] + off[k] * GLASS);
            let way: Vec3 = std::array::from_fn(|k| axis[k] + off[k] * spread);
            let long = way.iter().map(|c| c * c).sum::<f32>().sqrt();
            follow(walls, from, way.map(|c| c / long), b.length * long) / (b.length * long)
        })
    };
    (0..count).map(picture).collect()
}

fn ends(share: impl Fn(f32, f32) -> f32) -> Ends {
    let place = |i: usize| (i as f32 + 0.5) / SIDE as f32 * 2. - 1.;
    std::array::from_fn(|v| {
        std::array::from_fn(|u| (share(place(u), place(v)) * 255.).round().clamp(0., 255.) as u8)
    })
}

/// How far light gets. It may come from outside, through the backs of the walls, which have one side.
fn follow(walls: &Walls, from: Vec3, way: Vec3, far: f32) -> f32 {
    let mut gone = 0.;
    for _ in 0..24 {
        let at = std::array::from_fn(|k| from[k] + way[k] * gone);
        let Some(hit) = walls.hit(at, way, far - gone) else {
            break;
        };
        gone += hit.distance;
        if hit.front && gone > FRAME {
            return gone;
        }
        gone += 0.5;
        if gone >= far {
            break;
        }
    }
    far
}

/// What hangs over a fire or a vent, in a grey that leans to the colour of the place.
fn cloud(kind: Plume, at: Vec3, style: &Style) -> Option<Zone> {
    let (wide, low, high, density) = match kind {
        Plume::Steam => (62., -8., 150., 0.2),
        Plume::Brazier => (84., 4., 200., 0.15),
        Plume::Campfire => (100., 20., 270., 0.1),
        Plume::Hearth => (90., 20., 220., 0.08),
        Plume::Chimney => return None,
    };
    let colour = match style.layers.first() {
        Some(layer) => layer.colour.map(|c| 0.15 + 0.5 * c),
        None => [0.3; 3],
    };
    let [x, y, z] = at;
    Some(Zone {
        lo: [x - wide, y - wide, z + low],
        hi: [x + wide, y + wide, z + high],
        colour,
        density,
        edge: METRE,
    })
}

/// A cloud does not go through walls. Nine lines from its middle look to each side, and it ends where the farthest of
/// them does, so that a post or a lamp in the way leaves it as it is.
fn cut(mut zone: Zone, walls: &Walls) -> Zone {
    let mid: Vec3 = std::array::from_fn(|k| (zone.lo[k] + zone.hi[k]) * 0.5);
    let half: Vec3 = std::array::from_fn(|k| (zone.hi[k] - zone.lo[k]) * 0.5);
    for axis in 0..3 {
        for side in [-1., 1.] {
            let mut way = [0.; 3];
            way[axis] = side;
            let mut most: f32 = 0.;
            for line in 0..9 {
                let mut from = mid;
                from[(axis + 1) % 3] += (line % 3 - 1) as f32 * 0.45 * half[(axis + 1) % 3];
                from[(axis + 2) % 3] += (line / 3 - 1) as f32 * 0.45 * half[(axis + 2) % 3];
                if line == 4 || walls.open(mid, from) {
                    let hit = walls.hit(from, way, half[axis]).filter(|hit| hit.front);
                    most = most.max(hit.map_or(half[axis], |hit| hit.distance));
                }
            }
            if side < 0. {
                zone.lo[axis] = mid[axis] - most;
            } else {
                zone.hi[axis] = mid[axis] + most;
            }
        }
    }
    zone
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::Flicker;

    /// Two triangles whose front looks along (b - a) x (c - a).
    fn sheet(out: &mut Vec<Vec3>, [a, b, c, d]: [Vec3; 4]) {
        out.extend([a, b, c, a, c, d]);
    }

    /// A room of 400 units a side and 200 high, seen from inside, with a table under its middle.
    fn room() -> Walls {
        let mut all = Vec::new();
        let (l, h) = (200., 200.);
        let floor = |z: f32, l: f32| [[-l, -l, z], [l, -l, z], [l, l, z], [-l, l, z]];
        sheet(&mut all, floor(0., l));
        sheet(&mut all, floor(50., 40.));
        let [a, b, c, d] = floor(h, l);
        sheet(&mut all, [d, c, b, a]);
        // East and west.
        sheet(&mut all, [[l, l, 0.], [l, -l, 0.], [l, -l, h], [l, l, h]]);
        sheet(
            &mut all,
            [[-l, -l, 0.], [-l, l, 0.], [-l, l, h], [-l, -l, h]],
        );
        Walls::new(&all)
    }

    fn shaft() -> Shaft {
        Shaft {
            at: [0., 0., 260.],
            toward: [0., 0., -1.],
            length: 300.,
            size: [160., 160.],
            facing: None,
            colour: [1.; 3],
            power: 1.,
            bars: [0.; 2],
            soft: 0.15,
            flicker: Flicker::Steady,
        }
    }

    #[test]
    fn a_shaft_comes_through_the_roof_and_ends_on_the_table() {
        let ends = shaft_ends(&shaft(), &room());
        // The table lies 210 units below the opening, the floor 260.
        let far = |x: usize, y: usize| f32::from(ends[y][x]) / 255. * 300.;
        for (x, y, want) in [(8, 8, 210.), (5, 10, 210.), (0, 0, 260.), (15, 8, 260.)] {
            assert!((far(x, y) - want).abs() < 1.5, "{x} {y}: {}", far(x, y));
        }
    }

    #[test]
    fn a_window_stops_light_at_the_wall_across() {
        let across = Shaft {
            at: [-200., 0., 120.],
            toward: [1., 0., 0.],
            length: 800.,
            facing: Some(90.),
            size: [80., 80.],
            ..shaft()
        };
        let ends = shaft_ends(&across, &room());
        assert!(
            ends.iter()
                .flatten()
                .all(|e| (f32::from(*e) / 255. * 800. - 400.).abs() < 3.)
        );
    }

    #[test]
    fn a_beam_that_swings_meets_what_stands_on_its_way() {
        let beam = Beam {
            at: [120., 0., 150.],
            toward: [0., 1., 0.],
            angle: 5.,
            length: 180.,
            colour: [1.; 3],
            power: 1.,
            sweep: [80., 8., 0.],
            flicker: Flicker::Steady,
        };
        let air = Confines {
            beams: vec![beam_ends(&beam, &room())],
            ..Default::default()
        };
        let middle = |swing: f32| f32::from(air.beam(0, swing)[8][8]) / 255. * 180.;
        // Bearings turn from +y to -x, so the wall in the east is on the near side of its way.
        let wall = 80. / 80_f32.to_radians().sin();
        assert!((middle(-1.) - wall).abs() < 4., "{}", middle(-1.));
        assert!((middle(1.) - 180.).abs() < 1.5 && (middle(0.) - 180.).abs() < 1.5);
        assert_eq!(air.beam(3, 0.), OPEN);
        // It is there when the clock says so.
        assert!((swing(&beam, 2.) - 1.).abs() < 1e-5 && swing(&beam, 4.).abs() < 1e-5);
        let [x, y, _] = aim(&beam, 1.);
        assert!((x + 80_f32.to_radians().sin()).abs() < 1e-5 && y > 0.);
    }

    #[test]
    fn the_glass_stands_square_to_its_beam() {
        for axis in [[0., 0., -1.], [0.6, 0., -0.8], [-0.48, 0.64, 0.6]] {
            let [right, up] = glass(axis);
            let dot = |a: Vec3, b: Vec3| (0..3).map(|k| a[k] * b[k]).sum::<f32>();
            for (a, b, want) in [
                (right, axis, 0.),
                (up, axis, 0.),
                (right, up, 0.),
                (right, right, 1.),
                (up, up, 1.),
            ] {
                assert!((dot(a, b) - want).abs() < 1e-5, "{axis:?} {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_cloud_ends_at_the_wall_and_not_at_a_table() {
        // One of the nine lines down meets the table, all that go east meet the wall.
        let zone = Zone {
            lo: [-90., -90., 10.],
            hi: [300., 90., 150.],
            colour: [0.3; 3],
            density: 0.2,
            edge: 55.,
        };
        let got = cut(zone, &room());
        assert!((got.hi[0] - 200.).abs() < 1., "{got:?}");
        assert_eq!(got.lo, zone.lo);
        assert_eq!(got.hi[1..], zone.hi[1..]);
    }
}
