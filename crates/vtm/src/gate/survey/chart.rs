//! The map of a level, seen from above: its floor by height, walls and water, the windows with the way their light
//! falls, every lamp in its own colour, and the spots the camera takes its pictures from.
use super::canvas::{Canvas, Colour, Dot, rgb};
use super::letters;
use super::openings::Opening;
use super::plan::{Kind, Piece, Plan, along, metres};
use super::{METRE, Pos, things};
use crate::scene3d::atmosphere;
use render::atmosphere::Plume;

/// Dots on the long side of a picture, and the least on the other one.
const LONG: f32 = 1600.;
const SHORT: [f32; 2] = [900., 420.];
/// Room for coordinates, title and legend: left, top, right, bottom.
const EDGE: [f32; 4] = [50., 64., 16., 70.];
/// The floor on the map goes on this far around what the party can reach.
const AROUND: f32 = 2.5 * METRE;
/// Lines every ten metres.
const GRID: f32 = 10. * METRE;

const NIGHT: Colour = rgb(0x14161b);
const LEDGE: Colour = rgb(0x22252b);
const LOW: Colour = rgb(0x3d4452);
const HIGH: Colour = rgb(0xa39a86);
const WALL: Colour = rgb(0x050608);
const WATER: Colour = rgb(0x2f6fb5);
const THING: Colour = rgb(0xc9bfae);
const DOOR: Colour = rgb(0xb0703a);
const SKY: Colour = rgb(0xeaf6ff);
const PANE: Colour = rgb(0xffdf80);
const FRONT: Colour = rgb(0xff9440);
const PANEL: Colour = rgb(0x5ff0e0);
const FIRE: Colour = rgb(0xff6a20);
const ARRIVAL: Colour = rgb(0x5be37a);
const EXIT: Colour = rgb(0xff5a5a);
const VIEW: Colour = rgb(0x4aa8ff);
const PAPER: Colour = rgb(0xe8e6e0);
const FAINT: Colour = rgb(0x8d929c);

/// Where the things of a level lie on its picture.
#[derive(Clone, Copy)]
struct Map<'a> {
    plan: &'a Plan,
    /// None when one map shows the whole level.
    storey: Option<usize>,
    lo: [f32; 2],
    hi: [f32; 2],
    /// Dots for a unit of the game.
    scale: f32,
    corner: Dot,
    /// Dots of the whole picture each way.
    size: Dot,
}

struct Sheet<'a> {
    map: Map<'a>,
    canvas: Canvas,
}

fn mix(a: Colour, b: Colour, t: f32) -> Colour {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t.clamp(0., 1.))
}

/// Heading 0 looks up on the map, 90 to the left.
fn ahead(heading: f32) -> Dot {
    let (s, c) = heading.to_radians().sin_cos();
    [-s, -c]
}
fn go(at: Dot, d: Dot, by: f32) -> Dot {
    [at[0] + d[0] * by, at[1] + d[1] * by]
}

/// Where a steep face stands on the plan, and its lowest and highest point on the way from one end to the other.
struct Wall {
    ends: [[f32; 2]; 2],
    heights: Vec<[f32; 2]>,
    normal: [f32; 2],
}

/// Places along a wall that are looked at one by one.
const STEPS: usize = 6;

