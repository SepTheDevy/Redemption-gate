//! Player character files `.npc`: defaults, keyword lines and the summary.

use super::common::{
    KeywordShape, LineRule, SumValue, Summary, Unknown, Ws, int_value, is_keyword_data_line,
    member_lines, name_text, real32, tokens,
};
use super::{Tables, templates::TemplateTable};

/// The 19 stat keywords, in the order of the neutral dump's `stats` object.
pub const STATS: [&str; 19] = [
    "strength",
    "dexterity",
    "stamina",
    "perception",
    "intelligence",
    "wits",
    "blood",
    "mana",
    "humanity",
    "frenzy",
    "faith",
    "generation",
    "charisma",
    "manipulation",
    "appearance",
    "frenzyrating",
    "bloodrating",
    "bloodpool",
    "manapool",
];

/// One stat: minimum, maximum, value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stat {
    pub min: f32,
    pub max: f32,
    pub value: f32,
}

/// Where an item line puts the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Main,
    Belt,
    Equip,
}

/// An item line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemLine {
    pub template: Vec<u8>,
    /// The third word (folded).
    pub slot_word: Vec<u8>,
    pub slot: Option<Slot>,
    /// Whether the template exists. Whether the template is an item, weapon or armour and where it fits belongs to
    /// the world and inventory specs.
    pub template_known: bool,
}

/// A discipline line (whether known or not).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisciplineLine {
    pub name: Vec<u8>,
    pub level: i32,
    pub quick: Option<i32>,
    pub known: bool,
}

/// The values a character file sets.
#[derive(Clone, Debug, PartialEq)]
pub struct Character {
    /// The name, first 31 bytes.
    pub name: Vec<u8>,
    /// The clan (folded) when a `clan` line named a known clan; otherwise what the template gave.
    pub clan: Option<Vec<u8>>,
    /// Money added to the party.
    pub cash_added: i64,
    pub experience: Option<i32>,
    pub total_experience: Option<i32>,
    pub health: Option<f32>,
    pub max_health: Option<f32>,
    /// Index-aligned with [`STATS`].
    pub stats: [Stat; 19],
    /// Known disciplines with level and quick slot, in file order.
    pub disciplines: Vec<DisciplineLine>,
    pub items: Vec<ItemLine>,
}

fn stat_index(word: &[u8]) -> Option<usize> {
    STATS
        .iter()
        .position(|s| s.as_bytes().eq_ignore_ascii_case(word))
}

impl Default for Character {
    fn default() -> Character {
        let mut stats = [Stat {
            min: 0.0,
            max: 100.0,
            value: 20.0,
        }; 19];
        for (i, s) in STATS.iter().enumerate() {
            let st = &mut stats[i];
            match *s {
                "bloodpool" | "manapool" => st.max = 1000.0,
                _ => {}
            }
            st.value = match *s {
                "generation" => 13.0,
                "bloodrating" => 1.0,
                "bloodpool" | "blood" | "manapool" | "mana" => 100.0,
                _ => 20.0,
            };
        }
        Character {
            name: b"Fumpfblumen".to_vec(),
            clan: None,
            cash_added: 0,
            experience: None,
            total_experience: None,
            health: None,
            max_health: None,
            stats,
            disciplines: Vec::new(),
            items: Vec::new(),
        }
    }
}

/// A parsed character file with its line census.
#[derive(Clone, Debug, PartialEq)]
pub struct CharacterFile {
    pub character: Character,
    pub data_lines: usize,
    /// Lines with an unknown keyword or a wrong token count.
    pub lines_ignored: usize,
    pub stat_lines: usize,
    /// Every stat line with a valid token count, in file order: the stat (index into [`STATS`]) and the minimum,
    /// maximum and value as written (the engine applies them by `party` §2.2 rev 5).
    pub stat_line_values: Vec<(usize, Stat)>,
    /// Every `discipline` line with a valid token count, known or not.
    pub discipline_lines: Vec<DisciplineLine>,
    /// Every `item` line with a valid token count.
    pub item_lines: Vec<ItemLine>,
    pub unknown: Vec<Unknown>,
}

impl Character {
    fn set_stat(&mut self, i: usize, min: f32, max: f32, value: f32) {
        let s = &mut self.stats[i];
        s.min = min;
        if s.value < min {
            s.value = min;
        }
        s.max = max;
        if s.value > max {
            s.value = max;
        }
        let mut v = value.max(min).min(max);
        let cap = match STATS[i] {
            "blood" => Some(self.stats[17].value),
            "mana" => Some(self.stats[18].value),
            _ => None,
        };
        if let Some(c) = cap {
            v = v.min(c);
        }
        self.stats[i].value = v;
    }
}

