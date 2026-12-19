//! The 110 `CodexActor` natives, as thin adapters onto the actor services.
//!
//! Each native resolves its receiver (§1.1: the thing named by the receiver's `guid` must exist and be an actor or a
//! player, else the native changes nothing and returns its no-actor result), reads its arguments (§1.2 thing ids,
//! §1.3 strings cut to 31 bytes with `null` read as the empty string, §1.4 positions), makes the checks the spec gives
//! the native itself, and forwards to one game system through [`ActorPort`]. The port is what the natives need from
//! the game; the game layer implements it from its service traits (`vtm_game::services::actor`), including the
//! systems that M6 specifies (combat, AI, disciplines and effects, items, party), whose observable answers are stated
//! on each port method.
//!
//! Layers:
//! * the native semantics, one function per native, taking an optional port, the receiver's guid and the decoded
//!   arguments ([`dispatch`] reaches them by class method name and descriptor, for tests and tools);
//! * the JNI functions bound with `RegisterNatives` ([`actor_native`]): they decode the JNI arguments, run the native
//!   under [`crate::host::guarded`] (jvm_host §8.3: a failure or panic gives the zero value, no Java exception) with
//!   the port installed on this thread ([`install`]), note the call for [`crate::bridge::record`], and encode the
//!   result. Without an installed port every receiver resolves to no actor.

use std::cell::RefCell;
use std::ffi::{CStr, c_void};
use std::fmt::Write as _;
use std::rc::Rc;

use jni::sys::{self, jboolean, jfloat, jfloatArray, jint, jobject, jstring};

use crate::bridge::Guid;
use crate::bridge::java;
use crate::bridge::record::{self, Call, Receiver, Typed, Val};
use crate::events::host::with_current;
use crate::host::classes::NativeDecl;
use crate::host::{Jni, guarded};

/// The class that declares these natives.
pub const CLASS: &str = "CodexActor";

/// `THING_TYPE_*` values (Codex constants) the natives test.
pub const THING_TYPE_ACTOR: i32 = 0;
pub const THING_TYPE_ITEM: i32 = 1;
pub const THING_TYPE_WEAPON: i32 = 5;
pub const THING_TYPE_ARMOR: i32 = 6;
pub const THING_TYPE_PLAYER: i32 = 7;

/// `THING_AF2_RESTRAINED`.
pub const THING_AF2_RESTRAINED: i32 = 128;

/// AI modes the natives test (`AI_MODE_*`, §8).
pub const AI_MODE_FRENZIED: i32 = 9;
pub const AI_MODE_MESMERIZED: i32 = 10;
pub const AI_MODE_DAZED: i32 = 11;
pub const AI_MODE_AFRAID: i32 = 12;
pub const AI_MODE_POSSESSING: i32 = 13;

/// `ACTOR_AURA_USERDEFINED`.
pub const ACTOR_AURA_USERDEFINED: i32 = 34;

/// The effect `ActorFrenzy` / `ActorUnfrenzy` start.
pub const FRENZY_EFFECT: &str = "ef_increasefrenzy";

/// Results of the string natives for the error cases.
pub const ERR_ACTOR_CLAN: &str = "***ERR:ActorClan***";
pub const ERR_ACTOR: &str = "***ERR:Actor***";
pub const ERR_NO_CLAN: &str = "***ERR:NoClan***";
pub const ERR_NO_BECKONING: &str = "***ERR:NoBeckoningTemplate***";
pub const ERR_NO_SHAPE: &str = "***ERR:NoShapeTemplate***";
pub const ERR_ACTOR_AURA: &str = "***ERR:ActorAura***";

/// No such effect for the int / float parameter readers.
pub const NO_EFFECT_PARAM: i32 = -9_999_999;

/// Length to which name arguments are cut.
pub const NAME_BYTES: usize = 31;

// ---------------------------------------------------------------------------------------------------------------------
// What the natives ask of the game.

/// An `int` field of the actor record. The setters store the value given and run no other rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntField {
    /// `ACTOR_TYPE_*`, 0..3.
    Type,
    /// The actor flags word (`THING_AF_*` and unnamed bits).
    Flags,
    /// The second flags word (`THING_AF2_*` and unnamed bits).
    Flags2,
    /// The team, 0..255.
    Team,
    /// The original team, 0..255.
    OriTeam,
    /// The experience the actor is worth.
    XpValue,
}

/// A movement speed of the actor record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Speed {
    Walk,
    Run,
}

/// Which value of a stat or soak.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    Current,
    Base,
}

/// A template named by the actor's clan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClanTemplate {
    Beckoning,
    Shape,
}

/// Why a clan template cannot be named.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClanTemplateError {
    /// The actor has no clan.
    NoClan,
    /// The clan's field is `none` or does not resolve.
    NoTemplate,
}

/// How a native names one active effect of the actor: the oldest active effect that matches.
#[derive(Clone, Debug, PartialEq)]
pub enum EffectKey {
    /// By effect id.
    Id(i32),
    /// By `effects.ned` name, case-insensitive, already cut to 31 bytes.
    Name(String),
    /// By the definition's type and subtype.
    Kind { kind: i32, subtype: i32 },
}

/// How a started effect gets its magnitude.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Magnitude {
    /// By level: preset value v(L+1) of the definition, L above 5 used as 5 (stored level min(L, 5)); below 0
    /// undefined by the spec: the service MUST NOT fail and SHOULD use magnitude 0.
    Level(i32),
    /// By value: the magnitude itself, stored level −1.
    Value(f32),
}

/// An effect start.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectStart {
    /// `effects.ned` name, case-insensitive, already cut to 31 bytes.
    pub name: String,
    /// Milliseconds of the game clock; 0 permanent, negative ends at the next update.
    pub duration_ms: i32,
    pub magnitude: Magnitude,
    /// Thing id of the creator (not checked; 0 = none).
    pub creator: Guid,
    /// The effect's flag word (bit 1 persistent); stored as given.
    pub flags: i32,
    /// Stored unchanged, never interpreted.
    pub iparam: i32,
    /// Stored unchanged (bit-exact), never interpreted.
    pub fparam: f32,
}

/// What the readers of one effect see.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectInfo {
    /// 0..5, or −1 for a start by value.
    pub level: i32,
    pub value: f32,
    pub iparam: i32,
    pub fparam: f32,
}

/// The target of a cast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CastTarget {
    /// `ActorActionCast` with target 0.
    None,
    /// An actor or player (checked by the native).
    Thing(Guid),
    /// `ActorActionCastPos`.
    Pos([f32; 3]),
}

/// The actor's AI brain as the AI natives read it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiState {
    /// `AI_MODE_*` 0..13, also 14 (majesty) and 15.
    pub mode: i32,
    /// The brain's target when it is an actor or player in the actor's world (alive or not), else 0.
    pub target: Guid,
    /// The mode lock.
    pub locked: bool,
    /// The master's thing id when the brain is a pet, else 0.
    pub master: Guid,
    /// The number of the actor's pets, 0..4.
    pub pets: i32,
    /// The `.nai` `mindFlags` of the brain's class.
    pub mind_flags: i32,
}

/// A model part the enable natives show or hide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// `EnableActorArmor`: the no-item armour model.
    NoItemArmor,
    /// `EnableActorWeapon`: the weapon model.
    Weapon,
    /// `EnableActorShield`: the model of the worn shield (`natives actor` rev 9: a shield such as `footmanshield` in
    /// the left weapon slot; not the armour).
    Shield,
}

/// What the `CodexActor` natives need from the game. `a` is always a resolved actor (a thing of category
/// `THING_TYPE_ACTOR` or `THING_TYPE_PLAYER`); every other argument is as the native received it after its own
/// checks. Methods take `&self`: a native's call may re-enter the scripts (events of contract), which may call
/// natives again, so the implementation keeps its state behind interior mutability.
pub trait ActorPort {
    // ---- things

    /// The category (`THING_TYPE_*`) of the live thing with this id; `None` when no thing has it (0, never given
    /// out, removed).
    fn thing_category(&self, thing: Guid) -> Option<i32>;

    // ---- actor record

    fn int_field(&self, a: Guid, field: IntField) -> i32;
    fn set_int_field(&self, a: Guid, field: IntField, value: i32);
    fn speed(&self, a: Guid, which: Speed) -> f32;
    fn set_speed(&self, a: Guid, which: Speed, value: f32);

    // ---- stats, soak, health