impl Wall {
    fn of(piece: &Piece) -> Option<Self> {
        let [nx, ny, nz] = piece.normal;
        let long = nx.hypot(ny);
        if nz.abs() > 0.5 || long < 0.1 {
            return None;
        }
        let along = [-ny / long, nx / long];
        let across = |p: &Pos| p[0] * along[0] + p[1] * along[1];
        let by = |a: &&Pos, b: &&Pos| across(a).total_cmp(&across(b));
        let first = piece.corners.iter().min_by(by)?;
        let last = piece.corners.iter().max_by(by)?;
        let (from, to) = (across(first), across(last));
        if to - from < 1. {
            return None;
        }
        let heights = (0..STEPS).map(|i| {
            let at = from + (to - from) * (i as f32 + 0.5) / STEPS as f32;
            let next = piece.corners.iter().cycle().skip(1);
            let mut span = [f32::MAX, f32::MIN];
            for (a, b) in piece.corners.iter().zip(next) {
                let (s, t) = (across(a), across(b));
                if (s <= at) != (t <= at) {
                    let z = a[2] + (at - s) / (t - s) * (b[2] - a[2]);
                    span = [span[0].min(z), span[1].max(z)];
                }
            }
            span
        });
        Some(Self {
            ends: [[first[0], first[1]], [last[0], last[1]]],
            heights: heights.collect(),
            normal: [nx / long, ny / long],
        })
    }
    fn at(&self, t: f32) -> [f32; 2] {
        let [a, b] = self.ends;
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }
}

impl<'a> Map<'a> {
    fn new(plan: &'a Plan, storey: Option<usize>) -> Option<Self> {
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        let mut grow = |p: &[f32; 2], by: f32| {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k] - by);
                hi[k] = hi[k].max(p[k] + by);
            }
        };
        for (p, face) in plan.ground.floors() {
            if plan.reached[face] && storey.is_none_or(|s| plan.storey(p[2]) == s) {
                grow(&[p[0], p[1]], AROUND);
            }
        }
        if lo[0] > hi[0] {
            return None;
        }
        // Lamps and windows on the walls around the floor belong to it.
        let marks = plan.room.lights.iter().map(|l| l.at);
        for p in marks.chain(plan.openings.iter().map(|o| o.at)) {
            let near = (0..2).all(|k| lo[k] - 4. * METRE < p[k] && p[k] < hi[k] + 4. * METRE);
            if near && plan.is_on(storey, p) {
                let edge = |k: usize| p[k].clamp(lo[k], hi[k]) == p[k];
                if !(edge(0) && edge(1)) {
                    for k in 0..2 {
                        lo[k] = lo[k].min(p[k] - 30.);
                        hi[k] = hi[k].max(p[k] + 30.);
                    }
                }
            }
        }
        let [left, top, right, bottom] = EDGE;
        let size = [hi[0] - lo[0], hi[1] - lo[1]];
        let scale = ((LONG - left - right) / size[0]).min((LONG - top - bottom) / size[1]);
        let inner = size.map(|v| v * scale);
        let wide = (inner[0] + left + right).max(SHORT[0]);
        let high = (inner[1] + top + bottom).max(SHORT[1]);
        let corner = [
            left + 0.5 * (wide - left - right - inner[0]),
            top + 0.5 * (high - top - bottom - inner[1]),
        ];
        Some(Self {
            plan,
            storey,
            lo,
            hi,
            scale,
            corner,
            size: [wide.round(), high.round()],
        })
    }

    fn dot(&self, x: f32, y: f32) -> Dot {
        [
            self.corner[0] + (x - self.lo[0]) * self.scale,
            self.corner[1] + (self.hi[1] - y) * self.scale,
        ]
    }
    fn mark(&self, p: Pos) -> Dot {
        self.dot(p[0], p[1])
    }
    /// Whether a dot lies on the map and not on its edge.
    fn inside(&self, [x, y]: Dot) -> bool {
        let [left, top, right, bottom] = EDGE;
        let [wide, high] = self.size;
        (left - 4. ..wide - right + 4.).contains(&x) && (top - 4. ..high - bottom + 4.).contains(&y)
    }
    fn here(&self, p: Pos) -> bool {
        self.plan.is_on(self.storey, p) && self.inside(self.mark(p))
    }

    /// The same as `here` for something that stands on the floor.
    fn on(&self, p: Pos) -> bool {
        self.here(along(p, [0., 0., 1.], 10.))
    }

    /// Height of the floor in front of a wall.
    fn floor_at(&self, [x, y]: [f32; 2], high: f32) -> Option<f32> {
        let ground = &self.plan.ground;
        let cell = [x - ground.lo[0], y - ground.lo[1]].map(|v| (v / super::rooms::CELL) as i32);
        (0_i32..3).find_map(|ring| {
            let mut best = None::<f32>;
            for dy in -ring..=ring {
                for dx in -ring..=ring {
                    let floors = ground.cell(cell[0] + dx, cell[1] + dy).iter();
                    let own = floors.filter(|(z, _)| {
                        *z < high && self.storey.is_none_or(|s| self.plan.storey(*z) == s)
                    });
                    let top = own.map(|(z, _)| *z).fold(f32::MIN, f32::max);
                    if top > f32::MIN && best.is_none_or(|b| top > b) {
                        best = Some(top);
                    }
                }
            }
            best
        })
    }
}

