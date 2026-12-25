//! The camera's collision queries against the level: the sphere sweep of
//! the follow camera with its prop and region tests, and the one-sided line test of the shot camera with the
//! collision-tree candidate selection.
//!
//! A query has a start point o, a direction d used **as given** (the follow camera's −f is not normalised, §5.1), a
//! length L and, for the sweep, a radius r. All arithmetic is `f64` (movement §12).

use vtm_formats::world::nil;

use super::super::path::level::{Plane, Polygon, Portal};
use super::super::walk::stub::{ShapeKind, Vec3, add, dot, scale, sub};
use super::Body;

/// |s| at or below this counts as 0 (portal planes and the line test, §5.1, §5.3).
pub const ON_PLANE: f64 = 0.00001;
/// The margin of the collision-tree descent.
pub const TREE_MARGIN: f64 = 0.1;
/// Sector flag bit 0: the sector has collision data (`nil` §6.1).
pub const SECTOR_COLLISION: u32 = 0x1;
/// Group flag 0x4: the group's surfaces are never hit.
pub const GROUP_NEVER_HIT: u32 = 0x4;
/// Group flag 0x1000: the group's surfaces are walkable (`nil` §6.5.1).
pub const GROUP_WALKABLE: u32 = 0x1000;

/// A surface of a sector with what the queries need.
#[derive(Clone, Debug)]
pub struct Surface {
    pub poly: Polygon,
    /// Plane index in the sector's planes.
    pub plane: u16,
    /// The group owning the surface.
    pub group: u32,
    /// The group has flag 0x4.
    pub never_hit: bool,
}

/// A node of a sector's collision tree (`nil` §6.3).
#[derive(Clone, Copy, Debug)]
pub struct TreeNode {
    pub plane: u16,
    pub leaf: bool,
    pub solid: bool,
    pub front: u16,
    pub back: u16,
}

/// One sector of the collision view.
#[derive(Clone, Debug)]
pub struct Sector {
    /// Sector flag bit 0.
    pub collision: bool,
    pub hull: Vec<Plane>,
    pub portals: Vec<Portal>,
    pub planes: Vec<Plane>,
    pub tree: Vec<TreeNode>,
    pub surfaces: Vec<Surface>,
}

/// The collision view of a level.
#[derive(Clone, Debug)]
pub struct GeoLevel {
    pub sectors: Vec<Sector>,
}

/// What a query hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitKind {
    /// A level surface: sector, group and surface index within the sector.
    Surface {
        sector: u32,
        group: u32,
        surface: u32,
    },
    /// A prop (the caller's index in [`Obstacles::props`]).
    Prop(usize),
    /// A region volume (the caller's index in [`Obstacles::regions`]).
    Region(usize),
}

/// The nearest hit of a query: its distance in [0, L] and what was hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub distance: f64,
    pub kind: HitKind,
}

/// A prop the follow camera's sweep tests: the caller lists only props (`THING_TYPE_PROP`) without
/// `THING_FLAG_DISABLECOLLIDE`.
#[derive(Clone, Copy, Debug)]
pub struct Prop {
    /// The prop's sector (it is tested when the sweep walks that sector).
    pub sector: Option<u32>,
    pub body: Body,
    /// `THING_FLAG_CAMERABLOCK`: only then does a hit stop the camera.
    pub camera_block: bool,
}

/// A region volume the follow camera's sweep tests: a region with `REGION_CAMERACLIP` and an inline hull
/// mesh. The volume is the set of points behind every hull plane (n·p − d < 0) in the region's own frame.
#[derive(Clone, Debug)]
pub struct Region {
    /// The sectors that list the region (`nsd` §5.5).
    pub sectors: Vec<u32>,
    pub pos: Vec3,
    /// The region's own axes (rows of its rotation): local coordinate k of p is (p − pos)·axes[k].
    pub axes: [Vec3; 3],
    pub hull: Vec<Plane>,
}

