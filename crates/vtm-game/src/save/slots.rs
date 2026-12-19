//! Save slots and titles.

use vtm_formats::save::{MainFile, Name120};

use super::store::{MP_SLOT_BASE, SaveStore, slot_folder, slot_main};

/// Number of single-player slots: 0 … 29.
pub const SLOTS: u32 = 30;
/// Slot 0: the autosave.
pub const AUTOSAVE: u32 = 0;
/// The scene name of a title when the current location has no scene object.
pub const UNKNOWN_SCENE: &[u8] = b"<unknown scene>";
/// Longest title text: the 120-byte field minus its terminator.
pub const TITLE_MAX: usize = 119;

/// The string key of a scene's title: the scene file name without its extension, then `S`.
pub fn scene_title_key(scene_file: &[u8]) -> Vec<u8> {
    let stem = match scene_file.iter().rposition(|&b| b == b'.') {
        Some(i) => &scene_file[..i],
        None => scene_file,
    };
    let mut k = stem.to_vec();
    k.push(b'S');
    k
}

/// `hh:mm:ss` of a game time in ms: whole hours (not wrapped at 24), minutes and seconds, each at least two digits.
pub fn game_time_text(game_ms: u32) -> String {
    let s = game_ms / 1000;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// The autosave title text: `<scene name> (hh:mm:ss)`. `scene_name` is the text of the scene's title key (or the
/// key itself when no string table holds it), `None` when the current location has no scene object. The save
/// dialog prefills its input box with this text.
pub fn autosave_text(scene_name: Option<&[u8]>, game_ms: u32) -> Vec<u8> {
    let mut t = scene_name.unwrap_or(UNKNOWN_SCENE).to_vec();
    t.extend_from_slice(format!(" ({})", game_time_text(game_ms)).as_bytes());
    t
}

/// A title field from a text: at most 119 bytes, zeros after it (a writer zero-fills, save §1).
pub fn title(text: &[u8]) -> Name120 {
    Name120::new(&text[..text.len().min(TITLE_MAX)])
}

/// A slot of the load list: the slot and the title read from its main file (`None` when the file
/// cannot be read or is no main save file).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotEntry {
    pub slot: u32,
    pub title: Option<Name120>,
}

/// The load list: every slot whose folder exists, slot 0 first, each title read from its main file (one read open
/// per slot, saveload §1).
pub fn list_slots(store: &mut dyn SaveStore) -> Vec<SlotEntry> {
    list_slots_of(store, false)
}

/// [`list_slots`] of the single-player slots, or of the multiplayer slots (`mp save` §3.1: the same rules over
/// `SaveGames\MP<n>`; the entries' slot numbers are then `MP_SLOT_BASE + n`).
pub fn list_slots_of(store: &mut dyn SaveStore, multiplayer: bool) -> Vec<SlotEntry> {
    let base = if multiplayer { MP_SLOT_BASE } else { 0 };
    let existing: Vec<u32> = (base..base + SLOTS)
        .filter(|&n| store.dir_exists(&slot_folder(n)))
        .collect();
    existing
        .into_iter()
        .map(|slot| SlotEntry {
            slot,
            title: store
                .read(&slot_main(slot))
                .and_then(|b| MainFile::read_title(&b).ok()),
        })
        .collect()
}
