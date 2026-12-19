//! The thing record: the common part, then the part of the thing type (actor, player, item, weapon,
//! armour, prop, region, container). Used for world things, party members and the items an actor carries.

use super::SaveError;
use super::io::{Matrix, Name32, Reader, Writer};
use super::script::{InstanceScript, ScriptBlock, ScriptDataLen, ScriptOwner};

pub const MARK_THING: u32 = 30;
pub const MARK_MODEL: u32 = 31;
pub const MARK_SCRIPT: u32 = 32;
pub const MARK_EMPTY_A: u32 = 33;
pub const MARK_EMPTY_B: u32 = 34;
pub const MARK_ATTACHMENTS: u32 = 35;
pub const MARK_ACTOR: u32 = 36;
pub const MARK_ACTOR_EMPTY: u32 = 38;
pub const MARK_EFFECTS: u32 = 39;
pub const MARK_DISCIPLINES: u32 = 40;
/// Inventory, and again the shape-shift record.
pub const MARK_INVENTORY: u32 = 41;
pub const MARK_PLAYER: u32 = 43;
pub const MARK_ITEM: u32 = 44;
pub const MARK_WEAPON: u32 = 45;
pub const MARK_ARMOUR: u32 = 46;
pub const MARK_PROP: u32 = 47;
pub const MARK_REGION: u32 = 48;
pub const MARK_CONTAINER: u32 = 49;

/// `THING_TYPE_*` values.
pub mod thing_type {
    pub const ACTOR: u32 = 0;
    pub const ITEM: u32 = 1;
    pub const PROP: u32 = 2;
    pub const REGION: u32 = 3;
    pub const PROJECTILE: u32 = 4;
    pub const WEAPON: u32 = 5;
    pub const ARMOUR: u32 = 6;
    pub const PLAYER: u32 = 7;
    pub const CONTAINER: u32 = 8;
    pub const NONE: u32 = 9;
}

/// Actor flag word 2 bit: an own description text follows.
pub const AF2_OWN_DESCRIPTION: u32 = 0x800;
/// Number of `ACTOR_STAT_*` values.
pub const STATS: usize = 19;
/// Number of `DAMAGE_TYPE_*` values.
pub const SOAKS: usize = 10;
/// Most frames of a thing.
pub const MAX_FRAMES: u32 = 512;
/// Nesting limit of item records inside actors (a guard against damaged files).
const MAX_DEPTH: u32 = 8;
/// Upper bound of list counts inside a thing record (a guard against damaged files).
const MAX_LIST: u32 = 1 << 16;

/// Collision shape.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Collision {
    /// `THING_COLLIDE_*`: 0 none, 1 sphere, 2 cylinder, 3 box.
    pub kind: u32,
    pub radius: f32,
    pub proximity: f32,
    pub height: f32,
    /// Box minimum and maximum as raw `f32` bits; meaningful for kind 3 only, unspecified bytes otherwise.
    pub bounds: [u32; 6],
}

impl Collision {
    pub const BOX: u32 = 3;

    /// Box minimum and maximum (kind 3).
    pub fn box_bounds(&self) -> ([f32; 3], [f32; 3]) {
        let f = |i: usize| f32::from_bits(self.bounds[i]);
        ([f(0), f(1), f(2)], [f(3), f(4), f(5)])
    }
}

/// Move kind and its state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Movement {
    /// Move kinds 0 (none) and 1 (walker), and any other kind without a state.
    Plain(u32),
    /// Move kind 2: the 36 words of the tracker state.
    Tracker(Box<[u32; 36]>),
    /// Move kind 3: the 18 words of the physics state.
    Physics([u32; 18]),
}

impl Movement {
    pub fn kind(&self) -> u32 {
        match self {
            Movement::Plain(k) => *k,
            Movement::Tracker(_) => 2,
            Movement::Physics(_) => 3,
        }
    }
}

/// One frame: angles (pitch, roll, yaw; degrees) and position.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub angles: [f32; 3],
    pub pos: [f32; 3],
}

/// Level-of-detail data in a scene file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SceneModelRef {
    pub scene: Name32,
    pub lod_count: u32,
    pub lod_pos: u32,
}

