//! The discipline tables `game.ndg` (groups) and `game.ndd` (disciplines): scanned tables
//! and their summaries.

use super::Assets;
use super::common::{
    FieldType as F, LineRule, NameIndex, NamedShape, Summary, Ws, int_value, is_scanned_data_line,
    member_lines, real32, scan_fields, tokens,
};
use crate::archive::ext::strip;

pub const GROUPS_FILE: &[u8] = b"game.ndg";
pub const DISCIPLINES_FILE: &[u8] = b"game.ndd";

/// At most this many groups are kept.
pub const MAX_GROUPS: usize = 31;

const GROUP_FIELDS: [F; 4] = [F::Str, F::Str, F::Unsigned, F::Hex];

const DISC_FIELDS: [F; 28] = [
    F::Str,
    F::Str,
    F::Str,
    F::Str,
    F::Str,
    F::Hex,
    F::Unsigned,
    F::Real,
    F::Real,
    F::Real,
    F::Unsigned,
    F::Unsigned,
    F::Unsigned,
    F::Unsigned,
    F::Unsigned,
    F::Unsigned,
    F::Unsigned,
    F::Unsigned,
    F::Unsigned,
    F::Unsigned,
    F::Unsigned,
    F::Unsigned,
    F::Str,
    F::Str,
    F::Str,
    F::Str,
    F::Str,
    F::Str,
];

/// A discipline group; every string is folded (the whole line is folded).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: Vec<u8>,
    pub tab_icon: Vec<u8>,
    pub xp_cost: u32,
    pub flags: u32,
}

/// A group line with all fields, before the tab-image rule (for the census).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupLine {
    pub group: Group,
    pub icon_found: bool,
}

/// The group table.
#[derive(Clone, Debug, Default)]
pub struct Groups {
    /// Kept groups, in file order (the tab order).
    pub groups: Vec<Group>,
    index: NameIndex,
    pub data_lines: usize,
    /// Every line with all four fields, kept or not.
    pub lines: Vec<GroupLine>,
}

impl Groups {
    pub fn parse(bytes: &[u8], assets: &dyn Assets) -> Groups {
        let mut t = Groups::default();
        for line in member_lines(bytes, LineRule::L510) {
            if !is_scanned_data_line(&line) {
                continue;
            }
            t.data_lines += 1;
            let line = line.to_ascii_lowercase();
            let Some(v) = scan_fields(&line, &GROUP_FIELDS) else {
                continue;
            };
            let group = Group {
                name: v[0].str().to_vec(),
                tab_icon: v[1].str().to_vec(),
                xp_cost: v[2].u32(),
                flags: v[3].u32(),
            };
            let icon_found = assets.ui_image(&group.tab_icon);
            t.lines.push(GroupLine {
                group: group.clone(),
                icon_found,
            });
            if !icon_found || t.groups.len() >= MAX_GROUPS {
                continue;
            }
            // A repeated name is implementation-defined; a lookup finds the first.
            t.index.insert(&group.name, t.groups.len());
            t.groups.push(group);
        }
        t
    }

    pub fn get(&self, name: &[u8]) -> Option<&Group> {
        self.groups.get(self.index.get(name)?)
    }

    pub fn contains(&self, name: &[u8]) -> bool {
        self.index.contains(name)
    }
}

/// A stat requirement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Requirement {
    pub stat: i32,
    pub value: f32,
}

/// A discipline record.
#[derive(Clone, Debug, PartialEq)]
pub struct Discipline {
    /// The name as written (the key, compared folded).
    pub name: Vec<u8>,
    pub group: Vec<u8>,
    pub icon: Vec<u8>,
    /// The Java class (case kept).
    pub script: Vec<u8>,
    /// The casting sound, `None` for `-`.
    pub sound: Option<Vec<u8>>,
    pub flags: u32,
    pub ai_type: u32,
    pub min_dist: f32,
    pub max_dist: f32,
    pub f_data: f32,
    pub cast: u32,
    pub xp_cost: u32,
    pub blood_cost: [u32; 5],
    pub recast_ms: [u32; 5],
    /// The requirements of the pairs that are not unused, in field order.
    pub requirements: Vec<Requirement>,
}

