//! String tables `.nls`, the credits table and episode texts `.ntx`.
//!
//! * [`parse_table`]: the entries of a string table (1,023-byte pieces, rest discarded); [`StringTables`]: the one key
//!   space of all loaded tables (later entry wins, unknown keys yield themselves).
//! * [`parse_credits`]: the credits list.
//! * [`ntx`]: episode-text files and the per-manifest set of texts.
//!
//! Implementation-defined (none shipped): a line holding a key and nothing else is ignored (also in the credits);
//! the key space has no entry limit (the MAY of §4).

pub mod ntx;

use std::collections::{HashMap, HashSet};

use crate::story_text::key31;

pub use crate::story_text::{Overflow, PIECE_1023 as PIECE};

/// Credits records.
pub const MAX_CREDITS: usize = 512;

/// One entry line: KEY and TEXT exactly as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub key: Vec<u8>,
    pub text: Vec<u8>,
}

fn is_blank(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

/// The KEY / TEXT split of a string-table line; `None` for a skipped line, a key-only line or an empty text.
pub fn entry_line(line: &[u8]) -> Option<Entry> {
    let mut i = 0;
    while i < line.len() && is_blank(line[i]) {
        i += 1;
    }
    let rest = &line[i..];
    if rest.is_empty() || matches!(rest[0], b'\r' | b'\n' | b'#') || rest.starts_with(b"//") {
        return None;
    }
    let k_end = rest.iter().position(|&b| is_blank(b))?;
    let mut t = k_end;
    while t < rest.len() && is_blank(rest[t]) {
        t += 1;
    }
    let text = &rest[t..];
    let text = &text[..text
        .iter()
        .position(|&b| b == b'\r' || b == b'\n')
        .unwrap_or(text.len())];
    if text.is_empty() {
        return None;
    }
    Some(Entry {
        key: rest[..k_end].to_vec(),
        text: text.to_vec(),
    })
}

/// True when a string-table line is skipped: after leading blanks it is empty or starts with CR, LF, `#` or
/// `//`.
pub fn is_skipped(line: &[u8]) -> bool {
    let rest = &line[line
        .iter()
        .position(|&b| !is_blank(b))
        .unwrap_or(line.len())..];
    rest.is_empty() || matches!(rest[0], b'\r' | b'\n' | b'#') || rest.starts_with(b"//")
}

/// The accepted entries of a string table, in file order.
pub fn parse_table<L: AsRef<[u8]>>(lines: &[L]) -> Vec<Entry> {
    lines
        .iter()
        .filter_map(|l| entry_line(l.as_ref()))
        .collect()
}

/// The credits list: records in file order, duplicates kept; an entry line with an empty TEXT ends the list; at
/// most 512 records.
pub fn parse_credits<L: AsRef<[u8]>>(lines: &[L]) -> Vec<Entry> {
    let mut out = Vec::new();
    for l in lines {
        let l = l.as_ref();
        if is_skipped(l) {
            continue;
        }
        match entry_line(l) {
            Some(e) => {
                if out.len() < MAX_CREDITS {
                    out.push(e);
                }
            }
            None => {
                // A key followed by blanks and no text ends the list; a key-only line is ignored.
                let key_then_blank = l.iter().skip_while(|&&b| is_blank(b)).any(|&b| is_blank(b));
                if key_then_blank {
                    break;
                }
            }
        }
    }
    out
}

/// The key space of all loaded string tables.
#[derive(Clone, Debug, Default)]
pub struct StringTables {
    /// Identities of the tables read in this run (requested name, case-folded, 31 bytes).
    read: HashSet<Vec<u8>>,
    /// Key (case-folded, 31 bytes) to text.
    texts: HashMap<Vec<u8>, Vec<u8>>,
}

impl StringTables {
    pub fn new() -> StringTables {
        StringTables::default()
    }

    /// The identity of a requested table name.
    pub fn identity(name: &[u8]) -> Vec<u8> {
        key31(name)
    }

    /// Requests the table `name`: nothing happens when a table of that identity was read in this run; otherwise
    /// `read` is called with the identity (the caller finds it with the string-table request family, which appends
    /// `nls`) and returns the line pieces, or `None` when it is not found (the table contributes nothing). Returns
    /// true when the table was read now.
    pub fn request(
        &mut self,
        name: &[u8],
        read: impl FnOnce(&[u8]) -> Option<Vec<Vec<u8>>>,
    ) -> bool {
        let id = Self::identity(name);
        if self.read.contains(&id) {
            return false;
        }
        let Some(lines) = read(&id) else { return false };
        self.read.insert(id);
        self.add(&parse_table(&lines));
        true
    }

    /// Adds entries: each replaces the text of an earlier entry with the same key.
    pub fn add(&mut self, entries: &[Entry]) {
        for e in entries {
            self.texts.insert(key31(&e.key), e.text.clone());
        }
    }

    /// The text of a key, without the unknown-key rule.
    pub fn get(&self, key: &[u8]) -> Option<&[u8]> {
        self.texts.get(&key31(key)).map(Vec::as_slice)
    }

    /// Lookup: the text of a known key; an unknown key yields itself as requested and from then on counts as
    /// defined with that text.
    pub fn lookup(&mut self, key: &[u8]) -> Vec<u8> {
        self.texts
            .entry(key31(key))
            .or_insert_with(|| key.to_vec())
            .clone()
    }

    pub fn len(&self) -> usize {
        self.texts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }
}
