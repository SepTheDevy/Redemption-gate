//! The sans-IO DirectPlay 4 endpoint: one machine of a session, host or joiner ([MC-DPL4CS] section 3).
//!
//! The caller feeds received datagrams and stream messages ([`Endpoint::handle_datagram`],
//! [`Endpoint::handle_stream`]), the passage of time ([`Endpoint::handle_timeout`] at [`Endpoint::poll_timeout`]) and
//! the higher-layer requests (host, enumerate, join, create players, send); it takes out what to transmit
//! ([`Endpoint::poll_transmit`]) and what happened ([`Endpoint::poll_event`]). Time is a caller-given millisecond
//! count; the tick counts of the protocol are its low 32 bits.

use crate::msg::{
    AddForward, AddForwardRequest, Body, Chat, CreateGroup, CreatePlayer, DataChanged,
    EnumPlayersReply, EnumSessions, EnumSessionsReply, Form, IAmNameServer, Inner, Multicast,
    NameChanged, Packet, Ping, PlayerGroupIds, PlayerMessage, RequestPlayerReply,
    SessionDescChanged, SuperEnumPlayersReply, SystemMessage, hresult,
};
use crate::packetize::{self, Action, PacketizeConfig, Packetizer};
use crate::reliable::{self, AnyLink, Datagram, ReliableConfig};
use crate::rng::Rng;
use crate::sp::{self, SpPrefix};
use crate::structs::{
    PackedPlayer, SecurityDesc, SessionDesc, SpAddresses, SuperPackedPlayer, Width, dialect,
    enum_flags, player_flags, request_flags, session_flags,
};
use crate::wire::{Guid, WStr};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::net::{Ipv4Addr, SocketAddrV4};

/// A player or group identifier.
pub type PlayerId = u32;

/// Every parameter the game profile may fix. Defaults are the values of [MC-DPL4CS] / [MC-DPL4R] where they give one.
#[derive(Debug, Clone)]
pub struct Config {
    /// Game.ApplicationGuid.
    pub application: Guid,
    /// The dialect this endpoint speaks (header Version and system-player version).
    pub version: u16,
    /// Seed of the generator for the instance GUID, the identifier mask and message GUIDs.
    pub seed: u64,
    /// Session Enumeration Timer (3.1.2.1; <15>: 5 s).
    pub enum_timeout_ms: u64,
    /// Reliable API Timer (3.1.2.2: 5 s).
    pub reliable_api_timeout_ms: u64,
    /// How long a joiner waits for the name table after `DPSP_MSG_ADDFORWARDREQUEST` (README choice S4).
    pub join_name_table_timeout_ms: u64,
    /// Name Table Population Timer (3.2.2.1: 15 s).
    pub name_table_timeout_ms: u64,
    /// Ping Timer period (3.1.2.5 / 3.2.2.2: 35 s).
    pub ping_period_ms: u64,
    /// Unanswered pings before a machine is taken for gone (3.1.6.2 / 3.2.6.2: 8).
    pub ping_limit: u32,
    /// Window for `DPSP_MSG_CREATEPLAYERVERIFY` (2.2.22: 40 s).
    pub create_verify_window_ms: u64,
    /// Largest framed datagram; larger non-guaranteed messages are sent as `DPSP_MSG_PACKET` fragments.
    pub max_datagram: usize,
    /// Largest framed stream message; larger guaranteed messages go as `DPSP_MSG_PACKET2_DATA` fragments.
    pub max_stream_message: usize,
    /// Fragment data size of `DPSP_MSG_PACKET2_DATA`.
    pub packet2_fragment: usize,
    /// HRESULT the host returns in `DPSP_MSG_ADDFORWARDREPLY` for a wrong password (README choice S3, Q2605).
    pub wrong_password_result: u32,
    /// Treat the loss of the stream connection to the host as the host leaving (README choice S7).
    pub stream_loss_is_session_loss: bool,
    /// Parameters of the reliable links ([MC-DPL4R]).
    pub reliable: ReliableConfig,
    /// Parameters of the large-message path.
    pub packetize: PacketizeConfig,

    // ----- What a game profile may fix beyond the documents (README "The game's profile"; defaults keep the
    // behaviour of the documents) -----
    /// Wire form of system messages (header order, PackedOffset of the fragment messages).
    pub form: Form,
    /// System messages other than PING / PINGREPLY go over the stream connection even to a machine reached through
    /// the reliable protocol (which then carries only player messages and pings).
    pub system_messages_on_stream: bool,
    /// A joiner and a client send their stream messages (enumeration excepted) wrapped in a single-part
    /// `DPSP_MSG_PACKET`.
    pub wrap_client_messages: bool,
    /// `DPSP_MSG_DELETEPLAYER` goes wrapped in a single-part `DPSP_MSG_PACKET` from either side.
    pub wrap_delete_player: bool,
    /// The server player a host creates together with the session.
    pub server_player: Option<ServerPlayer>,
    /// The system player a joiner announces in `DPSP_MSG_ADDFORWARDREQUEST` has the PG flag (2.2.2).
    pub joiner_system_in_group: bool,
    /// The last field of `DPSP_MSG_ADDFORWARDREQUEST` carries the session's Reserved1 instead of a tick count.
    pub add_forward_tick_is_reserved1: bool,
    /// A fixed high half of every identifier a host hands out (None: a counter from 0, README choice S2).
    pub id_high: Option<u16>,
    /// The identifier mask (Reserved1) of a hosted session (None: random from the seed).
    pub identifier_mask: Option<u32>,
    /// The instance GUID of a hosted session (None: random from the seed).
    pub instance: Option<Guid>,
    /// What the name table of a client/server session holds.
    pub name_table: NameTableForm,
    /// A host tells the machines already in the session of a joiner (`DPSP_MSG_ADDFORWARD`, waiting for every
    /// `DPSP_MSG_ADDFORWARDACK` before the name table, 3.2.5.5 / 3.2.5.6) and of a machine it found gone. False: a
    /// join runs between the joiner and the host only and nothing of a machine's coming or going reaches the others.
    pub forward_joins: bool,
    /// Every packed player carries the service-provider data of its machine (not only system players).
    pub sp_data_on_every_player: bool,
    /// IDTo of `DPSP_MSG_CREATEPLAYER` and `DPSP_MSG_DELETEPLAYER`: the receiving machine's system player (else 0).
    pub id_to_receiver: bool,
    /// A host that leaves deletes each client's players on that client (IDTo 0), and a client accepts the host
    /// deleting its own players.
    pub host_deletes_client_players: bool,
    /// The IdFrom index of a reliable frame that carries a player message is the sending player's (else the sending
    /// machine's system player's).
    pub frame_from_sending_player: bool,
    /// `DPSP_MSG_PINGREPLY` carries the replier's own system player in IDFrom (else the pinging player's).
    pub ping_reply_own_id: bool,
    /// PING and PINGREPLY frames always ask for an acknowledgement (SAK).
    pub sak_on_pings: bool,
    /// Consecutive silent Ping Timer ticks before the first PING to a machine (0: at the first silent tick).
    pub ping_grace_ticks: u32,
    /// Every receipt from a machine (reliable ACK frames included) ends its silence, not only messages.
    pub any_receipt_resets_silence: bool,
    /// A host takes a machine for gone when nothing was received from it for this long.
    pub host_silent_drop_ms: Option<u64>,
    /// A reliable link that gave up takes its machine out of the session (else the link only stops sending, and the
    /// keep-alive rules decide).
    pub link_failure_drops_machine: bool,
    /// Largest application payload [`Endpoint::send`] accepts.
    pub max_payload: Option<usize>,
    /// Sessions reported per enumeration.
    pub enum_reply_limit: usize,
}

/// The server player of a profile: a fixed identifier, its packed-player flags and the player index its reliable
/// frames carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerPlayer {
    pub id: PlayerId,
    pub flags: u32,
    pub index: u16,
}

/// The entries of the name table of a client/server session (CS flag).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameTableForm {
    /// `DPSP_MSG_ENUMPLAYERSREPLY` with the system players (2.2.28 note).
    SystemPlayers,
    /// `DPSP_MSG_ENUMPLAYERSREPLY` with every player but the joiner's own: system players first, then the others.
    EveryPlayerButJoiner,
    /// `DPSP_MSG_ENUMPLAYERSREPLY` with the host's own players only: its system player first, then the others (no
    /// other machine's players, however many machines the session has).
    HostPlayers,
}

impl Config {
    pub fn new(application: Guid) -> Self {
        Config {
            application,
            version: dialect::DX9,
            seed: 1,
            enum_timeout_ms: 5_000,
            reliable_api_timeout_ms: 5_000,
            join_name_table_timeout_ms: 20_000,
            name_table_timeout_ms: 15_000,
            ping_period_ms: 35_000,
            ping_limit: 8,
            create_verify_window_ms: 40_000,
            max_datagram: 1_400,
            max_stream_message: sp::MAX_FRAMED,
            packet2_fragment: 0x4000,
            wrong_password_result: hresult::E_ACCESSDENIED,
            stream_loss_is_session_loss: true,
            reliable: ReliableConfig::default(),
            packetize: PacketizeConfig::default(),
            form: Form::DOCUMENTS,
            system_messages_on_stream: false,
            wrap_client_messages: false,
            wrap_delete_player: false,
            server_player: None,
            joiner_system_in_group: true,
            add_forward_tick_is_reserved1: false,
            id_high: None,
            identifier_mask: None,
            instance: None,
            name_table: NameTableForm::SystemPlayers,
            forward_joins: true,
            sp_data_on_every_player: false,
            id_to_receiver: false,
            host_deletes_client_players: false,
            frame_from_sending_player: false,
            ping_reply_own_id: false,
            sak_on_pings: false,
            ping_grace_ticks: 0,
            any_receipt_resets_silence: false,
            host_silent_drop_ms: None,
            link_failure_drops_machine: true,
            max_payload: None,
            enum_reply_limit: usize::MAX,
        }
    }
}

/// What a host sets up ([MC-DPL4CS] 1.3, 2.2.5).
#[derive(Debug, Clone)]
pub struct SessionParams {
    pub name: String,
    pub password: Option<String>,
    pub max_players: u32,
    pub flags: u32,
    pub user: [u32; 4],
}

/// The local ports the driver bound; the engine announces them in its headers and service-provider data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalPorts {
    pub stream: u16,
    pub datagram: u16,
}

/// Where a transmit goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// TCP to this address (the stream address of a machine).
    Stream(SocketAddrV4),
    /// UDP to this address.
    Datagram(SocketAddrV4),
    /// UDP broadcast (255.255.255.255) to this port.
    Broadcast(u16),
    /// TCP to this address over a new connection that is closed right after the message.
    StreamOnce(SocketAddrV4),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transmit {
    pub route: Route,
    pub bytes: Vec<u8>,
}

/// A session found by enumeration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInfo {
    /// The host's stream address (the reply's source address and the port of its header).
    pub host: SocketAddrV4,
    pub desc: SessionDesc,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JoinError {
    /// The host answered with this HRESULT (for example DPERR_NONEWPLAYERS).
    Refused(u32),
    Timeout,
    /// The host went away while the join was in progress.
    HostGone,
    /// A feature this implementation does not provide (secure sessions).
    Unsupported(&'static str),
}

/// Whom a player message is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Player(PlayerId),
    Group(PlayerId),
    /// Every player but the sender.
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    SessionFound(SessionInfo),
    EnumerationDone,
    /// This machine is hosting.
    Hosting {
        system: PlayerId,
    },
    Joined {
        system: PlayerId,
    },
    JoinFailed(JoinError),
    PlayerCreated {
        id: PlayerId,
        system: PlayerId,
        local: bool,
        name: String,
    },
    PlayerCreateFailed {
        result: u32,
    },
    PlayerDestroyed {
        id: PlayerId,
        system: PlayerId,
    },
    SystemJoined {
        system: PlayerId,
    },
    SystemLeft {
        system: PlayerId,
    },
    GroupCreated {
        id: PlayerId,
        local: bool,
    },
    GroupDestroyed {
        id: PlayerId,
    },
    GroupMembership {
        group: PlayerId,
        member: PlayerId,
        added: bool,
    },
    PlayerDataChanged {
        id: PlayerId,
    },
    PlayerNameChanged {
        id: PlayerId,
    },
    GroupDataChanged {
        id: PlayerId,
    },
    GroupNameChanged {
        id: PlayerId,
    },
    SessionDescChanged,
    Received {
        from: Option<PlayerId>,
        to: Option<PlayerId>,
        data: Vec<u8>,
        guaranteed: bool,
    },
    Chat {
        from: PlayerId,
        to: PlayerId,
        text: String,
    },
    Voice {
        from: PlayerId,
        to: PlayerId,
        data: Vec<u8>,
    },
    /// A guaranteed message to this machine could not be delivered; the machine is treated as gone.
    SendFailed {
        system: PlayerId,
    },
    HostMigrated {
        host: PlayerId,
    },
    /// The session ended for this machine (host gone without migration, `DPSP_MSG_YOUAREDEAD`, ...).
    SessionLost,
    /// Answer to [`Endpoint::enumerate_players`].
    PlayersListed {
        desc: SessionDesc,
        players: Vec<(PlayerId, PlayerId, String)>,
    },
}

/// Why a higher-layer request was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    NotInSession,
    Busy,
    UnknownPlayer,
    TooLarge,
}

/// One entry of the name table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub id: PlayerId,
    pub system: PlayerId,
    pub flags: u32,
    pub short_name: Option<WStr>,
    pub long_name: Option<WStr>,
    pub data: Vec<u8>,
    pub version: u32,
    pub local: bool,
    pub created_at: u64,
}

