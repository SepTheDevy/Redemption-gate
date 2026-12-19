//! Services behind the natives of `CodexSequence`, `CodexCamera`, `CodexWorld`, `CodexSector` and `CodexRegion` (spec
//! `natives seq`).
//!
//! The natives (`vtm_script::natives::seq`) are thin adapters onto the game systems behind them. They call a
//! port declared next to them ([`SeqPort`]; this crate depends on the script crate, not the other way round). Here
//! are the service traits, one per system (column `system` of `natives.tsv`), and [`ServicesPort`], which implements
//! the port by forwarding each call to the service of its system; [`install`] puts it on the script thread. Systems
//! that arrive in M6 (advancement and vault screens, teleports, treasure) implement only their service trait; the
//! natives, the port and the adapter do not change.
//!
//! This module also holds the parts of those services whose behaviour the natives spec fixes completely:
//!
//! * [`ChronicleFlags`]: the story bits of the running chronicle, 0 … 1023 and the extra bit 1024;
//! * [`StreamBuffer`]: one script instance's save stream, closed, being written or being read, as a
//!   [`ScriptStream`]. The natives write and read the values' byte form; the save writes and reads the
//!   bytes (m6-s-save).

use vtm_script::bridge::{Guid, InstanceId};
pub use vtm_script::natives::seq::{
    CHRON_FLAG_MODERNDAY, NUM_CHRONICLE_FLAGS, SECTOR_ID_FACTOR, SeqPort, THING_TYPE_ACTOR,
    THING_TYPE_PLAYER, WORLD_CURRENT, engine, installed, seq_native, seq_natives, uninstall,
};

// ---------------------------------------------------------------------------------------------------------------------
// Service traits.

/// The running chronicle (system `chronicle`, §3–§6.5): story bits, locations, exits, portal and revive places.
/// Location indices are those of chronicle §5.1; the natives check them before calling (0 ≤ loc < count, 0 ≤ exit <
/// exit count).
pub trait Chronicle {
    /// Story bit `bit` (0 … 1024; bit 1024 is a bit of its own, §3 revision 2).
    fn chronicle_flag(&self, bit: usize) -> bool;
    /// Set or clear story bit `bit` (0 … 1024).
    fn set_chronicle_flag(&mut self, bit: usize, value: bool);
    /// `ClearAllChronicleFlags`: clear bits 0 … 1023 and keep bit 1024 (§3 revision 3, see
    /// [`ChronicleFlags::clear_all`]).
    fn clear_all_chronicle_flags(&mut self);
    /// The chronicle flag word.
    fn info_flags(&self) -> i32;
    /// Number of locations of the running chronicle (0 without one).
    fn num_locations(&self) -> i32;
    /// Index of the location the game is in.
    fn current_location(&self) -> i32;
    /// The location's name as written in the chronicle file (the level file name in the developer start, §1.3).
    fn location_name(&self, loc: i32) -> String;
    /// `GetNSSIndex`: −1 in single player and on a client.
    fn nss_index(&self) -> i32 {
        -1
    }
    /// `SetNSSIndex`: nothing in single player and on a client.
    fn set_nss_index(&mut self, _index: i32) {}
    /// The location's flag word, engine-kept bits included.
    fn location_flags(&self, loc: i32) -> i32;
    /// Store the location's flag word.
    fn set_location_flags(&mut self, loc: i32, word: i32);
    /// Whether the location's level and scene are loaded (its world exists).
    fn location_loaded(&self, loc: i32) -> bool;
    /// Number of exits of the location.
    fn exit_count(&self, loc: i32) -> i32;
    /// Whether exit `exit` of the location leads to a location.
    fn exit_leads_somewhere(&self, loc: i32, exit: i32) -> bool;
    /// Whether exit `exit` of the location is closed.
    fn exit_closed(&self, loc: i32, exit: i32) -> bool;
    /// Open or close exit `exit` of the location (the reverse exit is not touched, §5.2).
    fn set_exit_closed(&mut self, loc: i32, exit: i32, closed: bool);
    /// Replace the destination location and arrival entry of an existing exit, keeping its closed state.
    fn set_exit_destination(&mut self, loc: i32, exit: i32, dest: i32, entry: i32);
    /// `ChangeScene` on a known location: its scene file becomes `scene` (up to 31 bytes). The
    /// same name (ASCII case-insensitive) changes nothing else. A location that is not loaded uses the name the next
    /// time it is loaded (only its level scene when no file has that name). A loaded location gets
    /// `LOCATION_FLAG_SCENECHANGING` (0x200000) in the call, and at the end of the frame its scene file is reloaded in
    /// place: the old location scene's things, regions and places are removed, the new
    /// file is loaded into the same world, the level scene stays, the flag is cleared. This is **not** a location
    /// start: no `endscene` / `beginscene`, no automatic save, no party placement, no location event (contract §7.2).
    /// A file that does not exist leaves the old scene in place.
    fn change_scene(&mut self, loc: i32, scene: &[u8]);
    /// Location index of the party portal place (`portal`).
    fn portal_location(&self) -> i32;
    /// Make (loc, entry) the portal place.
    fn set_portal_location(&mut self, loc: i32, entry: i32);
    /// Location index of the revive place (`reviveloc`).
    fn revive_location(&self) -> i32;
    /// Make (loc, entry) the revive place.
    fn set_revive_location(&mut self, loc: i32, entry: i32);
}

