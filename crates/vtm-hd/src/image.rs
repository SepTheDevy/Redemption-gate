//! Pixel work of the generator: wrap padding, crop, the Lanczos-3 resize,
//! nearest-neighbour enlargement and the alpha threshold.
//!
//! Images are 8-bit, channels interleaved, rows from top to bottom (viewer order, §6), pixels from left to right.

use std::f64::consts::PI;

/// An 8-bit image with `channels` interleaved channels per pixel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Img {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub data: Vec<u8>,
}

impl Img {
    /// An image over `data`; panics when the length does not match the sides.
    pub fn new(width: usize, height: usize, channels: usize, data: Vec<u8>) -> Img {
        assert_eq!(data.len(), width * height * channels, "image data length");
        Img {
            width,
            height,
            channels,
            data,
        }
    }

    /// One channel of the image as a 1-channel image.
    pub fn channel(&self, c: usize) -> Img {
        let data = self
            .data
            .chunks_exact(self.channels)
            .map(|p| p[c])
            .collect();
        Img::new(self.width, self.height, 1, data)
    }

    /// The first `n` channels of every pixel.
    pub fn first_channels(&self, n: usize) -> Img {
        let mut data = Vec::with_capacity(self.width * self.height * n);
        for p in self.data.chunks_exact(self.channels) {
            data.extend_from_slice(&p[..n]);
        }
        Img::new(self.width, self.height, n, data)
    }

    /// Interleaves a 3-channel colour image with a 1-channel alpha image of the same sides.
    pub fn with_alpha(&self, alpha: &Img) -> Img {
        assert_eq!(self.channels, 3);
        assert_eq!(alpha.channels, 1);
        assert_eq!((self.width, self.height), (alpha.width, alpha.height));
        let mut data = Vec::with_capacity(self.width * self.height * 4);
        for (p, a) in self.data.chunks_exact(3).zip(&alpha.data) {
            data.extend_from_slice(p);
            data.push(*a);
        }
        Img::new(self.width, self.height, 4, data)
    }
}

/// The widest wrap margin: px = min(32, W), py = min(32, H).
pub const MAX_WRAP: usize = 32;

/// The wrap margins (px, py) of a `w × h` image.
pub fn wrap_margins(w: usize, h: usize) -> (usize, usize) {
    (w.min(MAX_WRAP), h.min(MAX_WRAP))
}

/// Extends the image by `px` columns on the left and right and `py` rows on the top and bottom, taken from the
/// opposite edge as if the image repeated. Needs `px <= width` and `py <= height`.
pub fn wrap_pad(img: &Img, px: usize, py: usize) -> Img {
    let (w, h, c) = (img.width, img.height, img.channels);
    assert!(px <= w && py <= h, "wrap margin wider than the image");
    let (pw, ph) = (w + 2 * px, h + 2 * py);
    let mut data = Vec::with_capacity(pw * ph * c);
    for y in 0..ph {
        let sy = (y + h - py) % h;
        for x in 0..pw {
            let sx = (x + w - px) % w;
            let at = (sy * w + sx) * c;
            data.extend_from_slice(&img.data[at..at + c]);
        }
    }
    Img::new(pw, ph, c, data)
}

/// Extends the image like [`wrap_pad`] by repeating its edge pixels: for art that is shown once, where the opposite
/// edge would bleed in.
pub fn clamp_pad(img: &Img, px: usize, py: usize) -> Img {
    let (w, h, c) = (img.width, img.height, img.channels);
    let (pw, ph) = (w + 2 * px, h + 2 * py);
    let mut data = Vec::with_capacity(pw * ph * c);
    for y in 0..ph {
        let sy = y.saturating_sub(py).min(h - 1);
        for x in 0..pw {
            let sx = x.saturating_sub(px).min(w - 1);
            let at = (sy * w + sx) * c;
            data.extend_from_slice(&img.data[at..at + c]);
        }
    }
    Img::new(pw, ph, c, data)
}

/// The margin around an image: the opposite edge for a tiling texture, its own edge otherwise.
pub fn pad(img: &Img, px: usize, py: usize, tiles: bool) -> Img {
    if tiles {
        wrap_pad(img, px, py)
    } else {
        clamp_pad(img, px, py)
    }
}

/// The least coverage [`edge_alpha`] gives an outline pixel: very dark ones are part of the drawing.
const EDGE_MIN: u32 = 40;

