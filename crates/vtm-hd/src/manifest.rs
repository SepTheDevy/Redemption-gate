//! `manifest.tsv` and `exclude.txt` of an HD folder.
//!
//! The manifest is a tab-separated text file: a first line [`MARKER`] that says vtm-hd wrote it (`clean` deletes
//! only folders that have it), the column line [`COLUMNS`], then one row per key in key order.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use crate::source::normalize_prefix;

/// The manifest's file name in the HD folder.
pub const MANIFEST: &str = "manifest.tsv";
/// The exclusion list's file name in the HD folder.
pub const EXCLUDE: &str = "exclude.txt";
/// The first line of every manifest vtm-hd writes.
pub const MARKER: &str = "# vtm-hd manifest 1";
/// The column line. `sides` are the original's `W×H` (written `WxH`), `crc32` the source member's CRC-32 as eight
/// lower-case hex digits (the form of the archive census).
pub const COLUMNS: &str = "key\tcrc32\tsides\tscale\tupscaler\tmodel\tstatus";

/// The status column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Excluded,
    Failed(String),
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Status::Ok => f.write_str("ok"),
            Status::Excluded => f.write_str("excluded"),
            Status::Failed(r) => write!(f, "failed: {r}"),
        }
    }
}

/// One manifest row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub key: String,
    pub crc32: u32,
    pub width: u32,
    pub height: u32,
    pub scale: u32,
    pub upscaler: String,
    pub model: String,
    pub status: Status,
}

/// A field as written: tabs and line breaks become spaces.
fn field(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

impl Row {
    fn line(&self) -> String {
        format!(
            "{}\t{:08x}\t{}x{}\t{}\t{}\t{}\t{}",
            field(&self.key),
            self.crc32,
            self.width,
            self.height,
            self.scale,
            field(&self.upscaler),
            field(&self.model),
            field(&self.status.to_string())
        )
    }

    fn parse(line: &str) -> Option<Row> {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 7 {
            return None;
        }
        let (w, h) = f[2].split_once('x')?;
        let status = match f[6] {
            "ok" => Status::Ok,
            "excluded" => Status::Excluded,
            s => Status::Failed(s.strip_prefix("failed: ").unwrap_or(s).to_string()),
        };
        Some(Row {
            key: f[0].to_string(),
            crc32: u32::from_str_radix(f[1], 16).ok()?,
            width: w.parse().ok()?,
            height: h.parse().ok()?,
            scale: f[3].parse().ok()?,
            upscaler: f[4].to_string(),
            model: f[5].to_string(),
            status,
        })
    }
}

/// Whether `dir` holds a manifest written by vtm-hd (its first line is [`MARKER`]).
pub fn is_ours(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join(MANIFEST)).is_ok_and(|s| s.lines().next() == Some(MARKER))
}

/// Reads the manifest of `dir`: `Ok(None)` when there is none, an error when it was not written by vtm-hd. Lines
/// that do not parse are dropped (their keys are generated again).
pub fn read(dir: &Path) -> Result<Option<BTreeMap<String, Row>>, String> {
    let path = dir.join(MANIFEST);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("read {}: {e}", path.display())),
    };
    let mut lines = text.lines();
    if lines.next() != Some(MARKER) {
        return Err(format!("{} was not written by vtm-hd", path.display()));
    }
    let rows = lines
        .filter(|l| *l != COLUMNS && !l.is_empty())
        .filter_map(Row::parse)
        .map(|r| (r.key.clone(), r))
        .collect();
    Ok(Some(rows))
}

/// Writes the manifest of `dir` (under a temporary name, then renamed).
pub fn write(dir: &Path, rows: &BTreeMap<String, Row>) -> Result<(), String> {
    let mut s = String::with_capacity(64 * (rows.len() + 2));
    s.push_str(MARKER);
    s.push('\n');
    s.push_str(COLUMNS);
    s.push('\n');
    for r in rows.values() {
        s.push_str(&r.line());
        s.push('\n');
    }
    let path = dir.join(MANIFEST);
    let part = dir.join(format!("{MANIFEST}.part"));
    std::fs::write(&part, s).map_err(|e| format!("write {}: {e}", part.display()))?;
    std::fs::rename(&part, &path).map_err(|e| format!("write {}: {e}", path.display()))
}

/// The prefixes of `exclude.txt`: one key or key prefix per line, compared after the [`normalize_prefix`]
/// folding; a `#` starts a comment that runs to the end of its line; blank lines are ignored.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Excludes(pub Vec<String>);

impl Excludes {
    /// Parses the text of an exclusion list.
    pub fn parse(text: &str) -> Excludes {
        Excludes(
            text.lines()
                .map(|l| l.split('#').next().unwrap_or(""))
                .map(normalize_prefix)
                .filter(|p| !p.is_empty())
                .collect(),
        )
    }

    /// Reads `<dir>/exclude.txt`; an absent file excludes nothing.
    pub fn read(dir: &Path) -> Result<Excludes, String> {
        let path = dir.join(EXCLUDE);
        match std::fs::read_to_string(&path) {
            Ok(t) => Ok(Excludes::parse(&t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Excludes::default()),
            Err(e) => Err(format!("read {}: {e}", path.display())),
        }
    }

    /// Whether a key is excluded (it starts with one of the prefixes).
    pub fn matches(&self, key: &str) -> bool {
        self.0.iter().any(|p| key.starts_with(p.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_round_trip() {
        let r = Row {
            key: "materials/prague/a.tga".into(),
            crc32: 0x0012_abcd,
            width: 64,
            height: 32,
            scale: 4,
            upscaler: "builtin".into(),
            model: "lanczos3".into(),
            status: Status::Failed("bad\tthing".into()),
        };
        let l = r.line();
        assert_eq!(
            l,
            "materials/prague/a.tga\t0012abcd\t64x32\t4\tbuiltin\tlanczos3\tfailed: bad thing"
        );
        let back = Row::parse(&l).unwrap();
        assert_eq!(back.status, Status::Failed("bad thing".into()));
        assert_eq!(back.crc32, r.crc32);
    }

    #[test]
    fn exclusions() {
        let e =
            Excludes::parse("# comment\n\nMaterials\\Prague\\  # the city\n3d/materials/x.tga\n");
        assert_eq!(e.0, vec!["materials/prague/", "3d/materials/x.tga"]);
        assert!(e.matches("materials/prague/a.tga"));
        assert!(e.matches("3d/materials/x.tga"));
        assert!(!e.matches("3d/materials/y.tga"));
    }
}
