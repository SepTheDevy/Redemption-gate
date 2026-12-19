//! Message bodies of play (`session` part 2, `messages thing`, `messages seq`,
//! `messages rpg`): the location message and report, the placement and the scene ids, the waiting panes,
//! the revive request, the ping echo, the thing messages a client applies (create, state, walk, remove, place,
//! action, vitals, revival, foley), the action request it sends, the text lines and the reading screen, the character
//! sheet both ways, the advancement, the quest changes, damage and death, wearing.
//!
//! Every decoder ignores a body shorter than its layout (returns `None`) and the bytes after it; every encoder writes
//! the layout exactly (a decoded message re-encodes byte-identical: `tests/vectors.rs`).

use crate::packet::Msg;
use crate::text;

/// Message types of play.
pub mod ty {
    pub const CREATE: u8 = 0x03;
    pub const STATE: u8 = 0x04;
    pub const FRAMES: u8 = 0x05;
    pub const VITALS: u8 = 0x06;
    pub const WALK: u8 = 0x09;
    pub const PICK_UP: u8 = 0x0b;
    pub const DAMAGE: u8 = 0x0d;
    pub const HELD: u8 = 0x0e;
    pub const DEATH: u8 = 0x0f;
    pub const REMOVE: u8 = 0x10;
    pub const DESCRIBE: u8 = 0x12;
    pub const WEAR: u8 = 0x13;
    pub const PLACE: u8 = 0x1b;
    pub const ACTION_REQUEST: u8 = 0x1e;
    pub const ACTION: u8 = 0x1f;
    pub const REVIVAL: u8 = 0x20;
    pub const READING: u8 = 0x26;
    pub const READING_END: u8 = 0x27;
    pub const TEXT_KEY: u8 = 0x29;
    pub const TEXT_LINE: u8 = 0x2a;
    pub const SHEET: u8 = 0x36;
    pub const ADVANCEMENT: u8 = 0x37;
    pub const REPORT: u8 = 0x3d;
    pub const PLACEMENT: u8 = 0x3e;
    pub const LOCATION: u8 = 0x3f;
    pub const SCENE_IDS: u8 = 0x41;
    pub const QUEST_CREATED: u8 = 0x44;
    pub const QUEST_FLAGS: u8 = 0x45;
    pub const WAIT_PANE: u8 = 0x48;
    pub const REVIVE: u8 = 0x49;
    pub const MOTION: u8 = 0x23;
    pub const FOLEY: u8 = 0x4b;
    pub const SOUND_AT: u8 = 0x4c;
    pub const FORMAT_LINE: u8 = 0x51;
    pub const PING: u8 = 0x52;
    pub const DESCRIPTION: u8 = 0x53;
}

/// A little-endian reader over a body that refuses to read past its end.
struct R<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> R<'a> {
    fn new(b: &'a [u8], need: usize) -> Option<R<'a>> {
        (b.len() >= need).then_some(R { b, i: 0 })
    }
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.i..self.i + n)?;
        self.i += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.bytes(1)?[0])
    }
    fn u16(&mut self) -> Option<u16> {
        let s = self.bytes(2)?;
        Some(u16::from_le_bytes([s[0], s[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        let s = self.bytes(4)?;
        Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn i32(&mut self) -> Option<i32> {
        Some(self.u32()? as i32)
    }
    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.u32()?))
    }
    fn vec3(&mut self) -> Option<[f32; 3]> {
        Some([self.f32()?, self.f32()?, self.f32()?])
    }
    fn field(&mut self) -> Option<[u8; 32]> {
        let mut f = [0u8; 32];
        f.copy_from_slice(self.bytes(32)?);
        Some(f)
    }
}

/// A little-endian writer.
#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    fn u16(&mut self, v: u16) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn i32(&mut self, v: i32) -> &mut Self {
        self.u32(v as u32)
    }
    fn f32(&mut self, v: f32) -> &mut Self {
        self.u32(v.to_bits())
    }
    fn vec3(&mut self, v: &[f32; 3]) -> &mut Self {
        for x in v {
            self.f32(*x);
        }
        self
    }
    fn bytes(&mut self, v: &[u8]) -> &mut Self {
        self.0.extend_from_slice(v);
        self
    }
    fn done(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.0)
    }
}

