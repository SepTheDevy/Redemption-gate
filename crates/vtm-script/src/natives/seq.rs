//! The 79 natives of `CodexSequence`, `CodexCamera`, `CodexWorld`, `CodexSector` and `CodexRegion` (spec
//! `natives seq`).
//!
//! Three layers, each native passing through all of them:
//!
//! * [`SeqPort`]: what the natives need from the game, one method per operation of the systems behind them.
//!   The game crate depends on this one, so the port is declared here; the game's per-system service traits and the
//!   adapter that implements the port by forwarding to them are in `vtm_game::services::seq`, installed on the script
//!   thread with [`install`]. M6 systems implement those service traits; neither the port nor the natives change.
//! * [`engine`]: one function per native with the native's own rules: argument checks, location lookup by name,
//!   receivers (world handles §9.1, sector ids §10.1), flag-word results, the save-stream byte form, the
//!   failure results. Callable without a VM (the vector tests drive this layer).
//! * The JNI functions, bound by [`seq_native`]: they read the Java arguments (strings, `float[]` as three floats, the
//!   receiver's `guid`), run the engine function through [`crate::host::guarded`] (jvm_host §8.3: no unwinding, zero
//!   value on an engine failure, no own exception) and note the call for [`crate::bridge::record`]. Registration in the
//!   engine is m5-int's: [`seq_native`] is the lookup to pass to [`crate::host::placeholder::bind`].
//!
//! Without an installed port every native gives its zero value, except the save-stream natives, which then give
//! their "no stream" results. The port is borrowed only for the duration of one call, never
//! while Java runs, so natives may nest to any depth (contract §6.5: `OpenExit` and `CloseExit` deliver
//! `exitstatechanged` before they return).

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_void};
use std::fmt::Debug;
use std::ptr;
use std::rc::Rc;

use jni::sys::{self, jboolean, jclass, jfieldID, jfloat, jfloatArray, jint, jobject, jstring};

use crate::bridge::record::{self, Call, Receiver, Typed, Val};
use crate::bridge::{Guid, InstanceId};
use crate::events::Event;
use crate::events::host::with_current;
use crate::host::classes::NativeDecl;
use crate::host::{Jni, JniZero, guarded};

// ---------------------------------------------------------------------------------------------------------------------
// Constants (data of the class files and values of the spec).

/// `Codex.WORLD_CURRENT`: the world handle of the current location.
pub const WORLD_CURRENT: i32 = 12_345_678;
/// `CodexSequence.NUM_CHRONICLE_FLAGS`: the story bits of a chronicle.
pub const NUM_CHRONICLE_FLAGS: i32 = 1024;
/// The highest bit number the natives accept: the game keeps a 1,025th bit numbered 1024.
pub const LAST_CHRONICLE_FLAG: i32 = NUM_CHRONICLE_FLAGS;
/// Bit `CHRON_FLAG_MODERNDAY` of the chronicle flag word, passed to the vault screen.
pub const CHRON_FLAG_MODERNDAY: i32 = 1;
/// `THING_TYPE_ACTOR` (natives_thing §1.2).
pub const THING_TYPE_ACTOR: i32 = 0;
/// `THING_TYPE_PLAYER` (natives_thing §1.2).
pub const THING_TYPE_PLAYER: i32 = 7;
/// A sector id is this factor times the location index plus the sector index.
pub const SECTOR_ID_FACTOR: i32 = 65_536;
/// String arguments are used up to this many bytes.
pub const NAME_BYTES: usize = 31;
/// `GetLocationName` for an invalid index.
pub const INVALID_LOCATION: &str = "*** ERROR : Invalid Location ***";
/// `RestoreString` without a read stream.
pub const STREAM_NOT_OPENED: &str = "***ERR:Stream not opened***";
/// `RestoreInt` without a read stream.
pub const NO_STREAM_INT: i32 = -987_654_321;
/// `RestoreFloat` without a read stream: the single nearest to −98765.43, bits `C7C0E6B7`.
pub const NO_STREAM_FLOAT: f32 = f32::from_bits(0xC7C0_E6B7);
/// Number of natives of this group.
pub const SEQ_NATIVE_COUNT: usize = 79;

// ---------------------------------------------------------------------------------------------------------------------
// The port.

/// What the natives of this group need from the game: one method per operation of the systems behind them (§1.7,
/// column `system` of `natives.tsv`). The game implements it in `vtm_game::services::seq::ServicesPort`, which
/// forwards each method to the service trait of its system (chronicle, location sequence, script save stream, camera,
/// worlds, teleports, things), and installs it on the script thread with [`install`]. Indices passed in are checked by
/// the natives first: a location is in 0 … count − 1, an exit below the location's exit count, a world location has a
/// world ([`SeqPort::world_loaded`]), a sector index is below that world's sector count.
pub trait SeqPort {
    // ---- chronicle: story bits, locations, exits, portal and revive places

    /// Story bit `bit` (0 … 1024; bit 1024 is a bit of its own, §3).
    fn chronicle_flag(&self, bit: usize) -> bool;
    /// Set or clear story bit `bit` (0 … 1024).
    fn set_chronicle_flag(&mut self, bit: usize, value: bool);
    /// `ClearAllChronicleFlags`: clear bits 0 … 1023; bit 1024 is kept.
    fn clear_all_chronicle_flags(&mut self);
    /// The chronicle flag word.
    fn info_flags(&self) -> i32;
    /// Number of locations of the running chronicle (0 without one).
    fn num_locations(&self) -> i32;
    /// Index of the location the game is in.
    fn current_location(&self) -> i32;
    /// The location's name as written in the chronicle file (the level file name in the developer start, §1.3).
    fn location_name(&self, loc: i32) -> String;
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
    /// `ChangeScene` on a known location: its scene file becomes `scene` (up to 31 bytes); a loaded location whose
    /// scene name changes has its location scene replaced in place at the end of the frame, without ending or
    /// beginning the scene.
    fn change_scene(&mut self, loc: i32, scene: &[u8]);
    /// Location index of the party portal place (`portal`).
    fn portal_location(&self) -> i32;
    /// Make (loc, entry) the portal place.
    fn set_portal_location(&mut self, loc: i32, entry: i32);
    /// Location index of the revive place (`reviveloc`).
    fn revive_location(&self) -> i32;
    /// Make (loc, entry) the revive place.
    fn set_revive_location(&mut self, loc: i32, entry: i32);

    // ---- location sequence, game flow, screens; requests run at the end of the frame

    /// `Jump`: enter location `loc` at arrival entry `entry` (≥ 0).
    fn request_jump(&mut self, loc: i32, entry: i32);
    /// `TakeExit`: the party leaves location `loc` through `exit` (which exists, is open and leads somewhere);
    /// `thing` is the actor or player that took it.
    fn request_take_exit(&mut self, loc: i32, exit: i32, thing: Guid);
    /// `PlayerJump`: a network game's host moves the one player `thing` to (location `loc`, `entry`) (`scripts`
    /// §5.3); nothing in single player and on a client.
    fn request_player_jump(&mut self, _loc: i32, _entry: i32, _thing: Guid) {}
    /// `ChangeChronicle`: when the chronicle file lookup finds `name` (up to 31 bytes) a request to change to it;
    /// otherwise nothing.
    fn request_change_chronicle(&mut self, name: &[u8]);
    /// `SetupAdvance` on a known location: remember (loc, scene, n), replacing an earlier set-up.
    fn setup_advance(&mut self, loc: i32, scene: &[u8], n: i32);
    /// `Advance(thing)`: the request of §6.3 (the scene set-up, then the advancement screen for a player; the set-up's
    /// location and n act when that screen closes, revision 2).
    fn request_advance(&mut self, thing: Guid);
    /// `EndGame`: back to the main menu and the credits.
    fn request_end_game(&mut self);
    /// `SaveGame`: open the single-player save screen.
    fn open_save_screen(&mut self);
    /// `Vault(player)`: open the vault screen with bit `CHRON_FLAG_MODERNDAY` of the chronicle flag word.
    fn open_vault(&mut self, player: Guid, modern_day: bool);

    // ---- script save stream: moves bytes, the natives encode and decode them

    /// Append `bytes` to the open write stream; `false` (nothing written) when no write stream is open.
    fn stream_write(&mut self, bytes: &[u8]) -> bool;
    /// Take the next `n` bytes of the open read stream; `None` (nothing taken) when no read stream is open or fewer
    /// than `n` bytes remain.
    fn stream_read(&mut self, n: usize) -> Option<Vec<u8>>;

    // ---- camera and overlays; 0 or `false` when no camera exists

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
    /// `AddFlash` on a thing: as [`SeqPort::add_fade`].
    fn add_flash(
        &mut self,
        thing: Guid,
        a: f32,
        b: f32,
        seconds: f32,
        colour: i32,
        back: bool,
    ) -> i32;
    /// `AddFilter`: as [`SeqPort::add_fade`]; MUST NOT fail.
    fn add_filter(&mut self, viewer: Guid, seconds: f32, colour: i32) -> i32;
    /// `ClearAllEffects(viewer)`; the id counter is kept.
    fn clear_all_effects(&mut self, viewer: Guid);

    // ---- worlds, sectors and region things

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

    // ---- teleport effects (M6 disciplines, §6.6)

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

    // ---- things (natives_thing §1.1, §1.2)

    /// The thing type (`Codex.THING_TYPE_*`) of an existing thing, `None` for an unknown id.
    fn thing_type(&self, thing: Guid) -> Option<i32>;
    /// The location index the thing is in, `None` when it is in none.
    fn thing_location(&self, thing: Guid) -> Option<i32>;

    // ---- the storyteller's scene list

    /// `GetNSSIndex`: the scene index on a network game's host; −1 in single player and on a client.
    fn nss_index(&self) -> i32 {
        -1
    }
    /// `SetNSSIndex(i)`: on a network game's host the index becomes i when 0 ≤ i < the record count; else nothing.
    fn set_nss_index(&mut self, _index: i32) {}
}

/// The installed port, shared so that a native keeps it alive while it runs.
type Installed = Rc<RefCell<Box<dyn SeqPort>>>;

thread_local! {
    static PORT: RefCell<Option<Installed>> = const { RefCell::new(None) };
    /// Field id of `Codex.guid`, looked up at the first instance native.
    static GUID_FIELD: Cell<usize> = const { Cell::new(0) };
}

/// Install the port the natives of this thread (the script thread, jvm_host §12) use, replacing an earlier one.
pub fn install(port: Box<dyn SeqPort>) {
    PORT.with(|c| *c.borrow_mut() = Some(Rc::new(RefCell::new(port))));
}

