//! The closed boxes behind some windows. A few levels have a small box in the wall behind each window pane, and all
//! sides of the box show the picture of the pane as well. Nobody can look into such a box, so its sides are no lights
//! of their own: the pane in front of it is the light.

use std::rc::Rc;

use super::super::{dot, len, sub};
use super::cluster::{Point, cross, in_plane};
use super::{Light, METRE, Panel};

/// How far a light looks for the other sides of its box. The boxes are almost three metres high.
const NEAR: f64 = 3.5 * METRE;

/// A light is shut in if more than this share of what it shines on is its own picture. Four fifths and more is usual in
/// a box, and a third is the most that any other light of the game has.
const SHUT: f64 = 0.5;

/// The directions in which a light looks from each of its places.
const RAYS: u32 = 64;

/// The places on a light from which it looks, in halves of its size.
const PLACES: [[f64; 2]; 5] = [
    [0.0, 0.0],
    [-0.5, -0.5],
    [0.5, -0.5],
    [0.5, 0.5],
    [-0.5, 0.5],
];

/// One face with the picture of a flat light.
struct Pane {
    light: Rc<Light>,
    points: Vec<Point>,
    normal: Point,
}

/// All faces that could be a side of a box, also those that the game draws dark.
#[derive(Default)]
pub(super) struct Boxes {
    panes: Vec<Pane>,
}

impl Boxes {
    pub(super) fn add(&mut self, light: &Rc<Light>, points: &[Point], normal: Point) {
        self.panes.push(Pane {
            light: Rc::clone(light),
            points: points.to_vec(),
            normal,
        });
    }

    /// Whether a light stands in a closed box of its own picture.
    pub(super) fn shut(&self, light: &Panel) -> bool {
        let share = self.share(light);
        if std::env::var_os("GLOW_SHARES").is_some() {
            eprintln!(
                "SHARE\t{}\t{:?}\t{:.3}\t{:.4}\t{:?}\t{:?}",
                light.material,
                light.kind,
                share,
                light.strength() * f64::from(light.drawn),
                light.centre.map(f64::round),
                light.normal
            );
        }
        share > SHUT
    }

    /// How much of what a light shines on is its own picture close by, 0 to 1.
    fn share(&self, light: &Panel) -> f64 {
        let reach = NEAR + len([light.half[0], light.half[1], 0.0]);
        let close: Vec<&Pane> = self
            .panes
            .iter()
            .filter(|p| p.light.material == light.material && p.touches(light.centre, reach))
            .collect();
        let across = cross(light.normal, light.axis);
        let mut own = 0;
        for [i, k] in PLACES {
            // A step of one unit keeps the light off its own wall.
            let from: Point = std::array::from_fn(|j| {
                light.centre[j]
                    + light.normal[j]
                    + light.axis[j] * light.half[0] * i
                    + across[j] * light.half[1] * k
            });
            own += rays(light.normal)
                .filter(|&way| meets_front(&close, from, way))
                .count();
        }
        own as f64 / (f64::from(RAYS) * PLACES.len() as f64)
    }
}

/// Directions around a normal, as many in each part of the half space as the light that a flat lamp sends there.
fn rays(normal: Point) -> impl Iterator<Item = Point> {
    let (a, b) = in_plane(normal);
    let turn = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    (0..RAYS).map(move |i| {
        let slant = (f64::from(i) + 0.5) / f64::from(RAYS);
        let (sin, cos) = (f64::from(i) * turn).sin_cos();
        let (out, up) = (slant.sqrt(), (1.0 - slant).sqrt());
        std::array::from_fn(|k| (a[k] * cos + b[k] * sin) * out + normal[k] * up)
    })
}

/// Whether the first of these faces that a ray meets looks at it.
fn meets_front(panes: &[&Pane], from: Point, way: Point) -> bool {
    panes
        .iter()
        .filter_map(|p| Some((p.meets(from, way)?, p)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .is_some_and(|(_, p)| dot(p.normal, way) < 0.0)
}

impl Pane {
    /// Whether the box around the face comes as near as `reach` to a place.
    fn touches(&self, at: Point, reach: f64) -> bool {
        (0..3).all(|i| {
            let side = self.points.iter().map(|p| p[i] - at[i]);
            side.clone().fold(f64::MAX, f64::min) < reach && side.fold(f64::MIN, f64::max) > -reach
        })
    }

    /// How far a ray runs until it meets the face; `None` if that is not near.
    fn meets(&self, from: Point, way: Point) -> Option<f64> {
        let first = self.points.first()?;
        let far = dot(sub(*first, from), self.normal) / dot(way, self.normal);
        if !(0.0..NEAR).contains(&far) {
            return None;
        }
        let at: Point = std::array::from_fn(|i| from[i] + way[i] * far);
        // The corners run around the face, so a place in it lies on the same side of all edges.
        let next = self.points.iter().cycle().skip(1);
        let mut sides = self
            .points
            .iter()
            .zip(next)
            .map(|(a, b)| dot(cross(sub(*b, *a), sub(at, *a)), self.normal) > 0.0);
        let side = sides.next()?;
        sides.all(|s| s == side).then_some(far)
    }
}
