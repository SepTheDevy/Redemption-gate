//! C runtime streams over loose files (spec platform/fs §6.2-§6.5): the modes, the text-mode translation (CR LF read
//! as LF, byte 1A ends the data, LF written as CR LF), line and block reads, the end flag, seek and tell.
//!
//! These are the semantics of a **loose** file. An archive member opened by the game behaves differently (no
//! translation, other end-flag and seek results: fs §6.4, archive_lookup §7); that is the archive layer's business and
//! is deliberately not offered here, so the two cannot be mixed up.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

/// A C runtime open mode: `r`/`rt` text read, `rb` binary read, `w`/`wt` text write, `wb` binary write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CMode {
    /// A write mode: create or truncate the file.
    pub write: bool,
    /// Text mode (`r`, `rt`, `w`, `wt`); `false` for `rb`, `wb`.
    pub text: bool,
}

impl CMode {
    /// Parse a mode string. Only the six strings of §6.2 are accepted; any other string (the empty one, append,
    /// update, ...) is implementation-defined and gives `None`, i.e. no stream (the recommendation of §6.2, §11.1).
    pub fn parse(mode: &str) -> Option<CMode> {
        let (write, text) = match mode {
            "r" | "rt" => (false, true),
            "rb" => (false, false),
            "w" | "wt" => (true, true),
            "wb" => (true, false),
            _ => return None,
        };
        Some(CMode { write, text })
    }
}

const CR: u8 = 0x0D;
const LF: u8 = 0x0A;
/// Ends the data of a text stream.
const SUB: u8 = 0x1A;

/// Bytes read from the file at a time.
const CHUNK: usize = 64 * 1024;

/// Seek origins.
pub const SEEK_SET: i32 = 0;
pub const SEEK_CUR: i32 = 1;
pub const SEEK_END: i32 = 2;

/// An open C runtime stream on a loose file.
///
/// The stream has a position (a byte offset in the file), an end flag and an error indicator; reads go through a
/// buffer, writes are buffered and are in the file at the latest when the stream is closed (or dropped).
#[derive(Debug)]
pub struct CStream {
    file: File,
    mode: CMode,
    /// Position p: a byte offset in the file.
    pos: u64,
    eof: bool,
    /// The error indicator.
    error: bool,
    /// Read buffer: file bytes from `rbuf_start`.
    rbuf: Vec<u8>,
    rbuf_start: u64,
    /// Bytes written but not yet stored, to go to the file at `wbuf_start`.
    wbuf: Vec<u8>,
    wbuf_start: u64,
}

impl CStream {
    /// A stream over a file opened (and, for a write mode, truncated) by the caller.
    pub(crate) fn new(file: File, mode: CMode) -> CStream {
        CStream {
            file,
            mode,
            pos: 0,
            eof: false,
            error: false,
            rbuf: Vec::new(),
            rbuf_start: 0,
            wbuf: Vec::new(),
            wbuf_start: 0,
        }
    }

    /// The mode the stream was opened with.
    pub fn mode(&self) -> CMode {
        self.mode
    }

    /// The byte of the file at `at`, `None` at or beyond its end (a host read error counts as the end of the data and
    /// is logged).
    fn byte_at(&mut self, at: u64) -> Option<u8> {
        let in_buf = at
            .checked_sub(self.rbuf_start)
            .and_then(|i| usize::try_from(i).ok())
            .filter(|&i| i < self.rbuf.len());
        if let Some(i) = in_buf {
            return Some(self.rbuf[i]);
        }
        self.rbuf.clear();
        self.rbuf_start = at;
        let mut chunk = vec![0u8; CHUNK];
        let filled = self.file.seek(SeekFrom::Start(at)).and_then(|_| {
            loop {
                match self.file.read(&mut chunk) {
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    r => break r,
                }
            }
        });
        match filled {
            Ok(n) => {
                chunk.truncate(n);
                self.rbuf = chunk;
            }
            Err(e) => log::warn!("fs: read failed: {e}"),
        }
        self.rbuf.first().copied()
    }

    /// The next data byte from the position and the number of file bytes it takes; `None`
    /// at the end of the data (end of file; in text mode also a 1A byte, which is not consumed).
    fn next_data(&mut self) -> Option<(u8, u64)> {
        let b = self.byte_at(self.pos)?;
        if !self.mode.text {
            return Some((b, 1));
        }
        match b {
            SUB => None,
            CR if self.byte_at(self.pos + 1) == Some(LF) => Some((LF, 2)),
            _ => Some((b, 1)),
        }
    }

    /// Line read with a buffer of `buf.len()` bytes: stores the data up to and including the first LF, at most
    /// `buf.len() - 1` bytes, followed by a NUL, and returns the number of bytes stored before the NUL (a NUL byte of
    /// the data counts like any other byte). `None` when no byte can be delivered; the buffer is then unchanged and
    /// the end flag is set.
    ///
    /// A buffer of fewer than 2 bytes gets `None` and consumes nothing: position, end flag and buffer stay unchanged,
    /// also at the end of the data (crt-050..053; for 1 byte the result is implementation-defined and this is the
    /// reference's choice). A write stream gets `None` and changes nothing either (crt-054, crt-055; after a write the
    /// result is implementation-defined, and this is the recommendation of §6.3).
    pub fn read_line(&mut self, buf: &mut [u8]) -> Option<usize> {
        let room = buf.len().checked_sub(1).filter(|&r| r > 0)?;
        if self.mode.write {
            return None;
        }
        let mut n = 0;
        while n < room {
            let Some((b, used)) = self.next_data() else {
                self.eof = true;
                if n == 0 {
                    return None;
                }
                break;
            };
            self.pos += used;
            buf[n] = b;
            n += 1;
            if b == LF {
                break;
            }
        }
        buf[n] = 0;
        Some(n)
    }

