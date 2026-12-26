//! Small signs: outlines become a soft white picture for the exact number of
//! pixels, and the colour comes when it is drawn. So one sign is sharp at every
//! size and can be mint, red or grey.
pub(in crate::gate) use super::outlines::Sign;

/// One piece of a sign.
pub(in crate::gate) enum Part {
    /// A line of the pen.
    Line(&'static str),
    /// The same with a wider pen.
    Heavy(&'static str),
    /// A filled shape without its line.
    Body(&'static str),
    /// A filled shape and its line.
    Full(&'static str),
    /// A line taken out of what is there.
    Cut(&'static str),
}

/// The field all outlines are written for.
const FIELD: f32 = 24.;
const PEN: f32 = 1.9;
const HEAVY: f32 = 2.5;
/// Straight pieces of one curve.
const STEPS: u32 = 10;

type Point = [f32; 2];
type Line = Vec<Point>;

/// The white picture of a sign, premultiplied, `side` pixels square.
pub(in crate::gate) fn picture(sign: Sign, side: u32) -> Vec<u8> {
    cover(sign.parts(), side, [0.; 2], side as f32 / FIELD, 0.)
        .iter()
        .flat_map(|v| [(v * 255.).round() as u8; 4])
        .collect()
}

/// How much of every pixel the parts cover, 0 to 1. `at` is the corner of
/// their field in pixels and `scale` the pixels of one of its units. `rim`
/// makes everything so many units wider and leaves the cuts away.
pub(in crate::gate) fn cover(
    parts: &[Part],
    side: u32,
    at: Point,
    scale: f32,
    rim: f32,
) -> Vec<f32> {
    let mut ink = vec![0f32; (side * side) as usize];
    for part in parts {
        let (path, pen, full, cut) = match part {
            Part::Line(p) => (p, PEN, false, false),
            Part::Heavy(p) => (p, HEAVY, false, false),
            Part::Body(p) => (p, 0., true, false),
            Part::Full(p) => (p, PEN, true, false),
            Part::Cut(p) => (p, HEAVY, false, true),
        };
        if cut && rim > 0. {
            continue;
        }
        // Below one pixel a line would fade instead of getting thinner.
        let half = ((pen + rim) * scale).max(if pen > 0. { 1.05 } else { 0. }) / 2.;
        let mut lines = flatten(path);
        for p in lines.iter_mut().flatten() {
            *p = [at[0] + p[0] * scale, at[1] + p[1] * scale];
        }
        for (i, dot) in ink.iter_mut().enumerate() {
            let i = i as u32;
            let at = [(i % side) as f32 + 0.5, (i / side) as f32 + 0.5];
            let far = nearest(&lines, at);
            let far = if full && within(&lines, at) {
                -far
            } else {
                far
            };
            let there = (0.5 + half - far).clamp(0., 1.);
            *dot = if cut {
                dot.min(1. - there)
            } else {
                dot.max(there)
            };
        }
    }
    ink
}

fn nearest(lines: &[Line], p: Point) -> f32 {
    let mut best = f32::MAX;
    for line in lines {
        for ab in line.windows(2) {
            let (a, b) = (ab[0], ab[1]);
            let (d, v) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
            let long = d[0] * d[0] + d[1] * d[1];
            let t = if long > 0. {
                ((v[0] * d[0] + v[1] * d[1]) / long).clamp(0., 1.)
            } else {
                0.
            };
            best = best.min((v[0] - d[0] * t).powi(2) + (v[1] - d[1] * t).powi(2));
        }
    }
    best.sqrt()
}

/// Even and odd crossings to the left.
fn within(lines: &[Line], [x, y]: Point) -> bool {
    let mut inside = false;
    for line in lines {
        let ends = line
            .iter()
            .zip(line.iter().cycle().skip(1))
            .take(line.len());
        for (a, b) in ends {
            if (a[1] > y) != (b[1] > y) && x > a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                inside = !inside;
            }
        }
    }
    inside
}

/// Reads the numbers of an outline: `1.5.5-3` are three of them.
struct Reader<'t> {
    rest: &'t str,
}
impl Reader<'_> {
    fn skip(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', ',']);
    }
    fn letter(&mut self) -> Option<char> {
        self.skip();
        let c = self.rest.chars().next().filter(char::is_ascii_alphabetic)?;
        self.rest = &self.rest[1..];
        Some(c)
    }
    fn more(&mut self) -> bool {
        self.skip();
        self.rest
            .starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.')
    }
    fn number(&mut self) -> f32 {
        self.skip();
        let mut dot = false;
        let end = self.rest.char_indices().find(|&(i, c)| {
            let second = c == '.' && std::mem::replace(&mut dot, true);
            second || !(c.is_ascii_digit() || c == '.' || c == '-' && i == 0)
        });
        let (now, rest) = self.rest.split_at(end.map_or(self.rest.len(), |e| e.0));
        self.rest = rest;
        now.parse().unwrap_or(0.)
    }
    fn point(&mut self, from: Point) -> Point {
        [from[0] + self.number(), from[1] + self.number()]
    }
}

/// An outline as straight pieces.
fn flatten(path: &str) -> Vec<Line> {
    let mut read = Reader { rest: path };
    let mut out: Vec<Line> = vec![];
    let (mut at, mut start, mut bend) = ([0.; 2], [0.; 2], None::<Point>);
    let mut letter = 'M';
    loop {
        if let Some(c) = read.letter() {
            letter = c;
        } else if !read.more() {
            break;
        }
        let small = letter.is_ascii_lowercase();
        let from = if small { at } else { [0.; 2] };
        let mut next = None;
        match letter.to_ascii_uppercase() {
            'M' => {
                at = read.point(from);
                start = at;
                out.push(vec![at]);
                letter = if small { 'l' } else { 'L' };
            }
            'L' => go(&mut out, &mut at, read.point(from)),
            'H' => {
                let to = [from[0] + read.number(), at[1]];
                go(&mut out, &mut at, to);
            }
            'V' => {
                let to = [at[0], from[1] + read.number()];
                go(&mut out, &mut at, to);
            }
            c @ ('C' | 'S') => {
                let mirror = |b: Point| [2. * at[0] - b[0], 2. * at[1] - b[1]];
                let a = if c == 'C' {
                    read.point(from)
                } else {
                    bend.map_or(at, mirror)
                };
                let (b, to, first) = (read.point(from), read.point(from), at);
                for i in 1..=STEPS {
                    let t = i as f32 / STEPS as f32;
                    let u = 1. - t;
                    let on = |k: usize| {
                        u * u * u * first[k]
                            + 3. * u * u * t * a[k]
                            + 3. * u * t * t * b[k]
                            + t * t * t * to[k]
                    };
                    go(&mut out, &mut at, [on(0), on(1)]);
                }
                next = Some(b);
            }
            'A' => {
                let radius = read.number();
                read.number();
                read.number();
                let (wide, clock) = (read.number() != 0., read.number() != 0.);
                let to = read.point(from);
                round(&mut out, &mut at, to, radius, wide, clock);
            }
            _ => {
                go(&mut out, &mut at, start);
                if !read.more() && read.rest.is_empty() {
                    break;
                }
            }
        }
        bend = next;
    }
    out
}

fn go(out: &mut Vec<Line>, at: &mut Point, to: Point) {
    // After a closed shape the next one may begin without saying so.
    if out.last().is_none() {
        out.push(vec![*at]);
    }
    if let Some(line) = out.last_mut() {
        line.push(to);
    }
    *at = to;
}

/// A piece of a circle between two points.
fn round(out: &mut Vec<Line>, at: &mut Point, to: Point, radius: f32, wide: bool, clock: bool) {
    let a = *at;
    let d = [(to[0] - a[0]) / 2., (to[1] - a[1]) / 2.];
    let half = d[0].hypot(d[1]);
    if half <= 0. {
        return;
    }
    let r = radius.max(half);
    let up = (r * r - half * half).max(0.).sqrt() / half * if wide == clock { -1. } else { 1. };
    let mid = [a[0] + d[0] - d[1] * up, a[1] + d[1] + d[0] * up];
    let turn = |p: Point| (p[1] - mid[1]).atan2(p[0] - mid[0]);
    let (first, full) = (turn(a), std::f32::consts::TAU);
    let mut by = turn(to) - first;
    if clock && by <= 0. {
        by += full;
    } else if !clock && by >= 0. {
        by -= full;
    }
    let steps = (by.abs() / full * 28.).ceil().max(2.) as u32;
    for i in 1..steps {
        let t = first + by * i as f32 / steps as f32;
        go(out, at, [mid[0] + r * t.cos(), mid[1] + r * t.sin()]);
    }
    go(out, at, to);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dark share of the pixels both signs have, of all either has.
    fn alike(a: &[u8], b: &[u8]) -> f32 {
        let pairs = || a.iter().zip(b).step_by(4);
        let both: u32 = pairs().map(|(a, b)| u32::from(*a.min(b))).sum();
        let any: u32 = pairs().map(|(a, b)| u32::from(*a.max(b))).sum();
        both as f32 / any.max(1) as f32
    }

    #[test]
    fn every_sign_stays_in_its_field_and_has_a_shape_of_its_own() {
        let mut twins = Vec::new();
        for side in [13, 16, 21, 32] {
            let all: Vec<_> = Sign::LIST.iter().map(|&s| (s, picture(s, side))).collect();
            for (n, (sign, ink)) in all.iter().enumerate() {
                assert_eq!(ink.len(), (side * side * 4) as usize);
                let dark: u32 = ink.iter().step_by(4).map(|&v| u32::from(v)).sum();
                let part = dark as f32 / 255. / (side * side) as f32;
                assert!((0.03..0.75).contains(&part), "{sign:?} fills {part}");
                for (other, ink2) in &all[n + 1..] {
                    if [Sign::Blood, Sign::BloodRim].contains(sign) {
                        continue;
                    }
                    let same = alike(ink, ink2);
                    if same >= 0.8 {
                        twins.push(format!("{sign:?} and {other:?} at {side}: {same}"));
                    }
                }
            }
        }
        assert!(twins.is_empty(), "{twins:#?}");
    }

    #[test]
    fn outlines_are_read_with_curves_and_circles() {
        let line = flatten("M1 2h3v-1l.5.5.5-.5z");
        assert_eq!(
            line,
            [[[1., 2.], [4., 2.], [4., 1.], [4.5, 1.5], [5., 1.], [1., 2.]]]
        );
        let ring = flatten("M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0z");
        for p in &ring[0] {
            assert!(((p[0] - 12.).hypot(p[1] - 12.) - 9.).abs() < 0.01, "{p:?}");
        }
        assert!(within(&ring, [12., 12.]) && !within(&ring, [2., 12.]));
    }
}
