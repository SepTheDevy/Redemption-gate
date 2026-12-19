//! Collision against things: shape pairs, overlap tests, ordering distances
//! and the sector search order in which overlapping things are found; and the camera's queries against the level.

pub mod query;

use super::path::NavLevel;
use super::walk::stub::{MoveThing, ShapeKind, ThingId, Vec3, dist, dot, hdist, sub};

/// A collision body: a thing's shape placed at a position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub shape: ShapeKind,
    /// Sphere centre, cylinder base, or the box thing's position.
    pub pos: Vec3,
    pub radius: f64,
    pub height: f64,
    /// Box: min and max corners in the thing's own axes, and the axes (unit rows).
    pub bbox: Option<(Vec3, Vec3)>,
    pub axes: [Vec3; 3],
}

impl Body {
    /// The body of a thing placed at `pos`.
    pub fn of(t: &MoveThing, pos: Vec3) -> Body {
        Body {
            shape: t.shape,
            pos,
            radius: t.radius,
            height: t.height,
            bbox: t.bbox,
            axes: t.axes,
        }
    }

    pub fn sphere(pos: Vec3, radius: f64) -> Body {
        Body {
            shape: ShapeKind::Sphere,
            pos,
            radius,
            height: 0.0,
            bbox: None,
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        }
    }

    pub fn cylinder(pos: Vec3, radius: f64, height: f64) -> Body {
        Body {
            shape: ShapeKind::Cylinder,
            height,
            ..Body::sphere(pos, radius)
        }
    }
}

/// Movement §2: the box of collision shape 3, from the stored bounds field (minimum corner, maximum corner; not
/// recomputed from the vertices) of the thing's model, in the thing's own axes about its position: the inline mesh of
/// its scene record when the record has one, otherwise the `.nod` model named by modifier id 4;
/// an inline mesh replaces any model the templates name. Taken when the thing is first set up in its
/// world. `None` for a thing without any model (implementation-defined; the queries then treat it as shape 0, the
/// spec's recommendation).
pub fn box_of_model(
    inline_mesh: Option<[f32; 6]>,
    model: Option<[f32; 6]>,
) -> Option<(Vec3, Vec3)> {
    let b = inline_mesh.or(model)?.map(f64::from);
    Some(([b[0], b[1], b[2]], [b[3], b[4], b[5]]))
}

fn box_interval(b: &Body, axis: usize) -> (f64, f64) {
    let (lo, hi) = b.bbox.unwrap_or(([0.0; 3], [0.0; 3]));
    (lo[axis], hi[axis])
}

fn box_coord(b: &Body, axis: usize, p: Vec3) -> f64 {
    dot(sub(p, b.pos), b.axes[axis])
}

/// Movement §4.1: whether the two bodies overlap (inclusive), and the ordering distance of the overlap.
/// Cylinder–cylinder overlaps get ordering distance 0 (quirk Q1, MUST for a engine); box pairs 0.
/// Box–box is not defined by the spec and never overlaps here (reported as an open point).
pub fn overlap(a: &Body, b: &Body) -> Option<f64> {
    use ShapeKind::{Box, Cylinder, None, Sphere};
    match (a.shape, b.shape) {
        (None, _) | (_, None) => Option::None,
        (Cylinder, Cylinder) => {
            let z = a.pos[2] <= b.pos[2] + b.height && b.pos[2] <= a.pos[2] + a.height;
            (z && hdist(a.pos, b.pos) <= a.radius + b.radius).then_some(0.0)
        }
        (Sphere, Cylinder) => sphere_cylinder(a, b),
        (Cylinder, Sphere) => sphere_cylinder(b, a),
        (Sphere, Sphere) => {
            let d = dist(a.pos, b.pos);
            (d <= a.radius + b.radius).then_some(d)
        }
        (Cylinder, Box) => capsule_box(a, b),
        (Box, Cylinder) => capsule_box(b, a),
        (Sphere, Box) => sphere_box(a, b),
        (Box, Sphere) => sphere_box(b, a),
        (Box, Box) => Option::None,
    }
}

fn sphere_cylinder(s: &Body, c: &Body) -> Option<f64> {
    let z = s.pos[2] <= c.pos[2] + c.height + s.radius && s.pos[2] + s.radius >= c.pos[2];
    let h = hdist(s.pos, c.pos);
    (z && h <= s.radius + c.radius).then_some(h)
}

fn capsule_box(c: &Body, b: &Body) -> Option<f64> {
    let r = c.radius;
    let e1 = [c.pos[0], c.pos[1], c.pos[2] + r];
    let e2 = [c.pos[0], c.pos[1], c.pos[2] + c.height - r];
    for axis in 0..3 {
        let (lo, hi) = box_interval(b, axis);
        let p1 = box_coord(b, axis, e1);
        let p2 = box_coord(b, axis, e2);
        if (p1 > hi + r && p2 > hi + r) || (p1 < lo - r && p2 < lo - r) {
            return Option::None;
        }
    }
    Some(0.0)
}

fn sphere_box(s: &Body, b: &Body) -> Option<f64> {
    for axis in 0..3 {
        let (lo, hi) = box_interval(b, axis);
        let p = box_coord(b, axis, s.pos);
        if p + s.radius < lo || p - s.radius > hi {
            return Option::None;
        }
    }
    Some(0.0)
}