/// The location sequence, game flow and the screens opened by `CodexSequence`. The requests
/// are carried out at the end of the frame; one request slot, a later request replaces an earlier one.
pub trait LocationSequence {
    /// `Jump`: enter location `loc` at arrival entry `entry` (≥ 0).
    fn request_jump(&mut self, loc: i32, entry: i32);
    /// `TakeExit`: the party leaves location `loc` through `exit` (which exists, is open and leads somewhere);
    /// `thing` is the actor or player that took it.
    fn request_take_exit(&mut self, loc: i32, exit: i32, thing: Guid);
    /// `PlayerJump`: a network game's host moves the one player `thing`; nothing otherwise.
    fn request_player_jump(&mut self, _loc: i32, _entry: i32, _thing: Guid) {}
    /// `ChangeChronicle`: when the chronicle file lookup finds `name` (up to 31 bytes) a request to change to it;
    /// otherwise nothing.
    fn request_change_chronicle(&mut self, name: &[u8]);
    /// `SetupAdvance` on a known location: remember (loc, scene, n), replacing an earlier set-up.
    fn setup_advance(&mut self, loc: i32, scene: &[u8], n: i32);
    /// `Advance(thing)`: the request of §6.3 (revision 2). At the end of the frame: a remembered scene name is applied
    /// to its location as by [`Chronicle::change_scene`] (a loaded location's scene is replaced, not restarted) and
    /// forgotten; then, for a player, the advancement screen opens. The set-up's location and n
    /// stay remembered: when the advancement screen closes (OK on its last member) and n ≥ 0, the party is sent to
    /// that location with arrival entry n, as by `Jump(location, n)`, in the frame after the closing click; with
    /// n < 0 nothing more happens.
    fn request_advance(&mut self, thing: Guid);
    /// `EndGame`: back to the main menu and the credits.
    fn request_end_game(&mut self);
    /// `SaveGame`: open the single-player save screen.
    fn open_save_screen(&mut self);
    /// `Vault(player)`: open the vault screen with bit `CHRON_FLAG_MODERNDAY` of the chronicle flag word.
    fn open_vault(&mut self, player: Guid, modern_day: bool);
}

/// The script save stream of the instance being saved or restored. The natives encode and decode the values;
/// the stream only moves bytes.
pub trait ScriptStream {
    /// Append `bytes` to the open write stream; `false` (nothing written) when no write stream is open.
    fn write(&mut self, bytes: &[u8]) -> bool;
    /// Take the next `n` bytes of the open read stream; `None` (nothing taken) when no read stream is open or fewer
    /// than `n` bytes remain.
    fn read(&mut self, n: usize) -> Option<Vec<u8>>;
}

