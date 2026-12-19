//! The structures that messages embed: `DPLAYI_PACKEDPLAYER` (2.2.2), `DPLAYI_SUPERPACKEDPLAYER` (2.2.3),
//! `DPSECURITYDESC` (2.2.4) and `DPSESSIONDESC2` (2.2.5) of [MC-DPL4CS], and the flag values of those sections.

use crate::wire::{
    DecodeError, DecodeResult, Guid, Reader, SockAddrIn, WStr, Writer, opt_wire_len,
};
use std::net::{Ipv4Addr, SocketAddrV4};

/// Player flags ([MC-DPL4CS] 2.2.2 / 2.2.3 Flags; bit n of the diagrams is the value `1 << n`).
pub mod player_flags {
    /// SP: the system player.
    pub const SYSTEM_PLAYER: u32 = 0x1;
    /// NS: the name server (host); combined with SP.
    pub const NAME_SERVER: u32 = 0x2;
    /// PG: a member of a group (set for system players).
    pub const IN_GROUP: u32 = 0x4;
    /// PL: the player lives on the machine that sends the message.
    pub const LOCAL: u32 = 0x8;
}

/// Game session flags ([MC-DPL4CS] 1.3 and 2.2.5 Flags).
pub mod session_flags {
    pub const NEW_PLAYERS_DISABLED: u32 = 0x0000_0001;
    pub const MIGRATE_HOST: u32 = 0x0000_0004;
    pub const NO_MESSAGE_ID: u32 = 0x0000_0008;
    pub const NO_PLAYER_MGMT: u32 = 0x0000_0010;
    pub const JOIN_DISABLED: u32 = 0x0000_0020;
    pub const KEEP_ALIVE: u32 = 0x0000_0040;
    pub const NO_DATA_MESSAGES: u32 = 0x0000_0080;
    pub const SECURE_SERVER: u32 = 0x0000_0100;
    pub const PRIVATE: u32 = 0x0000_0200;
    pub const PASSWORD_REQUIRED: u32 = 0x0000_0400;
    pub const MULTICAST_SERVER: u32 = 0x0000_0800;
    pub const CLIENT_SERVER: u32 = 0x0000_1000;
    pub const RELIABLE_PROTOCOL: u32 = 0x0000_2000;
    pub const NO_PRESERVE_ORDER: u32 = 0x0000_4000;
    pub const OPTIMIZE_LATENCY: u32 = 0x0000_8000;
    pub const ALLOW_VOICE: u32 = 0x0001_0000;
    pub const NO_SESSION_DESC_MESSAGES: u32 = 0x0002_0000;
}

/// Enumeration flags of `DPSP_MSG_ENUMSESSIONS` ([MC-DPL4CS] 2.2.29).
pub mod enum_flags {
    /// AV: sessions that can be joined.
    pub const AVAILABLE: u32 = 0x01;
    /// AL: all sessions, even those that cannot be joined.
    pub const ALL: u32 = 0x02;
    /// PR: also sessions protected by a password.
    pub const PASSWORD_REQUIRED: u32 = 0x40;
}

/// Flags of `DPSP_MSG_REQUESTPLAYERID` (2.2.49) and `DPSP_MSG_REQUESTGROUPID` (2.2.48).
pub mod request_flags {
    /// SP: the requested player is a system player (a join).
    pub const SYSTEM_PLAYER: u32 = 0x1;
    /// PL / GL: the player or group lives on the machine that sends the request.
    pub const LOCAL: u32 = 0x8;
}

/// The protocol dialects of [MC-DPL4CS] 2.2.3 (VersionOrSystemPlayerID).
pub mod dialect {
    pub const DX6: u16 = 9;
    pub const DX61: u16 = 10;
    pub const DX61A: u16 = 11;
    pub const DX71: u16 = 12;
    pub const DX8: u16 = 13;
    pub const DX9: u16 = 14;
}

