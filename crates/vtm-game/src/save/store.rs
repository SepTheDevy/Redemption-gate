//! The save tree as the save and load flows use it: file reads and writes, slot
//! folders, copies. [`FsStore`] works on the game file system; [`DiskStore`] is the save tree of a game folder on disk
//! (`vtm play`); [`MemStore`] is an in-memory tree (a test-mode run, tests and tools). [`DiskStore`] and [`MemStore`]
//! record every file open as the reference's `files` stream reports it.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::Path;

use vtm_platform::fs::save as tree;
use vtm_platform::fs::{FsError, GameFs};

pub use tree::{CURRENT_DIR, MAIN_FILE, SAVE_ROOT, location_file, slot_dir};

/// `<dir>\<name>`.
pub fn join(dir: &str, name: &str) -> String {
    format!("{dir}\\{name}")
}

/// The slot numbers of the multiplayer slots: slot `MP_SLOT_BASE + n` is the folder
/// `SaveGames\MP<n>`; every slot number below it is the single-player slot `SaveGames\SP<n>`.
pub const MP_SLOT_BASE: u32 = 1000;

/// The slot number of multiplayer slot `n` (`SaveGames\MP<n>`).
pub fn mp_slot(n: u32) -> u32 {
    MP_SLOT_BASE + n
}

/// The folder of a slot number: `SaveGames\SP<n>` below [`MP_SLOT_BASE`], `SaveGames\MP<n - base>` from it on.
pub fn slot_folder(slot: u32) -> String {
    if slot >= MP_SLOT_BASE {
        slot_dir(true, slot - MP_SLOT_BASE)
    } else {
        slot_dir(false, slot)
    }
}

/// The path of the main file of a slot (single-player, or multiplayer from [`MP_SLOT_BASE`] on).
pub fn slot_main(slot: u32) -> String {
    join(&slot_folder(slot), MAIN_FILE)
}

/// The path of `location_<i>.nsw` in the current save folder.
pub fn current_location(i: u32) -> String {
    join(CURRENT_DIR, &location_file(i))
}

/// The file operations of the save tree. Paths are relative to the install directory, `\`-separated.
pub trait SaveStore {
    /// Open `path` for reading (mode `r`) and read it whole; `None` when it cannot be opened.
    fn read(&mut self, path: &str) -> Option<Vec<u8>>;
    /// Read `path` whole without it counting as a file open of the game (no `files` event): the engine's own look at a
    /// file. `None` when it cannot be read.
    fn peek(&mut self, path: &str) -> Option<Vec<u8>>;
    /// Create or truncate `path` (mode `w`) and write `bytes`; `false` on failure.
    fn write(&mut self, path: &str, bytes: &[u8]) -> bool;
    /// The existence test of a directory.
    fn dir_exists(&self, dir: &str) -> bool;
    /// If the directory exists, walk-delete and remove it; then create it again. `false` on failure.
    fn recreate_dir(&mut self, dir: &str) -> bool;
    /// Copy a file, overwrite allowed; `false` on failure.
    fn copy(&mut self, from: &str, to: &str) -> bool;
}

/// The save tree on the game file system.
pub struct FsStore<'a> {
    pub fs: &'a GameFs,
}

impl SaveStore for FsStore<'_> {
    fn read(&mut self, path: &str) -> Option<Vec<u8>> {
        let mut f = self.fs.open_read(path).ok()?;
        let mut v = Vec::new();
        f.read_to_end(&mut v).ok()?;
        Some(v)
    }

    fn peek(&mut self, path: &str) -> Option<Vec<u8>> {
        self.read(path)
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> bool {
        match self.fs.create(path) {
            Ok(mut c) => c.file.write_all(bytes).is_ok(),
            Err(_) => false,
        }
    }

    fn dir_exists(&self, dir: &str) -> bool {
        self.fs.exists(dir)
    }

    fn recreate_dir(&mut self, dir: &str) -> bool {
        tree::recreate_dir(self.fs, dir).is_ok()
    }

    fn copy(&mut self, from: &str, to: &str) -> bool {
        self.fs.copy_file(from, to, false).is_ok()
    }
}

/// The save tree of a game folder on disk (`vtm play`): the operations of [`FsStore`] on a game file system it owns
/// (case-insensitive lookup with the byte-equal name winning, fs §3; an existing entry keeps its stored name, a new
/// one gets the game's spelling), with the log of file opens of [`MemStore`]. Nothing outside `SaveGames` is touched.
pub struct DiskStore {
    fs: GameFs,
    pub opens: Vec<OpenEvent>,
}

impl DiskStore {
    /// The save tree of the game folder `game_dir` at start-up: `SaveGames` is created when its
    /// existence test fails, and `SaveGames\__Current__` (if it exists) is emptied by the walk, removed and created
    /// again. A failure of either step is returned with the store: the game goes on, and a save or load that then
    /// fails is abandoned or refused as `saveload` §7 says.
    pub fn start_up(game_dir: &Path) -> Result<(DiskStore, Result<(), FsError>), FsError> {
        let fs = GameFs::new(game_dir)?;
        let ready = tree::ensure_save_root(&fs).and_then(|()| tree::recreate_dir(&fs, CURRENT_DIR));
        Ok((
            DiskStore {
                fs,
                opens: Vec::new(),
            },
            ready,
        ))
    }

