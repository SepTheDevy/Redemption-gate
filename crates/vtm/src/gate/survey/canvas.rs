//! A picture for the maps: areas, lines, discs and letters with soft edges, and labels that keep clear of each other.
use super::letters::{self, HIGH};

/// A colour on the screen, from nought to one.
pub(super) type Colour = [f32; 3];
/// A place on the picture. The first row is at the top.
pub(super) type Dot = [f32; 2];

pub(super) const fn rgb(hex: u32) -> Colour {
    [
        (hex >> 16 & 255) as f32 / 255.,
        (hex >> 8 & 255) as f32 / 255.,
        (hex & 255) as f32 / 255.,
    ]
}

/// What letters and marks stand on.
const SHADE: Colour = rgb(0x0b0c0f);

pub(super) struct Canvas {
    pub wide: usize,
    pub high: usize,
    dots: Vec<Colour>,
    /// Marks and labels so far: left, top, right, bottom.
    taken: Vec<[f32; 4]>,
}

/// Distance from a dot to a line between two others.
fn away(p: Dot, a: Dot, b: Dot) -> f32 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let long = d[0] * d[0] + d[1] * d[1];
    let t = ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / long.max(1e-6);
    let t = t.clamp(0., 1.);
    (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1])
}

impl Canvas {
    pub fn new(wide: usize, high: usize, ground: Colour) -> Self {
        Self {
            wide,
            high,
            dots: vec![ground; wide * high],
            taken: Vec::new(),
        }
    }

