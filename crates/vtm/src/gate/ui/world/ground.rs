//! Marks that lie on the floor: rings, ways, areas. They are part of the
//! scene, so they follow slopes and stairs, go behind figures and stay where
//! they are while the camera moves. Only their thickness belongs to the
//! picture: a line is as thin far away as it is near.
use super::super::super::{METRE, Pos, nav};
use render::world3d::{arena::FrameArena, projection::CameraFrame, scene::WorldVertex};

type V = [f64; 3];

/// How far a mark comes toward the camera, so that no bump of the floor and no
/// step cuts it. It covers the same place of the picture.
const LIFT: f64 = 9.;
/// The dark rim of everything bright, in units of the design.
const RIM: f32 = 1.5;
/// Where a line becomes clear.
const SOFT: f32 = 0.9;
/// Pieces of a full ring.
const PIECES: usize = 44;
/// Distance of the dots of a way.
const STEP: f32 = 8.;
/// Length of a dash and of the gap after it.
const DASH: [f32; 2] = [13., 10.];

struct Line {
    points: Vec<Pos>,
    colour: u32,
    /// In units of the design.
    wide: f32,
    closed: bool,
}
struct Dot {
    at: Pos,
    colour: u32,
    radius: f32,
}

/// What lies on the floor in the next picture.
#[derive(Default)]
pub(crate) struct Marks {
    /// World units for one unit of the design, at the distance one.
    pub per: f32,
    lines: Vec<Line>,
    dots: Vec<Dot>,
    fills: Vec<[(Pos, u32); 4]>,
}

fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn cross(a: V, b: V) -> V {
    std::array::from_fn(|i| a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3])
}
fn unit(v: V) -> V {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    v.map(|x| x / l)
}
fn add(a: V, b: V, t: f64) -> V {
    std::array::from_fn(|i| a[i] + b[i] * t)
}
/// A colour with a share of its own strength.
fn faint(colour: u32, by: f32) -> u32 {
    let a = ((colour >> 24) as f32 * by.clamp(0., 1.)) as u32;
    a << 24 | colour & 0xffffff
}
fn vertex(pos: V, diffuse: u32) -> WorldVertex {
    WorldVertex {
        pos,
        diffuse,
        uv: [[0.5; 2]; 2],
    }
}
/// The place toward the camera, and world units for one unit of the design.
fn raised(camera: &CameraFrame, per: f32, p: Pos) -> Option<(V, f64)> {
    let at = p.map(f64::from);
    let deep = camera.eye(at)[2];
    if deep < 12. {
        return None;
    }
    let back = unit(sub(camera.pos, at));
    let at = add(at, back, LIFT.min(deep * 0.2));
    Some((at, camera.eye(at)[2] * f64::from(per)))
}

