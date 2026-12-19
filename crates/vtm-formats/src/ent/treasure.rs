//! Treasure tables `game.ntt`: keyword lines, groups, alterations, categories, classes and
//! class items, and the summary.

use super::common::{
    KeywordShape, LineRule, NameIndex, Summary, Unknown, Ws, int_value, is_keyword_data_line,
    member_lines, name_text, real32, tokens,
};
use super::effects::Effects;
use super::templates::TemplateTable;

/// An effect group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: Vec<u8>,
    /// Number of listed effect names.
    pub listed: usize,
    /// The listed names that exist, in order.
    pub effects: Vec<Vec<u8>>,
}

/// The mode of an alteration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Duration,
    Permanent,
    Neither,
}

/// An alteration.
#[derive(Clone, Debug, PartialEq)]
pub struct Alter {
    pub name: Vec<u8>,
    /// The first byte of the mode word after case folding.
    pub mode_letter: u8,
    pub mode: Mode,
    /// Index into [`Treasure::groups`].
    pub group: Option<usize>,
    pub min: f32,
    pub max: f32,
    pub dmin: i32,
    pub dmax: i32,
    pub amin: i32,
    pub amax: i32,
}

/// An item category.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Categ {
    pub name: Vec<u8>,
    pub listed: usize,
    /// The listed template names that exist, in order.
    pub templates: Vec<Vec<u8>>,
}

/// One class item.
#[derive(Clone, Debug, PartialEq)]
pub struct ClassItem {
    /// Index into [`Treasure::categs`].
    pub categ: usize,
    pub chance: f32,
    /// Up to three alterations (index into [`Treasure::alters`]) with their flags.
    pub alters: [(Option<usize>, i32); 3],
    /// Alteration tokens that are neither `-` nor a known alteration.
    pub unknown_alters: usize,
}

/// A treasure class.
#[derive(Clone, Debug, PartialEq)]
pub struct Class {
    pub id: i32,
    pub items: Vec<ClassItem>,
}

/// The treasure tables.
#[derive(Clone, Debug, Default)]
pub struct Treasure {
    pub groups: Vec<Group>,
    pub alters: Vec<Alter>,
    pub categs: Vec<Categ>,
    /// Classes in file order (every valid `CLASS:` line).
    pub classes: Vec<Class>,
    gi: NameIndex,
    ai: NameIndex,
    ci: NameIndex,
    pub data_lines: usize,
    pub max_tokens: usize,
    pub unknown: Vec<Unknown>,
}

