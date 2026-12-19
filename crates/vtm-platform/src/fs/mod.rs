//! The game's file system: Win32-style paths over the host file system.
//!
//! [`GameFs`] is rooted at the install directory, which is also the game's current directory. It presents the host
//! file system the way the game sees it: byte-string paths with `\` or `/` separators and drive letters, ASCII
//! case-insensitive lookup where a byte-equal name wins, enumerations in the NTFS order with the game's masks
//! and the short-name extension effect, the C runtime streams of loose files (§6, [`CStream`]: modes,
//! text-mode translation, line and block reads, end flag, seek and tell), attributes, directory and file
//! mutations, the current directory and executable path. Failures carry the spec's error numbers (§11, the
//! edge cases of §11.1 and its recommended mapping of host errors, [`FsError::code`]). [`roots`] and [`save`] hold the
//! game-relative path roots and the save tree.
//!
//! Drives: each drive letter maps to a host directory. On a host without drive letters [`GameFs::new`] maps `Z:` to
//! `/`; on Windows a drive maps to itself. A letter that maps to nothing is a drive that does not exist.

mod crt;
mod error;
mod host;
mod mask;
mod path;
pub mod roots;
pub mod save;

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

pub use crt::{CMode, CStream, SEEK_CUR, SEEK_END, SEEK_SET};
pub use error::FsError;
pub use mask::collate;

use host::Kind;
use path::{NormPath, has_drive, has_wildcard, is_sep};

/// Attribute bit: read-only (files only).
pub const ATTR_READONLY: u32 = 0x01;
/// Attribute bit: hidden. Never set by this implementation.
pub const ATTR_HIDDEN: u32 = 0x02;
/// Attribute bit: directory. A directory carries exactly this value.
pub const ATTR_DIRECTORY: u32 = 0x10;
/// Attribute bit: archive. Every regular file carries it.
pub const ATTR_ARCHIVE: u32 = 0x20;

fn attr_of(kind: Kind) -> u32 {
    match kind {
        Kind::Dir => ATTR_DIRECTORY,
        Kind::File { readonly } => ATTR_ARCHIVE | if readonly { ATTR_READONLY } else { 0 },
    }
}

/// One entry of an enumeration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindEntry {
    /// The name as stored (no directory part).
    pub name: Vec<u8>,
    /// Attribute value: `0x10` for a directory, `0x20`/`0x21` for a file.
    pub attributes: u32,
}

impl FindEntry {
    pub fn is_dir(&self) -> bool {
        self.attributes & ATTR_DIRECTORY != 0
    }
}

/// The results of a successful enumeration start, in order. It holds no host handle, so the game may drop it without
/// closing it. Win32 "find first" is [`GameFs::find`] followed by the first [`Search::next_entry`].
#[derive(Clone, Debug)]
pub struct Search {
    entries: Vec<FindEntry>,
    pos: usize,
}

impl Search {
    /// The next entry; [`FsError::NoMoreFiles`] after the last one.
    pub fn next_entry(&mut self) -> Result<FindEntry, FsError> {
        let e = self
            .entries
            .get(self.pos)
            .cloned()
            .ok_or(FsError::NoMoreFiles)?;
        self.pos += 1;
        Ok(e)
    }

    /// Every entry of the enumeration, in order.
    pub fn entries(&self) -> &[FindEntry] {
        &self.entries
    }
}

impl Iterator for Search {
    type Item = FindEntry;

    fn next(&mut self) -> Option<FindEntry> {
        self.next_entry().ok()
    }
}

/// A file created or truncated by [`GameFs::create`].
#[derive(Debug)]
pub struct Created {
    pub file: File,
    /// The file existed before (Win32 reports "already exists", 183, as information).
    pub existed: bool,
}

/// Where a directory lives: a host directory, or the (empty) root of a drive that does not exist.
#[derive(Clone, Debug)]
enum DirLoc {
    Host(PathBuf),
    Absent,
}

/// An entry found by lookup.
#[derive(Clone, Debug)]
struct Hit {
    host: PathBuf,
    /// The stored name when it was asked for, else the requested one.
    name: Vec<u8>,
    kind: Kind,
}

