//! One side of the cube round a lamp as it goes into the sheet of movers.wgsl. Places on a side
//! are the tangents to the right and up, so the side itself reaches from minus one to one.
use super::{NEAR, ROW, Spot, Vec3};

/// The axes that lead to the right, up and forward on each side, with their signs. The same
/// table is `cube` in atmosphere.wgsl.
const SIDES: [([usize; 3], [f32; 3]); 6] = [
    ([1, 2, 0], [1., 1., 1.]),
    ([1, 2, 0], [-1., 1., -1.]),
    ([0, 2, 1], [-1., 1., 1.]),
    ([0, 2, 1], [1., 1., -1.]),
    ([0, 1, 2], [1., 1., 1.]),
    ([0, 1, 2], [1., -1., -1.]),
];
/// No edge of a shadow gets wider than this. The same number stands in movers.wgsl.
const WIDE: f32 = 0.25;
/// Room beyond that, so the smaller copies of a tile stay clear of its rim.
const SPARE: f32 = 1.25;
/// A tile moves by this part of its width at a time. Its texels then stay where they are while
/// somebody walks, and the edge of the shadow does not crawl.
const STEP: f32 = 1. / 16.;
/// Texels that stay free along each rim.
const RIM: f32 = 3.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub lo: [f32; 2],
    pub hi: [f32; 2],
}

/// The part of a side that is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub lamp: Vec3,
    /// Reciprocal distance of the nearest thing, along the axis of the side.
    nearest: f32,
    corner: [f32; 2],
    width: f32,
}

/// A box around a lamp as it lies before one of the sides: right, up and forward.
pub fn seen([lo, hi]: [Vec3; 2], side: usize) -> [Vec3; 2] {
    let (axes, signs) = SIDES[side];
    let one = |k: usize, far: bool| {
        let v = if (signs[k] > 0.) == far { hi } else { lo };
        signs[k] * v[axes[k]]
    };
    [
        std::array::from_fn(|k| one(k, false)),
        std::array::from_fn(|k| one(k, true)),
    ]
}

impl Rect {
    /// What a box from `seen` fills on its side.
    pub fn of([lo, hi]: [Vec3; 2]) -> Option<Self> {
        if hi[2] <= NEAR {
            return None;
        }
        let near = lo[2].max(NEAR);
        let from = |v: f32| v / if v < 0. { near } else { hi[2] };
        let to = |v: f32| v / if v > 0. { near } else { hi[2] };
        Some(Self {
            lo: [from(lo[0]), from(lo[1])],
            hi: [to(hi[0]), to(hi[1])],
        })
    }

    pub fn touches(&self, other: &Self) -> bool {
        (0..2).all(|k| self.lo[k] < other.hi[k] && self.hi[k] > other.lo[k])
    }

    fn widened(&self, by: f32) -> Self {
        Self {
            lo: self.lo.map(|v| v - by),
            hi: self.hi.map(|v| v + by),
        }
    }

    fn within(&self, most: f32) -> Self {
        Self {
            lo: self.lo.map(|v| v.max(-most)),
            hi: self.hi.map(|v| v.min(most)),
        }
    }
}

impl Tile {
    /// The part of a side that these boxes can shade, None if none of them is to be seen there.
    /// `size` is that of the flame, `texels` go along a tile.
    pub fn new(
        lamp: Vec3,
        size: f32,
        texels: f32,
        side: usize,
        boxes: impl Iterator<Item = [Vec3; 2]>,
    ) -> Option<Self> {
        let mut near = f32::MAX;
        let mut all: Option<Rect> = None;
        // An edge of a shadow is as wide as the flame seen from what stands in its light, and
        // reaches as far across the next side.
        let most = |near: f32| 1. + SPARE * (size / near).min(WIDE);
        for one in boxes.map(|b| seen(b, side)) {
            let nearest = one[0][2].max(NEAR);
            let rim = most(nearest);
            let whole = Rect {
                lo: [-rim; 2],
                hi: [rim; 2],
            };
            let Some(rect) = Rect::of(one).filter(|r| r.touches(&whole)) else {
                continue;
            };
            near = near.min(nearest);
            all = Some(all.map_or(rect, |a| Rect {
                lo: std::array::from_fn(|k| a.lo[k].min(rect.lo[k])),
                hi: std::array::from_fn(|k| a.hi[k].max(rect.hi[k])),
            }));
        }
        let rim = most(near);
        let rect = all?.within(rim).widened(rim - 1.).within(rim);
        let need = (rect.hi[0] - rect.lo[0]).max(rect.hi[1] - rect.lo[1]);
        // Few different widths, for the same reason as above.
        let width = (need / (1. - STEP - 2. * RIM / texels)).max(1e-3);
        let width = 2_f32.powf((2. * width.log2()).ceil() * 0.5);
        let step = STEP * width;
        Some(Self {
            lamp,
            nearest: 1. / near,
            corner: rect
                .lo
                .map(|v| ((v - RIM * width / texels) / step).floor() * step),
            width,
        })
    }

