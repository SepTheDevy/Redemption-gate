//! Wire primitives: little-endian readers and writers, GUIDs, `SOCKADDR_IN` and null-terminated UTF-16 strings
//! ([MC-DPL4CS] 2.2 and 2.2.1).

use std::fmt;
use std::net::{Ipv4Addr, SocketAddrV4};

/// Why a byte sequence is not a valid structure or message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// A field reaches past the end of the buffer.
    Truncated,
    /// A signature, size or other fixed field has a value the documents forbid.
    Invalid(&'static str),
    /// A command value that no section of [MC-DPL4CS] 2.2.6 lists.
    UnknownCommand(u16),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::Truncated => write!(f, "truncated"),
            DecodeError::Invalid(what) => write!(f, "invalid {what}"),
            DecodeError::UnknownCommand(c) => write!(f, "unknown command {c:#06x}"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Result of every decoder in this crate.
pub type DecodeResult<T> = Result<T, DecodeError>;

/// A bounds-checked little-endian cursor over a byte slice.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Reader { buf, pos: 0 }
    }

    /// A reader positioned at `offset` of the same buffer.
    pub fn at(buf: &'a [u8], offset: usize) -> DecodeResult<Self> {
        if offset > buf.len() {
            return Err(DecodeError::Truncated);
        }
        Ok(Reader { buf, pos: offset })
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    pub fn bytes(&mut self, n: usize) -> DecodeResult<&'a [u8]> {
        if n > self.remaining() {
            return Err(DecodeError::Truncated);
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    pub fn rest(&mut self) -> &'a [u8] {
        let s = &self.buf[self.pos..];
        self.pos = self.buf.len();
        s
    }

    pub fn u8(&mut self) -> DecodeResult<u8> {
        Ok(self.bytes(1)?[0])
    }

    pub fn u16(&mut self) -> DecodeResult<u16> {
        let b = self.bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn u32(&mut self) -> DecodeResult<u32> {
        let b = self.bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn guid(&mut self) -> DecodeResult<Guid> {
        let mut g = [0u8; 16];
        g.copy_from_slice(self.bytes(16)?);
        Ok(Guid(g))
    }

    pub fn sockaddr(&mut self) -> DecodeResult<SockAddrIn> {
        SockAddrIn::decode(self)
    }

    /// A null-terminated UTF-16LE string starting at the cursor; the cursor ends after the terminator.
    pub fn wstr(&mut self) -> DecodeResult<WStr> {
        let mut units = Vec::new();
        loop {
            let u = self.u16()?;
            if u == 0 {
                return Ok(WStr(units));
            }
            units.push(u);
        }
    }

    /// `n` little-endian 32-bit values.
    pub fn u32s(&mut self, n: usize) -> DecodeResult<Vec<u32>> {
        if n.checked_mul(4).is_none_or(|b| b > self.remaining()) {
            return Err(DecodeError::Truncated);
        }
        (0..n).map(|_| self.u32()).collect()
    }
}

/// The string at `offset` of `buf` (an offset of zero means no string, as the documents state for every offset
/// field that may be zero).
pub fn wstr_at(buf: &[u8], offset: u32) -> DecodeResult<Option<WStr>> {
    if offset == 0 {
        return Ok(None);
    }
    Ok(Some(Reader::at(buf, offset as usize)?.wstr()?))
}

/// `size` bytes at `offset` of `buf`.
pub fn bytes_at(buf: &[u8], offset: u32, size: u32) -> DecodeResult<Vec<u8>> {
    let start = offset as usize;
    let end = start
        .checked_add(size as usize)
        .ok_or(DecodeError::Truncated)?;
    if end > buf.len() {
        return Err(DecodeError::Truncated);
    }
    Ok(buf[start..end].to_vec())
}

/// A growable little-endian writer.
#[derive(Debug, Default, Clone)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Writer { buf: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.buf.push(v);
        self
    }

    pub fn u16(&mut self, v: u16) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn bytes(&mut self, v: &[u8]) -> &mut Self {
        self.buf.extend_from_slice(v);
        self
    }

    pub fn guid(&mut self, g: &Guid) -> &mut Self {
        self.bytes(&g.0)
    }

    pub fn sockaddr(&mut self, a: &SockAddrIn) -> &mut Self {
        a.encode(self);
        self
    }

    /// The string and its terminator.
    pub fn wstr(&mut self, s: &WStr) -> &mut Self {
        for u in &s.0 {
            self.u16(*u);
        }
        self.u16(0)
    }

    pub fn u32s(&mut self, v: &[u32]) -> &mut Self {
        for x in v {
            self.u32(*x);
        }
        self
    }

    /// Overwrites the 32-bit value at `pos` (used for offsets that are known only after the variable part).
    pub fn patch_u32(&mut self, pos: usize, v: u32) {
        self.buf[pos..pos + 4].copy_from_slice(&v.to_le_bytes());
    }

    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }
}

/// A GUID in its wire order: Data1 (u32), Data2 (u16) and Data3 (u16) little-endian, then the eight bytes of Data4
/// ([MS-DTYP] GUID packet representation, referenced by [MC-DPL4CS] 2.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Guid(pub [u8; 16]);

impl Guid {
    pub const NULL: Guid = Guid([0; 16]);

