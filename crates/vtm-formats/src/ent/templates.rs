//! Thing template files `.not`: the binary layout, the one name table of all loaded
//! files, and the summary.

use std::collections::BTreeSet;

use super::common::{LhField, LineHash, NameIndex, SumValue, Summary, name_text};

/// The fixed start-up files, in reading order.
pub const STARTUP_FILES: [&[u8]; 4] = [b"global", b"darkAges", b"modernDay", b"multiplayer"];

/// One modifier record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Modifier {
    pub id: u32,
    pub payload: [u8; 32],
}

impl Modifier {
    /// The payload read as a name: the bytes before the first NUL.
    pub fn name(&self) -> &[u8] {
        let n = self.payload.iter().position(|&b| b == 0).unwrap_or(32);
        &self.payload[..n]
    }
}

/// One template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    /// The name: the bytes of the Name32 field before the first NUL.
    pub name: Vec<u8>,
    pub block_offset: u32,
    pub modifiers: Vec<Modifier>,
    /// The editor note (never read by the game): its length L and whether it ends with a NUL; `None` when the block
    /// ends before the note (implementation-defined, never shipped).
    pub note: Option<(u32, bool)>,
    /// The end of the block (after the note when it is present, else after the modifier records).
    pub block_end: u64,
}

/// A template file as read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateFile {
    pub magic: [u8; 4],
    pub version: u32,
    pub templates: Vec<Template>,
    pub file_len: u64,
}

/// Why a template file is not loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotError {
    /// The file ends inside the header or the entry table.
    Truncated,
    /// Version ≠ 1.
    Version(u32),
    /// N = 0.
    NoTemplates,
    /// A block offset outside the file or a block that ends before its records (implementation-defined: the file is
    /// not loaded).
    BadBlock(usize),
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Parses a template file.
pub fn parse(b: &[u8]) -> Result<TemplateFile, NotError> {
    if b.len() < 12 {
        return Err(NotError::Truncated);
    }
    let magic = [b[0], b[1], b[2], b[3]];
    let version = u32_at(b, 4).ok_or(NotError::Truncated)?;
    if version != 1 {
        return Err(NotError::Version(version));
    }
    let n = u32_at(b, 8).ok_or(NotError::Truncated)? as usize;
    if n == 0 {
        return Err(NotError::NoTemplates);
    }
    let table_end = n
        .checked_mul(36)
        .and_then(|t| t.checked_add(12))
        .ok_or(NotError::Truncated)?;
    if b.len() < table_end {
        return Err(NotError::Truncated);
    }
    let mut templates = Vec::with_capacity(n);
    for i in 0..n {
        let e = 12 + i * 36;
        let raw = &b[e..e + 32];
        let name_len = raw.iter().position(|&c| c == 0).unwrap_or(32);
        let offset = u32_at(b, e + 32).ok_or(NotError::Truncated)?;
        let at = offset as usize;
        let m = u32_at(b, at).ok_or(NotError::BadBlock(i))? as usize;
        let rec_end = m
            .checked_mul(36)
            .and_then(|r| r.checked_add(at + 4))
            .filter(|&end| end <= b.len())
            .ok_or(NotError::BadBlock(i))?;
        let modifiers = (0..m)
            .map(|k| {
                let r = at + 4 + k * 36;
                let mut payload = [0u8; 32];
                payload.copy_from_slice(&b[r + 4..r + 36]);
                Modifier {
                    id: u32_at(b, r).unwrap_or(0),
                    payload,
                }
            })
            .collect();
        let (note, block_end) = match u32_at(b, rec_end) {
            Some(l) if rec_end + 4 + l as usize <= b.len() => {
                let end = rec_end + 4 + l as usize;
                let nul = l > 0 && b[end - 1] == 0;
                (Some((l, nul)), end as u64)
            }
            _ => (None, rec_end as u64),
        };
        templates.push(Template {
            name: raw[..name_len].to_vec(),
            block_offset: offset,
            modifiers,
            note,
            block_end,
        });
    }
    Ok(TemplateFile {
        magic,
        version,
        templates,
        file_len: b.len() as u64,
    })
}