/// What a plain (wildcard-free) path names.
enum Target {
    /// A drive root.
    Root(DirLoc),
    /// A component in an existing parent directory, found or not.
    Entry {
        parent: DirLoc,
        name: Vec<u8>,
        hit: Option<Hit>,
        trailing_sep: bool,
    },
}

enum WalkErr {
    /// A component is missing.
    Missing,
    /// Component `i` is a file.
    NotDir(usize),
    Fs(FsError),
}

/// Listings older than this (by the directory's modification time) are cached; younger ones are re-read, so a change
/// made by another process within one time-stamp tick of a listing is never missed.
const CACHE_MIN_AGE: Duration = Duration::from_secs(5);

struct CachedDir {
    stamp: SystemTime,
    names: Arc<Vec<Vec<u8>>>,
}

/// The game's view of the file system, rooted at the install directory (= the current directory).
pub struct GameFs {
    drives: [Option<PathBuf>; 26],
    cwd_letter: u8,
    cwd: Vec<Vec<u8>>,
    cwd_text: Vec<u8>,
    exe: Vec<u8>,
    cache: Mutex<HashMap<PathBuf, CachedDir>>,
}

impl std::fmt::Debug for GameFs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameFs")
            .field("cwd", &String::from_utf8_lossy(&self.cwd_text))
            .field("exe", &String::from_utf8_lossy(&self.exe))
            .finish_non_exhaustive()
    }
}

fn drive_index(letter: u8) -> Option<usize> {
    letter
        .is_ascii_alphabetic()
        .then(|| usize::from(letter.to_ascii_uppercase() - b'A'))
}

fn join_text(letter: u8, comps: &[Vec<u8>]) -> Vec<u8> {
    NormPath {
        letter,
        comps: comps.to_vec(),
        trailing_sep: false,
    }
    .text()
}

impl GameFs {
    /// The file system of a game installed in `install_dir`, with the running executable as the executable path.
    /// Drives: the host drive (or `Z:` = `/`) holding the install directory, and the one holding the executable.
    pub fn new(install_dir: &Path) -> Result<GameFs, FsError> {
        let install = host::plain(&host::absolute(install_dir)?);
        let exe = host::plain(&host::absolute(&std::env::current_exe()?)?);
        let mut drives = Vec::new();
        for p in [&install, &exe] {
            let s = host::split_host(p);
            if !drives.iter().any(|(l, _)| *l == s.letter as char) {
                drives.push((s.letter as char, s.root));
            }
        }
        GameFs::with_drives(&drives, &install, &exe)
    }

    /// The file system with an explicit drive map: `(letter, host directory)` pairs. `install_dir` must exist and lie
    /// on one of the drives; `exe` need not exist. When `exe` lies on no drive, its file name is placed in the
    /// install directory.
    pub fn with_drives(
        drives: &[(char, PathBuf)],
        install_dir: &Path,
        exe: &Path,
    ) -> Result<GameFs, FsError> {
        let mut gfs = GameFs {
            drives: Default::default(),
            cwd_letter: b'Z',
            cwd: Vec::new(),
            cwd_text: Vec::new(),
            exe: Vec::new(),
            cache: Mutex::new(HashMap::new()),
        };
        for (letter, root) in drives {
            gfs.mount(*letter, root);
        }
        let install = host::plain(&host::absolute(install_dir)?);
        if host::kind_of(&install) != Some(Kind::Dir) {
            return Err(FsError::PathNotFound);
        }
        let (letter, rest) = gfs.on_drive(&install).ok_or(FsError::PathNotFound)?;
        // The stored spelling of every component.
        let mut dir = gfs.drives[drive_index(letter).unwrap_or(25)]
            .clone()
            .unwrap_or_default();
        let mut cwd = Vec::new();
        for comp in rest {
            let name = gfs.scan(&dir, &comp).ok().flatten().unwrap_or(comp);
            dir.push(host::os_name(&name));
            cwd.push(name);
        }
        gfs.cwd_letter = letter;
        gfs.cwd_text = join_text(letter, &cwd);
        gfs.cwd = cwd;

        let exe = host::plain(&host::absolute(exe)?);
        gfs.exe = if let Ok(below) = exe.strip_prefix(&install) {
            let mut comps = gfs.cwd.clone();
            comps.extend(below.iter().map(host::name_bytes));
            join_text(letter, &comps)
        } else if let Some((l, rest)) = gfs.on_drive(&exe) {
            join_text(l, &rest)
        } else {
            let mut comps = gfs.cwd.clone();
            comps.extend(exe.file_name().map(host::name_bytes));
            join_text(letter, &comps)
        };
        Ok(gfs)
    }

