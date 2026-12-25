//! Icons at the size they are shown. The game's art is small, so it is brought
//! to the pixels of the screen once with a soft filter and then kept. Colours
//! are multiplied with their alpha, so transparent borders cannot darken the
//! edges.

/// A decoded picture: straight RGBA, rows from the top.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Alpha that counts as part of the picture when it is cropped. The game's own
/// one-bit alpha draws the line at the same place.
const SEEN: u8 = 127;

impl Picture {
    fn alpha(&self, x: usize, y: usize) -> u8 {
        self.rgba[(y * self.width + x) * 4 + 3]
    }

    /// Left, top, right and bottom of what can be seen, the last two outside.
    pub fn visible(&self) -> Option<[usize; 4]> {
        let (mut l, mut t, mut r, mut b) = (self.width, self.height, 0, 0);
        for y in 0..self.height {
            for x in 0..self.width {
                if self.alpha(x, y) > SEEN {
                    (l, t) = (l.min(x), t.min(y));
                    (r, b) = (r.max(x + 1), b.max(y + 1));
                }
            }
        }
        (l < r && t < b).then_some([l, t, r, b])
    }
}

/// What a picture is baked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Order {
    /// The box in pixels.
    pub size: (u32, u32),
    /// Free pixels on each side.
    pub margin: f32,
    /// Brightness; more than 1 cannot be had from a tint.
    pub gain: f32,
}

/// A picture ready for a sheet, premultiplied RGBA in the size of its box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::gate) struct Baked {
    pub size: (u32, u32),
    pub ink: Vec<u8>,
}

/// The weight of a source pixel at a distance of `d` pixels (Catmull-Rom).
fn cubic(d: f32) -> f32 {
    let d = d.abs();
    if d < 1. {
        (1.5 * d - 2.5) * d * d + 1.
    } else if d < 2. {
        ((-0.5 * d + 2.5) * d - 4.) * d + 2.
    } else {
        0.
    }
}

/// For each pixel of a row the first source pixel and the weights from there.
fn taps(count: u32, offset: f32, scale: f32, from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    // Reducing widens the filter so that every source pixel takes part.
    let wide = (1. / scale).max(1.);
    (0..count)
        .map(|i| {
            let at = from as f32 + (i as f32 + 0.5 - offset) / scale;
            let first = (at - 2. * wide - 0.5).ceil() as i64;
            let last = (at + 2. * wide - 0.5).floor() as i64;
            let weights: Vec<f32> = (first..=last)
                .map(|p| cubic((p as f32 + 0.5 - at) / wide) / wide)
                .collect();
            // Outside the picture there is nothing: its edge fades out.
            let skip = (from as i64 - first).clamp(0, weights.len() as i64) as usize;
            let end = (to as i64 - first).clamp(skip as i64, weights.len() as i64) as usize;
            ((first + skip as i64) as usize, weights[skip..end].to_vec())
        })
        .collect()
}

/// Brings the visible part into the box, centred and in its own proportions.
pub(in crate::gate) fn bake(picture: &Picture, order: Order) -> Option<Baked> {
    let [l, t, r, b] = picture.visible()?;
    let (w, h) = order.size;
    let (sw, sh) = ((r - l) as f32, (b - t) as f32);
    let room = |n: u32| n as f32 - 2. * order.margin;
    if room(w) < 1. || room(h) < 1. {
        return None;
    }
    let scale = (room(w) / sw).min(room(h) / sh);
    let offset = |n: u32, s: f32| ((n as f32 - s * scale) * 0.5).max(0.);
    let across = taps(w, offset(w, sw), scale, l, r);
    let down = taps(h, offset(h, sh), scale, t, b);
    // Across first: one line of the box for each line of the source.
    let mut lines = vec![[0f32; 4]; w as usize * (b - t)];
    for (line, y) in lines.chunks_exact_mut(w as usize).zip(t..b) {
        for (out, (first, weights)) in line.iter_mut().zip(&across) {
            for (k, weight) in weights.iter().enumerate() {
                let at = (y * picture.width + first + k) * 4;
                let p = &picture.rgba[at..at + 4];
                let alpha = f32::from(p[3]) / 255. * weight;
                for c in 0..3 {
                    out[c] += f32::from(p[c]) * alpha;
                }
                out[3] += 255. * alpha;
            }
        }
    }
    // An edge drawn several times as large gets soft. Pull it together again.
    let crisp = (1. + (scale - 1.) * 0.45).clamp(1., 2.4);
    let mut ink = vec![0; (w * h * 4) as usize];
    for (y, (first, weights)) in down.iter().enumerate() {
        for x in 0..w as usize {
            let mut sum = [0f32; 4];
            for (k, weight) in weights.iter().enumerate() {
                let p = lines[(first + k - t) * w as usize + x];
                for c in 0..4 {
                    sum[c] += p[c] * weight;
                }
            }
            let soft = sum[3];
            if soft <= 1. {
                continue;
            }
            let alpha = ((soft - 127.5) * crisp + 127.5).clamp(0., 255.);
            let at = (y * w as usize + x) * 4;
            for c in 0..3 {
                let colour = (sum[c] / soft * 255. * order.gain).clamp(0., 255.);
                ink[at + c] = (colour * alpha / 255.).round() as u8;
            }
            ink[at + 3] = alpha.round() as u8;
        }
    }
    Some(Baked {
        size: order.size,
        ink,
    })
}