/// The things and regions of the follow camera's sweep.
#[derive(Clone, Debug, Default)]
pub struct Obstacles {
    pub props: Vec<Prop>,
    pub regions: Vec<Region>,
}

fn v3(a: [f32; 3]) -> Vec3 {
    [f64::from(a[0]), f64::from(a[1]), f64::from(a[2])]
}

fn plane(p: &nil::Plane) -> Plane {
    Plane {
        normal: v3(p.normal),
        d: f64::from(p.d),
    }
}

fn plane_distance(p: &Plane, x: Vec3) -> f64 {
    dot(p.normal, x) - p.d
}

impl GeoLevel {
    /// Builds the view from a parsed level.
    pub fn new(level: &nil::Level) -> GeoLevel {
        let sectors = level
            .sectors
            .iter()
            .map(|s| {
                let planes: Vec<Plane> = s.planes.iter().map(plane).collect();
                let mut group_of = Vec::with_capacity(s.surfaces.len());
                for (gi, g) in s.groups.iter().enumerate() {
                    group_of.extend(std::iter::repeat_n(
                        (gi as u32, g.flags),
                        usize::from(g.surface_count),
                    ));
                }
                let mut first = 0usize;
                let surfaces = s
                    .surfaces
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        let k = usize::from(f.vertex_count);
                        let verts = s
                            .surface_vertices
                            .get(first..first + k)
                            .unwrap_or_default()
                            .iter()
                            .map(|sv| {
                                s.vertices
                                    .get(usize::from(sv.vertex))
                                    .copied()
                                    .map(v3)
                                    .unwrap_or_default()
                            })
                            .collect();
                        first += k;
                        let pl = planes.get(usize::from(f.plane)).copied().unwrap_or(Plane {
                            normal: [0.0; 3],
                            d: 0.0,
                        });
                        let (group, flags) = group_of.get(i).copied().unwrap_or((0, 0));
                        Surface {
                            // The surface is walkable when its group has flag 0x1000 (`nil` §6.5.1; the ground
                            // pick of a click, movement §5.6 rev 5).
                            poly: Polygon::new(
                                pl.normal,
                                pl.d,
                                verts,
                                flags & GROUP_WALKABLE != 0,
                                None,
                            ),
                            plane: f.plane,
                            group,
                            never_hit: flags & GROUP_NEVER_HIT != 0,
                        }
                    })
                    .collect();
                Sector {
                    collision: s.flags & SECTOR_COLLISION != 0,
                    hull: s.hull_planes.iter().map(plane).collect(),
                    portals: s
                        .portals
                        .iter()
                        .map(|p| Portal {
                            target: u32::try_from(p.target).ok(),
                            corners: p.corners.map(v3),
                            normal: v3(p.normal),
                        })
                        .collect(),
                    planes,
                    tree: s
                        .tree
                        .iter()
                        .map(|n| TreeNode {
                            plane: n.plane,
                            leaf: n.flags & 1 != 0,
                            solid: n.flags & 2 != 0,
                            front: n.front,
                            back: n.back,
                        })
                        .collect(),
                    surfaces,
                }
            })
            .collect();
        GeoLevel { sectors }
    }

    /// Movement §9.1: p is inside sector s when n·p − d ≥ 0 for every hull plane.
    pub fn sector_contains(&self, s: u32, p: Vec3) -> bool {
        self.sectors
            .get(s as usize)
            .is_some_and(|sec| sec.hull.iter().all(|h| plane_distance(h, p) >= 0.0))
    }

    /// §5.1 start sector: the hint when o lies in its hull, otherwise the first sector in `.nil` order whose hull
    /// contains o, otherwise the hint.
    pub fn start_sector(&self, hint: Option<u32>, o: Vec3) -> Option<u32> {
        if let Some(h) = hint
            && self.sector_contains(h, o)
        {
            return Some(h);
        }
        (0..self.sectors.len() as u32)
            .find(|&s| self.sector_contains(s, o))
            .or(hint)
            .filter(|&s| (s as usize) < self.sectors.len())
    }

    /// §5.1 sector walk: the sectors a query tests, in walk order (depth first through the portals that the query
    /// reaches from their front side within `reach`).
    pub fn walk(&self, start: u32, o: Vec3, d: Vec3, reach: f64) -> Vec<u32> {
        let mut tested = vec![false; self.sectors.len()];
        let mut order = Vec::new();
        self.walk_from(start, o, d, reach, &mut tested, &mut order);
        order
    }

    fn walk_from(
        &self,
        s: u32,
        o: Vec3,
        d: Vec3,
        reach: f64,
        tested: &mut [bool],
        order: &mut Vec<u32>,
    ) {
        let Some(sec) = self.sectors.get(s as usize) else {
            return;
        };
        tested[s as usize] = true;
        order.push(s);
        for p in &sec.portals {
            let Some(t) = p.target else { continue };
            if tested.get(t as usize).is_none_or(|&done| done) {
                continue;
            }
            if portal_reached(p, o, d, reach) {
                self.walk_from(t, o, d, reach, tested, order);
            }
        }
    }

    /// §5.1 hull clip: the parameter interval [t₀, t₁] of the segment o … o + L·d on the inner side of every hull
    /// plane of sector s; `None` when that part is empty.
    pub fn clip_to_hull(&self, s: u32, o: Vec3, d: Vec3, length: f64) -> Option<(f64, f64)> {
        clip_inside(&self.sectors.get(s as usize)?.hull, o, d, length)
    }

    /// The follow camera's sweep: the nearest hit that stops the camera of a sphere of radius r
    /// moved from o along d over L, starting in the sector of §5.1 from `hint`.
    pub fn sweep(
        &self,
        hint: Option<u32>,
        o: Vec3,
        d: Vec3,
        length: f64,
        r: f64,
        obstacles: &Obstacles,
    ) -> Option<Hit> {
        let start = self.start_sector(hint, o)?;
        let mut best: Option<Hit> = None;
        let mut take = |h: Hit| {
            if best.is_none_or(|b| h.distance < b.distance) {
                best = Some(h);
            }
        };
        for s in self.walk(start, o, d, length + r) {
            for (i, p) in obstacles.props.iter().enumerate() {
                if p.sector != Some(s) || !p.camera_block {
                    continue;
                }
                if let Some(t) = ray_body(&p.body, o, d, length) {
                    take(Hit {
                        distance: t,
                        kind: HitKind::Prop(i),
                    });
                }
            }
            let sec = &self.sectors[s as usize];
            if sec.collision
                && let Some((t0, t1)) = self.clip_to_hull(s, o, d, length)
            {
                let s0 = add(o, scale(d, t0));
                let e = add(o, scale(d, t1));
                for (k, f) in sec.surfaces.iter().enumerate() {
                    if f.never_hit {
                        continue;
                    }
                    if let Some(t) = sweep_surface(&f.poly, s0, e, o, d, length, r) {
                        take(Hit {
                            distance: t,
                            kind: HitKind::Surface {
                                sector: s,
                                group: f.group,
                                surface: k as u32,
                            },
                        });
                    }
                }
            }
            for (i, g) in obstacles.regions.iter().enumerate() {
                if !g.sectors.contains(&s) {
                    continue;
                }
                if let Some(t) = ray_region(g, o, d, length) {
                    take(Hit {
                        distance: t,
                        kind: HitKind::Region(i),
                    });
                }
            }
        }
        best
    }

    /// The shot camera's line test: the nearest surface hit from o along d over L, one-sided, among the
    /// candidates the collision tree selects; level surfaces only.
    pub fn line_test(&self, hint: Option<u32>, o: Vec3, d: Vec3, length: f64) -> Option<Hit> {
        let start = self.start_sector(hint, o)?;
        self.line_test_from(start, o, d, length)
    }

    /// [`GeoLevel::line_test`] started in the sector `start` as it is given, without the start-sector search (the
    /// world rollover's surface test and the ground pick start in the world camera's sector, `hud` rev 22
    /// §13.1 point 2, `movement` §5.6); o need not lie in that sector's hull.
    pub fn line_test_from(&self, start: u32, o: Vec3, d: Vec3, length: f64) -> Option<Hit> {
        if start as usize >= self.sectors.len() {
            return None;
        }
        self.line_test_in(self.walk(start, o, d, length), o, d, length, |_, _| true)
    }

    /// The tactical pointer can pass through removed foreground pixels.
    /// This does not change the collision tests for movement or projectiles.
    pub fn line_test_in(
        &self,
        visible: impl IntoIterator<Item = u32>,
        o: Vec3,
        d: Vec3,
        length: f64,
        accept: impl Fn(f64, Vec3) -> bool,
    ) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        for s in visible {
            let Some(sec) = self.sectors.get(s as usize) else {
                continue;
            };
            if !sec.collision {
                continue;
            }
            let Some((t0, t1)) = self.clip_to_hull(s, o, d, length) else {
                continue;
            };
            let a = add(o, scale(d, t0));
            let b = add(o, scale(d, t1));
            let selected = selected_planes(sec, a, b);
            for (k, f) in sec.surfaces.iter().enumerate() {
                if f.never_hit || !selected.get(usize::from(f.plane)).copied().unwrap_or(false) {
                    continue;
                }
                if let Some(t) = line_surface(&f.poly, o, d, length)
                    && best.is_none_or(|h| t < h.distance)
                    && accept(t, f.poly.normal)
                {
                    best = Some(Hit {
                        distance: t,
                        kind: HitKind::Surface {
                            sector: s,
                            group: f.group,
                            surface: k as u32,
                        },
                    });
                }
            }
        }
        best
    }
}

