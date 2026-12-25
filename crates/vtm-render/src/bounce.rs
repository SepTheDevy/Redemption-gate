//! Light that walls and floors throw on.
//!
//! Points in the air around the surfaces of a place, the probes, know how much light comes from
//! every side. They are filled once on arrival. Every probe sends out lines, asks where they end
//! how much light leaves that spot, and keeps the sum as a mean with a direction. A second round
//! lets the light bounce on. Each probe also remembers how far it can see, so that none speaks
//! for the room next door.
use std::sync::Mutex;

use crate::cast::{Hit, Walls, directions};
use crate::lights::{Light, Table};
use crate::style::METRE;

/// Put this in front of a shader that asks the probes.
pub const WGSL: &str = include_str!("shaders/bounce.wgsl");

/// Distance between two probes, as long as there are not too many of them.
const SPACING: f32 = 2. * METRE;
const MOST: usize = 30_000;
const POINTS: usize = 600_000;
/// People stand this high above a floor and need probes there too.
const PERSON: f32 = 2. * METRE;
const LINES: usize = 64;
const FAR: f32 = 80. * METRE;
/// The distance map of a probe folds all directions into a square, with a rim for smooth
/// sampling.
pub const SIDE: usize = 8;
const INNER: usize = SIDE - 2;
/// Longest distance in a map, in cells. No corner of a cell is further away.
const SIGHT: f32 = 2.4;
/// A lookup starts this far from the wall and towards the viewer, in cells.
const AWAY: f32 = 0.15;
const TOWARDS: f32 = 0.1;

type Vec3 = [f32; 3];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Face {
    /// Share of the light that is thrown back, as linear light.
    pub colour: Vec3,
    /// Light it sends out by itself.
    pub glow: Vec3,
}

pub struct Place<'a> {
    /// Three points for each triangle, the list `walls` was made from.
    pub corners: &'a [Vec3],
    /// One for each triangle.
    pub faces: &'a [Face],
    pub walls: &'a Walls,
    pub lamps: &'a Table,
    /// Light painted on a wall where a line meets it.
    pub painted: &'a (dyn Fn(&Hit, Vec3) -> Vec3 + Sync),
    /// Light from straight above and from the horizon, for a line that meets nothing.
    pub sky: [Vec3; 2],
}

/// Laid out like `BounceProbe` in bounce.wgsl: where the probe hangs, then the mean light from
/// all sides (w) and the direction it comes from (xyz) for red, green and blue.
type Rows = [[f32; 4]; 4];
type Sight = [[f32; 2]; SIDE * SIDE];

#[derive(Clone, Debug, Default)]
pub struct Probes {
    pub corner: Vec3,
    pub cell: f32,
    pub size: [u32; 3],
    /// Number of the probe at each point of the grid counted from one, x fastest. Zero for none.
    pub index: Vec<u16>,
    pub list: Vec<Rows>,
    /// Mean distance to the next wall and its mean square, in cells.
    pub sight: Vec<Sight>,
}

/// Where a line of a probe ended. The triangle is `NONE` in the open.
#[derive(Clone, Copy, Debug)]
struct End {
    triangle: u32,
    distance: f32,
}
const NONE: u32 = u32::MAX;

struct Work {
    rows: Rows,
    ends: [End; LINES],
    sight: Sight,
    good: bool,
}

pub fn bake(place: &Place) -> Probes {
    let lines: Vec<Vec3> = directions(LINES).collect();
    let (corner, cell, size, wanted) = grid(place.corners);
    let mut work = Vec::new();
    let mut points = Vec::new();
    for (i, _) in wanted.iter().enumerate().filter(|(_, w)| **w) {
        let [x, y, _] = size.map(|s| s as usize);
        let step = [i % x, i / x % y, i / x / y];
        let at: Vec3 = std::array::from_fn(|k| corner[k] + step[k] as f32 * cell);
        points.push(i);
        work.push(Work {
            rows: [[at[0], at[1], at[2], 1.], [0.; 4], [0.; 4], [0.; 4]],
            ends: [End {
                triangle: NONE,
                distance: FAR,
            }; LINES],
            sight: [[0.; 2]; SIDE * SIDE],
            good: false,
        });
    }
    let folds = folds(&lines);
    spread(&mut work, |w| {
        w.good = settle(place.walls, w, cell, &lines);
        if w.good {
            first_light(place, w, &lines);
            see(w, cell, &folds);
        }
    });

    let mut index = vec![0; wanted.len()];
    let mut number = 0;
    for (w, i) in work.iter().zip(points) {
        if w.good {
            number += 1;
            index[i] = number;
        }
    }
    work.retain(|w| w.good);
    let mut probes = Probes {
        corner,
        cell,
        size,
        index,
        list: work.iter().map(|w| w.rows).collect(),
        sight: work.iter().map(|w| w.sight).collect(),
    };
    // What bounces twice also bounces three times and more, a little weaker each time.
    let (mut sum, mut count) = ([0.; 3], 1.);
    for end in work.iter().flat_map(|w| &w.ends) {
        if end.triangle != NONE {
            let colour = place.faces[end.triangle as usize].colour;
            sum = std::array::from_fn(|k| sum[k] + colour[k]);
            count += 1.;
        }
    }
    let again = sum.map(|s| 1. / (1. - (s / count).min(0.6)));
    spread(&mut work, |w| next_light(place, &probes, w, again, &lines));
    for (rows, w) in probes.list.iter_mut().zip(&work) {
        *rows = w.rows;
    }
    probes
}