    pub fn from_fields(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> Self {
        let mut g = [0u8; 16];
        g[0..4].copy_from_slice(&d1.to_le_bytes());
        g[4..6].copy_from_slice(&d2.to_le_bytes());
        g[6..8].copy_from_slice(&d3.to_le_bytes());
        g[8..16].copy_from_slice(&d4);
        Guid(g)
    }

    /// Parses the curly-braced form `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.strip_prefix('{')?.strip_suffix('}')?;
        let parts: Vec<&str> = s.split('-').collect();
        if parts.len() != 5
            || [8, 4, 4, 4, 12]
                .iter()
                .zip(&parts)
                .any(|(n, p)| p.len() != *n)
        {
            return None;
        }
        let d1 = u32::from_str_radix(parts[0], 16).ok()?;
        let d2 = u16::from_str_radix(parts[1], 16).ok()?;
        let d3 = u16::from_str_radix(parts[2], 16).ok()?;
        let tail = format!("{}{}", parts[3], parts[4]);
        let mut d4 = [0u8; 8];
        for (i, b) in d4.iter_mut().enumerate() {
            *b = u8::from_str_radix(tail.get(i * 2..i * 2 + 2)?, 16).ok()?;
        }
        Some(Guid::from_fields(d1, d2, d3, d4))
    }

    /// A random GUID with the version-4 and variant bits set, from the caller's generator.
    pub fn random(rng: &mut crate::rng::Rng) -> Self {
        let mut g = [0u8; 16];
        g[0..8].copy_from_slice(&rng.next_u64().to_le_bytes());
        g[8..16].copy_from_slice(&rng.next_u64().to_le_bytes());
        g[7] = (g[7] & 0x0F) | 0x40;
        g[8] = (g[8] & 0x3F) | 0x80;
        Guid(g)
    }
}

impl fmt::Display for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let g = &self.0;
        let d1 = u32::from_le_bytes([g[0], g[1], g[2], g[3]]);
        let d2 = u16::from_le_bytes([g[4], g[5]]);
        let d3 = u16::from_le_bytes([g[6], g[7]]);
        write!(f, "{{{d1:08X}-{d2:04X}-{d3:04X}-{:02X}{:02X}-", g[8], g[9])?;
        for b in &g[10..16] {
            write!(f, "{b:02X}")?;
        }
        write!(f, "}}")
    }
}

impl fmt::Debug for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// The address family value that [MC-DPL4CS] 2.2.1 requires.
pub const AF_INET: u16 = 2;

/// `SOCKADDR_IN` ([MC-DPL4CS] 2.2.1): 16 bytes. The family is little-endian (2.2.1 describes the structure as laid
/// out by a little-endian machine); the port and the address are kept in network byte order, as the sockets API that
/// [SOCKADDR] describes stores them (README choice C2, question Q2601). The padding is kept so that a decoded
/// structure encodes to the same bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SockAddrIn {
    pub family: u16,
    pub port: u16,
    pub addr: Ipv4Addr,
    pub padding: [u8; 8],
}

impl SockAddrIn {
    pub const LEN: usize = 16;

    pub fn new(addr: Ipv4Addr, port: u16) -> Self {
        SockAddrIn {
            family: AF_INET,
            port,
            addr,
            padding: [0; 8],
        }
    }

    pub fn from_socket(a: SocketAddrV4) -> Self {
        Self::new(*a.ip(), a.port())
    }

    pub fn socket(&self) -> SocketAddrV4 {
        SocketAddrV4::new(self.addr, self.port)
    }

    pub fn encode(&self, w: &mut Writer) {
        w.u16(self.family);
        w.bytes(&self.port.to_be_bytes());
        w.bytes(&self.addr.octets());
        w.bytes(&self.padding);
    }

    pub fn decode(r: &mut Reader<'_>) -> DecodeResult<Self> {
        let family = r.u16()?;
        let p = r.bytes(2)?;
        let port = u16::from_be_bytes([p[0], p[1]]);
        let a = r.bytes(4)?;
        let addr = Ipv4Addr::new(a[0], a[1], a[2], a[3]);
        let mut padding = [0u8; 8];
        padding.copy_from_slice(r.bytes(8)?);
        Ok(SockAddrIn {
            family,
            port,
            addr,
            padding,
        })
    }
}

/// A UTF-16 string as the documents transmit it (ended by a zero character), held without its terminator.
#[derive(Clone, PartialEq, Eq, Hash, Default)]
pub struct WStr(pub Vec<u16>);

impl WStr {
    pub fn new(s: &str) -> Self {
        WStr(s.encode_utf16().collect())
    }

    /// Bytes on the wire, terminator included.
    pub fn wire_len(&self) -> usize {
        (self.0.len() + 1) * 2
    }

    pub fn to_string_lossy(&self) -> String {
        String::from_utf16_lossy(&self.0)
    }
}

impl fmt::Debug for WStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.to_string_lossy())
    }
}

impl From<&str> for WStr {
    fn from(s: &str) -> Self {
        WStr::new(s)
    }
}

/// Wire length of an optional string (zero when absent).
pub fn opt_wire_len(s: &Option<WStr>) -> usize {
    s.as_ref().map_or(0, WStr::wire_len)
}