impl Player {
    pub fn is_system(&self) -> bool {
        self.flags & player_flags::SYSTEM_PLAYER != 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: PlayerId,
    pub owner: PlayerId,
    pub flags: u32,
    pub short_name: Option<WStr>,
    pub long_name: Option<WStr>,
    pub data: Vec<u8>,
    pub parent: PlayerId,
    pub members: BTreeSet<PlayerId>,
    pub shortcuts: BTreeSet<PlayerId>,
}

#[derive(Debug, Clone)]
struct System {
    stream: SocketAddrV4,
    datagram: SocketAddrV4,
    chatter: bool,
    missed: u32,
    /// When anything was last received from this machine.
    last_heard: u64,
    /// The join of this machine is complete (the reliable protocol is used to it from then on).
    connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum JoinStage {
    RequestingId,
    AwaitingNameTable,
}

#[derive(Debug, Clone)]
struct Join {
    stage: JoinStage,
    host: SocketAddrV4,
    deadline: u64,
    password: Option<WStr>,
    desc: SessionDesc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Role {
    Idle,
    Host,
    Joining,
    Client,
}

#[derive(Debug, Clone)]
enum PendingKind {
    Player {
        short: Option<WStr>,
        long: Option<WStr>,
        data: Vec<u8>,
    },
    Group {
        short: Option<WStr>,
        long: Option<WStr>,
        data: Vec<u8>,
        parent: PlayerId,
    },
}

#[derive(Debug, Clone)]
struct Pending {
    kind: PendingKind,
    deadline: u64,
}

#[derive(Debug, Clone)]
enum JoinerStage {
    AwaitAddForward,
    AwaitAcks(BTreeSet<PlayerId>),
}

#[derive(Debug, Clone)]
struct Joiner {
    reply: SocketAddrV4,
    stage: JoinerStage,
    deadline: u64,
}

/// Player and group identifiers of [MC-DPL4CS] 3.2.5.4: a free zero-based index in the low 16 bits, a counter in
/// the high 16 bits, XOR the session's Reserved1 value.
#[derive(Debug, Clone, Default)]
struct IdAllocator {
    mask: u32,
    counter: u16,
    used: BTreeSet<u16>,
    /// Every index handed out (or adopted) in the session: under a fixed high half an index is never handed out
    /// twice.
    handed: BTreeSet<u16>,
    /// A fixed high half (profile), instead of the counter.
    fixed_high: Option<u16>,
    /// The server player's fixed identifier and index, never handed out.
    reserved: Option<(PlayerId, u16)>,
}

impl IdAllocator {
    fn new(mask: u32, cfg: &Config) -> Self {
        IdAllocator {
            mask,
            fixed_high: cfg.id_high,
            reserved: cfg.server_player.map(|s| (s.id, s.index)),
            ..Default::default()
        }
    }

    fn alloc(&mut self) -> Option<PlayerId> {
        if let Some(high) = self.fixed_high {
            // The lowest index not handed out before under the fixed high half.
            for index in 0..=u16::MAX {
                if self.used.contains(&index)
                    || self.handed.contains(&index)
                    || self.reserved.is_some_and(|r| r.1 == index)
                {
                    continue;
                }
                let id = (((high as u32) << 16) | index as u32) ^ self.mask;
                if id == 0 || id == u32::MAX || self.reserved.is_some_and(|r| r.0 == id) {
                    continue;
                }
                self.used.insert(index);
                self.handed.insert(index);
                return Some(id);
            }
            return None;
        }
        for _ in 0..4 {
            let index = (0..=u16::MAX).find(|i| !self.used.contains(i))?;
            let id = (((self.counter as u32) << 16) | index as u32) ^ self.mask;
            self.counter = self.counter.wrapping_add(1);
            // Zero and all-ones are never handed out (README choice S2).
            if id != 0 && id != u32::MAX {
                self.used.insert(index);
                return Some(id);
            }
        }
        None
    }

    fn free(&mut self, id: PlayerId) {
        if self.reserved.is_some_and(|r| r.0 == id) {
            return;
        }
        self.used.remove(&(((id ^ self.mask) & 0xFFFF) as u16));
    }

    fn adopt(&mut self, id: PlayerId) {
        if self.reserved.is_some_and(|r| r.0 == id) {
            return;
        }
        let raw = id ^ self.mask;
        self.used.insert((raw & 0xFFFF) as u16);
        self.handed.insert((raw & 0xFFFF) as u16);
        if self.fixed_high.is_none() {
            self.counter = self.counter.max(((raw >> 16) as u16).wrapping_add(1));
        }
    }
}

/// Origin of a received message.
#[derive(Debug, Clone, Copy)]
struct Origin {
    ip: Ipv4Addr,
    /// Stream address for replies: the source IP and the port of the header's SockAddr.
    reply: Option<SocketAddrV4>,
    /// Source address of a datagram.
    datagram: Option<SocketAddrV4>,
    /// The sending machine, when known.
    system: Option<PlayerId>,
    guaranteed: bool,
}

/// Sizes of the internal state, for the bounded-memory checks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Footprint {
    pub players: usize,
    pub groups: usize,
    pub systems: usize,
    pub links: usize,
    pub link_bytes: usize,
    pub reassembly_bytes: usize,
    pub queued_transmits: usize,
    pub queued_events: usize,
    pub joiners: usize,
}

/// One DirectPlay 4 machine.
#[derive(Debug)]
pub struct Endpoint {
    cfg: Config,
    ports: LocalPorts,
    rng: Rng,
    role: Role,
    desc: Option<SessionDesc>,
    session_name: Option<WStr>,
    password: Option<WStr>,
    my_system: Option<PlayerId>,
    host_system: Option<PlayerId>,
    migrating: bool,
    players: BTreeMap<PlayerId, Player>,
    groups: BTreeMap<PlayerId, Group>,
    systems: BTreeMap<PlayerId, System>,
    join: Option<Join>,
    enum_deadline: Option<u64>,
    enum_seen: BTreeSet<Guid>,
    list_deadline: Option<u64>,
    pending: VecDeque<Pending>,
    alloc: IdAllocator,
    joiners: BTreeMap<PlayerId, Joiner>,
    ping_deadline: Option<u64>,
    links: BTreeMap<SocketAddrV4, AnyLink>,
    packetizer: Packetizer,
    out: VecDeque<Transmit>,
    events: VecDeque<Event>,
    depth: u32,
}

/// Largest name table (players plus groups) an endpoint keeps; entries beyond it are ignored.
pub const MAX_NAME_TABLE: usize = 4096;
/// Nesting depth of re-injected messages (multicast, wrapper, reassembly).
const MAX_DEPTH: u32 = 4;
/// Joins in progress a host keeps at once; further join requests are refused with DPERR_NONEWPLAYERS.
const MAX_JOINERS: usize = 64;

/// Upper bound of queued transmits and events (the oldest are dropped beyond it, so that a caller that stops
/// polling cannot make the endpoint grow without limit).
const QUEUE_CAP: usize = 65_536;

impl Endpoint {
    pub fn new(cfg: Config, ports: LocalPorts) -> Self {
        let rng = Rng::new(cfg.seed);
        let packetizer = Packetizer::new(cfg.packetize.clone());
        Endpoint {
            cfg,
            ports,
            rng,
            role: Role::Idle,
            desc: None,
            session_name: None,
            password: None,
            my_system: None,
            host_system: None,
            migrating: false,
            players: BTreeMap::new(),
            groups: BTreeMap::new(),
            systems: BTreeMap::new(),
            join: None,
            enum_deadline: None,
            enum_seen: BTreeSet::new(),
            list_deadline: None,
            pending: VecDeque::new(),
            alloc: IdAllocator::default(),
            joiners: BTreeMap::new(),
            ping_deadline: None,
            links: BTreeMap::new(),
            packetizer,
            out: VecDeque::new(),
            events: VecDeque::new(),
            depth: 0,
        }
    }

    // ----- Queries -----

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    pub fn ports(&self) -> LocalPorts {
        self.ports
    }

    pub fn is_host(&self) -> bool {
        self.role == Role::Host
    }

    pub fn in_session(&self) -> bool {
        matches!(self.role, Role::Host | Role::Client)
    }

    pub fn system_id(&self) -> Option<PlayerId> {
        self.my_system
    }

    pub fn host_id(&self) -> Option<PlayerId> {
        self.host_system
    }

    pub fn session(&self) -> Option<&SessionDesc> {
        self.desc.as_ref()
    }

    pub fn players(&self) -> impl Iterator<Item = &Player> {
        self.players.values()
    }

    pub fn player(&self, id: PlayerId) -> Option<&Player> {
        self.players.get(&id)
    }

    pub fn groups(&self) -> impl Iterator<Item = &Group> {
        self.groups.values()
    }

    /// Non-system players of the session.
    pub fn player_count(&self) -> usize {
        self.players.values().filter(|p| !p.is_system()).count()
    }

    pub fn footprint(&self) -> Footprint {
        Footprint {
            players: self.players.len(),
            groups: self.groups.len(),
            systems: self.systems.len(),
            links: self.links.len(),
            link_bytes: self.links.values().map(AnyLink::held_bytes).sum(),
            reassembly_bytes: self.packetizer.held_bytes(),
            queued_transmits: self.out.len(),
            queued_events: self.events.len(),
            joiners: self.joiners.len(),
        }
    }

    /// Messages waiting in the send queue: given to a reliable link and not yet in any frame (its window was full).
    /// What a driver has not yet taken from [`Endpoint::poll_transmit`] is not counted: every poll takes it all.
    pub fn send_queue(&self) -> usize {
        self.links.values().map(AnyLink::queued).sum()
    }

    /// Cancels the messages of the send queue (those [`Endpoint::send_queue`] counts); frames in flight stay.
    pub fn cancel_send_queue(&mut self) {
        for l in self.links.values_mut() {
            l.cancel_queued();
        }
    }

    // ----- Output -----

    pub fn poll_transmit(&mut self) -> Option<Transmit> {
        self.out.pop_front()
    }

    pub fn poll_event(&mut self) -> Option<Event> {
        self.events.pop_front()
    }

    pub fn poll_timeout(&self) -> Option<u64> {
        let mut t: Option<u64> = None;
        let mut take = |x: Option<u64>| {
            if let Some(x) = x {
                t = Some(t.map_or(x, |y| y.min(x)));
            }
        };
        take(self.enum_deadline);
        take(self.list_deadline);
        take(self.join.as_ref().map(|j| j.deadline));
        take(self.pending.iter().map(|p| p.deadline).min());
        take(self.joiners.values().map(|j| j.deadline).min());
        take(self.ping_deadline);
        take(self.links.values().filter_map(AnyLink::next_timeout).min());
        take(self.packetizer.next_timeout());
        take(self.silent_drop_deadline());
        t
    }

    /// The earliest time the host's silence rule (`host_silent_drop_ms`) takes a machine for gone.
    fn silent_drop_deadline(&self) -> Option<u64> {
        let d = self.cfg.host_silent_drop_ms?;
        if !self.is_host() {
            return None;
        }
        self.systems.values().map(|s| s.last_heard + d).min()
    }

    fn emit(&mut self, e: Event) {
        if self.events.len() >= QUEUE_CAP {
            self.events.pop_front();
        }
        self.events.push_back(e);
    }

    fn push(&mut self, route: Route, bytes: Vec<u8>) {
        if self.out.len() >= QUEUE_CAP {
            self.out.pop_front();
        }
        self.out.push_back(Transmit { route, bytes });
    }

    // ----- Helpers -----

    fn sys(&self, body: Body) -> Vec<u8> {
        SystemMessage::new(self.cfg.version, body).encode_with(self.cfg.form)
    }

    fn decode_inner(&self, b: &[u8]) -> Option<Inner> {
        let nm = self.session_flag(session_flags::NO_MESSAGE_ID);
        Inner::decode_with(b, nm, self.cfg.form).ok()
    }

    fn is_server_player(&self, id: PlayerId) -> bool {
        self.cfg.server_player.is_some_and(|s| s.id == id)
    }

    /// Something arrived from a machine: its silence ends.
    fn heard(&mut self, now: u64, sys: Option<PlayerId>) {
        if let Some(s) = sys.and_then(|s| self.systems.get_mut(&s)) {
            s.chatter = true;
            s.missed = 0;
            s.last_heard = s.last_heard.max(now);
        }
    }

    fn prefix(&self) -> SpPrefix {
        SpPrefix::local(self.ports.stream)
    }

    fn session_flag(&self, f: u32) -> bool {
        self.desc.as_ref().is_some_and(|d| d.has(f))
    }

    fn mask(&self) -> u32 {
        self.desc.as_ref().map_or(0, |d| d.reserved1)
    }

    fn index_of(&self, id: PlayerId) -> u16 {
        if let Some(sp) = self.cfg.server_player
            && sp.id == id
        {
            return sp.index;
        }
        ((id ^ self.mask()) & 0xFFFF) as u16
    }

    fn player_by_index(&self, index: u16) -> Option<PlayerId> {
        if let Some(sp) = self.cfg.server_player
            && sp.index == index
        {
            return self.players.contains_key(&sp.id).then_some(sp.id);
        }
        let mask = self.mask();
        let mut found = None;
        for p in self.players.values() {
            if self.is_server_player(p.id) {
                continue;
            }
            if ((p.id ^ mask) & 0xFFFF) as u16 == index {
                if p.is_system() {
                    return Some(p.id);
                }
                found = Some(p.id);
            }
        }
        found
    }

    fn local_sp_data(&self) -> Vec<u8> {
        SpAddresses::local(self.ports.stream, self.ports.datagram).encode()
    }

    fn system_by_stream(&self, a: SocketAddrV4) -> Option<PlayerId> {
        self.systems
            .iter()
            .find(|(_, s)| s.stream == a)
            .map(|(id, _)| *id)
    }

    fn system_by_datagram(&self, a: SocketAddrV4) -> Option<PlayerId> {
        self.systems
            .iter()
            .find(|(_, s)| s.datagram == a)
            .map(|(id, _)| *id)
    }

    fn reliable_to(&self, sys: PlayerId) -> bool {
        self.session_flag(session_flags::RELIABLE_PROTOCOL)
            && self.in_session()
            && self.systems.get(&sys).is_some_and(|s| s.connected)
    }

    fn push_stream(&mut self, to: SocketAddrV4, inner: &[u8]) {
        if let Ok(b) = sp::frame(&self.prefix(), inner) {
            self.push(Route::Stream(to), b);
        }
    }

