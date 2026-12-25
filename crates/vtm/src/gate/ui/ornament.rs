//! Dark stone, silver and garnet. These are native decorations, independent of
//! the install's equipment textures, portrait renderer and lighting settings.
//! Each is a formula, painted once for the pixels of the screen.
use super::super::canvas::{EDGE, INK, IVORY, RIM, SILVER, shade};
use std::f32::consts::TAU;

// A smooth scalar field, displaced at several scales, gives a vein a natural
// path and splits it into fine seams. Bake the slab once, never per HUD frame.
fn grain(x: i32, y: i32) -> f32 {
    let v = (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b);
    let n = (v ^ (v >> 16)).wrapping_mul(0x7feb352d);
    ((n ^ (n >> 15)) & 65535) as f32 / 65535.
}

fn noise(x: f32, y: f32) -> f32 {
    let (a, b) = (x.floor() as i32, y.floor() as i32);
    let smooth = |n: f32| n * n * (3. - 2. * n);
    let (u, v) = (smooth(x - a as f32), smooth(y - b as f32));
    let row = |b| grain(a, b) * (1. - u) + grain(a + 1, b) * u;
    row(b) * (1. - v) + row(b + 1) * v
}

fn stone_pixel(x: f32, y: f32, chip: f32) -> u32 {
    let coarse = noise(x * 0.014, y * 0.017);
    let mid = noise(x * 0.059 + 8., y * 0.051);
    let fine = noise(x * 0.185, y * 0.24);
    let warp = coarse * 31. + mid * 9. + fine * 4.5 + chip * 1.6;
    let vein = |v: f32, spacing: f32| {
        let d = ((v + warp).rem_euclid(spacing) - spacing * 0.5).abs();
        (1. - d * 0.55).max(0.) * 0.76 + (1. - d * 0.13).max(0.) * 0.24
    };
    let seam = vein(x * 0.82 + y, 115.)
        + 0.75 * vein(x * 0.56 - y, 188.)
        + 0.32 * vein(x * 0.6 + y * 1.2, 58.);
    let base =
        (8. + coarse * 6. + mid * 3. + fine * 2. + chip * 3. + seam * (12. + mid * 41.)) as u32;
    0xff000000 | (base + 1) << 16 | base << 8 | (base + 7 + (base >> 3))
}

/// The slab in units of the interface, as large as the first windows were.
const SLAB: (f32, f32) = (1280., 720.);
/// A tile is never larger than this. A finer screen gets a smaller piece of
/// the slab.
const TILE: (f32, f32) = (2560., 1440.);
/// The last units of the slab turn into its beginning, so that no tile shows a
/// seam.
const SEAM: f32 = 64.;

/// How much of the slab a tile holds, in units, and its size in pixels.
fn tile_size(scale: f32) -> ((f32, f32), (u32, u32)) {
    let side = |all: f32, most: f32| (all * scale).min(most).round().max(1.);
    let (w, h) = (side(SLAB.0, TILE.0), side(SLAB.1, TILE.1));
    ((w / scale, h / scale), (w as u32, h as u32))
}

/// One pixel of the endless marble. `chip` is its own speck.
fn marble_at(x: f32, y: f32, (w, h): (f32, f32), chip: f32) -> u32 {
    let turn = |v: f32, all: f32| ((v - all + SEAM) / SEAM).clamp(0., 1.);
    let mix = |a: u32, t: f32, b: &dyn Fn() -> u32| {
        if t > 0. { blend(a, b(), t) } else { a }
    };
    let row = |y: f32| {
        let far = || stone_pixel(x - w, y, chip);
        mix(stone_pixel(x, y, chip), turn(x, w), &far)
    };
    mix(row(y), turn(y, h), &|| row(y - h))
}

/// The marble as a tile that continues itself on all sides: its size and
/// premultiplied RGBA. A large screen has nearly four million pixels, so the
/// lines are shared among the cores.
pub(in crate::gate) fn marble(scale: f32, cores: usize) -> ((u32, u32), Vec<u8>) {
    let (units, (w, h)) = tile_size(scale);
    let mut pixels = vec![0; (w * h * 4) as usize];
    spread(&mut pixels, w as usize, cores, |i, j, p| {
        let at = |v: usize| (v as f32 + 0.5) / scale - 0.5;
        let chip = grain(i as i32, j as i32);
        p.copy_from_slice(&rgba(marble_at(at(i), at(j), units, chip)));
    });
    ((w, h), pixels)
}

/// Pixels that are worth a second core.
const WORTH: usize = 2048;

