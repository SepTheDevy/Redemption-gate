//! Bitmap font files `.nfd`.
//!
//! [`parse`] reads the size field (the line height, §2 rev 2), the 256 glyph records and the 8-bit coverage atlas. The stale word and
//! the reserved bytes are skipped. [`Font::text_width`] and [`Font::draws`] state the measuring and drawing rules
//! of §4: code 255 counts in the width but is never drawn. [`summary`] is the `nfd` loaded-data summary.

use vtm_trace::loaded::{LhField, LineHash, payload_hash};

use crate::summary::{Summary, ok, rejected};

/// Offset of the glyph records.
const RECORDS: usize = 8;
/// Number of glyph records (one per character code).
pub const CODES: usize = 256;
/// Bytes per glyph record.
const RECORD_LEN: usize = 24;
/// Offset of the atlas height word (after the records, the stale word and the reserved bytes).
const HEIGHT_AT: usize = 6192;
/// Offset of the atlas.
const ATLAS_AT: usize = 6196;
/// The atlas column of a code without a glyph.
pub const NO_GLYPH: i32 = -1;
/// The code that is measured but never drawn.
pub const NEVER_DRAWN: u8 = 255;

/// One glyph record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Glyph {
    pub x_offset: i32,
    pub y_offset: i32,
    pub width: i32,
    pub height: i32,
    pub advance: i32,
    /// First atlas column; [`NO_GLYPH`] when the code has no glyph.
    pub atlas_column: i32,
}

impl Glyph {
    /// The presence rule: the atlas column is not −1.
    pub fn present(&self) -> bool {
        self.atlas_column != NO_GLYPH
    }

    /// The six fields in record order.
    pub fn fields(&self) -> [i32; 6] {
        [
            self.x_offset,
            self.y_offset,
            self.width,
            self.height,
            self.advance,
            self.atlas_column,
        ]
    }
}

/// A loaded font.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Font {
    /// The size field at offset 0: 10, 15 or 20 in the shipped files. It is the **line
    /// height** of text: one row of a text box or screen message is this many pixels high. It is
    /// not the atlas height. (Field name kept from revision 1, which called it the nominal size.)
    pub nominal_size: i32,
    /// Bytes per atlas row (W).
    pub atlas_width: u32,
    /// Atlas rows (H).
    pub atlas_height: u32,
    pub glyphs: Vec<Glyph>,
    /// H rows of W coverage bytes, row 0 first (row 0 is the bottom row of every glyph, §4).
    pub atlas: Vec<u8>,
}

/// Why a file is not a font.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("nfd: file shorter than the {0}-byte header")]
    Short(usize),
    #[error("nfd: atlas of {w} x {h} bytes runs past the end of the file")]
    Atlas { w: u32, h: u32 },
}

fn i32_at(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().expect("4 bytes"))
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().expect("4 bytes"))
}

/// Parses a font file. Bytes after the atlas are ignored (none shipped).
pub fn parse(b: &[u8]) -> Result<Font, Error> {
    if b.len() < ATLAS_AT {
        return Err(Error::Short(ATLAS_AT));
    }
    let nominal_size = i32_at(b, 0);
    let atlas_width = u32_at(b, 4);
    let atlas_height = u32_at(b, HEIGHT_AT);
    let glyphs = (0..CODES)
        .map(|c| {
            let o = RECORDS + c * RECORD_LEN;
            Glyph {
                x_offset: i32_at(b, o),
                y_offset: i32_at(b, o + 4),
                width: i32_at(b, o + 8),
                height: i32_at(b, o + 12),
                advance: i32_at(b, o + 16),
                atlas_column: i32_at(b, o + 20),
            }
        })
        .collect();
    let size = u64::from(atlas_width) * u64::from(atlas_height);
    let end = ATLAS_AT as u64 + size;
    if end > b.len() as u64 {
        return Err(Error::Atlas {
            w: atlas_width,
            h: atlas_height,
        });
    }
    Ok(Font {
        nominal_size,
        atlas_width,
        atlas_height,
        glyphs,
        atlas: b[ATLAS_AT..end as usize].to_vec(),
    })
}

