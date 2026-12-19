//! The LAN lobby: the three broadcast datagrams, the sending periods,
//! the receiving rules, the expiry sweep, the lists and their lifetime and the engine hardening of §10.
//!
//! The lobby is sans-IO: [`Lobby::update`] takes the game's millisecond clock and a [`LobbyTransport`]. Two
//! transports are provided: [`UdpLobbyTransport`] over a std UDP socket bound where the caller says (the game binds
//! 0.0.0.0:4994 and sends to 255.255.255.255:4994, §2), and [`MemLan`], an in-memory broadcast bus for tests.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::rc::Rc;

use crate::text;

/// The lobby port: bound on every local address, and the destination port of every datagram.
pub const LOBBY_PORT: u16 = 4994;
/// The protocol number of the original 1.1.
pub const PROTOCOL: u32 = 16;
/// The most a receiver takes of one datagram; a longer one is lost and ends the reading of that update.
pub const MAX_DATAGRAM: usize = 255;
/// The longest chat text that arrives.
pub const MAX_CHAT: usize = 251;
/// Presence and advert period.
pub const SEND_PERIOD_MS: u64 = 2_000;
/// Sweep period.
pub const SWEEP_PERIOD_MS: u64 = 1_000;
/// An entry older than this is removed by a sweep.
pub const EXPIRY_MS: u64 = 8_000;
/// Engine bounds of the two lists.
pub const MAX_PEOPLE: usize = 512;
pub const MAX_GAMES: usize = 256;

/// Datagram types.
pub const TYPE_PRESENCE: u8 = 0x4e;
pub const TYPE_ADVERT: u8 = 0x4d;
pub const TYPE_CHAT: u8 = 0x08;
/// Sizes of the fixed datagrams.
pub const PRESENCE_LEN: usize = 33;
pub const ADVERT_LEN: usize = 91;

/// Option bits of the advert.
pub mod flags {
    /// The game has a password.
    pub const PASSWORD: u32 = 0x4;
    /// The game is locked (set only during play).
    pub const CLOSED: u32 = 0x8;
    /// Hosted from a saved game.
    pub const SAVED: u32 = 0x40;
    /// The chat is locked (set only during play).
    pub const CHAT_LOCKED: u32 = 0x80;
    /// Co-operative: every joining player in team 0.
    pub const COOP: u32 = 0x100;
    pub const TRACK_HUMANITY: u32 = 0x200;
    /// The host is the storyteller.
    pub const STORYTELLER: u32 = 0x400;
    pub const AUTO_STORYTELLER: u32 = 0x800;
}

/// A game advert's fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advert {
    pub game: Vec<u8>,
    pub chronicle: Vec<u8>,
    pub flags: u32,
    pub protocol: u32,
    /// The count byte a LAN host of 1.1 always sends as 0.
    pub count: u8,
    /// The occupied player slots, the host included.
    pub players: u8,
    /// The session identifier: as sent by [`Datagram::encode`] (copied up to its first zero byte), as decoded the 16
    /// bytes received.
    pub id: [u8; 16],
}

/// One lobby datagram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Datagram {
    Presence {
        name: Vec<u8>,
    },
    Advert(Advert),
    /// A chat line: the text as the receiver takes it (to its first zero byte or byte L − 1).
    Chat {
        text: Vec<u8>,
    },
}

/// The identifier as the original sends it: the bytes up to the first zero byte, then zeros.
pub fn sent_id(id: &[u8; 16]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for (o, b) in out.iter_mut().zip(id) {
        if *b == 0 {
            break;
        }
        *o = *b;
    }
    out
}

/// The identifier as a receiver keeps it: the first 15 received bytes and a zero byte.
pub fn stored_id(received: &[u8; 16]) -> [u8; 16] {
    let mut out = *received;
    out[15] = 0;
    out
}

