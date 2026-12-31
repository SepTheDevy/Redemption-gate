//! Collision for the tactical camera. It can start in a different sector
//! from the player. A swept sphere must see both sides of the drawn faces,
//! including their edges when the centre line passes through a portal.
mod boundary;
mod horizon;
mod objects;
use super::pose::{Vec3, add, cross, dot, length, lerp, normalise, scale, sub};
use crate::sim::collide::query::{GeoLevel, Obstacles};
use vtm_formats::world::nil::Level;

#[derive(Clone, Copy, Debug)]
struct Triangle {
    points: [Vec3; 3],
    normal: Vec3,
}

#[derive(Clone, Copy, Debug)]
struct Hit {
    at: f32, // fraction of the requested motion
    normal: Vec3,
}

impl Hit {
    fn record(&mut self, at: f32, normal: Vec3) {
        if at >= 0. && at < self.at {
            self.at = at;
            self.normal = normal;
        }
    }
}

// First root of |w + t*v| = r. Use the conjugate to avoid cancellation
// near contact. A camera already against a wall may move away from it.
fn entry(w: Vec3, v: Vec3, r: f32) -> Option<f32> {
    let b = dot(w, v);
    if b >= -0.00001 {
        return None;
    }
    let c = dot(w, w) - r * r;
    if c <= 0. {
        return Some(0.);
    }
    let disc = b * b - dot(v, v) * c;
    (disc > 0.).then(|| c / (disc.sqrt() - b))
}

impl Triangle {
    fn new(points: [Vec3; 3]) -> Option<Self> {
        let [a, b, c] = points;
        let n = cross(sub(b, a), sub(c, a));
        (dot(n, n) > 1.0e-8).then(|| Self {
            points,
            normal: normalise(n),
        })
    }

    fn closest(&self, p: Vec3) -> Vec3 {
        let n = self.normal;
        let mut closest = self.points[0];
        let mut inside = true;
        let mut best = f32::INFINITY;
        for i in 0..3 {
            let a = self.points[i];
            let e = sub(self.points[(i + 1) % 3], a);
            let d = sub(p, a);
            inside &= dot(cross(e, d), n) >= 0.;
            let q = add(a, scale(e, (dot(e, d) / dot(e, e)).clamp(0., 1.)));
            let v = sub(p, q);
            if dot(v, v) < best {
                best = dot(v, v);
                closest = q;
            }
        }
        if inside {
            sub(p, scale(n, dot(n, sub(p, self.points[0]))))
        } else {
            closest
        }
    }

    fn contact(&self, from: Vec3, delta: Vec3, r: f32, hit: &mut Hit) {
        let n = self.normal;
        let height = dot(n, sub(from, self.points[0]));
        let rate = dot(n, delta);
        let last = height + rate * hit.at;
        if height.min(last) > r || height.max(last) < -r {
            return;
        }
        // Face, then the three finite cylinders and end caps. Testing only
        // the plane at the start of the sweep misses grazing a door jamb.
        let side = if height < 0. { -1. } else { 1. };
        if rate * side < -0.00001 {
            let at = ((side * r - height) / rate).max(0.);
            if at < hit.at {
                let centre = add(from, scale(delta, at));
                if (0..3).all(|k| {
                    let a = self.points[k];
                    let edge = sub(self.points[(k + 1) % 3], a);
                    dot(cross(edge, sub(centre, a)), n) >= -0.0001
                }) {
                    hit.record(at, scale(n, side));
                }
            }
        }
        for k in 0..3 {
            let a = self.points[k];
            let off = sub(from, a);
            let edge = sub(self.points[(k + 1) % 3], a);
            let inv = dot(edge, edge).recip();
            let x = dot(off, edge) * inv;
            let v = dot(delta, edge) * inv;
            let w = sub(off, scale(edge, x));
            let dv = sub(delta, scale(edge, v));
            if let Some(t) = entry(w, dv, r)
                && t < hit.at
                && (0.0..=1.0).contains(&(x + v * t))
            {
                hit.record(t, normalise(add(w, scale(dv, t))));
            }
            if let Some(t) = entry(off, delta, r)
                && t < hit.at
            {
                hit.record(t, normalise(add(off, scale(delta, t))));
            }
        }
    }
}

// Flat bounding volume hierarchy. Each internal node points past its
// subtree, so a query needs no per-frame candidate list or traversal stack.
#[derive(Debug)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    first: usize,
    end: usize,
    skip: usize,
}