/// A discipline line with all 28 fields and the resource checks (for the census).
#[derive(Clone, Debug, PartialEq)]
pub struct DisciplineLine {
    pub discipline: Discipline,
    pub group_found: bool,
    pub icon_found: bool,
    pub icon_l_found: bool,
    /// True when the sound is `-` or found.
    pub sound_found: bool,
    pub duplicate: bool,
}

impl DisciplineLine {
    /// Whether the record is kept.
    pub fn kept(&self) -> bool {
        !self.duplicate && self.icon_found && self.group_found
    }
}

/// The discipline table.
#[derive(Clone, Debug, Default)]
pub struct Disciplines {
    pub disciplines: Vec<Discipline>,
    index: NameIndex,
    pub data_lines: usize,
    pub lines: Vec<DisciplineLine>,
}

/// The `_L` image of an icon: `<icon without extension>_L`.
pub fn large_icon(icon: &[u8]) -> Vec<u8> {
    let mut n = strip(icon);
    n.extend_from_slice(b"_L");
    n
}

impl Disciplines {
    pub fn parse(bytes: &[u8], groups: &Groups, assets: &dyn Assets) -> Disciplines {
        let mut t = Disciplines::default();
        for line in member_lines(bytes, LineRule::L510) {
            if !is_scanned_data_line(&line) {
                continue;
            }
            t.data_lines += 1;
            let Some(v) = scan_fields(&line, &DISC_FIELDS) else {
                continue;
            };
            let mut requirements = Vec::new();
            for k in 0..3 {
                let cs = v[22 + 2 * k].str();
                if cs.first() == Some(&b'-') {
                    continue;
                }
                let stat = int_value(cs);
                if !(0..19).contains(&stat) {
                    continue;
                }
                requirements.push(Requirement {
                    stat,
                    value: real32(v[23 + 2 * k].str()),
                });
            }
            let mut blood_cost = [0u32; 5];
            let mut recast_ms = [0u32; 5];
            for k in 0..5 {
                blood_cost[k] = v[12 + k].u32();
                recast_ms[k] = v[17 + k].u32();
            }
            let sound = v[4].str();
            let d = Discipline {
                name: v[0].str().to_vec(),
                group: v[1].str().to_vec(),
                icon: v[2].str().to_vec(),
                script: v[3].str().to_vec(),
                sound: (sound != b"-").then(|| sound.to_vec()),
                flags: v[5].u32(),
                ai_type: v[6].u32(),
                min_dist: v[7].f32(),
                max_dist: v[8].f32(),
                f_data: v[9].f32(),
                cast: v[10].u32(),
                xp_cost: v[11].u32(),
                blood_cost,
                recast_ms,
                requirements,
            };
            let dl = DisciplineLine {
                group_found: groups.contains(&d.group),
                icon_found: assets.ui_image(&d.icon),
                icon_l_found: assets.ui_image(&large_icon(&d.icon)),
                sound_found: d.sound.as_deref().is_none_or(|s| assets.sound(s)),
                duplicate: t.index.contains(&d.name),
                discipline: d,
            };
            if dl.kept() {
                t.index.insert(&dl.discipline.name, t.disciplines.len());
                t.disciplines.push(dl.discipline.clone());
            }
            t.lines.push(dl);
        }
        t
    }

    pub fn get(&self, name: &[u8]) -> Option<&Discipline> {
        self.disciplines.get(self.index.get(name)?)
    }

    pub fn contains(&self, name: &[u8]) -> bool {
        self.index.contains(name)
    }
}

fn named_summary(bytes: &[u8], fields: &[F], fold_line: bool, with_names: bool) -> Summary {
    let mut shape = NamedShape::new();
    for line in member_lines(bytes, LineRule::L510) {
        if !is_scanned_data_line(&line) {
            continue;
        }
        shape.line(&tokens(&line, Ws::Ws6));
        let line = if fold_line {
            line.to_ascii_lowercase()
        } else {
            line
        };
        if let Some(v) = scan_fields(&line, fields) {
            shape.record(v[0].str());
        }
    }
    shape.finish(with_names)
}

/// The `ndg` summary: named shape with `names`.
pub fn groups_summary(bytes: &[u8]) -> Summary {
    named_summary(bytes, &GROUP_FIELDS, true, true)
}

/// The `ndd` summary: named shape.
pub fn disciplines_summary(bytes: &[u8]) -> Summary {
    named_summary(bytes, &DISC_FIELDS, false, false)
}
