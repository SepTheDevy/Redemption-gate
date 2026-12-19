//! The DirectPlay 4 reliable protocol ([MC-DPL4R]): the player indexes header (2.2.1), the Data, ACK and NACK frames
//! (2.2.2 – 2.2.4) and a sans-IO link ([`Link`]) that sends guaranteed and non-guaranteed messages over a lossy
//! datagram path with a window of 24 message ids, acknowledgements, retries and reassembly (section 3).
//!
//! The choices where the document is silent or contradicts itself are README choices R1 – R15.

use crate::wire::{DecodeError, DecodeResult, Reader, Writer};
use std::collections::{BTreeMap, VecDeque};

/// Frame flag bits (2.2.2).
pub mod flags {
    pub const EXT: u8 = 0x80;
    pub const BIG: u8 = 0x40;
    pub const CMD: u8 = 0x20;
    pub const STA: u8 = 0x10;
    pub const EOM: u8 = 0x08;
    pub const SAK: u8 = 0x04;
    pub const ACK: u8 = 0x02;
    pub const RLY: u8 = 0x01;
}

/// The window: at most 24 messageids may be unacknowledged on a link at a time ([MC-DPL4R] 2.2.2).
pub const WINDOW: u8 = 24;

/// Encodes a player index (0 ..= 0xFFFF) in one to three bytes (2.2.1).
pub fn encode_index(w: &mut Writer, index: u16) {
    let v = index as u32;
    if v < 0x80 {
        w.u8(v as u8);
    } else if v < 0x4000 {
        w.u8((v & 0x7F) as u8 | 0x80).u8((v >> 7) as u8);
    } else {
        w.u8((v & 0x7F) as u8 | 0x80)
            .u8(((v >> 7) & 0x7F) as u8 | 0x80)
            .u8((v >> 14) as u8);
    }
}

/// Decodes a player index; a third byte with its high bit set or a value above 0xFFFF is malformed.
pub fn decode_index(r: &mut Reader<'_>) -> DecodeResult<u16> {
    let b0 = r.u8()? as u32;
    if b0 & 0x80 == 0 {
        return Ok(b0 as u16);
    }
    let b1 = r.u8()? as u32;
    if b1 & 0x80 == 0 {
        return Ok(((b0 & 0x7F) | (b1 << 7)) as u16);
    }
    let b2 = r.u8()? as u32;
    if b2 & 0x80 != 0 {
        return Err(DecodeError::Invalid("player index continuation"));
    }
    let v = (b0 & 0x7F) | ((b1 & 0x7F) << 7) | (b2 << 14);
    if v > 0xFFFF {
        return Err(DecodeError::Invalid("player index value"));
    }
    Ok(v as u16)
}

/// One frame after the player indexes header. `flags` is kept raw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// 2.2.2. `ext` is the extended flags byte and NACK mask when the EXT bit is set (the link drops such frames, as
    /// 2.2.2 requires for a frame that also has EXT).
    Data {
        flags: u8,
        message_id: u8,
        sequence: u8,
        serial: u8,
        ext: Option<(u8, Vec<u8>)>,
        data: Vec<u8>,
    },
    /// 2.2.4.
    Ack {
        flags: u8,
        message_id: u8,
        sequence: u8,
        serial: u8,
        bytes_received: u32,
        tick_count: u32,
    },
    /// 2.2.3: flags with ACK and EXT, the extended flags byte (nNACK in bits 5–6), then the fields.
    Nack {
        flags: u8,
        ext: u8,
        message_id: u8,
        sequence: u8,
        bytes_received: u32,
        tick_count: u32,
        mask: Vec<u8>,
    },
}

fn nack_len(ext: u8) -> usize {
    ((ext >> 5) & 3) as usize
}

impl Frame {
    pub fn encode(&self, w: &mut Writer) {
        match self {
            Frame::Data {
                flags,
                message_id,
                sequence,
                serial,
                ext,
                data,
            } => {
                w.u8(*flags).u8(*message_id).u8(*sequence).u8(*serial);
                if let Some((x, mask)) = ext {
                    w.u8(*x).bytes(mask);
                }
                w.bytes(data);
            }
            Frame::Ack {
                flags,
                message_id,
                sequence,
                serial,
                bytes_received,
                tick_count,
            } => {
                w.u8(*flags)
                    .u8(*message_id)
                    .u8(*sequence)
                    .u8(*serial)
                    .u32(*bytes_received)
                    .u32(*tick_count);
            }
            Frame::Nack {
                flags,
                ext,
                message_id,
                sequence,
                bytes_received,
                tick_count,
                mask,
            } => {
                w.u8(*flags)
                    .u8(*ext)
                    .u8(*message_id)
                    .u8(*sequence)
                    .u32(*bytes_received)
                    .u32(*tick_count);
                w.bytes(mask);
            }
        }
    }

    /// Decodes by the frame-type table of section 2: ACK set → ACK frame (NACK frame when EXT is also set), ACK
    /// clear → Data frame.
    pub fn decode(r: &mut Reader<'_>) -> DecodeResult<Self> {
        let f = r.u8()?;
        if f & flags::ACK != 0 {
            if f & flags::EXT != 0 {
                let ext = r.u8()?;
                let message_id = r.u8()?;
                let sequence = r.u8()?;
                let bytes_received = r.u32()?;
                let tick_count = r.u32()?;
                let mask = r.bytes(nack_len(ext))?.to_vec();
                Ok(Frame::Nack {
                    flags: f,
                    ext,
                    message_id,
                    sequence,
                    bytes_received,
                    tick_count,
                    mask,
                })
            } else {
                Ok(Frame::Ack {
                    flags: f,
                    message_id: r.u8()?,
                    sequence: r.u8()?,
                    serial: r.u8()?,
                    bytes_received: r.u32()?,
                    tick_count: r.u32()?,
                })
            }
        } else {
            let message_id = r.u8()?;
            let sequence = r.u8()?;
            let serial = r.u8()?;
            let ext = if f & flags::EXT != 0 {
                let x = r.u8()?;
                Some((x, r.bytes(nack_len(x))?.to_vec()))
            } else {
                None
            };
            Ok(Frame::Data {
                flags: f,
                message_id,
                sequence,
                serial,
                ext,
                data: r.rest().to_vec(),
            })
        }
    }
}

