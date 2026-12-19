//! Profile ("ini") files: reading and writing named values in sections (spec platform/cfg §4, §5).
//!
//! [`Profile`] names one file; every operation reads and parses the file anew (§4 requires reads to behave that
//! way, and nothing is cached, so every read reflects every earlier write). [`Document`] is the parsed content and
//! does the work without any file access. Its text is held as 16-bit units (see [`super::ansi`]): bytes for an ANSI
//! file, UTF-16 code units for a file with a byte-order mark. Requests and new values are ANSI bytes; results are
//! delivered as ANSI bytes, one per unit.

use std::io::{Read, Write};

use super::ansi::{self, Encoding};
use crate::fs::{FsError, GameFs};

/// The settings file of the game, in the directory that is current at the first settings access.
pub const MASQUERADE_INI: &[u8] = b"masquerade.ini";

/// The character limit of the integer conversion.
const INT_CHARS: usize = 29;

/// One unit of a document's text (a byte of an ANSI file, a UTF-16 code unit of a file with a byte-order mark).
type Unit = u16;

const CR: Unit = 0x0D;
const LF: Unit = 0x0A;
const NUL: Unit = 0;
const EQ: Unit = b'=' as Unit;
const OPEN: Unit = b'[' as Unit;
const CLOSE: Unit = b']' as Unit;

/// Profile whitespace: tab, 0B, 0C, ^Z and space.
fn is_ws<T: Copy + Into<u32>>(b: T) -> bool {
    matches!(b.into(), 0x09 | 0x0B | 0x0C | 0x1A | 0x20)
}

fn trim_start<T: Copy + Into<u32>>(s: &[T]) -> &[T] {
    let i = s.iter().position(|&b| !is_ws(b)).unwrap_or(s.len());
    &s[i..]
}

fn trim<T: Copy + Into<u32>>(s: &[T]) -> &[T] {
    let s = trim_start(s);
    let j = s.iter().rposition(|&b| !is_ws(b)).map_or(0, |j| j + 1);
    &s[..j]
}

/// The quote rule: the text without one matching pair of outer quotes, and whether a pair was removed.
fn unquote<T: Copy + Into<u32>>(s: &[T]) -> (&[T], bool) {
    match s {
        [q, inner @ .., last]
            if matches!((*q).into(), 0x22 | 0x27) && (*q).into() == (*last).into() =>
        {
            (inner, true)
        }
        _ => (s, false),
    }
}

/// ASCII case-insensitive equality of units (bytes 80-FF and every other unit match only themselves, §4.4).
fn eq_fold(a: &[Unit], b: &[Unit]) -> bool {
    let fold = |u: Unit| {
        if (Unit::from(b'A')..=Unit::from(b'Z')).contains(&u) {
            u + 0x20
        } else {
            u
        }
    };
    a.len() == b.len() && a.iter().zip(b).all(|(&x, &y)| fold(x) == fold(y))
}

/// How many characters of a text of length `len` fit a limit of `room` characters, with the quoted
/// truncation quirk: a quoted text exactly as long as the room loses its last character.
fn fit(len: usize, room: usize, quoted: bool) -> usize {
    if quoted && len == room {
        len.saturating_sub(1)
    } else {
        len.min(room)
    }
}

/// One line of a section that is not a header. Text in the document's units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The name: the trimmed text before the first `=`, or the whole trimmed line.
    pub name: Vec<u16>,
    /// The trimmed text after the first `=`; `None` for a line without `=`.
    pub value: Option<Vec<u16>>,
}

/// A section: the section-less part at the top of the file, or a `[name]` header with the entries below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// `None` for the section-less part; otherwise the header's name (possibly empty for `[]`), in units.
    pub name: Option<Vec<u16>>,
    pub entries: Vec<Entry>,
}

/// The parsed content of a profile file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// The encoding the file had, used again when it is rewritten.
    pub encoding: Encoding,
    /// The section-less part first (always present, possibly empty), then every section in file order, duplicates
    /// included.
    pub sections: Vec<Section>,
}

impl Default for Document {
    fn default() -> Self {
        Document {
            encoding: Encoding::Ansi,
            sections: vec![Section {
                name: None,
                entries: Vec::new(),
            }],
        }
    }
}

/// The result of looking a key up: the value text after the quote rule, in the document's units (parsing works on
/// these; only get string converts them to ANSI bytes when it delivers its result, §4.1), and whether quotes were
/// removed.
struct Found<'a> {
    text: &'a [Unit],
    quoted: bool,
}

