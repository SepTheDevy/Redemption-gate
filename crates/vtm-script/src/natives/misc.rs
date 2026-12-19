//! The 76 natives of `CodexPlayer`, `CodexSound`, `CodexQuest`, `CodexProjectile`, `CodexCollision`, `CodexItem` and
//! `CodexProp`, as thin adapters onto the game services.
//!
//! Each native resolves its receiver (§1.1: a thing of the class's categories, a quest slot 0..63 that holds a quest,
//! an allocated collision query 0..127, a voice tag), reads its arguments (§1.2 thing ids, §1.3 strings cut to 31
//! bytes with `null` read as the empty string, §1.4 positions), makes the checks and computations the spec gives the
//! native itself (failure values, old-value results, the percent law of §4.5, the quest flag rules A and B, the step
//! rule C, the place lookup of §3.3, the range rule of §4.2), and forwards to one game system through [`MiscPort`].
//! The port is what the natives need from the game; the game layer implements it from its service traits
//! (`vtm_game::services::misc`), including the systems that M6 specifies (party advancement, disciplines, combat,
//! items), whose observable answers are stated on each port method.
//!
//! Layers:
//! * the native semantics, one function per native, taking an optional port, the receiver's `guid` (0 for a static
//!   native) and the decoded arguments ([`dispatch`] reaches them by class, method name and descriptor, for tests and
//!   tools);
//! * the JNI functions bound with `RegisterNatives` ([`misc_native`]): they decode the JNI arguments, run the native
//!   under [`crate::host::guarded`] (jvm_host §8.3: a failure or panic gives the zero value, no Java exception) with
//!   the port installed on this thread ([`install`]), note the call for [`crate::bridge::record`], and encode the
//!   result. Without an installed port every receiver resolves to nothing and every native gives its failure value.

use std::cell::RefCell;
use std::ffi::{CStr, c_void};
use std::fmt::Write as _;
use std::rc::Rc;

use jni::sys::{self, jboolean, jfloat, jfloatArray, jint, jobject, jstring};

use crate::bridge::record::{self, Call, Receiver, Typed, Val};
use crate::bridge::{Guid, InstanceId, java};
use crate::events::host::with_current;
use crate::host::classes::NativeDecl;
use crate::host::{Jni, guarded};

pub use crate::natives::actor::{Arg, JFloats, JStr, Ret};

/// `THING_TYPE_*` values (Codex constants) the natives test.
pub const THING_TYPE_ACTOR: i32 = 0;
pub const THING_TYPE_ITEM: i32 = 1;
pub const THING_TYPE_PROP: i32 = 2;
pub const THING_TYPE_PROJECTILE: i32 = 4;
pub const THING_TYPE_WEAPON: i32 = 5;
pub const THING_TYPE_ARMOR: i32 = 6;
pub const THING_TYPE_PLAYER: i32 = 7;

/// String arguments are used as their first 31 bytes.
pub const NAME_BYTES: usize = 31;

/// `GetPlayerName` of a receiver that is not a player.
pub const ERR_PLAYER_NAME: &str = "***ERR:PlayerName***";
/// Text results of the quest natives for a bad quest and a bad item index.
pub const ERR_BAD_QUEST: &str = "***ERR:Bad Quest***";
pub const ERR_BAD_QITEM: &str = "***ERR:Bad QItem***";

/// Party slots.
pub const MAX_PARTY: usize = 4;
/// The value `AddToParty` sets in the receiver's second actor flag word: the party follow flag
/// (revision 3; `party` §2.5, which owns its effect on following). `RemoveFromParty` keeps it.
pub const PARTY_JOIN_FLAGS2: i32 = 0x1000;

/// `SOUND_FLAG_STREAM`.
pub const SOUND_FLAG_STREAM: i32 = 1024;

/// Quest slots (`MAX_QUESTS`, §5.1); `CodexQuest(int)` stores −1 for a negative id (`INVALID_QUEST_GUID`).
pub const MAX_QUESTS: i32 = 64;
/// `QUEST_FLAG_COMPLETE` / `QUESTITEM_FLAG_COMPLETE`.
pub const QUEST_FLAG_COMPLETE: i32 = 1;
/// The "newly completed" bit set with a completion (rule A, §5.2; no Codex name).
pub const QUEST_FLAG_NEWLY_COMPLETE: i32 = 4;

/// The `DAMAGE_TYPE_*` range.
pub const DAMAGE_TYPES: std::ops::RangeInclusive<i32> = 0..=9;

/// Collision query handles.
pub const MAX_QUERIES: i32 = 128;
/// The thing categories `AcceptType` takes.
pub const QUERY_CATEGORIES: std::ops::RangeInclusive<i32> = 0..=10;
/// The radius a query uses when the given one is not above 0 or is above [`MAX_QUERY_RADIUS`].
pub const DEFAULT_QUERY_RADIUS: f32 = 256.0;
pub const MAX_QUERY_RADIUS: f32 = 5000.0;

/// `ITEM_FLAG_IDENTIFIED`.
pub const ITEM_FLAG_IDENTIFIED: i32 = 2;

/// (x, y, z), world units.
pub type Vec3 = [f32; 3];

/// The world (location) a thing or a script instance is in, as the service numbers them.
pub type WorldId = i32;

/// A sound found by the sound lookup (service-defined).
pub type SoundId = u32;

// ---------------------------------------------------------------------------------------------------------------------
// What the natives ask of the game.

/// The place tables of the current location.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaceTable {
    /// The entrance-place table (`TeleportPartyToEntrance`).
    Entrance,
    /// The conversation-place table (`TeleportPartyToConversation`).
    Conversation,
}

/// The lookup fields of one place record, in table order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlaceKey {
    pub key: i32,
    /// The member order the record is for; 0 for a default record.
    pub order: i32,
}

/// Where a script sound plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    /// `CreateLocal`: unpositioned, at the stereo position −1 (left) .. +1 (right).
    Local { pan: f32 },
    /// `CreateAtPos`: at a fixed position.
    AtPos {
        pos: Vec3,
        min_dist: f32,
        max_dist: f32,
    },
    /// `CreateAtThing`: following a thing.
    AtThing {
        thing: Guid,
        min_dist: f32,
        max_dist: f32,
    },
}

/// A script sound start that passed the native's checks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceStart {
    pub placement: Placement,
    /// The voice volume, a level of the percent law.
    pub level: f32,
    /// The script's flag word as given (`SOUND_FLAG_LOOP`, bit 1, bit 0x100, §4.2 rule 7).
    pub flags: i32,
}

/// The two looping streams of §4.4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Loop {
    Music,
    Ambient,
}

/// A field of a projectile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProjectileField {
    Damage,
    /// `DAMAGE_TYPE_*` 0..9.
    DamageType,
    /// `PROJ_*` flag word.
    Flags,
    /// The owner's thing id, 0 for none (stored unchecked).
    Owner,
}

/// One item of a quest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QuestItem {
    pub flags: i32,
    /// The VALUE awarded on completion (rule A).
    pub value: i32,
    /// Number of steps and current step, unsigned 32-bit numbers kept as their bit patterns (rule C).
    pub steps: i32,
    pub cur_step: i32,
}

/// A step along an actor's inventory list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InventoryStep {
    /// The item added before this one.
    Next,
    /// The item added after this one.
    Prev,
}

/// What the natives of this group need from the game. A receiver argument named `p` (player), `item`, `prop`,
/// `proj`, `slot` or `h` is always one the native has resolved; every other argument is as the native received
/// it after its own checks. Methods take `&self`: a call may re-enter the scripts (events of contract), which may
/// call natives again, so the implementation keeps its state behind interior mutability.
pub trait MiscPort {
    // ---- things