impl GeoLevel {
    /// The line-of-sight ray of the twinkles and halos: a ray without thickness from
    /// o along the unit d over `length`, starting in the sector `start` as it is given (no start-sector search),
    /// walking sectors and testing level surfaces as [`GeoLevel::line_test`] does; `blocked_in(s)` tests the things
    /// of every sector s the walk reaches. Clear when there is no hit at all.
    pub fn sight_clear(
        &self,
        start: u32,
        o: Vec3,
        d: Vec3,
        length: f64,
        blocked_in: &mut dyn FnMut(u32) -> bool,
    ) -> bool {
        if start as usize >= self.sectors.len() {
            return true;
        }
        for s in self.walk(start, o, d, length) {
            if blocked_in(s) {
                return false;
            }
            let sec = &self.sectors[s as usize];
            if !sec.collision {
                continue;
            }
            let Some((t0, t1)) = self.clip_to_hull(s, o, d, length) else {
                continue;
            };
            let a = add(o, scale(d, t0));
            let b = add(o, scale(d, t1));
            let selected = selected_planes(sec, a, b);
            for f in &sec.surfaces {
                if f.never_hit || !selected.get(usize::from(f.plane)).copied().unwrap_or(false) {
                    continue;
                }
                if line_surface(&f.poly, o, d, length).is_some() {
                    return false;
                }
            }
        }
        true
    }
}

