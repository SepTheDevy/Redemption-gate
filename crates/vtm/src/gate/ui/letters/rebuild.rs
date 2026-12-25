//! Finds the outlines behind the small letter pictures of the game. The
//! pictures hold five steps of grey, one per quarter of a pixel, so a stroke
//! thinner than a pixel is only a row of pale dots. Three steps lead back:
//! a smooth field that follows the strokes, its contour, and then a search for
//! calm lines that cover each pixel as much as the picture says.
use super::{raster::Area, shape::Node, shape::Outline};

/// One letter of a bitmap font. The first row is on top, 1 is full ink.
#[derive(Clone, Debug, Default)]
pub(super) struct Grey {
    pub w: usize,
    pub h: usize,
    pub ink: Vec<f32>,
}

/// Cells of the field along one pixel.
const FINE: usize = 8;
/// Empty pixels around the picture.
const PAD: usize = 2;

pub(super) struct Tune {
    /// How far the field looks along a stroke, in pixels.
    pub reach: f32,
    /// Share of the local peak that counts as ink.
    pub cut: f32,
    pub floor: f32,
    /// Distance of the points on a contour, in pixels.
    pub gap: f32,
    pub rounds: usize,
    /// How strongly a wrong pixel pulls and how strongly bends are eased.
    pub pull: f32,
    pub ease: f32,
    /// Bends sharper than this are corners and stay.
    pub corner: f32,
    /// Error of a pixel that the few grey steps explain.
    pub grain: f32,
    /// Height of the waves that a straight facet may leave out.
    pub wave: f32,
    /// A larger turn than this is a corner.
    pub sharp: f32,
    pub bowl: f32,
    pub fits: usize,
    /// Ink of less than this many pixels is a dot.
    pub dot: f32,
}

pub(super) const TUNE: Tune = Tune {
    reach: 2.,
    cut: 0.5,
    floor: 0.1,
    gap: 0.3,
    rounds: 60,
    pull: 0.35,
    ease: 0.4,
    corner: 0.12,
    grain: 0.06,
    wave: 0.23,
    sharp: 0.9,
    bowl: 1.35,
    fits: 40,
    dot: 5.,
};

/// The outline of a letter in pixels of its picture: x from the left edge,
/// y up from the lower edge.
pub(super) fn trace(g: &Grey, tune: &Tune) -> Outline {
    let mut out = Outline::default();
    if g.w == 0 || g.h == 0 || g.ink.len() != g.w * g.h {
        return out;
    }
    let field = Field::follow(g, tune);
    let mut lines = field.contours();
    let mut target = vec![0.; (g.w + 2 * PAD) * (g.h + 2 * PAD)];
    for (y, row) in g.ink.chunks_exact(g.w).enumerate() {
        let at = (y + PAD) * (g.w + 2 * PAD) + PAD;
        target[at..at + g.w].copy_from_slice(row);
    }
    settle(&mut lines, &target, g.w + 2 * PAD, tune);
    let (left, foot) = (PAD as f32, (g.h + PAD) as f32);
    let mut faces: Vec<_> = lines.iter().map(|l| facets(l, tune)).collect();
    // Dots are too small for facets. Their calm contour is the better guess.
    for (f, l) in faces.iter_mut().zip(&lines) {
        if size(l) > 0. && size(l) < tune.dot {
            *f = even(l, 0.8)
                .into_iter()
                .map(|at| Facet { at, corner: false })
                .collect();
        }
    }
    refine(&mut faces, &target, g.w + 2 * PAD, tune);
    for f in &faces {
        out.contours.push(nodes(f));
    }
    out.map(|x, y| (x - left, foot - y));
    out
}

type Dot = (f32, f32);

/// A picture with `FINE` cells per pixel.
struct Field {
    w: usize,
    h: usize,
    v: Vec<f32>,
}

impl Field {
    fn same(&self, v: Vec<f32>) -> Self {
        Self { v, ..*self }
    }