    /// The category (`THING_TYPE_*`) of the live thing with this id; `None` when no thing has it (never called with
    /// 0).
    fn thing_category(&self, thing: Guid) -> Option<i32>;
    /// The world a live thing is in; `None` when it is in none.
    fn thing_world(&self, thing: Guid) -> Option<WorldId>;
    /// The position of a live thing.
    fn thing_position(&self, thing: Guid) -> Vec3;
    /// The world of the thing bound to a script instance (for an item not in a world itself: its owner's world);
    /// `None` for an id that names no instance, an instance without a bound thing, or a thing in no world.
    fn instance_world(&self, id: InstanceId) -> Option<WorldId>;

    // ---- party and player record

    /// The current player, 0 when there is none.
    fn current_player(&self) -> Guid;
    /// The party members in slot order (at most [`MAX_PARTY`]).
    fn party(&self) -> Vec<Guid>;
    /// Whether the player carries `THING_AF_PARTY`.
    fn in_party(&self, p: Guid) -> bool;
    /// Whether the actor carries `THING_AF_DEAD`.
    fn is_dead(&self, a: Guid) -> bool;
    /// A party member becomes the current player, with the effects of §3.1 (camera, panes, cursor, selection shell,
    /// walk marker).
    fn set_current_player(&self, p: Guid);
    /// Append a player that is not a member in the first free slot (the native has checked there is one): it gets
    /// `THING_AF_PARTY`, the party portraits are refreshed and the party AI learns of it.
    fn add_to_party(&self, p: Guid);
    /// Remove a member: later members move up, `THING_AF_PARTY` is cleared (the follow flag 4096 of the second
    /// word is not), the successor rule when it was the current player (game over and revival: M6), portraits
    /// refreshed.
    fn remove_from_party(&self, p: Guid);
    /// The second actor flag word (`GetActorFlags2`).
    fn actor_flags2(&self, a: Guid) -> i32;
    /// Store the second actor flag word.
    fn set_actor_flags2(&self, a: Guid, flags: i32);
    /// Award `xp` experience (§3.2: added to available and total, each limited to 0..100,000,000; rank-up response,
    /// character pane refresh). The native passes |xp|; for −2,147,483,648 that value itself.
    fn award_experience(&self, p: Guid, xp: i32);
    /// A network game's host: the players in the world a party award is shared among (each
    /// gets the quotient of the amount, taken as unsigned, by their number); `None` outside a hosted network game.
    fn network_award_players(&self) -> Option<Vec<Guid>> {
        None
    }
    /// This side is a network game's client.
    fn network_client(&self) -> bool {
        false
    }
    /// `scripts` §4: the network game's slots as this side knows them: per slot 0 … 7 `None` when free, else
    /// the thing id of its player when that player is in a world (0 otherwise); `None` when not connected.
    fn network_slots(&self) -> Option<[Option<Guid>; 8]> {
        None
    }
    /// The lookup fields of the current location's table in table order; `None` without a location.
    fn place_records(&self, table: PlaceTable) -> Option<Vec<PlaceKey>>;
    /// Place a party member on record `index` of the table: position, rotation and sector of the place; its walk
    /// stops and its current action is cancelled.
    fn place_member(&self, member: Guid, table: PlaceTable, index: usize);
    /// The player's display name.
    fn player_name(&self, p: Guid) -> String;
    /// The name (already cut to 31 bytes) becomes the player's; the character pane is refreshed when it is the current
    /// player.
    fn set_player_name(&self, p: Guid, name: &str);
    /// The position in `game.ndg` of the discipline group of that name (ASCII case ignored); `None` when unknown.
    fn discipline_group(&self, name: &str) -> Option<usize>;
    /// The player's level byte for a group.
    fn group_level(&self, p: Guid, group: usize) -> u8;
    fn set_group_level(&self, p: Guid, group: usize, level: u8);
    /// The state mark of the actor's instance of the discipline (found as by `natives actor` §7.1); `None` when
    /// it has no instance of it (also for an unknown name).
    fn discipline_mark(&self, a: Guid, discipline: &str) -> Option<bool>;
    /// Set the mark of an instance the actor has.
    fn set_discipline_mark(&self, a: Guid, discipline: &str, on: bool);
    /// The recast time in ms of the player's selected discipline at level 0..4;
    /// `None` without a selected discipline.
    fn selected_discipline_recast(&self, p: Guid, level: i32) -> Option<i32>;
    /// `SetPlayerHeadModel`: true without change for the current head's name; else
    /// the model must exist with the current head's bone count, then it replaces the head and the head bitmap is
    /// reloaded; false (nothing changes) otherwise and for a player without a head model.
    fn set_head_model(&self, p: Guid, model: &str) -> bool;

    // ---- sound

    /// The world of the current player (the viewer); `None` without one.
    fn player_world(&self) -> Option<WorldId>;
    /// The sound listener's position (the viewer thing's position as last given to the listener, `camera` §4.1).
    fn listener_position(&self) -> Vec3;
    /// Look a non-empty name (already cut) up as a sound effect (`archive lookup` §6: effects, then streamed
    /// audio), loading it as a stream when `stream`; `None` when it finds no sound.
    fn find_sound(&self, name: &str, stream: bool) -> Option<SoundId>;
    /// The per-sound cap: a sound already playing in three voices loses its oldest voice.
    fn make_room(&self, sound: SoundId);
    /// Start a voice: the voice tag (non-zero, distinct among live voices), 0 when no voice could
    /// start (no free voice, a spoken line while the actor's lip sync runs).
    fn start_voice(&self, sound: SoundId, start: &VoiceStart) -> i32;
    /// Stop the voice with this non-zero tag if it is playing.
    fn stop_voice(&self, tag: i32);
    /// `messages thing` §7.4: `CreateAtThing` of a sound for `thing` in a network game's host (the name already
    /// cut, the call's distances, volume percent and flags), whether or not the host plays it. Nothing by default.
    fn net_sound_at_thing(
        &self,
        _thing: Guid,
        _name: &str,
        _min_dist: f32,
        _max_dist: f32,
        _volume: i32,
        _flags: i32,
    ) {
    }
    /// `StartMusic` / `StartAmbient` with a name (already cut): false when it finds no streamed sound (nothing
    /// changes); else the current voice of the loop stops and the new sound starts looping on a 2-D voice, centred, at
    /// the gain of the current level; true.
    fn start_loop(&self, which: Loop, name: &str) -> bool;
    /// Stop the loop; its name becomes empty, its level stays.
    fn stop_loop(&self, which: Loop);
    /// The name of the playing sound of the loop as stored (lower case, without extension), empty when none.
    fn loop_name(&self, which: Loop) -> String;
    /// The loop's level (music 1.0 and ambient 0.25 before any scene sets them).
    fn loop_level(&self, which: Loop) -> f32;
    /// Set the loop's level; a playing voice follows (an ambient voice within its start gain, §4.4 rules 2, 3).
    fn set_loop_level(&self, which: Loop, level: f32);
    /// `PlayVoice` rules 2–4 for a live thing and a non-empty line key (already cut): voice-table lookup,
    /// subtitle, a 2-D centred voice at `level` with lip sync for an actor or player. The sound's length in ms when a
    /// voice started; `None` when there is no sound or no voice.
    fn play_voice_line(&self, thing: Guid, line: &str, level: f32) -> Option<i32>;

    // ---- quests