/// The model part.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Model {
    /// Kind 0: no model.
    #[default]
    None,
    /// Kind 1: a model held inside a scene file, rebuilt from it at the record position.
    Scene {
        flags: u32,
        lod: SceneModelRef,
        record_pos: u32,
    },
    /// Kind 2: a named model, with the overlay animation when one plays.
    Named {
        flags: u32,
        lod: Option<SceneModelRef>,
        name: Name32,
        /// Overlay animation and its flag word.
        overlay: Option<(Name32, u32)>,
    },
}

impl Model {
    pub fn kind(&self) -> u32 {
        match self {
            Model::None => 0,
            Model::Scene { .. } => 1,
            Model::Named { .. } => 2,
        }
    }
}

/// A thing attached to this one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Attachment {
    pub thing: u32,
    pub flags: u32,
    pub bone: i32,
    pub offset: Matrix,
}

/// An effect instance on an actor.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectInstance {
    pub name: Name32,
    /// Word 0 = end time (0 = none), word 1 = game time of the next tick, word 2 = icon pulse (200.0 at the start),
    /// word 3 = the effect instance id, word 4 = the source thing id, word 5 = the start flags, word 6 = the level
    /// (−1 for a start by value), word 7 = the value (`f32` bits), words 8, 9 = further start numbers (save §4.2
    /// revision 5).
    pub words: [u32; 10],
    pub script: Option<InstanceScript>,
}

impl EffectInstance {
    /// Word 3: the effect instance id.
    pub fn instance_id(&self) -> u32 {
        self.words[3]
    }
    /// Word 6: the effect level (−1 for an effect started by value; save §4.2 revision 5).
    pub fn level(&self) -> i32 {
        self.words[6] as i32
    }
    /// Word 4: the thing id of the effect's source (0 = none).
    pub fn source(&self) -> u32 {
        self.words[4]
    }
    /// Word 1: game time of the next tick, ms.
    pub fn next_tick(&self) -> u32 {
        self.words[1]
    }
    /// Word 7: the value.
    pub fn value(&self) -> f32 {
        f32::from_bits(self.words[7])
    }
}

/// An item slot of the inventory: an id and, when it is non-zero, the item's record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemSlot {
    pub id: u32,
    pub record: Option<Box<ThingRecord>>,
}

/// The inventory.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inventory {
    pub items: Vec<ThingRecord>,
    pub held: ItemSlot,
    pub unarmed: ItemSlot,
    /// Written only while `THING_AF2_WEAPONOVERRIDE` is set.
    pub override_weapon: ItemSlot,
    /// Thing ids: current weapon, previous weapon, shield, armour, previous armour, utility item.
    pub equipped: [u32; 6],
}

/// One discipline of an actor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discipline {
    pub name: Name32,
    pub flags: u32,
    pub level: i32,
    /// −1 = none.
    pub quick_slot: i32,
    pub word: u32,
    pub instance: u32,
}

/// The actor part (types 0 and 7, save §4.2).
#[derive(Clone, Debug, PartialEq)]
pub struct ActorPart {
    pub flags: u32,
    pub flags2: u32,
    pub actor_type: u8,
    pub aura: u8,
    pub treasure_class: i32,
    pub word_a: u32,
    pub aura_text: Vec<u8>,
    pub clan: Option<Name32>,
    /// 80 bytes, present when `flags2` has bit 0x800.
    pub own_description: Option<Box<[u8; 80]>>,
    pub team: u8,
    pub original_team: u8,
    pub health: f32,
    pub max_health: f32,
    pub walk_speed: f32,
    pub run_speed: f32,
    pub scales: [f32; 2],
    pub experience: i32,
    pub base_stats: [f32; STATS],
    pub base_soak: [f32; SOAKS],
    pub stats: [f32; STATS],
    pub soak: [f32; SOAKS],
    pub word_b: u32,
    pub effects: Vec<EffectInstance>,
    pub inventory: Inventory,
    pub disciplines: Vec<Discipline>,
    /// The selected discipline, `...` when none.
    pub selected: Name32,
    pub shape: Option<(Name32, u32)>,
}

