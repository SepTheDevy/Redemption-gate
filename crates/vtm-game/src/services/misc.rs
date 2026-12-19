//! The game services behind the `CodexPlayer`, `CodexSound`, `CodexQuest`, `CodexProjectile`, `CodexCollision`,
//! `CodexItem` and `CodexProp` natives.
//!
//! The natives (`vtm_script::natives::misc`) are thin adapters: they resolve the receiver, check their own arguments
//! and compute the results the spec gives them; what they ask of the game is one service call per step, grouped here
//! by the system that owns the state. A system that arrives in M6 (party advancement and game over, discipline
//! instances, combat, items) implements its trait here and never edits the natives. Every method takes `&self` (a
//! call may re-enter the scripts, which may call natives again; state lives behind interior mutability).
//!
//! | trait | system | natives (spec §) |
//! |---|---|---|
//! | [`ThingLookup`] (shared with the actor natives) | thing registry | receivers and thing arguments |
//! | [`ActorRecord`] (shared with the actor natives) | actor record | `AddToParty`'s second flag word |
//! | [`ThingWorlds`] | world: things, script instances, viewer | §4.1, §4.2 rule 1, §7 rule 2 |
//! | [`Party`] | party and current player (M5; M6 `m6-s-party`) | §3.1, §3.2 |
//! | [`PartyPlaces`] | world: start places | §3.3 |
//! | [`PlayerRecord`] | player record: name, group levels, head model | §3.4 |
//! | [`DisciplineStates`] | disciplines (M6 `m6-s-disc`) | §3.4 marks and reload time |
//! | [`ScriptSounds`] | sound, voice lines, subtitles | §4.2, §4.3, §4.6 |
//! | [`MusicAmbient`] | music and ambient loop | §4.4 |
//! | [`QuestLog`] | the quest log and journal (m5-s-quest) | §5 |
//! | [`ProjectileFields`] | combat (M6 `m6-s-combat`) | §6 |
//! | [`CollisionQueries`] | shapes and sectors | §7 |
//! | [`ItemSystem`] | items and inventories (M6 `m6-s-items`) | §8 |
//! | [`PropFlags`] | prop record | §9 |
//!
//! The script crate cannot depend on this crate (this crate depends on it), so the natives call the port
//! [`MiscPort`] declared there; [`ServicesPort`] implements it for any [`MiscServices`] by forwarding, and
//! [`install`] makes it the port of the VM's thread.

use std::rc::Rc;

use vtm_script::bridge::{Guid, InstanceId};
pub use vtm_script::natives::misc::{
    InventoryStep, Loop, MiscPort, PlaceKey, PlaceTable, Placement, ProjectileField, QuestItem,
    SoundId, Vec3, VoiceStart, WorldId, duck_cut_level, duck_switch_levels,
};

pub use crate::services::actor::{ActorRecord, IntField, ThingLookup};

/// Where things and script instances are, and the viewer's world.
pub trait ThingWorlds {
    /// The world a live thing is in; `None` when it is in none.
    fn thing_world(&self, thing: Guid) -> Option<WorldId>;
    /// The position of a live thing.
    fn thing_position(&self, thing: Guid) -> Vec3;
    /// The world of the thing bound to the script instance with this id (for an item bound to the instance and not
    /// in a world itself: its owner's world); `None` for no such instance, a free instance, or a thing in no world.
    fn instance_world(&self, id: InstanceId) -> Option<WorldId>;
    /// The world of the current player (the viewer); `None` without one.
    fn player_world(&self) -> Option<WorldId>;
}