/// Remove the port of this thread (the natives then give their zero or "no stream" results).
pub fn uninstall() {
    PORT.with(|c| *c.borrow_mut() = None);
}

/// Whether a port is installed on this thread.
pub fn installed() -> bool {
    PORT.with(|c| c.borrow().is_some())
}

// ---------------------------------------------------------------------------------------------------------------------
// Engine side.

/// The engine side of each native: the native's rules on top of the services. A function returns `Err` only when the
/// services are missing or busy (a service calling back into itself); the JNI function then gives the zero value
/// (jvm_host §8.3 rule 1).
pub mod engine {
    use super::*;

    /// Why a native could not reach its service.
    pub type Fail = &'static str;

    const NO_SERVICES: Fail = "no CodexSequence port installed on this thread";
    const BUSY: Fail = "service busy (re-entered from its own call)";

    /// Run `f` on the installed port. The port is borrowed for this one call only, never while Java runs.
    fn port<T>(f: impl FnOnce(&mut dyn SeqPort) -> T) -> Result<T, Fail> {
        let p = PORT
            .with(|c| c.try_borrow().ok().and_then(|p| p.clone()))
            .ok_or(NO_SERVICES)?;
        let mut b = p.try_borrow_mut().map_err(|_| BUSY)?;
        Ok(f(&mut **b))
    }

    /// A string argument as used: its bytes, cut after 31.
    pub fn name_arg(s: &[u8]) -> &[u8] {
        &s[..s.len().min(NAME_BYTES)]
    }

    /// The location a name argument names: the first location whose name equals it, ASCII case-insensitive.
    /// `None` for an unknown location and for `null`.
    pub fn find_location(name: Option<&[u8]>) -> Result<Option<i32>, Fail> {
        let Some(name) = name else {
            return Ok(None);
        };
        let name = name_arg(name);
        port(|c| {
            (0..c.num_locations())
                .find(|&i| c.location_name(i).as_bytes().eq_ignore_ascii_case(name))
        })
    }

    fn chronicle_bit(bit: i32) -> Option<usize> {
        usize::try_from(bit)
            .ok()
            .filter(|&b| b <= LAST_CHRONICLE_FLAG as usize)
    }

    // ---- §3 chronicle flags

    /// `GetChronicleFlag(I)Z`: the bit; `false` outside 0 … 1024 (bit 1024 is a bit of its own, §3 revision 2).
    pub fn get_chronicle_flag(bit: i32) -> Result<bool, Fail> {
        match chronicle_bit(bit) {
            Some(b) => port(|c| c.chronicle_flag(b)),
            None => Ok(false),
        }
    }

    fn change_chronicle_flag(bit: i32, new: impl FnOnce(bool) -> bool) -> Result<bool, Fail> {
        let Some(b) = chronicle_bit(bit) else {
            return Ok(false);
        };
        port(|c| {
            let old = c.chronicle_flag(b);
            c.set_chronicle_flag(b, new(old));
            old
        })
    }

    /// `SetChronicleFlag(I)Z`: sets the bit; the bit before the call.
    pub fn set_chronicle_flag(bit: i32) -> Result<bool, Fail> {
        change_chronicle_flag(bit, |_| true)
    }

    /// `ClearChronicleFlag(I)Z`: clears the bit; the bit before the call.
    pub fn clear_chronicle_flag(bit: i32) -> Result<bool, Fail> {
        change_chronicle_flag(bit, |_| false)
    }

    /// `ToggleChronicleFlag(I)Z`: inverts the bit; the bit before the call.
    pub fn toggle_chronicle_flag(bit: i32) -> Result<bool, Fail> {
        change_chronicle_flag(bit, |old| !old)
    }

    /// `ClearAllChronicleFlags()V`.
    pub fn clear_all_chronicle_flags() -> Result<(), Fail> {
        port(|c| c.clear_all_chronicle_flags())
    }

    /// `GetChronicleInfoFlags()I`: the chronicle flag word.
    pub fn get_chronicle_info_flags() -> Result<i32, Fail> {
        port(|c| c.info_flags())
    }

    // ---- §4 locations

    /// `GetNumLocations()I`.
    pub fn get_num_locations() -> Result<i32, Fail> {
        port(|c| c.num_locations())
    }

    /// `GetCurrentLocation()I`.
    pub fn get_current_location() -> Result<i32, Fail> {
        port(|c| c.current_location())
    }

    /// `GetLocationName(I)Ljava/lang/String;`: the name, or [`INVALID_LOCATION`] outside 0 … count − 1.
    pub fn get_location_name(loc: i32) -> Result<String, Fail> {
        port(|c| {
            if (0..c.num_locations()).contains(&loc) {
                c.location_name(loc)
            } else {
                INVALID_LOCATION.to_owned()
            }
        })
    }

    /// `GetLocationFlags(Ljava/lang/String;)I`: the flag word; −1 for an unknown location.
    pub fn get_location_flags(name: Option<&[u8]>) -> Result<i32, Fail> {
        match find_location(name)? {
            Some(l) => port(|c| c.location_flags(l)),
            None => Ok(-1),
        }
    }

    fn change_location_flags(
        name: Option<&[u8]>,
        new: impl FnOnce(i32) -> i32,
    ) -> Result<i32, Fail> {
        match find_location(name)? {
            Some(l) => port(|c| {
                let word = new(c.location_flags(l));
                c.set_location_flags(l, word);
                word
            }),
            None => Ok(-1),
        }
    }

    /// `SetLocationFlags(Ljava/lang/String;I)I`: word OR mask; the new word; −1 for an unknown location.
    pub fn set_location_flags(name: Option<&[u8]>, mask: i32) -> Result<i32, Fail> {
        change_location_flags(name, |w| w | mask)
    }

    /// `ClearLocationFlags(Ljava/lang/String;I)I`: word AND NOT mask; the new word; −1 for an unknown location.
    pub fn clear_location_flags(name: Option<&[u8]>, mask: i32) -> Result<i32, Fail> {
        change_location_flags(name, |w| w & !mask)
    }

    /// `ChangeScene(Ljava/lang/String;Ljava/lang/String;)V`: nothing for an unknown location (or a `null` scene name).
    pub fn change_scene(location: Option<&[u8]>, scene: Option<&[u8]>) -> Result<(), Fail> {
        let (Some(l), Some(scene)) = (find_location(location)?, scene) else {
            return Ok(());
        };
        port(|c| c.change_scene(l, name_arg(scene)))
    }

    // ---- §5 exits

    /// The location and exit when exit `exit` of the named location exists.
    fn existing_exit(name: Option<&[u8]>, exit: i32) -> Result<Option<i32>, Fail> {
        let Some(l) = find_location(name)? else {
            return Ok(None);
        };
        port(|c| (exit >= 0 && exit < c.exit_count(l)).then_some(l))
    }

    /// `IsExitValid(Ljava/lang/String;I)Z`: the exit exists and leads to a location.
    pub fn is_exit_valid(name: Option<&[u8]>, exit: i32) -> Result<bool, Fail> {
        match existing_exit(name, exit)? {
            Some(l) => port(|c| c.exit_leads_somewhere(l, exit)),
            None => Ok(false),
        }
    }

    /// `IsExitClosed(Ljava/lang/String;I)Z`: the exit exists and is closed.
    pub fn is_exit_closed(name: Option<&[u8]>, exit: i32) -> Result<bool, Fail> {
        match existing_exit(name, exit)? {
            Some(l) => port(|c| c.exit_closed(l, exit)),
            None => Ok(false),
        }
    }

    fn set_exit_closed(name: Option<&[u8]>, exit: i32, closed: bool) -> Result<(), Fail> {
        let Some(l) = existing_exit(name, exit)? else {
            return Ok(());
        };
        let loaded = port(|c| {
            c.set_exit_closed(l, exit, closed);
            c.location_loaded(l)
        })?;
        if loaded {
            // Delivered before the native returns, with no service borrowed (contract §6.5, §9); also when the state
            // did not change.
            let _ = with_current(|h| h.deliver(&Event::exitstatechanged()));
        }
        Ok(())
    }

    /// `OpenExit(Ljava/lang/String;I)V`: clears the closed state of an existing exit, then `exitstatechanged` to the
    /// world when the location is loaded.
    pub fn open_exit(name: Option<&[u8]>, exit: i32) -> Result<(), Fail> {
        set_exit_closed(name, exit, false)
    }

    /// `CloseExit(Ljava/lang/String;I)V`: as [`open_exit`], setting the closed state.
    pub fn close_exit(name: Option<&[u8]>, exit: i32) -> Result<(), Fail> {
        set_exit_closed(name, exit, true)
    }

    /// `ChangeExit(Ljava/lang/String;ILjava/lang/String;I)Z`: true when both locations are known and the exit exists
    /// (its destination and arrival entry are replaced); false otherwise.
    pub fn change_exit(
        name: Option<&[u8]>,
        exit: i32,
        dest: Option<&[u8]>,
        entry: i32,
    ) -> Result<bool, Fail> {
        let Some(d) = find_location(dest)? else {
            return Ok(false);
        };
        let Some(l) = existing_exit(name, exit)? else {
            return Ok(false);
        };
        port(|c| c.set_exit_destination(l, exit, d, entry))?;
        Ok(true)
    }

    fn is_actor_or_player(thing: Guid) -> Result<bool, Fail> {
        port(|t| {
            matches!(
                t.thing_type(thing),
                Some(THING_TYPE_ACTOR | THING_TYPE_PLAYER)
            )
        })
    }

    /// `TakeExit(II)V` (exit, thing): a request when the thing is an actor or player and the exit of its location
    /// exists, is open and leads to a location; otherwise nothing.
    pub fn take_exit(exit: i32, thing: Guid) -> Result<(), Fail> {
        if !is_actor_or_player(thing)? {
            return Ok(());
        }
        let Some(l) = port(|t| t.thing_location(thing))? else {
            return Ok(());
        };
        let usable = port(|c| {
            (0..c.num_locations()).contains(&l)
                && exit >= 0
                && exit < c.exit_count(l)
                && !c.exit_closed(l, exit)
                && c.exit_leads_somewhere(l, exit)
        })?;
        if usable {
            port(|s| s.request_take_exit(l, exit, thing))?;
        }
        Ok(())
    }

    // ---- §6 location changes and game flow