    fn push_datagram(&mut self, to: SocketAddrV4, inner: &[u8]) {
        if let Ok(b) = sp::frame(&self.prefix(), inner) {
            self.push(Route::Datagram(to), b);
        }
    }

    /// A message for a machine's stream connection; joiner and client messages and DELETEPLAYER are wrapped in a
    /// single-part `DPSP_MSG_PACKET` when the profile says so.
    fn push_stream_body(&mut self, to: SocketAddrV4, body: Body) {
        let wrap = (self.cfg.wrap_delete_player && matches!(body, Body::DeletePlayer(_)))
            || (self.cfg.wrap_client_messages
                && matches!(self.role, Role::Joining | Role::Client)
                && !matches!(body, Body::EnumSessions(_)));
        let inner = self.sys(body);
        let inner = if wrap {
            let message = Guid::random(&mut self.rng);
            let message_size = inner.len() as u32;
            self.sys(Body::Packet(Packet {
                message,
                packet_index: 0,
                offset: 0,
                total_packets: 1,
                message_size,
                data: inner,
            }))
        } else {
            inner
        };
        self.push_stream(to, &inner);
    }

    /// True when the reliable link to this machine gave up and the profile then sends nothing more to it.
    fn silenced(&self, s: &System) -> bool {
        !self.cfg.link_failure_drops_machine
            && self.links.get(&s.datagram).is_some_and(AnyLink::failed)
    }

    fn flush_link(&mut self, addr: SocketAddrV4) {
        let mut frames = Vec::new();
        if let Some(l) = self.links.get_mut(&addr) {
            while let Some(d) = l.poll_transmit() {
                frames.push(d.encode());
            }
        }
        for f in frames {
            self.push(Route::Datagram(addr), f);
        }
    }

    /// Sends an inner message to a remote machine: over its reliable link when the session uses the reliable
    /// protocol, otherwise guaranteed over the stream and non-guaranteed as a datagram (2.1, 3.1.4.16.2 <17>), with
    /// the large-message fragments of 3.1.4.18 when it does not fit.
    fn send_inner(&mut self, now: u64, sys: PlayerId, inner: Vec<u8>, guaranteed: bool) {
        self.send_inner_from(now, sys, inner, guaranteed, None, false);
    }

    /// [`Endpoint::send_inner`] for a message of player `from` (its index goes into reliable frames when the profile
    /// says so); `force_sak` asks for an acknowledgement of the frame.
    fn send_inner_from(
        &mut self,
        now: u64,
        sys: PlayerId,
        inner: Vec<u8>,
        guaranteed: bool,
        from: Option<PlayerId>,
        force_sak: bool,
    ) {
        let Some(s) = self.systems.get(&sys).cloned() else {
            return;
        };
        if self.silenced(&s) {
            return;
        }
        if self.reliable_to(sys) {
            let sender = from
                .filter(|_| self.cfg.frame_from_sending_player)
                .or(self.my_system)
                .unwrap_or(0);
            let from = self.index_of(sender);
            let to = self.index_of(sys);
            let cfg = self.cfg.reliable.clone();
            let link = self
                .links
                .entry(s.datagram)
                .or_insert_with(|| AnyLink::new(cfg));
            if link
                .send(now, inner, guaranteed, from, to, force_sak)
                .is_err()
            {
                self.emit(Event::SendFailed { system: sys });
            }
            self.flush_link(s.datagram);
            return;
        }
        let framed_len = sp::PREFIX_LEN + inner.len();
        if guaranteed {
            if framed_len <= self.cfg.max_stream_message {
                self.push_stream(s.stream, &inner);
            } else {
                let guid = Guid::random(&mut self.rng);
                let frags = packetize::split(guid, &inner, self.cfg.packet2_fragment, true);
                let actions = self.packetizer.start(now, sys, guid, frags);
                self.run_actions(now, actions);
            }
        } else if framed_len <= self.cfg.max_datagram {
            self.push_datagram(s.datagram, &inner);
        } else {
            let guid = Guid::random(&mut self.rng);
            let chunk = self
                .cfg
                .max_datagram
                .saturating_sub(sp::PREFIX_LEN + 48)
                .max(16);
            for body in packetize::split(guid, &inner, chunk, false) {
                let m = self.sys(body);
                self.push_datagram(s.datagram, &m);
            }
        }
    }

    fn run_actions(&mut self, now: u64, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Send { dest, body } => {
                    let m = self.sys(body);
                    if let Some(s) = self.systems.get(&dest).map(|s| s.stream) {
                        self.push_stream(s, &m);
                    }
                }
                Action::Failed { dest } => {
                    self.emit(Event::SendFailed { system: dest });
                    self.system_gone(now, dest);
                }
            }
        }
    }

    fn send_body(&mut self, now: u64, sys: PlayerId, body: Body, guaranteed: bool) {
        let ping = matches!(body, Body::Ping(_) | Body::PingReply(_));
        if self.cfg.system_messages_on_stream && !ping {
            if let Some(s) = self.systems.get(&sys).cloned()
                && !self.silenced(&s)
            {
                self.push_stream_body(s.stream, body);
            }
            return;
        }
        let m = self.sys(body);
        self.send_inner_from(now, sys, m, guaranteed, None, ping && self.cfg.sak_on_pings);
    }

    /// One message per other machine, built for each (IDTo = that machine's system player when the profile says
    /// so); otherwise as [`Endpoint::broadcast_body`].
    fn broadcast_each(&mut self, now: u64, make: impl Fn(PlayerId) -> Body) {
        if !self.cfg.id_to_receiver {
            self.broadcast_body(now, make(0), None);
            return;
        }
        for s in self.remote_systems() {
            self.send_body(now, s, make(s), true);
        }
    }

    fn remote_systems(&self) -> Vec<PlayerId> {
        self.systems.keys().copied().collect()
    }

    /// A message for every other machine: through the host in a `DPSP_MSG_ASK4MULTICAST` when the session routes
    /// through the server (MS flag) and this machine is not the host, otherwise to each machine.
    fn broadcast_body(&mut self, now: u64, body: Body, except: Option<PlayerId>) {
        let inner = self.sys(body);
        if self.session_flag(session_flags::MULTICAST_SERVER) && !self.is_host() {
            if let (Some(host), Some(me)) = (self.host_system, self.my_system) {
                let wrap = Body::Ask4Multicast(Multicast {
                    group_to: 0,
                    player_from: me,
                    message: inner,
                });
                self.send_body(now, host, wrap, true);
            }
            return;
        }
        for s in self.remote_systems() {
            if Some(s) != except {
                self.send_inner(now, s, inner.clone(), true);
            }
        }
    }

    fn reset(&mut self) {
        self.role = Role::Idle;
        self.desc = None;
        self.session_name = None;
        self.password = None;
        self.my_system = None;
        self.host_system = None;
        self.migrating = false;
        self.players.clear();
        self.groups.clear();
        self.systems.clear();
        self.join = None;
        self.pending.clear();
        self.alloc = IdAllocator::default();
        self.joiners.clear();
        self.ping_deadline = None;
        self.links.clear();
        self.packetizer = Packetizer::new(self.cfg.packetize.clone());
    }

    fn lose_session(&mut self) {
        if self.role != Role::Idle {
            self.reset();
            self.emit(Event::SessionLost);
        }
    }

    // ----- Higher-layer requests: session -----

    /// Starts hosting a session (3.2.3): a new instance GUID, a random identifier mask, the host's system player.
    pub fn host(&mut self, now: u64, params: SessionParams) -> Result<PlayerId, ApiError> {
        if self.role != Role::Idle {
            return Err(ApiError::Busy);
        }
        let mut flags = params.flags & !session_flags::SECURE_SERVER;
        if params.password.as_deref().is_some_and(|p| !p.is_empty()) {
            flags |= session_flags::PASSWORD_REQUIRED;
        }
        let instance = Guid::random(&mut self.rng);
        let mask = self.rng.next_u32();
        let instance = self.cfg.instance.unwrap_or(instance);
        let mask = self.cfg.identifier_mask.unwrap_or(mask);
        let mut desc = SessionDesc::new(
            flags,
            instance,
            self.cfg.application,
            params.max_players,
            mask,
        );
        desc.user = params.user;
        self.desc = Some(desc);
        self.session_name = Some(WStr::new(&params.name));
        self.password = params
            .password
            .as_deref()
            .filter(|p| !p.is_empty())
            .map(WStr::new);
        self.alloc = IdAllocator::new(mask, &self.cfg);
        let me = self.alloc.alloc().ok_or(ApiError::Busy)?;
        self.my_system = Some(me);
        self.host_system = Some(me);
        self.players.insert(
            me,
            Player {
                id: me,
                system: me,
                flags: player_flags::SYSTEM_PLAYER
                    | player_flags::NAME_SERVER
                    | player_flags::IN_GROUP,
                short_name: None,
                long_name: None,
                data: Vec::new(),
                version: self.cfg.version as u32,
                local: true,
                created_at: now,
            },
        );
        self.role = Role::Host;
        self.arm_ping(now);
        self.emit(Event::Hosting { system: me });
        if let Some(sp) = self.cfg.server_player {
            // The server player exists with the session: it is in the first name table and counted in
            // CurrentPlayerCount (profile §2.2, §4.1 point 4, §5).
            self.players.insert(
                sp.id,
                Player {
                    id: sp.id,
                    system: me,
                    flags: sp.flags & !player_flags::LOCAL,
                    short_name: Some(WStr::default()),
                    long_name: None,
                    data: Vec::new(),
                    version: self.cfg.version as u32,
                    local: true,
                    created_at: now,
                },
            );
            self.emit(Event::PlayerCreated {
                id: sp.id,
                system: me,
                local: true,
                name: String::new(),
            });
        }
        Ok(me)
    }

    /// Changes the session description (host only) and tells the other machines unless the NS flag is set.
    pub fn set_session(
        &mut self,
        now: u64,
        flags: u32,
        max_players: u32,
        name: Option<&str>,
    ) -> Result<(), ApiError> {
        if !self.is_host() {
            return Err(ApiError::NotInSession);
        }
        if let Some(d) = self.desc.as_mut() {
            d.flags = flags & !session_flags::SECURE_SERVER;
            d.max_players = max_players;
        }
        if let Some(n) = name {
            self.session_name = Some(WStr::new(n));
        }
        if !self.session_flag(session_flags::NO_SESSION_DESC_MESSAGES) {
            let body = Body::SessionDescChanged(SessionDescChanged {
                id_to: 0,
                desc: self.current_desc(),
                name: self.session_name.clone(),
                password: self.password.clone(),
            });
            self.broadcast_body(now, body, None);
        }
        Ok(())
    }

    fn current_desc(&self) -> SessionDesc {
        let mut d = self
            .desc
            .clone()
            .unwrap_or_else(|| SessionDesc::new(0, Guid::NULL, Guid::NULL, 0, 0));
        d.current_players = self.player_count() as u32;
        d
    }

    /// Enumerates sessions (3.1.4.1): `target` is a host's enumeration address, or None for a broadcast to
    /// `broadcast_port`.
    pub fn enumerate(
        &mut self,
        now: u64,
        target: Option<SocketAddrV4>,
        broadcast_port: u16,
        password: Option<&str>,
        flags: u32,
    ) {
        let body = Body::EnumSessions(EnumSessions {
            application: self.cfg.application,
            flags,
            password: password.map(WStr::new),
        });
        let m = self.sys(body);
        if let Ok(b) = sp::frame(&self.prefix(), &m) {
            let route = match target {
                Some(a) => Route::Datagram(a),
                None => Route::Broadcast(broadcast_port),
            };
            self.push(route, b);
        }
        self.enum_seen.clear();
        self.enum_deadline = Some(now + self.cfg.enum_timeout_ms);
    }

    /// Enumerates the sessions of one host by unicast: the request by UDP to `datagram` (the host's enumeration
    /// address) and, when `stream` is given, the same bytes over a new stream connection to it that is closed at once
    ///
    pub fn enumerate_at(
        &mut self,
        now: u64,
        datagram: SocketAddrV4,
        stream: Option<SocketAddrV4>,
        password: Option<&str>,
        flags: u32,
    ) {
        let body = Body::EnumSessions(EnumSessions {
            application: self.cfg.application,
            flags,
            password: password.map(WStr::new),
        });
        let m = self.sys(body);
        if let Ok(b) = sp::frame(&self.prefix(), &m) {
            self.push(Route::Datagram(datagram), b.clone());
            if let Some(a) = stream {
                self.push(Route::StreamOnce(a), b);
            }
        }
        self.enum_seen.clear();
        self.enum_deadline = Some(now + self.cfg.enum_timeout_ms);
    }

    /// Asks a host for its players without joining (3.1.4.3).
    pub fn enumerate_players(&mut self, now: u64, host: SocketAddrV4) {
        let m = self.sys(Body::EnumPlayer);
        self.push_stream(host, &m);
        self.list_deadline = Some(now + self.cfg.reliable_api_timeout_ms);
    }

    /// Joins a session found by enumeration (3.1.4.2).
    pub fn join(
        &mut self,
        now: u64,
        session: &SessionInfo,
        password: Option<&str>,
    ) -> Result<(), ApiError> {
        if self.role != Role::Idle {
            return Err(ApiError::Busy);
        }
        if session.desc.has(session_flags::SECURE_SERVER) {
            self.emit(Event::JoinFailed(JoinError::Unsupported("secure session")));
            return Ok(());
        }
        self.role = Role::Joining;
        self.join = Some(Join {
            stage: JoinStage::RequestingId,
            host: session.host,
            deadline: now + self.cfg.reliable_api_timeout_ms,
            password: password.map(WStr::new),
            desc: session.desc.clone(),
        });
        self.push_stream_body(
            session.host,
            Body::RequestPlayerId {
                flags: request_flags::SYSTEM_PLAYER | request_flags::LOCAL,
            },
        );
        Ok(())
    }

