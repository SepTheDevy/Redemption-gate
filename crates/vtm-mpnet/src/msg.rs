//! Message bodies of a forming game: the session's own types (`session` part 1: `0x3b`, `0x3c`, `0x33`,
//! `0x4f`, `0x07`, `0x08`, `0x0a`, `0x40`), the acceptance burst's records (`messages rpg`: `0x32`,
//! `0x34`, `0x35`, `0x38`; `messages seq` §4.3: `0x46`) and the two effect messages the burst starts with
//! (`0x19`, `0x1a`, laid out after the vectors `0x19_rpg.tsv`, `0x1a_rpg.tsv`: their spec
//! `messages thing` is not in this repository, Q2660).
//!
//! Every decoder ignores a body shorter than its layout (returns `None`) and the bytes after it.

use crate::packet::Msg;
use crate::text;

/// Message types.
pub mod ty {
    pub const CHAT_LINE: u8 = 0x07;
    pub const CHAT: u8 = 0x08;
    pub const SLOT_GONE: u8 = 0x0a;
    pub const EFFECT_START: u8 = 0x19;
    pub const EFFECT_END: u8 = 0x1a;
    pub const PLAYER_RECORD: u8 = 0x32;
    pub const ROSTER: u8 = 0x33;
    pub const CARRIED_ITEM: u8 = 0x34;
    pub const PLAYER_ITEM: u8 = 0x35;
    pub const DISCIPLINES: u8 = 0x38;
    pub const JOIN_REQUEST: u8 = 0x3b;
    pub const JOIN_REPLY: u8 = 0x3c;
    pub const START: u8 = 0x40;
    pub const QUEST_LIST: u8 = 0x46;
    pub const SLOT_NAME: u8 = 0x4f;
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_bits(u32_at(b, o))
}

/// The stat numbers of the join request's 19 base values, in wire order.
pub const STAT_ORDER: [u8; 19] = [
    13, 16, 6, 15, 11, 1, 10, 8, 14, 9, 7, 4, 18, 17, 12, 3, 2, 0, 5,
];

/// Join request `0x3b` (client → host, 233 bytes, `session` §3).
#[derive(Debug, Clone, PartialEq)]
pub struct JoinRequest {
    pub template: Vec<u8>,
    pub name: Vec<u8>,
    pub clan: Vec<u8>,
    pub chronicle: Vec<u8>,
    pub flags: u32,
    pub flags2: u32,
    /// The 19 base stat values in the wire order [`STAT_ORDER`].
    pub stats: [f32; 19],
    pub max_health: f32,
    pub health: f32,
    pub money: u32,
    pub experience: u32,
    pub total_experience: u32,
    pub actor_type: u8,
}

impl JoinRequest {
    pub const LEN: usize = 233;

    /// The base value of stat number `stat` (0 … 18).
    pub fn stat(&self, stat: u8) -> Option<f32> {
        STAT_ORDER
            .iter()
            .position(|s| *s == stat)
            .map(|i| self.stats[i])
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(Self::LEN);
        text::put(&mut v, &self.template);
        text::put(&mut v, &self.name);
        text::put(&mut v, &self.clan);
        text::put(&mut v, &self.chronicle);
        v.extend_from_slice(&self.flags.to_le_bytes());
        v.extend_from_slice(&self.flags2.to_le_bytes());
        for s in self.stats {
            v.extend_from_slice(&s.to_le_bytes());
        }
        v.extend_from_slice(&self.max_health.to_le_bytes());
        v.extend_from_slice(&self.health.to_le_bytes());
        v.extend_from_slice(&self.money.to_le_bytes());
        v.extend_from_slice(&self.experience.to_le_bytes());
        v.extend_from_slice(&self.total_experience.to_le_bytes());
        v.push(self.actor_type);
        v
    }

    /// `None` for a body shorter than 233 bytes (the host refuses it with code 8, §11).
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < Self::LEN {
            return None;
        }
        let mut stats = [0f32; 19];
        for (i, s) in stats.iter_mut().enumerate() {
            *s = f32_at(b, 136 + 4 * i);
        }
        Some(JoinRequest {
            template: text::take(&b[0..32]),
            name: text::take(&b[32..64]),
            clan: text::take(&b[64..96]),
            chronicle: text::take(&b[96..128]),
            flags: u32_at(b, 128),
            flags2: u32_at(b, 132),
            stats,
            max_health: f32_at(b, 212),
            health: f32_at(b, 216),
            money: u32_at(b, 220),
            experience: u32_at(b, 224),
            total_experience: u32_at(b, 228),
            actor_type: b[232],
        })
    }

    pub fn msg(&self) -> Msg {
        Msg::new(ty::JOIN_REQUEST, self.encode())
    }
}