    fn at(&self, x: f32, y: f32) -> f32 {
        let x = x.clamp(0., self.w as f32 - 1.01);
        let y = y.clamp(0., self.h as f32 - 1.01);
        let (i, j) = (x as usize, y as usize);
        let (a, b) = (x - i as f32, y - j as f32);
        let k = j * self.w + i;
        let row = |k: usize| self.v[k] * (1. - a) + self.v[k + 1] * a;
        row(k) * (1. - b) + row(k + self.w) * b
    }

    /// The enlarged picture, smooth between the middles of the pixels.
    fn enlarge(g: &Grey) -> Self {
        let (w, h) = ((g.w + 2 * PAD) * FINE, (g.h + 2 * PAD) * FINE);
        let ink = |x: i32, y: i32| {
            let (x, y) = (x - PAD as i32, y - PAD as i32);
            if (0..g.w as i32).contains(&x) && (0..g.h as i32).contains(&y) {
                g.ink[y as usize * g.w + x as usize]
            } else {
                0.
            }
        };
        // Catmull-Rom weights of the four neighbours for each cell of a pixel.
        let weights: Vec<(i32, [f32; 4])> = (0..FINE)
            .map(|i| {
                let t = (i as f32 + 0.5) / FINE as f32 - 0.5;
                let (from, t) = (t.floor() as i32 - 1, t - t.floor());
                let (t2, t3) = (t * t, t * t * t);
                let w = [
                    -0.5 * t + t2 - 0.5 * t3,
                    1. - 2.5 * t2 + 1.5 * t3,
                    0.5 * t + 2. * t2 - 1.5 * t3,
                    -0.5 * t2 + 0.5 * t3,
                ];
                (from, w)
            })
            .collect();
        let rows = g.h + 2 * PAD;
        let mut wide = vec![0.; w * rows];
        for y in 0..rows {
            for x in 0..w {
                let (from, k) = weights[x % FINE];
                let at = (x / FINE) as i32 + from;
                wide[y * w + x] = (0..4).map(|i| k[i as usize] * ink(at + i, y as i32)).sum();
            }
        }
        let mut v = vec![0.; w * h];
        for y in 0..h {
            let (from, k) = weights[y % FINE];
            for (i, k) in k.iter().enumerate() {
                let from = (y / FINE) as i32 + from + i as i32;
                if (0..rows as i32).contains(&from) {
                    let from = from as usize * w;
                    for x in 0..w {
                        v[y * w + x] += k * wide[from + x];
                    }
                }
            }
        }
        Self { w, h, v }
    }

    /// Two running means of `2 r + 1` cells in each direction.
    fn soft(&self, r: usize) -> Self {
        fn pass(v: &mut [f32], start: usize, step: usize, n: usize, r: usize, tmp: &mut Vec<f32>) {
            tmp.clear();
            tmp.extend((0..n).map(|i| v[start + i * step]));
            let last = n - 1;
            let mut sum: f32 = (0..=2 * r)
                .map(|i| tmp[i.saturating_sub(r).min(last)])
                .sum();
            for i in 0..n {
                v[start + i * step] = sum / (2 * r + 1) as f32;
                sum += tmp[(i + r + 1).min(last)] - tmp[i.saturating_sub(r)];
            }
        }
        let mut v = self.v.clone();
        let mut tmp = vec![];
        for _ in 0..2 {
            for y in 0..self.h {
                pass(&mut v, y * self.w, 1, self.w, r, &mut tmp);
            }
            for x in 0..self.w {
                pass(&mut v, x, self.w, self.h, r, &mut tmp);
            }
        }
        self.same(v)
    }