/// A 32-byte text field kept as on the wire, so that a decoded message re-encodes exactly; [`Field::text`] is what a
/// receiver reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field(pub [u8; 32]);

impl Field {
    pub fn of(t: &[u8]) -> Field {
        Field(text::field(t))
    }
    pub fn text(&self) -> Vec<u8> {
        text::take(&self.0)
    }
}

macro_rules! msg_fn {
    ($t:expr) => {
        pub fn msg(&self) -> Msg {
            Msg::new($t, self.encode())
        }
    };
}

/// The location message `0x3f`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    pub slot: u8,
    pub location: u32,
    /// An entrance number, or −2: at the end of a teleport.
    pub entry: i32,
    pub teleport: u32,
    pub end: u8,
    /// The location's scene name as the host holds it (`null` for none).
    pub scene: Field,
    pub level_base: u32,
    pub location_base: u32,
}

impl Location {
    pub const LEN: usize = 54;
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u8(self.slot)
            .u32(self.location)
            .i32(self.entry)
            .u32(self.teleport)
            .u8(self.end)
            .bytes(&self.scene.0)
            .u32(self.level_base)
            .u32(self.location_base)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, Self::LEN)?;
        Some(Location {
            slot: r.u8()?,
            location: r.u32()?,
            entry: r.i32()?,
            teleport: r.u32()?,
            end: r.u8()?,
            scene: Field(r.field()?),
            level_base: r.u32()?,
            location_base: r.u32()?,
        })
    }
    msg_fn!(ty::LOCATION);
}

/// The client's report that it has loaded a location, `0x3d`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub location: u32,
    pub entry: i32,
}

impl Report {
    pub const LEN: usize = 8;
    pub fn encode(&self) -> Vec<u8> {
        W::default().u32(self.location).i32(self.entry).done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, Self::LEN)?;
        Some(Report {
            location: r.u32()?,
            entry: r.i32()?,
        })
    }
    msg_fn!(ty::REPORT);
}

/// The sector word of `0x1b` and `0x3e`: location number × 65536 + the sector's index.
pub fn sector_word(location: u32, index: u32) -> u32 {
    (location << 16) | (index & 0xffff)
}

/// Player placed `0x3e`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub thing: u32,
    /// Always 1; not read.
    pub word: u16,
    pub location: u32,
    /// Location × 65536 + sector index.
    pub sector: u32,
    /// The pose: three axis vectors, then the position.
    pub pose: [f32; 12],
}

impl Placement {
    pub const LEN: usize = 62;
    pub fn position(&self) -> [f32; 3] {
        [self.pose[9], self.pose[10], self.pose[11]]
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        w.u32(self.thing)
            .u16(self.word)
            .u32(self.location)
            .u32(self.sector);
        for x in &self.pose {
            w.f32(*x);
        }
        w.done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, Self::LEN)?;
        let thing = r.u32()?;
        let word = r.u16()?;
        let location = r.u32()?;
        let sector = r.u32()?;
        let mut pose = [0f32; 12];
        for p in &mut pose {
            *p = r.f32()?;
        }
        Some(Placement {
            thing,
            word,
            location,
            sector,
            pose,
        })
    }
    msg_fn!(ty::PLACEMENT);
}

/// Scene ids `0x41`: list 0 the level scene, 1 the location scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneIds {
    pub list: u16,
    pub start: u16,
    pub ids: Vec<u32>,
}

impl SceneIds {
    pub const MAX: usize = 32;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        w.u16(self.list).u16(self.start);
        for id in &self.ids {
            w.u32(*id);
        }
        w.done()
    }
    /// The ids the body holds (at most 32; a partial id at the end is not read).
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 4)?;
        let list = r.u16()?;
        let start = r.u16()?;
        let n = ((b.len() - 4) / 4).min(Self::MAX);
        let mut ids = Vec::with_capacity(n);
        for _ in 0..n {
            ids.push(r.u32()?);
        }
        Some(SceneIds { list, start, ids })
    }
    msg_fn!(ty::SCENE_IDS);
}

/// The waiting panes `0x48`: mode 0 the network load screen, 1 the pause menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitPane {
    pub mode: u8,
    pub open: bool,
}

