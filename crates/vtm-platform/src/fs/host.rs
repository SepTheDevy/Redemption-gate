//! The thin host layer: byte names <-> host names, entry kinds and directory listings over `std::fs`.
//!
//! Names are byte strings on the game side. On Unix-like hosts they are the host's own bytes (exact round trip);
//! elsewhere (Windows) they are the UTF-8 form of the host's names.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};

/// What a host entry is, as far as the game can see.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Dir,
    File { readonly: bool },
}

#[cfg(unix)]
pub(crate) fn name_bytes(s: &OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    s.as_bytes().to_vec()
}

#[cfg(unix)]
pub(crate) fn os_name(b: &[u8]) -> OsString {
    use std::os::unix::ffi::OsStrExt;
    OsStr::from_bytes(b).to_os_string()
}

#[cfg(not(unix))]
pub(crate) fn name_bytes(s: &OsStr) -> Vec<u8> {
    s.to_string_lossy().into_owned().into_bytes()
}

#[cfg(not(unix))]
pub(crate) fn os_name(b: &[u8]) -> OsString {
    OsString::from(String::from_utf8_lossy(b).into_owned())
}

fn kind_from(m: &fs::Metadata) -> Kind {
    if m.is_dir() {
        Kind::Dir
    } else {
        Kind::File {
            readonly: m.permissions().readonly(),
        }
    }
}

/// The kind of the entry at `p` (symbolic links followed; a dangling link counts as a file), `None` if absent.
pub(crate) fn kind_of(p: &Path) -> Option<Kind> {
    match fs::metadata(p) {
        Ok(m) => Some(kind_from(&m)),
        Err(_) => fs::symlink_metadata(p)
            .ok()
            .map(|_| Kind::File { readonly: false }),
    }
}

/// The names stored in a directory (without `.` and `..`).
pub(crate) fn list_names(dir: &Path) -> io::Result<Vec<Vec<u8>>> {
    fs::read_dir(dir)?
        .map(|e| e.map(|e| name_bytes(&e.file_name())))
        .collect()
}

/// Whether a directory has any entry.
pub(crate) fn dir_has_entries(dir: &Path) -> io::Result<bool> {
    Ok(fs::read_dir(dir)?.next().transpose()?.is_some())
}

/// Whether two host paths name the same file.
#[cfg(unix)]
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (fs::metadata(a), fs::metadata(b)) {
        (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
        _ => false,
    }
}

/// Whether two host paths name the same file.
#[cfg(not(unix))]
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// An absolute host path split into a drive letter, the host root it lives on and the components below it.
/// Hosts without drive letters (and network roots) get the letter `Z`.
pub(crate) struct HostSplit {
    pub letter: u8,
    pub root: PathBuf,
    pub rest: Vec<OsString>,
}

pub(crate) fn split_host(p: &Path) -> HostSplit {
    let mut letter = b'Z';
    let mut root = PathBuf::new();
    let mut rest = Vec::new();
    for c in p.components() {
        match c {
            Component::Prefix(px) => match px.kind() {
                Prefix::Disk(l) | Prefix::VerbatimDisk(l) => {
                    letter = l.to_ascii_uppercase();
                    root = PathBuf::from(format!("{}:", l.to_ascii_uppercase() as char));
                }
                _ => root = PathBuf::from(px.as_os_str()),
            },
            Component::RootDir => root.push(c.as_os_str()),
            Component::Normal(n) => rest.push(n.to_os_string()),
            Component::CurDir => {}
            Component::ParentDir => {
                rest.pop();
            }
        }
    }
    HostSplit { letter, root, rest }
}

/// The absolute, link-free form of a host path when it exists, else its plain absolute form.
pub(crate) fn absolute(p: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(p) {
        Ok(c) => Ok(c),
        Err(_) => std::path::absolute(p),
    }
}

/// `p` rebuilt from [`split_host`] (drops a verbatim `\\?\` disk prefix so that prefix comparisons work).
pub(crate) fn plain(p: &Path) -> PathBuf {
    let s = split_host(p);
    let mut out = s.root;
    out.extend(s.rest);
    out
}