/// Refusal codes of the join reply.
pub mod code {
    pub const JOINED: u8 = 0;
    pub const FULL: u8 = 1;
    pub const BANNED: u8 = 2;
    pub const REJECTED: u8 = 3;
    pub const CLOSED: u8 = 6;
    pub const DUPLICATE: u8 = 7;
    pub const BAD_DATA: u8 = 8;
    pub const BAD_TEMPLATE: u8 = 9;
}

/// Join reply `0x3c`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinReply {
    /// Code 0 with the new slot and the thing id of the joiner's new player.
    Accepted { slot: u8, thing: u32 },
    /// Any other code (one byte).
    Refused(u8),
}

impl JoinReply {
    pub fn encode(&self) -> Vec<u8> {
        match *self {
            JoinReply::Accepted { slot, thing } => {
                let mut v = vec![0, slot];
                v.extend_from_slice(&thing.to_le_bytes());
                v
            }
            JoinReply::Refused(c) => vec![c],
        }
    }

    /// An acceptance shorter than 6 bytes is ignored.
    pub fn decode(b: &[u8]) -> Option<Self> {
        match *b.first()? {
            0 if b.len() >= 6 => Some(JoinReply::Accepted {
                slot: b[1],
                thing: u32_at(b, 2),
            }),
            0 => None,
            c => Some(JoinReply::Refused(c)),
        }
    }

    pub fn msg(&self) -> Msg {
        Msg::new(ty::JOIN_REPLY, self.encode())
    }
}

/// One slot of a roster.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RosterSlot {
    /// 0 empty, 1 a client, 2 the host.
    pub role: u8,
    /// 0 free, 2 joined, 4 in the world, 5 entering.
    pub state: u8,
    /// Sent only when the state is not 0 (0 in every forming game, Q2244).
    pub value: u32,
}

/// Roster `0x33`: the game phase and the eight slots; 17 + 4n bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Roster {
    pub phase: u8,
    pub slots: [RosterSlot; 8],
}

impl Roster {
    pub fn encode(&self) -> Vec<u8> {
        let mut v = vec![self.phase];
        for s in &self.slots {
            v.push(s.role);
            v.push(s.state);
            if s.state != 0 {
                v.extend_from_slice(&s.value.to_le_bytes());
            }
        }
        v
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = Roster {
            phase: *b.first()?,
            ..Default::default()
        };
        let mut i = 1;
        for s in &mut r.slots {
            if i + 2 > b.len() {
                return None;
            }
            s.role = b[i];
            s.state = b[i + 1];
            i += 2;
            if s.state != 0 {
                if i + 4 > b.len() {
                    return None;
                }
                s.value = u32_at(b, i);
                i += 4;
            }
        }
        Some(r)
    }

    pub fn msg(&self) -> Msg {
        Msg::new(ty::ROSTER, self.encode())
    }
}

/// Slot name `0x4f`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotName {
    pub slot: u8,
    pub name: Vec<u8>,
}

impl SlotName {
    pub fn encode(&self) -> Vec<u8> {
        let mut v = vec![self.slot];
        text::put(&mut v, &self.name);
        v
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < 33 {
            return None;
        }
        Some(SlotName {
            slot: b[0],
            name: text::take(&b[1..33]),
        })
    }

    pub fn msg(&self) -> Msg {
        Msg::new(ty::SLOT_NAME, self.encode())
    }
}

/// The most a chat line's L may be.
pub const CHAT_MAX_L: usize = 120;

/// The text a receiver takes from a chat run of `len` (L) and `data`: L taken as at most 120, byte L − 1 the end,
/// the first zero byte the end too.
fn chat_text(len: u8, data: &[u8]) -> Vec<u8> {
    let l = usize::from(len).min(CHAT_MAX_L);
    data.iter()
        .take(l.saturating_sub(1))
        .take_while(|b| **b != 0)
        .copied()
        .collect()
}