/// How strong the outline is beside a full pixel.
const RIM: f32 = 185. / 255.;

/// The outline of a baked picture as a white mask. `width` in pixels.
pub(in crate::gate) fn outline(baked: &Baked, width: f32) -> Vec<u8> {
    let (w, h) = (baked.size.0 as i32, baked.size.1 as i32);
    let alpha = |x: i32, y: i32| baked.ink[((y * w + x) * 4 + 3) as usize];
    let reach = width.ceil() as i32;
    let near: Vec<(i32, i32, f32)> = (-reach..=reach)
        .flat_map(|v| (-reach..=reach).map(move |u| (u, v)))
        .filter_map(|(u, v)| {
            let d = (u as f32).hypot(v as f32);
            let part = (width + 1. - d).clamp(0., 1.);
            (part > 0.).then_some((u, v, part * RIM))
        })
        .collect();
    // Most of the box is empty: note which columns of a line have anything.
    let spans: Vec<Option<(i32, i32)>> = (0..h)
        .map(|y| {
            let first = (0..w).find(|&x| alpha(x, y) > 0)?;
            let last = (0..w).rev().find(|&x| alpha(x, y) > 0)?;
            Some((first, last))
        })
        .collect();
    let mut out = vec![0; baked.ink.len()];
    for y in 0..h {
        let rows = (y - reach).max(0)..(y + reach + 1).min(h);
        let span = rows.filter_map(|v| spans[v as usize]);
        let Some((l, r)) = span.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) else {
            continue;
        };
        for x in (l - reach).max(0)..=(r + reach).min(w - 1) {
            if alpha(x, y) >= 250 {
                continue;
            }
            let mut edge = 0f32;
            for &(u, v, part) in &near {
                let (i, j) = (x + u, y + v);
                if i >= 0 && j >= 0 && i < w && j < h {
                    edge = edge.max(f32::from(alpha(i, j)) * part);
                }
            }
            let at = ((y * w + x) * 4) as usize;
            out[at..at + 4].fill(edge.round() as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(w: usize, h: usize, f: impl Fn(usize, usize) -> [u8; 4]) -> Picture {
        Picture {
            width: w,
            height: h,
            rgba: (0..w * h).flat_map(|i| f(i % w, i / w)).collect(),
        }
    }
    fn order(size: (u32, u32), margin: f32) -> Order {
        Order {
            size,
            margin,
            gain: 1.,
        }
    }

    #[test]
    fn thin_weapon_keeps_colour_and_fits_its_outline() {
        // The clear pixels are blue: none of it may show at the edges.
        let src = drawn(64, 64, |x, y| {
            let on = x.abs_diff(y) < 2 && (3..61).contains(&x);
            if on { [255, 0, 0, 255] } else { [0, 0, 255, 0] }
        });
        for size in [14u32, 36, 45, 76, 152, 230] {
            let b = bake(&src, order((size, size), 1.)).unwrap();
            let mut full = 0;
            for p in b.ink.chunks_exact(4) {
                assert_eq!((p[1], p[2]), (0, 0));
                assert!(p[0].abs_diff(p[3]) <= 1, "dark rim: {p:?}");
                full += usize::from(p[3] > 90);
            }
            assert!(full >= size as usize - 6, "{size}: {full}");
            let rim = outline(&b, 1.);
            // The outline is as strong as the ink beside it.
            let most = |p: &[u8]| p.chunks_exact(4).map(|p| p[3]).max().unwrap();
            assert!(f32::from(most(&rim)) >= f32::from(most(&b.ink)) * RIM - 1.);
        }
    }

    #[test]
    fn any_size_keeps_the_proportions_and_the_middle() {
        let src = drawn(40, 48, |x, y| {
            let on = (10..30).contains(&x) && (4..44).contains(&y);
            [200, 180, 90, if on { 255 } else { 0 }]
        });
        for (w, h) in [(100u32, 100u32), (31, 31), (12, 12), (300, 64)] {
            let b = bake(&src, order((w, h), 2.)).unwrap();
            let shown = Picture {
                width: w as usize,
                height: h as usize,
                rgba: b.ink,
            };
            let [l, t, r, bottom] = shown.visible().unwrap();
            assert!(l.abs_diff(w as usize - r) <= 1 && t.abs_diff(h as usize - bottom) <= 1);
            assert!(t <= 3 && (r - l).abs_diff((bottom - t) / 2) <= 1, "{w}");
        }
    }

    #[test]
    fn brightness_and_flat_colours_survive_the_filter() {
        let src = drawn(9, 9, |_, _| [100, 60, 30, 255]);
        let mut o = order((50, 50), 0.);
        o.gain = 1.5;
        let b = bake(&src, o).unwrap();
        let at = (25 * 50 + 25) * 4;
        assert_eq!(b.ink[at..at + 4], [150, 90, 45, 255]);
    }

    #[test]
    fn transparent_assets_have_no_false_outline() {
        let src = drawn(16, 16, |_, _| [255, 255, 255, 0]);
        assert!(bake(&src, order((36, 36), 1.)).is_none());
        let speck = drawn(4, 4, |_, _| [9, 9, 9, 255]);
        assert!(bake(&speck, order((2, 2), 1.)).is_none());
    }
}