/// Fences, ironwork and neon signs are drawn from both sides and leave the view open. So are walls of glass, but those
/// are drawn as transparent faces, and behind them the lens would stand outside the room.
fn see_through(flags: u32) -> bool {
    const TWO_SIDED: u32 = 0x0800_0000;
    const GLASS: u32 = 0x2000;
    flags & TWO_SIDED != 0 && flags & GLASS == 0
}

/// Where a ball rests that met something on its way, a little before the touch.
fn stop(from: Vec3, to: Vec3, hit: &Hit) -> Vec3 {
    if hit.at >= 1. {
        return to;
    }
    let size = length(sub(to, from)).max(0.0001);
    lerp(from, to, (hit.at - 0.25 / size).max(0.))
}

#[derive(Default, Debug)]
pub struct Walls {
    nodes: Vec<Node>,
    triangles: Vec<Triangle>,
}

impl Walls {
    /// Faces that do not belong to the level, such as the shelves somebody sits between.
    pub fn of(faces: impl IntoIterator<Item = [Vec3; 3]>) -> Self {
        let triangles = faces.into_iter().filter_map(Triangle::new).collect();
        let mut mesh = Self {
            triangles,
            ..Self::default()
        };
        mesh.index();
        mesh
    }

    pub fn new(level: &Level) -> Self {
        let mut mesh = Self::default();
        let passes = level
            .materials
            .iter()
            .map(|name| {
                let text = String::from_utf8_lossy(name);
                let name = text.rsplit(['/', '\\']).next().unwrap_or_default();
                matches!(
                    name.to_ascii_lowercase().as_str(),
                    "lightvolume" | "cobwebs" | "hangingmoss" | "judithwater" | "mineswater"
                )
            })
            .collect::<Vec<_>>();
        for sector in &level.sectors {
            let groups = sector
                .groups
                .iter()
                .flat_map(|group| std::iter::repeat_n(group, group.surface_count as usize));
            let mut first = 0;
            for (face, g) in sector.surfaces.iter().zip(groups) {
                let end = first + face.vertex_count as usize;
                let vertices = sector.surface_vertices.get(first..end).unwrap_or_default();
                first = end;
                // Keep sky boundaries and architectural groups ignored by
                // actor collision. A visual wall must still stop the camera.
                if passes.get(g.material as usize) == Some(&true) || see_through(g.flags) {
                    continue;
                }
                let point = |i: usize| sector.vertices.get(vertices[i].vertex as usize).copied();
                for j in 2..vertices.len() {
                    if let (Some(a), Some(b), Some(c)) = (point(0), point(j - 1), point(j))
                        && let Some(t) = Triangle::new([a, b, c])
                    {
                        mesh.triangles.push(t);
                    }
                }
            }
        }
        boundary::append(&level.sectors, &mut mesh.triangles);
        mesh.index();
        mesh
    }

    fn index(&mut self) {
        if !self.triangles.is_empty() {
            Self::split(&mut self.nodes, &mut self.triangles, 0);
        }
    }

    fn split(nodes: &mut Vec<Node>, tris: &mut [Triangle], first: usize) {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for t in tris.iter() {
            for p in t.points {
                for j in 0..3 {
                    lo[j] = lo[j].min(p[j]);
                    hi[j] = hi[j].max(p[j]);
                }
            }
        }
        let k = nodes.len();
        let leaf = tris.len() <= 8;
        nodes.push(Node {
            lo,
            hi,
            first,
            end: if leaf { first + tris.len() } else { first },
            skip: 0,
        });
        if !leaf {
            let size = sub(hi, lo);
            let mut axis = usize::from(size[1] > size[0]);
            if size[2] > size[axis] {
                axis = 2;
            }
            let key = |t: &Triangle| t.points[0][axis] + t.points[1][axis] + t.points[2][axis];
            let mid = tris.len() / 2;
            tris.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
            let (left, right) = tris.split_at_mut(mid);
            Self::split(nodes, left, first);
            Self::split(nodes, right, first + mid);
        }
        nodes[k].skip = nodes.len();
    }

    /// How far a ball gets on its way from one point to another.
    pub fn limit(&self, from: Vec3, to: Vec3, radius: f32) -> Vec3 {
        stop(from, to, &self.sweep(from, sub(to, from), radius))
    }

    /// Whole-lens check for diagnostics, including grazing an edge
    /// between the centre and a corner of the projection.
    pub fn clear(&self, eye: Vec3, radius: f32) -> bool {
        self.overlap(eye, radius).is_none()
    }