/// Single-precision adapters for the camera, whose poses are singles.
impl GeoLevel {
    /// The follow camera's sweep from `from` along `dir` (−f as built) over `length` with `radius`; the distance of
    /// the nearest hit that stops the camera.
    pub fn follow_sweep_f32(
        &self,
        hint: Option<u32>,
        from: [f32; 3],
        dir: [f32; 3],
        length: f32,
        radius: f32,
        obstacles: &Obstacles,
    ) -> Option<f32> {
        self.sweep(
            hint,
            from.map(f64::from),
            dir.map(f64::from),
            f64::from(length),
            f64::from(radius),
            obstacles,
        )
        .map(|h| h.distance as f32)
    }

    /// The shot camera's line test from `from` along the unit `dir` over `length`; the distance of the first hit.
    pub fn shot_line_f32(
        &self,
        hint: Option<u32>,
        from: [f32; 3],
        dir: [f32; 3],
        length: f32,
    ) -> Option<f32> {
        self.line_test(
            hint,
            from.map(f64::from),
            dir.map(f64::from),
            f64::from(length),
        )
        .map(|h| h.distance as f32)
    }
}

/// §5.1: whether a query from o along d reaches the portal plane from its front side within `reach`.
fn portal_reached(p: &Portal, o: Vec3, d: Vec3, reach: f64) -> bool {
    let mut s = dot(p.normal, sub(o, p.corners[0]));
    if s.abs() <= ON_PLANE {
        s = 0.0;
    }
    let toward = -dot(p.normal, d);
    if s < 0.0 || s > reach || toward <= 0.0 {
        return false;
    }
    s == 0.0 || toward * reach >= s
}

