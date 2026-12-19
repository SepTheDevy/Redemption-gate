//! The level geometry movement needs: sector
//! hulls and portals, polygons with their planes, walkable flag and path node, the polygon test, standing polygons and
//! the walkable polygon at a destination.
//!
//! Built once from a parsed [`nil::Level`]; all arithmetic in `f64` (movement §12).

use vtm_formats::world::nil;

use super::super::walk::stub::{Vec3, add, dot, len, scale, sub};

/// A polygon of the level: (sector index, surface index within the sector).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PolyRef {
    pub sector: u32,
    pub surface: u32,
}

/// One surface (`nil` §6.6) with its plane and vertex positions.
#[derive(Clone, Debug)]
pub struct Polygon {
    pub normal: Vec3,
    pub d: f64,
    pub verts: Vec<Vec3>,
    /// Group flag 0x1000 (`nil` §6.5.1).
    pub walkable: bool,
    /// Path node (region) of the polygon; `None` for −1.
    pub region: Option<u32>,
    /// The two coordinate axes of the projection of movement §9.3.
    axes: (usize, usize),
}

impl Polygon {
    pub fn new(
        normal: Vec3,
        d: f64,
        verts: Vec<Vec3>,
        walkable: bool,
        region: Option<u32>,
    ) -> Polygon {
        let axes = projection_axes(normal);
        Polygon {
            normal,
            d,
            verts,
            walkable,
            region,
            axes,
        }
    }

    /// Movement §9.3: the point projected on the polygon's coordinate plane lies on the inner side of every edge,
    /// the closing edge included; points on an edge are inside. With (u, v) the axis pair of §9.3, edge a→b and
    /// w = p − a, the inner side is w_u·e_v − w_v·e_u ≥ 0 (the cross product w × e: the order the shipped data needs,
    /// counter-clockwise polygons seen from their normal; see the batch report).
    pub fn contains(&self, p: Vec3) -> bool {
        let (u, v) = self.axes;
        let n = self.verts.len();
        if n < 3 {
            return false;
        }
        (0..n).all(|i| {
            let a = self.verts[i];
            let b = self.verts[(i + 1) % n];
            (p[u] - a[u]) * (b[v] - a[v]) - (p[v] - a[v]) * (b[u] - a[u]) >= 0.0
        })
    }

    /// The two coordinate axes (u, v) of the projection of movement §9.3.
    pub fn axes(&self) -> (usize, usize) {
        self.axes
    }

    /// The height of the polygon's plane at (x, y); `None` for a vertical plane.
    pub fn plane_z(&self, x: f64, y: f64) -> Option<f64> {
        let nz = self.normal[2];
        if nz == 0.0 {
            return None;
        }
        Some((self.d - self.normal[0] * x - self.normal[1] * y) / nz)
    }

    /// Signed distance `n·p − d`.
    pub fn distance(&self, p: Vec3) -> f64 {
        dot(self.normal, p) - self.d
    }
}

/// The two coordinate axes (u, v) of the projection of movement §9.3 for a polygon of unit normal `normal`: the axis
/// of the largest absolute normal component dropped (ties: z over y over x), the remaining two in the order (z, y),
/// (x, z), (y, x) for dropped x, y, z, swapped when that normal component is ≤ 0.
pub fn projection_axes(normal: Vec3) -> (usize, usize) {
    let a = [normal[0].abs(), normal[1].abs(), normal[2].abs()];
    let dropped = if a[2] >= a[1] && a[2] >= a[0] {
        2
    } else if a[1] >= a[0] {
        1
    } else {
        0
    };
    let (u, v) = match dropped {
        0 => (2, 1),
        1 => (0, 2),
        _ => (1, 0),
    };
    if normal[dropped] <= 0.0 {
        (v, u)
    } else {
        (u, v)
    }
}

/// A plane `n·p − d` (hull planes).
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f64,
}

/// A portal (`nil` §6.7): normal into the owning sector, corners, target sector.
#[derive(Clone, Debug)]
pub struct Portal {
    pub target: Option<u32>,
    pub corners: [Vec3; 4],
    pub normal: Vec3,
}

impl Portal {
    /// Distance of p along the portal normal from the portal plane (positive on the owning sector's side).
    pub fn distance(&self, p: Vec3) -> f64 {
        dot(self.normal, sub(p, self.corners[0]))
    }

