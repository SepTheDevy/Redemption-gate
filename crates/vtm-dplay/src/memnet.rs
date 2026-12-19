//! An in-memory network for endpoints: virtual time, datagrams with loss, duplication and reordering, and ordered
//! lossless streams (as TCP gives them) cut into random pieces so that the stream deframer is exercised.

use crate::engine::{Config, Endpoint, Event, LocalPorts, Route};
use crate::rng::Rng;
use crate::sp::StreamDeframer;
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddrV4};

/// Impairment of the datagram path.
#[derive(Debug, Clone, Copy)]
pub struct Impairment {
    /// Probability that a datagram is lost.
    pub loss: f64,
    /// Probability that a datagram is delivered twice.
    pub duplicate: f64,
    /// Probability that a datagram gets an extra random delay of up to `jitter_ms` (which reorders it).
    pub reorder: f64,
    pub base_delay_ms: u64,
    pub jitter_ms: u64,
}

impl Impairment {
    pub const NONE: Impairment = Impairment {
        loss: 0.0,
        duplicate: 0.0,
        reorder: 0.0,
        base_delay_ms: 1,
        jitter_ms: 0,
    };
}

pub type NodeId = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeState {
    Up,
    /// Hung: receives nothing, sends nothing, keeps its sockets (no stream errors for its peers).
    Frozen,
    /// Gone: its peers see their stream connections to it fail.
    Gone,
}

#[derive(Debug)]
struct Node {
    ep: Endpoint,
    ip: Ipv4Addr,
    ports: LocalPorts,
    enum_port: Option<u16>,
    state: NodeState,
    events: Vec<Event>,
}

#[derive(Debug)]
enum Packet {
    Datagram {
        to: NodeId,
        src: SocketAddrV4,
        bytes: Vec<u8>,
    },
    Stream {
        to: NodeId,
        from: NodeId,
        bytes: Vec<u8>,
    },
}

/// Counters of what the network did.
#[derive(Debug, Clone, Copy, Default)]
pub struct NetStats {
    pub datagrams: u64,
    pub lost: u64,
    pub duplicated: u64,
    pub delayed: u64,
    pub stream_messages: u64,
}

#[derive(Debug)]
pub struct MemNet {
    now: u64,
    seq: u64,
    rng: Rng,
    nodes: Vec<Node>,
    queue: BTreeMap<(u64, u64), Packet>,
    stream_last: BTreeMap<(NodeId, NodeId), u64>,
    deframers: BTreeMap<(NodeId, NodeId), StreamDeframer>,
    next_port: u16,
    pub impairment: Impairment,
    pub stats: NetStats,
    /// When set, every transmitted buffer is kept here (true for stream messages).
    pub record: Option<Vec<(bool, Vec<u8>)>>,
}

impl MemNet {
    pub fn new(seed: u64, impairment: Impairment) -> Self {
        MemNet {
            now: 1_000,
            seq: 0,
            rng: Rng::new(seed),
            nodes: Vec::new(),
            queue: BTreeMap::new(),
            stream_last: BTreeMap::new(),
            deframers: BTreeMap::new(),
            next_port: 20_000,
            impairment,
            stats: NetStats::default(),
            record: None,
        }
    }

    pub fn now(&self) -> u64 {
        self.now
    }

    fn port(&mut self) -> u16 {
        self.next_port += 1;
        self.next_port
    }

    /// Adds an endpoint at 127.0.0.1 with fresh ports (and an enumeration port when `enumeration` is true).
    pub fn add(&mut self, cfg: Config, enumeration: bool) -> NodeId {
        let ports = LocalPorts {
            stream: self.port(),
            datagram: self.port(),
        };
        let enum_port = if enumeration { Some(self.port()) } else { None };
        self.nodes.push(Node {
            ep: Endpoint::new(cfg, ports),
            ip: Ipv4Addr::LOCALHOST,
            ports,
            enum_port,
            state: NodeState::Up,
            events: Vec::new(),
        });
        self.nodes.len() - 1
    }

    pub fn enum_addr(&self, id: NodeId) -> Option<SocketAddrV4> {
        let n = &self.nodes[id];
        n.enum_port.map(|p| SocketAddrV4::new(n.ip, p))
    }