    /// Stat 0..18.
    fn stat(&self, a: Guid, layer: Layer, stat: i32) -> f32;
    /// Store stat 0..18 limited by §4.2; `Current` also runs the rules of §4.3 (blood, frenzy, humanity side
    /// effects, comparing the value before the call with the requested `v` for humanity; pane refresh), `Base`
    /// refreshes the character pane only.
    fn set_stat(&self, a: Guid, layer: Layer, stat: i32, v: f32);
    /// Soak against damage type 0..9.
    fn soak(&self, a: Guid, layer: Layer, damage_type: i32) -> f32;
    /// Store the soak unchanged and refresh the viewed character's soak display.
    fn set_soak(&self, a: Guid, layer: Layer, damage_type: i32, v: f32);
    fn health(&self, a: Guid) -> f32;
    fn max_health(&self, a: Guid) -> f32;
    /// Store the health unchanged (no limit, no refresh).
    fn store_health(&self, a: Guid, h: f32);
    /// Store the maximum health unchanged.
    fn store_max_health(&self, a: Guid, m: f32);
    /// Death of §4.5 (M6 combat); `killer` 0 = none (no experience, no humanity change).
    fn kill(&self, a: Guid, killer: Guid);
    /// Damage as from a hit.
    fn damage(&self, a: Guid, amount: f32, damage_type: i32, attacker: Guid);
    /// Healing of §4.5 (amount > 0 checked by the native).
    fn heal(&self, a: Guid, amount: f32);
    /// Revival of §4.5 (shares not checked).
    fn revive(&self, a: Guid, hp_share: f32, blood_share: f32);

    // ---- clan and aura

    /// 1..15 predefined clans, 16 any other clan of `game.ncd`, −1 without a clan.
    fn clan_id(&self, a: Guid) -> i32;
    /// The clan's display text; the clan name in lower case without a `game.nls` entry; "None" without a clan.
    fn clan_text(&self, a: Guid) -> String;
    /// The `game.ncd` clan of that name (case-insensitive) becomes the actor's; an unknown name changes nothing; the
    /// viewed character's pane is refreshed.
    fn set_clan(&self, a: Guid, name: &str);
    fn clan_template(&self, a: Guid, which: ClanTemplate) -> Result<String, ClanTemplateError>;
    /// The aura text of §5.
    fn aura_text(&self, a: Guid) -> String;
    /// Aura 0..34 (checked by the native) becomes the actor's aura; its own text is kept.
    fn set_aura(&self, a: Guid, aura: i32);
    /// `SetActorPredefinedAura`: as [`Self::set_aura`]; the change also sets the thing's modified-flag pair.
    /// The default is [`Self::set_aura`].
    fn set_predefined_aura(&self, a: Guid, aura: i32) {
        self.set_aura(a, aura);
    }
    /// A copy of the whole text becomes the actor's own aura text.
    fn set_aura_text(&self, a: Guid, text: &str);

    // ---- effects

    /// Start an effect: the new id (> 0), or 0 for an unknown name, a negator definition (it ends the matching
    /// effects instead), or the type-28 quirk (added, but 0).
    fn add_effect(&self, a: Guid, start: &EffectStart) -> i32;
    /// The id of the oldest matching active effect, 0 when none.
    fn find_effect(&self, a: Guid, key: &EffectKey) -> i32;
    /// End the oldest matching active effect; whether one was found.
    fn remove_effect(&self, a: Guid, key: &EffectKey) -> bool;
    /// The oldest matching active effect.
    fn effect_info(&self, a: Guid, key: &EffectKey) -> Option<EffectInfo>;
    /// Change the expiry of the oldest matching active effect; whether one was found.
    fn expand_effect(&self, a: Guid, key: &EffectKey, duration_ms: i32, extend: bool) -> bool;
    /// `ComputeActorEffectsValue`.
    fn effects_value(&self, a: Guid, kind: i32, subtype: i32) -> f32;
    /// Add one `ef_restrain` effect.
    fn restrain(&self, a: Guid);
    /// End one `ef_restrain` effect if there is one.
    fn unrestrain(&self, a: Guid);

    // ---- disciplines, feeding, stakes, shape change

    /// −2 without an instance of the discipline (also for an unknown name), −1 known but not learned, 0..4.
    fn discipline_level(&self, a: Guid, name: &str) -> i32;
    /// Level −1..4 (checked by the native): instance added if missing, level set; false for an unknown name
    /// or a discipline class that cannot be instantiated.
    fn set_discipline_level(&self, a: Guid, name: &str, level: i32) -> bool;
    /// Slot −1..5 (checked by the native); false when the actor has no instance of the discipline.
    fn set_discipline_slot(&self, a: Guid, name: &str, slot: i32) -> bool;
    /// Attempt the cast (§7.1; the native has checked that the actor has an instance of the discipline and that a
    /// thing target is an actor or player). Whether it starts is not reported.
    fn cast(&self, a: Guid, name: &str, target: CastTarget);
    /// Start feeding on an actor or player; whether the approach started (revision 4: a busy feeder gives true
    /// and nothing happens; a drain that would leave the victim at 0 blood or less kills it).
    fn feed(&self, a: Guid, victim: Guid) -> bool;
    /// `StopFeeding`.
    fn stop_feeding(&self, a: Guid);
    /// Start the unstake action on an actor or player; whether it started.
    fn unstake(&self, a: Guid, target: Guid) -> bool;
    /// `ActorShapeShift`: false for an unknown template or when already changed.
    fn shape_shift(&self, a: Guid, template: &str, flags: i32) -> bool;
    /// `ActorEndShapeShift`: false when not changed.
    fn end_shape_shift(&self, a: Guid) -> bool;
    fn is_shape_shifted(&self, a: Guid) -> bool;

    // ---- AI

    /// The actor's brain; `None` when it has none.
    fn ai(&self, a: Guid) -> Option<AiState>;
    /// `AISetTarget` on a brain, with an actor or player target (both checked by the native).
    fn ai_set_target(&self, a: Guid, target: Guid);
    /// Set or clear the brain's mode lock.
    fn ai_set_locked(&self, a: Guid, locked: bool);

    // ---- actions, combat, items

    /// `CancelActorAction`.
    fn cancel_action(&self, a: Guid);
    /// `ActorStill`.
    fn still(&self, a: Guid);
    /// Start an attack on a thing; whether it started (false for a `THING_AF_NEUTRAL` target, O revision 4).
    fn attack(&self, a: Guid, target: Guid, mode: i32, flags: i32) -> bool;
    /// Start activating a thing; whether it started (revision 4: an item in the actor's own inventory is not
    /// used by the action).
    fn activate(&self, a: Guid, target: Guid, flags: i32) -> bool;
    /// Pick up an item, weapon or armour (category checked by the native; §9.3); whether picked up or approaching.
    fn pickup(&self, a: Guid, item: Guid, flags: i32) -> bool;
    /// Take an item of category `THING_TYPE_ITEM` (checked by the native; §9.3); whether it was taken.
    fn add_to_inventory(&self, a: Guid, item: Guid) -> bool;
    /// The first item of the inventory list, 0 when empty.
    fn first_inventory_item(&self, a: Guid) -> Guid;
    /// The item in the actor's hand (the cursor item for the controlled character), 0 when none.
    fn held_item(&self, a: Guid) -> Guid;
    /// Empty the hand and destroy the held item (called only when one is held, §9.3).
    fn destroy_held_item(&self, a: Guid);
    /// `OverrideActorWeapon`.
    fn override_weapon(&self, a: Guid, template: &str, armour_off: bool, fist_meshes: bool)
    -> bool;
    /// `CancelOverrideActorWeapon`.
    fn cancel_weapon_override(&self, a: Guid);

    // ---- motion, foley, model parts

    /// `animation` §8.2: the play time in ms or −1.
    fn play_motion(&self, a: Guid, motion: i32, base: bool, speed: f32) -> i32;
    /// Empty the base layer.
    fn stop_motion(&self, a: Guid);
    /// Empty the action layer with a cross-fade.
    fn stop_action_layer(&self, a: Guid);
    /// Play foley event 0..150 (checked by the native) of the actor's foley set: 0 when it has none (nothing
    /// plays), else nonzero.
    fn play_foley(&self, a: Guid, event: i32) -> i32;
    fn show_part(&self, a: Guid, part: Part, show: bool);
    /// `SetActorNoItemArmor`.
    fn set_no_item_armor(&self, a: Guid, name: &str);

    // ---- movement

    /// `SendActorToPos` with the speed as given (the movement rules handle |speed|, 0 and NaN).
    fn send_to_pos(&self, a: Guid, pos: [f32; 3], speed: f32) -> bool;
}

// ---------------------------------------------------------------------------------------------------------------------
// Arguments.

/// A `String` argument: its modified UTF-8 bytes, `None` for `null`.
pub type JStr = Option<Vec<u8>>;

/// A `float[]` argument: its first three elements at most, `None` for `null`.
pub type JFloats = Option<Vec<f32>>;

/// A name argument: the first 31 bytes; `null` is the empty string.
fn name(s: &JStr) -> String {
    match s {
        Some(b) => String::from_utf8_lossy(&b[..b.len().min(NAME_BYTES)]).into_owned(),
        None => String::new(),
    }
}

/// A whole text argument (`SetActorAura`); `null` is the empty string.
fn text(s: &JStr) -> String {
    s.as_deref()
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default()
}

/// A position argument: `None` for `null` or fewer than 3 elements.
fn pos(p: &JFloats) -> Option<[f32; 3]> {
    match p.as_deref() {
        Some([x, y, z, ..]) => Some([*x, *y, *z]),
        _ => None,
    }
}