impl Datagram {
    /// The datagram's bytes. A chat text is cut at a zero byte and to [`MAX_CHAT`] bytes (an engine never sends
    /// a longer line, §3.3).
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Datagram::Presence { name } => {
                let mut v = vec![TYPE_PRESENCE];
                text::put(&mut v, name);
                v
            }
            Datagram::Advert(a) => {
                let mut v = vec![TYPE_ADVERT];
                text::put(&mut v, &a.game);
                text::put(&mut v, &a.chronicle);
                v.extend_from_slice(&a.flags.to_le_bytes());
                v.extend_from_slice(&a.protocol.to_le_bytes());
                v.push(a.count);
                v.push(a.players);
                v.extend_from_slice(&sent_id(&a.id));
                v
            }
            Datagram::Chat { text } => {
                let t: Vec<u8> = text
                    .iter()
                    .take(MAX_CHAT)
                    .take_while(|b| **b != 0)
                    .copied()
                    .collect();
                let mut v = vec![TYPE_CHAT, (t.len() + 1) as u8, 0];
                v.extend_from_slice(&t);
                v.push(0);
                v
            }
        }
    }

    /// Decodes a datagram by §3 with the hardening of §10: a presence shorter than 33 bytes, an advert shorter than
    /// 91, a chat shorter than 3 bytes or with L = 0, and every other type give `None`; longer datagrams are accepted
    /// (extra bytes ignored). The length limit of 255 bytes is the reader's ([`Lobby::update`]).
    pub fn decode(b: &[u8]) -> Option<Datagram> {
        match *b.first()? {
            TYPE_PRESENCE if b.len() >= PRESENCE_LEN => Some(Datagram::Presence {
                name: text::take(&b[1..33]),
            }),
            TYPE_ADVERT if b.len() >= ADVERT_LEN => {
                let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
                let mut id = [0u8; 16];
                id.copy_from_slice(&b[75..91]);
                Some(Datagram::Advert(Advert {
                    game: text::take(&b[1..33]),
                    chronicle: text::take(&b[33..65]),
                    flags: u32_at(65),
                    protocol: u32_at(69),
                    count: b[73],
                    players: b[74],
                    id,
                }))
            }
            TYPE_CHAT if b.len() >= 3 && b[1] != 0 => {
                let l = usize::from(b[1]);
                let end = (3 + l - 1).min(b.len());
                let text = b[3..end].iter().take_while(|c| **c != 0).copied().collect();
                Some(Datagram::Chat { text })
            }
            _ => None,
        }
    }
}

/// Sends and receives lobby datagrams.
pub trait LobbyTransport {
    /// Sends one datagram to the lobby's broadcast destination. Failures are not reported (§2.5: the original does
    /// not tell the player).
    fn send(&mut self, datagram: &[u8]);
    /// The next waiting datagram with its full length and its IPv4 source address; `None` when none waits or the read
    /// fails.
    fn recv(&mut self) -> Option<(Vec<u8>, Ipv4Addr)>;
}

/// A transport that neither sends nor receives (a lobby whose port could not be bound shows empty, §2.5).
#[derive(Debug, Default)]
pub struct NullTransport;

impl LobbyTransport for NullTransport {
    fn send(&mut self, _datagram: &[u8]) {}
    fn recv(&mut self) -> Option<(Vec<u8>, Ipv4Addr)> {
        None
    }
}

/// The lobby socket over std UDP: bound to `local`, broadcast allowed, non-blocking, every datagram sent to
/// `dest`. The game uses [`UdpLobbyTransport::game`]; tests bind 127.0.0.1 with port 0.
#[derive(Debug)]
pub struct UdpLobbyTransport {
    sock: UdpSocket,
    dest: SocketAddrV4,
    buf: Vec<u8>,
}

impl UdpLobbyTransport {
    pub fn bind(local: SocketAddrV4, dest: SocketAddrV4) -> io::Result<Self> {
        let sock = UdpSocket::bind(local)?;
        sock.set_broadcast(true)?;
        sock.set_nonblocking(true)?;
        Ok(UdpLobbyTransport {
            sock,
            dest,
            buf: vec![0u8; 65_536],
        })
    }

    /// The game's socket: UDP 4994 on every local IPv4 address, datagrams to 255.255.255.255:4994.
    pub fn game() -> io::Result<Self> {
        UdpLobbyTransport::bind(
            SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, LOBBY_PORT),
            SocketAddrV4::new(Ipv4Addr::BROADCAST, LOBBY_PORT),
        )
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.sock.local_addr()
    }
}