/// A frame with its player indexes header: what one datagram of the reliable protocol carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datagram {
    pub from_index: u16,
    pub to_index: u16,
    pub frame: Frame,
}

impl Datagram {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::new();
        encode_index(&mut w, self.from_index);
        encode_index(&mut w, self.to_index);
        self.frame.encode(&mut w);
        w.into_vec()
    }

    pub fn decode(b: &[u8]) -> DecodeResult<Self> {
        let mut r = Reader::new(b);
        let from_index = decode_index(&mut r)?;
        let to_index = decode_index(&mut r)?;
        let frame = Frame::decode(&mut r)?;
        Ok(Datagram {
            from_index,
            to_index,
            frame,
        })
    }

    /// Bytes of the frame without the indexes header (what 3.1.5.4 counts as received).
    pub fn frame_len(b: &[u8]) -> usize {
        let mut r = Reader::new(b);
        let a = decode_index(&mut r).is_ok() && decode_index(&mut r).is_ok();
        if a { r.remaining() } else { 0 }
    }
}

/// Parameters of a link (all have defaults from [MC-DPL4R] where it gives a value).
#[derive(Debug, Clone)]
pub struct ReliableConfig {
    /// Largest Data field of one frame.
    pub max_frame_data: usize,
    /// Largest number of frames of one message (bounded below 128 so that sequence numbers stay unambiguous).
    pub max_frames: usize,
    /// Retry timeout before any round trip was measured (3.1.2 allows one second as the first value).
    pub initial_rto_ms: u64,
    pub min_rto_ms: u64,
    pub max_rto_ms: u64,
    /// A guaranteed message is abandoned (and the link reported failed) after this many retries once
    /// `give_up_ms` have also passed since its first transmission (the Packetize Timer rule of [MC-DPL4CS] 3.1.6.1).
    pub max_retries: u32,
    pub give_up_ms: u64,
    /// How long a missing message id blocks in-order delivery of later guaranteed messages before it is taken for a
    /// lost non-guaranteed message (README choice R7).
    pub reorder_wait_ms: u64,
    /// Deliver guaranteed messages as they complete (the NO session flag).
    pub no_preserve_order: bool,
    /// Send NACK frames (the Windows implementation does not; [MC-DPL4R] <2>).
    pub send_nacks: bool,
    /// Set SAK on every n-th frame of a multi-frame guaranteed message.
    pub sak_every: usize,
    /// When set, links are [`MessageLink`]s with these parameters instead of [`Link`]s.
    pub per_message: Option<PerMessageConfig>,
}

impl Default for ReliableConfig {
    fn default() -> Self {
        ReliableConfig {
            max_frame_data: 1400,
            max_frames: 127,
            initial_rto_ms: 1000,
            min_rto_ms: 20,
            max_rto_ms: 5000,
            max_retries: 16,
            give_up_ms: 60_000,
            reorder_wait_ms: 3000,
            no_preserve_order: false,
            send_nacks: false,
            sak_every: 8,
            per_message: None,
        }
    }
}

/// A message the link delivered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
    pub from_index: u16,
    pub to_index: u16,
    pub reliable: bool,
    pub data: Vec<u8>,
}

/// Why a send was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendError {
    TooLarge(usize),
}

#[derive(Debug)]
struct OutFrame {
    seq: u8,
    data: Vec<u8>,
    flags: u8,
    acked: bool,
    serial: u8,
    sent_at: u64,
}

#[derive(Debug)]
struct OutMsg {
    id: u8,
    from: u16,
    to: u16,
    frames: Vec<OutFrame>,
    next_serial: u8,
    first_sent: u64,
    retries: u32,
    deadline: u64,
}

#[derive(Debug)]
struct Queued {
    data: Vec<u8>,
    reliable: bool,
    from: u16,
    to: u16,
}

#[derive(Debug, Default)]
struct RecvMsg {
    reliable: bool,
    from: u16,
    to: u16,
    start: Option<u8>,
    end: Option<u8>,
    frames: BTreeMap<u8, Vec<u8>>,
    bytes: usize,
    ack_pending: bool,
    ack_serial: u8,
}

impl RecvMsg {
    /// The frames from STA to EOM, when all are present.
    fn complete(&self) -> Option<Vec<u8>> {
        let (s, e) = (self.start?, self.end?);
        let n = e.wrapping_sub(s) as usize + 1;
        if self.frames.len() != n {
            return None;
        }
        let mut out = Vec::with_capacity(self.bytes);
        for i in 0..n {
            out.extend_from_slice(self.frames.get(&s.wrapping_add(i as u8))?);
        }
        Some(out)
    }

    /// The last sequence number of the contiguous run that starts at STA.
    fn prefix_end(&self) -> Option<u8> {
        let s = self.start?;
        let mut last = None;
        for i in 0..=255u8 {
            let q = s.wrapping_add(i);
            if !self.frames.contains_key(&q) {
                break;
            }
            last = Some(q);
            if Some(q) == self.end {
                break;
            }
        }
        last
    }
}

#[derive(Debug)]
enum Slot {
    /// Nothing received for this message id yet; `gap_since` is when a later id first got a frame.
    Empty {
        gap_since: Option<u64>,
    },
    Receiving(RecvMsg),
    /// A complete guaranteed message waiting for its predecessors; `data` is None when it was already delivered
    /// (NO session flag) and only its acknowledgement waits.
    Complete {
        from: u16,
        to: u16,
        end: Option<u8>,
        serial: u8,
        data: Option<Vec<u8>>,
    },
    /// Settled: delivered, or abandoned (`expired`). `end` is kept for re-acknowledging duplicates.
    Done {
        reliable: bool,
        expired: bool,
        end: Option<u8>,
        from: u16,
        to: u16,
    },
}

#[derive(Debug, Clone, Copy)]
enum History {
    Delivered {
        reliable: bool,
        end: Option<u8>,
        from: u16,
        to: u16,
    },
    /// Taken for a lost non-guaranteed message; a late guaranteed frame for it is still accepted (R8).
    Expired,
}

