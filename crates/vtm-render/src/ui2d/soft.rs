//! Draws a [`UiFrame`] without a graphics card, by the formulas of `shaders/ui2d.wgsl`.
//!
//! It is the reference for tests and golden pictures, not a fast way to the screen.

use super::{
    ARC, Area, Batch, Corner, DIAMOND, GLOW, OPAQUE, PART, Point, Round, SHAPE_MASK, STRIP, Shape,
    TEXTURED, UiFrame, UiTextures,
};

/// Stands for the pixels of a texture that only the graphics card has.
pub const NO_PIXELS: [u8; 4] = [128, 128, 128, 255];

/// A picture in premultiplied RGBA, rows from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The pixels a batch reads.
#[derive(Clone, Copy)]
struct Sheet<'a> {
    size: (u32, u32),
    pixels: &'a [u8],
    repeat: bool,
}

impl Picture {
    /// Fully transparent.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            rgba: vec![0; width as usize * height as usize * 4],
        }
    }

    /// One straight `0xAARRGGBB` colour everywhere.
    pub fn filled(width: u32, height: u32, argb: u32) -> Self {
        let rgba = super::premultiply(&[argb]).repeat(width as usize * height as usize);
        Self {
            width,
            height,
            rgba,
        }
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = (y as usize * self.width as usize + x as usize) * 4;
        self.rgba[at..at + 4].try_into().unwrap_or_default()
    }

    /// Draws the list on top of what is there.
    pub fn paint(&mut self, frame: &UiFrame, textures: &UiTextures) {
        for b in frame.batches() {
            let item = b.texture.and_then(|id| textures.items().get(&id));
            let sheet = item.map(|i| Sheet {
                size: if i.target { (1, 1) } else { i.size },
                pixels: if i.target { &NO_PIXELS } else { &i.pixels },
                repeat: b.repeat,
            });
            let range = b.first as usize..(b.first + b.count) as usize;
            for t in frame.indices()[range].chunks_exact(3) {
                let corners = [t[0], t[1], t[2]].map(|i| frame.corners()[i as usize]);
                self.triangle(frame, b, sheet, corners);
            }
        }
    }

    fn triangle(&mut self, frame: &UiFrame, b: &Batch, sheet: Option<Sheet>, mut c: [Corner; 3]) {
        // 1/256 pixel, as graphics cards count.
        let fixed = |v: f32| (v.clamp(-1e6, 1e6) * 256.).round() as i64;
        let mut p = c.map(|c| [fixed(c.pos[0]), fixed(c.pos[1])]);
        let side = |a: [i64; 2], b: [i64; 2], x: i64, y: i64| {
            (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
        };
        let mut area = side(p[0], p[1], p[2][0], p[2][1]);
        if area == 0 {
            return;
        }
        if area < 0 {
            p.swap(1, 2);
            c.swap(1, 2);
            area = -area;
        }
        // A pixel on an edge belongs to the triangle whose left or top edge it is.
        let rule = |a: [i64; 2], b: [i64; 2]| {
            let top_left = b[1] < a[1] || (b[1] == a[1] && b[0] > a[0]);
            i64::from(!top_left)
        };
        let edges = [(p[1], p[2]), (p[2], p[0]), (p[0], p[1])];
        let least = edges.map(|(a, b)| rule(a, b));
        let bounds = |k: usize, size: u32| {
            let low = p.iter().map(|p| p[k]).min().unwrap_or(0) >> 8;
            let high = (p.iter().map(|p| p[k]).max().unwrap_or(0) >> 8) + 1;
            let end = i64::from(b.clip.bounds[k + 2].min(size));
            low.max(i64::from(b.clip.bounds[k]))..high.min(end)
        };
        let bits = c[0].shape;
        let shape = match bits & SHAPE_MASK {
            0 => None,
            i => frame.shapes().get(i as usize),
        };
        let round = match b.clip.round {
            0 => None,
            i => frame.rounds().get(i as usize),
        };
        for y in bounds(1, self.height) {
            for x in bounds(0, self.width) {
                let (px, py) = (x * 256 + 128, y * 256 + 128);
                let w = edges.map(|(a, b)| side(a, b, px, py));
                if (0..3).any(|i| w[i] < least[i]) {
                    continue;
                }
                let w = w.map(|w| w as f32 / area as f32);
                let mix = |f: &dyn Fn(&Corner) -> f32| {
                    f(&c[0]) * w[0] + f(&c[1]) * w[1] + f(&c[2]) * w[2]
                };
                let mut colour: [f32; 4] =
                    std::array::from_fn(|k| mix(&|c| f32::from(c.colour[k]) / 255.));
                let uv = [mix(&|c| c.uv[0]), mix(&|c| c.uv[1])];
                if bits & TEXTURED != 0 {
                    let uv = shape.map_or(uv, |s| limited(uv, s.limit));
                    let mut texel = sheet.map_or([0.; 4], |s| s.sample(uv));
                    if bits & OPAQUE != 0 {
                        texel[3] = 1.;
                    }
                    colour = std::array::from_fn(|k| colour[k] * texel[k]);
                }
                let mut cover = 1.;
                if let Some(s) = shape {
                    cover *= coverage(s, [mix(&|c| c.local[0]), mix(&|c| c.local[1])], uv[0]);
                }
                if let Some(r) = round {
                    cover *= inside(r, [x as f32 + 0.5, y as f32 + 0.5]);
                }
                self.blend(x, y, colour.map(|v| v * cover));
            }
        }
    }

    fn blend(&mut self, x: i64, y: i64, src: [f32; 4]) {
        let at = (y as usize * self.width as usize + x as usize) * 4;
        for (k, v) in self.rgba[at..at + 4].iter_mut().enumerate() {
            let out = src[k] + f32::from(*v) / 255. * (1. - src[3]);
            *v = (out * 255.).round().clamp(0., 255.) as u8;
        }
    }
}

