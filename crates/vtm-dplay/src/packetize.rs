//! Large messages of [MC-DPL4CS] 3.1.4.18: `DPSP_MSG_PACKET` fragments for non-guaranteed messages (sent at once,
//! 3.1.5.27) and `DPSP_MSG_PACKET2_DATA` / `DPSP_MSG_PACKET2_ACK` for guaranteed ones (one fragment at a time under
//! the Packetize Timer, 3.1.2.4, 3.1.5.28, 3.1.5.29, 3.1.6.1).
//!
//! The reassembled bytes are an inner message (they start at a Signature, or are a player-message body) and are
//! re-indicated to the receive path (README choice C9).

use crate::msg::{Body, Packet};
use crate::wire::Guid;
use std::net::SocketAddrV4;

/// Parameters (defaults from [MC-DPL4CS] where it gives a value).
#[derive(Debug, Clone)]
pub struct PacketizeConfig {
    /// Packetize Timer before the first acknowledgement (3.1.2.4: 900 ms).
    pub initial_timer_ms: u64,
    /// Floor of 1.5 × round trip (3.1.2.4: 37.5 ms, rounded up).
    pub min_timer_ms: u64,
    /// Abort after this many sends of one fragment once `give_up_ms` have passed (3.1.6.1: 16 and 60 s).
    pub max_sends: u32,
    pub give_up_ms: u64,
    /// A non-guaranteed message is discarded 15 s after its last fragment (2.2.41).
    pub unreliable_timeout_ms: u64,
    /// Largest MessageSize accepted.
    pub max_message: usize,
    /// Reassemblies held at once (older ones are dropped first).
    pub max_reassemblies: usize,
}

impl Default for PacketizeConfig {
    fn default() -> Self {
        PacketizeConfig {
            initial_timer_ms: 900,
            min_timer_ms: 38,
            max_sends: 16,
            give_up_ms: 60_000,
            unreliable_timeout_ms: 15_000,
            max_message: 1 << 20,
            max_reassemblies: 32,
        }
    }
}

/// Splits `data` into `DPSP_MSG_PACKET` (reliable false) or `DPSP_MSG_PACKET2_DATA` bodies of at most `chunk` bytes.
pub fn split(message: Guid, data: &[u8], chunk: usize, reliable: bool) -> Vec<Body> {
    let chunk = chunk.max(1);
    let total = data.len().div_ceil(chunk).max(1);
    (0..total)
        .map(|i| {
            let start = i * chunk;
            let end = (start + chunk).min(data.len());
            let p = Packet {
                message,
                packet_index: i as u32,
                offset: start as u32,
                total_packets: total as u32,
                message_size: data.len() as u32,
                data: data[start.min(data.len())..end].to_vec(),
            };
            if reliable {
                Body::Packet2Data(p)
            } else {
                Body::Packet(p)
            }
        })
        .collect()
}

#[derive(Debug)]
struct Reassembly {
    source: SocketAddrV4,
    message: Guid,
    reliable: bool,
    total: u32,
    size: u32,
    next: u32,
    buf: Vec<u8>,
    last: u64,
}

/// A guaranteed message being sent fragment by fragment.
#[derive(Debug)]
struct Outgoing {
    dest: u32,
    message: Guid,
    fragments: Vec<Body>,
    current: usize,
    sends: u32,
    first_sent: u64,
    sent_at: u64,
    timer: u64,
    deadline: u64,
}

/// What the packetizer asks the endpoint to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    /// Send this body to the system (system player id) guaranteed.
    Send { dest: u32, body: Body },
    /// A guaranteed message could not be delivered.
    Failed { dest: u32 },
}

/// Reassembly and the guaranteed sender.
#[derive(Debug, Default)]
pub struct Packetizer {
    pub cfg: PacketizeConfig,
    incoming: Vec<Reassembly>,
    outgoing: Vec<Outgoing>,
    completed: std::collections::VecDeque<(SocketAddrV4, Guid)>,
    rtt: Option<u64>,
}

impl Packetizer {
    pub fn new(cfg: PacketizeConfig) -> Self {
        Packetizer {
            cfg,
            ..Default::default()
        }
    }

    pub fn held_bytes(&self) -> usize {
        self.incoming.iter().map(|r| r.buf.len()).sum::<usize>()
            + self
                .outgoing
                .iter()
                .map(|o| o.fragments.len() * 64)
                .sum::<usize>()
    }

    pub fn reassemblies(&self) -> usize {
        self.incoming.len()
    }