impl Document {
    /// Parse the bytes of a file.
    pub fn parse(bytes: &[u8]) -> Document {
        let (encoding, text) = ansi::decode(bytes);
        let mut doc = Document {
            encoding,
            ..Document::default()
        };
        // Whether the last entry of the current section had an empty name.
        let mut after_empty_name = false;
        for line in split_lines(&text) {
            let line = match line.iter().position(|&b| b == NUL) {
                Some(nul) => &line[..nul],
                None => line,
            };
            let line = trim(line);
            if line.is_empty() {
                continue;
            }
            if line[0] == OPEN
                && let Some(close) = line.iter().rposition(|&b| b == CLOSE)
            {
                doc.sections.push(Section {
                    name: Some(trim(&line[1..close]).to_vec()),
                    entries: Vec::new(),
                });
                after_empty_name = false;
                continue;
            }
            let entry = match line.iter().position(|&b| b == EQ) {
                Some(eq) => Entry {
                    name: trim(&line[..eq]).to_vec(),
                    value: Some(trim(&line[eq + 1..]).to_vec()),
                },
                None => Entry {
                    name: line.to_vec(),
                    value: None,
                },
            };
            let empty_name = entry.name.is_empty();
            if !(empty_name && after_empty_name)
                && let Some(section) = doc.sections.last_mut()
            {
                section.entries.push(entry);
            }
            after_empty_name = empty_name;
        }
        doc
    }

    /// ANSI bytes as units of this document.
    fn units(&self, bytes: &[u8]) -> Vec<Unit> {
        ansi::from_ansi(self.encoding, bytes)
    }

    /// The index of the section a (trimmed) requested name addresses: the section-less part for the
    /// empty name, otherwise the first header with that name, ASCII case-insensitively.
    fn section_index(&self, name: &[Unit]) -> Option<usize> {
        if name.is_empty() {
            return self.sections.iter().position(|s| s.name.is_none());
        }
        self.sections
            .iter()
            .position(|s| s.name.as_deref().is_some_and(|n| eq_fold(n, name)))
    }

    /// The first entry of the addressed section whose name matches, as (section, entry) indices. The request
    /// is ANSI bytes, matched as Windows-1252 characters in a Unicode file.
    fn entry_index(&self, section: &[u8], key: &[u8]) -> (Option<usize>, Option<usize>) {
        let section = self.units(trim(section));
        let key = self.units(trim(key));
        let Some(si) = self.section_index(&section) else {
            return (None, None);
        };
        let ei = self.sections[si]
            .entries
            .iter()
            .position(|e| eq_fold(&e.name, &key));
        (Some(si), ei)
    }

