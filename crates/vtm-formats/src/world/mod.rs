//! World files: levels (`.nil`), scenes (`.nsd`) and camera paths (`.ncp`) (specs `nil`, `nsd`,
//! `ncp`).
//!
//! * [`bytes`]: the little-endian reader with full byte accounting shared by the three parsers.
//! * [`nil`], [`nsd`], [`ncp`]: typed parsers, one per format, each returning its records together with the file's
//!   [`bytes::Accounting`] and checking the format's cross-record rules on request.
//! * [`summary`]: the `loaded` record summaries of the three kinds.

pub mod bytes;

pub mod ncp;
pub mod nil;
pub mod nsd;
pub mod summary;

pub use bytes::{Accounting, Reader, Short};

/// Why a world file could not be parsed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The format spec states that the game does not accept the file (a wrong version, a count it refuses, a file
    /// that ends where the game refuses it). Its `loaded` summary is `status: rejected`.
    #[error("refused: {0}")]
    Refused(String),
    /// The file ends before a record the parser needs.
    #[error("truncated: {0}")]
    Truncated(#[from] Short),
    /// A value the format spec forbids (a count beyond a load limit, a malformed count, totals that disagree).
    #[error("malformed: {0}")]
    Malformed(String),
}

impl Error {
    /// True when the game refuses the file.
    pub fn is_refused(&self) -> bool {
        matches!(self, Error::Refused(_))
    }
}

/// The world file kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Nil,
    Nsd,
    Ncp,
}

impl Kind {
    /// All kinds in census order.
    pub const ALL: [Kind; 3] = [Kind::Nil, Kind::Nsd, Kind::Ncp];

    /// The lower-case extension.
    pub fn ext(self) -> &'static str {
        match self {
            Kind::Nil => "nil",
            Kind::Nsd => "nsd",
            Kind::Ncp => "ncp",
        }
    }

    /// The kind of a file name by its extension (ASCII case-insensitive).
    pub fn of_name(name: &[u8]) -> Option<Kind> {
        let last = name
            .rsplit(|&b| b == b'/' || b == b'\\')
            .next()
            .unwrap_or(name);
        let dot = last.iter().rposition(|&b| b == b'.')?;
        let ext = last[dot + 1..].to_ascii_lowercase();
        Kind::ALL.into_iter().find(|k| k.ext().as_bytes() == ext)
    }
}

/// A real printed as in the vectors: the shortest decimal that reads back to the same `f32`, without exponent
/// (`-0` keeps its sign).
pub fn fmt_real(v: f32) -> String {
    format!("{v}")
}

/// Reals joined by spaces.
pub fn fmt_reals(v: &[f32]) -> String {
    v.iter().map(|&x| fmt_real(x)).collect::<Vec<_>>().join(" ")
}

/// Minimum and maximum over points, `None` when there are none.
/// A coordinate replaces the stored extreme only when strictly beyond it, so the first of equal values (`0` / `-0`)
/// stays.
pub fn bbox<'a>(points: impl IntoIterator<Item = &'a [f32; 3]>) -> Option<[f32; 6]> {
    let mut it = points.into_iter();
    let first = *it.next()?;
    let (mut lo, mut hi) = (first, first);
    for p in it {
        for (axis, &c) in p.iter().enumerate() {
            lo[axis] = if c < lo[axis] { c } else { lo[axis] };
            hi[axis] = if c > hi[axis] { c } else { hi[axis] };
        }
    }
    Some([lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]])
}
