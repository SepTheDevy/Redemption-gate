//! HD interface art: the images and text of the 2D pass at 2 or 4 pixels per layout unit.
//!
//! The panes are composed on the CPU at one pixel per unit of the 640 × 480 layout in 16-bit colour, then stretched
//! to the output. When the HD folder holds interface art (`ui/`, made by `vtm-hd`), the presenter composes them at
//! [`scale_for`] pixels per unit in 32-bit colour from the images made here. Every image has exactly `scale` times
//! the original's sides, whether it comes from an HD file of any scale or is the original enlarged, so the
//! composition only multiplies its positions. Without HD art nothing here runs.

use render::device::TexelFormat;
use render::r2d::image::{UiImage, UiMode};
use render::r2d::text::{ColourTables, draw_text};
use vtm_formats::nfd::Font;
use vtm_formats::tga::{self, Header, PixelFormat, Texture};

use crate::hd::HdFolder;

/// The largest scale: that of the images `vtm-hd` makes by default.
pub const MAX_SCALE: u32 = 4;

/// Coverage below which text leaves a transparent pixel transparent (the enlarged rim of a glyph).
const TEXT_RIM: u8 = 32;

/// The scale for an output size: the smallest of 1, 2 and 4 that is at least the enlargement of the layout.
pub fn scale_for((w, h): (u32, u32)) -> u32 {
    if w <= 640 && h <= 480 {
        1
    } else if w <= 1280 && h <= 960 {
        2
    } else {
        MAX_SCALE
    }
}

/// The Catmull-Rom weights of the four samples around a point `t` past the second one.
fn cubic(t: f32) -> [f32; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        0.5 * (-t3 + 2.0 * t2 - t),
        0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
        0.5 * (-3.0 * t3 + 4.0 * t2 + t),
        0.5 * (t3 - t2),
    ]
}

/// The four source samples (clamped to the edge) and weights of every enlarged position.
fn taps(n: usize, s: usize) -> Vec<([usize; 4], [f32; 4])> {
    (0..n * s)
        .map(|d| {
            let c = (d as f32 + 0.5) / s as f32 - 0.5;
            let f = c.floor();
            let at = |k: isize| (f as isize + k).clamp(0, n as isize - 1) as usize;
            ([at(-1), at(0), at(1), at(2)], cubic(c - f))
        })
        .collect()
}