/// The parameter interval of o … o + L·d on the inner side (n·p − d ≥ 0) of every plane; `None` when empty.
fn clip_inside(planes: &[Plane], o: Vec3, d: Vec3, length: f64) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (0.0f64, length);
    for h in planes {
        let a = plane_distance(h, o);
        let b = dot(h.normal, d);
        if b == 0.0 {
            if a < 0.0 {
                return None;
            }
        } else {
            let t = -a / b;
            if b > 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
        if t0 > t1 {
            return None;
        }
    }
    Some((t0, t1))
}

/// §5.3 candidate selection: the planes of the straddling nodes below which the segment a … b reaches a solid leaf,
/// with their partners (2k, 2k + 1).
pub fn selected_planes(sec: &Sector, a: Vec3, b: Vec3) -> Vec<bool> {
    let mut sel = vec![false; sec.planes.len()];
    if !sec.tree.is_empty() {
        descend(sec, 0, a, b, &mut sel, 0);
    }
    sel
}

/// Returns whether the segment reaches a solid leaf below `node`.
fn descend(sec: &Sector, node: usize, a: Vec3, b: Vec3, sel: &mut [bool], depth: usize) -> bool {
    let Some(n) = sec.tree.get(node) else {
        return false;
    };
    if n.leaf {
        return n.solid;
    }
    let Some(pl) = sec.planes.get(usize::from(n.plane)) else {
        return false;
    };
    // Children have higher indices than their node (`nil` §6.3); the depth bound only guards malformed data.
    if depth > sec.tree.len() {
        return false;
    }
    let (da, db) = (plane_distance(pl, a), plane_distance(pl, b));
    let back = !(da >= TREE_MARGIN && db >= TREE_MARGIN);
    let front = !(da < -TREE_MARGIN && db < -TREE_MARGIN);
    let mut solid = false;
    if front {
        solid |= descend(sec, usize::from(n.front), a, b, sel, depth + 1);
    }
    if back {
        solid |= descend(sec, usize::from(n.back), a, b, sel, depth + 1);
    }
    if front && back && solid {
        let k = usize::from(n.plane);
        for i in [k, k ^ 1] {
            if let Some(x) = sel.get_mut(i) {
                *x = true;
            }
        }
    }
    solid
}

/// §9.3 polygon test widened by r: for an edge with a negative cross product the point still passes when its
/// signed distance from the edge line, in the projected plane with the edge vector normalised, is at least −r.
pub fn contains_widened(poly: &Polygon, p: Vec3, r: f64) -> bool {
    let (u, v) = poly.axes();
    let n = poly.verts.len();
    if n < 3 {
        return false;
    }
    (0..n).all(|i| {
        let a = poly.verts[i];
        let b = poly.verts[(i + 1) % n];
        let (eu, ev) = (b[u] - a[u], b[v] - a[v]);
        let c = (p[u] - a[u]) * ev - (p[v] - a[v]) * eu;
        if c >= 0.0 {
            return true;
        }
        let l = (eu * eu + ev * ev).sqrt();
        l > 0.0 && c / l >= -r
    })
}