/// The player part (type 7, after the actor part; save §4.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerPart {
    pub name: Name32,
    pub experience_available: i32,
    pub experience_total: i32,
    pub head: Option<Name32>,
    pub reserved: [u8; 32],
    pub bytes: [u8; 2],
}

/// The item part (types 1, 5, 6; save §4.4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemPart {
    pub flags: u32,
    pub amount: i32,
    pub base_cost: i32,
    pub sell_mask: u32,
    pub min_perception: i32,
    pub inventory_pos: i32,
    pub cell: [i32; 2],
    pub restrictions: Vec<(u32, u32)>,
    pub effects: Vec<(Name32, [u32; 4])>,
}

/// The weapon part (type 5; save §4.5).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WeaponPart {
    /// Ammunition of modes 1 … n (n ≤ 255).
    pub ammo: Vec<i32>,
    pub current_mode: u8,
}

/// The type-specific part.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Actor(Box<ActorPart>),
    Player(Box<ActorPart>, Box<PlayerPart>),
    Item(ItemPart),
    Weapon(ItemPart, WeaponPart),
    Armour(ItemPart, [u32; 2]),
    Prop([u32; 2]),
    /// The region flag word.
    Region(u32),
    /// Three words (the second as `f32` bits).
    Container([u32; 3]),
    /// Type 9 (`THING_TYPE_NONE`): nothing after the common part.
    None,
}

/// A thing record.
#[derive(Clone, Debug, PartialEq)]
pub struct ThingRecord {
    pub thing_type: u32,
    pub id: u32,
    pub template: Name32,
    pub description: Name32,
    /// Location index of the thing's world, −1 = none.
    pub location: i32,
    /// −1 = no scene, −2 = the level scene, other = the scene id of the location scene.
    pub scene_ref: i32,
    /// Sector index, −1 = none.
    pub sector: i32,
    pub pose: Matrix,
    pub home_pose: Matrix,
    /// Expiry game time, ms; 0 = none.
    pub expiry: u32,
    pub flags: u32,
    pub draw_flags: u32,
    pub collision: Collision,
    pub movement: Movement,
    pub frames: Vec<Frame>,
    pub foley: Option<Name32>,
    /// Index in its scene's thing list.
    pub scene_index: i32,
    pub model: Model,
    /// Thing id of the holder; 0 = none.
    pub holder: u32,
    pub attached: Vec<Attachment>,
    pub script: Option<InstanceScript>,
    pub part: Part,
}

/// Scene reference of a thing of no scene.
pub const SCENE_NONE: i32 = -1;
/// Scene reference of a thing of the level scene.
pub const SCENE_LEVEL: i32 = -2;

impl ThingRecord {
    /// The actor part of an actor or player.
    pub fn actor(&self) -> Option<&ActorPart> {
        match &self.part {
            Part::Actor(a) | Part::Player(a, _) => Some(a),
            _ => None,
        }
    }

    pub fn actor_mut(&mut self) -> Option<&mut ActorPart> {
        match &mut self.part {
            Part::Actor(a) | Part::Player(a, _) => Some(a),
            _ => None,
        }
    }

    /// The player part.
    pub fn player(&self) -> Option<&PlayerPart> {
        match &self.part {
            Part::Player(_, p) => Some(p),
            _ => None,
        }
    }

    /// The item part of an item, weapon or armour.
    pub fn item(&self) -> Option<&ItemPart> {
        match &self.part {
            Part::Item(i) | Part::Weapon(i, _) | Part::Armour(i, _) => Some(i),
            _ => None,
        }
    }

    /// Every record nested in this one (inventory items, held, unarmed and override weapons), depth first.
    pub fn nested(&self) -> Vec<&ThingRecord> {
        let mut out = Vec::new();
        if let Some(a) = self.actor() {
            let inv = &a.inventory;
            for r in inv.items.iter().chain(
                [&inv.held, &inv.unarmed, &inv.override_weapon]
                    .into_iter()
                    .filter_map(|s| s.record.as_deref()),
            ) {
                out.push(r);
                out.extend(r.nested());
            }
        }
        out
    }