    /// `Jump(Ljava/lang/String;I)V`: a request, except for an unknown location or a negative entry.
    pub fn jump(name: Option<&[u8]>, entry: i32) -> Result<(), Fail> {
        match find_location(name)? {
            Some(l) if entry >= 0 => port(|s| s.request_jump(l, entry)),
            _ => Ok(()),
        }
    }

    /// `PlayerJump(Ljava/lang/String;II)V`: network-server only; nothing in single player. The request goes to
    /// the location sequence, which acts only on a network game's host; an unknown location or
    /// a negative entry: nothing, as for `Jump`.
    pub fn player_jump(name: Option<&[u8]>, entry: i32, thing: Guid) -> Result<(), Fail> {
        match find_location(name)? {
            Some(l) if entry >= 0 => port(|s| s.request_player_jump(l, entry, thing)),
            _ => Ok(()),
        }
    }

    /// `ChangeChronicle(Ljava/lang/String;)V`: the lookup and request are the location sequence's; nothing for `null`.
    pub fn change_chronicle(name: Option<&[u8]>) -> Result<(), Fail> {
        match name {
            Some(n) => port(|s| s.request_change_chronicle(name_arg(n))),
            None => Ok(()),
        }
    }

    /// `SetupAdvance(Ljava/lang/String;Ljava/lang/String;I)V`: remembered for a known location; otherwise nothing.
    pub fn setup_advance(
        location: Option<&[u8]>,
        scene: Option<&[u8]>,
        n: i32,
    ) -> Result<(), Fail> {
        let (Some(l), Some(scene)) = (find_location(location)?, scene) else {
            return Ok(());
        };
        port(|s| s.setup_advance(l, name_arg(scene), n))
    }

    /// `Advance(I)V`: a request.
    pub fn advance(thing: Guid) -> Result<(), Fail> {
        port(|s| s.request_advance(thing))
    }

    /// `EndGame()V`: a request.
    pub fn end_game() -> Result<(), Fail> {
        port(|s| s.request_end_game())
    }

    /// `SaveGame()V`: opens the save screen.
    pub fn save_game() -> Result<(), Fail> {
        port(|s| s.open_save_screen())
    }

    /// `Vault(I)V`: opens the vault screen with bit `CHRON_FLAG_MODERNDAY` of the chronicle flag word.
    pub fn vault(player: Guid) -> Result<(), Fail> {
        let modern_day = port(|c| c.info_flags() & CHRON_FLAG_MODERNDAY != 0)?;
        port(|s| s.open_vault(player, modern_day))
    }

    /// `GetPortalLocation()I`.
    pub fn get_portal_location() -> Result<i32, Fail> {
        port(|c| c.portal_location())
    }

    /// `SetPortalLocation(II)Z`: true and set when 0 ≤ loc < number of locations; false otherwise.
    pub fn set_portal_location(loc: i32, entry: i32) -> Result<bool, Fail> {
        port(|c| {
            let ok = (0..c.num_locations()).contains(&loc);
            if ok {
                c.set_portal_location(loc, entry);
            }
            ok
        })
    }

    /// `GetReviveLocation()I`.
    pub fn get_revive_location() -> Result<i32, Fail> {
        port(|c| c.revive_location())
    }

    /// `SetReviveLocation(II)Z`: as [`set_portal_location`].
    pub fn set_revive_location(loc: i32, entry: i32) -> Result<bool, Fail> {
        port(|c| {
            let ok = (0..c.num_locations()).contains(&loc);
            if ok {
                c.set_revive_location(loc, entry);
            }
            ok
        })
    }

    /// `CreateTeleporter(ILjava/lang/String;Ljava/lang/String;II)Z`: false unless the thing is an actor or player and
    /// both names name templates; then the teleport is created and the result is true.
    pub fn create_teleporter(
        thing: Guid,
        template1: Option<&[u8]>,
        template2: Option<&[u8]>,
        duration: i32,
        flags: i32,
    ) -> Result<bool, Fail> {
        let (Some(t1), Some(t2)) = (template1.map(name_arg), template2.map(name_arg)) else {
            return Ok(false);
        };
        if !is_actor_or_player(thing)? {
            return Ok(false);
        }
        if !port(|t| t.template_exists(t1) && t.template_exists(t2))? {
            return Ok(false);
        }
        port(|t| t.create_teleport(thing, t1, t2, duration, flags))?;
        Ok(true)
    }

    /// `ActivateTeleporter(II)Z`: false unless the second argument names a player; then the teleport starts and the
    /// result is true.
    pub fn activate_teleporter(teleport: i32, player: Guid) -> Result<bool, Fail> {
        if port(|t| t.thing_type(player))? != Some(THING_TYPE_PLAYER) {
            return Ok(false);
        }
        port(|t| t.activate_teleport(teleport, player))?;
        Ok(true)
    }

    /// `GetNSSIndex()I`: −1 in single player; the storyteller's scene index on a network game's host.
    pub fn get_nss_index() -> Result<i32, Fail> {
        if !installed() {
            return Ok(-1);
        }
        port(|s| s.nss_index())
    }

    /// `SetNSSIndex(I)V`: nothing in single player; on a network game's host the scene index.
    pub fn set_nss_index(index: i32) -> Result<(), Fail> {
        if !installed() {
            return Ok(());
        }
        port(|s| s.set_nss_index(index))
    }

    // ---- §7 script save stream

    fn write(bytes: &[u8]) -> bool {
        port(|s| s.stream_write(bytes)).unwrap_or(false)
    }

    fn read(n: usize) -> Option<Vec<u8>> {
        port(|s| s.stream_read(n)).ok().flatten()
    }

    fn read4() -> Option<[u8; 4]> {
        read(4).and_then(|b| b.try_into().ok())
    }

    /// `SaveBoolean(Z)Z`: 4 bytes, unsigned 32-bit little-endian 0 or 1; true with a write stream.
    pub fn save_boolean(value: bool) -> bool {
        write(&u32::from(value).to_le_bytes())
    }

    /// `SaveInt(I)Z`: 4 bytes, 32-bit little-endian two's complement.
    pub fn save_int(value: i32) -> bool {
        write(&value.to_le_bytes())
    }

    /// `SaveFloat(F)Z`: the IEEE single bits, little-endian.
    pub fn save_float(value: f32) -> bool {
        write(&value.to_bits().to_le_bytes())
    }

    /// `SaveString(Ljava/lang/String;)I`: 4 bytes L, then the L bytes; L with a write stream, −1 without. `null` is
    /// written as L = 0 (result 0). The whole string is written, L may exceed 31 (§1.2, §7.2 revision 3: the 31-byte
    /// cut is for looked-up names only).
    pub fn save_string(value: Option<&[u8]>) -> i32 {
        let bytes = value.unwrap_or_default();
        let len = bytes.len() as u32;
        let mut out = Vec::with_capacity(4 + bytes.len());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(bytes);
        if write(&out) { len as i32 } else { -1 }
    }

    /// `RestoreBoolean()Z`: true when the 4 bytes are not all zero; false without a read stream.
    pub fn restore_boolean() -> bool {
        read4().is_some_and(|b| b != [0; 4])
    }

    /// `RestoreInt()I`: the 32-bit value; [`NO_STREAM_INT`] without a read stream.
    pub fn restore_int() -> i32 {
        read4().map_or(NO_STREAM_INT, i32::from_le_bytes)
    }

    /// `RestoreFloat()F`: the single with those bits; [`NO_STREAM_FLOAT`] without a read stream.
    pub fn restore_float() -> f32 {
        read4().map_or(NO_STREAM_FLOAT, |b| f32::from_bits(u32::from_le_bytes(b)))
    }

    /// `RestoreString()Ljava/lang/String;`: 4 bytes L, then L bytes; [`STREAM_NOT_OPENED`] without a read stream (and
    /// when the stream ends early).
    pub fn restore_string() -> Vec<u8> {
        read4()
            .and_then(|b| usize::try_from(u32::from_le_bytes(b)).ok())
            .and_then(|len| {
                if len == 0 {
                    Some(Vec::new())
                } else {
                    read(len)
                }
            })
            .unwrap_or_else(|| STREAM_NOT_OPENED.as_bytes().to_vec())
    }

    // ---- §8 camera

    /// Whether a script instance with this id lives, when a script host runs on this thread.
    fn instance_known(id: InstanceId) -> Option<bool> {
        with_current(|h| {
            let o = h.local_object(id);
            if o.is_null() {
                return false;
            }
            // SAFETY: `o` is the local reference just made; it is not used afterwards.
            unsafe { h.jni().delete_local_ref(o) };
            true
        })
    }

    /// `PlayPath(IILjava/lang/String;F)Z` (viewer, script instance, path file, speed). An instance that names no
    /// script instance (when a host runs) and a `null` path give false without playing.
    pub fn play_path(
        viewer: Guid,
        instance: InstanceId,
        path: Option<&[u8]>,
        speed: f32,
    ) -> Result<bool, Fail> {
        let Some(path) = path else {
            return Ok(false);
        };
        if instance_known(instance) == Some(false) {
            return Ok(false);
        }
        port(|c| c.play_path(viewer, instance, name_arg(path), speed))
    }

    /// `Release(I)V`.
    pub fn release(viewer: Guid) -> Result<(), Fail> {
        port(|c| c.release(viewer))
    }

    /// `SetupCutscene(III)V`.
    pub fn setup_cutscene(viewer: Guid, a: Guid, b: Guid) -> Result<(), Fail> {
        port(|c| c.setup_cutscene(viewer, a, b))
    }

    /// `SetupOneShot(I)V`.
    pub fn setup_one_shot(a: Guid) -> Result<(), Fail> {
        port(|c| c.setup_one_shot(a))
    }

    /// `SetShot(IIIIIF)V`.
    pub fn set_shot(
        viewer: Guid,
        kind: i32,
        rise: i32,
        step: i32,
        mirror: i32,
        blend: f32,
    ) -> Result<(), Fail> {
        port(|c| c.set_shot(viewer, kind, rise, step, mirror, blend))
    }

    /// `ShotType(I)V`: nothing.
    pub fn shot_type(_value: i32) -> Result<(), Fail> {
        Ok(())
    }

    /// `ShotAngle(I)V`: nothing.
    pub fn shot_angle(_value: i32) -> Result<(), Fail> {
        Ok(())
    }

    /// `AddFade(IFFFZ)I`: the overlay id.
    pub fn add_fade(viewer: Guid, a: f32, b: f32, seconds: f32, back: bool) -> Result<i32, Fail> {
        port(|c| c.add_fade(viewer, a, b, seconds, back))
    }