impl WaitPane {
    pub fn encode(&self) -> Vec<u8> {
        vec![self.mode, u8::from(self.open)]
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 2)?;
        Some(WaitPane {
            mode: r.u8()?,
            open: r.u8()? != 0,
        })
    }
    msg_fn!(ty::WAIT_PANE);
}

/// A message whose body is one u32 (`0x10` remove, `0x12` describe request, `0x49` revive request, `0x52` ping).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Word {
    pub ty: u8,
    pub value: u32,
}

impl Word {
    pub fn new(ty: u8, value: u32) -> Self {
        Word { ty, value }
    }
    pub fn encode(&self) -> Vec<u8> {
        self.value.to_le_bytes().to_vec()
    }
    pub fn decode(ty: u8, b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 4)?;
        Some(Word {
            ty,
            value: r.u32()?,
        })
    }
    pub fn msg(&self) -> Msg {
        Msg::new(self.ty, self.encode())
    }
}

/// Create thing `0x03`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Create {
    pub template: Field,
    pub position: [f32; 3],
    pub angles: [f32; 3],
    pub location: u16,
    pub sector: u16,
    pub id: u32,
    /// The stack size of an item, weapon or armour, or a prop's second save word.
    pub extra: Option<u32>,
}

impl Create {
    /// The fifth word by the thing's type: the stack size for an item, weapon or armour (types 1, 5, 6), the
    /// prop's second save word for a prop (type 2), none for every other type.
    pub fn extra_for(thing_type: i32, stack: impl FnOnce() -> u32, prop_word: u32) -> Option<u32> {
        match thing_type {
            1 | 5 | 6 => Some(stack()),
            2 => Some(prop_word),
            _ => None,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        w.bytes(&self.template.0)
            .vec3(&self.position)
            .vec3(&self.angles)
            .u16(self.location)
            .u16(self.sector)
            .u32(self.id);
        if let Some(x) = self.extra {
            w.u32(x);
        }
        w.done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 64)?;
        Some(Create {
            template: Field(r.field()?),
            position: r.vec3()?,
            angles: r.vec3()?,
            location: r.u16()?,
            sector: r.u16()?,
            id: r.u32()?,
            extra: if b.len() >= 68 { r.u32() } else { None },
        })
    }
    msg_fn!(ty::CREATE);
}

/// The type part of a thing state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StateKind {
    Actor {
        flags: u32,
        flags2: u32,
        aura: u8,
        team: u8,
        ori_team: u8,
        blood: f32,
        mana: f32,
        frenzy: f32,
        money: u32,
    },
    Item {
        stack: u32,
        item_flags: u32,
    },
    Weapon {
        shots: [u32; 2],
        item_flags: u32,
    },
    Container {
        flags: u32,
    },
    Other,
}

/// Thing state `0x04`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct State {
    pub id: u32,
    pub thing_type: u8,
    pub render: u32,
    pub flags: u32,
    pub collide: u8,
    pub kind: StateKind,
}

impl State {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        w.u32(self.id)
            .u8(self.thing_type)
            .u32(self.render)
            .u32(self.flags)
            .u8(self.collide);
        match self.kind {
            StateKind::Actor {
                flags,
                flags2,
                aura,
                team,
                ori_team,
                blood,
                mana,
                frenzy,
                money,
            } => {
                w.u32(flags)
                    .u32(flags2)
                    .u8(aura)
                    .u8(team)
                    .u8(ori_team)
                    .f32(blood)
                    .f32(mana)
                    .f32(frenzy)
                    .u32(money);
            }
            StateKind::Item { stack, item_flags } => {
                w.u32(stack).u32(item_flags);
            }
            StateKind::Weapon { shots, item_flags } => {
                w.u32(shots[0]).u32(shots[1]).u32(item_flags);
            }
            StateKind::Container { flags } => {
                w.u32(flags);
            }
            StateKind::Other => {}
        }
        w.done()
    }
    /// The type byte selects the part that follows; a body too short for it is `None`.
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 14)?;
        let id = r.u32()?;
        let thing_type = r.u8()?;
        let render = r.u32()?;
        let flags = r.u32()?;
        let collide = r.u8()?;
        let kind = match thing_type {
            0 | 7 => StateKind::Actor {
                flags: r.u32()?,
                flags2: r.u32()?,
                aura: r.u8()?,
                team: r.u8()?,
                ori_team: r.u8()?,
                blood: r.f32()?,
                mana: r.f32()?,
                frenzy: r.f32()?,
                money: r.u32()?,
            },
            1 | 6 => StateKind::Item {
                stack: r.u32()?,
                item_flags: r.u32()?,
            },
            5 => StateKind::Weapon {
                shots: [r.u32()?, r.u32()?],
                item_flags: r.u32()?,
            },
            8 => StateKind::Container { flags: r.u32()? },
            _ => StateKind::Other,
        };
        Some(State {
            id,
            thing_type,
            render,
            flags,
            collide,
            kind,
        })
    }
    msg_fn!(ty::STATE);
}