    /// Clears the unspecified bytes (name tails, box values of a non-box shape), in this record and nested ones.
    pub fn normalize(&mut self) {
        self.template.normalize();
        self.description.normalize();
        if self.collision.kind != Collision::BOX {
            self.collision.bounds = [0; 6];
        }
        if let Some(f) = &mut self.foley {
            f.normalize();
        }
        match &mut self.model {
            Model::None => {}
            Model::Scene { lod, .. } => lod.scene.normalize(),
            Model::Named {
                lod, name, overlay, ..
            } => {
                if let Some(l) = lod {
                    l.scene.normalize();
                }
                name.normalize();
                if let Some((o, _)) = overlay {
                    o.normalize();
                }
            }
        }
        if let Some(s) = &mut self.script {
            s.class.normalize();
        }
        match &mut self.part {
            Part::Actor(a) => a.normalize(),
            Part::Player(a, p) => {
                a.normalize();
                p.name.normalize();
                if let Some(h) = &mut p.head {
                    h.normalize();
                }
            }
            Part::Item(i) | Part::Weapon(i, _) | Part::Armour(i, _) => {
                for (n, _) in &mut i.effects {
                    n.normalize();
                }
            }
            _ => {}
        }
    }
}

impl ActorPart {
    fn normalize(&mut self) {
        if let Some(c) = &mut self.clan {
            c.normalize();
        }
        for e in &mut self.effects {
            e.name.normalize();
            if let Some(s) = &mut e.script {
                s.class.normalize();
            }
        }
        let inv = &mut self.inventory;
        for r in inv.items.iter_mut().chain(
            [&mut inv.held, &mut inv.unarmed, &mut inv.override_weapon]
                .into_iter()
                .filter_map(|s| s.record.as_deref_mut()),
        ) {
            r.normalize();
        }
        for d in &mut self.disciplines {
            d.name.normalize();
        }
        self.selected.normalize();
        if let Some((s, _)) = &mut self.shape {
            s.normalize();
        }
    }
}

/// Reading context: the script length finder and the nesting depth.
pub(crate) struct Ctx<'s> {
    pub scripts: &'s mut dyn ScriptDataLen,
    pub depth: u32,
}

fn opt_name(r: &mut Reader<'_>) -> Result<Option<Name32>, SaveError> {
    Ok(if r.presence()? { Some(r.name()?) } else { None })
}

fn write_opt_name(w: &mut Writer, n: &Option<Name32>) {
    w.presence(n.is_some());
    if let Some(n) = n {
        w.name(n);
    }
}

fn read_instance_script(
    r: &mut Reader<'_>,
    owner: ScriptOwner,
    ctx: &mut Ctx<'_>,
) -> Result<Option<InstanceScript>, SaveError> {
    if !r.presence()? {
        return Ok(None);
    }
    let class: Name32 = r.name()?;
    let instance = r.u32()?;
    let block = ScriptBlock::read(r, &class, owner, ctx.scripts)?;
    Ok(Some(InstanceScript {
        class,
        instance,
        block,
    }))
}

fn write_instance_script(w: &mut Writer, s: &Option<InstanceScript>) {
    w.presence(s.is_some());
    if let Some(s) = s {
        w.name(&s.class);
        w.u32(s.instance);
        s.block.write(w);
    }
}

pub(crate) fn read_pairs(
    r: &mut Reader<'_>,
    what: &'static str,
) -> Result<Vec<(u32, u32)>, SaveError> {
    let n = r.count(what, MAX_LIST)?;
    (0..n).map(|_| Ok((r.u32()?, r.u32()?))).collect()
}

pub(crate) fn write_pairs(w: &mut Writer, p: &[(u32, u32)]) {
    w.count(p.len());
    for &(a, b) in p {
        w.u32(a);
        w.u32(b);
    }
}

