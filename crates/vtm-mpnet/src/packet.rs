//! Message runs inside a DirectPlay payload: the layout `[L][type][body]`, the
//! per-destination batching with the 450-byte flush and the guarantee mark, the cut of a received payload with
//! the engine hardening, and the types each side handles.

/// The largest payload.
pub const MAX_PAYLOAD: usize = 450;
/// The largest body.
pub const MAX_BODY: usize = 255;
/// The highest message type; type 0 or a higher one ends a payload.
pub const MAX_TYPE: u8 = 0x53;
/// The type of DirectPlay's system events in the original's handlers; never on the wire.
pub const TYPE_EVENT: u8 = 0x01;

/// One game message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Msg {
    pub ty: u8,
    pub body: Vec<u8>,
}

impl Msg {
    pub fn new(ty: u8, body: Vec<u8>) -> Self {
        Msg { ty, body }
    }

    /// The message's run `[L][type][body]`; `None` for a body over 255 bytes.
    pub fn run(&self) -> Option<Vec<u8>> {
        if self.body.len() > MAX_BODY {
            return None;
        }
        let mut v = Vec::with_capacity(self.body.len() + 2);
        v.push(self.body.len() as u8);
        v.push(self.ty);
        v.extend_from_slice(&self.body);
        Some(v)
    }
}

/// Which side receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Host,
    Client,
}

/// The types the host handles.
pub const HOST_TYPES: [u8; 29] = [
    0x01, 0x07, 0x08, 0x0a, 0x0e, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x1a, 0x1d, 0x1e,
    0x27, 0x2d, 0x30, 0x31, 0x34, 0x36, 0x38, 0x3b, 0x3d, 0x40, 0x43, 0x49, 0x52,
];

/// Whether a side handles a type.
pub fn handles(side: Side, ty: u8) -> bool {
    match side {
        Side::Host => HOST_TYPES.contains(&ty),
        Side::Client => matches!(ty,
            0x01 | 0x03..=0x06 | 0x08..=0x10 | 0x13..=0x17 | 0x19..=0x1c | 0x1f..=0x26 | 0x28..=0x2e
            | 0x31..=0x33 | 0x35..=0x38 | 0x3c | 0x3e | 0x3f | 0x41..=0x48 | 0x4b | 0x4c | 0x4f..=0x53),
    }
}

/// How a cut ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutEnd {
    /// The run ended with the payload.
    End,
    /// Type 0 or a type above 0x53 ended the payload (it and the rest dropped).
    BadType(u8),
    /// A message ran past the end (dropped with the rest, §4.2).
    PastEnd,
    /// A single byte was left at the end (dropped, §4.2).
    StrayByte,
    /// The payload is longer than 450 bytes and dropped whole.
    TooLong,
}

/// The messages of a payload as the cut finds them, before the type filter: every message of a valid type, type-1
/// messages included, and how the cut ended.
pub fn cut_all(payload: &[u8]) -> (Vec<Msg>, CutEnd) {
    let mut out = Vec::new();
    if payload.len() > MAX_PAYLOAD {
        return (out, CutEnd::TooLong);
    }
    let mut i = 0;
    loop {
        let rest = payload.len() - i;
        if rest == 0 {
            return (out, CutEnd::End);
        }
        if rest == 1 {
            return (out, CutEnd::StrayByte);
        }
        let l = usize::from(payload[i]);
        let ty = payload[i + 1];
        if ty == 0 || ty > MAX_TYPE {
            return (out, CutEnd::BadType(ty));
        }
        if 2 + l > rest {
            return (out, CutEnd::PastEnd);
        }
        out.push(Msg::new(ty, payload[i + 2..i + 2 + l].to_vec()));
        i += 2 + l;
    }
}

/// The messages of a received payload that `side` handles, in order: type 1 inside a payload is ignored,
/// a type the side does not handle is skipped, the cut goes on after both.
pub fn cut(payload: &[u8], side: Side) -> Vec<Msg> {
    cut_all(payload)
        .0
        .into_iter()
        .filter(|m| m.ty != TYPE_EVENT && handles(side, m.ty))
        .collect()
}

/// One payload to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payload {
    pub bytes: Vec<u8>,
    /// Sent guaranteed when any message in it was queued guaranteed.
    pub guaranteed: bool,
    /// The number of messages in it.
    pub messages: usize,
}

#[derive(Debug, Clone, Default)]
struct Buffer {
    bytes: Vec<u8>,
    guaranteed: bool,
    messages: usize,
}

impl Buffer {
    fn take(&mut self) -> Option<Payload> {
        if self.bytes.is_empty() {
            return None;
        }
        let b = std::mem::take(self);
        Some(Payload {
            bytes: b.bytes,
            guaranteed: b.guaranteed,
            messages: b.messages,
        })
    }
}

/// The outgoing buffers of one side: index 0 is a client's one buffer to the host; on the host indexes 1 … 7
/// are the client slots.
#[derive(Debug, Clone, Default)]
pub struct Outbox {
    bufs: [Buffer; 8],
}

impl Outbox {
    pub fn new() -> Self {
        Outbox::default()
    }

    /// Queues a message to destination `dest` (0 … 7). When the buffer's bytes plus the message would pass 450
    /// bytes, the buffer is returned as a payload to send at once. A body over 255 bytes is not queued.
    pub fn queue(&mut self, dest: usize, m: &Msg, guaranteed: bool) -> Option<Payload> {
        let run = m.run()?;
        let b = self.bufs.get_mut(dest)?;
        let flushed = if b.bytes.len() + run.len() > MAX_PAYLOAD {
            b.take()
        } else {
            None
        };
        b.bytes.extend_from_slice(&run);
        b.messages += 1;
        b.guaranteed |= guaranteed;
        flushed
    }

    /// The flush at the start of a net update: every non-empty buffer whose destination `in_use` says is in use, in
    /// destination order, each emptied.
    pub fn flush(&mut self, in_use: impl Fn(usize) -> bool) -> Vec<(usize, Payload)> {
        let mut out = Vec::new();
        for (i, b) in self.bufs.iter_mut().enumerate() {
            if in_use(i)
                && let Some(p) = b.take()
            {
                out.push((i, p));
            }
        }
        out
    }

    /// Empties a buffer (a freed slot, §3.1: an engine MUST).
    pub fn clear(&mut self, dest: usize) {
        if let Some(b) = self.bufs.get_mut(dest) {
            *b = Buffer::default();
        }
    }

    /// Whether every buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.bufs.iter().all(|b| b.bytes.is_empty())
    }
}

/// A message to a player in no slot: sent at once, alone in its payload.
pub fn alone(m: &Msg, guaranteed: bool) -> Option<Payload> {
    Some(Payload {
        bytes: m.run()?,
        guaranteed,
        messages: 1,
    })
}