/// The (L, bytes) a sender writes for a text: L = length + 1 with the zero byte; a text of
/// 120 bytes or more: its first 120 bytes, no zero byte.
fn chat_run(text: &[u8]) -> (u8, Vec<u8>) {
    let t: Vec<u8> = text.iter().take_while(|b| **b != 0).copied().collect();
    if t.len() >= CHAT_MAX_L {
        (CHAT_MAX_L as u8, t[..CHAT_MAX_L].to_vec())
    } else {
        let mut d = t;
        d.push(0);
        (d.len() as u8, d)
    }
}

/// Chat line `0x07`. `len` and `data` are kept as on the wire (re-encoding is exact); the
/// receiver's text is [`ChatLine::text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatLine {
    pub thing: u32,
    pub len: u8,
    pub data: Vec<u8>,
}

impl ChatLine {
    /// A line to send.
    pub fn new(thing: u32, text: &[u8]) -> Self {
        let (len, data) = chat_run(text);
        ChatLine { thing, len, data }
    }

    pub fn text(&self) -> Vec<u8> {
        chat_text(self.len, &self.data)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut v = self.thing.to_le_bytes().to_vec();
        v.push(self.len);
        v.extend_from_slice(&self.data);
        v
    }

    /// `None` for a body under 5 bytes and for L = 0 (engine rule, §11).
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < 5 || b[4] == 0 {
            return None;
        }
        let end = (5 + usize::from(b[4])).min(b.len());
        Some(ChatLine {
            thing: u32_at(b, 0),
            len: b[4],
            data: b[5..end].to_vec(),
        })
    }

    pub fn msg(&self) -> Msg {
        Msg::new(ty::CHAT_LINE, self.encode())
    }
}

/// The chat kind of a forming game.
pub const KIND_FORMING: u8 = 8;

/// Chat delivery `0x08`, kept as on the wire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chat {
    pub kind: u8,
    pub len: u8,
    pub speaker: u32,
    pub data: Vec<u8>,
}

impl Chat {
    pub fn new(kind: u8, speaker: u32, text: &[u8]) -> Self {
        let (len, data) = chat_run(text);
        Chat {
            kind,
            len,
            speaker,
            data,
        }
    }

    pub fn text(&self) -> Vec<u8> {
        chat_text(self.len, &self.data)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut v = vec![self.kind, self.len];
        v.extend_from_slice(&self.speaker.to_le_bytes());
        v.extend_from_slice(&self.data);
        v
    }

    /// `None` for a body under 6 bytes and for L = 0 (engine rule, §11).
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < 6 || b[1] == 0 {
            return None;
        }
        let end = (6 + usize::from(b[1])).min(b.len());
        Some(Chat {
            kind: b[0],
            len: b[1],
            speaker: u32_at(b, 2),
            data: b[6..end].to_vec(),
        })
    }

    pub fn msg(&self) -> Msg {
        Msg::new(ty::CHAT, self.encode())
    }
}

/// Slot gone `0x0a`: the slot number as a u32; a receiver reads the first byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotGone {
    pub slot: u32,
}

impl SlotGone {
    pub fn encode(&self) -> Vec<u8> {
        self.slot.to_le_bytes().to_vec()
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < 4 {
            return None;
        }
        Some(SlotGone { slot: u32_at(b, 0) })
    }

    pub fn msg(&self) -> Msg {
        Msg::new(ty::SLOT_GONE, self.encode())
    }
}

/// Start request `0x40`: an empty body.
pub fn start_request() -> Msg {
    Msg::new(ty::START, Vec::new())
}

/// Player record `0x32`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerRecord {
    pub slot: u8,
    pub state: u8,
    pub template: Vec<u8>,
    pub name: Vec<u8>,
    pub thing: u32,
    pub location: u32,
    pub ori_team: u8,
    pub team: u8,
    pub actor_type: u8,
}

impl PlayerRecord {
    pub const LEN: usize = 77;

    pub fn encode(&self) -> Vec<u8> {
        let mut v = vec![self.slot, self.state];
        text::put(&mut v, &self.template);
        text::put(&mut v, &self.name);
        v.extend_from_slice(&self.thing.to_le_bytes());
        v.extend_from_slice(&self.location.to_le_bytes());
        v.push(self.ori_team);
        v.push(self.team);
        v.push(self.actor_type);
        v
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < Self::LEN {
            return None;
        }
        Some(PlayerRecord {
            slot: b[0],
            state: b[1],
            template: text::take(&b[2..34]),
            name: text::take(&b[34..66]),
            thing: u32_at(b, 66),
            location: u32_at(b, 70),
            ori_team: b[74],
            team: b[75],
            actor_type: b[76],
        })
    }