/// An image of `ch` interleaved 8-bit channels enlarged `s` times with a bicubic filter.
fn enlarge(data: &[u8], w: usize, h: usize, ch: usize, s: usize) -> Vec<u8> {
    let (nw, tx, ty) = (w * s, taps(w, s), taps(h, s));
    let mut rows = vec![0f32; nw * h * ch];
    for y in 0..h {
        let src = &data[y * w * ch..(y + 1) * w * ch];
        let dst = &mut rows[y * nw * ch..(y + 1) * nw * ch];
        for (out, (i, k)) in dst.chunks_exact_mut(ch).zip(&tx) {
            for (c, o) in out.iter_mut().enumerate() {
                *o = (0..4).map(|j| f32::from(src[i[j] * ch + c]) * k[j]).sum();
            }
        }
    }
    let stride = nw * ch;
    let mut out = vec![0u8; stride * h * s];
    for (dst, (i, k)) in out.chunks_exact_mut(stride.max(1)).zip(&ty) {
        let r = i.map(|i| &rows[i * stride..(i + 1) * stride]);
        for (x, o) in dst.iter_mut().enumerate() {
            let v = r[0][x] * k[0] + r[1][x] * k[1] + r[2][x] * k[2] + r[3][x] * k[3];
            *o = v.round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// A 32-bit image brought to `w × h` pixels, a power of two times or a fraction of its own sides.
fn fit(mut img: tga::Image, w: usize, h: usize) -> tga::Image {
    while img.width > w && img.height > h {
        img = img.halve();
    }
    if img.width < w && img.width > 0 {
        let s = w / img.width;
        img.data = enlarge(&img.data, img.width, img.height, 4, s);
        img.width *= s;
        img.height *= s;
    }
    debug_assert_eq!((img.width, img.height), (w, h));
    img
}

/// Rescales a composed image from `from` to `to` pixels per unit (the output size changed).
pub fn rescale(img: &UiImage, from: u32, to: u32) -> UiImage {
    let wide = |v: u32| v / from * to;
    let mut out = UiImage::new(img.format, wide(img.width), wide(img.height));
    for y in 0..out.height {
        for x in 0..out.width {
            if let Some(w) = img.get((x * from / to) as i32, (y * from / to) as i32) {
                out.put(x as i32, y as i32, w);
            }
        }
    }
    out
}

/// The image of a UI file at `scale` pixels per unit, `None` for a file the UI paths do not read. `format` is the
/// 16-bit format the original path gives it. The colours are 32-bit; the alpha byte is 0 or 255 and says what the
/// 16-bit word's top bit says there (a keyed copy tests it): the alpha bit, or red's top bit without one. Only the HD
/// image of a cut-out picture keeps the values between, its soft edges.
pub fn image(
    bytes: &[u8],
    format: PixelFormat,
    hd: Option<(&HdFolder, &str)>,
    scale: u32,
) -> Option<UiImage> {
    let h = Header::parse(bytes)?;
    // Row 0 is the bottom row from here on, whatever the order in the file.
    let original = tga::decode_ui(bytes, PixelFormat::Argb8888)?;
    let (w, ht) = (original.width, original.height);
    let opaque = matches!(format, PixelFormat::Rgb565 | PixelFormat::Xrgb8888);
    let cutout = !opaque && hd.is_some_and(|(_, key)| crate::hd::is_cutout(key));
    let replaced = hd.and_then(|(hd, key)| {
        let like = Texture {
            // Its alpha is taken as it is.
            format: if cutout {
                PixelFormat::Argb8888
            } else {
                format
            },
            levels: vec![original.clone()],
        };
        let header = Header {
            descriptor: h.descriptor & !0x20,
            ..h
        };
        hd.texture(key, &header, &like, true)?.levels.pop()
    });
    let soft = cutout && replaced.is_some();
    let mut img = fit(
        replaced.unwrap_or(original),
        w * scale as usize,
        ht * scale as usize,
    );
    if !soft {
        let channel = if opaque { 2 } else { 3 };
        for p in img.data.chunks_exact_mut(4) {
            p[3] = if p[channel] >= 128 { 255 } else { 0 };
        }
    }
    Some(UiImage {
        format: if opaque {
            TexelFormat::X8R8G8B8
        } else {
            TexelFormat::A8R8G8B8
        },
        width: img.width as u32,
        height: img.height as u32,
        data: img.data,
    })
}

/// The fill word of the element attribute `color` (opacity, red, green, blue) in 32-bit colour.
pub fn fill_word([a, r, g, b]: [u8; 4]) -> u32 {
    let a = if a >= 128 { 255 } else { 0 };
    u32::from_be_bytes([a, r, g, b])
}

/// Draws `text` with its glyphs enlarged into `img`, an image at `scale` pixels per unit; `pen` is in units, as for
/// [`draw_text`]. The glyph edges blend with an opaque pixel; on a transparent one they are drawn dark, as the
/// original's are.
pub fn text(
    img: &mut UiImage,
    font: &Font,
    text: &[u8],
    (x, y): (i32, i32),
    colour: [u8; 3],
    scale: u32,
) {
    let (w, h) = ((img.width / scale) as i32, (img.height / scale) as i32);
    // Only the rows the glyphs can touch, with room for the filter.
    let glyphs = || text.iter().map(|&c| font.glyph(c)).filter(|g| g.present());
    let (Some(lo), Some(hi)) = (
        glyphs().map(|g| g.y_offset).min(),
        glyphs().map(|g| g.y_offset + g.height).max(),
    ) else {
        return;
    };
    let (lo, hi) = ((y + lo - 2).max(0), (y + hi + 2).min(h));
    if lo >= hi || w <= 0 {
        return;
    }
    // White text on zero words: each channel holds the coverage.
    let mut band = UiImage::new(TexelFormat::A8R8G8B8, w as u32, (hi - lo) as u32);
    let mut tables = ColourTables::new(UiMode::Bits32);
    draw_text(&mut band, font, text, (x, y - lo), [255; 3], &mut tables);
    let coverage: Vec<u8> = band.data.chunks_exact(4).map(|p| p[2]).collect();
    let s = scale as usize;
    let big = enlarge(&coverage, w as usize, (hi - lo) as usize, 1, s);
    let stride = img.width as usize * 4;
    let bgr = [colour[2], colour[1], colour[0]];
    let rows = img.data[lo as usize * s * stride..].chunks_exact_mut(stride);
    for (dst, cov) in rows.zip(big.chunks_exact(w as usize * s)) {
        for (p, &v) in dst.chunks_exact_mut(4).zip(cov) {
            if v == 0 || (p[3] == 0 && v < TEXT_RIM) {
                continue;
            }
            let under = if p[3] == 0 {
                [0; 3]
            } else {
                [p[0], p[1], p[2]]
            };
            for c in 0..3 {
                let (a, v) = (u32::from(under[c]), u32::from(v));
                p[c] = ((a * (255 - v) + u32::from(bgr[c]) * v + 127) / 255) as u8;
            }
            p[3] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An uncompressed TGA with its bottom row first; `px` gives B, G, R, A.
    fn tga_file(w: u16, h: u16, depth: u8, px: impl Fn(u16, u16) -> [u8; 4]) -> Vec<u8> {
        let mut b = vec![0u8; 18];
        b[2] = 2;
        b[12..14].copy_from_slice(&w.to_le_bytes());
        b[14..16].copy_from_slice(&h.to_le_bytes());
        b[16] = depth;
        for y in 0..h {
            for x in 0..w {
                b.extend_from_slice(&px(x, y)[..usize::from(depth / 8)]);
            }
        }
        b
    }

    #[test]
    fn scale_follows_the_output() {
        assert_eq!(scale_for((640, 480)), 1);
        assert_eq!(scale_for((800, 600)), 2);
        assert_eq!(scale_for((1280, 960)), 2);
        assert_eq!(scale_for((1280, 1024)), 4);
        assert_eq!(scale_for((3840, 2160)), 4);
    }

    #[test]
    fn enlarging_keeps_constants_and_layout() {
        assert!(
            enlarge(&[77; 5 * 3 * 4], 5, 3, 4, 4)
                .iter()
                .all(|&v| v == 77)
        );
        // Left half dark, right half light: the far columns keep their values.
        let e = enlarge(&[10, 10, 200, 200], 4, 1, 1, 2);
        assert_eq!(e.len(), 16);
        assert_eq!((e[0], e[7]), (10, 200));
    }

    #[test]
    fn original_art_is_enlarged_with_a_hard_alpha() {
        let file = tga_file(4, 2, 32, |x, _| [1, 2, 3, if x < 2 { 0 } else { 255 }]);
        for s in [2u32, 4] {
            let i = image(&file, PixelFormat::Argb1555, None, s).unwrap();
            assert_eq!((i.width, i.height), (4 * s, 2 * s));
            assert_eq!(i.format, TexelFormat::A8R8G8B8);
            assert_eq!(i.get(0, 0), Some(0x0003_0201));
            assert_eq!(i.get(4 * s as i32 - 1, 0), Some(0xff03_0201));
            assert!(i.data.chunks_exact(4).all(|p| p[3] == 0 || p[3] == 255));
        }
    }

    #[test]
    fn art_without_alpha_is_keyed_by_red() {
        let file = tga_file(2, 2, 24, |_, y| [9, 9, if y == 0 { 0x7f } else { 0x80 }, 0]);
        let i = image(&file, PixelFormat::Rgb565, None, 2).unwrap();
        assert_eq!(i.format, TexelFormat::X8R8G8B8);
        assert!(!UiImage::key_passes(i.format, i.get(0, 0).unwrap()));
        assert!(UiImage::key_passes(i.format, i.get(0, 3).unwrap()));
    }

    #[test]
    fn hd_files_of_any_scale_fit_and_stand_upright() {
        let dir = std::env::temp_dir().join(format!("vtm-uihd-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("ui/materials")).unwrap();
        // Bottom row red, top row blue; the HD file (top row first) uses other shades of them.
        let file = tga_file(2, 2, 24, |_, y| {
            if y == 0 {
                [0, 0, 200, 0]
            } else {
                [200, 0, 0, 0]
            }
        });
        for k in [2u32, 4, 8] {
            let side = 2 * k;
            let mut out = Vec::new();
            let mut enc = png::Encoder::new(&mut out, side, side);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let px: Vec<u8> = (0..side * side)
                .flat_map(|i| {
                    if i / side < k {
                        [0, 0, 240]
                    } else {
                        [240, 0, 0]
                    }
                })
                .collect();
            enc.write_header().unwrap().write_image_data(&px).unwrap();
            std::fs::write(dir.join("ui/materials/a.png"), &out).unwrap();
            let hd = HdFolder::open(&dir).unwrap();
            let key = Some((&hd, "ui/materials/a.tga"));
            let i = image(&file, PixelFormat::Argb1555, key, 4).unwrap();
            assert_eq!((i.width, i.height), (8, 8));
            assert_eq!(i.get(0, 0), Some(0xfff0_0000), "scale {k}");
            assert_eq!(i.get(7, 7), Some(0xff00_00f0), "scale {k}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn soft_edges_blend_over_what_is_there() {
        use render::r2d::image::{CopyMode, copy_into};
        let mut dst = UiImage::filled(TexelFormat::A8R8G8B8, 3, 1, 0xff00_0064);
        let mut src = UiImage::new(TexelFormat::A8R8G8B8, 3, 1);
        src.put(1, 0, 0x80c8_0000);
        src.put(2, 0, 0xffc8_0000);
        copy_into(&mut dst, &src, 0, 0, CopyMode::Keyed).unwrap();
        assert_eq!(dst.get(0, 0), Some(0xff00_0064));
        assert_eq!(dst.get(1, 0), Some(0xff64_0032));
        assert_eq!(dst.get(2, 0), Some(0xffc8_0000));
        assert!(crate::hd::is_cutout("ui/icons/swordbroadicon.tga"));
        assert!(!crate::hd::is_cutout("ui/materials/statusbarsp_01.tga"));
    }

    #[test]
    fn rescaling_keeps_the_picture() {
        let mut i = UiImage::new(TexelFormat::A8R8G8B8, 4, 4);
        i.put(2, 0, 7);
        i.put(3, 0, 7);
        i.put(2, 1, 7);
        i.put(3, 1, 7);
        let one = rescale(&i, 2, 1);
        assert_eq!(
            (one.width, one.get(1, 0), one.get(0, 0)),
            (2, Some(7), Some(0))
        );
        assert_eq!(rescale(&one, 1, 2), i);
    }
}
