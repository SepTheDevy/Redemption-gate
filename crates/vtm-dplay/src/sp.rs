//! The TCP/IP service-provider framing of [MC-DPL4CS] 2.1 and 2.2.6: the 20-byte prefix (`size` 20 bits and
//! `token` 12 bits in one little-endian 32-bit value, then a `SOCKADDR_IN`) that precedes a message on both
//! transports. On UDP a datagram carries one message; on TCP the `size` field delimits the messages of the stream
//! ([`StreamDeframer`]).

use crate::msg::{Form, Inner, SIGNATURE};
use crate::wire::{DecodeError, DecodeResult, Reader, SockAddrIn, Writer};
use std::net::Ipv4Addr;

/// Token of a message that came from another DirectPlay machine ([MC-DPL4CS] 2.2.6).
pub const TOKEN_REMOTE: u16 = 0xFAB;
/// Token of a message meant to be passed on to the registered servers (2.2.6).
pub const TOKEN_FORWARD: u16 = 0xCAB;
/// Token of a message that came from a DirectPlay server (2.2.6).
pub const TOKEN_SERVER: u16 = 0xBAB;

/// Length of the size/token field and the SockAddr.
pub const PREFIX_LEN: usize = 20;
/// The largest value of the 20-bit size field, which counts the whole framed message.
pub const MAX_FRAMED: usize = 0x000F_FFFF;

/// The service-provider prefix of one message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpPrefix {
    pub token: u16,
    pub addr: SockAddrIn,
}

impl SpPrefix {
    /// The prefix this implementation sends: token 0xFAB, the sender's stream port, address 0.0.0.0 (the sender is
    /// always reachable at the address the message came from; README choice C3).
    pub fn local(stream_port: u16) -> Self {
        SpPrefix {
            token: TOKEN_REMOTE,
            addr: SockAddrIn::new(Ipv4Addr::UNSPECIFIED, stream_port),
        }
    }
}

/// Why a message cannot be framed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TooLarge(pub usize);

/// The prefix followed by the inner message.
pub fn frame(prefix: &SpPrefix, inner: &[u8]) -> Result<Vec<u8>, TooLarge> {
    let size = PREFIX_LEN + inner.len();
    if size > MAX_FRAMED {
        return Err(TooLarge(size));
    }
    let mut w = Writer::new();
    w.u32(size as u32 | ((prefix.token as u32) << 20));
    w.sockaddr(&prefix.addr);
    w.bytes(inner);
    Ok(w.into_vec())
}

/// Splits a framed message into its prefix and inner bytes. The size must lie between the prefix length and the
/// buffer length; bytes after `size` are ignored (README choice C4). Tokens other than the three of 2.2.6 make the
/// message malformed.
pub fn unframe(b: &[u8]) -> DecodeResult<(SpPrefix, &[u8])> {
    let mut r = Reader::new(b);
    let st = r.u32()?;
    let size = (st & 0x000F_FFFF) as usize;
    let token = (st >> 20) as u16;
    if !matches!(token, TOKEN_REMOTE | TOKEN_FORWARD | TOKEN_SERVER) {
        return Err(DecodeError::Invalid("token"));
    }
    if size < PREFIX_LEN || size > b.len() {
        return Err(DecodeError::Invalid("size"));
    }
    let addr = r.sockaddr()?;
    Ok((SpPrefix { token, addr }, &b[PREFIX_LEN..size]))
}

/// True when a framed buffer carries a system message (the signature right after the prefix, at offset 20 as in
/// 3.1.4.16.2; README choice C1 for the offset 8 named in 3.1.5).
pub fn is_system(framed: &[u8]) -> bool {
    framed.len() >= PREFIX_LEN + 4 && framed[PREFIX_LEN..PREFIX_LEN + 4] == SIGNATURE
}

/// Decodes a framed message completely.
pub fn decode(b: &[u8], no_message_id: bool) -> DecodeResult<(SpPrefix, Inner)> {
    decode_with(b, no_message_id, Form::DOCUMENTS)
}

/// [`decode`] with system messages in the given wire form.
pub fn decode_with(b: &[u8], no_message_id: bool, form: Form) -> DecodeResult<(SpPrefix, Inner)> {
    let (p, inner) = unframe(b)?;
    Ok((p, Inner::decode_with(inner, no_message_id, form)?))
}

/// Splits a TCP byte stream into framed messages by their size field. After a malformed size or token the stream
/// cannot be resynchronised; the deframer then stays failed and the connection is to be closed. It never holds more
/// than one message of at most [`MAX_FRAMED`] bytes.
#[derive(Debug, Default)]
pub struct StreamDeframer {
    buf: Vec<u8>,
    failed: bool,
}

impl StreamDeframer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    pub fn buffered(&self) -> usize {
        self.buf.len()
    }

    /// Appends received bytes and returns the complete messages they finish. Returns `Err` once the stream is
    /// malformed.
    pub fn push(&mut self, data: &[u8]) -> Result<Vec<Vec<u8>>, DecodeError> {
        if self.failed {
            return Err(DecodeError::Invalid("stream"));
        }
        let mut out = Vec::new();
        let mut data = data;
        loop {
            if self.buf.len() < 4 {
                let need = 4 - self.buf.len();
                let take = need.min(data.len());
                self.buf.extend_from_slice(&data[..take]);
                data = &data[take..];
                if self.buf.len() < 4 {
                    return Ok(out);
                }
            }
            let st = u32::from_le_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]);
            let size = (st & 0x000F_FFFF) as usize;
            let token = (st >> 20) as u16;
            if !matches!(token, TOKEN_REMOTE | TOKEN_FORWARD | TOKEN_SERVER) || size < PREFIX_LEN {
                self.failed = true;
                self.buf = Vec::new();
                return Err(DecodeError::Invalid("stream"));
            }
            let need = size - self.buf.len();
            let take = need.min(data.len());
            self.buf.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.buf.len() < size {
                return Ok(out);
            }
            out.push(std::mem::take(&mut self.buf));
        }
    }
}