impl ThingRecord {
    pub(crate) fn read(r: &mut Reader<'_>, ctx: &mut Ctx<'_>) -> Result<ThingRecord, SaveError> {
        if ctx.depth > MAX_DEPTH {
            return Err(SaveError::Value {
                at: r.pos(),
                what: "item nesting depth",
                value: ctx.depth,
            });
        }
        let at = r.pos();
        let thing_type = r.u32()?;
        if thing_type > thing_type::NONE || thing_type == thing_type::PROJECTILE {
            return Err(SaveError::Value {
                at,
                what: "thing type",
                value: thing_type,
            });
        }
        r.mark(MARK_THING)?;
        let at = r.pos();
        let id = r.u32()?;
        if id == 0 {
            return Err(SaveError::Value {
                at,
                what: "thing id",
                value: 0,
            });
        }
        let template = r.name()?;
        let description = r.name()?;
        let location = r.i32()?;
        let scene_ref = r.i32()?;
        let sector = r.i32()?;
        let pose = r.matrix()?;
        let home_pose = r.matrix()?;
        let expiry = r.u32()?;
        let flags = r.u32()?;
        let draw_flags = r.u32()?;
        let collision = Collision {
            kind: r.u32()?,
            radius: r.f32()?,
            proximity: r.f32()?,
            height: r.f32()?,
            bounds: r.u32s()?,
        };
        let movement = match r.u32()? {
            2 => Movement::Tracker(Box::new(r.u32s()?)),
            3 => Movement::Physics(r.u32s()?),
            k => Movement::Plain(k),
        };
        let at = r.pos();
        let nf = r.i32()?;
        if !(0..=MAX_FRAMES as i32).contains(&nf) {
            return Err(SaveError::Value {
                at,
                what: "frame count",
                value: nf as u32,
            });
        }
        let mut frames = Vec::with_capacity(nf as usize);
        for _ in 0..nf {
            frames.push(Frame {
                angles: r.f32s()?,
                pos: r.f32s()?,
            });
        }
        let foley = opt_name(r)?;
        let scene_index = r.i32()?;
        r.mark(MARK_MODEL)?;
        let at = r.pos();
        let model = match r.u32()? {
            0 => Model::None,
            1 => Model::Scene {
                flags: r.u32()?,
                lod: SceneModelRef {
                    scene: r.name()?,
                    lod_count: r.u32()?,
                    lod_pos: r.u32()?,
                },
                record_pos: r.u32()?,
            },
            2 => {
                let flags = r.u32()?;
                let lod = if r.presence()? {
                    Some(SceneModelRef {
                        scene: r.name()?,
                        lod_count: r.u32()?,
                        lod_pos: r.u32()?,
                    })
                } else {
                    None
                };
                let name = r.name()?;
                let overlay = if r.presence()? {
                    Some((r.name()?, r.u32()?))
                } else {
                    None
                };
                Model::Named {
                    flags,
                    lod,
                    name,
                    overlay,
                }
            }
            k => {
                return Err(SaveError::Value {
                    at,
                    what: "model kind",
                    value: k,
                });
            }
        };
        r.mark(MARK_EMPTY_A)?;
        r.mark(MARK_EMPTY_B)?;
        r.mark(MARK_ATTACHMENTS)?;
        let holder = r.u32()?;
        let na = r.count("attachment count", MAX_LIST)?;
        let mut attached = Vec::with_capacity(na);
        for _ in 0..na {
            attached.push(Attachment {
                thing: r.u32()?,
                flags: r.u32()?,
                bone: r.i32()?,
                offset: r.matrix()?,
            });
        }
        r.mark(MARK_SCRIPT)?;
        let script = read_instance_script(r, ScriptOwner::Thing { thing_type }, ctx)?;
        let part = match thing_type {
            thing_type::ACTOR => Part::Actor(Box::new(ActorPart::read(r, ctx)?)),
            thing_type::PLAYER => {
                let a = ActorPart::read(r, ctx)?;
                r.mark(MARK_PLAYER)?;
                let p = PlayerPart {
                    name: r.name()?,
                    experience_available: r.i32()?,
                    experience_total: r.i32()?,
                    head: opt_name(r)?,
                    reserved: r.array()?,
                    bytes: r.array()?,
                };
                Part::Player(Box::new(a), Box::new(p))
            }
            thing_type::ITEM => Part::Item(ItemPart::read(r)?),
            thing_type::WEAPON => {
                let i = ItemPart::read(r)?;
                r.mark(MARK_WEAPON)?;
                let n = r.u8()?;
                let ammo = (0..n).map(|_| r.i32()).collect::<Result<_, _>>()?;
                Part::Weapon(
                    i,
                    WeaponPart {
                        ammo,
                        current_mode: r.u8()?,
                    },
                )
            }
            thing_type::ARMOUR => {
                let i = ItemPart::read(r)?;
                r.mark(MARK_ARMOUR)?;
                Part::Armour(i, r.u32s()?)
            }
            thing_type::PROP => {
                r.mark(MARK_PROP)?;
                Part::Prop(r.u32s()?)
            }
            thing_type::REGION => {
                r.mark(MARK_REGION)?;
                Part::Region(r.u32()?)
            }
            thing_type::CONTAINER => {
                r.mark(MARK_CONTAINER)?;
                Part::Container(r.u32s()?)
            }
            _ => Part::None,
        };
        Ok(ThingRecord {
            thing_type,
            id,
            template,
            description,
            location,
            scene_ref,
            sector,
            pose,
            home_pose,
            expiry,
            flags,
            draw_flags,
            collision,
            movement,
            frames,
            foley,
            scene_index,
            model,
            holder,
            attached,
            script,
            part,
        })
    }