impl Sheet<'_> {
    /// Everything one can stand on or lay something on, the higher faces over the lower ones, and the water.
    fn floors(&mut self) {
        let map = self.map;
        let plan = map.plan;
        let own = |z: f32| map.storey.is_none_or(|s| plan.storey(z) == s);
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for (p, face) in plan.ground.floors() {
            if plan.reached[face] && own(p[2]) {
                low = low.min(p[2]);
                high = high.max(p[2]);
            }
        }
        // A flat floor gets the shade between low and high.
        let spread = (high - low).max(4. * METRE);
        let middle = 0.5 * (low + high);
        let shade = |z: f32| mix(LOW, HIGH, 0.5 + (z - middle) / spread);
        // Ledges and roofs first, then floor nobody reaches, then the floor of the party.
        let rank = |p: &Piece| match p.floor.and_then(|f| plan.reached.get(f)) {
            _ if p.kind == Kind::Water => 3,
            Some(true) => 2,
            Some(false) => 1,
            None => 0,
        };
        let up = |p: &&Piece| p.normal[2] > 0.3 && p.kind != Kind::Void;
        let mut faces = plan.pieces.iter().filter(up).collect::<Vec<_>>();
        faces.sort_by_key(|p| rank(p));
        let wide = self.canvas.wide;
        let mut depth = vec![f32::MIN; wide * self.canvas.high];
        let (corner, scale) = (map.corner, map.scale);
        let (left, top) = (map.lo[0], map.hi[1]);
        let mut before = 0;
        for p in faces {
            let rank = rank(p);
            let z = p.corners.iter().map(|c| c[2]).fold(f32::MIN, f32::max);
            let level = plan.storey(z);
            let below = map.storey.is_some_and(|s| level < s);
            if map.storey.is_some_and(|s| level > s) {
                continue;
            }
            // Floors cover whatever roof or arch is above them.
            if rank != before && rank < 3 {
                depth.fill(f32::MIN);
                before = rank;
            }
            let dots = p.corners.iter().map(|c| {
                [
                    corner[0] + (c[0] - left) * scale,
                    corner[1] + (top - c[1]) * scale,
                ]
            });
            let dots = dots.collect::<Vec<_>>();
            let ([cx, cy, cz], [nx, ny, nz]) = (p.corners[0], p.normal);
            self.canvas.area(&dots, |x, y| {
                let px = left + (x as f32 + 0.5 - corner[0]) / scale;
                let py = top - (y as f32 + 0.5 - corner[1]) / scale;
                let z = cz - ((px - cx) * nx + (py - cy) * ny) / nz;
                let seen = &mut depth[y * wide + x];
                if z < *seen - if rank == 3 { 6. } else { 0. } {
                    return None;
                }
                *seen = z;
                let share = if below { 0.35 } else { 1. };
                Some(match rank {
                    3 => (WATER, 0.7 * share),
                    2 => (shade(z), share),
                    1 => (mix(NIGHT, shade(z), 0.35), share),
                    _ => (LEDGE, share),
                })
            });
        }
    }

    /// Walls as a cut at the height of the chest shows them, and thin what one looks over.
    fn walls(&mut self) {
        let map = self.map;
        for wall in map.plan.pieces.iter().filter_map(Wall::of) {
            for (i, [low, high]) in wall.heights.iter().enumerate() {
                let step = |t: usize| wall.at(t as f32 / STEPS as f32);
                let (a, b) = (step(i), step(i + 1));
                let front = [0, 1].map(|k| 0.5 * (a[k] + b[k]) + 15. * wall.normal[k]);
                let Some(floor) = map.floor_at(front, *high) else {
                    continue;
                };
                let (thick, share) = if *low < floor + 70. && *high > floor + 60. {
                    (3.2, 1.)
                } else if *low < floor + 20. && *high > floor + 14. {
                    (1.2, 0.55)
                } else {
                    continue;
                };
                let (a, b) = (map.dot(a[0], a[1]), map.dot(b[0], b[1]));
                if map.inside(a) || map.inside(b) {
                    self.canvas.line(a, b, thick, WALL, share);
                }
            }
        }
    }

    fn grid(&mut self) {
        let map = self.map;
        let [left, top, right, bottom] = EDGE;
        let (wide, high) = (self.canvas.wide as f32, self.canvas.high as f32);
        let end = [left - 4., wide - right + 4.];
        let (roof, ground) = (top - 4., high - bottom + 4.);
        let world = [
            map.lo[0] - (map.corner[0] - end[0]) / map.scale,
            map.lo[0] + (end[1] - map.corner[0]) / map.scale,
            map.hi[1] - (ground - map.corner[1]) / map.scale,
            map.hi[1] + (map.corner[1] - roof) / map.scale,
        ];
        // Small levels get lines every two metres as well.
        let fine = 0.2 * GRID * map.scale > 60.;
        for (step, share) in [(0.2 * GRID, 0.05), (GRID, 0.16)] {
            if step < GRID && !fine {
                continue;
            }
            let count = |from: f32, to: f32| (from / step).ceil() as i32..=(to / step) as i32;
            for i in count(world[0], world[1]) {
                let x = map.dot(i as f32 * step, 0.)[0];
                self.canvas.line([x, roof], [x, ground], 1., PAPER, share);
                if step == GRID {
                    self.number(i as f32 * step, |w| [x - 0.5 * w, ground + 5.]);
                }
            }
            for i in count(world[2], world[3]) {
                let y = map.dot(0., i as f32 * step)[1];
                self.canvas.line([end[0], y], [end[1], y], 1., PAPER, share);
                if step == GRID {
                    self.number(i as f32 * step, |w| [end[0] - w - 5., y - 4.]);
                }
            }
        }
        self.canvas
            .frame([end[0], roof], [end[1], ground], 1., FAINT, 0.4);
    }
    fn number(&mut self, value: f32, place: impl Fn(f32) -> Dot) {
        let text = format!("{}", value.round() as i32);
        let [x, y] = place(letters::width(&text) as f32);
        self.canvas.text([x as i32, y as i32], 1, &text, FAINT);
    }

    fn things(&mut self) {
        let map = self.map;
        let plan = map.plan;
        for p in &plan.furniture.props {
            let door = p.name.contains("door");
            // Trees and whole house fronts would only fill the map.
            let large = p.size[..2].iter().any(|v| *v > 8. * METRE);
            if large || !map.on(p.foot()) {
                continue;
            }
            let telling = things::telling(&p.name).is_some_and(|(_, worth)| worth >= 0.4);
            let (colour, share) = match () {
                () if door => (DOOR, 0.9),
                () if telling => (THING, 0.6),
                () => (THING, 0.22),
            };
            let dots = p.corners.map(|[x, y]| map.dot(x, y));
            for (a, b) in dots.iter().zip(dots.iter().cycle().skip(1)) {
                self.canvas.line(*a, *b, 1., colour, share);
            }
        }
        for t in &plan.world.things {
            if t.thing_type != 2 || !t.tmpl.contains("door") || !map.here(t.position) {
                continue;
            }
            let at = map.mark(t.position);
            self.canvas.disc(at, 3., DOOR, 1.);
        }
    }

    fn openings(&mut self) {
        let map = self.map;
        let plan = map.plan;
        let light = plan.daylight();
        for o in plan.openings.iter().rev().filter(|o| !o.flat()) {
            if !map.here(along(o.at, o.normal, 30.)) {
                continue;
            }
            let [a, b] = o.ends().map(|[x, y]| map.dot(x, y));
            let at = map.mark(o.at);
            let into = [o.normal[0], -o.normal[1]];
            match (o.kind, o.sky, light) {
                (_, true, Some(light)) => {
                    // The arrow ends where the light meets the floor.
                    let from = along(o.at, o.normal, 6.);
                    let far = plan
                        .walls
                        .hit(from, light, 2500.)
                        .map_or(500., |h| h.distance);
                    let end = map.mark(along(from, light, far));
                    self.canvas.line(a, b, 6., SKY, 1.);
                    if map.inside(end) {
                        self.canvas.arrow(at, end, 1.6, SKY, 0.75);
                    }
                }
                (Kind::Front, ..) => self.canvas.line(a, b, 4., FRONT, 0.95),
                (Kind::Panel, ..) => self.canvas.line(a, b, 4., PANEL, 0.95),
                _ => {
                    self.canvas.line(a, b, 4., PANE, 0.95);
                    self.canvas.arrow(at, go(at, into, 12.), 1.2, PANE, 0.8);
                }
            }
        }
        // Glowing ceilings and skylights are seen from below.
        for o in plan.openings.iter().filter(|o| o.flat()) {
            if map.here(along(o.at, o.normal, 30.)) {
                let (a, b) = (map.dot(o.lo[0], o.hi[1]), map.dot(o.hi[0], o.lo[1]));
                let colour = if o.sky { SKY } else { PANEL };
                self.canvas.frame(a, b, 1.6, colour, 0.8);
            }
        }
    }

    /// What the look of the level adds besides lamps.
    fn look(&mut self) {
        let map = self.map;
        let style = map.plan.room.style.clone();
        for (z, i) in style.zones.iter().zip(1..) {
            let middle: Pos = std::array::from_fn(|k| 0.5 * (z.lo[k] + z.hi[k]));
            if map.plan.is_on(map.storey, middle) {
                let (a, b) = (map.dot(z.lo[0], z.hi[1]), map.dot(z.hi[0], z.lo[1]));
                let colour = z.colour.map(f32::sqrt);
                self.canvas.frame(a, b, 1.2, colour, 0.6);
                let name = format!("ZONE {i}");
                let [x, y] = go(a, [1., 1.], 4.);
                self.canvas.text([x as i32, y as i32], 1, &name, colour);
            }
        }
        let shafts = style
            .shafts
            .iter()
            .map(|s| (s.at, s.toward, s.length, s.colour));
        let beams = style
            .beams
            .iter()
            .map(|b| (b.at, b.toward, b.length, b.colour));
        for (at, toward, length, colour) in shafts.chain(beams) {
            let long = toward.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-3);
            if map.here(at) {
                let end = map.mark(along(at, toward, length / long));
                let colour = colour.map(f32::sqrt);
                self.canvas.arrow(map.mark(at), end, 2.4, colour, 0.7);
            }
        }
    }

    fn frames(&mut self) {
        let map = self.map;
        let plan = map.plan;
        for v in plan.views.iter().filter(|v| map.on(v.at)) {
            let Some(corners) = v.frame() else { continue };
            let dots = corners.map(|[x, y]| map.dot(x, y));
            for (a, b) in dots.iter().zip(dots.iter().cycle().skip(1)) {
                self.canvas.line(*a, *b, 1., VIEW, 0.3);
            }
        }
    }
    fn lamps(&mut self) {
        let map = self.map;
        let plan = map.plan;
        let own = plan.room.lights.iter().zip(&plan.lamps).enumerate();
        let own = own.filter(|(_, (l, _))| map.here(l.at)).collect::<Vec<_>>();
        for (_, (l, _)) in &own {
            let colour = l.colour.map(|v| v.max(0.).sqrt());
            let radius = 0.5 * l.reach * map.scale;
            self.canvas.ring(map.mark(l.at), radius, 1., colour, 0.3);
            if let Some(c) = l.cone {
                let end = map.mark(along(l.at, c.direction, 0.5 * l.reach));
                self.canvas.arrow(map.mark(l.at), end, 1.2, colour, 0.5);
            }
        }
        for (_, (l, label)) in &own {
            let (at, colour) = (map.mark(l.at), l.colour.map(|v| v.max(0.).sqrt()));
            if l.power < 0. {
                self.canvas.disc(at, 5., WALL, 1.);
                self.canvas.ring(at, 5., 1.5, colour, 1.);
            } else if label.name == atmosphere::UNSEEN {
                self.canvas.disc(at, 4.5, WALL, 0.6);
                self.canvas.ring(at, 4., 2., colour, 1.);
            } else {
                self.canvas.disc(at, 6.5, WALL, 0.8);
                self.canvas.disc(at, 5., colour, 1.);
                if label.line == "look" {
                    self.canvas.ring(at, 8., 1.2, PAPER, 1.);
                }
            }
            self.canvas.keep(at, 5.);
        }
        for (kind, at) in &plan.room.plumes {
            if *kind == Plume::Chimney || !map.here(*at) {
                continue;
            }
            let at = map.mark(*at);
            let colour = if *kind == Plume::Steam { FAINT } else { FIRE };
            self.canvas.disc(at, 8., WALL, 0.8);
            self.canvas.disc(at, 6.5, colour, 1.);
            self.canvas.disc(at, 3., PANE, 1.);
            self.canvas.keep(at, 6.);
        }
    }

    fn ways(&mut self) {
        let map = self.map;
        let plan = map.plan;
        // The companions stand beside the leader.
        for w in plan.ways.iter().filter(|w| map.on(w.at)) {
            self.canvas.disc(map.mark(w.at), 2.5, ARRIVAL, 0.6);
        }
        for w in plan.gates().filter(|w| map.on(w.at)) {
            let at = map.mark(w.at);
            let colour = if w.to.is_empty() { ARRIVAL } else { EXIT };
            self.canvas.disc(at, 7., WALL, 0.8);
            self.canvas
                .arrow(at, go(at, ahead(w.heading), 22.), 2., colour, 1.);
            self.canvas.disc(at, 5.5, colour, 1.);
            self.canvas.keep(at, 6.);
        }
    }
    fn views(&mut self) {
        let map = self.map;
        let plan = map.plan;
        for (i, v) in plan.views.iter().enumerate() {
            if !map.on(v.at) {
                continue;
            }
            let at = map.mark(v.at);
            let tip = go(at, ahead(v.heading), 52.);
            self.canvas.arrow(at, tip, 3.5, VIEW, 1.);
            self.canvas.disc(at, 13., WALL, 0.9);
            self.canvas.disc(at, 11.5, VIEW, 1.);
            // Points of automatic files begin with their number.
            let digits = v.name.split('-').next().unwrap_or_default();
            let text = if digits.parse::<u8>().is_ok() {
                digits.to_owned()
            } else {
                i.to_string()
            };
            let wide = letters::width(&text) as f32 * 2.;
            let place = [at[0] - 0.5 * wide + 1., at[1] - 7.];
            self.canvas
                .text(place.map(|v| v as i32), 2, &text, rgb(0xffffff));
            self.canvas.keep(at, 12.);
        }
    }

    fn labels(&mut self) {
        let map = self.map;
        let plan = map.plan;
        for w in plan.gates().filter(|w| map.on(w.at)) {
            let (text, colour) = if w.to.is_empty() {
                (format!("A{}", w.key), ARRIVAL)
            } else {
                (format!("{} >{}", w.key, w.to.join(", ")), EXIT)
            };
            let at = map.mark(w.at);
            if !self.canvas.label(at, 10., 2, &text, colour) {
                self.canvas.label(at, 10., 1, &text, colour);
            }
        }
        for (r, i) in plan.rooms.iter().zip(1..) {
            if r.area > 4. && map.on(r.middle) {
                let (at, text) = (map.mark(r.middle), format!("R{i}"));
                if !self.canvas.label(at, 0., 2, &text, PAPER) {
                    self.canvas.label(at, 16., 2, &text, PAPER);
                }
            }
        }
        let lights = plan.room.lights.iter().enumerate();
        for (i, l) in lights.filter(|(_, l)| map.here(l.at)) {
            let (at, text) = (map.mark(l.at), i.to_string());
            let colour = mix(l.colour.map(|v| v.max(0.).sqrt()), PAPER, 0.35);
            if !self.canvas.label(at, 8., 2, &text, colour) {
                self.canvas.label(at, 7., 1, &text, colour);
            }
        }
        self.opening_labels('W', Kind::Glass, SKY);
        self.opening_labels('F', Kind::Front, FRONT);
        self.opening_labels('P', Kind::Panel, PANEL);
        for p in &plan.furniture.props {
            let telling = things::telling(&p.name).filter(|(_, worth)| *worth >= 0.8);
            if let Some((word, _)) = telling
                && map.on(p.foot())
            {
                let at = map.mark(p.middle());
                self.canvas.label(at, 0., 1, &word.to_uppercase(), THING);
            }
        }
    }
    fn opening_labels(&mut self, letter: char, kind: Kind, colour: Colour) {
        let map = self.map;
        let plan = map.plan;
        let own = plan.openings.iter().filter(|o| o.kind == kind);
        let here = |(_, o): &(usize, &Opening)| map.here(along(o.at, o.normal, 30.));
        let own = own.enumerate().filter(here).collect::<Vec<_>>();
        for (i, o) in own {
            // Outside of the wall the label is out of the way of what stands in the room.
            let at = go(map.mark(o.at), [-o.normal[0], o.normal[1]], 6.);
            let scale = if o.sky { 2 } else { 1 };
            self.canvas
                .label(at, 6., scale, &format!("{letter}{}", i + 1), colour);
        }
    }

    fn title(&mut self) {
        let map = self.map;
        let plan = map.plan;
        let storey = map.storey.map_or(String::new(), |s| {
            format!(", STOREY {} OF {}", s + 1, plan.cuts.len() + 1)
        });
        let text = format!("{} {}{storey}", plan.job.number, plan.name);
        self.canvas.text([12, 8], 3, &text, PAPER);
        let [lo, hi] = [map.lo, map.hi];
        let size = [0, 1].map(|k| metres(hi[k] - lo[k]).round());
        let style = &plan.room.style;
        let text = format!(
            "{}  MAP {} X {} M, LINES EVERY 10 M, +Y IS UP  LOOK: {} LAMPS, {} SHAFTS, {} BEAMS, {} ZONES",
            plan.job.map,
            size[0],
            size[1],
            style.lights.len(),
            style.shafts.len(),
            style.beams.len(),
            style.zones.len(),
        );
        self.canvas.text([12, 38], 1, &text, FAINT);
        let legend = [
            (LOW, "LOW FLOOR"),
            (HIGH, "HIGH FLOOR"),
            (WALL, "WALL"),
            (WATER, "WATER"),
            (SKY, "W SKY WINDOW, ARROW: WHERE ITS LIGHT FALLS"),
            (PANE, "W OTHER WINDOW"),
            (FRONT, "F SHOP FRONT OR SIGN"),
            (PANEL, "P GLOWING PANEL"),
            (
                PAPER,
                "LAMP WITH INDEX AND HALF ITS REACH, HOLLOW: NO FIXTURE, DOUBLE: FROM THE LOOK",
            ),
            (FIRE, "FIRE"),
            (DOOR, "DOOR"),
            (ARRIVAL, "A ARRIVAL"),
            (EXIT, "EXIT"),
            (VIEW, "VIEW AND ITS FLOOR"),
        ];
        let start = [12, self.canvas.high as i32 - 40];
        let [mut x, mut y] = start;
        for (colour, text) in legend {
            let wide = letters::width(text) as i32 + 26;
            if x + wide > self.canvas.wide as i32 {
                (x, y) = (start[0], y + 13);
            }
            let at = [x as f32 + 4., y as f32 + 3.5];
            self.canvas.disc(at, 5., FAINT, 0.7);
            self.canvas.disc(at, 4., colour, 1.);
            self.canvas.text([x + 12, y], 1, text, FAINT);
            x += wide;
        }
    }

    fn draw(mut self) -> Result<Vec<u8>, String> {
        self.floors();
        self.walls();
        self.grid();
        self.things();
        self.frames();
        self.look();
        self.openings();
        self.lamps();
        self.ways();
        self.views();
        self.labels();
        self.title();
        self.canvas.png()
    }
}