impl Probes {
    /// Light that arrives on a surface facing `n`, seen from the direction `v`. None where no
    /// probe can tell. This is `bounce_at` in bounce.wgsl.
    pub fn at(&self, p: Vec3, n: Vec3, v: Vec3) -> Option<Vec3> {
        let start: Vec3 =
            std::array::from_fn(|k| p[k] + (n[k] * AWAY + v[k] * TOWARDS) * self.cell);
        let q: Vec3 = std::array::from_fn(|k| (start[k] - self.corner[k]) / self.cell);
        let base = q.map(f32::floor);
        let (mut total, mut rows) = (0., [[0.; 4]; 3]);
        for corner in 0..8 {
            let step = [corner & 1, corner >> 1 & 1, corner >> 2];
            let Some(number) = self.number(std::array::from_fn(|k| base[k] as i32 + step[k]))
            else {
                continue;
            };
            let near: f32 = (0..3)
                .map(|k| {
                    let f = q[k] - base[k];
                    if step[k] == 1 { f } else { 1. - f }
                })
                .product();
            let probe = &self.list[number];
            let home = [probe[0][0], probe[0][1], probe[0][2]];
            // A probe behind the surface knows nothing about its light.
            let facing = dot(n, unit(sub(home, p)));
            let mut weight = 0.01 + 0.99 * smoothstep(-0.25, 0.25, facing);
            weight *= self.sees(number, start);
            if weight < 0.2 {
                weight *= weight * weight * 25.;
            }
            weight *= near + 1e-3;
            for (row, own) in rows.iter_mut().zip(&probe[1..]) {
                for (a, b) in row.iter_mut().zip(own) {
                    *a += weight * b;
                }
            }
            total += weight;
        }
        (total > 1e-6).then(|| rows.map(|row| arriving(row.map(|c| c / total), n)))
    }

    fn number(&self, at: [i32; 3]) -> Option<usize> {
        let mut i = 0;
        for k in (0..3).rev() {
            if at[k] < 0 || at[k] >= self.size[k] as i32 {
                return None;
            }
            i = i * self.size[k] as usize + at[k] as usize;
        }
        usize::from(self.index[i]).checked_sub(1)
    }

    /// Whether a probe sees a point, between zero and one.
    fn sees(&self, number: usize, p: Vec3) -> f32 {
        let [x, y, z, _] = self.list[number][0];
        let d = sub(p, [x, y, z]);
        let far = dot(d, d).sqrt() / self.cell;
        let [u, v] = fold(unit(d)).map(|c| (c * 0.5 + 0.5) * INNER as f32 + 0.5);
        let map = &self.sight[number];
        let (x, y) = (u as usize, v as usize);
        let (s, t) = (u.fract(), v.fract());
        let [mean, square]: [f32; 2] = std::array::from_fn(|k| {
            let row = |y: usize| map[y * SIDE + x][k] * (1. - s) + map[y * SIDE + x + 1][k] * s;
            row(y) * (1. - t) + row(y + 1) * t
        });
        if far <= mean {
            return 1.;
        }
        let spread = (square - mean * mean).max(0.01);
        (spread / (spread + (far - mean) * (far - mean))).powi(3)
    }
}

/// Light that falls on a surface facing `n`, from a mean and a direction. It never goes below
/// zero and stays strong on the side the light comes from.
fn arriving([x, y, z, mean]: [f32; 4], n: Vec3) -> f32 {
    let long = (x * x + y * y + z * z).sqrt();
    let share = (long / mean.max(1e-6)).min(1.);
    let half = 0.5 + 0.5 * dot([x, y, z], n) / long.max(1e-6);
    let power = 1. + 2. * share;
    let even = (1. - share) / (1. + share);
    mean * (even + (1. - even) * (power + 1.) * half.max(0.).powf(power))
}