    /// Smooths along the strokes only, and takes off what counts as paper.
    /// A thin slanted line of separate dots becomes one stroke this way.
    fn follow(g: &Grey, tune: &Tune) -> Self {
        let raw = Self::enlarge(g).soft(1);
        let calm = raw.soft(FINE * 2 / 5);
        let (w, h) = (raw.w, raw.h);
        let mut squares = [vec![0.; w * h], vec![0.; w * h], vec![0.; w * h]];
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let k = y * w + x;
                let (dx, dy) = (calm.v[k + 1] - calm.v[k - 1], calm.v[k + w] - calm.v[k - w]);
                squares[0][k] = dx * dx;
                squares[1][k] = dy * dy;
                squares[2][k] = dx * dy;
            }
        }
        let [xx, yy, xy] = squares.map(|v| raw.same(v).soft(FINE * 3 / 4).v);
        let mut v = vec![0.; w * h];
        let mut across = vec![(0., 0.); w * h];
        for y in 0..h {
            for x in 0..w {
                let k = y * w + x;
                let angle = 0.5 * (2. * xy[k]).atan2(xx[k] - yy[k]);
                let straight =
                    ((xx[k] - yy[k]).powi(2) + 4. * xy[k] * xy[k]).sqrt() / (xx[k] + yy[k] + 1e-6);
                let (sin, cos) = angle.sin_cos();
                let reach = tune.reach * FINE as f32 * straight;
                let (mut sum, mut all) = (0., 0.);
                for i in -5..=5 {
                    let t = i as f32 / 5.;
                    let weight = (-2. * t * t).exp();
                    all += weight;
                    sum += weight * raw.at(x as f32 - sin * t * reach, y as f32 + cos * t * reach);
                }
                v[k] = sum / all;
                across[k] = (cos, sin);
            }
        }
        // Look for the peak across the stroke, not along it: a hairline that
        // leaves a thick stroke is then measured against itself.
        let mut field = raw.same(v).soft(1);
        let peak = (0..w * h)
            .map(|k| {
                let (x, y) = ((k % w) as f32, (k / w) as f32);
                (-4..=4)
                    .map(|i| i as f32 / 4. * FINE as f32)
                    .map(|d| field.at(x + across[k].0 * d, y + across[k].1 * d))
                    .fold(0., f32::max)
            })
            .collect();
        let peak = field.same(peak).soft(1);
        for (v, p) in field.v.iter_mut().zip(&peak.v) {
            *v -= (p * tune.cut).clamp(tune.floor, 0.5);
        }
        field
    }

    /// Closed lines where the field changes its sign, in pixels, ink to the
    /// right of the direction of travel.
    fn contours(&self) -> Vec<Vec<Dot>> {
        const NONE: u32 = u32::MAX;
        let (w, h) = (self.w, self.h);
        // Each edge of the grid leads to the next one: even numbers are edges
        // to the right of a cell corner, odd numbers edges below it.
        let mut next = vec![NONE; w * h * 2];
        for y in 0..h - 1 {
            for x in 0..w - 1 {
                let k = y * w + x;
                let c = [self.v[k], self.v[k + 1], self.v[k + w + 1], self.v[k + w]];
                let bits = (0..4).filter(|i| c[*i] > 0.).fold(0, |a, i| a | 1 << i);
                let [t, r, b, l] = [k * 2, (k + 1) * 2 + 1, (k + w) * 2, k * 2 + 1];
                let joined = c.iter().sum::<f32>() > 0.;
                let mut go = |a: usize, b: usize| next[a] = b as u32;
                match bits {
                    1 => go(t, l),
                    2 => go(r, t),
                    3 => go(r, l),
                    4 => go(b, r),
                    6 => go(b, t),
                    7 => go(b, l),
                    8 => go(l, b),
                    9 => go(t, b),
                    11 => go(r, b),
                    12 => go(l, r),
                    13 => go(t, r),
                    14 => go(l, t),
                    5 | 10 => {
                        // Two corners across: one stroke, or two that meet.
                        let [first, second] = match (bits, joined) {
                            (5, true) => [(t, r), (b, l)],
                            (5, false) => [(t, l), (b, r)],
                            (_, true) => [(l, t), (r, b)],
                            (_, false) => [(r, t), (l, b)],
                        };
                        go(first.0, first.1);
                        go(second.0, second.1);
                    }
                    _ => {}
                }
            }
        }
        let place = |edge: usize| -> Dot {
            let k = edge / 2;
            let (x, y) = ((k % w) as f32 + 0.5, (k / w) as f32 + 0.5);
            let other = if edge.is_multiple_of(2) { k + 1 } else { k + w };
            let (a, b) = (self.v[k], self.v[other]);
            let t = if a == b {
                0.5
            } else {
                (a / (a - b)).clamp(0., 1.)
            };
            let (x, y) = if edge.is_multiple_of(2) {
                (x + t, y)
            } else {
                (x, y + t)
            };
            (x / FINE as f32, y / FINE as f32)
        };
        let mut out = vec![];
        for start in 0..next.len() {
            let mut line = vec![];
            let mut at = start;
            while next[at] != NONE {
                line.push(place(at));
                at = std::mem::replace(&mut next[at], NONE) as usize;
            }
            // Dust smaller than a sixth of a pixel is not part of a letter.
            if line.len() > 8 && size(&line).abs() > 0.16 {
                out.push(line);
            }
        }
        out
    }
}

