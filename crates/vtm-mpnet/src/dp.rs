//! What carries a session's DirectPlay endpoint: a [`DpDriver`] moves the endpoint's transmits onto a network and
//! hands it what arrives, and gives the endpoint's clock. Two drivers: `vtm_dplay::io::SocketDriver` (std sockets,
//! the game binds the profile's fixed ports with `vtm_dplay::profile::bind`) and [`MemDpLan`] (an in-memory LAN of
//! machines at 10.77.0.x with the profile's fixed ports, on a virtual clock shared with the tests).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::rc::Rc;

use vtm_dplay::engine::{Endpoint, LocalPorts, Route};
use vtm_dplay::io::SocketDriver;
use vtm_dplay::profile::{ENUM_PORT, SESSION_PORT};

/// A network for one endpoint.
pub trait DpDriver {
    /// The endpoint's clock (milliseconds).
    fn now(&self) -> u64;
    /// One pass: receive, fire the endpoint's timers, send.
    fn poll(&mut self, ep: &mut Endpoint);
    /// The ports the endpoint announces.
    fn ports(&self) -> LocalPorts;
    /// Ends every stream connection with a reset: the last step of a leave, 2.5 –
    /// 3 s after the session's last DirectPlay message. A driver without connections does nothing.
    fn reset(&mut self) {}
}

impl DpDriver for SocketDriver {
    fn now(&self) -> u64 {
        SocketDriver::now(self)
    }

    fn poll(&mut self, ep: &mut Endpoint) {
        SocketDriver::poll(self, ep);
    }

    fn ports(&self) -> LocalPorts {
        SocketDriver::ports(self).unwrap_or(LocalPorts {
            stream: SESSION_PORT,
            datagram: SESSION_PORT,
        })
    }

    fn reset(&mut self) {
        self.reset_streams();
    }
}

/// A message on its way: destination node, stream or datagram, source address, bytes.
type InFlight = (usize, bool, SocketAddrV4, Vec<u8>);

#[derive(Debug)]
struct Machine {
    ip: Ipv4Addr,
    host: bool,
    up: bool,
}

/// What a [`MemDpLan`] does to what it carries, for tests of malformed, truncated, oversized and out-of-order input
/// (rates per thousand transmits; a seeded generator, so a run is repeatable). Datagrams may be lost, doubled or held
/// back by up to `delay_max_ms` (so that later ones overtake them); datagrams and stream messages may have bytes
/// changed, be cut short, or be followed by random bytes up to the largest UDP payload.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Faults {
    pub drop: u32,
    pub duplicate: u32,
    pub delay_max_ms: u64,
    pub mutate: u32,
    pub truncate: u32,
    pub extend: u32,
}

/// The largest UDP payload over IPv4.
pub const MAX_DATAGRAM: usize = 65_507;

#[derive(Debug, Default)]
struct Lan {
    now: u64,
    delay_ms: u64,
    machines: Vec<Machine>,
    queue: BTreeMap<(u64, u64), InFlight>,
    seq: u64,
    /// Every payload-carrying transmit, for tests that look at the wire: (time, from, stream, bytes).
    log: Vec<(u64, usize, bool, Vec<u8>)>,
    /// The faults applied to transmits and the generator's state.
    faults: Option<(Faults, u64)>,
    /// Transmits logged at most (the oldest dropped), so that a long test stays bounded; 0: no bound.
    log_limit: usize,
    /// The stream resets of the machines' drivers: (time, machine).
    resets: Vec<(u64, usize)>,
}

impl Lan {
    fn rand(&mut self) -> u64 {
        let Some((_, x)) = self.faults.as_mut() else {
            return 0;
        };
        *x ^= *x << 13;
        *x ^= *x >> 7;
        *x ^= *x << 17;
        *x
    }

    fn chance(&mut self, per_mille: u32) -> bool {
        per_mille > 0 && self.rand() % 1_000 < u64::from(per_mille)
    }