impl LobbyTransport for UdpLobbyTransport {
    fn send(&mut self, datagram: &[u8]) {
        let _ = self.sock.send_to(datagram, self.dest);
    }

    fn recv(&mut self) -> Option<(Vec<u8>, Ipv4Addr)> {
        // ICMP errors of earlier sends can surface as read errors on some systems; skip a few of them.
        for _ in 0..16 {
            match self.sock.recv_from(&mut self.buf) {
                Ok((n, SocketAddr::V4(a))) => return Some((self.buf[..n].to_vec(), *a.ip())),
                Ok((_, SocketAddr::V6(_))) => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return None,
                Err(_) => continue,
            }
        }
        None
    }
}

/// A member's address and its queue of (datagram, source) pairs.
type Member = (Ipv4Addr, VecDeque<(Vec<u8>, Ipv4Addr)>);

#[derive(Debug, Default)]
struct LanInner {
    members: Vec<Member>,
}

/// An in-memory LAN of lobby sockets: a datagram one member sends reaches every member, the sender included (as a
/// limited broadcast does, §5.4), with the sender's address, in send order.
#[derive(Debug, Clone, Default)]
pub struct MemLan(Rc<RefCell<LanInner>>);

impl MemLan {
    pub fn new() -> Self {
        MemLan::default()
    }

    /// A new member socket at `addr`.
    pub fn join(&self, addr: Ipv4Addr) -> MemLanPort {
        let mut i = self.0.borrow_mut();
        i.members.push((addr, VecDeque::new()));
        MemLanPort {
            lan: self.clone(),
            index: i.members.len() - 1,
        }
    }

    /// A datagram from `src` that reaches every member (a peer outside the test's lobbies, a forged datagram).
    pub fn inject(&self, src: Ipv4Addr, bytes: &[u8]) {
        for (_, q) in &mut self.0.borrow_mut().members {
            q.push_back((bytes.to_vec(), src));
        }
    }
}

/// One member of a [`MemLan`].
#[derive(Debug)]
pub struct MemLanPort {
    lan: MemLan,
    index: usize,
}

impl MemLanPort {
    /// Takes the member off the LAN (its socket closed): it receives nothing more.
    pub fn close(&self) {
        let mut i = self.lan.0.borrow_mut();
        i.members[self.index].1.clear();
        i.members[self.index].0 = Ipv4Addr::UNSPECIFIED;
    }
}

impl LobbyTransport for MemLanPort {
    fn send(&mut self, datagram: &[u8]) {
        let src = self.lan.0.borrow().members[self.index].0;
        if src.is_unspecified() {
            return;
        }
        for (a, q) in &mut self.lan.0.borrow_mut().members {
            if !a.is_unspecified() {
                q.push_back((datagram.to_vec(), src));
            }
        }
    }

    fn recv(&mut self) -> Option<(Vec<u8>, Ipv4Addr)> {
        self.lan.0.borrow_mut().members[self.index].1.pop_front()
    }
}

/// An entry of the people list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub addr: Ipv4Addr,
    pub name: Vec<u8>,
    /// The lobby clock of the update that took its last datagram.
    pub time: u64,
}

/// An entry of the game list: every advert field, the identifier as kept, the source address and the time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameEntry {
    pub addr: Ipv4Addr,
    pub game: Vec<u8>,
    pub chronicle: Vec<u8>,
    pub flags: u32,
    pub protocol: u32,
    pub count: u8,
    pub players: u8,
    /// 15 received bytes and a zero byte.
    pub id: [u8; 16],
    pub time: u64,
}

impl GameEntry {
    /// The line of the game list: the game name, a space, the players count in parentheses.
    pub fn line(&self) -> Vec<u8> {
        let mut v = self.game.clone();
        v.extend_from_slice(format!(" ({})", self.players).as_bytes());
        v
    }

    /// The join's first check.
    pub fn protocol_ok(&self) -> bool {
        self.protocol == PROTOCOL
    }

