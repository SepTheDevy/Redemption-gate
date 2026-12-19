//! A driver over std sockets: a UDP datagram socket, an optional UDP enumeration socket, a TCP listener and the TCP
//! connections, all non-blocking, bound to the addresses the caller gives (port 0 lets the system choose).
//! [`SocketDriver::poll`] makes one pass: accept, read, fire timers, write.

use crate::engine::{Endpoint, LocalPorts, Route};
use crate::memnet::Impairment;
use crate::rng::Rng;
use crate::sp::StreamDeframer;
use std::collections::BTreeMap;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream, UdpSocket};
use std::time::{Duration, Instant};

/// Where to bind.
#[derive(Debug, Clone, Copy)]
pub struct Bind {
    pub stream: SocketAddrV4,
    pub datagram: SocketAddrV4,
    /// The host's enumeration socket ([MC-DPL4CS] 3.2.3; port 47624 in the documents, a parameter here).
    pub enumeration: Option<SocketAddrV4>,
}

impl Bind {
    /// Every socket on `ip` with a system-chosen port.
    pub fn any_port(ip: Ipv4Addr, enumeration: bool) -> Self {
        let a = SocketAddrV4::new(ip, 0);
        Bind {
            stream: a,
            datagram: a,
            enumeration: enumeration.then_some(a),
        }
    }
}

#[derive(Debug)]
struct Conn {
    stream: TcpStream,
    pending: Vec<u8>,
    deframer: StreamDeframer,
}

#[derive(Debug)]
pub struct SocketDriver {
    udp: UdpSocket,
    enum_udp: Option<UdpSocket>,
    listener: TcpListener,
    inbound: Vec<(SocketAddrV4, Conn)>,
    outbound: BTreeMap<SocketAddrV4, Conn>,
    start: Instant,
    impairment: Option<(Impairment, Rng)>,
    delayed: Vec<(u64, SocketAddrV4, Vec<u8>)>,
    pub connect_timeout: Duration,
}

fn v4(a: SocketAddr) -> Option<SocketAddrV4> {
    match a {
        SocketAddr::V4(a) => Some(a),
        SocketAddr::V6(_) => None,
    }
}

fn local_v4(a: io::Result<SocketAddr>) -> io::Result<SocketAddrV4> {
    v4(a?).ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "not an IPv4 socket"))
}

impl SocketDriver {
    pub fn bind(b: Bind) -> io::Result<Self> {
        let udp = UdpSocket::bind(b.datagram)?;
        udp.set_nonblocking(true)?;
        let enum_udp = match b.enumeration {
            Some(a) => {
                let s = UdpSocket::bind(a)?;
                s.set_nonblocking(true)?;
                Some(s)
            }
            None => None,
        };
        let listener = TcpListener::bind(b.stream)?;
        listener.set_nonblocking(true)?;
        Ok(SocketDriver {
            udp,
            enum_udp,
            listener,
            inbound: Vec::new(),
            outbound: BTreeMap::new(),
            start: Instant::now(),
            impairment: None,
            delayed: Vec::new(),
            connect_timeout: Duration::from_secs(2),
        })
    }

    pub fn ports(&self) -> io::Result<LocalPorts> {
        Ok(LocalPorts {
            stream: local_v4(self.listener.local_addr())?.port(),
            datagram: local_v4(self.udp.local_addr())?.port(),
        })
    }

    pub fn stream_addr(&self) -> io::Result<SocketAddrV4> {
        local_v4(self.listener.local_addr())
    }

    pub fn enum_addr(&self) -> Option<SocketAddrV4> {
        self.enum_udp
            .as_ref()
            .and_then(|s| local_v4(s.local_addr()).ok())
    }