/// Area inside a closed line, positive for ink.
fn size(line: &[Dot]) -> f32 {
    let mut a = line[line.len() - 1];
    let mut sum = 0.;
    for &b in line {
        sum += a.0 * b.1 - b.0 * a.1;
        a = b;
    }
    sum / 2.
}

/// Spreads the points of a closed line evenly.
fn even(line: &[Dot], gap: f32) -> Vec<Dot> {
    let n = line.len();
    let step = |i: usize| {
        let (a, b) = (line[i], line[(i + 1) % n]);
        (b.0 - a.0).hypot(b.1 - a.1)
    };
    let all: f32 = (0..n).map(step).sum();
    let count = ((all / gap).round() as usize).max(6);
    let gap = all / count as f32;
    let mut out = Vec::with_capacity(count);
    let (mut i, mut done) = (0, 0.);
    for k in 0..count {
        let goal = k as f32 * gap;
        while i + 1 < n && done + step(i) < goal {
            done += step(i);
            i += 1;
        }
        let (a, b) = (line[i], line[(i + 1) % n]);
        let t = ((goal - done) / step(i).max(1e-6)).clamp(0., 1.);
        out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
    }
    out
}

/// Moves the lines until each pixel is covered as much as the picture says,
/// and keeps them calm: small waves are ironed out, real corners stay.
fn settle(lines: &mut Vec<Vec<Dot>>, target: &[f32], w: usize, tune: &Tune) {
    let h = target.len() / w;
    let mut wrong = Field {
        w,
        h,
        v: vec![0.; w * h],
    };
    for round in 0..tune.rounds {
        if round % 8 == 0 {
            for l in lines.iter_mut() {
                *l = even(l, tune.gap);
            }
        }
        let mut area = Area::new(w, h);
        for l in lines.iter() {
            for (i, a) in l.iter().enumerate() {
                area.line(*a, l[(i + 1) % l.len()]);
            }
        }
        area.shares(|k, cover| {
            let e = target[k] - cover;
            wrong.v[k] = e.signum() * (e.abs() - tune.grain).max(0.);
        });
        for l in lines.iter_mut() {
            let n = l.len();
            let old = l.clone();
            let bend: Vec<Dot> = (0..n)
                .map(|i| {
                    let (a, p, b) = (old[(i + n - 1) % n], old[i], old[(i + 1) % n]);
                    ((a.0 + b.0) / 2. - p.0, (a.1 + b.1) / 2. - p.1)
                })
                .collect();
            for (i, p) in l.iter_mut().enumerate() {
                let (j, k) = ((i + n - 1) % n, (i + 1) % n);
                let (dx, dy) = (old[k].0 - old[j].0, old[k].1 - old[j].1);
                let long = dx.hypot(dy).max(1e-6);
                // Outwards is left of the direction of travel, y down.
                let (nx, ny) = (dy / long, -dx / long);
                let push = tune.pull * wrong.at(p.0 - 0.5, p.1 - 0.5);
                let sharp = bend[i].0.hypot(bend[i].1) / tune.corner;
                let ease = tune.ease / (1. + sharp * sharp);
                p.0 += nx * push - ease * ((bend[j].0 + bend[k].0) / 2. - bend[i].0);
                p.1 += ny * push - ease * ((bend[j].1 + bend[k].1) / 2. - bend[i].1);
            }
        }
    }
    lines.retain(|l| l.len() > 5 && size(l).abs() > 0.1);
}