    /// Leaves the session: deletes the local players and the system player on every machine (3.1.5.14).
    pub fn close(&mut self, now: u64) {
        if !self.in_session() {
            self.reset();
            return;
        }
        let me = self.my_system.unwrap_or(0);
        let mut ids: Vec<PlayerId> = self
            .players
            .values()
            .filter(|p| p.local && !p.is_system())
            .map(|p| p.id)
            .collect();
        let delete = |id_to: PlayerId, player_id: PlayerId| {
            Body::DeletePlayer(PlayerGroupIds {
                id_to,
                player_id,
                ..Default::default()
            })
        };
        if self.cfg.host_deletes_client_players && self.is_host() {
            // Profile §8 point 3: to each client its server player, the client's own players (IDTo 0), then the
            // host's system player.
            for s in self.remote_systems() {
                let to = if self.cfg.id_to_receiver { s } else { 0 };
                for id in &ids {
                    self.send_body(now, s, delete(to, *id), true);
                }
                let theirs: Vec<PlayerId> = self
                    .players
                    .values()
                    .filter(|p| p.system == s && !p.is_system())
                    .map(|p| p.id)
                    .collect();
                for id in theirs {
                    self.send_body(now, s, delete(0, id), true);
                }
                self.send_body(now, s, delete(to, me), true);
            }
        } else {
            ids.push(me);
            for id in ids {
                self.broadcast_each(now, |s| delete(s, id));
            }
        }
        self.reset();
    }

    // ----- Higher-layer requests: players and groups -----

    /// Creates a local player (3.1.4.4); the host allocates directly.
    pub fn create_player(
        &mut self,
        now: u64,
        short: &str,
        long: Option<&str>,
        data: &[u8],
    ) -> Result<(), ApiError> {
        let kind = PendingKind::Player {
            short: Some(WStr::new(short)),
            long: long.map(WStr::new),
            data: data.to_vec(),
        };
        self.request_id(now, kind, false)
    }

    /// Creates a group (3.1.4.6).
    pub fn create_group(
        &mut self,
        now: u64,
        short: &str,
        data: &[u8],
        parent: PlayerId,
    ) -> Result<(), ApiError> {
        let kind = PendingKind::Group {
            short: Some(WStr::new(short)),
            long: None,
            data: data.to_vec(),
            parent,
        };
        self.request_id(now, kind, true)
    }

    fn request_id(&mut self, now: u64, kind: PendingKind, group: bool) -> Result<(), ApiError> {
        match self.role {
            Role::Host => {
                if !group && self.host_refuses_player() {
                    self.emit(Event::PlayerCreateFailed {
                        result: hresult::DPERR_NONEWPLAYERS,
                    });
                    return Ok(());
                }
                let id = self.alloc.alloc().ok_or(ApiError::Busy)?;
                self.finish_create(now, id, kind);
                Ok(())
            }
            Role::Client => {
                let host = self.host_system.ok_or(ApiError::NotInSession)?;
                let body = if group {
                    Body::RequestGroupId {
                        flags: request_flags::LOCAL,
                    }
                } else {
                    Body::RequestPlayerId {
                        flags: request_flags::LOCAL,
                    }
                };
                self.pending.push_back(Pending {
                    kind,
                    deadline: now + self.cfg.reliable_api_timeout_ms,
                });
                self.send_body(now, host, body, true);
                Ok(())
            }
            _ => Err(ApiError::NotInSession),
        }
    }

    fn host_refuses_player(&self) -> bool {
        let d = self.current_desc();
        d.has(session_flags::NEW_PLAYERS_DISABLED) || d.current_players >= d.max_players
    }

    /// The identifier arrived: create the player or group and tell every machine (3.1.5.1).
    fn finish_create(&mut self, now: u64, id: PlayerId, kind: PendingKind) {
        let me = self.my_system.unwrap_or(0);
        match kind {
            PendingKind::Player { short, long, data } => {
                let p = Player {
                    id,
                    system: me,
                    flags: player_flags::LOCAL,
                    short_name: short,
                    long_name: long,
                    data,
                    version: self.cfg.version as u32,
                    local: true,
                    created_at: now,
                };
                let name = p
                    .short_name
                    .as_ref()
                    .map(WStr::to_string_lossy)
                    .unwrap_or_default();
                let packed = self.packed(&p);
                self.players.insert(id, p);
                self.broadcast_each(now, |s| {
                    Body::CreatePlayer(CreatePlayer {
                        id_to: s,
                        player_id: id,
                        group_id: 0,
                        password_offset: 0,
                        player: packed.clone(),
                        reserved1: 0,
                        reserved2: 0,
                    })
                });
                self.emit(Event::PlayerCreated {
                    id,
                    system: me,
                    local: true,
                    name,
                });
            }
            PendingKind::Group {
                short,
                long,
                data,
                parent,
            } => {
                let g = Group {
                    id,
                    owner: me,
                    flags: player_flags::LOCAL,
                    short_name: short,
                    long_name: long,
                    data,
                    parent,
                    members: BTreeSet::new(),
                    shortcuts: BTreeSet::new(),
                };
                let packed = self.packed_group(&g);
                self.groups.insert(id, g);
                let body = Body::CreateGroup(CreateGroup {
                    id_to: 0,
                    player_id: id,
                    group_id: 0,
                    password_offset: 0,
                    group: packed,
                });
                self.broadcast_body(now, body, None);
                self.emit(Event::GroupCreated { id, local: true });
            }
        }
    }

    /// Deletes a local player (3.1.4.5).
    pub fn destroy_player(&mut self, now: u64, id: PlayerId) -> Result<(), ApiError> {
        match self.players.get(&id) {
            Some(p) if p.local && !p.is_system() => {}
            _ => return Err(ApiError::UnknownPlayer),
        }
        self.broadcast_each(now, |s| {
            Body::DeletePlayer(PlayerGroupIds {
                id_to: s,
                player_id: id,
                ..Default::default()
            })
        });
        self.remove_player(id);
        Ok(())
    }

    /// Deletes a group this machine created (3.1.4.7).
    pub fn destroy_group(&mut self, now: u64, id: PlayerId) -> Result<(), ApiError> {
        if !self.groups.contains_key(&id) {
            return Err(ApiError::UnknownPlayer);
        }
        let body = Body::DeleteGroup(PlayerGroupIds {
            group_id: id,
            ..Default::default()
        });
        self.broadcast_body(now, body, None);
        self.remove_group(id);
        Ok(())
    }

    /// Adds or removes a player of a group (3.1.4.12, 3.1.4.13).
    pub fn set_membership(
        &mut self,
        now: u64,
        group: PlayerId,
        player: PlayerId,
        add: bool,
    ) -> Result<(), ApiError> {
        if !self.groups.contains_key(&group) || !self.players.contains_key(&player) {
            return Err(ApiError::UnknownPlayer);
        }
        let ids = PlayerGroupIds {
            player_id: player,
            group_id: group,
            ..Default::default()
        };
        let body = if add {
            Body::AddPlayerToGroup(ids)
        } else {
            Body::DeletePlayerFromGroup(ids)
        };
        self.broadcast_body(now, body, None);
        self.apply_membership(group, player, add);
        Ok(())
    }

    /// Adds or removes a group of a group (3.1.4.14, 3.1.4.15).
    pub fn set_shortcut(
        &mut self,
        now: u64,
        parent: PlayerId,
        child: PlayerId,
        add: bool,
    ) -> Result<(), ApiError> {
        if !self.groups.contains_key(&parent) || !self.groups.contains_key(&child) {
            return Err(ApiError::UnknownPlayer);
        }
        let l = crate::msg::GroupLink {
            child_group_id: child,
            parent_group_id: parent,
            ..Default::default()
        };
        let body = if add {
            Body::AddShortcutToGroup(l)
        } else {
            Body::DeleteGroupFromGroup(l)
        };
        self.broadcast_body(now, body, None);
        self.apply_shortcut(parent, child, add);
        Ok(())
    }

    /// Changes the data of a local player (3.1.4.10) or of a group (3.1.4.8).
    pub fn set_data(&mut self, now: u64, id: PlayerId, data: &[u8]) -> Result<(), ApiError> {
        let body = if let Some(p) = self.players.get_mut(&id) {
            p.data = data.to_vec();
            if self.session_flag(session_flags::NO_DATA_MESSAGES) {
                return Ok(());
            }
            Body::PlayerDataChanged(DataChanged {
                id_to: 0,
                id,
                data: data.to_vec(),
            })
        } else if let Some(g) = self.groups.get_mut(&id) {
            g.data = data.to_vec();
            Body::GroupDataChanged(DataChanged {
                id_to: 0,
                id,
                data: data.to_vec(),
            })
        } else {
            return Err(ApiError::UnknownPlayer);
        };
        self.broadcast_body(now, body, None);
        Ok(())
    }

    /// Changes the names of a local player (3.1.4.11) or of a group (3.1.4.9).
    pub fn set_name(
        &mut self,
        now: u64,
        id: PlayerId,
        short: Option<&str>,
        long: Option<&str>,
    ) -> Result<(), ApiError> {
        let (s, l) = (short.map(WStr::new), long.map(WStr::new));
        let m = NameChanged {
            id_to: 0,
            id,
            short_name: s.clone(),
            long_name: l.clone(),
        };
        let body = if let Some(p) = self.players.get_mut(&id) {
            p.short_name = s;
            p.long_name = l;
            Body::PlayerNameChanged(m)
        } else if let Some(g) = self.groups.get_mut(&id) {
            g.short_name = s;
            g.long_name = l;
            Body::GroupNameChanged(m)
        } else {
            return Err(ApiError::UnknownPlayer);
        };
        self.broadcast_body(now, body, None);
        Ok(())
    }

    // ----- Higher-layer requests: data -----

    /// The machines and destination players a target covers.
    fn resolve(&self, from: PlayerId, to: Target) -> Vec<(PlayerId, PlayerId)> {
        let ids: Vec<PlayerId> = match to {
            Target::Player(p) => vec![p],
            Target::Group(g) => self
                .groups
                .get(&g)
                .map(|g| g.members.iter().copied().collect())
                .unwrap_or_default(),
            Target::All => self
                .players
                .values()
                .filter(|p| !p.is_system() && p.id != from)
                .map(|p| p.id)
                .collect(),
        };
        ids.into_iter()
            .filter_map(|p| self.players.get(&p).map(|pl| (pl.system, p)))
            .collect()
    }

    /// Sends application data (3.1.4.16): to local players it is delivered at once; to remote ones as
    /// `DPSP_MSG_PLAYERMESSAGE` (wrapped in `DPSP_MSG_PLAYERWRAPPER` when it would look like a system message).
    pub fn send(
        &mut self,
        now: u64,
        from: PlayerId,
        to: Target,
        data: &[u8],
        guaranteed: bool,
    ) -> Result<(), ApiError> {
        if !self.in_session() {
            return Err(ApiError::NotInSession);
        }
        if self.session_flag(session_flags::RELIABLE_PROTOCOL)
            && data.len() + 8 > self.cfg.reliable.max_frame_data * self.cfg.reliable.max_frames
        {
            return Err(ApiError::TooLarge);
        }
        if self.cfg.max_payload.is_some_and(|m| data.len() > m) {
            return Err(ApiError::TooLarge);
        }
        let me = self.my_system.unwrap_or(0);
        let nm = self.session_flag(session_flags::NO_MESSAGE_ID);
        if let Target::Group(g) = to
            && self.session_flag(session_flags::MULTICAST_SERVER)
            && !self.is_host()
        {
            let host = self.host_system.ok_or(ApiError::NotInSession)?;
            let inner = self.player_inner(from, g, data, nm);
            let m = Multicast {
                group_to: g,
                player_from: from,
                message: inner,
            };
            let body = if guaranteed {
                Body::Ask4MulticastGuaranteed(m)
            } else {
                Body::Ask4Multicast(m)
            };
            self.send_body(now, host, body, guaranteed);
            for (sys, p) in self.resolve(from, to) {
                if sys == me {
                    self.emit(Event::Received {
                        from: Some(from),
                        to: Some(p),
                        data: data.to_vec(),
                        guaranteed,
                    });
                }
            }
            return Ok(());
        }
        for (sys, p) in self.resolve(from, to) {
            if sys == me {
                self.emit(Event::Received {
                    from: Some(from),
                    to: Some(p),
                    data: data.to_vec(),
                    guaranteed,
                });
            } else {
                let inner = self.player_inner(from, p, data, nm);
                self.send_inner_from(now, sys, inner, guaranteed, Some(from), false);
            }
        }
        Ok(())
    }

    fn player_inner(&self, from: PlayerId, to: PlayerId, data: &[u8], nm: bool) -> Vec<u8> {
        let pm = PlayerMessage {
            ids: if nm { None } else { Some((from, to)) },
            payload: data.to_vec(),
        };
        let b = pm.encode();
        if PlayerMessage::needs_wrapper(&b) {
            self.sys(Body::PlayerWrapper(b))
        } else {
            b
        }
    }

    /// Sends a chat line (3.1.4.17): one `DPSP_MSG_CHAT` per destination player.
    pub fn send_chat(
        &mut self,
        now: u64,
        from: PlayerId,
        to: Target,
        text: &str,
    ) -> Result<(), ApiError> {
        if !self.in_session() {
            return Err(ApiError::NotInSession);
        }
        let me = self.my_system.unwrap_or(0);
        for (sys, p) in self.resolve(from, to) {
            if sys == me {
                self.emit(Event::Chat {
                    from,
                    to: p,
                    text: text.to_string(),
                });
            } else {
                let body = Body::Chat(Chat {
                    id_from: from,
                    id_to: p,
                    flags: 1,
                    message: Some(WStr::new(text)),
                });
                self.send_body(now, sys, body, true);
            }
        }
        Ok(())
    }

    // ----- Name-table encoding -----

    fn packed(&self, p: &Player) -> PackedPlayer {
        let mut flags = p.flags
            & (player_flags::SYSTEM_PLAYER | player_flags::NAME_SERVER | player_flags::IN_GROUP);
        if p.local {
            flags |= player_flags::LOCAL;
        }
        if let Some(sp) = self.cfg.server_player
            && sp.id == p.id
        {
            flags = sp.flags;
        }
        let sp_data = if p.is_system() {
            self.sp_data_of(p.id)
        } else if self.cfg.sp_data_on_every_player {
            self.sp_data_of(p.system)
        } else {
            Vec::new()
        };
        PackedPlayer {
            flags,
            player_id: p.id,
            system_player_id: p.system,
            player_version: p.version,
            parent_id: 0,
            short_name: p.short_name.clone(),
            long_name: p.long_name.clone(),
            sp_data,
            player_data: p.data.clone(),
            player_ids: Vec::new(),
        }
    }