    /// Milliseconds since the driver was created (the endpoint's clock).
    pub fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64 + 1_000
    }

    /// Impairs outgoing datagrams (loss, duplication, reordering) for tests over real sockets.
    pub fn set_impairment(&mut self, imp: Impairment, seed: u64) {
        self.impairment = Some((imp, Rng::new(seed)));
    }

    /// Open stream connections (inbound and outbound).
    pub fn connections(&self) -> usize {
        self.inbound.len() + self.outbound.len()
    }

    /// Ends every stream connection with a reset (RST) instead of the orderly close (FIN) a drop gives: the end of a
    /// session, which the caller times 2.5 – 3 s after
    /// its last DirectPlay message. Bytes still unwritten are discarded. A connection whose socket refuses the
    /// zero linger time is closed in the orderly way.
    pub fn reset_streams(&mut self) {
        for (_, c) in self.inbound.drain(..) {
            abort::reset(c.stream);
        }
        for (_, c) in std::mem::take(&mut self.outbound) {
            abort::reset(c.stream);
        }
    }

    /// One pass: reads and writes never wait, but a new outbound stream connection is opened with a blocking connect
    /// that can take up to `connect_timeout` (2 s by default). Returns true when anything was received or sent.
    pub fn poll(&mut self, ep: &mut Endpoint) -> bool {
        let mut busy = false;
        busy |= self.accept();
        busy |= self.read_datagrams(ep);
        busy |= self.read_streams(ep);
        let now = self.now();
        if ep.poll_timeout().is_some_and(|t| t <= now) {
            ep.handle_timeout(now);
        }
        busy |= self.write(ep);
        busy
    }

    fn accept(&mut self) -> bool {
        let mut busy = false;
        loop {
            match self.listener.accept() {
                Ok((s, peer)) => {
                    busy = true;
                    if s.set_nonblocking(true).is_err() {
                        continue;
                    }
                    let _ = s.set_nodelay(true);
                    if let Some(p) = v4(peer) {
                        self.inbound.push((
                            p,
                            Conn {
                                stream: s,
                                pending: Vec::new(),
                                deframer: StreamDeframer::new(),
                            },
                        ));
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return busy,
                Err(_) => return busy,
            }
        }
    }

    fn read_datagrams(&mut self, ep: &mut Endpoint) -> bool {
        let mut busy = false;
        let mut buf = vec![0u8; 65_536];
        for sock in std::iter::once(&self.udp).chain(self.enum_udp.as_ref()) {
            let mut errors = 0;
            loop {
                match sock.recv_from(&mut buf) {
                    Ok((n, from)) => {
                        busy = true;
                        if let Some(f) = v4(from) {
                            let now = self.start.elapsed().as_millis() as u64 + 1_000;
                            ep.handle_datagram(now, f, &buf[..n]);
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    // ICMP errors of earlier sends surface here on some systems; skip them.
                    Err(_) => {
                        errors += 1;
                        if errors > 16 {
                            break;
                        }
                    }
                }
            }
        }
        busy
    }

    /// Reads a connection until it would block; returns (complete messages, closed).
    fn drain(conn: &mut Conn) -> (Vec<Vec<u8>>, bool) {
        let mut out = Vec::new();
        let mut buf = [0u8; 16_384];
        loop {
            match conn.stream.read(&mut buf) {
                Ok(0) => return (out, true),
                Ok(n) => match conn.deframer.push(&buf[..n]) {
                    Ok(m) => out.extend(m),
                    Err(_) => return (out, true),
                },
                Err(e) if e.kind() == ErrorKind::WouldBlock => return (out, false),
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return (out, true),
            }
        }
    }

    fn read_streams(&mut self, ep: &mut Endpoint) -> bool {
        let mut busy = false;
        let now = self.now();
        let mut i = 0;
        while i < self.inbound.len() {
            let (peer, conn) = &mut self.inbound[i];
            let peer = *peer;
            let (msgs, closed) = Self::drain(conn);
            busy |= !msgs.is_empty();
            for m in msgs {
                ep.handle_stream(now, peer, &m);
            }
            if closed {
                self.inbound.swap_remove(i);
                busy = true;
            } else {
                i += 1;
            }
        }
        let addrs: Vec<SocketAddrV4> = self.outbound.keys().copied().collect();
        for a in addrs {
            let Some(conn) = self.outbound.get_mut(&a) else {
                continue;
            };
            let (msgs, closed) = Self::drain(conn);
            busy |= !msgs.is_empty();
            for m in msgs {
                ep.handle_stream(now, a, &m);
            }
            if closed {
                self.outbound.remove(&a);
                ep.handle_link_down(now, a);
                busy = true;
            }
        }
        busy
    }

    fn send_datagram(&mut self, to: SocketAddrV4, bytes: &[u8]) {
        let _ = self.udp.send_to(bytes, to);
    }

    fn write(&mut self, ep: &mut Endpoint) -> bool {
        let mut busy = false;
        let now = self.now();
        let due: Vec<(u64, SocketAddrV4, Vec<u8>)> = {
            let (d, keep): (Vec<_>, Vec<_>) =
                self.delayed.drain(..).partition(|(t, _, _)| *t <= now);
            self.delayed = keep;
            d
        };
        for (_, to, b) in due {
            self.send_datagram(to, &b);
        }
        while let Some(t) = ep.poll_transmit() {
            busy = true;
            match t.route {
                Route::Datagram(a) => {
                    if let Some((imp, rng)) = self.impairment.as_mut() {
                        if rng.chance(imp.loss) {
                            continue;
                        }
                        let copies = if rng.chance(imp.duplicate) { 2 } else { 1 };
                        let mut now_sends = 0;
                        for _ in 0..copies {
                            if imp.jitter_ms > 0 && rng.chance(imp.reorder) {
                                let at = now + 1 + rng.below(imp.jitter_ms);
                                self.delayed.push((at, a, t.bytes.clone()));
                            } else {
                                now_sends += 1;
                            }
                        }
                        for _ in 0..now_sends {
                            self.send_datagram(a, &t.bytes);
                        }
                    } else {
                        self.send_datagram(a, &t.bytes);
                    }
                }
                Route::Broadcast(port) => {
                    let _ = self.udp.set_broadcast(true);
                    let _ = self
                        .udp
                        .send_to(&t.bytes, SocketAddrV4::new(Ipv4Addr::BROADCAST, port));
                }
                Route::StreamOnce(a) => {
                    // A connection of its own: the message, then the connection is closed (no link-down report:
                    // nothing else depends on it).
                    if let Ok(mut s) =
                        TcpStream::connect_timeout(&SocketAddr::V4(a), self.connect_timeout)
                    {
                        let _ = s.set_nodelay(true);
                        let _ = s.write_all(&t.bytes);
                        let _ = s.shutdown(Shutdown::Write);
                    }
                }
                Route::Stream(a) => {
                    if !self.outbound.contains_key(&a) {
                        match TcpStream::connect_timeout(&SocketAddr::V4(a), self.connect_timeout) {
                            Ok(s) => {
                                let _ = s.set_nodelay(true);
                                if s.set_nonblocking(true).is_err() {
                                    ep.handle_link_down(now, a);
                                    continue;
                                }
                                self.outbound.insert(
                                    a,
                                    Conn {
                                        stream: s,
                                        pending: Vec::new(),
                                        deframer: StreamDeframer::new(),
                                    },
                                );
                            }
                            Err(_) => {
                                ep.handle_link_down(now, a);
                                continue;
                            }
                        }
                    }
                    if let Some(c) = self.outbound.get_mut(&a) {
                        c.pending.extend_from_slice(&t.bytes);
                    }
                }
            }
        }
        let addrs: Vec<SocketAddrV4> = self.outbound.keys().copied().collect();
        for a in addrs {
            let Some(c) = self.outbound.get_mut(&a) else {
                continue;
            };
            let mut failed = false;
            while !c.pending.is_empty() {
                match c.stream.write(&c.pending) {
                    Ok(0) => {
                        failed = true;
                        break;
                    }
                    Ok(n) => {
                        c.pending.drain(..n);
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => {
                        failed = true;
                        break;
                    }
                }
            }
            if failed {
                self.outbound.remove(&a);
                ep.handle_link_down(now, a);
            }
        }
        busy
    }
}

/// The abortive close: a socket whose linger option is on with a time of 0 s is reset when it is closed (POSIX
/// `setsockopt(SOL_SOCKET, SO_LINGER)`, Windows Sockets `setsockopt` with `SO_LINGER`). The standard library does
/// not offer the option on stable Rust, so it is set through the C interface the standard library already links.
mod abort {
    use std::net::TcpStream;

    /// Sets the zero linger time on `s` and closes it. Returns whether the option was accepted.
    pub fn reset(s: TcpStream) -> bool {
        let ok = linger_zero(&s);
        drop(s);
        ok
    }

    #[cfg(unix)]
    fn linger_zero(s: &TcpStream) -> bool {
        use std::ffi::{c_int, c_void};
        use std::os::fd::AsRawFd;
        #[repr(C)]
        struct Linger {
            onoff: c_int,
            linger: c_int,
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        const LEVEL: c_int = 1; // SOL_SOCKET
        #[cfg(any(target_os = "linux", target_os = "android"))]
        const NAME: c_int = 13; // SO_LINGER
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        const LEVEL: c_int = 0xffff; // SOL_SOCKET (the BSD family, macOS)
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        const NAME: c_int = 0x0080; // SO_LINGER
        unsafe extern "C" {
            fn setsockopt(
                fd: c_int,
                level: c_int,
                name: c_int,
                value: *const c_void,
                len: u32,
            ) -> c_int;
        }
        let l = Linger {
            onoff: 1,
            linger: 0,
        };
        // SAFETY: the descriptor is the open socket `s` borrows; the value points to a live `Linger` of the given size.
        let r = unsafe {
            setsockopt(
                s.as_raw_fd(),
                LEVEL,
                NAME,
                (&l as *const Linger).cast(),
                std::mem::size_of::<Linger>() as u32,
            )
        };
        r == 0
    }

    #[cfg(windows)]
    fn linger_zero(s: &TcpStream) -> bool {
        use std::os::windows::io::AsRawSocket;
        #[repr(C)]
        struct Linger {
            onoff: u16,
            linger: u16,
        }
        const LEVEL: i32 = 0xffff; // SOL_SOCKET
        const NAME: i32 = 0x0080; // SO_LINGER
        #[link(name = "ws2_32")]
        unsafe extern "system" {
            fn setsockopt(s: usize, level: i32, name: i32, value: *const u8, len: i32) -> i32;
        }
        let l = Linger {
            onoff: 1,
            linger: 0,
        };
        // SAFETY: the socket is the open socket `s` borrows; the value points to a live `Linger` of the given size.
        let r = unsafe {
            setsockopt(
                s.as_raw_socket() as usize,
                LEVEL,
                NAME,
                (&l as *const Linger).cast(),
                std::mem::size_of::<Linger>() as i32,
            )
        };
        r == 0
    }

    #[cfg(not(any(unix, windows)))]
    fn linger_zero(_s: &TcpStream) -> bool {
        false
    }
}