/// The state of one link (one remote datagram address).
#[derive(Debug)]
pub struct Link {
    cfg: ReliableConfig,
    // Sending.
    next_id: u8,
    next_seq: u8,
    queue: VecDeque<Queued>,
    outstanding: Vec<OutMsg>,
    srtt: Option<f64>,
    rttvar: f64,
    failed: bool,
    // Receiving.
    base: u8,
    slots: VecDeque<Slot>,
    history: VecDeque<(u8, History)>,
    late: Vec<(u8, RecvMsg)>,
    bytes_received: u32,
    last_seq: Option<u8>,
    // Output.
    tx: VecDeque<Datagram>,
    deliveries: VecDeque<Delivery>,
}

fn rel(a: u8, base: u8) -> u8 {
    a.wrapping_sub(base)
}

/// Ids below the window that still have a history entry.
const HISTORY_FROM: u8 = 0u8.wrapping_sub(WINDOW);

impl Link {
    pub fn new(cfg: ReliableConfig) -> Self {
        let slots = (0..WINDOW)
            .map(|_| Slot::Empty { gap_since: None })
            .collect();
        Link {
            cfg,
            // Both counters begin at 1: sequence numbers (3.1.3) and messageids (2.2.2).
            next_id: 1,
            next_seq: 1,
            queue: VecDeque::new(),
            outstanding: Vec::new(),
            srtt: None,
            rttvar: 0.0,
            failed: false,
            base: 1,
            slots,
            history: VecDeque::new(),
            late: Vec::new(),
            bytes_received: 0,
            last_seq: None,
            tx: VecDeque::new(),
            deliveries: VecDeque::new(),
        }
    }

    /// True once a guaranteed message was abandoned.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Largest message the link accepts.
    pub fn max_message(&self) -> usize {
        self.cfg.max_frame_data * self.cfg.max_frames
    }

    /// Messages waiting for the window, not yet sent in any frame (the send queue).
    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// Drops the messages still waiting for the window; frames already sent stay in flight.
    pub fn cancel_queued(&mut self) {
        self.queue.clear();
    }

    /// Guaranteed messages sent and not yet acknowledged, plus queued ones.
    pub fn unacknowledged(&self) -> usize {
        self.outstanding.len() + self.queue.iter().filter(|q| q.reliable).count()
    }

    /// Bytes of messages and frames held, for the bounded-memory checks.
    pub fn held_bytes(&self) -> usize {
        let q: usize = self.queue.iter().map(|m| m.data.len()).sum();
        let o: usize = self
            .outstanding
            .iter()
            .flat_map(|m| m.frames.iter())
            .map(|f| f.data.len())
            .sum();
        let r: usize = self
            .slots
            .iter()
            .map(|s| match s {
                Slot::Receiving(m) => m.bytes,
                Slot::Complete { data: Some(d), .. } => d.len(),
                _ => 0,
            })
            .sum();
        let l: usize = self.late.iter().map(|(_, m)| m.bytes).sum();
        q + o + r + l
    }

    /// How long a missing id blocks: the configured floor, or four retry timeouts of this link when that is longer
    /// (R7).
    pub fn gap_wait(&self) -> u64 {
        self.cfg.reorder_wait_ms.max(4 * self.rto())
    }

    /// The current retry timeout: average round trip plus three deviations (3.1.2), clamped.
    pub fn rto(&self) -> u64 {
        match self.srtt {
            None => self.cfg.initial_rto_ms,
            Some(s) => ((s + 3.0 * self.rttvar).ceil() as u64)
                .clamp(self.cfg.min_rto_ms, self.cfg.max_rto_ms),
        }
    }

    pub fn send(
        &mut self,
        now: u64,
        data: Vec<u8>,
        reliable: bool,
        from: u16,
        to: u16,
    ) -> Result<(), SendError> {
        if data.len() > self.max_message() {
            return Err(SendError::TooLarge(data.len()));
        }
        if self.failed {
            return Ok(());
        }
        self.queue.push_back(Queued {
            data,
            reliable,
            from,
            to,
        });
        self.admit(now);
        Ok(())
    }

    fn oldest_outstanding(&self) -> Option<u8> {
        let floor = self.next_id.wrapping_sub(WINDOW);
        self.outstanding
            .iter()
            .map(|m| m.id)
            .min_by_key(|id| rel(*id, floor))
    }

    /// Starts queued messages while the window allows (R3).
    fn admit(&mut self, now: u64) {
        while !self.queue.is_empty() {
            if let Some(oldest) = self.oldest_outstanding()
                && rel(self.next_id, oldest) >= WINDOW
            {
                return;
            }
            // Keep the frames in flight within half the 8-bit sequence space, so that sequence numbers on the link
            // stay unambiguous (R3).
            let chunk = self.cfg.max_frame_data.max(1);
            let needed = self
                .queue
                .front()
                .map_or(1, |q| q.data.len().div_ceil(chunk).max(1));
            let floor = self.next_seq.wrapping_sub(128);
            let oldest = self
                .outstanding
                .iter()
                .flat_map(|m| m.frames.iter())
                .filter(|f| !f.acked)
                .map(|f| rel(f.seq, floor))
                .min();
            if let Some(o) = oldest
                && (128 - o as usize) + needed > 120
            {
                return;
            }
            let Some(q) = self.queue.pop_front() else {
                return;
            };
            let id = self.next_id;
            self.next_id = self.next_id.wrapping_add(1);
            let chunk = self.cfg.max_frame_data.max(1);
            let pieces: Vec<&[u8]> = if q.data.is_empty() {
                vec![&[][..]]
            } else {
                q.data.chunks(chunk).collect()
            };
            let n = pieces.len();
            let mut msg = OutMsg {
                id,
                from: q.from,
                to: q.to,
                frames: Vec::with_capacity(n),
                next_serial: 0,
                first_sent: now,
                retries: 0,
                deadline: 0,
            };
            for (i, p) in pieces.into_iter().enumerate() {
                let mut f = flags::CMD;
                if i == 0 {
                    f |= flags::STA;
                }
                if i + 1 == n {
                    f |= flags::EOM;
                }
                if q.reliable {
                    f |= flags::RLY;
                    if i + 1 != n && self.cfg.sak_every > 0 && (i + 1) % self.cfg.sak_every == 0 {
                        f |= flags::SAK;
                    }
                }
                let seq = self.next_seq;
                self.next_seq = self.next_seq.wrapping_add(1);
                // Serial numbers (2.2.2): a single-frame message counts its transmissions; a multi-frame message
                // counts every frame sent, retries included.
                let serial = msg.next_serial;
                msg.next_serial = msg.next_serial.wrapping_add(1);
                self.tx.push_back(Datagram {
                    from_index: q.from,
                    to_index: q.to,
                    frame: Frame::Data {
                        flags: f,
                        message_id: id,
                        sequence: seq,
                        serial,
                        ext: None,
                        data: p.to_vec(),
                    },
                });
                msg.frames.push(OutFrame {
                    seq,
                    data: p.to_vec(),
                    flags: f,
                    acked: false,
                    serial,
                    sent_at: now,
                });
            }
            if q.reliable {
                msg.deadline = now + self.rto();
                self.outstanding.push(msg);
            }
        }
    }