    /// The copies of one transmit that arrive, each with its extra delay.
    fn impair(&mut self, stream: bool, bytes: Vec<u8>) -> Vec<(u64, Vec<u8>)> {
        let Some((f, _)) = self.faults else {
            return vec![(0, bytes)];
        };
        if !stream && self.chance(f.drop) {
            return Vec::new();
        }
        let mut b = bytes;
        if self.chance(f.mutate) && !b.is_empty() {
            for _ in 0..=self.rand() % 4 {
                let i = (self.rand() % b.len() as u64) as usize;
                b[i] = self.rand() as u8;
            }
        }
        if self.chance(f.truncate) {
            let n = (self.rand() % (b.len() as u64 + 1)) as usize;
            b.truncate(n);
        }
        if self.chance(f.extend) {
            let room = MAX_DATAGRAM.saturating_sub(b.len()) as u64;
            let n = if self.rand().is_multiple_of(8) {
                room
            } else {
                (self.rand() % 64).min(room)
            };
            for _ in 0..n {
                let v = self.rand() as u8;
                b.push(v);
            }
        }
        let delay = |l: &mut Lan| {
            if stream || f.delay_max_ms == 0 {
                0
            } else {
                l.rand() % (f.delay_max_ms + 1)
            }
        };
        let mut out = vec![(delay(self), b.clone())];
        if !stream && self.chance(f.duplicate) {
            out.push((delay(self), b));
        }
        out
    }
}

impl Lan {
    fn find(&self, a: SocketAddrV4, stream: bool) -> Option<usize> {
        self.machines.iter().position(|m| {
            m.ip == *a.ip()
                && (a.port() == SESSION_PORT || (!stream && m.host && a.port() == ENUM_PORT))
        })
    }
}

/// An in-memory LAN with the profile's fixed ports: machine i is at 10.77.0.(i+1) with TCP and UDP 27960, a host also
/// UDP 47624. Time is virtual: the test moves it with [`MemDpLan::set_now`] / [`MemDpLan::advance`]; a transmit
/// arrives `delay_ms` later (default 1) at the next poll of its destination's driver. Streams are lossless and in order.
#[derive(Debug, Clone, Default)]
pub struct MemDpLan(Rc<RefCell<Lan>>);

impl MemDpLan {
    pub fn new(start_ms: u64) -> Self {
        let lan = MemDpLan::default();
        {
            let mut l = lan.0.borrow_mut();
            l.now = start_ms;
            l.delay_ms = 1;
        }
        lan
    }

    pub fn now(&self) -> u64 {
        self.0.borrow().now
    }

    pub fn set_now(&self, now: u64) {
        let mut l = self.0.borrow_mut();
        l.now = l.now.max(now);
    }

    pub fn advance(&self, ms: u64) {
        self.0.borrow_mut().now += ms;
    }

    /// A new machine; `host` gives it the enumeration port too.
    pub fn machine(&self, host: bool) -> MemDpDriver {
        let mut l = self.0.borrow_mut();
        let ip = Ipv4Addr::new(10, 77, 0, l.machines.len() as u8 + 1);
        l.machines.push(Machine { ip, host, up: true });
        MemDpDriver {
            lan: self.clone(),
            id: l.machines.len() - 1,
            ip,
        }
    }

    /// A machine stops (a pulled cable): it receives and sends nothing, and its peers are not told.
    pub fn cut(&self, ip: Ipv4Addr) {
        for m in &mut self.0.borrow_mut().machines {
            if m.ip == ip {
                m.up = false;
            }
        }
    }

    /// The number of transmits logged so far (stream and datagram).
    pub fn sent(&self) -> usize {
        self.0.borrow().log.len()
    }

    /// From now on every transmit meets `faults` (`None`: none), drawn from a generator seeded with `seed`.
    pub fn set_faults(&self, faults: Option<Faults>, seed: u64) {
        self.0.borrow_mut().faults = faults.map(|f| (f, seed | 1));
    }

    /// Keeps at most the last `n` transmits in the wire log (0: all of them).
    pub fn limit_log(&self, n: usize) {
        self.0.borrow_mut().log_limit = n;
    }

    /// Bytes from any source to the machine at `to` (a stray or forged sender): a stream message or a datagram to its
    /// session port, or with `enumeration` a datagram to a host's enumeration port; they arrive at its next poll.
    pub fn inject(
        &self,
        to: Ipv4Addr,
        stream: bool,
        enumeration: bool,
        from: SocketAddrV4,
        bytes: Vec<u8>,
    ) {
        let mut l = self.0.borrow_mut();
        let port = if enumeration { ENUM_PORT } else { SESSION_PORT };
        if let Some(i) = l.find(SocketAddrV4::new(to, port), stream) {
            l.seq += 1;
            let (at, seq) = (l.now, l.seq);
            l.queue.insert((at, seq), (i, stream, from, bytes));
        }
    }

    /// The stream transmits of the machine at `from` so far: (time, bytes), oldest first (within the log's bound).
    pub fn streams_from(&self, from: Ipv4Addr) -> Vec<(u64, Vec<u8>)> {
        let l = self.0.borrow();
        l.log
            .iter()
            .filter(|(_, i, stream, _)| *stream && l.machines[*i].ip == from)
            .map(|(t, _, _, b)| (*t, b.clone()))
            .collect()
    }

