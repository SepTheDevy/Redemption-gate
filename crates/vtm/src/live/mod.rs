//! The live game state the script natives act on (m5-int): the running location, its things as script guids, and
//! the game systems' state that only scripts reach. One [`Live`] value is shared between the game modules
//! ([`crate::game::WorldGame`]) and the natives' service ports ([`Handle`] implements every service trait of
//! `vtm_game::services`).
//!
//! Borrow discipline: the state is in a `RefCell`. The engine never holds a borrow while it calls into Java (the host's
//! deliveries, constructors, the scenario's `codex_call`), and every service method releases its borrow before it
//! raises an event that runs scripts (contract §6.5), so natives re-entered from those scripts can borrow again.

pub mod actor;
pub mod ai;
pub mod clicks;
pub mod codex;
pub mod combat;
pub mod console;
pub mod conv;
pub mod items;
pub mod misc;
pub mod netrpg;
pub mod networlds;
pub mod party;

pub mod rpg;
pub mod save;
pub mod seq;
pub mod story;
pub mod storyteller;
pub mod teleport;
pub mod thing;
pub mod worn;

use std::cell::{RefCell, RefMut};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use vtm_game::anim::clip::ClipLibrary;
use vtm_game::world::Install;
use vtm_script::bridge::{Guid, ScriptWorld};
use vtm_script::events::{Event, ScriptHost};
use vtm_trace::dump::Event as DumpEvent;

use crate::game::{InstallClips, Running};

/// The `CodexSound` start flag that makes a sound started on an actor its spoken line (`natives misc` §4.2 rule 7,
/// `natives actor` rev 13 §4.3).
pub const SPOKEN_LINE_FLAG: i32 = 0x100;

/// What a script asked of the UI (carried out by the menu runtime in the same frame).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiCommand {
    /// Open (`true`) or close a pane by layout file.
    Pane { file: String, open: bool },
    /// The advancement screen's close of an open small description pane: carried out unless
    /// the pane was open before the screen opened.
    ScreenDescClose,
    /// Opens a pane at the end of the frame, after the UI update (`menus` §2.4 rev 10: the advancement screen of
    /// `CodexSequence.Advance`); its `open` event carries the frame's tick.
    PaneAtFrameEnd { file: String },
    /// A conversation screen operation.
    Conv(conv::ConvOp),
    /// `CodexSequence.SaveGame`: the save dialog opens.
    SaveDialog,
    /// An end-game notice: the notice text, then the hint line.
    EndNotice { text: Vec<u8>, hint: Vec<u8> },
    /// Shows (`true`) or hides the mouse cursor.
    Cursor(bool),
    /// The reading screen: every open pane closes, then `ReadTextBox.nui` opens with the
    /// text's title and paragraphs, each in its own colour.
    Reading {
        title: Vec<u8>,
        paragraphs: Vec<(Vec<u8>, [u8; 3])>,
    },
    /// The vault screen of `CodexSequence.Vault`: the reset set closes, the vault pane
    /// (its `md` picture set with the modern-day bit) and the inventory pane open, filled for the controlled
    /// character.
    Vault { modern_day: bool },
    /// The subtitle strip of a script voice line: the text, shown for
    /// `ms` milliseconds of game time from the current frame, replacing what the strip showed.
    VoiceSubtitle { text: Vec<u8>, ms: u64 },
    /// The console's `revive` for a party player: the standing end notice is
    /// removed, only that screen message.
    RemoveEndNotice,
    /// Every screen message is removed.
    ClearMessages,
    /// The console's `sky`, `lightblobs` and `vertexlight`: value `value` of the
    /// `detailFlags` of the render settings in force is set (`true`) or cleared; the settings in force are written
    /// back at process exit and replaced by the display options' OK.
    DetailFlag { value: u32, set: bool },
    /// A location's scene begins (its `beginscene` scripts follow): the commands queued before this mark come from the
    /// end of the old scene and are carried out before the scene begin's pane steps (`menus` rev 16 §2.6 "The
    /// old scene's end comes first"); those after it are the new scene's.
    SceneBegins,
}