    pub fn poll_transmit(&mut self) -> Option<Datagram> {
        self.tx.pop_front()
    }

    pub fn poll_delivery(&mut self) -> Option<Delivery> {
        self.deliveries.pop_front()
    }

    pub fn next_timeout(&self) -> Option<u64> {
        let send = self.outstanding.iter().map(|m| m.deadline).min();
        // Only the first blocking slot that the walk reaches can expire.
        let mut gap = None;
        for s in &self.slots {
            match s {
                Slot::Done { .. } | Slot::Complete { .. } => continue,
                Slot::Receiving(m) if !m.reliable => continue,
                Slot::Empty { gap_since: Some(t) } => {
                    gap = Some(t + self.gap_wait());
                    break;
                }
                _ => break,
            }
        }
        match (send, gap) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn retransmit(tx: &mut VecDeque<Datagram>, m: &mut OutMsg, now: u64, only: Option<&[u8]>) {
        for f in m.frames.iter_mut().filter(|f| !f.acked) {
            if let Some(list) = only
                && !list.contains(&f.seq)
            {
                continue;
            }
            f.serial = m.next_serial;
            m.next_serial = m.next_serial.wrapping_add(1);
            f.sent_at = now;
            tx.push_back(Datagram {
                from_index: m.from,
                to_index: m.to,
                frame: Frame::Data {
                    flags: f.flags | flags::SAK,
                    message_id: m.id,
                    sequence: f.seq,
                    serial: f.serial,
                    ext: None,
                    data: f.data.clone(),
                },
            });
        }
    }

    pub fn handle_timeout(&mut self, now: u64) {
        let rto = self.rto();
        let cap = self.cfg.max_rto_ms.max(rto);
        let (max_retries, give_up) = (self.cfg.max_retries, self.cfg.give_up_ms);
        let mut failed = false;
        for m in &mut self.outstanding {
            if m.deadline > now {
                continue;
            }
            if m.retries >= max_retries && now.saturating_sub(m.first_sent) >= give_up {
                failed = true;
                continue;
            }
            m.retries += 1;
            Self::retransmit(&mut self.tx, m, now, None);
            m.deadline = now + rto.saturating_mul(1u64 << m.retries.min(6)).min(cap);
        }
        if failed {
            self.failed = true;
            self.outstanding.clear();
            self.queue.clear();
        }
        self.walk(now);
    }

    /// Processes one received datagram of this link. `wire_len` is the frame length without the indexes header.
    pub fn on_datagram(&mut self, now: u64, d: Datagram, wire_len: usize) {
        match d.frame {
            Frame::Data {
                flags: f,
                message_id,
                sequence,
                serial,
                ext,
                data,
            } => {
                // 3.1.5.4: every Data frame counts, duplicates included.
                self.bytes_received = self.bytes_received.wrapping_add(wire_len as u32);
                if f & flags::CMD == 0 || f & flags::BIG != 0 || ext.is_some() {
                    return;
                }
                let h = FrameHead {
                    from: d.from_index,
                    to: d.to_index,
                    flags: f,
                    id: message_id,
                    seq: sequence,
                    serial,
                };
                self.on_data(now, h, data);
            }
            Frame::Ack {
                message_id,
                sequence,
                serial,
                ..
            } => self.on_ack(now, message_id, sequence, serial),
            Frame::Nack { sequence, mask, .. } => self.on_nack(now, sequence, &mask),
        }
    }

    fn rtt_sample(&mut self, sample: f64) {
        match self.srtt {
            None => {
                self.srtt = Some(sample);
                self.rttvar = sample / 2.0;
            }
            Some(s) => {
                self.rttvar = 0.75 * self.rttvar + 0.25 * (s - sample).abs();
                self.srtt = Some(0.875 * s + 0.125 * sample);
            }
        }
    }

    /// ACK of (message id, sequence): the frames of that message from its start through `sequence` are received
    /// (R4). Other messages are not touched.
    fn on_ack(&mut self, now: u64, id: u8, seq: u8, serial: u8) {
        let Some(pos) = self.outstanding.iter().position(|m| m.id == id) else {
            return;
        };
        let m = &mut self.outstanding[pos];
        let start = m.frames[0].seq;
        let upto = rel(seq, start) as usize;
        if upto >= m.frames.len() {
            return;
        }
        let mut sample = None;
        for f in m.frames.iter_mut().take(upto + 1) {
            if !f.acked && f.seq == seq && f.serial == serial {
                sample = Some(now.saturating_sub(f.sent_at) as f64);
            }
            f.acked = true;
        }
        if m.frames.iter().all(|f| f.acked) {
            self.outstanding.remove(pos);
        }
        if let Some(s) = sample {
            self.rtt_sample(s);
        }
        self.admit(now);
    }

    /// NACK: the frames at `seq` and those the mask names are retransmitted at once, whatever message holds them
    /// (the NACK's message id is not needed to find them).
    fn on_nack(&mut self, now: u64, seq: u8, mask: &[u8]) {
        let mut missing = vec![seq];
        for (byte_i, b) in mask.iter().enumerate() {
            for bit in 0..8 {
                if b & (1 << bit) != 0 {
                    missing.push(seq.wrapping_add(1 + (byte_i * 8 + bit) as u8));
                }
            }
        }
        for m in &mut self.outstanding {
            Self::retransmit(&mut self.tx, m, now, Some(&missing));
        }
    }

    fn send_ack(&mut self, now: u64, from: u16, to: u16, id: u8, seq: u8, serial: u8) {
        self.tx.push_back(Datagram {
            from_index: to,
            to_index: from,
            frame: Frame::Ack {
                flags: flags::ACK | flags::RLY,
                message_id: id,
                sequence: seq,
                serial,
                bytes_received: self.bytes_received,
                tick_count: now as u32,
            },
        });
    }

    fn send_nack(&mut self, now: u64, from: u16, to: u16, id: u8, first: u8, extra: usize) {
        let extra = extra.min(24);
        let nbytes = extra.div_ceil(8);
        let mut mask = vec![0u8; nbytes];
        for i in 0..extra {
            mask[i / 8] |= 1 << (i % 8);
        }
        self.tx.push_back(Datagram {
            from_index: to,
            to_index: from,
            frame: Frame::Nack {
                flags: flags::ACK | flags::EXT | flags::RLY,
                ext: (nbytes as u8) << 5,
                message_id: id,
                sequence: first,
                bytes_received: self.bytes_received,
                tick_count: now as u32,
                mask,
            },
        });
    }

    /// Adds a frame to a message in assembly; false when the message would exceed the limits (it is dropped).
    fn insert_frame(&self, m: &mut RecvMsg, f: u8, seq: u8, data: Vec<u8>) -> bool {
        if f & flags::STA != 0 {
            m.start = Some(seq);
        }
        if f & flags::EOM != 0 {
            m.end = Some(seq);
        }
        if let (Some(s), Some(e)) = (m.start, m.end)
            && rel(e, s) as usize >= self.cfg.max_frames
        {
            return false;
        }
        if m.frames.contains_key(&seq) {
            return true;
        }
        if m.frames.len() >= self.cfg.max_frames || m.bytes + data.len() > self.max_message() {
            return false;
        }
        m.bytes += data.len();
        m.frames.insert(seq, data);
        true
    }

    fn on_data(&mut self, now: u64, h: FrameHead, data: Vec<u8>) {
        let reliable = h.flags & flags::RLY != 0;
        // Sequence gaps on the link (3.1.5.2, R9): with NACKs enabled, the frames between the newest one seen and
        // this one are named missing; the NACK's message id is that of the message before this one when this frame
        // starts a message (as in the example of 4.1.3).
        match self.last_seq {
            Some(l) if rel(h.seq, l) == 0 || rel(h.seq, l) >= 128 => {}
            Some(l) => {
                let first = l.wrapping_add(1);
                let gap = rel(h.seq, first) as usize;
                // Gaps beyond what one mask can name are left to the retry timers.
                if gap > 0 && gap <= 25 && self.cfg.send_nacks {
                    let id = if h.flags & flags::STA != 0 {
                        h.id.wrapping_sub(1)
                    } else {
                        h.id
                    };
                    self.send_nack(now, h.from, h.to, id, first, gap - 1);
                }
                self.last_seq = Some(h.seq);
            }
            None => self.last_seq = Some(h.seq),
        }
        if (WINDOW..128).contains(&rel(h.id, self.base)) {
            // A frame beyond the window moves it past slots that hold no guaranteed message in progress;
            // non-guaranteed partial messages are discarded (3.1.5.2, the note on messageid+24).
            self.walk(now);
            while rel(h.id, self.base) >= WINDOW {
                match self.slots.front() {
                    Some(Slot::Receiving(m)) if m.reliable => return,
                    Some(Slot::Complete { .. }) => return,
                    _ => self.expire_front(),
                }
            }
        }
        let d = rel(h.id, self.base);
        if d >= HISTORY_FROM {
            self.on_old(now, h, data);
            return;
        }
        if d >= WINDOW {
            return;
        }
        for s in self.slots.iter_mut().take(d as usize) {
            if let Slot::Empty { gap_since } = s
                && gap_since.is_none()
            {
                *gap_since = Some(now);
            }
        }
        let idx = d as usize;
        match std::mem::replace(&mut self.slots[idx], Slot::Empty { gap_since: None }) {
            Slot::Empty { .. } => {
                let mut m = RecvMsg {
                    reliable,
                    from: h.from,
                    to: h.to,
                    ..Default::default()
                };
                if self.insert_frame(&mut m, h.flags, h.seq, data) {
                    self.slots[idx] = Slot::Receiving(m);
                }
            }
            Slot::Receiving(mut m) => {
                if self.insert_frame(&mut m, h.flags, h.seq, data) {
                    self.slots[idx] = Slot::Receiving(m);
                }
            }
            c @ Slot::Complete { .. } => self.slots[idx] = c,
            done => {
                // A duplicate of a settled message: re-acknowledge a guaranteed one (the exception of 3.1.5.2).
                if let Slot::Done {
                    reliable: true,
                    expired: false,
                    end: Some(e),
                    from,
                    to,
                } = done
                    && reliable
                {
                    self.send_ack(now, from, to, h.id, e, h.serial);
                }
                self.slots[idx] = done;
            }
        }
        if let Slot::Receiving(m) = &mut self.slots[idx] {
            if m.reliable && (h.flags & (flags::SAK | flags::EOM) != 0) {
                m.ack_pending = true;
                m.ack_serial = h.serial;
            }
            if let Some(full) = m.complete() {
                let (from, to, end, rel_msg) = (m.from, m.to, m.end, m.reliable);
                let serial = h.serial;
                if !rel_msg {
                    self.deliveries.push_back(Delivery {
                        from_index: from,
                        to_index: to,
                        reliable: false,
                        data: full,
                    });
                    self.slots[idx] = Slot::Done {
                        reliable: false,
                        expired: false,
                        end,
                        from,
                        to,
                    };
                } else if self.cfg.no_preserve_order {
                    self.deliveries.push_back(Delivery {
                        from_index: from,
                        to_index: to,
                        reliable: true,
                        data: full,
                    });
                    self.slots[idx] = Slot::Complete {
                        from,
                        to,
                        end,
                        serial,
                        data: None,
                    };
                } else {
                    self.slots[idx] = Slot::Complete {
                        from,
                        to,
                        end,
                        serial,
                        data: Some(full),
                    };
                }
            }
        }
        self.walk(now);
    }

    /// A frame for one of the 24 ids below the window.
    fn on_old(&mut self, now: u64, h: FrameHead, data: Vec<u8>) {
        if h.flags & flags::RLY == 0 {
            return;
        }
        let Some(hist) = self
            .history
            .iter()
            .find(|(i, _)| *i == h.id)
            .map(|(_, x)| *x)
        else {
            return;
        };
        match hist {
            History::Delivered {
                reliable: true,
                end: Some(e),
                from,
                to,
            } => self.send_ack(now, from, to, h.id, e, h.serial),
            History::Expired => {
                let pos = match self.late.iter().position(|(i, _)| *i == h.id) {
                    Some(p) => p,
                    None => {
                        if self.late.len() >= 4 {
                            self.late.remove(0);
                        }
                        self.late.push((
                            h.id,
                            RecvMsg {
                                reliable: true,
                                from: h.from,
                                to: h.to,
                                ..Default::default()
                            },
                        ));
                        self.late.len() - 1
                    }
                };
                let mut m = std::mem::take(&mut self.late[pos].1);
                if !self.insert_frame(&mut m, h.flags, h.seq, data) {
                    self.late.remove(pos);
                    return;
                }
                if let Some(full) = m.complete() {
                    self.late.remove(pos);
                    let end = m.end.unwrap_or(h.seq);
                    self.deliveries.push_back(Delivery {
                        from_index: m.from,
                        to_index: m.to,
                        reliable: true,
                        data: full,
                    });
                    if let Some(entry) = self.history.iter_mut().find(|(i, _)| *i == h.id) {
                        entry.1 = History::Delivered {
                            reliable: true,
                            end: Some(end),
                            from: m.from,
                            to: m.to,
                        };
                    }
                    self.send_ack(now, m.from, m.to, h.id, end, h.serial);
                } else {
                    self.late[pos].1 = m;
                }
            }
            _ => {}
        }
    }

    fn push_history(&mut self, id: u8, h: History) {
        self.history.push_back((id, h));
        while self.history.len() > WINDOW as usize {
            self.history.pop_front();
        }
    }

    /// Drops the front slot as abandoned (or settled) and moves the window by one id.
    fn expire_front(&mut self) {
        let id = self.base;
        let h = match self.slots.pop_front() {
            Some(Slot::Done {
                reliable,
                expired: false,
                end,
                from,
                to,
            }) => History::Delivered {
                reliable,
                end,
                from,
                to,
            },
            _ => History::Expired,
        };
        self.push_history(id, h);
        self.slots.push_back(Slot::Empty { gap_since: None });
        self.base = self.base.wrapping_add(1);
    }

    /// In-order delivery and the held acknowledgements (R5, R6): walks the window from its base, delivering complete
    /// guaranteed messages whose predecessors are settled and sending the ACKs that were held for them; then moves the
    /// window past the settled front.
    fn walk(&mut self, now: u64) {
        let wait = self.gap_wait();
        for i in 0..self.slots.len() {
            let id = self.base.wrapping_add(i as u8);
            let blocking = match &mut self.slots[i] {
                Slot::Done { .. } => false,
                Slot::Receiving(m) if !m.reliable => false,
                Slot::Receiving(m) => {
                    if m.ack_pending
                        && let Some(pe) = m.prefix_end()
                    {
                        m.ack_pending = false;
                        let (from, to, serial) = (m.from, m.to, m.ack_serial);
                        self.send_ack(now, from, to, id, pe, serial);
                    }
                    true
                }
                Slot::Complete {
                    from,
                    to,
                    end,
                    serial,
                    data,
                } => {
                    let (from, to, end, serial) = (*from, *to, *end, *serial);
                    if let Some(d) = data.take() {
                        self.deliveries.push_back(Delivery {
                            from_index: from,
                            to_index: to,
                            reliable: true,
                            data: d,
                        });
                    }
                    if let Some(e) = end {
                        self.send_ack(now, from, to, id, e, serial);
                    }
                    self.slots[i] = Slot::Done {
                        reliable: true,
                        expired: false,
                        end,
                        from,
                        to,
                    };
                    false
                }
                Slot::Empty { gap_since } => match gap_since {
                    // `gap_since` is set only once a later id got a frame.
                    Some(t) if now >= *t + wait => {
                        self.slots[i] = Slot::Done {
                            reliable: false,
                            expired: true,
                            end: None,
                            from: 0,
                            to: 0,
                        };
                        false
                    }
                    _ => true,
                },
            };
            if blocking {
                break;
            }
        }
        while matches!(self.slots.front(), Some(Slot::Done { .. })) {
            self.expire_front();
        }
    }
}

/// The header fields of one received Data frame.
#[derive(Debug, Clone, Copy)]
struct FrameHead {
    from: u16,
    to: u16,
    flags: u8,
    id: u8,
    seq: u8,
    serial: u8,
}

/// Parameters of a [`MessageLink`]: one frame per message, the way a game profile may restrict [MC-DPL4R].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerMessageConfig {
    /// Offsets from the first send of a guaranteed frame at which it is sent again while unacknowledged.
    pub resend_ms: Vec<u64>,
    /// Offset from the first send at which a frame still unacknowledged after its last send fails the link.
    pub fail_ms: u64,
    /// The sequence number every frame carries.
    pub sequence: u8,
    /// [MC-DPL4R] <8>: SAK on the first send of a guaranteed frame when this long (and a quarter of the round trip)
    /// has passed since the last SAK.
    pub sak_interval_ms: u64,
    /// [MC-DPL4R] <8>: SAK on the first send of any frame after this many frames without one.
    pub sak_every: u32,
}