    pub fn write(&self, w: &mut Writer) {
        w.u32(self.thing_type);
        w.u32(MARK_THING);
        w.u32(self.id);
        w.name(&self.template);
        w.name(&self.description);
        w.i32(self.location);
        w.i32(self.scene_ref);
        w.i32(self.sector);
        w.matrix(&self.pose);
        w.matrix(&self.home_pose);
        w.u32(self.expiry);
        w.u32(self.flags);
        w.u32(self.draw_flags);
        let c = &self.collision;
        w.u32(c.kind);
        w.f32(c.radius);
        w.f32(c.proximity);
        w.f32(c.height);
        w.u32s(&c.bounds);
        w.u32(self.movement.kind());
        match &self.movement {
            Movement::Plain(_) => {}
            Movement::Tracker(s) => w.u32s(&s[..]),
            Movement::Physics(s) => w.u32s(s),
        }
        w.i32(self.frames.len() as i32);
        for f in &self.frames {
            w.f32s(&f.angles);
            w.f32s(&f.pos);
        }
        write_opt_name(w, &self.foley);
        w.i32(self.scene_index);
        w.u32(MARK_MODEL);
        w.u32(self.model.kind());
        match &self.model {
            Model::None => {}
            Model::Scene {
                flags,
                lod,
                record_pos,
            } => {
                w.u32(*flags);
                w.name(&lod.scene);
                w.u32(lod.lod_count);
                w.u32(lod.lod_pos);
                w.u32(*record_pos);
            }
            Model::Named {
                flags,
                lod,
                name,
                overlay,
            } => {
                w.u32(*flags);
                w.presence(lod.is_some());
                if let Some(l) = lod {
                    w.name(&l.scene);
                    w.u32(l.lod_count);
                    w.u32(l.lod_pos);
                }
                w.name(name);
                w.presence(overlay.is_some());
                if let Some((o, f)) = overlay {
                    w.name(o);
                    w.u32(*f);
                }
            }
        }
        w.u32(MARK_EMPTY_A);
        w.u32(MARK_EMPTY_B);
        w.u32(MARK_ATTACHMENTS);
        w.u32(self.holder);
        w.count(self.attached.len());
        for a in &self.attached {
            w.u32(a.thing);
            w.u32(a.flags);
            w.i32(a.bone);
            w.matrix(&a.offset);
        }
        w.u32(MARK_SCRIPT);
        write_instance_script(w, &self.script);
        match &self.part {
            Part::Actor(a) => a.write(w),
            Part::Player(a, p) => {
                a.write(w);
                w.u32(MARK_PLAYER);
                w.name(&p.name);
                w.i32(p.experience_available);
                w.i32(p.experience_total);
                write_opt_name(w, &p.head);
                w.bytes(&p.reserved);
                w.bytes(&p.bytes);
            }
            Part::Item(i) => i.write(w),
            Part::Weapon(i, wp) => {
                i.write(w);
                w.u32(MARK_WEAPON);
                w.u8(wp.ammo.len() as u8);
                w.i32s(&wp.ammo);
                w.u8(wp.current_mode);
            }
            Part::Armour(i, words) => {
                i.write(w);
                w.u32(MARK_ARMOUR);
                w.u32s(words);
            }
            Part::Prop(words) => {
                w.u32(MARK_PROP);
                w.u32s(words);
            }
            Part::Region(f) => {
                w.u32(MARK_REGION);
                w.u32(*f);
            }
            Part::Container(words) => {
                w.u32(MARK_CONTAINER);
                w.u32s(words);
            }
            Part::None => {}
        }
    }
}

