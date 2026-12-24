//! UI images and their composition.
//!
//! A UI image holds pixels row 0 first, row 0 being its **bottom** row (y up, as decoded TGA files). It is uploaded to
//! a texture as it is stored (row 0 at texture coordinate v = 0, which the UI quad puts at its bottom edge, §4.1).

use vtm_formats::tga::{self, PixelFormat};

use crate::device::TexelFormat;

/// The device format of a decoded TGA format.
pub fn texel_format(f: PixelFormat) -> TexelFormat {
    match f {
        PixelFormat::Rgb565 => TexelFormat::R5G6B5,
        PixelFormat::Argb4444 => TexelFormat::A4R4G4B4,
        PixelFormat::Argb1555 => TexelFormat::A1R5G5B5,
        PixelFormat::Argb8888 => TexelFormat::A8R8G8B8,
        PixelFormat::Xrgb8888 => TexelFormat::X8R8G8B8,
    }
}

/// The decoded-TGA format of a device format.
pub fn pixel_format(f: TexelFormat) -> PixelFormat {
    match f {
        TexelFormat::R5G6B5 => PixelFormat::Rgb565,
        TexelFormat::A4R4G4B4 => PixelFormat::Argb4444,
        TexelFormat::A1R5G5B5 => PixelFormat::Argb1555,
        TexelFormat::A8R8G8B8 => PixelFormat::Argb8888,
        TexelFormat::X8R8G8B8 => PixelFormat::Xrgb8888,
    }
}

/// The texture mode of a session: it selects 16- or 32-bit generated images.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum UiMode {
    #[default]
    Bits16,
    Bits32,
}

impl UiMode {
    /// The format of images made at run time (text boxes without a bitmap, screen-message strips): `ARGB1555` in the
    /// 16-bit mode, `ARGB8888` in the 32-bit mode.
    pub fn generated_format(self) -> TexelFormat {
        match self {
            UiMode::Bits16 => TexelFormat::A1R5G5B5,
            UiMode::Bits32 => TexelFormat::A8R8G8B8,
        }
    }
}

/// A 2D pixel image, rows tightly packed, row 0 (the bottom row) first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiImage {
    pub format: TexelFormat,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl UiImage {
    /// A `w × h` image of zero words (transparent for the alpha formats).
    pub fn new(format: TexelFormat, width: u32, height: u32) -> UiImage {
        UiImage {
            format,
            width,
            height,
            data: vec![0; format.bytes() * width as usize * height as usize],
        }
    }

    /// A `w × h` image with every pixel set to `word`.
    pub fn filled(format: TexelFormat, width: u32, height: u32, word: u32) -> UiImage {
        let mut img = UiImage::new(format, width, height);
        img.fill(word);
        img
    }

    /// An image decoded by `vtm_formats::tga` (row 0 first, its bottom row for the shipped files).
    pub fn from_tga(img: &tga::Image) -> UiImage {
        UiImage {
            format: texel_format(img.format),
            width: img.width as u32,
            height: img.height as u32,
            data: img.data.clone(),
        }
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && (x as u32) < self.width && (y as u32) < self.height)
            .then(|| (y as usize * self.width as usize + x as usize) * self.format.bytes())
    }

    /// The pixel word at column `x`, row `y` (y up); `None` outside the image.
    pub fn get(&self, x: i32, y: i32) -> Option<u32> {
        let i = self.index(x, y)?;
        Some(match self.format.bytes() {
            2 => u32::from(u16::from_le_bytes([self.data[i], self.data[i + 1]])),
            _ => u32::from_le_bytes([
                self.data[i],
                self.data[i + 1],
                self.data[i + 2],
                self.data[i + 3],
            ]),
        })
    }

    /// Writes one pixel word; outside the image nothing happens.
    pub fn put(&mut self, x: i32, y: i32, word: u32) {
        if let Some(i) = self.index(x, y) {
            match self.format.bytes() {
                2 => self.data[i..i + 2].copy_from_slice(&(word as u16).to_le_bytes()),
                _ => self.data[i..i + 4].copy_from_slice(&word.to_le_bytes()),
            }
        }
    }

    /// Sets every pixel to `word`.
    pub fn fill(&mut self, word: u32) {
        let bytes = word.to_le_bytes();
        let n = self.format.bytes();
        for p in self.data.chunks_exact_mut(n) {
            p.copy_from_slice(&bytes[..n]);
        }
    }

    /// Whether a pixel word passes a keyed copy: the top bit of a 16-bit word (the `ARGB1555` alpha bit,
    /// the top bit of red for `RGB565`), or a non-zero alpha byte of a 32-bit word.
    pub fn key_passes(format: TexelFormat, word: u32) -> bool {
        match format.bytes() {
            2 => word & 0x8000 != 0,
            _ => word >> 24 != 0,
        }
    }
}