/// The camera and its overlays. Every method does nothing and gives 0 or `false` when no camera
/// exists.
pub trait Camera {
    /// `PlayPath`: play camera path file `path` (up to 31 bytes) for `viewer`; `instance` gets `pathended`.
    fn play_path(&mut self, viewer: Guid, instance: InstanceId, path: &[u8], speed: f32) -> bool;
    /// `Release(viewer)`.
    fn release(&mut self, viewer: Guid);
    /// `SetupCutscene(viewer, a, b)`.
    fn setup_cutscene(&mut self, viewer: Guid, a: Guid, b: Guid);
    /// `SetupOneShot(a)`.
    fn setup_one_shot(&mut self, a: Guid);
    /// `SetShot(viewer, kind, rise, step, mirror, blend)`.
    fn set_shot(&mut self, viewer: Guid, kind: i32, rise: i32, step: i32, mirror: i32, blend: f32);
    /// `AddFade`: the new overlay's id from the shared counter, 0 when none could be made.
    fn add_fade(&mut self, viewer: Guid, a: f32, b: f32, seconds: f32, back: bool) -> i32;
    /// `AddFlash` on a thing: as [`Camera::add_fade`].
    fn add_flash(
        &mut self,
        thing: Guid,
        a: f32,
        b: f32,
        seconds: f32,
        colour: i32,
        back: bool,
    ) -> i32;
    /// `AddFilter`: as [`Camera::add_fade`]; MUST NOT fail.
    fn add_filter(&mut self, viewer: Guid, seconds: f32, colour: i32) -> i32;
    /// `ClearAllEffects(viewer)`; the id counter is kept.
    fn clear_all_effects(&mut self, viewer: Guid);
}

/// The worlds of the loaded locations, their sectors and region things. `loc` is a location whose world
/// exists ([`Worlds::world_loaded`]); `sector` is below that world's sector count.
pub trait Worlds {
    /// Whether location `loc` has a world now (it is loaded, load).
    fn world_loaded(&self, loc: i32) -> bool;
    /// The level file name the location's world was loaded from, as given to the start.
    fn level_file_name(&self, loc: i32) -> String;
    /// The world flag word (`Codex.WORLD_FLAG_*`, 0 when the location starts).
    fn world_flags(&self, loc: i32) -> i32;
    /// Store the world flag word.
    fn set_world_flags(&mut self, loc: i32, word: i32);
    /// Number of sectors of the level.
    fn num_sectors(&self, loc: i32) -> i32;
    /// Number of material names of the level file.
    fn num_materials(&self, loc: i32) -> i32;
    /// The first thing of the world's thing list (the most recently placed), 0 when empty.
    fn world_first_thing(&self, loc: i32) -> Guid;
    /// Particles drawn in the last drawn frame (the renderer's statistic).
    fn last_emitter_render_count(&self) -> i32;
    /// `CreateTreasure`: roll one item of treasure class `class` and keep it outside every world; its id, 0 when the
    /// roll gives nothing.
    fn create_treasure(
        &mut self,
        loc: i32,
        class: i32,
        pos: [f32; 3],
        angles: [f32; 3],
        force: bool,
    ) -> Guid;
    /// The sector flag word.
    fn sector_flags(&self, loc: i32, sector: i32) -> i32;
    /// Store the sector flag word.
    fn set_sector_flags(&mut self, loc: i32, sector: i32, word: i32);
    /// Vertex count of the sector record.
    fn sector_vertices(&self, loc: i32, sector: i32) -> i32;
    /// Surface count of the sector record.
    fn sector_surfaces(&self, loc: i32, sector: i32) -> i32;
    /// Portal count of the sector record.
    fn sector_portals(&self, loc: i32, sector: i32) -> i32;
    /// Number of region things in the sector's region list.
    fn sector_regions(&self, loc: i32, sector: i32) -> i32;
    /// The first thing of the sector's thing list, 0 when empty.
    fn sector_first_thing(&self, loc: i32, sector: i32) -> Guid;
    /// Mark every portal record of the sector enabled or disabled.
    fn set_sector_portals_enabled(&mut self, loc: i32, sector: i32, enabled: bool);
    /// Whether the position is inside the sector's hull.
    fn sector_contains(&self, loc: i32, sector: i32, pos: [f32; 3]) -> bool;
    /// The region flag word of `thing`, `None` unless it exists and is a region thing (`THING_TYPE_REGION`).
    fn region_flags(&self, thing: Guid) -> Option<i32>;
    /// Store the region flag word of a region thing.
    fn set_region_flags(&mut self, thing: Guid, word: i32);
}

