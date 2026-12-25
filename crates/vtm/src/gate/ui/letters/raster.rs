//! Turns outlines into grey pictures. Every pixel gets exactly the share of
//! its area that the shape covers, at any size and at any fraction of a pixel.
use super::shape::Outline;

/// Letters start at one of four places inside a pixel.
pub(in crate::gate) const STEPS: u8 = 4;
/// No letter is painted larger than this, whatever the caller asks for.
const LARGEST: i32 = 1024;

/// A painted letter. `left` and `top` lead from the pen on the base line to
/// the first pixel, y down. One byte per pixel, the first row on top.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::gate) struct Stamp {
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub h: i32,
    pub alpha: Vec<u8>,
}

/// How a shape is painted. Sizes are pixels per unit of the outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Paint {
    pub width: f32,
    pub height: f32,
    /// Start of the pen inside its pixel, in quarters.
    pub step: u8,
    /// Extra width of upright strokes, in pixels.
    pub bold: f32,
}

/// None for an empty shape, for one without any ink and for absurd sizes.
pub(in crate::gate) fn paint(shape: &Outline, p: Paint) -> Option<Stamp> {
    let mut s = shape.clone();
    s.map(|x, y| (x * p.width, y * p.height));
    if p.bold > 0. {
        s.embolden(p.bold, 0.);
    }
    let shift = f32::from(p.step % STEPS) / f32::from(STEPS);
    let [l, d, r, u] = s.bounds()?;
    if ![l, d, r, u].iter().all(|v| v.abs() < LARGEST as f32) {
        return None;
    }
    let (left, right) = ((l + shift).floor() as i32, (r + shift).ceil() as i32);
    let (top, bottom) = ((-u).floor() as i32, (-d).ceil() as i32);
    let (w, h) = (right - left, bottom - top);
    if !(1..=LARGEST).contains(&w) || !(1..=LARGEST).contains(&h) {
        return None;
    }
    s.map(|x, y| (x + shift - left as f32, -y - top as f32));
    let mut area = Area::new(w as usize, h as usize);
    s.lines(0.03, |a, b| area.line(a, b));
    Some(Stamp {
        left,
        top,
        w,
        h,
        alpha: area.coverage(),
    })
}

/// Collects for each pixel how much the cover changes from its left
/// neighbour. The running sum of a row is then the covered area.
pub(super) struct Area {
    w: usize,
    h: usize,
    /// Two more columns than the picture has: the change right of an edge.
    change: Vec<f32>,
}

impl Area {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            change: vec![0.; (w + 2) * h],
        }
    }

    pub fn line(&mut self, a: (f32, f32), b: (f32, f32)) {
        if a.1 == b.1 {
            return;
        }
        let (sign, a, b) = if a.1 < b.1 { (1., a, b) } else { (-1., b, a) };
        let slope = (b.0 - a.0) / (b.1 - a.1);
        let edge = self.w as f32;
        let mut x = a.0;
        let from = (a.1.max(0.) as usize).min(self.h);
        let to = (b.1.ceil().max(0.) as usize).min(self.h);
        for y in from..to {
            let row = &mut self.change[y * (self.w + 2)..(y + 1) * (self.w + 2)];
            let dy = (y as f32 + 1.).min(b.1) - (y as f32).max(a.1);
            let next = x + slope * dy;
            let d = dy * sign;
            let (x0, x1) = if x < next { (x, next) } else { (next, x) };
            let (x0, x1) = (x0.clamp(0., edge), x1.clamp(0., edge));
            x = next;
            let first = x0.floor();
            let last = x1.ceil();
            let (i, j) = (first as usize, last as usize);
            if j <= i + 1 {
                let part = 0.5 * (x0 + x1) - first;
                row[i] += d * (1. - part);
                row[i + 1] += d * part;
                continue;
            }
            // The line crosses several pixels of this row: a triangle at each
            // end, equal steps between them.
            let s = 1. / (x1 - x0);
            let in0 = 1. - (x0 - first);
            let in1 = 1. - (last - x1);
            let head = 0.5 * s * in0 * in0;
            let tail = 0.5 * s * in1 * in1;
            row[i] += d * head;
            if j == i + 2 {
                row[i + 1] += d * (1. - head - tail);
            } else {
                let second = s * (in0 + 0.5);
                row[i + 1] += d * (second - head);
                for v in &mut row[i + 2..j - 1] {
                    *v += d * s;
                }
                let before = second + (j - i - 3) as f32 * s;
                row[j - 1] += d * (1. - before - tail);
            }
            row[j] += d * tail;
        }
    }

    /// Hands over the covered share of each pixel, row by row.
    pub fn shares(&self, mut each: impl FnMut(usize, f32)) {
        for (y, row) in self.change.chunks_exact(self.w + 2).enumerate() {
            let mut sum = 0.;
            for (x, v) in row[..self.w].iter().enumerate() {
                sum += v;
                // Parts that overlap count once.
                each(y * self.w + x, sum.abs().min(1.));
            }
        }
    }

    fn coverage(&self) -> Vec<u8> {
        let mut out = vec![0; self.w * self.h];
        self.shares(|i, v| out[i] = (v * 255. + 0.5) as u8);
        out
    }
}
