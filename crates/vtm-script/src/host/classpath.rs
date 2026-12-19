//! The script class path, including the case-correct view of loose directories.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use vtm_platform::fs::{GameFs, collate};

use super::HostError;
use super::classfile;

/// The JDK 1.1 class library entry of the original list. Left out on Temurin 21.
const CLASS_LIBRARY: &[u8] = b"classes.zip";

/// The install entries of the original list after the class library, relative to the current directory.
const INSTALL_ENTRIES: [&[u8]; 5] = [
    b"codex",
    b"codex\\SP",
    b"codex\\MP",
    b"codex\\system",
    b"codex.nob",
];

/// The entries under a `-user` directory, placed before the install entries.
const USER_ENTRIES: [&[u8]; 3] = [b"codex", b"codex\\system", b"codex.nob"];

/// The class path the original builds, as game paths in search order: without `user_dir` the six entries of
/// the first list, with it the nine entries of the second (the `-user` entries are added without an existence test).
pub fn original_entries(user_dir: Option<&[u8]>) -> Vec<Vec<u8>> {
    let mut v = vec![CLASS_LIBRARY.to_vec()];
    if let Some(dir) = user_dir {
        for sub in USER_ENTRIES {
            let mut e = dir.to_vec();
            if !matches!(e.last(), None | Some(b'\\' | b'/')) {
                e.push(b'\\');
            }
            e.extend_from_slice(sub);
            v.push(e);
        }
    }
    v.extend(INSTALL_ENTRIES.iter().map(|e| e.to_vec()));
    v
}

/// The class path for the engine: the original entries without the class library, each resolved with
/// the game file system's case-insensitive lookup against its current directory (the install root), as absolute host
/// paths in the original order. Entries that do not exist are left out.
pub fn resolve(fs: &GameFs, user_dir: Option<&[u8]>) -> Vec<PathBuf> {
    original_entries(user_dir)
        .into_iter()
        .filter(|e| !e.eq_ignore_ascii_case(CLASS_LIBRARY))
        .filter_map(|e| fs.host_path(&e).ok())
        .collect()
}

/// One class file of a loose directory and the path it takes in the case-correct view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewFile {
    /// The path in the view: `N.class` for the class N the file defines when the original's lookup of `N.class` in
    /// the directory yields this file, otherwise the stored path (`/`-separated).
    pub view: String,
    /// The stored path relative to the directory (`/`-separated).
    pub stored: String,
    /// The host file.
    pub host: PathBuf,
}

/// The fs §4.3 order of two `/`-separated relative paths, component by component.
fn path_order(a: &str, b: &str) -> Ordering {
    let mut x = a.split('/');
    let mut y = b.split('/');
    loop {
        match (x.next(), y.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(p), Some(q)) => match collate(p.as_bytes(), q.as_bytes()) {
                Ordering::Equal => {}
                o => return o,
            },
        }
    }
}

fn collect_class_files(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<(String, PathBuf)>,
) -> io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let Some(name) = e.file_name().to_str().map(str::to_owned) else {
            log::warn!(
                "class path: {} is not valid Unicode, left out of the view",
                e.path().display()
            );
            continue;
        };
        let path = e.path();
        let meta = std::fs::metadata(&path)?;
        let rel = format!("{prefix}{name}");
        if meta.is_dir() {
            collect_class_files(&path, &format!("{rel}/"), out)?;
        } else if meta.is_file()
            && name.len() >= 6
            && name.as_bytes()[name.len() - 6..].eq_ignore_ascii_case(b".class")
        {
            out.push((rel, path));
        }
    }
    Ok(())
}

/// The original's lookup of the `/`-separated relative path `rel` in `dir` (fs §3 rules 1, 2 and 6, §13.1; jvm
/// §3.3 rule 6, rev 3): one path component at a time, directories included. In each directory it takes the entry
/// whose name is byte-equal to the component if there is one, otherwise the first entry equal under ASCII folding in
/// the order of fs §4.3; it does not search further when that entry does not lead to the file. Returns the relative
/// path of the entry it reaches (None when a component has no match or a directory component is a file).
fn original_lookup(dir: &Path, rel: &str) -> Option<String> {
    let mut cur = dir.to_path_buf();
    let mut found: Vec<String> = Vec::new();
    let comps: Vec<&str> = rel.split('/').collect();
    for (i, comp) in comps.iter().enumerate() {
        let names: Vec<String> = std::fs::read_dir(&cur)
            .ok()?
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .collect();
        let pick = if names.iter().any(|n| n == comp) {
            (*comp).to_owned()
        } else {
            names
                .into_iter()
                .filter(|n| n.eq_ignore_ascii_case(comp))
                .min_by(|a, b| collate(a.as_bytes(), b.as_bytes()))?
        };
        cur.push(&pick);
        if i + 1 < comps.len() && !cur.is_dir() {
            return None;
        }
        found.push(pick);
    }
    Some(found.join("/"))
}

