//! A small reader for TrueType outlines. It takes a font file apart that is
//! already installed on this computer: characters, widths, shapes, kerning.
//! Every read is checked, so a broken file is an error and never a panic.
use super::{
    gpos,
    shape::{Node, Outline},
};
use std::ops::Range;

/// Why a file cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::gate) struct Bad(pub &'static str);
impl std::fmt::Display for Bad {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "font: {}", self.0)
    }
}

pub(super) fn u8_at(b: &[u8], at: usize) -> Option<u8> {
    b.get(at).copied()
}
pub(super) fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        b.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}
pub(super) fn i16_at(b: &[u8], at: usize) -> Option<i16> {
    u16_at(b, at).map(|v| v as i16)
}
pub(super) fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        b.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

/// Compound glyphs may be nested and share parts. Real letters need a handful.
const PARTS: u32 = 200;
/// More points than any real letter has. Stops files that build giants.
const POINTS: usize = 20_000;

/// An opened font. Lengths are given in parts of the font size.
pub(in crate::gate) struct Face {
    data: Vec<u8>,
    glyf: Range<usize>,
    loca: Range<usize>,
    hmtx: Range<usize>,
    /// The chosen character table and its format.
    cmap: (usize, u16),
    long_loca: bool,
    glyphs: u16,
    metrics: u16,
    em: f32,
    kern: Vec<i16>,
}

/// Kerning is kept for pairs of printable ASCII letters.
const PAIR: usize = 96;
fn pair_index(c: char) -> Option<usize> {
    let c = plain_letter(c) as u32;
    (32..127).contains(&c).then(|| c as usize - 32)
}
/// Accented letters are kerned like the letter below the accent.
pub(super) fn plain_letter(c: char) -> char {
    match c {
        'À'..='Å' | 'Ā' | 'Ă' | 'Ą' => 'A',
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'Ç' | 'Ć' | 'Č' => 'C',
        'ç' | 'ć' | 'č' => 'c',
        'Ď' => 'D',
        'ď' => 'd',
        'È'..='Ë' | 'Ě' | 'Ę' => 'E',
        'è'..='ë' | 'ě' | 'ę' => 'e',
        'Ì'..='Ï' => 'I',
        'ì'..='ï' | 'ı' => 'i',
        'Ł' => 'L',
        'ł' => 'l',
        'Ñ' | 'Ń' | 'Ň' => 'N',
        'ñ' | 'ń' | 'ň' => 'n',
        'Ò'..='Ö' | 'Ø' | 'Ő' => 'O',
        'ò'..='ö' | 'ø' | 'ő' => 'o',
        'Ř' => 'R',
        'ř' => 'r',
        'Ś' | 'Š' => 'S',
        'ś' | 'š' => 's',
        'Ť' => 'T',
        'ť' => 't',
        'Ù'..='Ü' | 'Ů' | 'Ű' => 'U',
        'ù'..='ü' | 'ů' | 'ű' => 'u',
        'Ý' | 'Ÿ' => 'Y',
        'ý' | 'ÿ' => 'y',
        'Ź' | 'Ż' | 'Ž' => 'Z',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    }
}

