//! The windows of a street. The pictures on its walls say where there is glass, see `pictures`.
//! This finds every such place in a level, gives it a room and settles who is at home. The same
//! panes then throw the light of their rooms into the street.
mod pictures;

use super::super::glow::{self, Panel, PanelKind, Shining};
use super::{Interior, Point, World, gather};
use pictures::{Held, PICTURES};
use render::cast::Walls;
use render::style::METRE;
use render::windows::{Age, Hold, Homes, Pane};
use vtm_formats::world::nil::Level;
use vtm_game::services::codex::thing_type;

/// Smaller panes are left as they are painted.
const SMALL: f32 = 0.35 * METRE;
/// Pieces of glass that touch are one window up to this size.
const LARGE: f32 = 4.5 * METRE;
/// Two walls closer than this are one, and so are two places on it.
const SAME: f32 = 4.;
/// A window that looks at a wall closer than this has no street before it.
const FREE: f32 = 1.1 * METRE;
/// A light this close before the glass of a window belongs to it, whatever stands below.
const BEFORE: f32 = 1.2 * METRE;
/// No light of a window reaches a street from higher than this.
const HIGH: f32 = 6. * METRE;
/// Nobody stands at a window this close to a place where the story goes on.
const QUIET: f32 = 6. * METRE;
/// Somebody stands behind one lit window in this many.
const FIGURES: usize = 20;
/// One lit room in this many has a hearth or a television instead of a lamp.
const HEARTHS: usize = 4;
/// The light of a television.
const SCREEN: [f32; 3] = [0.42, 0.68, 1.];
/// Panes on one wall throw one light up to this width and height together.
const ONE: [f32; 2] = [5. * METRE, 3. * METRE];
/// A surface this close to a pane is the pane itself.
const OWN: f64 = METRE as f64;

/// A wall as whoever stands before it sees it.
#[derive(Clone, Copy, Debug)]
struct Wall {
    right: Point,
    up: Point,
    out: Point,
    deep: f32,
}

impl Wall {
    /// `None` for floors and roofs.
    fn new(out: Point, at: Point) -> Option<Self> {
        let up = unit([-out[0] * out[2], -out[1] * out[2], 1. - out[2] * out[2]])?;
        (out[2].abs() < 0.5).then_some(Self {
            right: cross(up, out),
            up,
            out,
            deep: dot(at, out),
        })
    }

    fn on(&self, p: Point) -> [f32; 2] {
        [dot(p, self.right), dot(p, self.up)]
    }

    fn point(&self, [x, y]: [f32; 2], out: f32) -> Point {
        std::array::from_fn(|k| {
            self.right[k] * x + self.up[k] * y + self.out[k] * (self.deep + out)
        })
    }

    fn same(&self, other: &Self) -> bool {
        dot(self.out, other.out) > 0.999 && (self.deep - other.deep).abs() < SAME
    }
}

/// Left, bottom, right and top on a wall.
type Rect = [f32; 4];