impl Font {
    /// The line height of text in this font: the size field.
    pub fn line_height(&self) -> i32 {
        self.nominal_size
    }

    /// The record of a character code.
    pub fn glyph(&self, code: u8) -> &Glyph {
        &self.glyphs[usize::from(code)]
    }

    /// Codes with a glyph.
    pub fn present_count(&self) -> usize {
        self.glyphs.iter().filter(|g| g.present()).count()
    }

    /// The width of a text: the sum of the advances of all its codes, absent codes and code 255 included.
    pub fn text_width(&self, text: &[u8]) -> i64 {
        text.iter().map(|&c| i64::from(self.glyph(c).advance)).sum()
    }

    /// Whether a code is drawn and moves the pen: it has a glyph and is not code 255.
    pub fn draws(&self, code: u8) -> bool {
        code != NEVER_DRAWN && self.glyph(code).present()
    }

    /// The coverage value of a glyph pixel: column `x` (0 = left), row `r` (0 = bottom) of the glyph; `None` outside
    /// the glyph or the atlas.
    pub fn coverage(&self, code: u8, x: i32, r: i32) -> Option<u8> {
        let g = self.glyph(code);
        if !g.present() || x < 0 || r < 0 || x >= g.width || r >= g.height {
            return None;
        }
        let col = u32::try_from(g.atlas_column.checked_add(x)?).ok()?;
        let row = u32::try_from(r).ok()?;
        if col >= self.atlas_width || row >= self.atlas_height {
            return None;
        }
        self.atlas
            .get((row as usize) * self.atlas_width as usize + col as usize)
            .copied()
    }
}

/// The `nfd` summary: `rejected` when the file is not a font.
pub fn summary(bytes: &[u8]) -> Summary {
    match parse(bytes) {
        Ok(f) => summary_of(&f),
        Err(_) => rejected(),
    }
}

/// The summary of a loaded font.
pub fn summary_of(f: &Font) -> Summary {
    let mut s = ok();
    s.insert("glyphs".into(), f.present_count().into());
    s.insert("atlas_width".into(), f.atlas_width.into());
    s.insert("atlas_height".into(), f.atlas_height.into());
    s.insert("atlas_sha256".into(), payload_hash(&f.atlas).into());
    s.insert("metrics_sha256".into(), metrics_sha256(f).into());
    s
}

/// lh over the codes 0..255 of (x offset, y offset, width, height, advance, atlas column).
pub fn metrics_sha256(f: &Font) -> String {
    let mut lh = LineHash::new();
    for g in &f.glyphs {
        let fields: Vec<LhField<'_>> = g
            .fields()
            .iter()
            .map(|&v| LhField::Int(i64::from(v)))
            .collect();
        lh.item(&fields);
    }
    lh.finish()
}

/// Code ranges as `a-b,c-d` (the census columns `absent_codes`, `present_codes`).
pub fn code_ranges(codes: impl IntoIterator<Item = usize>) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut run: Option<(usize, usize)> = None;
    for c in codes {
        run = match run {
            Some((a, b)) if c == b + 1 => Some((a, c)),
            Some((a, b)) => {
                out.push(range_text(a, b));
                Some((c, c))
            }
            None => Some((c, c)),
        };
    }
    if let Some((a, b)) = run {
        out.push(range_text(a, b));
    }
    out.join(",")
}

fn range_text(a: usize, b: usize) -> String {
    if a == b {
        a.to_string()
    } else {
        format!("{a}-{b}")
    }
}

/// The distinct atlas values, ascending, comma-separated (census column `atlas_values`).
pub fn atlas_values(f: &Font) -> String {
    let mut seen = [false; 256];
    for &b in &f.atlas {
        seen[usize::from(b)] = true;
    }
    let v: Vec<String> = (0..256)
        .filter(|&i| seen[i])
        .map(|i| i.to_string())
        .collect();
    v.join(",")
}