/// Parses a character file against the start-up tables (clans, disciplines, templates).
pub fn parse(bytes: &[u8], tables: &Tables) -> CharacterFile {
    parse_with(
        bytes,
        |c| tables.clans.contains(c),
        |d| tables.disciplines.contains(d),
        &tables.templates,
    )
}

fn parse_with(
    bytes: &[u8],
    clan_known: impl Fn(&[u8]) -> bool,
    discipline_known: impl Fn(&[u8]) -> bool,
    templates: &TemplateTable,
) -> CharacterFile {
    let mut f = CharacterFile {
        character: Character::default(),
        data_lines: 0,
        lines_ignored: 0,
        stat_lines: 0,
        stat_line_values: Vec::new(),
        discipline_lines: Vec::new(),
        item_lines: Vec::new(),
        unknown: Vec::new(),
    };
    let c = &mut f.character;
    for line in member_lines(bytes, LineRule::L1023) {
        if !is_keyword_data_line(&line) {
            continue;
        }
        f.data_lines += 1;
        let t = tokens(&line, Ws::Ws6);
        let kw = t[0].to_ascii_lowercase();
        let n = t.len();
        let ok = match kw.as_slice() {
            b"name" if n == 2 => {
                c.name = t[1][..t[1].len().min(31)].to_vec();
                true
            }
            b"clan" if n == 2 => {
                if clan_known(t[1]) {
                    c.clan = Some(t[1].to_ascii_lowercase());
                }
                true
            }
            b"cash" if n == 2 => {
                c.cash_added += i64::from(int_value(t[1]));
                true
            }
            b"experience" if n == 2 => {
                c.experience = Some(int_value(t[1]));
                true
            }
            b"totalexperience" if n == 2 => {
                c.total_experience = Some(int_value(t[1]));
                true
            }
            b"health" if n == 2 => {
                c.health = Some(real32(t[1]));
                true
            }
            b"maxhealth" if n == 2 => {
                c.max_health = Some(real32(t[1]));
                true
            }
            b"discipline" if n >= 3 => {
                let d = DisciplineLine {
                    name: t[1].to_vec(),
                    level: int_value(t[2]),
                    quick: t.get(3).map(|q| int_value(q)),
                    known: discipline_known(t[1]),
                };
                if d.known {
                    c.disciplines.push(d.clone());
                } else {
                    f.unknown.push(Unknown::new(
                        format!(
                            "discipline {} (unknown discipline: no effect)",
                            name_text(t[1])
                        ),
                        "line",
                        "line ignored",
                    ));
                }
                f.discipline_lines.push(d);
                true
            }
            b"item" if n == 3 => {
                let w = t[2].to_ascii_lowercase();
                let it = ItemLine {
                    template: t[1].to_vec(),
                    slot: match w.as_slice() {
                        b"main" => Some(Slot::Main),
                        b"belt" => Some(Slot::Belt),
                        b"equip" => Some(Slot::Equip),
                        _ => None,
                    },
                    slot_word: w,
                    template_known: templates.contains(t[1]),
                };
                if it.template_known {
                    c.items.push(it.clone());
                }
                f.item_lines.push(it);
                true
            }
            w => match stat_index(w) {
                Some(i) if n == 4 => {
                    let (min, max, value) = (real32(t[1]), real32(t[2]), real32(t[3]));
                    c.set_stat(i, min, max, value);
                    f.stat_lines += 1;
                    f.stat_line_values.push((i, Stat { min, max, value }));
                    true
                }
                _ => false,
            },
        };
        if !ok {
            f.lines_ignored += 1;
            f.unknown.push(Unknown::new(
                name_text(t[0]),
                "keyword",
                "line ignored (unknown keyword or token count)",
            ));
        }
    }
    f
}

/// The summary of §7: keyword shape plus `name`.
pub fn summary(bytes: &[u8]) -> Summary {
    let mut shape = KeywordShape::new();
    let mut name = SumValue::Null;
    for line in member_lines(bytes, LineRule::L1023) {
        if !is_keyword_data_line(&line) {
            continue;
        }
        let t = tokens(&line, Ws::Ws6);
        if t.len() == 2 && t[0].eq_ignore_ascii_case(b"name") {
            name = SumValue::Str(name_text(t[1]));
        }
        shape.line(&t);
    }
    let mut s = shape.finish();
    s.put("name", name);
    s
}