impl ItemSlot {
    fn read(r: &mut Reader<'_>, ctx: &mut Ctx<'_>) -> Result<ItemSlot, SaveError> {
        let id = r.u32()?;
        let record = if id != 0 {
            ctx.depth += 1;
            let rec = ThingRecord::read(r, ctx);
            ctx.depth -= 1;
            Some(Box::new(rec?))
        } else {
            None
        };
        Ok(ItemSlot { id, record })
    }

    fn write(&self, w: &mut Writer) {
        w.u32(self.id);
        if self.id != 0
            && let Some(rec) = &self.record
        {
            rec.write(w);
        }
    }
}

impl ActorPart {
    fn read(r: &mut Reader<'_>, ctx: &mut Ctx<'_>) -> Result<ActorPart, SaveError> {
        r.mark(MARK_ACTOR)?;
        let flags = r.u32()?;
        let flags2 = r.u32()?;
        let actor_type = r.u8()?;
        let aura = r.u8()?;
        let treasure_class = r.i32()?;
        let word_a = r.u32()?;
        let l = r.count("aura text length", 1 << 16)?;
        let aura_text = r.bytes(l)?.to_vec();
        let clan = opt_name(r)?;
        let own_description = if flags2 & AF2_OWN_DESCRIPTION != 0 {
            Some(Box::new(r.array()?))
        } else {
            None
        };
        let team = r.u8()?;
        let original_team = r.u8()?;
        let health = r.f32()?;
        let max_health = r.f32()?;
        let walk_speed = r.f32()?;
        let run_speed = r.f32()?;
        let scales = r.f32s()?;
        let experience = r.i32()?;
        let base_stats = r.f32s()?;
        let base_soak = r.f32s()?;
        let stats = r.f32s()?;
        let soak = r.f32s()?;
        let word_b = r.u32()?;
        r.mark(MARK_ACTOR_EMPTY)?;
        r.mark(MARK_EFFECTS)?;
        let ne = r.count("effect count", MAX_LIST)?;
        let mut effects = Vec::with_capacity(ne);
        for i in 0..ne {
            let name = r.name()?;
            let words = r.u32s()?;
            let script = read_instance_script(r, ScriptOwner::Effect { last: i + 1 == ne }, ctx)?;
            effects.push(EffectInstance {
                name,
                words,
                script,
            });
        }
        r.mark(MARK_INVENTORY)?;
        let ni = r.count("item count", MAX_LIST)?;
        let mut items = Vec::with_capacity(ni);
        ctx.depth += 1;
        for _ in 0..ni {
            match ThingRecord::read(r, ctx) {
                Ok(t) => items.push(t),
                Err(e) => {
                    ctx.depth -= 1;
                    return Err(e);
                }
            }
        }
        ctx.depth -= 1;
        let held = ItemSlot::read(r, ctx)?;
        let unarmed = ItemSlot::read(r, ctx)?;
        let override_weapon = ItemSlot::read(r, ctx)?;
        let equipped = r.u32s()?;
        r.mark(MARK_DISCIPLINES)?;
        let nd = r.count("discipline count", MAX_LIST)?;
        let mut disciplines = Vec::with_capacity(nd);
        for _ in 0..nd {
            disciplines.push(Discipline {
                name: r.name()?,
                flags: r.u32()?,
                level: r.i32()?,
                quick_slot: r.i32()?,
                word: r.u32()?,
                instance: r.u32()?,
            });
        }
        let selected = r.name()?;
        r.mark(MARK_INVENTORY)?;
        let shape = if r.presence()? {
            Some((r.name()?, r.u32()?))
        } else {
            None
        };
        Ok(ActorPart {
            flags,
            flags2,
            actor_type,
            aura,
            treasure_class,
            word_a,
            aura_text,
            clan,
            own_description,
            team,
            original_team,
            health,
            max_health,
            walk_speed,
            run_speed,
            scales,
            experience,
            base_stats,
            base_soak,
            stats,
            soak,
            word_b,
            effects,
            inventory: Inventory {
                items,
                held,
                unarmed,
                override_weapon,
                equipped,
            },
            disciplines,
            selected,
            shape,
        })
    }