/// The party: up to four player characters in slot order, the current player, experience.
pub trait Party {
    /// The current player, 0 when there is none.
    fn current_player(&self) -> Guid;
    /// The members in slot order.
    fn party(&self) -> Vec<Guid>;
    /// Whether the player carries `THING_AF_PARTY`.
    fn in_party(&self, p: Guid) -> bool;
    /// Whether the actor carries `THING_AF_DEAD`.
    fn is_dead(&self, a: Guid) -> bool;
    /// A member becomes the current player: the camera follows it; the character, inventory, discipline and
    /// status-bar panes show it; the cursor resets; its model flashes the white selection shell; when it is walking
    /// the destination marker shows its walk target.
    fn set_current_player(&self, p: Guid);
    /// Append a player that is not a member in the first free slot (there is one): it gets `THING_AF_PARTY`, the
    /// party portraits are refreshed and the party AI learns of it. (The native sets the value 4096 of the second
    /// actor flag word itself: the party follow flag, natives_misc revision 3, whose effect is `party` §2.5.)
    fn add_to_party(&self, p: Guid);
    /// Remove a member: the later members move up one slot, `THING_AF_PARTY` is cleared (4096 of the second word is
    /// not), the thing stays where it is. When it was the current player, the first remaining member in slot order
    /// without `THING_AF_DEAD` becomes current; when every remaining member is dead, the game-over sequence is
    /// requested and the first remaining member is revived and becomes current (M6); with no member left there is no
    /// current party member. The portraits are refreshed.
    fn remove_from_party(&self, p: Guid);
    /// Add `xp` to the player's available and total experience, each then limited to 0..100,000,000 (a negative
    /// value, given only for −2,147,483,648, lowers them); when the total reaches a higher rank, the rank-up response
    /// (message `RPG_NEWRANKGAINED`, UI sound event `NEWRANK`, the rank's bonuses; M6); the character pane is
    /// refreshed.
    fn award_experience(&self, p: Guid, xp: i32);
    /// A network game's host: the players in the world a party award is shared among (each
    /// gets the quotient); `None` outside a hosted network game.
    fn network_award_players(&self) -> Option<Vec<Guid>> {
        None
    }
    /// This side is a network game's client.
    fn network_client(&self) -> bool {
        false
    }
    /// `scripts` §4: per slot `None` when free, else its player's id when in a world (0 otherwise); `None` when
    /// not connected.
    fn network_slots(&self) -> Option<[Option<Guid>; 8]> {
        None
    }
}

/// The start places of the current location.
pub trait PartyPlaces {
    /// The (key, order) of every record of the entrance-place or conversation-place table, in table order; `None`
    /// without a location.
    fn place_records(&self, table: PlaceTable) -> Option<Vec<PlaceKey>>;
    /// Place a party member on record `index`: the place's position, rotation and sector;
    /// its walk stops and its current action is cancelled.
    fn place_member(&self, member: Guid, table: PlaceTable, index: usize);
}

/// The player record: name, discipline group levels, head model.
pub trait PlayerRecord {
    /// The display name (dump `name`).
    fn player_name(&self, p: Guid) -> String;
    /// The name (at most 31 bytes) becomes the player's; the character pane is refreshed when it is the current
    /// player. Nothing else changes.
    fn set_player_name(&self, p: Guid, name: &str);
    /// The position in `game.ndg` of the group of that name, ASCII case ignored (at most 31 groups); `None` when
    /// unknown. The empty name is implementation-defined.
    fn discipline_group(&self, name: &str) -> Option<usize>;
    /// The player's level byte for the group (all 0 when the player is created; kept in saved games).
    fn group_level(&self, p: Guid, group: usize) -> u8;
    fn set_group_level(&self, p: Guid, group: usize, level: u8);
    /// True without change when `model` is the current head model's name; else the model (`.nod`, model lookup)
    /// must exist and have the current head's bone count: it replaces the head, keeping its animation state, scale
    /// and overlays, and the head bitmap is reloaded from the model name without its extension (image lookup); true.
    /// False, nothing changed, otherwise and for a player without a head model.
    fn set_head_model(&self, p: Guid, model: &str) -> bool;
}

/// The actor's discipline instances as the player natives see them.
pub trait DisciplineStates {
    /// The boolean state mark of the actor's instance of the discipline (false when the instance is gained; found by
    /// name as by `natives actor` §7.1); `None` when the actor has no instance of it or the name is unknown.
    fn discipline_mark(&self, a: Guid, discipline: &str) -> Option<bool>;
    /// Set the mark of an instance the actor has.
    fn set_discipline_mark(&self, a: Guid, discipline: &str, on: bool);
    /// The recast time in ms of the player's selected discipline at level 0..4 (`disciplines` §3 fields
    /// `r0`..`r4`); `None` without a selected discipline.
    fn selected_discipline_recast(&self, p: Guid, level: i32) -> Option<i32>;
}