/// Walk `0x09`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Walk {
    pub id: u32,
    pub target: [f32; 3],
    pub speed: f32,
    /// 0 a walk starts, 4 the walk stops at the target.
    pub flags: u8,
    pub move_action: u8,
}

impl Walk {
    pub const STOP: u8 = 4;
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.id)
            .vec3(&self.target)
            .f32(self.speed)
            .u8(self.flags)
            .u8(self.move_action)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 22)?;
        Some(Walk {
            id: r.u32()?,
            target: r.vec3()?,
            speed: r.f32()?,
            flags: r.u8()?,
            move_action: r.u8()?,
        })
    }
    msg_fn!(ty::WALK);
}

/// Place `0x1b`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub id: u32,
    /// Location × 65536 + sector index; 0 for no sector.
    pub sector: u32,
    pub position: [f32; 3],
    pub angles: [f32; 3],
}

impl Place {
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.id)
            .u32(self.sector)
            .vec3(&self.position)
            .vec3(&self.angles)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 32)?;
        Some(Place {
            id: r.u32()?,
            sector: r.u32()?,
            position: r.vec3()?,
            angles: r.vec3()?,
        })
    }
    msg_fn!(ty::PLACE);
}

/// Action numbers.
pub mod action {
    pub const STOP: u32 = 0;
    pub const MOVE: u32 = 1;
    pub const ATTACK: u32 = 2;
    pub const PICK_UP: u32 = 3;
    pub const USE: u32 = 4;
    pub const FEED: u32 = 7;
    pub const USE_ITEM: u32 = 14;
    pub const STAKED_ACTION: u32 = 15;
    pub const END_FEEDING: u32 = 21;
    pub const ACTION_30: u32 = 30;
}

/// The face key of a sector and a face within it.
pub fn face_key(sector: u32, face: u32) -> u32 {
    sector.wrapping_mul(FACE_KEY_SECTOR).wrapping_add(face)
}

/// The sector unit of a face key: key = sector × this + face.
pub const FACE_KEY_SECTOR: u32 = 4_194_304;

/// Action request `0x1e` (client → host, `messages thing` §6.1, 32 or 37 bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActionRequest {
    pub actor: u32,
    pub action: u32,
    pub target: u32,
    pub face: u32,
    pub point: [f32; 3],
    pub flags: u32,
    /// Action 2 only: attack mode and the actor's current weapon.
    pub attack: Option<(u8, u32)>,
}

impl ActionRequest {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        w.u32(self.actor)
            .u32(self.action)
            .u32(self.target)
            .u32(self.face)
            .vec3(&self.point)
            .u32(self.flags);
        if let Some((mode, weapon)) = self.attack {
            w.u8(mode).u32(weapon);
        }
        w.done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 32)?;
        let actor = r.u32()?;
        let action = r.u32()?;
        Some(ActionRequest {
            actor,
            action,
            target: r.u32()?,
            face: r.u32()?,
            point: r.vec3()?,
            flags: r.u32()?,
            attack: if action == action::ATTACK && b.len() >= 37 {
                Some((r.u8()?, r.u32()?))
            } else {
                None
            },
        })
    }
    msg_fn!(ty::ACTION_REQUEST);
}

/// Action `0x1f` (host → clients, `messages thing` §6.2, 25 bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Action {
    pub actor: u32,
    pub action: u32,
    pub target: u32,
    pub point: [f32; 3],
    pub extra: u8,
}