impl Marks {
    pub fn clear(&mut self) {
        self.lines.clear();
        self.dots.clear();
        self.fills.clear();
    }
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.dots.is_empty() && self.fills.is_empty()
    }
    #[cfg(test)]
    pub(in crate::gate) fn lines_drawn(&self) -> usize {
        self.lines.len()
    }
    pub fn line(&mut self, points: Vec<Pos>, colour: u32, wide: f32) {
        self.push(points, colour, wide, false);
    }
    fn push(&mut self, points: Vec<Pos>, colour: u32, wide: f32, closed: bool) {
        if points.len() > 1 {
            self.lines.push(Line {
                points,
                colour,
                wide,
                closed,
            });
        }
    }
    pub fn dot(&mut self, at: Pos, colour: u32, radius: f32) {
        self.dots.push(Dot { at, colour, radius });
    }
    pub(in crate::gate) fn ring(
        &mut self,
        floor: &Floor<'_>,
        at: Pos,
        radius: f32,
        colour: u32,
        wide: f32,
    ) {
        self.push(floor.round(at, radius, PIECES), colour, wide, true);
    }
    /// A part of a ring round `at`, its middle toward `to`.
    pub(in crate::gate) fn arc(
        &mut self,
        floor: &Floor<'_>,
        at: Pos,
        to: Pos,
        radius: f32,
        colour: u32,
        by: f32,
    ) {
        let middle = (to[1] - at[1]).atan2(to[0] - at[0]);
        let n = (radius * by / 10.).clamp(8., 60.) as usize;
        let points = (0..=n).map(|k| {
            let a = middle + by * (k as f32 / n as f32 - 0.5);
            floor.on(around(at, a, radius), at[2])
        });
        self.push(points.collect(), colour, 1.6, false);
    }
    /// Dots along a way. They are counted from its end, so that they stay
    /// where they are while somebody walks along it.
    pub(in crate::gate) fn dots_along(
        &mut self,
        floor: &Floor<'_>,
        from: Pos,
        way: &[Pos],
        colour: u32,
    ) {
        let long = nav::length(from, way);
        let step = STEP.max(long / 240.);
        let mut far = long;
        while far > step * 0.5 {
            let p = nav::along(from, way, far);
            self.dot(floor.on(p, p[2]), colour, 2.5);
            far -= step;
        }
    }
    pub(in crate::gate) fn dashes(
        &mut self,
        floor: &Floor<'_>,
        from: Pos,
        way: &[Pos],
        colour: u32,
    ) {
        let long = nav::length(from, way);
        let more = (long / 1400.).max(1.);
        let mut far = DASH[1] * more;
        while far < long {
            let end = (far + DASH[0] * more).min(long);
            let points = [0., 0.5, 1.].map(|t| {
                let p = nav::along(from, way, far + (end - far) * t);
                floor.on(p, p[2])
            });
            self.push(points.into(), colour, 2.6, false);
            far = end + DASH[1] * more;
        }
    }
    /// Everything within a border, stronger toward the border. `edge` lists
    /// the distances of the border all around, evenly spread.
    pub(in crate::gate) fn area(
        &mut self,
        floor: &Floor<'_>,
        at: Pos,
        edge: &[f32],
        colour: u32,
        by: [f32; 2],
    ) {
        let far = edge.iter().copied().fold(0., f32::max);
        let steps = (far / 45.).clamp(2., 6.) as usize;
        let n = edge.len();
        let ring = |s: usize| -> Vec<Pos> {
            (0..n)
                .map(|k| {
                    let a = k as f32 / n as f32 * std::f32::consts::TAU;
                    floor.on(around(at, a, edge[k] * s as f32 / steps as f32), at[2])
                })
                .collect()
        };
        let tone = |s: usize| {
            let t = s as f32 / steps as f32;
            faint(colour, by[0] + (by[1] - by[0]) * t * t)
        };
        let mut inner = ring(0);
        for s in 1..=steps {
            let outer = ring(s);
            for k in 0..n {
                let l = (k + 1) % n;
                self.fills.push([
                    (inner[k], tone(s - 1)),
                    (inner[l], tone(s - 1)),
                    (outer[l], tone(s)),
                    (outer[k], tone(s)),
                ]);
            }
            inner = outer;
        }
    }

    pub(crate) fn draw(&self, arena: &mut FrameArena, camera: &CameraFrame) {
        let per = self.per;
        if per <= 0. || !per.is_finite() {
            return;
        }
        for quad in &self.fills {
            let at = quad.map(|(p, c)| (raised(camera, per, p), c));
            if at.iter().all(|a| a.0.is_some()) {
                arena.push_polygon(
                    at.into_iter()
                        .filter_map(|(p, c)| p.map(|p| vertex(p.0, c))),
                );
            }
        }
        for l in &self.lines {
            line(l, arena, camera, per);
        }
        for (dark, d) in [true, false]
            .into_iter()
            .flat_map(|dark| self.dots.iter().map(move |d| (dark, d)))
        {
            let Some((at, px)) = raised(camera, per, d.at) else {
                continue;
            };
            let strength = (d.colour >> 24) as f32 / 255.;
            let (more, colour) = if dark {
                (RIM, faint(0xb805040a, strength))
            } else {
                (0., d.colour)
            };
            let r = f64::from(d.radius + more) * px;
            arena.push_polygon((0..8).map(|k| {
                let (s, c) = (f64::from(k) * std::f64::consts::FRAC_PI_4).sin_cos();
                vertex(add(add(at, camera.right, c * r), camera.up, s * r), colour)
            }));
        }
    }
}

fn around(at: Pos, angle: f32, radius: f32) -> Pos {
    let (s, c) = angle.sin_cos();
    [at[0] + c * radius, at[1] + s * radius, at[2]]
}

/// A ribbon that shows its flat side to the camera, with a dark rim.
fn line(l: &Line, arena: &mut FrameArena, camera: &CameraFrame, per: f32) {
    let n = l.points.len();
    let strength = (l.colour >> 24) as f32 / 255.;
    let dark = faint(0xa005040a, strength);
    let half = l.wide / 2.;
    // From one side to the other: distance from the middle and colour.
    let across = [
        (-half - RIM - SOFT, faint(dark, 0.)),
        (-half - SOFT * 0.5, dark),
        (-half + SOFT * 0.5, l.colour),
        (half - SOFT * 0.5, l.colour),
        (half + SOFT * 0.5, dark),
        (half + RIM + SOFT, faint(dark, 0.)),
    ];
    let mut last: Option<[V; 6]> = None;
    let whole = if l.closed { n + 1 } else { n };
    for k in 0..whole {
        let (before, after) = if l.closed {
            ((k + n - 1) % n, (k + 1) % n)
        } else {
            (k.saturating_sub(1), (k + 1).min(n - 1))
        };
        let p = l.points[k % n];
        let along = sub(
            l.points[after].map(f64::from),
            l.points[before].map(f64::from),
        );
        let Some((at, px)) = raised(camera, per, p) else {
            last = None;
            continue;
        };
        let side = unit(cross(along, sub(at, camera.pos)));
        let now = across.map(|(d, _)| add(at, side, f64::from(d) * px));
        if let Some(was) = last {
            for s in 0..5 {
                arena.push_polygon([
                    vertex(was[s], across[s].1),
                    vertex(was[s + 1], across[s + 1].1),
                    vertex(now[s + 1], across[s + 1].1),
                    vertex(now[s], across[s].1),
                ]);
            }
        }
        last = Some(now);
    }
}