    /// Whether the join asks for a password first.
    pub fn needs_password(&self) -> bool {
        self.flags & flags::PASSWORD != 0
    }
}

/// The game this lobby hosts: what its adverts carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hosted {
    pub game: Vec<u8>,
    pub chronicle: Vec<u8>,
    pub flags: u32,
    /// The occupied slots, counted at each send: the caller keeps it current ([`Lobby::set_players`]).
    pub players: u8,
    /// The DirectPlay session's instance identifier.
    pub id: [u8; 16],
}

/// What one update changed (for the screen).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LobbyUpdate {
    /// The people list changed (an entry added, renamed, refreshed or removed): redraw it.
    pub people_changed: bool,
    /// The game list changed.
    pub games_changed: bool,
    /// Chat lines to add to the room box, each `<name> text`.
    pub chat: Vec<Vec<u8>>,
    /// Datagrams this update sent.
    pub sent: usize,
}

/// One person's view of the LAN lobby: the local name, both lists, the hosted game and the timers.
#[derive(Debug, Clone)]
pub struct Lobby {
    name: Vec<u8>,
    people: Vec<Person>,
    games: Vec<GameEntry>,
    hosted: Option<Hosted>,
    playing: bool,
    presence_due: u64,
    advert_due: u64,
    sweep_due: u64,
}

impl Lobby {
    /// Entering the LAN lobby: both lists empty, nothing hosted, presence and sweep due at once; the local name
    /// cut to 31 bytes.
    pub fn new(name: &[u8]) -> Self {
        Lobby {
            name: text::cut(name),
            people: Vec::new(),
            games: Vec::new(),
            hosted: None,
            playing: false,
            presence_due: 0,
            advert_due: 0,
            sweep_due: 0,
        }
    }

    pub fn name(&self) -> &[u8] {
        &self.name
    }

    /// The local player's name (the chosen character's, cut to 31 bytes).
    pub fn set_name(&mut self, name: &[u8]) {
        self.name = text::cut(name);
    }

    pub fn people(&self) -> &[Person] {
        &self.people
    }

    pub fn games(&self) -> &[GameEntry] {
        &self.games
    }

    /// The game entry of an address (the screen keeps its chosen game by address).
    pub fn game_at(&self, addr: Ipv4Addr) -> Option<&GameEntry> {
        self.games.iter().find(|g| g.addr == addr)
    }

    pub fn hosted(&self) -> Option<&Hosted> {
        self.hosted.as_ref()
    }

    /// A game was created: its advert goes from the next update on, by the timing rule of §4.1; the next
    /// presence is due at once (both go in the next update, presence first).
    pub fn host(&mut self, game: Hosted) {
        let mut g = game;
        g.game = text::cut(&g.game);
        g.chronicle = text::cut(&g.chronicle);
        self.hosted = Some(g);
        self.presence_due = 0;
        self.advert_due = 0;
    }

    /// The hosted game's occupied slots, counted at each send.
    pub fn set_players(&mut self, n: u8) {
        if let Some(h) = self.hosted.as_mut() {
            h.players = n;
        }
    }

    /// While a game formed from the lobby is played: only the host's advert goes on; no presence, nothing
    /// read, no sweep. `false` when the lobby screen is shown again.
    pub fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    /// Leaving a game without leaving the lobby: the game list is emptied, every waiting datagram is read and
    /// thrown away, a host's advert stops. The people list is kept.
    pub fn leave_game(&mut self, t: &mut dyn LobbyTransport) {
        self.games.clear();
        while t.recv().is_some() {}
        self.hosted = None;
        self.playing = false;
    }

    /// Sends a room line as lobby chat: an empty line is not sent; the text is cut at a zero byte and
    /// to 251 bytes. Returns whether a datagram was sent.
    pub fn send_chat(&mut self, line: &[u8], t: &mut dyn LobbyTransport) -> bool {
        if line.is_empty() || line[0] == 0 {
            return false;
        }
        t.send(
            &Datagram::Chat {
                text: line.to_vec(),
            }
            .encode(),
        );
        true
    }