    /// The times at which the machine at `ip` reset its stream connections ([`DpDriver::reset`]).
    pub fn resets(&self, ip: Ipv4Addr) -> Vec<u64> {
        let l = self.0.borrow();
        l.resets
            .iter()
            .filter(|(_, i)| l.machines[*i].ip == ip)
            .map(|(t, _)| *t)
            .collect()
    }

    /// The number of machines on the LAN (machine i is at 10.77.0.(i+1)).
    pub fn machines(&self) -> usize {
        self.0.borrow().machines.len()
    }

    /// Transmits on their way (not yet received).
    pub fn in_flight(&self) -> usize {
        self.0.borrow().queue.len()
    }
}

/// One machine of a [`MemDpLan`].
#[derive(Debug)]
pub struct MemDpDriver {
    lan: MemDpLan,
    id: usize,
    ip: Ipv4Addr,
}

impl MemDpDriver {
    /// The machine's address (its lobby datagrams come from it too).
    pub fn ip(&self) -> Ipv4Addr {
        self.ip
    }
}

impl DpDriver for MemDpDriver {
    fn now(&self) -> u64 {
        self.lan.now()
    }

    fn reset(&mut self) {
        let mut l = self.lan.0.borrow_mut();
        let now = l.now;
        l.resets.push((now, self.id));
    }

    fn ports(&self) -> LocalPorts {
        LocalPorts {
            stream: SESSION_PORT,
            datagram: SESSION_PORT,
        }
    }

    fn poll(&mut self, ep: &mut Endpoint) {
        let now = self.lan.now();
        let up = self.lan.0.borrow().machines[self.id].up;
        if !up {
            while ep.poll_transmit().is_some() {}
            return;
        }
        // Receive what is due.
        loop {
            let next = {
                let mut l = self.lan.0.borrow_mut();
                let key = l
                    .queue
                    .iter()
                    .find(|(k, v)| k.0 <= now && v.0 == self.id)
                    .map(|(k, _)| *k);
                key.and_then(|k| l.queue.remove(&k))
            };
            let Some((_, stream, src, bytes)) = next else {
                break;
            };
            if stream {
                ep.handle_stream(now, src, &bytes);
            } else {
                ep.handle_datagram(now, src, &bytes);
            }
        }
        if ep.poll_timeout().is_some_and(|t| t <= now) {
            ep.handle_timeout(now);
        }
        // Send.
        while let Some(t) = ep.poll_transmit() {
            let stream = matches!(t.route, Route::Stream(_) | Route::StreamOnce(_));
            let dest = match t.route {
                Route::Stream(a) | Route::StreamOnce(a) | Route::Datagram(a) => a,
                Route::Broadcast(_) => continue,
            };
            let mut l = self.lan.0.borrow_mut();
            l.log.push((now, self.id, stream, t.bytes.clone()));
            if l.log_limit > 0 && l.log.len() > 2 * l.log_limit {
                let cut = l.log.len() - l.log_limit;
                l.log.drain(..cut);
            }
            match l.find(dest, stream) {
                Some(to) => {
                    // Stream peers appear from an ephemeral port; datagrams from the session port.
                    let port = if stream { 40_000 } else { SESSION_PORT };
                    let src = SocketAddrV4::new(self.ip, port);
                    for (extra, bytes) in l.impair(stream, t.bytes) {
                        l.seq += 1;
                        let (at, seq) = (now + l.delay_ms + extra, l.seq);
                        l.queue.insert((at, seq), (to, stream, src, bytes));
                    }
                }
                None if stream => {
                    drop(l);
                    ep.handle_link_down(now, dest);
                }
                None => {}
            }
        }
    }
}

/// A driver without a network on a clock the caller sets (replay tests): nothing arrives and every transmit is
/// dropped.
#[derive(Debug, Clone, Default)]
pub struct ClockDriver(pub Rc<std::cell::Cell<u64>>);

impl DpDriver for ClockDriver {
    fn now(&self) -> u64 {
        self.0.get()
    }

    fn poll(&mut self, ep: &mut Endpoint) {
        let now = self.0.get();
        if ep.poll_timeout().is_some_and(|t| t <= now) {
            ep.handle_timeout(now);
        }
        while ep.poll_transmit().is_some() {}
    }

    fn ports(&self) -> LocalPorts {
        LocalPorts {
            stream: SESSION_PORT,
            datagram: SESSION_PORT,
        }
    }
}