impl Face {
    /// Opens a `.ttf` file, or the first font of a collection.
    pub fn parse(data: Vec<u8>) -> Result<Self, Bad> {
        let b = &data[..];
        let start = match b.get(..4) {
            Some(b"ttcf") => u32_at(b, 12).ok_or(Bad("empty collection"))? as usize,
            _ => 0,
        };
        match b.get(start..start.saturating_add(4)) {
            Some([0, 1, 0, 0] | b"true") => {}
            Some(b"OTTO") => return Err(Bad("no TrueType outlines")),
            _ => return Err(Bad("not a font")),
        }
        let table = |tag: &[u8; 4]| -> Option<Range<usize>> {
            let n = u16_at(b, start + 4)? as usize;
            (0..n).find_map(|i| {
                let at = start + 12 + i * 16;
                (b.get(at..at + 4)? == tag).then_some(())?;
                let from = u32_at(b, at + 8)? as usize;
                let to = from.checked_add(u32_at(b, at + 12)? as usize)?;
                (to <= b.len()).then_some(from..to)
            })
        };
        let need = |tag| table(tag).ok_or(Bad("a table is missing"));
        let (head, hhea, maxp) = (need(b"head")?, need(b"hhea")?, need(b"maxp")?);
        let short = Bad("a table is too short");
        let em = u16_at(b, head.start + 18).ok_or(short)?;
        if !(16..=16384).contains(&em) {
            return Err(Bad("impossible size of the em square"));
        }
        let glyphs = u16_at(b, maxp.start + 4).ok_or(short)?;
        let metrics = u16_at(b, hhea.start + 34).ok_or(short)?.min(glyphs);
        if metrics == 0 {
            return Err(Bad("no widths"));
        }
        let cmap = characters(b, need(b"cmap")?).ok_or(Bad("no usable character table"))?;
        let mut face = Self {
            glyf: need(b"glyf")?,
            loca: need(b"loca")?,
            hmtx: need(b"hmtx")?,
            cmap,
            long_loca: i16_at(b, head.start + 50).ok_or(short)? != 0,
            glyphs,
            metrics,
            em: f32::from(em),
            kern: vec![],
            data: vec![],
        };
        let spans = (table(b"GPOS"), table(b"kern"));
        face.data = data;
        face.read_pairs(spans.0, spans.1);
        Ok(face)
    }

    /// The glyph of a character, or none if the font does not have it.
    pub fn glyph(&self, c: char) -> Option<u16> {
        let b = &self.data[..];
        let (at, format) = self.cmap;
        let c = c as u32;
        let g = if format == 12 {
            let n = u32_at(b, at + 12)? as usize;
            let group = |i: usize| at + 16 + i * 12;
            let i = lower(n, |i| u32_at(b, group(i) + 4).is_some_and(|end| end < c));
            let from = u32_at(b, group(i))?;
            (i < n && from <= c).then_some(())?;
            u16::try_from(u32_at(b, group(i) + 8)?.checked_add(c - from)?).ok()?
        } else {
            let c = u16::try_from(c).ok()?;
            let n = u16_at(b, at + 6)? as usize / 2;
            let (ends, starts) = (at + 14, at + 16 + n * 2);
            let (deltas, offsets) = (starts + n * 2, starts + n * 4);
            let i = lower(n, |i| u16_at(b, ends + i * 2).is_some_and(|end| end < c));
            (i < n).then_some(())?;
            let from = u16_at(b, starts + i * 2)?;
            let step = c.checked_sub(from)?;
            let delta = u16_at(b, deltas + i * 2)?;
            match u16_at(b, offsets + i * 2)? {
                0 => c.wrapping_add(delta),
                off => match u16_at(b, offsets + i * 2 + off as usize + step as usize * 2)? {
                    0 => 0,
                    g => g.wrapping_add(delta),
                },
            }
        };
        (g != 0 && g < self.glyphs).then_some(g)
    }

    /// How far the pen moves after a glyph.
    pub fn advance(&self, glyph: u16) -> f32 {
        let i = glyph.min(self.metrics - 1) as usize;
        let at = self.hmtx.start + i * 4;
        f32::from(u16_at(&self.data[..self.hmtx.end], at).unwrap_or(0)) / self.em
    }

    /// The change of the distance between two characters.
    pub fn kern(&self, a: char, b: char) -> f32 {
        match (pair_index(a), pair_index(b)) {
            (Some(a), Some(b)) => {
                f32::from(self.kern.get(a * PAIR + b).copied().unwrap_or(0)) / self.em
            }
            _ => 0.,
        }
    }

    /// The shape of a glyph, y up, in parts of the font size.
    pub fn outline(&self, glyph: u16) -> Result<Outline, Bad> {
        let mut out = Outline::default();
        self.collect(glyph, &mut PARTS.clone(), &mut out)?;
        out.map(|x, y| (x / self.em, y / self.em));
        Ok(out)
    }

