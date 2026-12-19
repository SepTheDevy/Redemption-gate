//! Multiplayer storyteller lists: scene lists `.nss`
//! and quick thing lists `.nst`. Read only by the census and the summaries.

use crate::story_text::{DataLines, NAME_MAX, chronicle_tokens, cut, parse_dec};

/// At most this many `Scene` records.
pub const MAX_SCENES: usize = 64;

/// One `Scene NUMBER NUMBER LABEL` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneEntry {
    pub a: i32,
    pub b: i32,
    /// String-table key of the chronicle's `.nls` (stored, 31 bytes).
    pub label: Vec<u8>,
}

/// A scene list `.nss`: comments and tokens as chronicle §3/§4.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SceneList {
    pub scenes: Vec<SceneEntry>,
    pub data: DataLines,
}

impl SceneList {
    pub fn parse<L: AsRef<[u8]>>(lines: &[L]) -> SceneList {
        let mut s = SceneList::default();
        for line in lines {
            let line = line.as_ref();
            if matches!(line.first(), Some(b'#' | b';')) {
                continue;
            }
            let t = chronicle_tokens(line);
            if t.is_empty() {
                continue;
            }
            s.data.push(&t);
            if t[0].eq_ignore_ascii_case(b"scene") && t.len() >= 4 && s.scenes.len() < MAX_SCENES {
                s.scenes.push(SceneEntry {
                    a: parse_dec(t[1]),
                    b: parse_dec(t[2]),
                    label: cut(t[3], NAME_MAX).to_vec(),
                });
            }
        }
        s
    }
}

/// A quick thing list `.nst`: the first token of every non-comment line is a thing-template name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThingList {
    /// Template names as written.
    pub names: Vec<Vec<u8>>,
}

impl ThingList {
    pub fn parse<L: AsRef<[u8]>>(lines: &[L]) -> ThingList {
        let mut t = ThingList::default();
        for line in lines {
            let line = line.as_ref();
            if matches!(line.first(), Some(b'#' | b';')) {
                continue;
            }
            if let Some(first) = chronicle_tokens(line).first() {
                t.names.push(first.to_vec());
            }
        }
        t
    }
}