    fn packed_group(&self, g: &Group) -> PackedPlayer {
        PackedPlayer {
            flags: if g.parent != 0 {
                player_flags::IN_GROUP
            } else {
                0
            } | (g.flags & player_flags::LOCAL),
            player_id: g.id,
            system_player_id: g.owner,
            player_version: self.cfg.version as u32,
            parent_id: g.parent,
            short_name: g.short_name.clone(),
            long_name: g.long_name.clone(),
            sp_data: Vec::new(),
            player_data: g.data.clone(),
            player_ids: g.members.iter().copied().collect(),
        }
    }

    /// Service-provider data of a system player: 0.0.0.0 with the local ports for this machine (`dplay profile`
    /// §2.1 point 2), the known addresses for the others (a third machine, §4.1 point 10, Q2213).
    fn sp_data_of(&self, sys: PlayerId) -> Vec<u8> {
        if Some(sys) == self.my_system {
            self.local_sp_data()
        } else if let Some(s) = self.systems.get(&sys) {
            SpAddresses::known(s.stream, s.datagram).encode()
        } else {
            Vec::new()
        }
    }

    fn super_packed(&self, p: &Player) -> SuperPackedPlayer {
        let mut flags = p.flags
            & (player_flags::SYSTEM_PLAYER | player_flags::NAME_SERVER | player_flags::IN_GROUP);
        if Some(p.system) == self.my_system {
            flags |= player_flags::LOCAL;
        }
        let sys = p.is_system();
        SuperPackedPlayer {
            flags,
            id: p.id,
            version_or_system: if sys { p.version } else { p.system },
            short_name: p.short_name.clone(),
            long_name: p.long_name.clone(),
            player_data: (!p.data.is_empty()).then(|| (Width::fit(p.data.len()), p.data.clone())),
            // <3>: the Winsock service provider uses a one-byte length of 0x20.
            sp_data: sys.then(|| (Width::One, self.sp_data_of(p.id))),
            player_ids: None,
            parent_id: None,
            shortcut_ids: None,
            mask_extra: 0,
        }
    }

    fn super_packed_group(&self, g: &Group) -> SuperPackedPlayer {
        let members: Vec<PlayerId> = g.members.iter().copied().collect();
        let shortcuts: Vec<PlayerId> = g.shortcuts.iter().copied().collect();
        SuperPackedPlayer {
            flags: if g.parent != 0 {
                player_flags::IN_GROUP
            } else {
                0
            },
            id: g.id,
            version_or_system: g.owner,
            short_name: g.short_name.clone(),
            long_name: g.long_name.clone(),
            player_data: (!g.data.is_empty()).then(|| (Width::fit(g.data.len()), g.data.clone())),
            sp_data: None,
            player_ids: (!members.is_empty()).then(|| (Width::fit(members.len()), members)),
            parent_id: (g.parent != 0).then_some(g.parent),
            shortcut_ids: (!shortcuts.is_empty()).then(|| (Width::fit(shortcuts.len()), shortcuts)),
            mask_extra: 0,
        }
    }

    /// The name table for a joiner: `DPSP_MSG_SUPERENUMPLAYERSREPLY`, or `DPSP_MSG_ENUMPLAYERSREPLY` when the session
    /// has the CS flag (2.2.28 note, 2.2.5 CS) with the entries of `Config::name_table`.
    fn name_table(&self, joiner: Option<PlayerId>) -> Body {
        let desc = self.current_desc();
        if desc.has(session_flags::CLIENT_SERVER) {
            let entries: Vec<PackedPlayer> = match self.cfg.name_table {
                NameTableForm::SystemPlayers => self
                    .players
                    .values()
                    .filter(|p| p.is_system())
                    .map(|p| self.packed(p))
                    .collect(),
                NameTableForm::EveryPlayerButJoiner => {
                    let mine = |p: &&Player| Some(p.system) != joiner && Some(p.id) != joiner;
                    let systems = self.players.values().filter(|p| p.is_system()).filter(mine);
                    let others = self
                        .players
                        .values()
                        .filter(|p| !p.is_system())
                        .filter(mine);
                    systems.chain(others).map(|p| self.packed(p)).collect()
                }
                NameTableForm::HostPlayers => {
                    let me = self.my_system;
                    let own = |p: &&Player| Some(p.system) == me || Some(p.id) == me;
                    let systems = self.players.values().filter(|p| p.is_system()).filter(own);
                    let others = self.players.values().filter(|p| !p.is_system()).filter(own);
                    systems.chain(others).map(|p| self.packed(p)).collect()
                }
            };
            Body::EnumPlayersReply(EnumPlayersReply {
                player_count: entries.len() as u32,
                group_count: 0,
                shortcut_count: 0,
                desc,
                name: self.session_name.clone(),
                password: None,
                entries,
            })
        } else {
            let mut entries: Vec<SuperPackedPlayer> = self
                .players
                .values()
                .map(|p| self.super_packed(p))
                .collect();
            let players = entries.len() as u32;
            entries.extend(self.groups.values().map(|g| self.super_packed_group(g)));
            Body::SuperEnumPlayersReply(SuperEnumPlayersReply {
                player_count: players,
                group_count: self.groups.len() as u32,
                shortcut_count: 0,
                desc,
                name: self.session_name.clone(),
                password: None,
                entries,
            })
        }
    }

    // ----- Input -----

    /// A datagram received on the datagram or the enumeration socket.
    pub fn handle_datagram(&mut self, now: u64, src: SocketAddrV4, bytes: &[u8]) {
        let nm = self.session_flag(session_flags::NO_MESSAGE_ID);
        let form = self.cfg.form;
        let known = self.system_by_datagram(src);
        if sp::is_system(bytes)
            && let Ok((prefix, inner)) = sp::unframe(bytes)
            && let Ok(Inner::System(m)) = Inner::decode_with(inner, nm, form)
        {
            let origin = Origin {
                ip: *src.ip(),
                reply: Some(SocketAddrV4::new(*src.ip(), prefix.addr.port)),
                datagram: Some(src),
                system: known,
                guaranteed: false,
            };
            self.process_system(now, origin, m);
            return;
        }
        if self.session_flag(session_flags::RELIABLE_PROTOCOL)
            && self.in_session()
            && let Some(sys) = known
        {
            if let Ok(d) = Datagram::decode(bytes) {
                self.on_link_datagram(now, sys, src, d, Datagram::frame_len(bytes));
            }
            return;
        }
        if let Ok((_, Inner::Player(pm))) = sp::decode_with(bytes, nm, form) {
            let origin = Origin {
                ip: *src.ip(),
                reply: None,
                datagram: Some(src),
                system: known,
                guaranteed: false,
            };
            self.process_player(now, origin, pm);
        }
    }

    /// One complete message received on a stream connection from `src` (the connection's peer address).
    pub fn handle_stream(&mut self, now: u64, src: SocketAddrV4, bytes: &[u8]) {
        let nm = self.session_flag(session_flags::NO_MESSAGE_ID);
        let Ok((prefix, inner)) = sp::decode_with(bytes, nm, self.cfg.form) else {
            return;
        };
        let reply = SocketAddrV4::new(*src.ip(), prefix.addr.port);
        let origin = Origin {
            ip: *src.ip(),
            reply: Some(reply),
            datagram: None,
            system: self.system_by_stream(reply),
            guaranteed: true,
        };
        match inner {
            Inner::System(m) => self.process_system(now, origin, m),
            Inner::Player(pm) => self.process_player(now, origin, pm),
        }
    }

    /// The driver lost the stream connection to `peer` (a stream address or the peer of an inbound connection). A
    /// join in progress fails when its connection to the host fails; an established session ends only when
    /// `Config::stream_loss_is_session_loss` says so.
    pub fn handle_link_down(&mut self, now: u64, peer: SocketAddrV4) {
        if self.is_host() {
            return;
        }
        let joining_host = self.join.as_ref().map(|j| j.host);
        if self.role == Role::Joining && joining_host == Some(peer) {
            self.host_gone(now);
            return;
        }
        if !self.cfg.stream_loss_is_session_loss {
            return;
        }
        let host_stream = self
            .host_system
            .and_then(|h| self.systems.get(&h))
            .map(|s| s.stream);
        if Some(peer) == host_stream {
            self.host_gone(now);
        }
    }

    fn on_link_datagram(
        &mut self,
        now: u64,
        sys: PlayerId,
        src: SocketAddrV4,
        d: Datagram,
        wire_len: usize,
    ) {
        // 3.1.5.1: the indexes must name players of the session; the destination one of this machine.
        let Some(from) = self.player_by_index(d.from_index) else {
            return;
        };
        let to = self.player_by_index(d.to_index);
        if self.players.get(&from).map(|p| p.system) != Some(sys)
            || to
                .and_then(|t| self.players.get(&t))
                .is_none_or(|p| !p.local)
        {
            return;
        }
        if self.cfg.any_receipt_resets_silence {
            self.heard(now, Some(sys));
        }
        let cfg = self.cfg.reliable.clone();
        let link = self.links.entry(src).or_insert_with(|| AnyLink::new(cfg));
        let was_failed = link.failed();
        link.on_datagram(now, d, wire_len);
        let mut deliveries = Vec::new();
        while let Some(x) = link.poll_delivery() {
            deliveries.push(x);
        }
        let failed = link.failed() && !was_failed;
        self.flush_link(src);
        for x in deliveries {
            let origin = Origin {
                ip: *src.ip(),
                reply: self.systems.get(&sys).map(|s| s.stream),
                datagram: Some(src),
                system: Some(sys),
                guaranteed: x.reliable,
            };
            match self.decode_inner(&x.data) {
                Some(Inner::System(m)) => self.process_system(now, origin, m),
                Some(Inner::Player(pm)) => self.process_player(now, origin, pm),
                None => {}
            }
            if !self.in_session() {
                return;
            }
        }
        if failed {
            self.link_failed(now, sys);
        }
    }

    /// A reliable link gave up on a machine.
    fn link_failed(&mut self, now: u64, sys: PlayerId) {
        self.emit(Event::SendFailed { system: sys });
        if self.cfg.link_failure_drops_machine {
            self.system_gone(now, sys);
        }
    }

    /// Advances the timers.
    pub fn handle_timeout(&mut self, now: u64) {
        if self.enum_deadline.is_some_and(|t| now >= t) {
            self.enum_deadline = None;
            self.emit(Event::EnumerationDone);
        }
        if self.list_deadline.is_some_and(|t| now >= t) {
            self.list_deadline = None;
        }
        if let Some(j) = &self.join
            && now >= j.deadline
        {
            self.reset();
            self.emit(Event::JoinFailed(JoinError::Timeout));
        }
        // A player-id request with no answer in time: the creation failed. The documents name no result for it;
        // `dplay profile` §4.4 gives a failed creation of the joiner's own player the outcome of the
        // DPERR_NONEWPLAYERS refusal, whose value is reported.
        while self.pending.front().is_some_and(|p| now >= p.deadline) {
            self.pending.pop_front();
            self.emit(Event::PlayerCreateFailed {
                result: hresult::DPERR_NONEWPLAYERS,
            });
        }
        if self.is_host() {
            let due: Vec<PlayerId> = self
                .joiners
                .iter()
                .filter(|(_, j)| now >= j.deadline)
                .map(|(id, _)| *id)
                .collect();
            for id in due {
                match self.joiners.get(&id).map(|j| j.stage.clone()) {
                    Some(JoinerStage::AwaitAcks(_)) => self.complete_join(now, id),
                    _ => {
                        self.joiners.remove(&id);
                        self.alloc.free(id);
                    }
                }
            }
        }
        if self.ping_deadline.is_some_and(|t| now >= t) {
            self.ping_round(now);
        }
        if self.silent_drop_deadline().is_some_and(|t| now >= t) {
            let d = self.cfg.host_silent_drop_ms.unwrap_or(u64::MAX);
            let gone: Vec<PlayerId> = self
                .systems
                .iter()
                .filter(|(_, s)| now >= s.last_heard.saturating_add(d))
                .map(|(id, _)| *id)
                .collect();
            for g in gone {
                self.system_gone(now, g);
            }
        }
        let addrs: Vec<SocketAddrV4> = self.links.keys().copied().collect();
        for a in addrs {
            let mut failed = false;
            let mut deliveries = Vec::new();
            if let Some(l) = self.links.get_mut(&a)
                && l.next_timeout().is_some_and(|t| now >= t)
            {
                l.handle_timeout(now);
                failed = l.failed();
                while let Some(x) = l.poll_delivery() {
                    deliveries.push(x);
                }
            }
            self.flush_link(a);
            let sys = self.system_by_datagram(a);
            for x in deliveries {
                let origin = Origin {
                    ip: *a.ip(),
                    reply: sys.and_then(|s| self.systems.get(&s)).map(|s| s.stream),
                    datagram: Some(a),
                    system: sys,
                    guaranteed: x.reliable,
                };
                match self.decode_inner(&x.data) {
                    Some(Inner::System(m)) => self.process_system(now, origin, m),
                    Some(Inner::Player(pm)) => self.process_player(now, origin, pm),
                    None => {}
                }
            }
            if failed && let Some(s) = sys {
                self.link_failed(now, s);
            }
        }
        let actions = self.packetizer.handle_timeout(now);
        self.run_actions(now, actions);
    }

    // ----- Keep-alive -----

    fn arm_ping(&mut self, now: u64) {
        if self.session_flag(session_flags::KEEP_ALIVE) || self.migrating {
            self.ping_deadline = Some(now + self.cfg.ping_period_ms);
        } else {
            self.ping_deadline = None;
        }
    }