/// Paints every pixel of a picture, its lines shared among up to `most` cores.
/// A small picture stays on this one.
fn spread(out: &mut [u8], w: usize, most: usize, paint: impl Fn(usize, usize, &mut [u8]) + Sync) {
    let lines = |from: usize, part: &mut [u8]| {
        for (k, p) in part.chunks_exact_mut(4).enumerate() {
            paint(k % w, from + k / w, p);
        }
    };
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let cores = cores.min(most).min(out.len() / 4 / WORTH);
    if cores < 2 {
        return lines(0, out);
    }
    let share = (out.len() / 4 / w).div_ceil(cores);
    std::thread::scope(|s| {
        for (n, part) in out.chunks_mut(share * w * 4).enumerate() {
            let lines = &lines;
            s.spawn(move || lines(n * share, part));
        }
    });
}

fn rgba(c: u32) -> [u8; 4] {
    let [b, g, r, a] = c.to_le_bytes();
    [r, g, b, a]
}

fn blend(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let channel = |bit: u32| {
        (((a >> bit & 255) as f32 * (1. - t) + (b >> bit & 255) as f32 * t).round() as u32) << bit
    };
    0xff000000 | channel(16) | channel(8) | channel(0)
}

// Draw highlights towards the upper left and a narrow reflected edge across
// the bottom. Keep the gems readable down to divider and initiative sizes.
fn gemstone(x: f32, y: f32) -> u32 {
    let d = x.hypot(y);
    let fire = (1. - (x - 0.18).hypot(y - 0.46)).max(0.);
    let ink = blend(
        0xff260812,
        0xffd21e35,
        fire * 0.91 + (d - 0.75).max(0.) * 0.7,
    );
    let light = (1. - (x + 0.34).hypot(y + 0.41) * 1.95).max(0.);
    blend(
        ink,
        0xffffedeb,
        light * light + (light - 0.55).max(0.) * 0.85,
    )
}

/// An ornament as a formula. Places are in units from the middle of its middle
/// pixel, so that at one pixel per unit it is the picture of the first version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::gate) enum Mark {
    Gem(i32),
    /// Radius, under the pointer.
    Bezel(i32, bool),
    /// The seal of the turn control: active, under the pointer.
    Medal(bool, bool),
    /// The three cuts across the corner of a silver frame.
    Corner,
    /// The light along the edge of a silver frame, one turn and a half.
    Edge,
}

/// Pixels of the light along an edge for one turn.
pub(in crate::gate) const TURN: u32 = 256;
/// A corner reaches so many units into the frame.
pub(in crate::gate) const CORNER: f32 = 21.;

impl Mark {
    /// Units from the middle to the border of its picture.
    pub(in crate::gate) fn reach(self) -> f32 {
        match self {
            Self::Gem(r) => r as f32 + 1.5,
            Self::Bezel(r, _) => r as f32 + 7.5,
            Self::Medal(..) => 60.,
            Self::Corner | Self::Edge => 0.,
        }
    }

    /// Whether a place can have a colour. Most of a wide ring is empty.
    fn near(self, x: f32, y: f32) -> bool {
        match self {
            Self::Bezel(r, _) => (x.hypot(y) - r as f32).abs() < 8.,
            _ => true,
        }
    }

    /// The colour of a place, 0 where the ornament has none.
    fn at(self, x: f32, y: f32) -> u32 {
        match self {
            Self::Gem(r) => gem_at(x, y, r as f32),
            Self::Bezel(r, hot) => bezel_at(x, y, r as f32, hot),
            Self::Medal(active, hot) => medal_at(x, y, active, hot),
            Self::Corner => corner_at(x, y),
            Self::Edge => None,
        }
        .unwrap_or(0)
    }

    /// Premultiplied RGBA. `middle` is the place of the middle in pixels.
    pub(in crate::gate) fn bake(self, (w, h): (u32, u32), middle: [f32; 2], scale: f32) -> Vec<u8> {
        if self == Self::Edge {
            let light = |i: u32| rgba(edge_light((i % w) as f32 / TURN as f32));
            return (0..w * h).flat_map(light).collect();
        }
        // A fine screen needs fewer samples for the same smoothness.
        let grid = if scale < 1.9 { 3 } else { 2 };
        let place = |p: u32, k: u32, middle: f32| {
            (p as f32 + (k as f32 + 0.5) / grid as f32 - middle) / scale
        };
        let mut out = vec![0; (w * h * 4) as usize];
        // The large medallions of a sharp screen would hold up a frame.
        spread(&mut out, w as usize, 8, |i, j, p| {
            let (i, j) = (i as u32, j as u32);
            if !self.near(place(i, 0, middle[0]), place(j, 0, middle[1])) {
                return;
            }
            let mut sum = [0u32; 4];
            for k in 0..grid * grid {
                let x = place(i, k % grid, middle[0]);
                let y = place(j, k / grid, middle[1]);
                let c = self.at(x, y);
                if c != 0 {
                    for (s, c) in sum.iter_mut().zip(rgba(c)) {
                        *s += u32::from(c);
                    }
                }
            }
            let all = grid * grid;
            for (p, s) in p.iter_mut().zip(sum) {
                *p = ((s + all / 2) / all) as u8;
            }
        });
        out
    }
}