    pub fn msg(&self) -> Msg {
        Msg::new(ty::PLAYER_RECORD, self.encode())
    }
}

/// Carried item `0x34` (client → host, `messages rpg` §5.1, 44 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarriedItem {
    pub item: u32,
    pub holder: u32,
    pub template: Vec<u8>,
    pub place: u32,
}

impl CarriedItem {
    pub const LEN: usize = 44;

    pub fn encode(&self) -> Vec<u8> {
        let mut v = self.item.to_le_bytes().to_vec();
        v.extend_from_slice(&self.holder.to_le_bytes());
        text::put(&mut v, &self.template);
        v.extend_from_slice(&self.place.to_le_bytes());
        v
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < Self::LEN {
            return None;
        }
        Some(CarriedItem {
            item: u32_at(b, 0),
            holder: u32_at(b, 4),
            template: text::take(&b[8..40]),
            place: u32_at(b, 40),
        })
    }

    pub fn msg(&self) -> Msg {
        Msg::new(ty::CARRIED_ITEM, self.encode())
    }
}

/// Player item `0x35` (host → all or one slot, `messages rpg` §5.2, 48 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerItem {
    pub holder: u32,
    pub template: Vec<u8>,
    pub item: u32,
    pub client_item: u32,
    pub place: u32,
}

impl PlayerItem {
    pub const LEN: usize = 48;

    pub fn encode(&self) -> Vec<u8> {
        let mut v = self.holder.to_le_bytes().to_vec();
        text::put(&mut v, &self.template);
        v.extend_from_slice(&self.item.to_le_bytes());
        v.extend_from_slice(&self.client_item.to_le_bytes());
        v.extend_from_slice(&self.place.to_le_bytes());
        v
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < Self::LEN {
            return None;
        }
        Some(PlayerItem {
            holder: u32_at(b, 0),
            template: text::take(&b[4..36]),
            item: u32_at(b, 36),
            client_item: u32_at(b, 40),
            place: u32_at(b, 44),
        })
    }

    pub fn msg(&self) -> Msg {
        Msg::new(ty::PLAYER_ITEM, self.encode())
    }
}

/// One discipline entry of `0x38`: a name and a level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisciplineEntry {
    pub name: Vec<u8>,
    pub level: i8,
}

/// The entry name that ends a list.
pub const END: &[u8] = b"end";

/// Disciplines `0x38`: the entries of one message as on the wire (the `end` entry
/// included).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disciplines {
    pub entries: Vec<DisciplineEntry>,
}

impl Disciplines {
    pub const ENTRY: usize = 33;

    pub fn encode(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(self.entries.len() * Self::ENTRY);
        for e in &self.entries {
            text::put(&mut v, &e.name);
            v.push(e.level as u8);
        }
        v
    }

    /// Every whole entry of the body, at most 5 (`None` for a body without one).
    pub fn decode(b: &[u8]) -> Option<Self> {
        let n = (b.len() / Self::ENTRY).min(5);
        if n == 0 {
            return None;
        }
        let entries = (0..n)
            .map(|i| {
                let e = &b[i * Self::ENTRY..(i + 1) * Self::ENTRY];
                DisciplineEntry {
                    name: text::take(&e[..32]),
                    level: e[32] as i8,
                }
            })
            .collect();
        Some(Disciplines { entries })
    }

    /// The entries a host applies: up to the first `end`, levels limited to −1 … 4.
    pub fn applied(&self) -> Vec<DisciplineEntry> {
        self.entries
            .iter()
            .take_while(|e| e.name != END)
            .map(|e| DisciplineEntry {
                name: e.name.clone(),
                level: e.level.clamp(-1, 4),
            })
            .collect()
    }

    /// A player's whole list as the client sends it: messages of 5 entries; when the last has fewer, an
    /// `end` entry is added to it. An empty list gives one message with the `end` entry alone.
    pub fn split(list: &[DisciplineEntry]) -> Vec<Msg> {
        let mut out: Vec<Msg> = list
            .chunks(5)
            .map(|c| {
                let mut entries = c.to_vec();
                if entries.len() < 5 {
                    entries.push(DisciplineEntry {
                        name: END.to_vec(),
                        level: 0,
                    });
                }
                Msg::new(ty::DISCIPLINES, Disciplines { entries }.encode())
            })
            .collect();
        if list.is_empty() {
            out.push(Msg::new(
                ty::DISCIPLINES,
                Disciplines {
                    entries: vec![DisciplineEntry {
                        name: END.to_vec(),
                        level: 0,
                    }],
                }
                .encode(),
            ));
        }
        out
    }
}

