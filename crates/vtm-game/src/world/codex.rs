//! The Codex constants the world and its dump use (`load` §4.2, §4.3; `neutral dump`
//! §1, §5.3): thing types, thing flags, actor flags, item flags, teams and actor stats, read from the `public static
//! final int` fields of the class `Codex` in `Codex.nob`.
//!
//! Every name is kept as declared (upper case). Aliases that the dump never uses (`*_FIRST`, `*_LAST`) are left out.

use vtm_formats::archive::Resources;
use vtm_platform::fs::GameFs;
use vtm_script::host::classfile::{self, ConstValue};

/// One family of constants: `(name, value)` in declaration order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Family {
    pub constants: Vec<(String, i32)>,
}

impl Family {
    /// The first constant with this value.
    pub fn name_of(&self, value: i32) -> Option<&str> {
        self.constants
            .iter()
            .find(|(_, v)| *v == value)
            .map(|(n, _)| n.as_str())
    }

    /// The value of a constant by its full name.
    pub fn value_of(&self, name: &str) -> Option<i32> {
        self.constants
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| *v)
    }

    /// The names of the single-bit constants whose bit is set in `word`, in declaration order; `skip` names are left
    /// out.
    pub fn bit_names(&self, word: u32, skip: &[&str]) -> Vec<String> {
        self.constants
            .iter()
            .filter(|(n, v)| {
                let bit = *v as u32;
                bit != 0 && word & bit == bit && !skip.contains(&n.as_str())
            })
            .map(|(n, _)| n.clone())
            .collect()
    }
}

/// The constant families of the class `Codex`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Codex {
    /// `THING_TYPE_*`.
    pub thing_type: Family,
    /// `THING_FLAG_*`.
    pub thing_flag: Family,
    /// `THING_AF_*`.
    pub actor_flag: Family,
    /// `THING_AF2_*`.
    pub actor_flag2: Family,
    /// `ITEM_FLAG_*`.
    pub item_flag: Family,
    /// `TEAM_*` without the aliases.
    pub team: Family,
    /// `ACTOR_STAT_*`.
    pub actor_stat: Family,
}

/// Why the constants could not be read.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CodexError {
    #[error("Codex.nob/Codex.class not found")]
    Missing,
    #[error("Codex.class: {0}")]
    Class(String),
}

const PREFIXES: [&str; 7] = [
    "THING_TYPE_",
    "THING_FLAG_",
    "THING_AF2_",
    "THING_AF_",
    "ITEM_FLAG_",
    "TEAM_",
    "ACTOR_STAT_",
];

impl Codex {
    /// Builds the families from `(name, value)` pairs in declaration order.
    pub fn from_constants<'a>(consts: impl IntoIterator<Item = (&'a str, i32)>) -> Codex {
        let mut c = Codex::default();
        for (name, value) in consts {
            let Some(prefix) = PREFIXES.iter().find(|p| name.starts_with(**p)) else {
                continue;
            };
            if name.ends_with("_FIRST") || name.ends_with("_LAST") {
                continue;
            }
            let fam = match *prefix {
                "THING_TYPE_" => &mut c.thing_type,
                "THING_FLAG_" => &mut c.thing_flag,
                "THING_AF2_" => &mut c.actor_flag2,
                "THING_AF_" => &mut c.actor_flag,
                "ITEM_FLAG_" => &mut c.item_flag,
                "TEAM_" => &mut c.team,
                _ => &mut c.actor_stat,
            };
            fam.constants.push((name.to_string(), value));
        }
        c
    }

    /// Parses the class file bytes of `Codex`.
    pub fn parse(class: &[u8]) -> Result<Codex, CodexError> {
        let info = classfile::parse(class).map_err(|e| CodexError::Class(e.to_string()))?;
        let pairs: Vec<(String, i32)> = info
            .fields
            .into_iter()
            .filter_map(|f| match f.constant {
                Some(ConstValue::Int(v)) => Some((f.name, v)),
                _ => None,
            })
            .collect();
        Ok(Codex::from_constants(
            pairs.iter().map(|(n, v)| (n.as_str(), *v)),
        ))
    }

    /// Reads `Codex.class` from the archive `Codex.nob` of the mounted resources.
    pub fn load(_fs: &GameFs, res: &Resources) -> Result<Codex, CodexError> {
        for (_, m) in res.all_archives() {
            if !m.file_name.eq_ignore_ascii_case(b"Codex.nob") {
                continue;
            }
            let entries = m.archive.entries();
            if let Some(i) = entries
                .iter()
                .position(|e| e.name.eq_ignore_ascii_case(b"Codex.class"))
            {
                let bytes = m
                    .archive
                    .member_bytes(i)
                    .map_err(|e| CodexError::Class(e.to_string()))?;
                return Codex::parse(&bytes);
            }
        }
        Err(CodexError::Missing)
    }

    /// The dump category of a thing type value: the lower-case suffix of its `THING_TYPE_*` name.
    pub fn category(&self, thing_type: i32) -> Option<String> {
        self.thing_type
            .name_of(thing_type)
            .map(|n| n["THING_TYPE_".len()..].to_ascii_lowercase())
    }

    /// The value of `THING_TYPE_<suffix>` (suffix in upper case).
    pub fn type_value(&self, suffix: &str) -> Option<i32> {
        with_name("THING_TYPE_", suffix, |n| self.thing_type.value_of(n))
    }

    /// The value of `THING_FLAG_<suffix>`.
    pub fn flag(&self, suffix: &str) -> u32 {
        with_name("THING_FLAG_", suffix, |n| self.thing_flag.value_of(n)).unwrap_or(0) as u32
    }

    /// The value of `THING_AF_<suffix>`.
    pub fn actor_flag(&self, suffix: &str) -> u32 {
        with_name("THING_AF_", suffix, |n| self.actor_flag.value_of(n)).unwrap_or(0) as u32
    }

    /// The value of `THING_AF2_<suffix>`.
    pub fn actor_flag2_value(&self, suffix: &str) -> Option<i32> {
        with_name("THING_AF2_", suffix, |n| self.actor_flag2.value_of(n))
    }

    /// The dump team name of a team value: the `TEAM_*` name without the prefix, lower-cased.
    pub fn team_name(&self, team: i32) -> Option<String> {
        self.team
            .name_of(team)
            .map(|n| n["TEAM_".len()..].to_ascii_lowercase())
    }

    /// The value of `TEAM_<suffix>`.
    pub fn team_value(&self, suffix: &str) -> Option<i32> {
        with_name("TEAM_", suffix, |n| self.team.value_of(n))
    }

    /// The stat keyword (lower case) of stat number k.
    pub fn stat_name(&self, k: i32) -> Option<String> {
        self.actor_stat
            .name_of(k)
            .map(|n| n["ACTOR_STAT_".len()..].to_ascii_lowercase())
    }
}

/// Calls `f` with the constant name `prefix` + `suffix`, made on the stack when it is short (performance phase 1c: a
/// lookup made every frame allocates nothing).
fn with_name<R>(prefix: &str, suffix: &str, f: impl FnOnce(&str) -> R) -> R {
    let mut buf = [0u8; 96];
    let n = prefix.len() + suffix.len();
    if n > buf.len() {
        return f(&format!("{prefix}{suffix}"));
    }
    buf[..prefix.len()].copy_from_slice(prefix.as_bytes());
    buf[prefix.len()..n].copy_from_slice(suffix.as_bytes());
    f(std::str::from_utf8(&buf[..n]).expect("two strings joined"))
}