/// §5.2: the sphere of radius r moving from s₀ to e (the clipped segment) against one surface; the hit distance
/// (contact − o)·d limited to [0, L].
pub fn sweep_surface(
    poly: &Polygon,
    s0: Vec3,
    e: Vec3,
    o: Vec3,
    d: Vec3,
    length: f64,
    r: f64,
) -> Option<f64> {
    let a = poly.distance(s0);
    let b = poly.distance(e);
    if b > a || a < -r {
        return None;
    }
    let contact = if a < r {
        s0
    } else if a - r > 0.0 && b - r < 0.0 {
        add(s0, scale(sub(e, s0), (a - r) / (a - b)))
    } else {
        return None;
    };
    if !contains_widened(poly, contact, r) {
        return None;
    }
    Some(dot(sub(contact, o), d).clamp(0.0, length))
}

/// §5.3: the one-sided line test of one surface (no candidate selection). The zero direction (a segment of length 0,
/// the shot camera's when its eye equals its look point) heads into no plane (−n·d = 0) and hits nothing
/// (`collision_primitives.tsv` l4).
pub fn line_surface(poly: &Polygon, o: Vec3, d: Vec3, length: f64) -> Option<f64> {
    let mut s = poly.distance(o);
    if s.abs() <= ON_PLANE {
        s = 0.0;
    }
    let toward = -dot(poly.normal, d);
    if s < 0.0 || s > length || toward <= 0.0 {
        return None;
    }
    let t = if s > 0.0 {
        if toward * length < s {
            return None;
        }
        s / toward
    } else {
        0.0
    };
    poly.contains(add(o, scale(d, t))).then_some(t)
}

/// §5.4: a ray without thickness against a thing's collision shape (sphere, vertical cylinder or box).
pub fn ray_body(b: &Body, o: Vec3, d: Vec3, length: f64) -> Option<f64> {
    match b.shape {
        ShapeKind::Sphere => ray_sphere(b.pos, b.radius, o, d, length),
        ShapeKind::Cylinder => ray_cylinder(b.pos, b.radius, b.height, o, d, length),
        ShapeKind::Box => {
            let (lo, hi) = b.bbox?;
            ray_box(b.pos, &b.axes, lo, hi, o, d, length)
        }
        ShapeKind::None => None,
    }
}

/// §5.4 sphere: with c = (centre − o)·d, no hit when c < 0 or c > L + ρ or δ ≥ ρ, where δ = |centre − (o + c·d)| is
/// the distance of the centre from the ray point at parameter c, both with d **as given** (for a unit d the ray's
/// nearest approach; for a d that is not unit length it differs from it, `collision_primitives.tsv` t11, t12);
/// otherwise the entry distance c − √(ρ² − δ²), 0 when negative and also 0 when beyond L (quirk). A query of length
/// 0 hits at 0 exactly when o lies inside the sphere.
pub fn ray_sphere(centre: Vec3, rho: f64, o: Vec3, d: Vec3, length: f64) -> Option<f64> {
    let v = sub(centre, o);
    if length == 0.0 {
        return (dot(v, v).sqrt() < rho).then_some(0.0);
    }
    let c = dot(v, d);
    if c < 0.0 || c > length + rho {
        return None;
    }
    let off = sub(centre, add(o, scale(d, c)));
    let delta2 = dot(off, off);
    if delta2.sqrt() >= rho {
        return None;
    }
    let t = c - (rho * rho - delta2).sqrt();
    Some(if t < 0.0 || t > length { 0.0 } else { t })
}

