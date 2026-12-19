//! The 109 natives of `CodexThing`, as thin adapters over the game systems.
//!
//! Three layers:
//! * **Port** ([`ThingPort`]): what the natives need from the game systems, one call per operation. The game
//!   layer implements it (`vtm_game::services::thing`: one service trait per system and a forwarding adapter; the
//!   world in M5; items, combat, particles and lights in M6) and installs it per thread with [`install`].
//! * **Native rules** (the methods of [`ThingNatives`], one per native, Rust types): receiver resolution and the
//!   unknown-thing results, string and array arguments, argument checks, old-value results,
//!   the "wrong kind of thing" results, and the per-native rules that need no system state of their own.
//! * **JNI shims** (private): read the receiver's `guid` and the arguments, call the rule, build the Java result, all
//!   inside [`guarded`] (jvm_host §8.3). [`native`] gives the shim of a declared native for registration.
//!
//! Every thing id is a [`Guid`]; 0 never names a thing. Flags and other bit sets are Java `int`s, kept as `i32`.

use std::cell::RefCell;
use std::ffi::{CStr, c_void};
use std::ptr;
use std::rc::Rc;

use jni::sys::{self, jboolean, jclass, jfloat, jint, jobject};

use crate::bridge::record::{self, Call, Receiver, Typed, Val};
use crate::bridge::{Guid, java};
use crate::events::host::with_current;
use crate::events::{Arg, Callback, Event, Target};
use crate::host::{Jni, NativeDecl, guarded};

/// (x, y, z), (pitch, roll, yaw) or (r, g, b).
pub type Vec3 = [f32; 3];

/// String results of §14.
pub const ERR_BAD_THING: &str = "***ERR:Bad Thing***";
pub const ERR_BAD_DYNALIGHT: &str = "***ERR:Bad DynaLight***";
pub const ERR_BAD_MATERIAL: &str = "***ERR:Bad Material***";
pub const ERR_EMITTER_NAME: &str = "***ERR:EmitterName***";
pub const ERR_NO_FLOOR: &str = "***ERR:No Floor***";
pub const ERR_NO_MATERIAL: &str = "***ERR:No Material***";

/// Thing flags the natives read or write (`Codex.THING_FLAG_*`, §5).
pub const THING_FLAG_DYNALIGHT: i32 = 0x80;
pub const THING_FLAG_NOSCATTER: i32 = 0x8000;
pub const THING_FLAG_SILENT: i32 = 0x40000;
pub const THING_FLAG_REMOVE: i32 = 0x0100_0000;
pub const THING_FLAG_FRAMESMODIFIED: i32 = 0x4000_0000;

/// Move kinds (`Codex.THING_MOVE_*`, §6.1).
pub const MOVE_NONE: i32 = 0;
pub const MOVE_WALK: i32 = 1;
pub const MOVE_TRACK: i32 = 2;
pub const MOVE_PHYSICS: i32 = 3;

/// Emitter types by `game.npd` type word.
pub const EMITTER_GAS: i32 = 1;
pub const EMITTER_FIRE: i32 = 2;
pub const EMITTER_LIQUID: i32 = 3;

/// `SpawnThingNear` flag bit: no overlap test.
pub const SPAWN_NEAR_NO_OVERLAP: i32 = 0x8;

/// String arguments are cut after this many bytes.
pub const NAME_BYTES: usize = 31;

/// A string argument cut after its first 31 bytes.
pub fn cut_name(s: &str) -> String {
    let b = s.as_bytes();
    String::from_utf8_lossy(&b[..b.len().min(NAME_BYTES)]).into_owned()
}

/// The first three elements of a `float[]` argument, bit for bit; `None` for `null` or fewer than three.
pub fn vec3(a: Option<&[f32]>) -> Option<Vec3> {
    match a {
        Some([x, y, z, ..]) => Some([*x, *y, *z]),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Service traits.

/// The two thing lists of §3.3, both newest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThingList {
    /// The things of the receiver's sector.
    Sector,
    /// The things of the receiver's location.
    World,
}

/// A step of a list walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Walk {
    /// The first thing of the list the receiver is in.
    First,
    /// The thing after the receiver.
    Next,
    /// The thing before the receiver.
    Prev,
}

/// What the `CodexThing` natives need from the game: one call per operation of the systems behind them.
/// The natives make a call only in the cases they leave to a system (unknown receivers, argument checks,
/// old-value results and the "wrong kind of thing" results are theirs, §1, §14). The game layer implements it
/// (`vtm_game::services::thing::ServicesPort`, forwarding to one service trait per system).
pub trait ThingPort {
    // ---- thing registry, string tables, chronicle (service trait `ThingRegistry` in the game layer)
    /// Whether a thing with this id exists: also a removed thing until it is deleted at its next update.
    fn exists(&self, thing: Guid) -> bool;
    /// `Codex.THING_TYPE_*`.
    fn thing_type(&self, thing: Guid) -> i32;
    /// The template name as the template file writes it.
    fn template_name(&self, thing: Guid) -> String;
    /// The thing's description id, `None` without one.
    fn description_id(&self, thing: Guid) -> Option<String>;
    /// Set the description id (already cut to 31 bytes); from now on it names the thing (GetName, hover caption).
    fn set_description_id(&self, thing: Guid, id: &str);
    /// The text of a string-table id; `None` when the tables do not have it.
    fn string_text(&self, id: &str) -> Option<String>;
    /// The location index of the thing's location; `None` in no location.
    fn location_num(&self, thing: Guid) -> Option<i32>;
    /// The index of the thing's sector in the level's sector list; `None` in no sector.
    fn sector(&self, thing: Guid) -> Option<i32>;
    /// One step of a list walk: the id found, 0 at the end, for an empty list or when the thing is in no
    /// sector / location.
    fn walk(&self, thing: Guid, list: ThingList, step: Walk) -> Guid;
    /// Create a thing of the template at `at` and bring it alive; 0 when nothing is created.
    fn spawn(&self, at: Guid, template: &str) -> Guid;
    /// Create a thing of the template next to `near`;
    /// `overlap_test` is false when flag bit 0x8 was given. 0 when nothing is created (a failed placement discards
    /// the thing completely).
    fn spawn_near(&self, near: Guid, template: &str, distance: f32, overlap_test: bool) -> Guid;
    /// Mark the thing removed and do the immediate work of §4.3 (sets THING_FLAG_REMOVE; revision 4: the running
    /// conversation ends, aborted, only when the thing is its `npc` argument).
    fn remove(&self, thing: Guid);
    /// Expiry time (game clock, ms; 0 never), §4.3.
    fn expire_time(&self, thing: Guid) -> i32;
    fn set_expire_time(&self, thing: Guid, ms: i32);
    /// Thing flags.
    fn thing_flags(&self, thing: Guid) -> i32;
    fn set_thing_flags(&self, thing: Guid, flags: i32);
    /// Reported angles (pitch, roll, yaw), `load` §8.2.
    fn orientation(&self, thing: Guid) -> Vec3;
    /// Rebuild the matrix from angles and the current position.
    fn set_orientation(&self, thing: Guid, angles: Vec3);
    /// Make the rotation the pure heading rotation facing the horizontal direction (dx, dy), not both 0 (§6.2
    /// `LookAtThing` / `LookAtPos`).
    fn set_heading(&self, thing: Guid, dx: f32, dy: f32);

    // ---- party and cast (service trait `PartyCast` in the game layer)
    /// The id of the thing with this cast id (already cut to 31 bytes; ASCII case ignored), the party list first, then
    /// the location's cast list; 0 when none.
    fn cast_lookup(&self, cast_id: &str) -> Guid;

    // ---- movement, collision, trackers (service trait `Movement` in the game layer)
    fn move_kind(&self, thing: Guid) -> i32;
    /// Change only the kind.
    fn set_move_kind(&self, thing: Guid, kind: i32);
    fn collide_type(&self, thing: Guid) -> i32;
    fn set_collide_type(&self, thing: Guid, shape: i32);
    fn collide_radius(&self, thing: Guid) -> f32;
    fn set_collide_radius(&self, thing: Guid, r: f32);
    fn collide_height(&self, thing: Guid) -> f32;
    fn set_collide_height(&self, thing: Guid, h: f32);
    fn position(&self, thing: Guid) -> Vec3;
    /// Move at once, orientation kept, sector updated, no collision.
    fn set_position(&self, thing: Guid, pos: Vec3);
    /// Velocity and rotation velocity of the physics state.
    fn velocity(&self, thing: Guid) -> Vec3;
    fn set_velocity(&self, thing: Guid, v: Vec3);
    fn rot_velocity(&self, thing: Guid) -> Vec3;
    fn set_rot_velocity(&self, thing: Guid, w: Vec3);
    /// Physics flags of the physics state.
    fn physics_flags(&self, thing: Guid) -> i32;
    fn set_physics_flags(&self, thing: Guid, flags: i32);
    /// A walk or track move (including a relative rotation) is in progress.
    fn move_in_progress(&self, thing: Guid) -> bool;
    /// End a walk or track move where the thing stands.
    fn stop_move(&self, thing: Guid);
    fn num_frames(&self, thing: Guid) -> i32;
    /// Frame `index` (0 ≤ index < [`ThingPort::num_frames`]).
    fn frame(&self, thing: Guid, index: i32) -> Frame;
    fn set_frame_position(&self, thing: Guid, index: i32, pos: Vec3);
    fn set_frame_angles(&self, thing: Guid, index: i32, angles: Vec3);
    /// Replace the whole frame list (empty: no frames).
    fn set_frames(&self, thing: Guid, frames: Vec<Frame>);
    /// Reset the movement state to rest: no move, current and goal frame 0, zero velocity,
    /// rotation velocity and physics flags, the tracker's angle state (0, 0, 0).
    fn reset_movement(&self, thing: Guid);
    /// The tracker's current / goal frame.
    fn cur_frame(&self, thing: Guid) -> i32;
    fn goal_frame(&self, thing: Guid) -> i32;
    /// Start a track move.
    fn move_to_frame(&self, thing: Guid, frame: i32, speed: f32);
    /// Start a relative rotation by `amounts` (degrees in total) about `pivot` over `seconds` (> 0) of game
    /// time; `arrived` names `frame`.
    fn rotate_about(&self, thing: Guid, frame: i32, pivot: Vec3, amounts: Vec3, seconds: f32);