    /// One update at the lobby clock `now`: sending (presence, then the advert), then — unless playing —
    /// reading every waiting datagram and the sweep.
    pub fn update(&mut self, now: u64, t: &mut dyn LobbyTransport) -> LobbyUpdate {
        let mut u = LobbyUpdate::default();
        if !self.playing && now > self.presence_due {
            t.send(
                &Datagram::Presence {
                    name: self.name.clone(),
                }
                .encode(),
            );
            self.presence_due = now + SEND_PERIOD_MS;
            u.sent += 1;
        }
        if let Some(h) = &self.hosted
            && now > self.advert_due
        {
            t.send(
                &Datagram::Advert(Advert {
                    game: h.game.clone(),
                    chronicle: h.chronicle.clone(),
                    flags: h.flags,
                    protocol: PROTOCOL,
                    count: 0,
                    players: h.players,
                    id: h.id,
                })
                .encode(),
            );
            self.advert_due = now + SEND_PERIOD_MS;
            u.sent += 1;
        }
        if self.playing {
            return u;
        }
        while let Some((bytes, src)) = t.recv() {
            if bytes.len() > MAX_DATAGRAM {
                break;
            }
            self.receive(now, src, &bytes, &mut u);
        }
        if now >= self.sweep_due {
            self.sweep(now, &mut u);
            self.sweep_due = now + SWEEP_PERIOD_MS;
        }
        u
    }

    /// Handles one datagram of at most 255 bytes from `src`.
    pub fn receive(&mut self, now: u64, src: Ipv4Addr, bytes: &[u8], u: &mut LobbyUpdate) {
        match Datagram::decode(bytes) {
            Some(Datagram::Presence { name }) => {
                if let Some(p) = self.people.iter_mut().find(|p| p.addr == src) {
                    p.name = name;
                    p.time = now;
                } else if self.people.len() < MAX_PEOPLE {
                    self.people.push(Person {
                        addr: src,
                        name,
                        time: now,
                    });
                } else {
                    return;
                }
                u.people_changed = true;
            }
            Some(Datagram::Advert(a)) => {
                let e = GameEntry {
                    addr: src,
                    game: a.game,
                    chronicle: a.chronicle,
                    flags: a.flags,
                    protocol: a.protocol,
                    count: a.count,
                    players: a.players,
                    id: stored_id(&a.id),
                    time: now,
                };
                if let Some(g) = self.games.iter_mut().find(|g| g.addr == src) {
                    *g = e;
                } else if self.games.len() < MAX_GAMES {
                    self.games.push(e);
                } else {
                    return;
                }
                u.games_changed = true;
            }
            Some(Datagram::Chat { text }) => {
                if let Some(p) = self.people.iter().find(|p| p.addr == src) {
                    u.chat.push(chat_line(&p.name, &text));
                }
            }
            None => {}
        }
    }

    /// The sweep: every entry whose time plus 8000 ms is earlier than `now` goes, in one sweep (the MAY of §6).
    fn sweep(&mut self, now: u64, u: &mut LobbyUpdate) {
        let (np, ng) = (self.people.len(), self.games.len());
        self.people.retain(|p| p.time + EXPIRY_MS >= now);
        self.games.retain(|g| g.time + EXPIRY_MS >= now);
        u.people_changed |= self.people.len() != np;
        u.games_changed |= self.games.len() != ng;
    }
}

/// The room line of a received chat: `<`, the name, `>`, a space, the text.
pub fn chat_line(name: &[u8], text: &[u8]) -> Vec<u8> {
    let mut v = vec![b'<'];
    v.extend_from_slice(name);
    v.extend_from_slice(b"> ");
    v.extend_from_slice(text);
    v
}

/// The line of the people list: the text of `UI_NET_PLAYER`, a space, the index from 0, `: `, the name.
pub fn people_line(player_word: &[u8], index: usize, name: &[u8]) -> Vec<u8> {
    let mut v = player_word.to_vec();
    v.extend_from_slice(format!(" {index}: ").as_bytes());
    v.extend_from_slice(name);
    v
}