/// The link between the script services and the menu runtime: commands for the UI and the panes it has open.
#[derive(Default)]
pub struct UiLinkState {
    pub commands: Vec<UiCommand>,
    /// Lower-case stems of the open panes, as the UI last reported them.
    pub open: Vec<String>,
    /// The conversation system (answer picks are made by the UI at the press, `conversation` §5.3).
    pub conv: Option<Rc<vtm_game::rpg::conversation::ConversationSystem>>,
    /// The game time of the current frame (ms).
    pub game_ms: i64,
    /// The offered answer list is complete and waits for a pick.
    pub list_complete: bool,
    /// A camera path plays (SPACE requests no button sound then, conversation §7.1).
    pub path_playing: bool,
    /// The halves of the screen the shown panes cover, as the UI last reported them (`world` §2: the
    /// world view's viewport).
    pub covered: Vec<crate::scene3d::Half>,
    /// The camera is in follow mode (SPACE in a conversation then requests a second button sound, §7.1).
    pub follow_camera: bool,
    /// A shown pane holds the cursor, as the UI last reported it (the screen-edge strip test then uses the cursor of
    /// the frame before, camera §6.10).
    pub cursor_pane: bool,
    /// The UI's cursor on the virtual 640 × 480 screen, as the UI last reported it.
    pub cursor: (f32, f32),
    /// The control option `MousePitch` is off.
    pub mouse_pitch_off: bool,
    /// The trade screen a script opened: the owner to tell when it closes (`None`: no feedback), and whether the
    /// UI has shown it.
    pub shop: Option<(Option<vtm_script::bridge::InstanceId>, bool)>,
    /// The script host (callbacks raised by the UI).
    pub host: Option<Rc<ScriptHost>>,
    /// The live state (the UI takes the conversation's records after its update).
    pub live: Option<Handle>,
    /// Natives calls made from the UI side (a pick's callbacks) need the game's flush: set when the UI ran one.
    pub dirty: bool,
    /// The item system refused a click: the negative cursor flashes.
    pub negative: bool,
    /// The status bar's discipline slots are redrawn in this frame (`hud` §4.1 "Refresh": a selection, a change
    /// of the discipline pane's disciplines).
    pub hud_slots_dirty: bool,
    /// A refresh of the stance radios: a stance key or the regroup key.
    pub radios_refresh: bool,
    /// The party system changed a player's values for the panes (a purchase, a reset, an award).
    pub panes_changed: bool,
    /// The gameplay option `BackpackAutoLoad` is off.
    pub backpack_autoload_off: bool,
    /// The gameplay option `ForceSubtitles` is on: voiced conversation lines and
    /// answers and `CodexSound.PlayVoice` lines
    /// also show their subtitle. The value read from `masquerade.ini` at start-up, replaced when the Gameplay page's
    /// options are applied ([`crate::menus::EngineUiHost`]).
    pub force_subtitles: bool,
    pub improved_movement: bool,
    /// The player's key bindings, replaced when the key bindings page's OK applies new ones.
    pub bindings: vtm_formats::config::Bindings,
    /// The players the character pane is filled for since the UI last looked, in order (`party` rev 10 §6.3
    /// "When the pane is filled"; the UI applies them, open or closed).
    pub char_fills: Vec<Guid>,
    /// A joined client's session and the running game (`crate::netplay`; idle in single player).
    pub net: crate::netplay::NetLink,
}

pub type UiLink = Rc<RefCell<UiLinkState>>;