fn size(r: Rect) -> [f32; 2] {
    [r[2] - r[0], r[3] - r[1]]
}
fn middle(r: Rect) -> [f32; 2] {
    [(r[0] + r[2]) / 2., (r[1] + r[3]) / 2.]
}
fn both(a: Rect, b: Rect) -> Rect {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// How a picture lies on a wall: where its lower left corner is, and how far it reaches. A
/// mirrored one reaches to the left.
#[derive(Clone, Copy, Debug)]
struct Sheet {
    from: [f32; 2],
    size: [f32; 2],
}

impl Sheet {
    /// `None` if the picture hangs askew.
    fn new(at: &[[f32; 2]], uv: &[[f32; 2]]) -> Option<Self> {
        let side = |v: &[[f32; 2]], k: usize| [v[k][0] - v[0][0], v[k][1] - v[0][1]];
        let turn = |a: [f32; 2], b: [f32; 2]| a[0] * b[1] - a[1] * b[0];
        let area = |k: &usize| turn(side(uv, *k - 1), side(uv, *k)).abs();
        let k = (2..uv.len()).max_by(|a, b| area(a).total_cmp(&area(b)))?;
        let ([p, q], [s, t]) = (
            [side(at, k - 1), side(at, k)],
            [side(uv, k - 1), side(uv, k)],
        );
        let whole = turn(s, t);
        if whole.abs() < 1e-6 {
            return None;
        }
        // One picture along its own two sides.
        let u = [0, 1].map(|i| (p[i] * t[1] - q[i] * s[1]) / whole);
        let v = [0, 1].map(|i| (q[i] * s[0] - p[i] * t[0]) / whole);
        let straight = u[1].abs() < 0.1 * u[0].abs() && v[0].abs() < 0.1 * v[1];
        straight.then(|| Self {
            from: [0, 1].map(|i| at[0][i] - u[i] * uv[0][0] - v[i] * uv[0][1]),
            size: [u[0], v[1]],
        })
    }

    /// A part of the picture, given in shares from its left and from its top.
    fn part(&self, tile: [i32; 2], [left, top, right, bottom]: Rect) -> Rect {
        let x = [left, right].map(|s| self.from[0] + self.size[0] * (tile[0] as f32 + s));
        let y = [bottom, top].map(|s| self.from[1] + self.size[1] * (tile[1] as f32 + 1. - s));
        [x[0].min(x[1]), y[0], x[0].max(x[1]), y[1]]
    }
}

/// Glass on a wall.
#[derive(Clone, Debug)]
struct Glass {
    /// Its place in [`PICTURES`], and in the holes there.
    kind: usize,
    hole: usize,
    name: String,
    /// Painted with light behind it.
    painted: bool,
    wall: Wall,
    /// What the picture shows, and what the level shows of it.
    whole: Rect,
    rect: Rect,
    area: f32,
    /// The middle of the picture it belongs to.
    picture: [f32; 2],
    arch: f32,
    /// Half the width of a bar or of the lead.
    bar: f32,
    /// How wide and high one of its panes is.
    pane: [f32; 2],
}

impl Glass {
    fn joins(&self, other: &Self) -> bool {
        if (self.kind, self.hole) != (other.kind, other.hole) || !self.wall.same(&other.wall) {
            return false;
        }
        if !PICTURES[self.kind].holes.is_empty() {
            return near(middle(self.whole), middle(other.whole));
        }
        let (a, b) = (self.rect, other.rect);
        let touch = (0..2).all(|k| a[k] < b[k + 2] + SAME && b[k] < a[k + 2] + SAME);
        touch && size(both(a, b)).into_iter().all(|s| s < LARGE)
    }

    fn room_with(&self, other: &Self) -> bool {
        PICTURES[self.kind].shared
            && self.kind == other.kind
            && self.wall.same(&other.wall)
            && near(self.picture, other.picture)
    }

    fn lit_by(&self, light: Point) -> bool {
        let Wall { right, up, out, .. } = self.wall;
        let at = self.wall.point(middle(self.rect), 0.);
        hangs(light, at, [right, up, out], size(self.rect).map(|s| s / 2.))
    }
}

/// Whether a light hangs right before a piece of glass, given by its middle and half its size.
fn hangs(light: Point, glass: Point, [right, up, out]: [Point; 3], [w, h]: [f32; 2]) -> bool {
    let to = sub(light, glass);
    dot(to, right).abs() < w && dot(to, up).abs() < h && (0. ..BEFORE).contains(&dot(to, out))
}

/// Whether a light hangs right before one of the windows of a level.
pub(super) fn before(homes: &Homes, light: Point) -> bool {
    let hangs = |p: &Pane| hangs(light, p.at, [p.right, p.up, p.out()], p.half);
    homes.panes.iter().any(hangs)
}

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < SAME && (a[1] - b[1]).abs() < SAME
}

/// All glass of a level that belongs to a street.
fn glass(level: &Level) -> Vec<Glass> {
    let kinds = level.materials.iter().map(|m| {
        let name = String::from_utf8_lossy(m).to_ascii_lowercase();
        let name = name.rsplit(['/', '\\']).next()?;
        pictures::find(name).map(|(kind, lit)| (kind, lit, name.to_owned()))
    });
    let kinds: Vec<_> = kinds.collect();
    let mut found: Vec<Glass> = Vec::new();
    for (_, s, g, face, corners) in glow::faces(level) {
        let kind = usize::try_from(g.material)
            .ok()
            .and_then(|m| kinds.get(m)?.as_ref());
        let Some((kind, painted, name)) = kind.filter(|_| g.flags & glow::HIDDEN == 0) else {
            continue;
        };
        let points = corners
            .iter()
            .map(|c| s.vertices.get(usize::from(c.vertex)));
        let (Some(points), Some(plane)) = (
            points.collect::<Option<Vec<_>>>(),
            s.planes.get(usize::from(face.plane)),
        ) else {
            continue;
        };
        let wall = points.first().and_then(|p| Wall::new(plane.normal, **p));
        let Some(wall) = wall else {
            continue;
        };
        let shape: Vec<_> = points.iter().map(|p| wall.on(**p)).collect();
        let uv: Vec<_> = corners.iter().map(|c| c.uv).collect();
        for mut piece in pieces(*kind, wall, &shape, &uv) {
            piece.painted = *painted;
            piece.name.clone_from(name);
            // One piece can close the gap between two others.
            while let Some(k) = found.iter().position(|g| g.joins(&piece)) {
                let other = found.swap_remove(k);
                piece.area += other.area;
                piece.rect = both(piece.rect, other.rect);
            }
            found.push(piece);
        }
    }
    found.retain(|g| {
        let shown = if PICTURES[g.kind].holes.is_empty() {
            1.
        } else {
            let [w, h] = size(g.whole);
            g.area / (w * h)
        };
        shown > 0.5 && size(g.rect).into_iter().all(|s| s > SMALL)
    });
    // The order of the walls in the file must not matter.
    let key = |g: &Glass| g.wall.point(middle(g.rect), 0.).map(|c| c.round() as i32);
    found.sort_by_key(key);
    found
}