    /// Map a drive letter to a host directory (replacing any earlier mapping).
    pub fn mount(&mut self, letter: char, host_root: &Path) {
        if let Some(i) = u8::try_from(letter).ok().and_then(drive_index) {
            let root = host::absolute(host_root)
                .map(|p| host::plain(&p))
                .unwrap_or_else(|_| host_root.to_path_buf());
            self.drives[i] = Some(root);
            self.invalidate();
        }
    }

    /// The drive (longest host root) holding a host path, and the components below that root.
    fn on_drive(&self, p: &Path) -> Option<(u8, Vec<Vec<u8>>)> {
        self.drives
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                let r = r.as_ref()?;
                let below = p.strip_prefix(r).ok()?;
                Some((
                    r.components().count(),
                    b'A' + i as u8,
                    below.iter().map(host::name_bytes).collect(),
                ))
            })
            .max_by_key(|(n, _, _)| *n)
            .map(|(_, l, comps)| (l, comps))
    }

    /// The current directory: drive-absolute, `\` separators, stored spelling, no trailing separator.
    pub fn current_dir(&self) -> &[u8] {
        &self.cwd_text
    }

    /// Win32-style current-directory query into `buf`: when the text and its terminating NUL fit, they are written
    /// and the text length is returned; otherwise `buf` is left alone and the size needed (with the NUL) is returned.
    pub fn current_dir_into(&self, buf: &mut [u8]) -> usize {
        let n = self.cwd_text.len();
        if n < buf.len() {
            buf[..n].copy_from_slice(&self.cwd_text);
            buf[n] = 0;
            n
        } else {
            n + 1
        }
    }

    /// The executable's full drive-absolute path, `\` separators.
    pub fn exe_path(&self) -> &[u8] {
        &self.exe
    }

    fn normalize(&self, path: &[u8]) -> Result<NormPath, FsError> {
        path::normalize(path, self.cwd_letter, &self.cwd)
    }

    /// The normalised absolute form of a path, as the platform resolves it. Purely textual.
    pub fn full_path(&self, path: impl AsRef<[u8]>) -> Result<Vec<u8>, FsError> {
        Ok(self.normalize(path.as_ref())?.text())
    }

    fn root_of(&self, letter: u8) -> DirLoc {
        match drive_index(letter).and_then(|i| self.drives[i].clone()) {
            Some(p) => DirLoc::Host(p),
            None => DirLoc::Absent,
        }
    }

    fn invalidate(&self) {
        if let Ok(mut c) = self.cache.lock() {
            c.clear();
        }
    }

    /// The names stored in a host directory, from the cache when the directory has not changed for a while.
    fn names(&self, dir: &Path) -> std::io::Result<Arc<Vec<Vec<u8>>>> {
        let stamp = fs::metadata(dir).and_then(|m| m.modified()).ok();
        let cacheable = stamp.filter(|s| {
            SystemTime::now()
                .duration_since(*s)
                .is_ok_and(|age| age >= CACHE_MIN_AGE)
        });
        if let (Some(s), Ok(c)) = (cacheable, self.cache.lock())
            && let Some(hit) = c.get(dir).filter(|h| h.stamp == s)
        {
            return Ok(hit.names.clone());
        }
        let names = Arc::new(host::list_names(dir)?);
        if let (Some(stamp), Ok(mut c)) = (cacheable, self.cache.lock()) {
            c.insert(
                dir.to_path_buf(),
                CachedDir {
                    stamp,
                    names: names.clone(),
                },
            );
        }
        Ok(names)
    }

    /// The stored name in `dir` for `comp`: byte-equal wins, else the first fold-equal one in the
    /// enumeration order.
    fn scan(&self, dir: &Path, comp: &[u8]) -> Result<Option<Vec<u8>>, FsError> {
        let names = self.names(dir)?;
        let mut best: Option<&Vec<u8>> = None;
        for n in names.iter() {
            if n.as_slice() == comp {
                return Ok(Some(n.clone()));
            }
            if n.eq_ignore_ascii_case(comp) && best.is_none_or(|b| collate(n, b).is_lt()) {
                best = Some(n);
            }
        }
        Ok(best.cloned())
    }

    /// Look up one component in a directory. With `need_name` the hit carries the stored name.
    fn child(&self, dir: &DirLoc, comp: &[u8], need_name: bool) -> Result<Option<Hit>, FsError> {
        if comp == b".." || comp.contains(&0) || has_wildcard(comp) {
            return Err(FsError::InvalidName);
        }
        let DirLoc::Host(dir) = dir else {
            return Ok(None);
        };
        if !need_name {
            // A byte-equal entry wins, so a host hit on the exact spelling settles it.
            let p = dir.join(host::os_name(comp));
            if let Some(kind) = host::kind_of(&p) {
                return Ok(Some(Hit {
                    host: p,
                    name: comp.to_vec(),
                    kind,
                }));
            }
        }
        let Some(name) = self.scan(dir, comp)? else {
            return Ok(None);
        };
        let p = dir.join(host::os_name(&name));
        Ok(host::kind_of(&p).map(|kind| Hit {
            host: p,
            name,
            kind,
        }))
    }

    /// Walk `comps` as directories from `root`.
    fn walk(&self, root: DirLoc, comps: &[Vec<u8>]) -> Result<DirLoc, WalkErr> {
        let mut dir = root;
        for (i, comp) in comps.iter().enumerate() {
            match self.child(&dir, comp, false).map_err(WalkErr::Fs)? {
                None => return Err(WalkErr::Missing),
                Some(Hit {
                    kind: Kind::File { .. },
                    ..
                }) => return Err(WalkErr::NotDir(i)),
                Some(Hit { host, .. }) => dir = DirLoc::Host(host),
            }
        }
        Ok(dir)
    }

    /// Resolve a plain path given to anything but enumeration.
    fn target(&self, path: &[u8], need_name: bool) -> Result<Target, FsError> {
        if path.is_empty() {
            return Err(FsError::PathNotFound);
        }
        if has_wildcard(path) {
            return Err(FsError::InvalidName);
        }
        let np = self.normalize(path)?;
        let root = self.root_of(np.letter);
        let Some((last, inner)) = np.comps.split_last() else {
            return Ok(Target::Root(root));
        };
        let parent = self.walk(root, inner).map_err(|e| match e {
            WalkErr::Missing | WalkErr::NotDir(_) => FsError::PathNotFound,
            WalkErr::Fs(e) => e,
        })?;
        let hit = self.child(&parent, last, need_name)?;
        Ok(Target::Entry {
            parent,
            name: last.clone(),
            hit,
            trailing_sep: np.trailing_sep,
        })
    }

    /// The attribute value of an entry: `0x10` directory, `0x20` file, `0x21` read-only file.
    pub fn attributes(&self, path: impl AsRef<[u8]>) -> Result<u32, FsError> {
        match self.target(path.as_ref(), false)? {
            Target::Root(DirLoc::Host(_)) => Ok(ATTR_DIRECTORY),
            Target::Root(DirLoc::Absent) => Err(FsError::PathNotFound),
            Target::Entry { hit: None, .. } => Err(FsError::FileNotFound),
            Target::Entry {
                hit: Some(h),
                trailing_sep,
                ..
            } => match h.kind {
                Kind::File { .. } if trailing_sep => Err(FsError::PathNotFound),
                kind => Ok(attr_of(kind)),
            },
        }
    }

    /// Whether the path names an existing entry; the game's existence test (an enumeration started on the path,
    /// §4.6).
    pub fn exists(&self, path: impl AsRef<[u8]>) -> bool {
        self.find(path).is_ok()
    }

    /// The host path of an existing file or directory (for host components that open files themselves, such as the
    /// Java VM's class path).
    pub fn host_path(&self, path: impl AsRef<[u8]>) -> Result<PathBuf, FsError> {
        match self.target(path.as_ref(), false)? {
            Target::Root(DirLoc::Host(p)) => Ok(p),
            Target::Root(DirLoc::Absent) => Err(FsError::PathNotFound),
            Target::Entry { hit: None, .. } => Err(FsError::FileNotFound),
            Target::Entry {
                hit: Some(h),
                trailing_sep,
                ..
            } => match h.kind {
                Kind::File { .. } if trailing_sep => Err(FsError::InvalidName),
                _ => Ok(h.host),
            },
        }
    }

    /// Open an existing file for reading.
    pub fn open_read(&self, path: impl AsRef<[u8]>) -> Result<File, FsError> {
        match self.target(path.as_ref(), false)? {
            Target::Root(_) => Err(FsError::PathNotFound),
            Target::Entry { hit: None, .. } => Err(FsError::FileNotFound),
            Target::Entry {
                hit: Some(h),
                trailing_sep,
                ..
            } => match h.kind {
                // A directory with a trailing separator: implementation-defined, the reference's 3 (edg-076).
                Kind::Dir if trailing_sep => Err(FsError::PathNotFound),
                Kind::Dir => Err(FsError::AccessDenied),
                Kind::File { .. } if trailing_sep => Err(FsError::InvalidName),
                Kind::File { .. } => Ok(File::open(&h.host)?),
            },
        }
    }

    /// Create a file or truncate an existing one, for writing. An existing entry keeps its stored name; a new
    /// one gets the given spelling.
    pub fn create(&self, path: impl AsRef<[u8]>) -> Result<Created, FsError> {
        let target = self.target(path.as_ref(), false)?;
        let truncate = |p: &Path, create: bool| {
            OpenOptions::new()
                .write(true)
                .truncate(true)
                .create(create)
                .create_new(false)
                .open(p)
        };
        match target {
            Target::Root(_) => Err(FsError::PathNotFound),
            Target::Entry {
                hit: Some(h),
                trailing_sep,
                ..
            } => match h.kind {
                // A directory with a trailing separator: implementation-defined, the reference's 3 (edg-025).
                Kind::Dir if trailing_sep => Err(FsError::PathNotFound),
                Kind::Dir | Kind::File { readonly: true } => Err(FsError::AccessDenied),
                Kind::File { .. } if trailing_sep => Err(FsError::InvalidName),
                Kind::File { .. } => Ok(Created {
                    file: truncate(&h.host, false)?,
                    existed: true,
                }),
            },
            Target::Entry {
                hit: None,
                trailing_sep: true,
                ..
            } => Err(FsError::InvalidName),
            Target::Entry {
                parent: DirLoc::Absent,
                ..
            } => Err(FsError::PathNotFound),
            Target::Entry {
                parent: DirLoc::Host(dir),
                name,
                ..
            } => {
                let file = truncate(&dir.join(host::os_name(&name)), true)?;
                self.invalidate();
                Ok(Created {
                    file,
                    existed: false,
                })
            }
        }
    }

    /// The C runtime open: a read mode opens an existing file, a write mode creates or truncates; the
    /// stream has the loose-file semantics of §6.3 (text-mode translation for `r`, `rt`, `w`, `wt`). Every failure,
    /// including a mode string outside §6.2, is what the C runtime reports as a null stream.
    pub fn fopen(&self, path: impl AsRef<[u8]>, mode: &str) -> Result<CStream, FsError> {
        let m = CMode::parse(mode).ok_or(FsError::BadMode)?;
        self.open_stream(path, m)
    }

    /// [`GameFs::fopen`] with a parsed mode.
    pub fn open_stream(&self, path: impl AsRef<[u8]>, mode: CMode) -> Result<CStream, FsError> {
        let file = if mode.write {
            self.create(path)?.file
        } else {
            self.open_read(path)?
        };
        Ok(CStream::new(file, mode))
    }

    /// Create one directory; parents are not created.
    pub fn create_dir(&self, path: impl AsRef<[u8]>) -> Result<(), FsError> {
        match self.target(path.as_ref(), false)? {
            Target::Root(DirLoc::Host(_)) | Target::Entry { hit: Some(_), .. } => {
                Err(FsError::AlreadyExists)
            }
            Target::Root(DirLoc::Absent)
            | Target::Entry {
                parent: DirLoc::Absent,
                ..
            } => Err(FsError::PathNotFound),
            Target::Entry {
                parent: DirLoc::Host(dir),
                name,
                ..
            } => {
                fs::create_dir(dir.join(host::os_name(&name)))?;
                self.invalidate();
                Ok(())
            }
        }
    }

    /// Remove an empty directory. A drive root is never removed: 145 with contents, otherwise 5. The
    /// empty path reports "invalid name" (123).
    pub fn remove_dir(&self, path: impl AsRef<[u8]>) -> Result<(), FsError> {
        if path.as_ref().is_empty() {
            return Err(FsError::InvalidName);
        }
        match self.target(path.as_ref(), false)? {
            Target::Root(DirLoc::Host(root)) => Err(if host::dir_has_entries(&root)? {
                FsError::DirNotEmpty
            } else {
                FsError::AccessDenied
            }),
            Target::Root(DirLoc::Absent) => Err(FsError::PathNotFound),
            Target::Entry { hit: None, .. } => Err(FsError::FileNotFound),
            Target::Entry { hit: Some(h), .. } => match h.kind {
                Kind::File { .. } => Err(FsError::NotADirectory),
                Kind::Dir if host::dir_has_entries(&h.host)? => Err(FsError::DirNotEmpty),
                Kind::Dir => {
                    fs::remove_dir(&h.host)?;
                    self.invalidate();
                    Ok(())
                }
            },
        }
    }

    /// Delete a file.
    pub fn delete_file(&self, path: impl AsRef<[u8]>) -> Result<(), FsError> {
        match self.target(path.as_ref(), false)? {
            Target::Root(DirLoc::Host(_)) => Err(FsError::AccessDenied),
            Target::Root(DirLoc::Absent) => Err(FsError::PathNotFound),
            Target::Entry { hit: None, .. } => Err(FsError::FileNotFound),
            Target::Entry {
                hit: Some(h),
                trailing_sep,
                ..
            } => match h.kind {
                Kind::Dir | Kind::File { readonly: true } => Err(FsError::AccessDenied),
                Kind::File { .. } if trailing_sep => Err(FsError::InvalidName),
                Kind::File { .. } => {
                    fs::remove_file(&h.host)?;
                    self.invalidate();
                    Ok(())
                }
            },
        }
    }

    /// Copy a file. The copy of a read-only file is read-only. An existing destination keeps its stored name;
    /// a new one gets the given spelling. The game always allows overwriting (`fail_if_exists = false`).
    pub fn copy_file(
        &self,
        src: impl AsRef<[u8]>,
        dst: impl AsRef<[u8]>,
        fail_if_exists: bool,
    ) -> Result<(), FsError> {
        // The first applicable error of §11.1 "copy with several errors": the source, then "fail if exists", then the
        // same file, then the destination.
        let src = match self.target(src.as_ref(), false)? {
            Target::Root(_) => return Err(FsError::PathNotFound),
            Target::Entry { hit: None, .. } => return Err(FsError::FileNotFound),
            Target::Entry {
                hit: Some(h),
                trailing_sep,
                ..
            } => match h.kind {
                // Implementation-defined, the reference's 3 (edg-028).
                Kind::Dir if trailing_sep => return Err(FsError::PathNotFound),
                Kind::Dir => return Err(FsError::AccessDenied),
                Kind::File { .. } if trailing_sep => return Err(FsError::InvalidName),
                Kind::File { .. } => h.host,
            },
        };
        let dst = match self.target(dst.as_ref(), false)? {
            Target::Root(_) => return Err(FsError::PathNotFound),
            Target::Entry {
                hit: Some(h),
                trailing_sep,
                ..
            } => match h.kind {
                _ if fail_if_exists => return Err(FsError::FileExists),
                _ if host::same_file(&src, &h.host) => return Err(FsError::SharingViolation),
                // Implementation-defined, the reference's 3 (edg-027).
                Kind::Dir if trailing_sep => return Err(FsError::PathNotFound),
                Kind::Dir | Kind::File { readonly: true } => return Err(FsError::AccessDenied),
                _ if trailing_sep => return Err(FsError::InvalidName),
                _ => h.host,
            },
            Target::Entry {
                hit: None,
                trailing_sep: true,
                ..
            } => return Err(FsError::InvalidName),
            Target::Entry {
                parent: DirLoc::Absent,
                ..
            } => return Err(FsError::PathNotFound),
            Target::Entry {
                parent: DirLoc::Host(dir),
                name,
                ..
            } => dir.join(host::os_name(&name)),
        };
        fs::copy(&src, &dst)?;
        self.invalidate();
        Ok(())
    }

    /// Start an enumeration. The text after the last separator is the mask; without a wildcard the string is a
    /// plain path and yields at most that one entry.
    pub fn find(&self, pattern: impl AsRef<[u8]>) -> Result<Search, FsError> {
        let p = pattern.as_ref();
        let (dir, mask) = match p.iter().rposition(|&b| is_sep(b)) {
            Some(i) => (&p[..=i], &p[i + 1..]),
            None if has_drive(p) => (&p[..2], &p[2..]),
            None => (&b""[..], p),
        };
        if !has_wildcard(mask) {
            return self.find_plain(p);
        }
        let np = self.normalize(if dir.is_empty() { b"." } else { dir })?;
        let n = np.comps.len();
        let loc = self
            .walk(self.root_of(np.letter), &np.comps)
            .map_err(|e| match e {
                WalkErr::NotDir(i) if i + 1 == n => FsError::NotADirectory,
                WalkErr::Missing | WalkErr::NotDir(_) => FsError::PathNotFound,
                WalkErr::Fs(e) => e,
            })?;
        let DirLoc::Host(dir) = loc else {
            return Err(FsError::PathNotFound);
        };
        let mask = mask::Mask::new(mask);

        let mut entries = Vec::new();
        if n > 0 {
            for dot in [&b"."[..], b".."] {
                if mask.matches(dot) {
                    entries.push(FindEntry {
                        name: dot.to_vec(),
                        attributes: ATTR_DIRECTORY,
                    });
                }
            }
        }
        let names = self.names(&dir).map_err(FsError::from_enum_io)?;
        let mut matched: Vec<&Vec<u8>> = names.iter().filter(|name| mask.matches(name)).collect();
        matched.sort_by(|a, b| collate(a, b));
        for name in matched {
            if let Some(kind) = host::kind_of(&dir.join(host::os_name(name))) {
                entries.push(FindEntry {
                    name: name.clone(),
                    attributes: attr_of(kind),
                });
            }
        }
        if entries.is_empty() {
            return Err(FsError::FileNotFound);
        }
        Ok(Search { entries, pos: 0 })
    }

    fn find_plain(&self, p: &[u8]) -> Result<Search, FsError> {
        let np = self.normalize(p)?;
        let Some((last, inner)) = np.comps.split_last() else {
            return Err(FsError::FileNotFound);
        };
        let n = inner.len();
        let parent = self
            .walk(self.root_of(np.letter), inner)
            .map_err(|e| match e {
                WalkErr::NotDir(i) if i + 1 == n => FsError::NotADirectory,
                WalkErr::Missing | WalkErr::NotDir(_) => FsError::PathNotFound,
                WalkErr::Fs(e) => e,
            })?;
        if np.trailing_sep {
            return Err(FsError::FileNotFound);
        }
        let hit = self
            .child(&parent, last, true)?
            .ok_or(FsError::FileNotFound)?;
        Ok(Search {
            entries: vec![FindEntry {
                name: hit.name,
                attributes: attr_of(hit.kind),
            }],
            pos: 0,
        })
    }
}