/// The state the natives and the game modules share.
#[derive(Default)]
pub struct State {
    pub install: Option<Install>,
    pub clips: Option<ClipLibrary<InstallClips>>,
    pub running: Option<Running>,
    /// The tick of the current frame or tick point.
    pub t: u64,
    /// The game time of the current frame or tick point (ms).
    pub game_ms: i64,
    /// Script events raised during the frame, delivered at its script step (contract §7.1).
    pub queued: Vec<Event>,
    /// Stream events (sound, dialogue, ui) made by natives, written with the frame's tick.
    pub streams: Vec<DumpEvent>,
    /// The next guid base of a location start (guids are never reused, contract §11.2).
    pub next_guid: i32,
    /// Run-time things created per template (spawn key ordinals, `neutral dump` §5.3).
    pub spawned: HashMap<String, u32>,
    /// Thing ids and spawn ordinals given out before their things are made (`load` §4.6 "New game": the starting
    /// character's items and blade trail), by lower-case template, oldest first: the next thing of that template
    /// takes them.
    pub reserved: HashMap<String, std::collections::VecDeque<(i32, u32)>>,
    /// The dump producer's watch for things made outside the things it watches.
    pub watch: BirthWatch,
    /// Script-only state of the game systems.
    pub sys: Systems,
    /// The engine's random generator (shared with movement and animation).
    pub rand: Option<crate::game::SharedRand>,
    /// The running chronicle of a menu-mode start (`None` in a developer start).
    pub chron: Option<crate::game::Chron>,
    /// The camera's fade level as the last live world left it (`camera` rev 10 §9.1: a location start, a
    /// world-file arrival and a chronicle change keep it; each world has a camera of its own here), taken over by the
    /// camera of the location that begins next; `None` after a new game (level "none").
    pub kept_fade: Option<f32>,
    /// The world camera's full-detail mark: set when the camera enters
    /// shot mode, cleared only by the end of a shot made in shot mode or during a path. The world camera lives for the
    /// whole program, so nothing else clears it (no location change, load, new game or return to the main menu); each
    /// world has a camera object of its own here, so the mark is kept here. While set, every model the world camera
    /// draws is at full detail.
    pub full_detail_mark: bool,
    /// The voice tables loaded by chronicle manifests (never unloaded, `manifest` §4).
    pub voices: vtm_formats::voice::VoiceTables,
    /// The storyteller's scene list and quick list of the run.
    pub storyteller: storyteller::RunLists,
}

/// Game-system state that only the natives reach (filled by the service modules).
#[derive(Default)]
pub struct Systems {
    pub seq: seq::SeqState,
    pub codex: codex::CodexState,
    /// The reading screen, the episode texts and the script videos (`story`).
    pub story: story::StoryState,
    pub actor: actor::ActorState,
    pub misc: misc::MiscState,
    pub thing: thing::ThingState,
    /// The player's world input.
    pub input: clicks::InputState,
    /// The voices' lip tracks and the running lip synchronisations.
    pub lips: conv::LipState,
}

impl Systems {
    /// A save-game load leaves the running game: every thing of it goes, and the load builds its things anew from
    /// their templates and records (`save` §4.1: "the thing is built from this template and then given the
    /// saved values"; `saveload` §4.2). A record keeps its thing id, so a restored thing has the id of a thing of
    /// the run before the load (the same enemy of an earlier save, alive again); the state these systems keep by thing
    /// id is therefore dropped first, so that nothing of the run before the load (an alpha, a death fade, a shell, a
    /// scale, model parts, render flags, a description, a light, stats, a shape change, names, prop and region words,
    /// lip synchronisations) is applied to a restored thing, nor kept for a thing that is gone. What a record holds is
    /// put back by the load; everything else starts as at the thing's creation (`natives thing` §9.1 "Initial
    /// alpha 1"), as in a load made at the program's start.
    pub fn forget_things(&mut self) {
        self.thing.ext.clear();
        self.actor.ext.clear();
        self.actor.shapes.clear();
        self.actor.effects.clear();
        self.misc.names.clear();
        self.misc.group_levels.clear();
        self.misc.xp.clear();
        self.misc.prop_flags.clear();
        self.seq.region_flags.clear();
        self.codex.shops.clear();
        self.lips.active.clear();
        self.lips.samples.clear();
    }
}