/// Duplicate detection for one id space: the ids seen among the last 128 below the newest.
#[derive(Debug, Clone, Default)]
struct Seen {
    newest: Option<u8>,
    bits: [u64; 4],
}

impl Seen {
    fn get(&self, id: u8) -> bool {
        self.bits[(id >> 6) as usize] & (1 << (id & 63)) != 0
    }

    fn set(&mut self, id: u8, v: bool) {
        let (w, b) = ((id >> 6) as usize, 1u64 << (id & 63));
        if v {
            self.bits[w] |= b;
        } else {
            self.bits[w] &= !b;
        }
    }

    /// Records `id`; false when it was seen already.
    fn insert(&mut self, id: u8) -> bool {
        match self.newest {
            None => {
                self.newest = Some(id);
                self.set(id, true);
                true
            }
            Some(n) => {
                let ahead = rel(id, n);
                if (1..128).contains(&ahead) {
                    // Ids entering the window lose what an id 256 earlier left in their slot.
                    for k in 1..=ahead {
                        self.set(n.wrapping_add(k), false);
                    }
                    self.newest = Some(id);
                    self.set(id, true);
                    true
                } else if self.get(id) {
                    false
                } else {
                    self.set(id, true);
                    true
                }
            }
        }
    }
}

#[derive(Debug)]
struct MsgOut {
    id: u8,
    from: u16,
    to: u16,
    data: Vec<u8>,
    first_sent: u64,
    last_sent: u64,
    sends: u32,
    next: u64,
}