/// The coverage of a cut-out RGBA picture whose alpha is only on or off. Its art was drawn smooth on black and cut
/// where black begins, so an outline pixel holds its colour already darkened by its coverage: how dark it is beside
/// the brightest pixel next to it gives the coverage back.
pub fn edge_alpha(img: &Img) -> Img {
    let (w, h) = (img.width as isize, img.height as isize);
    let px = |x: isize, y: isize| &img.data[((y * w + x) * 4) as usize..][..4];
    let light = |p: &[u8]| u32::from(p[0].max(p[1]).max(p[2]));
    let mut data = Vec::with_capacity(img.width * img.height);
    for y in 0..h {
        for x in 0..w {
            if px(x, y)[3] < ALPHA_THRESHOLD {
                data.push(0);
                continue;
            }
            let near = (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy)))
                .filter(|&(x, y)| (0..w).contains(&x) && (0..h).contains(&y))
                .map(|(x, y)| px(x, y));
            let (mut outline, mut brightest) = (false, 1);
            for p in near {
                if p[3] < ALPHA_THRESHOLD {
                    outline = true;
                } else {
                    brightest = brightest.max(light(p));
                }
            }
            data.push(if outline {
                (255 * light(px(x, y)) / brightest).max(EDGE_MIN) as u8
            } else {
                255
            });
        }
    }
    Img::new(img.width, img.height, 1, data)
}

/// The colour of an RGBA picture on black.
pub fn on_black(img: &Img) -> Img {
    let data = img
        .data
        .chunks_exact(4)
        .flat_map(|p| match p[3] < ALPHA_THRESHOLD {
            true => [0; 3],
            false => [p[0], p[1], p[2]],
        })
        .collect();
    Img::new(img.width, img.height, 3, data)
}

/// Takes the black back out of a picture on black, so that blending it by `alpha` over black gives it again.
pub fn off_black(colour: &mut Img, alpha: &Img) {
    for (p, &a) in colour.data.chunks_exact_mut(3).zip(&alpha.data) {
        for c in p {
            *c = match a {
                0 => 0,
                a => (u32::from(*c) * 255 / u32::from(a)).min(255) as u8,
            };
        }
    }
}

/// The `w × h` part of the image whose top left pixel is (`x0`, `y0`).
pub fn crop(img: &Img, x0: usize, y0: usize, w: usize, h: usize) -> Img {
    assert!(
        x0 + w <= img.width && y0 + h <= img.height,
        "crop outside the image"
    );
    let c = img.channels;
    let mut data = Vec::with_capacity(w * h * c);
    for y in y0..y0 + h {
        let at = (y * img.width + x0) * c;
        data.extend_from_slice(&img.data[at..at + w * c]);
    }
    Img::new(w, h, c, data)
}

/// Enlarges the image `s` times with nearest-neighbour sampling (every pixel becomes an `s × s` block).
pub fn nearest(img: &Img, s: usize) -> Img {
    let c = img.channels;
    let (nw, nh) = (img.width * s, img.height * s);
    let mut data = Vec::with_capacity(nw * nh * c);
    for y in 0..nh {
        let row = &img.data[(y / s) * img.width * c..(y / s + 1) * img.width * c];
        for x in 0..nw {
            let at = (x / s) * c;
            data.extend_from_slice(&row[at..at + c]);
        }
    }
    Img::new(nw, nh, c, data)
}

/// The Lanczos window size `a` (Lanczos-3: three lobes on each side).
pub const LANCZOS_A: f64 = 3.0;

fn lanczos(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        return 1.0;
    }
    if x.abs() >= LANCZOS_A {
        return 0.0;
    }
    let px = PI * x;
    LANCZOS_A * px.sin() * (px / LANCZOS_A).sin() / (px * px)
}

/// The source taps of every output position of a 1-D resize from `src` to `dst` samples: (source index, weight)
/// with the weights summing to 1. Sample centres are aligned (`(d + 0.5) · src / dst − 0.5`); indices beyond the
/// edge are clamped to it (the wrap padding of §9.2 keeps the edge out of the kept part).
fn taps(src: usize, dst: usize, kernel: fn(f64) -> f64) -> Vec<Vec<(usize, f32)>> {
    let ratio = src as f64 / dst as f64;
    let stretch = ratio.max(1.0);
    let radius = LANCZOS_A * stretch;
    (0..dst)
        .map(|d| {
            let centre = (d as f64 + 0.5) * ratio - 0.5;
            let lo = (centre - radius).floor() as isize;
            let hi = (centre + radius).ceil() as isize;
            let mut v = Vec::with_capacity((hi - lo + 1) as usize);
            let mut sum = 0.0;
            for i in lo..=hi {
                let w = kernel((centre - i as f64) / stretch);
                if w == 0.0 {
                    continue;
                }
                let idx = i.clamp(0, src as isize - 1) as usize;
                v.push((idx, w));
                sum += w;
            }
            v.into_iter().map(|(i, w)| (i, (w / sum) as f32)).collect()
        })
        .collect()
}