    fn collect(&self, glyph: u16, parts: &mut u32, out: &mut Outline) -> Result<(), Bad> {
        const SHORT: Bad = Bad("a glyph is too short");
        *parts = parts
            .checked_sub(1)
            .ok_or(Bad("a glyph has too many parts"))?;
        let loca = &self.data[self.loca.clone()];
        let place = |i: usize| {
            if self.long_loca {
                u32_at(loca, i * 4).map(|v| v as usize)
            } else {
                u16_at(loca, i * 2).map(|v| v as usize * 2)
            }
        };
        let (from, to) = (place(glyph as usize), place(glyph as usize + 1));
        let (from, to) = from.zip(to).ok_or(Bad("a glyph is missing"))?;
        if from == to {
            return Ok(());
        }
        let b = self.data[self.glyf.clone()].get(from..to).ok_or(SHORT)?;
        match i16_at(b, 0).ok_or(SHORT)? {
            n @ 0.. => simple(b, n as usize, out).ok_or(SHORT)?,
            _ => self.compound(b, parts, out)?,
        }
        if out.contours.iter().map(Vec::len).sum::<usize>() > POINTS {
            return Err(Bad("a glyph has too many points"));
        }
        Ok(())
    }

    fn compound(&self, b: &[u8], parts: &mut u32, out: &mut Outline) -> Result<(), Bad> {
        const SHORT: Bad = Bad("a compound glyph is too short");
        let mut at = 10;
        loop {
            let flags = u16_at(b, at).ok_or(SHORT)?;
            let glyph = u16_at(b, at + 2).ok_or(SHORT)?;
            at += 4;
            let (p, q);
            if flags & 1 != 0 {
                p = i32::from(i16_at(b, at).ok_or(SHORT)?);
                q = i32::from(i16_at(b, at + 2).ok_or(SHORT)?);
                at += 4;
            } else {
                p = i32::from(u8_at(b, at).ok_or(SHORT)? as i8);
                q = i32::from(u8_at(b, at + 1).ok_or(SHORT)? as i8);
                at += 2;
            }
            let count = match flags {
                f if f & 0x08 != 0 => 1,
                f if f & 0x40 != 0 => 2,
                f if f & 0x80 != 0 => 4,
                _ => 0,
            };
            let mut v = [0.; 4];
            for (i, v) in v.iter_mut().enumerate().take(count) {
                *v = f32::from(i16_at(b, at + i * 2).ok_or(SHORT)?) / 16384.;
            }
            at += count * 2;
            let m = match count {
                0 => [1., 0., 0., 1.],
                1 => [v[0], 0., 0., v[0]],
                2 => [v[0], 0., 0., v[1]],
                _ => v,
            };
            let mut part = Outline::default();
            self.collect(glyph, parts, &mut part)?;
            part.map(|x, y| (x * m[0] + y * m[2], x * m[1] + y * m[3]));
            let (dx, dy) = if flags & 2 != 0 {
                (p as f32, q as f32)
            } else {
                // The two parts meet in a numbered point of each.
                let point = |o: &Outline, i: i32| {
                    let i = usize::from(i as u16);
                    o.contours.iter().flatten().nth(i).copied()
                };
                let (a, z) = point(out, p).zip(point(&part, q)).ok_or(SHORT)?;
                (a.x - z.x, a.y - z.y)
            };
            part.map(|x, y| (x + dx, y + dy));
            out.contours.append(&mut part.contours);
            if out.contours.iter().map(Vec::len).sum::<usize>() > POINTS {
                return Err(Bad("a glyph has too many points"));
            }
            if flags & 0x20 == 0 {
                return Ok(());
            }
        }
    }

    /// Reads the pairs once. New fonts keep them in `GPOS`, old ones in `kern`.
    fn read_pairs(&mut self, gpos: Option<Range<usize>>, kern: Option<Range<usize>>) {
        let glyphs: Vec<u16> = (0..PAIR)
            .map(|i| self.glyph((i as u8 + 32) as char).unwrap_or(0))
            .collect();
        let mut pairs = vec![0; PAIR * PAIR];
        let found = gpos.and_then(|r| gpos::pairs(&self.data[r], &glyphs, &mut pairs));
        if found.is_none() {
            pairs.fill(0);
            if let Some(r) = kern {
                old_pairs(&self.data[r], &glyphs, &mut pairs);
            }
        }
        self.kern = pairs;
    }
}

