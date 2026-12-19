//! Every message of [MC-DPL4CS] 2.2.7 – 2.2.55.
//!
//! A message is handled here in its *inner* form: it starts at the `Signature` field of `DPSP_MSG_HEADER` (2.2.6),
//! which is how the documents embed messages (2.2.14, 2.2.37, 2.2.52) and how the reliable protocol carries them
//! (no size, token or SockAddr field in front of it, 2.2.37 / 2.2.42). Every offset field is
//! counted from the Signature, which the worked examples of section 4 confirm (PasswordOffset 32 and NameOffset 92).
//! The 20-byte size/token/SockAddr prefix that the TCP/IP service provider puts in front is [`crate::sp`].
//!
//! Encoding is canonical: fixed fields, then the variable parts in the order of the section's diagram, with the
//! offsets computed. Fields the documents leave unused or have receivers skip are kept as raw values so that every
//! decoded message encodes to the bytes it came from.

use crate::structs::{
    PackedPlayer, SESSION_DESC_LEN, SecurityDesc, SessionDesc, SuperPackedPlayer,
};
use crate::wire::{
    DecodeError, DecodeResult, Guid, Reader, WStr, Writer, bytes_at, opt_wire_len, wstr_at,
};

/// The signature value 0x79616c70 ("play" in transmission order).
pub const SIGNATURE: [u8; 4] = *b"play";
/// Length of Signature, Version and Command Value.
pub const INNER_HEADER_LEN: usize = 8;

/// The wire form of system messages where implementations differ from the diagrams of the documents. The default
/// is the documents' form; a game profile may fix another (the `profile` module).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Form {
    /// Command Value before Version in the header (the order of the parse in [MC-DPL4CS] 4.1); false: Version first,
    /// as the diagram of 2.2.6 draws it.
    pub command_first: bool,
    /// `PackedOffset` of `DPSP_MSG_PACKET` / `DPSP_MSG_PACKET2_DATA` sent as 0, the data following the fixed fields.
    /// A received 0 is read that way in either form.
    pub packet_offset_zero: bool,
}

impl Form {
    /// The form of the documents' diagrams.
    pub const DOCUMENTS: Form = Form {
        command_first: false,
        packet_offset_zero: false,
    };
}

/// Command values ([MC-DPL4CS] 2.2.6).
pub mod cmd {
    pub const ENUMSESSIONSREPLY: u16 = 0x0001;
    pub const ENUMSESSIONS: u16 = 0x0002;
    pub const ENUMPLAYERSREPLY: u16 = 0x0003;
    pub const ENUMPLAYER: u16 = 0x0004;
    pub const REQUESTPLAYERID: u16 = 0x0005;
    pub const REQUESTGROUPID: u16 = 0x0006;
    pub const REQUESTPLAYERREPLY: u16 = 0x0007;
    pub const CREATEPLAYER: u16 = 0x0008;
    pub const CREATEGROUP: u16 = 0x0009;
    pub const PLAYERMESSAGE: u16 = 0x000A;
    pub const DELETEPLAYER: u16 = 0x000B;
    pub const DELETEGROUP: u16 = 0x000C;
    pub const ADDPLAYERTOGROUP: u16 = 0x000D;
    pub const DELETEPLAYERFROMGROUP: u16 = 0x000E;
    pub const PLAYERDATACHANGED: u16 = 0x000F;
    pub const PLAYERNAMECHANGED: u16 = 0x0010;
    pub const GROUPDATACHANGED: u16 = 0x0011;
    pub const GROUPNAMECHANGED: u16 = 0x0012;
    pub const ADDFORWARDREQUEST: u16 = 0x0013;
    pub const PACKET: u16 = 0x0015;
    pub const PING: u16 = 0x0016;
    pub const PINGREPLY: u16 = 0x0017;
    pub const YOUAREDEAD: u16 = 0x0018;
    pub const PLAYERWRAPPER: u16 = 0x0019;
    pub const SESSIONDESCCHANGED: u16 = 0x001A;
    pub const CHALLENGE: u16 = 0x001C;
    pub const ACCESSGRANTED: u16 = 0x001D;
    pub const LOGONDENIED: u16 = 0x001E;
    pub const AUTHERROR: u16 = 0x001F;
    pub const NEGOTIATE: u16 = 0x0020;
    pub const CHALLENGERESPONSE: u16 = 0x0021;
    pub const SIGNED: u16 = 0x0022;
    pub const ADDFORWARDREPLY: u16 = 0x0024;
    pub const ASK4MULTICAST: u16 = 0x0025;
    pub const ASK4MULTICASTGUARANTEED: u16 = 0x0026;
    pub const ADDSHORTCUTTOGROUP: u16 = 0x0027;
    pub const DELETEGROUPFROMGROUP: u16 = 0x0028;
    pub const SUPERENUMPLAYERSREPLY: u16 = 0x0029;
    pub const KEYEXCHANGE: u16 = 0x002B;
    pub const KEYEXCHANGEREPLY: u16 = 0x002C;
    pub const CHAT: u16 = 0x002D;
    pub const ADDFORWARD: u16 = 0x002E;
    pub const ADDFORWARDACK: u16 = 0x002F;
    pub const PACKET2_DATA: u16 = 0x0030;
    pub const PACKET2_ACK: u16 = 0x0031;
    pub const IAMNAMESERVER: u16 = 0x0035;
    pub const VOICE: u16 = 0x0036;
    pub const MULTICASTDELIVERY: u16 = 0x0037;
    pub const CREATEPLAYERVERIFY: u16 = 0x0038;
}

