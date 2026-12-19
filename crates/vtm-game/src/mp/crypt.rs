//! The `Crypt` folder of character files (`mp files` §2.1, §2.3; `mp screens` §4.1, §4.2, §4.5,
//! §4.6): created when missing, listed by the enumeration of `Crypt\*.npf` (loose files only, the order of
//! `fs` §4.3), a new file's name chosen as the smallest free number, files written, loaded and deleted.
//!
//! The folder lies in the game folder (the current directory, `fs` §10.1); the engine passes that folder.
//! Q2687 (named default): the kind "crypt" lookup of a file name (`fs` §10.3: sub-directory `Crypt`, then the bare
//! name) is made in that folder only (`Crypt\<name>`, then `<name>`); the data roots and archives of the install are
//! not searched, as the install has no `Crypt` folder and the files are the player's own.

use std::io::{Read, Write};
use std::path::Path;

use vtm_formats::save::{
    CRYPT_DIR, NPF_EXT, NPF_HEADER_LEN, NPF_MAX_NUMBER, NpfError, NpfFile, NpfHeader, npf_file_name,
};
use vtm_platform::fs::GameFs;

use super::character::{MpCharacter, MpError, row_text};
use crate::world::Install;

/// One listed character file: its accepted header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CryptRow {
    /// The file's name as listed (`npf000000.npf`).
    pub listed_name: Vec<u8>,
    pub header: NpfHeader,
}

impl CryptRow {
    /// The character's file name: the listed name without its extension.
    pub fn file_name(&self) -> Vec<u8> {
        strip_ext(&self.listed_name).to_vec()
    }

    /// The row text `<n>. <character name> (<clan>)`, n counting from 1.
    pub fn text(&self, n: usize) -> Vec<u8> {
        row_text(n, &self.header)
    }
}

fn strip_ext(name: &[u8]) -> &[u8] {
    match name.iter().rposition(|&b| b == b'.') {
        Some(i) => &name[..i],
        None => name,
    }
}

fn crypt_path(name: &[u8]) -> Vec<u8> {
    let mut p = CRYPT_DIR.as_bytes().to_vec();
    p.push(b'\\');
    p.extend_from_slice(name);
    p
}

fn with_ext(file_name: &[u8]) -> Vec<u8> {
    let mut n = strip_ext(file_name).to_vec();
    n.push(b'.');
    n.extend_from_slice(NPF_EXT.as_bytes());
    n
}

/// The `Crypt` folder of a game folder.
pub struct Crypt {
    fs: GameFs,
}

impl Crypt {
    /// The `Crypt` folder of `game_folder` (the current directory of the game).
    pub fn new(game_folder: &Path) -> std::io::Result<Crypt> {
        let fs = GameFs::new(game_folder).map_err(|e| std::io::Error::other(e.to_string()))?;
        Ok(Crypt { fs })
    }

    /// Creates the folder when it does not exist. False when it cannot be made.
    pub fn ensure(&self) -> bool {
        self.fs.exists(CRYPT_DIR) || self.fs.create_dir(CRYPT_DIR).is_ok()
    }

    fn read_bytes(&self, path: &[u8], limit: Option<usize>) -> Option<Vec<u8>> {
        let f = self.fs.open_read(path).ok()?;
        let mut out = Vec::new();
        match limit {
            Some(n) => f.take(n as u64).read_to_end(&mut out).ok()?,
            None => {
                let mut f = f;
                f.read_to_end(&mut out).ok()?
            }
        };
        Some(out)
    }

    /// The listing: every loose `Crypt\*.npf` in enumeration order whose header is accepted; other
    /// files get no row.
    pub fn list(&self) -> Vec<CryptRow> {
        let mut pattern = crypt_path(b"*.");
        pattern.extend_from_slice(NPF_EXT.as_bytes());
        let Ok(search) = self.fs.find(&pattern) else {
            return Vec::new();
        };
        search
            .filter(|e| !e.is_dir())
            .filter_map(|e| {
                let bytes = self.read_bytes(&crypt_path(&e.name), Some(NPF_HEADER_LEN))?;
                let header = NpfHeader::parse(&bytes).ok()?;
                Some(CryptRow {
                    listed_name: e.name,
                    header,
                })
            })
            .collect()
    }

    /// Whether `Crypt\<file name>.npf` exists.
    pub fn exists(&self, file_name: &[u8]) -> bool {
        self.fs.exists(crypt_path(&with_ext(file_name)))
    }

    /// The file name of a new character: the first n = 0, 1, … for which
    /// `Crypt\npf<n>.npf` does not exist. When all exist up to 999998, `npf999998` (implementation-defined: the
    /// original overwrites it).
    pub fn next_file_name(&self) -> Vec<u8> {
        (0..=NPF_MAX_NUMBER)
            .map(npf_file_name)
            .find(|n| !self.exists(n.as_bytes()))
            .unwrap_or_else(|| npf_file_name(NPF_MAX_NUMBER))
            .into_bytes()
    }

    /// Reads a whole character file by file name (§2.1 "Loading by file name": the name with its extension replaced
    /// by `npf`, looked up as `Crypt\<name>` then `<name>`).
    pub fn read(&self, file_name: &[u8]) -> Result<NpfFile, NpfError> {
        let name = with_ext(file_name);
        let bytes = self
            .read_bytes(&crypt_path(&name), None)
            .or_else(|| self.read_bytes(&name, None))
            .ok_or(NpfError::Short)?;
        NpfFile::parse(&bytes)
    }

    /// Loads a character by file name.
    pub fn load(&self, install: &Install, file_name: &[u8]) -> Result<MpCharacter, MpError> {
        let file = self.read(file_name)?;
        Ok(MpCharacter::from_file(install, strip_ext(file_name), file))
    }

    /// Writes the character's file `Crypt\<file name>.npf` (created or truncated; §2.1 "Writing"), the clan's display
    /// name from `text`. The folder is created when missing.
    pub fn write(
        &self,
        character: &MpCharacter,
        text: &mut dyn FnMut(&str) -> Vec<u8>,
    ) -> std::io::Result<()> {
        if character.file_name.is_empty() {
            return Err(std::io::Error::other("the character has no file name"));
        }
        self.ensure();
        let bytes = character.to_file(text).to_bytes();
        let mut created = self
            .fs
            .create(crypt_path(&with_ext(&character.file_name)))
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        created.file.write_all(&bytes)
    }

    /// Deletes `Crypt\<file name>.npf` (the select's Delete, §2.1).
    pub fn delete(&self, file_name: &[u8]) -> bool {
        self.fs
            .delete_file(crypt_path(&with_ext(file_name)))
            .is_ok()
    }
}