/// Script sounds and voice lines.
pub trait ScriptSounds {
    /// The sound listener's position.
    fn listener_position(&self) -> Vec3;
    /// Look a non-empty name up as a sound effect, loaded as
    /// a stream when `stream`; `None` when it finds no sound.
    fn find_sound(&self, name: &str, stream: bool) -> Option<SoundId>;
    /// A sound already playing in three voices loses its oldest voice.
    fn make_room(&self, sound: SoundId);
    /// Start a voice: `Local` a 2-D voice at the pan; `AtPos` a 3-D voice at the position (2-D for a stereo sound);
    /// `AtThing` a 3-D voice following the thing (2-D for a stereo or MP3 sound), the thing marked as having a sound;
    /// min and max distance go to the 3-D law. Flags: `SOUND_FLAG_LOOP` (8) loops; bit 1 may take
    /// over a busy voice of the same kind that is not of high priority; bit 0x100 on an actor or player of `AtThing`
    /// is a spoken line (lip sync starts; the start fails while that actor's previous lip sync runs). The voice tag:
    /// non-zero, distinct among live voices; 0 when no voice started.
    fn start_voice(&self, sound: SoundId, start: &VoiceStart) -> i32;
    /// Stop the voice with this tag if it is playing.
    fn stop_voice(&self, tag: i32);
    /// `messages thing` §7.4: `CreateAtThing` in a network game's host (nothing by default).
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
    /// A voice line of a live thing with a non-empty key: voice-table lookup (case-insensitive, 31
    /// bytes; an unknown key gives no sound and the key itself as text); the sound loaded as a stream; when it does
    /// not load or `ForceSubtitles` is on, the subtitle strip shows the text for d + 1250 ms (d the sound's length,
    /// or 350 ms per word + 500 ms without a sound); with a sound, a 2-D centred voice at `level` with the lip sync of
    /// an actor or player. The sound's length in ms when a voice started; `None` without a sound or a voice.
    fn play_voice_line(&self, thing: Guid, line: &str, level: f32) -> Option<i32>;
}

/// The music and ambient loops.
pub trait MusicAmbient {
    /// With a name that finds a streamed sound: the loop's current voice stops and the new sound starts looping on a
    /// 2-D voice, centred, at the gain of the current level; true (also when no voice could start). Else false and
    /// nothing changes.
    fn start_loop(&self, which: Loop, name: &str) -> bool;
    /// Stop the loop: the name becomes empty, the level stays.
    fn stop_loop(&self, which: Loop);
    /// The playing sound's name as stored (lower case, without extension), empty when none.
    fn loop_name(&self, which: Loop) -> String;
    /// The level: music 1.0 and ambient 0.25 before any scene sets them.
    fn loop_level(&self, which: Loop) -> f32;
    /// Set the level. The voice's gain is level × the `musicVolume` setting, halved while ducked, 0 while muted; an
    /// ambient voice never rises above the gain it started with. Every switch of the duck, on or off
    /// (also on while already on), and of the mute first cuts both loop levels to whole percents and keeps the cut
    /// levels ([`duck_switch_levels`], §4.4 rule 2, revision 4); the halving applies to the cut level.
    fn set_loop_level(&self, which: Loop, level: f32);
}

/// The quest log: 64 slots of quests read from `.nqd` files.
pub trait QuestLog {
    /// The slot of the quest of that name, the existing one or
    /// a new one in the lowest free slot (a new quest requests the current player's "new quest" foley event and is
    /// announced in full, `quests chronicle` §3.4, natives_misc §5.2 revision 4); −1 when the file is not found or
    /// all 64 slots are in use.
    fn quest_load(&self, name: &str) -> i32;
    /// Whether slot 0..63 holds a quest.
    fn quest_exists(&self, slot: i32) -> bool;
    /// The quest leaves the log, its slot becomes free; the journal is refreshed.
    fn quest_destroy(&self, slot: i32);
    fn quest_flags(&self, slot: i32) -> i32;
    fn set_quest_flags(&self, slot: i32, flags: i32);
    /// The quest's VALUE.
    fn quest_value(&self, slot: i32) -> i32;
    /// Request the current player's "quest completed" foley event.
    fn quest_completed(&self, slot: i32);
    /// The announcement (§5.2 revision 4: a quest word change, every item flag call on a valid item, a rule C step
    /// change): the journal is refreshed, the status bar's quest element pulses unless the menu is open, the message
    /// log gets the text of `UI_QUESTCHANGED`.
    fn quest_changed(&self, slot: i32);
    /// The journal is refreshed, nothing announced (no native calls it since revision 4).
    fn journal_refresh(&self);
    /// The text of the long or short key; a key without text gives the key itself.
    fn quest_text(&self, slot: i32, long: bool) -> String;
    fn quest_item_count(&self, slot: i32) -> i32;
    fn quest_item(&self, slot: i32, index: i32) -> QuestItem;
    fn set_quest_item_flags(&self, slot: i32, index: i32, flags: i32);
    fn set_quest_item_steps(&self, slot: i32, index: i32, steps: i32, cur_step: i32);
    /// The text of the item's description (`long`) or name.
    fn quest_item_text(&self, slot: i32, index: i32, long: bool) -> String;
}