/// HRESULT values the documents name.
pub mod hresult {
    pub const S_OK: u32 = 0;
    /// DPERR_NONEWPLAYERS ([MC-DPL4CS] 3.2.5.4).
    pub const DPERR_NONEWPLAYERS: u32 = 0x8877_014A;
    /// E_ACCESSDENIED: the engine's result for a refusal the documents give no value for (README S3).
    pub const E_ACCESSDENIED: u32 = 0x8007_0005;
    pub const SEC_E_INVALID_TOKEN: u32 = 0x8009_0308;
    pub const SEC_E_INVALID_HANDLE: u32 = 0x8009_0301;
    pub const SEC_E_INTERNAL_ERROR: u32 = 0x8009_0304;
    pub const SEC_E_NO_AUTHENTICATING_AUTHORITY: u32 = 0x8009_0311;
}

/// The five-field body shared by 2.2.12, 2.2.23, 2.2.25 and 2.2.26 (IDTo, PlayerID, GroupID, CreateOffset,
/// PasswordOffset).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlayerGroupIds {
    pub id_to: u32,
    pub player_id: u32,
    pub group_id: u32,
    pub create_offset: u32,
    pub password_offset: u32,
}

/// The body of 2.2.13 and 2.2.24 (IDTo, ChildGroupID, ParentGroupID, CreateOffset, PasswordOffset).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GroupLink {
    pub id_to: u32,
    pub child_group_id: u32,
    pub parent_group_id: u32,
    pub create_offset: u32,
    pub password_offset: u32,
}

/// `DPSP_MSG_ENUMSESSIONS` (2.2.29).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumSessions {
    pub application: Guid,
    pub flags: u32,
    pub password: Option<WStr>,
}

/// `DPSP_MSG_ENUMSESSIONSREPLY` (2.2.30).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumSessionsReply {
    pub desc: SessionDesc,
    pub name: Option<WStr>,
}

/// `DPSP_MSG_ENUMPLAYERSREPLY` (2.2.28); `shortcut_count` is kept raw (a receiver does not use it, 2.2.28).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumPlayersReply {
    pub player_count: u32,
    pub group_count: u32,
    pub shortcut_count: u32,
    pub desc: SessionDesc,
    pub name: Option<WStr>,
    pub password: Option<WStr>,
    pub entries: Vec<PackedPlayer>,
}

/// `DPSP_MSG_SUPERENUMPLAYERSREPLY` (2.2.53); `entries` holds players, then groups, then shortcuts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuperEnumPlayersReply {
    pub player_count: u32,
    pub group_count: u32,
    pub shortcut_count: u32,
    pub desc: SessionDesc,
    pub name: Option<WStr>,
    pub password: Option<WStr>,
    pub entries: Vec<SuperPackedPlayer>,
}

/// `DPSP_MSG_REQUESTPLAYERREPLY` (2.2.50).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestPlayerReply {
    pub id: u32,
    pub sec_desc: SecurityDesc,
    pub result: u32,
    pub sspi_provider: Option<WStr>,
    pub capi_provider: Option<WStr>,
}

/// `DPSP_MSG_CREATEPLAYER` (2.2.21) and `DPSP_MSG_CREATEPLAYERVERIFY` (2.2.22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatePlayer {
    pub id_to: u32,
    pub player_id: u32,
    pub group_id: u32,
    pub password_offset: u32,
    pub player: PackedPlayer,
    pub reserved1: u16,
    pub reserved2: u32,
}

/// `DPSP_MSG_CREATEGROUP` (2.2.20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateGroup {
    pub id_to: u32,
    pub player_id: u32,
    pub group_id: u32,
    pub password_offset: u32,
    pub group: PackedPlayer,
}

/// `DPSP_MSG_ADDFORWARD` (2.2.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddForward {
    pub id_to: u32,
    pub player_id: u32,
    pub group_id: u32,
    pub password_offset: u32,
    pub player: PackedPlayer,
}

/// `DPSP_MSG_ADDFORWARDREQUEST` (2.2.11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddForwardRequest {
    pub id_to: u32,
    pub player_id: u32,
    pub group_id: u32,
    pub player: PackedPlayer,
    pub password: Option<WStr>,
    pub tick_count: u32,
}

/// `DPSP_MSG_PLAYERDATACHANGED` (2.2.44) and `DPSP_MSG_GROUPDATACHANGED` (2.2.31).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataChanged {
    pub id_to: u32,
    pub id: u32,
    pub data: Vec<u8>,
}

/// `DPSP_MSG_PLAYERNAMECHANGED` (2.2.46) and `DPSP_MSG_GROUPNAMECHANGED` (2.2.32).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameChanged {
    pub id_to: u32,
    pub id: u32,
    pub short_name: Option<WStr>,
    pub long_name: Option<WStr>,
}

/// `DPSP_MSG_PACKET` (2.2.39) and `DPSP_MSG_PACKET2_DATA` (2.2.41).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub message: Guid,
    pub packet_index: u32,
    pub offset: u32,
    pub total_packets: u32,
    pub message_size: u32,
    pub data: Vec<u8>,
}

/// `DPSP_MSG_PING` (2.2.42) and `DPSP_MSG_PINGREPLY` (2.2.43).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ping {
    pub id_from: u32,
    pub tick_count: u32,
}

/// `DPSP_MSG_SESSIONDESCCHANGED` (2.2.51).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionDescChanged {
    pub id_to: u32,
    pub desc: SessionDesc,
    pub name: Option<WStr>,
    pub password: Option<WStr>,
}

/// `DPSP_MSG_CHALLENGE` (2.2.17), `DPSP_MSG_CHALLENGERESPONSE` (2.2.18) and `DPSP_MSG_NEGOTIATE` (2.2.38).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityToken {
    pub id_from: u32,
    pub token: Vec<u8>,
}

/// `DPSP_MSG_ACCESSGRANTED` (2.2.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessGranted {
    pub public_key: Vec<u8>,
}

/// `DPSP_MSG_SIGNED` (2.2.52).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    pub id_from: u32,
    pub flags: u32,
    pub message: Vec<u8>,
    pub signature: Vec<u8>,
}