    // ---- combat: projectiles (M6) (service trait `Projectiles` in the game layer)
    /// Fire a projectile of the template from the shooter (`offset` in the shooter's axes); its id, 0 when the
    /// template is unknown or not a projectile.
    fn fire(&self, shooter: Guid, template: &str, aim: Aim, offset: Vec3) -> Guid;

    // ---- items: treasure (M6) (service trait `Items` in the game layer)
    /// Roll and place an item of the class (0..=255) at the thing; its id or 0 (revision 4: draws of the game's shared
    /// treasure generator, `items` §8.1).
    fn spawn_treasure(&self, at: Guid, class: i32, force: bool) -> Guid;

    // ---- render model and render flags (service trait `RenderModel` in the game layer)
    fn has_model(&self, thing: Guid) -> bool;
    /// The bone count of the thing's model (only asked when it has one).
    fn bone_count(&self, thing: Guid) -> i32;
    fn render_flags(&self, thing: Guid) -> i32;
    fn set_render_flags(&self, thing: Guid, flags: i32);
    /// Replace the model (name cut to 31 bytes, extension rule and bone check of §9.1); false when the old one stays.
    fn set_model(&self, thing: Guid, model: &str) -> bool;
    /// Alpha (already clamped to 0..1) at once (`ms` 0) or as a ramp over `ms` milliseconds.
    fn set_alpha(&self, thing: Guid, alpha: f32, ms: f32);
    /// Draw scale per axis (already clamped to 0.01..50), at once (`seconds` < 0) or as a ramp.
    fn set_scale(&self, thing: Guid, scale: Vec3, seconds: f32);
    /// A shell.
    fn set_shell(&self, thing: Guid, material: &str, flags: i32, from: f32, to: f32, seconds: f32);
    fn end_shell(&self, thing: Guid);

    // ---- animation (service trait `Animation` in the game layer)
    /// A script motion request with motion 1..=257 and speed ≠ 0 on a thing with a model: the
    /// play time in ms, or −1.
    fn play_motion(&self, thing: Guid, motion: i32, base: bool, speed: f32) -> i32;
    fn stop_motion(&self, thing: Guid);
    fn stop_action(&self, thing: Guid);
    fn set_frozen(&self, thing: Guid, frozen: bool);
    /// The bone index and offset of the first `tag` line (1..=43) of the thing's motion set; `None` without.
    fn find_tag(&self, thing: Guid, tag: i32) -> Option<(i32, Vec3)>;

    // ---- attachments (service trait `Attachments` in the game layer)
    /// The parent, 0 when not attached.
    fn parent(&self, thing: Guid) -> Guid;
    /// The direct children, newest first.
    fn children(&self, thing: Guid) -> Vec<Guid>;
    /// Make the link (all checks done; bone −1 or a valid bone of the parent's model).
    fn attach(&self, parent: Guid, child: Guid, bone: i32, offset: Vec3, flags: i32);
    /// End the child's link (AUTOREMOVE removes it).
    fn detach(&self, child: Guid);

    // ---- dynamic lights (only asked for a thing with a light) (service trait `DynamicLights` in the game layer)
    fn has_light(&self, thing: Guid) -> bool;
    fn create_light(&self, thing: Guid, light: NewLight);
    fn remove_light(&self, thing: Guid);
    fn intensity(&self, thing: Guid) -> f32;
    fn set_intensity(&self, thing: Guid, v: f32);
    fn radius(&self, thing: Guid) -> f32;
    fn set_radius(&self, thing: Guid, v: f32);
    fn colour(&self, thing: Guid) -> Vec3;
    fn set_colour(&self, thing: Guid, rgb: Vec3);
    /// The splat material's name, `None` for a light without material.
    fn material(&self, thing: Guid) -> Option<String>;
    /// Look the material up (unknown: the default material); false only when even that fails (old kept).
    fn set_material(&self, thing: Guid, name: &str) -> bool;
    fn style(&self, thing: Guid) -> i32;
    fn set_style(&self, thing: Guid, style: i32);

    // ---- particle emitters; member calls only for an emitter with a member of its type (game trait `Particles`)
    /// The emitter's type (1..=14 by type word), `None` without emitter.
    fn emitter_kind(&self, thing: Guid) -> Option<i32>;
    /// The emitter definition's name (lower case).
    fn emitter_name(&self, thing: Guid) -> String;
    fn int_member(&self, thing: Guid, m: IntMember) -> i32;
    fn set_int_member(&self, thing: Guid, m: IntMember, v: i32);
    fn float_member(&self, thing: Guid, m: FloatMember) -> f32;
    fn set_float_member(&self, thing: Guid, m: FloatMember, v: f32);
    fn colour_member(&self, thing: Guid, m: ColourMember) -> u32;
    fn set_colour_member(&self, thing: Guid, m: ColourMember, argb: u32);
    /// The hidden state.
    fn set_hidden(&self, thing: Guid, hidden: bool);

    // ---- sound (foley) and level surfaces (service trait `SoundSurfaces` in the game layer)
    /// Make the set file the thing's foley set (name cut to 31 bytes); false when it stays as it was.
    fn set_foley(&self, thing: Guid, set: &str) -> bool;
    /// Play event 0..=150 of the thing's foley set (not SILENT): a non-zero handle, or 0 (revision 4: with n > 1
    /// entries one C-library draw r picks entry r mod n from the event's last line; `services::thing::foley_entry` of
    /// the game crate).
    fn play_foley(&self, thing: Guid, event: i32) -> i32;
    fn surface(&self, thing: Guid) -> Surface;

    // ---- script host (service trait `ThingScripts` in the game layer)
    /// Deliver `triggered` to the thing's script and its capturers, synchronously (contract §6.5).
    fn trigger(&self, thing: Guid, triggerer: i32, trigger_id: i32, params: [f32; 4]);
    /// Drop every capture link of the thing, no callback.
    fn release_all_captures(&self, thing: Guid);
}

/// One track frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub position: Vec3,
    /// Euler angles (pitch, roll, yaw) as stored.
    pub angles: Vec3,
}

/// What a projectile is fired at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    Thing(Guid),
    Pos(Vec3),
}

/// A new dynamic light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NewLight {
    pub colour: Vec3,
    pub intensity: f32,
    pub radius: f32,
    pub style: i32,
    pub material: &'static str,
}

/// The light `AllocateDynamicLight` gives.
pub const ALLOCATED_LIGHT: NewLight = NewLight {
    colour: [255.0, 255.0, 255.0],
    intensity: 200.0,
    radius: 200.0,
    style: 0,
    material: "lightblob",
};

/// Integer emitter members.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntMember {
    /// `birthrate`.
    BirthRate,
    /// `lifespan`.
    Lifespan,
    /// `numgroups` (liquid).
    NumGroups,
    /// `mingroup` (liquid).
    MinGroup,
    /// `maxgroup` (liquid).
    MaxGroup,
}

/// Float emitter members, one per `game.npd` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FloatMember {
    StartSize,
    MinDist,
    MaxDist,
    Drag,
    Gravity,
    Turbulence,
    GrowthRate,
    Cohesion,
    SizeVariance,
    VelocityVariance,
    GroupCohesion,
}

/// Colour emitter members.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColourMember {
    Start,
    End,
}

/// The floor material under a thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Surface {
    /// The thing never had a standing polygon.
    NoFloor,
    /// The polygon has no material.
    NoMaterial,
    /// The material name as the level's table writes it.
    Named(String),
}

/// [`ThingPort::trigger`] through the script host of this thread: `triggered(thing, triggerer, triggerId, p0..p3,
/// captureId)` to `thing+cap` (contract §6.1: a thing without its own script delivers to no capturer), exceptions
/// cleared after the delivery. Without a host nothing is delivered.
pub fn deliver_triggered(thing: Guid, triggerer: i32, trigger_id: i32, params: [f32; 4]) {
    let ev = Event {
        callback: Callback::Triggered,
        target: Target::Thing(thing),
        args: vec![
            Arg::Int(thing),
            Arg::Int(triggerer),
            Arg::Int(trigger_id),
            Arg::Float(params[0]),
            Arg::Float(params[1]),
            Arg::Float(params[2]),
            Arg::Float(params[3]),
        ],
    };
    let _ = with_current(|h| h.deliver(&ev));
}

