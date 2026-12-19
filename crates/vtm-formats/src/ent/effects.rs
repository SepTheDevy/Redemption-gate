//! The effect table `effects.ned`: a scanned table of 17 fields and its summary.

use super::Assets;
use super::common::{
    FieldType as F, LineRule, NameIndex, NamedShape, Summary, Ws, is_scanned_data_line,
    member_lines, scan_fields, tokens,
};

/// The fixed file name.
pub const FILE: &[u8] = b"effects.ned";

const FIELDS: [F; 17] = [
    F::Str,
    F::Str,
    F::Unsigned,
    F::Str,
    F::Unsigned,
    F::Unsigned,
    F::Unsigned,
    F::Hex,
    F::Unsigned,
    F::Real,
    F::Real,
    F::Real,
    F::Real,
    F::Real,
    F::Real,
    F::Real,
    F::Real,
];

/// One effect record.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    /// The name as written (the key, compared folded).
    pub name: Vec<u8>,
    /// The icon, `None` for `none`.
    pub icon: Option<Vec<u8>>,
    /// Whether the icon image was found (true when there is no icon to load).
    pub icon_found: bool,
    /// The icon row, a value of 2 or more stored as 0.
    pub row: u32,
    /// The script, `None` for `none`.
    pub script: Option<Vec<u8>>,
    pub effect_type: u32,
    pub subtype: u32,
    pub compose: u32,
    pub flags: u32,
    pub tick: u32,
    pub pc: f32,
    pub dc: f32,
    /// The preset values v1..v6 (fields 12–17): the effect value for the start levels 0..5 (`effects` §2,
    /// rev 2: level L uses v(L+1)).
    pub values: [f32; 6],
}

/// The highest start level that has its own preset value.
pub const MAX_LEVEL: u32 = 5;

impl Effect {
    /// The preset value of a start by level L: v(L+1) for L in 0..5
    /// (L = 0 → v1, …, L = 5 → v6); a level above 5 is used as 5.
    pub fn value_at_level(&self, level: u32) -> f32 {
        self.values[level.min(MAX_LEVEL) as usize]
    }
}

/// Why a record with all fields is dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropReason {
    SubtypeOutOfRange,
    Duplicate,
}

/// The effect table.
#[derive(Clone, Debug, Default)]
pub struct Effects {
    pub effects: Vec<Effect>,
    index: NameIndex,
    /// Data lines.
    pub data_lines: usize,
    /// Data lines with all 17 fields (the summary's records), accepted or not.
    pub records: usize,
    /// Records dropped by the validity rules, with the reason.
    pub dropped: Vec<(Vec<u8>, DropReason)>,
}

fn none_or(v: &[u8]) -> Option<Vec<u8>> {
    if v.eq_ignore_ascii_case(b"none") {
        None
    } else {
        Some(v.to_vec())
    }
}

impl Effects {
    /// Reads the table from the member's bytes.
    pub fn parse(bytes: &[u8], assets: &dyn Assets) -> Effects {
        let mut t = Effects::default();
        for line in member_lines(bytes, LineRule::L510) {
            if !is_scanned_data_line(&line) {
                continue;
            }
            t.data_lines += 1;
            let Some(v) = scan_fields(&line, &FIELDS) else {
                continue;
            };
            t.records += 1;
            let name = v[0].str().to_vec();
            let (ty, sub) = (v[4].u32(), v[5].u32());
            if ((1..=3).contains(&ty) && sub >= 19) || ((4..=8).contains(&ty) && sub >= 10) {
                t.dropped.push((name, DropReason::SubtypeOutOfRange));
                continue;
            }
            if t.index.contains(&name) {
                t.dropped.push((name, DropReason::Duplicate));
                continue;
            }
            let icon = none_or(v[1].str());
            let icon_found = icon.as_deref().is_none_or(|i| assets.ui_image(i));
            let row = v[2].u32();
            let mut values = [0f32; 6];
            for (k, x) in values.iter_mut().enumerate() {
                *x = v[11 + k].f32();
            }
            t.index.insert(&name, t.effects.len());
            t.effects.push(Effect {
                name,
                icon,
                icon_found,
                row: if row >= 2 { 0 } else { row },
                script: none_or(v[3].str()),
                effect_type: ty,
                subtype: sub,
                compose: v[6].u32(),
                flags: v[7].u32(),
                tick: v[8].u32(),
                pc: v[9].f32(),
                dc: v[10].f32(),
                values,
            });
        }
        t
    }

    /// The effect of a name (ent_common §5).
    pub fn get(&self, name: &[u8]) -> Option<&Effect> {
        self.effects.get(self.index.get(name)?)
    }

    pub fn contains(&self, name: &[u8]) -> bool {
        self.index.contains(name)
    }
}

/// The summary of §5: named shape over the records with all 17 fields.
pub fn summary(bytes: &[u8]) -> Summary {
    let mut shape = NamedShape::new();
    for line in member_lines(bytes, LineRule::L510) {
        if !is_scanned_data_line(&line) {
            continue;
        }
        shape.line(&tokens(&line, Ws::Ws6));
        if let Some(v) = scan_fields(&line, &FIELDS) {
            shape.record(v[0].str());
        }
    }
    shape.finish(false)
}