/// How an image is copied into another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyMode {
    /// Every source pixel replaces the destination pixel, transparent ones included (the default).
    Replace,
    /// Only pixels that pass [`UiImage::key_passes`] are written (element `flags` containing 4). Between `ARGB8888`
    /// images a partly transparent pixel is blended over the destination ([`blend`]).
    Keyed,
}

/// Why a copy cannot be made.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CopyError {
    /// Kept for callers that match on it; [`copy_into`] no longer fails (a pixel-size mismatch is converted, §6
    /// item 6).
    #[error("copy between {0:?} and {1:?} is not defined")]
    Formats(TexelFormat, TexelFormat),
}

/// The 8-bit B, G, R, A values of a pixel word of `format`. Narrow channels are widened
/// by repeating their top bits; a format without alpha reads A = 255.
pub fn word_bgra(format: TexelFormat, word: u32) -> [u8; 4] {
    fn widen(v: u32, bits: u32) -> u8 {
        let v = v & ((1 << bits) - 1);
        let mut out = 0u32;
        let mut filled = 0;
        while filled < 8 {
            let shift = 8i32 - filled as i32 - bits as i32;
            out |= if shift >= 0 {
                v << shift
            } else {
                v >> (-shift)
            };
            filled += bits;
        }
        out as u8
    }
    match format {
        TexelFormat::R5G6B5 => [
            widen(word, 5),
            widen(word >> 5, 6),
            widen(word >> 11, 5),
            255,
        ],
        TexelFormat::A4R4G4B4 => [
            widen(word, 4),
            widen(word >> 4, 4),
            widen(word >> 8, 4),
            widen(word >> 12, 4),
        ],
        TexelFormat::A1R5G5B5 => [
            widen(word, 5),
            widen(word >> 5, 5),
            widen(word >> 10, 5),
            if word & 0x8000 != 0 { 255 } else { 0 },
        ],
        TexelFormat::A8R8G8B8 => word.to_le_bytes(),
        TexelFormat::X8R8G8B8 => {
            let [b, g, r, _] = word.to_le_bytes();
            [b, g, r, 255]
        }
    }
}

/// A pixel word of `from` as a word of `to`: unchanged when both formats
/// store pixels of the same size (the words are moved, never converted: an `ARGB1555` word copied onto `RGB565`
/// reads as `RGB565`); otherwise the source is converted to the destination format (8-bit values by
/// [`word_bgra`], packed by the truncating conversions of `tga use` §5.2).
pub fn copy_word(from: TexelFormat, to: TexelFormat, word: u32) -> u32 {
    if from.bytes() == to.bytes() {
        word
    } else {
        pixel_format(to).convert(word_bgra(from, word))
    }
}

/// An `ARGB8888` pixel laid over another by its alpha.
pub fn blend(over: u32, under: u32) -> u32 {
    let (o, u) = (
        over.to_le_bytes().map(u32::from),
        under.to_le_bytes().map(u32::from),
    );
    // What of the pixel below still shows, in 1/255.
    let below = u[3] * (255 - o[3]) / 255;
    let alpha = o[3] + below;
    if alpha == 0 {
        return 0;
    }
    let c = |i: usize| ((o[i] * o[3] + u[i] * below + alpha / 2) / alpha) as u8;
    u32::from_le_bytes([c(0), c(1), c(2), alpha as u8])
}

/// [`copy_into`] of unconverted words that all replace: whole row pieces.
fn copy_rows(dst: &mut UiImage, src: &UiImage, x: i32, y: i32) {
    let n = src.format.bytes();
    let (x0, x1) = (x.max(0), (x + src.width as i32).min(dst.width as i32));
    let (y0, y1) = (y.max(0), (y + src.height as i32).min(dst.height as i32));
    if x0 >= x1 {
        return;
    }
    let len = (x1 - x0) as usize * n;
    for row in y0..y1 {
        let from = ((row - y) as usize * src.width as usize + (x0 - x) as usize) * n;
        let to = (row as usize * dst.width as usize + x0 as usize) * n;
        dst.data[to..to + len].copy_from_slice(&src.data[from..from + len]);
    }
}

/// Copies `src` into `dst` with its row 0, column 0 at `dst` position `(x, y)` (y up); pixels outside `dst` are
/// cut. The words are copied as stored; only between images of different pixel sizes, which
/// the original's format choices never produce, the source is converted ([`copy_word`]). Never fails.
pub fn copy_into(
    dst: &mut UiImage,
    src: &UiImage,
    x: i32,
    y: i32,
    mode: CopyMode,
) -> Result<(), CopyError> {
    if mode == CopyMode::Replace && src.format.bytes() == dst.format.bytes() {
        copy_rows(dst, src, x, y);
        return Ok(());
    }
    // Only HD images are 32-bit: the original's keyed copies move whole words.
    let soft =
        mode == CopyMode::Keyed && src.format == TexelFormat::A8R8G8B8 && dst.format.bytes() == 4;
    for sy in 0..src.height as i32 {
        let dy = y + sy;
        if dy < 0 || dy >= dst.height as i32 {
            continue;
        }
        for sx in 0..src.width as i32 {
            let dx = x + sx;
            if dx < 0 || dx >= dst.width as i32 {
                continue;
            }
            let w = src.get(sx, sy).expect("inside the source");
            if mode == CopyMode::Keyed && !UiImage::key_passes(src.format, w) {
                continue;
            }
            let mut word = copy_word(src.format, dst.format, w);
            if soft && word >> 24 < 255 {
                word = blend(word, dst.get(dx, dy).expect("inside the destination"));
            }
            dst.put(dx, dy, word);
        }
    }
    Ok(())
}