/// One quest of the quest list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestEntry {
    pub name: Vec<u8>,
    /// The quest's flag word, low 8 bits.
    pub flags: u8,
}

/// Quest list `0x46`: n, then n entries of 33 bytes; at most 8.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestList {
    pub entries: Vec<QuestEntry>,
}

impl QuestList {
    /// An engine host writes n = the entries it writes (at most 8).
    pub fn encode(&self) -> Vec<u8> {
        let e = &self.entries[..self.entries.len().min(8)];
        let mut v = vec![e.len() as u8];
        for q in e {
            text::put(&mut v, &q.name);
            v.push(q.flags);
        }
        v
    }

    /// A receiver reads only as many entries as the body holds.
    pub fn decode(b: &[u8]) -> Option<Self> {
        let n = usize::from(*b.first()?).min(8);
        let mut entries = Vec::new();
        for i in 0..n {
            let o = 1 + 33 * i;
            if o + 33 > b.len() {
                break;
            }
            entries.push(QuestEntry {
                name: text::take(&b[o..o + 32]),
                flags: b[o + 32],
            });
        }
        Some(QuestList { entries })
    }

    pub fn msg(&self) -> Msg {
        Msg::new(ty::QUEST_LIST, self.encode())
    }
}

/// Effect start `0x19` (68 bytes): the layout of the vectors `0x19_rpg.tsv` (fields named as they decode them).
#[derive(Debug, Clone, PartialEq)]
pub struct EffectStart {
    pub thing: u32,
    pub effect: Vec<u8>,
    pub level: i32,
    pub magnitude: f32,
    pub creator: u32,
    pub flags: u32,
    pub duration: u32,
    pub id: u32,
    pub iparam: i32,
    pub fparam: f32,
}

impl EffectStart {
    pub const LEN: usize = 68;

    pub fn encode(&self) -> Vec<u8> {
        let mut v = self.thing.to_le_bytes().to_vec();
        text::put(&mut v, &self.effect);
        v.extend_from_slice(&self.level.to_le_bytes());
        v.extend_from_slice(&self.magnitude.to_le_bytes());
        v.extend_from_slice(&self.creator.to_le_bytes());
        v.extend_from_slice(&self.flags.to_le_bytes());
        v.extend_from_slice(&self.duration.to_le_bytes());
        v.extend_from_slice(&self.id.to_le_bytes());
        v.extend_from_slice(&self.iparam.to_le_bytes());
        v.extend_from_slice(&self.fparam.to_le_bytes());
        v
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < Self::LEN {
            return None;
        }
        Some(EffectStart {
            thing: u32_at(b, 0),
            effect: text::take(&b[4..36]),
            level: u32_at(b, 36) as i32,
            magnitude: f32_at(b, 40),
            creator: u32_at(b, 44),
            flags: u32_at(b, 48),
            duration: u32_at(b, 52),
            id: u32_at(b, 56),
            iparam: u32_at(b, 60) as i32,
            fparam: f32_at(b, 64),
        })
    }

    pub fn msg(&self) -> Msg {
        Msg::new(ty::EFFECT_START, self.encode())
    }
}

/// Effect end `0x1a`, the host's form (9 bytes): the layout of the vectors `0x1a_rpg.tsv`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectEnd {
    pub thing: u32,
    pub id: u32,
    pub ai_hooks: u8,
}

impl EffectEnd {
    pub const LEN: usize = 9;

    pub fn encode(&self) -> Vec<u8> {
        let mut v = self.thing.to_le_bytes().to_vec();
        v.extend_from_slice(&self.id.to_le_bytes());
        v.push(self.ai_hooks);
        v
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < Self::LEN {
            return None;
        }
        Some(EffectEnd {
            thing: u32_at(b, 0),
            id: u32_at(b, 4),
            ai_hooks: b[8],
        })
    }

    pub fn msg(&self) -> Msg {
        Msg::new(ty::EFFECT_END, self.encode())
    }
}