/// §5.4 vertical cylinder (base, radius ρ, height h): the approximation of the spec, exact for a ray through the
/// axis. When v·d_h = 0 there is no hit: a ray heading at right angles to the horizontal direction towards the axis,
/// a vertical ray (d_h = 0) and a ray starting on the axis (v = 0) all miss, even through the cylinder
/// (`collision_primitives.tsv` t13–t15).
pub fn ray_cylinder(base: Vec3, rho: f64, h: f64, o: Vec3, d: Vec3, length: f64) -> Option<f64> {
    let (bottom, top, start_z, climb) = (base[2], base[2] + h, o[2], d[2]);
    let (t0, t1) = if climb == 0.0 {
        if start_z < bottom || start_z > top {
            return None;
        }
        (0.0, length)
    } else {
        // The parameters at the base and the top heights, in increasing order.
        let at_base = (bottom - start_z) / climb;
        let at_top = (top - start_z) / climb;
        let (enter, leave) = if at_base <= at_top {
            (at_base, at_top)
        } else {
            (at_top, at_base)
        };
        // Both before the start, or both beyond the length: the ray never is inside the height range.
        if leave < 0.0 || enter > length {
            return None;
        }
        let limit = |t: f64| t.clamp(0.0, length);
        (limit(enter), limit(leave))
    };
    let v = [base[0] - o[0], base[1] - o[1]];
    let vd = v[0] * d[0] + v[1] * d[1];
    if vd == 0.0 {
        return None;
    }
    let f = (v[0] * v[0] + v[1] * v[1]) / vd;
    if f < 0.0 || f > length + rho {
        return None;
    }
    let f = f.clamp(t0, t1);
    let p = add(o, scale(d, f));
    let delta = ((p[0] - base[0]).powi(2) + (p[1] - base[1]).powi(2)).sqrt();
    if delta >= rho {
        return None;
    }
    Some((f - (rho - delta)).clamp(0.0, length))
}

/// §5.4 box: the segment o … o + L·d clipped against the three slabs of the box [lo, hi] in the thing's own axes;
/// the distance (s₀ − o)·d of the clipped start (0 when o is inside).
pub fn ray_box(
    pos: Vec3,
    axes: &[Vec3; 3],
    lo: Vec3,
    hi: Vec3,
    o: Vec3,
    d: Vec3,
    length: f64,
) -> Option<f64> {
    let (mut t0, mut t1) = (0.0f64, length);
    for k in 0..3 {
        let p0 = dot(sub(o, pos), axes[k]);
        let dp = dot(d, axes[k]);
        if dp == 0.0 {
            if p0 < lo[k] || p0 > hi[k] {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo[k] - p0) / dp, (hi[k] - p0) / dp);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return None;
        }
    }
    Some(dot(scale(d, t0), d))
}

/// §5.4 region volume: the segment brought into the region's frame and clipped against each hull plane in turn (no
/// hit when both ends are in front of one plane); the distance (s₀ − o)·d of the clipped start in that frame (0 when
/// o is inside).
pub fn ray_region(g: &Region, o: Vec3, d: Vec3, length: f64) -> Option<f64> {
    let local = |p: Vec3| {
        let q = sub(p, g.pos);
        [dot(q, g.axes[0]), dot(q, g.axes[1]), dot(q, g.axes[2])]
    };
    let ol = local(o);
    let dl = [dot(d, g.axes[0]), dot(d, g.axes[1]), dot(d, g.axes[2])];
    let (mut t0, mut t1) = (0.0f64, length);
    for h in &g.hull {
        let f0 = plane_distance(h, add(ol, scale(dl, t0)));
        let f1 = plane_distance(h, add(ol, scale(dl, t1)));
        if f0 >= 0.0 && f1 >= 0.0 {
            return None;
        }
        if f0 >= 0.0 {
            t0 += (t1 - t0) * f0 / (f0 - f1);
        } else if f1 >= 0.0 {
            t1 = t0 + (t1 - t0) * f0 / (f0 - f1);
        }
    }
    Some(dot(scale(dl, t0), dl))
}