    /// A whole side for a lamp that has the walls in its tiles.
    pub fn whole(lamp: Vec3, texels: f32) -> Self {
        let rim = 1. + SPARE * WIDE;
        let width = 2. * rim / (1. - 2. * RIM / texels);
        Self {
            lamp,
            nearest: 1. / NEAR,
            corner: [-0.5 * width; 2],
            width,
        }
    }

    /// What of its side it shows.
    pub fn part(&self) -> Rect {
        Rect {
            lo: self.corner,
            hi: self.corner.map(|v| v + self.width),
        }
    }

    /// `MoverTile` in movers.wgsl.
    pub fn row(&self, spot: Spot) -> [f32; ROW] {
        let [x, y, z] = self.lamp;
        let [u, v] = self.corner;
        let [right, down] = spot.at;
        let scale = 1. / self.width;
        [
            x,
            y,
            z,
            self.nearest,
            u,
            v,
            scale,
            spot.side,
            right,
            down,
            0.,
            0.,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn around(at: Vec3, half: f32) -> [Vec3; 2] {
        [at.map(|v| v - half), at.map(|v| v + half)]
    }

    #[test]
    fn a_box_fills_the_part_of_the_side_that_its_corners_fall_on() {
        let one = around([40., -30., 200.], 15.);
        let rect = Rect::of(seen(one, 4)).unwrap();
        for i in 0..8 {
            let corner: Vec3 = std::array::from_fn(|k| one[i >> k & 1][k]);
            for k in 0..2 {
                let at = corner[k] / corner[2];
                assert!(rect.lo[k] <= at + 1e-6 && at <= rect.hi[k] + 1e-6);
            }
        }
        assert!(Rect::of(seen(one, 5)).is_none(), "it is not below the lamp");
    }

    #[test]
    fn every_side_looks_where_its_axis_points() {
        for (side, way) in [
            [1., 0., 0.],
            [-1., 0., 0.],
            [0., 1., 0.],
            [0., -1., 0.],
            [0., 0., 1.],
            [0., 0., -1.],
        ]
        .into_iter()
        .enumerate()
        {
            let one = around(way.map(|v: f32| v * 100.), 10.);
            for k in 0..6 {
                let tile = Tile::new([0.; 3], 5., 512., k, [one].into_iter());
                assert_eq!(tile.is_some(), k == side, "{side} {k}");
            }
        }
    }

    #[test]
    fn a_tile_holds_all_that_its_boxes_can_shade() {
        for size in [1.6, 8., 22., 60.] {
            for at in [[60., 20., -150.], [-140., 0., -160.], [5., 3., -40.]] {
                let one = around(at, 18.);
                let tile = Tile::new([0.; 3], size, 512., 5, [one].into_iter()).unwrap();
                let part = tile.part();
                let rect = Rect::of(seen(one, 5)).unwrap();
                let wide = (size * tile.nearest).min(WIDE);
                let most = 1. + wide;
                let texel = tile.width / 512.;
                for k in 0..2 {
                    let lo = (rect.lo[k] - wide).max(-most);
                    let hi = (rect.hi[k] + wide).min(most);
                    assert!(part.lo[k] + 2.9 * texel <= lo, "{size} {at:?}");
                    assert!(part.hi[k] - 2.9 * texel >= hi, "{size} {at:?}");
                }
            }
        }
    }

    #[test]
    fn a_tile_stays_in_place_while_somebody_takes_a_step() {
        let tile = |x: f32| {
            let one = around([x, 0., -200.], 40.);
            Tile::new([0.; 3], 8., 512., 5, [one].into_iter()).unwrap()
        };
        let first = tile(0.);
        let texel = first.width / 512.;
        let mut moved = 0;
        for i in 1..100 {
            let now = tile(i as f32 * 0.5);
            assert_eq!(now.width, first.width);
            let by = (now.corner[0] - first.corner[0]) / texel;
            assert!((by - by.round()).abs() < 0.01, "{by}");
            moved += i32::from(by != 0.);
        }
        assert!(moved > 0);
    }
}