/// Movement §4.1: the sectors searched for things overlapping a body tested at `pos` with radius `radius`, in
/// breadth-first order: the start sector (the tester's own sector when it contains `pos`, else the first sector
/// containing it, else the own sector), then per listed sector, in portal order, the not yet listed targets of the
/// portals for which `pos` lies on the sector's side of the portal plane at a distance d with 0 ≤ d < radius.
pub fn sector_order(nav: &NavLevel, own: Option<u32>, pos: Vec3, radius: f64) -> Vec<u32> {
    let start = match own {
        Some(s) if nav.sector_contains(s, pos) => Some(s),
        _ => nav.first_sector(pos).or(own),
    };
    let Some(start) = start else {
        return Vec::new();
    };
    let mut list = vec![start];
    let mut i = 0;
    while i < list.len() {
        let s = list[i];
        i += 1;
        let Some(sec) = nav.sectors.get(s as usize) else {
            continue;
        };
        for p in &sec.portals {
            let Some(t) = p.target else {
                continue;
            };
            let d = p.distance(pos);
            if (0.0..radius).contains(&d) && !list.contains(&t) {
                list.push(t);
            }
        }
    }
    list
}

/// The order in which one area damage visits the things it may reach: the
/// sectors of [`sector_order`] from the explosion's own sector `own` about the centre `pos` with the radius, and within
/// each sector its things most recently entered first. The caller skips the things that are gone and makes the shape
/// and sight tests.
pub fn area_visit_order(
    nav: &NavLevel,
    lists: &SectorLists,
    own: Option<u32>,
    pos: Vec3,
    radius: f64,
) -> Vec<ThingId> {
    sector_order(nav, own, pos, radius)
        .into_iter()
        .flat_map(|s| lists.recent_first(s).collect::<Vec<_>>())
        .collect()
}

/// The things of each sector in entry order (the thing that entered most recently last).
#[derive(Clone, Debug, Default)]
pub struct SectorLists {
    lists: Vec<Vec<ThingId>>,
}

impl SectorLists {
    pub fn new(sectors: usize) -> SectorLists {
        SectorLists {
            lists: vec![Vec::new(); sectors],
        }
    }

    /// Moves a thing from sector `from` to sector `to` (it becomes the most recent thing of `to`).
    pub fn change(&mut self, id: ThingId, from: Option<u32>, to: Option<u32>) {
        if from == to {
            return;
        }
        if let Some(l) = from.and_then(|f| self.lists.get_mut(f as usize)) {
            l.retain(|&x| x != id);
        }
        if let Some(l) = to.and_then(|t| self.lists.get_mut(t as usize)) {
            l.push(id);
        }
    }

    /// Puts every sector's things in the order of `rank` (lowest first, i.e. entered first; stable for equal ranks):
    /// the order a save-game load enters its restored things.
    pub fn order_by(&mut self, rank: impl Fn(ThingId) -> usize) {
        for l in &mut self.lists {
            l.sort_by_key(|&t| rank(t));
        }
    }

    /// The things of a sector, most recently entered first (movement §4.1, D).
    pub fn recent_first(&self, s: u32) -> impl Iterator<Item = ThingId> + '_ {
        self.lists
            .get(s as usize)
            .into_iter()
            .flat_map(|l| l.iter().rev().copied())
    }
}

/// Every thing whose body overlaps `body`, among the things of the sectors of [`sector_order`] that pass `accept`, in
/// the order the search finds them, each with its ordering distance: the list [`nearest_overlap`] takes its nearest
/// from (a diagnostic view, the walker trace record of `neutral dump` §6.9; no rule reads it).
pub fn all_overlaps(
    nav: &NavLevel,
    things: &[MoveThing],
    lists: &SectorLists,
    own_sector: Option<u32>,
    body: &Body,
    mut accept: impl FnMut(ThingId, &MoveThing) -> bool,
) -> Vec<(ThingId, f64)> {
    let mut found = Vec::new();
    for s in sector_order(nav, own_sector, body.pos, body.radius) {
        for id in lists.recent_first(s) {
            let Some(t) = things.get(id) else {
                continue;
            };
            if !accept(id, t) {
                continue;
            }
            if let Some(d) = overlap(body, &Body::of(t, t.pos)) {
                found.push((id, d));
            }
        }
    }
    found
}

/// The nearest thing (by ordering distance; on equal distances the first found) whose body overlaps `body`, among
/// the things of the sectors of [`sector_order`] that pass `accept`.
pub fn nearest_overlap(
    nav: &NavLevel,
    things: &[MoveThing],
    lists: &SectorLists,
    own_sector: Option<u32>,
    body: &Body,
    mut accept: impl FnMut(ThingId, &MoveThing) -> bool,
) -> Option<(ThingId, f64)> {
    let mut best: Option<(ThingId, f64)> = None;
    for s in sector_order(nav, own_sector, body.pos, body.radius) {
        for id in lists.recent_first(s) {
            let Some(t) = things.get(id) else {
                continue;
            };
            if !accept(id, t) {
                continue;
            }
            if let Some(d) = overlap(body, &Body::of(t, t.pos))
                && best.is_none_or(|(_, bd)| d < bd)
            {
                best = Some((id, d));
            }
        }
    }
    best
}