    /// One received fragment. Returns the whole message once its last fragment arrives in order. Fragments that are
    /// not the next in sequence are ignored (3.1.5.27 / 3.1.5.28).
    pub fn receive(
        &mut self,
        now: u64,
        source: SocketAddrV4,
        p: &Packet,
        reliable: bool,
    ) -> Option<Vec<u8>> {
        if p.total_packets == 0
            || p.message_size as usize > self.cfg.max_message
            || p.packet_index >= p.total_packets
            || p.offset as u64 + p.data.len() as u64 > p.message_size as u64
        {
            return None;
        }
        let pos = self
            .incoming
            .iter()
            .position(|r| r.source == source && r.message == p.message);
        let pos = match pos {
            Some(i) => i,
            None => {
                if p.packet_index != 0 || self.completed.contains(&(source, p.message)) {
                    return None;
                }
                if self.incoming.len() >= self.cfg.max_reassemblies {
                    self.incoming.remove(0);
                }
                self.incoming.push(Reassembly {
                    source,
                    message: p.message,
                    reliable,
                    total: p.total_packets,
                    size: p.message_size,
                    next: 0,
                    buf: Vec::new(),
                    last: now,
                });
                self.incoming.len() - 1
            }
        };
        let r = &mut self.incoming[pos];
        if r.total != p.total_packets || r.size != p.message_size || p.packet_index != r.next {
            return None;
        }
        if p.offset as usize != r.buf.len() {
            return None;
        }
        r.buf.extend_from_slice(&p.data);
        r.next += 1;
        r.last = now;
        if r.next == r.total {
            let done = self.incoming.remove(pos);
            if self.completed.len() >= 64 {
                self.completed.pop_front();
            }
            self.completed.push_back((done.source, done.message));
            if done.buf.len() == done.size as usize {
                return Some(done.buf);
            }
        }
        None
    }

    /// Starts a guaranteed message to `dest`; returns the first fragment to send.
    pub fn start(
        &mut self,
        now: u64,
        dest: u32,
        message: Guid,
        fragments: Vec<Body>,
    ) -> Vec<Action> {
        let timer = self.timer();
        let first = fragments.first().cloned();
        self.outgoing.push(Outgoing {
            dest,
            message,
            fragments,
            current: 0,
            sends: 1,
            first_sent: now,
            sent_at: now,
            timer,
            deadline: now + timer,
        });
        first
            .map(|body| vec![Action::Send { dest, body }])
            .unwrap_or_default()
    }

    /// How long a reassembly waits for its next fragment: 15 s for non-guaranteed messages (2.2.41); the sender's
    /// give-up time for guaranteed ones.
    fn expiry(&self, reliable: bool) -> u64 {
        if reliable {
            self.cfg.give_up_ms
        } else {
            self.cfg.unreliable_timeout_ms
        }
    }

    fn timer(&self) -> u64 {
        match self.rtt {
            None => self.cfg.initial_timer_ms,
            Some(r) => (r * 3 / 2).max(self.cfg.min_timer_ms),
        }
    }

    /// `DPSP_MSG_PACKET2_ACK` from `dest`.
    pub fn ack(&mut self, now: u64, dest: u32, message: Guid, packet_id: u32) -> Vec<Action> {
        let Some(pos) = self
            .outgoing
            .iter()
            .position(|o| o.dest == dest && o.message == message)
        else {
            return Vec::new();
        };
        if self.outgoing[pos].current as u32 != packet_id {
            return Vec::new(); // redundant acknowledgement
        }
        let rtt = now.saturating_sub(self.outgoing[pos].sent_at);
        self.rtt = Some(rtt);
        let timer = self.timer();
        let o = &mut self.outgoing[pos];
        o.current += 1;
        if o.current >= o.fragments.len() {
            self.outgoing.remove(pos);
            return Vec::new();
        }
        o.sends = 1;
        o.first_sent = now;
        o.sent_at = now;
        o.timer = timer;
        o.deadline = now + timer;
        vec![Action::Send {
            dest,
            body: o.fragments[o.current].clone(),
        }]
    }

    pub fn next_timeout(&self) -> Option<u64> {
        let a = self.outgoing.iter().map(|o| o.deadline).min();
        let b = self
            .incoming
            .iter()
            .map(|r| r.last + self.expiry(r.reliable))
            .min();
        match (a, b) {
            (Some(x), Some(y)) => Some(x.min(y)),
            (x, y) => x.or(y),
        }
    }

    pub fn handle_timeout(&mut self, now: u64) -> Vec<Action> {
        let (tu, tr) = (self.expiry(false), self.expiry(true));
        self.incoming
            .retain(|r| now < r.last + if r.reliable { tr } else { tu });
        let mut out = Vec::new();
        let (max_sends, give_up) = (self.cfg.max_sends, self.cfg.give_up_ms);
        self.outgoing.retain_mut(|o| {
            if o.deadline > now {
                return true;
            }
            if o.sends >= max_sends && now.saturating_sub(o.first_sent) >= give_up {
                out.push(Action::Failed { dest: o.dest });
                return false;
            }
            o.sends += 1;
            o.sent_at = now;
            o.deadline = now + o.timer;
            out.push(Action::Send {
                dest: o.dest,
                body: o.fragments[o.current].clone(),
            });
            true
        });
        out
    }

    /// Forgets everything about a system that left.
    pub fn forget(&mut self, dest: u32, source: Option<SocketAddrV4>) {
        self.outgoing.retain(|o| o.dest != dest);
        if let Some(s) = source {
            self.incoming.retain(|r| r.source != s);
        }
    }
}