    fn write(&self, w: &mut Writer) {
        w.u32(MARK_ACTOR);
        w.u32(self.flags);
        w.u32(self.flags2);
        w.u8(self.actor_type);
        w.u8(self.aura);
        w.i32(self.treasure_class);
        w.u32(self.word_a);
        w.count(self.aura_text.len());
        w.bytes(&self.aura_text);
        write_opt_name(w, &self.clan);
        if self.flags2 & AF2_OWN_DESCRIPTION != 0 {
            w.bytes(&self.own_description.as_deref().copied().unwrap_or([0; 80]));
        }
        w.u8(self.team);
        w.u8(self.original_team);
        w.f32(self.health);
        w.f32(self.max_health);
        w.f32(self.walk_speed);
        w.f32(self.run_speed);
        w.f32s(&self.scales);
        w.i32(self.experience);
        w.f32s(&self.base_stats);
        w.f32s(&self.base_soak);
        w.f32s(&self.stats);
        w.f32s(&self.soak);
        w.u32(self.word_b);
        w.u32(MARK_ACTOR_EMPTY);
        w.u32(MARK_EFFECTS);
        w.count(self.effects.len());
        for e in &self.effects {
            w.name(&e.name);
            w.u32s(&e.words);
            write_instance_script(w, &e.script);
        }
        w.u32(MARK_INVENTORY);
        let inv = &self.inventory;
        w.count(inv.items.len());
        for i in &inv.items {
            i.write(w);
        }
        inv.held.write(w);
        inv.unarmed.write(w);
        inv.override_weapon.write(w);
        w.u32s(&inv.equipped);
        w.u32(MARK_DISCIPLINES);
        w.count(self.disciplines.len());
        for d in &self.disciplines {
            w.name(&d.name);
            w.u32(d.flags);
            w.i32(d.level);
            w.i32(d.quick_slot);
            w.u32(d.word);
            w.u32(d.instance);
        }
        w.name(&self.selected);
        w.u32(MARK_INVENTORY);
        w.presence(self.shape.is_some());
        if let Some((n, p)) = &self.shape {
            w.name(n);
            w.u32(*p);
        }
    }
}

impl ItemPart {
    fn read(r: &mut Reader<'_>) -> Result<ItemPart, SaveError> {
        r.mark(MARK_ITEM)?;
        let flags = r.u32()?;
        let amount = r.i32()?;
        let base_cost = r.i32()?;
        let sell_mask = r.u32()?;
        let min_perception = r.i32()?;
        let inventory_pos = r.i32()?;
        let cell = r.i32s()?;
        let restrictions = read_pairs(r, "restriction count")?;
        let n = r.count("item effect count", MAX_LIST)?;
        let mut effects = Vec::with_capacity(n);
        for _ in 0..n {
            effects.push((r.name()?, r.u32s()?));
        }
        Ok(ItemPart {
            flags,
            amount,
            base_cost,
            sell_mask,
            min_perception,
            inventory_pos,
            cell,
            restrictions,
            effects,
        })
    }

    fn write(&self, w: &mut Writer) {
        w.u32(MARK_ITEM);
        w.u32(self.flags);
        w.i32(self.amount);
        w.i32(self.base_cost);
        w.u32(self.sell_mask);
        w.i32(self.min_perception);
        w.i32(self.inventory_pos);
        w.i32s(&self.cell);
        write_pairs(w, &self.restrictions);
        w.count(self.effects.len());
        for (n, words) in &self.effects {
            w.name(n);
            w.u32s(words);
        }
    }
}