    /// The file's bytes without logging an open.
    pub fn get(&self, path: &str) -> Option<Vec<u8>> {
        FsStore { fs: &self.fs }.read(path)
    }

    /// The files of a folder (names as stored, in the enumeration order of fs §4.3).
    pub fn list(&self, dir: &str) -> Vec<String> {
        let Ok(search) = self.fs.find(join(dir, "*.*")) else {
            return Vec::new();
        };
        search
            .entries()
            .iter()
            .filter(|e| !e.is_dir())
            .map(|e| String::from_utf8_lossy(&e.name).into_owned())
            .collect()
    }

    /// Takes the logged opens.
    pub fn take_opens(&mut self) -> Vec<OpenEvent> {
        std::mem::take(&mut self.opens)
    }

    fn log(&mut self, mode: char, ok: bool, path: &str) {
        self.opens.push(OpenEvent {
            mode,
            ok,
            path: key(path),
        });
    }
}

impl SaveStore for DiskStore {
    fn read(&mut self, path: &str) -> Option<Vec<u8>> {
        let v = self.get(path);
        self.log('r', v.is_some(), path);
        v
    }

    fn peek(&mut self, path: &str) -> Option<Vec<u8>> {
        self.get(path)
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> bool {
        let ok = FsStore { fs: &self.fs }.write(path, bytes);
        self.log('w', ok, path);
        ok
    }

    fn dir_exists(&self, dir: &str) -> bool {
        self.fs.exists(dir)
    }

    fn recreate_dir(&mut self, dir: &str) -> bool {
        FsStore { fs: &self.fs }.recreate_dir(dir)
    }

    fn copy(&mut self, from: &str, to: &str) -> bool {
        FsStore { fs: &self.fs }.copy(from, to)
    }
}

/// One file open as the `files` stream reports it: mode `r` or `w`, success, the path lower-cased with `/`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OpenEvent {
    pub mode: char,
    pub ok: bool,
    pub path: String,
}

/// An in-memory save tree (case-insensitive paths) with a log of file opens. Copies and directory operations are not
/// opens and are not logged (the reference reports opens only).
#[derive(Clone, Debug, Default)]
pub struct MemStore {
    files: BTreeMap<String, Vec<u8>>,
    dirs: BTreeSet<String>,
    pub opens: Vec<OpenEvent>,
}

fn key(path: &str) -> String {
    path.replace('\\', "/").to_ascii_lowercase()
}

fn parent(k: &str) -> &str {
    k.rsplit_once('/').map_or("", |(d, _)| d)
}

impl MemStore {
    /// A tree with the save root and an empty current save folder.
    pub fn new() -> MemStore {
        let mut s = MemStore::default();
        s.dirs.insert(key(SAVE_ROOT));
        s.dirs.insert(key(CURRENT_DIR));
        s
    }

    /// The file's bytes without logging an open.
    pub fn get(&self, path: &str) -> Option<&Vec<u8>> {
        self.files.get(&key(path))
    }

    /// Put a file without logging an open (its folder is created).
    pub fn put(&mut self, path: &str, bytes: Vec<u8>) {
        let k = key(path);
        self.dirs.insert(parent(&k).to_string());
        self.files.insert(k, bytes);
    }

    /// The files of a folder (lower-case names).
    pub fn list(&self, dir: &str) -> Vec<String> {
        let d = key(dir);
        self.files
            .keys()
            .filter(|k| parent(k) == d)
            .map(|k| k[d.len() + 1..].to_string())
            .collect()
    }

    /// Takes the logged opens.
    pub fn take_opens(&mut self) -> Vec<OpenEvent> {
        std::mem::take(&mut self.opens)
    }

    fn log(&mut self, mode: char, ok: bool, path: &str) {
        self.opens.push(OpenEvent {
            mode,
            ok,
            path: key(path),
        });
    }
}

impl SaveStore for MemStore {
    fn read(&mut self, path: &str) -> Option<Vec<u8>> {
        let v = self.files.get(&key(path)).cloned();
        self.log('r', v.is_some(), path);
        v
    }

    fn peek(&mut self, path: &str) -> Option<Vec<u8>> {
        self.get(path).cloned()
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> bool {
        let k = key(path);
        let ok = self.dirs.contains(parent(&k));
        if ok {
            self.files.insert(k, bytes.to_vec());
        }
        self.log('w', ok, path);
        ok
    }

    fn dir_exists(&self, dir: &str) -> bool {
        self.dirs.contains(&key(dir))
    }

    fn recreate_dir(&mut self, dir: &str) -> bool {
        let d = key(dir);
        let prefix = format!("{d}/");
        self.files.retain(|k, _| !k.starts_with(&prefix));
        self.dirs.retain(|k| !k.starts_with(&prefix));
        if !self.dirs.contains(parent(&d)) {
            return false;
        }
        self.dirs.insert(d);
        true
    }

    fn copy(&mut self, from: &str, to: &str) -> bool {
        let (f, t) = (key(from), key(to));
        match self.files.get(&f).cloned() {
            Some(v) if self.dirs.contains(parent(&t)) => {
                self.files.insert(t, v);
                true
            }
            _ => false,
        }
    }
}