/// The `CodexThing` natives over a port: one method per native (spec order), Rust types in and out.
#[derive(Clone)]
pub struct ThingNatives {
    port: Rc<dyn ThingPort>,
}

thread_local! {
    static PORT: RefCell<Option<ThingNatives>> = const { RefCell::new(None) };
}

/// Install the port the natives of this thread use (the VM's thread, jvm_host §12); returns the previous one.
pub fn install(port: Rc<dyn ThingPort>) -> Option<Rc<dyn ThingPort>> {
    PORT.with(|s| s.borrow_mut().replace(ThingNatives::new(port)))
        .map(|n| n.port)
}

/// Remove the port of this thread; the natives then fail with their zero value (jvm_host §8.3 rule 1).
pub fn uninstall() -> Option<Rc<dyn ThingPort>> {
    PORT.with(|s| s.borrow_mut().take()).map(|n| n.port)
}

/// Run `f` with the installed port. No borrow is held while `f` runs, so natives nest (contract §6.5).
fn with_services<T>(f: impl FnOnce(&ThingNatives) -> T) -> Result<T, &'static str> {
    let n = PORT
        .with(|s| s.borrow().clone())
        .ok_or("no CodexThing port installed on this thread")?;
    Ok(f(&n))
}

// ---------------------------------------------------------------------------------------------------------------------
// Emitter member ids.

/// The `int` member of an emitter type for a member id.
fn int_member_of(kind: i32, id: i32) -> Option<IntMember> {
    match (id, kind) {
        (1, _) => Some(IntMember::BirthRate),
        (2, _) => Some(IntMember::Lifespan),
        (60, EMITTER_LIQUID) => Some(IntMember::NumGroups),
        (61, EMITTER_LIQUID) => Some(IntMember::MinGroup),
        (62, EMITTER_LIQUID) => Some(IntMember::MaxGroup),
        _ => None,
    }
}

/// A float member id of an emitter type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FloatId {
    Member(FloatMember),
    /// Liquid 560 / 561: a set is accepted and stores nothing, a get gives −1.
    Unstored,
}

fn float_member_of(kind: i32, id: i32) -> Option<FloatId> {
    use FloatMember as F;
    let m = match (id, kind) {
        (500, _) => F::StartSize,
        (501, _) => F::MinDist,
        (502, _) => F::MaxDist,
        (520, EMITTER_GAS) => F::Drag,
        (521, EMITTER_GAS) => F::Gravity,
        (522, EMITTER_GAS) => F::Turbulence,
        (523, EMITTER_GAS) => F::GrowthRate,
        (540, EMITTER_FIRE) => F::Turbulence,
        (560 | 561, EMITTER_LIQUID) => return Some(FloatId::Unstored),
        (562, EMITTER_LIQUID) => F::Gravity,
        (563, EMITTER_LIQUID) => F::Cohesion,
        (564, EMITTER_LIQUID) => F::SizeVariance,
        (565, EMITTER_LIQUID) => F::VelocityVariance,
        (566, EMITTER_LIQUID) => F::GroupCohesion,
        _ => return None,
    };
    Some(FloatId::Member(m))
}

fn colour_member_of(id: i32) -> Option<ColourMember> {
    match id {
        1000 => Some(ColourMember::Start),
        1001 => Some(ColourMember::End),
        _ => None,
    }
}