    /// Whether the segment a→b passes through the portal quad.
    fn crossed_by(&self, a: Vec3, b: Vec3) -> bool {
        let da = self.distance(a);
        let db = self.distance(b);
        if (da > 0.0 && db > 0.0) || (da < 0.0 && db < 0.0) || da == db {
            return false;
        }
        let t = da / (da - db);
        let p = add(a, scale(sub(b, a), t));
        let quad = Polygon::new(
            self.normal,
            dot(self.normal, self.corners[0]),
            self.corners.to_vec(),
            false,
            None,
        );
        let flipped = Polygon::new(
            scale(self.normal, -1.0),
            -dot(self.normal, self.corners[0]),
            self.corners.to_vec(),
            false,
            None,
        );
        quad.contains(p) || flipped.contains(p)
    }
}

/// One sector: hull, portals, polygons, and the indices of its walkable polygons.
#[derive(Clone, Debug)]
pub struct Sector {
    pub hull: Vec<Plane>,
    pub portals: Vec<Portal>,
    pub polygons: Vec<Polygon>,
    pub walkable: Vec<u32>,
}

/// A path link (`nil` §7).
#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub flags: u16,
    pub target: u32,
    pub length: f64,
    pub dir: Vec3,
    pub start: Vec3,
}

/// Link flags (`nil` §7, movement §6.2).
pub const LINK_ENTER_OFFSET: u16 = 0x1;
pub const LINK_LEAVE_OFFSET: u16 = 0x2;
pub const LINK_NO_ACTORS: u16 = 0x4;
pub const LINK_BLOCKED_NODE: u16 = 0x8;

/// A region (path node, `nil` §7): links and boundary lines `(nx, ny, c)`.
#[derive(Clone, Debug)]
pub struct Region {
    pub links: Vec<Link>,
    pub lines: Vec<[f64; 3]>,
    /// The region owns a link with flag 0x8 ("blocked node", movement §6.2).
    pub blocked: bool,
}

/// How the ray of movement §9.2 is lengthened for the thing's collision shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RayShape {
    /// Cylinder, none: 140.
    Plain,
    /// Sphere: 140 + radius.
    Sphere(f64),
    /// Box: 140 − the box bottom (the model box's lowest z in the thing's axes).
    Box(f64),
}

impl RayShape {
    pub fn length(self) -> f64 {
        match self {
            RayShape::Plain => 140.0,
            RayShape::Sphere(r) => 140.0 + r,
            RayShape::Box(bottom) => 140.0 - bottom,
        }
    }
}

/// Why no walkable polygon was found for a destination (movement §6.1, §6.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPolygon {
    /// The sector searched last is the standing polygon's own sector (or the destination is in no sector and the
    /// walker's sector is that sector).
    NotInOwnSector,
    /// The other sector has no walkable polygon below the destination.
    NoWalkableBelow,
}

/// The movement view of a level.
#[derive(Clone, Debug)]
pub struct NavLevel {
    pub sectors: Vec<Sector>,
    pub regions: Vec<Region>,
}

fn v3(a: [f32; 3]) -> Vec3 {
    [f64::from(a[0]), f64::from(a[1]), f64::from(a[2])]
}

/// Highest walkable polygon height accepted above a destination (movement §6.1).
pub const DEST_ABOVE: f64 = 128.0;
/// VERIFICATION Q140 (m8-follow23), named default: a destination already inside all the lines of its region needs no
/// border push and keeps its height (`movement` §3.1 rev 11 "the chase point, its height kept", §3.2 rev 12: the
/// three-dimensional leg to it); only a pushed destination takes the goal polygon's plane height.
pub const UNPUSHED_DESTINATION_KEEPS_HEIGHT: bool = true;
/// `movement` rev 30 §3.1 (V82), OFF SWITCH (m9-follow41b): the border push with the line's values as stored
/// (a push adds (R − v)·(nx, ny), no normalising). Built and unit-tested, but off: with it `m6/ai_party` and
/// `m6/ai_party_rand_probe20` get the original's t 480 destination and their first draw departure moves from t 525 to
/// t 539, yet three units of each golden get worse (`loaded`, `checkpoint/scn_ai_580` / `585`, probe20 `609` / `614`:
/// a blood spawn and `wilhemhead_impact.nad` of the fight after the new departure); VERIFICATION Q2155. Off: the
/// earlier push, exactly onto v = R (dividing by |n|²).
pub const BORDER_PUSH_STORED_LINE: bool = false;
/// Largest depth of a destination below the polygon's plane (movement §6.1).
pub const DEST_BELOW: f64 = 0.00001;

