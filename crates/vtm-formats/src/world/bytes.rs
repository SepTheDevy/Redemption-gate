//! A little-endian reader over a file's bytes with full byte accounting.
//!
//! Every read books its bytes either as **decoded** (a field the parser gives meaning or keeps) or as **reserved**
//! under a label (a field the format spec calls reserved, unused or stale, and the writer residue after the NUL of a
//! fixed-size name). [`Accounting`] then states how many bytes of the file were booked; a file is fully accounted for
//! when the booked bytes equal its length and the reader stands at its end.
//!
//! A read that would pass the end of the data fails with [`Short`] and consumes nothing.

use std::collections::BTreeMap;

/// Label of the writer residue after the NUL of a fixed-size name.
pub const NAME_RESIDUE: &str = "name residue";

/// How the bytes of one file were booked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Accounting {
    /// The file length.
    pub len: u64,
    /// Bytes of decoded fields.
    pub decoded: u64,
    /// Bytes of reserved, unused or stale fields and name residue, per label.
    pub reserved: BTreeMap<&'static str, u64>,
}

impl Accounting {
    /// Bytes booked as reserved, over all labels.
    pub fn reserved_total(&self) -> u64 {
        self.reserved.values().sum()
    }

    /// Bytes booked in all.
    pub fn accounted(&self) -> u64 {
        self.decoded + self.reserved_total()
    }

    /// Bytes of the file that no read booked (0 for a fully accounted file).
    pub fn leftover(&self) -> u64 {
        self.len.saturating_sub(self.accounted())
    }

    /// True when every byte of the file was booked exactly once.
    pub fn is_complete(&self) -> bool {
        self.accounted() == self.len
    }
}

/// A read past the end of the data.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{what}: needs {need} bytes at offset {at}, the file has {len}")]
pub struct Short {
    pub what: &'static str,
    pub at: usize,
    pub need: usize,
    pub len: usize,
}

/// The reader.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    acct: Accounting,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Reader<'a> {
        Reader {
            data,
            pos: 0,
            acct: Accounting {
                len: data.len() as u64,
                ..Accounting::default()
            },
        }
    }

    /// The current offset.
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// The data length.
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// True for empty data.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Bytes after the current offset.
    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    /// The accounting so far.
    pub fn accounting(&self) -> &Accounting {
        &self.acct
    }

    /// The accounting at the end of the parse.
    pub fn finish(self) -> Accounting {
        self.acct
    }

    /// `n` bytes at an absolute offset, without reading them.
    pub fn peek_at(&self, at: usize, n: usize) -> Option<&'a [u8]> {
        self.data.get(at..at.checked_add(n)?)
    }

    fn take(&mut self, n: usize, what: &'static str) -> Result<&'a [u8], Short> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.data.len());
        let Some(end) = end else {
            return Err(Short {
                what,
                at: self.pos,
                need: n,
                len: self.data.len(),
            });
        };
        let b = &self.data[self.pos..end];
        self.pos = end;
        Ok(b)
    }

    /// `n` decoded bytes.
    pub fn bytes(&mut self, n: usize, what: &'static str) -> Result<&'a [u8], Short> {
        let b = self.take(n, what)?;
        self.acct.decoded += n as u64;
        Ok(b)
    }

    /// `n` bytes of a reserved field, booked under `label`.
    pub fn reserved(&mut self, n: usize, label: &'static str) -> Result<&'a [u8], Short> {
        let b = self.take(n, label)?;
        *self.acct.reserved.entry(label).or_default() += n as u64;
        Ok(b)
    }

    pub fn u8(&mut self, what: &'static str) -> Result<u8, Short> {
        Ok(self.bytes(1, what)?[0])
    }

    pub fn u16(&mut self, what: &'static str) -> Result<u16, Short> {
        Ok(le_u16(self.bytes(2, what)?))
    }

    pub fn u32(&mut self, what: &'static str) -> Result<u32, Short> {
        Ok(le_u32(self.bytes(4, what)?))
    }

    pub fn i32(&mut self, what: &'static str) -> Result<i32, Short> {
        Ok(le_u32(self.bytes(4, what)?) as i32)
    }

    pub fn f32(&mut self, what: &'static str) -> Result<f32, Short> {
        Ok(f32::from_bits(le_u32(self.bytes(4, what)?)))
    }

    /// Three `f32`.
    pub fn vec3(&mut self, what: &'static str) -> Result<[f32; 3], Short> {
        let b = self.bytes(12, what)?;
        Ok(vec3_at(b, 0))
    }

    /// A reserved `u8`, kept by the caller and booked under `label`.
    pub fn reserved_u8(&mut self, label: &'static str) -> Result<u8, Short> {
        Ok(self.reserved(1, label)?[0])
    }

    /// A reserved `u16`, kept by the caller and booked under `label`.
    pub fn reserved_u16(&mut self, label: &'static str) -> Result<u16, Short> {
        Ok(le_u16(self.reserved(2, label)?))
    }

    /// A reserved `u32`, kept by the caller and booked under `label`.
    pub fn reserved_u32(&mut self, label: &'static str) -> Result<u32, Short> {
        Ok(le_u32(self.reserved(4, label)?))
    }

    /// A reserved `f32`, kept by the caller and booked under `label`.
    pub fn reserved_f32(&mut self, label: &'static str) -> Result<f32, Short> {
        Ok(f32::from_bits(le_u32(self.reserved(4, label)?)))
    }

    /// A fixed-size name field of `n` bytes (Name32 for n = 32): the string up to the first NUL (all `n` bytes when
    /// there is none). The string and its NUL are decoded; the bytes after the NUL are booked as [`NAME_RESIDUE`].
    pub fn name(&mut self, n: usize, what: &'static str) -> Result<Vec<u8>, Short> {
        let b = self.take(n, what)?;
        let len = b.iter().position(|&c| c == 0).unwrap_or(n);
        let used = (len + 1).min(n);
        self.acct.decoded += used as u64;
        if n > used {
            *self.acct.reserved.entry(NAME_RESIDUE).or_default() += (n - used) as u64;
        }
        Ok(b[..len].to_vec())
    }

    /// A Name32 field.
    pub fn name32(&mut self, what: &'static str) -> Result<Vec<u8>, Short> {
        self.name(32, what)
    }
}

pub fn le_u16(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

pub fn le_u32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// The `f32` at byte `at` of `b`.
pub fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_bits(le_u32(&b[at..at + 4]))
}

/// The three `f32` at byte `at` of `b`.
pub fn vec3_at(b: &[u8], at: usize) -> [f32; 3] {
    [f32_at(b, at), f32_at(b, at + 4), f32_at(b, at + 8)]
}
