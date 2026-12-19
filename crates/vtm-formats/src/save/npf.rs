//! The multiplayer character file `Crypt\npf<NNNNNN>.npf` and the model list files
//! `mpcharacters.txt` / `misc\*.npm`.
//!
//! A character file is a 108-byte header (magic `npf\0`, version 5, three Name32 fields and the total experience)
//! followed by exactly one thing record of `save` §4 (thing type 7, a player). [`NpfHeader::parse`] reads the
//! header alone (the character select's listing, §2.3); [`NpfFile::parse`] reads the whole file and requires that it
//! ends after the record; [`NpfFile::to_bytes`] writes it back (the header written zero-filled first, §2.2).

use super::io::{Name32, Reader, Writer};
use super::thing::{Ctx, ThingRecord, thing_type};
use super::{SaveError, ScanForEnd, ScriptDataLen, finish};

/// Bytes 0 … 3 of every character file.
pub const NPF_MAGIC: [u8; 4] = *b"npf\0";
/// The only accepted version.
pub const NPF_VERSION: u32 = 5;
/// The header's size: the record starts here.
pub const NPF_HEADER_LEN: usize = 108;
/// The folder of the character files, relative to the game folder.
pub const CRYPT_DIR: &str = "Crypt";
/// The extension of a character file.
pub const NPF_EXT: &str = "npf";
/// The highest file number a new character takes.
pub const NPF_MAX_NUMBER: u32 = 999_998;

/// The header of a character file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NpfHeader {
    /// The character name, as typed (at most 31 bytes).
    pub character_name: Name32,
    /// The file name: the base name without extension (`npf000000`).
    pub file_name: Name32,
    /// The clan's display name (`Tremere`); all zero for a character without a clan.
    pub clan_display: Name32,
    /// The total experience.
    pub total_experience: i32,
}

/// Why a character file is not accepted.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NpfError {
    #[error("shorter than the 108-byte header")]
    Short,
    #[error("not a character file (magic)")]
    Magic,
    #[error("character file version {0}, expected 5")]
    Version(u32),
    #[error("the record is not a player (thing type {0})")]
    NotPlayer(u32),
    #[error("record: {0}")]
    Record(#[from] SaveError),
}

impl NpfHeader {
    /// Reads and accepts the 108-byte header: magic `6E 70 66 00` and version 5. Bytes after it are not looked
    /// at (the listing reads the header alone).
    pub fn parse(bytes: &[u8]) -> Result<NpfHeader, NpfError> {
        if bytes.len() < NPF_HEADER_LEN {
            return Err(NpfError::Short);
        }
        if bytes[..4] != NPF_MAGIC {
            return Err(NpfError::Magic);
        }
        let mut r = Reader::new(&bytes[4..NPF_HEADER_LEN]);
        let version = r.u32()?;
        if version != NPF_VERSION {
            return Err(NpfError::Version(version));
        }
        Ok(NpfHeader {
            character_name: r.name()?,
            file_name: r.name()?,
            clan_display: r.name()?,
            total_experience: r.i32()?,
        })
    }

    /// The 108 header bytes. Every Name32 is written as stored; a header made with [`Name32::new`] is zero after each
    /// text (the zero-filled header of §2.2).
    pub fn to_bytes(&self) -> [u8; NPF_HEADER_LEN] {
        let mut w = Writer::new();
        w.bytes(&NPF_MAGIC);
        w.u32(NPF_VERSION);
        w.name(&self.character_name);
        w.name(&self.file_name);
        w.name(&self.clan_display);
        w.i32(self.total_experience);
        let mut out = [0u8; NPF_HEADER_LEN];
        out.copy_from_slice(&w.out);
        out
    }
}

/// A whole character file: the header and the player's thing record.
#[derive(Clone, Debug, PartialEq)]
pub struct NpfFile {
    pub header: NpfHeader,
    pub record: ThingRecord,
}

impl NpfFile {
    /// Reads a whole file: an accepted header, then one thing record of type 7 read by the rules of `save`
    /// §4, and nothing after it (O: 1,828 bytes consumed exactly). Script ends are found with [`ScanForEnd`].
    pub fn parse(bytes: &[u8]) -> Result<NpfFile, NpfError> {
        Self::parse_with(bytes, &mut ScanForEnd)
    }

    /// As [`NpfFile::parse`], finding script ends with `scripts`.
    pub fn parse_with(bytes: &[u8], scripts: &mut dyn ScriptDataLen) -> Result<NpfFile, NpfError> {
        let header = NpfHeader::parse(bytes)?;
        let mut r = Reader::new(&bytes[NPF_HEADER_LEN..]);
        if let Some(ty) = r.peek_u32()
            && ty != thing_type::PLAYER
        {
            return Err(NpfError::NotPlayer(ty));
        }
        let mut ctx = Ctx { scripts, depth: 0 };
        let record = ThingRecord::read(&mut r, &mut ctx)?;
        let record = finish(&r, record)?;
        Ok(NpfFile { header, record })
    }

    /// The bytes of the file: the header, then the record by the writer rules of `save` §4.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.bytes(&self.header.to_bytes());
        self.record.write(&mut w);
        w.out
    }
}

/// The file name of character file number `n`: `npf` and six decimal digits (`npf000000`).
pub fn npf_file_name(n: u32) -> String {
    format!("npf{n:06}")
}

/// The number of a character file name (`npf000123` → 123), when the name has that form (ASCII case-insensitive).
pub fn npf_number(file_name: &[u8]) -> Option<u32> {
    let stem = file_name.strip_suffix(b".npf").unwrap_or(file_name);
    let stem = if stem.len() >= 4 && stem[stem.len() - 4..].eq_ignore_ascii_case(b".npf") {
        &stem[..stem.len() - 4]
    } else {
        stem
    };
    if stem.len() != 9 || !stem[..3].eq_ignore_ascii_case(b"npf") {
        return None;
    }
    let digits = &stem[3..];
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// One row of the model list: the template named by the line and the string id of its row text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelLine {
    pub template: Vec<u8>,
    pub string_id: Vec<u8>,
}

/// The most bytes one read of a model-list line takes.
pub const MODEL_LINE_MAX: usize = 511;

/// The candidate rows of one model-list file (`mpcharacters.txt` or a `misc\*.npm`), in file order: every line
/// that is not a comment (first character `;` or `#`, or first two characters `//`) and whose first two white-space
/// separated words can be read gives (TEMPLATE, ID); words after the second are ignored. A line longer than 511 bytes
/// is read in pieces of 511 bytes, each piece read as a line. Whether TEMPLATE names a template is the caller's test
/// (rows without a template give nothing).
pub fn model_lines(bytes: &[u8]) -> Vec<ModelLine> {
    let mut out = Vec::new();
    for raw in bytes.split(|&b| b == b'\n') {
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        for line in raw
            .chunks(MODEL_LINE_MAX)
            .take(if raw.is_empty() { 0 } else { usize::MAX })
        {
            if line.first().is_some_and(|&c| c == b';' || c == b'#') || line.starts_with(b"//") {
                continue;
            }
            let mut words = line
                .split(|b| b.is_ascii_whitespace())
                .filter(|w| !w.is_empty());
            if let (Some(t), Some(id)) = (words.next(), words.next()) {
                out.push(ModelLine {
                    template: t.to_vec(),
                    string_id: id.to_vec(),
                });
            }
        }
    }
    out
}