/// A link that sends every message as one frame (STA and EOM, never split), the way the profile of
/// `dplay profile` §6.4, §7.5 and §10 uses [MC-DPL4R]: separate message-id counters for guaranteed and
/// non-guaranteed frames, the same sequence number in every frame, every Data frame acknowledged at once (ACK|RLY for
/// a guaranteed one, ACK for the other), retries on a fixed schedule without SAK, and after a frame's last send goes
/// unacknowledged nothing more is sent on the link. Received messages are delivered as they arrive (the NO flag),
/// duplicates dropped.
#[derive(Debug)]
pub struct MessageLink {
    cfg: ReliableConfig,
    pm: PerMessageConfig,
    next_guaranteed: u8,
    next_plain: u8,
    queue: VecDeque<Queued>,
    outstanding: Vec<MsgOut>,
    failed: bool,
    last_sak: Option<u64>,
    since_sak: u32,
    srtt: Option<f64>,
    seen_guaranteed: Seen,
    seen_plain: Seen,
    bytes_received: u32,
    tx: VecDeque<Datagram>,
    deliveries: VecDeque<Delivery>,
}

impl MessageLink {
    pub fn new(cfg: ReliableConfig, pm: PerMessageConfig) -> Self {
        MessageLink {
            cfg,
            pm,
            // Each of the two messageid counters begins at 1 (2.2.2).
            next_guaranteed: 1,
            next_plain: 1,
            queue: VecDeque::new(),
            outstanding: Vec::new(),
            failed: false,
            last_sak: None,
            since_sak: 0,
            srtt: None,
            seen_guaranteed: Seen::default(),
            seen_plain: Seen::default(),
            bytes_received: 0,
            tx: VecDeque::new(),
            deliveries: VecDeque::new(),
        }
    }