/// The dump producer's watch for the `born` of run-time things. The
/// producer keys a thing, and gives it its `born`, when it first finds it among the things it watches (the current
/// location, the party, their inventories). A thing made there is found at the end of the tick that made it, which is
/// its creation tick (the engine sets that at creation). A thing made outside them (the new game's blade trail, made
/// for a character in no location, `load` rev 10 §4.6) is entered here with the first tick at which it is among
/// them (the location's first tick point, as §5.3 allows) and found by the first look from then on: the end of a tick
/// that gave out a thing id (rule 1), a checkpoint (rule 2), or an event that names it (rule 3, after rule 2's look).
#[derive(Default)]
pub struct BirthWatch {
    /// Things not found yet, each with the first tick at which it is among the watched things.
    unseen: Vec<(Guid, u64)>,
    /// The next thing id at the last end-of-tick look.
    guid_mark: i32,
}

impl BirthWatch {
    /// Enters thing `g`, made outside the watched things, which joins them at tick `joins`.
    pub fn add(&mut self, g: Guid, joins: u64) {
        self.unseen.push((g, joins));
    }

    /// A look at tick `t`: the things found, each with `born` = `t`.
    pub fn look(&mut self, t: u64) -> Vec<(Guid, u64)> {
        let (found, wait): (Vec<_>, Vec<_>) = std::mem::take(&mut self.unseen)
            .into_iter()
            .partition(|&(_, joins)| joins <= t);
        self.unseen = wait;
        found.into_iter().map(|(g, _)| (g, t)).collect()
    }

    /// The end of tick `t`, the next thing id being `next`: a tick that gave out a thing id ends with a look.
    pub fn tick_end(&mut self, t: u64, next: i32) -> Vec<(Guid, u64)> {
        let given = next != self.guid_mark;
        self.guid_mark = next;
        if given { self.look(t) } else { Vec::new() }
    }

    /// An event of tick `t` names thing `g`: when `g` is unseen and among the watched things, the look is made.
    pub fn named(&mut self, g: Guid, t: u64) -> Vec<(Guid, u64)> {
        if self.unseen.iter().any(|&(u, joins)| u == g && joins <= t) {
            self.look(t)
        } else {
            Vec::new()
        }
    }
}

/// The shared live state.
pub struct Live {
    pub st: RefCell<State>,
    /// The sound system (script sounds).
    pub sound: RefCell<Option<crate::sound::SharedSound>>,
    /// The string tables of the install (`game.nls` and the others the UI reads).
    pub strings: RefCell<Option<vtm_formats::strings::StringTables>>,
    pub host: RefCell<Option<Rc<ScriptHost>>>,
    pub conv: RefCell<Option<Rc<vtm_game::rpg::conversation::ConversationSystem>>>,
    pub ui: UiLink,
    /// The gameplay systems (m6-int-scn), made when the install is opened.
    pub rpg: RefCell<Option<Rc<rpg::Rpg>>>,
    /// The run's save tree: in memory, or the game folder's `SaveGames` (`vtm play`).
    pub saves: RefCell<save::SaveTree>,
    /// The dump keys of the things of this run's saves.
    pub save_keys: RefCell<save::SavedKeys>,
    /// The key and `born` the producer gave each run-time thing of the run, by thing id (`neutral dump` rev 32
    /// §5.3, Q562): kept for the whole run; a later run-time thing of the same id and template takes them.
    pub run_keys: RefCell<save::SavedKeys>,
    /// The developer console of the run.
    pub console: RefCell<vtm_game::ui::console::Console>,
    /// The console's settings in force.
    pub console_settings: RefCell<console::Settings>,
    todo_seen: RefCell<BTreeSet<&'static str>>,
    /// The running location is a network game's, this program its client: set when the client
    /// builds the location the host names, cleared when the location is left (`crate::game`'s network client).
    pub net_client: std::cell::Cell<bool>,
    /// The running chronicle is a network game this program hosts (`crate::game`'s network host): set at the host's
    /// first entry, cleared when the game's location is left for good.
    pub net_host: std::cell::Cell<bool>,
    /// A network game's host makes a thing its clients learn of otherwise (a client's player at its placement): its
    /// effect starts and ends are not sent.
    pub net_quiet: std::cell::Cell<bool>,
    /// A network game's chronicle load (at the hosting, a join or Load Saved) logs its chronicle, manifest and list
    /// reads as file opens.
    pub net_chronicle_opens: std::cell::Cell<bool>,
    /// A network game's host makes a client's player: the sounds of its foley sets are read
    /// later, after the session has sent the entry's answer ([`Handle::net_late_foley`]).
    pub net_defer_foley: std::cell::Cell<bool>,
    /// The things whose foley sounds wait for that.
    pub net_deferred_foley: std::cell::RefCell<Vec<Guid>>,
    /// A network game's client carries out a message of the host (its requests are not sent again).
    pub net_from_host: std::cell::Cell<bool>,
    /// A network game's host: the other live locations and what their worlds keep while another runs
    /// ([`networlds`]).
    pub net_worlds: RefCell<networlds::NetWorlds>,
}