impl Treasure {
    pub fn parse(bytes: &[u8], effects: &Effects, templates: &TemplateTable) -> Treasure {
        let mut t = Treasure::default();
        // The class receiving items: index into `classes`, or None (before the first valid class or after an
        // invalid one).
        let mut current: Option<usize> = None;
        for line in member_lines(bytes, LineRule::L1023) {
            if !is_keyword_data_line(&line) {
                continue;
            }
            t.data_lines += 1;
            let tk = tokens(&line, Ws::Ws6);
            t.max_tokens = t.max_tokens.max(tk.len());
            let kw = tk[0].to_ascii_lowercase();
            let n = tk.len();
            match kw.as_slice() {
                b"group:" if n >= 3 => {
                    let name = tk[1];
                    if t.gi.contains(name) {
                        t.dup(name);
                        continue;
                    }
                    let effects = tk[2..]
                        .iter()
                        .filter(|e| effects.contains(e))
                        .map(|e| e.to_vec())
                        .collect();
                    t.gi.insert(name, t.groups.len());
                    t.groups.push(Group {
                        name: name.to_vec(),
                        listed: n - 2,
                        effects,
                    });
                }
                b"alter:" if n == 10 => {
                    let name = tk[1];
                    if t.ai.contains(name) {
                        t.dup(name);
                        continue;
                    }
                    let letter = tk[2][0].to_ascii_lowercase();
                    t.ai.insert(name, t.alters.len());
                    t.alters.push(Alter {
                        name: name.to_vec(),
                        mode_letter: letter,
                        mode: match letter {
                            b'd' => Mode::Duration,
                            b'p' => Mode::Permanent,
                            _ => Mode::Neither,
                        },
                        group: t.gi.get(tk[3]),
                        min: real32(tk[4]),
                        max: real32(tk[5]),
                        dmin: int_value(tk[6]),
                        dmax: int_value(tk[7]),
                        amin: int_value(tk[8]),
                        amax: int_value(tk[9]),
                    });
                }
                b"categ:" if n >= 3 => {
                    let name = tk[1];
                    if t.ci.contains(name) {
                        t.dup(name);
                        continue;
                    }
                    let templates = tk[2..]
                        .iter()
                        .filter(|e| templates.contains(e))
                        .map(|e| e.to_vec())
                        .collect();
                    t.ci.insert(name, t.categs.len());
                    t.categs.push(Categ {
                        name: name.to_vec(),
                        listed: n - 2,
                        templates,
                    });
                }
                b"class:" if n == 2 => {
                    let id = int_value(tk[1]);
                    let used = t.classes.iter().any(|c| c.id == id && !c.items.is_empty());
                    if (1..=255).contains(&id) && !used {
                        current = Some(t.classes.len());
                        t.classes.push(Class {
                            id,
                            items: Vec::new(),
                        });
                    } else {
                        current = None;
                        t.unknown.push(Unknown::new(
                            format!("class: {}", name_text(tk[1])),
                            "class line",
                            "invalid class: item collection stops",
                        ));
                    }
                }
                b"citem:" if n == 9 => {
                    let Some(ci) = current else {
                        t.ignored(&kw, "citem outside a valid class");
                        continue;
                    };
                    let Some(categ) = t.ci.get(tk[1]) else {
                        t.ignored(&kw, "unknown category");
                        continue;
                    };
                    let mut alters = [(None, 0); 3];
                    let mut unknown_alters = 0;
                    for (k, a) in alters.iter_mut().enumerate() {
                        let w = tk[3 + 2 * k];
                        let idx = t.ai.get(w);
                        if idx.is_none() && w != b"-" {
                            unknown_alters += 1;
                        }
                        *a = (idx, int_value(tk[4 + 2 * k]));
                    }
                    t.classes[ci].items.push(ClassItem {
                        categ,
                        chance: real32(tk[2]),
                        alters,
                        unknown_alters,
                    });
                }
                _ => t.ignored(&kw, "unknown keyword or token count"),
            }
        }
        t
    }

    fn dup(&mut self, name: &[u8]) {
        self.unknown.push(Unknown::new(
            name_text(name),
            "duplicate name",
            "record dropped",
        ));
    }

    fn ignored(&mut self, kw: &[u8], why: &str) {
        self.unknown
            .push(Unknown::new(name_text(kw), why, "line ignored"));
    }

    pub fn group(&self, name: &[u8]) -> Option<&Group> {
        self.groups.get(self.gi.get(name)?)
    }

    pub fn alter(&self, name: &[u8]) -> Option<&Alter> {
        self.alters.get(self.ai.get(name)?)
    }

    pub fn categ(&self, name: &[u8]) -> Option<&Categ> {
        self.categs.get(self.ci.get(name)?)
    }

    /// The class of an id (the last valid `CLASS:` line with that id).
    pub fn class(&self, id: i32) -> Option<&Class> {
        self.classes.iter().rev().find(|c| c.id == id)
    }
}

/// The summary of §5: keyword shape over the data lines.
pub fn summary(bytes: &[u8]) -> Summary {
    let mut shape = KeywordShape::new();
    for line in member_lines(bytes, LineRule::L1023) {
        if is_keyword_data_line(&line) {
            shape.line(&tokens(&line, Ws::Ws6));
        }
    }
    shape.finish()
}
