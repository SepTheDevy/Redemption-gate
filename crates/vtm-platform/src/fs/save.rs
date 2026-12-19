//! The save tree (spec platform/fs §10.5). All paths are relative to the install directory.

use super::{ATTR_DIRECTORY, FsError, GameFs};

/// The save root, created at start-up when its existence test fails.
pub const SAVE_ROOT: &str = "SaveGames";
/// The running game's directory.
pub const CURRENT_DIR: &str = "SaveGames\\__Current__";
/// The main save file of a slot.
pub const MAIN_FILE: &str = "!main.nsg";

/// A slot directory: `SaveGames\SP<n>` (single player) or `SaveGames\MP<n>` (multiplayer).
pub fn slot_dir(multiplayer: bool, n: u32) -> String {
    format!("{SAVE_ROOT}\\{}{n}", if multiplayer { "MP" } else { "SP" })
}

/// The world file of chronicle location `i`: `location_<i>.nsw`.
pub fn location_file(i: u32) -> String {
    format!("location_{i}.nsw")
}

fn join(dir: &[u8], name: &[u8]) -> Vec<u8> {
    let mut out = dir.to_vec();
    out.push(b'\\');
    out.extend_from_slice(name);
    out
}

/// Empty a directory with the game's walk: enumerate `<dir>\*.*`, skip `.` and `..`, walk and remove every entry
/// whose attribute value equals `0x10`, delete every other entry as a file. The first failure stops the walk.
pub fn delete_contents(fs: &GameFs, dir: impl AsRef<[u8]>) -> Result<(), FsError> {
    let dir = dir.as_ref();
    let search = match fs.find(join(dir, b"*.*")) {
        Ok(s) => s,
        Err(FsError::FileNotFound) => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in search {
        if entry.name == b"." || entry.name == b".." {
            continue;
        }
        let path = join(dir, &entry.name);
        if entry.attributes == ATTR_DIRECTORY {
            remove_tree(fs, &path)?;
        } else {
            fs.delete_file(&path)?;
        }
    }
    Ok(())
}

/// Empty a directory with the walk, then remove it. A failed walk leaves the directory in place.
pub fn remove_tree(fs: &GameFs, dir: impl AsRef<[u8]>) -> Result<(), FsError> {
    let dir = dir.as_ref();
    delete_contents(fs, dir)?;
    fs.remove_dir(dir)
}

/// The sequence used for `__Current__` and for a slot about to be written: if the directory exists (existence test),
/// walk-delete and remove it; then create it again. Any failure is returned (it aborts a save).
pub fn recreate_dir(fs: &GameFs, dir: impl AsRef<[u8]>) -> Result<(), FsError> {
    let dir = dir.as_ref();
    if fs.exists(dir) {
        remove_tree(fs, dir)?;
    }
    fs.create_dir(dir)
}

/// Create the save root when its existence test fails.
pub fn ensure_save_root(fs: &GameFs) -> Result<(), FsError> {
    if fs.exists(SAVE_ROOT) {
        Ok(())
    } else {
        fs.create_dir(SAVE_ROOT)
    }
}

/// Copy `location_<i>.nsw` from `from` into `to` for every location, overwrite allowed, failures ignored (a location
/// never visited has no world file).
pub fn copy_location_files(
    fs: &GameFs,
    from: impl AsRef<[u8]>,
    to: impl AsRef<[u8]>,
    locations: impl IntoIterator<Item = u32>,
) {
    let (from, to) = (from.as_ref(), to.as_ref());
    for i in locations {
        let name = location_file(i);
        let _ = fs.copy_file(
            join(from, name.as_bytes()),
            join(to, name.as_bytes()),
            false,
        );
    }
}