/// The glass that one face of a wall shows.
fn pieces(kind: usize, wall: Wall, shape: &[[f32; 2]], uv: &[[f32; 2]]) -> Vec<Glass> {
    let picture = &PICTURES[kind];
    let Some(sheet) = Sheet::new(shape, uv) else {
        return Vec::new();
    };
    let bar = |hole: usize| match picture.held(hole) {
        Held::Bars(_, s) | Held::Rounds(_, s) | Held::Diamonds(_, s) => s * sheet.size[0].abs(),
        _ => 0.,
    };
    let pane = |hole: usize, [w, h]: [f32; 2]| match picture.held(hole) {
        Held::Bars([x, y], _) | Held::Rounds([x, y], _) | Held::Diamonds([x, y], _) => {
            [w / f32::from(x), h / f32::from(y)]
        }
        _ => [w, h],
    };
    let glass = Glass {
        kind,
        hole: 0,
        name: String::new(),
        painted: false,
        wall,
        whole: bounds(shape),
        rect: bounds(shape),
        area: area(shape),
        picture: middle(bounds(shape)),
        arch: 0.,
        bar: bar(0),
        pane: pane(0, sheet.size.map(f32::abs)),
    };
    if picture.holes.is_empty() {
        return vec![glass];
    }
    let mut all = Vec::new();
    let range = bounds(uv).map(|v| v.clamp(-1000., 1000.));
    let tiles = |k: usize| (range[k] + 0.01).floor() as i32..(range[k + 2] - 0.01).ceil() as i32;
    for tile in tiles(1).flat_map(|y| tiles(0).map(move |x| [x, y])) {
        for (number, hole) in picture.holes.iter().enumerate() {
            let whole = sheet.part(tile, hole.frame);
            let shown = cut(shape.to_vec(), whole);
            if area(&shown) < 1. {
                continue;
            }
            all.push(Glass {
                hole: number,
                whole,
                rect: bounds(&shown),
                area: area(&shown),
                picture: middle(sheet.part(tile, [0., 0., 1., 1.])),
                arch: hole.arch * sheet.size[1],
                bar: bar(number),
                pane: pane(number, size(whole)),
                ..glass.clone()
            });
        }
    }
    all
}

/// The part of a flat shape within a rectangle.
fn cut(mut shape: Vec<[f32; 2]>, rect: Rect) -> Vec<[f32; 2]> {
    for (side, limit) in rect.into_iter().enumerate() {
        let k = side & 1;
        let within = |p: [f32; 2]| if side < 2 { p[k] - limit } else { limit - p[k] };
        let mut kept = Vec::with_capacity(shape.len() + 1);
        for (i, &a) in shape.iter().enumerate() {
            let b = shape[(i + 1) % shape.len()];
            let (from, to) = (within(a), within(b));
            if from >= 0. {
                kept.push(a);
            }
            if (from < 0.) != (to < 0.) {
                let t = from / (from - to);
                kept.push([0, 1].map(|k| a[k] + (b[k] - a[k]) * t));
            }
        }
        shape = kept;
    }
    shape
}

fn area(shape: &[[f32; 2]]) -> f32 {
    let next = shape.iter().cycle().skip(1);
    let twice: f32 = shape
        .iter()
        .zip(next)
        .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
        .sum();
    twice.abs() / 2.
}

fn bounds(shape: &[[f32; 2]]) -> Rect {
    let none = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    shape
        .iter()
        .fold(none, |r, p| both(r, [p[0], p[1], p[0], p[1]]))
}