impl Sheet<'_> {
    /// The mean of the four nearest pixels by their distance.
    fn sample(&self, uv: Point) -> [f32; 4] {
        let at = |v: i64, size: u32| {
            let size = i64::from(size);
            (if self.repeat {
                v.rem_euclid(size)
            } else {
                v.clamp(0, size - 1)
            }) as usize
        };
        let [x, y] = uv.map(|v| v.clamp(-1e9, 1e9) - 0.5);
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let (x, y) = (x.floor() as i64, y.floor() as i64);
        let mut out = [0.; 4];
        for (dx, dy, w) in [
            (0, 0, (1. - fx) * (1. - fy)),
            (1, 0, fx * (1. - fy)),
            (0, 1, (1. - fx) * fy),
            (1, 1, fx * fy),
        ] {
            let i = at(y + dy, self.size.1) * self.size.0 as usize + at(x + dx, self.size.0);
            for (o, v) in out.iter_mut().zip(&self.pixels[i * 4..i * 4 + 4]) {
                *o += f32::from(*v) / 255. * w;
            }
        }
        out
    }
}

/// How far `p` lies outside a box around the origin with rounded corners (negative inside).
fn rounded_box(p: Point, half: Point, radius: f32) -> f32 {
    let q = [p[0].abs() - half[0] + radius, p[1].abs() - half[1] + radius];
    q[0].max(q[1]).min(0.) + q[0].max(0.).hypot(q[1].max(0.)) - radius
}

fn arc(p: Point, [middle, half, cos, sin]: [f32; 4]) -> f32 {
    let x = p[0].abs();
    let q = [cos * x - sin * p[1], sin * x + cos * p[1]];
    let ends = q[0].hypot(((middle - q[1]).abs() - half).max(0.));
    let ends = if q[0] < 0. { -ends } else { ends };
    ((q[0].hypot(q[1]) - middle).abs() - half).max(ends)
}

fn strip(p: Point, along: f32, [period, on, shift, _]: [f32; 4]) -> f32 {
    let side = p[0].abs() - p[1];
    if period <= 0. {
        return side;
    }
    let t = along - shift - on * 0.5;
    let t = t - period * (t / period + 0.5).floor();
    side.max(t.abs() - on * 0.5)
}

/// The nearest place a shape may read, see [`Shape::limit`].
fn limited(uv: Point, [low, high]: [u32; 2]) -> Point {
    let place = |word: u32, k: usize| (word >> (16 * k) & 0xffff) as f32 / 8.;
    std::array::from_fn(|k| match place(high, k) {
        0. => uv[k],
        high => uv[k].min(high).max(place(low, k)),
    })
}

/// The part of a pixel a shape covers. `p` counts from its centre.
fn coverage(s: &Shape, p: Point, along: f32) -> f32 {
    let [a, b, radius, width] = s.size;
    let d = match s.kind {
        PART => return 1.,
        DIAMOND => (p[0].abs() * b + p[1].abs() * a - a * b) / a.hypot(b).max(1e-6),
        ARC => arc(p, s.size),
        STRIP => strip(p, along, s.size),
        _ => rounded_box(p, [a, b], radius),
    };
    let soft = |t: f32| t * t * (3. - 2. * t);
    if s.kind == GLOW {
        return soft((1. - d / s.edge).clamp(0., 1.)) * (0.5 + d).clamp(0., 1.);
    }
    let d = if width > 0. && s.kind != ARC && s.kind != STRIP {
        d.max(-(d + width))
    } else {
        d
    };
    let t = (0.5 - d / s.edge).clamp(0., 1.);
    if s.edge > 1. { soft(t) } else { t }
}

fn inside(r: &Round, p: Point) -> f32 {
    let d = rounded_box([p[0] - r.centre[0], p[1] - r.centre[1]], r.half, r.radius);
    (0.5 - d).clamp(0., 1.)
}

/// The mean colour of an area, for tests of whole pictures.
pub fn mean(p: &Picture, [x, y, w, h]: Area) -> [f32; 4] {
    let mut sum = [0.; 4];
    let xs = (x.max(0.) as u32)..((x + w) as u32).min(p.width);
    let ys = (y.max(0.) as u32)..((y + h) as u32).min(p.height);
    let n = (xs.len() * ys.len()).max(1) as f32;
    for y in ys {
        for x in xs.clone() {
            for (s, v) in sum.iter_mut().zip(p.pixel(x, y)) {
                *s += f32::from(v) / n;
            }
        }
    }
    sum
}