impl Action {
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.actor)
            .u32(self.action)
            .u32(self.target)
            .vec3(&self.point)
            .u8(self.extra)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 25)?;
        Some(Action {
            actor: r.u32()?,
            action: r.u32()?,
            target: r.u32()?,
            point: r.vec3()?,
            extra: r.u8()?,
        })
    }
    msg_fn!(ty::ACTION);
}

/// Actor vitals `0x06`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vitals {
    pub id: u32,
    pub blood: f32,
    pub mana: f32,
    pub frenzy: f32,
    pub health: f32,
}

impl Vitals {
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.id)
            .f32(self.blood)
            .f32(self.mana)
            .f32(self.frenzy)
            .f32(self.health)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 20)?;
        Some(Vitals {
            id: r.u32()?,
            blood: r.f32()?,
            mana: r.f32()?,
            frenzy: r.f32()?,
            health: r.f32()?,
        })
    }
    msg_fn!(ty::VITALS);
}

/// Revival `0x20`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Revival {
    pub actor: u32,
    pub health_share: f32,
    pub blood_share: f32,
}

impl Revival {
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.actor)
            .f32(self.health_share)
            .f32(self.blood_share)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 12)?;
        Some(Revival {
            actor: r.u32()?,
            health_share: r.f32()?,
            blood_share: r.f32()?,
        })
    }
    msg_fn!(ty::REVIVAL);
}

/// Damage `0x0d`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Damage {
    pub attacker: u32,
    pub victim: u32,
    pub amount: f32,
    pub seed: u32,
    pub damage_type: u8,
    pub source: u8,
}

impl Damage {
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.attacker)
            .u32(self.victim)
            .f32(self.amount)
            .u32(self.seed)
            .u8(self.damage_type)
            .u8(self.source)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 18)?;
        Some(Damage {
            attacker: r.u32()?,
            victim: r.u32()?,
            amount: r.f32()?,
            seed: r.u32()?,
            damage_type: r.u8()?,
            source: r.u8()?,
        })
    }
    msg_fn!(ty::DAMAGE);
}

/// Death `0x0f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Death {
    pub victim: u32,
    pub killer: u32,
    pub amount: f32,
    pub damage_type: u8,
    pub source: u8,
}

impl Death {
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.victim)
            .u32(self.killer)
            .f32(self.amount)
            .u8(self.damage_type)
            .u8(self.source)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 14)?;
        Some(Death {
            victim: r.u32()?,
            killer: r.u32()?,
            amount: r.f32()?,
            damage_type: r.u8()?,
            source: r.u8()?,
        })
    }
    msg_fn!(ty::DEATH);
}

/// Foley event `0x4b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Foley {
    pub thing: u32,
    pub second: u32,
    pub event: u32,
}

impl Foley {
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.thing)
            .u32(self.second)
            .u32(self.event)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 12)?;
        Some(Foley {
            thing: r.u32()?,
            second: r.u32()?,
            event: r.u32()?,
        })
    }
    msg_fn!(ty::FOLEY);
}

/// Motion `0x23`: a motion played on a thing as `PlayMotionSetMode`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    pub thing: u32,
    /// The motion number's low 8 bits.
    pub motion: u8,
    /// 1: the base layer, 0: the action layer.
    pub base: u8,
    /// Frames per second.
    pub speed: f32,
}

impl Motion {
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.thing)
            .u8(self.motion)
            .u8(self.base)
            .f32(self.speed)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 10)?;
        Some(Motion {
            thing: r.u32()?,
            motion: r.u8()?,
            base: r.u8()?,
            speed: r.f32()?,
        })
    }
    msg_fn!(ty::MOTION);
}

/// Sound at thing `0x4c`: `CodexSound.CreateAtThing` on the host.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundAt {
    pub thing: u32,
    /// The sound flags with 0x200 added.
    pub flags: u32,
    pub min_dist: f32,
    pub max_dist: f32,
    /// 0 … 1.
    pub volume: f32,
    /// 0xffffffff.
    pub word: u32,
    pub name: Field,
}