/// Teleports (system `teleport effects`, M6 disciplines; §6.6).
pub trait Teleports {
    /// Whether `name` (up to 31 bytes) names a template.
    fn template_exists(&self, name: &[u8]) -> bool;
    /// Create a teleport for `thing` (an actor or player) with the two templates as its effects.
    fn create_teleport(
        &mut self,
        thing: Guid,
        template1: &[u8],
        template2: &[u8],
        duration: i32,
        flags: i32,
    );
    /// Start teleport `teleport` for `player`.
    fn activate_teleport(&mut self, teleport: i32, player: Guid);
}

/// What the natives need to know about things (natives_thing §1.1, §1.2).
pub trait Things {
    /// The thing type (`Codex.THING_TYPE_*`) of an existing thing, `None` for an unknown id.
    fn thing_type(&self, thing: Guid) -> Option<i32>;
    /// The location index the thing is in, `None` when it is in none.
    fn thing_location(&self, thing: Guid) -> Option<i32>;
}

// ---------------------------------------------------------------------------------------------------------------------
// The port adapter.

/// The services of this group, one per system; implements [`SeqPort`] by forwarding.
pub struct ServicesPort {
    pub chronicle: Box<dyn Chronicle>,
    pub sequence: Box<dyn LocationSequence>,
    pub stream: Box<dyn ScriptStream>,
    pub camera: Box<dyn Camera>,
    pub worlds: Box<dyn Worlds>,
    pub teleports: Box<dyn Teleports>,
    pub things: Box<dyn Things>,
}

