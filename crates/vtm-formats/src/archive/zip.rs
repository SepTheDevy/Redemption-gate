//! The `.nob` container: a ZIP archive with stored members, read the way archive lookup §2 describes.
//!
//! Opening: the end-of-central-directory record is looked for only in the last 22 bytes of the file; a
//! file without the signature there is not an archive. The member count is the "records on this disk" field, the
//! records are read back to back from the central-directory offset, each one advanced by its name, extra and comment
//! lengths. Nothing else is checked.
//!
//! Implementation-defined choices for archives the original misreads: a
//! central directory that cannot be read completely keeps the records read before the damage; a member's data offset
//! is taken from its local header (identical to the central lengths for every shipped archive); a member whose
//! method is not 0 is skipped by the lookup ([`Archive::find`]).

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::Mutex;

/// Size of the end-of-central-directory record (no comment).
pub const EOCD_LEN: u64 = 22;
/// Size of the fixed part of a central-directory record.
pub const CENTRAL_LEN: usize = 46;
/// Size of the fixed part of a local header.
pub const LOCAL_LEN: u64 = 30;

const SIG_EOCD: [u8; 4] = *b"PK\x05\x06";
const SIG_LOCAL: [u8; 4] = *b"PK\x03\x04";

/// Lookup requests and keys are compared over at most this many bytes.
pub const KEY_MAX: usize = 127;

/// The end-of-central-directory record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Eocd {
    /// Records on this disk: the member count N.
    pub entries_this_disk: u16,
    pub entries_total: u16,
    pub cd_size: u32,
    pub cd_offset: u32,
    pub comment_len: u16,
}

impl Eocd {
    /// Parses the last 22 bytes of a file; `None` when the signature does not match.
    pub fn parse(b: &[u8; EOCD_LEN as usize]) -> Option<Eocd> {
        if b[0..4] != SIG_EOCD {
            return None;
        }
        Some(Eocd {
            entries_this_disk: le16(b, 8),
            entries_total: le16(b, 10),
            cd_size: le32(b, 12),
            cd_offset: le32(b, 16),
            comment_len: le16(b, 20),
        })
    }
}

/// One central-directory record. Fields the game ignores are kept for diagnostics and the census.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The stored name (bytes as stored).
    pub name: Vec<u8>,
    pub version_made_by: u16,
    pub version_needed: u16,
    pub flags: u16,
    pub method: u16,
    pub crc32: u32,
    /// The compressed size: the member size S.
    pub size: u32,
    pub uncompressed_size: u32,
    /// Extra field length in the central record.
    pub extra_len: u16,
    /// Member comment length.
    pub comment_len: u16,
    /// Offset of the local header.
    pub local_offset: u32,
}

impl Entry {
    /// The data offset by the central lengths: local-header offset + 30 + name length + extra length.
    pub fn central_data_offset(&self) -> u64 {
        u64::from(self.local_offset)
            + LOCAL_LEN
            + self.name.len() as u64
            + u64::from(self.extra_len)
    }

    /// Whether the entry names a directory (name ends in `/`).
    pub fn is_dir(&self) -> bool {
        self.name.last() == Some(&b'/')
    }

    /// The lookup key: `/` to `\`, ASCII upper case to lower case, every other byte unchanged.
    pub fn key(&self) -> Vec<u8> {
        member_key(&self.name)
    }
}

/// The lookup key of a stored member name.
pub fn member_key(name: &[u8]) -> Vec<u8> {
    name.iter()
        .map(|&b| {
            if b == b'/' {
                b'\\'
            } else {
                b.to_ascii_lowercase()
            }
        })
        .collect()
}

/// The folded form of a request: cut to 127 bytes, ASCII letters lower-cased; `/` stays `/`.
pub fn request_key(request: &[u8]) -> Vec<u8> {
    request[..request.len().min(KEY_MAX)].to_ascii_lowercase()
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Errors when opening an archive. Every one of them means "not opened".
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("no end-of-central-directory signature in the last 22 bytes")]
    NotAnArchive,
}

/// An open archive: its directory, a key index and the file for member reads.
#[derive(Debug)]
pub struct Archive {
    file: Mutex<File>,
    file_len: u64,
    eocd: Eocd,
    entries: Vec<Entry>,
    /// Lookup key -> index of the first stored member with that key.
    index: HashMap<Vec<u8>, usize>,
    /// True when the central directory ended before N records could be read.
    truncated: bool,
}

