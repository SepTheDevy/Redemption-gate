//! Lip-sync files `.nlp`.
//!
//! A text file: one header line (skipped), then one row per 1/30 s, `<frame>,<letter>`. [`parse`] applies the line
//! and row rules of §2 to the lines of the file as its read view delivers them ([`read`], [`parse_member`]);
//! [`Track::blend`] gives the two shapes and weights of a play time. [`summary`] is the `nlp` loaded-data summary.

use vtm_trace::loaded::{LhField, LineHash};

use crate::archive::{MemberStream, ResStream};
use crate::summary::{Summary, ok};
use crate::text::read_lines_max;

/// One line read delivers at most this many bytes.
pub const LINE_BYTES: usize = 510;
/// Rows stored at most.
pub const MAX_ROWS: usize = 4999;
/// Mouth shapes (`a`..`i`).
pub const SHAPES: u8 = 9;
/// Rows per second.
pub const ROWS_PER_SECOND: u64 = 30;

/// One stored row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// The frame number as written (not used by the game).
    pub frame: i64,
    /// The shape index 0..8.
    pub shape: u8,
    /// The shape column starts with `<none>`.
    pub none: bool,
}

/// The stored rows of a lip file, in file order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track {
    pub rows: Vec<Row>,
}

/// The shape index of a shape byte: ASCII upper case taken as lower case, then (b − `a`) mod 256, 0 above 8.
pub fn shape_of(b: u8) -> u8 {
    let s = b.to_ascii_lowercase().wrapping_sub(b'a');
    if s >= SHAPES { 0 } else { s }
}

/// The letter `a`..`i` of a shape index.
pub fn letter(shape: u8) -> char {
    char::from(b'a' + shape.min(SHAPES - 1))
}

fn is_white(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

/// A row line: optional white space, optional sign, decimal digits, a comma and at least one more byte.
pub fn row_of(line: &[u8]) -> Option<Row> {
    let mut i = line.iter().take_while(|&&b| is_white(b)).count();
    let neg = match line.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let digits = line[i..].iter().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let mut v: i64 = 0;
    for &d in &line[i..i + digits] {
        v = v.wrapping_mul(10).wrapping_add(i64::from(d - b'0'));
    }
    i += digits;
    if line.get(i) != Some(&b',') {
        return None;
    }
    let shape_byte = *line.get(i + 1)?;
    Some(Row {
        frame: if neg { v.wrapping_neg() } else { v },
        shape: shape_of(shape_byte),
        none: line[i + 1..].starts_with(b"<none>"),
    })
}

/// The rows of a lip file from its delivered lines: the first line is skipped, lines that are not rows are
/// skipped, at most [`MAX_ROWS`] rows are stored.
pub fn parse(lines: &[Vec<u8>]) -> Track {
    Track {
        rows: lines
            .iter()
            .skip(1)
            .filter_map(|l| row_of(l))
            .take(MAX_ROWS)
            .collect(),
    }
}

/// Reads and parses a lip file from its open stream (a loose file drops an unterminated last line, a member keeps
/// it, §2.1).
pub fn read(stream: &mut ResStream) -> (Vec<Vec<u8>>, Track) {
    let lines = read_lines_max(stream, LINE_BYTES);
    let track = parse(&lines);
    (lines, track)
}

/// Parses a lip file held in an archive member (the member read view keeps an unterminated last line).
pub fn parse_member(bytes: &[u8]) -> Track {
    read(&mut ResStream::Member(MemberStream::new(bytes.to_vec()))).1
}

/// The two shapes and their weights at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blend {
    /// Shape of row f' and its weight 1 − φ.
    pub first: (u8, f32),
    /// Shape of row f' + 1 and its weight φ.
    pub second: (u8, f32),
}

impl Track {
    /// The shapes and weights for a play time of `t_ms` milliseconds: p = t · 30 / 1000, f = ⌊p⌋, φ = p − f,
    /// rows f' = min(f, n − 2) and f' + 1. One row: that shape with weight 1. No row: no lip synchronisation.
    pub fn blend(&self, t_ms: u64) -> Option<Blend> {
        let n = self.rows.len();
        match n {
            0 => None,
            1 => Some(Blend {
                first: (self.rows[0].shape, 1.0),
                second: (self.rows[0].shape, 0.0),
            }),
            _ => {
                let scaled = t_ms * ROWS_PER_SECOND;
                let f = (scaled / 1000) as usize;
                let phi = (scaled % 1000) as f32 / 1000.0;
                let i = f.min(n - 2);
                Some(Blend {
                    first: (self.rows[i].shape, 1.0 - phi),
                    second: (self.rows[i + 1].shape, phi),
                })
            }
        }
    }

    /// The largest frame number of the stored rows.
    pub fn last_frame(&self) -> Option<i64> {
        self.rows.iter().map(|r| r.frame).max()
    }

    /// Rows per shape `a`..`i`.
    pub fn shape_counts(&self) -> [usize; SHAPES as usize] {
        let mut c = [0; SHAPES as usize];
        for r in &self.rows {
            c[usize::from(r.shape)] += 1;
        }
        c
    }
}

/// The `nlp` summary: `rows`, `last_frame`, `shapes_sha256`.
pub fn summary(t: &Track) -> Summary {
    let mut s = ok();
    s.insert("rows".into(), t.rows.len().into());
    s.insert(
        "last_frame".into(),
        t.last_frame().map_or(serde_json::Value::Null, Into::into),
    );
    s.insert("shapes_sha256".into(), shapes_sha256(t).into());
    s
}

/// lh over the rows: frame number, shape letter.
pub fn shapes_sha256(t: &Track) -> String {
    let mut lh = LineHash::new();
    for r in &t.rows {
        let l = letter(r.shape).to_string();
        lh.item(&[LhField::Int(r.frame), LhField::Str(&l)]);
    }
    lh.finish()
}