/// One colour component of `SetEmitterVectorMember`: rounded to the nearest integer, ties to even, then clamped to
/// 0..=255.
fn colour_byte(v: f32) -> u32 {
    let r = v.round_ties_even();
    if r.is_nan() {
        0
    } else {
        r.clamp(0.0, 255.0) as u32
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The native rules, one method per native (spec order).

const ZERO3: Vec3 = [0.0; 3];

#[allow(clippy::too_many_arguments)]
impl ThingNatives {
    /// The natives over `port`.
    pub fn new(port: Rc<dyn ThingPort>) -> ThingNatives {
        ThingNatives { port }
    }

    /// The port.
    pub fn port(&self) -> &Rc<dyn ThingPort> {
        &self.port
    }

    /// §1.1: the thing is known (0 never names one).
    pub fn known(&self, t: Guid) -> bool {
        t != 0 && self.port.exists(t)
    }

    fn add_thing_flags(&self, t: Guid, bits: i32) {
        let f = self.port.thing_flags(t);
        self.port.set_thing_flags(t, f | bits);
    }

    fn clear_thing_flag_bits(&self, t: Guid, bits: i32) {
        let f = self.port.thing_flags(t);
        self.port.set_thing_flags(t, f & !bits);
    }

    // ---- §3.1

    pub fn guid_from_cast_id(&self, cast_id: Option<&str>) -> Guid {
        let Some(c) = cast_id else { return 0 };
        let g = self.port.cast_lookup(&cut_name(c));
        // I: a cast entry whose thing is gone gives 0.
        if self.known(g) { g } else { 0 }
    }

    // ---- §3.2

    pub fn get_thing_type(&self, t: Guid) -> i32 {
        if !self.known(t) {
            return -1;
        }
        self.port.thing_type(t)
    }

    pub fn get_template_name(&self, t: Guid) -> String {
        if !self.known(t) {
            return ERR_BAD_THING.into();
        }
        self.port.template_name(t)
    }

    pub fn get_name(&self, t: Guid) -> String {
        if !self.known(t) {
            return ERR_BAD_THING.into();
        }
        match self.port.description_id(t) {
            Some(id) => self.port.string_text(&id).unwrap_or(id),
            None => self.port.template_name(t),
        }
    }

    pub fn get_description_id(&self, t: Guid) -> String {
        if !self.known(t) {
            return ERR_BAD_THING.into();
        }
        self.port
            .description_id(t)
            .unwrap_or_else(|| ERR_BAD_THING.into())
    }

    pub fn set_description_id(&self, t: Guid, id: Option<&str>) -> bool {
        let Some(id) = id else { return false };
        if !self.known(t) {
            return false;
        }
        self.port.set_description_id(t, &cut_name(id));
        true
    }

    pub fn get_location_num(&self, t: Guid) -> i32 {
        if !self.known(t) {
            return -1;
        }
        self.port.location_num(t).unwrap_or(-1)
    }

    pub fn get_sector(&self, t: Guid) -> i32 {
        if !self.known(t) {
            return 0;
        }
        self.port.sector(t).unwrap_or(0)
    }

    // ---- §3.3

    fn walk(&self, t: Guid, list: ThingList, step: Walk) -> Guid {
        if !self.known(t) {
            return 0;
        }
        self.port.walk(t, list, step)
    }

    pub fn first_in_sector(&self, t: Guid) -> Guid {
        self.walk(t, ThingList::Sector, Walk::First)
    }

    pub fn next_in_sector(&self, t: Guid) -> Guid {
        self.walk(t, ThingList::Sector, Walk::Next)
    }

    pub fn prev_in_sector(&self, t: Guid) -> Guid {
        self.walk(t, ThingList::Sector, Walk::Prev)
    }

    pub fn first_in_world(&self, t: Guid) -> Guid {
        self.walk(t, ThingList::World, Walk::First)
    }

    pub fn next_in_world(&self, t: Guid) -> Guid {
        self.walk(t, ThingList::World, Walk::Next)
    }

    pub fn prev_in_world(&self, t: Guid) -> Guid {
        self.walk(t, ThingList::World, Walk::Prev)
    }

    // ---- §4.1, §4.2

    pub fn spawn_thing(&self, t: Guid, template: Option<&str>) -> Guid {
        let Some(template) = template else { return 0 };
        if !self.known(t) {
            return 0;
        }
        self.port.spawn(t, &cut_name(template))
    }

    pub fn spawn_thing_near(
        &self,
        t: Guid,
        template: Option<&str>,
        distance: f32,
        flags: i32,
    ) -> Guid {
        let Some(template) = template else { return 0 };
        if !self.known(t) {
            return 0;
        }
        let overlap_test = flags & SPAWN_NEAR_NO_OVERLAP == 0;
        self.port
            .spawn_near(t, &cut_name(template), distance, overlap_test)
    }

    pub fn spawn_treasure(&self, t: Guid, class: i32, force: bool) -> Guid {
        if !self.known(t) || !(0..=255).contains(&class) {
            return 0;
        }
        self.port.spawn_treasure(t, class, force)
    }

    // ---- §4.3

    pub fn remove(&self, t: Guid) -> bool {
        if !self.known(t) {
            return false;
        }
        // A second Remove before the deletion changes nothing.
        if self.port.thing_flags(t) & THING_FLAG_REMOVE == 0 {
            self.port.remove(t);
        }
        true
    }

    pub fn get_expire_time(&self, t: Guid) -> i32 {
        if !self.known(t) {
            return 0;
        }
        self.port.expire_time(t)
    }

    pub fn set_expire_time(&self, t: Guid, ms: i32) -> i32 {
        if !self.known(t) {
            return 0;
        }
        let old = self.port.expire_time(t);
        self.port.set_expire_time(t, ms);
        old
    }

    // ---- §4.4

    pub fn release_all_captures(&self, t: Guid) {
        if self.known(t) {
            self.port.release_all_captures(t);
        }
    }

    pub fn trigger(
        &self,
        t: Guid,
        triggerer: i32,
        id: i32,
        p0: f32,
        p1: f32,
        p2: f32,
        p3: f32,
    ) -> bool {
        if !self.known(t) {
            return false;
        }
        self.port.trigger(t, triggerer, id, [p0, p1, p2, p3]);
        true
    }

    // ---- §5

    pub fn get_thing_flags(&self, t: Guid) -> i32 {
        if !self.known(t) {
            return 0;
        }
        self.port.thing_flags(t)
    }

    pub fn set_thing_flags(&self, t: Guid, mask: i32) -> i32 {
        if !self.known(t) {
            return 0;
        }
        let old = self.port.thing_flags(t);
        self.port.set_thing_flags(t, old | mask);
        old
    }

    pub fn clear_thing_flags(&self, t: Guid, mask: i32) -> i32 {
        if !self.known(t) {
            return 0;
        }
        let old = self.port.thing_flags(t);
        self.port.set_thing_flags(t, old & !mask);
        old
    }

    pub fn get_render_flags(&self, t: Guid) -> i32 {
        if !self.known(t) {
            return 0;
        }
        self.port.render_flags(t)
    }

    pub fn set_render_flags(&self, t: Guid, mask: i32) -> i32 {
        if !self.known(t) {
            return 0;
        }
        let old = self.port.render_flags(t);
        self.port.set_render_flags(t, old | mask);
        old
    }

    pub fn clear_render_flags(&self, t: Guid, mask: i32) -> i32 {
        if !self.known(t) {
            return 0;
        }
        let old = self.port.render_flags(t);
        self.port.set_render_flags(t, old & !mask);
        old
    }

    fn is_physics(&self, t: Guid) -> bool {
        self.known(t) && self.port.move_kind(t) == MOVE_PHYSICS
    }

    pub fn get_physics_flags(&self, t: Guid) -> i32 {
        if !self.is_physics(t) {
            return 0;
        }
        self.port.physics_flags(t)
    }

    pub fn set_physics_flags(&self, t: Guid, mask: i32) -> i32 {
        if !self.is_physics(t) {
            return 0;
        }
        let old = self.port.physics_flags(t);
        self.port.set_physics_flags(t, old | mask);
        old
    }

    pub fn clear_physics_flags(&self, t: Guid, mask: i32) -> i32 {
        if !self.is_physics(t) {
            return 0;
        }
        let old = self.port.physics_flags(t);
        self.port.set_physics_flags(t, old & !mask);
        old
    }

    // ---- §6.1

    pub fn get_move_type(&self, t: Guid) -> i32 {
        if !self.known(t) {
            return -1;
        }
        self.port.move_kind(t)
    }

    pub fn set_move_type(&self, t: Guid, kind: i32) -> i32 {
        if !self.known(t) || !(MOVE_NONE..=MOVE_PHYSICS).contains(&kind) {
            return -1;
        }
        let old = self.port.move_kind(t);
        self.port.set_move_kind(t, kind);
        old
    }

    pub fn get_collide_type(&self, t: Guid) -> i32 {
        if !self.known(t) {
            return -1;
        }
        self.port.collide_type(t)
    }

    pub fn set_collide_type(&self, t: Guid, shape: i32) -> i32 {
        if !self.known(t) || !(0..=3).contains(&shape) {
            return -1;
        }
        let old = self.port.collide_type(t);
        self.port.set_collide_type(t, shape);
        old
    }

    pub fn get_collide_radius(&self, t: Guid) -> f32 {
        if !self.known(t) {
            return -1.0;
        }
        self.port.collide_radius(t)
    }

    pub fn set_collide_radius(&self, t: Guid, r: f32) -> f32 {
        // NaN and negative values fail.
        if !self.known(t) || r.is_nan() || r < 0.0 {
            return -1.0;
        }
        let old = self.port.collide_radius(t);
        self.port.set_collide_radius(t, r);
        old
    }

    pub fn get_collide_height(&self, t: Guid) -> f32 {
        if !self.known(t) {
            return -1.0;
        }
        self.port.collide_height(t)
    }

    pub fn set_collide_height(&self, t: Guid, h: f32) -> f32 {
        if !self.known(t) || h.is_nan() || h < 0.0 {
            return -1.0;
        }
        let old = self.port.collide_height(t);
        self.port.set_collide_height(t, h);
        old
    }

    // ---- §6.2

    pub fn get_position(&self, t: Guid) -> Vec3 {
        if !self.known(t) {
            return ZERO3;
        }
        self.port.position(t)
    }

    pub fn set_position(&self, t: Guid, pos: Option<&[f32]>) -> bool {
        let Some(p) = vec3(pos) else { return false };
        if !self.known(t) {
            return false;
        }
        self.port.set_position(t, p);
        true
    }

    pub fn get_orientation(&self, t: Guid) -> Vec3 {
        if !self.known(t) {
            return ZERO3;
        }
        self.port.orientation(t)
    }

    pub fn set_orientation(&self, t: Guid, angles: Option<&[f32]>) -> bool {
        let Some(a) = vec3(angles) else { return false };
        if !self.known(t) {
            return false;
        }
        self.port.set_orientation(t, a);
        true
    }

    /// Turn towards a target position, horizontally; nothing when the target is straight above or below.
    fn look_at(&self, t: Guid, target: Vec3) {
        let p = self.port.position(t);
        let (dx, dy) = (target[0] - p[0], target[1] - p[1]);
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        self.port.set_heading(t, dx, dy);
    }

    pub fn look_at_thing(&self, t: Guid, other: Guid) -> bool {
        if !self.known(t) || !self.known(other) {
            return false;
        }
        let target = self.port.position(other);
        self.look_at(t, target);
        true
    }

    pub fn look_at_pos(&self, t: Guid, pos: Option<&[f32]>) -> bool {
        let Some(p) = vec3(pos) else { return false };
        if !self.known(t) {
            return false;
        }
        self.look_at(t, p);
        true
    }

    // ---- §6.3

    pub fn get_velocity(&self, t: Guid) -> Vec3 {
        if !self.is_physics(t) {
            return ZERO3;
        }
        self.port.velocity(t)
    }

    pub fn set_velocity(&self, t: Guid, v: Option<&[f32]>) -> bool {
        let Some(v) = vec3(v) else { return false };
        if !self.is_physics(t) {
            return false;
        }
        self.port.set_velocity(t, v);
        true
    }

    pub fn get_rot_velocity(&self, t: Guid) -> Vec3 {
        if !self.is_physics(t) {
            return ZERO3;
        }
        self.port.rot_velocity(t)
    }

    pub fn set_rot_velocity(&self, t: Guid, w: Option<&[f32]>) -> bool {
        let Some(w) = vec3(w) else { return false };
        if !self.is_physics(t) {
            return false;
        }
        self.port.set_rot_velocity(t, w);
        true
    }

    pub fn is_moving(&self, t: Guid) -> bool {
        if !self.known(t) {
            return false;
        }
        match self.port.move_kind(t) {
            MOVE_WALK | MOVE_TRACK => self.port.move_in_progress(t),
            MOVE_PHYSICS => {
                let v = self.port.velocity(t);
                let w = self.port.rot_velocity(t);
                // A NaN component does not count as above.
                v.iter().chain(&w).any(|c| c.abs() > 0.001)
            }
            _ => false,
        }
    }

    pub fn stop(&self, t: Guid) -> bool {
        if !self.known(t) {
            return false;
        }
        match self.port.move_kind(t) {
            MOVE_WALK | MOVE_TRACK => {
                if self.port.move_in_progress(t) {
                    self.port.stop_move(t);
                }
            }
            MOVE_PHYSICS => self.port.set_velocity(t, ZERO3),
            _ => {}
        }
        true
    }

    // ---- §7

    pub fn get_num_frames(&self, t: Guid) -> i32 {
        if !self.known(t) {
            return -1;
        }
        self.port.num_frames(t)
    }

    fn tracker_frame(&self, t: Guid, f: impl FnOnce(&dyn ThingPort) -> i32) -> i32 {
        if !self.known(t) {
            return -1;
        }
        if self.port.move_kind(t) != MOVE_TRACK {
            return 0;
        }
        f(self.port.as_ref())
    }

    pub fn get_cur_frame(&self, t: Guid) -> i32 {
        self.tracker_frame(t, |m| m.cur_frame(t))
    }

    pub fn get_goal_frame(&self, t: Guid) -> i32 {
        self.tracker_frame(t, |m| m.goal_frame(t))
    }

    /// A known thing and a frame index in range.
    fn frame_ok(&self, t: Guid, index: i32) -> bool {
        self.known(t) && index >= 0 && index < self.port.num_frames(t)
    }

    pub fn get_frame_position(&self, t: Guid, index: i32) -> Vec3 {
        if !self.frame_ok(t, index) {
            return ZERO3;
        }
        self.port.frame(t, index).position
    }

    pub fn get_frame_orientation(&self, t: Guid, index: i32) -> Vec3 {
        if !self.frame_ok(t, index) {
            return ZERO3;
        }
        self.port.frame(t, index).angles
    }

    pub fn set_frame_position(&self, t: Guid, index: i32, pos: Option<&[f32]>) -> bool {
        let Some(p) = vec3(pos) else { return false };
        if !self.frame_ok(t, index) {
            return false;
        }
        self.port.set_frame_position(t, index, p);
        self.add_thing_flags(t, THING_FLAG_FRAMESMODIFIED);
        true
    }

    pub fn set_frame_orientation(&self, t: Guid, index: i32, angles: Option<&[f32]>) -> bool {
        let Some(a) = vec3(angles) else { return false };
        if !self.frame_ok(t, index) {
            return false;
        }
        self.port.set_frame_angles(t, index, a);
        true
    }

    pub fn clear_frames(&self, t: Guid) -> bool {
        if !self.known(t) {
            return false;
        }
        // I: a track move in progress stops as by `Stop`.
        if self.port.move_kind(t) == MOVE_TRACK && self.port.move_in_progress(t) {
            self.port.stop_move(t);
        }
        self.port.set_frames(t, Vec::new());
        true
    }

    pub fn allocate_frames(&self, t: Guid, count: i32) -> bool {
        if !self.known(t) || self.port.num_frames(t) > 0 || !(2..=512).contains(&count) {
            return false;
        }
        let frame = Frame {
            position: self.port.position(t),
            angles: self.port.orientation(t),
        };
        self.port.set_frames(t, vec![frame; count as usize]);
        self.port.reset_movement(t);
        self.add_thing_flags(t, THING_FLAG_FRAMESMODIFIED);
        true
    }

    pub fn move_to_frame(&self, t: Guid, index: i32, speed: f32) -> bool {
        if !self.frame_ok(t, index) || self.port.move_kind(t) != MOVE_TRACK {
            return false;
        }
        self.port.move_to_frame(t, index, speed);
        true
    }

    pub fn rotate_pivot(&self, t: Guid, index: i32, seconds: f32) -> bool {
        if !self.frame_ok(t, index) {
            return false;
        }
        // Nothing starts for 0 or NaN seconds or a thing that is not a tracker.
        if self.port.move_kind(t) == MOVE_TRACK && seconds != 0.0 && !seconds.is_nan() {
            let f = self.port.frame(t, index);
            let amounts = if seconds < 0.0 {
                f.angles.map(|a| -a)
            } else {
                f.angles
            };
            self.port
                .rotate_about(t, index, f.position, amounts, seconds.abs());
        }
        true
    }

    // ---- §8

    pub fn fire_projectile_at_thing(
        &self,
        t: Guid,
        template: Option<&str>,
        target: Guid,
        offset: Option<&[f32]>,
    ) -> Guid {
        let (Some(template), Some(offset)) = (template, vec3(offset)) else {
            return 0;
        };
        if !self.known(t) || !self.known(target) {
            return 0;
        }
        self.port
            .fire(t, &cut_name(template), Aim::Thing(target), offset)
    }

    pub fn fire_projectile_at_pos(
        &self,
        t: Guid,
        template: Option<&str>,
        target: Option<&[f32]>,
        offset: Option<&[f32]>,
    ) -> Guid {
        let (Some(template), Some(target), Some(offset)) = (template, vec3(target), vec3(offset))
        else {
            return 0;
        };
        if !self.known(t) {
            return 0;
        }
        self.port
            .fire(t, &cut_name(template), Aim::Pos(target), offset)
    }

    // ---- §9.1

    fn has_model(&self, t: Guid) -> bool {
        self.known(t) && self.port.has_model(t)
    }

    pub fn get_render_type(&self, t: Guid) -> i32 {
        if !self.known(t) {
            return -1;
        }
        i32::from(self.port.has_model(t))
    }

    pub fn set_model(&self, t: Guid, model: Option<&str>) -> bool {
        let Some(model) = model else { return false };
        if !self.has_model(t) {
            return false;
        }
        self.port.set_model(t, &cut_name(model))
    }

    pub fn set_alpha(&self, t: Guid, alpha: f32, ms: f32) {
        if !self.has_model(t) {
            return;
        }
        let a = if alpha.is_nan() {
            0.0
        } else {
            alpha.clamp(0.0, 1.0)
        };
        self.port.set_alpha(t, a, ms);
    }

    pub fn set_scale_uniform(&self, t: Guid, scale: f32, seconds: f32) {
        if !self.has_model(t) {
            return;
        }
        self.port.set_scale(t, [clamp_scale(scale); 3], seconds);
    }

    pub fn set_scale_axes(&self, t: Guid, scale: Option<&[f32]>, seconds: f32) {
        let Some(s) = vec3(scale) else { return };
        if !self.has_model(t) {
            return;
        }
        // I: a per-axis scale set at once is drawn at once.
        self.port.set_scale(t, s.map(clamp_scale), seconds);
    }

    pub fn set_shell(
        &self,
        t: Guid,
        material: Option<&str>,
        flags: i32,
        from: f32,
        to: f32,
        seconds: f32,
        _unused: f32,
    ) {
        let Some(material) = material else { return };
        if !self.has_model(t) {
            return;
        }
        let (from, to) = if seconds > 0.0 {
            (from.clamp(0.0, 1.0), to.clamp(0.0, 1.0))
        } else {
            (from, to)
        };
        self.port
            .set_shell(t, &cut_name(material), flags, from, to, seconds);
    }

    pub fn end_shell(&self, t: Guid) {
        if self.has_model(t) {
            self.port.end_shell(t);
        }
    }

    // ---- §9.2

    pub fn play_motion_set_mode(&self, t: Guid, motion: i32, base: bool, speed: f32) -> i32 {
        // animation §8.2: speed 0 SHOULD give −1.
        if !(1..=257).contains(&motion) || speed == 0.0 || !self.has_model(t) {
            return -1;
        }
        self.port.play_motion(t, motion, base, speed)
    }

    pub fn stop_motion(&self, t: Guid) {
        if self.has_model(t) {
            self.port.stop_motion(t);
        }
    }

    pub fn stop_action(&self, t: Guid) {
        if self.has_model(t) {
            self.port.stop_action(t);
        }
    }

    pub fn freeze_animations(&self, t: Guid) -> bool {
        if !self.has_model(t) {
            return false;
        }
        self.port.set_frozen(t, true);
        true
    }

    pub fn unfreeze_animations(&self, t: Guid) -> bool {
        if !self.has_model(t) {
            return false;
        }
        self.port.set_frozen(t, false);
        true
    }

    fn tag(&self, t: Guid, tag: i32) -> Option<(i32, Vec3)> {
        if !self.known(t) || !(1..=43).contains(&tag) {
            return None;
        }
        self.port.find_tag(t, tag)
    }

    pub fn find_bone(&self, t: Guid, tag: i32) -> i32 {
        self.tag(t, tag).map_or(-1, |(b, _)| b)
    }

    pub fn find_bone_offset(&self, t: Guid, tag: i32) -> Vec3 {
        self.tag(t, tag).map_or(ZERO3, |(_, o)| o)
    }

    // ---- §10

    pub fn attach_thing(
        &self,
        t: Guid,
        child: Guid,
        bone: i32,
        offset: Option<&[f32]>,
        flags: i32,
    ) -> bool {
        let Some(offset) = vec3(offset) else {
            return false;
        };
        if !self.known(t) || !self.known(child) {
            return false;
        }
        if bone != -1 {
            // A model bone index of the parent, 0 ≤ bone < its bone count; every other negative index is refused
            // whatever the parent's model.
            if !self.port.has_model(t) || bone < 0 || bone >= self.port.bone_count(t) {
                return false;
            }
        }
        if self.port.parent(child) != 0 {
            return false;
        }
        // Self attach and cycles are accepted.
        self.port.attach(t, child, bone, offset, flags);
        true
    }

    pub fn detach_thing(&self, t: Guid, child: Guid) -> bool {
        if !self.known(t) || !self.known(child) || self.port.parent(child) != t {
            return false;
        }
        self.port.detach(child);
        true
    }

    pub fn detach_all_things(&self, t: Guid) -> bool {
        if !self.known(t) {
            return false;
        }
        for c in self.port.children(t) {
            self.port.detach(c);
        }
        true
    }

    pub fn get_num_attachments(&self, t: Guid) -> i32 {
        if !self.known(t) {
            return -1;
        }
        i32::try_from(self.port.children(t).len()).unwrap_or(i32::MAX)
    }

    pub fn get_nth_attachment(&self, t: Guid, n: i32) -> Guid {
        if !self.known(t) {
            return 0;
        }
        usize::try_from(n)
            .ok()
            .and_then(|n| self.port.children(t).get(n).copied())
            .unwrap_or(0)
    }

    pub fn get_attached_to_thing(&self, t: Guid) -> Guid {
        if !self.known(t) {
            return -1;
        }
        self.port.parent(t)
    }

    // ---- §11

    fn has_light(&self, t: Guid) -> bool {
        self.known(t) && self.port.has_light(t)
    }

    pub fn allocate_dynamic_light(&self, t: Guid) -> bool {
        if !self.known(t) || self.port.has_light(t) {
            return false;
        }
        self.port.create_light(t, ALLOCATED_LIGHT);
        self.add_thing_flags(t, THING_FLAG_DYNALIGHT);
        true
    }

    pub fn clear_dynamic_light(&self, t: Guid) -> bool {
        if !self.known(t) {
            return false;
        }
        if self.port.has_light(t) {
            self.port.remove_light(t);
        }
        self.clear_thing_flag_bits(t, THING_FLAG_DYNALIGHT);
        true
    }

    pub fn get_dynamic_light_intensity(&self, t: Guid) -> f32 {
        if !self.known(t) {
            return -1.0;
        }
        if !self.port.has_light(t) {
            return 0.0;
        }
        self.port.intensity(t)
    }

    pub fn set_dynamic_light_intensity(&self, t: Guid, v: f32) -> bool {
        if !self.has_light(t) {
            return false;
        }
        self.port.set_intensity(t, v.abs());
        true
    }

    pub fn get_dynamic_light_radius(&self, t: Guid) -> f32 {
        if !self.known(t) {
            return -1.0;
        }
        if !self.port.has_light(t) {
            return 0.0;
        }
        self.port.radius(t)
    }

    pub fn set_dynamic_light_radius(&self, t: Guid, v: f32) -> bool {
        if !self.has_light(t) {
            return false;
        }
        self.port.set_radius(t, v.abs());
        true
    }

    pub fn get_dynamic_light_color(&self, t: Guid) -> Vec3 {
        if !self.has_light(t) {
            return ZERO3;
        }
        self.port.colour(t)
    }

    pub fn set_dynamic_light_color(&self, t: Guid, rgb: Option<&[f32]>) -> bool {
        let Some(c) = vec3(rgb) else { return false };
        if !self.has_light(t) {
            return false;
        }
        self.port.set_colour(t, c);
        true
    }

    pub fn get_dynamic_light_material(&self, t: Guid) -> String {
        if !self.known(t) {
            return ERR_BAD_THING.into();
        }
        if !self.port.has_light(t) {
            return ERR_BAD_DYNALIGHT.into();
        }
        self.port
            .material(t)
            .unwrap_or_else(|| ERR_BAD_MATERIAL.into())
    }

    pub fn set_dynamic_light_material(&self, t: Guid, name: Option<&str>) -> bool {
        let Some(name) = name else { return false };
        if !self.has_light(t) {
            return false;
        }
        self.port.set_material(t, &cut_name(name))
    }

    pub fn get_dynamic_light_style(&self, t: Guid) -> i32 {
        if !self.known(t) {
            return -1;
        }
        if !self.port.has_light(t) {
            return 0;
        }
        self.port.style(t)
    }

    pub fn set_dynamic_light_style(&self, t: Guid, style: i32) -> bool {
        if !self.has_light(t) {
            return false;
        }
        self.port.set_style(t, style.clamp(0, 23));
        true
    }

    // ---- §12

    fn emitter(&self, t: Guid) -> Option<i32> {
        if !self.known(t) {
            return None;
        }
        self.port.emitter_kind(t)
    }

    pub fn get_emitter_type(&self, t: Guid) -> i32 {
        self.emitter(t).unwrap_or(0)
    }

    pub fn get_emitter_name(&self, t: Guid) -> String {
        match self.emitter(t) {
            Some(_) => self.port.emitter_name(t),
            None => ERR_EMITTER_NAME.into(),
        }
    }

    pub fn get_emitter_int_member(&self, t: Guid, id: i32) -> i32 {
        self.emitter(t)
            .and_then(|k| int_member_of(k, id))
            .map_or(-1, |m| self.port.int_member(t, m))
    }

    pub fn set_emitter_int_member(&self, t: Guid, id: i32, value: i32) -> bool {
        let Some(m) = self.emitter(t).and_then(|k| int_member_of(k, id)) else {
            return false;
        };
        let v = if m == IntMember::Lifespan {
            value.wrapping_abs()
        } else {
            value
        };
        self.port.set_int_member(t, m, v);
        true
    }

    pub fn get_emitter_float_member(&self, t: Guid, id: i32) -> f32 {
        match self.emitter(t).and_then(|k| float_member_of(k, id)) {
            Some(FloatId::Member(m)) => self.port.float_member(t, m),
            Some(FloatId::Unstored) | None => -1.0,
        }
    }

    pub fn set_emitter_float_member(&self, t: Guid, id: i32, value: f32) -> bool {
        match self.emitter(t).and_then(|k| float_member_of(k, id)) {
            Some(FloatId::Member(m)) => {
                self.port.set_float_member(t, m, value);
                true
            }
            Some(FloatId::Unstored) => true,
            None => false,
        }
    }

    pub fn get_emitter_vector_member(&self, _t: Guid, _id: i32) -> Vec3 {
        [-1.0; 3]
    }

    pub fn set_emitter_vector_member(&self, t: Guid, id: i32, rgb: Option<&[f32]>) -> bool {
        let Some(c) = vec3(rgb) else { return false };
        let (Some(_), Some(m)) = (self.emitter(t), colour_member_of(id)) else {
            return false;
        };
        // I: the A byte of the colour being replaced is kept.
        let a = self.port.colour_member(t, m) & 0xFF00_0000;
        let argb = a | (colour_byte(c[0]) << 16) | (colour_byte(c[1]) << 8) | colour_byte(c[2]);
        self.port.set_colour_member(t, m, argb);
        true
    }

    pub fn enable_emitter(&self, t: Guid) -> bool {
        if self.emitter(t).is_none() {
            return false;
        }
        self.port.set_hidden(t, false);
        true
    }

    pub fn disable_emitter(&self, t: Guid) -> bool {
        if self.emitter(t).is_none() {
            return false;
        }
        self.port.set_hidden(t, true);
        true
    }

    // ---- §13

    pub fn set_foley(&self, t: Guid, set: Option<&str>) -> bool {
        let Some(set) = set else { return false };
        if !self.known(t) {
            return false;
        }
        self.port.set_foley(t, &cut_name(set))
    }

    pub fn play_foley_mode(&self, t: Guid, event: i32) -> i32 {
        if !self.known(t)
            || !(0..=150).contains(&event)
            || self.port.thing_flags(t) & THING_FLAG_SILENT != 0
        {
            return 0;
        }
        self.port.play_foley(t, event)
    }

    pub fn get_surface_material(&self, t: Guid) -> String {
        if !self.known(t) {
            return ERR_BAD_THING.into();
        }
        match self.port.surface(t) {
            Surface::NoFloor => ERR_NO_FLOOR.into(),
            Surface::NoMaterial => ERR_NO_MATERIAL.into(),
            Surface::Named(n) => n,
        }
    }
}

/// A draw scale clamped to 0.01..50 (NaN → 0.01), §9.1.
fn clamp_scale(s: f32) -> f32 {
    if s.is_nan() {
        0.01
    } else {
        s.clamp(0.01, 50.0)
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// JNI: arguments, results, receiver.

/// The receiver's `guid`, 0 without a script host or for `null`.
fn receiver_guid(jni: &Jni, this: jobject) -> Guid {
    // SAFETY: `this` is the receiver the VM passed to an instance native of `CodexThing` (a `Codex` object).
    with_current(|h| unsafe { h.handles.guid_of(jni, this) }).unwrap_or(0)
}

/// A `String` argument (modified UTF-8, read lossily); `None` for `null`.
///
/// # Safety
/// `s` must be null or a live `java.lang.String` reference.
unsafe fn string_arg(jni: &Jni, s: jobject) -> Option<String> {
    if s.is_null() {
        return None;
    }
    // SAFETY: caller contract; the characters are released before returning and not used afterwards.
    unsafe {
        let chars = jni
            .guarded(|e| ((**e).v1_2.GetStringUTFChars)(e, s, ptr::null_mut()))
            .ok()
            .filter(|c| !c.is_null())?;
        let text = String::from_utf8_lossy(CStr::from_ptr(chars).to_bytes()).into_owned();
        ((**jni.raw()).v1_2.ReleaseStringUTFChars)(jni.raw(), s, chars);
        Some(text)
    }
}

/// A `float[]` argument: its first (up to) three elements; `None` for `null`.
///
/// # Safety
/// `a` must be null or a live `float[]` reference.
unsafe fn floats_arg(jni: &Jni, a: jobject) -> Option<Vec<f32>> {
    if a.is_null() {
        return None;
    }
    // SAFETY: caller contract; at most `n` (≤ 3, ≤ the array length) elements are copied into a buffer of three.
    unsafe {
        let len = jni.guarded(|e| ((**e).v1_2.GetArrayLength)(e, a)).ok()?;
        let n = len.clamp(0, 3);
        let mut buf = [0f32; 3];
        jni.guarded(|e| ((**e).v1_2.GetFloatArrayRegion)(e, a, 0, n, buf.as_mut_ptr()))
            .ok()?;
        Some(buf[..n as usize].to_vec())
    }
}

/// A new `float[3]` result; `null` if the VM cannot make it.
fn new_floats(jni: &Jni, v: Vec3) -> jobject {
    // SAFETY: plain JNI calls on the native's own environment; the region written is the new array's three elements.
    unsafe {
        let Ok(a) = jni.guarded(|e| ((**e).v1_2.NewFloatArray)(e, 3)) else {
            return ptr::null_mut();
        };
        if a.is_null() {
            return a;
        }
        if jni
            .guarded(|e| ((**e).v1_2.SetFloatArrayRegion)(e, a, 0, 3, v.as_ptr()))
            .is_err()
        {
            jni.delete_local_ref(a);
            return ptr::null_mut();
        }
        a
    }
}

/// A new `String` result; `null` if the VM cannot make it.
fn new_string(jni: &Jni, s: &str) -> jobject {
    java::new_string(jni, s).unwrap_or(ptr::null_mut())
}

/// Note a call for the recorder (bridge::record), with its decoded arguments and result.
fn note(receiver: Receiver, native: &str, detail: impl FnOnce() -> String) {
    if record::is_on() {
        record::note(Call {
            native: format!("CodexThing.{native}"),
            receiver,
            detail: detail(),
        });
    }
}

macro_rules! jty {
    (Int) => {
        jint
    };
    (Float) => {
        jfloat
    };
    (Bool) => {
        u8
    };
    (Str) => {
        jobject
    };
    (Floats) => {
        jobject
    };
}

macro_rules! rty {
    (Int) => {
        jint
    };
    (Float) => {
        jfloat
    };
    (Bool) => {
        jboolean
    };
    (Str) => {
        jobject
    };
    (Floats) => {
        jobject
    };
    (Void) => {
        ()
    };
}

macro_rules! decode {
    (Int, $j:expr, $v:ident) => {
        $v
    };
    (Float, $j:expr, $v:ident) => {
        $v
    };
    (Bool, $j:expr, $v:ident) => {
        $v != 0
    };
    (Str, $j:expr, $v:ident) => {
        // SAFETY: a `String` argument of the native's descriptor.
        unsafe { string_arg($j, $v) }
    };
    (Floats, $j:expr, $v:ident) => {
        // SAFETY: a `float[]` argument of the native's descriptor.
        unsafe { floats_arg($j, $v) }
    };
}

macro_rules! pass {
    (Str, $v:ident) => {
        $v.as_deref()
    };
    (Floats, $v:ident) => {
        $v.as_deref()
    };
    ($k:ident, $v:ident) => {
        $v
    };
}

macro_rules! val {
    (Int, $v:expr) => {
        Val::Int(*$v)
    };
    (Float, $v:expr) => {
        Val::Float(*$v)
    };
    (Bool, $v:expr) => {
        Val::Bool(*$v)
    };
    (Str, $v:expr) => {
        Val::Str($v.clone())
    };
    (Floats, $v:expr) => {
        Val::Floats($v.as_ref().map(|v| v.to_vec()))
    };
    (Void, $v:expr) => {
        Val::Void
    };
}

macro_rules! rval {
    (Str, $v:expr) => {
        Val::Str(Some($v.clone()))
    };
    (Floats, $v:expr) => {
        Val::Floats(Some($v.to_vec()))
    };
    ($k:ident, $v:expr) => {
        val!($k, $v)
    };
}

/// Add a call to the typed record (the natives stream).
fn typed(receiver: Receiver, method: &str, descriptor: &str, args: Vec<Val>, ret: Val) {
    record::note_typed(Typed {
        class: CLASS,
        method: method.to_owned(),
        descriptor: descriptor.to_owned(),
        receiver,
        args,
        ret,
        names: None,
    });
}

macro_rules! encode {
    (Str, $j:expr, $r:expr) => {
        new_string($j, &$r)
    };
    (Floats, $j:expr, $r:expr) => {
        new_floats($j, $r)
    };
    ($k:ident, $j:expr, $r:expr) => {
        $r
    };
}

/// The instance natives: Java name, descriptor, rule method, arguments and result kinds. Generates one JNI shim per
/// native (module `shims`, named after the rule) and the binding table.
macro_rules! instance_natives {
    ($( $jname:literal $desc:literal fn $core:ident ( $($a:ident : $ak:ident),* ) -> $rk:ident; )*) => {
        #[allow(clippy::too_many_arguments, clippy::unused_unit)]
        mod shims {
            use super::*;
            $(
                pub(super) extern "system" fn $core(
                    env: *mut sys::JNIEnv,
                    this: jobject
                    $(, $a: jty!($ak))*
                ) -> rty!($rk) {
                    const WHAT: &str = concat!("CodexThing.", $jname, $desc);
                    guarded(&WHAT, || {
                        // SAFETY: `env` is the environment the VM passed to this native on its own thread.
                        let jni = unsafe { Jni::from_raw(env) };
                        let guid = receiver_guid(&jni, this);
                        $( let $a = decode!($ak, &jni, $a); )*
                        let r = with_services(|s| s.$core(guid $(, pass!($ak, $a))*))?;
                        if record::typed_on() {
                            typed(Receiver::Object(guid), $jname, $desc, vec![$(val!($ak, &$a)),*], rval!($rk, &r));
                        }
                        note(Receiver::Object(guid), $jname, || {
                            format!("{:?} -> {:?}", ($(&$a,)*), &r)
                        });
                        Ok::<_, &str>(encode!($rk, &jni, r))
                    })
                }
            )*
        }

        /// The instance natives of `CodexThing` (name, descriptor), in the order of this file.
        pub const INSTANCE_NATIVES: &[(&str, &str)] = &[$(($jname, $desc)),*];

        fn instance_fn(name: &str, descriptor: &str) -> Option<*mut c_void> {
            match (name, descriptor) {
                $( ($jname, $desc) => Some(shims::$core as *mut c_void), )*
                _ => None,
            }
        }
    };
}

instance_natives! {
    "GetThingType" "()I" fn get_thing_type() -> Int;
    "GetTemplateName" "()Ljava/lang/String;" fn get_template_name() -> Str;
    "GetName" "()Ljava/lang/String;" fn get_name() -> Str;
    "GetDescriptionID" "()Ljava/lang/String;" fn get_description_id() -> Str;
    "SetDescriptionID" "(Ljava/lang/String;)Z" fn set_description_id(id: Str) -> Bool;
    "GetLocationNum" "()I" fn get_location_num() -> Int;
    "GetSector" "()I" fn get_sector() -> Int;
    "FirstInSector" "()I" fn first_in_sector() -> Int;
    "NextInSector" "()I" fn next_in_sector() -> Int;
    "PrevInSector" "()I" fn prev_in_sector() -> Int;
    "FirstInWorld" "()I" fn first_in_world() -> Int;
    "NextInWorld" "()I" fn next_in_world() -> Int;
    "PrevInWorld" "()I" fn prev_in_world() -> Int;
    "SpawnThing" "(Ljava/lang/String;)I" fn spawn_thing(template: Str) -> Int;
    "SpawnThingNear" "(Ljava/lang/String;FI)I" fn spawn_thing_near(template: Str, distance: Float, flags: Int) -> Int;
    "SpawnTreasure" "(IZ)I" fn spawn_treasure(class: Int, force: Bool) -> Int;
    "Remove" "()Z" fn remove() -> Bool;
    "GetExpireTime" "()I" fn get_expire_time() -> Int;
    "SetExpireTime" "(I)I" fn set_expire_time(ms: Int) -> Int;
    "ReleaseAllCaptures" "()V" fn release_all_captures() -> Void;
    "Trigger" "(IIFFFF)Z" fn trigger(triggerer: Int, id: Int, p0: Float, p1: Float, p2: Float, p3: Float) -> Bool;
    "GetThingFlags" "()I" fn get_thing_flags() -> Int;
    "SetThingFlags" "(I)I" fn set_thing_flags(mask: Int) -> Int;
    "ClearThingFlags" "(I)I" fn clear_thing_flags(mask: Int) -> Int;
    "GetRenderFlags" "()I" fn get_render_flags() -> Int;
    "SetRenderFlags" "(I)I" fn set_render_flags(mask: Int) -> Int;
    "ClearRenderFlags" "(I)I" fn clear_render_flags(mask: Int) -> Int;
    "GetPhysicsFlags" "()I" fn get_physics_flags() -> Int;
    "SetPhysicsFlags" "(I)I" fn set_physics_flags(mask: Int) -> Int;
    "ClearPhysicsFlags" "(I)I" fn clear_physics_flags(mask: Int) -> Int;
    "GetMoveType" "()I" fn get_move_type() -> Int;
    "SetMoveType" "(I)I" fn set_move_type(kind: Int) -> Int;
    "GetCollideType" "()I" fn get_collide_type() -> Int;
    "SetCollideType" "(I)I" fn set_collide_type(shape: Int) -> Int;
    "GetCollideRadius" "()F" fn get_collide_radius() -> Float;
    "SetCollideRadius" "(F)F" fn set_collide_radius(r: Float) -> Float;
    "GetCollideHeight" "()F" fn get_collide_height() -> Float;
    "SetCollideHeight" "(F)F" fn set_collide_height(h: Float) -> Float;
    "GetPosition" "()[F" fn get_position() -> Floats;
    "SetPosition" "([F)Z" fn set_position(pos: Floats) -> Bool;
    "GetOrientation" "()[F" fn get_orientation() -> Floats;
    "SetOrientation" "([F)Z" fn set_orientation(angles: Floats) -> Bool;
    "LookAtThing" "(I)Z" fn look_at_thing(other: Int) -> Bool;
    "LookAtPos" "([F)Z" fn look_at_pos(pos: Floats) -> Bool;
    "GetVelocity" "()[F" fn get_velocity() -> Floats;
    "SetVelocity" "([F)Z" fn set_velocity(v: Floats) -> Bool;
    "GetRotVelocity" "()[F" fn get_rot_velocity() -> Floats;
    "SetRotVelocity" "([F)Z" fn set_rot_velocity(w: Floats) -> Bool;
    "IsMoving" "()Z" fn is_moving() -> Bool;
    "Stop" "()Z" fn stop() -> Bool;
    "GetNumFrames" "()I" fn get_num_frames() -> Int;
    "GetCurFrame" "()I" fn get_cur_frame() -> Int;
    "GetGoalFrame" "()I" fn get_goal_frame() -> Int;
    "GetFramePosition" "(I)[F" fn get_frame_position(index: Int) -> Floats;
    "SetFramePosition" "(I[F)Z" fn set_frame_position(index: Int, pos: Floats) -> Bool;
    "GetFrameOrientation" "(I)[F" fn get_frame_orientation(index: Int) -> Floats;
    "SetFrameOrientation" "(I[F)Z" fn set_frame_orientation(index: Int, angles: Floats) -> Bool;
    "ClearFrames" "()Z" fn clear_frames() -> Bool;
    "AllocateFrames" "(I)Z" fn allocate_frames(count: Int) -> Bool;
    "MoveToFrame" "(IF)Z" fn move_to_frame(index: Int, speed: Float) -> Bool;
    "RotatePivot" "(IF)Z" fn rotate_pivot(index: Int, seconds: Float) -> Bool;
    "FireProjectileAtThing" "(Ljava/lang/String;I[F)I" fn fire_projectile_at_thing(template: Str, target: Int, offset: Floats) -> Int;
    "FireProjectileAtPos" "(Ljava/lang/String;[F[F)I" fn fire_projectile_at_pos(template: Str, target: Floats, offset: Floats) -> Int;
    "GetRenderType" "()I" fn get_render_type() -> Int;
    "SetModel" "(Ljava/lang/String;)Z" fn set_model(model: Str) -> Bool;
    "SetAlpha" "(FF)V" fn set_alpha(alpha: Float, ms: Float) -> Void;
    "SetScale" "(FF)V" fn set_scale_uniform(scale: Float, seconds: Float) -> Void;
    "SetScale" "([FF)V" fn set_scale_axes(scale: Floats, seconds: Float) -> Void;
    "SetShell" "(Ljava/lang/String;IFFFF)V" fn set_shell(material: Str, flags: Int, from: Float, to: Float, seconds: Float, unused: Float) -> Void;
    "EndShell" "()V" fn end_shell() -> Void;
    "PlayMotionSetMode" "(IZF)I" fn play_motion_set_mode(motion: Int, base: Bool, speed: Float) -> Int;
    "StopMotion" "()V" fn stop_motion() -> Void;
    "StopAction" "()V" fn stop_action() -> Void;
    "FreezeAnimations" "()Z" fn freeze_animations() -> Bool;
    "UnfreezeAnimations" "()Z" fn unfreeze_animations() -> Bool;
    "FindBone" "(I)I" fn find_bone(tag: Int) -> Int;
    "FindBoneOffset" "(I)[F" fn find_bone_offset(tag: Int) -> Floats;
    "AttachThing" "(II[FI)Z" fn attach_thing(child: Int, bone: Int, offset: Floats, flags: Int) -> Bool;
    "DetachThing" "(I)Z" fn detach_thing(child: Int) -> Bool;
    "DetachAllThings" "()Z" fn detach_all_things() -> Bool;
    "GetNumAttachments" "()I" fn get_num_attachments() -> Int;
    "GetNthAttachment" "(I)I" fn get_nth_attachment(n: Int) -> Int;
    "GetAttachedToThing" "()I" fn get_attached_to_thing() -> Int;
    "AllocateDynamicLight" "()Z" fn allocate_dynamic_light() -> Bool;
    "ClearDynamicLight" "()Z" fn clear_dynamic_light() -> Bool;
    "GetDynamicLightIntensity" "()F" fn get_dynamic_light_intensity() -> Float;
    "SetDynamicLightIntensity" "(F)Z" fn set_dynamic_light_intensity(v: Float) -> Bool;
    "GetDynamicLightRadius" "()F" fn get_dynamic_light_radius() -> Float;
    "SetDynamicLightRadius" "(F)Z" fn set_dynamic_light_radius(v: Float) -> Bool;
    "GetDynamicLightColor" "()[F" fn get_dynamic_light_color() -> Floats;
    "SetDynamicLightColor" "([F)Z" fn set_dynamic_light_color(rgb: Floats) -> Bool;
    "GetDynamicLightMaterial" "()Ljava/lang/String;" fn get_dynamic_light_material() -> Str;
    "SetDynamicLightMaterial" "(Ljava/lang/String;)Z" fn set_dynamic_light_material(name: Str) -> Bool;
    "GetDynamicLightStyle" "()I" fn get_dynamic_light_style() -> Int;
    "SetDynamicLightStyle" "(I)Z" fn set_dynamic_light_style(style: Int) -> Bool;
    "GetEmitterType" "()I" fn get_emitter_type() -> Int;
    "GetEmitterName" "()Ljava/lang/String;" fn get_emitter_name() -> Str;
    "GetEmitterIntMember" "(I)I" fn get_emitter_int_member(id: Int) -> Int;
    "SetEmitterIntMember" "(II)Z" fn set_emitter_int_member(id: Int, value: Int) -> Bool;
    "GetEmitterFloatMember" "(I)F" fn get_emitter_float_member(id: Int) -> Float;
    "SetEmitterFloatMember" "(IF)Z" fn set_emitter_float_member(id: Int, value: Float) -> Bool;
    "GetEmitterVectorMember" "(I)[F" fn get_emitter_vector_member(id: Int) -> Floats;
    "SetEmitterVectorMember" "(I[F)Z" fn set_emitter_vector_member(id: Int, rgb: Floats) -> Bool;
    "EnableEmitter" "()Z" fn enable_emitter() -> Bool;
    "DisableEmitter" "()Z" fn disable_emitter() -> Bool;
    "SetFoley" "(Ljava/lang/String;)Z" fn set_foley(set: Str) -> Bool;
    "PlayFoleyMode" "(I)I" fn play_foley_mode(event: Int) -> Int;
    "GetSurfaceMaterial" "()Ljava/lang/String;" fn get_surface_material() -> Str;
}

/// `static int GuidFromCastID(String)`.
extern "system" fn guid_from_cast_id(
    env: *mut sys::JNIEnv,
    _class: jclass,
    cast_id: jobject,
) -> jint {
    const WHAT: &str = "CodexThing.GuidFromCastID(Ljava/lang/String;)I";
    guarded(&WHAT, || {
        // SAFETY: `env` is the environment the VM passed to this native on its own thread.
        let jni = unsafe { Jni::from_raw(env) };
        // SAFETY: the native's `String` argument.
        let cast_id = unsafe { string_arg(&jni, cast_id) };
        let r = with_services(|s| s.guid_from_cast_id(cast_id.as_deref()))?;
        if record::typed_on() {
            typed(
                Receiver::Static,
                "GuidFromCastID",
                "(Ljava/lang/String;)I",
                vec![Val::Str(cast_id.clone())],
                Val::Int(r),
            );
        }
        note(Receiver::Static, "GuidFromCastID", || {
            format!("({cast_id:?},) -> {r:?}")
        });
        Ok::<_, &str>(r)
    })
}

/// The static native of `CodexThing` (name, descriptor).
pub const STATIC_NATIVES: &[(&str, &str)] = &[("GuidFromCastID", "(Ljava/lang/String;)I")];

/// The class whose natives this module implements.
pub const CLASS: &str = "CodexThing";

/// The implementation of a declared native of `CodexThing` (matched by class, name, descriptor and static flag,
/// jvm_host §8.2 rule 4), for `RegisterNatives`; `None` for any other declaration.
pub fn native(decl: &NativeDecl) -> Option<*mut c_void> {
    if decl.class != CLASS {
        return None;
    }
    if decl.is_static {
        return STATIC_NATIVES
            .iter()
            .any(|(n, d)| *n == decl.method && *d == decl.descriptor)
            .then_some(guid_from_cast_id as *mut c_void);
    }
    instance_fn(&decl.method, &decl.descriptor)
}