/// Size of `DPSESSIONDESC2` on the wire.
pub const SESSION_DESC_LEN: usize = 80;
/// Size of `DPSECURITYDESC` on the wire (2.2.50 SecDesc).
pub const SECURITY_DESC_LEN: usize = 24;
/// `FixedSize` of `DPLAYI_PACKEDPLAYER` (2.2.2: the value 48).
pub const PACKED_PLAYER_FIXED: usize = 48;
/// `Size` of `DPLAYI_SUPERPACKEDPLAYER` (2.2.3: the value 0x00000010).
pub const SUPER_PACKED_FIXED: u32 = 16;

/// `DPSESSIONDESC2` ([MC-DPL4CS] 2.2.5). Every field is kept as received so that a decoded description encodes to
/// the same 80 bytes; `session_name_ptr` and `password_ptr` are the placeholder fields that receivers ignore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionDesc {
    pub size: u32,
    pub flags: u32,
    pub instance: Guid,
    pub application: Guid,
    pub max_players: u32,
    pub current_players: u32,
    pub session_name_ptr: u32,
    pub password_ptr: u32,
    pub reserved1: u32,
    pub reserved2: u32,
    pub user: [u32; 4],
}

impl SessionDesc {
    pub fn new(
        flags: u32,
        instance: Guid,
        application: Guid,
        max_players: u32,
        reserved1: u32,
    ) -> Self {
        SessionDesc {
            size: SESSION_DESC_LEN as u32,
            flags,
            instance,
            application,
            max_players,
            current_players: 0,
            session_name_ptr: 0,
            password_ptr: 0,
            reserved1,
            reserved2: 0,
            user: [0; 4],
        }
    }

    pub fn encode(&self, w: &mut Writer) {
        w.u32(self.size)
            .u32(self.flags)
            .guid(&self.instance)
            .guid(&self.application);
        w.u32(self.max_players)
            .u32(self.current_players)
            .u32(self.session_name_ptr)
            .u32(self.password_ptr);
        w.u32(self.reserved1).u32(self.reserved2).u32s(&self.user);
    }

    pub fn decode(r: &mut Reader<'_>) -> DecodeResult<Self> {
        Ok(SessionDesc {
            size: r.u32()?,
            flags: r.u32()?,
            instance: r.guid()?,
            application: r.guid()?,
            max_players: r.u32()?,
            current_players: r.u32()?,
            session_name_ptr: r.u32()?,
            password_ptr: r.u32()?,
            reserved1: r.u32()?,
            reserved2: r.u32()?,
            user: [r.u32()?, r.u32()?, r.u32()?, r.u32()?],
        })
    }

    pub fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
}

/// `DPSECURITYDESC` ([MC-DPL4CS] 2.2.4).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SecurityDesc {
    pub size: u32,
    pub flags: u32,
    pub sspi_provider: u32,
    pub capi_provider: u32,
    pub capi_provider_type: u32,
    pub encryption_algorithm: u32,
}

impl SecurityDesc {
    pub fn encode(&self, w: &mut Writer) {
        w.u32(self.size)
            .u32(self.flags)
            .u32(self.sspi_provider)
            .u32(self.capi_provider);
        w.u32(self.capi_provider_type)
            .u32(self.encryption_algorithm);
    }

    pub fn decode(r: &mut Reader<'_>) -> DecodeResult<Self> {
        Ok(SecurityDesc {
            size: r.u32()?,
            flags: r.u32()?,
            sspi_provider: r.u32()?,
            capi_provider: r.u32()?,
            capi_provider_type: r.u32()?,
            encryption_algorithm: r.u32()?,
        })
    }
}

/// The service-provider data of the TCP/IP service provider (2.2.2 / 2.2.3 ServiceProviderData, 2.2.33 SPData):
/// the stream (TCP) and datagram (UDP) addresses of a player, 32 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpAddresses {
    pub stream: SockAddrIn,
    pub datagram: SockAddrIn,
}

impl SpAddresses {
    pub const LEN: usize = 32;

