//! Configuration stores: the profile file `masquerade.ini` and the emulated registry
//! `vtmreg.ini`.
//!
//! * [`Profile`] performs the profile operations the game uses (get string, get integer, get struct, put string,
//!   put struct) on one ini file, with the read rules of §4 and the write rules of §5, quirks included. Every call
//!   reads the file anew; [`Document`] is the parsed content and can be used without a file.
//! * [`Registry`] is the emulated registry with the call semantics of §7.3 and the vtmreg.ini reader and canonical
//!   writer of §8; [`RegistryStore`] binds it to the file, seeding it when absent and rewriting it atomically after
//!   each change.
//!
//! All file access goes through [`GameFs`](crate::fs::GameFs) game paths; nothing here holds global state.
//!
//! Implementation-defined points of rev 2 and the choices made: invalid UTF-8 gives one `?` per maximal ill-formed
//! subpart (the §4.1 recommendation; written back as U+FFFD), an odd trailing byte of a UTF-16 file is ignored; in a
//! file with a byte-order mark get integer and get struct parse the delivered (converted) text, and the unchanged-value
//! rule of put string compares the Unicode text; a registry path with a leading `\` fails with 161 for every call
//! (create, open, set, query, delete); the create disposition for the root key itself is "opened".

mod ansi;
mod profile;
mod registry;

pub use ansi::Encoding;
pub use profile::{Document, Entry, MASQUERADE_INI, Profile, Section, struct_text};
pub use registry::{
    Disposition, GAME_KEY, RegError, RegRoot, RegValue, Registry, RegistryStore, TYPE_BINARY,
    TYPE_DWORD, TYPE_EXPAND_SZ, TYPE_MULTI_SZ, TYPE_SZ, VTMREG_INI, ValueInfo,
};

/// A game path for `name` inside the game directory `dir`.
fn join(dir: &[u8], name: &[u8]) -> Vec<u8> {
    let mut p = dir.to_vec();
    if !p.is_empty() && !matches!(p.last(), Some(b'\\' | b'/')) {
        p.push(b'\\');
    }
    p.extend_from_slice(name);
    p
}