/// The first index for which `below` is false.
fn lower(n: usize, below: impl Fn(usize) -> bool) -> usize {
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if below(mid) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

/// Finds the best character table: full Unicode first, then the basic plane.
fn characters(b: &[u8], r: Range<usize>) -> Option<(usize, u16)> {
    let n = u16_at(b, r.start + 2)? as usize;
    (0..n)
        .filter_map(|i| {
            let at = r.start + 4 + i * 8;
            let (platform, encoding) = (u16_at(b, at)?, u16_at(b, at + 2)?);
            let sub = r.start.checked_add(u32_at(b, at + 4)? as usize)?;
            let format = u16_at(b, sub)?;
            let rank = match (platform, encoding, format) {
                (3, 10, 12) | (0, _, 12) => 2,
                (3, 1, 4) | (0, _, 4) => 1,
                _ => return None,
            };
            Some((rank, (sub, format)))
        })
        .max_by_key(|v| v.0)
        .map(|v| v.1)
}

fn simple(b: &[u8], n: usize, out: &mut Outline) -> Option<()> {
    let ends: Vec<usize> = (0..n)
        .map(|i| u16_at(b, 10 + i * 2).map(usize::from))
        .collect::<Option<_>>()?;
    if ends.windows(2).any(|w| w[0] >= w[1]) {
        return None;
    }
    let Some(count) = ends.last().map(|e| e + 1) else {
        return Some(());
    };
    let mut at = 10 + n * 2;
    at += 2 + u16_at(b, at)? as usize;
    let mut flags = Vec::with_capacity(count.min(POINTS));
    while flags.len() < count {
        let f = u8_at(b, at)?;
        at += 1;
        flags.push(f);
        if f & 8 != 0 {
            for _ in 0..u8_at(b, at)? {
                flags.push(f);
            }
            at += 1;
        }
    }
    flags.truncate(count);
    // Each coordinate is one byte with a sign flag, two bytes, or unchanged.
    let mut axis = |short: u8, same: u8| -> Option<Vec<i32>> {
        let mut v = 0i32;
        flags
            .iter()
            .map(|f| {
                if f & short != 0 {
                    let d = i32::from(u8_at(b, at)?);
                    at += 1;
                    v = v.wrapping_add(if f & same != 0 { d } else { -d });
                } else if f & same == 0 {
                    v = v.wrapping_add(i16_at(b, at)?.into());
                    at += 2;
                }
                Some(v)
            })
            .collect()
    };
    let xs = axis(2, 16)?;
    let ys = axis(4, 32)?;
    let mut from = 0;
    for end in ends {
        out.contours.push(
            (from..=end)
                .map(|i| Node {
                    x: xs[i] as f32,
                    y: ys[i] as f32,
                    on: flags[i] & 1 != 0,
                })
                .collect(),
        );
        from = end + 1;
    }
    Some(())
}

/// The classic `kern` table, format 0.
fn old_pairs(b: &[u8], glyphs: &[u16], out: &mut [i16]) -> Option<()> {
    let tables = u16_at(b, 2)?;
    let mut at = 4;
    // Every size and direction has its own table. No font needs more.
    for _ in 0..tables.min(16) {
        let len = u16_at(b, at + 2)? as usize;
        let coverage = u16_at(b, at + 4)?;
        // Horizontal distances only, format 0.
        if coverage & 0xff07 == 1 {
            let n = u16_at(b, at + 6)? as usize;
            let entry = |i: usize| at + 14 + i * 6;
            for (i, l) in glyphs.iter().enumerate().filter(|g| *g.1 != 0) {
                for (j, r) in glyphs.iter().enumerate().filter(|g| *g.1 != 0) {
                    let key = u32::from(*l) << 16 | u32::from(*r);
                    let k = lower(n, |k| u32_at(b, entry(k)).is_some_and(|v| v < key));
                    if k < n && u32_at(b, entry(k)) == Some(key) {
                        out[i * PAIR + j] = i16_at(b, entry(k) + 4)?;
                    }
                }
            }
        }
        at += len.max(6);
    }
    Some(())
}
