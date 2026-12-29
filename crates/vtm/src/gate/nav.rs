//! Routes and the automap share the original NIL walkable polygons. Every segment
//! between portals stays on one convex face, including stacked tunnels and steps.
use super::{Pos, distance};
use std::collections::BinaryHeap;
use vtm_formats::world::nil::Level;

#[derive(Default)]
pub(super) struct Map {
    /// Another one for every floor that is loaded, for what is kept of it.
    pub serial: u64,
    pub terrain: super::terrain::Terrain,
    pub faces: Vec<Face>,
    pub min: Pos,
    pub max: Pos,
    pub flooded: bool,
    pub(super) doors: Vec<super::doors::Leaf>,
    pub(super) triggers: Vec<(super::doors::Leaf, Option<usize>)>,
    pub(super) recovered: Vec<(usize, super::doors::Access)>,
    pub(super) pickups: std::collections::BTreeMap<usize, super::salvage::Pickup>,
    pub(super) control_links: std::collections::BTreeMap<usize, usize>,
    /// Openings one fighter can close, found when the level loads.
    openings: Vec<Gap>,
}
#[derive(Default)]
pub(super) struct Face {
    pub corners: Vec<Pos>,
    pub centre: Pos,
    portals: Vec<Portal>,
    crossing: bool,
    pub(super) detached: bool,
    pub locked: bool,
}
#[derive(Clone, Copy)]
struct Portal {
    to: usize,
    a: Pos,
    b: Pos,
    len: f32,
}
pub(super) struct Tree {
    pub cost: Vec<u32>,
    from: Vec<Option<(usize, Portal)>>,
    root: usize,
}
/// The widest opening one fighter can close.
const DOOR: f32 = 3.7 * super::METRE;
/// Half the narrowest opening anyone fits through.
const SLIM: f32 = 25.;
/// A longer way round leaves an opening worth closing.
const ROUND: f32 = 12. * super::METRE;
/// An opening between two parts of the floor.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Gap {
    /// The middle of the opening.
    pub at: Pos,
    /// From the middle to one side of it, on the map.
    pub arm: [f32; 2],
}
impl Gap {
    /// Half the width.
    pub fn half(&self) -> f32 {
        self.arm[0].hypot(self.arm[1])
    }
    /// How far a place lies in front of the opening, negative behind it.
    pub fn side(&self, p: Pos) -> f32 {
        let (x, y) = (p[0] - self.at[0], p[1] - self.at[1]);
        (self.arm[0] * y - self.arm[1] * x) / self.half().max(0.001)
    }
    /// The part of a step that is done when it passes through the opening.
    pub fn crossed(&self, a: Pos, b: Pos) -> Option<f32> {
        let (from, to) = (self.side(a), self.side(b));
        if (from > 0.) == (to > 0.) {
            return None;
        }
        let t = from / (from - to);
        let p = mix(a, b, t);
        let (x, y) = (p[0] - self.at[0], p[1] - self.at[1]);
        let off = (x * self.arm[0] + y * self.arm[1]).abs() / self.half().max(0.001);
        (off <= self.half() + 15. && (p[2] - self.at[2]).abs() < 60.).then_some(t)
    }
}
pub(super) fn mix(a: Pos, b: Pos, t: f32) -> Pos {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
pub(super) fn length(at: Pos, route: &[Pos]) -> f32 {
    std::iter::once(&at)
        .chain(route.iter())
        .zip(route)
        .map(|(&a, &b)| distance(a, b))
        .sum()
}
/// A route up to this far along it.
pub(super) fn part(at: Pos, route: &[Pos], far: f32) -> Vec<Pos> {
    let (mut last, mut gone, mut out) = (at, 0., Vec::new());
    for &p in route {
        gone += distance(last, p);
        if gone >= far {
            break;
        }
        out.push(p);
        last = p;
    }
    out.push(along(at, route, far));
    out
}
/// The place this far along a route.
pub(super) fn along(at: Pos, route: &[Pos], mut far: f32) -> Pos {
    let mut last = at;
    for &p in route {
        let d = distance(last, p);
        if far <= d {
            return mix(last, p, (far / d.max(0.001)).max(0.));
        }
        far -= d;
        last = p;
    }
    last
}
fn dot(a: Pos, b: Pos) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
/// Advance only along valid floor segments, spending vertical climbing
/// progress and movement separately. This also handles a descending pitch.
pub(super) fn pitch(from: Pos, route: &[Pos], mut vertical: f32, mut budget: f32) -> Vec<Pos> {
    let mut out = Vec::new();
    let mut at = from;
    for &to in route {
        let d = distance(at, to);
        let height = (to[2] - at[2]).abs();
        let t = (budget / d.max(0.001))
            .min(vertical / height.max(0.001))
            .min(1.);
        if t <= 0. {
            break;
        }
        out.push(mix(at, to, t));
        if t < 1. {
            break;
        }
        budget -= d;
        vertical -= height;
        at = to;
    }
    out
}
fn sub(a: Pos, b: Pos) -> Pos {
    std::array::from_fn(|i| a[i] - b[i])
}
fn nearest(a: Pos, b: Pos, p: Pos, inset: f32) -> Pos {
    let v = sub(b, a);
    let t = dot(sub(p, a), v) / dot(v, v).max(0.001);
    mix(a, b, t.clamp(inset, 1. - inset))
}
/// The parts of the border of a floor that lead nowhere: its walls.
impl Face {
    pub(super) fn walls(&self, mut out: impl FnMut([Pos; 2])) {
        let ends = self.corners.iter().cycle().skip(1);
        for (&a, &b) in self.corners.iter().zip(ends) {
            let v = sub(b, a);
            let long = dot(v, v).max(0.001);
            // The openings on this side, as shares of its length.
            let mut gaps: Vec<_> = self
                .portals
                .iter()
                .filter(|p| {
                    [p.a, p.b]
                        .iter()
                        .all(|&q| distance(nearest(a, b, q, 0.), q) < 2.)
                })
                .map(|p| {
                    let [s, t] = [p.a, p.b].map(|q| dot(sub(q, a), v) / long);
                    (s.min(t), s.max(t))
                })
                .collect();
            gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut from = 0.;
            for (s, t) in gaps.into_iter().chain([(1., 1.)]) {
                if s - from > 0.02 {
                    out([mix(a, b, from), mix(a, b, s.min(1.))]);
                }
                from = t.max(from);
            }
        }
    }
}
impl Face {
    // Drop onto the face plane and clamp to its border, rather than snapping
    // clicks to cell centres. This distinguishes floors sharing the same XY.
    pub(super) fn project(&self, p: Pos) -> Pos {
        let mut edge = self.corners[0];
        let mut best = f32::MAX;
        let mut plane = None;
        let mut inside = true;
        for (&a, &b) in self.corners.iter().zip(self.corners.iter().cycle().skip(1)) {
            let v = sub(b, a);
            let u = sub(self.centre, a);
            let normal = [
                v[1] * u[2] - v[2] * u[1],
                v[2] * u[0] - v[0] * u[2],
                v[0] * u[1] - v[1] * u[0],
            ];
            if normal[2].abs() > 0.05 {
                let d = sub(p, a);
                let c = v[0] * d[1] - v[1] * d[0];
                inside &= c * normal[2].signum() >= -0.02;
                plane = Some([p[0], p[1], p[2] - dot(normal, d) / normal[2]]);
            }
            let q = nearest(a, b, p, 0.);
            let ds = dot(sub(q, p), sub(q, p));
            if ds < best {
                best = ds;
                edge = q;
            }
        }
        if inside { plane.unwrap_or(edge) } else { edge }
    }

    /// The lowest and highest corner along one axis.
    fn span(&self, k: usize) -> [f32; 2] {
        let ends = self.corners.iter().map(|c| c[k]);
        ends.fold([f32::MAX, f32::MIN], |s, v| [s[0].min(v), s[1].max(v)])
    }
    /// How far a point lies beside this face on the map. The face itself is
    /// never nearer than that.
    pub(super) fn beside(&self, p: Pos) -> f32 {
        let gap = |k: usize| {
            let [lo, hi] = self.span(k);
            (lo - p[k]).max(p[k] - hi).max(0.)
        };
        gap(0).hypot(gap(1))
    }
}
impl Map {
    pub(super) fn practice_floor() -> Self {
        Self::rooms(&[(-300., 300., 300.)], &[])
    }

    /// Flat rooms for tests: from and to along the first axis, and half the
    /// width. Then the openings between two of them: where and half the width.
    pub(super) fn rooms(rooms: &[(f32, f32, f32)], doors: &[(usize, usize, f32, f32)]) -> Self {
        let face = |&(a, b, y): &(f32, f32, f32)| Face {
            corners: vec![[a, -y, 0.], [b, -y, 0.], [b, y, 0.], [a, y, 0.]],
            centre: [(a + b) / 2., 0., 0.],
            ..Default::default()
        };
        let mut map = Self {
            faces: rooms.iter().map(face).collect(),
            ..Default::default()
        };
        for &(one, other, x, y) in doors {
            for (i, to) in [(one, other), (other, one)] {
                map.faces[i].portals.push(Portal {
                    to,
                    a: [x, -y, 0.],
                    b: [x, y, 0.],
                    len: 2. * y,
                });
            }
        }
        map.find_openings();
        map
    }
    /// Lifts a whole room, for tests.
    #[cfg(test)]
    pub(super) fn raise(&mut self, room: usize, by: f32) {
        let f = &mut self.faces[room];
        f.corners.iter_mut().for_each(|c| c[2] += by);
        f.centre[2] += by;
    }
    /// Leaves only the way from one room to the other.
    #[cfg(test)]
    pub(super) fn one_way(&mut self, from: usize, to: usize) {
        self.faces[to].portals.retain(|l| l.to != from);
    }
    /// Two rooms joined by a short passage two metres wide.
    #[cfg(test)]
    pub(super) fn twin_rooms() -> Self {
        Self::rooms(
            &[
                (-400., 0., 200.),
                (0., 30., 55.),
                (30., 60., 55.),
                (60., 460., 200.),
            ],
            &[(0, 1, 0., 55.), (1, 2, 30., 55.), (2, 3, 60., 55.)],
        )
    }

    pub fn new(level: &Level, floor: u8, opened: bool) -> Self {
        static LOADED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let mut map = Self {
            serial: LOADED.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            terrain: Default::default(),
            min: [f32::MAX; 3],
            max: [f32::MIN; 3],
            faces: (0..level.paths.nodes.len())
                .map(|_| Face::default())
                .collect(),
            flooded: floor == 2 && !opened,
            doors: Vec::new(),
            triggers: Vec::new(),
            recovered: Vec::new(),
            control_links: Default::default(),
            openings: Vec::new(),
            pickups: Default::default(),
        };
        for (s, sector) in level.sectors.iter().enumerate() {
            let mut vi = 0;
            for surface in &sector.surfaces {
                let end = vi + surface.vertex_count as usize;
                if let Some(face) = map.faces.get_mut(surface.path_node as usize) {
                    face.corners = sector.surface_vertices[vi..end]
                        .iter()
                        .map(|v| sector.vertices[v.vertex as usize])
                        .collect();
                    if !face.corners.is_empty() {
                        face.centre = std::array::from_fn(|k| {
                            face.corners.iter().map(|p| p[k]).sum::<f32>()
                                / face.corners.len() as f32
                        });
                        for p in &face.corners {
                            for (i, &v) in p.iter().enumerate() {
                                map.min[i] = map.min[i].min(v);
                                map.max[i] = map.max[i].max(v);
                            }
                        }
                        face.crossing = floor == 2
                            && s == 26
                            && face.centre[0] < -1650.
                            && face.centre[0] > -2060.;
                    }
                }
                vi = end;
            }
        }
        for (i, node) in level.paths.nodes.iter().enumerate() {
            for l in &node.links {
                let to = l.target as usize;
                if to >= map.faces.len() || map.faces[to].corners.is_empty() {
                    continue;
                }
                let a = l.start;
                let b = std::array::from_fn(|k| a[k] + l.direction[k] * l.length);
                map.faces[i].portals.push(Portal {
                    a,
                    b,
                    to,
                    len: l.length,
                });
            }
        }
        map
    }
    // A portal edge can also belong to a disconnected decorative face.
    // Break only coincident ties using the entrance's navigation graph.
    // Door and flood states still apply independently when finding paths.
    pub fn anchor(&mut self, entrance: Pos) {
        if self.faces.is_empty() {
            return;
        }
        let root = self.locate(entrance).0;
        let mut linked = vec![false; self.faces.len()];
        linked[root] = true;
        let mut stack = vec![root];
        while let Some(k) = stack.pop() {
            for portal in &self.faces[k].portals {
                if !linked[portal.to] {
                    linked[portal.to] = true;
                    stack.push(portal.to);
                }
            }
        }
        for (face, found) in self.faces.iter_mut().zip(linked) {
            face.detached = !found;
        }
        self.find_openings();
    }

    /// Keep a detached camera over the floor. A wall ray alone cannot stop a
    /// pan at an open edge (a quay, a roof, or the end of the rendered level).
    /// Project the proposed step, not the whole distance from the hero, so the
    /// target can slide along an edge without snapping across a gap.
    pub(super) fn pan_floor(&self, from: Pos, requested: Pos) -> Pos {
        let (_, floor) = self.locate(requested);
        let step = (requested[0] - from[0]).hypot(requested[1] - from[1]);
        let slide = (floor[0] - from[0]).hypot(floor[1] - from[1]);
        if (floor[2] - from[2]).abs() >= 24. || slide > step + 0.1 {
            return from;
        }
        floor
    }

    /// The tactical fog is measured from the party, even while the camera
    /// is detached. A walkable floor behind a corner can still be invisible.
    /// Keep a majority of the same angular samples as the renderer in sight.
    pub(super) fn pan_visible(origin: Pos, requested: Pos, ring: &[f32; 256]) -> Pos {
        let dx = requested[0] - origin[0];
        let dy = requested[1] - origin[1];
        let span = dx.hypot(dy);
        if span < 1. {
            return requested;
        }
        let ray = (dy.atan2(dx) * (256. / std::f32::consts::TAU)).round() as i32;
        let mut sample: [f32; 9] =
            std::array::from_fn(|i| ring[(ray + i as i32 - 4).rem_euclid(256) as usize]);
        let (_, depth, _) = sample.select_nth_unstable_by(4, f32::total_cmp);
        let cap = (*depth - 12.).max(0.);
        mix(origin, requested, (cap / span).min(1.))
    }

    pub fn locate(&self, p: Pos) -> (usize, Pos) {
        let mut res = (0, p);
        let mut best = f32::MAX;
        for (i, f) in self.faces.iter().enumerate() {
            if f.corners.is_empty() || f.beside(p) > best + 0.05 {
                continue;
            }
            let q = f.project(p);
            let d = distance(q, p);
            if d < best
                || self.faces[res.0].detached
                    && !f.detached
                    && (d - best).abs() < 0.001
                    && distance(q, res.1) < 0.001
            {
                best = d;
                res = (i, q);
            }
            if best < 0.05 && !self.faces[res.0].detached {
                break;
            }
        }
        res
    }
    /// The floors next to one: which, the middle of the opening, its width.
    pub fn links(&self, i: usize) -> impl Iterator<Item = (usize, Pos, f32)> + '_ {
        let all = self.faces[i].portals.iter();
        all.map(|l| (l.to, mix(l.a, l.b, 0.5), l.len))
    }
    pub fn flood(&self, i: usize) -> bool {
        self.faces[i].locked || self.flooded && self.faces[i].crossing
    }
    /// A number that changes with everything that decides a way: the floor, its
    /// doors, what is locked and what is flooded.
    pub fn ways(&self) -> u64 {
        use super::ui::memo::{bits, sum, sum_all};
        let doors = self.doors.iter().map(|d| {
            let open = d.admits_route();
            (bits(d.lo), bits(d.hi), open)
        });
        let locked = self.faces.iter().enumerate().filter(|(_, f)| f.locked);
        sum((
            self.serial,
            self.flooded,
            sum_all(doors),
            sum_all(locked.map(|f| f.0)),
        ))
    }
    pub fn tree(&self, p: Pos) -> Tree {
        self.tree_over(p, &[])
    }
    /// The same for somebody who climbs. An edge the floor lets people down
    /// but not back up can be climbed.
    pub fn climbing_tree(&self, p: Pos) -> Tree {
        self.tree_over(p, &self.edges())
    }
    /// Links that lead one way only, turned round, by the face they start at.
    fn edges(&self) -> Vec<Vec<Portal>> {
        let mut back = vec![Vec::new(); self.faces.len()];
        for (i, f) in self.faces.iter().enumerate() {
            for l in &f.portals {
                if self.faces[l.to].portals.iter().all(|m| m.to != i) {
                    back[l.to].push(Portal { to: i, ..*l });
                }
            }
        }
        back
    }
    /// `back` holds more links by face, or nothing.
    fn tree_over(&self, p: Pos, back: &[Vec<Portal>]) -> Tree {
        let root = self.locate(p).0;
        let mut t = Tree {
            cost: vec![u32::MAX; self.faces.len()],
            from: vec![None; self.faces.len()],
            root,
        };
        t.cost[root] = 0;
        let mut q = BinaryHeap::from([(std::cmp::Reverse(0), root)]);
        while let Some((std::cmp::Reverse(g), i)) = q.pop() {
            if g > t.cost[i] {
                continue;
            }
            let more = back.get(i).into_iter().flatten();
            for &portal in self.faces[i].portals.iter().chain(more) {
                let j = portal.to;
                if self.flood(j) || self.route_blocked(self.faces[i].centre, self.faces[j].centre) {
                    continue;
                }
                let d = distance(self.faces[i].centre, self.faces[j].centre);
                // Bias toward wide openings. Narrow links are necessary on the mill bridge.
                let cost = g + 1 + d as u32 + (58. - portal.len).max(0.) as u32 * 3;
                if cost < t.cost[j] {
                    t.cost[j] = cost;
                    t.from[j] = Some((i, portal));
                    q.push((std::cmp::Reverse(cost), j));
                }
            }
        }
        t
    }
    /// Openings near a place that one body can close, without a short way
    /// round them.
    pub fn openings(&self, near: Pos, far: f32) -> impl Iterator<Item = Gap> + '_ {
        let all = self.openings.iter().copied();
        all.filter(move |g| distance(g.at, near) <= far)
    }

    fn find_openings(&mut self) {
        let mut found: Vec<Gap> = Vec::new();
        for (i, f) in self.faces.iter().enumerate() {
            if f.corners.is_empty() || f.detached {
                continue;
            }
            for link in f.portals.iter().filter(|l| l.to > i) {
                let p = mix(link.a, link.b, 0.5);
                if link.len > 1.5 * DOOR {
                    continue;
                }
                let v = sub(link.b, link.a);
                // A thin wall leaves nothing but the line between two faces.
                let line = Gap {
                    at: p,
                    arm: [v[0] / 2., v[1] / 2.],
                };
                let thin = link.len <= DOOR && line.half() >= SLIM && self.walled(i, link);
                let gap = self.narrows(p).or(thin.then_some(line));
                if let Some(gap) = gap
                    && found.iter().all(|g| distance(g.at, gap.at) > 80.)
                    && self.parts(&gap)
                {
                    found.push(gap);
                }
            }
        }
        self.openings = found;
    }

    fn narrows(&self, p: Pos) -> Option<Gap> {
        let near: Vec<(&Face, [f32; 2], [f32; 2])> = self
            .faces
            .iter()
            .filter(|f| !f.corners.is_empty() && f.beside(p) <= DOOR)
            .filter(|f| {
                let [lo, hi] = f.span(2);
                lo < p[2] + 60. && hi > p[2] - 60.
            })
            .map(|f| (f, f.span(0), f.span(1)))
            .collect();
        let within = |v: f32, [lo, hi]: [f32; 2]| v >= lo - 4. && v <= hi + 4.;
        let floor = |x: f32, y: f32| {
            near.iter().any(|&(f, wide, long)| {
                within(x, wide) && within(y, long) && {
                    let on = f.project([x, y, p[2]]);
                    (on[0] - x).hypot(on[1] - y) <= 4.
                }
            })
        };
        let (mut least, mut best) = (DOOR, None);
        for k in 0..12u8 {
            let (y, x) = (f32::from(k) * std::f32::consts::PI / 12.).sin_cos();
            // Where the floor ends this way, or no end within the limit.
            let end = |way: f32, most: f32| {
                let mut far = 10.;
                while floor(p[0] + x * way * far, p[1] + y * way * far) {
                    far += 10.;
                    if far > most {
                        return f32::INFINITY;
                    }
                }
                far - 5.
            };
            let one = end(1., least);
            if one >= least {
                continue;
            }
            let other = end(-1., least - one);
            let wide = one + other;
            if wide < least {
                least = wide;
                let off = (one - other) / 2.;
                best = Some(Gap {
                    at: [p[0] + x * off, p[1] + y * off, p[2]],
                    arm: [x * wide / 2., y * wide / 2.],
                });
            }
        }
        best.filter(|g| g.half() >= SLIM)
    }
    /// Whether an opening is the only short way from one side to the other,
    /// with every door open and the floor dry.
    /// Whether the line between two faces ends at a wall on both sides. Round
    /// an end within the floor, other faces lead across.
    fn walled(&self, from: usize, link: &Portal) -> bool {
        let touches = |l: &Portal, p: Pos| distance(nearest(l.a, l.b, p, 0.), p) < 4.;
        [link.a, link.b].into_iter().all(|p| {
            let (mut seen, mut next) = (vec![from], 0);
            while let Some(&i) = seen.get(next) {
                next += 1;
                for l in &self.faces[i].portals {
                    let same = i == from && l.to == link.to;
                    if same || seen.contains(&l.to) || !touches(l, p) {
                        continue;
                    }
                    if l.to == link.to {
                        return false;
                    }
                    seen.push(l.to);
                }
            }
            true
        })
    }
    fn parts(&self, gap: &Gap) -> bool {
        let half = gap.half().max(0.001);
        let foot = |way: f32| {
            let (x, y) = (-gap.arm[1] / half * way, gap.arm[0] / half * way);
            let p = [gap.at[0] + x, gap.at[1] + y, gap.at[2]];
            let (face, on) = self.locate(p);
            ((on[0] - p[0]).hypot(on[1] - p[1]) < 15.).then_some((face, on))
        };
        let (Some(start), Some(goal)) = (foot(40.), foot(-40.)) else {
            return false;
        };
        let mut stops = vec![(0., start.0, start.1)];
        let mut queue = BinaryHeap::from([(std::cmp::Reverse(0u32), 0usize)]);
        let mut done = std::collections::BTreeSet::new();
        while let Some((_, n)) = queue.pop() {
            let (gone, i, at) = stops[n];
            if i == goal.0 && gap.crossed(at, goal.1).is_none() {
                return false;
            }
            for link in &self.faces[i].portals {
                let p = mix(link.a, link.b, 0.5);
                let far = gone + distance(at, p);
                if far > ROUND || gap.crossed(at, p).is_some() || !done.insert((i, link.to)) {
                    continue;
                }
                stops.push((far, link.to, p));
                queue.push((std::cmp::Reverse(far as u32), stops.len() - 1));
            }
        }
        true
    }
    pub fn route(&self, tree: &Tree, start: Pos, to: Pos) -> Option<Vec<Pos>> {
        let (mut cell, dest) = self.locate(to);
        let mut edges = Vec::new();
        while cell != tree.root {
            let (prev, link) = tree.from[cell]?;
            edges.push(link);
            cell = prev;
        }
        edges.reverse();
        let mut pts = vec![start];
        pts.extend(edges.iter().map(|l| mix(l.a, l.b, 0.5)));
        pts.push(dest);
        // Pull the line taut while leaving room at either jamb.
        for _ in 0..6 {
            for (k, l) in edges.iter().enumerate() {
                let (a, b) = (pts[k], pts[k + 2]);
                let inset = (26. / l.len.max(1.)).min(0.49);
                let v = sub(l.b, l.a);
                let side = |p| {
                    let w = sub(p, l.a);
                    (w[0] * v[1] - w[1] * v[0]).abs()
                };
                let frac = side(a) / (side(a) + side(b)).max(0.01);
                pts[k + 1] = nearest(l.a, l.b, mix(a, b, frac), inset);
            }
        }
        if !self.doors.is_empty() && pts.windows(2).any(|p| self.route_blocked(p[0], p[1])) {
            return None;
        }
        pts.remove(0);
        Some(pts)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_respects_the_visible_floor_across_the_angle_seam() {
        let mut ring = [4096.; 256];
        let hero = [0., 0., 25.];
        for i in [252, 253, 254, 255, 0, 1, 2, 3, 4] {
            ring[i] = 132.;
        }
        ring[0] = 4096.;
        let ahead = Map::pan_visible(hero, [700., 0., 25.], &ring);
        assert!((ahead[0] - 120.).abs() < 0.01);
        assert_eq!(Map::pan_visible(hero, hero, &ring), hero);
        let behind = [-700., 0., 25.];
        assert_eq!(Map::pan_visible(hero, behind, &ring), behind);
    }

    #[test]
    fn camera_slides_along_open_edges_and_stays_on_its_floor() {
        let mut map = Map::default();
        let square = |x: f32, z: f32| Face {
            centre: [x + 50., 50., z],
            corners: vec![
                [x, 0., z],
                [x + 100., 0., z],
                [x + 100., 100., z],
                [x, 100., z],
            ],
            ..Face::default()
        };
        map.faces = vec![square(0., 0.), square(0., 120.), square(170., 0.)];
        let p = map.pan_floor([96., 40., 120.], [110., 50., 120.]);
        assert_eq!(p, [100., 50., 120.]);
        assert_eq!(map.pan_floor(p, [145., 50., 120.]), p);
        assert_eq!(
            map.pan_floor([100., 50., 0.], [145., 50., 0.]),
            [100., 50., 0.]
        );
        assert_eq!(map.pan_floor(p, [95., 60., 120.]), [95., 60., 120.]);
    }
    #[test]
    #[ignore = "TEMP"]
    fn temp_edges() {
        let data = std::env::var_os("VTM_DATA").unwrap();
        let mut game = vtm_game::world::Install::open(std::path::Path::new(&data)).unwrap();
        for n in 1..=110 {
            let room = super::super::prague::Room::Place(n);
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let (lev, sc) = room.scene(1);
                game.chronicle_location(lev.as_bytes(), Some(sc.as_bytes()), 0, b"christof")
                    .ok()
            }));
            let Ok(Some(w)) = r else { continue };
            let map = Map::new(&w.level, 1, true);
            let e = map.edges();
            let all: Vec<_> = e
                .iter()
                .enumerate()
                .flat_map(|(i, l)| l.iter().map(move |l| (i, l.to)))
                .collect();
            let high = all
                .iter()
                .filter(|&&(i, j)| (map.faces[i].centre[2] - map.faces[j].centre[2]).abs() > 28.)
                .count();
            println!(
                "place {n} faces {} edges {} high {high}",
                map.faces.len(),
                all.len()
            );
        }
    }
    #[test]
    fn a_climb_spends_progress_only_on_vertical_sections() {
        let path = [[2., 0., 0.], [8., 0., 6.], [8., 0., 2.]];
        assert_eq!(pitch([0.; 3], &path, 3., 50.), vec![path[0], [5., 0., 3.]]);
        assert_eq!(pitch([0.; 3], &path, 9., 50.).last(), Some(&[8., 0., 3.]));
        assert_eq!(pitch([0.; 3], &path, 9., 1.).last(), Some(&[1., 0., 0.]));
    }
    #[test]
    fn shared_edge_uses_the_connected_floor_without_unlocking_it() {
        let mut m = Map::default();
        for (x, z) in [(0., 0.), (100., 0.), (200., 0.), (100., 120.)] {
            m.faces.push(Face {
                corners: vec![
                    [x, 0., z],
                    [x + 100., 0., z],
                    [x + 100., 100., z],
                    [x, 100., z],
                ],
                centre: [x + 50., 50., z],
                ..Default::default()
            });
        }
        let edge = [100., 50., 0.];
        let entry = [250., 50., 0.];
        m.faces[2].portals.push(Portal {
            to: 1,
            a: [200., 0., 0.],
            b: [200., 100., 0.],
            len: 100.,
        });
        assert_eq!(m.locate(edge).0, 0);
        m.anchor(entry);
        assert_eq!(m.locate(edge), (1, edge));
        assert_eq!(m.locate([99., 50., 0.]).0, 0);
        assert_eq!(m.locate([100., 50., 120.]).0, 3);
        assert!(m.route(&m.tree(entry), entry, edge).is_some());
        m.faces[1].locked = true;
        assert!(m.route(&m.tree(entry), entry, edge).is_none());
    }

    #[test]
    fn bridge_lock_and_stacked_floors() {
        let mut m = Map::default();
        for (x, z) in [(0., 0.), (100., 0.), (0., 250.)] {
            m.faces.push(Face {
                corners: vec![
                    [x, 0., z],
                    [x + 100., 0., z],
                    [x + 100., 100., z],
                    [x, 100., z],
                ],
                centre: [x + 50., 50., z],
                crossing: x > 0.,
                ..Default::default()
            });
        }
        m.faces[0].portals.push(Portal {
            to: 1,
            a: [100., 0., 0.],
            b: [100., 100., 0.],
            len: 100.,
        });
        assert_eq!(m.locate([17., 12., 241.]), (2, [17., 12., 250.]));
        let p = [30., 50., 0.];
        let b = [160., 50., 0.];
        assert_eq!(m.route(&m.tree(p), p, b).unwrap(), vec![[100., 50., 0.], b]);
        m.flooded = true;
        assert!(m.route(&m.tree(p), p, b).is_none());
    }

    #[test]
    fn a_place_lies_on_the_same_face_as_a_full_search_says() {
        // Stacked, tilted and side by side.
        let mut map = Map::rooms(
            &[
                (-300., 0., 200.),
                (0., 30., 50.),
                (30., 330., 200.),
                (-300., 330., 200.),
            ],
            &[],
        );
        for (i, c) in map.faces[3].corners.iter_mut().enumerate() {
            c[2] = 130. + 20. * (i / 2) as f32;
        }
        map.faces[3].centre[2] = 140.;
        for (i, c) in map.faces[2].corners.iter_mut().enumerate() {
            c[2] = [0., 60., 60., 0.][i];
        }
        map.faces[2].centre[2] = 30.;
        for n in 0..4_000u32 {
            let part = |k: u32, wide: f32| ((n * k % 997) as f32 / 997. - 0.5) * wide;
            let p = [part(7, 900.), part(31, 600.), part(113, 400.) + 60.];
            let (face, on) = map.locate(p);
            let far = |i: usize| distance(map.faces[i].project(p), p);
            let least = (0..4).map(far).fold(f32::INFINITY, f32::min);
            assert!((far(face) - least).abs() < 0.01, "{p:?} {face} {least}");
            assert!((distance(on, p) - least).abs() < 0.01, "{p:?}");
        }
    }

    #[test]
    fn a_doorway_is_found_once_and_measured() {
        let map = Map::twin_rooms();
        let gaps = &map.openings;
        assert_eq!(gaps.len(), 1, "{gaps:?}");
        assert!(gaps[0].half() > 50. && gaps[0].half() < 62., "{gaps:?}");
        assert!(gaps[0].at[0] >= 0. && gaps[0].at[0] <= 60. && gaps[0].at[1].abs() < 6.);
        assert_eq!(map.openings([-100., 0., 0.], 400.).count(), 1);
        assert_eq!(map.openings([-300., 0., 0.], 100.).count(), 0);
        // Two faces that meet in a thin wall.
        let thin = Map::rooms(&[(-300., 0., 200.), (0., 300., 200.)], &[(0, 1, 0., 60.)]);
        let gaps = &thin.openings;
        assert_eq!((gaps.len(), gaps[0].half()), (1, 60.), "{gaps:?}");
    }

    #[test]
    fn an_open_room_or_a_short_way_round_leaves_nothing_to_hold() {
        let hall = Map::rooms(&[(-300., 0., 200.), (0., 300., 200.)], &[(0, 1, 0., 200.)]);
        assert!(hall.openings.is_empty());
        // One floor cut into two faces that share two borders.
        let mut cut = Map::rooms(&[(-300., 0., 200.), (0., 300., 200.)], &[(0, 1, 0., 60.)]);
        for i in 0..2 {
            let mut link = cut.faces[i].portals[0];
            (link.a, link.b) = ([0., 80., 0.], [0., 190., 0.]);
            cut.faces[i].portals.push(link);
        }
        cut.find_openings();
        assert!(cut.openings.is_empty());
    }

    #[test]
    fn only_a_step_through_the_opening_crosses_it() {
        let gap = Gap {
            at: [30., 0., 0.],
            arm: [0., 55.],
        };
        assert_eq!(gap.crossed([0., 0., 0.], [60., 0., 0.]), Some(0.5));
        assert_eq!(gap.crossed([60., 0., 0.], [0., 0., 0.]), Some(0.5));
        assert_eq!(gap.crossed([0., 0., 0.], [20., 0., 0.]), None);
        assert_eq!(gap.crossed([0., 100., 0.], [60., 100., 0.]), None);
        assert_eq!(gap.crossed([0., 0., 200.], [60., 0., 200.]), None);
        assert!(gap.side([0., 0., 0.]) * gap.side([60., 0., 0.]) < 0.);
    }

    #[test]
    fn a_route_can_be_cut_at_any_length() {
        let way = [[100., 0., 0.], [100., 100., 0.]];
        assert_eq!(part([0.; 3], &way, 150.), [way[0], [100., 50., 0.]]);
        assert_eq!(part([0.; 3], &way, 40.), [[40., 0., 0.]]);
        assert_eq!(part([0.; 3], &way, 0.), [[0.; 3]]);
        assert_eq!(along([0.; 3], &way, 900.), way[1]);
    }
}
