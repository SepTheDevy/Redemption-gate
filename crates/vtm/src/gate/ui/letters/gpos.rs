//! Kerning from the `GPOS` table: pair adjustment, both formats. Only the
//! change of the distance is read, the rest of the table is skipped.
use super::ttf::{i16_at, u16_at, u32_at};
use std::cell::Cell;

/// The table and how many more numbers may be read from it. The lists in it
/// point at each other, so a broken font could keep the game busy for hours.
struct Table<'a> {
    bytes: &'a [u8],
    left: Cell<u32>,
}
/// Many times what the pairs of a large text font take.
const READS: u32 = 4_000_000;

impl Table<'_> {
    fn count(&self) -> Option<()> {
        self.left.set(self.left.get().checked_sub(1)?);
        Some(())
    }
    fn u16(&self, at: usize) -> Option<u16> {
        self.count()?;
        u16_at(self.bytes, at)
    }
    fn i16(&self, at: usize) -> Option<i16> {
        self.count()?;
        i16_at(self.bytes, at)
    }
    fn u32(&self, at: usize) -> Option<u32> {
        self.count()?;
        u32_at(self.bytes, at)
    }
}

/// Fills `out` with the distances of all pairs of `glyphs`, row by row.
/// None means that the table has no kerning for Latin letters, or is broken.
pub(super) fn pairs(bytes: &[u8], glyphs: &[u16], out: &mut [i16]) -> Option<()> {
    let left = Cell::new(READS);
    let b = &Table { bytes, left };
    let features = b.u16(6)? as usize;
    let lookups = b.u16(8)? as usize;
    let mut wanted = vec![];
    for f in latin_features(b)? {
        let at = features + 2 + f * 6;
        if b.bytes.get(at..at + 4)? != b"kern" {
            continue;
        }
        let feature = features + b.u16(at + 4)? as usize;
        for i in 0..b.u16(feature + 2)? as usize {
            let l = b.u16(feature + 4 + i * 2)? as usize;
            // No text font has more of them.
            if wanted.len() < 64 && !wanted.contains(&l) {
                wanted.push(l);
            }
        }
    }
    if wanted.is_empty() {
        return None;
    }
    let mut done = vec![false; out.len()];
    for l in wanted {
        done.fill(false);
        let lookup = lookups + b.u16(lookups + 2 + l * 2)? as usize;
        let kind = b.u16(lookup)?;
        for i in 0..b.u16(lookup + 4)? as usize {
            let mut at = lookup + b.u16(lookup + 6 + i * 2)? as usize;
            let mut kind = kind;
            if kind == 9 {
                kind = b.u16(at + 2)?;
                at = at.checked_add(b.u32(at + 4)? as usize)?;
            }
            if kind == 2 {
                subtable(b, at, glyphs, out, &mut done)?;
            }
        }
    }
    Some(())
}

/// The features that count for Latin text, or for every script.
fn latin_features(b: &Table) -> Option<Vec<usize>> {
    let scripts = b.u16(4)? as usize;
    let n = b.u16(scripts)? as usize;
    let find = |tag: &[u8; 4]| {
        (0..n).find_map(|i| {
            let at = scripts + 2 + i * 6;
            (b.bytes.get(at..at + 4)? == tag).then_some(())?;
            Some(scripts + b.u16(at + 4)? as usize)
        })
    };
    let script = find(b"latn").or_else(|| find(b"DFLT"))?;
    let language = script + b.u16(script)? as usize;
    (0..b.u16(language + 4)? as usize)
        .map(|i| b.u16(language + 6 + i * 2).map(usize::from))
        .collect()
}

/// The first subtable that knows a pair decides about it.
fn subtable(
    b: &Table,
    at: usize,
    glyphs: &[u16],
    out: &mut [i16],
    done: &mut [bool],
) -> Option<()> {
    let format = b.u16(at)?;
    let cover = at + b.u16(at + 2)? as usize;
    let (first, second) = (b.u16(at + 4)?, b.u16(at + 6)?);
    let size = |f: u16| (f & 0xff).count_ones() as usize * 2;
    let record = size(first) + size(second);
    // Placement values stand before the advance.
    let skip = size(first & 3);
    let has = first & 4 != 0;
    let row = glyphs.len();
    let class = |list: usize, g: u16| class_of(b, at + b.u16(at + list)? as usize, g);
    let seconds: Vec<u16> = match format {
        2 => glyphs
            .iter()
            .map(|g| class(10, *g))
            .collect::<Option<_>>()?,
        _ => vec![],
    };
    for (i, &l) in glyphs.iter().enumerate().filter(|g| *g.1 != 0) {
        let Some(index) = covered(b, cover, l) else {
            continue;
        };
        if format == 1 {
            let set = at + b.u16(at + 10 + index * 2)? as usize;
            for k in 0..b.u16(set)? as usize {
                let pair = set + 2 + k * (2 + record);
                let r = b.u16(pair)?;
                for (j, _) in glyphs.iter().enumerate().filter(|g| *g.1 == r && r != 0) {
                    if !std::mem::replace(&mut done[i * row + j], true) && has {
                        let o = &mut out[i * row + j];
                        *o = o.saturating_add(b.i16(pair + 2 + skip)?);
                    }
                }
            }
        } else if format == 2 {
            let (rows, columns) = (b.u16(at + 12)? as usize, b.u16(at + 14)? as usize);
            let c1 = class(8, l)? as usize;
            if c1 >= rows {
                continue;
            }
            for j in (0..row).filter(|j| glyphs[*j] != 0) {
                let c2 = usize::from(seconds[j]);
                if c2 < columns && !std::mem::replace(&mut done[i * row + j], true) && has {
                    let value = at + 16 + (c1 * columns + c2) * record + skip;
                    let o = &mut out[i * row + j];
                    *o = o.saturating_add(b.i16(value)?);
                }
            }
        }
    }
    Some(())
}

fn covered(b: &Table, at: usize, glyph: u16) -> Option<usize> {
    let n = b.u16(at + 2)? as usize;
    match b.u16(at)? {
        1 => (0..n).find(|i| b.u16(at + 4 + i * 2) == Some(glyph)),
        2 => (0..n).find_map(|i| {
            let r = at + 4 + i * 6;
            let (from, to) = (b.u16(r)?, b.u16(r + 2)?);
            (from..=to)
                .contains(&glyph)
                .then(|| Some(b.u16(r + 4)? as usize + usize::from(glyph - from)))?
        }),
        _ => None,
    }
}

/// Glyphs that are not listed belong to class 0.
fn class_of(b: &Table, at: usize, glyph: u16) -> Option<u16> {
    match b.u16(at)? {
        1 => {
            let from = b.u16(at + 2)?;
            match glyph.checked_sub(from) {
                Some(i) if i < b.u16(at + 4)? => b.u16(at + 6 + i as usize * 2),
                _ => Some(0),
            }
        }
        2 => {
            let n = b.u16(at + 2)? as usize;
            Some(
                (0..n)
                    .find_map(|i| {
                        let r = at + 4 + i * 6;
                        (b.u16(r)?..=b.u16(r + 2)?)
                            .contains(&glyph)
                            .then_some(b.u16(r + 4)?)
                    })
                    .unwrap_or(0),
            )
        }
        _ => Some(0),
    }
}