/// Letters are made of straight edges, corners and long arcs. This finds the
/// fewest straight facets that stay close to a contour.
#[derive(Clone, Copy, Debug)]
struct Facet {
    at: Dot,
    corner: bool,
}

/// Sums over the first points of a line, for the error of any stretch of it.
struct Sums(Vec<[f64; 6]>);
impl Sums {
    fn new(line: &[Dot]) -> Self {
        let mut s = [0.; 6];
        let mut all = vec![s];
        // Twice around, so that a stretch may pass the start.
        for &(x, y) in line.iter().chain(line) {
            let (x, y) = (f64::from(x), f64::from(y));
            for (s, v) in s.iter_mut().zip([x, y, x * x, y * y, x * y, 1.]) {
                *s += v;
            }
            all.push(s);
        }
        Self(all)
    }

    /// Middle, direction and squared error of the best straight line.
    fn line(&self, from: usize, to: usize) -> (Dot, Dot, f32) {
        let s: Vec<f64> = (0..6).map(|i| self.0[to][i] - self.0[from][i]).collect();
        let n = s[5].max(1.);
        let (x, y) = (s[0] / n, s[1] / n);
        let (xx, yy, xy) = (s[2] / n - x * x, s[3] / n - y * y, s[4] / n - x * y);
        let angle = 0.5 * (2. * xy).atan2(xx - yy);
        let error = (xx + yy) / 2. - ((xx - yy).powi(2) / 4. + xy * xy).sqrt();
        let (sin, cos) = angle.sin_cos();
        (
            (x as f32, y as f32),
            (cos as f32, sin as f32),
            (error.max(0.) * n) as f32,
        )
    }
}

fn facets(line: &[Dot], tune: &Tune) -> Vec<Facet> {
    let n = line.len();
    // Start where the line turns the most: that is a corner in any case.
    let turn = |i: usize| {
        let (a, p, b) = (line[(i + n - 3) % n], line[i], line[(i + 3) % n]);
        let (ax, ay, bx, by) = (p.0 - a.0, p.1 - a.1, b.0 - p.0, b.1 - p.1);
        (ax * by - ay * bx).atan2(ax * bx + ay * by).abs()
    };
    let start = (0..n)
        .max_by(|a, b| turn(*a).total_cmp(&turn(*b)))
        .unwrap_or(0);
    let mut line = line.to_vec();
    line.rotate_left(start);
    let sums = Sums::new(&line);
    // The cheapest way to each point: every facet costs one, and so does an
    // error of the allowed size.
    let mut best = vec![(f32::MAX, 0); n + 1];
    best[0] = (0., 0);
    for to in 2..=n {
        for from in 0..to - 1 {
            let error = sums.line(from, to + 1).2 * tune.gap / (tune.wave * tune.wave);
            let cost = best[from].0 + 1. + error;
            if cost < best[to].0 {
                best[to] = (cost, from);
            }
        }
    }
    let mut cuts = vec![];
    let mut at = n;
    while at > 0 {
        at = best[at].1;
        cuts.push(at);
    }
    cuts.reverse();
    let m = cuts.len();
    // The straight middle of each facet, without the rounded ends.
    let sides: Vec<(Dot, Dot)> = (0..m)
        .map(|i| {
            let (from, to) = (cuts[i], if i + 1 < m { cuts[i + 1] } else { n });
            let trim = ((to - from) / 5).min(3);
            let (middle, along, _) = sums.line(from + trim, to + 1 - trim);
            (middle, along)
        })
        .collect();
    (0..m)
        .map(|i| {
            let old = line[cuts[i]];
            let ((p, d), (q, e)) = (sides[(i + m - 1) % m], sides[i]);
            // Prolong both sides to the point where they meet.
            let cross = d.0 * e.1 - d.1 * e.0;
            let t = ((q.0 - p.0) * e.1 - (q.1 - p.1) * e.0) / cross;
            let meet = (p.0 + d.0 * t, p.1 + d.1 * t);
            let far = (meet.0 - old.0).hypot(meet.1 - old.1);
            let at = if cross.abs() > 0.05 && far < 1. {
                meet
            } else {
                old
            };
            Facet { at, corner: false }
        })
        .collect()
}