/// The case-correct view of a loose class-path directory: every regular file below it whose
/// name ends in `.class` (ASCII case-insensitive), under the path `N.class` of the class N it defines exactly when
/// the original's lookup of `N.class` in the directory ([`original_lookup`]) yields that file, else under its stored
/// path. Files from which no class name can be read keep their stored path. Each view path gets at most one file,
/// because the lookup yields one file per path. Sorted by view path.
pub fn case_view(dir: &Path) -> io::Result<Vec<ViewFile>> {
    let mut files = Vec::new();
    collect_class_files(dir, "", &mut files)?;
    files.sort_by(|a, b| path_order(&a.0, &b.0));
    let mut view: BTreeMap<String, ViewFile> = BTreeMap::new();
    for (stored, host) in files {
        let defined = std::fs::read(&host)
            .ok()
            .and_then(|bytes| classfile::parse(&bytes).ok())
            .map(|c| format!("{}.class", c.name));
        let path = match defined {
            Some(d) if original_lookup(dir, &d).as_deref() == Some(stored.as_str()) => d,
            _ => stored.clone(),
        };
        let candidate = ViewFile {
            view: path.clone(),
            stored,
            host,
        };
        // A view path is either the lookup's one file or a stored path (unique); a clash cannot occur, keep the
        // first file in the order of fs §4.3 if it ever did.
        view.entry(path).or_insert(candidate);
    }
    Ok(view.into_values().collect())
}

/// Write a view as a stored (uncompressed) ZIP.
fn write_view_zip(files: &[ViewFile], zip_path: &Path) -> io::Result<()> {
    let mut zip = zip::ZipWriter::new(File::create(zip_path)?);
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for f in files {
        zip.start_file(f.view.as_str(), options)
            .map_err(io::Error::other)?;
        zip.write_all(&std::fs::read(&f.host)?)?;
    }
    zip.finish().map_err(io::Error::other)?.sync_all()
}

/// The class path with every loose directory entry replaced, at its position, by its case-correct view (§3.3 rule
/// 6), so that the system class loader of a case-sensitive host finds `foo.class` for class `Foo` as the original
/// did. A view is a stored ZIP written into the engine-private directory `view_dir` (created if needed); a directory
/// whose view has no case difference is passed unchanged, and file entries are always passed unchanged. The view is
/// made now: class files added later are not seen.
pub fn with_case_views(entries: &[PathBuf], view_dir: &Path) -> Result<Vec<PathBuf>, HostError> {
    let mut out = Vec::with_capacity(entries.len());
    for (i, entry) in entries.iter().enumerate() {
        if !entry.is_dir() {
            out.push(entry.clone());
            continue;
        }
        let err = |e: io::Error| {
            HostError::ClassPath(format!("case-correct view of {}: {e}", entry.display()))
        };
        let view = case_view(entry).map_err(err)?;
        if view.iter().all(|f| f.view == f.stored) {
            out.push(entry.clone());
            continue;
        }
        std::fs::create_dir_all(view_dir).map_err(err)?;
        let zip_path = view_dir.join(format!("classpath-view-{i}.zip"));
        write_view_zip(&view, &zip_path).map_err(err)?;
        out.push(zip_path);
    }
    Ok(out)
}

/// The `java.class.path` value: the entries joined with the host's path-list separator.
pub fn join(entries: &[PathBuf]) -> Result<String, HostError> {
    let joined = std::env::join_paths(entries)
        .map_err(|e| HostError::ClassPath(format!("entry cannot be listed: {e}")))?;
    joined
        .into_string()
        .map_err(|s| HostError::ClassPath(format!("not valid Unicode: {}", s.to_string_lossy())))
}
