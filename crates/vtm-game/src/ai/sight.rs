//! The level part of the AI's sight and floor queries, for the engine's [`super::AiWorld`] implementation.
//!
//! * Sight: the line test of `movement` §5.3 (one-sided, collision-tree candidate selection)
//!   against the level surfaces whose group has neither flag 0x2000 nor 0x4000. Things with `THING_FLAG_VISBLOCK`
//!   are the caller's.
//! * Floors: the walkable polygon below a point within a depth.
//! * The sphere query: the sectors a query of radius R collects from a start sector, and whether a
//!   thing's collision shape meets the sphere; the engine's thing lists and flags are the caller's.

use vtm_formats::world::nil;

use crate::rpg::combat::world::Shape;
use crate::sim::collide::query::GeoLevel;
use crate::sim::collide::{Body, overlap};
use crate::sim::path::NavLevel;

/// Group flags whose surfaces do not block sight.
pub const SEE_THROUGH: u32 = 0x2000 | 0x4000;

/// The level geometry of the AI queries.
pub struct SightLevel {
    geo: GeoLevel,
    nav: NavLevel,
}

impl SightLevel {
    pub fn new(level: &nil::Level) -> SightLevel {
        let mut geo = GeoLevel::new(level);
        for (s, sec) in geo.sectors.iter_mut().enumerate() {
            let groups = &level.sectors[s].groups;
            for f in &mut sec.surfaces {
                let flags = groups.get(f.group as usize).map_or(0, |g| g.flags);
                f.never_hit = flags & SEE_THROUGH != 0;
            }
        }
        SightLevel {
            geo,
            nav: NavLevel::new(level),
        }
    }

    /// Whether the segment from `from` to `to` meets no blocking surface.
    pub fn clear(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        let o = from.map(f64::from);
        let d = [
            f64::from(to[0]) - o[0],
            f64::from(to[1]) - o[1],
            f64::from(to[2]) - o[2],
        ];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if l == 0.0 {
            return true;
        }
        let u = [d[0] / l, d[1] / l, d[2] / l];
        self.geo.line_test(None, o, u, l).is_none()
    }

    /// The height of the highest walkable polygon below `p` (its plane at most 0.00001 above p) within `depth`, in
    /// the sector containing p and the sectors its portals lead to.
    pub fn floor_below(&self, p: [f32; 3], depth: f32) -> Option<f32> {
        let q = p.map(f64::from);
        let start = self.nav.first_sector(q)?;
        let mut list = vec![start];
        for portal in &self.nav.sectors[start as usize].portals {
            if let Some(t) = portal.target
                && !list.contains(&t)
            {
                list.push(t);
            }
        }
        let mut best: Option<f64> = None;
        for s in list {
            let sec = &self.nav.sectors[s as usize];
            for &f in &sec.walkable {
                let poly = &sec.polygons[f as usize];
                let Some(z) = poly.plane_z(q[0], q[1]) else {
                    continue;
                };
                let h = q[2] - z;
                if !(-0.00001..=f64::from(depth)).contains(&h) || !poly.contains([q[0], q[1], z]) {
                    continue;
                }
                if best.is_none_or(|b| z > b) {
                    best = Some(z);
                }
            }
        }
        best.map(|z| z as f32)
    }

    /// The sector of a thing after a move to `p`: the current one while it contains p, else the
    /// first sector containing p, else unchanged.
    pub fn sector_of(&self, current: Option<u32>, p: [f32; 3]) -> Option<u32> {
        self.nav.update_sector(current, p.map(f64::from))
    }

    /// §5.6 item 1: the sectors a sphere query of radius `radius` around `centre` collects, starting with `start`
    /// (the querying thing's own sector as it records it, without a containment test) and taking, sector by sector
    /// in portal order, each portal target not yet collected for which the centre lies on the sector's own side of
    /// the portal plane at a distance d with 0 ≤ d < R (the plane is unbounded).
    pub fn sphere_sectors(&self, start: u32, centre: [f32; 3], radius: f32) -> Vec<u32> {
        let c = centre.map(f64::from);
        let r = f64::from(radius);
        let mut list = vec![start];
        let mut i = 0;
        while i < list.len() {
            let s = list[i];
            i += 1;
            let Some(sec) = self.nav.sectors.get(s as usize) else {
                continue;
            };
            for p in &sec.portals {
                let Some(t) = p.target else {
                    continue;
                };
                let d = p.distance(c);
                if (0.0..r).contains(&d) && !list.contains(&t) {
                    list.push(t);
                }
            }
        }
        list
    }
}

/// §5.6 item 2: whether a thing's collision shape, placed at `pos`, meets the sphere of radius `radius` around
/// `centre` (the sphere tests of `movement` §4.1, inclusive). Shape 0 never meets it; a box is tested along its own
/// axes.
pub fn sphere_meets(shape: Shape, pos: [f32; 3], centre: [f32; 3], radius: f32) -> bool {
    let p = pos.map(f64::from);
    let body = match shape {
        Shape::None => return false,
        Shape::Sphere { radius } => Body::sphere(p, f64::from(radius)),
        Shape::Cylinder { radius, height } => {
            Body::cylinder(p, f64::from(radius), f64::from(height))
        }
        Shape::Box {
            min,
            max,
            axes,
            radius,
        } => Body {
            shape: crate::sim::walk::stub::ShapeKind::Box,
            bbox: Some((min.map(f64::from), max.map(f64::from))),
            axes: axes.map(|a| a.map(f64::from)),
            ..Body::sphere(p, f64::from(radius))
        },
    };
    overlap(
        &Body::sphere(centre.map(f64::from), f64::from(radius)),
        &body,
    )
    .is_some()
}