    pub fn endpoint(&self, id: NodeId) -> &Endpoint {
        &self.nodes[id].ep
    }

    /// Direct access, bypassing the network: what the endpoint transmits stays in it until polled.
    pub fn endpoint_mut(&mut self, id: NodeId) -> &mut Endpoint {
        &mut self.nodes[id].ep
    }

    pub fn state(&self, id: NodeId) -> NodeState {
        self.nodes[id].state
    }

    /// Runs `f` on an endpoint at the current time, then moves its output into the network.
    pub fn with<R>(&mut self, id: NodeId, f: impl FnOnce(&mut Endpoint, u64) -> R) -> R {
        let now = self.now;
        let r = f(&mut self.nodes[id].ep, now);
        self.pump(id);
        r
    }

    /// The events of a node so far (kept until [`MemNet::take_events`]).
    pub fn events(&self, id: NodeId) -> &[Event] {
        &self.nodes[id].events
    }

    pub fn take_events(&mut self, id: NodeId) -> Vec<Event> {
        std::mem::take(&mut self.nodes[id].events)
    }

    pub fn freeze(&mut self, id: NodeId) {
        self.nodes[id].state = NodeState::Frozen;
    }

    /// Removes a node; its peers' stream connections to it fail.
    pub fn kill(&mut self, id: NodeId) {
        self.nodes[id].state = NodeState::Gone;
        let addr = SocketAddrV4::new(self.nodes[id].ip, self.nodes[id].ports.stream);
        for other in 0..self.nodes.len() {
            if other != id && self.nodes[other].state == NodeState::Up {
                let now = self.now;
                self.nodes[other].ep.handle_link_down(now, addr);
                self.pump(other);
            }
        }
    }

    fn find(&self, addr: SocketAddrV4, stream: bool) -> Option<NodeId> {
        self.nodes.iter().position(|n| {
            n.ip == *addr.ip()
                && if stream {
                    n.ports.stream == addr.port()
                } else {
                    n.ports.datagram == addr.port() || n.enum_port == Some(addr.port())
                }
        })
    }

    fn schedule(&mut self, at: u64, p: Packet) {
        self.seq += 1;
        self.queue.insert((at, self.seq), p);
    }

    fn send_datagram(&mut self, to: NodeId, src: SocketAddrV4, bytes: Vec<u8>) {
        self.stats.datagrams += 1;
        let imp = self.impairment;
        if self.rng.chance(imp.loss) {
            self.stats.lost += 1;
            return;
        }
        let copies = if self.rng.chance(imp.duplicate) {
            self.stats.duplicated += 1;
            2
        } else {
            1
        };
        for _ in 0..copies {
            let mut delay = imp.base_delay_ms;
            if imp.jitter_ms > 0 && self.rng.chance(imp.reorder) {
                self.stats.delayed += 1;
                delay += 1 + self.rng.below(imp.jitter_ms);
            }
            let at = self.now + delay;
            self.schedule(
                at,
                Packet::Datagram {
                    to,
                    src,
                    bytes: bytes.clone(),
                },
            );
        }
    }

    fn pump(&mut self, id: NodeId) {
        if self.nodes[id].state != NodeState::Up {
            while self.nodes[id].ep.poll_transmit().is_some() {}
            return;
        }
        while let Some(e) = self.nodes[id].ep.poll_event() {
            self.nodes[id].events.push(e);
        }
        while let Some(t) = self.nodes[id].ep.poll_transmit() {
            let n = &self.nodes[id];
            let src_dgram = SocketAddrV4::new(n.ip, n.ports.datagram);
            if let Some(r) = self.record.as_mut() {
                r.push((
                    matches!(t.route, Route::Stream(_) | Route::StreamOnce(_)),
                    t.bytes.clone(),
                ));
            }
            match t.route {
                Route::Datagram(a) => {
                    if let Some(to) = self.find(a, false) {
                        self.send_datagram(to, src_dgram, t.bytes);
                    }
                }
                Route::Broadcast(port) => {
                    let targets: Vec<NodeId> = (0..self.nodes.len())
                        .filter(|i| *i != id && self.nodes[*i].enum_port == Some(port))
                        .collect();
                    for to in targets {
                        self.send_datagram(to, src_dgram, t.bytes.clone());
                    }
                }
                // A one-message connection is delivered as the stream messages are (in order, lossless).
                Route::Stream(a) | Route::StreamOnce(a) => match self.find(a, true) {
                    Some(to) if self.nodes[to].state != NodeState::Gone => {
                        self.stats.stream_messages += 1;
                        let last = self.stream_last.get(&(id, to)).copied().unwrap_or(0);
                        let at = (self.now + self.impairment.base_delay_ms).max(last);
                        self.stream_last.insert((id, to), at);
                        self.schedule(
                            at,
                            Packet::Stream {
                                to,
                                from: id,
                                bytes: t.bytes,
                            },
                        );
                    }
                    _ => {
                        let now = self.now;
                        self.nodes[id].ep.handle_link_down(now, a);
                    }
                },
            }
        }
        while let Some(e) = self.nodes[id].ep.poll_event() {
            self.nodes[id].events.push(e);
        }
    }