impl Archive {
    /// Opens an archive from an open file.
    pub fn from_file(mut file: File) -> Result<Archive, OpenError> {
        let file_len = file.seek(SeekFrom::End(0))?;
        if file_len < EOCD_LEN {
            return Err(OpenError::NotAnArchive);
        }
        let mut tail = [0u8; EOCD_LEN as usize];
        file.seek(SeekFrom::Start(file_len - EOCD_LEN))?;
        file.read_exact(&mut tail)?;
        let eocd = Eocd::parse(&tail).ok_or(OpenError::NotAnArchive)?;

        // Read the central directory: from its offset to the end of the file at most.
        let start = u64::from(eocd.cd_offset);
        let mut cd = Vec::new();
        if start < file_len {
            file.seek(SeekFrom::Start(start))?;
            (&mut file).take(file_len - start).read_to_end(&mut cd)?;
        }
        let mut entries = Vec::with_capacity(usize::from(eocd.entries_this_disk));
        let mut at = 0usize;
        let mut truncated = false;
        for _ in 0..eocd.entries_this_disk {
            let Some(rec) = cd.get(at..at + CENTRAL_LEN) else {
                truncated = true;
                break;
            };
            let n = usize::from(le16(rec, 28));
            let e = le16(rec, 30);
            let c = le16(rec, 32);
            let Some(name) = cd.get(at + CENTRAL_LEN..at + CENTRAL_LEN + n) else {
                truncated = true;
                break;
            };
            entries.push(Entry {
                name: name.to_vec(),
                version_made_by: le16(rec, 4),
                version_needed: le16(rec, 6),
                flags: le16(rec, 8),
                method: le16(rec, 10),
                crc32: le32(rec, 16),
                size: le32(rec, 20),
                uncompressed_size: le32(rec, 24),
                extra_len: e,
                comment_len: c,
                local_offset: le32(rec, 42),
            });
            at += CENTRAL_LEN + n + usize::from(e) + usize::from(c);
        }
        let mut index = HashMap::with_capacity(entries.len());
        for (i, e) in entries.iter().enumerate() {
            if e.method == 0 {
                index.entry(e.key()).or_insert(i);
            }
        }
        Ok(Archive {
            file: Mutex::new(file),
            file_len,
            eocd,
            entries,
            index,
            truncated,
        })
    }

    /// The end-of-central-directory record.
    pub fn eocd(&self) -> Eocd {
        self.eocd
    }

    /// The size of the archive file.
    pub fn file_len(&self) -> u64 {
        self.file_len
    }

    /// The central-directory records in their stored order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// True when the central directory was damaged and only the records before the damage were kept.
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// The member found by a request: the first stored member whose key equals the folded request. Members that
    /// are not stored (method other than 0) are absent.
    pub fn find(&self, request: &[u8]) -> Option<usize> {
        self.index.get(&request_key(request)).copied()
    }

    /// Reads `len` bytes at `offset` of the archive file; fewer when the file ends earlier.
    pub fn read_at(&self, offset: u64, len: usize) -> std::io::Result<Vec<u8>> {
        let mut f = self
            .file
            .lock()
            .map_err(|_| std::io::Error::other("archive file lock poisoned"))?;
        f.seek(SeekFrom::Start(offset))?;
        let mut out = Vec::with_capacity(len);
        (&mut *f).take(len as u64).read_to_end(&mut out)?;
        Ok(out)
    }

    /// The local header's name and extra lengths of entry `i`, when the local header is readable and has its
    /// signature.
    pub fn local_lengths(&self, i: usize) -> Option<(u16, u16)> {
        let e = self.entries.get(i)?;
        let h = self
            .read_at(u64::from(e.local_offset), LOCAL_LEN as usize)
            .ok()?;
        (h.len() == LOCAL_LEN as usize && h[0..4] == SIG_LOCAL)
            .then(|| (le16(&h, 26), le16(&h, 28)))
    }

    /// The file offset of the data of entry `i`: by the local header, or by the central
    /// lengths when the local header is unreadable.
    pub fn data_offset(&self, i: usize) -> Option<u64> {
        let e = self.entries.get(i)?;
        Some(match self.local_lengths(i) {
            Some((n, x)) => u64::from(e.local_offset) + LOCAL_LEN + u64::from(n) + u64::from(x),
            None => e.central_data_offset(),
        })
    }

    /// The stored bytes of entry `i` (S = compressed size bytes from the data offset; fewer if the file is short).
    pub fn member_bytes(&self, i: usize) -> std::io::Result<Vec<u8>> {
        let e = self
            .entries
            .get(i)
            .ok_or_else(|| std::io::Error::other("no such member"))?;
        let at = self
            .data_offset(i)
            .ok_or_else(|| std::io::Error::other("no such member"))?;
        self.read_at(at, e.size as usize)
    }
}

/// CRC-32 (ISO 3309 / ITU-T V.42, the ZIP checksum), for the census.
pub fn crc32(data: &[u8]) -> u32 {
    crc32_update(0, data)
}

/// Continues a CRC-32 over more data.
pub fn crc32_update(crc: u32, data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[[u32; 256]; 4]> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let mut t = [[0u32; 256]; 4];
        for i in 0..256u32 {
            let mut c = i;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            t[0][i as usize] = c;
        }
        for i in 0..256 {
            for k in 1..4 {
                let p = t[k - 1][i];
                t[k][i] = (p >> 8) ^ t[0][(p & 0xFF) as usize];
            }
        }
        t
    });
    let mut c = !crc;
    let mut chunks = data.chunks_exact(4);
    for w in &mut chunks {
        let x = c ^ u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
        c = t[3][(x & 0xFF) as usize]
            ^ t[2][((x >> 8) & 0xFF) as usize]
            ^ t[1][((x >> 16) & 0xFF) as usize]
            ^ t[0][(x >> 24) as usize];
    }
    for &b in chunks.remainder() {
        c = t[0][((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}