    /// Addresses of the sending machine: 0.0.0.0 with the local ports (the PL rule of 2.2.2).
    pub fn local(stream_port: u16, datagram_port: u16) -> Self {
        SpAddresses {
            stream: SockAddrIn::new(Ipv4Addr::UNSPECIFIED, stream_port),
            datagram: SockAddrIn::new(Ipv4Addr::UNSPECIFIED, datagram_port),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.sockaddr(&self.stream).sockaddr(&self.datagram);
        w.into_vec()
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < Self::LEN {
            return None;
        }
        let mut r = Reader::new(b);
        Some(SpAddresses {
            stream: r.sockaddr().ok()?,
            datagram: r.sockaddr().ok()?,
        })
    }

    /// The two addresses of the machine that sent the carrying message, as the receiver uses them:
    /// the address is always the one the message came from, whatever the data
    /// holds (so a peer cannot aim this machine's traffic at a third machine); only the ports are taken from the data.
    pub fn resolve(&self, source: Ipv4Addr) -> (SocketAddrV4, SocketAddrV4) {
        (
            SocketAddrV4::new(source, self.stream.port),
            SocketAddrV4::new(source, self.datagram.port),
        )
    }

    /// The two addresses of a third machine the name server describes (its add-forward or name table with three or
    /// more machines, `dplay profile` §4.1 point 10, Q2213 open, Q3044): 0.0.0.0 replaced by the address the
    /// message came from, any other address as given.
    pub fn resolve_third(&self, source: Ipv4Addr) -> (SocketAddrV4, SocketAddrV4) {
        let fix = |a: &SockAddrIn| {
            let ip = if a.addr.is_unspecified() {
                source
            } else {
                a.addr
            };
            SocketAddrV4::new(ip, a.port)
        };
        (fix(&self.stream), fix(&self.datagram))
    }

    pub fn known(stream: SocketAddrV4, datagram: SocketAddrV4) -> Self {
        SpAddresses {
            stream: SockAddrIn::from_socket(stream),
            datagram: SockAddrIn::from_socket(datagram),
        }
    }
}

/// `DPLAYI_PACKEDPLAYER` ([MC-DPL4CS] 2.2.2). `Size`, the four length fields, `NumberOfPlayers` and `FixedSize` are
/// derived from the contents when encoding (README choices C5, C6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedPlayer {
    pub flags: u32,
    pub player_id: u32,
    pub system_player_id: u32,
    pub player_version: u32,
    pub parent_id: u32,
    pub short_name: Option<WStr>,
    pub long_name: Option<WStr>,
    pub sp_data: Vec<u8>,
    pub player_data: Vec<u8>,
    pub player_ids: Vec<u32>,
}

impl PackedPlayer {
    /// The `Size` field: the fixed part plus the four variable lengths (the PlayerIDs array is not counted).
    pub fn size_field(&self) -> u32 {
        (PACKED_PLAYER_FIXED
            + opt_wire_len(&self.short_name)
            + opt_wire_len(&self.long_name)
            + self.sp_data.len()
            + self.player_data.len()) as u32
    }

    pub fn wire_len(&self) -> usize {
        self.size_field() as usize + 4 * self.player_ids.len()
    }

    pub fn encode(&self, w: &mut Writer) {
        w.u32(self.size_field()).u32(self.flags).u32(self.player_id);
        w.u32(opt_wire_len(&self.short_name) as u32)
            .u32(opt_wire_len(&self.long_name) as u32);
        w.u32(self.sp_data.len() as u32)
            .u32(self.player_data.len() as u32);
        w.u32(self.player_ids.len() as u32)
            .u32(self.system_player_id)
            .u32(PACKED_PLAYER_FIXED as u32);
        w.u32(self.player_version).u32(self.parent_id);
        if let Some(s) = &self.short_name {
            w.wstr(s);
        }
        if let Some(s) = &self.long_name {
            w.wstr(s);
        }
        w.bytes(&self.sp_data)
            .bytes(&self.player_data)
            .u32s(&self.player_ids);
    }