type P<'a> = Option<&'a dyn ActorPort>;

/// The port when `this` names an actor or player.
fn actor(p: P<'_>, this: Guid) -> Option<&dyn ActorPort> {
    let p = p?;
    if this == 0 {
        return None;
    }
    matches!(
        p.thing_category(this)?,
        THING_TYPE_ACTOR | THING_TYPE_PLAYER
    )
    .then_some(p)
}

/// The category of a thing argument; `None` for no thing.
fn category(p: &dyn ActorPort, thing: Guid) -> Option<i32> {
    if thing == 0 {
        None
    } else {
        p.thing_category(thing)
    }
}

fn is_actor_category(c: Option<i32>) -> bool {
    matches!(c, Some(THING_TYPE_ACTOR | THING_TYPE_PLAYER))
}

const STATS: std::ops::RangeInclusive<i32> = 0..=18;
const DAMAGE_TYPES: std::ops::RangeInclusive<i32> = 0..=9;

// ---------------------------------------------------------------------------------------------------------------------
// §3 Actor record.

fn get_int(p: P<'_>, this: Guid, f: IntField, none: i32) -> i32 {
    actor(p, this).map_or(none, |p| p.int_field(this, f))
}

/// Store `v` and return the previous value.
fn replace_int(p: P<'_>, this: Guid, f: IntField, none: i32, v: impl FnOnce(i32) -> i32) -> i32 {
    let Some(p) = actor(p, this) else { return none };
    let old = p.int_field(this, f);
    p.set_int_field(this, f, v(old));
    old
}

fn get_actor_type(p: P<'_>, this: Guid) -> i32 {
    get_int(p, this, IntField::Type, -1)
}

/// §3: 0..3 stored, else −1 and unchanged. Rev 5: the call redraws no status-bar bar of a party member (each bar pair
/// follows the new type at its next stat change, all at the next portrait refresh).
fn set_actor_type(p: P<'_>, this: Guid, t: i32) -> i32 {
    if !(0..=3).contains(&t) {
        return -1;
    }
    replace_int(p, this, IntField::Type, -1, |_| t)
}

fn get_actor_flags(p: P<'_>, this: Guid) -> i32 {
    get_int(p, this, IntField::Flags, 0)
}

fn get_actor_flags2(p: P<'_>, this: Guid) -> i32 {
    get_int(p, this, IntField::Flags2, 0)
}

fn set_actor_flags(p: P<'_>, this: Guid, bits: i32) -> i32 {
    replace_int(p, this, IntField::Flags, 0, |w| w | bits)
}

fn set_actor_flags2(p: P<'_>, this: Guid, bits: i32) -> i32 {
    replace_int(p, this, IntField::Flags2, 0, |w| w | bits)
}

fn clear_actor_flags(p: P<'_>, this: Guid, bits: i32) -> i32 {
    replace_int(p, this, IntField::Flags, 0, |w| w & !bits)
}

fn clear_actor_flags2(p: P<'_>, this: Guid, bits: i32) -> i32 {
    replace_int(p, this, IntField::Flags2, 0, |w| w & !bits)
}

fn get_actor_team(p: P<'_>, this: Guid) -> i32 {
    get_int(p, this, IntField::Team, -1)
}

fn set_actor_team(p: P<'_>, this: Guid, team: i32) -> i32 {
    replace_int(p, this, IntField::Team, -1, |_| team.rem_euclid(256))
}

fn get_actor_ori_team(p: P<'_>, this: Guid) -> i32 {
    get_int(p, this, IntField::OriTeam, -1)
}

fn set_actor_ori_team(p: P<'_>, this: Guid, team: i32) -> i32 {
    replace_int(p, this, IntField::OriTeam, -1, |_| team.rem_euclid(256))
}

fn get_actor_xp_value(p: P<'_>, this: Guid) -> i32 {
    get_int(p, this, IntField::XpValue, -1)
}

fn set_actor_xp_value(p: P<'_>, this: Guid, xp: i32) -> i32 {
    replace_int(p, this, IntField::XpValue, -1, |_| xp)
}

fn get_speed(p: P<'_>, this: Guid, s: Speed) -> f32 {
    actor(p, this).map_or(-1.0, |p| p.speed(this, s))
}

fn set_speed(p: P<'_>, this: Guid, s: Speed, v: f32) -> f32 {
    let Some(p) = actor(p, this) else { return -1.0 };
    let old = p.speed(this, s);
    p.set_speed(this, s, v);
    old
}

fn get_actor_walk_speed(p: P<'_>, this: Guid) -> f32 {
    get_speed(p, this, Speed::Walk)
}

fn set_actor_walk_speed(p: P<'_>, this: Guid, v: f32) -> f32 {
    set_speed(p, this, Speed::Walk, v)
}

fn get_actor_run_speed(p: P<'_>, this: Guid) -> f32 {
    get_speed(p, this, Speed::Run)
}

fn set_actor_run_speed(p: P<'_>, this: Guid, v: f32) -> f32 {
    set_speed(p, this, Speed::Run, v)
}

// ---------------------------------------------------------------------------------------------------------------------
// §4 Stats, soak, health.

fn get_stat(p: P<'_>, this: Guid, layer: Layer, stat: i32) -> f32 {
    match actor(p, this) {
        Some(p) if STATS.contains(&stat) => p.stat(this, layer, stat),
        _ => -1.0,
    }
}

fn set_stat(p: P<'_>, this: Guid, layer: Layer, stat: i32, v: f32) -> f32 {
    match actor(p, this) {
        Some(p) if STATS.contains(&stat) => {
            let old = p.stat(this, layer, stat);
            p.set_stat(this, layer, stat, v);
            old
        }
        _ => -1.0,
    }
}

fn get_soak(p: P<'_>, this: Guid, layer: Layer, ty: i32) -> f32 {
    match actor(p, this) {
        Some(p) if DAMAGE_TYPES.contains(&ty) => p.soak(this, layer, ty),
        _ => -1.0,
    }
}

fn set_soak(p: P<'_>, this: Guid, layer: Layer, ty: i32, v: f32) -> f32 {
    match actor(p, this) {
        Some(p) if DAMAGE_TYPES.contains(&ty) => {
            let old = p.soak(this, layer, ty);
            p.set_soak(this, layer, ty, v);
            old
        }
        _ => -1.0,
    }
}

fn get_actor_stat(p: P<'_>, this: Guid, stat: i32) -> f32 {
    get_stat(p, this, Layer::Current, stat)
}

fn get_actor_base_stat(p: P<'_>, this: Guid, stat: i32) -> f32 {
    get_stat(p, this, Layer::Base, stat)
}

fn set_actor_stat(p: P<'_>, this: Guid, stat: i32, v: f32) -> f32 {
    set_stat(p, this, Layer::Current, stat, v)
}

fn set_actor_base_stat(p: P<'_>, this: Guid, stat: i32, v: f32) -> f32 {
    set_stat(p, this, Layer::Base, stat, v)
}

fn get_actor_soak(p: P<'_>, this: Guid, ty: i32) -> f32 {
    get_soak(p, this, Layer::Current, ty)
}

fn get_actor_base_soak(p: P<'_>, this: Guid, ty: i32) -> f32 {
    get_soak(p, this, Layer::Base, ty)
}

fn set_actor_soak(p: P<'_>, this: Guid, ty: i32, v: f32) -> f32 {
    set_soak(p, this, Layer::Current, ty, v)
}

fn set_actor_base_soak(p: P<'_>, this: Guid, ty: i32, v: f32) -> f32 {
    set_soak(p, this, Layer::Base, ty, v)
}

fn get_actor_health(p: P<'_>, this: Guid) -> f32 {
    actor(p, this).map_or(-1.0, |p| p.health(this))
}

fn get_actor_max_health(p: P<'_>, this: Guid) -> f32 {
    actor(p, this).map_or(-1.0, |p| p.max_health(this))
}

/// §4.5: stored unchanged; below 1 or NaN kills (no killer). Rev 5: no status-bar redraw (a party member's health bar
/// keeps its range and fill until the next damage, healing or portrait refresh).
fn set_actor_health(p: P<'_>, this: Guid, h: f32) -> f32 {
    let Some(p) = actor(p, this) else { return -1.0 };
    let old = p.health(this);
    p.store_health(this, h);
    if h.is_nan() || h < 1.0 {
        p.kill(this, 0);
    }
    old
}

/// §4.5: stored unchanged; 0 or NaN kills (no killer); then a health above it (or a NaN maximum) becomes it. Rev 5:
/// no status-bar redraw.
fn set_actor_max_health(p: P<'_>, this: Guid, m: f32) -> f32 {
    let Some(p) = actor(p, this) else { return -1.0 };
    let old = p.max_health(this);
    p.store_max_health(this, m);
    if m.is_nan() || m == 0.0 {
        p.kill(this, 0);
    }
    if m.is_nan() || p.health(this) > m {
        p.store_health(this, m);
    }
    old
}