impl NavLevel {
    /// Builds the view from a parsed level.
    pub fn new(level: &nil::Level) -> NavLevel {
        let sectors = level
            .sectors
            .iter()
            .map(|s| {
                let hull = s
                    .hull_planes
                    .iter()
                    .map(|p| Plane {
                        normal: v3(p.normal),
                        d: f64::from(p.d),
                    })
                    .collect();
                let portals = s
                    .portals
                    .iter()
                    .map(|p| Portal {
                        target: u32::try_from(p.target).ok(),
                        corners: p.corners.map(v3),
                        normal: v3(p.normal),
                    })
                    .collect();
                // Group flags per surface (groups own consecutive surfaces, nil §6.5).
                let mut flags = Vec::with_capacity(s.surfaces.len());
                for g in &s.groups {
                    flags.extend(std::iter::repeat_n(g.flags, usize::from(g.surface_count)));
                }
                let mut polygons = Vec::with_capacity(s.surfaces.len());
                let mut walkable = Vec::new();
                let mut first = 0usize;
                for (i, f) in s.surfaces.iter().enumerate() {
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
                    let plane = s
                        .planes
                        .get(usize::from(f.plane))
                        .copied()
                        .unwrap_or_default();
                    let is_walkable = flags.get(i).is_some_and(|fl| fl & nil::GROUP_WALKABLE != 0);
                    if is_walkable {
                        walkable.push(i as u32);
                    }
                    polygons.push(Polygon::new(
                        v3(plane.normal),
                        f64::from(plane.d),
                        verts,
                        is_walkable,
                        u32::try_from(f.path_node).ok(),
                    ));
                }
                Sector {
                    hull,
                    portals,
                    polygons,
                    walkable,
                }
            })
            .collect();
        let regions = level
            .paths
            .nodes
            .iter()
            .map(|n| {
                let links: Vec<Link> = n
                    .links
                    .iter()
                    .filter_map(|l| {
                        Some(Link {
                            flags: l.flags,
                            target: u32::try_from(l.target).ok()?,
                            length: f64::from(l.length),
                            dir: v3(l.direction),
                            start: v3(l.start),
                        })
                    })
                    .collect();
                Region {
                    blocked: n.links.iter().any(|l| l.flags & LINK_BLOCKED_NODE != 0),
                    links,
                    lines: n
                        .planes
                        .iter()
                        .map(|p| [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])])
                        .collect(),
                }
            })
            .collect();
        NavLevel { sectors, regions }
    }

    pub fn polygon(&self, p: PolyRef) -> Option<&Polygon> {
        self.sectors
            .get(p.sector as usize)?
            .polygons
            .get(p.surface as usize)
    }

    /// Movement §9.1: p is inside sector s when n·p − d ≥ 0 for every hull plane.
    pub fn sector_contains(&self, s: u32, p: Vec3) -> bool {
        self.sectors
            .get(s as usize)
            .is_some_and(|sec| sec.hull.iter().all(|h| dot(h.normal, p) - h.d >= 0.0))
    }

    /// The first sector in level order that contains p.
    pub fn first_sector(&self, p: Vec3) -> Option<u32> {
        (0..self.sectors.len() as u32).find(|&s| self.sector_contains(s, p))
    }

    /// Every sector containing p, in level order.
    pub fn sectors_containing(&self, p: Vec3) -> Vec<u32> {
        (0..self.sectors.len() as u32)
            .filter(|&s| self.sector_contains(s, p))
            .collect()
    }

    /// Movement §9.1, the sector after a move: the current one when it contains p, else the first containing sector,
    /// else unchanged.
    pub fn update_sector(&self, current: Option<u32>, p: Vec3) -> Option<u32> {
        if let Some(c) = current
            && self.sector_contains(c, p)
        {
            return Some(c);
        }
        self.first_sector(p).or(current)
    }

    /// Movement §9.2: the standing polygon after a move. The old one is kept while p is inside it; otherwise the
    /// nearest walkable polygon hit by a vertical ray down from 50 units above p (length by shape), searched in the
    /// sector containing the ray start and the sectors the ray reaches; when none is hit the old one is kept.
    pub fn standing_polygon(
        &self,
        old: Option<PolyRef>,
        p: Vec3,
        sector: Option<u32>,
        ray: RayShape,
    ) -> Option<PolyRef> {
        if let Some(o) = old
            && self.polygon(o).is_some_and(|poly| poly.contains(p))
        {
            return old;
        }
        self.ray_floor(p, sector, ray).or(old)
    }

    /// The walkable polygon hit first by the ray of §9.2 from p, if any.
    pub fn ray_floor(&self, p: Vec3, sector: Option<u32>, ray: RayShape) -> Option<PolyRef> {
        self.segment_floor([p[0], p[1], p[2] + 50.0], ray.length(), sector)
            .map(|(r, _)| r)
    }

    /// The walkable polygon hit first by the vertical segment from `top` down `length` units (searched in the sector
    /// containing `top`, else the first one containing it, else `sector`, and the sectors the segment reaches through
    /// their portals), with the floor height there.
    pub fn segment_floor(
        &self,
        top: Vec3,
        length: f64,
        sector: Option<u32>,
    ) -> Option<(PolyRef, f64)> {
        let p = top;
        let bottom = [p[0], p[1], top[2] - length];
        // A sector index this level does not have (a damaged or foreign saved record) is no fallback.
        let known = sector.filter(|&s| (s as usize) < self.sectors.len());
        let start = match known {
            Some(s) if self.sector_contains(s, top) => Some(s),
            _ => self.first_sector(top).or(known),
        }?;
        let mut list = vec![start];
        let mut i = 0;
        while i < list.len() {
            let s = list[i];
            i += 1;
            for portal in &self.sectors[s as usize].portals {
                if let Some(t) = portal.target
                    && !list.contains(&t)
                    && portal.crossed_by(top, bottom)
                {
                    list.push(t);
                }
            }
        }
        let mut best: Option<(f64, PolyRef)> = None;
        for &s in &list {
            let sec = &self.sectors[s as usize];
            for &f in &sec.walkable {
                let poly = &sec.polygons[f as usize];
                let Some(z) = poly.plane_z(p[0], p[1]) else {
                    continue;
                };
                let t = top[2] - z;
                if !(0.0..=length).contains(&t) {
                    continue;
                }
                if !poly.contains([p[0], p[1], z]) {
                    continue;
                }
                if best.is_none_or(|(bt, _)| t < bt) {
                    best = Some((
                        t,
                        PolyRef {
                            sector: s,
                            surface: f,
                        },
                    ));
                }
            }
        }
        best.map(|(t, r)| (r, top[2] - t))
    }

    /// Movement §6.1 test of one walkable polygon: D lies at most 128 above its plane and not more than 0.00001
    /// below it (measured along the vertical), and the vertical through D meets the plane inside the polygon.
    fn polygon_below(&self, r: PolyRef, d: Vec3, extra: f64) -> bool {
        let Some(poly) = self.polygon(r) else {
            return false;
        };
        let Some(z) = poly.plane_z(d[0], d[1]) else {
            return false;
        };
        let h = d[2] - z;
        (-DEST_BELOW..=DEST_ABOVE + extra).contains(&h) && poly.contains([d[0], d[1], z])
    }

    fn walkable_below_in(&self, s: u32, d: Vec3) -> Option<PolyRef> {
        self.walkable_below_reach(s, d, 0.0)
    }

    fn walkable_below_reach(&self, s: u32, d: Vec3, extra: f64) -> Option<PolyRef> {
        self.sectors
            .get(s as usize)?
            .walkable
            .iter()
            .find_map(|&f| {
                let r = PolyRef {
                    sector: s,
                    surface: f,
                };
                self.polygon_below(r, d, extra).then_some(r)
            })
    }

    /// Movement §6.1: the goal polygon of a destination D for a walker standing on `standing` (in sector
    /// `walker_sector`). Searched: the standing polygon (inside test only), the walkable polygons of its sector, then
    /// those of the sector containing D (the walker's sector when D is in none) unless that is the standing polygon's
    /// sector. A walker without a standing polygon skips the first two searches.
    pub fn destination_polygon(
        &self,
        standing: Option<PolyRef>,
        walker_sector: Option<u32>,
        d: Vec3,
    ) -> Result<PolyRef, NoPolygon> {
        self.destination_polygon_reach(standing, walker_sector, d, 0.0)
    }

    /// [`Self::destination_polygon`] whose last step (the sector containing D) accepts a polygon up to 128 + `extra`
    /// below D (`movement` §3.1 rev 11: the destination search of an AI order with an extra reach e; §6.1 itself:
    /// e = 0).
    pub fn destination_polygon_reach(
        &self,
        standing: Option<PolyRef>,
        walker_sector: Option<u32>,
        d: Vec3,
        extra: f64,
    ) -> Result<PolyRef, NoPolygon> {
        if let Some(st) = standing {
            if self.polygon(st).is_some_and(|p| p.contains(d)) {
                return Ok(st);
            }
            if let Some(r) = self.walkable_below_in(st.sector, d) {
                return Ok(r);
            }
        }
        let Some(other) = self.first_sector(d).or(walker_sector) else {
            return Err(NoPolygon::NoWalkableBelow);
        };
        if standing.is_some_and(|st| st.sector == other) {
            return Err(NoPolygon::NotInOwnSector);
        }
        self.walkable_below_reach(other, d, extra)
            .ok_or(NoPolygon::NoWalkableBelow)
    }

    /// The region (path node) of a polygon.
    pub fn region_of(&self, p: Option<PolyRef>) -> Option<u32> {
        self.polygon(p?)?.region
    }

    /// Movement §3.1 (player and AI orders, every border push): a destination on a region's border is moved into the
    /// region: while it is more than 0.1 short of lying `radius` inside one of the region's boundary lines
    /// (v = x·nx + y·ny − c with the line (nx, ny, c) as stored, short when v − `radius` < −0.1), it is pushed along
    /// the normal of the first such line in the region's list, the lines rescanned from the first after each push;
    /// when it is inside all lines after at most three pushes it is kept with z on the goal polygon's plane, otherwise
    /// (a 4th push needed) the destination stays as given. A destination that needs no push is not on the border and
    /// keeps its height (`movement` §3.1 rev 11 "the chase point, its height kept", §3.2 rev 12: the leg to it is
    /// three-dimensional; VERIFICATION Q140). How far a push moves the point is [`BORDER_PUSH_STORED_LINE`]'s.
    pub fn push_into_region(&self, goal: PolyRef, d: Vec3, radius: f64) -> Vec3 {
        self.push_into_region_with(goal, d, radius, BORDER_PUSH_STORED_LINE)
    }

    /// [`Self::push_into_region`] with the push of rev 30 (`stored`: adds (`radius` − v)·(nx, ny), so on a line
    /// whose normal is shorter than 1 the point stays short by (`radius` − v)(1 − |n|²) and the next round may push
    /// again; a zero-length line pushes by nothing) or the earlier one (exactly onto v = `radius`, dividing by
    /// |n|²; a zero-length line gives the destination up at once).
    pub fn push_into_region_with(&self, goal: PolyRef, d: Vec3, radius: f64, stored: bool) -> Vec3 {
        let Some(region) = self.region_of(Some(goal)) else {
            return d;
        };
        let lines = &self.regions[region as usize].lines;
        let short = |p: Vec3| {
            lines.iter().find_map(|l| {
                let v = p[0] * l[0] + p[1] * l[1] - l[2];
                (v < radius - 0.1).then_some((*l, v))
            })
        };
        let mut p = d;
        if UNPUSHED_DESTINATION_KEEPS_HEIGHT && short(p).is_none() {
            return d;
        }
        for _ in 0..3 {
            let Some((l, v)) = short(p) else {
                break;
            };
            let k = if stored {
                radius - v
            } else {
                let nn = l[0] * l[0] + l[1] * l[1];
                if nn == 0.0 {
                    return d;
                }
                (radius - v) / nn
            };
            p[0] += k * l[0];
            p[1] += k * l[1];
        }
        if short(p).is_some() {
            return d;
        }
        if let Some(z) = self.polygon(goal).and_then(|poly| poly.plane_z(p[0], p[1])) {
            p[2] = z;
        }
        p
    }

    /// The first hit of the segment a→b with a polygon of the sectors containing a or b (physics, movement §8; D:
    /// the spec does not define the level test, open point 6): (fraction along the segment, polygon normal).
    pub fn segment_hit(&self, a: Vec3, b: Vec3, sector: Option<u32>) -> Option<(f64, Vec3)> {
        self.segment_contact(a, b, sector).map(|(t, n, _)| (t, n))
    }

    /// [`Self::segment_hit`] with the surface that was hit.
    pub fn segment_contact(
        &self,
        a: Vec3,
        b: Vec3,
        sector: Option<u32>,
    ) -> Option<(f64, Vec3, PolyRef)> {
        let mut list: Vec<u32> = sector.into_iter().collect();
        for s in self
            .sectors_containing(a)
            .into_iter()
            .chain(self.sectors_containing(b))
        {
            if !list.contains(&s) {
                list.push(s);
            }
        }
        let seg = sub(b, a);
        if len(seg) == 0.0 {
            return None;
        }
        let mut best: Option<(f64, Vec3, PolyRef)> = None;
        for s in list {
            for (k, poly) in self.sectors[s as usize].polygons.iter().enumerate() {
                let da = poly.distance(a);
                let db = poly.distance(b);
                // Only surfaces faced from the front and crossed from the front side.
                if !(da >= 0.0 && db < 0.0) {
                    continue;
                }
                let t = da / (da - db);
                let p = add(a, scale(seg, t));
                if poly.contains(p) && best.is_none_or(|(bt, _, _)| t < bt) {
                    let at = PolyRef {
                        sector: s,
                        surface: k as u32,
                    };
                    best = Some((t, poly.normal, at));
                }
            }
        }
        best
    }
}