    pub fn decode(r: &mut Reader<'_>) -> DecodeResult<Self> {
        let _size = r.u32()?;
        let flags = r.u32()?;
        let player_id = r.u32()?;
        let short_len = r.u32()? as usize;
        let long_len = r.u32()? as usize;
        let sp_len = r.u32()? as usize;
        let data_len = r.u32()? as usize;
        let count = r.u32()? as usize;
        let system_player_id = r.u32()?;
        if r.u32()? as usize != PACKED_PLAYER_FIXED {
            return Err(DecodeError::Invalid("packed player fixed size"));
        }
        let player_version = r.u32()?;
        let parent_id = r.u32()?;
        let short_name = sized_wstr(r, short_len)?;
        let long_name = sized_wstr(r, long_len)?;
        let sp_data = r.bytes(sp_len)?.to_vec();
        let player_data = r.bytes(data_len)?.to_vec();
        let player_ids = r.u32s(count)?;
        Ok(PackedPlayer {
            flags,
            player_id,
            system_player_id,
            player_version,
            parent_id,
            short_name,
            long_name,
            sp_data,
            player_data,
            player_ids,
        })
    }
}

/// A name given by its length in octets, terminator included (README choice C6).
fn sized_wstr(r: &mut Reader<'_>, len: usize) -> DecodeResult<Option<WStr>> {
    if len == 0 {
        return Ok(None);
    }
    if !len.is_multiple_of(2) {
        return Err(DecodeError::Invalid("name length"));
    }
    let b = r.bytes(len)?;
    let units: Vec<u16> = b
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    match units.iter().position(|u| *u == 0) {
        Some(p) if p == units.len() - 1 => Ok(Some(WStr(units[..p].to_vec()))),
        _ => Err(DecodeError::Invalid("name terminator")),
    }
}

/// Width code of the optional length and count fields of `DPLAYI_SUPERPACKEDPLAYER` (SL, PD, PC and SC bits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Width {
    One = 1,
    Two = 2,
    Four = 3,
}

impl Width {
    pub fn code(self) -> u32 {
        self as u32
    }

    fn from_code(c: u32) -> Option<Self> {
        match c {
            1 => Some(Width::One),
            2 => Some(Width::Two),
            3 => Some(Width::Four),
            _ => None,
        }
    }

    /// The narrowest width that holds `v`.
    pub fn fit(v: usize) -> Self {
        if v <= 0xFF {
            Width::One
        } else if v <= 0xFFFF {
            Width::Two
        } else {
            Width::Four
        }
    }

    fn write(self, w: &mut Writer, v: usize) {
        match self.max(Width::fit(v)) {
            Width::One => {
                w.u8(v as u8);
            }
            Width::Two => {
                w.u16(v as u16);
            }
            Width::Four => {
                w.u32(v as u32);
            }
        }
    }

    fn read(self, r: &mut Reader<'_>) -> DecodeResult<usize> {
        Ok(match self {
            Width::One => r.u8()? as usize,
            Width::Two => r.u16()? as usize,
            Width::Four => r.u32()? as usize,
        })
    }
}

/// `PlayerInfoMask` bits of 2.2.3.
pub mod info_mask {
    pub const SHORT_NAME: u32 = 0x001;
    pub const LONG_NAME: u32 = 0x002;
    pub const SP_LEN_SHIFT: u32 = 2;
    pub const DATA_LEN_SHIFT: u32 = 4;
    pub const COUNT_SHIFT: u32 = 6;
    pub const PARENT: u32 = 0x100;
    pub const SHORTCUT_SHIFT: u32 = 9;
    /// Bits 0..=10 carry meaning; the X bits above are kept as received.
    pub const KNOWN: u32 = 0x7FF;
}

/// `DPLAYI_SUPERPACKEDPLAYER` ([MC-DPL4CS] 2.2.3). Each optional field keeps the width it was received with, so a
/// decoded entry encodes to the same bytes; `mask_extra` holds the X bits of `PlayerInfoMask`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuperPackedPlayer {
    pub flags: u32,
    pub id: u32,
    pub version_or_system: u32,
    pub short_name: Option<WStr>,
    pub long_name: Option<WStr>,
    pub player_data: Option<(Width, Vec<u8>)>,
    pub sp_data: Option<(Width, Vec<u8>)>,
    pub player_ids: Option<(Width, Vec<u32>)>,
    pub parent_id: Option<u32>,
    pub shortcut_ids: Option<(Width, Vec<u32>)>,
    pub mask_extra: u32,
}