/// The windows of a level with their rooms, or none if its look does not ask for any.
pub(super) fn homes(w: &World, room: &Interior, walls: &Walls) -> Homes {
    let Some(look) = room.style.windows else {
        return Homes::default();
    };
    let mut glass = glass(&w.level);
    glass.retain(|g| {
        let at = |out| g.wall.point(middle(g.rect), out);
        walls.open(at(6.), at(FREE))
    });
    // Panes of one picture look into one room.
    let mut rooms: Vec<Vec<Glass>> = Vec::new();
    for g in glass {
        match rooms.iter_mut().find(|r| r[0].room_with(&g)) {
            Some(room) => room.push(g),
            None => rooms.push(vec![g]),
        }
    }
    let seeds: Vec<_> = rooms.iter().map(|r| seed(place(r), 1)).collect();
    // Whoever painted a window lit meant somebody to be at home, and so did whoever hung a light
    // right before its glass, or one near it that comes from nothing else.
    let lamps: Vec<_> = room
        .lamps
        .iter()
        .filter(|l| !room.style.removed(l.at))
        .map(|l| (l.at, gather::fixture(w, room, l) == gather::UNSEEN))
        .collect();
    let lamp = |r: &Vec<Glass>| {
        let (wall, at) = (r[0].wall, place(r));
        lamps.iter().any(|(l, hidden)| {
            let to = sub(*l, at);
            let near = dot(to, wall.out) > -SAME && len(to) < 1.8 * METRE;
            (*hidden && near) || r.iter().any(|g| g.lit_by(*l))
        })
    };
    let rank = |r| match r {
        r if lamp(r) => 0.,
        r if r[0].painted => 1.,
        _ => 2.,
    };
    let ranks: Vec<_> = rooms.iter().zip(&seeds).map(|(r, s)| rank(r) + s).collect();
    let mut order: Vec<_> = (0..rooms.len()).collect();
    order.sort_by(|a, b| ranks[*a].total_cmp(&ranks[*b]));
    let own = ranks.iter().filter(|r| **r < 1.).count();
    order.truncate(own.max((look.share * rooms.len() as f32).round() as usize));
    let mut lit = vec![false; rooms.len()];
    order.iter().for_each(|k| lit[*k] = true);
    let quests: Vec<_> = w
        .things
        .iter()
        .filter(|t| {
            matches!(
                t.thing_type,
                thing_type::ACTOR | thing_type::ITEM | thing_type::CONTAINER
            )
        })
        .map(|t| t.position)
        .collect();
    let mut watched = order;
    watched.sort_by(|a, b| {
        let hash = |k: &usize| seed(place(&rooms[*k]), 2);
        hash(a).total_cmp(&hash(b))
    });
    watched.truncate(watched.len().div_ceil(FIGURES));
    watched.retain(|k| {
        let at = place(&rooms[*k]);
        quests.iter().all(|q| len(sub(*q, at)) > QUIET)
    });
    // A light that hangs before a window has the colour of a fire, never that of a television.
    let age = age(&w.level_stem);
    let old = matches!(age, Age::Prague | Age::Vienna);
    let mut hearths: Vec<_> = (0..rooms.len())
        .filter(|k| lit[*k] && (old || ranks[*k] >= 1.))
        .collect();
    hearths.sort_by(|a, b| {
        let hash = |k: &usize| seed(place(&rooms[*k]), 3);
        hash(a).total_cmp(&hash(b))
    });
    hearths.truncate(hearths.len().div_ceil(HEARTHS));
    let mut homes = Homes {
        age,
        panes: Vec::new(),
    };
    for (k, room) in rooms.iter().enumerate() {
        let home = Home {
            seed: seeds[k],
            lit: lit[k],
            hearth: hearths.contains(&k),
            figure: watched.contains(&k),
        };
        homes.panes.extend(home.panes(room, homes.age, walls));
    }
    homes
}

/// The middle of the glass of a room.
fn place(room: &[Glass]) -> Point {
    let rect = room.iter().map(|g| g.rect).reduce(both).unwrap_or_default();
    room[0].wall.point(middle(rect), 0.)
}

fn age(stem: &str) -> Age {
    let map = stem.rsplit(['/', '\\']).next().unwrap_or_default();
    match map.as_bytes().first().map(u8::to_ascii_lowercase) {
        Some(b'v') => Age::Vienna,
        Some(b'l') => Age::London,
        Some(b'n') => Age::NewYork,
        _ => Age::Prague,
    }
}

/// Whether anybody is at home, and who.
struct Home {
    seed: f32,
    lit: bool,
    hearth: bool,
    figure: bool,
}