    /// The Ping Timer (3.1.6.2, 3.2.6.2): `missed` counts the consecutive ticks with nothing received from a machine;
    /// the first PING goes after `ping_grace_ticks` such ticks, then one at every silent tick; a machine that missed
    /// `ping_limit` pings is gone at the next silent tick.
    fn ping_round(&mut self, now: u64) {
        let targets: Vec<PlayerId> = if self.is_host() || self.migrating {
            self.remote_systems()
        } else {
            self.host_system.into_iter().collect()
        };
        let (limit, grace) = (self.cfg.ping_limit, self.cfg.ping_grace_ticks);
        let me = self.my_system.unwrap_or(0);
        let mut gone = Vec::new();
        for t in targets {
            let Some(s) = self.systems.get_mut(&t) else {
                continue;
            };
            if s.chatter {
                s.missed = 0;
            } else {
                s.missed = s.missed.saturating_add(1);
                if s.missed > grace.saturating_add(limit) {
                    gone.push(t);
                    continue;
                }
            }
            s.chatter = false;
            if s.missed > grace {
                let body = Body::Ping(Ping {
                    id_from: me,
                    tick_count: now as u32,
                });
                self.send_body(now, t, body, false);
            }
        }
        for g in gone {
            self.system_gone(now, g);
            if !self.in_session() {
                return;
            }
        }
        self.arm_ping(now);
    }

    /// A machine stopped answering or its link failed.
    fn system_gone(&mut self, now: u64, sys: PlayerId) {
        if !self.systems.contains_key(&sys) {
            return;
        }
        if Some(sys) == self.host_system && !self.is_host() {
            self.host_gone(now);
            return;
        }
        let ids: Vec<PlayerId> = self
            .players
            .values()
            .filter(|p| p.system == sys)
            .map(|p| p.id)
            .collect();
        if self.is_host() && self.cfg.forward_joins {
            // The host tells the remaining machines (README choice S6).
            for id in ids
                .iter()
                .filter(|i| **i != sys)
                .chain(std::iter::once(&sys))
            {
                let body = Body::DeletePlayer(PlayerGroupIds {
                    player_id: *id,
                    ..Default::default()
                });
                for s in self.remote_systems() {
                    if s != sys {
                        self.send_body(now, s, body.clone(), true);
                    }
                }
            }
        }
        self.remove_system(sys);
    }

    /// The host left (3.1.7.1): migrate when the session allows it, otherwise the session is over.
    fn host_gone(&mut self, now: u64) {
        if self.role == Role::Joining {
            self.reset();
            self.emit(Event::JoinFailed(JoinError::HostGone));
            return;
        }
        if !self.session_flag(session_flags::MIGRATE_HOST) {
            self.lose_session();
            return;
        }
        if let Some(h) = self.host_system {
            self.remove_system(h);
        }
        self.host_system = None;
        self.elect(now);
    }

    /// The deterministic election of 3.1.7.1: of the system players, the one whose identifier is smallest becomes the
    /// host.
    fn elect(&mut self, now: u64) {
        let me = self.my_system.unwrap_or(0);
        let lowest = self
            .systems
            .keys()
            .copied()
            .chain(std::iter::once(me))
            .min()
            .unwrap_or(me);
        if lowest == me {
            self.role = Role::Host;
            self.migrating = false;
            self.host_system = Some(me);
            self.alloc = IdAllocator::new(self.mask(), &self.cfg);
            let ids: Vec<PlayerId> = self
                .players
                .keys()
                .chain(self.groups.keys())
                .copied()
                .collect();
            for id in ids {
                self.alloc.adopt(id);
            }
            if let Some(p) = self.players.get_mut(&me) {
                p.flags |= player_flags::NAME_SERVER;
            }
            let sp_data = self.local_sp_data();
            for s in self.remote_systems() {
                let body = Body::IAmNameServer(IAmNameServer {
                    id_to: s,
                    id_host: me,
                    flags: player_flags::SYSTEM_PLAYER
                        | player_flags::NAME_SERVER
                        | player_flags::IN_GROUP,
                    sp_data: sp_data.clone(),
                });
                self.send_body(now, s, body, true);
            }
            self.emit(Event::HostMigrated { host: me });
        } else {
            self.migrating = true;
        }
        self.arm_ping(now);
    }

    // ----- Name-table changes -----

    fn add_system(
        &mut self,
        now: u64,
        id: PlayerId,
        stream: SocketAddrV4,
        datagram: SocketAddrV4,
        connected: bool,
    ) {
        if Some(id) == self.my_system {
            return;
        }
        let new = !self.systems.contains_key(&id);
        self.systems.insert(
            id,
            System {
                stream,
                datagram,
                chatter: true,
                missed: 0,
                last_heard: now,
                connected,
            },
        );
        if new {
            self.emit(Event::SystemJoined { system: id });
        }
    }

    fn table_full(&self) -> bool {
        self.players.len() + self.groups.len() >= MAX_NAME_TABLE
    }

    fn add_player(&mut self, now: u64, p: Player) {
        let id = p.id;
        if !self.players.contains_key(&id) && self.table_full() {
            return;
        }
        let existed = self.players.contains_key(&id);
        let (system, name, is_sys) = (
            p.system,
            p.short_name
                .as_ref()
                .map(WStr::to_string_lossy)
                .unwrap_or_default(),
            p.is_system(),
        );
        if self.is_host() {
            self.alloc.adopt(id);
        }
        let mut p = p;
        p.created_at = now;
        self.players.insert(id, p);
        if !existed && !is_sys {
            self.emit(Event::PlayerCreated {
                id,
                system,
                local: false,
                name,
            });
        }
    }

    fn remove_player(&mut self, id: PlayerId) {
        if let Some(p) = self.players.remove(&id) {
            for g in self.groups.values_mut() {
                g.members.remove(&id);
            }
            if self.is_host() {
                self.alloc.free(id);
            }
            if !p.is_system() {
                self.emit(Event::PlayerDestroyed {
                    id,
                    system: p.system,
                });
            }
        }
    }

    fn remove_group(&mut self, id: PlayerId) {
        if self.groups.remove(&id).is_some() {
            for g in self.groups.values_mut() {
                g.shortcuts.remove(&id);
            }
            if self.is_host() {
                self.alloc.free(id);
            }
            self.emit(Event::GroupDestroyed { id });
        }
    }

    /// Removes a machine with its players and the groups it created (3.1.5.16: a machine's groups go with the
    /// machine).
    fn remove_system(&mut self, sys: PlayerId) {
        let players: Vec<PlayerId> = self
            .players
            .values()
            .filter(|p| p.system == sys && p.id != sys)
            .map(|p| p.id)
            .collect();
        for p in players {
            self.remove_player(p);
        }
        let groups: Vec<PlayerId> = self
            .groups
            .values()
            .filter(|g| g.owner == sys)
            .map(|g| g.id)
            .collect();
        for g in groups {
            self.remove_group(g);
        }
        self.players.remove(&sys);
        if self.is_host() {
            self.alloc.free(sys);
        }
        if let Some(s) = self.systems.remove(&sys) {
            self.links.remove(&s.datagram);
            self.packetizer.forget(sys, Some(s.datagram));
            self.emit(Event::SystemLeft { system: sys });
        }
        self.joiners.remove(&sys);
        for j in self.joiners.values_mut() {
            if let JoinerStage::AwaitAcks(set) = &mut j.stage {
                set.remove(&sys);
            }
        }
        let done: Vec<PlayerId> = self
            .joiners
            .iter()
            .filter(|(_, j)| matches!(&j.stage, JoinerStage::AwaitAcks(s) if s.is_empty()))
            .map(|(id, _)| *id)
            .collect();
        for id in done {
            self.complete_join(0, id);
        }
    }

    fn apply_membership(&mut self, group: PlayerId, player: PlayerId, add: bool) {
        if let Some(g) = self.groups.get_mut(&group) {
            let changed = if add {
                g.members.insert(player)
            } else {
                g.members.remove(&player)
            };
            if changed {
                self.emit(Event::GroupMembership {
                    group,
                    member: player,
                    added: add,
                });
            }
        }
    }

    fn apply_shortcut(&mut self, parent: PlayerId, child: PlayerId, add: bool) {
        if !self.groups.contains_key(&child) {
            return;
        }
        if let Some(g) = self.groups.get_mut(&parent) {
            let changed = if add {
                g.shortcuts.insert(child)
            } else {
                g.shortcuts.remove(&child)
            };
            if changed {
                self.emit(Event::GroupMembership {
                    group: parent,
                    member: child,
                    added: add,
                });
            }
        }
    }

    fn player_from_packed(&self, pp: &PackedPlayer, local_system: bool) -> Player {
        Player {
            id: pp.player_id,
            system: if pp.flags & player_flags::SYSTEM_PLAYER != 0 {
                pp.player_id
            } else {
                pp.system_player_id
            },
            flags: pp.flags & !player_flags::LOCAL,
            short_name: pp.short_name.clone(),
            long_name: pp.long_name.clone(),
            data: pp.player_data.clone(),
            version: pp.player_version,
            local: local_system,
            created_at: 0,
        }
    }

    // ----- Message processing -----

    fn process_player(&mut self, now: u64, origin: Origin, pm: PlayerMessage) {
        if !self.in_session() {
            return;
        }
        self.heard(now, origin.system);
        let (from, to) = match pm.ids {
            Some((f, t)) => (Some(f), Some(t)),
            None => (None, None),
        };
        if let Some(t) = to {
            let local =
                self.players.get(&t).is_some_and(|p| p.local) || self.groups.contains_key(&t);
            if !local {
                return;
            }
        }
        self.emit(Event::Received {
            from,
            to,
            data: pm.payload,
            guaranteed: origin.guaranteed,
        });
    }

    fn process_system(&mut self, now: u64, origin: Origin, m: SystemMessage) {
        self.heard(now, origin.system);
        let version = m.version;
        if from_member_only(&m.body) && origin.system.is_none() {
            return; // name-table changes are accepted from machines of the session only (README choice S10)
        }
        if from_host_only(&m.body) && (origin.system.is_none() || origin.system != self.host_system)
        {
            return;
        }
        match m.body {
            Body::EnumSessions(e) => self.on_enum_sessions(origin, e),
            Body::EnumSessionsReply(r) => self.on_enum_reply(origin, r),
            Body::RequestPlayerId { flags } => self.on_request_id(now, origin, flags, false),
            Body::RequestGroupId { .. } => self.on_request_id(now, origin, 0, true),
            Body::RequestPlayerReply(r) => self.on_request_reply(now, r),
            Body::AddForwardRequest(r) => self.on_add_forward_request(now, origin, r),
            Body::AddForward(a) => self.on_add_forward(now, origin, a),
            Body::AddForwardAck { id } => self.on_add_forward_ack(now, origin, id),
            Body::AddForwardReply { error } => {
                if self.role == Role::Joining {
                    self.reset();
                    self.emit(Event::JoinFailed(JoinError::Refused(error)));
                }
            }
            Body::SuperEnumPlayersReply(r) => self.on_super_enum(now, origin, r),
            Body::EnumPlayersReply(r) => self.on_enum_players(now, origin, r),
            Body::EnumPlayer => {
                if self.is_host()
                    && let Some(reply) = origin.reply
                {
                    let m = self.sys(self.name_table(None));
                    self.push_stream(reply, &m);
                }
            }
            Body::CreatePlayer(c) => self.on_create_player(now, origin, c, version, true),
            Body::CreatePlayerVerify(c) => self.on_create_player(now, origin, c, version, false),
            Body::CreateGroup(c) => {
                if self.in_session()
                    && !self.groups.contains_key(&c.player_id)
                    && !self.table_full()
                {
                    let g = &c.group;
                    self.groups.insert(
                        c.player_id,
                        Group {
                            id: c.player_id,
                            owner: g.system_player_id,
                            flags: g.flags & !player_flags::LOCAL,
                            short_name: g.short_name.clone(),
                            long_name: g.long_name.clone(),
                            data: g.player_data.clone(),
                            parent: g.parent_id,
                            members: g.player_ids.iter().copied().collect(),
                            shortcuts: BTreeSet::new(),
                        },
                    );
                    if self.is_host() {
                        self.alloc.adopt(c.player_id);
                    }
                    self.emit(Event::GroupCreated {
                        id: c.player_id,
                        local: false,
                    });
                }
            }
            Body::DeletePlayer(d) => self.on_delete_player(now, origin, d.player_id),
            Body::DeleteGroup(d) => {
                if self.in_session() {
                    self.remove_group(d.group_id);
                }
            }
            Body::AddPlayerToGroup(d) => self.apply_membership(d.group_id, d.player_id, true),
            Body::DeletePlayerFromGroup(d) => self.apply_membership(d.group_id, d.player_id, false),
            Body::AddShortcutToGroup(l) => {
                self.apply_shortcut(l.parent_group_id, l.child_group_id, true)
            }
            Body::DeleteGroupFromGroup(l) => {
                self.apply_shortcut(l.parent_group_id, l.child_group_id, false)
            }
            Body::PlayerDataChanged(d) => {
                if let Some(p) = self.players.get_mut(&d.id) {
                    p.data = d.data;
                    self.emit(Event::PlayerDataChanged { id: d.id });
                }
            }
            Body::GroupDataChanged(d) => {
                if let Some(g) = self.groups.get_mut(&d.id) {
                    g.data = d.data;
                    self.emit(Event::GroupDataChanged { id: d.id });
                }
            }
            Body::PlayerNameChanged(n) => {
                if let Some(p) = self.players.get_mut(&n.id) {
                    p.short_name = n.short_name;
                    p.long_name = n.long_name;
                    self.emit(Event::PlayerNameChanged { id: n.id });
                }
            }
            Body::GroupNameChanged(n) => {
                if let Some(g) = self.groups.get_mut(&n.id) {
                    g.short_name = n.short_name;
                    g.long_name = n.long_name;
                    self.emit(Event::GroupNameChanged { id: n.id });
                }
            }
            Body::SessionDescChanged(s) => {
                if self.in_session() && !self.is_host() {
                    self.desc = Some(s.desc);
                    self.session_name = s.name;
                    self.password = s.password;
                    self.emit(Event::SessionDescChanged);
                }
            }
            Body::Ping(p) => self.on_ping(now, origin, p),
            Body::PingReply(p) => {
                if !self.players.contains_key(&p.id_from) && self.is_host() {
                    self.send_dead(origin);
                }
            }
            Body::YouAreDead => {
                if self.in_session() && !self.is_host() {
                    self.lose_session();
                }
            }
            Body::IAmNameServer(i) => self.on_iam_name_server(now, origin, i),
            Body::PlayerWrapper(b) => {
                let nm = self.session_flag(session_flags::NO_MESSAGE_ID);
                if let Ok(pm) = PlayerMessage::decode(&b, nm) {
                    self.process_player(now, origin, pm);
                }
            }
            Body::Chat(c) => {
                if self.players.get(&c.id_to).is_some_and(|p| p.local)
                    || self.groups.contains_key(&c.id_to)
                {
                    let text = c
                        .message
                        .as_ref()
                        .map(WStr::to_string_lossy)
                        .unwrap_or_default();
                    self.emit(Event::Chat {
                        from: c.id_from,
                        to: c.id_to,
                        text,
                    });
                }
            }
            Body::Voice(v) => self.emit(Event::Voice {
                from: v.id_from,
                to: v.id_to,
                data: v.data,
            }),
            Body::Ask4Multicast(m) => self.on_ask4multicast(now, origin, m, false),
            Body::Ask4MulticastGuaranteed(m) => self.on_ask4multicast(now, origin, m, true),
            Body::MulticastDelivery(m) => self.reinject(now, origin, &m.message),
            Body::Packet(p) => {
                let src = origin.datagram.or(origin.reply);
                if let Some(src) = src
                    && let Some(whole) = self.packetizer.receive(now, src, &p, false)
                {
                    self.reinject(now, origin, &whole);
                }
            }
            Body::Packet2Data(p) => {
                // 3.1.5.28: acknowledge every fragment, then reassemble.
                if let Some(reply) = origin.reply {
                    let ack = self.sys(Body::Packet2Ack {
                        message: p.message,
                        packet_id: p.packet_index,
                    });
                    self.push_stream(reply, &ack);
                }
                let src = origin.reply.or(origin.datagram);
                if let Some(src) = src
                    && let Some(whole) = self.packetizer.receive(now, src, &p, true)
                {
                    self.reinject(now, origin, &whole);
                }
            }
            Body::Packet2Ack { message, packet_id } => {
                if let Some(sys) = origin.system {
                    let actions = self.packetizer.ack(now, sys, message, packet_id);
                    self.run_actions(now, actions);
                }
            }
            // Secure sessions are not provided (README choice S8): their messages are ignored, and a secure host is
            // refused at join.
            Body::Negotiate(_)
            | Body::Challenge(_)
            | Body::ChallengeResponse(_)
            | Body::AccessGranted(_)
            | Body::KeyExchange(_)
            | Body::KeyExchangeReply(_)
            | Body::Signed(_) => {}
            Body::AuthError { error } => {
                if self.role == Role::Joining {
                    self.reset();
                    self.emit(Event::JoinFailed(JoinError::Refused(error)));
                }
            }
            Body::LogonDenied => {
                // 3.1.5.5: the logon failed. The documents name DPERR_LOGONDENIED but give no value.
                // E_ACCESSDENIED is reported, as for a wrong password without a profile.
                if self.role == Role::Joining {
                    self.reset();
                    self.emit(Event::JoinFailed(JoinError::Refused(
                        hresult::E_ACCESSDENIED,
                    )));
                }
            }
        }
    }