impl SeqPort for ServicesPort {
    fn chronicle_flag(&self, bit: usize) -> bool {
        self.chronicle.chronicle_flag(bit)
    }
    fn set_chronicle_flag(&mut self, bit: usize, value: bool) {
        self.chronicle.set_chronicle_flag(bit, value)
    }
    fn clear_all_chronicle_flags(&mut self) {
        self.chronicle.clear_all_chronicle_flags()
    }
    fn info_flags(&self) -> i32 {
        self.chronicle.info_flags()
    }
    fn num_locations(&self) -> i32 {
        self.chronicle.num_locations()
    }
    fn current_location(&self) -> i32 {
        self.chronicle.current_location()
    }
    fn location_name(&self, loc: i32) -> String {
        self.chronicle.location_name(loc)
    }
    fn location_flags(&self, loc: i32) -> i32 {
        self.chronicle.location_flags(loc)
    }
    fn set_location_flags(&mut self, loc: i32, word: i32) {
        self.chronicle.set_location_flags(loc, word)
    }
    fn location_loaded(&self, loc: i32) -> bool {
        self.chronicle.location_loaded(loc)
    }
    fn exit_count(&self, loc: i32) -> i32 {
        self.chronicle.exit_count(loc)
    }
    fn exit_leads_somewhere(&self, loc: i32, exit: i32) -> bool {
        self.chronicle.exit_leads_somewhere(loc, exit)
    }
    fn exit_closed(&self, loc: i32, exit: i32) -> bool {
        self.chronicle.exit_closed(loc, exit)
    }
    fn set_exit_closed(&mut self, loc: i32, exit: i32, closed: bool) {
        self.chronicle.set_exit_closed(loc, exit, closed)
    }
    fn set_exit_destination(&mut self, loc: i32, exit: i32, dest: i32, entry: i32) {
        self.chronicle.set_exit_destination(loc, exit, dest, entry)
    }
    fn change_scene(&mut self, loc: i32, scene: &[u8]) {
        self.chronicle.change_scene(loc, scene)
    }
    fn portal_location(&self) -> i32 {
        self.chronicle.portal_location()
    }
    fn set_portal_location(&mut self, loc: i32, entry: i32) {
        self.chronicle.set_portal_location(loc, entry)
    }
    fn revive_location(&self) -> i32 {
        self.chronicle.revive_location()
    }
    fn set_revive_location(&mut self, loc: i32, entry: i32) {
        self.chronicle.set_revive_location(loc, entry)
    }
    fn request_jump(&mut self, loc: i32, entry: i32) {
        self.sequence.request_jump(loc, entry)
    }
    fn request_take_exit(&mut self, loc: i32, exit: i32, thing: Guid) {
        self.sequence.request_take_exit(loc, exit, thing)
    }
    fn request_player_jump(&mut self, loc: i32, entry: i32, thing: Guid) {
        self.sequence.request_player_jump(loc, entry, thing)
    }
    fn request_change_chronicle(&mut self, name: &[u8]) {
        self.sequence.request_change_chronicle(name)
    }
    fn setup_advance(&mut self, loc: i32, scene: &[u8], n: i32) {
        self.sequence.setup_advance(loc, scene, n)
    }
    fn request_advance(&mut self, thing: Guid) {
        self.sequence.request_advance(thing)
    }
    fn request_end_game(&mut self) {
        self.sequence.request_end_game()
    }
    fn open_save_screen(&mut self) {
        self.sequence.open_save_screen()
    }
    fn open_vault(&mut self, player: Guid, modern_day: bool) {
        self.sequence.open_vault(player, modern_day)
    }
    fn stream_write(&mut self, bytes: &[u8]) -> bool {
        self.stream.write(bytes)
    }
    fn stream_read(&mut self, n: usize) -> Option<Vec<u8>> {
        self.stream.read(n)
    }
    fn play_path(&mut self, viewer: Guid, instance: InstanceId, path: &[u8], speed: f32) -> bool {
        self.camera.play_path(viewer, instance, path, speed)
    }
    fn release(&mut self, viewer: Guid) {
        self.camera.release(viewer)
    }
    fn setup_cutscene(&mut self, viewer: Guid, a: Guid, b: Guid) {
        self.camera.setup_cutscene(viewer, a, b)
    }
    fn setup_one_shot(&mut self, a: Guid) {
        self.camera.setup_one_shot(a)
    }
    fn set_shot(&mut self, viewer: Guid, kind: i32, rise: i32, step: i32, mirror: i32, blend: f32) {
        self.camera
            .set_shot(viewer, kind, rise, step, mirror, blend)
    }
    fn add_fade(&mut self, viewer: Guid, a: f32, b: f32, seconds: f32, back: bool) -> i32 {
        self.camera.add_fade(viewer, a, b, seconds, back)
    }
    fn add_flash(
        &mut self,
        thing: Guid,
        a: f32,
        b: f32,
        seconds: f32,
        colour: i32,
        back: bool,
    ) -> i32 {
        self.camera.add_flash(thing, a, b, seconds, colour, back)
    }
    fn add_filter(&mut self, viewer: Guid, seconds: f32, colour: i32) -> i32 {
        self.camera.add_filter(viewer, seconds, colour)
    }
    fn clear_all_effects(&mut self, viewer: Guid) {
        self.camera.clear_all_effects(viewer)
    }
    fn world_loaded(&self, loc: i32) -> bool {
        self.worlds.world_loaded(loc)
    }
    fn level_file_name(&self, loc: i32) -> String {
        self.worlds.level_file_name(loc)
    }
    fn world_flags(&self, loc: i32) -> i32 {
        self.worlds.world_flags(loc)
    }
    fn set_world_flags(&mut self, loc: i32, word: i32) {
        self.worlds.set_world_flags(loc, word)
    }
    fn num_sectors(&self, loc: i32) -> i32 {
        self.worlds.num_sectors(loc)
    }
    fn num_materials(&self, loc: i32) -> i32 {
        self.worlds.num_materials(loc)
    }
    fn world_first_thing(&self, loc: i32) -> Guid {
        self.worlds.world_first_thing(loc)
    }
    fn last_emitter_render_count(&self) -> i32 {
        self.worlds.last_emitter_render_count()
    }
    fn create_treasure(
        &mut self,
        loc: i32,
        class: i32,
        pos: [f32; 3],
        angles: [f32; 3],
        force: bool,
    ) -> Guid {
        self.worlds.create_treasure(loc, class, pos, angles, force)
    }
    fn sector_flags(&self, loc: i32, sector: i32) -> i32 {
        self.worlds.sector_flags(loc, sector)
    }
    fn set_sector_flags(&mut self, loc: i32, sector: i32, word: i32) {
        self.worlds.set_sector_flags(loc, sector, word)
    }
    fn sector_vertices(&self, loc: i32, sector: i32) -> i32 {
        self.worlds.sector_vertices(loc, sector)
    }
    fn sector_surfaces(&self, loc: i32, sector: i32) -> i32 {
        self.worlds.sector_surfaces(loc, sector)
    }
    fn sector_portals(&self, loc: i32, sector: i32) -> i32 {
        self.worlds.sector_portals(loc, sector)
    }
    fn sector_regions(&self, loc: i32, sector: i32) -> i32 {
        self.worlds.sector_regions(loc, sector)
    }
    fn sector_first_thing(&self, loc: i32, sector: i32) -> Guid {
        self.worlds.sector_first_thing(loc, sector)
    }
    fn set_sector_portals_enabled(&mut self, loc: i32, sector: i32, enabled: bool) {
        self.worlds.set_sector_portals_enabled(loc, sector, enabled)
    }
    fn sector_contains(&self, loc: i32, sector: i32, pos: [f32; 3]) -> bool {
        self.worlds.sector_contains(loc, sector, pos)
    }
    fn region_flags(&self, thing: Guid) -> Option<i32> {
        self.worlds.region_flags(thing)
    }
    fn set_region_flags(&mut self, thing: Guid, word: i32) {
        self.worlds.set_region_flags(thing, word)
    }
    fn template_exists(&self, name: &[u8]) -> bool {
        self.teleports.template_exists(name)
    }
    fn create_teleport(
        &mut self,
        thing: Guid,
        template1: &[u8],
        template2: &[u8],
        duration: i32,
        flags: i32,
    ) {
        self.teleports
            .create_teleport(thing, template1, template2, duration, flags)
    }
    fn activate_teleport(&mut self, teleport: i32, player: Guid) {
        self.teleports.activate_teleport(teleport, player)
    }
    fn thing_type(&self, thing: Guid) -> Option<i32> {
        self.things.thing_type(thing)
    }
    fn thing_location(&self, thing: Guid) -> Option<i32> {
        self.things.thing_location(thing)
    }
    fn nss_index(&self) -> i32 {
        self.chronicle.nss_index()
    }
    fn set_nss_index(&mut self, index: i32) {
        self.chronicle.set_nss_index(index)
    }
}