/// The light on the upper edge of a frame at a part of its length.
fn edge_light(part: f32) -> u32 {
    let t = TAU * part;
    let light = 0.65 + 0.26 * (t * 2.).cos() + 0.16 * (t * 7.).cos();
    shade(SILVER, light)
}

/// Places from the outer corner. A cut is known by the sum of its two places.
fn corner_at(x: f32, y: f32) -> Option<u32> {
    let cut = |sum: f32, from: f32| (x + y - sum).abs() <= 0.5 && x.min(y) >= from;
    if cut(17., 2.) {
        Some(EDGE)
    } else if cut(20., 1.) {
        Some(RIM)
    } else {
        cut(21., 1.).then_some(INK)
    }
}

fn gem_at(x: f32, y: f32, radius: f32) -> Option<u32> {
    let d = x.hypot(y);
    if d > radius + 0.3 {
        return None;
    }
    if (x + 1.).hypot(y + 1.) < 0.6 {
        return Some(0xffffdedc);
    }
    let inner = radius - 1.55;
    Some(if d > radius - 0.65 {
        if x + y <= 0. { IVORY } else { RIM }
    } else if d > radius - 1.6 {
        INK
    } else {
        gemstone(x / inner, y / inner)
    })
}

fn diamond_at(x: f32, y: f32, r: f32) -> bool {
    x.abs() + y.abs() <= r + 0.5
}

/// The stones on a bezel, or its plain marks when it is small and quiet.
fn stones_at(x: f32, y: f32, r: f32, hot: bool) -> Option<u32> {
    let size = if r >= 55. {
        5.
    } else if r >= 27. {
        4.
    } else {
        3.
    };
    // The nearest of the four places.
    let (x, y) = if x.abs() > y.abs() {
        (x - r.copysign(x), y)
    } else {
        (x, y - r.copysign(y))
    };
    if r > 26. || hot {
        gem_at(x, y, size)
    } else {
        diamond_at(x, y, 2.).then_some(RIM)
    }
}

fn bezel_at(x: f32, y: f32, r: f32, hot: bool) -> Option<u32> {
    let d = x.hypot(y) - r;
    if d.abs() > 6.5 {
        return None;
    }
    if let Some(c) = stones_at(x, y, r, hot) {
        return Some(c);
    }
    if r >= 40. {
        let step = TAU / 48.;
        let n = (y.atan2(x) / step).round();
        let (s, t) = (n * step).sin_cos();
        let (u, v) = (x - t * r, y - s * r);
        if n as i32 % 6 != 0 {
            if u.hypot(v) < 0.6 {
                return Some(SILVER);
            }
        } else if diamond_at(u, v, 2.) {
            return Some(if diamond_at(u, v, 1.) { RIM } else { INK });
        }
    }
    if d.abs() > 3. {
        return None;
    }
    // A shaded metal lip with the light falling from the upper left.
    let light = (0.69 - 0.28 * (x + y) / r).clamp(0.35, 1.1);
    Some(if d > 2.2 {
        INK
    } else if d > 0.6 {
        shade(if hot { IVORY } else { SILVER }, light)
    } else if d > -1.2 {
        shade(EDGE, light)
    } else if d > -2.35 {
        shade(RIM, 1.7 - light)
    } else {
        INK
    })
}

fn medal_at(x: f32, y: f32, active: bool, hot: bool) -> Option<u32> {
    let lit = active || hot;
    let seal = seal_at(x, y + 45.);
    if seal != 0 {
        return Some(if lit { seal } else { shade(seal, 0.75) });
    }
    let side = x.abs();
    if diamond_at(side - 28., y - 1., 2.) {
        return Some(RIM);
    }
    if (7. ..=38.5).contains(&side) {
        let t = ((side - 8.) / 30.).max(0.);
        if (y - 6. + t * t * 10.).abs() <= 0.5 * (1. + t * 0.4) {
            return Some(if side < 26.5 { RIM } else { EDGE });
        }
    }
    let d = x.hypot(y);
    if (d - 48.).abs() <= 0.5 {
        return Some(if active { 0xff8a4153 } else { EDGE });
    }
    if let Some(c) = bezel_at(x, y, 53., lit) {
        return Some(c);
    }
    let part = d / 50.;
    if part > 1. {
        return (d <= 55.5).then_some(INK);
    }
    let (i, j) = (x + 391., y + 310.);
    let mut color = stone_pixel(i, j, grain(i.round() as i32, j.round() as i32));
    if lit {
        let glow = if hot { 0xff9d1836 } else { 0xff641128 };
        color = blend(color, glow, (1. - part * part) * 0.82);
    }
    if part > 0.87 {
        color = shade(color, 1. - (part - 0.87) * 5.);
    }
    Some(color)
}