/// Resizes the image to `nw × nh` with a separable Lanczos-3 filter (rounded and clamped to 0..=255).
pub fn lanczos_resize(img: &Img, nw: usize, nh: usize) -> Img {
    resize(img, nw, nh, lanczos)
}

/// The Catmull-Rom kernel: softer than Lanczos, without its ripples beside a hard edge.
fn cubic(x: f64) -> f64 {
    let x = x.abs();
    if x < 1.0 {
        (1.5 * x - 2.5) * x * x + 1.0
    } else if x < 2.0 {
        ((2.5 - 0.5 * x) * x - 4.0) * x + 2.0
    } else {
        0.0
    }
}

/// [`lanczos_resize`] with the bicubic kernel, for the outlines of cut-out pictures.
pub fn cubic_resize(img: &Img, nw: usize, nh: usize) -> Img {
    resize(img, nw, nh, cubic)
}

fn resize(img: &Img, nw: usize, nh: usize, kernel: fn(f64) -> f64) -> Img {
    let c = img.channels;
    let hx = taps(img.width, nw, kernel);
    let vy = taps(img.height, nh, kernel);
    let mut tmp = vec![0f32; img.height * nw * c];
    for y in 0..img.height {
        let row = &img.data[y * img.width * c..(y + 1) * img.width * c];
        let out = &mut tmp[y * nw * c..(y + 1) * nw * c];
        for (x, t) in hx.iter().enumerate() {
            for ch in 0..c {
                out[x * c + ch] = t.iter().map(|&(i, w)| f32::from(row[i * c + ch]) * w).sum();
            }
        }
    }
    let stride = nw * c;
    let mut data = vec![0u8; nh * stride];
    for (y, t) in vy.iter().enumerate() {
        let out = &mut data[y * stride..(y + 1) * stride];
        for (x, o) in out.iter_mut().enumerate() {
            let v: f32 = t.iter().map(|&(i, w)| tmp[i * stride + x] * w).sum();
            *o = v.round().clamp(0.0, 255.0) as u8;
        }
    }
    Img::new(nw, nh, c, data)
}

/// The alpha threshold of §9.2 step 5: values at or above it become 255, the others 0 (the same test as the
/// ARGB1555 alpha bit of `tga use` §5.2).
pub const ALPHA_THRESHOLD: u8 = 128;

/// Whether every value is 0 or 255.
pub fn is_binary(values: &[u8]) -> bool {
    values.iter().all(|&v| v == 0 || v == 255)
}

/// Sets every value to 255 when it is at least [`ALPHA_THRESHOLD`], else to 0.
pub fn threshold(values: &mut [u8]) {
    for v in values {
        *v = if *v >= ALPHA_THRESHOLD { 255 } else { 0 };
    }
}