impl Home {
    fn panes(&self, room: &[Glass], age: Age, walls: &Walls) -> Vec<Pane> {
        let wall = room[0].wall;
        let rect = room.iter().map(|g| g.rect).reduce(both).unwrap_or_default();
        let wide = size(rect)[0];
        let share = |salt: u32| fract(self.seed * salt as f32 * 7.31);
        // Its walls stand wider than its windows, seldom in the middle.
        let across = (1.5 * wide)
            .clamp(2.6 * METRE, 5. * METRE)
            .max(wide + 0.4 * METRE);
        let left = rect[0] - (across - wide) * (0.2 + 0.6 * share(1));
        let front = wall.point([middle(rect)[0], rect[1] + 2.], 0.5 * METRE);
        let above = walls
            .hit(front, [0., 0., -1.], 60. * METRE)
            .map_or(60. * METRE, |h| h.distance);
        // A window sits as high above the floor as one can look out of it, a shop front as high
        // as the street before it.
        let floor = rect[1] - (0.9 * METRE).min(above.max(0.1 * METRE));
        let ceiling = (rect[3] + 0.3 * METRE).max(floor + 2.3 * METRE);
        let deep = match age {
            Age::Prague | Age::Vienna => 2.3,
            Age::London | Age::NewYork => 2.8,
        };
        let one = |g: &Glass| {
            let [x, y] = middle(g.rect);
            let [w, h] = size(g.rect);
            let picture = &PICTURES[g.kind];
            // A wall can hide a part of a window. What is left shows whole panes.
            let panes = [0, 1].map(|k| (size(g.rect)[k] / g.pane[k]).round().max(1.) as u8);
            Pane {
                name: g.name.clone(),
                at: wall.point([x, y], 0.),
                right: wall.right,
                up: wall.up,
                half: [w / 2., h / 2.],
                // Where a wall hides the top of a window, what is left of it is square.
                arch: if g.whole[3] - g.rect[3] < 2. {
                    g.arch
                } else {
                    0.
                },
                whole: picture.holes.is_empty(),
                hold: match picture.held(g.hole) {
                    Held::Lead => Hold::Lead(if g.painted { 0.16 } else { 0.06 }),
                    Held::Pale => Hold::Pale(0.12),
                    Held::Bars(..) => Hold::Bars(panes, g.bar),
                    Held::Rounds(..) => Hold::Rounds(panes, g.bar),
                    Held::Diamonds(..) => Hold::Diamonds(panes, g.bar),
                    Held::Nothing => Hold::Open,
                },
                room: [left - x, left + across - x, floor - y, ceiling - y],
                depth: (deep + 0.9 * share(2)) * METRE,
                seed: self.seed,
                lit: self.lit,
                hearth: self.hearth,
                figure: self.figure,
                stain: picture.stain,
                above: above + y - rect[1],
            }
        };
        room.iter().map(one).collect()
    }
}

/// What shines in a street once its windows are settled: the panes with somebody at home, and
/// none of the others, however they are painted.
pub(super) fn shown(shining: &[Shining], homes: &Homes) -> Vec<Shining> {
    let panels: Vec<_> = homes.panes.iter().map(|p| panel(p, homes.age)).collect();
    let ours = |s: &&Shining| {
        matches!(s.panel.kind, PanelKind::Window | PanelKind::StainedGlass)
            && panels
                .iter()
                .any(|p| p.panel.distance(s.panel.centre) < OWN)
    };
    let kept = shining.iter().filter(|s| !ours(s)).cloned();
    // Panes side by side throw one light.
    let mut lit: Vec<(Wall, Rect, Shining)> = Vec::new();
    for (pane, panel) in homes.panes.iter().zip(&panels) {
        let wall = Wall::new(pane.out(), pane.at).filter(|_| pane.lit && pane.above < HIGH);
        let Some(wall) = wall else {
            continue;
        };
        let ([x, y], [w, h]) = (wall.on(pane.at), pane.half);
        let rect = [x - w, y - h, x + w, y + h];
        let fits = |(other, r, _): &&mut (Wall, Rect, Shining)| {
            let whole = size(both(*r, rect));
            other.same(&wall) && whole[0] < ONE[0] && whole[1] < ONE[1]
        };
        let alike = |l: &&mut (Wall, Rect, Shining)| l.2.panel.kind == panel.panel.kind && fits(l);
        match lit.iter_mut().find(alike) {
            Some((wall, r, all)) => {
                *r = both(*r, rect);
                all.panel.centre = wall.point(middle(*r), 0.).map(f64::from);
                all.panel.half = size(*r).map(|s| f64::from(s / 2.));
                all.panel.area += panel.panel.area;
            }
            None => lit.push((wall, rect, panel.clone())),
        }
    }
    kept.chain(lit.into_iter().map(|(.., all)| all)).collect()
}

