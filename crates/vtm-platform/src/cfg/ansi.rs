//! Text encodings of a profile file (spec platform/cfg §4.1, §5.2).
//!
//! A parsed file is held as a sequence of 16-bit **units**: for an ANSI file each unit is one byte (Windows-1252, no
//! conversion), for a file with a byte-order mark each unit is one UTF-16 code unit of its Unicode text (so unpaired
//! surrogates and characters outside Windows-1252 survive a rewrite). Requested names, defaults and new values arrive as
//! ANSI bytes and are converted to units with [`from_ansi`]; results leave as ANSI bytes through [`to_ansi`], one byte
//! per unit (code-page character, else Microsoft's best-fit byte, else `?`).

use crate::cp1252;

/// The encoding a profile file was read in, kept when it is rewritten.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Encoding {
    /// Plain bytes in the ANSI code page (no byte-order mark).
    #[default]
    Ansi,
    /// UTF-8 with a byte-order mark.
    Utf8,
    /// UTF-16 little-endian with a byte-order mark.
    Utf16Le,
    /// UTF-16 big-endian with a byte-order mark.
    Utf16Be,
}

impl Encoding {
    /// Whether the file's text is Unicode (it had a byte-order mark).
    pub fn is_unicode(self) -> bool {
        self != Encoding::Ansi
    }
}

/// Detect the encoding of a file's bytes and return its text as units. Invalid UTF-8 gives one U+FFFD per maximal
/// ill-formed subpart (the recommendation of §4.1); an odd trailing byte of a UTF-16 file is ignored.
pub fn decode(bytes: &[u8]) -> (Encoding, Vec<u16>) {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units = rest
            .chunks_exact(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]]));
        (Encoding::Utf16Le, units.collect())
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units = rest
            .chunks_exact(2)
            .map(|p| u16::from_be_bytes([p[0], p[1]]));
        (Encoding::Utf16Be, units.collect())
    } else if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        (
            Encoding::Utf8,
            String::from_utf8_lossy(rest).encode_utf16().collect(),
        )
    } else {
        (
            Encoding::Ansi,
            bytes.iter().map(|&b| u16::from(b)).collect(),
        )
    }
}

/// ANSI bytes (a request, a default, a new value or name) as units of a file in `enc`: the bytes themselves for an
/// ANSI file, their Windows-1252 characters otherwise (the five unassigned bytes as the C1 controls of the same
/// number).
pub fn from_ansi(enc: Encoding, bytes: &[u8]) -> Vec<u16> {
    bytes
        .iter()
        .map(|&b| {
            if enc.is_unicode() {
                cp1252::byte_to_char(b) as u16
            } else {
                u16::from(b)
            }
        })
        .collect()
}

/// Units of a file in `enc` as delivered ANSI bytes, one byte per unit: an ANSI unit is its byte; a Unicode unit is
/// its Windows-1252 byte, else its best-fit byte, else `?` (so a surrogate, paired or not, gives `?`).
pub fn to_ansi(enc: Encoding, units: &[u16]) -> Vec<u8> {
    units
        .iter()
        .map(|&u| {
            if enc.is_unicode() {
                cp1252::unit_to_byte(u).unwrap_or(cp1252::REPLACEMENT)
            } else {
                u8::try_from(u).unwrap_or(cp1252::REPLACEMENT)
            }
        })
        .collect()
}

/// The bytes of a file in `enc` (with its byte-order mark) holding `units`.
pub fn encode(enc: Encoding, units: &[u16]) -> Vec<u8> {
    match enc {
        Encoding::Ansi => to_ansi(enc, units),
        Encoding::Utf8 => {
            let mut out = vec![0xEF, 0xBB, 0xBF];
            let text: String = char::decode_utf16(units.iter().copied())
                .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect();
            out.extend_from_slice(text.as_bytes());
            out
        }
        Encoding::Utf16Le | Encoding::Utf16Be => {
            let mut out = Vec::with_capacity(2 + 2 * units.len());
            for &u in std::iter::once(&0xFEFF).chain(units) {
                out.extend_from_slice(&if enc == Encoding::Utf16Le {
                    u.to_le_bytes()
                } else {
                    u.to_be_bytes()
                });
            }
            out
        }
    }
}
