//! Save game files: the main file `!main.nsg` ([`MainFile`]) and the world files
//! `location_<i>.nsw` ([`WorldFile`]).
//!
//! Both files are sequences of section marks, counts, presence words and fixed-size fields without lengths or
//! checksums. [`MainFile::parse`] and [`WorldFile::parse`] read a whole file and reject one whose marks,
//! counts or presence words do not fit the layout or that does not end exactly after the last field; `to_bytes`
//! writes the layout back. Every field is kept as read, the unspecified bytes after name terminators included, so a
//! file written back is byte-identical; `normalize` clears those bytes (the form a writer SHOULD produce, §1).
//!
//! The script bytes of a script instance block carry no length: the `*_with` readers take a
//! [`ScriptDataLen`] that finds their end, the plain readers use the scan [`ScanForEnd`].
//!
//! Implementation-defined: a file that fails these checks is an error ([`SaveError`]); the caller
//! decides what to do (the recommended course is to refuse the load and keep the running game).

mod io;
mod main_file;
mod npf;
mod script;
mod thing;
mod world_file;

pub use io::{Matrix, Name, Name32, Name120, Name128, Reader, Writer};
pub use main_file::*;
pub use npf::*;
pub use script::{
    ARG_STRING, ARG_VECTOR, InstanceScript, MARK_SCRIPT_BLOCK, MARK_SCRIPT_DATA, MAX_ARGS,
    ScanForEnd, ScriptArg, ScriptBlock, ScriptDataLen, ScriptOwner, part_mark,
};
pub use thing::*;
pub use world_file::*;

/// A save file that does not fit the layout.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SaveError {
    #[error("the file ends early (offset {at})")]
    Eof { at: usize },
    #[error("section mark {found} at offset {at}, expected {expected}")]
    Mark {
        at: usize,
        expected: u32,
        found: u32,
    },
    #[error("presence word {found} at offset {at}")]
    Presence { at: usize, found: u32 },
    #[error("{what} {value} at offset {at} does not fit the layout")]
    Value {
        at: usize,
        what: &'static str,
        value: u32,
    },
    #[error("not a main save file (magic)")]
    Magic,
    #[error("main save file version {0}, expected 5")]
    Version(u32),
    #[error("the end of the script bytes starting at offset {at} was not found")]
    ScriptEnd { at: usize },
    #[error("{0} bytes after the end of the layout")]
    Trailing(usize),
}

fn finish<T>(r: &Reader<'_>, v: T) -> Result<T, SaveError> {
    if r.at_end() {
        Ok(v)
    } else {
        Err(SaveError::Trailing(r.rest().len()))
    }
}

impl MainFile {
    /// Reads a whole main file, finding script ends with [`ScanForEnd`].
    pub fn parse(bytes: &[u8]) -> Result<MainFile, SaveError> {
        Self::parse_with(bytes, &mut ScanForEnd)
    }

    /// Reads a whole main file, finding script ends with `scripts`.
    pub fn parse_with(
        bytes: &[u8],
        scripts: &mut dyn ScriptDataLen,
    ) -> Result<MainFile, SaveError> {
        let mut r = Reader::new(bytes);
        let m = MainFile::read(&mut r, scripts)?;
        finish(&r, m)
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new();
        self.write(&mut w);
        w.out
    }
}

impl WorldFile {
    /// Reads a whole world file, finding script ends with [`ScanForEnd`].
    pub fn parse(bytes: &[u8]) -> Result<WorldFile, SaveError> {
        Self::parse_with(bytes, &mut ScanForEnd)
    }

    /// Reads a whole world file, finding script ends with `scripts`.
    pub fn parse_with(
        bytes: &[u8],
        scripts: &mut dyn ScriptDataLen,
    ) -> Result<WorldFile, SaveError> {
        let mut r = Reader::new(bytes);
        let w = WorldFile::read(&mut r, scripts)?;
        finish(&r, w)
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new();
        self.write(&mut w);
        w.out
    }
}