// Original silver ankh cut for the turn control. The samples of the bake keep
// the loop hollow and the silver edge legible at the smallest supported scale.
fn seal_at(x: f32, y: f32) -> u32 {
    let u = x.abs();
    let v = y - 30.;
    let rim = |x: f32, y: f32| blend(0xff535668, 0xfffcfbfa, 0.55 - (x + y) * 0.25);
    for (a, b, r) in [
        (0., 5., 3.2),
        (0., 30., 4.7),
        (16., 30., 3.6),
        (0., 47., 3.3),
    ] {
        let (p, q) = (u - a, y - b);
        let d = p.hypot(q);
        if d <= r {
            return if d > r - 0.8 {
                rim(p, q)
            } else if d > r - 1.25 {
                INK
            } else {
                gemstone(p / (r - 1.2), q / (r - 1.2))
            };
        }
    }
    let ring = (x.hypot(v) - 10.4).abs() - 0.95;
    let eye = ((x * 1.35).hypot(y - 16.) - 11.4).abs() - 1.6;
    let arms = (v.abs() - 1.9).max(u - 20.);
    let stem = (u - 1.9).max((y - 39.).abs() - 10.);
    let spike = (u * 1.25 + (y - 49.).abs() - 5.5).max(46.5 - y);
    let point = ((u - 20.).abs() * 0.88 + v.abs() - 4.8).max(17. - u);
    let d = eye.min(arms).min(stem).min(spike).min(point).min(ring);
    if d > 0.72 {
        return 0;
    }
    if d > 0. {
        return INK;
    }
    let glint = (x * 0.42 + y * 0.23).cos();
    if d > -0.75 {
        return shade(SILVER, 0.92 + 0.22 * glint);
    }
    if (eye < 0. && (3. * y).cos() > 0.3)
        || (u < 0.65 && (y * 2.7).cos() > 0.5)
        || (v.abs() < 0.5 && (u * 2.6).cos() > 0.5)
    {
        return IVORY;
    }
    shade(RIM, 0.72 + 0.32 * glint)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marble_tiles_meet_without_a_seam() {
        for scale in [1., 1.5, 3.2] {
            let (units, _) = tile_size(scale);
            let (w, h) = units;
            let far = |a: (f32, f32), b: (f32, f32)| {
                let at = |p: (f32, f32)| rgba(marble_at(p.0, p.1, units, 0.5));
                let (a, b) = (at(a), at(b));
                (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap()
            };
            for k in 0..200 {
                let (x, y) = (k as f32 * 3.1 % w, k as f32 * 2.3 % h);
                let across = far((w - 0.01, y), (0., y));
                let down = far((x, h - 0.01), (x, 0.));
                assert!(across < 6 && down < 6, "{scale} {k}: {across} {down}");
            }
        }
    }

    #[test]
    fn cores_that_share_a_picture_paint_what_one_paints() {
        // Neither the width nor the number of lines can be shared evenly.
        for (w, h) in [(1, 1), (3, 2), (97, 211), (1021, 9)] {
            let paint = |i: usize, j: usize, p: &mut [u8]| {
                p.copy_from_slice(&[i as u8, (i >> 8) as u8, j as u8, 7]);
            };
            let [mut alone, mut shared] = [0, 1].map(|_| vec![0; w * h * 4]);
            spread(&mut alone, w, 1, paint);
            spread(&mut shared, w, 8, paint);
            assert!(alone.chunks_exact(4).all(|p| p[3] == 7), "{w} {h}");
            assert_eq!(alone, shared, "{w} {h}");
        }
    }

    #[test]
    fn ornaments_are_whole_and_premultiplied_at_every_size() {
        for scale in [1f32, 1.5, 2.] {
            for mark in [
                Mark::Gem(4),
                Mark::Bezel(30, true),
                Mark::Medal(false, true),
            ] {
                let n = (mark.reach() * scale).ceil() as u32 * 2;
                let half = n as f32 * 0.5;
                let p = mark.bake((n, n), [half, half], scale);
                let alpha = |x: u32, y: u32| p[((y * n + x) * 4 + 3) as usize];
                // Nothing is cut off at the border of the picture.
                for i in 0..n {
                    assert_eq!(alpha(i, 0) + alpha(0, i), 0, "{mark:?} {scale}");
                    assert_eq!(alpha(i, n - 1) + alpha(n - 1, i), 0, "{mark:?} {scale}");
                }
                let hollow = matches!(mark, Mark::Bezel(..));
                assert_eq!(alpha(n / 2, n / 2), if hollow { 0 } else { 255 });
                assert!(p.chunks_exact(4).all(|c| c[..3].iter().all(|&v| v <= c[3])));
            }
        }
    }
}
