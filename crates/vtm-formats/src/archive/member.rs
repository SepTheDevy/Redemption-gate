//! The read view of an open archive member, reproduced exactly: a member has a position p, a
//! size S and an end flag; r = S − p bytes remain. A read that finds r ≤ 1 delivers nothing and sets the end flag, so
//! the last byte of a member can never be read and a read that consumes the last bytes leaves the flag clear. A seek
//! sets the flag when the new r ≤ 1 and never clears it.
//!
//! Implementation-defined points: a read at a negative position
//! (after a seek before the start) delivers nothing and sets the end flag; a line read with a buffer of fewer than 2
//! bytes delivers nothing and changes nothing; a delivered NUL byte is an ordinary byte (the position advances by every
//! byte delivered).

use std::sync::Arc;

/// Seek origins.
pub const SEEK_SET: i32 = 0;
pub const SEEK_CUR: i32 = 1;
pub const SEEK_END: i32 = 2;

/// An open archive member.
#[derive(Clone, Debug)]
pub struct MemberStream {
    data: Arc<[u8]>,
    pos: i64,
    eof: bool,
}

impl MemberStream {
    /// A member with the given stored bytes, at position 0 with the end flag clear.
    pub fn new(data: impl Into<Arc<[u8]>>) -> MemberStream {
        MemberStream {
            data: data.into(),
            pos: 0,
            eof: false,
        }
    }

    /// The member size S.
    pub fn len(&self) -> u64 {
        self.data.len() as u64
    }

    /// True for a member of 0 bytes.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// The whole stored content (independent of the position).
    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    /// r = S − p.
    fn remaining(&self) -> i64 {
        self.data.len() as i64 - self.pos
    }

    /// The readable bytes from p when r ≥ 2 and p ≥ 0; otherwise sets the end flag and gives `None`.
    fn readable(&mut self) -> Option<usize> {
        let r = self.remaining();
        if r <= 1 || self.pos < 0 {
            self.eof = true;
            return None;
        }
        Some(r as usize)
    }

    /// Block read of `count` elements of `size` bytes into `out`: returns the number k of whole elements
    /// delivered. `out` must hold at least `size × count` bytes, or as many as are delivered.
    pub fn read(&mut self, out: &mut [u8], size: usize, count: usize) -> usize {
        if size == 0 || count == 0 {
            return 0;
        }
        let Some(r) = self.readable() else {
            return 0;
        };
        let k = count.min(r / size).min(out.len() / size);
        let n = k * size;
        let p = self.pos as usize;
        out[..n].copy_from_slice(&self.data[p..p + n]);
        self.pos += n as i64;
        k
    }

    /// Line read with a buffer of `buf.len()` bytes: stores the bytes from p up to and including the first LF,
    /// at most min(n − 1, r) of them, followed by a NUL, and returns how many were stored before the NUL. `None` (no
    /// line) when r ≤ 1, which sets the end flag. Every byte is delivered unchanged (CR stays, 1A is ordinary).
    pub fn read_line(&mut self, buf: &mut [u8]) -> Option<usize> {
        let room = buf.len().checked_sub(1).filter(|&n| n > 0)?;
        let r = self.readable()?;
        let p = self.pos as usize;
        let max = room.min(r);
        let window = &self.data[p..p + max];
        let n = window
            .iter()
            .position(|&b| b == b'\n')
            .map_or(max, |i| i + 1);
        buf[..n].copy_from_slice(&window[..n]);
        buf[n] = 0;
        self.pos += n as i64;
        Some(n)
    }

    /// Seek: origin 0 (start), 1 (current), 2 (end) set p and return 1, with no range check; the end flag is set
    /// when the new r ≤ 1. Any other origin returns 0 and changes nothing.
    pub fn seek(&mut self, offset: i64, origin: i32) -> i32 {
        let base = match origin {
            SEEK_SET => 0,
            SEEK_CUR => self.pos,
            SEEK_END => self.data.len() as i64,
            _ => return 0,
        };
        self.pos = base.wrapping_add(offset);
        if self.remaining() <= 1 {
            self.eof = true;
        }
        1
    }

    /// Tell: the position p.
    pub fn tell(&self) -> i64 {
        self.pos
    }

    /// End test: the end flag.
    pub fn eof(&self) -> bool {
        self.eof
    }

    /// Write: members are read-only; 0 elements written, nothing stored.
    pub fn write(&mut self, _data: &[u8], _size: usize, _count: usize) -> usize {
        0
    }
}