/// Upscales one channel-set image `s` times the way §9.2 steps 2 to 4 do for the alpha channel: padding ([`pad`]),
/// Lanczos resize of the padded image, crop back to `W·s × H·s`.
pub fn padded_lanczos(img: &Img, s: usize, tiles: bool) -> Img {
    let (px, py) = wrap_margins(img.width, img.height);
    let padded = pad(img, px, py, tiles);
    let up = lanczos_resize(&padded, padded.width * s, padded.height * s);
    crop(&up, px * s, py * s, img.width * s, img.height * s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(w: usize, h: usize, f: impl Fn(usize, usize) -> u8) -> Img {
        let mut d = Vec::new();
        for y in 0..h {
            for x in 0..w {
                d.push(f(x, y));
            }
        }
        Img::new(w, h, 1, d)
    }

    #[test]
    fn wrap_pad_takes_the_opposite_edge() {
        // 3 x 2, values 10*y + x.
        let img = gray(3, 2, |x, y| (10 * y + x) as u8);
        let p = wrap_pad(&img, 3, 2);
        assert_eq!((p.width, p.height), (9, 6));
        // Row 0 of the padded image is source row (0 + 2 - 2) % 2 = 0; column 0 is source column 0.
        for y in 0..6 {
            for x in 0..9 {
                let want = 10 * ((y + 2 - 2) % 2) + (x + 3 - 3) % 3;
                assert_eq!(p.data[y * 9 + x] as usize, want, "({x},{y})");
            }
        }
        // A 1-pixel margin: the left column is the last source column, the top row the last source row.
        let p = wrap_pad(&gray(4, 3, |x, y| (10 * y + x) as u8), 1, 1);
        assert_eq!((p.width, p.height), (6, 5));
        assert_eq!(p.data[0], 23); // corner = bottom right source pixel
        assert_eq!(p.data[1], 20); // top row = last source row
        assert_eq!(p.data[6], 3); // left column = last source column
        assert_eq!(p.data[7], 0); // first source pixel
        assert_eq!(p.data[5 * 6 - 1], 0); // bottom right corner = top left source pixel
    }

    #[test]
    fn clamp_pad_repeats_the_edge() {
        let img = gray(3, 2, |x, y| (10 * y + x) as u8);
        let p = clamp_pad(&img, 2, 1);
        assert_eq!((p.width, p.height), (7, 4));
        assert_eq!(p.data[..7], [0, 0, 0, 1, 2, 2, 2]);
        assert_eq!(p.data[21..], [10, 10, 10, 11, 12, 12, 12]);
        assert_eq!(crop(&p, 2, 1, 3, 2), img);
    }

    #[test]
    fn wrap_margins_are_at_most_32() {
        assert_eq!(wrap_margins(256, 8), (32, 8));
        assert_eq!(wrap_margins(5, 7), (5, 7));
        assert_eq!(wrap_margins(32, 64), (32, 32));
    }

    #[test]
    fn crop_and_nearest() {
        let img = gray(2, 2, |x, y| (10 * y + x) as u8);
        let n = nearest(&img, 2);
        assert_eq!(
            n.data,
            vec![0, 0, 1, 1, 0, 0, 1, 1, 10, 10, 11, 11, 10, 10, 11, 11]
        );
        let c = crop(&n, 1, 1, 2, 2);
        assert_eq!(c.data, vec![0, 1, 10, 11]);
    }

    #[test]
    fn lanczos_keeps_constants_and_is_seamless_on_a_tiling_image() {
        let img = gray(8, 4, |_, _| 77);
        let r = lanczos_resize(&img, 32, 16);
        assert!(r.data.iter().all(|&v| v == 77));
        // A horizontally periodic image: after wrap padding, resize and crop, the result is periodic too, so the
        // value left of column 0 (wrapping around) continues smoothly: compare the outer columns with an
        // upscaled double-width tile.
        let tile = gray(8, 8, |x, y| ((x * 31 + y * 17) % 256) as u8);
        let up = padded_lanczos(&tile, 4, true);
        let double = gray(16, 8, |x, y| ((x % 8 * 31 + y * 17) % 256) as u8);
        let up2 = padded_lanczos(&double, 4, true);
        // The centre of the double tile (no edge influence within 32 source columns either way) matches the
        // single tile's result on its columns 0..32 (= double's columns 32..64).
        for y in 0..32 {
            for x in 0..32 {
                assert_eq!(up.data[y * 32 + x], up2.data[y * 64 + 32 + x], "({x},{y})");
            }
        }
    }

    #[test]
    fn a_dark_outline_becomes_coverage() {
        // Transparent, a half-dark outline pixel, then the bright inside.
        let row = [
            [9, 9, 9, 0],
            [100, 50, 0, 255],
            [200, 100, 0, 255],
            [200, 100, 0, 255],
        ];
        let img = Img::new(4, 1, 4, row.concat());
        let a = edge_alpha(&img);
        assert_eq!(a.data, [0, 127, 255, 255]);
        let mut c = on_black(&img);
        assert_eq!(c.data[..6], [0, 0, 0, 100, 50, 0]);
        off_black(&mut c, &a);
        assert_eq!(c.data, [0, 0, 0, 200, 100, 0, 200, 100, 0, 200, 100, 0]);
        // Enlarging keeps constants.
        assert!(
            cubic_resize(&gray(4, 4, |_, _| 90), 16, 16)
                .data
                .iter()
                .all(|&v| v == 90)
        );
    }

    #[test]
    fn threshold_and_binary() {
        assert!(is_binary(&[0, 255, 0]));
        assert!(!is_binary(&[0, 254]));
        let mut v = [0, 127, 128, 255, 200];
        threshold(&mut v);
        assert_eq!(v, [0, 0, 255, 255, 255]);
    }
}