    fn deliver(&mut self, p: Packet) {
        let now = self.now;
        match p {
            Packet::Datagram { to, src, bytes } => {
                if self.nodes[to].state != NodeState::Up {
                    return;
                }
                self.nodes[to].ep.handle_datagram(now, src, &bytes);
                self.pump(to);
            }
            Packet::Stream { to, from, bytes } => {
                if self.nodes[to].state != NodeState::Up {
                    return;
                }
                let src = SocketAddrV4::new(self.nodes[from].ip, 40_000 + from as u16);
                let cut = if bytes.len() > 1 {
                    1 + self.rng.below(bytes.len() as u64 - 1) as usize
                } else {
                    1
                };
                let d = self.deframers.entry((from, to)).or_default();
                let mut msgs = d.push(&bytes[..cut.min(bytes.len())]).unwrap_or_default();
                msgs.extend(d.push(&bytes[cut.min(bytes.len())..]).unwrap_or_default());
                for m in msgs {
                    self.nodes[to].ep.handle_stream(now, src, &m);
                }
                self.pump(to);
            }
        }
    }

    /// Advances virtual time by `ms`, delivering packets and firing timers on the way.
    pub fn run_for(&mut self, ms: u64) {
        let end = self.now + ms;
        self.run_until(end, |_| false);
    }

    /// Runs until `pred` holds (checked after each step) or virtual time reaches `deadline`; returns whether `pred`
    /// held.
    pub fn run_until(&mut self, deadline: u64, mut pred: impl FnMut(&MemNet) -> bool) -> bool {
        loop {
            if pred(self) {
                return true;
            }
            let next_packet = self.queue.keys().next().map(|(t, _)| *t);
            let next_timer = self
                .nodes
                .iter()
                .filter(|n| n.state == NodeState::Up)
                .filter_map(|n| n.ep.poll_timeout())
                .min();
            let next = match (next_packet, next_timer) {
                (Some(a), Some(b)) => a.min(b),
                (a, b) => match a.or(b) {
                    Some(x) => x,
                    None => {
                        self.now = deadline.max(self.now);
                        return pred(self);
                    }
                },
            };
            if next > deadline {
                self.now = deadline.max(self.now);
                return pred(self);
            }
            self.now = self.now.max(next);
            while let Some((&key, _)) = self.queue.iter().next() {
                if key.0 > self.now {
                    break;
                }
                if let Some(p) = self.queue.remove(&key) {
                    self.deliver(p);
                }
            }
            let mut fired = false;
            for i in 0..self.nodes.len() {
                if self.nodes[i].state == NodeState::Up
                    && self.nodes[i]
                        .ep
                        .poll_timeout()
                        .is_some_and(|t| t <= self.now)
                {
                    let now = self.now;
                    self.nodes[i].ep.handle_timeout(now);
                    self.pump(i);
                    fired = true;
                }
            }
            if fired
                && self
                    .nodes
                    .iter()
                    .filter(|n| n.state == NodeState::Up)
                    .any(|n| n.ep.poll_timeout().is_some_and(|t| t <= self.now))
                && self.queue.keys().next().is_none_or(|(t, _)| *t > self.now)
            {
                // A timer that did not move: step time so that the loop always progresses.
                self.now += 1;
            }
        }
    }
}