    /// True once a guaranteed frame went unacknowledged after its last send; the link then sends nothing.
    pub fn failed(&self) -> bool {
        self.failed
    }

    pub fn max_message(&self) -> usize {
        self.cfg.max_frame_data
    }

    /// Messages waiting to be sent, not yet in any frame (the send queue).
    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// Drops the messages still waiting; frames already sent stay in flight.
    pub fn cancel_queued(&mut self) {
        self.queue.clear();
    }

    pub fn held_bytes(&self) -> usize {
        self.queue.iter().map(|q| q.data.len()).sum::<usize>()
            + self.outstanding.iter().map(|m| m.data.len()).sum::<usize>()
    }

    /// Bytes of Data frames received on the link, without their indexes headers (3.1.5.4).
    pub fn bytes_received(&self) -> u32 {
        self.bytes_received
    }

    /// Sends one message. `force_sak` sets SAK on its frame whatever the rule of <8> says (the profile's pings).
    pub fn send(
        &mut self,
        now: u64,
        data: Vec<u8>,
        reliable: bool,
        from: u16,
        to: u16,
        force_sak: bool,
    ) -> Result<(), SendError> {
        if data.len() > self.max_message() {
            return Err(SendError::TooLarge(data.len()));
        }
        if self.failed {
            return Ok(());
        }
        if reliable {
            self.queue.push_back(Queued {
                data,
                reliable,
                from,
                to,
            });
            self.admit(now);
        } else {
            let id = self.next_plain;
            self.next_plain = self.next_plain.wrapping_add(1);
            let sak = force_sak || self.since_sak >= self.pm.sak_every;
            self.emit_data(now, from, to, false, sak, id, 0, data);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_data(
        &mut self,
        now: u64,
        from: u16,
        to: u16,
        reliable: bool,
        sak: bool,
        id: u8,
        serial: u8,
        data: Vec<u8>,
    ) {
        let mut f = flags::CMD | flags::STA | flags::EOM;
        if reliable {
            f |= flags::RLY;
        }
        if sak {
            f |= flags::SAK;
            self.last_sak = Some(now);
            self.since_sak = 0;
        } else {
            self.since_sak = self.since_sak.saturating_add(1);
        }
        self.tx.push_back(Datagram {
            from_index: from,
            to_index: to,
            frame: Frame::Data {
                flags: f,
                message_id: id,
                sequence: self.pm.sequence,
                serial,
                ext: None,
                data,
            },
        });
    }

    /// <8>: a guaranteed first send asks for an acknowledgement when the last request is older than the interval and
    /// a quarter of the round trip (or there was none); any frame after `sak_every` frames without one.
    fn sak_due(&self, now: u64) -> bool {
        let quarter = self.srtt.map_or(0, |r| (r / 4.0) as u64);
        let interval = self.pm.sak_interval_ms.max(quarter);
        self.last_sak
            .is_none_or(|t| now.saturating_sub(t) > interval)
            || self.since_sak >= self.pm.sak_every
    }

    /// Starts queued guaranteed messages while fewer than 24 are unacknowledged.
    fn admit(&mut self, now: u64) {
        while self.outstanding.len() < WINDOW as usize {
            let Some(q) = self.queue.pop_front() else {
                return;
            };
            let id = self.next_guaranteed;
            self.next_guaranteed = self.next_guaranteed.wrapping_add(1);
            let sak = self.sak_due(now);
            self.emit_data(now, q.from, q.to, true, sak, id, 0, q.data.clone());
            let next = now
                + self
                    .pm
                    .resend_ms
                    .first()
                    .copied()
                    .unwrap_or(self.pm.fail_ms);
            self.outstanding.push(MsgOut {
                id,
                from: q.from,
                to: q.to,
                data: q.data,
                first_sent: now,
                last_sent: now,
                sends: 1,
                next,
            });
        }
    }

    pub fn poll_transmit(&mut self) -> Option<Datagram> {
        self.tx.pop_front()
    }

    pub fn poll_delivery(&mut self) -> Option<Delivery> {
        self.deliveries.pop_front()
    }

    pub fn next_timeout(&self) -> Option<u64> {
        self.outstanding.iter().map(|m| m.next).min()
    }

    pub fn handle_timeout(&mut self, now: u64) {
        let mut resend = Vec::new();
        let mut failed = false;
        for (i, m) in self.outstanding.iter_mut().enumerate() {
            if m.next > now {
                continue;
            }
            let k = (m.sends - 1) as usize;
            if k < self.pm.resend_ms.len() {
                m.sends += 1;
                m.last_sent = now;
                m.next = m.first_sent
                    + self
                        .pm
                        .resend_ms
                        .get(k + 1)
                        .copied()
                        .unwrap_or(self.pm.fail_ms);
                resend.push(i);
            } else {
                failed = true;
            }
        }
        if failed {
            // The last send went unacknowledged: nothing more goes on this link, other frames' retries included.
            self.failed = true;
            self.outstanding.clear();
            self.queue.clear();
            self.tx.clear();
            return;
        }
        for i in resend {
            let (from, to, id, serial, data) = {
                let m = &self.outstanding[i];
                (m.from, m.to, m.id, (m.sends - 1) as u8, m.data.clone())
            };
            // Resends never carry SAK (profile §10 point 5).
            self.emit_data(now, from, to, true, false, id, serial, data);
        }
    }

    pub fn on_datagram(&mut self, now: u64, d: Datagram, wire_len: usize) {
        match d.frame {
            Frame::Data {
                flags: f,
                message_id,
                sequence,
                serial,
                ext,
                data,
            } => {
                self.bytes_received = self.bytes_received.wrapping_add(wire_len as u32);
                if f & flags::CMD == 0 || f & flags::BIG != 0 || ext.is_some() {
                    return;
                }
                let reliable = f & flags::RLY != 0;
                if !self.failed {
                    // Every Data frame is acknowledged at once, the indexes header swapped.
                    self.tx.push_back(Datagram {
                        from_index: d.to_index,
                        to_index: d.from_index,
                        frame: Frame::Ack {
                            flags: flags::ACK | if reliable { flags::RLY } else { 0 },
                            message_id,
                            sequence,
                            serial,
                            bytes_received: self.bytes_received,
                            tick_count: now as u32,
                        },
                    });
                }
                if f & (flags::STA | flags::EOM) != flags::STA | flags::EOM {
                    return; // one frame per message: a part of a larger message is not reassembled
                }
                let fresh = if reliable {
                    self.seen_guaranteed.insert(message_id)
                } else {
                    self.seen_plain.insert(message_id)
                };
                if fresh {
                    self.deliveries.push_back(Delivery {
                        from_index: d.from_index,
                        to_index: d.to_index,
                        reliable,
                        data,
                    });
                }
            }
            Frame::Ack {
                flags: f,
                message_id,
                serial,
                ..
            } => {
                if f & flags::RLY == 0 {
                    return;
                }
                let Some(pos) = self.outstanding.iter().position(|m| m.id == message_id) else {
                    return;
                };
                let m = self.outstanding.remove(pos);
                if serial as u32 + 1 == m.sends {
                    let sample = now.saturating_sub(m.last_sent) as f64;
                    self.srtt = Some(match self.srtt {
                        None => sample,
                        Some(s) => 0.875 * s + 0.125 * sample,
                    });
                }
                self.admit(now);
            }
            Frame::Nack { .. } => {}
        }
    }
}

/// The link kind the configuration selects.
#[derive(Debug)]
pub enum AnyLink {
    Windowed(Box<Link>),
    PerMessage(Box<MessageLink>),
}

impl AnyLink {
    pub fn new(cfg: ReliableConfig) -> Self {
        match cfg.per_message.clone() {
            Some(pm) => AnyLink::PerMessage(Box::new(MessageLink::new(cfg, pm))),
            None => AnyLink::Windowed(Box::new(Link::new(cfg))),
        }
    }

    pub fn send(
        &mut self,
        now: u64,
        data: Vec<u8>,
        reliable: bool,
        from: u16,
        to: u16,
        force_sak: bool,
    ) -> Result<(), SendError> {
        match self {
            AnyLink::Windowed(l) => l.send(now, data, reliable, from, to),
            AnyLink::PerMessage(l) => l.send(now, data, reliable, from, to, force_sak),
        }
    }

    pub fn on_datagram(&mut self, now: u64, d: Datagram, wire_len: usize) {
        match self {
            AnyLink::Windowed(l) => l.on_datagram(now, d, wire_len),
            AnyLink::PerMessage(l) => l.on_datagram(now, d, wire_len),
        }
    }

    pub fn handle_timeout(&mut self, now: u64) {
        match self {
            AnyLink::Windowed(l) => l.handle_timeout(now),
            AnyLink::PerMessage(l) => l.handle_timeout(now),
        }
    }

    pub fn poll_transmit(&mut self) -> Option<Datagram> {
        match self {
            AnyLink::Windowed(l) => l.poll_transmit(),
            AnyLink::PerMessage(l) => l.poll_transmit(),
        }
    }

    pub fn poll_delivery(&mut self) -> Option<Delivery> {
        match self {
            AnyLink::Windowed(l) => l.poll_delivery(),
            AnyLink::PerMessage(l) => l.poll_delivery(),
        }
    }

    pub fn next_timeout(&self) -> Option<u64> {
        match self {
            AnyLink::Windowed(l) => l.next_timeout(),
            AnyLink::PerMessage(l) => l.next_timeout(),
        }
    }

    pub fn failed(&self) -> bool {
        match self {
            AnyLink::Windowed(l) => l.failed(),
            AnyLink::PerMessage(l) => l.failed(),
        }
    }

    pub fn held_bytes(&self) -> usize {
        match self {
            AnyLink::Windowed(l) => l.held_bytes(),
            AnyLink::PerMessage(l) => l.held_bytes(),
        }
    }

    pub fn queued(&self) -> usize {
        match self {
            AnyLink::Windowed(l) => l.queued(),
            AnyLink::PerMessage(l) => l.queued(),
        }
    }

    pub fn cancel_queued(&mut self) {
        match self {
            AnyLink::Windowed(l) => l.cancel_queued(),
            AnyLink::PerMessage(l) => l.cancel_queued(),
        }
    }
}