/// Projectile fields. Initial values when a projectile is made: from its template's
/// modifiers 84 (flags), 85 (damage) and 86 (damage type), else flags 0, damage 10, type 0; the owner is the actor
/// that fired it. Damage and type are what a hit deals; the `PROJ_*` flags select explosions, staking and bullet
/// behaviour; the owner is credited with the hit, never hit by its own projectile, and owns the explosions it spawns.
pub trait ProjectileFields {
    fn projectile_field(&self, proj: Guid, field: ProjectileField) -> i32;
    /// Store as given (the owner unchecked).
    fn set_projectile_field(&self, proj: Guid, field: ProjectileField, value: i32);
}

/// Sphere queries for scripts.
pub trait CollisionQueries {
    /// A new query in the lowest free handle 0..127: no category ignored, no results; −1 when all are in use.
    fn query_create(&self) -> i32;
    /// Whether the handle (0..127) names an allocated query.
    fn query_exists(&self, h: i32) -> bool;
    fn query_free(&self, h: i32);
    /// The type filter excludes every category (for the next query).
    fn query_ignore_all(&self, h: i32);
    /// Category 0..10 is accepted again (for the next query).
    fn query_accept(&self, h: i32, category: i32);
    /// From the first sector of `world` containing `pos`, the sectors the sphere reaches
    /// through portals in walk order, then every thing of those sectors whose shape meets the sphere (inclusive
    /// overlap tests), skipping excluded categories and `THING_FLAG_DISABLECOLLIDE`; things without a shape never
    /// count; inside a sector the most recent entry first; at most 256 (a nearer hit replaces the farthest). The
    /// query keeps the results until the next query or `Free`. The count; `None` when no sector contains `pos`.
    fn query_sphere(&self, h: i32, world: WorldId, pos: Vec3, radius: f32) -> Option<i32>;
    fn query_count(&self, h: i32) -> i32;
    fn query_result(&self, h: i32, index: i32) -> Guid;
}

/// Item flags and inventories.
pub trait ItemSystem {
    /// The item flag word (`ITEM_FLAG_*`, dump `iflags`).
    fn item_flags(&self, item: Guid) -> i32;
    fn set_item_flags(&self, item: Guid, flags: i32);
    /// Refresh the item's hover text.
    fn item_hover_refresh(&self, item: Guid);
    /// Each actor's inventory items form a list, newest first: `Next` gives the item added before this one, `Prev`
    /// the item added after it; 0 at either end, and for an item in a hand or in the world.
    fn inventory_step(&self, item: Guid, step: InventoryStep) -> Guid;
    /// The holder is the actor whose inventory holds the item, else the actor holding it in hand; none → 0. The item
    /// is taken out (unequipped first when worn; a removal the inventory refuses gives 0), the removal foley sounds,
    /// and it is put into the current location's world at the holder's position and orientation, in the sector
    /// containing that position. The holder's id.
    fn remove_from_inventory(&self, item: Guid) -> Guid;
}

/// The prop flag word: 0 when a prop is made, kept in saved games, read by nothing in the engine.
pub trait PropFlags {
    fn prop_flags(&self, prop: Guid) -> i32;
    fn set_prop_flags(&self, prop: Guid, flags: i32);
}

/// Every service the natives of this group use.
pub trait MiscServices:
    ThingLookup
    + ActorRecord
    + ThingWorlds
    + Party
    + PartyPlaces
    + PlayerRecord
    + DisciplineStates
    + ScriptSounds
    + MusicAmbient
    + QuestLog
    + ProjectileFields
    + CollisionQueries
    + ItemSystem
    + PropFlags
{
}

impl<T> MiscServices for T where
    T: ThingLookup
        + ActorRecord
        + ThingWorlds
        + Party
        + PartyPlaces
        + PlayerRecord
        + DisciplineStates
        + ScriptSounds
        + MusicAmbient
        + QuestLog
        + ProjectileFields
        + CollisionQueries
        + ItemSystem
        + PropFlags
        + ?Sized
{
}

/// The natives' port onto a set of services.
pub struct ServicesPort<S: ?Sized>(pub Rc<S>);

