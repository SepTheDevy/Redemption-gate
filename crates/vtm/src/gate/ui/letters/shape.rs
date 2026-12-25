//! Outlines of letters: closed rows of points as TrueType stores them. A
//! point that is not `on` the line pulls a quadratic curve towards itself,
//! and between two of those lies an unwritten point in the middle.

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Node {
    pub x: f32,
    pub y: f32,
    pub on: bool,
}

/// The shape of one letter. y points up, the letter stands on y 0, the pen
/// starts at x 0. Ink lies to the right of the direction of travel.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::gate) struct Outline {
    pub contours: Vec<Vec<Node>>,
}

fn unit((x, y): (f32, f32)) -> Option<((f32, f32), f32)> {
    let l = x.hypot(y);
    (l > 1e-6).then(|| ((x / l, y / l), l))
}

impl Outline {
    pub fn map(&mut self, f: impl Fn(f32, f32) -> (f32, f32)) {
        for n in self.contours.iter_mut().flatten() {
            (n.x, n.y) = f(n.x, n.y);
        }
    }

    /// A closed row of straight lines.
    pub fn polygon(&mut self, points: &[(f32, f32)]) {
        self.contours.push(
            points
                .iter()
                .map(|&(x, y)| Node { x, y, on: true })
                .collect(),
        );
    }

    /// The smallest box around all points: left, bottom, right, top.
    pub fn bounds(&self) -> Option<[f32; 4]> {
        self.contours.iter().flatten().fold(None, |b, n| {
            let [l, d, r, u] = b.unwrap_or([n.x, n.y, n.x, n.y]);
            Some([l.min(n.x), d.min(n.y), r.max(n.x), u.max(n.y)])
        })
    }

    /// Twice the area, negative when the ink lies on the wrong side.
    pub fn area(&self) -> f32 {
        let mut sum = 0.;
        self.lines(0.05, |(ax, ay), (bx, by)| sum += bx * ay - ax * by);
        sum
    }

    /// Makes the strokes wider by `x` and higher by `y`, half on each side.
    pub fn embolden(&mut self, x: f32, y: f32) {
        let turn = if self.area() < 0. { -0.5 } else { 0.5 };
        for c in &mut self.contours {
            let old = c.clone();
            let n = old.len();
            for (i, p) in c.iter_mut().enumerate() {
                let here = old[i];
                // Points may lie on top of each other: look further along.
                let towards = |step: usize| {
                    (1..n).find_map(|k| {
                        let q = old[(i + k * step) % n];
                        unit((q.x - here.x, q.y - here.y))
                    })
                };
                let Some(((ox, oy), after)) = towards(1) else {
                    continue;
                };
                let Some(((ix, iy), before)) = towards(n - 1) else {
                    continue;
                };
                // `i` points backwards, so a straight line has a dot of -1.
                let (ix, iy) = (-ix, -iy);
                let d = 1. + ix * ox + iy * oy;
                if d < 0.07 {
                    continue;
                }
                // A corner moves along its diagonal, but not past the next point.
                let reach = before.min(after);
                let (sx, sy) = (-(iy + oy) / d * turn * x, (ix + ox) / d * turn * y);
                let far = sx.hypot(sy);
                let cut = if far > reach { reach / far } else { 1. };
                p.x += sx * cut;
                p.y += sy * cut;
            }
        }
    }

    /// Walks along all contours in straight steps. A curve leaves its true
    /// line by less than `error`.
    pub fn lines(&self, error: f32, mut line: impl FnMut((f32, f32), (f32, f32))) {
        for c in &self.contours {
            let n = c.len();
            if n < 2 {
                continue;
            }
            let middle = |a: Node, b: Node| ((a.x + b.x) / 2., (a.y + b.y) / 2.);
            // Start in a point of the line, or halfway between two pulls.
            let first = c.iter().position(|p| p.on);
            let start = first.map_or_else(|| middle(c[n - 1], c[0]), |i| (c[i].x, c[i].y));
            let from = first.map_or(0, |i| i + 1);
            let steps = if first.is_some() { n - 1 } else { n };
            let mut pen = start;
            let mut pull: Option<Node> = None;
            let mut curve = |a: (f32, f32), p: Node, b: (f32, f32)| {
                let bend = (a.0 - 2. * p.x + b.0).hypot(a.1 - 2. * p.y + b.1);
                let k = (bend / (4. * error)).sqrt().ceil().clamp(1., 64.) as usize;
                let mut last = a;
                for i in 1..=k {
                    let t = i as f32 / k as f32;
                    let (u, v, w) = ((1. - t) * (1. - t), 2. * t * (1. - t), t * t);
                    let next = if i == k {
                        b
                    } else {
                        (a.0 * u + p.x * v + b.0 * w, a.1 * u + p.y * v + b.1 * w)
                    };
                    line(last, next);
                    last = next;
                }
            };
            for i in 0..steps {
                let p = c[(from + i) % n];
                let next = match (p.on, pull) {
                    (true, _) => (p.x, p.y),
                    (false, Some(q)) => middle(q, p),
                    (false, None) => {
                        pull = Some(p);
                        continue;
                    }
                };
                // A straight line is a curve that pulls from its middle.
                let q = pull.unwrap_or(Node {
                    x: (pen.0 + next.0) / 2.,
                    y: (pen.1 + next.1) / 2.,
                    on: false,
                });
                curve(pen, q, next);
                pen = next;
                pull = (!p.on).then_some(p);
            }
            let q = pull.unwrap_or(Node {
                x: (pen.0 + start.0) / 2.,
                y: (pen.1 + start.1) / 2.,
                on: false,
            });
            curve(pen, q, start);
        }
    }
}