/// Install the services as the port of the natives on this thread (the script thread, jvm_host §12), replacing earlier
/// ones.
pub fn install(services: ServicesPort) {
    vtm_script::natives::seq::install(Box::new(services));
}

// ---------------------------------------------------------------------------------------------------------------------
// Fully specified parts.

/// The story bits of a chronicle: bits 0 … 1023 and the game's extra bit 1024 (revision 2: a bit of its own for
/// the getters and setters), all clear when a chronicle is started or loaded from its file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChronicleFlags {
    words: [u64; 16],
    bit_1024: bool,
}

impl ChronicleFlags {
    /// All bits clear.
    pub fn new() -> ChronicleFlags {
        ChronicleFlags::default()
    }

    /// Bit `bit`; `false` outside 0 … 1024.
    pub fn get(&self, bit: usize) -> bool {
        if bit == NUM_CHRONICLE_FLAGS as usize {
            return self.bit_1024;
        }
        self.words
            .get(bit / 64)
            .is_some_and(|w| w & (1 << (bit % 64)) != 0)
    }

    /// Set or clear bit `bit`; nothing outside 0 … 1024.
    pub fn set(&mut self, bit: usize, value: bool) {
        if bit == NUM_CHRONICLE_FLAGS as usize {
            self.bit_1024 = value;
        } else if let Some(w) = self.words.get_mut(bit / 64) {
            if value {
                *w |= 1 << (bit % 64);
            } else {
                *w &= !(1 << (bit % 64));
            }
        }
    }

