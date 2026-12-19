//! The clan table `game.ncd`: a scanned table of 29 fields read from case-folded lines and
//! its summary.

use super::Assets;
use super::common::{
    FieldType as F, LineRule, NameIndex, NamedShape, Summary, Ws, is_scanned_data_line,
    member_lines, scan_fields, tokens,
};
use super::disciplines::Groups;
use super::templates::TemplateTable;

pub const FILE: &[u8] = b"game.ncd";

/// The clans the game knows by name; any other clan is a custom clan.
pub const PREDEFINED: [&str; 15] = [
    "brujah",
    "cappadocian",
    "gangrel",
    "nosferatu",
    "toreador",
    "assamite",
    "giovanni",
    "lasombra",
    "malkavian",
    "ravnos",
    "setite",
    "tremere",
    "tzimisce",
    "ventrue",
    "caitiff",
];

fn fields() -> [F; 29] {
    let mut f = [F::Real; 29];
    f[..4].copy_from_slice(&[F::Str; 4]);
    f[4..7].copy_from_slice(&[F::Hex; 3]);
    f[7..10].copy_from_slice(&[F::Str; 3]);
    f
}

/// A clan record; every string is folded.
#[derive(Clone, Debug, PartialEq)]
pub struct Clan {
    pub name: Vec<u8>,
    /// `None` for `none`.
    pub icon: Option<Vec<u8>>,
    pub beckon: Option<Vec<u8>>,
    pub shape: Option<Vec<u8>>,
    pub flags: u32,
    pub advantages: u32,
    pub weaknesses: u32,
    /// The three group fields, `None` for `none`.
    pub groups: [Option<Vec<u8>>; 3],
    pub stats: [f32; 19],
    /// Resolution checks: icon image found, beckon and shape templates found (true when `none`), and the number of
    /// non-`none` groups that exist.
    pub icon_found: bool,
    pub beckon_found: bool,
    pub shape_found: bool,
    pub groups_found: usize,
}

impl Clan {
    /// Whether the game knows the clan by name.
    pub fn is_predefined(&self) -> bool {
        PREDEFINED
            .iter()
            .any(|p| p.as_bytes() == self.name.as_slice())
    }
}

/// The clan table.
#[derive(Clone, Debug, Default)]
pub struct Clans {
    pub clans: Vec<Clan>,
    index: NameIndex,
    pub data_lines: usize,
    /// Records with all 29 fields, duplicates included.
    pub records: usize,
}

fn none_or(v: &[u8]) -> Option<Vec<u8>> {
    if v == b"none" { None } else { Some(v.to_vec()) }
}

impl Clans {
    pub fn parse(
        bytes: &[u8],
        templates: &TemplateTable,
        groups: &Groups,
        assets: &dyn Assets,
    ) -> Clans {
        let f = fields();
        let mut t = Clans::default();
        for line in member_lines(bytes, LineRule::L510) {
            if !is_scanned_data_line(&line) {
                continue;
            }
            t.data_lines += 1;
            let line = line.to_ascii_lowercase();
            let Some(v) = scan_fields(&line, &f) else {
                continue;
            };
            t.records += 1;
            let name = v[0].str().to_vec();
            if t.index.contains(&name) {
                continue;
            }
            let icon = none_or(v[1].str());
            let beckon = none_or(v[2].str());
            let shape = none_or(v[3].str());
            let gs = [
                none_or(v[7].str()),
                none_or(v[8].str()),
                none_or(v[9].str()),
            ];
            let mut stats = [0f32; 19];
            for (k, s) in stats.iter_mut().enumerate() {
                *s = v[10 + k].f32();
            }
            let clan = Clan {
                icon_found: icon.as_deref().is_none_or(|i| assets.ui_image(i)),
                beckon_found: beckon.as_deref().is_none_or(|b| templates.contains(b)),
                shape_found: shape.as_deref().is_none_or(|s| templates.contains(s)),
                groups_found: gs.iter().flatten().filter(|g| groups.contains(g)).count(),
                name,
                icon,
                beckon,
                shape,
                flags: v[4].u32(),
                advantages: v[5].u32(),
                weaknesses: v[6].u32(),
                groups: gs,
                stats,
            };
            t.index.insert(&clan.name, t.clans.len());
            t.clans.push(clan);
        }
        t
    }

    pub fn get(&self, name: &[u8]) -> Option<&Clan> {
        self.clans.get(self.index.get(name)?)
    }

    pub fn contains(&self, name: &[u8]) -> bool {
        self.index.contains(name)
    }
}

/// The summary of §5: named shape with `names`.
pub fn summary(bytes: &[u8]) -> Summary {
    let f = fields();
    let mut shape = NamedShape::new();
    for line in member_lines(bytes, LineRule::L510) {
        if !is_scanned_data_line(&line) {
            continue;
        }
        shape.line(&tokens(&line, Ws::Ws6));
        if let Some(v) = scan_fields(&line.to_ascii_lowercase(), &f) {
            shape.record(v[0].str());
        }
    }
    shape.finish(true)
}