fn panel(pane: &Pane, age: Age) -> Shining {
    let [w, h] = pane.half.map(|h| f64::from(h / METRE));
    let screen = pane.lit && pane.hearth && matches!(age, Age::London | Age::NewYork);
    Shining {
        name: pane.name.clone(),
        panel: Panel {
            centre: pane.at.map(f64::from),
            normal: pane.out().map(f64::from),
            round: false,
            axis: pane.right.map(f64::from),
            half: pane.half.map(f64::from),
            // Curtains, bars and what stands in the room keep some of it.
            area: 4. * w * h * 0.7,
            colour: if screen { SCREEN } else { [1.; 3] },
            power: 0.35,
            drawn: 1.,
            reach: 0.,
            floor: f64::from(pane.above),
            style: None,
            kind: if screen {
                PanelKind::Screen
            } else {
                PanelKind::Window
            },
            material: pane.name.clone(),
            sector: 0,
        },
    }
}

/// Between 0 and 1, the same for the same place on every visit.
fn seed(at: Point, salt: u32) -> f32 {
    let mut n = salt.wrapping_mul(0x9e37_79b9);
    for c in at {
        n = (n ^ (c / 4.).round() as i32 as u32).wrapping_mul(0x85eb_ca6b);
        n ^= n >> 13;
        n = n.wrapping_mul(0xc2b2_ae35);
        n ^= n >> 16;
    }
    (n >> 8) as f32 / (1u32 << 24) as f32
}

