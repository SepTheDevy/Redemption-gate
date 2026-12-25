//! The wedges of painted light in the air. A wedge is a tube of see-through faces that runs from an opening down into
//! the room. Its faces share their corners. Neighbouring wedges do not, even where they cross.

use std::rc::Rc;

use super::super::{dot, len, sub};
use super::cluster::{Face, Point, cross, in_plane};
use super::{METRE, Panel, PanelKind, Source};

/// Corners darker than this, of 255, say nothing about the colour of the light.
const BLACK: f64 = 14.0;

/// One face of a wedge.
struct Side {
    material: usize,
    corners: Vec<Point>,
    normal: Point,
    drawn: f64,
    /// The light that the level has baked into its corners.
    baked: [f64; 3],
    sector: usize,
}

/// The wedges of a level, each a list of faces that hang together.
#[derive(Default)]
pub(super) struct Wedges {
    found: Vec<Vec<Side>>,
}

impl Wedges {
    pub(super) fn add(&mut self, material: usize, face: &Face, baked: [f64; 3]) {
        let side = Side {
            material,
            corners: face.points.to_vec(),
            normal: face.normal,
            drawn: super::brightest(face.drawn),
            baked,
            sector: face.sector,
        };
        let mut whole = Vec::new();
        self.found.retain_mut(|wedge| {
            let joined = wedge.iter().any(|s| s.touches(&side));
            if joined {
                whole.append(wedge);
            }
            !joined
        });
        whole.push(side);
        self.found.push(whole);
    }

    pub(super) fn panels(self, sources: &[Option<Rc<Source>>]) -> Vec<Panel> {
        self.found
            .iter()
            .filter_map(|wedge| {
                let source = sources.get(wedge.first()?.material)?.as_deref()?;
                panel(wedge, source)
            })
            .collect()
    }
}

impl Side {
    fn touches(&self, other: &Self) -> bool {
        self.material == other.material
            && self
                .corners
                .iter()
                .any(|a| other.corners.iter().any(|b| len(sub(*a, *b)) < 0.5))
    }
}

/// The opening of a wedge and the way the light runs from it.
fn panel(wedge: &[Side], source: &Source) -> Option<Panel> {
    let along = hollow(wedge);
    let places = |s: &Side| s.corners.iter().map(|c| dot(*c, along)).collect::<Vec<_>>();
    let all: Vec<f64> = wedge.iter().flat_map(places).collect();
    let low = all.iter().copied().fold(f64::MAX, f64::min);
    let high = all.iter().copied().fold(f64::MIN, f64::max);
    let end = |upper: bool| -> Vec<Point> {
        wedge
            .iter()
            .flat_map(|s| s.corners.iter().copied())
            .filter(|c| (dot(*c, along) > 0.5 * (low + high)) == upper)
            .collect()
    };
    let (mut from, mut to) = (end(true), end(false));
    // Light falls into a room from above.
    if middle(&from)?[2] < middle(&to)?[2] {
        std::mem::swap(&mut from, &mut to);
    }
    let run = sub(middle(&to)?, middle(&from)?);
    let reach = len(run);
    if reach <= 0.0 {
        return None;
    }
    let normal = run.map(|c| c / reach);
    // The opening is as wide as the first end of the wedge across the light.
    let (a, b) = in_plane(normal);
    let mut centre = middle(&from)?;
    let [mut wide, mut tall] = [a, b].map(|side| {
        let place = |c: &Point| dot(sub(*c, centre), side);
        let low = from.iter().map(place).fold(f64::MAX, f64::min);
        let high = from.iter().map(place).fold(f64::MIN, f64::max);
        (side, 0.5 * (low + high), 0.5 * (high - low))
    });
    for (side, shift, _) in [wide, tall] {
        for (c, s) in centre.iter_mut().zip(side) {
            *c += shift * s;
        }
    }
    if tall.2 > wide.2 {
        std::mem::swap(&mut wide, &mut tall);
    }
    // The picture is white. The colour of the light is the one baked into the wedge, which its brightest face shows.
    let brightest = |s: &Side| super::brightest(s.baked);
    let lit = wedge
        .iter()
        .max_by(|a, b| brightest(a).total_cmp(&brightest(b)))?;
    let top = brightest(lit);
    let colour = if top > BLACK {
        lit.baked.map(|c| (c / top).powi(2) as f32)
    } else {
        [1.0; 3]
    };
    Some(Panel {
        centre,
        normal,
        round: false,
        axis: wide.0,
        half: [wide.2, tall.2],
        area: 4.0 * wide.2 * tall.2 / (METRE * METRE),
        colour,
        power: source.picture.power(),
        drawn: (wedge.iter().map(|s| s.drawn).sum::<f64>() / wedge.len() as f64) as f32,
        reach,
        floor: 0.0,
        style: source.light.style,
        kind: PanelKind::Beam,
        material: source.light.material.clone(),
        sector: lit.sector,
    })
}

fn middle(points: &[Point]) -> Option<Point> {
    let n = points.len() as f64;
    (n > 0.0).then(|| std::array::from_fn(|i| points.iter().map(|p| p[i]).sum::<f64>() / n))
}

/// The direction in which the wedge is open: the one that its faces look away from as squarely as possible.
fn hollow(wedge: &[Side]) -> Point {
    let mut spread = [[0.0; 3]; 3];
    for s in wedge {
        let area: f64 = (2..s.corners.len())
            .map(|k| {
                len(cross(
                    sub(s.corners[k - 1], s.corners[0]),
                    sub(s.corners[k], s.corners[0]),
                ))
            })
            .sum();
        for (row, n) in spread.iter_mut().zip(s.normal) {
            for (sum, m) in row.iter_mut().zip(s.normal) {
                *sum += area * n * m;
            }
        }
    }
    // Turning a vector again and again by what is missing to the full spread leaves the least spread direction.
    let full = spread[0][0] + spread[1][1] + spread[2][2];
    let mut along = [0.3, 0.5, -0.8];
    for _ in 0..64 {
        let next: Point = std::array::from_fn(|i| full * along[i] - dot(spread[i], along));
        let l = len(next).max(f64::MIN_POSITIVE);
        along = next.map(|c| c / l);
    }
    along
}