    /// `ClearAllChronicleFlags`: clear bits 0 … 1023; bit 1024 is kept.
    /// Bit 1024 survives a location start and is saved apart from the 32 flag words, in the chronicle record's empty
    /// name field.
    pub fn clear_all(&mut self) {
        self.words = [0; 16];
    }

    /// All bits clear, bit 1024 included (a chronicle started or loaded from its file).
    pub fn reset(&mut self) {
        *self = ChronicleFlags::default();
    }
}

/// The state of a [`StreamBuffer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamMode {
    /// No stream open (the natives give their "no stream" results).
    Closed,
    /// The instance's `save` callback runs.
    Writing,
    /// The instance's `restore` callback runs.
    Reading,
}

/// One script instance's save stream.
#[derive(Clone, Debug)]
pub struct StreamBuffer {
    mode: StreamMode,
    data: Vec<u8>,
    pos: usize,
}

impl Default for StreamBuffer {
    fn default() -> Self {
        StreamBuffer::new()
    }
}

impl StreamBuffer {
    /// A closed stream.
    pub fn new() -> StreamBuffer {
        StreamBuffer {
            mode: StreamMode::Closed,
            data: Vec::new(),
            pos: 0,
        }
    }

    /// Open an empty write stream (before an instance's `save`, contract §7.4).
    pub fn open_write(&mut self) {
        self.mode = StreamMode::Writing;
        self.data.clear();
        self.pos = 0;
    }

    /// Open a read stream over the instance's saved bytes (before its `restore`, contract §7.5).
    pub fn open_read(&mut self, bytes: Vec<u8>) {
        self.mode = StreamMode::Reading;
        self.data = bytes;
        self.pos = 0;
    }

    /// Close the stream; the bytes written while it was a write stream (empty otherwise).
    pub fn close(&mut self) -> Vec<u8> {
        let was = self.mode;
        self.mode = StreamMode::Closed;
        self.pos = 0;
        let data = std::mem::take(&mut self.data);
        if was == StreamMode::Writing {
            data
        } else {
            Vec::new()
        }
    }

    /// The current state.
    pub fn mode(&self) -> StreamMode {
        self.mode
    }

    /// Bytes not read yet of a read stream.
    pub fn remaining(&self) -> usize {
        match self.mode {
            StreamMode::Reading => self.data.len() - self.pos,
            _ => 0,
        }
    }
}

impl ScriptStream for StreamBuffer {
    fn write(&mut self, bytes: &[u8]) -> bool {
        if self.mode != StreamMode::Writing {
            return false;
        }
        self.data.extend_from_slice(bytes);
        true
    }

    fn read(&mut self, n: usize) -> Option<Vec<u8>> {
        if self.mode != StreamMode::Reading || self.remaining() < n {
            return None;
        }
        let out = self.data[self.pos..self.pos + n].to_vec();
        self.pos += n;
        Some(out)
    }
}