impl Plan {
    /// Whether something above the floor belongs to a storey.
    fn is_on(&self, storey: Option<usize>, p: Pos) -> bool {
        storey.is_none_or(|s| {
            let floor = self.ground.under(p).map_or(p[2], |(z, _)| z);
            self.storey(floor) == s
        })
    }
}

/// The number of its storey, if the level has more than one, and the bytes of the picture.
type Chart = (Option<usize>, Vec<u8>);

/// One map, or one for each storey.
pub(super) fn charts(plan: &Plan) -> Result<Vec<Chart>, String> {
    let storeys = match plan.cuts.len() {
        0 => vec![None],
        cuts => (0..=cuts).map(Some).collect(),
    };
    let maps = storeys.into_iter().filter_map(|s| Map::new(plan, s));
    let sheets = maps.map(|map| {
        let [wide, high] = map.size.map(|v| v as usize);
        let canvas = Canvas::new(wide, high, NIGHT);
        let picture = Sheet { map, canvas }.draw()?;
        Ok((map.storey.map(|s| s + 1), picture))
    });
    sheets.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_knows_how_high_it_is_along_its_way() {
        let piece = |corners: Vec<Pos>, normal| Piece {
            corners,
            normal,
            material: 0,
            kind: Kind::Plain,
            floor: None,
            thin: false,
        };
        let gable = vec![
            [0., 5., 0.],
            [60., 5., 0.],
            [60., 5., 90.],
            [30., 5., 120.],
            [0., 5., 90.],
        ];
        let wall = Wall::of(&piece(gable, [0., -1., 0.])).unwrap();
        assert_eq!(wall.ends, [[0., 5.], [60., 5.]]);
        assert_eq!(wall.at(0.5), [30., 5.]);
        for (i, [low, high]) in wall.heights.iter().enumerate() {
            let x = (i as f32 + 0.5) * 60. / STEPS as f32;
            assert!(low.abs() < 0.01);
            assert!((high - (120. - (x - 30.).abs())).abs() < 0.1, "{x} {high}");
        }
        let floor = vec![[0., 0., 0.], [60., 0., 0.], [60., 60., 0.]];
        assert!(Wall::of(&piece(floor, [0., 0., 1.])).is_none());
    }

    #[test]
    fn arrows_point_the_way_the_camera_looks() {
        let close = |a: Dot, b: Dot| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
        // The first row of a picture is at the top, so up is against the second axis.
        assert!(close(ahead(0.), [0., -1.]) && close(ahead(90.), [-1., 0.]));
        assert!(close(ahead(270.), [1., 0.]));
    }
}
