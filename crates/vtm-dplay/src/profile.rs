//! The game's DirectPlay profile as a configuration of this crate: the
//! values and the departures from the documents that the game's sessions use. Everything here is data for the
//! generic engine; `README` ("The game's profile") says which profile rule each value implements.

use crate::Endpoint;
use crate::engine::{Config, NameTableForm, ServerPlayer, SessionParams};
use crate::io::Bind;
use crate::msg::{Form, hresult};
use crate::reliable::PerMessageConfig;
use crate::structs::{dialect, enum_flags, session_flags};
use crate::wire::Guid;
use std::net::{Ipv4Addr, SocketAddrV4};

/// The game's application GUID {77F9F520-C593-11D2-AB13-00104B633E1D}.
pub const APPLICATION: Guid = Guid([
    0x20, 0xF5, 0xF9, 0x77, 0x93, 0xC5, 0xD2, 0x11, 0xAB, 0x13, 0x00, 0x10, 0x4B, 0x63, 0x3E, 0x1D,
]);

/// Session flags KA | ND | CS | RP | NO; the host adds PR when it sets a password.
pub const SESSION_FLAGS: u32 = session_flags::KEEP_ALIVE
    | session_flags::NO_DATA_MESSAGES
    | session_flags::CLIENT_SERVER
    | session_flags::RELIABLE_PROTOCOL
    | session_flags::NO_PRESERVE_ORDER;

/// Session flags of a session with a password.
pub const SESSION_FLAGS_PASSWORD: u32 = SESSION_FLAGS | session_flags::PASSWORD_REQUIRED;

/// DirectPlay's player limit of the game's sessions.
pub const MAX_PLAYERS: u32 = 9;

/// Flags of the joiner's enumeration request: AV | PR.
pub const ENUM_FLAGS: u32 = enum_flags::AVAILABLE | enum_flags::PASSWORD_REQUIRED;

/// TCP listen port and UDP session port of every machine.
pub const SESSION_PORT: u16 = 27960;

/// The host's UDP enumeration port.
pub const ENUM_PORT: u16 = 47624;

/// The server player: identifier 1, flags 0x8C (an undocumented 0x80 bit, PG, PL), index 0xFFFE in the reliable
/// frames it sends.
pub const SERVER_PLAYER: ServerPlayer = ServerPlayer {
    id: 1,
    flags: 0x8C,
    index: 0xFFFE,
};

/// DPERR_INVALIDPASSWORD, the host's answer to a wrong password.
pub const DPERR_INVALIDPASSWORD: u32 = 0x8877_0154;

/// DPERR_NONEWPLAYERS, the refusal of a join into a full session.
pub const DPERR_NONEWPLAYERS: u32 = hresult::DPERR_NONEWPLAYERS;

/// The largest payload the game reads.
pub const MAX_PAYLOAD: usize = 450;

/// The Ping Timer period.
pub const PING_PERIOD_MS: u64 = 7_500;

/// Silent ticks before the first ping.
pub const PING_GRACE_TICKS: u32 = 1;

/// Unanswered pings before the client gives up, one tick later.
pub const PING_LIMIT: u32 = 8;

/// The joiner's wait for enumeration replies.
pub const ENUM_WAIT_MS: u64 = 5_000;

/// Enumeration replies a joiner keeps.
pub const ENUM_REPLY_LIMIT: usize = 32;

/// How long a host keeps a silent client.
pub const HOST_SILENT_DROP_MS: u64 = 45_000;

/// Header order Command-then-Version and PackedOffset 0 in the single-part wrapper.
pub const FORM: Form = Form {
    command_first: true,
    packet_offset_zero: true,
};

/// The retry schedule of a guaranteed frame: four resends 60 ms apart, then one a second, 19 sends in
/// all; the link gives up one second after the last send.
pub fn retry_schedule() -> PerMessageConfig {
    let mut resend_ms: Vec<u64> = (1..=4).map(|k| 60 * k).collect();
    resend_ms.extend((1..=14).map(|k| 240 + 1_000 * k));
    PerMessageConfig {
        resend_ms,
        fail_ms: 15_240,
        sequence: 1,
        sak_interval_ms: 50,
        sak_every: 24,
    }
}

/// The engine configuration of the profile.
pub fn config(seed: u64) -> Config {
    let mut c = Config::new(APPLICATION);
    c.seed = seed;
    c.version = dialect::DX9;
    c.enum_timeout_ms = ENUM_WAIT_MS;
    c.ping_period_ms = PING_PERIOD_MS;
    c.ping_limit = PING_LIMIT;
    c.ping_grace_ticks = PING_GRACE_TICKS;
    c.wrong_password_result = DPERR_INVALIDPASSWORD;
    // The killed host's connections closed long before the client gave up: the stream's loss does not
    // end an established session.
    c.stream_loss_is_session_loss = false;
    c.form = FORM;
    c.system_messages_on_stream = true;
    c.wrap_client_messages = true;
    c.wrap_delete_player = true;
    c.server_player = Some(SERVER_PLAYER);
    c.joiner_system_in_group = false;
    c.add_forward_tick_is_reserved1 = true;
    c.id_high = Some(1);
    // A join runs between the joiner and the host only: no add-forward to the clients already in the session, the
    // host's two players in every joiner's name table, nothing of a client's leave passed on (§4.1 point 10, §8
    // point 2, §11 item 16; rev 5, Q2213 settled).
    c.name_table = NameTableForm::HostPlayers;
    c.forward_joins = false;
    c.sp_data_on_every_player = true;
    c.id_to_receiver = true;
    c.host_deletes_client_players = true;
    c.frame_from_sending_player = true;
    c.ping_reply_own_id = true;
    c.sak_on_pings = true;
    c.any_receipt_resets_silence = true;
    c.host_silent_drop_ms = Some(HOST_SILENT_DROP_MS);
    c.link_failure_drops_machine = false;
    c.max_payload = Some(MAX_PAYLOAD);
    c.enum_reply_limit = ENUM_REPLY_LIMIT;
    c.reliable.no_preserve_order = true;
    c.reliable.send_nacks = false;
    // One frame per message: the two player ids and the largest payload.
    c.reliable.max_frame_data = MAX_PAYLOAD + 8;
    c.reliable.per_message = Some(retry_schedule());
    c
}

/// What the game's host creates: its game name (at most 31 characters, §2.2), the password when one was typed.
pub fn session_params(name: &str, password: Option<&str>) -> SessionParams {
    SessionParams {
        name: name.chars().take(31).collect(),
        password: password.filter(|p| !p.is_empty()).map(String::from),
        max_players: MAX_PLAYERS,
        flags: SESSION_FLAGS,
        user: [0; 4],
    }
}

/// The sockets of a machine on `ip`: TCP and UDP 27960, and for a host UDP 47624.
pub fn bind(ip: Ipv4Addr, host: bool) -> Bind {
    let session = SocketAddrV4::new(ip, SESSION_PORT);
    Bind {
        stream: session,
        datagram: session,
        enumeration: host.then_some(SocketAddrV4::new(ip, ENUM_PORT)),
    }
}

/// The joiner's enumeration of the host whose lobby advert came from `host`: UDP to 47624 and the same
/// bytes over TCP to 27960, flags AV | PR, no password.
pub fn enumerate(ep: &mut Endpoint, now: u64, host: Ipv4Addr) {
    ep.enumerate_at(
        now,
        SocketAddrV4::new(host, ENUM_PORT),
        Some(SocketAddrV4::new(host, SESSION_PORT)),
        None,
        ENUM_FLAGS,
    );
}