    /// `Load` (name already cut): the slot of the quest of that name (case-insensitive), or a new one in the lowest
    /// free slot (foley request, and announced as [`MiscPort::quest_changed`] describes: journal, quest-element pulse,
    /// message line; §5.2 revision 4); −1 when the file is not found or all 64 slots are in use.
    fn quest_load(&self, name: &str) -> i32;
    /// Whether slot 0..63 holds a quest.
    fn quest_exists(&self, slot: i32) -> bool;
    /// The quest leaves the log; the journal is refreshed.
    fn quest_destroy(&self, slot: i32);
    fn quest_flags(&self, slot: i32) -> i32;
    fn set_quest_flags(&self, slot: i32, flags: i32);
    /// The quest's VALUE.
    fn quest_value(&self, slot: i32) -> i32;
    /// The current player's "quest completed" foley request (rule A).
    fn quest_completed(&self, slot: i32);
    /// The announcement: after a quest flag change that changed the word, after every item flag call
    /// on a valid item (also when its word stays) and after a step change of rule C: the journal is refreshed, the
    /// status bar's quest element pulses unless the menu is open, the message log gets `UI_QUESTCHANGED`.
    fn quest_changed(&self, slot: i32);
    /// The journal is refreshed, nothing announced (no native calls it since revision 4: rule C announces in full).
    fn journal_refresh(&self);
    /// The text of the quest's long or short key.
    fn quest_text(&self, slot: i32, long: bool) -> String;
    fn quest_item_count(&self, slot: i32) -> i32;
    /// Item `index` (0 ≤ index < count).
    fn quest_item(&self, slot: i32, index: i32) -> QuestItem;
    fn set_quest_item_flags(&self, slot: i32, index: i32, flags: i32);
    fn set_quest_item_steps(&self, slot: i32, index: i32, steps: i32, cur_step: i32);
    /// The text of the item's description (`long`) or name.
    fn quest_item_text(&self, slot: i32, index: i32, long: bool) -> String;

    // ---- projectiles

    fn projectile_field(&self, proj: Guid, field: ProjectileField) -> i32;
    /// Store a field as given (the native has checked a damage type).
    fn set_projectile_field(&self, proj: Guid, field: ProjectileField, value: i32);

    // ---- collision queries

    /// A new query in the lowest free handle 0..127 (filter: no category ignored, 0 results); −1 when all are in use.
    fn query_create(&self) -> i32;
    /// Whether handle 0..127 names an allocated query.
    fn query_exists(&self, h: i32) -> bool;
    fn query_free(&self, h: i32);
    /// The filter excludes every thing category.
    fn query_ignore_all(&self, h: i32);
    /// Category 0..10 is accepted again.
    fn query_accept(&self, h: i32, category: i32);
    /// Run the sphere query of §7 rules 2, 3 in `world` (radius already in (0, 5000]): the number of results, which
    /// the query keeps; `None` when `pos` is in no sector of that world.
    fn query_sphere(&self, h: i32, world: WorldId, pos: Vec3, radius: f32) -> Option<i32>;
    fn query_count(&self, h: i32) -> i32;
    /// Result `index` (0 ≤ index < count).
    fn query_result(&self, h: i32, index: i32) -> Guid;

    // ---- items

    /// The item flag word (`ITEM_FLAG_*`).
    fn item_flags(&self, item: Guid) -> i32;
    fn set_item_flags(&self, item: Guid, flags: i32);
    /// Refresh the item's hover text (a flag change naming `ITEM_FLAG_IDENTIFIED`).
    fn item_hover_refresh(&self, item: Guid);
    /// The neighbour in the holder's inventory list; 0 at the end, or when the item is not in an inventory list.
    fn inventory_step(&self, item: Guid, step: InventoryStep) -> Guid;
    /// `RemoveItemFromInventory`: the holder's id after the drop, 0 when nothing was removed.
    fn remove_from_inventory(&self, item: Guid) -> Guid;

    // ---- props

    /// The prop flag word (not the thing flag word).
    fn prop_flags(&self, prop: Guid) -> i32;
    fn set_prop_flags(&self, prop: Guid, flags: i32);
}

// ---------------------------------------------------------------------------------------------------------------------
// Arguments and shared rules.

/// A string argument: the first 31 bytes; `null` is the empty string.
pub fn cut(s: &JStr) -> String {
    match s {
        Some(b) => String::from_utf8_lossy(&b[..b.len().min(NAME_BYTES)]).into_owned(),
        None => String::new(),
    }
}

/// A position argument: `None` for `null` or fewer than 3 elements.
pub fn vec3(p: &JFloats) -> Option<Vec3> {
    match p.as_deref() {
        Some([x, y, z, ..]) => Some([*x, *y, *z]),
        _ => None,
    }
}

/// The percent law L of §4.5 for a whole percent 0..100: the single-precision number nearest to the exact product
/// p·c, c the single-precision number nearest to 1/100 (one correctly rounded single multiplication).
pub fn level_of_percent(p: i32) -> f32 {
    p as f32 * 0.01_f32
}

/// The volume getters: ⌊level × 100⌋ with the product taken exactly (§4.5; exact in double precision, a
/// single's 24-bit significand times 100 needs 31 bits).
pub fn percent_of_level(level: f32) -> i32 {
    (f64::from(level) * 100.0).floor() as i32
}

/// §4.4 rule 2 (revision 3): switching the music duck on or off first cuts the music and the ambient level to whole
/// percents, P = ⌊100 × L⌋ of the stored single-precision level (the getter's exact product, [`percent_of_level`]),
/// and the level becomes L(P) = P × f32(0.01); the halving of a ducked voice's gain applies to the cut level. The duck
/// itself (conversations) is not a native; the system that switches it applies this to both loop levels.
pub fn duck_cut_level(level: f32) -> f32 {
    level_of_percent(percent_of_level(level))
}

/// §4.4 rule 2 (revision 4): one switch of the duck, on or off (also on while it is already on), or of the mute (D):
/// the music and ambient levels are both cut ([`duck_cut_level`]), the music level then limited to [0, 1]; the cut
/// levels stay. The cut is made on **every** switch, so a level can drop one percent per switch down to one of the 21
/// percents that read back unchanged. Takes and gives (music, ambient).
pub fn duck_switch_levels(music: f32, ambient: f32) -> (f32, f32) {
    (
        duck_cut_level(music).clamp(0.0, 1.0),
        duck_cut_level(ambient),
    )
}

/// The music and ambient setters: above 100 and any negative percent give 100.
fn loop_percent(p: i32) -> i32 {
    if (0..=100).contains(&p) { p } else { 100 }
}

/// The record of `table` for party member `n` (1-based) and `key`: the first record with that key and order
/// n; else the n-th record with that key and order 0 in table order, or the last of them when there are fewer; `None`
/// when the key has no such record.
pub fn find_place(records: &[PlaceKey], key: i32, n: usize) -> Option<usize> {
    let order = i32::try_from(n).ok();
    if let Some(i) = records
        .iter()
        .position(|r| r.key == key && Some(r.order) == order)
    {
        return Some(i);
    }
    let defaults: Vec<usize> = records
        .iter()
        .enumerate()
        .filter(|(_, r)| r.key == key && r.order == 0)
        .map(|(i, _)| i)
        .collect();
    let last = defaults.len().checked_sub(1)?;
    Some(defaults[n.saturating_sub(1).min(last)])
}