    /// `AddFlash(IFFFIZ)I`: the overlay id.
    pub fn add_flash(
        thing: Guid,
        a: f32,
        b: f32,
        seconds: f32,
        colour: i32,
        back: bool,
    ) -> Result<i32, Fail> {
        port(|c| c.add_flash(thing, a, b, seconds, colour, back))
    }

    /// `AddFilter(IFI)I`: the overlay id (0 is the only failure result, §8.3).
    pub fn add_filter(viewer: Guid, seconds: f32, colour: i32) -> Result<i32, Fail> {
        port(|c| c.add_filter(viewer, seconds, colour))
    }

    /// `ClearAllEffects(I)V`.
    pub fn clear_all_effects(viewer: Guid) -> Result<(), Fail> {
        port(|c| c.clear_all_effects(viewer))
    }

    // ---- §9 CodexWorld

    /// The location whose world a world handle selects: `WORLD_CURRENT` = the current location, otherwise the
    /// handle itself; `None` when that is not a location index or the location has no world.
    pub fn world_of(handle: i32) -> Result<Option<i32>, Fail> {
        let (loc, count) = port(|c| {
            let loc = if handle == WORLD_CURRENT {
                c.current_location()
            } else {
                handle
            };
            (loc, c.num_locations())
        })?;
        if !(0..count).contains(&loc) {
            return Ok(None);
        }
        Ok(port(|w| w.world_loaded(loc))?.then_some(loc))
    }

    fn on_world<T>(
        handle: i32,
        none: T,
        f: impl FnOnce(&mut dyn SeqPort, i32) -> T,
    ) -> Result<T, Fail> {
        match world_of(handle)? {
            Some(l) => port(|w| f(w, l)),
            None => Ok(none),
        }
    }

    /// `CodexWorld.GetName()`: the level file name (file-name part) in ASCII upper case; `""` without a world.
    pub fn world_get_name(handle: i32) -> Result<String, Fail> {
        on_world(handle, String::new(), |w, l| {
            let file = w.level_file_name(l);
            let base = file.rsplit(['/', '\\']).next().unwrap_or_default();
            base.to_ascii_uppercase()
        })
    }

    /// `CodexWorld.GetFlags()I`: −1 without a world.
    pub fn world_get_flags(handle: i32) -> Result<i32, Fail> {
        on_world(handle, -1, |w, l| w.world_flags(l))
    }

    /// `CodexWorld.SetFlags(I)I`: word OR mask; the word before; −1 without a world.
    pub fn world_set_flags(handle: i32, mask: i32) -> Result<i32, Fail> {
        on_world(handle, -1, |w, l| {
            let old = w.world_flags(l);
            w.set_world_flags(l, old | mask);
            old
        })
    }

    /// `CodexWorld.ClearFlags(I)I`: word AND NOT mask; the word before; −1 without a world.
    pub fn world_clear_flags(handle: i32, mask: i32) -> Result<i32, Fail> {
        on_world(handle, -1, |w, l| {
            let old = w.world_flags(l);
            w.set_world_flags(l, old & !mask);
            old
        })
    }

    /// `CodexWorld.GetNumSectors()I`: −1 without a world.
    pub fn world_get_num_sectors(handle: i32) -> Result<i32, Fail> {
        on_world(handle, -1, |w, l| w.num_sectors(l))
    }

    /// `CodexWorld.GetSector(I)I`: the id of sector i for 0 ≤ i < count, 0 otherwise; −1 without a world.
    pub fn world_get_sector(handle: i32, index: i32) -> Result<i32, Fail> {
        on_world(handle, -1, |w, l| {
            if (0..w.num_sectors(l)).contains(&index) {
                sector_id(l, index)
            } else {
                0
            }
        })
    }

    /// `CodexWorld.GetNumMaterials()I`: −1 without a world.
    pub fn world_get_num_materials(handle: i32) -> Result<i32, Fail> {
        on_world(handle, -1, |w, l| w.num_materials(l))
    }

    /// `CodexWorld.GetFirstThing()I`: 0 when empty or without a world.
    pub fn world_get_first_thing(handle: i32) -> Result<Guid, Fail> {
        on_world(handle, 0, |w, l| w.world_first_thing(l))
    }

    /// `CodexWorld.GetLastEmitterRenderCount()I`: ignores the receiver.
    pub fn world_get_last_emitter_render_count(_handle: i32) -> Result<i32, Fail> {
        port(|w| w.last_emitter_render_count())
    }

    /// `CodexWorld.CreateThing(Ljava/lang/String;[F[F)I`: always 0, and no thing or script instance remains (§9.3; the
    /// thing is not made, which the spec allows).
    pub fn world_create_thing(
        _handle: i32,
        _template: Option<&[u8]>,
        _pos: Option<[f32; 3]>,
        _angles: Option<[f32; 3]>,
    ) -> Result<Guid, Fail> {
        Ok(0)
    }

    /// `CodexWorld.CreateTreasure(I[F[FZ)I`: the kept item's id, 0 when the roll gives nothing, without a world, or
    /// for a missing position or angle array (natives_thing §1.4).
    pub fn world_create_treasure(
        handle: i32,
        class: i32,
        pos: Option<[f32; 3]>,
        angles: Option<[f32; 3]>,
        force: bool,
    ) -> Result<Guid, Fail> {
        let (Some(pos), Some(angles)) = (pos, angles) else {
            return Ok(0);
        };
        on_world(handle, 0, |w, l| {
            w.create_treasure(l, class, pos, angles, force)
        })
    }

    // ---- §10 CodexSector

    /// The sector id of sector `index` of location `loc`.
    pub fn sector_id(loc: i32, index: i32) -> i32 {
        loc.wrapping_mul(SECTOR_ID_FACTOR).wrapping_add(index)
    }

    /// The (location, sector index) a sector id names while it is valid (its location has a world and the index is
    /// below its sector count).
    pub fn sector_of(id: i32) -> Result<Option<(i32, i32)>, Fail> {
        if id < 0 {
            return Ok(None);
        }
        let (loc, index) = (id / SECTOR_ID_FACTOR, id % SECTOR_ID_FACTOR);
        if world_of(loc)?.is_none() {
            return Ok(None);
        }
        Ok(port(|w| index < w.num_sectors(loc))?.then_some((loc, index)))
    }

    fn on_sector<T>(
        id: i32,
        invalid: T,
        f: impl FnOnce(&mut dyn SeqPort, i32, i32) -> T,
    ) -> Result<T, Fail> {
        match sector_of(id)? {
            Some((l, s)) => port(|w| f(w, l, s)),
            None => Ok(invalid),
        }
    }

    /// `CodexSector.GetFlags()I`: −1 for an invalid receiver.
    pub fn sector_get_flags(id: i32) -> Result<i32, Fail> {
        on_sector(id, -1, |w, l, s| w.sector_flags(l, s))
    }

    /// `CodexSector.SetFlags(I)I`: word OR mask; the word before; −1 for an invalid receiver.
    pub fn sector_set_flags(id: i32, mask: i32) -> Result<i32, Fail> {
        on_sector(id, -1, |w, l, s| {
            let old = w.sector_flags(l, s);
            w.set_sector_flags(l, s, old | mask);
            old
        })
    }

    /// `CodexSector.ClearFlags(I)I`: word AND NOT mask; the word before; −1 for an invalid receiver.
    pub fn sector_clear_flags(id: i32, mask: i32) -> Result<i32, Fail> {
        on_sector(id, -1, |w, l, s| {
            let old = w.sector_flags(l, s);
            w.set_sector_flags(l, s, old & !mask);
            old
        })
    }

    /// `CodexSector.GetNumVertices()I`: −1 for an invalid receiver.
    pub fn sector_get_num_vertices(id: i32) -> Result<i32, Fail> {
        on_sector(id, -1, |w, l, s| w.sector_vertices(l, s))
    }

    /// `CodexSector.GetNumSurfaces()I`: −1 for an invalid receiver.
    pub fn sector_get_num_surfaces(id: i32) -> Result<i32, Fail> {
        on_sector(id, -1, |w, l, s| w.sector_surfaces(l, s))
    }

    /// `CodexSector.GetNumPortals()I`: −1 for an invalid receiver.
    pub fn sector_get_num_portals(id: i32) -> Result<i32, Fail> {
        on_sector(id, -1, |w, l, s| w.sector_portals(l, s))
    }

    /// `CodexSector.GetNumRegions()I`: −1 for an invalid receiver.
    pub fn sector_get_num_regions(id: i32) -> Result<i32, Fail> {
        on_sector(id, -1, |w, l, s| w.sector_regions(l, s))
    }

    /// `CodexSector.GetFirstThing()I`: 0 when empty, −1 for an invalid receiver.
    pub fn sector_get_first_thing(id: i32) -> Result<Guid, Fail> {
        on_sector(id, -1, |w, l, s| w.sector_first_thing(l, s))
    }

    /// `CodexSector.EnablePortals()Z`: true for a valid sector, false otherwise.
    pub fn sector_enable_portals(id: i32) -> Result<bool, Fail> {
        on_sector(id, false, |w, l, s| {
            w.set_sector_portals_enabled(l, s, true);
            true
        })
    }

    /// `CodexSector.DisablePortals()Z`: true for a valid sector, false otherwise.
    pub fn sector_disable_portals(id: i32) -> Result<bool, Fail> {
        on_sector(id, false, |w, l, s| {
            w.set_sector_portals_enabled(l, s, false);
            true
        })
    }

    /// `CodexSector.FindAtPos([FI)I` (position, hint sector id), §10.4: the hint when its hull contains the position,
    /// else the first sector of the hint's level in file order that contains it, else the hint. Hint 0 and an invalid
    /// hint mean "no hint" (decided, I): the first sector of the current location that contains the position, else 0.
    /// A missing position array gives 0 (natives_thing §1.4).
    pub fn sector_find_at_pos(pos: Option<[f32; 3]>, hint: i32) -> Result<i32, Fail> {
        let Some(pos) = pos else {
            return Ok(0);
        };
        let first_containing = |loc: i32| {
            port(|w| {
                (0..w.num_sectors(loc))
                    .find(|&s| w.sector_contains(loc, s, pos))
                    .map(|s| sector_id(loc, s))
            })
        };
        let valid_hint = if hint == 0 { None } else { sector_of(hint)? };
        match valid_hint {
            Some((loc, index)) => {
                if port(|w| w.sector_contains(loc, index, pos))? {
                    return Ok(hint);
                }
                Ok(first_containing(loc)?.unwrap_or(hint))
            }
            None => match world_of(WORLD_CURRENT)? {
                Some(loc) => Ok(first_containing(loc)?.unwrap_or(0)),
                None => Ok(0),
            },
        }
    }