/// A handle on the live state: the value every service trait is implemented for.
#[derive(Clone)]
pub struct Handle(pub Rc<Live>);

impl Live {
    pub fn new(ui: UiLink) -> Rc<Live> {
        Rc::new(Live {
            st: RefCell::new(State {
                // O: the player of every level-mode golden is guid 2 (the `viewer` arguments written as integers,
                // e.g. `CodexCamera.AddFade`), the scene things follow it.
                next_guid: 1,
                ..State::default()
            }),
            host: RefCell::new(None),
            conv: RefCell::new(None),
            sound: RefCell::new(None),
            strings: RefCell::new(None),
            ui,
            rpg: RefCell::new(None),
            saves: RefCell::new(save::new_store()),
            save_keys: RefCell::new(save::SavedKeys::new()),
            run_keys: RefCell::new(save::SavedKeys::new()),
            console: RefCell::new(vtm_game::ui::console::Console::new()),
            console_settings: RefCell::new(console::Settings::default()),
            todo_seen: RefCell::new(BTreeSet::new()),
            net_client: std::cell::Cell::new(false),
            net_host: std::cell::Cell::new(false),
            net_quiet: std::cell::Cell::new(false),
            net_chronicle_opens: std::cell::Cell::new(false),
            net_defer_foley: std::cell::Cell::new(false),
            net_deferred_foley: std::cell::RefCell::new(Vec::new()),
            net_from_host: std::cell::Cell::new(false),
            net_worlds: RefCell::new(networlds::NetWorlds::default()),
        })
    }
}

impl Handle {
    /// Gives the things the dump producer finds at tick `t` their `born`.
    fn found(&self, found: Vec<(Guid, u64)>) {
        if found.is_empty() {
            return;
        }
        let mut st = self.st();
        if let Some(run) = st.running.as_mut() {
            for (g, t) in found {
                if let Some(ti) = run.index_of(g) {
                    run.world.things[ti].born = Some(t);
                }
            }
        }
    }

    /// The producer's look at a checkpoint of tick `t`.
    pub fn look(&self, t: u64) {
        let found = self.st().watch.look(t);
        self.found(found);
    }

    /// The end of tick `t` for the dump producer.
    pub fn look_at_tick_end(&self, t: u64) {
        let found = {
            let mut st = self.st();
            let next = st.next_guid;
            st.watch.tick_end(t, next)
        };
        self.found(found);
    }

    /// A record or stream event names thing `g` at tick `t`.
    pub fn look_named(&self, g: Guid, t: u64) {
        let found = self.st().watch.named(g, t);
        self.found(found);
    }

    /// A service that is not implemented yet: logged once, the caller gives the zero value.
    pub fn todo(&self, what: &'static str) {
        if self.0.todo_seen.borrow_mut().insert(what) {
            log::warn!("script service {what}: not implemented in this build (zero result)");
        }
    }