impl SoundAt {
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.thing)
            .u32(self.flags)
            .f32(self.min_dist)
            .f32(self.max_dist)
            .f32(self.volume)
            .u32(self.word)
            .bytes(&self.name.0)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 56)?;
        Some(SoundAt {
            thing: r.u32()?,
            flags: r.u32()?,
            min_dist: r.f32()?,
            max_dist: r.f32()?,
            volume: r.f32()?,
            word: r.u32()?,
            name: Field(r.field()?),
        })
    }
    msg_fn!(ty::SOUND_AT);
}

/// Wear `0x13`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wear {
    pub actor: u32,
    pub item: u32,
    pub place: u32,
}

impl Wear {
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.actor)
            .u32(self.item)
            .u32(self.place)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 12)?;
        Some(Wear {
            actor: r.u32()?,
            item: r.u32()?,
            place: r.u32()?,
        })
    }
    msg_fn!(ty::WEAR);
}

/// Reading screen `0x26` (host → the reader's client, `messages seq` §9.3, 44 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub handle: u32,
    pub reader: u32,
    pub item: u32,
    pub entry: Field,
}

impl Reading {
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.handle)
            .u32(self.reader)
            .u32(self.item)
            .bytes(&self.entry.0)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 44)?;
        Some(Reading {
            handle: r.u32()?,
            reader: r.u32()?,
            item: r.u32()?,
            entry: Field(r.field()?),
        })
    }
    msg_fn!(ty::READING);
}

/// The end of a reading screen `0x27` (client → host, 8 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadingEnd {
    pub reader: u32,
    pub handle: u32,
}

impl ReadingEnd {
    pub fn encode(&self) -> Vec<u8> {
        W::default().u32(self.reader).u32(self.handle).done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 8)?;
        Some(ReadingEnd {
            reader: r.u32()?,
            handle: r.u32()?,
        })
    }
    msg_fn!(ty::READING_END);
}

/// Text line by key `0x29`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextKey {
    pub key: Field,
    pub colour: u32,
}

impl TextKey {
    pub fn encode(&self) -> Vec<u8> {
        W::default().bytes(&self.key.0).u32(self.colour).done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 36)?;
        Some(TextKey {
            key: Field(r.field()?),
            colour: r.u32()?,
        })
    }
    msg_fn!(ty::TEXT_KEY);
}

/// The longest L of `0x2a` and `0x51`.
pub const LINE_MAX_L: usize = 200;

fn line_text(len: u8, data: &[u8]) -> Vec<u8> {
    let l = usize::from(len).min(LINE_MAX_L);
    data.iter()
        .take(l.saturating_sub(1))
        .take_while(|b| **b != 0)
        .copied()
        .collect()
}

/// Text line `0x2a`: L, the text with its zero byte, the colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextLine {
    pub len: u8,
    pub data: Vec<u8>,
    pub colour: u32,
}

impl TextLine {
    pub fn text(&self) -> Vec<u8> {
        line_text(self.len, &self.data)
    }
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u8(self.len)
            .bytes(&self.data)
            .u32(self.colour)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 1)?;
        let len = r.u8()?;
        let data = r.bytes(usize::from(len))?.to_vec();
        Some(TextLine {
            len,
            data,
            colour: r.u32()?,
        })
    }
    msg_fn!(ty::TEXT_LINE);
}

/// Formatted text line `0x51`: L, the token string, the key, the colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatLine {
    pub len: u8,
    pub data: Vec<u8>,
    pub key: Field,
    pub colour: u32,
}

impl FormatLine {
    pub fn tokens(&self) -> Vec<u8> {
        line_text(self.len, &self.data)
    }
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u8(self.len)
            .bytes(&self.data)
            .bytes(&self.key.0)
            .u32(self.colour)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 1)?;
        let len = r.u8()?;
        let data = r.bytes(usize::from(len))?.to_vec();
        Some(FormatLine {
            len,
            data,
            key: Field(r.field()?),
            colour: r.u32()?,
        })
    }
    msg_fn!(ty::FORMAT_LINE);
}

/// The stat numbers of the host's sheet `0x36`, in wire order.
pub const SHEET_IN_STATS: [u8; 16] = [6, 16, 17, 18, 7, 8, 13, 11, 1, 4, 12, 3, 2, 0, 5, 10];
/// The stat numbers of a client's sheet `0x36`, in wire order.
pub const SHEET_OUT_STATS: [u8; 9] = [13, 11, 1, 4, 12, 3, 2, 0, 5];