impl TemplateFile {
    /// The number of modifier records over all templates.
    pub fn modifier_count(&self) -> usize {
        self.templates.iter().map(|t| t.modifiers.len()).sum()
    }

    /// The distinct modifier ids, ascending.
    pub fn modifier_ids(&self) -> BTreeSet<u32> {
        self.templates
            .iter()
            .flat_map(|t| t.modifiers.iter().map(|m| m.id))
            .collect()
    }

    /// Entries whose name equals that of an earlier entry of the same file.
    pub fn duplicates(&self) -> usize {
        let mut seen = NameIndex::new();
        self.templates
            .iter()
            .enumerate()
            .filter(|(i, t)| !seen.insert(&t.name, *i))
            .count()
    }

    /// The end of the last block (the largest block end).
    pub fn referenced_end(&self) -> u64 {
        self.templates
            .iter()
            .map(|t| t.block_end)
            .max()
            .unwrap_or(0)
    }

    /// The summary of §7.
    pub fn summary(&self) -> Summary {
        let mut s = Summary::ok();
        s.int("templates", self.templates.len());
        s.int("modifiers", self.modifier_count());
        let mut lh = LineHash::new();
        for t in &self.templates {
            let name = name_text(&t.name);
            let mut f = vec![LhField::Str(&name), LhField::Int(t.modifiers.len() as i64)];
            f.extend(t.modifiers.iter().map(|m| LhField::Int(i64::from(m.id))));
            lh.item(&f);
        }
        s.put("names_sha256", SumValue::Str(lh.finish()));
        s.put(
            "modifier_ids",
            SumValue::Ints(self.modifier_ids().into_iter().map(i64::from).collect()),
        );
        s.int("duplicates", self.duplicates());
        s
    }
}

/// The summary of a template file's bytes.
pub fn summary(bytes: &[u8]) -> Summary {
    parse(bytes).map_or_else(|_| Summary::rejected(), |f| f.summary())
}

/// The one name table of all loaded template files: the first template of a name stays.
#[derive(Clone, Debug, Default)]
pub struct TemplateTable {
    /// The loaded files with the name they were requested by (after the default extension), in load order.
    pub files: Vec<(Vec<u8>, TemplateFile)>,
    index: NameIndex,
    /// (file, template) of each name in the table.
    entries: Vec<(usize, usize)>,
}

impl TemplateTable {
    pub fn new() -> TemplateTable {
        TemplateTable::default()
    }

    /// Whether a file of this requested name (compared without regard to case) was loaded already.
    pub fn has_file(&self, requested: &[u8]) -> bool {
        self.files
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case(requested))
    }

    /// Adds a loaded file; its names enter the table unless already present. Returns the number of its names that
    /// were already in the table from earlier files.
    pub fn add_file(&mut self, requested: &[u8], file: TemplateFile) -> usize {
        let fi = self.files.len();
        let mut earlier = 0;
        for (ti, t) in file.templates.iter().enumerate() {
            let slot = self.entries.len();
            if self.index.insert(&t.name, slot) {
                self.entries.push((fi, ti));
            } else if self
                .index
                .get(&t.name)
                .is_some_and(|s| self.entries[s].0 != fi)
            {
                earlier += 1;
            }
        }
        self.files.push((requested.to_vec(), file));
        earlier
    }

    /// The template of a name.
    pub fn get(&self, name: &[u8]) -> Option<&Template> {
        let (f, t) = *self.entries.get(self.index.get(name)?)?;
        self.files.get(f)?.1.templates.get(t)
    }

    pub fn contains(&self, name: &[u8]) -> bool {
        self.index.contains(name)
    }

    /// The number of distinct names.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