    /// The scene file of the location whose world is live (as the chronicle, the developer start or the save names
    /// it), `None` without a chronicle or a live location.
    pub fn live_location_scene(&self) -> Option<Vec<u8>> {
        let st = self.0.st.borrow();
        // `load` rev 16 §10: a world without a location scene (its file does not exist) has no caption.
        if st
            .running
            .as_ref()
            .is_some_and(|r| r.world.scenes[1].is_none())
        {
            return None;
        }
        let c = st.chron.as_ref()?;
        let loc = c.live_loc?;
        Some(c.locs.get(loc)?.scene.clone())
    }

    /// The text of a string-table key, if the tables have it.
    pub fn string_table(&self, key: &[u8]) -> Option<Vec<u8>> {
        let s = self.0.strings.borrow();
        s.as_ref()?.get(key).map(<[u8]>::to_vec)
    }

    /// Whether a sound effect of this name exists.
    pub fn sound_exists(&self, name: &str) -> bool {
        let snd = self.0.sound.borrow();
        snd.as_ref().is_some_and(|s| s.borrow_mut().has_sound(name))
    }

    /// Starts a script sound; its voice tag (the stream instance), 0 when nothing starts.
    /// Rule 7: a start on an actor with [`SPOKEN_LINE_FLAG`] is its spoken line.
    pub fn start_script_sound(&self, start: &vtm_game::services::misc::VoiceStart) -> i32 {
        use vtm_game::services::misc::Placement;
        let Some(sound) = self.0.sound.borrow().clone() else {
            return 0;
        };
        let (t, name) = {
            let st = self.st();
            (st.t, st.sys.misc.pending_name.clone())
        };
        let loops = if start.flags & 8 != 0 { 0 } else { 1 };
        let mut log = crate::hooks::EventLog::default();
        let inst = match start.placement {
            Placement::Local { pan } => {
                let mut snd = sound.borrow_mut();
                snd.next_request_frees();
                // `natives misc` §4.2 rule 4 (O `m5/natives_misc_probe` t 49: −100 → `pan` −1).
                snd.next_request_pans(pan);
                snd.request_2d(&mut log, t, &name, start.level, loops)
            }
            Placement::AtPos {
                pos,
                min_dist,
                max_dist,
            } => {
                let mut snd = sound.borrow_mut();
                let law = (min_dist, max_dist);
                snd.next_request_frees();
                let inst =
                    snd.request_3d_law(&mut log, t, &name, start.level, loops, pos, None, law);
                // `load` rev 17 §10 (audit m8-audit8-3 note 6, Q407): like every voice the game starts at a
                // fixed position, it stops in the first voice update in which the listener is farther than its
                // maximum distance. Rev 19: a stereo sound there plays on a 2-D voice with the distance law.
                if let Some(k) = inst {
                    snd.stop_beyond_range(k, pos, max_dist);
                    snd.set_distance_law(k, start.level, min_dist, max_dist, pos);
                }
                inst
            }
            Placement::AtThing { thing, .. } => {
                let at = self.on(thing, |r, ti, _| {
                    (r.world.things[ti].position, r.world.things[ti].key.text())
                });
                let Some((pos, key)) = at else { return 0 };
                // `natives misc` §4.2 rule 7, `natives actor` rev 13 §4.3: bit 0x100 on an actor makes the
                // sound a spoken line; it does not start while the actor's line plays (before its end time).
                let spoken = start.flags & SPOKEN_LINE_FLAG != 0;
                if spoken && self.spoken_line_refuses(thing) {
                    return 0;
                }
                let law = match start.placement {
                    Placement::AtThing {
                        min_dist, max_dist, ..
                    } => (min_dist, max_dist),
                    _ => (0.0, 0.0),
                };
                sound.borrow_mut().next_request_frees();
                let inst = sound.borrow_mut().request_3d_law(
                    &mut log,
                    t,
                    &name,
                    start.level,
                    loops,
                    pos,
                    Some(key.clone()),
                    law,
                );
                if let Some(k) = inst
                    && let Placement::AtThing {
                        min_dist, max_dist, ..
                    } = start.placement
                {
                    self.follow_voice(&sound, k, &key, thing, max_dist, pos);
                    // `load` rev 19 §10: a stereo or MP3 sound at a thing plays on a 2-D voice that
                    // follows the thing with the distance law.
                    sound
                        .borrow_mut()
                        .set_distance_law(k, start.level, min_dist, max_dist, pos);
                }
                if inst.is_some() {
                    self.sound_linked(thing);
                    if let Some(i) = inst.filter(|_| spoken) {
                        let ms = sound.borrow_mut().sample_duration_ms(&name).unwrap_or(0);
                        self.start_spoken_line(thing, ms);
                        // `lipsync` §4: its lip synchronisation starts with it (rule 7).
                        let track = self.sample_lip_track(&name);
                        self.start_lips(thing, track, conv::SAMPLE_VOICE, Some(i), ms);
                    }
                }
                inst
            }
        };
        self.st().streams.extend(log.events);
        inst.map_or(0, |i| i as i32)
    }

