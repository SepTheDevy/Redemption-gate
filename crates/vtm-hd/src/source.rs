//! The texture members of an install and their keys and HD file names.

use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};

use vtm_formats::archive::Archive;

/// The archives and the member folders whose TGA members are replaced, compared without regard to case.
pub const SCOPES: [(&str, &str); 2] = [
    ("Resource.nob", "3d/materials/"),
    ("LMaterials.nob", "materials/"),
];

/// The extension of the members in scope (TGA members only), compared on the lower-cased key.
pub const TGA_EXTENSION: &str = ".tga";

/// One texture member: its key and where it is stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub key: String,
    /// Index into [`Source::archives`].
    pub archive: usize,
    /// Central-directory index in that archive.
    pub index: usize,
}

/// The opened archives of an install and their texture members, sorted by key.
pub struct Source {
    pub archives: Vec<Archive>,
    pub members: Vec<Member>,
}

impl Source {
    /// Opens the archives of `install` (file names compared without regard to case) and lists the members in scope.
    /// For a key stored more than once the first stored member counts (the lookup rule of `archive lookup` §3);
    /// members not stored uncompressed are skipped as the lookup skips them.
    pub fn open(install: &Path) -> Result<Source, String> {
        let mut archives = Vec::new();
        let mut members = BTreeMap::new();
        for (file, scope) in SCOPES {
            let path = find_file_ci(install, file)
                .ok_or_else(|| format!("{file} not found in {}", install.display()))?;
            let f = File::open(&path).map_err(|e| format!("open {}: {e}", path.display()))?;
            let a = Archive::from_file(f)
                .map_err(|_| format!("{} is not an archive", path.display()))?;
            let ai = archives.len();
            for (i, e) in a.entries().iter().enumerate() {
                if e.is_dir() || e.method != 0 {
                    continue;
                }
                let Some(key) = key_of(&e.name) else {
                    continue;
                };
                if key.starts_with(scope) && key.ends_with(TGA_EXTENSION) {
                    members.entry(key.clone()).or_insert(Member {
                        key,
                        archive: ai,
                        index: i,
                    });
                }
            }
            archives.push(a);
        }
        Ok(Source {
            archives,
            members: members.into_values().collect(),
        })
    }

    /// The stored bytes of a member.
    pub fn bytes(&self, m: &Member) -> Result<Vec<u8>, String> {
        self.archives[m.archive]
            .member_bytes(m.index)
            .map_err(|e| format!("read {}: {e}", m.key))
    }
}

/// The entry of `dir` whose name equals `name` without regard to ASCII case (an exact match first).
pub fn find_file_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if exact.is_file() {
        return Some(exact);
    }
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .find(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
                && e.path().is_file()
        })
        .map(|e| e.path())
}

/// The key of a stored member name: lower case, `\` turned into `/`. `None` for a name that is not UTF-8
/// (no shipped texture member has one).
pub fn key_of(name: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(name).ok()?;
    Some(s.replace('\\', "/").to_ascii_lowercase())
}

/// A key prefix as given on the command line or in `exclude.txt`: lower case, `\` turned into `/`.
pub fn normalize_prefix(p: &str) -> String {
    p.trim().replace('\\', "/").to_ascii_lowercase()
}

/// The HD file of a key relative to the HD folder: the key with its extension replaced by `.png`. `None` when
/// a path component is empty, `.` or `..` (such a file would not stay inside the HD folder, §9.4).
pub fn hd_rel_path(key: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = key.split('/').collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == "..")
    {
        return None;
    }
    let (last, dirs) = parts.split_last()?;
    let stem = match last.rfind('.') {
        Some(i) if i > 0 => &last[..i],
        _ => last,
    };
    let mut p = PathBuf::new();
    for d in dirs {
        p.push(d);
    }
    p.push(format!("{stem}.png"));
    Some(p)
}

/// The directory part of a key (`materials/prague` for `materials/prague/a.tga`), for grouping.
pub fn key_dir(key: &str) -> &str {
    key.rfind('/').map_or("", |i| &key[..i])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_file_names() {
        let k = key_of(b"materials\\Prague\\Uwall1_3_p.TGA").unwrap();
        assert_eq!(k, "materials/prague/uwall1_3_p.tga");
        assert_eq!(
            hd_rel_path(&k).unwrap(),
            Path::new("materials").join("prague").join("uwall1_3_p.png")
        );
        let k = key_of(b"3d/Materials/labCabinet2.tga").unwrap();
        assert_eq!(
            hd_rel_path(&k).unwrap(),
            Path::new("3d").join("materials").join("labcabinet2.png")
        );
        // Only the last extension is replaced; a name without one gets .png appended.
        assert_eq!(
            hd_rel_path("a/b.c.tga").unwrap(),
            Path::new("a").join("b.c.png")
        );
        assert_eq!(hd_rel_path("a/b").unwrap(), Path::new("a").join("b.png"));
        assert_eq!(hd_rel_path("a/../b.tga"), None);
        assert_eq!(hd_rel_path("/b.tga"), None);
        assert_eq!(key_dir("materials/prague/a.tga"), "materials/prague");
        assert_eq!(
            normalize_prefix(" Materials\\Prague\\ "),
            "materials/prague/"
        );
    }
}
