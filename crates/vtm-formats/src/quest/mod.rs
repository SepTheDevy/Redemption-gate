//! Quest files `.nqd`: one journal quest with its texts (string-table keys), icon,
//! experience value, initial flags and optional items.
//!
//! [`QuestFile::parse`] reads the line pieces (510-byte pieces, split). [`Quests`] holds the quests that exist, with
//! the request rule of §2 (name = the requested name, case-folded and cut to 31 bytes; at most 64 quests).
//!
//! Implementation-defined points: the last `QUEST` record defines the quest
//! and `QITEM` records after it fill its items from the first one; a `QITEM` record always advances to the next item
//! (the MAY of §4.2); a file without a `QUEST` record gives a quest with no texts, no icon, value 0 and no items.

use crate::story_text::{DataLines, NAME_MAX, cut, eq31, is_c_space, key31, space_tokens};

pub use crate::story_text::{Overflow, PIECE_510 as PIECE};

/// Quests that exist at a time.
pub const MAX_QUESTS: usize = 64;

/// The seven fields of a `QUEST` or `QITEM` record; words case-folded, stored with 31 bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fields {
    /// `QUEST`: ITEMS; `QITEM`: STEPS.
    pub count: i32,
    pub flags: i32,
    /// `QUEST`: SHORT_KEY; `QITEM`: NAME_KEY.
    pub key1: Vec<u8>,
    /// `QUEST`: LONG_KEY; `QITEM`: DESC_KEY.
    pub key2: Vec<u8>,
    pub icon: Vec<u8>,
    pub value: u32,
}

/// A quest item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// At least 1.
    pub steps: i32,
    pub flags: i32,
    pub name_key: Vec<u8>,
    pub desc_key: Vec<u8>,
    /// The item's own ICON value (kept with the item; the picture shown is the quest's icon).
    pub icon: Vec<u8>,
    pub value: u32,
}

/// A quest file after reading.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuestFile {
    /// The last accepted `QUEST` record.
    pub quest: Option<Fields>,
    /// The filled items.
    pub items: Vec<Item>,
    /// Data lines whose first token is `qitem` (summary `items`).
    pub qitem_lines: usize,
    pub data: DataLines,
}

/// Reads the seven fields (word, integer, integer, word, word, word, unsigned) from a folded data line.
fn scan(line: &[u8]) -> Option<(Vec<u8>, Fields)> {
    let mut p = 0;
    let skip = |p: &mut usize| {
        while *p < line.len() && is_c_space(line[*p]) {
            *p += 1;
        }
    };
    let word = |p: &mut usize| -> Option<Vec<u8>> {
        skip(p);
        let s = *p;
        while *p < line.len() && !is_c_space(line[*p]) {
            *p += 1;
        }
        (*p > s).then(|| cut(&line[s..*p], NAME_MAX).to_vec())
    };
    // An optional sign followed by at least one digit; ends at the first non-digit.
    let int = |p: &mut usize| -> Option<i64> {
        skip(p);
        let mut i = *p;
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
        let d = i;
        let mut v: i64 = 0;
        while i < line.len() && line[i].is_ascii_digit() {
            v = v.wrapping_mul(10).wrapping_add(i64::from(line[i] - b'0'));
            i += 1;
        }
        if i == d {
            return None;
        }
        *p = i;
        Some(if neg { v.wrapping_neg() } else { v })
    };
    let kw = word(&mut p)?;
    let count = int(&mut p)? as i32;
    let flags = int(&mut p)? as i32;
    let key1 = word(&mut p)?;
    let key2 = word(&mut p)?;
    let icon = word(&mut p)?;
    let value = int(&mut p)? as u32;
    Some((
        kw,
        Fields {
            count,
            flags,
            key1,
            key2,
            icon,
            value,
        },
    ))
}

impl QuestFile {
    pub fn parse<L: AsRef<[u8]>>(lines: &[L]) -> QuestFile {
        let mut q = QuestFile::default();
        for line in lines {
            let line = line.as_ref();
            match line.first() {
                None | Some(b';' | b'#' | b' ' | b'\t' | b'\r' | b'\n') => continue,
                _ if line.starts_with(b"//") => continue,
                _ => {}
            }
            let folded = line.to_ascii_lowercase();
            let toks = space_tokens(&folded);
            q.data.push(&toks);
            if toks.first() == Some(&&b"qitem"[..]) {
                q.qitem_lines += 1;
            }
            let Some((kw, f)) = scan(&folded) else {
                continue;
            };
            match kw.as_slice() {
                b"quest" => {
                    q.quest = Some(f);
                    q.items.clear();
                }
                b"qitem" => {
                    let Some(quest) = &q.quest else { continue };
                    if (q.items.len() as i64) < i64::from(quest.count) {
                        q.items.push(Item {
                            steps: f.count.max(1),
                            flags: f.flags,
                            name_key: f.key1,
                            desc_key: f.key2,
                            icon: f.icon,
                            value: f.value,
                        });
                    }
                }
                _ => {}
            }
        }
        q
    }
}

/// A quest that exists: its name (the requested name, case-folded, 31 bytes) and its file content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quest {
    pub name: Vec<u8>,
    pub file: QuestFile,
}

/// The quests that exist.
#[derive(Clone, Debug, Default)]
pub struct Quests {
    list: Vec<Quest>,
}

impl Quests {
    pub fn new() -> Quests {
        Quests::default()
    }

    pub fn get(&self, name: &[u8]) -> Option<&Quest> {
        self.list.iter().find(|q| eq31(&q.name, name))
    }

    /// Creates the quest `name`: an existing quest of that name is used without reading; otherwise, while fewer
    /// than 64 quests exist, `read` is called with the name (the caller finds it with the quest request family,
    /// which appends `nqd`) and returns the line pieces, or `None` when the file is not found (no quest is created).
    pub fn request(
        &mut self,
        name: &[u8],
        read: impl FnOnce(&[u8]) -> Option<Vec<Vec<u8>>>,
    ) -> Option<&Quest> {
        if let Some(i) = self.list.iter().position(|q| eq31(&q.name, name)) {
            return self.list.get(i);
        }
        if self.list.len() >= MAX_QUESTS {
            return None;
        }
        let lines = read(name)?;
        self.list.push(Quest {
            name: key31(name),
            file: QuestFile::parse(&lines),
        });
        self.list.last()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}