/// The host's sheet to a player `0x36`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetIn {
    pub id: u32,
    pub experience: u32,
    pub total_experience: u32,
    pub health: f32,
    pub max_health: f32,
    /// The stats of [`SHEET_IN_STATS`].
    pub stats: [f32; 16],
    pub generation: u8,
}

impl SheetIn {
    pub const LEN: usize = 85;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        w.u32(self.id)
            .u32(self.experience)
            .u32(self.total_experience)
            .f32(self.health)
            .f32(self.max_health);
        for s in &self.stats {
            w.f32(*s);
        }
        w.u8(self.generation).done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, Self::LEN)?;
        let id = r.u32()?;
        let experience = r.u32()?;
        let total_experience = r.u32()?;
        let health = r.f32()?;
        let max_health = r.f32()?;
        let mut stats = [0f32; 16];
        for s in &mut stats {
            *s = r.f32()?;
        }
        Some(SheetIn {
            id,
            experience,
            total_experience,
            health,
            max_health,
            stats,
            generation: r.u8()?,
        })
    }
    msg_fn!(ty::SHEET);
}

/// A client's sheet `0x36`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetOut {
    /// The stats of [`SHEET_OUT_STATS`].
    pub stats: [f32; 9],
    pub experience: u32,
    pub total_experience: u32,
    pub stat10: f32,
    pub max_health: f32,
    pub actor_type: u8,
    pub generation: u8,
}

impl SheetOut {
    pub const LEN: usize = 54;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        for s in &self.stats {
            w.f32(*s);
        }
        w.u32(self.experience)
            .u32(self.total_experience)
            .f32(self.stat10)
            .f32(self.max_health)
            .u8(self.actor_type)
            .u8(self.generation)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, Self::LEN)?;
        let mut stats = [0f32; 9];
        for s in &mut stats {
            *s = r.f32()?;
        }
        Some(SheetOut {
            stats,
            experience: r.u32()?,
            total_experience: r.u32()?,
            stat10: r.f32()?,
            max_health: r.f32()?,
            actor_type: r.u8()?,
            generation: r.u8()?,
        })
    }
    msg_fn!(ty::SHEET);
}

/// Advancement `0x37` (host → slot, `messages rpg` §6.3, 12 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Advancement {
    pub id: u32,
    pub experience: u32,
    pub zero: u32,
}

impl Advancement {
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.id)
            .u32(self.experience)
            .u32(self.zero)
            .done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 12)?;
        Some(Advancement {
            id: r.u32()?,
            experience: r.u32()?,
            zero: r.u32()?,
        })
    }
    msg_fn!(ty::ADVANCEMENT);
}

/// Quest flags `0x45`; `0x44` is the name field alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestFlags {
    pub name: Field,
    pub flags: u32,
}

impl QuestFlags {
    pub fn encode(&self) -> Vec<u8> {
        W::default().bytes(&self.name.0).u32(self.flags).done()
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 36)?;
        Some(QuestFlags {
            name: Field(r.field()?),
            flags: r.u32()?,
        })
    }
    msg_fn!(ty::QUEST_FLAGS);
}

/// Description text `0x53`: actor, L (at most 80), the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    pub actor: u32,
    pub len: u8,
    pub data: Vec<u8>,
}

impl Description {
    pub fn text(&self) -> Vec<u8> {
        self.data
            .iter()
            .take(usize::from(self.len).saturating_sub(1))
            .take_while(|b| **b != 0)
            .copied()
            .collect()
    }
    pub fn encode(&self) -> Vec<u8> {
        W::default()
            .u32(self.actor)
            .u8(self.len)
            .bytes(&self.data)
            .done()
    }
    /// `None` for L = 0 or L over 80.
    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = R::new(b, 5)?;
        let actor = r.u32()?;
        let len = r.u8()?;
        if len == 0 || len > 80 {
            return None;
        }
        Some(Description {
            actor,
            len,
            data: r.bytes(usize::from(len))?.to_vec(),
        })
    }
    msg_fn!(ty::DESCRIPTION);
}