/// Marks the corners. Gentle bends become curves.
fn corners(f: &mut [Facet], tune: &Tune) {
    let n = f.len();
    let turn = |i: usize, f: &[Facet]| {
        let (a, p, b) = (f[(i + n - 1) % n].at, f[i].at, f[(i + 1) % n].at);
        let (ax, ay, bx, by) = (p.0 - a.0, p.1 - a.1, b.0 - p.0, b.1 - p.1);
        (ax * by - ay * bx).atan2(ax * bx + ay * by)
    };
    let turns: Vec<f32> = (0..n).map(|i| turn(i, f)).collect();
    for i in 0..n {
        let (a, t, b) = (turns[(i + n - 1) % n], turns[i], turns[(i + 1) % n]);
        // Three turns the same way are a bowl, unless it is a square end.
        let bowl = n > 4 && a * t > 0. && t * b > 0.;
        f[i].corner = t.abs() > if bowl { tune.bowl } else { tune.sharp };
    }
}

/// Facets as a line with curves: straight from middle to middle through a
/// corner, and one bend from middle to middle otherwise.
fn nodes(f: &[Facet]) -> Vec<Node> {
    let n = f.len();
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        let (a, p) = (f[(i + n - 1) % n], f[i]);
        if !(a.corner && p.corner) {
            out.push(Node {
                x: (a.at.0 + p.at.0) / 2.,
                y: (a.at.1 + p.at.1) / 2.,
                on: true,
            });
        }
        out.push(Node {
            x: p.at.0,
            y: p.at.1,
            on: p.corner,
        });
    }
    out
}

/// Shifts the facets until the pixels agree with the picture again.
fn refine(faces: &mut [Vec<Facet>], target: &[f32], w: usize, tune: &Tune) {
    let h = target.len() / w;
    let mut wrong = Field {
        w,
        h,
        v: vec![0.; w * h],
    };
    for _ in 0..tune.fits {
        let mut shape = Outline::default();
        for f in faces.iter_mut() {
            corners(f, tune);
            shape.contours.push(nodes(f));
        }
        let mut area = Area::new(w, h);
        shape.lines(0.05, |a, b| area.line(a, b));
        area.shares(|k, cover| {
            let e = target[k] - cover;
            wrong.v[k] = e.signum() * (e.abs() - tune.grain).max(0.);
        });
        for f in faces.iter_mut() {
            let n = f.len();
            let mut push = vec![(0., 0., 0.); n];
            for i in 0..n {
                let j = (i + 1) % n;
                let (a, b) = (f[i].at, f[j].at);
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let long = dx.hypot(dy).max(1e-6);
                let (nx, ny) = (dy / long, -dx / long);
                let count = (long / 0.25).ceil().min(200.) as usize;
                for s in 0..count {
                    let t = (s as f32 + 0.5) / count as f32;
                    let e = wrong.at(a.0 + dx * t - 0.5, a.1 + dy * t - 0.5);
                    for (k, part) in [(i, 1. - t), (j, t)] {
                        push[k].0 += nx * e * part;
                        push[k].1 += ny * e * part;
                        push[k].2 += part;
                    }
                }
            }
            for (f, p) in f.iter_mut().zip(&push) {
                let pull = tune.pull * 2. / p.2.max(0.5);
                f.at.0 += p.0 * pull;
                f.at.1 += p.1 * pull;
            }
            upright(f);
        }
    }
    for f in faces {
        corners(f, tune);
    }
}

/// Long edges that are nearly upright or level become exactly that.
fn upright(f: &mut [Facet]) {
    let n = f.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b) = (f[i].at, f[j].at);
        let (dx, dy) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
        if dy > 2. && dx < 0.08 * dy {
            let x = (a.0 + b.0) / 2.;
            (f[i].at.0, f[j].at.0) = (x, x);
        } else if dx > 2. && dy < 0.08 * dx {
            let y = (a.1 + b.1) / 2.;
            (f[i].at.1, f[j].at.1) = (y, y);
        }
    }
}