    /// The value of a key after the quote rule; `None` when the key is absent or its first entry has no value.
    fn lookup(&self, section: &[u8], key: &[u8]) -> Option<Found<'_>> {
        let (Some(si), Some(ei)) = self.entry_index(section, key) else {
            return None;
        };
        let (text, quoted) = unquote(self.sections[si].entries[ei].value.as_deref()?);
        Some(Found { text, quoted })
    }

    /// Get string: store at most `buf.len() - 1` characters of the value (or of the processed default) and a
    /// NUL in `buf`, and return the number of characters stored. An empty buffer is left alone and 0 is returned.
    /// Bytes after the NUL are not modified.
    pub fn get_string(
        &self,
        section: &[u8],
        key: &[u8],
        default: Option<&[u8]>,
        buf: &mut [u8],
    ) -> usize {
        if buf.is_empty() {
            return 0;
        }
        let owned;
        let (text, quoted) = match self.lookup(section, key) {
            Some(f) => {
                // Delivery converts, one byte per unit, so lengths are unchanged.
                owned = ansi::to_ansi(self.encoding, f.text);
                (owned.as_slice(), f.quoted)
            }
            None => {
                owned = default_text(default.unwrap_or_default());
                unquote(&owned)
            }
        };
        let n = fit(text.len(), buf.len() - 1, quoted);
        buf[..n].copy_from_slice(&text[..n]);
        buf[n] = 0;
        n
    }

    /// Get integer: the value converted to an unsigned 32-bit number; `default` (modulo 2^32) when the key
    /// is absent or its value is empty after the quote rule.
    pub fn get_int(&self, section: &[u8], key: &[u8], default: i32) -> u32 {
        match self.lookup(section, key) {
            Some(f) if !f.text.is_empty() => {
                let n = fit(f.text.len(), INT_CHARS, f.quoted);
                parse_int(&f.text[..n])
            }
            _ => default as u32,
        }
    }

    /// Get struct: decode the hex text of `out.len()` bytes plus checksum into `out`. Returns false when the
    /// key is absent, the text is too short or malformed, or the checksum does not match; `out` is then unspecified.
    pub fn get_struct(&self, section: &[u8], key: &[u8], out: &mut [u8]) -> bool {
        let Some(f) = self.lookup(section, key) else {
            return false;
        };
        let need = 2 * out.len() + 2;
        if f.text.len() < need || (f.quoted && f.text.len() == need) {
            return false;
        }
        let mut bytes = f.text[..need].chunks_exact(2).map(|p| {
            let hi = struct_digit(p[0])?;
            let lo = struct_digit(p[1])?;
            Some((16 * hi + lo) as u8)
        });
        let mut sum = 0u8;
        for slot in out.iter_mut() {
            let Some(b) = bytes.next().flatten() else {
                return false;
            };
            *slot = b;
            sum = sum.wrapping_add(b);
        }
        bytes.next().flatten() == Some(sum)
    }

    /// Put string on the parsed content. Returns false when the stored value is already identical (nothing
    /// to write), true when the content changed and the file must be rewritten. In a Unicode file the value and new
    /// names are converted from Windows-1252, and "identical" compares the Unicode text.
    pub fn put_string(&mut self, section: &[u8], key: &[u8], value: &[u8]) -> bool {
        let value = self.units(trim_start(value));
        match self.entry_index(section, key) {
            (Some(si), Some(ei)) => {
                let entry = &mut self.sections[si].entries[ei];
                if entry.value.as_deref() == Some(value.as_slice()) {
                    return false;
                }
                entry.value = Some(value);
            }
            (Some(si), None) => {
                let name = self.units(trim_start(key));
                self.sections[si].entries.push(Entry {
                    name,
                    value: Some(value),
                });
            }
            (None, _) => {
                let entry = Entry {
                    name: self.units(trim_start(key)),
                    value: Some(value),
                };
                let name = self.units(trim_start(section));
                if trim(&name).is_empty() {
                    // Only reached when the section-less part is missing, which `Document` never builds itself.
                    self.sections.insert(
                        0,
                        Section {
                            name: None,
                            entries: vec![entry],
                        },
                    );
                } else {
                    self.sections.push(Section {
                        name: Some(name),
                        entries: vec![entry],
                    });
                }
            }
        }
        true
    }

    /// The file bytes of the rewrite normal form, in the document's encoding.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut text: Vec<Unit> = Vec::new();
        let mut order: Vec<&Section> = self.sections.iter().filter(|s| s.name.is_none()).collect();
        order.extend(self.sections.iter().filter(|s| s.name.is_some()));
        for s in order {
            if let Some(name) = s.name.as_deref().filter(|n| !n.is_empty()) {
                text.push(OPEN);
                text.extend_from_slice(name);
                text.extend_from_slice(&[CLOSE, CR, LF]);
            }
            for e in &s.entries {
                text.extend_from_slice(&e.name);
                if let Some(v) = &e.value {
                    text.push(EQ);
                    text.extend_from_slice(v);
                }
                text.extend_from_slice(&[CR, LF]);
            }
        }
        ansi::encode(self.encoding, &text)
    }
}