/// The Euclidean distance between two positions, in double precision.
fn distance(a: Vec3, b: Vec3) -> f64 {
    let d = [0, 1, 2].map(|i| f64::from(a[i]) - f64::from(b[i]));
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

type P<'a> = Option<&'a dyn MiscPort>;

/// The category of a thing id argument; `None` for no thing.
fn category(p: &dyn MiscPort, thing: Guid) -> Option<i32> {
    if thing == 0 {
        None
    } else {
        p.thing_category(thing)
    }
}

/// The port when `this` names a live thing whose category passes `ok`.
fn thing_of(p: P<'_>, this: Guid, ok: impl Fn(i32) -> bool) -> Option<&dyn MiscPort> {
    let p = p?;
    category(p, this).filter(|c| ok(*c)).map(|_| p)
}

fn player(p: P<'_>, this: Guid) -> Option<&dyn MiscPort> {
    thing_of(p, this, |c| c == THING_TYPE_PLAYER)
}

// ---------------------------------------------------------------------------------------------------------------------
// §3 CodexPlayer.

fn get_current_player(p: P<'_>, _: Guid) -> i32 {
    p.map_or(0, |p| p.current_player())
}

fn get_num_party_players(p: P<'_>, _: Guid) -> i32 {
    p.map_or(0, |p| i32::try_from(p.party().len()).unwrap_or(0))
}

fn get_party_player(p: P<'_>, _: Guid, slot: i32) -> i32 {
    let Some(p) = p else { return 0 };
    usize::try_from(slot)
        .ok()
        .and_then(|s| p.party().get(s).copied())
        .unwrap_or(0)
}

fn set_current_player(p: P<'_>, this: Guid) -> bool {
    let Some(p) = player(p, this) else {
        return false;
    };
    if p.current_player() == this {
        return true;
    }
    if !p.in_party(this) {
        return false;
    }
    p.set_current_player(this);
    true
}

fn add_to_party(p: P<'_>, this: Guid) -> bool {
    let Some(p) = player(p, this) else {
        return false;
    };
    if p.party().len() >= MAX_PARTY || p.in_party(this) {
        return false;
    }
    p.add_to_party(this);
    p.set_actor_flags2(this, p.actor_flags2(this) | PARTY_JOIN_FLAGS2);
    true
}

fn remove_from_party(p: P<'_>, this: Guid) -> bool {
    let Some(p) = player(p, this) else {
        return false;
    };
    if !p.in_party(this) {
        return false;
    }
    p.remove_from_party(this);
    true
}

/// |xp|; −2,147,483,648 stays itself.
fn magnitude(xp: i32) -> i32 {
    xp.wrapping_abs()
}

fn award_player_experience(p: P<'_>, this: Guid, xp: i32) -> bool {
    let Some(p) = player(p, this) else {
        return false;
    };
    // `scripts` §5.3, §6.2: nothing changes on a network game's client.
    if !p.network_client() {
        p.award_experience(this, magnitude(xp));
    }
    true
}

/// Every party member without `THING_AF_DEAD`, in slot order, gets |xp|; nothing on a network game's client.
fn award_party(p: &dyn MiscPort, xp: i32) {
    if p.network_client() {
        return;
    }
    if let Some(players) = p.network_award_players() {
        if players.is_empty() {
            return;
        }
        let share = (xp as u32) / players.len() as u32;
        for m in players {
            p.award_experience(m, share.min(i32::MAX as u32) as i32);
        }
        return;
    }
    for m in p.party() {
        if !p.is_dead(m) {
            p.award_experience(m, magnitude(xp));
        }
    }
}

fn award_party_experience(p: P<'_>, _: Guid, xp: i32) {
    if let Some(p) = p {
        award_party(p, xp);
    }
}

/// §3.3: the whole party moves; `thing` is only a gate.
fn teleport_party(p: P<'_>, table: PlaceTable, thing: Guid, key: i32) -> bool {
    let Some(p) = p else { return false };
    if !matches!(
        category(p, thing),
        Some(THING_TYPE_ACTOR | THING_TYPE_PLAYER)
    ) {
        return false;
    }
    let Some(records) = p.place_records(table) else {
        return false;
    };
    for (i, member) in p.party().into_iter().enumerate() {
        let Some(index) = find_place(&records, key, i + 1) else {
            return false;
        };
        p.place_member(member, table, index);
    }
    true
}

fn teleport_party_to_entrance(p: P<'_>, _: Guid, thing: i32, key: i32) -> bool {
    teleport_party(p, PlaceTable::Entrance, thing, key)
}

fn teleport_party_to_conversation(p: P<'_>, _: Guid, thing: i32, key: i32) -> bool {
    teleport_party(p, PlaceTable::Conversation, thing, key)
}

fn get_player_name(p: P<'_>, this: Guid) -> String {
    player(p, this).map_or_else(|| ERR_PLAYER_NAME.to_owned(), |p| p.player_name(this))
}

fn set_player_name(p: P<'_>, this: Guid, name: JStr) -> bool {
    let Some(p) = player(p, this) else {
        return false;
    };
    p.set_player_name(this, &cut(&name));
    true
}

fn get_player_group_level(p: P<'_>, this: Guid, group: JStr) -> i32 {
    let Some(p) = player(p, this) else { return -1 };
    p.discipline_group(&cut(&group))
        .map_or(-1, |g| i32::from(p.group_level(this, g)))
}

fn set_player_group_level(p: P<'_>, this: Guid, group: JStr, level: i32) -> i32 {
    let Some(p) = player(p, this) else { return -1 };
    let Some(g) = p.discipline_group(&cut(&group)) else {
        return -1;
    };
    let old = p.group_level(this, g);
    // level mod 256.
    p.set_group_level(this, g, level.rem_euclid(256) as u8);
    i32::from(old)
}

fn get_player_discipline_state(p: P<'_>, this: Guid, discipline: JStr) -> bool {
    player(p, this)
        .and_then(|p| p.discipline_mark(this, &cut(&discipline)))
        .unwrap_or(false)
}

fn set_player_discipline_state(p: P<'_>, this: Guid, discipline: JStr, on: bool) -> bool {
    let Some(p) = player(p, this) else {
        return false;
    };
    let name = cut(&discipline);
    let Some(old) = p.discipline_mark(this, &name) else {
        return false;
    };
    p.set_discipline_mark(this, &name, on);
    old
}

fn get_player_discipline_reload_time(p: P<'_>, this: Guid, level: i32) -> i32 {
    let Some(p) = player(p, this) else { return -1 };
    if !(0..=4).contains(&level) {
        return -1;
    }
    p.selected_discipline_recast(this, level).unwrap_or(-1)
}

fn set_player_head_model(p: P<'_>, this: Guid, model: JStr) -> bool {
    player(p, this).is_some_and(|p| p.set_head_model(this, &cut(&model)))
}

/// The multiplayer getters: their offline values outside a network game.
fn get_max_mp_players(p: P<'_>, _: Guid) -> i32 {
    if p.and_then(|p| p.network_slots()).is_some() {
        8
    } else {
        0
    }
}

fn get_num_mp_players(p: P<'_>, _: Guid) -> i32 {
    p.and_then(|p| p.network_slots())
        .map_or(0, |s| s.iter().filter(|x| x.is_some()).count() as i32)
}

fn get_mp_player(p: P<'_>, _: Guid, slot: i32) -> i32 {
    let Some(slots) = p.and_then(|p| p.network_slots()) else {
        return 0;
    };
    usize::try_from(slot)
        .ok()
        .and_then(|k| slots.get(k).copied().flatten())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------------------------------------------------
// §4 CodexSound.

/// The common steps of a script sound start after the gate: name, lookup, cap, range, start.
fn start_sound(
    p: &dyn MiscPort,
    name: &JStr,
    flags: i32,
    at: Option<(Vec3, f32)>,
    start: VoiceStart,
) -> i32 {
    let name = cut(name);
    if name.is_empty() {
        return 0;
    }
    let Some(sound) = p.find_sound(&name, flags & SOUND_FLAG_STREAM != 0) else {
        return 0;
    };
    p.make_room(sound);
    if let Some((pos, max_dist)) = at
        && distance(pos, p.listener_position()) > f64::from(max_dist)
    {
        return 0;
    }
    p.start_voice(sound, &start)
}

/// The voice volume of a script sound: negative counts as 0.
fn sound_level(volume: i32) -> f32 {
    level_of_percent(volume.clamp(0, 100))
}

/// The world in which a local or positional sound plays: from the codex id; none for id 0.
fn codex_world(p: &dyn MiscPort, codex_id: i32) -> Option<WorldId> {
    if codex_id == 0 {
        None
    } else {
        p.instance_world(codex_id)
    }
}

#[allow(clippy::too_many_arguments)]
fn create_local(
    p: P<'_>,
    _: Guid,
    codex_id: i32,
    name: JStr,
    volume: i32,
    pan: i32,
    flags: i32,
    _unused: i32,
) -> i32 {
    let Some(p) = p else { return 0 };
    if codex_world(p, codex_id).is_none() {
        return 0;
    }
    let start = VoiceStart {
        placement: Placement::Local {
            pan: pan.clamp(-100, 100) as f32 / 100.0,
        },
        level: sound_level(volume),
        flags,
    };
    start_sound(p, &name, flags, None, start)
}

#[allow(clippy::too_many_arguments)]
fn create_at_pos(
    p: P<'_>,
    _: Guid,
    codex_id: i32,
    name: JStr,
    min_dist: f32,
    max_dist: f32,
    volume: i32,
    _unused: i32,
    flags: i32,
    pos: JFloats,
) -> i32 {
    let (Some(p), Some(pos)) = (p, vec3(&pos)) else {
        return 0;
    };
    let Some(world) = codex_world(p, codex_id) else {
        return 0;
    };
    if p.player_world() != Some(world) {
        return 0;
    }
    let start = VoiceStart {
        placement: Placement::AtPos {
            pos,
            min_dist,
            max_dist,
        },
        level: sound_level(volume),
        flags,
    };
    start_sound(p, &name, flags, Some((pos, max_dist)), start)
}

#[allow(clippy::too_many_arguments)]
fn create_at_thing(
    p: P<'_>,
    _: Guid,
    _codex_id: i32,
    name: JStr,
    min_dist: f32,
    max_dist: f32,
    volume: i32,
    _unused: i32,
    flags: i32,
    thing: i32,
) -> i32 {
    let Some(p) = p else { return 0 };
    if category(p, thing).is_none() {
        return 0;
    }
    p.net_sound_at_thing(thing, &cut(&name), min_dist, max_dist, volume, flags);
    let Some(world) = p.thing_world(thing) else {
        return 0;
    };
    if p.player_world() != Some(world) {
        return 0;
    }
    let start = VoiceStart {
        placement: Placement::AtThing {
            thing,
            min_dist,
            max_dist,
        },
        level: sound_level(volume),
        flags,
    };
    start_sound(
        p,
        &name,
        flags,
        Some((p.thing_position(thing), max_dist)),
        start,
    )
}

fn stop(p: P<'_>, this: Guid) {
    if let Some(p) = p
        && this != 0
    {
        p.stop_voice(this);
    }
}

fn start_loop(p: P<'_>, which: Loop, name: &JStr, volume: i32) -> bool {
    let Some(p) = p else { return false };
    if !p.start_loop(which, &cut(name)) {
        return false;
    }
    p.set_loop_level(which, level_of_percent(loop_percent(volume)));
    true
}

fn start_music(p: P<'_>, _: Guid, name: JStr, volume: i32) -> bool {
    start_loop(p, Loop::Music, &name, volume)
}

fn start_ambient(p: P<'_>, _: Guid, name: JStr, volume: i32) -> bool {
    start_loop(p, Loop::Ambient, &name, volume)
}

fn stop_music(p: P<'_>, _: Guid) {
    if let Some(p) = p {
        p.stop_loop(Loop::Music);
    }
}

fn stop_ambient(p: P<'_>, _: Guid) {
    if let Some(p) = p {
        p.stop_loop(Loop::Ambient);
    }
}

fn get_music_name(p: P<'_>, _: Guid) -> String {
    p.map(|p| p.loop_name(Loop::Music)).unwrap_or_default()
}

fn get_ambient_name(p: P<'_>, _: Guid) -> String {
    p.map(|p| p.loop_name(Loop::Ambient)).unwrap_or_default()
}

fn set_loop_volume(p: P<'_>, which: Loop, percent: i32) {
    if let Some(p) = p {
        p.set_loop_level(which, level_of_percent(loop_percent(percent)));
    }
}

fn set_music_volume(p: P<'_>, _: Guid, percent: i32) {
    set_loop_volume(p, Loop::Music, percent);
}

fn set_ambient_volume(p: P<'_>, _: Guid, percent: i32) {
    set_loop_volume(p, Loop::Ambient, percent);
}

fn get_music_volume(p: P<'_>, _: Guid) -> i32 {
    p.map_or(0, |p| percent_of_level(p.loop_level(Loop::Music)))
}

fn get_ambient_volume(p: P<'_>, _: Guid) -> i32 {
    p.map_or(0, |p| percent_of_level(p.loop_level(Loop::Ambient)))
}

fn play_voice(p: P<'_>, _: Guid, thing: i32, line: JStr, volume: i32) -> f32 {
    let Some(p) = p else { return 0.0 };
    let line = cut(&line);
    if line.is_empty() || category(p, thing).is_none() {
        return 0.0;
    }
    // A negative volume counts by its magnitude; −2,147,483,648 as above 100.
    let percent = i32::try_from(volume.unsigned_abs().min(100)).unwrap_or(100);
    p.play_voice_line(thing, &line, level_of_percent(percent))
        .map_or(0.0, |ms| (ms.max(0) / 1000) as f32)
}

// ---------------------------------------------------------------------------------------------------------------------
// §5 CodexQuest.

/// The port when `slot` holds a quest.
fn quest(p: P<'_>, slot: Guid) -> Option<&dyn MiscPort> {
    let p = p?;
    ((0..MAX_QUESTS).contains(&slot) && p.quest_exists(slot)).then_some(p)
}

/// The port and item when `slot` holds a quest and `index` names one of its items.
fn quest_item(p: P<'_>, slot: Guid, index: i32) -> Option<(&dyn MiscPort, QuestItem)> {
    let p = quest(p, slot)?;
    ((0..p.quest_item_count(slot)).contains(&index)).then(|| (p, p.quest_item(slot, index)))
}

/// Rule A on a flag word: OR, and when bit 1 goes from 0 to 1, bit 4 too. The new word and whether it completed.
fn rule_a(old: i32, bits: i32) -> (i32, bool) {
    let new = old | bits;
    let completed = old & QUEST_FLAG_COMPLETE == 0 && new & QUEST_FLAG_COMPLETE != 0;
    let new = if completed {
        new | QUEST_FLAG_NEWLY_COMPLETE
    } else {
        new
    };
    (new, completed)
}

/// Rule B on a flag word: AND NOT, and clearing bit 1 while it is set clears bit 4 too.
fn rule_b(old: i32, bits: i32) -> i32 {
    let new = old & !bits;
    if old & QUEST_FLAG_COMPLETE != 0 && new & QUEST_FLAG_COMPLETE == 0 {
        new & !QUEST_FLAG_NEWLY_COMPLETE
    } else {
        new
    }
}

/// The award of a completion: the VALUE to the party as by `AwardPartyExperience(VALUE)`; 0 awards nothing.
fn award_value(p: &dyn MiscPort, value: i32) {
    if value != 0 {
        award_party(p, value);
    }
}

fn load(p: P<'_>, _: Guid, name: JStr) -> i32 {
    p.map_or(-1, |p| p.quest_load(&cut(&name)))
}

fn destroy(p: P<'_>, this: Guid) -> bool {
    let Some(p) = quest(p, this) else {
        return false;
    };
    p.quest_destroy(this);
    true
}

fn get_flags(p: P<'_>, this: Guid) -> i32 {
    quest(p, this).map_or(-1, |p| p.quest_flags(this))
}

fn set_flags(p: P<'_>, this: Guid, bits: i32) -> i32 {
    let Some(p) = quest(p, this) else { return -1 };
    let old = p.quest_flags(this);
    let (new, completed) = rule_a(old, bits);
    if new != old {
        p.set_quest_flags(this, new);
        if completed {
            award_value(p, p.quest_value(this));
            p.quest_completed(this);
        }
        p.quest_changed(this);
    }
    old
}

fn clear_flags(p: P<'_>, this: Guid, bits: i32) -> i32 {
    let Some(p) = quest(p, this) else { return -1 };
    let old = p.quest_flags(this);
    let new = rule_b(old, bits);
    if new != old {
        p.set_quest_flags(this, new);
        p.quest_changed(this);
    }
    old
}

fn get_num_items(p: P<'_>, this: Guid) -> i32 {
    quest(p, this).map_or(-1, |p| p.quest_item_count(this))
}

fn get_description(p: P<'_>, this: Guid, long: bool) -> String {
    quest(p, this).map_or_else(|| ERR_BAD_QUEST.to_owned(), |p| p.quest_text(this, long))
}

fn get_item_description(p: P<'_>, this: Guid, index: i32, long: bool) -> String {
    if quest(p, this).is_none() {
        return ERR_BAD_QUEST.to_owned();
    }
    quest_item(p, this, index).map_or_else(
        || ERR_BAD_QITEM.to_owned(),
        |(p, _)| p.quest_item_text(this, index, long),
    )
}

fn quest_get_item_flags(p: P<'_>, this: Guid, index: i32) -> i32 {
    quest_item(p, this, index).map_or(-1, |(_, it)| it.flags)
}

fn quest_set_item_flags(p: P<'_>, this: Guid, index: i32, bits: i32) -> i32 {
    let Some((p, it)) = quest_item(p, this, index) else {
        return -1;
    };
    let (new, completed) = rule_a(it.flags, bits);
    if new != it.flags {
        p.set_quest_item_flags(this, index, new);
    }
    if completed {
        award_value(p, it.value);
    }
    p.quest_changed(this);
    it.flags
}

fn quest_clear_item_flags(p: P<'_>, this: Guid, index: i32, bits: i32) -> i32 {
    let Some((p, it)) = quest_item(p, this, index) else {
        return -1;
    };
    let new = rule_b(it.flags, bits);
    if new != it.flags {
        p.set_quest_item_flags(this, index, new);
    }
    p.quest_changed(this);
    it.flags
}

fn get_item_num_steps(p: P<'_>, this: Guid, index: i32) -> i32 {
    quest_item(p, this, index).map_or(-1, |(_, it)| it.steps)
}

fn get_item_cur_step(p: P<'_>, this: Guid, index: i32) -> i32 {
    quest_item(p, this, index).map_or(-1, |(_, it)| it.cur_step)
}

/// Rule C, `SetItemNumSteps`.
fn set_item_num_steps(p: P<'_>, this: Guid, index: i32, n: i32) -> i32 {
    let Some((p, it)) = quest_item(p, this, index) else {
        return -1;
    };
    if n == it.steps {
        return it.steps;
    }
    let steps = n.unsigned_abs();
    let cur = it.cur_step as u32;
    let cur = if cur < steps {
        cur
    } else {
        steps.wrapping_sub(1)
    };
    p.set_quest_item_steps(this, index, steps as i32, cur as i32);
    p.quest_changed(this);
    it.steps
}

/// Rule C, `SetItemCurStep`.
fn set_item_cur_step(p: P<'_>, this: Guid, index: i32, s: i32) -> i32 {
    let Some((p, it)) = quest_item(p, this, index) else {
        return -1;
    };
    if s == it.cur_step {
        return it.cur_step;
    }
    let step = s.unsigned_abs();
    if step < it.steps as u32 {
        p.set_quest_item_steps(this, index, it.steps, step as i32);
    }
    p.quest_changed(this);
    it.cur_step
}

// ---------------------------------------------------------------------------------------------------------------------
// §6 CodexProjectile.

fn projectile(p: P<'_>, this: Guid) -> Option<&dyn MiscPort> {
    thing_of(p, this, |c| c == THING_TYPE_PROJECTILE)
}

fn replace_field(
    p: P<'_>,
    this: Guid,
    field: ProjectileField,
    fail: i32,
    v: impl FnOnce(i32) -> i32,
) -> i32 {
    let Some(p) = projectile(p, this) else {
        return fail;
    };
    let old = p.projectile_field(this, field);
    p.set_projectile_field(this, field, v(old));
    old
}

fn get_projectile_damage(p: P<'_>, this: Guid) -> i32 {
    projectile(p, this).map_or(0, |p| p.projectile_field(this, ProjectileField::Damage))
}

fn set_projectile_damage(p: P<'_>, this: Guid, damage: i32) -> i32 {
    replace_field(p, this, ProjectileField::Damage, 0, |_| damage)
}

fn get_projectile_damage_type(p: P<'_>, this: Guid) -> i32 {
    projectile(p, this).map_or(-1, |p| {
        p.projectile_field(this, ProjectileField::DamageType)
    })
}

fn set_projectile_damage_type(p: P<'_>, this: Guid, ty: i32) -> i32 {
    if projectile(p, this).is_none() || !DAMAGE_TYPES.contains(&ty) {
        return -1;
    }
    replace_field(p, this, ProjectileField::DamageType, -1, |_| ty)
}

fn get_projectile_flags(p: P<'_>, this: Guid) -> i32 {
    projectile(p, this).map_or(0, |p| p.projectile_field(this, ProjectileField::Flags))
}

fn set_projectile_flags(p: P<'_>, this: Guid, bits: i32) -> i32 {
    replace_field(p, this, ProjectileField::Flags, 0, |old| old | bits)
}

fn clear_projectile_flags(p: P<'_>, this: Guid, bits: i32) -> i32 {
    replace_field(p, this, ProjectileField::Flags, 0, |old| old & !bits)
}

fn get_projectile_owner(p: P<'_>, this: Guid) -> i32 {
    projectile(p, this).map_or(0, |p| p.projectile_field(this, ProjectileField::Owner))
}

fn set_projectile_owner(p: P<'_>, this: Guid, owner: i32) -> i32 {
    replace_field(p, this, ProjectileField::Owner, 0, |_| owner)
}

// ---------------------------------------------------------------------------------------------------------------------
// §7 CodexCollision.

/// The port when `h` names an allocated query.
fn query(p: P<'_>, h: Guid) -> Option<&dyn MiscPort> {
    let p = p?;
    ((0..MAX_QUERIES).contains(&h) && p.query_exists(h)).then_some(p)
}

fn create(p: P<'_>, _: Guid) -> i32 {
    p.map_or(-1, |p| p.query_create())
}

fn free(p: P<'_>, this: Guid) {
    if let Some(p) = query(p, this) {
        p.query_free(this);
    }
}

fn ignore_all(p: P<'_>, this: Guid) {
    if let Some(p) = query(p, this) {
        p.query_ignore_all(this);
    }
}

fn accept_type(p: P<'_>, this: Guid, category: i32) {
    if let Some(p) = query(p, this)
        && QUERY_CATEGORIES.contains(&category)
    {
        p.query_accept(this, category);
    }
}

/// §7 rule 2: a radius not above 0 (NaN included) or above 5000 becomes 256.
pub fn query_radius(radius: f32) -> f32 {
    if radius > 0.0 && radius <= MAX_QUERY_RADIUS {
        radius
    } else {
        DEFAULT_QUERY_RADIUS
    }
}

fn things_in_sphere(p: P<'_>, this: Guid, pos: JFloats, radius: f32, thing: i32) -> i32 {
    let (Some(p), Some(pos)) = (query(p, this), vec3(&pos)) else {
        return -1;
    };
    if category(p, thing).is_none() {
        return -1;
    }
    let Some(world) = p.thing_world(thing) else {
        return -1;
    };
    p.query_sphere(this, world, pos, query_radius(radius))
        .unwrap_or(-1)
}

fn get_num_results(p: P<'_>, this: Guid) -> i32 {
    query(p, this).map_or(0, |p| p.query_count(this))
}

fn get_result(p: P<'_>, this: Guid, index: i32) -> i32 {
    let Some(p) = query(p, this) else { return 0 };
    if (0..p.query_count(this)).contains(&index) {
        p.query_result(this, index)
    } else {
        0
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// §8 CodexItem.

fn item(p: P<'_>, this: Guid) -> Option<&dyn MiscPort> {
    thing_of(p, this, |c| {
        matches!(c, THING_TYPE_ITEM | THING_TYPE_WEAPON | THING_TYPE_ARMOR)
    })
}

fn get_item_flags(p: P<'_>, this: Guid) -> i32 {
    item(p, this).map_or(0, |p| p.item_flags(this))
}

fn change_item_flags(p: P<'_>, this: Guid, bits: i32, v: impl FnOnce(i32) -> i32) -> i32 {
    let Some(p) = item(p, this) else { return 0 };
    let old = p.item_flags(this);
    p.set_item_flags(this, v(old));
    if bits & ITEM_FLAG_IDENTIFIED != 0 {
        p.item_hover_refresh(this);
    }
    old
}

fn set_item_flags(p: P<'_>, this: Guid, bits: i32) -> i32 {
    change_item_flags(p, this, bits, |old| old | bits)
}

fn clear_item_flags(p: P<'_>, this: Guid, bits: i32) -> i32 {
    change_item_flags(p, this, bits, |old| old & !bits)
}

fn get_next_inventory_item(p: P<'_>, this: Guid) -> i32 {
    item(p, this).map_or(0, |p| p.inventory_step(this, InventoryStep::Next))
}

fn get_prev_inventory_item(p: P<'_>, this: Guid) -> i32 {
    item(p, this).map_or(0, |p| p.inventory_step(this, InventoryStep::Prev))
}

fn remove_item_from_inventory(p: P<'_>, this: Guid) -> i32 {
    item(p, this).map_or(0, |p| p.remove_from_inventory(this))
}

// ---------------------------------------------------------------------------------------------------------------------
// §9 CodexProp.

fn prop(p: P<'_>, this: Guid) -> Option<&dyn MiscPort> {
    thing_of(p, this, |c| c == THING_TYPE_PROP)
}

fn get_prop_flags(p: P<'_>, this: Guid) -> i32 {
    prop(p, this).map_or(0, |p| p.prop_flags(this))
}

fn set_prop_flags(p: P<'_>, this: Guid, bits: i32) -> i32 {
    let Some(p) = prop(p, this) else { return 0 };
    let old = p.prop_flags(this);
    p.set_prop_flags(this, old | bits);
    old
}

fn clear_prop_flags(p: P<'_>, this: Guid, bits: i32) -> i32 {
    let Some(p) = prop(p, this) else { return 0 };
    let old = p.prop_flags(this);
    p.set_prop_flags(this, old & !bits);
    old
}

// ---------------------------------------------------------------------------------------------------------------------
// The installed port.

thread_local! {
    static PORT: RefCell<Option<Rc<dyn MiscPort>>> = const { RefCell::new(None) };
}

/// Install the port the natives of this thread use (the VM's thread, jvm_host §12); returns the previous one.
pub fn install(port: Rc<dyn MiscPort>) -> Option<Rc<dyn MiscPort>> {
    PORT.with(|p| p.borrow_mut().replace(port))
}

/// Remove the installed port; the natives then give their failure values.
pub fn uninstall() -> Option<Rc<dyn MiscPort>> {
    PORT.with(|p| p.borrow_mut().take())
}

/// The installed port (cloned out, so that a native re-entered from Java can borrow it again).
fn port() -> Option<Rc<dyn MiscPort>> {
    PORT.with(|p| p.borrow().clone())
}

// ---------------------------------------------------------------------------------------------------------------------
// Values crossing JNI.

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

/// The `guid` of an instance native's receiver (a thing id, voice tag, quest slot or query handle); 0 without a
/// script host on this thread.
fn receiver(env: *mut sys::JNIEnv, this: jobject) -> Guid {
    if env.is_null() || this.is_null() {
        return 0;
    }
    // SAFETY: `env` is the environment the VM passed to the native, `this` its receiver, a `Codex` object.
    with_current(|h| unsafe { h.handles.guid_of(&Jni::from_raw(env), this) }).unwrap_or(0)
}

/// Note a call for the test-mode report / natives stream.
fn note(class: &str, method: &str, is_static: bool, this: Guid, detail: impl FnOnce() -> String) {
    if record::is_on() {
        record::note(Call {
            native: format!("{class}.{method}"),
            receiver: if is_static {
                Receiver::Static
            } else {
                Receiver::Object(this)
            },
            detail: detail(),
        });
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The table: JNI functions, registration and dispatch, generated from one list.

macro_rules! misc_natives {
    ($( $class:literal $method:literal $desc:literal $static:literal
        => $imp:ident ( $( $a:ident : $t:ty ),* ) -> $r:ty ; )*) => {
        /// One JNI function per native, in a module named after its implementation.
        mod jni_fns {
            $(
                pub(super) mod $imp {
                    use super::super::*;

                    #[allow(clippy::too_many_arguments)]
                    pub(in super::super) extern "system" fn native(
                        env: *mut sys::JNIEnv,
                        this: jobject,
                        $( $a: <$t as ArgType>::Raw ),*
                    ) -> <$r as RetType>::Raw {
                        let what = concat!($class, ".", $method, $desc);
                        guarded(&what, || -> Result<_, std::convert::Infallible> {
                            // SAFETY: `env` is the live environment the VM passed to this native on this thread.
                            let jni = unsafe { Jni::from_raw(env) };
                            // A static native's second argument is its class, not a receiver.
                            let guid = if $static { 0 } else { receiver(env, this) };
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
                                    class: $class,
                                    method: $method.to_owned(),
                                    descriptor: $desc.to_owned(),
                                    receiver: if $static { Receiver::Static } else { Receiver::Object(guid) },
                                    args: vals,
                                    ret: r.clone().into_ret().val(),
                                    names: None,
                                });
                            }
                            note($class, $method, $static, guid, || {
                                let ret = r.clone().into_ret();
                                format!("{shown}-> {ret:?}")
                            });
                            Ok(r.into_raw(&jni))
                        })
                    }
                }
            )*
        }

        /// (class, name, descriptor, static) of every native of this group, in the order of the spec's index.
        pub const NATIVES: &[(&str, &str, &str, bool)] = &[ $( ($class, $method, $desc, $static) ),* ];

        /// The engine's implementation of a declared native of this group (matched by class, name, descriptor and
        /// kind, jvm_host §8.2 rule 4); `None` for any other declaration.
        pub fn misc_native(decl: &NativeDecl) -> Option<*mut c_void> {
            let f: *mut c_void = match (
                decl.class.as_str(),
                decl.method.as_str(),
                decl.descriptor.as_str(),
                decl.is_static,
            ) {
                $( ($class, $method, $desc, $static) => jni_fns::$imp::native as *mut c_void, )*
                _ => return None,
            };
            Some(f)
        }

        /// Run a native by class, name and descriptor with decoded arguments, as the JNI function would with `port`
        /// installed; `this` is the receiver's `guid` (ignored by static natives). `None` for an unknown native or
        /// arguments of the wrong number or kind.
        pub fn dispatch(
            port: Option<&dyn MiscPort>,
            class: &str,
            method: &str,
            descriptor: &str,
            this: Guid,
            args: &[Arg],
        ) -> Option<Ret> {
            match (class, method, descriptor) {
                $(
                    ($class, $method, $desc) => {
                        let mut it = args.iter();
                        $( let $a = <$t as ArgType>::from_arg(it.next()?)?; )*
                        if it.next().is_some() {
                            return None;
                        }
                        let this = if $static { 0 } else { this };
                        Some($imp(port, this, $( $a ),*).into_ret())
                    }
                )*
                _ => None,
            }
        }
    };
}

misc_natives! {
    "CodexCollision" "IgnoreAll" "()V" false => ignore_all() -> ();
    "CodexCollision" "Create" "()I" true => create() -> i32;
    "CodexCollision" "Free" "()V" false => free() -> ();
    "CodexCollision" "GetNumResults" "()I" false => get_num_results() -> i32;
    "CodexCollision" "AcceptType" "(I)V" false => accept_type(category: i32) -> ();
    "CodexCollision" "ThingsInSphere" "([FFI)I" false
        => things_in_sphere(pos: JFloats, radius: f32, thing: i32) -> i32;
    "CodexCollision" "GetResult" "(I)I" false => get_result(index: i32) -> i32;
    "CodexItem" "GetItemFlags" "()I" false => get_item_flags() -> i32;
    "CodexItem" "ClearItemFlags" "(I)I" false => clear_item_flags(bits: i32) -> i32;
    "CodexItem" "GetPrevInventoryItem" "()I" false => get_prev_inventory_item() -> i32;
    "CodexItem" "RemoveItemFromInventory" "()I" false => remove_item_from_inventory() -> i32;
    "CodexItem" "GetNextInventoryItem" "()I" false => get_next_inventory_item() -> i32;
    "CodexItem" "SetItemFlags" "(I)I" false => set_item_flags(bits: i32) -> i32;
    "CodexPlayer" "TeleportPartyToEntrance" "(II)Z" true
        => teleport_party_to_entrance(thing: i32, key: i32) -> bool;
    "CodexPlayer" "SetCurrentPlayer" "()Z" false => set_current_player() -> bool;
    "CodexPlayer" "GetMPPlayer" "(I)I" true => get_mp_player(slot: i32) -> i32;
    "CodexPlayer" "TeleportPartyToConversation" "(II)Z" true
        => teleport_party_to_conversation(thing: i32, key: i32) -> bool;
    "CodexPlayer" "SetPlayerGroupLevel" "(Ljava/lang/String;I)I" false
        => set_player_group_level(group: JStr, level: i32) -> i32;
    "CodexPlayer" "SetPlayerHeadModel" "(Ljava/lang/String;)Z" false
        => set_player_head_model(model: JStr) -> bool;
    "CodexPlayer" "GetNumPartyPlayers" "()I" true => get_num_party_players() -> i32;
    "CodexPlayer" "GetMaxMPPlayers" "()I" true => get_max_mp_players() -> i32;
    "CodexPlayer" "GetPlayerName" "()Ljava/lang/String;" false => get_player_name() -> String;
    "CodexPlayer" "GetCurrentPlayer" "()I" true => get_current_player() -> i32;
    "CodexPlayer" "AwardPlayerExperience" "(I)Z" false => award_player_experience(xp: i32) -> bool;
    "CodexPlayer" "AwardPartyExperience" "(I)V" true => award_party_experience(xp: i32) -> ();
    "CodexPlayer" "GetPlayerDisciplineReloadTime" "(I)I" false
        => get_player_discipline_reload_time(level: i32) -> i32;
    "CodexPlayer" "SetPlayerDisciplineState" "(Ljava/lang/String;Z)Z" false
        => set_player_discipline_state(discipline: JStr, on: bool) -> bool;
    "CodexPlayer" "GetPlayerGroupLevel" "(Ljava/lang/String;)I" false
        => get_player_group_level(group: JStr) -> i32;
    "CodexPlayer" "GetPartyPlayer" "(I)I" true => get_party_player(slot: i32) -> i32;
    "CodexPlayer" "AddToParty" "()Z" false => add_to_party() -> bool;
    "CodexPlayer" "RemoveFromParty" "()Z" false => remove_from_party() -> bool;
    "CodexPlayer" "GetNumMPPlayers" "()I" true => get_num_mp_players() -> i32;
    "CodexPlayer" "GetPlayerDisciplineState" "(Ljava/lang/String;)Z" false
        => get_player_discipline_state(discipline: JStr) -> bool;
    "CodexPlayer" "SetPlayerName" "(Ljava/lang/String;)Z" false => set_player_name(name: JStr) -> bool;
    "CodexProjectile" "SetProjectileFlags" "(I)I" false => set_projectile_flags(bits: i32) -> i32;
    "CodexProjectile" "SetProjectileDamage" "(I)I" false => set_projectile_damage(damage: i32) -> i32;
    "CodexProjectile" "GetProjectileDamage" "()I" false => get_projectile_damage() -> i32;
    "CodexProjectile" "GetProjectileFlags" "()I" false => get_projectile_flags() -> i32;
    "CodexProjectile" "ClearProjectileFlags" "(I)I" false => clear_projectile_flags(bits: i32) -> i32;
    "CodexProjectile" "SetProjectileOwner" "(I)I" false => set_projectile_owner(owner: i32) -> i32;
    "CodexProjectile" "SetProjectileDamageType" "(I)I" false => set_projectile_damage_type(ty: i32) -> i32;
    "CodexProjectile" "GetProjectileOwner" "()I" false => get_projectile_owner() -> i32;
    "CodexProjectile" "GetProjectileDamageType" "()I" false => get_projectile_damage_type() -> i32;
    "CodexProp" "SetPropFlags" "(I)I" false => set_prop_flags(bits: i32) -> i32;
    "CodexProp" "GetPropFlags" "()I" false => get_prop_flags() -> i32;
    "CodexProp" "ClearPropFlags" "(I)I" false => clear_prop_flags(bits: i32) -> i32;
    "CodexQuest" "SetFlags" "(I)I" false => set_flags(bits: i32) -> i32;
    "CodexQuest" "GetItemFlags" "(I)I" false => quest_get_item_flags(index: i32) -> i32;
    "CodexQuest" "ClearItemFlags" "(II)I" false => quest_clear_item_flags(index: i32, bits: i32) -> i32;
    "CodexQuest" "GetItemCurStep" "(I)I" false => get_item_cur_step(index: i32) -> i32;
    "CodexQuest" "Load" "(Ljava/lang/String;)I" true => load(name: JStr) -> i32;
    "CodexQuest" "GetFlags" "()I" false => get_flags() -> i32;
    "CodexQuest" "Destroy" "()Z" false => destroy() -> bool;
    "CodexQuest" "ClearFlags" "(I)I" false => clear_flags(bits: i32) -> i32;
    "CodexQuest" "GetItemDescription" "(IZ)Ljava/lang/String;" false
        => get_item_description(index: i32, long: bool) -> String;
    "CodexQuest" "SetItemNumSteps" "(II)I" false => set_item_num_steps(index: i32, n: i32) -> i32;
    "CodexQuest" "GetDescription" "(Z)Ljava/lang/String;" false => get_description(long: bool) -> String;
    "CodexQuest" "SetItemCurStep" "(II)I" false => set_item_cur_step(index: i32, s: i32) -> i32;
    "CodexQuest" "GetNumItems" "()I" false => get_num_items() -> i32;
    "CodexQuest" "GetItemNumSteps" "(I)I" false => get_item_num_steps(index: i32) -> i32;
    "CodexQuest" "SetItemFlags" "(II)I" false => quest_set_item_flags(index: i32, bits: i32) -> i32;
    "CodexSound" "StartMusic" "(Ljava/lang/String;I)Z" true => start_music(name: JStr, volume: i32) -> bool;
    "CodexSound" "StopMusic" "()V" true => stop_music() -> ();
    "CodexSound" "Stop" "()V" false => stop() -> ();
    "CodexSound" "GetMusicVolume" "()I" true => get_music_volume() -> i32;
    "CodexSound" "SetAmbientVolume" "(I)V" true => set_ambient_volume(percent: i32) -> ();
    "CodexSound" "GetMusicName" "()Ljava/lang/String;" true => get_music_name() -> String;
    "CodexSound" "GetAmbientVolume" "()I" true => get_ambient_volume() -> i32;
    "CodexSound" "CreateLocal" "(ILjava/lang/String;IIII)I" false => create_local(
        codex_id: i32, name: JStr, volume: i32, pan: i32, flags: i32, unused: i32
    ) -> i32;
    "CodexSound" "CreateAtPos" "(ILjava/lang/String;FFIII[F)I" false => create_at_pos(
        codex_id: i32, name: JStr, min_dist: f32, max_dist: f32, volume: i32, unused: i32, flags: i32,
        pos: JFloats
    ) -> i32;
    "CodexSound" "CreateAtThing" "(ILjava/lang/String;FFIIII)I" false => create_at_thing(
        codex_id: i32, name: JStr, min_dist: f32, max_dist: f32, volume: i32, unused: i32, flags: i32,
        thing: i32
    ) -> i32;
    "CodexSound" "GetAmbientName" "()Ljava/lang/String;" true => get_ambient_name() -> String;
    "CodexSound" "PlayVoice" "(ILjava/lang/String;I)F" true
        => play_voice(thing: i32, line: JStr, volume: i32) -> f32;
    "CodexSound" "StartAmbient" "(Ljava/lang/String;I)Z" true => start_ambient(name: JStr, volume: i32) -> bool;
    "CodexSound" "StopAmbient" "()V" true => stop_ambient() -> ();
    "CodexSound" "SetMusicVolume" "(I)V" true => set_music_volume(percent: i32) -> ();
}