    // ---- §11 CodexRegion

    /// `CodexRegion.GetRegionFlags()I`: 0 unless the receiver is a region thing.
    pub fn region_get_flags(thing: Guid) -> Result<i32, Fail> {
        port(|w| w.region_flags(thing).unwrap_or(0))
    }

    fn change_region_flags(thing: Guid, new: impl FnOnce(i32) -> i32) -> Result<i32, Fail> {
        port(|w| match w.region_flags(thing) {
            Some(old) => {
                w.set_region_flags(thing, new(old));
                old
            }
            None => 0,
        })
    }

    /// `CodexRegion.SetRegionFlags(I)I`: word OR mask; the word before; 0 unless a region thing.
    pub fn region_set_flags(thing: Guid, mask: i32) -> Result<i32, Fail> {
        change_region_flags(thing, |w| w | mask)
    }

    /// `CodexRegion.ClearRegionFlags(I)I`: word AND NOT mask; the word before; 0 unless a region thing.
    pub fn region_clear_flags(thing: Guid, mask: i32) -> Result<i32, Fail> {
        change_region_flags(thing, |w| w & !mask)
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// JNI side.

type Env = *mut sys::JNIEnv;

/// The bytes of a `String` argument (modified UTF-8), `None` for `null`.
///
/// # Safety
/// `env` must be the environment the VM passed to the native; `s` null or a live `java.lang.String` reference.
unsafe fn string_arg(env: Env, s: jstring) -> Option<Vec<u8>> {
    if s.is_null() || env.is_null() {
        return None;
    }
    // SAFETY: caller contract; the chars are released below and not used afterwards.
    unsafe {
        let jni = Jni::from_raw(env);
        let chars = jni
            .guarded(|e| ((**e).v1_2.GetStringUTFChars)(e, s, ptr::null_mut()))
            .ok()
            .filter(|c| !c.is_null())?;
        let bytes = CStr::from_ptr(chars).to_bytes().to_vec();
        ((**env).v1_2.ReleaseStringUTFChars)(env, s, chars);
        Some(bytes)
    }
}

/// The first three elements of a `float[]` argument, bit for bit; `None` for `null` or fewer than three elements
/// (natives_thing §1.4).
///
/// # Safety
/// `env` must be the environment the VM passed to the native; `a` null or a live `float[]` reference.
unsafe fn vec3_arg(env: Env, a: jfloatArray) -> Option<[f32; 3]> {
    if a.is_null() || env.is_null() {
        return None;
    }
    // SAFETY: caller contract; the region read stays inside the array (length checked first).
    unsafe {
        let jni = Jni::from_raw(env);
        let len = jni.guarded(|e| ((**e).v1_2.GetArrayLength)(e, a)).ok()?;
        if len < 3 {
            return None;
        }
        let mut v = [0.0f32; 3];
        jni.guarded(|e| ((**e).v1_2.GetFloatArrayRegion)(e, a, 0, 3, v.as_mut_ptr()))
            .ok()?;
        Some(v)
    }
}

/// The `guid` field of an instance native's receiver (a `Codex` subclass); 0 for `null` or when it cannot be read.
///
/// # Safety
/// `env` must be the environment the VM passed to the native; `this` null or its receiver.
unsafe fn receiver_guid(env: Env, this: jobject) -> i32 {
    if this.is_null() || env.is_null() {
        return 0;
    }
    // SAFETY: caller contract; the class reference is deleted after use.
    unsafe {
        let jni = Jni::from_raw(env);
        let mut field = GUID_FIELD.with(Cell::get) as jfieldID;
        if field.is_null() {
            let Ok(class) = jni.get_object_class(this) else {
                return 0;
            };
            let id = jni.get_field_id(class, c"guid", c"I");
            jni.delete_local_ref(class);
            match id {
                Ok(f) if !f.is_null() => {
                    GUID_FIELD.with(|g| g.set(f as usize));
                    field = f;
                }
                _ => return 0,
            }
        }
        jni.guarded(|e| ((**e).v1_2.GetIntField)(e, this, field))
            .unwrap_or(0)
    }
}

/// A new Java string of `bytes` (modified UTF-8; an interior NUL ends it); null when it cannot be made.
fn new_string(env: Env, bytes: &[u8]) -> jstring {
    if env.is_null() {
        return ptr::null_mut();
    }
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let Ok(text) = CString::new(&bytes[..end]) else {
        return ptr::null_mut();
    };
    // SAFETY: `env` is the environment the VM passed to the native.
    let jni = unsafe { Jni::from_raw(env) };
    jni.new_string_utf(&text).unwrap_or(ptr::null_mut())
}

/// Run the engine side of `native` through [`guarded`] and note the call for [`record`]. `receiver` is the receiver's
/// `guid` for an instance native; `args` describes the arguments (formatted only while recording).
fn run<R: JniZero + Debug + RawVal>(
    native: &'static str,
    receiver: Option<i32>,
    args: impl FnOnce() -> Vec<Val>,
    f: impl FnOnce() -> Result<R, engine::Fail>,
) -> R {
    let typed = record::typed_on();
    let args = (typed || record::is_on()).then(args);
    let r = guarded(&native, f);
    if let Some(a) = args {
        let receiver = receiver.map_or(Receiver::Static, Receiver::Object);
        if typed {
            let (class, method) = native.split_once('.').unwrap_or(("CodexSequence", native));
            let class = CLASSES
                .iter()
                .copied()
                .find(|c| *c == class)
                .unwrap_or("CodexSequence");
            record::note_typed(Typed {
                class,
                method: method.to_owned(),
                descriptor: String::new(),
                receiver,
                args: a.clone(),
                ret: r.raw_val(),
                names: None,
            });
        }
        if record::is_on() {
            let d = a.iter().map(shown).collect::<Vec<_>>().join(" ");
            record::note(Call {
                native: native.to_owned(),
                receiver,
                detail: format!("{d} -> {r:?}"),
            });
        }
    }
    r
}

/// An argument as written in the call record.
fn shown(v: &Val) -> String {
    match v {
        Val::Int(i) => i.to_string(),
        Val::Float(f) => f.to_string(),
        Val::Bool(b) => b.to_string(),
        Val::Str(Some(s)) => format!("{s:?}"),
        Val::Str(None) | Val::Object(false) => "null".to_owned(),
        Val::Floats(Some(v)) => format!("Some({v:?})"),
        Val::Floats(None) => "None".to_owned(),
        Val::Object(true) => "object".to_owned(),
        Val::Void => String::new(),
    }
}

/// The classes of this group (the typed record's `class`).
const CLASSES: [&str; 5] = [
    "CodexSequence",
    "CodexCamera",
    "CodexWorld",
    "CodexSector",
    "CodexRegion",
];

/// An argument's typed record form.
trait ToVal {
    fn to_val(&self) -> Val;
}

impl ToVal for jint {
    fn to_val(&self) -> Val {
        Val::Int(*self)
    }
}

impl ToVal for jfloat {
    fn to_val(&self) -> Val {
        Val::Float(*self)
    }
}

impl ToVal for jboolean {
    fn to_val(&self) -> Val {
        Val::Bool(*self)
    }
}

impl ToVal for Option<Vec<u8>> {
    fn to_val(&self) -> Val {
        Val::bytes(self.as_deref())
    }
}

impl ToVal for Option<[f32; 3]> {
    fn to_val(&self) -> Val {
        Val::Floats(self.map(|v| v.to_vec()))
    }
}

macro_rules! vals {
    ($($a:expr),*) => {
        vec![$(ToVal::to_val(&$a)),*]
    };
}

/// A raw JNI result's typed record form (objects are read back as strings or `float[]`).
trait RawVal {
    fn raw_val(&self) -> Val;
}

impl RawVal for jint {
    fn raw_val(&self) -> Val {
        Val::Int(*self)
    }
}

impl RawVal for jfloat {
    fn raw_val(&self) -> Val {
        Val::Float(*self)
    }
}

impl RawVal for jboolean {
    fn raw_val(&self) -> Val {
        Val::Bool(*self)
    }
}

impl RawVal for () {
    fn raw_val(&self) -> Val {
        Val::Void
    }
}

impl RawVal for jobject {
    fn raw_val(&self) -> Val {
        // SAFETY: the native's own result, a live local reference (or null) on the VM's thread.
        unsafe { record::object_val(*self) }
    }
}

// ---- CodexSequence: §3 chronicle flags

extern "system" fn seq_get_chronicle_flag(_env: Env, _c: jclass, bit: jint) -> jboolean {
    run(
        "CodexSequence.GetChronicleFlag",
        None,
        || vals![bit],
        || engine::get_chronicle_flag(bit),
    )
}

extern "system" fn seq_set_chronicle_flag(_env: Env, _c: jclass, bit: jint) -> jboolean {
    run(
        "CodexSequence.SetChronicleFlag",
        None,
        || vals![bit],
        || engine::set_chronicle_flag(bit),
    )
}

extern "system" fn seq_clear_chronicle_flag(_env: Env, _c: jclass, bit: jint) -> jboolean {
    run(
        "CodexSequence.ClearChronicleFlag",
        None,
        || vals![bit],
        || engine::clear_chronicle_flag(bit),
    )
}

extern "system" fn seq_toggle_chronicle_flag(_env: Env, _c: jclass, bit: jint) -> jboolean {
    run(
        "CodexSequence.ToggleChronicleFlag",
        None,
        || vals![bit],
        || engine::toggle_chronicle_flag(bit),
    )
}

extern "system" fn seq_clear_all_chronicle_flags(_env: Env, _c: jclass) {
    run(
        "CodexSequence.ClearAllChronicleFlags",
        None,
        Vec::new,
        engine::clear_all_chronicle_flags,
    )
}

extern "system" fn seq_get_chronicle_info_flags(_env: Env, _c: jclass) -> jint {
    run(
        "CodexSequence.GetChronicleInfoFlags",
        None,
        Vec::new,
        engine::get_chronicle_info_flags,
    )
}

// ---- §4 locations

extern "system" fn seq_get_num_locations(_env: Env, _c: jclass) -> jint {
    run(
        "CodexSequence.GetNumLocations",
        None,
        Vec::new,
        engine::get_num_locations,
    )
}

extern "system" fn seq_get_current_location(_env: Env, _c: jclass) -> jint {
    run(
        "CodexSequence.GetCurrentLocation",
        None,
        Vec::new,
        engine::get_current_location,
    )
}

extern "system" fn seq_get_location_name(env: Env, _c: jclass, loc: jint) -> jstring {
    run(
        "CodexSequence.GetLocationName",
        None,
        || vals![loc],
        || engine::get_location_name(loc).map(|s| new_string(env, s.as_bytes())),
    )
}

extern "system" fn seq_get_location_flags(env: Env, _c: jclass, name: jstring) -> jint {
    // SAFETY: the arguments are those the VM passed to the native.
    let name = unsafe { string_arg(env, name) };
    run(
        "CodexSequence.GetLocationFlags",
        None,
        || vals![name],
        || engine::get_location_flags(name.as_deref()),
    )
}

extern "system" fn seq_set_location_flags(env: Env, _c: jclass, name: jstring, mask: jint) -> jint {
    // SAFETY: the arguments are those the VM passed to the native.
    let name = unsafe { string_arg(env, name) };
    run(
        "CodexSequence.SetLocationFlags",
        None,
        || vals![name, mask],
        || engine::set_location_flags(name.as_deref(), mask),
    )
}

extern "system" fn seq_clear_location_flags(
    env: Env,
    _c: jclass,
    name: jstring,
    mask: jint,
) -> jint {
    // SAFETY: the arguments are those the VM passed to the native.
    let name = unsafe { string_arg(env, name) };
    run(
        "CodexSequence.ClearLocationFlags",
        None,
        || vals![name, mask],
        || engine::clear_location_flags(name.as_deref(), mask),
    )
}

extern "system" fn seq_change_scene(env: Env, _c: jclass, loc: jstring, scene: jstring) {
    // SAFETY: the arguments are those the VM passed to the native.
    let (loc, scene) = unsafe { (string_arg(env, loc), string_arg(env, scene)) };
    run(
        "CodexSequence.ChangeScene",
        None,
        || vals![loc, scene],
        || engine::change_scene(loc.as_deref(), scene.as_deref()),
    )
}

// ---- §5 exits

extern "system" fn seq_is_exit_valid(env: Env, _c: jclass, name: jstring, exit: jint) -> jboolean {
    // SAFETY: the arguments are those the VM passed to the native.
    let name = unsafe { string_arg(env, name) };
    run(
        "CodexSequence.IsExitValid",
        None,
        || vals![name, exit],
        || engine::is_exit_valid(name.as_deref(), exit),
    )
}

extern "system" fn seq_is_exit_closed(env: Env, _c: jclass, name: jstring, exit: jint) -> jboolean {
    // SAFETY: the arguments are those the VM passed to the native.
    let name = unsafe { string_arg(env, name) };
    run(
        "CodexSequence.IsExitClosed",
        None,
        || vals![name, exit],
        || engine::is_exit_closed(name.as_deref(), exit),
    )
}

extern "system" fn seq_open_exit(env: Env, _c: jclass, name: jstring, exit: jint) {
    // SAFETY: the arguments are those the VM passed to the native.
    let name = unsafe { string_arg(env, name) };
    run(
        "CodexSequence.OpenExit",
        None,
        || vals![name, exit],
        || engine::open_exit(name.as_deref(), exit),
    )
}

extern "system" fn seq_close_exit(env: Env, _c: jclass, name: jstring, exit: jint) {
    // SAFETY: the arguments are those the VM passed to the native.
    let name = unsafe { string_arg(env, name) };
    run(
        "CodexSequence.CloseExit",
        None,
        || vals![name, exit],
        || engine::close_exit(name.as_deref(), exit),
    )
}

extern "system" fn seq_change_exit(
    env: Env,
    _c: jclass,
    name: jstring,
    exit: jint,
    dest: jstring,
    entry: jint,
) -> jboolean {
    // SAFETY: the arguments are those the VM passed to the native.
    let (name, dest) = unsafe { (string_arg(env, name), string_arg(env, dest)) };
    run(
        "CodexSequence.ChangeExit",
        None,
        || vals![name, exit, dest, entry],
        || engine::change_exit(name.as_deref(), exit, dest.as_deref(), entry),
    )
}

extern "system" fn seq_take_exit(_env: Env, _c: jclass, exit: jint, thing: jint) {
    run(
        "CodexSequence.TakeExit",
        None,
        || vals![exit, thing],
        || engine::take_exit(exit, thing),
    )
}

// ---- §6 location changes and game flow

extern "system" fn seq_jump(env: Env, _c: jclass, name: jstring, entry: jint) {
    // SAFETY: the arguments are those the VM passed to the native.
    let name = unsafe { string_arg(env, name) };
    run(
        "CodexSequence.Jump",
        None,
        || vals![name, entry],
        || engine::jump(name.as_deref(), entry),
    )
}

extern "system" fn seq_player_jump(env: Env, _c: jclass, name: jstring, entry: jint, thing: jint) {
    // SAFETY: the arguments are those the VM passed to the native.
    let name = unsafe { string_arg(env, name) };
    run(
        "CodexSequence.PlayerJump",
        None,
        || vals![name, entry, thing],
        || engine::player_jump(name.as_deref(), entry, thing),
    )
}

extern "system" fn seq_change_chronicle(env: Env, _c: jclass, name: jstring) {
    // SAFETY: the arguments are those the VM passed to the native.
    let name = unsafe { string_arg(env, name) };
    run(
        "CodexSequence.ChangeChronicle",
        None,
        || vals![name],
        || engine::change_chronicle(name.as_deref()),
    )
}

extern "system" fn seq_setup_advance(env: Env, _c: jclass, loc: jstring, scene: jstring, n: jint) {
    // SAFETY: the arguments are those the VM passed to the native.
    let (loc, scene) = unsafe { (string_arg(env, loc), string_arg(env, scene)) };
    run(
        "CodexSequence.SetupAdvance",
        None,
        || vals![loc, scene, n],
        || engine::setup_advance(loc.as_deref(), scene.as_deref(), n),
    )
}

extern "system" fn seq_advance(_env: Env, _c: jclass, thing: jint) {
    run(
        "CodexSequence.Advance",
        None,
        || vals![thing],
        || engine::advance(thing),
    )
}

extern "system" fn seq_end_game(_env: Env, _c: jclass) {
    run("CodexSequence.EndGame", None, Vec::new, engine::end_game)
}

extern "system" fn seq_save_game(_env: Env, _c: jclass) {
    run("CodexSequence.SaveGame", None, Vec::new, engine::save_game)
}

extern "system" fn seq_vault(_env: Env, _c: jclass, player: jint) {
    run(
        "CodexSequence.Vault",
        None,
        || vals![player],
        || engine::vault(player),
    )
}

extern "system" fn seq_get_portal_location(_env: Env, _c: jclass) -> jint {
    run(
        "CodexSequence.GetPortalLocation",
        None,
        Vec::new,
        engine::get_portal_location,
    )
}

extern "system" fn seq_set_portal_location(
    _env: Env,
    _c: jclass,
    loc: jint,
    entry: jint,
) -> jboolean {
    run(
        "CodexSequence.SetPortalLocation",
        None,
        || vals![loc, entry],
        || engine::set_portal_location(loc, entry),
    )
}

extern "system" fn seq_get_revive_location(_env: Env, _c: jclass) -> jint {
    run(
        "CodexSequence.GetReviveLocation",
        None,
        Vec::new,
        engine::get_revive_location,
    )
}

extern "system" fn seq_set_revive_location(
    _env: Env,
    _c: jclass,
    loc: jint,
    entry: jint,
) -> jboolean {
    run(
        "CodexSequence.SetReviveLocation",
        None,
        || vals![loc, entry],
        || engine::set_revive_location(loc, entry),
    )
}

extern "system" fn seq_create_teleporter(
    env: Env,
    _c: jclass,
    thing: jint,
    template1: jstring,
    template2: jstring,
    duration: jint,
    flags: jint,
) -> jboolean {
    // SAFETY: the arguments are those the VM passed to the native.
    let (t1, t2) = unsafe { (string_arg(env, template1), string_arg(env, template2)) };
    run(
        "CodexSequence.CreateTeleporter",
        None,
        || vals![thing, t1, t2, duration, flags],
        || engine::create_teleporter(thing, t1.as_deref(), t2.as_deref(), duration, flags),
    )
}

extern "system" fn seq_activate_teleporter(
    _env: Env,
    _c: jclass,
    teleport: jint,
    player: jint,
) -> jboolean {
    run(
        "CodexSequence.ActivateTeleporter",
        None,
        || vals![teleport, player],
        || engine::activate_teleporter(teleport, player),
    )
}

extern "system" fn seq_get_nss_index(_env: Env, _c: jclass) -> jint {
    run(
        "CodexSequence.GetNSSIndex",
        None,
        Vec::new,
        engine::get_nss_index,
    )
}

extern "system" fn seq_set_nss_index(_env: Env, _c: jclass, index: jint) {
    run(
        "CodexSequence.SetNSSIndex",
        None,
        || vals![index],
        || engine::set_nss_index(index),
    )
}

// ---- §7 script save stream

extern "system" fn seq_save_boolean(_env: Env, _c: jclass, value: jboolean) -> jboolean {
    run(
        "CodexSequence.SaveBoolean",
        None,
        || vals![value],
        || Ok(engine::save_boolean(value)),
    )
}

extern "system" fn seq_save_int(_env: Env, _c: jclass, value: jint) -> jboolean {
    run(
        "CodexSequence.SaveInt",
        None,
        || vals![value],
        || Ok(engine::save_int(value)),
    )
}

extern "system" fn seq_save_float(_env: Env, _c: jclass, value: jfloat) -> jboolean {
    run(
        "CodexSequence.SaveFloat",
        None,
        || vals![value],
        || Ok(engine::save_float(value)),
    )
}

extern "system" fn seq_save_string(env: Env, _c: jclass, value: jstring) -> jint {
    // SAFETY: the arguments are those the VM passed to the native.
    let value = unsafe { string_arg(env, value) };
    run(
        "CodexSequence.SaveString",
        None,
        || vals![value],
        || Ok(engine::save_string(value.as_deref())),
    )
}

extern "system" fn seq_restore_boolean(_env: Env, _c: jclass) -> jboolean {
    run("CodexSequence.RestoreBoolean", None, Vec::new, || {
        Ok(engine::restore_boolean())
    })
}

extern "system" fn seq_restore_int(_env: Env, _c: jclass) -> jint {
    run("CodexSequence.RestoreInt", None, Vec::new, || {
        Ok(engine::restore_int())
    })
}

extern "system" fn seq_restore_float(_env: Env, _c: jclass) -> jfloat {
    run("CodexSequence.RestoreFloat", None, Vec::new, || {
        Ok(engine::restore_float())
    })
}

extern "system" fn seq_restore_string(env: Env, _c: jclass) -> jstring {
    run("CodexSequence.RestoreString", None, Vec::new, || {
        Ok(new_string(env, &engine::restore_string()))
    })
}

// ---- CodexCamera

extern "system" fn cam_play_path(
    env: Env,
    _c: jclass,
    viewer: jint,
    instance: jint,
    path: jstring,
    speed: jfloat,
) -> jboolean {
    // SAFETY: the arguments are those the VM passed to the native.
    let path = unsafe { string_arg(env, path) };
    run(
        "CodexCamera.PlayPath",
        None,
        || vals![viewer, instance, path, speed],
        || engine::play_path(viewer, instance, path.as_deref(), speed),
    )
}

extern "system" fn cam_release(_env: Env, _c: jclass, viewer: jint) {
    run(
        "CodexCamera.Release",
        None,
        || vals![viewer],
        || engine::release(viewer),
    )
}

extern "system" fn cam_setup_cutscene(_env: Env, _c: jclass, viewer: jint, a: jint, b: jint) {
    run(
        "CodexCamera.SetupCutscene",
        None,
        || vals![viewer, a, b],
        || engine::setup_cutscene(viewer, a, b),
    )
}

extern "system" fn cam_setup_one_shot(_env: Env, _c: jclass, a: jint) {
    run(
        "CodexCamera.SetupOneShot",
        None,
        || vals![a],
        || engine::setup_one_shot(a),
    )
}

#[allow(clippy::too_many_arguments)]
extern "system" fn cam_set_shot(
    _env: Env,
    _c: jclass,
    viewer: jint,
    kind: jint,
    rise: jint,
    step: jint,
    mirror: jint,
    blend: jfloat,
) {
    run(
        "CodexCamera.SetShot",
        None,
        || vals![viewer, kind, rise, step, mirror, blend],
        || engine::set_shot(viewer, kind, rise, step, mirror, blend),
    )
}

extern "system" fn cam_shot_type(_env: Env, _c: jclass, value: jint) {
    run(
        "CodexCamera.ShotType",
        None,
        || vals![value],
        || engine::shot_type(value),
    )
}

extern "system" fn cam_shot_angle(_env: Env, _c: jclass, value: jint) {
    run(
        "CodexCamera.ShotAngle",
        None,
        || vals![value],
        || engine::shot_angle(value),
    )
}

extern "system" fn cam_add_fade(
    _env: Env,
    _c: jclass,
    viewer: jint,
    a: jfloat,
    b: jfloat,
    seconds: jfloat,
    back: jboolean,
) -> jint {
    run(
        "CodexCamera.AddFade",
        None,
        || vals![viewer, a, b, seconds, back],
        || engine::add_fade(viewer, a, b, seconds, back),
    )
}

#[allow(clippy::too_many_arguments)]
extern "system" fn cam_add_flash(
    _env: Env,
    _c: jclass,
    thing: jint,
    a: jfloat,
    b: jfloat,
    seconds: jfloat,
    colour: jint,
    back: jboolean,
) -> jint {
    run(
        "CodexCamera.AddFlash",
        None,
        || vals![thing, a, b, seconds, colour, back],
        || engine::add_flash(thing, a, b, seconds, colour, back),
    )
}

extern "system" fn cam_add_filter(
    _env: Env,
    _c: jclass,
    viewer: jint,
    seconds: jfloat,
    colour: jint,
) -> jint {
    run(
        "CodexCamera.AddFilter",
        None,
        || vals![viewer, seconds, colour],
        || engine::add_filter(viewer, seconds, colour),
    )
}

extern "system" fn cam_clear_all_effects(_env: Env, _c: jclass, viewer: jint) {
    run(
        "CodexCamera.ClearAllEffects",
        None,
        || vals![viewer],
        || engine::clear_all_effects(viewer),
    )
}

// ---- CodexWorld

macro_rules! world_getter {
    ($f:ident, $native:literal, $ret:ty, $engine:path) => {
        extern "system" fn $f(env: Env, this: jobject) -> $ret {
            // SAFETY: the arguments are those the VM passed to the native.
            let h = unsafe { receiver_guid(env, this) };
            run($native, Some(h), Vec::new, || $engine(h))
        }
    };
}

macro_rules! world_mask {
    ($f:ident, $native:literal, $engine:path) => {
        extern "system" fn $f(env: Env, this: jobject, mask: jint) -> jint {
            // SAFETY: the arguments are those the VM passed to the native.
            let h = unsafe { receiver_guid(env, this) };
            run($native, Some(h), || vals![mask], || $engine(h, mask))
        }
    };
}

world_getter!(
    world_get_flags,
    "CodexWorld.GetFlags",
    jint,
    engine::world_get_flags
);
world_mask!(
    world_set_flags,
    "CodexWorld.SetFlags",
    engine::world_set_flags
);
world_mask!(
    world_clear_flags,
    "CodexWorld.ClearFlags",
    engine::world_clear_flags
);
world_getter!(
    world_get_num_sectors,
    "CodexWorld.GetNumSectors",
    jint,
    engine::world_get_num_sectors
);
world_mask!(
    world_get_sector,
    "CodexWorld.GetSector",
    engine::world_get_sector
);
world_getter!(
    world_get_num_materials,
    "CodexWorld.GetNumMaterials",
    jint,
    engine::world_get_num_materials
);
world_getter!(
    world_get_first_thing,
    "CodexWorld.GetFirstThing",
    jint,
    engine::world_get_first_thing
);
world_getter!(
    world_get_last_emitter_render_count,
    "CodexWorld.GetLastEmitterRenderCount",
    jint,
    engine::world_get_last_emitter_render_count
);

extern "system" fn world_get_name(env: Env, this: jobject) -> jstring {
    // SAFETY: the arguments are those the VM passed to the native.
    let h = unsafe { receiver_guid(env, this) };
    run("CodexWorld.GetName", Some(h), Vec::new, || {
        engine::world_get_name(h).map(|s| new_string(env, s.as_bytes()))
    })
}

extern "system" fn world_create_thing(
    env: Env,
    this: jobject,
    template: jstring,
    pos: jfloatArray,
    angles: jfloatArray,
) -> jint {
    // SAFETY: the arguments are those the VM passed to the native.
    let (h, template, pos, angles) = unsafe {
        (
            receiver_guid(env, this),
            string_arg(env, template),
            vec3_arg(env, pos),
            vec3_arg(env, angles),
        )
    };
    run(
        "CodexWorld.CreateThing",
        Some(h),
        || vals![template, pos, angles],
        || engine::world_create_thing(h, template.as_deref(), pos, angles),
    )
}

extern "system" fn world_create_treasure(
    env: Env,
    this: jobject,
    class: jint,
    pos: jfloatArray,
    angles: jfloatArray,
    force: jboolean,
) -> jint {
    // SAFETY: the arguments are those the VM passed to the native.
    let (h, pos, angles) = unsafe {
        (
            receiver_guid(env, this),
            vec3_arg(env, pos),
            vec3_arg(env, angles),
        )
    };
    run(
        "CodexWorld.CreateTreasure",
        Some(h),
        || vals![class, pos, angles, force],
        || engine::world_create_treasure(h, class, pos, angles, force),
    )
}

// ---- CodexSector

world_getter!(
    sector_get_flags,
    "CodexSector.GetFlags",
    jint,
    engine::sector_get_flags
);
world_mask!(
    sector_set_flags,
    "CodexSector.SetFlags",
    engine::sector_set_flags
);
world_mask!(
    sector_clear_flags,
    "CodexSector.ClearFlags",
    engine::sector_clear_flags
);
world_getter!(
    sector_get_num_vertices,
    "CodexSector.GetNumVertices",
    jint,
    engine::sector_get_num_vertices
);
world_getter!(
    sector_get_num_surfaces,
    "CodexSector.GetNumSurfaces",
    jint,
    engine::sector_get_num_surfaces
);
world_getter!(
    sector_get_num_portals,
    "CodexSector.GetNumPortals",
    jint,
    engine::sector_get_num_portals
);
world_getter!(
    sector_get_num_regions,
    "CodexSector.GetNumRegions",
    jint,
    engine::sector_get_num_regions
);
world_getter!(
    sector_get_first_thing,
    "CodexSector.GetFirstThing",
    jint,
    engine::sector_get_first_thing
);
world_getter!(
    sector_enable_portals,
    "CodexSector.EnablePortals",
    jboolean,
    engine::sector_enable_portals
);
world_getter!(
    sector_disable_portals,
    "CodexSector.DisablePortals",
    jboolean,
    engine::sector_disable_portals
);

extern "system" fn sector_find_at_pos(env: Env, _c: jclass, pos: jfloatArray, hint: jint) -> jint {
    // SAFETY: the arguments are those the VM passed to the native.
    let pos = unsafe { vec3_arg(env, pos) };
    run(
        "CodexSector.FindAtPos",
        None,
        || vals![pos, hint],
        || engine::sector_find_at_pos(pos, hint),
    )
}

// ---- CodexRegion

world_getter!(
    region_get_flags,
    "CodexRegion.GetRegionFlags",
    jint,
    engine::region_get_flags
);
world_mask!(
    region_set_flags,
    "CodexRegion.SetRegionFlags",
    engine::region_set_flags
);
world_mask!(
    region_clear_flags,
    "CodexRegion.ClearRegionFlags",
    engine::region_clear_flags
);

// ---------------------------------------------------------------------------------------------------------------------
// Binding table.

/// (class, name, descriptor, static, function) of every native of this group.
fn table() -> [(&'static str, &'static str, &'static str, bool, *mut c_void); SEQ_NATIVE_COUNT] {
    const S: &str = "CodexSequence";
    const C: &str = "CodexCamera";
    const W: &str = "CodexWorld";
    const X: &str = "CodexSector";
    const R: &str = "CodexRegion";
    [
        (
            S,
            "GetChronicleFlag",
            "(I)Z",
            true,
            seq_get_chronicle_flag as *mut c_void,
        ),
        (
            S,
            "SetChronicleFlag",
            "(I)Z",
            true,
            seq_set_chronicle_flag as *mut c_void,
        ),
        (
            S,
            "ClearChronicleFlag",
            "(I)Z",
            true,
            seq_clear_chronicle_flag as *mut c_void,
        ),
        (
            S,
            "ToggleChronicleFlag",
            "(I)Z",
            true,
            seq_toggle_chronicle_flag as *mut c_void,
        ),
        (
            S,
            "ClearAllChronicleFlags",
            "()V",
            true,
            seq_clear_all_chronicle_flags as *mut c_void,
        ),
        (
            S,
            "GetChronicleInfoFlags",
            "()I",
            true,
            seq_get_chronicle_info_flags as *mut c_void,
        ),
        (
            S,
            "GetNumLocations",
            "()I",
            true,
            seq_get_num_locations as *mut c_void,
        ),
        (
            S,
            "GetCurrentLocation",
            "()I",
            true,
            seq_get_current_location as *mut c_void,
        ),
        (
            S,
            "GetLocationName",
            "(I)Ljava/lang/String;",
            true,
            seq_get_location_name as *mut c_void,
        ),
        (
            S,
            "GetLocationFlags",
            "(Ljava/lang/String;)I",
            true,
            seq_get_location_flags as *mut c_void,
        ),
        (
            S,
            "SetLocationFlags",
            "(Ljava/lang/String;I)I",
            true,
            seq_set_location_flags as *mut c_void,
        ),
        (
            S,
            "ClearLocationFlags",
            "(Ljava/lang/String;I)I",
            true,
            seq_clear_location_flags as *mut c_void,
        ),
        (
            S,
            "ChangeScene",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            true,
            seq_change_scene as *mut c_void,
        ),
        (
            S,
            "IsExitValid",
            "(Ljava/lang/String;I)Z",
            true,
            seq_is_exit_valid as *mut c_void,
        ),
        (
            S,
            "IsExitClosed",
            "(Ljava/lang/String;I)Z",
            true,
            seq_is_exit_closed as *mut c_void,
        ),
        (
            S,
            "OpenExit",
            "(Ljava/lang/String;I)V",
            true,
            seq_open_exit as *mut c_void,
        ),
        (
            S,
            "CloseExit",
            "(Ljava/lang/String;I)V",
            true,
            seq_close_exit as *mut c_void,
        ),
        (
            S,
            "ChangeExit",
            "(Ljava/lang/String;ILjava/lang/String;I)Z",
            true,
            seq_change_exit as *mut c_void,
        ),
        (S, "TakeExit", "(II)V", true, seq_take_exit as *mut c_void),
        (
            S,
            "Jump",
            "(Ljava/lang/String;I)V",
            true,
            seq_jump as *mut c_void,
        ),
        (
            S,
            "PlayerJump",
            "(Ljava/lang/String;II)V",
            true,
            seq_player_jump as *mut c_void,
        ),
        (
            S,
            "ChangeChronicle",
            "(Ljava/lang/String;)V",
            true,
            seq_change_chronicle as *mut c_void,
        ),
        (
            S,
            "SetupAdvance",
            "(Ljava/lang/String;Ljava/lang/String;I)V",
            true,
            seq_setup_advance as *mut c_void,
        ),
        (S, "Advance", "(I)V", true, seq_advance as *mut c_void),
        (S, "EndGame", "()V", true, seq_end_game as *mut c_void),
        (S, "SaveGame", "()V", true, seq_save_game as *mut c_void),
        (S, "Vault", "(I)V", true, seq_vault as *mut c_void),
        (
            S,
            "GetPortalLocation",
            "()I",
            true,
            seq_get_portal_location as *mut c_void,
        ),
        (
            S,
            "SetPortalLocation",
            "(II)Z",
            true,
            seq_set_portal_location as *mut c_void,
        ),
        (
            S,
            "GetReviveLocation",
            "()I",
            true,
            seq_get_revive_location as *mut c_void,
        ),
        (
            S,
            "SetReviveLocation",
            "(II)Z",
            true,
            seq_set_revive_location as *mut c_void,
        ),
        (
            S,
            "CreateTeleporter",
            "(ILjava/lang/String;Ljava/lang/String;II)Z",
            true,
            seq_create_teleporter as *mut c_void,
        ),
        (
            S,
            "ActivateTeleporter",
            "(II)Z",
            true,
            seq_activate_teleporter as *mut c_void,
        ),
        (
            S,
            "GetNSSIndex",
            "()I",
            true,
            seq_get_nss_index as *mut c_void,
        ),
        (
            S,
            "SetNSSIndex",
            "(I)V",
            true,
            seq_set_nss_index as *mut c_void,
        ),
        (
            S,
            "SaveBoolean",
            "(Z)Z",
            true,
            seq_save_boolean as *mut c_void,
        ),
        (
            S,
            "RestoreBoolean",
            "()Z",
            true,
            seq_restore_boolean as *mut c_void,
        ),
        (S, "SaveInt", "(I)Z", true, seq_save_int as *mut c_void),
        (S, "RestoreInt", "()I", true, seq_restore_int as *mut c_void),
        (S, "SaveFloat", "(F)Z", true, seq_save_float as *mut c_void),
        (
            S,
            "RestoreFloat",
            "()F",
            true,
            seq_restore_float as *mut c_void,
        ),
        (
            S,
            "SaveString",
            "(Ljava/lang/String;)I",
            true,
            seq_save_string as *mut c_void,
        ),
        (
            S,
            "RestoreString",
            "()Ljava/lang/String;",
            true,
            seq_restore_string as *mut c_void,
        ),
        (
            C,
            "PlayPath",
            "(IILjava/lang/String;F)Z",
            true,
            cam_play_path as *mut c_void,
        ),
        (C, "Release", "(I)V", true, cam_release as *mut c_void),
        (
            C,
            "SetupCutscene",
            "(III)V",
            true,
            cam_setup_cutscene as *mut c_void,
        ),
        (
            C,
            "SetupOneShot",
            "(I)V",
            true,
            cam_setup_one_shot as *mut c_void,
        ),
        (C, "SetShot", "(IIIIIF)V", true, cam_set_shot as *mut c_void),
        (C, "ShotType", "(I)V", true, cam_shot_type as *mut c_void),
        (C, "ShotAngle", "(I)V", true, cam_shot_angle as *mut c_void),
        (C, "AddFade", "(IFFFZ)I", true, cam_add_fade as *mut c_void),
        (
            C,
            "AddFlash",
            "(IFFFIZ)I",
            true,
            cam_add_flash as *mut c_void,
        ),
        (
            C,
            "AddFilter",
            "(IFI)I",
            true,
            cam_add_filter as *mut c_void,
        ),
        (
            C,
            "ClearAllEffects",
            "(I)V",
            true,
            cam_clear_all_effects as *mut c_void,
        ),
        (
            W,
            "GetName",
            "()Ljava/lang/String;",
            false,
            world_get_name as *mut c_void,
        ),
        (W, "GetFlags", "()I", false, world_get_flags as *mut c_void),
        (W, "SetFlags", "(I)I", false, world_set_flags as *mut c_void),
        (
            W,
            "ClearFlags",
            "(I)I",
            false,
            world_clear_flags as *mut c_void,
        ),
        (
            W,
            "GetNumSectors",
            "()I",
            false,
            world_get_num_sectors as *mut c_void,
        ),
        (
            W,
            "GetSector",
            "(I)I",
            false,
            world_get_sector as *mut c_void,
        ),
        (
            W,
            "GetNumMaterials",
            "()I",
            false,
            world_get_num_materials as *mut c_void,
        ),
        (
            W,
            "GetFirstThing",
            "()I",
            false,
            world_get_first_thing as *mut c_void,
        ),
        (
            W,
            "GetLastEmitterRenderCount",
            "()I",
            false,
            world_get_last_emitter_render_count as *mut c_void,
        ),
        (
            W,
            "CreateThing",
            "(Ljava/lang/String;[F[F)I",
            false,
            world_create_thing as *mut c_void,
        ),
        (
            W,
            "CreateTreasure",
            "(I[F[FZ)I",
            false,
            world_create_treasure as *mut c_void,
        ),
        (X, "GetFlags", "()I", false, sector_get_flags as *mut c_void),
        (
            X,
            "SetFlags",
            "(I)I",
            false,
            sector_set_flags as *mut c_void,
        ),
        (
            X,
            "ClearFlags",
            "(I)I",
            false,
            sector_clear_flags as *mut c_void,
        ),
        (
            X,
            "GetNumVertices",
            "()I",
            false,
            sector_get_num_vertices as *mut c_void,
        ),
        (
            X,
            "GetNumSurfaces",
            "()I",
            false,
            sector_get_num_surfaces as *mut c_void,
        ),
        (
            X,
            "GetNumPortals",
            "()I",
            false,
            sector_get_num_portals as *mut c_void,
        ),
        (
            X,
            "GetNumRegions",
            "()I",
            false,
            sector_get_num_regions as *mut c_void,
        ),
        (
            X,
            "GetFirstThing",
            "()I",
            false,
            sector_get_first_thing as *mut c_void,
        ),
        (
            X,
            "EnablePortals",
            "()Z",
            false,
            sector_enable_portals as *mut c_void,
        ),
        (
            X,
            "DisablePortals",
            "()Z",
            false,
            sector_disable_portals as *mut c_void,
        ),
        (
            X,
            "FindAtPos",
            "([FI)I",
            true,
            sector_find_at_pos as *mut c_void,
        ),
        (
            R,
            "GetRegionFlags",
            "()I",
            false,
            region_get_flags as *mut c_void,
        ),
        (
            R,
            "SetRegionFlags",
            "(I)I",
            false,
            region_set_flags as *mut c_void,
        ),
        (
            R,
            "ClearRegionFlags",
            "(I)I",
            false,
            region_clear_flags as *mut c_void,
        ),
    ]
}

/// This group's implementation of a declared native, matched by class, name, descriptor and static-ness (jvm_host
/// §8.2 rule 4); `None` for any other native. Used with [`crate::host::placeholder::bind`] next to the host's own
/// natives.
pub fn seq_native(decl: &NativeDecl) -> Option<*mut c_void> {
    table()
        .into_iter()
        .find(|(class, name, descriptor, is_static, _)| {
            *class == decl.class
                && *name == decl.method
                && *descriptor == decl.descriptor
                && *is_static == decl.is_static
        })
        .map(|(.., f)| f)
}

/// (class, name, descriptor) of every native of this group.
pub fn seq_natives() -> Vec<(&'static str, &'static str, &'static str)> {
    table().iter().map(|&(c, n, d, ..)| (c, n, d)).collect()
}