/// Make `services` the port of this group's natives on this thread (the VM's thread); returns the previous one.
pub fn install<S: MiscServices + 'static>(services: Rc<S>) -> Option<Rc<dyn MiscPort>> {
    vtm_script::natives::misc::install(Rc::new(ServicesPort(services)))
}

impl<S: MiscServices + ?Sized> MiscPort for ServicesPort<S> {
    fn thing_category(&self, thing: Guid) -> Option<i32> {
        self.0.thing_category(thing)
    }
    fn thing_world(&self, thing: Guid) -> Option<WorldId> {
        self.0.thing_world(thing)
    }
    fn thing_position(&self, thing: Guid) -> Vec3 {
        self.0.thing_position(thing)
    }
    fn instance_world(&self, id: InstanceId) -> Option<WorldId> {
        self.0.instance_world(id)
    }
    fn current_player(&self) -> Guid {
        self.0.current_player()
    }
    fn party(&self) -> Vec<Guid> {
        self.0.party()
    }
    fn in_party(&self, p: Guid) -> bool {
        self.0.in_party(p)
    }
    fn is_dead(&self, a: Guid) -> bool {
        self.0.is_dead(a)
    }
    fn set_current_player(&self, p: Guid) {
        self.0.set_current_player(p);
    }
    fn add_to_party(&self, p: Guid) {
        self.0.add_to_party(p);
    }
    fn remove_from_party(&self, p: Guid) {
        self.0.remove_from_party(p);
    }
    fn actor_flags2(&self, a: Guid) -> i32 {
        self.0.int_field(a, IntField::Flags2)
    }
    fn set_actor_flags2(&self, a: Guid, flags: i32) {
        self.0.set_int_field(a, IntField::Flags2, flags);
    }
    fn award_experience(&self, p: Guid, xp: i32) {
        self.0.award_experience(p, xp);
    }
    fn network_award_players(&self) -> Option<Vec<Guid>> {
        self.0.network_award_players()
    }
    fn network_client(&self) -> bool {
        self.0.network_client()
    }
    fn network_slots(&self) -> Option<[Option<Guid>; 8]> {
        self.0.network_slots()
    }
    fn place_records(&self, table: PlaceTable) -> Option<Vec<PlaceKey>> {
        self.0.place_records(table)
    }
    fn place_member(&self, member: Guid, table: PlaceTable, index: usize) {
        self.0.place_member(member, table, index);
    }
    fn player_name(&self, p: Guid) -> String {
        self.0.player_name(p)
    }
    fn set_player_name(&self, p: Guid, name: &str) {
        self.0.set_player_name(p, name);
    }
    fn discipline_group(&self, name: &str) -> Option<usize> {
        self.0.discipline_group(name)
    }
    fn group_level(&self, p: Guid, group: usize) -> u8 {
        self.0.group_level(p, group)
    }
    fn set_group_level(&self, p: Guid, group: usize, level: u8) {
        self.0.set_group_level(p, group, level);
    }
    fn discipline_mark(&self, a: Guid, discipline: &str) -> Option<bool> {
        self.0.discipline_mark(a, discipline)
    }
    fn set_discipline_mark(&self, a: Guid, discipline: &str, on: bool) {
        self.0.set_discipline_mark(a, discipline, on);
    }
    fn selected_discipline_recast(&self, p: Guid, level: i32) -> Option<i32> {
        self.0.selected_discipline_recast(p, level)
    }
    fn set_head_model(&self, p: Guid, model: &str) -> bool {
        self.0.set_head_model(p, model)
    }
    fn player_world(&self) -> Option<WorldId> {
        self.0.player_world()
    }
    fn listener_position(&self) -> Vec3 {
        self.0.listener_position()
    }
    fn find_sound(&self, name: &str, stream: bool) -> Option<SoundId> {
        self.0.find_sound(name, stream)
    }
    fn make_room(&self, sound: SoundId) {
        self.0.make_room(sound);
    }
    fn start_voice(&self, sound: SoundId, start: &VoiceStart) -> i32 {
        self.0.start_voice(sound, start)
    }
    fn stop_voice(&self, tag: i32) {
        self.0.stop_voice(tag);
    }
    fn net_sound_at_thing(
        &self,
        thing: Guid,
        name: &str,
        min_dist: f32,
        max_dist: f32,
        volume: i32,
        flags: i32,
    ) {
        self.0
            .net_sound_at_thing(thing, name, min_dist, max_dist, volume, flags);
    }
    fn start_loop(&self, which: Loop, name: &str) -> bool {
        self.0.start_loop(which, name)
    }
    fn stop_loop(&self, which: Loop) {
        self.0.stop_loop(which);
    }
    fn loop_name(&self, which: Loop) -> String {
        self.0.loop_name(which)
    }
    fn loop_level(&self, which: Loop) -> f32 {
        self.0.loop_level(which)
    }
    fn set_loop_level(&self, which: Loop, level: f32) {
        self.0.set_loop_level(which, level);
    }
    fn play_voice_line(&self, thing: Guid, line: &str, level: f32) -> Option<i32> {
        self.0.play_voice_line(thing, line, level)
    }
    fn quest_load(&self, name: &str) -> i32 {
        self.0.quest_load(name)
    }
    fn quest_exists(&self, slot: i32) -> bool {
        self.0.quest_exists(slot)
    }
    fn quest_destroy(&self, slot: i32) {
        self.0.quest_destroy(slot);
    }
    fn quest_flags(&self, slot: i32) -> i32 {
        self.0.quest_flags(slot)
    }
    fn set_quest_flags(&self, slot: i32, flags: i32) {
        self.0.set_quest_flags(slot, flags);
    }
    fn quest_value(&self, slot: i32) -> i32 {
        self.0.quest_value(slot)
    }
    fn quest_completed(&self, slot: i32) {
        self.0.quest_completed(slot);
    }
    fn quest_changed(&self, slot: i32) {
        self.0.quest_changed(slot);
    }
    fn journal_refresh(&self) {
        self.0.journal_refresh();
    }
    fn quest_text(&self, slot: i32, long: bool) -> String {
        self.0.quest_text(slot, long)
    }
    fn quest_item_count(&self, slot: i32) -> i32 {
        self.0.quest_item_count(slot)
    }
    fn quest_item(&self, slot: i32, index: i32) -> QuestItem {
        self.0.quest_item(slot, index)
    }
    fn set_quest_item_flags(&self, slot: i32, index: i32, flags: i32) {
        self.0.set_quest_item_flags(slot, index, flags);
    }
    fn set_quest_item_steps(&self, slot: i32, index: i32, steps: i32, cur_step: i32) {
        self.0.set_quest_item_steps(slot, index, steps, cur_step);
    }
    fn quest_item_text(&self, slot: i32, index: i32, long: bool) -> String {
        self.0.quest_item_text(slot, index, long)
    }
    fn projectile_field(&self, proj: Guid, field: ProjectileField) -> i32 {
        self.0.projectile_field(proj, field)
    }
    fn set_projectile_field(&self, proj: Guid, field: ProjectileField, value: i32) {
        self.0.set_projectile_field(proj, field, value);
    }
    fn query_create(&self) -> i32 {
        self.0.query_create()
    }
    fn query_exists(&self, h: i32) -> bool {
        self.0.query_exists(h)
    }
    fn query_free(&self, h: i32) {
        self.0.query_free(h);
    }
    fn query_ignore_all(&self, h: i32) {
        self.0.query_ignore_all(h);
    }
    fn query_accept(&self, h: i32, category: i32) {
        self.0.query_accept(h, category);
    }
    fn query_sphere(&self, h: i32, world: WorldId, pos: Vec3, radius: f32) -> Option<i32> {
        self.0.query_sphere(h, world, pos, radius)
    }
    fn query_count(&self, h: i32) -> i32 {
        self.0.query_count(h)
    }
    fn query_result(&self, h: i32, index: i32) -> Guid {
        self.0.query_result(h, index)
    }
    fn item_flags(&self, item: Guid) -> i32 {
        self.0.item_flags(item)
    }
    fn set_item_flags(&self, item: Guid, flags: i32) {
        self.0.set_item_flags(item, flags);
    }
    fn item_hover_refresh(&self, item: Guid) {
        self.0.item_hover_refresh(item);
    }
    fn inventory_step(&self, item: Guid, step: InventoryStep) -> Guid {
        self.0.inventory_step(item, step)
    }
    fn remove_from_inventory(&self, item: Guid) -> Guid {
        self.0.remove_from_inventory(item)
    }
    fn prop_flags(&self, prop: Guid) -> i32 {
        self.0.prop_flags(prop)
    }
    fn set_prop_flags(&self, prop: Guid, flags: i32) {
        self.0.set_prop_flags(prop, flags);
    }
}