    pub fn blend(&mut self, x: i32, y: i32, colour: Colour, share: f32) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        if x < self.wide && y < self.high && share > 0. {
            for (d, c) in self.dots[y * self.wide + x].iter_mut().zip(colour) {
                *d += (c - *d) * share.min(1.);
            }
        }
    }

    /// Calls `paint` for every dot of a convex area with its colour and how much of it to put there.
    pub fn area(
        &mut self,
        corners: &[Dot],
        mut paint: impl FnMut(usize, usize) -> Option<(Colour, f32)>,
    ) {
        let edge = |pick: fn(f32, f32) -> f32| corners.iter().map(|c| c[1]).reduce(pick);
        let (Some(top), Some(bottom)) = (edge(f32::min), edge(f32::max)) else {
            return;
        };
        let rows = (top - 0.5).ceil().max(0.) as usize..self.high;
        for y in rows {
            let row = y as f32 + 0.5;
            if row > bottom {
                break;
            }
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                if (a[1] <= row) != (b[1] <= row) {
                    let x = a[0] + (row - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
            let first = (lo - 0.5).ceil().max(0.);
            let last = (hi - 0.5).floor().min(self.wide as f32 - 1.);
            if lo > hi || first > last {
                continue;
            }
            for x in first as usize..=last as usize {
                if let Some((colour, share)) = paint(x, y) {
                    self.blend(x as i32, y as i32, colour, share);
                }
            }
        }
    }

    pub fn line(&mut self, a: Dot, b: Dot, thick: f32, colour: Colour, share: f32) {
        let half = 0.5 * thick;
        let d = [b[0] - a[0], b[1] - a[1]];
        // Walk along the longer side and cover a few dots across it.
        let long = usize::from(d[1].abs() > d[0].abs());
        let slope = if d[long].abs() < 1e-3 {
            0.
        } else {
            d[1 - long] / d[long]
        };
        let reach = (half + 1.) * 1.5;
        let end = [self.wide, self.high][long] as f32;
        let first = (a[long].min(b[long]) - reach).floor().max(0.);
        let last = (a[long].max(b[long]) + reach).ceil().min(end);
        for m in first as i32..last.max(0.) as i32 {
            let t = (m as f32 + 0.5).clamp(a[long].min(b[long]), a[long].max(b[long]));
            let across = a[1 - long] + (t - a[long]) * slope;
            for n in (across - reach).floor() as i32..=(across + reach).ceil() as i32 {
                let (x, y) = if long == 0 { (m, n) } else { (n, m) };
                let off = away([x as f32 + 0.5, y as f32 + 0.5], a, b);
                self.blend(x, y, colour, share * (half + 0.5 - off).clamp(0., 1.));
            }
        }
    }

    pub fn arrow(&mut self, a: Dot, b: Dot, thick: f32, colour: Colour, share: f32) {
        self.line(a, b, thick, colour, share);
        let long = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-3);
        let [x, y] = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
        let head = (3.5 * thick).min(0.6 * long);
        for side in [-0.7, 0.7] {
            let back = [b[0] - head * (x + side * y), b[1] - head * (y - side * x)];
            self.line(b, back, thick, colour, share);
        }
    }

    /// Dots around a middle whose distance to it `cover` turns into a share.
    fn round(&mut self, at: Dot, reach: f32, colour: Colour, cover: impl Fn(f32) -> f32) {
        let span = |k: usize, end: usize| {
            let first = (at[k] - reach - 1.).floor().max(0.) as i32;
            first..((at[k] + reach + 1.).ceil().min(end as f32).max(0.) as i32)
        };
        for y in span(1, self.high) {
            for x in span(0, self.wide) {
                let off = (x as f32 + 0.5 - at[0]).hypot(y as f32 + 0.5 - at[1]);
                self.blend(x, y, colour, cover(off));
            }
        }
    }
    pub fn disc(&mut self, at: Dot, radius: f32, colour: Colour, share: f32) {
        self.round(at, radius, colour, |off| {
            share * (radius + 0.5 - off).clamp(0., 1.)
        });
    }
    pub fn ring(&mut self, at: Dot, radius: f32, thick: f32, colour: Colour, share: f32) {
        self.round(at, radius + thick, colour, |off| {
            share * (0.5 * thick + 0.5 - (off - radius).abs()).clamp(0., 1.)
        });
    }
    pub fn frame(&mut self, a: Dot, b: Dot, thick: f32, colour: Colour, share: f32) {
        let (c, d) = ([b[0], a[1]], [a[0], b[1]]);
        for (p, q) in [(a, c), (c, b), (b, d), (d, a)] {
            self.line(p, q, thick, colour, share);
        }
    }

    /// Writes a line of text from its upper left corner, on a dark edge that keeps it legible.
    pub fn text(&mut self, [x, y]: [i32; 2], scale: usize, text: &str, colour: Colour) {
        let size = scale as i32;
        let place = |[dx, dy]: [usize; 2]| (x + dx as i32 * size, y + dy as i32 * size);
        for (x, y) in letters::dots(text).map(place) {
            for dy in -1..=size {
                for dx in -1..=size {
                    self.blend(x + dx, y + dy, SHADE, 0.55);
                }
            }
        }
        for (x, y) in letters::dots(text).map(place) {
            for k in 0..size * size {
                self.blend(x + k % size, y + k / size, colour, 1.);
            }
        }
    }

    /// Labels keep clear of this place from now on.
    pub fn keep(&mut self, at: Dot, radius: f32) {
        self.taken.push([
            at[0] - radius,
            at[1] - radius,
            at[0] + radius,
            at[1] + radius,
        ]);
    }

    /// Writes a label beside a mark where nothing else is written. False when there is no room for it.
    pub fn label(&mut self, at: Dot, gap: f32, scale: usize, text: &str, colour: Colour) -> bool {
        let (w, h) = ((letters::width(text) * scale) as f32, (HIGH * scale) as f32);
        let (left, right) = (at[0] - gap - w, at[0] + gap);
        let (above, below) = (at[1] - gap - h, at[1] + gap);
        let (x, y) = (at[0] - 0.5 * w, at[1] - 0.5 * h);
        let places = [
            [right, y],
            [left, y],
            [x, above],
            [x, below],
            [right, above],
            [left, above],
            [right, below],
            [left, below],
        ];
        // A label without a gap belongs to an area and stands in its middle.
        let places = if gap > 0. { &places[..] } else { &[[x, y]] };
        let room = |[x, y]: Dot| {
            let own = [x - 1., y - 1., x + w + 1., y + h + 1.];
            let inside = own[0] >= 0.
                && own[1] >= 0.
                && own[2] <= self.wide as f32
                && own[3] <= self.high as f32;
            inside
                && !self
                    .taken
                    .iter()
                    .any(|t| t[0] < own[2] && own[0] < t[2] && t[1] < own[3] && own[1] < t[3])
        };
        let Some(&[x, y]) = places.iter().find(|p| room(**p)) else {
            return false;
        };
        self.taken.push([x - 1., y - 1., x + w + 1., y + h + 1.]);
        self.text([x as i32, y as i32], scale, text, colour);
        true
    }

    pub fn png(&self) -> Result<Vec<u8>, String> {
        let bytes = self
            .dots
            .iter()
            .flatten()
            .map(|v| (v * 255.).round() as u8)
            .collect::<Vec<_>>();
        vtm_trace::writer::encode_png_rgb(self.wide as u32, self.high as u32, &bytes)
            .map_err(|e| format!("{e:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Colour = [1.; 3];

    fn lit(c: &Canvas) -> usize {
        c.dots.iter().filter(|d| d[0] > 0.5).count()
    }

    #[test]
    fn areas_side_by_side_leave_no_gap_and_do_not_overlap() {
        let mut seen = vec![0; 40 * 30];
        let mut c = Canvas::new(40, 30, [0.; 3]);
        let [a, b, d, e] = [[3.2, 2.1], [33.7, 4.4], [30.1, 27.9], [1.5, 22.6]];
        for half in [[a, b, d], [a, d, e]] {
            c.area(&half, |x, y| {
                seen[y * 40 + x] += 1;
                Some((WHITE, 1.))
            });
        }
        assert!(seen.iter().all(|n| *n < 2));
        assert!((560..720).contains(&lit(&c)), "{}", lit(&c));
        // Corners outside the picture are cut off.
        c.area(
            &[[-50., -50.], [90., -50.], [90., 90.], [-50., 90.]],
            |_, _| Some((WHITE, 1.)),
        );
        assert_eq!(lit(&c), 40 * 30);
    }

    #[test]
    fn a_line_is_as_thick_as_asked_in_every_direction() {
        for to in [[90., 10.], [10., 90.], [80., 80.], [40., 95.]] {
            let mut c = Canvas::new(100, 100, [0.; 3]);
            c.line([10., 10.], to, 3., WHITE, 1.);
            let long = (to[0] - 10.).hypot(to[1] - 10.);
            let wide = c.dots.iter().map(|d| d[0]).sum::<f32>() / long;
            assert!((2.7..3.5).contains(&wide), "{to:?} {wide}");
        }
    }

    #[test]
    fn labels_do_not_cover_each_other() {
        let mut c = Canvas::new(100, 60, [0.; 3]);
        c.keep([50., 30.], 4.);
        let mut count = 0;
        while c.label([50., 30.], 6., 1, "AB", WHITE) {
            count += 1;
        }
        assert_eq!(count, 4);
        let boxes = &c.taken;
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                assert!(a[0] >= b[2] || b[0] >= a[2] || a[1] >= b[3] || b[1] >= a[3]);
            }
        }
        assert!(!c.label([2., 30.], 0., 2, "LONG NAME", WHITE));
    }
}