/// `DPSP_MSG_ASK4MULTICAST` (2.2.14), `DPSP_MSG_ASK4MULTICASTGUARANTEED` (2.2.15) and
/// `DPSP_MSG_MULTICASTDELIVERY` (2.2.37); `message` is an inner message (it starts at its Signature).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Multicast {
    pub group_to: u32,
    pub player_from: u32,
    pub message: Vec<u8>,
}

/// `DPSP_MSG_KEYEXCHANGE` (2.2.34).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyExchange {
    pub session_key: Vec<u8>,
    pub public_key: Vec<u8>,
}

/// `DPSP_MSG_KEYEXCHANGEREPLY` (2.2.35); the two public-key fields are unused (2.2.35) and kept raw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyExchangeReply {
    pub session_key: Vec<u8>,
    pub public_key_size: u32,
    pub public_key_offset: u32,
}

/// `DPSP_MSG_CHAT` (2.2.19); `message` None is the NULL message (MessageOffset zero).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chat {
    pub id_from: u32,
    pub id_to: u32,
    pub flags: u32,
    pub message: Option<WStr>,
}

/// `DPSP_MSG_IAMNAMESERVER` (2.2.33).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IAmNameServer {
    pub id_to: u32,
    pub id_host: u32,
    pub flags: u32,
    pub sp_data: Vec<u8>,
}

/// `DPSP_MSG_VOICE` (2.2.54).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voice {
    pub id_from: u32,
    pub id_to: u32,
    pub data: Vec<u8>,
}

/// The body of a system message, one variant per command value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    EnumSessionsReply(EnumSessionsReply),
    EnumSessions(EnumSessions),
    EnumPlayersReply(EnumPlayersReply),
    EnumPlayer,
    RequestPlayerId { flags: u32 },
    RequestGroupId { flags: u32 },
    RequestPlayerReply(RequestPlayerReply),
    CreatePlayer(CreatePlayer),
    CreateGroup(CreateGroup),
    DeletePlayer(PlayerGroupIds),
    DeleteGroup(PlayerGroupIds),
    AddPlayerToGroup(PlayerGroupIds),
    DeletePlayerFromGroup(PlayerGroupIds),
    PlayerDataChanged(DataChanged),
    PlayerNameChanged(NameChanged),
    GroupDataChanged(DataChanged),
    GroupNameChanged(NameChanged),
    AddForwardRequest(AddForwardRequest),
    Packet(Packet),
    Ping(Ping),
    PingReply(Ping),
    YouAreDead,
    PlayerWrapper(Vec<u8>),
    SessionDescChanged(SessionDescChanged),
    Challenge(SecurityToken),
    AccessGranted(AccessGranted),
    LogonDenied,
    AuthError { error: u32 },
    Negotiate(SecurityToken),
    ChallengeResponse(SecurityToken),
    Signed(Signed),
    AddForwardReply { error: u32 },
    Ask4Multicast(Multicast),
    Ask4MulticastGuaranteed(Multicast),
    AddShortcutToGroup(GroupLink),
    DeleteGroupFromGroup(GroupLink),
    SuperEnumPlayersReply(SuperEnumPlayersReply),
    KeyExchange(KeyExchange),
    KeyExchangeReply(KeyExchangeReply),
    Chat(Chat),
    AddForward(AddForward),
    AddForwardAck { id: u32 },
    Packet2Data(Packet),
    Packet2Ack { message: Guid, packet_id: u32 },
    IAmNameServer(IAmNameServer),
    Voice(Voice),
    MulticastDelivery(Multicast),
    CreatePlayerVerify(CreatePlayer),
}

impl Body {
    pub fn command(&self) -> u16 {
        match self {
            Body::EnumSessionsReply(_) => cmd::ENUMSESSIONSREPLY,
            Body::EnumSessions(_) => cmd::ENUMSESSIONS,
            Body::EnumPlayersReply(_) => cmd::ENUMPLAYERSREPLY,
            Body::EnumPlayer => cmd::ENUMPLAYER,
            Body::RequestPlayerId { .. } => cmd::REQUESTPLAYERID,
            Body::RequestGroupId { .. } => cmd::REQUESTGROUPID,
            Body::RequestPlayerReply(_) => cmd::REQUESTPLAYERREPLY,
            Body::CreatePlayer(_) => cmd::CREATEPLAYER,
            Body::CreateGroup(_) => cmd::CREATEGROUP,
            Body::DeletePlayer(_) => cmd::DELETEPLAYER,
            Body::DeleteGroup(_) => cmd::DELETEGROUP,
            Body::AddPlayerToGroup(_) => cmd::ADDPLAYERTOGROUP,
            Body::DeletePlayerFromGroup(_) => cmd::DELETEPLAYERFROMGROUP,
            Body::PlayerDataChanged(_) => cmd::PLAYERDATACHANGED,
            Body::PlayerNameChanged(_) => cmd::PLAYERNAMECHANGED,
            Body::GroupDataChanged(_) => cmd::GROUPDATACHANGED,
            Body::GroupNameChanged(_) => cmd::GROUPNAMECHANGED,
            Body::AddForwardRequest(_) => cmd::ADDFORWARDREQUEST,
            Body::Packet(_) => cmd::PACKET,
            Body::Ping(_) => cmd::PING,
            Body::PingReply(_) => cmd::PINGREPLY,
            Body::YouAreDead => cmd::YOUAREDEAD,
            Body::PlayerWrapper(_) => cmd::PLAYERWRAPPER,
            Body::SessionDescChanged(_) => cmd::SESSIONDESCCHANGED,
            Body::Challenge(_) => cmd::CHALLENGE,
            Body::AccessGranted(_) => cmd::ACCESSGRANTED,
            Body::LogonDenied => cmd::LOGONDENIED,
            Body::AuthError { .. } => cmd::AUTHERROR,
            Body::Negotiate(_) => cmd::NEGOTIATE,
            Body::ChallengeResponse(_) => cmd::CHALLENGERESPONSE,
            Body::Signed(_) => cmd::SIGNED,
            Body::AddForwardReply { .. } => cmd::ADDFORWARDREPLY,
            Body::Ask4Multicast(_) => cmd::ASK4MULTICAST,
            Body::Ask4MulticastGuaranteed(_) => cmd::ASK4MULTICASTGUARANTEED,
            Body::AddShortcutToGroup(_) => cmd::ADDSHORTCUTTOGROUP,
            Body::DeleteGroupFromGroup(_) => cmd::DELETEGROUPFROMGROUP,
            Body::SuperEnumPlayersReply(_) => cmd::SUPERENUMPLAYERSREPLY,
            Body::KeyExchange(_) => cmd::KEYEXCHANGE,
            Body::KeyExchangeReply(_) => cmd::KEYEXCHANGEREPLY,
            Body::Chat(_) => cmd::CHAT,
            Body::AddForward(_) => cmd::ADDFORWARD,
            Body::AddForwardAck { .. } => cmd::ADDFORWARDACK,
            Body::Packet2Data(_) => cmd::PACKET2_DATA,
            Body::Packet2Ack { .. } => cmd::PACKET2_ACK,
            Body::IAmNameServer(_) => cmd::IAMNAMESERVER,
            Body::Voice(_) => cmd::VOICE,
            Body::MulticastDelivery(_) => cmd::MULTICASTDELIVERY,
            Body::CreatePlayerVerify(_) => cmd::CREATEPLAYERVERIFY,
        }
    }
}