    // Distance and escape direction for the closest overlapping surface.
    // Even when a pan starts clear a resize can enlarge the lens in place.
    fn overlap(&self, p: Vec3, r: f32) -> Option<(f32, Vec3)> {
        let mut d = r;
        let mut found = None;
        let mut i = 0;
        while i < self.nodes.len() {
            let node = &self.nodes[i];
            if (0..3).any(|j| p[j] < node.lo[j] - d || p[j] > node.hi[j] + d) {
                i = node.skip;
                continue;
            }
            for tri in &self.triangles[node.first..node.end] {
                let v = sub(p, tri.closest(p));
                if dot(v, v) < d * d {
                    d = length(v);
                    found = Some((
                        d,
                        if d > 0.0005 {
                            scale(v, d.recip())
                        } else {
                            tri.normal
                        },
                    ));
                }
            }
            i += 1;
        }
        found
    }

    fn sweep(&self, from: Vec3, delta: Vec3, r: f32) -> Hit {
        let mut hit = Hit {
            at: 1.,
            normal: [0.; 3],
        };
        let mut i = 0;
        while i < self.nodes.len() {
            let node = &self.nodes[i];
            let mut entry = 0.0f32;
            let mut exit = hit.at;
            for j in 0..3 {
                let a = node.lo[j] - r - from[j];
                let b = node.hi[j] + r - from[j];
                if delta[j].abs() < 1.0e-7 {
                    if a > 0. || b < 0. {
                        exit = -1.;
                        break;
                    }
                } else {
                    let u = a / delta[j];
                    let v = b / delta[j];
                    entry = entry.max(u.min(v));
                    exit = exit.min(u.max(v));
                }
            }
            if entry > exit {
                i = node.skip;
                continue;
            }
            for tri in &self.triangles[node.first..node.end] {
                tri.contact(from, delta, r, &mut hit);
            }
            i += 1;
        }
        hit
    }
}

pub fn pitch(arm: Vec3, requested: f32) -> f32 {
    if length(arm) < 0.001 {
        return requested;
    }
    let actual = 360. - arm[2].atan2(arm[0].hypot(arm[1])).to_degrees();
    if (actual - requested).abs() > 0.01 {
        actual.clamp(272., 358.)
    } else {
        requested
    }
}