    /// A sound voice that follows the thing started on it: `THING_FLAG_SOUNDLINK`. The
    /// bit stays when the voice ends.
    pub fn sound_linked(&self, thing: Guid) {
        self.on(thing, |r, ti, i| {
            r.world.things[ti].flags |= i.codex.flag("SOUNDLINK");
        });
    }

    /// Stops a script sound by its tag.
    pub fn stop_script_sound(&self, tag: i32) {
        let Some(sound) = self.0.sound.borrow().clone() else {
            return;
        };
        let t = self.st().t;
        let mut log = crate::hooks::EventLog::default();
        sound.borrow_mut().stop_instance(&mut log, t, tag as u64);
        self.st().streams.extend(log.events);
    }

    /// The state, borrowed mutably.
    pub fn st(&self) -> RefMut<'_, State> {
        self.0.st.borrow_mut()
    }

    /// The script host (cloned out, so that no borrow is held while it runs scripts).
    pub fn host(&self) -> Option<Rc<ScriptHost>> {
        self.0.host.borrow().clone()
    }

    /// Run `f` on the running location; `None` without one.
    /// Runs `f` on the world of location `loc`: the current world when `loc` is the current location (location 0
    /// without a chronicle), else the resident world parked for it; `None` when the location has no world.
    pub fn location_world<T>(&self, loc: i32, f: impl FnOnce(&mut Running) -> T) -> Option<T> {
        let mut st = self.st();
        let st = &mut *st;
        let live = st
            .chron
            .as_ref()
            .and_then(|c| c.live_loc)
            .map_or(0, |l| l as i32);
        if loc == live {
            return st.running.as_mut().map(f);
        }
        let l = usize::try_from(loc).ok()?;
        st.chron.as_mut()?.parked.get_mut(&l).map(f)
    }

    pub fn run<T>(&self, f: impl FnOnce(&mut Running, &Install) -> T) -> Option<T> {
        let mut st = self.st();
        let State {
            running, install, ..
        } = &mut *st;
        let (Some(r), Some(i)) = (running.as_mut(), install.as_ref()) else {
            return None;
        };
        Some(f(r, i))
    }

    /// Run `f` on a thing of the running location (by guid); `None` when it does not exist.
    pub fn on<T>(
        &self,
        guid: Guid,
        f: impl FnOnce(&mut Running, usize, &Install) -> T,
    ) -> Option<T> {
        self.run(|r, i| r.index_of(guid).map(|ti| f(r, ti, i)))
            .flatten()
    }

    /// Registers a 3-D voice started at thing `thing` (key `key`, at `pos`) as one that follows it (`load` rev 18
    /// §10), and gives the sound system where it finds the things' places for its voice update.
    pub(crate) fn follow_voice(
        &self,
        sound: &crate::sound::SharedSound,
        inst: u64,
        key: &str,
        thing: Guid,
        max_dist: f32,
        pos: [f32; 3],
    ) {
        let mut s = sound.borrow_mut();
        s.follows_thing(inst, key, thing, max_dist, pos);
        let live = Rc::downgrade(&self.0);
        s.set_follow_source(move || {
            Box::new(move |g| {
                let live = live.upgrade()?;
                let st = live.st.try_borrow().ok()?;
                let r = st.running.as_ref()?;
                r.index_of(g).map(|ti| r.world.things[ti].position)
            })
        });
    }

    /// Queue a script event for the frame's delivery (contract §7.1).
    pub fn post(&self, ev: Event) {
        if self.raises(&ev) {
            self.st().queued.push(ev);
        }
    }

    /// Whether the event is raised on this side: every event in single player; on a network game's client only the
    /// events of `scripts` §3.2 that a client raises ([`crate::netplay::client_event`]).
    pub fn raises(&self, ev: &Event) -> bool {
        !self.0.net_client.get() || crate::netplay::client_event(ev.callback)
    }

    /// Deliver an event now, nested inside the running native (contract §6.5). No borrow may be held.
    pub fn deliver_now(&self, ev: &Event) {
        if !self.raises(ev) {
            return;
        }
        if let Some(h) = self.host() {
            h.deliver(ev);
        }
    }

    /// Delivers a veto event now (contract §6.3): `false` when a recipient refused; `true` otherwise, also without a
    /// script runtime or a recipient.
    pub fn deliver_veto(&self, ev: &Event) -> bool {
        if !self.raises(ev) {
            return true;
        }
        self.host().is_none_or(|h| h.deliver(ev).allowed)
    }

    /// A stream event made by a native at the current tick.
    pub fn stream(&self, e: DumpEvent) {
        self.st().streams.push(e);
    }
}