/// A system message: the protocol version of its header and its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemMessage {
    pub version: u16,
    pub body: Body,
}

/// The body of `DPSP_MSG_PLAYERMESSAGE` (2.2.45) without the service-provider prefix: `ids` is (idFrom, idTo), absent
/// when the session has the NM flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerMessage {
    pub ids: Option<(u32, u32)>,
    pub payload: Vec<u8>,
}

impl PlayerMessage {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::new();
        if let Some((from, to)) = self.ids {
            w.u32(from).u32(to);
        }
        w.bytes(&self.payload);
        w.into_vec()
    }

    pub fn decode(b: &[u8], no_message_id: bool) -> DecodeResult<Self> {
        if no_message_id {
            return Ok(PlayerMessage {
                ids: None,
                payload: b.to_vec(),
            });
        }
        let mut r = Reader::new(b);
        let from = r.u32()?;
        let to = r.u32()?;
        Ok(PlayerMessage {
            ids: Some((from, to)),
            payload: r.rest().to_vec(),
        })
    }

    /// True when the encoded body would be mistaken for a system message, so that 3.1.4.16.2 requires
    /// `DPSP_MSG_PLAYERWRAPPER` around it.
    pub fn needs_wrapper(encoded: &[u8]) -> bool {
        encoded.len() >= 4 && encoded[..4] == SIGNATURE
    }
}

/// An inner message: a system message or a player message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inner {
    System(SystemMessage),
    Player(PlayerMessage),
}

impl Inner {
    /// Classifies by the signature (3.1.5): bytes that start with "play" are a system message.
    pub fn decode(b: &[u8], no_message_id: bool) -> DecodeResult<Self> {
        Self::decode_with(b, no_message_id, Form::DOCUMENTS)
    }

    /// [`Inner::decode`] with system messages in the given wire form.
    pub fn decode_with(b: &[u8], no_message_id: bool, form: Form) -> DecodeResult<Self> {
        if b.len() >= 4 && b[..4] == SIGNATURE {
            Ok(Inner::System(SystemMessage::decode_with(b, form)?))
        } else {
            Ok(Inner::Player(PlayerMessage::decode(b, no_message_id)?))
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        self.encode_with(Form::DOCUMENTS)
    }

    pub fn encode_with(&self, form: Form) -> Vec<u8> {
        match self {
            Inner::System(m) => m.encode_with(form),
            Inner::Player(p) => p.encode(),
        }
    }
}

fn pgi_encode(w: &mut Writer, p: &PlayerGroupIds) {
    w.u32(p.id_to)
        .u32(p.player_id)
        .u32(p.group_id)
        .u32(p.create_offset)
        .u32(p.password_offset);
}

fn pgi_decode(r: &mut Reader<'_>) -> DecodeResult<PlayerGroupIds> {
    Ok(PlayerGroupIds {
        id_to: r.u32()?,
        player_id: r.u32()?,
        group_id: r.u32()?,
        create_offset: r.u32()?,
        password_offset: r.u32()?,
    })
}

fn link_encode(w: &mut Writer, p: &GroupLink) {
    w.u32(p.id_to)
        .u32(p.child_group_id)
        .u32(p.parent_group_id)
        .u32(p.create_offset)
        .u32(p.password_offset);
}

fn link_decode(r: &mut Reader<'_>) -> DecodeResult<GroupLink> {
    Ok(GroupLink {
        id_to: r.u32()?,
        child_group_id: r.u32()?,
        parent_group_id: r.u32()?,
        create_offset: r.u32()?,
        password_offset: r.u32()?,
    })
}

/// Offset of PlayerInfo / GroupInfo in the create and forward messages (the value 28).
const CREATE_OFFSET: u32 = 28;

/// Writes an optional string at the current end and patches its offset field at `field_pos` (zero when absent).
fn put_wstr(w: &mut Writer, field_pos: usize, s: &Option<WStr>) {
    if let Some(s) = s {
        let off = w.len() as u32;
        w.patch_u32(field_pos, off);
        w.wstr(s);
    } else {
        w.patch_u32(field_pos, 0);
    }
}

impl SystemMessage {
    pub fn new(version: u16, body: Body) -> Self {
        SystemMessage { version, body }
    }

