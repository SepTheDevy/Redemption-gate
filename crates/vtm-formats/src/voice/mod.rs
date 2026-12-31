//! Voice tables `.nvo`: voice key to sound name and subtitle text.
//!
//! [`parse_table`] reads the rows of a table (1,023-byte pieces, rest discarded); [`VoiceTables`] is the one key space
//! of all loaded tables (later row wins) with the lookup result of §5: an **unresolved key** yields no sound (an
//! empty sound name) and its own first 31 bytes, not case-folded, as the text.
//!
//! Implementation-defined (none shipped): no row limit and no table limit (the original holds 8,191 rows and 15
//! tables).

use std::collections::{HashMap, HashSet};

use crate::story_text::{NAME_MAX, cut, key31};

pub use crate::story_text::{Overflow, PIECE_1023 as PIECE};

/// One row: KEY, SOUND and TEXT exactly as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub key: Vec<u8>,
    pub sound: Vec<u8>,
    pub text: Vec<u8>,
}

fn is_blank(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

/// The row of a line; `None` for a skipped line or a row without SOUND or with an empty TEXT.
pub fn row_line(line: &[u8]) -> Option<Row> {
    let skip = |i: &mut usize| {
        while *i < line.len() && is_blank(line[*i]) {
            *i += 1;
        }
    };
    let field = |i: &mut usize| {
        let s = *i;
        while *i < line.len() && !is_blank(line[*i]) {
            *i += 1;
        }
        &line[s..*i]
    };
    let mut i = 0;
    skip(&mut i);
    let rest = &line[i..];
    if rest.is_empty() || matches!(rest[0], b'\r' | b'\n' | b'#') || rest.starts_with(b"//") {
        return None;
    }
    let key = field(&mut i);
    if i >= line.len() {
        return None;
    }
    skip(&mut i);
    let sound = field(&mut i);
    if sound.is_empty() || i >= line.len() {
        return None;
    }
    skip(&mut i);
    let text = &line[i..];
    let text = &text[..text
        .iter()
        .position(|&b| b == b'\r' || b == b'\n')
        .unwrap_or(text.len())];
    if text.is_empty() {
        return None;
    }
    Some(Row {
        key: key.to_vec(),
        sound: sound.to_vec(),
        text: text.to_vec(),
    })
}

/// The part of a written line that is heard in its recording. One line of the original goes on with a note for the
/// scene that nobody says, without a space after the last sentence: "retrieve thy slaves.Orsi approaches one of".
pub fn heard<'a>(sound: &[u8], text: &'a [u8]) -> &'a [u8] {
    const NOTED: &[u8] = b"Orsi_20_5_733";
    if !sound.eq_ignore_ascii_case(NOTED) {
        return text;
    }
    let end = text.windows(3).position(|w| {
        w[0].is_ascii_lowercase() && matches!(w[1], b'.' | b'!' | b'?') && w[2].is_ascii_uppercase()
    });
    end.map_or(text, |i| &text[..i + 2])
}

/// The accepted rows of a voice table, in file order.
pub fn parse_table<L: AsRef<[u8]>>(lines: &[L]) -> Vec<Row> {
    lines.iter().filter_map(|l| row_line(l.as_ref())).collect()
}

/// The result of a voice lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voice {
    /// The sound name; empty for an unresolved key (no sound).
    pub sound: Vec<u8>,
    /// The subtitle text; the key itself (31 bytes, case kept) for an unresolved key.
    pub text: Vec<u8>,
    pub resolved: bool,
}

/// The key space of all loaded voice tables.
#[derive(Clone, Debug, Default)]
pub struct VoiceTables {
    read: HashSet<Vec<u8>>,
    rows: HashMap<Vec<u8>, (Vec<u8>, Vec<u8>)>,
}

impl VoiceTables {
    pub fn new() -> VoiceTables {
        VoiceTables::default()
    }

    /// Requests the table `name`: a table of that identity (case-folded, 31 bytes) read before is not read again;
    /// otherwise `read` is called with the identity (the caller finds it with the voice-table request family, which
    /// appends `nvo`) and returns the line pieces or `None` when not found. True when the table was read now.
    pub fn request(
        &mut self,
        name: &[u8],
        read: impl FnOnce(&[u8]) -> Option<Vec<Vec<u8>>>,
    ) -> bool {
        let id = key31(name);
        if self.read.contains(&id) {
            return false;
        }
        let Some(lines) = read(&id) else { return false };
        self.read.insert(id);
        self.add(&parse_table(&lines));
        true
    }

    /// Adds rows: each replaces an earlier row with the same key.
    pub fn add(&mut self, rows: &[Row]) {
        for r in rows {
            self.rows
                .insert(key31(&r.key), (r.sound.clone(), r.text.clone()));
        }
    }

    /// Leaves out what stands in a line but is not [`heard`].
    pub fn keep_heard(&mut self) {
        for (sound, text) in self.rows.values_mut() {
            let n = heard(sound, text).len();
            text.truncate(n);
        }
    }

    /// Lookup.
    pub fn lookup(&self, key: &[u8]) -> Voice {
        match self.rows.get(&key31(key)) {
            Some((sound, text)) => Voice {
                sound: sound.clone(),
                text: text.clone(),
                resolved: true,
            },
            None => Voice {
                sound: Vec::new(),
                text: cut(key, NAME_MAX).to_vec(),
                resolved: false,
            },
        }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_for_the_scene_is_not_heard() {
        let line = b"Orsi_20_5_733 Orsi_20_5_733 Forge them. He will retrieve thy slaves.Orsi fills a glass. It gurgles.";
        let other = b"Other_1 Other_1 It is done.Orsi knows.";
        let rows = parse_table(&[&line[..], &other[..]]);
        let mut table = VoiceTables::new();
        table.add(&rows);
        assert!(table.lookup(b"orsi_20_5_733").text.ends_with(b"gurgles."));
        table.keep_heard();
        let text = |key: &[u8]| String::from_utf8(table.lookup(key).text).unwrap();
        assert_eq!(
            text(b"orsi_20_5_733"),
            "Forge them. He will retrieve thy slaves."
        );
        // Only where the recording is known to end there.
        assert_eq!(text(b"other_1"), "It is done.Orsi knows.");
        assert_eq!(heard(b"ORSI_20_5_733", b"No note here."), b"No note here.");
        assert_eq!(heard(b"Orsi_20_5_733", b""), b"");
    }
}