/// The world as the script host sees it.
pub struct HostWorld(pub Handle);

impl ScriptWorld for HostWorld {
    fn thing_exists(&self, guid: Guid) -> bool {
        self.0.on(guid, |_, _, _| ()).is_some() || self.0.is_held_item(guid)
    }

    fn in_location(&self, guid: Guid) -> bool {
        // `scripts` rev 8 §3.5: on a network game's host a thing in no world (a client's player while it
        // travels, `session` §19) has its timers fire too.
        self.thing_exists(guid) || (self.0.0.net_host.get() && self.0.net_travelling(guid))
    }

    fn entry_order(&self) -> Vec<Guid> {
        self.0.run(|r, _| r.entry_order()).unwrap_or_default()
    }

    fn player(&self) -> Guid {
        self.0
            .run(|r, _| r.world.party.first().map_or(0, |&ti| r.guid(ti)))
            .unwrap_or(0)
    }

    fn waits_elsewhere(&self, guid: Guid) -> bool {
        self.0.net_elsewhere(guid)
    }
}

/// Install the natives' ports of the five groups on this thread (the VM's), all over `h`.
pub fn install_ports(h: &Handle) {
    use vtm_game::services as sv;
    let rc = Rc::new(h.clone());
    sv::thing::install(Rc::new(sv::thing::ServicesPort::from_one(Rc::clone(&rc))));
    sv::actor::install(Rc::clone(&rc));
    sv::misc::install(Rc::clone(&rc));
    sv::codex::install(sv::codex::ServicesPort {
        instances: rc.clone(),
        things: rc.clone(),
        strings: rc.clone(),
        messages: rc.clone(),
        log: rc.clone(),
        screen: rc.clone(),
        materials: rc.clone(),
        lights: rc.clone(),
        weather: rc.clone(),
        preload: rc.clone(),
        ai: rc.clone(),
        conversations: rc.clone(),
        shops: rc.clone(),
        texts: rc.clone(),
        videos: rc.clone(),
        cutscenes: rc.clone(),
        clock: rc.clone(),
        panes: rc.clone(),
        console: rc.clone(),
        net: rc,
    });
    sv::seq::install(sv::seq::ServicesPort {
        chronicle: Box::new(h.clone()),
        sequence: Box::new(h.clone()),
        stream: Box::new(h.clone()),
        camera: Box::new(h.clone()),
        worlds: Box::new(h.clone()),
        teleports: Box::new(h.clone()),
        things: Box::new(h.clone()),
    });
}