impl SuperPackedPlayer {
    pub fn mask(&self) -> u32 {
        let mut m = self.mask_extra & !info_mask::KNOWN;
        if self.short_name.is_some() {
            m |= info_mask::SHORT_NAME;
        }
        if self.long_name.is_some() {
            m |= info_mask::LONG_NAME;
        }
        let width = |w: Width, len: usize| w.max(Width::fit(len)).code();
        if let Some((w, d)) = &self.sp_data {
            m |= width(*w, d.len()) << info_mask::SP_LEN_SHIFT;
        }
        if let Some((w, d)) = &self.player_data {
            m |= width(*w, d.len()) << info_mask::DATA_LEN_SHIFT;
        }
        if let Some((w, d)) = &self.player_ids {
            m |= width(*w, d.len()) << info_mask::COUNT_SHIFT;
        }
        if self.parent_id.is_some() {
            m |= info_mask::PARENT;
        }
        if let Some((w, d)) = &self.shortcut_ids {
            m |= width(*w, d.len()) << info_mask::SHORTCUT_SHIFT;
        }
        m
    }

    pub fn encode(&self, w: &mut Writer) {
        w.u32(SUPER_PACKED_FIXED)
            .u32(self.flags)
            .u32(self.id)
            .u32(self.mask())
            .u32(self.version_or_system);
        if let Some(s) = &self.short_name {
            w.wstr(s);
        }
        if let Some(s) = &self.long_name {
            w.wstr(s);
        }
        if let Some((width, d)) = &self.player_data {
            width.write(w, d.len());
            w.bytes(d);
        }
        if let Some((width, d)) = &self.sp_data {
            width.write(w, d.len());
            w.bytes(d);
        }
        if let Some((width, ids)) = &self.player_ids {
            width.write(w, ids.len());
            w.u32s(ids);
        }
        if let Some(p) = self.parent_id {
            w.u32(p);
        }
        if let Some((width, ids)) = &self.shortcut_ids {
            width.write(w, ids.len());
            w.u32s(ids);
        }
    }

    pub fn decode(r: &mut Reader<'_>) -> DecodeResult<Self> {
        if r.u32()? != SUPER_PACKED_FIXED {
            return Err(DecodeError::Invalid("super packed player size"));
        }
        let flags = r.u32()?;
        let id = r.u32()?;
        let mask = r.u32()?;
        let version_or_system = r.u32()?;
        let field = |shift: u32| Width::from_code((mask >> shift) & 3);
        let short_name = if mask & info_mask::SHORT_NAME != 0 {
            Some(r.wstr()?)
        } else {
            None
        };
        let long_name = if mask & info_mask::LONG_NAME != 0 {
            Some(r.wstr()?)
        } else {
            None
        };
        let player_data = match field(info_mask::DATA_LEN_SHIFT) {
            Some(w) => {
                let n = w.read(r)?;
                Some((w, r.bytes(n)?.to_vec()))
            }
            None => None,
        };
        let sp_data = match field(info_mask::SP_LEN_SHIFT) {
            Some(w) => {
                let n = w.read(r)?;
                Some((w, r.bytes(n)?.to_vec()))
            }
            None => None,
        };
        let player_ids = match field(info_mask::COUNT_SHIFT) {
            Some(w) => {
                let n = w.read(r)?;
                Some((w, r.u32s(n)?))
            }
            None => None,
        };
        let parent_id = if mask & info_mask::PARENT != 0 {
            Some(r.u32()?)
        } else {
            None
        };
        let shortcut_ids = match field(info_mask::SHORTCUT_SHIFT) {
            Some(w) => {
                let n = w.read(r)?;
                Some((w, r.u32s(n)?))
            }
            None => None,
        };
        Ok(SuperPackedPlayer {
            flags,
            id,
            version_or_system,
            short_name,
            long_name,
            player_data,
            sp_data,
            player_ids,
            parent_id,
            shortcut_ids,
            mask_extra: mask & !info_mask::KNOWN,
        })
    }
}