/// Lines of the decoded text: they end at CR LF, LF, CR or the end of the text.
fn split_lines(text: &[Unit]) -> Vec<&[Unit]> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < text.len() {
        match text[i] {
            CR => {
                lines.push(&text[start..i]);
                i += if text.get(i + 1) == Some(&LF) { 2 } else { 1 };
                start = i;
            }
            LF => {
                lines.push(&text[start..i]);
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// The default text of get string before the quote rule: trailing spaces (byte 20 only) removed, but a
/// default of spaces only keeps one.
fn default_text(d: &[u8]) -> Vec<u8> {
    match d.iter().rposition(|&b| b != b' ') {
        Some(j) => d[..=j].to_vec(),
        None if d.is_empty() => Vec::new(),
        None => vec![b' '],
    }
}

/// The ASCII character a unit is, if it is one. Parsing names ASCII characters only: in a file with a BOM any other
/// character is none of them, even when its best-fit conversion is one; in an ANSI file bytes 80-FF are no
/// ASCII characters either.
fn ascii(u: Unit) -> Option<u8> {
    u8::try_from(u).ok().filter(u8::is_ascii)
}

/// The value of a struct text character: 0-9, then A-Z / a-z as 10-35.
fn struct_digit(u: Unit) -> Option<u32> {
    let c = ascii(u)?;
    match c {
        b'0'..=b'9' => Some(u32::from(c - b'0')),
        b'A'..=b'Z' => Some(u32::from(c - b'A') + 10),
        b'a'..=b'z' => Some(u32::from(c - b'a') + 10),
        _ => None,
    }
}

/// The string-to-integer conversion of get integer, modulo 2^32, on the units of the value text.
fn parse_int(s: &[Unit]) -> u32 {
    let at = |i: usize| s.get(i).copied().and_then(ascii);
    let mut i = s
        .iter()
        .position(|&u| !(0x01..=0x20).contains(&u))
        .unwrap_or(s.len());
    let negative = match at(i) {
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
    let base = match (at(i), at(i + 1)) {
        (Some(b'0'), Some(b'x')) => 16,
        (Some(b'0'), Some(b'o')) => 8,
        (Some(b'0'), Some(b'b')) => 2,
        _ => 10,
    };
    if base != 10 {
        i += 2;
    }
    let mut n = 0u32;
    for &u in &s[i..] {
        match ascii(u).and_then(|c| char::from(c).to_digit(base)) {
            Some(d) => n = n.wrapping_mul(base).wrapping_add(d),
            None => break,
        }
    }
    if negative { n.wrapping_neg() } else { n }
}

/// The stored text of a struct: upper-case hex of the bytes, then the checksum byte.
pub fn struct_text(data: &[u8]) -> Vec<u8> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let sum = data.iter().fold(0u8, |a, &b| a.wrapping_add(b));
    data.iter()
        .chain(std::iter::once(&sum))
        .flat_map(|&b| [HEX[usize::from(b >> 4)], HEX[usize::from(b & 15)]])
        .collect()
}

/// A profile file, named by a game path (resolved through [`GameFs`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    path: Vec<u8>,
}

impl Profile {
    /// The profile file at a game path.
    pub fn new(path: impl Into<Vec<u8>>) -> Profile {
        Profile { path: path.into() }
    }

    /// `masquerade.ini` in the current directory of `fs`, fixed now.
    pub fn masquerade(fs: &GameFs) -> Profile {
        Profile::new(super::join(fs.current_dir(), MASQUERADE_INI))
    }

    /// The game path of the file.
    pub fn path(&self) -> &[u8] {
        &self.path
    }

    /// The parsed content of the file; a missing or unreadable file reads as empty.
    pub fn load(&self, fs: &GameFs) -> Document {
        let mut bytes = Vec::new();
        match fs.open_read(&self.path) {
            Ok(mut f) => {
                if let Err(e) = f.read_to_end(&mut bytes) {
                    log::warn!("cfg: reading {}: {e}", String::from_utf8_lossy(&self.path));
                    bytes.clear();
                }
            }
            Err(FsError::FileNotFound | FsError::PathNotFound) => {}
            Err(e) => log::warn!("cfg: opening {}: {e}", String::from_utf8_lossy(&self.path)),
        }
        Document::parse(&bytes)
    }

    /// Get string; see [`Document::get_string`].
    pub fn get_string(
        &self,
        fs: &GameFs,
        section: &[u8],
        key: &[u8],
        default: Option<&[u8]>,
        buf: &mut [u8],
    ) -> usize {
        self.load(fs).get_string(section, key, default, buf)
    }

    /// Get string with the default text taken from `buf` itself, up to its first NUL (the game's form for
    /// `render`/`driver`, §4.6). Same outcome as [`Profile::get_string`] with a copy of that text.
    pub fn get_string_in_place(
        &self,
        fs: &GameFs,
        section: &[u8],
        key: &[u8],
        buf: &mut [u8],
    ) -> usize {
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        let default = buf[..end].to_vec();
        self.get_string(fs, section, key, Some(&default), buf)
    }

    /// Get integer; see [`Document::get_int`].
    pub fn get_int(&self, fs: &GameFs, section: &[u8], key: &[u8], default: i32) -> u32 {
        self.load(fs).get_int(section, key, default)
    }

    /// Get struct; see [`Document::get_struct`].
    pub fn get_struct(&self, fs: &GameFs, section: &[u8], key: &[u8], out: &mut [u8]) -> bool {
        self.load(fs).get_struct(section, key, out)
    }

    /// Put string. An unchanged value leaves the file untouched; any change rewrites the whole file in the
    /// normal form of §5.2 (creating it if needed). Fails when the file cannot be written (missing directory,
    /// read-only file); the file is then left as it was.
    pub fn write_string(
        &self,
        fs: &GameFs,
        section: &[u8],
        key: &[u8],
        value: &[u8],
    ) -> Result<(), FsError> {
        let mut doc = self.load(fs);
        if !doc.put_string(section, key, value) {
            return Ok(());
        }
        let bytes = doc.to_bytes();
        let mut file = fs.create(&self.path)?.file;
        file.write_all(&bytes)?;
        file.flush()?;
        Ok(())
    }

    /// Put struct: the bytes as upper-case hex plus checksum, through [`Profile::write_string`].
    pub fn write_struct(
        &self,
        fs: &GameFs,
        section: &[u8],
        key: &[u8],
        data: &[u8],
    ) -> Result<(), FsError> {
        self.write_string(fs, section, key, &struct_text(data))
    }
}