    /// A reassembled or forwarded inner message re-enters the receive path (2.2.41).
    fn reinject(&mut self, now: u64, origin: Origin, bytes: &[u8]) {
        if self.depth >= MAX_DEPTH {
            return;
        }
        self.depth += 1;
        self.reinject_inner(now, origin, bytes);
        self.depth -= 1;
    }

    fn reinject_inner(&mut self, now: u64, origin: Origin, bytes: &[u8]) {
        match self.decode_inner(bytes) {
            // A nested fragment is not re-assembled again.
            Some(Inner::System(m)) if !matches!(m.body, Body::Packet(_) | Body::Packet2Data(_)) => {
                self.process_system(now, origin, m)
            }
            Some(Inner::Player(pm)) => self.process_player(now, origin, pm),
            _ => {}
        }
    }

    /// 3.2.5.3.
    fn on_enum_sessions(&mut self, origin: Origin, e: EnumSessions) {
        if !self.is_host() || e.application != self.cfg.application {
            return;
        }
        let d = self.current_desc();
        let full = d.current_players >= d.max_players;
        if e.flags & enum_flags::AVAILABLE != 0
            && (full
                || d.has(session_flags::JOIN_DISABLED)
                || d.has(session_flags::NEW_PLAYERS_DISABLED))
        {
            return;
        }
        let matches = match (&self.password, &e.password) {
            (None, _) => true,
            (Some(p), Some(q)) => p == q,
            (Some(_), None) => false,
        };
        let private = d.has(session_flags::PRIVATE);
        if !matches && (private || e.flags & enum_flags::PASSWORD_REQUIRED == 0) {
            return;
        }
        let Some(reply) = origin.reply else { return };
        let body = Body::EnumSessionsReply(EnumSessionsReply {
            desc: d,
            name: self.session_name.clone(),
        });
        let m = self.sys(body);
        self.push_stream(reply, &m);
    }

    fn on_enum_reply(&mut self, origin: Origin, r: EnumSessionsReply) {
        if self.enum_deadline.is_none()
            || r.desc.application != self.cfg.application
            || self.enum_seen.len() >= self.cfg.enum_reply_limit
        {
            return;
        }
        if !self.enum_seen.insert(r.desc.instance) {
            return;
        }
        let Some(host) = origin.reply else { return };
        let name = r
            .name
            .as_ref()
            .map(WStr::to_string_lossy)
            .unwrap_or_default();
        self.emit(Event::SessionFound(SessionInfo {
            host,
            desc: r.desc,
            name,
        }));
    }

    /// 3.2.5.4.
    fn on_request_id(&mut self, now: u64, origin: Origin, flags: u32, group: bool) {
        if !self.is_host() {
            return;
        }
        let Some(reply_addr) = origin.reply else {
            return;
        };
        let d = self.current_desc();
        let join = !group && flags & request_flags::SYSTEM_PLAYER != 0;
        let refused = if group {
            false
        } else if join {
            d.has(session_flags::JOIN_DISABLED) || d.current_players >= d.max_players
        } else {
            self.host_refuses_player()
        };
        if !join && origin.system.is_none() {
            return; // only members of the session add players and groups
        }
        let refused = refused || (join && self.joiners.len() >= MAX_JOINERS);
        let id = if refused { None } else { self.alloc.alloc() };
        let body = Body::RequestPlayerReply(RequestPlayerReply {
            id: id.unwrap_or(0),
            sec_desc: SecurityDesc::default(),
            result: if id.is_some() {
                hresult::S_OK
            } else {
                hresult::DPERR_NONEWPLAYERS
            },
            sspi_provider: None,
            capi_provider: None,
        });
        if let Some(id) = id {
            if join {
                self.joiners.insert(
                    id,
                    Joiner {
                        reply: reply_addr,
                        stage: JoinerStage::AwaitAddForward,
                        deadline: now + 2 * self.cfg.reliable_api_timeout_ms,
                    },
                );
            } else if !group && let Some(sys) = origin.system {
                // The host reserves the player in its name table and counts it (3.2.5.4).
                self.players.insert(
                    id,
                    Player {
                        id,
                        system: sys,
                        flags: 0,
                        short_name: None,
                        long_name: None,
                        data: Vec::new(),
                        version: 0,
                        local: false,
                        created_at: now,
                    },
                );
            }
        }
        if join {
            let m = self.sys(body);
            self.push_stream(reply_addr, &m);
        } else if let Some(sys) = origin.system {
            self.send_body(now, sys, body, true);
        }
    }

    /// 3.1.5.1.
    fn on_request_reply(&mut self, now: u64, r: RequestPlayerReply) {
        if self.role == Role::Joining {
            let Some(j) = self.join.clone() else { return };
            if j.stage != JoinStage::RequestingId {
                return;
            }
            if r.result != hresult::S_OK {
                self.reset();
                self.emit(Event::JoinFailed(JoinError::Refused(r.result)));
                return;
            }
            let me = r.id;
            self.my_system = Some(me);
            self.desc = Some(j.desc.clone());
            let in_group = if self.cfg.joiner_system_in_group {
                player_flags::IN_GROUP
            } else {
                0
            };
            let sys_player = Player {
                id: me,
                system: me,
                flags: player_flags::SYSTEM_PLAYER | in_group,
                short_name: None,
                long_name: None,
                data: Vec::new(),
                version: self.cfg.version as u32,
                local: true,
                created_at: now,
            };
            let packed = self.packed(&sys_player);
            self.players.insert(me, sys_player);
            let tick_count = if self.cfg.add_forward_tick_is_reserved1 {
                j.desc.reserved1
            } else {
                now as u32
            };
            let body = Body::AddForwardRequest(AddForwardRequest {
                id_to: 0,
                player_id: me,
                group_id: 0,
                player: packed,
                password: Some(j.password.clone().unwrap_or_default()),
                tick_count,
            });
            self.push_stream_body(j.host, body);
            if let Some(j) = self.join.as_mut() {
                j.stage = JoinStage::AwaitingNameTable;
                j.deadline = now + self.cfg.join_name_table_timeout_ms;
            }
            return;
        }
        if self.role != Role::Client {
            return;
        }
        let Some(p) = self.pending.pop_front() else {
            return;
        };
        if r.result != hresult::S_OK {
            self.emit(Event::PlayerCreateFailed { result: r.result });
            return;
        }
        if matches!(p.kind, PendingKind::Player { .. })
            && self.session_flag(session_flags::SECURE_SERVER)
        {
            return;
        }
        self.finish_create(now, r.id, p.kind);
    }

    /// 3.2.5.5.
    fn on_add_forward_request(&mut self, now: u64, origin: Origin, r: AddForwardRequest) {
        if !self.is_host() {
            return;
        }
        let Some(joiner) = self.joiners.get(&r.player_id).cloned() else {
            return;
        };
        if !matches!(joiner.stage, JoinerStage::AwaitAddForward) {
            return;
        }
        let given = r.password.clone().filter(|p| !p.0.is_empty());
        if self.password.is_some() && given != self.password {
            self.joiners.remove(&r.player_id);
            self.alloc.free(r.player_id);
            let m = self.sys(Body::AddForwardReply {
                error: self.cfg.wrong_password_result,
            });
            self.push_stream(joiner.reply, &m);
            return;
        }
        let sp = SpAddresses::decode(&r.player.sp_data);
        let (stream, datagram) = match sp {
            Some(a) => a.resolve(origin.ip),
            None => (joiner.reply, joiner.reply),
        };
        let others = if self.cfg.forward_joins {
            self.remote_systems()
        } else {
            Vec::new()
        };
        self.add_system(now, r.player_id, stream, datagram, false);
        let mut p = self.player_from_packed(&r.player, false);
        p.flags |= player_flags::SYSTEM_PLAYER | player_flags::IN_GROUP;
        p.system = r.player_id;
        self.add_player(now, p);
        let mut info = r.player.clone();
        info.flags &= !player_flags::LOCAL;
        info.sp_data = SpAddresses::known(stream, datagram).encode();
        for s in &others {
            let body = Body::AddForward(AddForward {
                id_to: *s,
                player_id: r.player_id,
                group_id: 0,
                password_offset: 0,
                player: info.clone(),
            });
            self.send_body(now, *s, body, true);
        }
        let awaiting: BTreeSet<PlayerId> = others.into_iter().collect();
        if awaiting.is_empty() {
            self.joiners.insert(
                r.player_id,
                Joiner {
                    stage: JoinerStage::AwaitAcks(BTreeSet::new()),
                    ..joiner
                },
            );
            self.complete_join(now, r.player_id);
        } else {
            let deadline = now + self.cfg.name_table_timeout_ms;
            self.joiners.insert(
                r.player_id,
                Joiner {
                    stage: JoinerStage::AwaitAcks(awaiting),
                    deadline,
                    ..joiner
                },
            );
        }
    }

    /// 3.2.5.6 / 3.2.6.1: the name table goes to the joiner, whose join is then complete.
    fn complete_join(&mut self, _now: u64, id: PlayerId) {
        let Some(j) = self.joiners.remove(&id) else {
            return;
        };
        let table = self.name_table(Some(id));
        let m = self.sys(table);
        let to = self.systems.get(&id).map(|s| s.stream).unwrap_or(j.reply);
        self.push_stream(to, &m);
        if let Some(s) = self.systems.get_mut(&id) {
            s.connected = true;
        }
    }

    fn on_add_forward_ack(&mut self, now: u64, origin: Origin, id: PlayerId) {
        let Some(from) = origin.system else { return };
        let done = match self.joiners.get_mut(&id) {
            Some(Joiner {
                stage: JoinerStage::AwaitAcks(set),
                ..
            }) => {
                set.remove(&from);
                set.is_empty()
            }
            _ => false,
        };
        if done {
            self.complete_join(now, id);
        }
    }

    /// 3.1.5.10.
    fn on_add_forward(&mut self, now: u64, origin: Origin, a: AddForward) {
        if !self.in_session() || self.is_host() {
            return;
        }
        // A third machine the name server describes.
        let (stream, datagram) = match SpAddresses::decode(&a.player.sp_data) {
            Some(sp) => sp.resolve_third(origin.ip),
            None => return,
        };
        self.add_system(now, a.player_id, stream, datagram, true);
        let mut p = self.player_from_packed(&a.player, false);
        p.system = a.player_id;
        p.flags |= player_flags::SYSTEM_PLAYER;
        self.add_player(now, p);
        if let Some(host) = self.host_system {
            self.send_body(now, host, Body::AddForwardAck { id: a.player_id }, true);
        }
    }