/// The `w × h` part of `src` whose row 0, column 0 is at `(x, y)` (y up); pixels outside `src` are 0.
pub fn region(src: &UiImage, x: i32, y: i32, w: u32, h: u32) -> UiImage {
    let mut out = UiImage::new(src.format, w, h);
    for oy in 0..h as i32 {
        for ox in 0..w as i32 {
            if let Some(word) = src.get(x + ox, y + oy) {
                out.put(ox, oy, word);
            }
        }
    }
    out
}

/// The 16-bit fill word of the element attribute `color=n1,n2,n3,n4`: alpha bit = bit 7 of n1, red, green,
/// blue = the top 5 bits of n2, n3, n4 (`255,0,0,0` gives 0x8000).
pub fn fill_word16(color: [u8; 4]) -> u16 {
    let [n1, n2, n3, n4] = color.map(u16::from);
    (n1 >> 7) << 15 | (n2 >> 3) << 10 | (n3 >> 3) << 5 | (n4 >> 3)
}

/// The fill word of an element image in `mode`: [`fill_word16`] in the 16-bit mode; opaque black (A = 255) in the
/// 32-bit mode whatever the attribute says.
pub fn fill_word(mode: UiMode, color: [u8; 4]) -> u32 {
    match mode {
        UiMode::Bits16 => u32::from(fill_word16(color)),
        UiMode::Bits32 => 0xff00_0000,
    }
}

/// One background quad of a layout as a canvas: its layout position and size and its (composed) image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas {
    pub pos: (i32, i32),
    pub size: (i32, i32),
    pub image: UiImage,
    /// Bumped by every change of the pixels (a changed image is uploaded again before its next draw, §4.3).
    pub generation: u64,
}

impl Canvas {
    pub fn new(pos: (i32, i32), size: (i32, i32), image: UiImage) -> Canvas {
        Canvas {
            pos,
            size,
            image,
            generation: 0,
        }
    }

    fn overlaps(&self, pos: (i32, i32), size: (u32, u32)) -> bool {
        let (qw, qh) = (self.size.0.abs(), self.size.1);
        pos.0 < self.pos.0 + qw
            && self.pos.0 < pos.0 + size.0 as i32
            && pos.1 < self.pos.1 + qh
            && self.pos.1 < pos.1 + size.1 as i32
    }
}

/// Copies an element image at layout position `pos` into every quad canvas it overlaps, at image position
/// `pos − quad position`; the rest is cut. Returns the number of changed canvases (each one's
/// generation is bumped).
pub fn place(
    canvases: &mut [Canvas],
    pos: (i32, i32),
    image: &UiImage,
    mode: CopyMode,
) -> Result<usize, CopyError> {
    let mut changed = 0;
    for c in canvases.iter_mut() {
        if !c.overlaps(pos, (image.width, image.height)) {
            continue;
        }
        copy_into(&mut c.image, image, pos.0 - c.pos.0, pos.1 - c.pos.1, mode)?;
        c.generation += 1;
        changed += 1;
    }
    Ok(changed)
}

/// What lies under an element of size `size` at layout position `pos`: the pixels of the quad canvases it overlaps,
/// in the canvases' format (`format`, for an area no canvas covers); pixels no canvas holds are 0.
pub fn under(
    canvases: &[Canvas],
    format: TexelFormat,
    pos: (i32, i32),
    size: (u32, u32),
) -> UiImage {
    let mut out = UiImage::new(format, size.0, size.1);
    for c in canvases {
        if !c.overlaps(pos, size) {
            continue;
        }
        // Only the pixels that lie inside this canvas's image are taken from it.
        let at = (c.pos.0 - pos.0, c.pos.1 - pos.1);
        let _ = copy_into(&mut out, &c.image, at.0, at.1, CopyMode::Replace);
    }
    out
}

/// How an element image is reset before its text or image is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start<'a> {
    /// To the copy of what lies under the element.
    Under(&'a UiImage),
    /// To the fill word.
    Fill(u32),
    /// Left as it is (a text box without a bitmap is created transparent).
    Keep,
}

/// Resets an element image.
pub fn reset(image: &mut UiImage, start: Start<'_>) -> Result<(), CopyError> {
    match start {
        Start::Under(src) => copy_into(image, src, 0, 0, CopyMode::Replace),
        Start::Fill(word) => {
            image.fill(word);
            Ok(())
        }
        Start::Keep => Ok(()),
    }
}