/// Points around everything solid. The spacing grows until there are few enough.
fn grid(corners: &[Vec3]) -> (Vec3, f32, [u32; 3], Vec<bool>) {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in corners {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    if corners.is_empty() {
        (lo, hi) = ([0.; 3], [1.; 3]);
    }
    let mut cell = SPACING;
    loop {
        let corner = lo.map(|c| c - 0.4 * cell);
        let size = std::array::from_fn(|k| ((hi[k] - corner[k]) / cell).ceil() as u32 + 1);
        let points = size.iter().map(|s| *s as usize).product::<usize>();
        if points > POINTS {
            cell *= 1.15;
            continue;
        }
        let wanted = mark(corners, corner, cell, size);
        let count = wanted.iter().filter(|w| **w).count();
        if count <= MOST {
            return (corner, cell, size, wanted);
        }
        cell *= (count as f32 / MOST as f32).sqrt().max(1.05);
    }
}

/// Marks the eight points around every cell that a triangle passes through.
fn mark(corners: &[Vec3], corner: Vec3, cell: f32, size: [u32; 3]) -> Vec<bool> {
    let mut wanted = vec![false; size.iter().map(|s| *s as usize).product()];
    let half = 0.5 * cell;
    for t in corners.as_chunks::<3>().0 {
        let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let long = dot(n, n).sqrt();
        if long < 1e-3 {
            continue;
        }
        let n = n.map(|c| c / long);
        let head = if n[2] > 0.5 { PERSON } else { 0. };
        let slack = half * n.iter().map(|c| c.abs()).sum::<f32>();
        // Seen along its main axis the triangle has three edges in a plane.
        let main = if head > 0. {
            2
        } else {
            (0..3)
                .max_by(|a, b| n[*a].abs().total_cmp(&n[*b].abs()))
                .unwrap()
        };
        let (i, j) = ((main + 1) % 3, (main + 2) % 3);
        let edges: [_; 3] = std::array::from_fn(|e| {
            let (p, q) = (t[e], t[(e + 1) % 3]);
            let inward = [p[j] - q[j], q[i] - p[i]].map(|c| c * n[main].signum());
            let room = half * (inward[0].abs() + inward[1].abs());
            (inward, inward[0] * p[i] + inward[1] * p[j] - room)
        });
        let low = |k: usize| t.iter().map(|p| p[k]).fold(f32::MAX, f32::min);
        let high = |k: usize| t.iter().map(|p| p[k]).fold(f32::MIN, f32::max);
        let from: [u32; 3] = std::array::from_fn(|k| ((low(k) - corner[k]) / cell).max(0.) as u32);
        let to: [u32; 3] = std::array::from_fn(|k| {
            let top = high(k) + if k == 2 { head } else { 0. };
            (((top - corner[k]) / cell).max(0.) as u32 + 1).min(size[k] - 1)
        });
        for z in from[2]..to[2] {
            for y in from[1]..to[1] {
                for x in from[0]..to[0] {
                    let step = [x, y, z];
                    let c: Vec3 =
                        std::array::from_fn(|k| corner[k] + (step[k] as f32 + 0.5) * cell);
                    let off = dot(n, sub(c, t[0]));
                    if off < -slack || off > slack + head * n[2] {
                        continue;
                    }
                    if edges
                        .iter()
                        .any(|(e, least)| e[0] * c[i] + e[1] * c[j] < *least)
                    {
                        continue;
                    }
                    for k in 0..8 {
                        let [a, b, c] = [x + (k & 1), y + (k >> 1 & 1), z + (k >> 2)];
                        wanted[(a + size[0] * (b + size[1] * c)) as usize] = true;
                    }
                }
            }
        }
    }
    wanted
}

/// Sends out the lines of a probe and moves it away from walls that are too near. False for a
/// probe inside a wall.
fn settle(walls: &Walls, w: &mut Work, cell: f32, lines: &[Vec3]) -> bool {
    let home = [w.rows[0][0], w.rows[0][1], w.rows[0][2]];
    let mut at = home;
    for round in 0..4 {
        let mut behind = 0;
        let mut inside: Option<(f32, Vec3)> = None;
        let mut close: Option<(f32, Vec3)> = None;
        for (d, end) in lines.iter().zip(&mut w.ends) {
            let Some(hit) = walls.hit(at, *d, FAR) else {
                *end = End {
                    triangle: NONE,
                    distance: FAR,
                };
                continue;
            };
            *end = End {
                triangle: if hit.front { hit.triangle } else { NONE },
                distance: hit.distance,
            };
            if hit.front {
                let off = -hit.distance * dot(*d, hit.normal);
                if close.is_none_or(|(o, _)| off < o) {
                    close = Some((off, hit.normal));
                }
            } else {
                behind += 1;
                if inside.is_none_or(|(o, _)| hit.distance < o) {
                    inside = Some((hit.distance, *d));
                }
            }
        }
        let away = 0.2 * cell;
        let step = if behind * 4 > LINES {
            // Through the nearest wall into the open.
            let (distance, d) = inside.unwrap_or_default();
            if distance > 0.5 * cell {
                return false;
            }
            d.map(|c| c * (distance + away))
        } else {
            match close {
                Some((off, normal)) if off < 0.75 * away => {
                    let room = walls
                        .hit(at, normal, 2. * away)
                        .map_or(2. * away, |h| h.distance);
                    normal.map(|c| c * (away - off).min(0.5 * room))
                }
                _ => break,
            }
        };
        if round == 3 {
            if behind * 4 > LINES {
                return false;
            }
            break;
        }
        at = std::array::from_fn(|k| at[k] + step[k]);
    }
    let moved = sub(at, home);
    w.rows[0] = [at[0], at[1], at[2], 1.];
    dot(moved, moved) < (0.75 * cell).powi(2)
}

/// Light that leaves the walls around a probe towards it.
fn first_light(place: &Place, w: &mut Work, lines: &[Vec3]) {
    let at = [w.rows[0][0], w.rows[0][1], w.rows[0][2]];
    for (d, end) in lines.iter().zip(&w.ends) {
        let light = if end.triangle == NONE {
            let [top, horizon] = place.sky;
            let up = d[2].max(0.).sqrt();
            let low = if d[2] < 0. { 0.25 } else { 1. };
            std::array::from_fn(|k| (horizon[k] + (top[k] - horizon[k]) * up) * low)
        } else {
            let face = place.faces[end.triangle as usize];
            let p = std::array::from_fn(|k| at[k] + d[k] * end.distance);
            let normal = facing(place.corners, end.triangle, *d);
            let hit = Hit {
                distance: end.distance,
                normal,
                triangle: end.triangle,
                front: true,
            };
            let painted = (place.painted)(&hit, p);
            let lamps = from_lamps(place, p, normal);
            // What is painted here already does not come a second time, as in relight.wgsl.
            let new = (1. - 0.8 * luma(painted) / luma(lamps).max(1e-4)).max(0.);
            std::array::from_fn(|k| face.glow[k] + face.colour[k] * (painted[k] + lamps[k] * new))
        };
        add(&mut w.rows, light, *d);
    }
}

/// The light of the first round, thrown on once more.
fn next_light(place: &Place, first: &Probes, w: &mut Work, again: Vec3, lines: &[Vec3]) {
    let at = [w.rows[0][0], w.rows[0][1], w.rows[0][2]];
    for (d, end) in lines.iter().zip(&w.ends) {
        if end.triangle == NONE {
            continue;
        }
        let p = std::array::from_fn(|k| at[k] + d[k] * end.distance);
        let normal = facing(place.corners, end.triangle, *d);
        if let Some(light) = first.at(p, normal, d.map(|c| -c)) {
            let colour = place.faces[end.triangle as usize].colour;
            let light = std::array::from_fn(|k| light[k] * colour[k] * again[k]);
            add(&mut w.rows, light, *d);
        }
    }
}

fn add(rows: &mut Rows, light: Vec3, d: Vec3) {
    for (row, c) in rows[1..].iter_mut().zip(light) {
        let c = c / LINES as f32;
        for k in 0..3 {
            row[k] += c * d[k];
        }
        row[3] += c;
    }
}

/// Lamps on a spot of a wall. The three that matter most have to see it, the others count as
/// much as those did.
fn from_lamps(place: &Place, p: Vec3, n: Vec3) -> Vec3 {
    let mut found: Vec<(f32, &Light)> = place
        .lamps
        .near(p)
        .filter(|l| l.power > 0.)
        .filter_map(|l| {
            let d = sub(p, l.at);
            let far = dot(d, d).sqrt().max(1.);
            let slope = (0.1 - 0.9 * dot(n, d) / far).max(0.);
            let share = l.strength() * l.fade(far) * l.aim(d) * slope;
            (share > 1e-4).then_some((share, l))
        })
        .collect();
    let worth = |(share, l): &(f32, &Light)| share * luma(l.colour);
    found.sort_by(|a, b| worth(b).total_cmp(&worth(a)));
    let all: f32 = found.iter().map(worth).sum();
    let from = std::array::from_fn(|k| p[k] + n[k] * 2.);
    let (mut asked, mut seen) = (0., 0.);
    let mut sum = [0.; 3];
    for (i, lamp) in found.iter().enumerate() {
        let (share, l) = lamp;
        let open = if i < 3 && worth(lamp) > 0.04 * all {
            // A lamp may sit in its own bracket or behind its own glass.
            let d = sub(from, l.at);
            let far = dot(d, d).sqrt().max(1.);
            let off = (l.size + 0.25 * METRE).min(0.4 * far) / far;
            let to = std::array::from_fn(|k| l.at[k] + d[k] * off);
            let open = f32::from(u8::from(place.walls.open(from, to)));
            asked += worth(lamp);
            seen += open * worth(lamp);
            open
        } else {
            seen / f32::max(asked, 1e-6)
        };
        for (s, c) in sum.iter_mut().zip(l.colour) {
            *s += c * share * open;
        }
    }
    sum
}

/// Normal of a triangle on the side a line came from.
fn facing(corners: &[Vec3], triangle: u32, line: Vec3) -> Vec3 {
    let i = triangle as usize * 3;
    let n = unit(cross(
        sub(corners[i + 1], corners[i]),
        sub(corners[i + 2], corners[i]),
    ));
    if dot(n, line) > 0. { n.map(|c| -c) } else { n }
}

/// How much each line counts for each direction of a distance map.
fn folds(lines: &[Vec3]) -> Vec<[f32; LINES]> {
    (0..INNER * INNER)
        .map(|i| {
            let [u, v] = [i % INNER, i / INNER].map(|c| (c as f32 + 0.5) / INNER as f32 * 2. - 1.);
            let d = unfold([u, v]);
            let mut share: [f32; LINES] =
                std::array::from_fn(|k| dot(d, lines[k]).max(0.).powi(24));
            let all: f32 = share.iter().sum();
            share.iter_mut().for_each(|s| *s /= all.max(1e-6));
            share
        })
        .collect()
}

/// Fills the distance map of a probe and repeats its rim across the fold.
fn see(w: &mut Work, cell: f32, folds: &[[f32; LINES]]) {
    let far = w.ends.map(|e| (e.distance / cell).min(SIGHT));
    let inner = |x: usize, y: usize| -> [f32; 2] {
        let share = &folds[y * INNER + x];
        let mean = (0..LINES).map(|k| share[k] * far[k]).sum();
        let square = (0..LINES).map(|k| share[k] * far[k] * far[k]).sum();
        [mean, square]
    };
    let last = INNER - 1;
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (mut a, mut b) = (x.clamp(1, INNER) - 1, y.clamp(1, INNER) - 1);
            // Beyond an edge the square goes on at the mirrored place of the same edge.
            let (over_x, over_y) = (x == 0 || x == SIDE - 1, y == 0 || y == SIDE - 1);
            if over_x {
                b = last - b;
            }
            if over_y {
                a = last - a;
            }
            w.sight[y * SIDE + x] = inner(a, b);
        }
    }
}