    /// Block read of `count` elements of `size` bytes into `out`; `count` is limited to what `out` holds.
    /// Returns the number of complete elements. The bytes of a final incomplete element are consumed but not
    /// counted; the end flag is set when the data ended before all bytes were found. Nothing happens when `size` or
    /// `count` is 0. A write stream delivers nothing and changes nothing: buffer, position, end flag and error
    /// indicator stay as they were (crt-054, crt-058; after a write implementation-defined, as recommended in §6.3).
    pub fn read(&mut self, out: &mut [u8], size: usize, count: usize) -> usize {
        if size == 0 || count == 0 || self.mode.write {
            return 0;
        }
        let total = size * count.min(out.len() / size);
        let mut got = 0;
        while got < total {
            let Some((b, used)) = self.next_data() else {
                self.eof = true;
                break;
            };
            self.pos += used;
            out[got] = b;
            got += 1;
        }
        got / size
    }

    /// The end test: the end flag.
    pub fn eof(&self) -> bool {
        self.eof
    }

    /// The error test: the error indicator. Implementation-defined; here, as on the reference, it is set by a
    /// write on a read stream (crt-059) and not by a read on a write stream (crt-058); a host write failure sets it
    /// too. Nothing clears it.
    pub fn error(&self) -> bool {
        self.error
    }

    /// The file size as the stream sees it (pending writes included).
    fn size(&mut self) -> io::Result<u64> {
        self.flush_writes()?;
        Ok(self.file.metadata()?.len())
    }

    /// Seek by `offset` from `origin` ([`SEEK_SET`], [`SEEK_CUR`], [`SEEK_END`]): 0 on success, which clears
    /// the end flag; positions beyond the end are accepted. A negative target or an unknown origin fails with -1;
    /// the position is then kept and the end flag cleared (implementation-defined).
    pub fn seek(&mut self, offset: i64, origin: i32) -> i32 {
        let base = match origin {
            SEEK_SET => Some(0),
            SEEK_CUR => i64::try_from(self.pos).ok(),
            SEEK_END => self.size().ok().and_then(|s| i64::try_from(s).ok()),
            _ => None,
        };
        self.eof = false;
        match base
            .and_then(|b| b.checked_add(offset))
            .and_then(|p| u64::try_from(p).ok())
        {
            Some(p) => {
                if let Err(e) = self.flush_writes() {
                    log::warn!("fs: write failed: {e}");
                    self.error = true;
                }
                self.pos = p;
                0
            }
            None => -1,
        }
    }

    /// Tell: the position. For a text stream the value is implementation-defined; this is the file offset.
    pub fn tell(&self) -> i64 {
        i64::try_from(self.pos).unwrap_or(i64::MAX)
    }

    /// Write `count` elements of `size` bytes from `data`; `count` is limited to what `data` holds. A text
    /// stream stores each LF as CR LF and every other byte unchanged. Returns the number of elements written; a read
    /// stream stores nothing and returns 0, leaving position and end flag unchanged and setting the error indicator
    /// (crt-047, crt-057, crt-059).
    pub fn write(&mut self, data: &[u8], size: usize, count: usize) -> usize {
        if !self.mode.write {
            self.error = true;
            return 0;
        }
        if size == 0 || count == 0 {
            return 0;
        }
        let count = count.min(data.len() / size);
        if self.wbuf.is_empty() {
            self.wbuf_start = self.pos;
        }
        let before = self.wbuf.len();
        for &b in &data[..size * count] {
            if self.mode.text && b == LF {
                self.wbuf.push(CR);
            }
            self.wbuf.push(b);
        }
        self.pos += (self.wbuf.len() - before) as u64;
        if self.wbuf.len() >= CHUNK
            && let Err(e) = self.flush_writes()
        {
            log::warn!("fs: write failed: {e}");
            self.error = true;
            return 0;
        }
        count
    }

    fn flush_writes(&mut self) -> io::Result<()> {
        if self.wbuf.is_empty() {
            return Ok(());
        }
        self.rbuf.clear();
        self.file.seek(SeekFrom::Start(self.wbuf_start))?;
        let r = self.file.write_all(&self.wbuf);
        self.wbuf.clear();
        r
    }

    /// Close the stream: pending writes are stored. 0 on success, -1 when storing them failed.
    pub fn close(mut self) -> i32 {
        match self.flush_writes().and_then(|()| self.file.flush()) {
            Ok(()) => 0,
            Err(e) => {
                log::warn!("fs: write failed at close: {e}");
                -1
            }
        }
    }
}

impl Drop for CStream {
    fn drop(&mut self) {
        if let Err(e) = self.flush_writes() {
            log::warn!("fs: write failed at close: {e}");
        }
    }
}