    /// The inner bytes: Signature, Version, Command Value and the body, in the documents' form.
    pub fn encode(&self) -> Vec<u8> {
        self.encode_with(Form::DOCUMENTS)
    }

    /// The inner bytes in the given wire form (header order, PackedOffset of the fragment messages).
    pub fn encode_with(&self, form: Form) -> Vec<u8> {
        let mut w = Writer::new();
        w.bytes(&SIGNATURE);
        if form.command_first {
            w.u16(self.body.command()).u16(self.version);
        } else {
            w.u16(self.version).u16(self.body.command());
        }
        encode_body(&mut w, &self.body, form);
        w.into_vec()
    }

    pub fn decode(b: &[u8]) -> DecodeResult<Self> {
        Self::decode_with(b, Form::DOCUMENTS)
    }

    pub fn decode_with(b: &[u8], form: Form) -> DecodeResult<Self> {
        let mut r = Reader::new(b);
        if r.bytes(4)? != SIGNATURE {
            return Err(DecodeError::Invalid("signature"));
        }
        let first = r.u16()?;
        let second = r.u16()?;
        let (version, command) = if form.command_first {
            (second, first)
        } else {
            (first, second)
        };
        let body = decode_body(b, &mut r, command)?;
        Ok(SystemMessage { version, body })
    }
}

fn encode_body(w: &mut Writer, body: &Body, form: Form) {
    match body {
        Body::EnumSessionsReply(m) => {
            m.desc.encode(w);
            let pos = w.len();
            w.u32(0);
            put_wstr(w, pos, &m.name);
        }
        Body::EnumSessions(m) => {
            w.guid(&m.application);
            let pos = w.len();
            w.u32(0).u32(m.flags);
            put_wstr(w, pos, &m.password);
        }
        Body::EnumPlayersReply(m) => {
            let p = enum_reply_header(
                w,
                m.player_count,
                m.group_count,
                m.shortcut_count,
                &m.desc,
                &m.name,
                &m.password,
            );
            let off = w.len() as u32;
            w.patch_u32(p, off);
            for e in &m.entries {
                e.encode(w);
            }
        }
        Body::SuperEnumPlayersReply(m) => {
            let p = enum_reply_header(
                w,
                m.player_count,
                m.group_count,
                m.shortcut_count,
                &m.desc,
                &m.name,
                &m.password,
            );
            let off = w.len() as u32;
            w.patch_u32(p, off);
            for e in &m.entries {
                e.encode(w);
            }
        }
        Body::EnumPlayer | Body::YouAreDead | Body::LogonDenied => {}
        Body::RequestPlayerId { flags } | Body::RequestGroupId { flags } => {
            w.u32(*flags);
        }
        Body::RequestPlayerReply(m) => {
            w.u32(m.id);
            m.sec_desc.encode(w);
            let sspi = w.len();
            w.u32(0).u32(0).u32(m.result);
            put_wstr(w, sspi, &m.sspi_provider);
            put_wstr(w, sspi + 4, &m.capi_provider);
        }
        Body::CreatePlayer(m) | Body::CreatePlayerVerify(m) => {
            w.u32(m.id_to)
                .u32(m.player_id)
                .u32(m.group_id)
                .u32(CREATE_OFFSET)
                .u32(m.password_offset);
            m.player.encode(w);
            w.u16(m.reserved1).u32(m.reserved2);
        }
        Body::CreateGroup(m) => {
            w.u32(m.id_to)
                .u32(m.player_id)
                .u32(m.group_id)
                .u32(CREATE_OFFSET)
                .u32(m.password_offset);
            m.group.encode(w);
        }
        Body::DeletePlayer(p)
        | Body::DeleteGroup(p)
        | Body::AddPlayerToGroup(p)
        | Body::DeletePlayerFromGroup(p) => pgi_encode(w, p),
        Body::PlayerDataChanged(m) | Body::GroupDataChanged(m) => {
            w.u32(m.id_to).u32(m.id).u32(m.data.len() as u32);
            let off = w.len() as u32 + 4;
            w.u32(off).bytes(&m.data);
        }
        Body::PlayerNameChanged(m) | Body::GroupNameChanged(m) => {
            w.u32(m.id_to).u32(m.id);
            let pos = w.len();
            w.u32(0).u32(0);
            put_wstr(w, pos, &m.short_name);
            put_wstr(w, pos + 4, &m.long_name);
        }
        Body::AddForwardRequest(m) => {
            w.u32(m.id_to)
                .u32(m.player_id)
                .u32(m.group_id)
                .u32(CREATE_OFFSET);
            let pos = w.len();
            w.u32(0);
            m.player.encode(w);
            put_wstr(w, pos, &m.password);
            w.u32(m.tick_count);
        }
        Body::Packet(m) | Body::Packet2Data(m) => {
            w.guid(&m.message)
                .u32(m.packet_index)
                .u32(m.data.len() as u32)
                .u32(m.offset);
            w.u32(m.total_packets).u32(m.message_size);
            let off = if form.packet_offset_zero {
                0
            } else {
                w.len() as u32 + 4
            };
            w.u32(off).bytes(&m.data);
        }
        Body::Ping(m) | Body::PingReply(m) => {
            w.u32(m.id_from).u32(m.tick_count);
        }
        Body::PlayerWrapper(b) => {
            w.bytes(b);
        }
        Body::SessionDescChanged(m) => {
            w.u32(m.id_to);
            let pos = w.len();
            w.u32(0).u32(0);
            m.desc.encode(w);
            put_wstr(w, pos, &m.name);
            put_wstr(w, pos + 4, &m.password);
        }
        Body::Challenge(m) | Body::Negotiate(m) | Body::ChallengeResponse(m) => {
            w.u32(m.id_from).u32(m.token.len() as u32);
            let off = w.len() as u32 + 4;
            w.u32(off).bytes(&m.token);
        }
        Body::AccessGranted(m) => {
            w.u32(m.public_key.len() as u32);
            let off = w.len() as u32 + 4;
            w.u32(off).bytes(&m.public_key);
        }
        Body::AuthError { error } | Body::AddForwardReply { error } => {
            w.u32(*error);
        }
        Body::Signed(m) => {
            w.u32(m.id_from);
            let data_off = w.len() as u32 + 16;
            w.u32(data_off)
                .u32(m.message.len() as u32)
                .u32(m.signature.len() as u32)
                .u32(m.flags);
            w.bytes(&m.message).bytes(&m.signature);
        }
        Body::Ask4Multicast(m) | Body::Ask4MulticastGuaranteed(m) | Body::MulticastDelivery(m) => {
            w.u32(m.group_to).u32(m.player_from);
            let off = w.len() as u32 + 4;
            w.u32(off).bytes(&m.message);
        }
        Body::AddShortcutToGroup(l) | Body::DeleteGroupFromGroup(l) => link_encode(w, l),
        Body::KeyExchange(m) => {
            let base = w.len() as u32 + 16;
            w.u32(m.session_key.len() as u32).u32(base);
            w.u32(m.public_key.len() as u32)
                .u32(base + m.session_key.len() as u32);
            w.bytes(&m.session_key).bytes(&m.public_key);
        }
        Body::KeyExchangeReply(m) => {
            let base = w.len() as u32 + 16;
            w.u32(m.session_key.len() as u32)
                .u32(base)
                .u32(m.public_key_size)
                .u32(m.public_key_offset);
            w.bytes(&m.session_key);
        }
        Body::Chat(m) => {
            w.u32(m.id_from).u32(m.id_to).u32(m.flags);
            let pos = w.len();
            w.u32(0);
            put_wstr(w, pos, &m.message);
        }
        Body::AddForward(m) => {
            w.u32(m.id_to)
                .u32(m.player_id)
                .u32(m.group_id)
                .u32(CREATE_OFFSET)
                .u32(m.password_offset);
            m.player.encode(w);
        }
        Body::AddForwardAck { id } => {
            w.u32(*id);
        }
        Body::Packet2Ack { message, packet_id } => {
            w.guid(message).u32(*packet_id);
        }
        Body::IAmNameServer(m) => {
            w.u32(m.id_to)
                .u32(m.id_host)
                .u32(m.flags)
                .u32(m.sp_data.len() as u32)
                .bytes(&m.sp_data);
        }
        Body::Voice(m) => {
            w.u32(m.id_from).u32(m.id_to).bytes(&m.data);
        }
    }
}

/// The seven fields of 2.2.28 / 2.2.53, the description, the name and the password; returns the position of the
/// PlayerOffset / PackedOffset field, which the caller patches.
fn enum_reply_header(
    w: &mut Writer,
    players: u32,
    groups: u32,
    shortcuts: u32,
    desc: &SessionDesc,
    name: &Option<WStr>,
    password: &Option<WStr>,
) -> usize {
    w.u32(players).u32(groups);
    let packed = w.len();
    w.u32(0).u32(shortcuts);
    let desc_off = w.len() as u32 + 12;
    w.u32(desc_off);
    let name_pos = w.len();
    w.u32(0).u32(0);
    desc.encode(w);
    put_wstr(w, name_pos, name);
    put_wstr(w, name_pos + 4, password);
    packed
}

struct EnumReplyFixed {
    players: u32,
    groups: u32,
    entries_offset: u32,
    shortcuts: u32,
    desc: SessionDesc,
    name: Option<WStr>,
    password: Option<WStr>,
}

fn enum_reply_fixed(b: &[u8], r: &mut Reader<'_>) -> DecodeResult<EnumReplyFixed> {
    let players = r.u32()?;
    let groups = r.u32()?;
    let entries_offset = r.u32()?;
    let shortcuts = r.u32()?;
    let desc_off = r.u32()?;
    let name_off = r.u32()?;
    let pw_off = r.u32()?;
    let desc = SessionDesc::decode(&mut Reader::at(b, desc_off as usize)?)?;
    Ok(EnumReplyFixed {
        players,
        groups,
        entries_offset,
        shortcuts,
        desc,
        name: wstr_at(b, name_off)?,
        password: wstr_at(b, pw_off)?,
    })
}

/// Entry counts above this are rejected before any allocation (the count fields are attacker-controlled).
const MAX_ENTRIES: u64 = 65_536;

fn decode_body(b: &[u8], r: &mut Reader<'_>, command: u16) -> DecodeResult<Body> {
    Ok(match command {
        cmd::ENUMSESSIONSREPLY => {
            let desc = SessionDesc::decode(r)?;
            let name_off = r.u32()?;
            Body::EnumSessionsReply(EnumSessionsReply {
                desc,
                name: wstr_at(b, name_off)?,
            })
        }
        cmd::ENUMSESSIONS => {
            let application = r.guid()?;
            let pw_off = r.u32()?;
            let flags = r.u32()?;
            Body::EnumSessions(EnumSessions {
                application,
                flags,
                password: wstr_at(b, pw_off)?,
            })
        }
        cmd::ENUMPLAYERSREPLY | cmd::SUPERENUMPLAYERSREPLY => {
            let f = enum_reply_fixed(b, r)?;
            let count = if command == cmd::ENUMPLAYERSREPLY {
                f.players as u64 + f.groups as u64
            } else {
                f.players as u64 + f.groups as u64 + f.shortcuts as u64
            };
            if count > MAX_ENTRIES {
                return Err(DecodeError::Invalid("entry count"));
            }
            let mut er = Reader::at(b, f.entries_offset as usize)?;
            if command == cmd::ENUMPLAYERSREPLY {
                let mut entries = Vec::new();
                for _ in 0..count {
                    entries.push(PackedPlayer::decode(&mut er)?);
                }
                Body::EnumPlayersReply(EnumPlayersReply {
                    player_count: f.players,
                    group_count: f.groups,
                    shortcut_count: f.shortcuts,
                    desc: f.desc,
                    name: f.name,
                    password: f.password,
                    entries,
                })
            } else {
                let mut entries = Vec::new();
                for _ in 0..count {
                    entries.push(SuperPackedPlayer::decode(&mut er)?);
                }
                Body::SuperEnumPlayersReply(SuperEnumPlayersReply {
                    player_count: f.players,
                    group_count: f.groups,
                    shortcut_count: f.shortcuts,
                    desc: f.desc,
                    name: f.name,
                    password: f.password,
                    entries,
                })
            }
        }
        cmd::ENUMPLAYER => Body::EnumPlayer,
        cmd::YOUAREDEAD => Body::YouAreDead,
        cmd::LOGONDENIED => Body::LogonDenied,
        cmd::REQUESTPLAYERID => Body::RequestPlayerId { flags: r.u32()? },
        cmd::REQUESTGROUPID => Body::RequestGroupId { flags: r.u32()? },
        cmd::REQUESTPLAYERREPLY => {
            let id = r.u32()?;
            let sec_desc = SecurityDesc::decode(r)?;
            let sspi = r.u32()?;
            let capi = r.u32()?;
            let result = r.u32()?;
            Body::RequestPlayerReply(RequestPlayerReply {
                id,
                sec_desc,
                result,
                sspi_provider: wstr_at(b, sspi)?,
                capi_provider: wstr_at(b, capi)?,
            })
        }
        cmd::CREATEPLAYER | cmd::CREATEPLAYERVERIFY => {
            let id_to = r.u32()?;
            let player_id = r.u32()?;
            let group_id = r.u32()?;
            if r.u32()? != CREATE_OFFSET {
                return Err(DecodeError::Invalid("create offset"));
            }
            let password_offset = r.u32()?;
            let player = PackedPlayer::decode(r)?;
            let reserved1 = r.u16()?;
            let reserved2 = r.u32()?;
            let m = CreatePlayer {
                id_to,
                player_id,
                group_id,
                password_offset,
                player,
                reserved1,
                reserved2,
            };
            if command == cmd::CREATEPLAYER {
                Body::CreatePlayer(m)
            } else {
                Body::CreatePlayerVerify(m)
            }
        }
        cmd::CREATEGROUP => {
            let id_to = r.u32()?;
            let player_id = r.u32()?;
            let group_id = r.u32()?;
            if r.u32()? != CREATE_OFFSET {
                return Err(DecodeError::Invalid("create offset"));
            }
            let password_offset = r.u32()?;
            let group = PackedPlayer::decode(r)?;
            Body::CreateGroup(CreateGroup {
                id_to,
                player_id,
                group_id,
                password_offset,
                group,
            })
        }
        cmd::DELETEPLAYER => Body::DeletePlayer(pgi_decode(r)?),
        cmd::DELETEGROUP => Body::DeleteGroup(pgi_decode(r)?),
        cmd::ADDPLAYERTOGROUP => Body::AddPlayerToGroup(pgi_decode(r)?),
        cmd::DELETEPLAYERFROMGROUP => Body::DeletePlayerFromGroup(pgi_decode(r)?),
        cmd::PLAYERDATACHANGED | cmd::GROUPDATACHANGED => {
            let id_to = r.u32()?;
            let id = r.u32()?;
            let size = r.u32()?;
            let off = r.u32()?;
            let m = DataChanged {
                id_to,
                id,
                data: bytes_at(b, off, size)?,
            };
            if command == cmd::PLAYERDATACHANGED {
                Body::PlayerDataChanged(m)
            } else {
                Body::GroupDataChanged(m)
            }
        }
        cmd::PLAYERNAMECHANGED | cmd::GROUPNAMECHANGED => {
            let id_to = r.u32()?;
            let id = r.u32()?;
            let s = r.u32()?;
            let l = r.u32()?;
            let m = NameChanged {
                id_to,
                id,
                short_name: wstr_at(b, s)?,
                long_name: wstr_at(b, l)?,
            };
            if command == cmd::PLAYERNAMECHANGED {
                Body::PlayerNameChanged(m)
            } else {
                Body::GroupNameChanged(m)
            }
        }
        cmd::ADDFORWARDREQUEST => {
            let id_to = r.u32()?;
            let player_id = r.u32()?;
            let group_id = r.u32()?;
            let create_off = r.u32()?;
            let pw_off = r.u32()?;
            let mut pr = Reader::at(b, create_off as usize)?;
            let player = PackedPlayer::decode(&mut pr)?;
            let (password, tick_pos) = if pw_off == 0 {
                (None, pr.pos())
            } else {
                let mut wr = Reader::at(b, pw_off as usize)?;
                let pw = wr.wstr()?;
                (Some(pw), wr.pos())
            };
            let tick_count = Reader::at(b, tick_pos)?.u32()?;
            Body::AddForwardRequest(AddForwardRequest {
                id_to,
                player_id,
                group_id,
                player,
                password,
                tick_count,
            })
        }
        cmd::PACKET | cmd::PACKET2_DATA => {
            let message = r.guid()?;
            let packet_index = r.u32()?;
            let size = r.u32()?;
            let offset = r.u32()?;
            let total_packets = r.u32()?;
            let message_size = r.u32()?;
            let data_off = r.u32()?;
            // A PackedOffset of zero cannot point at the data (offset 0 is the Signature): the data follows the
            // fixed fields, as Microsoft's single-part wrapper sends it (profile `dplay profile` §4.1 point 7).
            let data_off = if data_off == 0 {
                r.pos() as u32
            } else {
                data_off
            };
            let m = Packet {
                message,
                packet_index,
                offset,
                total_packets,
                message_size,
                data: bytes_at(b, data_off, size)?,
            };
            if command == cmd::PACKET {
                Body::Packet(m)
            } else {
                Body::Packet2Data(m)
            }
        }
        cmd::PING => Body::Ping(Ping {
            id_from: r.u32()?,
            tick_count: r.u32()?,
        }),
        cmd::PINGREPLY => Body::PingReply(Ping {
            id_from: r.u32()?,
            tick_count: r.u32()?,
        }),
        cmd::PLAYERWRAPPER => Body::PlayerWrapper(r.rest().to_vec()),
        cmd::SESSIONDESCCHANGED => {
            let id_to = r.u32()?;
            let name_off = r.u32()?;
            let pw_off = r.u32()?;
            let desc = SessionDesc::decode(r)?;
            Body::SessionDescChanged(SessionDescChanged {
                id_to,
                desc,
                name: wstr_at(b, name_off)?,
                password: wstr_at(b, pw_off)?,
            })
        }
        cmd::CHALLENGE | cmd::NEGOTIATE | cmd::CHALLENGERESPONSE => {
            let id_from = r.u32()?;
            let size = r.u32()?;
            let off = r.u32()?;
            let m = SecurityToken {
                id_from,
                token: bytes_at(b, off, size)?,
            };
            match command {
                cmd::CHALLENGE => Body::Challenge(m),
                cmd::NEGOTIATE => Body::Negotiate(m),
                _ => Body::ChallengeResponse(m),
            }
        }
        cmd::ACCESSGRANTED => {
            let size = r.u32()?;
            let off = r.u32()?;
            Body::AccessGranted(AccessGranted {
                public_key: bytes_at(b, off, size)?,
            })
        }
        cmd::AUTHERROR => Body::AuthError { error: r.u32()? },
        cmd::ADDFORWARDREPLY => Body::AddForwardReply { error: r.u32()? },
        cmd::SIGNED => {
            let id_from = r.u32()?;
            let data_off = r.u32()?;
            let data_size = r.u32()?;
            let sig_size = r.u32()?;
            let flags = r.u32()?;
            let message = bytes_at(b, data_off, data_size)?;
            let sig_off = data_off
                .checked_add(data_size)
                .ok_or(DecodeError::Truncated)?;
            Body::Signed(Signed {
                id_from,
                flags,
                message,
                signature: bytes_at(b, sig_off, sig_size)?,
            })
        }
        cmd::ASK4MULTICAST | cmd::ASK4MULTICASTGUARANTEED | cmd::MULTICASTDELIVERY => {
            let group_to = r.u32()?;
            let player_from = r.u32()?;
            let off = r.u32()? as usize;
            if off > b.len() {
                return Err(DecodeError::Truncated);
            }
            let m = Multicast {
                group_to,
                player_from,
                message: b[off..].to_vec(),
            };
            match command {
                cmd::ASK4MULTICAST => Body::Ask4Multicast(m),
                cmd::ASK4MULTICASTGUARANTEED => Body::Ask4MulticastGuaranteed(m),
                _ => Body::MulticastDelivery(m),
            }
        }
        cmd::ADDSHORTCUTTOGROUP => Body::AddShortcutToGroup(link_decode(r)?),
        cmd::DELETEGROUPFROMGROUP => Body::DeleteGroupFromGroup(link_decode(r)?),
        cmd::KEYEXCHANGE => {
            let sk_size = r.u32()?;
            let sk_off = r.u32()?;
            let pk_size = r.u32()?;
            let pk_off = r.u32()?;
            Body::KeyExchange(KeyExchange {
                session_key: bytes_at(b, sk_off, sk_size)?,
                public_key: bytes_at(b, pk_off, pk_size)?,
            })
        }
        cmd::KEYEXCHANGEREPLY => {
            let sk_size = r.u32()?;
            let sk_off = r.u32()?;
            let public_key_size = r.u32()?;
            let public_key_offset = r.u32()?;
            Body::KeyExchangeReply(KeyExchangeReply {
                session_key: bytes_at(b, sk_off, sk_size)?,
                public_key_size,
                public_key_offset,
            })
        }
        cmd::CHAT => {
            let id_from = r.u32()?;
            let id_to = r.u32()?;
            let flags = r.u32()?;
            let off = r.u32()?;
            Body::Chat(Chat {
                id_from,
                id_to,
                flags,
                message: wstr_at(b, off)?,
            })
        }
        cmd::ADDFORWARD => {
            let id_to = r.u32()?;
            let player_id = r.u32()?;
            let group_id = r.u32()?;
            if r.u32()? != CREATE_OFFSET {
                return Err(DecodeError::Invalid("create offset"));
            }
            let password_offset = r.u32()?;
            let player = PackedPlayer::decode(r)?;
            Body::AddForward(AddForward {
                id_to,
                player_id,
                group_id,
                password_offset,
                player,
            })
        }
        cmd::ADDFORWARDACK => Body::AddForwardAck { id: r.u32()? },
        cmd::PACKET2_ACK => Body::Packet2Ack {
            message: r.guid()?,
            packet_id: r.u32()?,
        },
        cmd::IAMNAMESERVER => {
            let id_to = r.u32()?;
            let id_host = r.u32()?;
            let flags = r.u32()?;
            let size = r.u32()? as usize;
            Body::IAmNameServer(IAmNameServer {
                id_to,
                id_host,
                flags,
                sp_data: r.bytes(size)?.to_vec(),
            })
        }
        cmd::VOICE => {
            let id_from = r.u32()?;
            let id_to = r.u32()?;
            Body::Voice(Voice {
                id_from,
                id_to,
                data: r.rest().to_vec(),
            })
        }
        other => return Err(DecodeError::UnknownCommand(other)),
    })
}

/// Length of a session description plus its optional strings (used by callers that size replies).
pub fn desc_and_strings_len(name: &Option<WStr>, password: &Option<WStr>) -> usize {
    SESSION_DESC_LEN + opt_wire_len(name) + opt_wire_len(password)
}