/// All directions on a square from minus one to one.
pub(crate) fn fold([x, y, z]: Vec3) -> [f32; 2] {
    let sum = x.abs() + y.abs() + z.abs();
    let (u, v) = (x / sum.max(1e-9), y / sum.max(1e-9));
    if z >= 0. {
        [u, v]
    } else {
        [(1. - v.abs()).copysign(u), (1. - u.abs()).copysign(v)]
    }
}
pub(crate) fn unfold([u, v]: [f32; 2]) -> Vec3 {
    let z = 1. - u.abs() - v.abs();
    let fall = (-z).max(0.);
    unit([u - fall.copysign(u), v - fall.copysign(v), z])
}

/// Shares the work between the processor's threads and leaves a few of them to the game.
pub(crate) fn spread<T: Send>(items: &mut [T], work: impl Fn(&mut T) + Sync) {
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get().saturating_sub(4))
        .clamp(1, 12);
    let part = items.len().div_ceil(threads * 16).max(1);
    let queue = Mutex::new(items.chunks_mut(part));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                loop {
                    let Some(part) = queue.lock().unwrap().next() else {
                        break;
                    };
                    part.iter_mut().for_each(&work);
                }
            });
        }
    });
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn luma([r, g, b]: Vec3) -> f32 {
    0.25 * r + 0.64 * g + 0.11 * b
}
fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|k| a[k] - b[k])
}
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(v: Vec3) -> Vec3 {
    let long = dot(v, v).sqrt().max(1e-9);
    v.map(|c| c / long)
}

#[cfg(test)]
pub(crate) mod tests;