fn damage_actor(p: P<'_>, this: Guid, amount: f32, ty: i32, attacker: Guid) -> bool {
    let Some(p) = actor(p, this) else {
        return false;
    };
    if amount.is_nan() || amount <= 0.0 || !DAMAGE_TYPES.contains(&ty) {
        return false;
    }
    p.damage(this, amount, ty, attacker);
    true
}

fn heal_actor(p: P<'_>, this: Guid, amount: f32) -> bool {
    let Some(p) = actor(p, this) else {
        return false;
    };
    if amount.is_nan() || amount <= 0.0 {
        return false;
    }
    p.heal(this, amount);
    true
}

fn revive_actor(p: P<'_>, this: Guid, hp_share: f32, blood_share: f32) -> bool {
    let Some(p) = actor(p, this) else {
        return false;
    };
    p.revive(this, hp_share, blood_share);
    true
}

// ---------------------------------------------------------------------------------------------------------------------
// §5 Clan and aura.

fn get_actor_clan_id(p: P<'_>, this: Guid) -> i32 {
    actor(p, this).map_or(-1, |p| p.clan_id(this))
}

fn get_actor_clan(p: P<'_>, this: Guid) -> String {
    actor(p, this).map_or_else(|| ERR_ACTOR_CLAN.to_owned(), |p| p.clan_text(this))
}

fn set_actor_clan(p: P<'_>, this: Guid, n: JStr) -> bool {
    let Some(p) = actor(p, this) else {
        return false;
    };
    p.set_clan(this, &name(&n));
    true
}

fn clan_template(p: P<'_>, this: Guid, which: ClanTemplate, none: &str) -> String {
    let Some(p) = actor(p, this) else {
        return ERR_ACTOR.to_owned();
    };
    match p.clan_template(this, which) {
        Ok(t) => t,
        Err(ClanTemplateError::NoClan) => ERR_NO_CLAN.to_owned(),
        Err(ClanTemplateError::NoTemplate) => none.to_owned(),
    }
}

fn get_actor_clan_beckoning_template(p: P<'_>, this: Guid) -> String {
    clan_template(p, this, ClanTemplate::Beckoning, ERR_NO_BECKONING)
}

fn get_actor_clan_shape_template(p: P<'_>, this: Guid) -> String {
    clan_template(p, this, ClanTemplate::Shape, ERR_NO_SHAPE)
}

fn get_actor_aura(p: P<'_>, this: Guid) -> String {
    actor(p, this).map_or_else(|| ERR_ACTOR_AURA.to_owned(), |p| p.aura_text(this))
}

fn set_actor_aura(p: P<'_>, this: Guid, t: JStr) {
    if let Some(p) = actor(p, this) {
        p.set_aura_text(this, &text(&t));
        p.set_aura(this, ACTOR_AURA_USERDEFINED);
    }
}