fn fract(v: f32) -> f32 {
    v - v.floor()
}
fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|k| a[k] - b[k])
}
fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross([a, b, c]: Point, [x, y, z]: Point) -> Point {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}
fn len(a: Point) -> f32 {
    dot(a, a).sqrt()
}
fn unit(a: Point) -> Option<Point> {
    let len = len(a);
    (len > 1e-3).then(|| a.map(|c| c / len))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall() -> Wall {
        Wall::new([0., -1., 0.], [0., 100., 0.]).unwrap()
    }
    fn kind(name: &str) -> usize {
        pictures::find(name).unwrap().0
    }
    /// A face of a wall as wide and high as this many pictures of 256 units.
    fn face(wide: f32, high: f32) -> ([[f32; 2]; 4], [[f32; 2]; 4]) {
        let uv = [[0., 0.], [wide, 0.], [wide, high], [0., high]];
        (uv.map(|p| p.map(|c| c * 256.)), uv)
    }

    #[test]
    fn a_wall_is_seen_from_the_street() {
        let wall = wall();
        assert_eq!((wall.right, wall.up), ([1., 0., 0.], [0., 0., 1.]));
        let p = [30., 100., 40.];
        assert_eq!(wall.point(wall.on(p), 0.), p);
        assert_eq!(wall.point(wall.on(p), 5.), [30., 95., 40.]);
        assert!(Wall::new([0., 0., 1.], [0.; 3]).is_none());
    }

    #[test]
    fn every_repeat_of_a_picture_has_its_window() {
        let (shape, uv) = face(3., 1.);
        let found = pieces(kind("brick2_win2_p"), wall(), &shape, &uv);
        assert_eq!(found.len(), 3);
        // Left, right and height above the ground of the window in the second picture.
        let [left, top, right, bottom] = PICTURES[found[1].kind].holes[0].frame;
        let want = [1. + left, 1. - bottom, 1. + right, 1. - top].map(|s| s * 256.);
        for (a, b) in found[1].rect.iter().zip(want) {
            assert!((a - b).abs() < 0.1, "{:?}", found[1].rect);
        }
        let area = 256. * 256. * (right - left) * (bottom - top);
        assert!((found[1].area - area).abs() < 2.);
        // Its panes are round: as wide as they are high.
        let [w, h] = found[1].pane;
        assert!((w / h - 1.).abs() < 0.05, "{w} {h}");
    }

    #[test]
    fn a_window_shows_whole_panes() {
        let walls = Walls::new(&[]);
        let home = Home {
            seed: 0.3,
            lit: true,
            hearth: false,
            figure: false,
        };
        let hold = |name: &str, wide, high| {
            let (shape, uv) = face(wide, high);
            let glass = pieces(kind(name), wall(), &shape, &uv);
            home.panes(&glass[..1], Age::Prague, &walls)[0].hold
        };
        let near = |half: f32, want: f32| (half - want).abs() < 0.01;
        assert!(matches!(hold("brick2_win2_p", 1., 1.), Hold::Rounds([5, 8], h) if near(h, 0.9)));
        assert!(matches!(hold("win_lrg_p", 1., 1.), Hold::Diamonds([4, 4], h) if near(h, 2.82)));
        // Two pictures side by side, and half a picture.
        assert!(matches!(
            hold("win_lrg_p", 2., 1.),
            Hold::Diamonds([8, 4], _)
        ));
        assert!(matches!(
            hold("win_lrg_p", 1., 0.5),
            Hold::Diamonds([4, 2], _)
        ));
        // The round top over the round panes keeps the lead of its picture.
        let (shape, uv) = face(1., 1.);
        let glass = pieces(kind("brick2_win3_p"), wall(), &shape, &uv);
        let panes = home.panes(&glass, Age::Prague, &walls);
        assert_eq!(panes.len(), 2);
        assert!(matches!(panes[0].hold, Hold::Rounds([5, 8], _)));
        assert!(matches!(panes[1].hold, Hold::Lead(_)));
        assert!(panes[0].arch == 0. && panes[1].arch > 0.);
    }

    #[test]
    fn a_mirrored_picture_mirrors_its_glass() {
        let (shape, uv) = face(1., 1.);
        let turned = uv.map(|[u, v]| [1. - u, v]);
        let kind = kind("glwindow7_p");
        let [a, b] = [uv, turned].map(|uv| pieces(kind, wall(), &shape, &uv)[1].rect);
        assert!((a[0] + b[2] - 256.).abs() < 0.1);
        assert!((a[1] - b[1]).abs() < 0.1);
        let upside_down = uv.map(|[u, v]| [u, 1. - v]);
        assert!(pieces(kind, wall(), &shape, &upside_down).is_empty());
    }

    #[test]
    fn halves_of_a_window_add_up() {
        let (shape, uv) = face(1., 1.);
        let kind = kind("window1_2_l");
        let whole = pieces(kind, wall(), &shape, &uv).remove(0);
        let halves = [[0, 1, 2], [0, 2, 3]].map(|t| {
            let [shape, uv] = [shape, uv].map(|v| t.map(|k| v[k]));
            pieces(kind, wall(), &shape, &uv).remove(0)
        });
        assert!(halves[0].joins(&halves[1]));
        let sum = halves[0].area + halves[1].area;
        assert!((sum - whole.area).abs() < 1.);
        for (a, b) in both(halves[0].rect, halves[1].rect).iter().zip(whole.rect) {
            assert!((a - b).abs() < 0.1);
        }
    }

    #[test]
    fn a_place_keeps_its_seed() {
        let (a, b) = (seed([9., 21., 31.], 1), seed([9.3, 21.2, 30.9], 1));
        assert_eq!(a, b);
        assert_ne!(a, seed([9., 21., 31.], 2));
        let all = (0..1000).map(|k| seed([k as f32 * 37., -5., 128.], 1));
        let mean = all.sum::<f32>() / 1000.;
        assert!((mean - 0.5).abs() < 0.05, "{mean}");
    }

    #[test]
    fn a_dark_pane_throws_no_light() {
        let (shape, uv) = face(1., 1.);
        let glass = pieces(kind("window1_2_l"), wall(), &shape, &uv);
        let walls = Walls::new(&[]);
        let home = |lit| Home {
            seed: 0.3,
            lit,
            hearth: false,
            figure: false,
        };
        let homes = |lit| Homes {
            age: Age::London,
            panes: home(lit).panes(&glass, Age::London, &walls),
        };
        let mut dark = homes(false);
        let pane = &mut dark.panes[0];
        pane.above = 100.;
        // Its room is wider than the glass, and the glass lies between floor and ceiling.
        let [left, right, floor, ceiling] = pane.room;
        assert!(left < -pane.half[0] && right > pane.half[0]);
        assert!(floor < -pane.half[1] && ceiling > pane.half[1]);
        let mut painted = panel(pane, Age::London);
        painted.name = "painted".into();
        let mut far = painted.clone();
        far.panel.centre[0] += 1000.;
        let before = [painted, far.clone()];
        assert_eq!(shown(&before, &dark), [far.clone()]);
        let mut lit = homes(true);
        lit.panes[0].above = 100.;
        let after = shown(&before, &lit);
        assert_eq!(after.len(), 2);
        assert_eq!(after[1].name, "");
        assert_eq!(after[1].panel.normal, [0., -1., 0.]);
        assert_eq!(after[1].panel.kind, PanelKind::Window);
        lit.panes[0].hearth = true;
        let blue = shown(&before, &lit).remove(1).panel;
        assert_eq!((blue.kind, blue.colour), (PanelKind::Screen, SCREEN));
        // What is a television there is an open fire in the old towns.
        lit.age = Age::Vienna;
        assert_eq!(shown(&before, &lit)[1].panel.colour, [1.; 3]);
        assert_eq!(shown(&before, &Homes::default()), before);
    }

    #[test]
    fn a_light_right_before_the_glass_is_the_light_of_its_room() {
        let (shape, uv) = face(1., 1.);
        let glass = pieces(kind("window1_2_l"), wall(), &shape, &uv);
        let home = Home {
            seed: 0.3,
            lit: true,
            hearth: false,
            figure: false,
        };
        let homes = Homes {
            age: Age::London,
            panes: home.panes(&glass, Age::London, &Walls::new(&[])),
        };
        let [x, y] = middle(glass[0].rect);
        let below = glass[0].rect[1] - 10.;
        let lights = [
            ([x, y], 16.),
            ([x, y], 90.),
            ([x, y], -16.),
            ([x, below], 16.),
        ];
        let own = lights.map(|(on, out)| glass[0].lit_by(wall().point(on, out)));
        assert_eq!(own, [true, false, false, false]);
        assert_eq!(
            lights.map(|(on, out)| before(&homes, wall().point(on, out))),
            own
        );
        assert!(!before(&Homes::default(), wall().point([x, y], 16.)));
    }

    /// Prints the windows of the streets: VTM_DATA=<Data>, VTM_MAPS=<part of a name>, and with
    /// VTM_ALL=1 every single one.
    #[test]
    #[ignore = "needs an installed game"]
    fn windows_of_every_street() {
        use super::super::{Place, gather, geometry, looks};
        use vtm_game::world::Install;
        let data = std::env::var_os("VTM_DATA").unwrap();
        let mut install = Install::open(std::path::Path::new(&data)).unwrap();
        let part = std::env::var("VTM_MAPS").unwrap_or_default();
        let all = std::env::var_os("VTM_ALL").is_some();
        for level in &install.res.list(&install.fs, b"Levels", b"nil") {
            let name = String::from_utf8_lossy(level).to_ascii_lowercase();
            let stem = name.trim_end_matches(".nil");
            if !name.contains(&part) || looks::find(stem).windows.is_none() {
                continue;
            }
            let Ok(w) = install.developer_start(level, None, 0) else {
                println!("{name} does not load");
                continue;
            };
            let shining = glow::shining(&install, &mut Default::default(), &w);
            let (room, painted) = geometry(&w, Place::at(&w), &shining, &[]);
            let start = std::time::Instant::now();
            let homes = homes(&w, &room, &painted.walls);
            let took = start.elapsed().as_secs_f64() * 1000.;
            let start = std::time::Instant::now();
            shown(&shining, &homes);
            let settled = start.elapsed().as_secs_f64() * 1000.;
            let labels = gather::labels(&w, &room, &shining);
            let lamps = labels.iter().filter(|l| l.line == "windows").count();
            println!(
                "{name} {lamps} of {} lamps are windows, {} are hidden, {settled:.0} ms",
                labels.len(),
                labels.iter().filter(|l| l.line == "signs").count(),
            );
            let count = |f: &dyn Fn(&Pane) -> bool| homes.panes.iter().filter(|p| f(p)).count();
            println!(
                "{name} {:?}: {} panes, {} lit, {} by a hearth, {} with a figure, {} throw light, {took:.0} ms",
                homes.age,
                homes.panes.len(),
                count(&|p| p.lit),
                count(&|p| p.hearth),
                count(&|p| p.figure),
                count(&|p| p.lit && p.above < HIGH),
            );
            let mut kinds = std::collections::BTreeMap::<&str, [u32; 2]>::new();
            for p in &homes.panes {
                let n = kinds.entry(&p.name).or_default();
                n[usize::from(p.lit)] += 1;
            }
            println!("  dark and lit: {kinds:?}");
            for p in homes.panes.iter().filter(|_| all) {
                println!(
                    "  {} at {:.0?} out {:.2?} half {:.0?} above {:.1} m lit {} hearth {} figure {} seed {:.3}",
                    p.name,
                    p.at,
                    p.out(),
                    p.half,
                    p.above / METRE,
                    p.lit,
                    p.hearth,
                    p.figure,
                    p.seed
                );
            }
        }
    }
}