/// The floor near a mark, to lay it on.
pub(in crate::gate) struct Floor<'a> {
    faces: Vec<&'a nav::Face>,
}
impl<'a> Floor<'a> {
    /// The parts of the floor that somebody within `far` of `at` can touch.
    pub fn near(map: &'a nav::Map, at: Pos, far: f32) -> Self {
        Self {
            faces: map
                .faces
                .iter()
                .filter(|f| !f.corners.is_empty() && f.beside(at) <= far)
                .collect(),
        }
    }
    /// The floor below a place, near a height. Beyond the edge of the floor
    /// the height stays what it is.
    pub fn on(&self, p: Pos, height: f32) -> Pos {
        let mut best = (f32::MAX, height);
        for f in &self.faces {
            if f.beside(p) > 0.5 {
                continue;
            }
            let q = f.project([p[0], p[1], height]);
            if (q[0] - p[0]).hypot(q[1] - p[1]) > 1.5 {
                continue;
            }
            let off = (q[2] - height).abs();
            if off < best.0 {
                best = (off, q[2]);
            }
        }
        let z = if best.0 < METRE * 2. { best.1 } else { height };
        [p[0], p[1], z]
    }
    fn round(&self, at: Pos, radius: f32, pieces: usize) -> Vec<Pos> {
        (0..pieces)
            .map(|k| {
                let a = k as f32 / pieces as f32 * std::f32::consts::TAU;
                self.on(around(at, a, radius), at[2])
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> CameraFrame {
        CameraFrame {
            pos: [0., -400., 300.],
            right: [1., 0., 0.],
            up: [0., 0.6, 0.8],
            forward: [0., 0.8, -0.6],
        }
    }

    #[test]
    fn a_ring_climbs_the_slope_it_lies_on() {
        let mut map = nav::Map::rooms(&[(-300., 0., 300.), (0., 200., 300.)], &[(0, 1, 0., 300.)]);
        let up = &mut map.faces[1];
        (up.corners[1][2], up.corners[2][2], up.centre[2]) = (100., 100., 50.);
        let at = [0., 0., 0.];
        let floor = Floor::near(&map, at, 60.);
        let ring = floor.round(at, 40., PIECES);
        for p in &ring {
            let height = p[0].max(0.) * 0.5;
            assert!((p[2] - height).abs() < 0.6, "{p:?}");
        }
        assert!(ring.iter().any(|p| p[2] > 15.));
    }

    #[test]
    fn a_line_is_as_thin_far_away_as_it_is_near() {
        let camera = camera();
        for y in [0., 600.] {
            let mut marks = Marks {
                per: 0.001,
                ..Marks::default()
            };
            marks.line(vec![[-50., y, 0.], [50., y, 0.]], 0xffffffff, 3.);
            let mut arena = FrameArena::default();
            let start = arena.mark();
            marks.draw(&mut arena, &camera);
            let polys = arena.since(start);
            let mut high = [f64::MAX, f64::MIN];
            for k in 0..polys.len() {
                for v in arena.polygon(polys, k) {
                    let e = camera.eye(v.pos);
                    let at = e[1] / e[2] / 0.001;
                    high = [high[0].min(at), high[1].max(at)];
                }
            }
            let wide = high[1] - high[0];
            // A little wider toward the edge of the picture.
            assert!((7.6..8.5).contains(&wide), "{wide}");
        }
    }

    #[test]
    fn the_dots_of_a_way_stay_while_somebody_walks_it() {
        let map = nav::Map::practice_floor();
        let at = [0., 0., 0.];
        let floor = Floor::near(&map, at, 500.);
        let way = [[200., 0., 0.]];
        let places = |from: Pos| {
            let mut m = Marks::default();
            m.dots_along(&floor, from, &way, 0xffffffff);
            m.dots.iter().map(|d| d.at).collect::<Vec<_>>()
        };
        let (all, later) = (places(at), places([53., 0., 0.]));
        assert!(later.len() < all.len());
        for (a, b) in all.iter().zip(&later) {
            assert!((0..3).all(|k| (a[k] - b[k]).abs() < 0.01), "{a:?} {b:?}");
        }
    }
}