    /// 3.1.5.7: the joiner merges the name table.
    fn on_super_enum(&mut self, now: u64, origin: Origin, r: SuperEnumPlayersReply) {
        if self.role != Role::Joining {
            if self.list_deadline.take().is_some() {
                let players = r
                    .entries
                    .iter()
                    .take(r.player_count as usize)
                    .map(|e| {
                        let sys = if e.flags & player_flags::SYSTEM_PLAYER != 0 {
                            e.id
                        } else {
                            e.version_or_system
                        };
                        (
                            e.id,
                            sys,
                            e.short_name
                                .as_ref()
                                .map(WStr::to_string_lossy)
                                .unwrap_or_default(),
                        )
                    })
                    .collect();
                self.emit(Event::PlayersListed {
                    desc: r.desc,
                    players,
                });
            }
            return;
        }
        if self
            .join
            .as_ref()
            .is_none_or(|j| j.stage != JoinStage::AwaitingNameTable)
        {
            return;
        }
        let me = self.my_system.unwrap_or(0);
        let n_players = (r.player_count as usize).min(r.entries.len());
        let n_groups = (r.group_count as usize).min(r.entries.len() - n_players);
        let mut host = None;
        for e in &r.entries[..n_players] {
            if e.id == me {
                continue;
            }
            let sys = e.flags & player_flags::SYSTEM_PLAYER != 0;
            if sys {
                // §2.1 point 2: the name server's own addresses come from the packet; another machine's as the
                // name server gives them.
                let server = e.flags & player_flags::NAME_SERVER != 0;
                if let Some((_, d)) = &e.sp_data
                    && let Some(a) = SpAddresses::decode(d)
                {
                    let (stream, datagram) = if server {
                        a.resolve(origin.ip)
                    } else {
                        a.resolve_third(origin.ip)
                    };
                    self.add_system(now, e.id, stream, datagram, true);
                }
                if server {
                    host = Some(e.id);
                }
            }
            let p = Player {
                id: e.id,
                system: if sys { e.id } else { e.version_or_system },
                flags: e.flags & !player_flags::LOCAL,
                short_name: e.short_name.clone(),
                long_name: e.long_name.clone(),
                data: e
                    .player_data
                    .as_ref()
                    .map(|(_, d)| d.clone())
                    .unwrap_or_default(),
                version: if sys { e.version_or_system } else { 0 },
                local: false,
                created_at: now,
            };
            self.add_player(now, p);
        }
        for e in &r.entries[n_players..n_players + n_groups] {
            self.groups.insert(
                e.id,
                Group {
                    id: e.id,
                    owner: e.version_or_system,
                    flags: e.flags & !player_flags::LOCAL,
                    short_name: e.short_name.clone(),
                    long_name: e.long_name.clone(),
                    data: e
                        .player_data
                        .as_ref()
                        .map(|(_, d)| d.clone())
                        .unwrap_or_default(),
                    parent: e.parent_id.unwrap_or(0),
                    members: e
                        .player_ids
                        .as_ref()
                        .map(|(_, v)| v.iter().copied().collect())
                        .unwrap_or_default(),
                    shortcuts: e
                        .shortcut_ids
                        .as_ref()
                        .map(|(_, v)| v.iter().copied().collect())
                        .unwrap_or_default(),
                },
            );
        }
        let host = host.or_else(|| {
            self.join
                .as_ref()
                .and_then(|j| self.system_by_stream(j.host))
        });
        self.finish_join(now, r.desc, r.name, host);
    }

    fn finish_join(
        &mut self,
        now: u64,
        desc: SessionDesc,
        name: Option<WStr>,
        host: Option<PlayerId>,
    ) {
        // A name table with no name server names no host: the join cannot complete. No host refused it (no result
        // to report); `dplay profile` §4.4 counts it among "anything else".
        let Some(host) = host else {
            self.reset();
            self.emit(Event::JoinFailed(JoinError::HostGone));
            return;
        };
        self.desc = Some(desc);
        self.session_name = name;
        self.host_system = Some(host);
        self.join = None;
        self.role = Role::Client;
        self.arm_ping(now);
        let me = self.my_system.unwrap_or(0);
        self.emit(Event::Joined { system: me });
    }

    fn on_enum_players(&mut self, now: u64, origin: Origin, r: EnumPlayersReply) {
        if self.role != Role::Joining {
            if self.list_deadline.take().is_some() {
                let players = r
                    .entries
                    .iter()
                    .map(|e| {
                        (
                            e.player_id,
                            e.system_player_id,
                            e.short_name
                                .as_ref()
                                .map(WStr::to_string_lossy)
                                .unwrap_or_default(),
                        )
                    })
                    .collect();
                self.emit(Event::PlayersListed {
                    desc: r.desc,
                    players,
                });
            }
            return;
        }
        if self
            .join
            .as_ref()
            .is_none_or(|j| j.stage != JoinStage::AwaitingNameTable)
        {
            return;
        }
        let me = self.my_system.unwrap_or(0);
        let mut host = None;
        let n_players = (r.player_count as usize).min(r.entries.len());
        for e in &r.entries[..n_players] {
            if e.player_id == me {
                continue;
            }
            let sys = e.flags & player_flags::SYSTEM_PLAYER != 0;
            if sys {
                let server = e.flags & player_flags::NAME_SERVER != 0;
                if let Some(a) = SpAddresses::decode(&e.sp_data) {
                    let (stream, datagram) = if server {
                        a.resolve(origin.ip)
                    } else {
                        a.resolve_third(origin.ip)
                    };
                    self.add_system(now, e.player_id, stream, datagram, true);
                }
                if server {
                    host = Some(e.player_id);
                }
            }
            let p = self.player_from_packed(e, false);
            self.add_player(now, p);
        }
        self.finish_join(now, r.desc, r.name, host);
    }

    /// 3.1.5.12 / 3.1.5.13 and the `DPSP_MSG_CREATEPLAYERVERIFY` rule of 2.2.22.
    fn on_create_player(
        &mut self,
        now: u64,
        origin: Origin,
        c: CreatePlayer,
        version: u16,
        original: bool,
    ) {
        if !self.in_session() || c.player.flags & player_flags::SYSTEM_PLAYER != 0 {
            return;
        }
        let known = self
            .players
            .get(&c.player_id)
            .is_some_and(|p| p.version != 0 || p.short_name.is_some());
        let placeholder = self.players.contains_key(&c.player_id) && !known;
        let mut p = self.player_from_packed(&c.player, false);
        if let Some(sys) = origin.system {
            p.system = sys;
        }
        if placeholder {
            // The host reserved this id at REQUESTPLAYERID: fill it in and report it now.
            let name = p
                .short_name
                .as_ref()
                .map(WStr::to_string_lossy)
                .unwrap_or_default();
            let (id, system) = (p.id, p.system);
            p.created_at = now;
            self.players.insert(id, p);
            self.emit(Event::PlayerCreated {
                id,
                system,
                local: false,
                name,
            });
        } else if !known {
            self.add_player(now, p);
        }
        if original && !self.is_host() && !known && version >= dialect::DX8 {
            let window = self.cfg.create_verify_window_ms;
            let recent: Vec<Player> = self
                .players
                .values()
                .filter(|q| q.local && !q.is_system() && now.saturating_sub(q.created_at) <= window)
                .cloned()
                .collect();
            for q in recent {
                let body = Body::CreatePlayerVerify(CreatePlayer {
                    id_to: 0,
                    player_id: q.id,
                    group_id: 0,
                    password_offset: 0,
                    player: self.packed(&q),
                    reserved1: 0,
                    reserved2: 0,
                });
                match origin.system {
                    Some(sys) => self.send_body(now, sys, body, true),
                    None => {
                        if let Some(reply) = origin.reply {
                            let m = self.sys(body);
                            self.push_stream(reply, &m);
                        }
                    }
                }
            }
        }
    }

    /// 3.1.5.14.
    fn on_delete_player(&mut self, now: u64, origin: Origin, id: PlayerId) {
        if !self.in_session() {
            return;
        }
        let Some(p) = self.players.get(&id).cloned() else {
            return;
        };
        if p.local {
            // A machine deletes only its own players; the profile's host deletes a leaving client's too.
            let from_host = origin.system.is_some() && origin.system == self.host_system;
            if self.cfg.host_deletes_client_players
                && from_host
                && !self.is_host()
                && !p.is_system()
            {
                self.remove_player(id);
            }
            return;
        }
        if p.is_system() {
            if Some(id) == self.host_system && !self.is_host() {
                self.host_gone(now);
            } else {
                self.remove_system(id);
            }
        } else {
            self.remove_player(id);
        }
    }

    /// 3.1.5.30 / 3.2.5.10.
    fn on_ping(&mut self, now: u64, origin: Origin, p: Ping) {
        if !self.players.contains_key(&p.id_from) {
            if self.is_host() {
                self.send_dead(origin);
            }
            return;
        }
        let id_from = if self.cfg.ping_reply_own_id {
            self.my_system.unwrap_or(0)
        } else {
            p.id_from
        };
        let reply = Body::PingReply(Ping {
            id_from,
            tick_count: p.tick_count,
        });
        let sys = self.players.get(&p.id_from).map(|q| q.system);
        match sys.filter(|s| self.systems.contains_key(s)) {
            Some(s) if self.reliable_to(s) => self.send_body(now, s, reply, false),
            _ => {
                if let Some(src) = origin.datagram {
                    let m = self.sys(reply);
                    self.push_datagram(src, &m);
                } else if let Some(s) = sys {
                    self.send_body(now, s, reply, false);
                }
            }
        }
    }

    fn send_dead(&mut self, origin: Origin) {
        let m = self.sys(Body::YouAreDead);
        if let Some(src) = origin.datagram {
            self.push_datagram(src, &m);
        } else if let Some(reply) = origin.reply {
            self.push_stream(reply, &m);
        }
    }

    /// 3.1.5.32.
    fn on_iam_name_server(&mut self, now: u64, origin: Origin, i: IAmNameServer) {
        if !self.in_session() {
            return;
        }
        if self.is_host() {
            if Some(i.id_host) != self.my_system {
                let m = self.sys(Body::YouAreDead);
                if let Some(a) = self
                    .systems
                    .get(&i.id_host)
                    .map(|s| s.stream)
                    .or(origin.reply)
                {
                    self.push_stream(a, &m);
                }
            }
            return;
        }
        if !self.systems.contains_key(&i.id_host) {
            return;
        }
        self.host_system = Some(i.id_host);
        self.migrating = false;
        if let Some(p) = self.players.get_mut(&i.id_host) {
            p.flags |= player_flags::NAME_SERVER;
        }
        self.arm_ping(now);
        self.emit(Event::HostMigrated { host: i.id_host });
    }

    /// 3.2.5.1 / 3.2.5.2: the host forwards the wrapped message to the group's machines (re-wrapped in
    /// `DPSP_MSG_MULTICASTDELIVERY` in reliable-protocol sessions) and processes it itself. Group 0 stands for every
    /// machine (README choice S9).
    fn on_ask4multicast(&mut self, now: u64, origin: Origin, m: Multicast, guaranteed: bool) {
        if !self.is_host() || !self.players.contains_key(&m.player_from) {
            return;
        }
        let me = self.my_system.unwrap_or(0);
        let targets: BTreeSet<PlayerId> = if m.group_to == 0 {
            self.remote_systems().into_iter().collect()
        } else if let Some(g) = self.groups.get(&m.group_to) {
            g.members
                .iter()
                .filter_map(|p| self.players.get(p).map(|q| q.system))
                .collect()
        } else {
            return;
        };
        let rp = self.session_flag(session_flags::RELIABLE_PROTOCOL);
        for s in targets {
            if Some(s) == origin.system || s == me {
                continue;
            }
            if rp {
                let body = Body::MulticastDelivery(m.clone());
                self.send_body(now, s, body, guaranteed);
            } else {
                self.send_inner(now, s, m.message.clone(), guaranteed);
            }
        }
        self.reinject(now, origin, &m.message);
    }
}

/// Messages that change the name table: accepted only from a machine of the session.
fn from_member_only(b: &Body) -> bool {
    matches!(
        b,
        Body::CreatePlayer(_)
            | Body::CreatePlayerVerify(_)
            | Body::CreateGroup(_)
            | Body::DeletePlayer(_)
            | Body::DeleteGroup(_)
            | Body::AddPlayerToGroup(_)
            | Body::DeletePlayerFromGroup(_)
            | Body::AddShortcutToGroup(_)
            | Body::DeleteGroupFromGroup(_)
            | Body::PlayerDataChanged(_)
            | Body::GroupDataChanged(_)
            | Body::PlayerNameChanged(_)
            | Body::GroupNameChanged(_)
            | Body::IAmNameServer(_)
            | Body::Ask4Multicast(_)
            | Body::Ask4MulticastGuaranteed(_)
            | Body::MulticastDelivery(_)
            | Body::AddForwardAck { .. }
            | Body::Packet2Ack { .. }
    )
}

/// Messages only the host sends to an established machine.
fn from_host_only(b: &Body) -> bool {
    matches!(
        b,
        Body::AddForward(_) | Body::SessionDescChanged(_) | Body::YouAreDead
    )
}

/// The reliable-protocol indexes header and frame types, re-exported for drivers that inspect datagrams.
pub use reliable::Frame as ReliableFrame;

impl Endpoint {
    /// The host deletes a player of another machine ([MC-DPL4CS] 3.1.4.5's player deletion sent by the host; the
    /// game's kick, `session` §24): the deletion goes to every other machine, the owner's included (with the
    /// game's profile the owner then deletes its own player on the host's word, `host_deletes_client_players`), and
    /// the player is removed here (its "player gone" event follows). Only the host may do it, only for a player that
    /// is neither local nor a system player.
    pub fn destroy_remote_player(&mut self, now: u64, id: PlayerId) -> Result<(), ApiError> {
        if !self.is_host() {
            return Err(ApiError::NotInSession);
        }
        match self.players.get(&id) {
            Some(p) if !p.local && !p.is_system() => {}
            _ => return Err(ApiError::UnknownPlayer),
        }
        self.broadcast_each(now, |s| {
            Body::DeletePlayer(PlayerGroupIds {
                id_to: s,
                player_id: id,
                ..Default::default()
            })
        });
        self.remove_player(id);
        Ok(())
    }
}
