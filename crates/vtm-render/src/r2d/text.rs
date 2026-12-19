//! Drawing a string into a UI image with the glyphs of an `.nfd` font.

use std::collections::HashMap;
use std::ops::Range;

use vtm_formats::nfd::{Font, NEVER_DRAWN};

use super::image::{UiImage, UiMode};

/// The default text colour.
pub const DEFAULT_TEXT_COLOUR: [u8; 3] = [240, 240, 240];

/// The scaled value floor(channel · v / 256) of §7.3.
pub fn scale(channel: u8, v: u8) -> u8 {
    ((u32::from(channel) * u32::from(v)) / 256) as u8
}

/// The colour tables of a session. In the 16-bit mode the scaled values are kept per colour, keyed by the
/// top 5 bits of each channel; the first colour drawn with a key fixes the table for the rest of the session. In the
/// 32-bit mode the key is the full colour, so there is no sharing.
#[derive(Clone, Debug, Default)]
pub struct ColourTables {
    pub mode: UiMode,
    tables: HashMap<[u8; 3], [u32; 256]>,
}

impl ColourTables {
    pub fn new(mode: UiMode) -> ColourTables {
        ColourTables {
            mode,
            tables: HashMap::new(),
        }
    }

    fn key(&self, colour: [u8; 3]) -> [u8; 3] {
        match self.mode {
            UiMode::Bits16 => colour.map(|c| c >> 3),
            UiMode::Bits32 => colour,
        }
    }

    /// The table of `colour` (built from it when its key has none yet): the pixel word for every coverage value.
    /// Entry 0 is never written into an image (coverage 0 leaves the pixel unchanged).
    pub fn table(&mut self, colour: [u8; 3]) -> &[u32; 256] {
        let key = self.key(colour);
        let mode = self.mode;
        self.tables
            .entry(key)
            .or_insert_with(|| std::array::from_fn(|v| pixel_word(mode, colour, v as u8)))
    }

    /// The word written for coverage `v` in `colour`; `None` for v = 0 (the pixel is left unchanged).
    pub fn word(&mut self, colour: [u8; 3], v: u8) -> Option<u32> {
        (v > 0).then(|| self.table(colour)[usize::from(v)])
    }
}

/// The pixel word of coverage `v > 0` in `colour`: `ARGB1555` with alpha bit 1 and the top 5 bits of each
/// scaled channel in the 16-bit mode, `ARGB8888` with alpha 255 in the 32-bit mode.
pub fn pixel_word(mode: UiMode, colour: [u8; 3], v: u8) -> u32 {
    let [r, g, b] = colour.map(|c| u32::from(scale(c, v)));
    match mode {
        UiMode::Bits16 => 0x8000 | (r >> 3) << 10 | (g >> 3) << 5 | (b >> 3),
        UiMode::Bits32 => 0xff00_0000 | r << 16 | g << 8 | b,
    }
}

/// What happened to one byte of a string (the statuses of `text_glyphs.tsv`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphStatus {
    /// Some glyph pixels lie inside the image.
    Drawn,
    /// The code has no glyph: nothing drawn, the pen does not move.
    Absent,
    /// Code 255: nothing drawn, the pen does not move.
    Code255,
    /// The glyph's left column is right of the image (gx > image width): skipped, the pen advances.
    RightOfImage,
    /// No glyph column or row falls inside the image (a space, gx = image width, rows all cut); the pen advances.
    NothingVisible,
}

/// One byte of a drawn string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlyphResult {
    pub code: u8,
    pub pen_x: i32,
    pub status: GlyphStatus,
    /// The image columns and rows written for a drawn glyph (end exclusive); empty otherwise.
    pub cols: Range<i32>,
    pub rows: Range<i32>,
    pub pen_x_after: i32,
}

/// The result of [`draw_text`].
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TextResult {
    pub glyphs: Vec<GlyphResult>,
    pub pen_x_end: i32,
    /// Number of distinct image pixels written (coverage > 0 inside the image; a pixel covered by two glyphs counts
    /// once).
    pub pixels_written: usize,
}

impl TextResult {
    pub fn glyphs_drawn(&self) -> usize {
        self.glyphs
            .iter()
            .filter(|g| g.status == GlyphStatus::Drawn)
            .count()
    }
}

/// The text width: the sum of the advances of every byte, code 255 included.
pub fn text_width(font: &Font, text: &[u8]) -> i32 {
    font.text_width(text) as i32
}

/// Draws `text` into `img` with the pen at `(x, y)` (image coordinates, y up; y is the base line) in `colour`.
/// Covered pixels are replaced, never blended; the image's pixel size picks the 16- or 32-bit words
/// (the colour tables of `tables` decide the 16-bit values).
pub fn draw_text(
    img: &mut UiImage,
    font: &Font,
    text: &[u8],
    pen: (i32, i32),
    colour: [u8; 3],
    tables: &mut ColourTables,
) -> TextResult {
    let (wi, hi) = (img.width as i32, img.height as i32);
    let mode = if img.format.bytes() == 2 {
        UiMode::Bits16
    } else {
        UiMode::Bits32
    };
    let mut local;
    let tables = if tables.mode == mode {
        tables
    } else {
        // An image of the other pixel size than the session's tables: words of that size, no shared table.
        local = ColourTables::new(mode);
        &mut local
    };
    let table = *tables.table(colour);
    let (mut px, py) = pen;
    let mut out = TextResult::default();
    let mut written = vec![false; (img.width as usize) * (img.height as usize)];
    for &code in text {
        let g = *font.glyph(code);
        let pen_x = px;
        let mut res = GlyphResult {
            code,
            pen_x,
            status: GlyphStatus::NothingVisible,
            cols: 0..0,
            rows: 0..0,
            pen_x_after: px,
        };
        if code == NEVER_DRAWN {
            res.status = GlyphStatus::Code255;
            out.glyphs.push(res);
            continue;
        }
        if !g.present() {
            res.status = GlyphStatus::Absent;
            out.glyphs.push(res);
            continue;
        }
        px += g.advance;
        res.pen_x_after = px;
        let gx = pen_x + g.x_offset;
        if gx > wi {
            res.status = GlyphStatus::RightOfImage;
            out.glyphs.push(res);
            continue;
        }
        // Columns: cut at the right edge, and at the left edge (both sides for a glyph wider than the image, the
        // recommendation of §17 item 4).
        let c0 = gx.max(0);
        let c1 = (gx + g.width).min(wi);
        // Rows: rows below 0 are skipped; at the first row at or above the image height the glyph ends.
        let gy = py + g.y_offset;
        let r0 = gy.max(0);
        let r1 = (gy + g.height).min(hi);
        if c0 >= c1 || r0 >= r1 {
            out.glyphs.push(res);
            continue;
        }
        for row in r0..r1 {
            let j = row - gy;
            for col in c0..c1 {
                let v = font.coverage(code, col - gx, j).unwrap_or(0);
                if v > 0 {
                    img.put(col, row, table[usize::from(v)]);
                    let k = row as usize * img.width as usize + col as usize;
                    if !written[k] {
                        written[k] = true;
                        out.pixels_written += 1;
                    }
                }
            }
        }
        res.status = GlyphStatus::Drawn;
        res.cols = c0..c1;
        res.rows = r0..r1;
        out.glyphs.push(res);
    }
    out.pen_x_end = px;
    out
}