/// A camera borrows the active level and the current frame's prop positions.
/// The normal game camera and actor collision retain the original queries.
#[derive(Clone, Copy)]
pub struct Space<'a> {
    pub walls: &'a Walls,
    pub level: &'a GeoLevel,
    pub obstacles: &'a Obstacles,
}
impl Space<'_> {
    fn contact(self, from: Vec3, to: Vec3, radius: f32) -> Hit {
        let delta = sub(to, from);
        let len = length(delta);
        let mut hit = self.walls.sweep(from, delta, radius);
        if len < 0.0001 || hit.at <= 0. {
            return hit;
        }
        let dir = scale(delta, 1. / len);
        let fallback = scale(dir, -1.);
        let o = from.map(f64::from);
        let d = dir.map(f64::from);
        let length = f64::from(len);
        let r = f64::from(radius);
        objects::query(self.obstacles, from, delta, radius, &mut hit);
        if hit.at <= 0. {
            return hit;
        }
        // A swath of unmodelled space may separate two sectors even if
        // both endpoints are valid. Stop at the first gap in the hulls.
        let mut covered = 0.0f64;
        let mut spans = Vec::new();
        for (i, s) in self.level.sectors.iter().enumerate() {
            if s.hull.is_empty() {
                continue;
            }
            let Some((a, b)) = self.level.clip_to_hull(i as u32, o, d, length) else {
                continue;
            };
            if a <= 0.05 {
                covered = covered.max(b);
            } else {
                spans.push((a, b));
            }
            if covered >= length {
                return hit;
            }
        }
        if covered > 0. {
            spans.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            for (a, b) in spans {
                if a > covered + 0.05 {
                    break;
                }
                covered = covered.max(b);
            }
            if covered + 0.001 < length {
                hit.record(((covered - r).max(0.) / length) as f32, fallback);
            }
        }
        hit
    }

    fn overlap(self, p: Vec3, radius: f32) -> Option<(f32, Vec3)> {
        let mut hit = Hit {
            at: 1.,
            normal: [0.; 3],
        };
        if let Some(obj) = objects::query(self.obstacles, p, [0.; 3], radius, &mut hit) {
            return Some((radius + obj.at, obj.normal));
        }
        self.walls.overlap(p, radius)
    }

    // Keep the logical target fixed. Only inset the start of the boom
    // when the lens would straddle a wall, e.g. after changing aspect.
    fn inset(self, origin: Vec3, mut p: Vec3, radius: f32) -> Option<Vec3> {
        for _ in 0..8 {
            let Some((dist, normal)) = self.overlap(p, radius) else {
                return (p == origin || self.contact(origin, p, 0.02).at >= 1.).then_some(p);
            };
            p = add(p, scale(normal, radius + 0.4 - dist));
        }
        None
    }

    fn recover(self, pivot: Vec3, previous: Option<Vec3>, radius: f32) -> Option<Vec3> {
        if let Some(p) = self.inset(pivot, pivot, radius) {
            return Some(p);
        }
        // During play never jump across a thin partition to get unstuck.
        // Keep the last clear pivot if a moving target enters a crevice.
        if let Some(q) = previous
            && let Some(p) = self.inset(q, q, radius)
        {
            return Some(p);
        }
        // Two opposing faces can trap the normal projection, e.g. under
        // a low shelf. Look out of the recess through the opening.
        // Prefer breathing room above the ledge. The second pass still
        // admits a genuine narrow doorway that only just fits the lens.
        for clearance in [radius + 12., radius] {
            for r in [clearance * 1.5, clearance * 3., clearance * 5.] {
                for z in [1., 0., -1.] {
                    for y in [0., 1., -1.] {
                        for x in [0., 1., -1.] {
                            if x == 0. && y == 0. && z == 0. {
                                continue;
                            }
                            let dir = normalise([x, y, z]);
                            let p = add(pivot, scale(dir, r));
                            if self.contact(pivot, p, 0.02).at >= 1.
                                && let Some(q) = self.inset(pivot, p, clearance)
                            {
                                return Some(q);
                            }
                        }
                    }
                }
            }
        }
        // A new authored shot can be wholly embedded inside a solid, with
        // no previous frame or continuous path out. Seed it at the nearest
        // clear point in the same sector before showing its first frame.
        let sector = self.level.start_sector(None, pivot.map(f64::from))?;
        for step in 1..=16 {
            for axis in [2, 0, 1] {
                for side in [1., -1.] {
                    let mut p = pivot;
                    p[axis] += step as f32 * side * 8.;
                    if self.level.sector_contains(sector, p.map(f64::from))
                        && self.overlap(p, radius).is_none()
                    {
                        return Some(p);
                    }
                }
            }
        }
        None
    }

    /// Use the requested orbit whenever there's room. As the boom compresses
    /// into the character, lift over the shoulder and look down to keep the
    /// target in view. Sweep the lift against the ceiling as well.
    pub fn frame(
        self,
        pivot: Vec3,
        previous: Option<Vec3>,
        back: Vec3,
        distance: f32,
        radius: f32,
    ) -> (Vec3, Vec3) {
        let start = self.recover(pivot, previous, radius).unwrap_or(pivot);
        let mut eye = self.limit(start, add(start, scale(back, distance)), radius);
        // In tight corners prefer a clear higher (or lower, beneath an arch)
        // boom on the requested azimuth over zooming inside the party.
        let mut span = length(sub(eye, start));
        let comfort = distance.min(205.);
        if span < comfort && back[2] > 0. {
            let horizontal = normalise([back[0], back[1], 0.]);
            let pitch = back[2].clamp(0., 1.).asin().to_degrees();
            let wanted = distance.min(comfort + 75.);
            for step in [9., -9., 21., -21., 34., -34., 59.] {
                let angle = (pitch + step).clamp(24., 86.);
                if (angle - pitch).abs() < 2. {
                    continue;
                }
                let (s, c) = angle.to_radians().sin_cos();
                let dir = [horizontal[0] * c, horizontal[1] * c, s];
                let candidate = self.limit(start, add(start, scale(dir, wanted)), radius);
                let reach = length(sub(candidate, start));
                if reach > span + 8. {
                    eye = candidate;
                    span = reach;
                    if span >= comfort {
                        break;
                    }
                }
            }
        }
        let clearance = 85_f32.min(distance);
        if span < clearance {
            let up = (clearance * clearance - span * span * (1. - back[2] * back[2]))
                .max(0.)
                .sqrt()
                - span * back[2];
            let raised = self.limit(eye, add(eye, [0., 0., up]), radius);
            // The lift and the sight line must both clear an overhang.
            if self.contact(start, raised, radius).at >= 1. {
                eye = raised;
            }
        }
        // Under a staircase or balcony raising the lens may be impossible.
        // Keep the yaw and use the space beneath the ceiling instead.
        let span = length(sub(eye, start));
        let comfort = distance.min(62.);
        if span < comfort {
            let horizontal = normalise([back[0], back[1], 0.]);
            let p = self.limit(start, add(start, scale(horizontal, comfort)), radius);
            if length(sub(p, start)) > span {
                eye = p;
            }
        }
        // A low shelf can block both directions. Keep the eye on this side
        // and move the aim down towards the floor, then across the room.
        // Never feed this visual offset back into the stored pan position.
        let mut target = start;
        let span = length(sub(eye, start));
        if span < 32. {
            let down = self.limit(start, add(start, [0., 0., span - 32.]), radius);
            if self.contact(eye, down, radius).at >= 1. {
                target = down;
            }
            let missing = 32. - length(sub(eye, target));
            if missing > 0. {
                let p = self.limit(target, sub(target, scale(back, missing)), radius);
                if self.contact(eye, p, radius).at >= 1. {
                    target = p;
                }
            }
        }
        (target, eye)
    }

    /// The pan target stops just short of an obstacle and keeps the
    /// tangential motion. Repeating the sweep resolves a second corner.
    pub fn slide(self, from: Vec3, to: Vec3, radius: f32) -> Vec3 {
        let mut at = from;
        let mut v = sub(to, from);
        for _ in 0..3 {
            let size = length(v);
            if size < 0.001 {
                break;
            }
            let end = add(at, v);
            let hit = self.contact(at, end, radius);
            if hit.at >= 1. {
                return end;
            }
            at = lerp(at, end, (hit.at - 0.25 / size).max(0.));
            v = scale(v, 1. - hit.at);
            v = sub(v, scale(hit.normal, dot(hit.normal, v).min(0.)));
        }
        at
    }

    /// How much tables, columns, vehicles and other props hide between two points, including those that do not stop
    /// the camera: 1 for an ordinary one, more for one behind which nobody is seen.
    pub fn furniture(self, from: Vec3, to: Vec3) -> f32 {
        objects::on_line(self.obstacles, from, sub(to, from))
    }

    pub fn limit(self, from: Vec3, to: Vec3, radius: f32) -> Vec3 {
        if length(sub(to, from)) < 0.0001 {
            return from;
        }
        stop(from, to, &self.contact(from, to, radius))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mesh(faces: &[[Vec3; 3]]) -> Walls {
        Walls::of(faces.iter().copied())
    }
    fn wall(y: f32) -> [Vec3; 3] {
        [[0., y, -100.], [0., y, 100.], [0., y + 200., 0.]]
    }

    #[test]
    fn a_fence_lets_the_camera_through_and_a_glass_wall_does_not() {
        assert!(see_through(0x0900_0800));
        assert!(!see_through(0x0b00_2800));
        assert!(!see_through(0x0000_0800));
    }

    #[test]
    fn terrain_slice_hits_both_sides_and_clears_the_open_end() {
        let w = mesh(&[wall(-100.)]);
        assert_eq!(w.horizon([-54., 0., 0.], &[])[0], 54.);
        assert_eq!(w.horizon([54., 0., 0.], &[])[128], 54.);
        assert_eq!(w.horizon([-54., 180., 0.], &[])[0], 4096.);
        assert_eq!(w.horizon([-54., 0., 110.], &[])[0], 4096.);
    }
    #[test]
    fn swept_sphere_stops_from_both_sides_even_at_high_speed() {
        let w = mesh(&[wall(-100.)]);
        for sign in [-1., 1.] {
            let from = [sign * 500., 0., 0.];
            let h = w.sweep(from, [-sign * 1400., 0., 0.], 19.);
            assert!((1400. * h.at - 481.).abs() < 0.01);
            assert_eq!(h.normal[0], sign);
        }
        assert_eq!(w.sweep([5., 0., 0.], [93., 0., 0.], 19.).at, 1.);
        assert_eq!(w.sweep([5., 0., 0.], [-93., 0., 0.], 19.).at, 0.);
    }

    #[test]
    fn a_shelf_beside_somebody_stops_the_lens_on_that_side_only() {
        let shelf = mesh(&[wall(-100.)]);
        let rests = shelf.limit([-60., 0., 0.], [90., 0., 0.], 12.);
        assert!((rests[0] + 12.25).abs() < 0.01, "{rests:?}");
        for free in [[-160., 0., 0.], [-60., 90., 40.], [-13., 0., 0.]] {
            assert_eq!(shelf.limit([-60., 0., 0.], free, 12.), free);
        }
        // Without furniture around anybody every way is open.
        let none = Walls::of([]);
        assert_eq!(none.limit([0.; 3], [500., 3., 9.], 12.), [500., 3., 9.]);
        assert_eq!(shelf.limit([-60.; 3], [-60.; 3], 12.), [-60.; 3]);
    }

    #[test]
    fn parallel_jamb_and_vertex_contacts_leave_a_real_opening() {
        let w = mesh(&[wall(0.)]);
        let h = w.sweep([8., -50., 0.], [0., 100., 0.], 10.);
        assert!((h.at - 0.44).abs() < 0.001);
        assert!(w.sweep([0., -50., -103.], [0., 100., 0.], 10.).at < 0.5);
        assert_eq!(w.sweep([11., -50., 0.], [0., 100., 0.], 10.).at, 1.);
        assert_eq!(w.sweep([-60., -20., 0.], [150., 0., 0.], 19.).at, 1.);
    }

    #[test]
    fn neighbouring_hulls_leave_a_doorway_but_stop_before_a_gap() {
        use vtm_formats::world::nil::{Plane, Sector};
        let corridor = |left: f32, right: f32, half: f32| {
            let mut s = Sector::default();
            for (normal, d) in [
                ([1., 0., 0.], left),
                ([-1., 0., 0.], -right),
                ([0., 1., 0.], -half),
                ([0., -1., 0.], -half),
                ([0., 0., 1.], -60.),
                ([0., 0., -1.], -60.),
            ] {
                s.hull_planes.push(Plane { normal, d });
            }
            s
        };
        let mut walls = Walls::default();
        boundary::append(
            &[
                corridor(-100., 0., 80.),
                corridor(0., 110., 40.),
                corridor(120., 300., 40.),
            ],
            &mut walls.triangles,
        );
        walls.index();
        let through = walls.sweep([-70., 0., 0.], [280., 0., 0.], 15.);
        assert!((through.at * 280. - 165.).abs() < 0.1);
        let side = walls.sweep([-70., 60., 0.], [150., 0., 0.], 15.);
        assert!((side.at * 150. - 55.).abs() < 0.1);
        assert!(walls.clear([0., 0., 0.], 20.));
        assert!(!walls.clear([1., 32., 0.], 20.));
    }

    #[test]
    fn a_corner_allows_a_taller_view_without_crossing_the_wall() {
        let w = mesh(&[[[0., -600., -600.], [0., -600., 800.], [0., 700., 0.]]]);
        let s = Space {
            walls: &w,
            level: &GeoLevel { sectors: vec![] },
            obstacles: &Obstacles::default(),
        };
        let (a, b) = s.frame([62., 0., 0.], None, [-0.6, 0., 0.8], 340., 18.);
        assert!(length(sub(a, b)) >= 190.);
        assert!(b[0] >= 18. && b[1].abs() < 0.01 && b[2] > 175.);
        assert!(w.clear(b, 17.95));
        let (_, away) = s.frame(a, None, [0.6, 0., 0.8], 340., 18.);
        assert!((away[0] - 266.).abs() < 0.01);
    }
    #[test]
    fn a_wider_lens_and_a_corner_do_not_push_the_eye_through() {
        let w = mesh(&[wall(-100.)]);
        let s = Space {
            walls: &w,
            level: &GeoLevel { sectors: vec![] },
            obstacles: &Obstacles::default(),
        };
        for sign in [-1., 1.] {
            let from = [11. * sign, 0., 0.];
            let (focus, eye) = s.frame(from, None, [-sign, 0., 0.], 300., 23.);
            assert!(eye[0] * sign >= 23. && focus[0] * sign >= 23. && eye[2] > 50.);
            let (_, away) = s.frame(from, Some(focus), [sign, 0., 0.], 300., 23.);
            assert!(away[0] * sign > 320.);
        }
    }

    #[test]
    fn follow_sees_both_fighters_around_a_jamb_and_releases_the_target() {
        use crate::camera::{Angles, Basis, Camera, Framing};
        let basis = Basis::from_euler(Angles::new(0., 0., 0.));
        let p = |x: f32, y: f32, z: f32| {
            add(
                [0., 0., z],
                add(scale(basis.right, x), scale(basis.forward, y)),
            )
        };
        let wall = mesh(&[
            [p(0., -500., -100.), p(0., -500., 600.), p(0., 0., 600.)],
            [p(0., 0., 600.), p(0., 0., -100.), p(0., -500., -100.)],
        ]);
        let space = Space {
            walls: &wall,
            level: &GeoLevel { sectors: vec![] },
            obstacles: &Obstacles::default(),
        };
        let mut c = Camera::new();
        c.follow.yaw = 0.;
        c.follow.pitch = 315.;
        c.follow.dist = 330.;
        c.follow.goal = 330.;
        c.follow_height = 78.;
        let feet = p(-62., 0., 0.);
        let chest = p(-62., 0., 78.);
        let enemy = p(62., 100., 78.);
        let back = scale(Basis::from_euler(Angles::new(315., 0., 0.)).forward, -1.);
        let sees = |eye, subject| length(sub(space.limit(eye, subject, 0.05), subject)) < 1.;
        c.constrained_pose(space, feet, chest, back);
        assert!(sees(c.eye, chest) && !sees(c.eye, enemy));
        c.frame_opponent(Some(enemy));
        c.constrained_pose(space, feet, chest, back);
        assert!(sees(c.eye, chest) && sees(c.eye, enemy));
        assert!(wall.clear(c.eye, c.lens_radius() - 0.05));
        assert!(c.opponent.is_none());
        c.framing = Framing::Preview;
        c.frame_opponent(Some(enemy));
        c.constrained_pose(space, feet, chest, back);
        assert!(c.opponent.is_none() && !sees(c.eye, enemy));
    }

    #[test]
    fn a_distant_handoff_keeps_the_new_fighter_above_the_bar() {
        use crate::camera::{Angles, Basis, Camera};
        let walls = mesh(&[]);
        let space = Space {
            walls: &walls,
            level: &GeoLevel { sectors: vec![] },
            obstacles: &Obstacles::default(),
        };
        let mut c = Camera::new();
        c.set_mines_viewport((1920, 1080), 0.);
        c.follow.yaw = 0.;
        c.follow.pitch = 305.;
        c.follow.dist = 300.;
        let root = [0., 0., c.follow_height];
        let back = scale(Basis::from_euler(Angles::new(305., 0., 0.)).forward, -1.);
        let forward = Basis::from_euler(Angles::new(0., 0., 0.)).forward;
        let old = add(root, scale(forward, 280.));
        c.constrained_pose(space, [0.; 3], old, back);
        assert!(length(sub(c.look, root)) < 1.);
        // A visible, close switch should still blend.
        let close = add(root, scale(forward, 20.));
        c.constrained_pose(space, [0.; 3], close, back);
        assert!(length(sub(c.look, close)) < 1.);
    }

    #[test]
    fn initiative_strip_does_not_cover_a_face_or_move_the_lens() {
        use crate::camera::{Angles, Basis, Camera};
        let walls = mesh(&[]);
        let space = Space {
            walls: &walls,
            level: &GeoLevel { sectors: vec![] },
            obstacles: &Obstacles::default(),
        };
        for viewport in [(1920, 1080), (3440, 1440)] {
            let mut c = Camera::new();
            c.set_mines_viewport(viewport, 0.12);
            c.follow.yaw = 0.;
            c.follow.pitch = 315.;
            c.follow.dist = 330.;
            let pivot = [0., 0., c.follow_height];
            let back = scale(Basis::from_euler(Angles::new(315., 0., 0.)).forward, -1.);
            let pitch = c.constrained_pose(space, [0.; 3], pivot, back);
            // Compare the same zoom on every pass, as follow smoothing does
            // between frames with the game's quantised trigonometry.
            c.follow.dist = 330.;
            let eye = c.eye;
            let axes = |a| Basis::from_euler(Angles::new(a, 0., 0.));
            let original = axes(pitch - c.melee_tilt);
            let head = add(scale(original.forward, 260.), scale(original.up, 99.));
            let height = |basis: Basis| dot(head, basis.up) / dot(head, basis.forward);
            let limit = 0.56 * (c.fov() * 0.5).to_radians().tan() / c.aspect;
            assert!(height(original) > limit);
            c.frame_opponent(Some(add(eye, sub(head, [0., 0., 42.]))));
            let new = c.constrained_pose(space, [0.; 3], pivot, back);
            assert!(height(axes(new - c.melee_tilt)) <= limit + 0.002);
            assert_eq!(eye, c.eye);
            assert_eq!(315., c.follow.pitch);
            c.follow.dist = 330.;
            assert_eq!(pitch, c.constrained_pose(space, [0.; 3], pivot, back));
        }
    }

    #[test]
    fn moving_objects_block_from_the_top_and_can_be_left_after_overlap() {
        use crate::sim::collide::{Body, query::Prop};
        use crate::sim::walk::stub::ShapeKind;
        let mut door = Body::sphere([0.; 3], 10.);
        door.shape = ShapeKind::Box;
        door.bbox = Some(([-12., -8., 0.], [12., 8., 33.]));
        let mut objects = Obstacles::default();
        for body in [
            Body::cylinder([0.; 3], 12., 33.),
            door,
            Body::sphere([0., 0., 21.], 12.),
        ] {
            objects.props = vec![Prop {
                sector: None,
                camera_block: true,
                body,
            }];
            let s = Space {
                walls: &Walls::default(),
                level: &GeoLevel { sectors: vec![] },
                obstacles: &objects,
            };
            let overhead = s.limit([0., 0., 120.], [0., 0., -90.], 18.);
            assert!((overhead[2] - 51.25).abs() < 0.02);
            let overlap = [19., 0., 21.];
            assert_eq!(s.limit(overlap, [-60., 0., 21.], 18.), overlap);
            assert_eq!(s.limit(overlap, [60., 0., 21.], 18.), [60., 0., 21.]);
            assert!(s.furniture([-60., 0., 20.], [60., 0., 20.]) >= 1.);
            assert_eq!(s.furniture([-60., 0., 80.], [60., 0., 80.]), 0.);
            assert_eq!(s.furniture([-60., 0., 20.], [-30., 0., 20.]), 0.);
            objects.props[0].camera_block = false;
            let s = Space {
                walls: &Walls::default(),
                level: &GeoLevel { sectors: vec![] },
                obstacles: &objects,
            };
            assert_eq!(s.limit(overlap, [-60., 0., 21.], 18.), [-60., 0., 21.]);
            assert!(s.furniture([-60., 0., 20.], [60., 0., 20.]) >= 1.);
        }
    }

    #[test]
    fn a_parked_van_hides_more_than_a_table_or_a_screen() {
        use crate::sim::collide::{Body, query::Prop};
        use crate::sim::walk::stub::ShapeKind;
        let hides = |x: f64, y: f64, high: f64| {
            let mut b = Body::sphere([0.; 3], 10.);
            b.shape = ShapeKind::Box;
            b.bbox = Some(([-x, -y, 0.], [x, y, high]));
            let mut objects = Obstacles::default();
            objects.props.push(Prop {
                sector: None,
                camera_block: false,
                body: b,
            });
            let s = Space {
                walls: &Walls::default(),
                level: &GeoLevel { sectors: vec![] },
                obstacles: &objects,
            };
            s.furniture([-300., 0., 40.], [300., 0., 40.])
        };
        assert!(hides(70., 160., 130.) > 3.);
        assert_eq!(hides(70., 160., 50.), 1.);
        assert_eq!(hides(8., 160., 130.), 1.);
    }

    #[test]
    fn a_candle_right_before_the_lens_hides_a_face() {
        use crate::sim::collide::{Body, query::Prop};
        use crate::sim::walk::stub::ShapeKind;
        let hides = |x: f64, y: f64| {
            let mut b = Body::sphere([x, y, 0.], 10.);
            b.shape = ShapeKind::Box;
            b.bbox = Some(([-7., -7., 0.], [7., 7., 40.]));
            let mut objects = Obstacles::default();
            objects.props.push(Prop {
                sector: None,
                camera_block: false,
                body: b,
            });
            let s = Space {
                walls: &Walls::default(),
                level: &GeoLevel { sectors: vec![] },
                obstacles: &objects,
            };
            s.furniture([0., 0., 30.], [300., 0., 30.])
        };
        assert_eq!(hides(280., 0.), 1.);
        assert!(hides(60., 0.) > 3.);
        let beside = hides(60., 12.);
        assert!(beside > 1. && beside < 2., "{beside}");
        assert_eq!(hides(60., 40.), 0.);
    }

    #[test]
    fn diagonal_pan_slides_along_a_wall_and_stops_at_a_corner() {
        let w = mesh(&[
            wall(-100.),
            [[-100., 60., -100.], [200., 60., 0.], [-100., 60., 100.]],
        ]);
        let space = Space {
            walls: &w,
            level: &GeoLevel { sectors: vec![] },
            obstacles: &Obstacles::default(),
        };
        let end = space.slide([20., 0., 0.], [-60., 90., 0.], 12.);
        assert!(end[0] >= 12. && end[1] > 47. && end[1] < 48., "{end:?}");
    }
}