fn set_actor_predefined_aura(p: P<'_>, this: Guid, aura: i32) {
    if let Some(p) = actor(p, this)
        && (0..=ACTOR_AURA_USERDEFINED).contains(&aura)
    {
        p.set_predefined_aura(this, aura);
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// §6 Effects.

#[allow(clippy::too_many_arguments)]
fn add_effect(
    p: P<'_>,
    this: Guid,
    n: JStr,
    duration_ms: i32,
    magnitude: Magnitude,
    creator: Guid,
    flags: i32,
    iparam: i32,
    fparam: f32,
) -> i32 {
    let Some(p) = actor(p, this) else { return 0 };
    p.add_effect(
        this,
        &EffectStart {
            name: name(&n),
            duration_ms,
            magnitude,
            creator,
            flags,
            iparam,
            fparam,
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn add_actor_effect_by_level(
    p: P<'_>,
    this: Guid,
    n: JStr,
    duration_ms: i32,
    level: i32,
    creator: Guid,
    flags: i32,
    iparam: i32,
    fparam: f32,
) -> i32 {
    add_effect(
        p,
        this,
        n,
        duration_ms,
        Magnitude::Level(level),
        creator,
        flags,
        iparam,
        fparam,
    )
}

#[allow(clippy::too_many_arguments)]
fn add_actor_effect_by_value(
    p: P<'_>,
    this: Guid,
    n: JStr,
    duration_ms: i32,
    value: f32,
    creator: Guid,
    flags: i32,
    iparam: i32,
    fparam: f32,
) -> i32 {
    add_effect(
        p,
        this,
        n,
        duration_ms,
        Magnitude::Value(value),
        creator,
        flags,
        iparam,
        fparam,
    )
}

/// §6.2: `ef_increasefrenzy` by value, duration 0, creator 0, flags 0, params 0; true for any actor.
fn frenzy(p: P<'_>, this: Guid, value: f32) -> bool {
    let Some(p) = actor(p, this) else {
        return false;
    };
    p.add_effect(
        this,
        &EffectStart {
            name: FRENZY_EFFECT.to_owned(),
            duration_ms: 0,
            magnitude: Magnitude::Value(value),
            creator: 0,
            flags: 0,
            iparam: 0,
            fparam: 0.0,
        },
    );
    true
}

fn actor_frenzy(p: P<'_>, this: Guid) -> bool {
    frenzy(p, this, 100.0)
}

fn actor_unfrenzy(p: P<'_>, this: Guid) -> bool {
    frenzy(p, this, -99.0)
}

fn by_name(n: &JStr) -> EffectKey {
    EffectKey::Name(name(n))
}

fn find_effect(p: P<'_>, this: Guid, key: EffectKey) -> i32 {
    actor(p, this).map_or(0, |p| p.find_effect(this, &key))
}

fn find_actor_effect_name(p: P<'_>, this: Guid, n: JStr) -> i32 {
    find_effect(p, this, by_name(&n))
}

fn find_actor_effect_id(p: P<'_>, this: Guid, id: i32) -> i32 {
    find_effect(p, this, EffectKey::Id(id))
}

fn find_actor_effect_kind(p: P<'_>, this: Guid, kind: i32, subtype: i32) -> i32 {
    find_effect(p, this, EffectKey::Kind { kind, subtype })
}

fn remove_effect(p: P<'_>, this: Guid, key: EffectKey) -> bool {
    actor(p, this).is_some_and(|p| p.remove_effect(this, &key))
}

fn remove_actor_effect_name(p: P<'_>, this: Guid, n: JStr) -> bool {
    remove_effect(p, this, by_name(&n))
}

fn remove_actor_effect_id(p: P<'_>, this: Guid, id: i32) -> bool {
    remove_effect(p, this, EffectKey::Id(id))
}

/// §6.5: `field` of the matching effect, `none` without one, `no_actor` for no actor.
fn effect_field<T>(
    p: P<'_>,
    this: Guid,
    key: EffectKey,
    none: T,
    no_actor: T,
    field: impl FnOnce(EffectInfo) -> T,
) -> T {
    match actor(p, this) {
        Some(p) => p.effect_info(this, &key).map_or(none, field),
        None => no_actor,
    }
}

fn get_actor_effect_level_id(p: P<'_>, this: Guid, id: i32) -> i32 {
    effect_field(p, this, EffectKey::Id(id), -2, -2, |e| e.level)
}

fn get_actor_effect_level_name(p: P<'_>, this: Guid, n: JStr) -> i32 {
    effect_field(p, this, by_name(&n), -2, -2, |e| e.level)
}

fn get_actor_effect_value_id(p: P<'_>, this: Guid, id: i32) -> f32 {
    effect_field(p, this, EffectKey::Id(id), 0.0, -2.0, |e| e.value)
}

fn get_actor_effect_value_name(p: P<'_>, this: Guid, n: JStr) -> f32 {
    effect_field(p, this, by_name(&n), 0.0, -2.0, |e| e.value)
}

fn get_actor_effect_int_param_id(p: P<'_>, this: Guid, id: i32) -> i32 {
    effect_field(
        p,
        this,
        EffectKey::Id(id),
        NO_EFFECT_PARAM,
        NO_EFFECT_PARAM,
        |e| e.iparam,
    )
}

fn get_actor_effect_int_param_name(p: P<'_>, this: Guid, n: JStr) -> i32 {
    effect_field(
        p,
        this,
        by_name(&n),
        NO_EFFECT_PARAM,
        NO_EFFECT_PARAM,
        |e| e.iparam,
    )
}

/// [`NO_EFFECT_PARAM`] as a float (exact).
const NO_EFFECT_FPARAM: f32 = -9_999_999.0;

fn get_actor_effect_float_param_id(p: P<'_>, this: Guid, id: i32) -> f32 {
    effect_field(
        p,
        this,
        EffectKey::Id(id),
        NO_EFFECT_FPARAM,
        NO_EFFECT_FPARAM,
        |e| e.fparam,
    )
}

fn get_actor_effect_float_param_name(p: P<'_>, this: Guid, n: JStr) -> f32 {
    effect_field(
        p,
        this,
        by_name(&n),
        NO_EFFECT_FPARAM,
        NO_EFFECT_FPARAM,
        |e| e.fparam,
    )
}

fn expand_effect(p: P<'_>, this: Guid, key: EffectKey, duration_ms: i32, extend: bool) -> bool {
    actor(p, this).is_some_and(|p| p.expand_effect(this, &key, duration_ms, extend))
}

fn expand_actor_effect_id(p: P<'_>, this: Guid, id: i32, duration_ms: i32, extend: bool) -> bool {
    expand_effect(p, this, EffectKey::Id(id), duration_ms, extend)
}

fn expand_actor_effect_name(p: P<'_>, this: Guid, n: JStr, duration_ms: i32, extend: bool) -> bool {
    expand_effect(p, this, by_name(&n), duration_ms, extend)
}

fn compute_actor_effects_value(p: P<'_>, this: Guid, kind: i32, subtype: i32) -> f32 {
    actor(p, this).map_or(0.0, |p| p.effects_value(this, kind, subtype))
}

// ---------------------------------------------------------------------------------------------------------------------
// §7 Disciplines, feeding, stakes, restraint, shape change.

/// No instance of the discipline.
const NO_DISCIPLINE: i32 = -2;

fn get_actor_discipline_level(p: P<'_>, this: Guid, n: JStr) -> i32 {
    actor(p, this).map_or(NO_DISCIPLINE, |p| p.discipline_level(this, &name(&n)))
}

fn set_actor_discipline_level(p: P<'_>, this: Guid, n: JStr, level: i32) -> bool {
    match actor(p, this) {
        Some(p) if (-1..=4).contains(&level) => p.set_discipline_level(this, &name(&n), level),
        _ => false,
    }
}

/// §7.1: slot −1..5 and an instance of the discipline, else false. Rev 5: the status bar's hot slots are not
/// redrawn (they keep the old pictures until the next slot refresh); the quick-cast keys select the first discipline
/// of the list with a slot (O).
fn set_actor_discipline_slot(p: P<'_>, this: Guid, n: JStr, slot: i32) -> bool {
    match actor(p, this) {
        Some(p) if (-1..=5).contains(&slot) => p.set_discipline_slot(this, &name(&n), slot),
        _ => false,
    }
}

/// §7.1: the actor must have an instance of the discipline; then the cast is attempted and the result is true.
fn cast(p: &dyn ActorPort, this: Guid, n: &str, target: CastTarget) -> bool {
    if p.discipline_level(this, n) == NO_DISCIPLINE {
        return false;
    }
    p.cast(this, n, target);
    true
}

fn actor_action_cast(p: P<'_>, this: Guid, target: Guid, n: JStr) -> bool {
    let Some(p) = actor(p, this) else {
        return false;
    };
    let target = if target == 0 {
        CastTarget::None
    } else if is_actor_category(category(p, target)) {
        CastTarget::Thing(target)
    } else {
        return false;
    };
    cast(p, this, &name(&n), target)
}

fn actor_action_cast_pos(p: P<'_>, this: Guid, at: JFloats, n: JStr) -> bool {
    let (Some(p), Some(at)) = (actor(p, this), pos(&at)) else {
        return false;
    };
    cast(p, this, &name(&n), CastTarget::Pos(at))
}

fn feed(p: P<'_>, this: Guid, victim: Guid) -> bool {
    match actor(p, this) {
        Some(p) if is_actor_category(category(p, victim)) => p.feed(this, victim),
        _ => false,
    }
}

fn stop_feeding(p: P<'_>, this: Guid) {
    if let Some(p) = actor(p, this) {
        p.stop_feeding(this);
    }
}

fn actor_action_unstake(p: P<'_>, this: Guid, target: Guid) -> bool {
    match actor(p, this) {
        Some(p) if is_actor_category(category(p, target)) => p.unstake(this, target),
        _ => false,
    }
}

fn actor_restrain(p: P<'_>, this: Guid) -> bool {
    let Some(p) = actor(p, this) else {
        return false;
    };
    p.restrain(this);
    true
}

fn actor_unrestrain(p: P<'_>, this: Guid) -> bool {
    let Some(p) = actor(p, this) else {
        return false;
    };
    p.unrestrain(this);
    true
}

fn is_actor_restrained(p: P<'_>, this: Guid) -> bool {
    actor(p, this).is_some_and(|p| p.int_field(this, IntField::Flags2) & THING_AF2_RESTRAINED != 0)
}

fn actor_shape_shift(p: P<'_>, this: Guid, template: JStr, flags: i32) -> bool {
    actor(p, this).is_some_and(|p| p.shape_shift(this, &name(&template), flags))
}

fn actor_end_shape_shift(p: P<'_>, this: Guid) -> bool {
    actor(p, this).is_some_and(|p| p.end_shape_shift(this))
}

fn is_actor_shape_shifted(p: P<'_>, this: Guid) -> bool {
    actor(p, this).is_some_and(|p| p.is_shape_shifted(this))
}

// ---------------------------------------------------------------------------------------------------------------------
// §8 AI. Every AI native gives its no-AI result for a receiver that is not an actor and for an actor without a brain.

fn brain(p: P<'_>, this: Guid) -> Option<(&dyn ActorPort, AiState)> {
    let p = actor(p, this)?;
    Some((p, p.ai(this)?))
}

fn ai_get_mode(p: P<'_>, this: Guid) -> i32 {
    brain(p, this).map_or(-1, |(_, ai)| ai.mode)
}

fn ai_get_target(p: P<'_>, this: Guid) -> i32 {
    brain(p, this).map_or(-1, |(_, ai)| ai.target)
}

fn ai_set_target(p: P<'_>, this: Guid, target: Guid) -> bool {
    match brain(p, this) {
        Some((p, _)) if is_actor_category(category(p, target)) => {
            p.ai_set_target(this, target);
            true
        }
        _ => false,
    }
}

fn ai_is_mode_locked(p: P<'_>, this: Guid) -> bool {
    brain(p, this).is_some_and(|(_, ai)| ai.locked)
}

/// Set the lock, return it before the call; true without an actor or brain.
fn ai_lock(p: P<'_>, this: Guid, locked: bool) -> bool {
    match brain(p, this) {
        Some((p, ai)) => {
            p.ai_set_locked(this, locked);
            ai.locked
        }
        None => true,
    }
}

fn ai_lock_mode(p: P<'_>, this: Guid) -> bool {
    ai_lock(p, this, true)
}

fn ai_unlock_mode(p: P<'_>, this: Guid) -> bool {
    ai_lock(p, this, false)
}

fn ai_is_frenzied(p: P<'_>, this: Guid) -> bool {
    brain(p, this).is_some_and(|(_, ai)| ai.mode == AI_MODE_FRENZIED)
}

/// Always false.
fn ai_is_possessed(_p: P<'_>, _this: Guid) -> bool {
    false
}

/// The target in `mode`, 0 in another mode, −1 without an actor or brain.
fn target_in_mode(p: P<'_>, this: Guid, mode: i32) -> i32 {
    brain(p, this).map_or(-1, |(_, ai)| if ai.mode == mode { ai.target } else { 0 })
}

fn ai_is_afraid(p: P<'_>, this: Guid) -> i32 {
    target_in_mode(p, this, AI_MODE_AFRAID)
}

fn ai_is_dazed(p: P<'_>, this: Guid) -> i32 {
    target_in_mode(p, this, AI_MODE_DAZED)
}

fn ai_is_mesmerized(p: P<'_>, this: Guid) -> i32 {
    target_in_mode(p, this, AI_MODE_MESMERIZED)
}

fn ai_is_possessing(p: P<'_>, this: Guid) -> i32 {
    target_in_mode(p, this, AI_MODE_POSSESSING)
}

fn ai_is_pet(p: P<'_>, this: Guid) -> i32 {
    brain(p, this).map_or(-1, |(_, ai)| ai.master)
}

fn ai_get_num_pets(p: P<'_>, this: Guid) -> i32 {
    brain(p, this).map_or(-1, |(_, ai)| ai.pets)
}

fn ai_get_mind_flags(p: P<'_>, this: Guid) -> i32 {
    brain(p, this).map_or(-1, |(_, ai)| ai.mind_flags)
}

// ---------------------------------------------------------------------------------------------------------------------
// §9 Actions, combat, items.

fn cancel_actor_action(p: P<'_>, this: Guid) -> bool {
    let Some(p) = actor(p, this) else {
        return false;
    };
    p.cancel_action(this);
    true
}

fn actor_still(p: P<'_>, this: Guid) -> bool {
    let Some(p) = actor(p, this) else {
        return false;
    };
    p.still(this);
    true
}

fn actor_action_attack(p: P<'_>, this: Guid, target: Guid, mode: i32, flags: i32) -> bool {
    match actor(p, this) {
        Some(p) if category(p, target).is_some() => p.attack(this, target, mode, flags),
        _ => false,
    }
}

fn actor_action_activate(p: P<'_>, this: Guid, target: Guid, flags: i32) -> bool {
    match actor(p, this) {
        Some(p) if category(p, target).is_some() => p.activate(this, target, flags),
        _ => false,
    }
}

fn actor_action_pickup(p: P<'_>, this: Guid, item: Guid, flags: i32) -> bool {
    match actor(p, this) {
        Some(p)
            if matches!(
                category(p, item),
                Some(THING_TYPE_ITEM | THING_TYPE_WEAPON | THING_TYPE_ARMOR)
            ) =>
        {
            p.pickup(this, item, flags)
        }
        _ => false,
    }
}

fn add_to_actor_inventory(p: P<'_>, this: Guid, item: Guid) -> bool {
    match actor(p, this) {
        Some(p) if category(p, item) == Some(THING_TYPE_ITEM) => p.add_to_inventory(this, item),
        _ => false,
    }
}

fn get_actor_first_inventory_item(p: P<'_>, this: Guid) -> i32 {
    actor(p, this).map_or(0, |p| p.first_inventory_item(this))
}

fn get_actor_held_item(p: P<'_>, this: Guid) -> i32 {
    actor(p, this).map_or(0, |p| p.held_item(this))
}

fn destroy_actor_held_item(p: P<'_>, this: Guid) -> bool {
    match actor(p, this) {
        Some(p) if p.held_item(this) != 0 => {
            p.destroy_held_item(this);
            true
        }
        _ => false,
    }
}

fn override_actor_weapon(
    p: P<'_>,
    this: Guid,
    template: JStr,
    armour_off: bool,
    fist_meshes: bool,
) -> bool {
    actor(p, this)
        .is_some_and(|p| p.override_weapon(this, &name(&template), armour_off, fist_meshes))
}

fn cancel_override_actor_weapon(p: P<'_>, this: Guid) -> bool {
    let Some(p) = actor(p, this) else {
        return false;
    };
    p.cancel_weapon_override(this);
    true
}

// ---------------------------------------------------------------------------------------------------------------------
// §10 Motion, foley, model parts; §11 movement.

fn play_actor_motion_set_mode(p: P<'_>, this: Guid, motion: i32, base: bool, speed: f32) -> i32 {
    actor(p, this).map_or(-1, |p| p.play_motion(this, motion, base, speed))
}

fn stop_actor_motion(p: P<'_>, this: Guid) {
    if let Some(p) = actor(p, this) {
        p.stop_motion(this);
    }
}

fn stop_actor_action(p: P<'_>, this: Guid) {
    if let Some(p) = actor(p, this) {
        p.stop_action_layer(this);
    }
}

fn play_actor_foley_mode(p: P<'_>, this: Guid, event: i32) -> i32 {
    match actor(p, this) {
        Some(p) if (0..=150).contains(&event) => p.play_foley(this, event),
        _ => 0,
    }
}

fn show_part(p: P<'_>, this: Guid, part: Part, show: bool) {
    if let Some(p) = actor(p, this) {
        p.show_part(this, part, show);
    }
}

fn enable_actor_armor(p: P<'_>, this: Guid, show: bool) {
    show_part(p, this, Part::NoItemArmor, show);
}

fn enable_actor_weapon(p: P<'_>, this: Guid, show: bool) {
    show_part(p, this, Part::Weapon, show);
}

fn enable_actor_shield(p: P<'_>, this: Guid, show: bool) {
    show_part(p, this, Part::Shield, show);
}

fn set_actor_no_item_armor(p: P<'_>, this: Guid, n: JStr) {
    if let Some(p) = actor(p, this) {
        p.set_no_item_armor(this, &name(&n));
    }
}

fn send_actor_to_pos(p: P<'_>, this: Guid, to: JFloats, speed: f32) -> bool {
    match (actor(p, this), pos(&to)) {
        (Some(p), Some(to)) => p.send_to_pos(this, to, speed),
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The installed port.

thread_local! {
    static PORT: RefCell<Option<Rc<dyn ActorPort>>> = const { RefCell::new(None) };
}

/// Install the port the natives of this thread use (the VM's thread, jvm_host §12); returns the previous one.
pub fn install(port: Rc<dyn ActorPort>) -> Option<Rc<dyn ActorPort>> {
    PORT.with(|p| p.borrow_mut().replace(port))
}

/// Remove the installed port; the natives then see no actor.
pub fn uninstall() -> Option<Rc<dyn ActorPort>> {
    PORT.with(|p| p.borrow_mut().take())
}

/// The installed port (cloned out, so that a native re-entered from Java can borrow it again).
fn port() -> Option<Rc<dyn ActorPort>> {
    PORT.with(|p| p.borrow().clone())
}

// ---------------------------------------------------------------------------------------------------------------------
// Values crossing JNI, and the decoded form `dispatch` takes.

/// A decoded argument, for [`dispatch`].
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Int(i32),
    Float(f32),
    Bool(bool),
    Str(JStr),
    Floats(JFloats),
}

/// A native's result, for [`dispatch`].
#[derive(Clone, Debug, PartialEq)]
pub enum Ret {
    Int(i32),
    Float(f32),
    Bool(bool),
    Str(String),
    Void,
}

impl Ret {
    /// The typed record's form of the result.
    pub fn val(&self) -> Val {
        match self {
            Ret::Int(v) => Val::Int(*v),
            Ret::Float(v) => Val::Float(*v),
            Ret::Bool(v) => Val::Bool(*v),
            Ret::Str(v) => Val::Str(Some(v.clone())),
            Ret::Void => Val::Void,
        }
    }
}

/// An argument type: its JNI form and its decoded form.
trait ArgType: Sized {
    type Raw;
    /// # Safety
    /// `raw` must be the native's argument as the VM passed it (a live or null reference for object types).
    unsafe fn from_raw(jni: &Jni, raw: Self::Raw) -> Self;
    fn from_arg(a: &Arg) -> Option<Self>;
    fn show(&self, out: &mut String);
    fn val(&self) -> Val;
}

impl ArgType for i32 {
    type Raw = jint;
    unsafe fn from_raw(_: &Jni, raw: jint) -> i32 {
        raw
    }
    fn from_arg(a: &Arg) -> Option<i32> {
        match a {
            Arg::Int(v) => Some(*v),
            _ => None,
        }
    }
    fn show(&self, out: &mut String) {
        let _ = write!(out, "{self}");
    }
    fn val(&self) -> Val {
        Val::Int(*self)
    }
}

impl ArgType for f32 {
    type Raw = jfloat;
    unsafe fn from_raw(_: &Jni, raw: jfloat) -> f32 {
        raw
    }
    fn from_arg(a: &Arg) -> Option<f32> {
        match a {
            Arg::Float(v) => Some(*v),
            _ => None,
        }
    }
    fn show(&self, out: &mut String) {
        let _ = write!(out, "{self:?}");
    }
    fn val(&self) -> Val {
        Val::Float(*self)
    }
}

impl ArgType for bool {
    type Raw = jboolean;
    unsafe fn from_raw(_: &Jni, raw: jboolean) -> bool {
        raw
    }
    fn from_arg(a: &Arg) -> Option<bool> {
        match a {
            Arg::Bool(v) => Some(*v),
            _ => None,
        }
    }
    fn show(&self, out: &mut String) {
        let _ = write!(out, "{self}");
    }
    fn val(&self) -> Val {
        Val::Bool(*self)
    }
}

impl ArgType for JStr {
    type Raw = jstring;
    unsafe fn from_raw(jni: &Jni, raw: jstring) -> JStr {
        // SAFETY: caller contract.
        unsafe { string_bytes(jni, raw) }
    }
    fn from_arg(a: &Arg) -> Option<JStr> {
        match a {
            Arg::Str(v) => Some(v.clone()),
            _ => None,
        }
    }
    fn show(&self, out: &mut String) {
        match self {
            Some(b) => {
                let _ = write!(out, "{:?}", String::from_utf8_lossy(b));
            }
            None => out.push_str("null"),
        }
    }
    fn val(&self) -> Val {
        Val::bytes(self.as_deref())
    }
}

impl ArgType for JFloats {
    type Raw = jfloatArray;
    unsafe fn from_raw(jni: &Jni, raw: jfloatArray) -> JFloats {
        // SAFETY: caller contract.
        unsafe { float_elements(jni, raw) }
    }
    fn from_arg(a: &Arg) -> Option<JFloats> {
        match a {
            Arg::Floats(v) => Some(v.clone()),
            _ => None,
        }
    }
    fn show(&self, out: &mut String) {
        match self {
            Some(v) => {
                let _ = write!(out, "{v:?}");
            }
            None => out.push_str("null"),
        }
    }
    fn val(&self) -> Val {
        Val::Floats(self.clone())
    }
}

/// A result type: its JNI form (whose zero value [`guarded`] returns on failure).
trait RetType: Sized {
    type Raw: crate::host::JniZero;
    fn into_raw(self, jni: &Jni) -> Self::Raw;
    fn into_ret(self) -> Ret;
}

impl RetType for i32 {
    type Raw = jint;
    fn into_raw(self, _: &Jni) -> jint {
        self
    }
    fn into_ret(self) -> Ret {
        Ret::Int(self)
    }
}

impl RetType for f32 {
    type Raw = jfloat;
    fn into_raw(self, _: &Jni) -> jfloat {
        self
    }
    fn into_ret(self) -> Ret {
        Ret::Float(self)
    }
}

impl RetType for bool {
    type Raw = jboolean;
    fn into_raw(self, _: &Jni) -> jboolean {
        self
    }
    fn into_ret(self) -> Ret {
        Ret::Bool(self)
    }
}

impl RetType for () {
    type Raw = ();
    fn into_raw(self, _: &Jni) {}
    fn into_ret(self) -> Ret {
        Ret::Void
    }
}

impl RetType for String {
    type Raw = jobject;
    /// A new string; `null` if the VM cannot make it (its exception stays pending, jvm_host §8.3 rule 2).
    fn into_raw(self, jni: &Jni) -> jobject {
        java::new_string(jni, &self).unwrap_or(std::ptr::null_mut())
    }
    fn into_ret(self) -> Ret {
        Ret::Str(self)
    }
}

/// The modified UTF-8 bytes of a Java string; `None` for `null` (or if the VM cannot give them).
///
/// # Safety
/// `s` must be null or a live `java.lang.String` reference.
unsafe fn string_bytes(jni: &Jni, s: jstring) -> JStr {
    if s.is_null() {
        return None;
    }
    // SAFETY: caller contract; the chars are released below and not used afterwards.
    unsafe {
        let chars = jni
            .guarded(|e| ((**e).v1_2.GetStringUTFChars)(e, s, std::ptr::null_mut()))
            .ok()
            .filter(|c| !c.is_null())?;
        let bytes = CStr::from_ptr(chars).to_bytes().to_vec();
        ((**jni.raw()).v1_2.ReleaseStringUTFChars)(jni.raw(), s, chars);
        Some(bytes)
    }
}

/// The first three elements (at most) of a `float[]`; `None` for `null`. The array is not written back.
///
/// # Safety
/// `a` must be null or a live `float[]` reference.
unsafe fn float_elements(jni: &Jni, a: jfloatArray) -> JFloats {
    if a.is_null() {
        return None;
    }
    // SAFETY: caller contract; the region read lies within the array (length checked first).
    unsafe {
        let len = jni.guarded(|e| ((**e).v1_2.GetArrayLength)(e, a)).ok()?;
        let n = len.clamp(0, 3);
        let mut buf = vec![0.0f32; usize::try_from(n).unwrap_or(0)];
        jni.guarded(|e| {
            ((**e).v1_2.GetFloatArrayRegion)(e, a, 0, n, buf.as_mut_ptr());
        })
        .ok()?;
        Some(buf)
    }
}

/// The thing guid of the receiver (`Codex.guid`), 0 without a script host on this thread.
fn receiver(env: *mut sys::JNIEnv, this: jobject) -> Guid {
    if env.is_null() || this.is_null() {
        return 0;
    }
    // SAFETY: `env` is the environment the VM passed to the native, `this` its receiver, a `CodexActor` (a `Codex`).
    with_current(|h| unsafe { h.handles.guid_of(&Jni::from_raw(env), this) }).unwrap_or(0)
}

/// Note a call for the test-mode report / natives stream.
fn note(method: &str, this: Guid, detail: impl FnOnce() -> String) {
    if record::is_on() {
        record::note(Call {
            native: format!("{CLASS}.{method}"),
            receiver: Receiver::Object(this),
            detail: detail(),
        });
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The table: JNI functions, registration and dispatch, generated from one list.

macro_rules! actor_natives {
    ($( $method:literal $desc:literal => $imp:ident ( $( $a:ident : $t:ty ),* ) -> $r:ty ; )*) => {
        /// One JNI function per native, in a module named after its implementation.
        mod jni_fns {
            $(
                pub(super) mod $imp {
                    use super::super::*;

                    pub(in super::super) extern "system" fn native(
                        env: *mut sys::JNIEnv,
                        this: jobject,
                        $( $a: <$t as ArgType>::Raw ),*
                    ) -> <$r as RetType>::Raw {
                        let what = concat!("CodexActor.", $method, $desc);
                        guarded(&what, || -> Result<_, std::convert::Infallible> {
                            // SAFETY: `env` is the live environment the VM passed to this native on this thread.
                            let jni = unsafe { Jni::from_raw(env) };
                            let guid = receiver(env, this);
                            // SAFETY: the arguments are this native's, as the VM passed them.
                            $( let $a = unsafe { <$t as ArgType>::from_raw(&jni, $a) }; )*
                            #[allow(unused_mut)]
                            let mut shown = String::new();
                            if record::is_on() {
                                $( ArgType::show(&$a, &mut shown); shown.push(' '); )*
                            }
                            let vals: Vec<Val> = if record::typed_on() {
                                vec![$( ArgType::val(&$a) ),*]
                            } else {
                                Vec::new()
                            };
                            let port = port();
                            let r: $r = super::super::$imp(port.as_deref(), guid, $( $a ),*);
                            if record::typed_on() {
                                record::note_typed(Typed {
                                    class: CLASS,
                                    method: $method.to_owned(),
                                    descriptor: $desc.to_owned(),
                                    receiver: Receiver::Object(guid),
                                    args: vals,
                                    ret: r.clone().into_ret().val(),
                                    names: None,
                                });
                            }
                            note($method, guid, || {
                                let ret = r.clone().into_ret();
                                format!("{shown}-> {ret:?}")
                            });
                            Ok(r.into_raw(&jni))
                        })
                    }
                }
            )*
        }

        /// The (name, descriptor) of every native of this group, in the order of `natives.tsv`.
        pub const NATIVES: &[(&str, &str)] = &[ $( ($method, $desc) ),* ];

        /// The engine's implementation of a declared native of `CodexActor` (matched by name and descriptor,
        /// jvm_host §8.2 rule 4); `None` for any other declaration.
        pub fn actor_native(decl: &NativeDecl) -> Option<*mut c_void> {
            if decl.class != CLASS || decl.is_static {
                return None;
            }
            let f: *mut c_void = match (decl.method.as_str(), decl.descriptor.as_str()) {
                $( ($method, $desc) => jni_fns::$imp::native as *mut c_void, )*
                _ => return None,
            };
            Some(f)
        }

        /// Run a native by name and descriptor with decoded arguments, as the JNI function would with `port`
        /// installed. `None` for an unknown native or arguments of the wrong number or kind.
        pub fn dispatch(
            port: Option<&dyn ActorPort>,
            method: &str,
            descriptor: &str,
            this: Guid,
            args: &[Arg],
        ) -> Option<Ret> {
            match (method, descriptor) {
                $(
                    ($method, $desc) => {
                        let mut it = args.iter();
                        $( let $a = <$t as ArgType>::from_arg(it.next()?)?; )*
                        if it.next().is_some() {
                            return None;
                        }
                        Some($imp(port, this, $( $a ),*).into_ret())
                    }
                )*
                _ => None,
            }
        }
    };
}

actor_natives! {
    "ActorActionCast" "(ILjava/lang/String;)Z" => actor_action_cast(target: i32, n: JStr) -> bool;
    "GetActorClanShapeTemplate" "()Ljava/lang/String;" => get_actor_clan_shape_template() -> String;
    "AIIsDazed" "()I" => ai_is_dazed() -> i32;
    "GetActorSoak" "(I)F" => get_actor_soak(ty: i32) -> f32;
    "GetActorBaseSoak" "(I)F" => get_actor_base_soak(ty: i32) -> f32;
    "AIIsPossessed" "()Z" => ai_is_possessed() -> bool;
    "AIIsPet" "()I" => ai_is_pet() -> i32;
    "SetActorFlags" "(I)I" => set_actor_flags(bits: i32) -> i32;
    "ActorUnfrenzy" "()Z" => actor_unfrenzy() -> bool;
    "CancelActorAction" "()Z" => cancel_actor_action() -> bool;
    "StopActorAction" "()V" => stop_actor_action() -> ();
    "FindActorEffect" "(I)I" => find_actor_effect_id(id: i32) -> i32;
    "FindActorEffect" "(Ljava/lang/String;)I" => find_actor_effect_name(n: JStr) -> i32;
    "FindActorEffect" "(II)I" => find_actor_effect_kind(kind: i32, subtype: i32) -> i32;
    "GetActorAura" "()Ljava/lang/String;" => get_actor_aura() -> String;
    "IsActorRestrained" "()Z" => is_actor_restrained() -> bool;
    "ActorRestrain" "()Z" => actor_restrain() -> bool;
    "SetActorTeam" "(I)I" => set_actor_team(team: i32) -> i32;
    "SetActorOriTeam" "(I)I" => set_actor_ori_team(team: i32) -> i32;
    "SetActorHealth" "(F)F" => set_actor_health(h: f32) -> f32;
    "AIIsFrenzied" "()Z" => ai_is_frenzied() -> bool;
    "GetActorHealth" "()F" => get_actor_health() -> f32;
    "SetActorMaxHealth" "(F)F" => set_actor_max_health(m: f32) -> f32;
    "ActorStill" "()Z" => actor_still() -> bool;
    "ActorShapeShift" "(Ljava/lang/String;I)Z" => actor_shape_shift(template: JStr, flags: i32) -> bool;
    "GetActorDisciplineLevel" "(Ljava/lang/String;)I" => get_actor_discipline_level(n: JStr) -> i32;
    "StopFeeding" "()V" => stop_feeding() -> ();
    "AIUnlockMode" "()Z" => ai_unlock_mode() -> bool;
    "AddToActorInventory" "(I)Z" => add_to_actor_inventory(item: i32) -> bool;
    "EnableActorShield" "(Z)V" => enable_actor_shield(show: bool) -> ();
    "SetActorDisciplineSlot" "(Ljava/lang/String;I)Z" => set_actor_discipline_slot(n: JStr, slot: i32) -> bool;
    "ActorActionPickup" "(II)Z" => actor_action_pickup(item: i32, flags: i32) -> bool;
    "GetActorHeldItem" "()I" => get_actor_held_item() -> i32;
    "AIIsPossessing" "()I" => ai_is_possessing() -> i32;
    "ActorActionActivate" "(II)Z" => actor_action_activate(target: i32, flags: i32) -> bool;
    "SetActorType" "(I)I" => set_actor_type(t: i32) -> i32;
    "GetActorClanId" "()I" => get_actor_clan_id() -> i32;
    "ActorActionUnstake" "(I)Z" => actor_action_unstake(target: i32) -> bool;
    "AIIsModeLocked" "()Z" => ai_is_mode_locked() -> bool;
    "HealActor" "(F)Z" => heal_actor(amount: f32) -> bool;
    "ReviveActor" "(FF)Z" => revive_actor(hp_share: f32, blood_share: f32) -> bool;
    "AIIsMesmerized" "()I" => ai_is_mesmerized() -> i32;
    "GetActorFlags" "()I" => get_actor_flags() -> i32;
    "ClearActorFlags" "(I)I" => clear_actor_flags(bits: i32) -> i32;
    "AIGetNumPets" "()I" => ai_get_num_pets() -> i32;
    "ExpandActorEffect" "(IIZ)Z" => expand_actor_effect_id(id: i32, duration_ms: i32, extend: bool) -> bool;
    "ExpandActorEffect" "(Ljava/lang/String;IZ)Z"
        => expand_actor_effect_name(n: JStr, duration_ms: i32, extend: bool) -> bool;
    "SetActorWalkSpeed" "(F)F" => set_actor_walk_speed(v: f32) -> f32;
    "SetActorRunSpeed" "(F)F" => set_actor_run_speed(v: f32) -> f32;
    "GetActorTeam" "()I" => get_actor_team() -> i32;
    "GetActorOriTeam" "()I" => get_actor_ori_team() -> i32;
    "SetActorPredefinedAura" "(I)V" => set_actor_predefined_aura(aura: i32) -> ();
    "GetActorMaxHealth" "()F" => get_actor_max_health() -> f32;
    "Feed" "(I)Z" => feed(victim: i32) -> bool;
    "AIIsAfraid" "()I" => ai_is_afraid() -> i32;
    "AIGetMindFlags" "()I" => ai_get_mind_flags() -> i32;
    "ActorEndShapeShift" "()Z" => actor_end_shape_shift() -> bool;
    "SetActorClan" "(Ljava/lang/String;)Z" => set_actor_clan(n: JStr) -> bool;
    "SetActorFlags2" "(I)I" => set_actor_flags2(bits: i32) -> i32;
    "GetActorWalkSpeed" "()F" => get_actor_walk_speed() -> f32;
    "GetActorRunSpeed" "()F" => get_actor_run_speed() -> f32;
    "AddActorEffectByLevel" "(Ljava/lang/String;IIIIIF)I" => add_actor_effect_by_level(
        n: JStr, duration_ms: i32, level: i32, creator: i32, flags: i32, iparam: i32, fparam: f32
    ) -> i32;
    "GetActorClan" "()Ljava/lang/String;" => get_actor_clan() -> String;
    "PlayActorMotionSetMode" "(IZF)I" => play_actor_motion_set_mode(motion: i32, base: bool, speed: f32) -> i32;
    "SetActorNoItemArmor" "(Ljava/lang/String;)V" => set_actor_no_item_armor(n: JStr) -> ();
    "GetActorEffectLevel" "(I)I" => get_actor_effect_level_id(id: i32) -> i32;
    "GetActorEffectLevel" "(Ljava/lang/String;)I" => get_actor_effect_level_name(n: JStr) -> i32;
    "GetActorEffectIntParam" "(I)I" => get_actor_effect_int_param_id(id: i32) -> i32;
    "GetActorEffectIntParam" "(Ljava/lang/String;)I" => get_actor_effect_int_param_name(n: JStr) -> i32;
    "DestroyActorHeldItem" "()Z" => destroy_actor_held_item() -> bool;
    "GetActorType" "()I" => get_actor_type() -> i32;
    "OverrideActorWeapon" "(Ljava/lang/String;ZZ)Z"
        => override_actor_weapon(template: JStr, armour_off: bool, fist_meshes: bool) -> bool;
    "ComputeActorEffectsValue" "(II)F" => compute_actor_effects_value(kind: i32, subtype: i32) -> f32;
    "GetActorClanBeckoningTemplate" "()Ljava/lang/String;" => get_actor_clan_beckoning_template() -> String;
    "SetActorXPValue" "(I)I" => set_actor_xp_value(xp: i32) -> i32;
    "AddActorEffectByValue" "(Ljava/lang/String;IFIIIF)I" => add_actor_effect_by_value(
        n: JStr, duration_ms: i32, value: f32, creator: i32, flags: i32, iparam: i32, fparam: f32
    ) -> i32;
    "GetActorEffectValue" "(I)F" => get_actor_effect_value_id(id: i32) -> f32;
    "GetActorEffectValue" "(Ljava/lang/String;)F" => get_actor_effect_value_name(n: JStr) -> f32;
    "GetActorEffectFloatParam" "(I)F" => get_actor_effect_float_param_id(id: i32) -> f32;
    "GetActorEffectFloatParam" "(Ljava/lang/String;)F" => get_actor_effect_float_param_name(n: JStr) -> f32;
    "EnableActorWeapon" "(Z)V" => enable_actor_weapon(show: bool) -> ();
    "SetActorStat" "(IF)F" => set_actor_stat(stat: i32, v: f32) -> f32;
    "SetActorBaseStat" "(IF)F" => set_actor_base_stat(stat: i32, v: f32) -> f32;
    "AISetTarget" "(I)Z" => ai_set_target(target: i32) -> bool;
    "StopActorMotion" "()V" => stop_actor_motion() -> ();
    "RemoveActorEffect" "(I)Z" => remove_actor_effect_id(id: i32) -> bool;
    "RemoveActorEffect" "(Ljava/lang/String;)Z" => remove_actor_effect_name(n: JStr) -> bool;
    "GetActorStat" "(I)F" => get_actor_stat(stat: i32) -> f32;
    "GetActorBaseStat" "(I)F" => get_actor_base_stat(stat: i32) -> f32;
    "AIGetTarget" "()I" => ai_get_target() -> i32;
    "SetActorAura" "(Ljava/lang/String;)V" => set_actor_aura(t: JStr) -> ();
    "PlayActorFoleyMode" "(I)I" => play_actor_foley_mode(event: i32) -> i32;
    "ActorUnrestrain" "()Z" => actor_unrestrain() -> bool;
    "IsActorShapeShifted" "()Z" => is_actor_shape_shifted() -> bool;
    "AIGetMode" "()I" => ai_get_mode() -> i32;
    "AILockMode" "()Z" => ai_lock_mode() -> bool;
    "ActorFrenzy" "()Z" => actor_frenzy() -> bool;
    "GetActorFlags2" "()I" => get_actor_flags2() -> i32;
    "ClearActorFlags2" "(I)I" => clear_actor_flags2(bits: i32) -> i32;
    "SetActorDisciplineLevel" "(Ljava/lang/String;I)Z" => set_actor_discipline_level(n: JStr, level: i32) -> bool;
    "EnableActorArmor" "(Z)V" => enable_actor_armor(show: bool) -> ();
    "SendActorToPos" "([FF)Z" => send_actor_to_pos(to: JFloats, speed: f32) -> bool;
    "GetActorFirstInventoryItem" "()I" => get_actor_first_inventory_item() -> i32;
    "ActorActionCastPos" "([FLjava/lang/String;)Z" => actor_action_cast_pos(at: JFloats, n: JStr) -> bool;
    "ActorActionAttack" "(III)Z" => actor_action_attack(target: i32, mode: i32, flags: i32) -> bool;
    "GetActorXPValue" "()I" => get_actor_xp_value() -> i32;
    "DamageActor" "(FII)Z" => damage_actor(amount: f32, ty: i32, attacker: i32) -> bool;
    "SetActorSoak" "(IF)F" => set_actor_soak(ty: i32, v: f32) -> f32;
    "SetActorBaseSoak" "(IF)F" => set_actor_base_soak(ty: i32, v: f32) -> f32;
    "CancelOverrideActorWeapon" "()Z" => cancel_override_actor_weapon() -> bool;
}
