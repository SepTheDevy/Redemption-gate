//! Hook points of the frame loop for the subsystems written by other batches: the start-up video sequence
//! (m3-c-boot), the menu runtime (m3-c-ui), the 2D pass and presentation (m3-c-r2d), the game modules (script VM,
//! data tables, world: m4 batches), the sound system, and the platform window. [`crate::stubs`] has the placeholder
//! implementations the executable uses until those land.

use std::collections::BTreeMap;

use vtm_platform::input::Input;
use vtm_trace::dump::{Event, Src};
use vtm_trace::scenario::{CallSelf, Target, TypedValue};
use vtm_trace::writer::CheckpointData;

use crate::clock::{ClockState, FrameClock};

/// What a frame does (startup_loop §5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Before frame 0 (engine start).
    Start,
    /// A full-screen video plays.
    Video,
    /// The main menu and its screens; no game running.
    Menu,
    /// A location is running.
    Game,
    /// A full-screen screen covers a running game.
    Covered,
}

/// A location load the game modules carry out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocationRequest {
    /// The developer start of a level-mode scenario: a one-location chronicle of this level and scene file.
    DeveloperStart { level: String, scene: String },
    /// New game from the single-player menu.
    NewGame,
    /// A save-game load.
    LoadSave { save: String },
    /// A scene change requested by a script.
    SceneChange { level: String, scene: String },
    /// A client of a network game: the location the host sent the client's player to, built from the session's
    /// location message and placed by the host.
    Network,
}

/// A request made by the UI, a script or the scenario driver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Load a location.
    Location(LocationRequest),
    /// Leave the running game for the main menu.
    ReturnToMainMenu,
    /// The end of the game (`CodexSequence.EndGame`, natives_seq §6.4): leave the running game for the main menu and
    /// show the credits.
    EndGame,
    /// Close the game window (main menu Quit, §8).
    CloseWindow,
    /// A client of a network game leaves it: the
    /// running location is left and the lobby opens again.
    ReturnToLobby,
}

/// The one pending request.
#[derive(Debug, Default)]
pub struct Requests {
    pending: Option<Request>,
    /// The program's shutdown is under way: the game's leave is the quit's, not a return
    /// to the main menu.
    pub shutting_down: bool,
}

impl Requests {
    /// Makes a request, replacing a pending one.
    pub fn post(&mut self, r: Request) {
        if let Some(old) = self.pending.replace(r) {
            log::debug!("request {old:?} replaced before it was carried out");
        }
    }

    /// The pending request, if any.
    pub fn pending(&self) -> Option<&Request> {
        self.pending.as_ref()
    }

    pub(crate) fn take(&mut self) -> Option<Request> {
        self.pending.take()
    }
}

/// The events of the enabled streams, in any order.
#[derive(Debug, Default)]
pub struct EventLog {
    pub events: Vec<Event>,
}

impl EventLog {
    pub fn push(&mut self, e: Event) {
        self.events.push(e);
    }

    /// Takes back the last `close` event of `pane` at tick `t` (`menus` rev 21 §2.6, Q2005: a fade-out's end
    /// followed by the pane's reopening in the same frame writes the `open` alone).
    pub fn undo_pane_close(&mut self, t: u64, pane: &str) {
        use vtm_trace::dump::PaneOp;
        let pane = pane.to_ascii_lowercase();
        if let Some(i) = self.events.iter().rposition(
            |e| matches!(e, Event::Pane(p) if p.t == t && p.op == PaneOp::Close && p.pane == pane),
        ) {
            self.events.remove(i);
        }
    }

    /// A `ui` stream pane event at tick `t`.
    pub fn pane(&mut self, t: u64, src: Src, open: bool, pane: &str) {
        use vtm_trace::dump::{PaneEvent, PaneOp};
        self.push(Event::Pane(PaneEvent {
            t,
            src,
            op: if open { PaneOp::Open } else { PaneOp::Close },
            pane: pane.to_ascii_lowercase(),
        }));
    }
}

/// Options of this run that the subsystems need (from the game's command line and the scenario).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunOptions {
    /// `-nocutscenes` (scenario `videos: false`): no full-screen video at all.
    pub videos_off: bool,
    /// `-nosound`.
    pub audio_off: bool,
    /// `-devmode`.
    pub debug_keys: bool,
    /// The frame buffer size.
    pub width: u32,
    pub height: u32,
}

/// What a hook sees of the engine during a frame or at a tick point.
pub struct Ctx<'a> {
    pub gate: Option<&'a mut crate::gate::Gate>,
    /// The tick of the frame being run, or of the tick point (`t`, neutral dump §3).
    pub t: u64,
    pub mode: Mode,
    pub clock: &'a mut FrameClock,
    pub input: &'a mut Input,
    pub events: &'a mut EventLog,
    pub requests: &'a mut Requests,
    pub options: &'a RunOptions,
    /// A cursor position put in the virtual 640 × 480 screen since the last UI update (a scenario `mouse_move`,
    /// handed to the UI unchanged, scenario_format §6.4); taken by the menu runtime.
    pub cursor: &'a mut Option<(f32, f32)>,
    /// The real-time accumulator delta of the frame in ms.
    pub real_dt_ms: f64,
    /// The game time delta of the frame in ms.
    pub game_dt_ms: u32,
}

/// One frame of the start-up video sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct VideoFrame {
    /// A video frame was shown (a picture is presented, §5.1).
    pub presented: bool,
    /// The last start-up video ended or was skipped in this frame: the main menu opens in the same frame.
    pub finished: bool,
}

/// The start-up video sequence.
pub trait StartupVideos {
    /// Frame 0 with videos on: open the first start-up video. `false`: none could be opened, the main menu
    /// opens in frame 0.
    fn begin(&mut self, ctx: &mut Ctx) -> bool;
    /// One frame in video mode (pacing, skip keys, the switch to the next video are the sequence's own).
    fn frame(&mut self, ctx: &mut Ctx) -> VideoFrame;
    /// The full-screen video picture: 640 × 480 pixels, bytes B, G, R, 0, rows top first.
    fn picture(&self) -> Option<&[u8]> {
        None
    }
    /// A script video (`Codex.PlayVideo`, startup_loop §6.4, natives_codex §9.2): open `name` (as given, in the
    /// video folder, then as a plain path) with picture row offset 25; [`StartupVideos::frame`] then plays it alone.
    /// `false`: it cannot be opened (the script is told at once).
    fn begin_script(&mut self, _ctx: &mut Ctx, _name: &str) -> bool {
        false
    }
}

/// The menu runtime (m3-c-ui).
pub trait Menus {
    /// Opens the main menu.
    fn open_main_menu(&mut self, ctx: &mut Ctx, first: bool);
    /// A network game was left: the lobby opens again in room mode. Without multiplayer
    /// screens, the main menu.
    fn open_lobby(&mut self, ctx: &mut Ctx) {
        self.open_main_menu(ctx, false);
    }
    /// Closes the main menu and stops its music (the developer start, §7; a new game).
    fn close_main_menu(&mut self, ctx: &mut Ctx);
    /// Whether the main-menu pane (`mainMenu.nui`) is open (menu idle, scenario format §4.2).
    fn main_menu_open(&self) -> bool;
    /// A location load begins: publishes the frame that shows the load screen over the current screen (`load`
    /// §3.1: `ui/LoadScreen.nui` is shown once; it is not a pane and writes no pane event). Returns whether a frame
    /// was published for presentation.
    fn load_screen(&mut self, _ctx: &mut Ctx) -> bool {
        false
    }
    /// A location has started and its scene begun (a level start opens the HUD, `menus` §2.6; the scene's
    /// caption, `load` §10).
    fn location_started(&mut self, _ctx: &mut Ctx, _request: &LocationRequest) {}
    /// The frame's input step in the game modes (`animation` rev 19 §6.3: the poll of the keys and the
    /// mouse and the handling of the clicks on panes come before every thing update of the frame): called before
    /// the game's update, it carries out the quick-use keys (VERIFICATION Q582);
    /// the frame's [`Menus::update`] then does the rest of the UI's frame.
    fn input_step(&mut self, _ctx: &mut Ctx) {}
    /// The typed characters delivered since the last frame, before the frame reads its clock (`mp screens`
    /// rev 4 §4.5 item 5: they reach the focus element when the operating system delivers them, between two frames;
    /// so a screen one of them opens, and the game pause it brings, already holds for the frame).
    fn typed_chars(&mut self, _ctx: &mut Ctx) {}
    /// One frame's UI update and drawing, in every mode but video.
    fn update(&mut self, ctx: &mut Ctx);
    /// A scenario's `codex_call` step has returned (scenario format §7.5): the UI requests the call made are carried
    /// out now, within its tick point, their pane events with `src` `scenario`.
    fn scenario_call_done(&mut self, _ctx: &mut Ctx) {}
    /// Whether an open screen pauses game time.
    fn pauses_game(&self) -> bool;
    /// Whether a full-screen screen covers the running game (mode *covered*, §5.1).
    fn covers_game(&self) -> bool;
    /// Stems of the `.nui` files whose panes are open (`ui.panes`, neutral dump §5.9).
    fn open_panes(&self) -> Vec<String>;
    /// Whether the pane built from this layout file is open (scenario condition `pane_open`).
    fn pane_open(&self, layout_file: &str) -> bool;
    /// The virtual-screen point of a pane target (scenario format §6.4, a real number: an `offset` need not be an
    /// integer); `None` when it cannot be resolved.
    fn resolve_target(&self, target: &Target) -> Option<(f32, f32)>;
    /// Whether an item is attached to the cursor.
    fn cursor_carries_item(&self) -> bool;
    /// The virtual-screen point of an inventory icon (scenario format §6.4 `item_icon`): the centre of the icon of
    /// the item `item` (a thing id) or, by template, of the first such item of the owner's grids (rows top to bottom,
    /// then columns left to right); `None` when it is not shown.
    fn item_icon(&self, owner: i32, item: ItemSel<'_>) -> Option<(f32, f32)> {
        let _ = (owner, item);
        None
    }
    /// Whether the conversation pane shows answer lines and waits for a choice.
    fn answer_list_shown(&self) -> bool;
    /// The credits on a new layer over the main menu just opened (`menus` §10.6; the end of the game,
    /// natives_seq §6.4).
    fn open_credits(&mut self, _ctx: &mut Ctx) {}
    /// The session ends with a running location (`menus` rev 14 §2.6 "Session end": the frame loop has ended and
    /// the location was left): the pane changes of the leave, written at this tick.
    fn session_end(&mut self, _ctx: &mut Ctx) {}
    /// The process shutdown after the main menu has opened at least once: the options changed in play are
    /// written back to `masquerade.ini`.
    fn shutdown(&mut self, _ctx: &mut Ctx) {}
    /// The program closes (the frame loop has ended), before the running location is left: a multiplayer session
    /// still open is left.
    fn closing(&mut self, _ctx: &mut Ctx) {}
}

/// The item an `item_icon` target names (scenario format §6.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemSel<'a> {
    /// A thing id (a `$binding`).
    Thing(i32),
    /// A template name.
    Template(&'a str),
}

/// The running location as the checkpoint records name it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Location {
    pub chronicle: Option<String>,
    pub level: Option<String>,
    pub scene: Option<String>,
}

/// A `codex_call` step (scenario format §7.5) with the run's bindings.
pub struct CodexCall<'a> {
    pub class: &'a str,
    pub method: &'a str,
    pub sig: &'a str,
    pub this: Option<&'a CallSelf>,
    pub args: &'a [TypedValue],
    pub bindings: &'a BTreeMap<String, i64>,
}

/// The game modules: script VM, data tables, chronicle, world, conversations (m4 batches).
pub trait Game {
    /// The module start in the frame that first opens the main menu.
    fn module_start(&mut self, ctx: &mut Ctx);
    /// Loads a location and begins its scene; `false` if it could not be loaded. The engine re-bases the clock and
    /// switches to game mode after a successful start.
    fn start_location(&mut self, ctx: &mut Ctx, request: &LocationRequest) -> bool;
    /// After a successful save-game load ([`LocationRequest::LoadSave`]): the clock state stored in the save,
    /// which the engine restores in place of the
    /// plain re-base. `None`: the game modules keep no clock state, the plain re-base applies.
    /// Before a location start: whether its game time starts again at 0 (`mp save` §5.2: the host's start of a
    /// network game, new or hosted from a save).
    fn restarts_game_time(&self, _request: &LocationRequest) -> bool {
        false
    }
    /// Before a location start: whether the start itself takes over the running location instead of a leave
    /// ([`Game::leave_location`]): a network game's client's travel keeps its chronicle and its players' things.
    fn start_keeps_location(&self, _request: &LocationRequest) -> bool {
        false
    }
    fn take_loaded_clock(&mut self) -> Option<ClockState> {
        None
    }
    /// The start of a game-mode frame, before the UI's input step ([`Menus::input_step`]): what the UI made after
    /// the last frame's flush is written at that frame's tick, and the frame's tick and game time are taken, so that
    /// what the input step makes carries this frame's.
    fn frame_start(&mut self, _ctx: &mut Ctx) {}
    /// The end of a game-mode frame: the location or chronicle request a script made in the
    /// frame is carried out. Returns the location whose scene began (the engine then re-bases the clock and tells the
    /// UI) and whether that is a location event (not for the current location entered again), `None` when no scene
    /// began.
    fn end_of_frame(&mut self, _ctx: &mut Ctx) -> Option<(LocationRequest, bool)> {
        None
    }
    /// The end of a game-mode frame, after [`Game::end_of_frame`]: the script video requested in the frame
    /// (natives_codex §9.2; one request per frame), its file name as the script gave it.
    fn take_script_video(&mut self) -> Option<String> {
        None
    }
    /// The script video taken by [`Game::take_script_video`] ended, was skipped or could not be played: the
    /// requesting script is told (`videoended`) and the game resumes (startup_loop §6.4).
    fn script_video_ended(&mut self, _ctx: &mut Ctx) {}
    /// The script video taken by [`Game::take_script_video`] is not played (videos off, a file that cannot be
    /// played): the requesting script is told now, in the work that carries the request out (natives_codex §9.2
    /// rev 13).
    fn script_video_not_played(&mut self, ctx: &mut Ctx) {
        self.script_video_ended(ctx);
    }
    /// The script video taken by [`Game::take_script_video`] was replaced by a later request: it is not played and its
    /// script is never told.
    fn script_video_dropped(&mut self, _ctx: &mut Ctx) {}
    /// The very end of frame `t`, after every request of the frame was carried out (also outside the game modes):
    /// the dump producer's end-of-tick look.
    fn tick_end(&mut self, _t: u64) {}
    /// Leaves the running location without saving (return to the main menu, quit, §8).
    fn leave_location(&mut self, ctx: &mut Ctx);
    /// One frame of world, scripts and AI (game and covered modes).
    fn update(&mut self, ctx: &mut Ctx);
    /// After the frame's updates (game, sound, UI) and before it is presented: the scene of the frame is built with
    /// the UI's state of the frame (whether the status bar is open selects the world view, `world` §3.1,
    /// §5.1).
    fn build_scene(&mut self, _ctx: &mut Ctx) {}
    /// Whether the game pause (the pause key) holds game time.
    fn paused(&self) -> bool;
    /// The live state the game modules and the natives share (`crate::live`), `None` for a game without one.
    fn live(&self) -> Option<crate::live::Handle> {
        None
    }
    /// Whether a chronicle is running (menu idle).
    fn chronicle_running(&self) -> bool;
    /// The chronicle a forming network game holds in the menus, with no location (`mp screens` rev 4 §8.3 step
    /// 4: the dump's `chronicle` field while the game forms); `None` otherwise.
    fn forming_chronicle(&self) -> Option<String> {
        None
    }
    /// The loaded location, `None` without a world.
    fn location(&self) -> Option<Location>;
    /// Whether a conversation is running, and the `.nco` stem of it.
    fn conversation(&self) -> Option<String>;
    /// The thing id a scenario reference names (scenario format §6.1), 0 when it names none.
    fn ref_guid(
        &self,
        r: &vtm_trace::scenario::ThingRef,
        bindings: &std::collections::BTreeMap<String, i64>,
    ) -> i32 {
        let _ = (r, bindings);
        0
    }
    /// A Codex native call made at a tick point; the integer result (for `bind`) or why it failed.
    fn codex_call(&mut self, ctx: &mut Ctx, call: &CodexCall) -> Result<Option<i64>, String>;
    /// Fills the state records of a checkpoint (`thing`, `party`, `money`, `shop`, `quest`, `camera`, counts) and
    /// the save copy; `ui` is filled by the engine.
    fn checkpoint_state(&mut self, data: &mut CheckpointData);
    /// The process shutdown after the main menu has opened at least once: configuration write-back.
    fn shutdown(&mut self, ctx: &mut Ctx);
}

/// The sound system.
pub trait Audio {
    /// One frame's sound update. In video mode only the mixer's time advances (the video's own sound plays); in
    /// the other modes finished voices end as well.
    fn update(&mut self, ctx: &mut Ctx);
    /// Stops every voice still playing (shutdown, §8).
    fn stop_all(&mut self, ctx: &mut Ctx);
    /// A full-screen video starts: every playing game sound stops and the music is muted.
    fn video_started(&mut self, _ctx: &mut Ctx) {}
    /// The full-screen video ended or was skipped: the music mute is lifted.
    fn video_ended(&mut self, _ctx: &mut Ctx) {}
}

/// A captured frame: 8-bit RGB rows, top first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capture {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// Presentation of a frame (the 2D pass composited over the scene, m3-c-r2d).
pub trait Presenter {
    /// Whether this presenter can capture presented frames (header `shots`).
    fn captures(&self) -> bool;
    /// Waits until the display can take the next picture (nothing without a window).
    fn await_picture(&mut self) {}
    /// Presents the frame: the full-screen video `picture` in video mode, the UI otherwise; `want_capture`: return
    /// the picture before the display gamma ramp.
    fn present(
        &mut self,
        ctx: &mut Ctx,
        picture: Option<&[u8]>,
        want_capture: bool,
    ) -> Option<Capture>;
}

/// What the host window reported in one pump.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct HostState {
    /// The window was asked to close.
    pub close_requested: bool,
    /// The game is active (focus, or test-mode `keep_active`).
    pub active: bool,
}

/// The platform window and its event pump.
pub trait Host {
    /// The live main-thread window, absent in offscreen runs.
    fn window(&mut self) -> Option<std::cell::RefMut<'_, vtm_platform::window::Window>> {
        None
    }
    /// Pumps window events into the input state.
    fn pump(&mut self, input: &mut Input, time_ms: u32) -> HostState;
}

/// The subsystems the frame loop drives.
pub struct Hooks {
    pub videos: Box<dyn StartupVideos>,
    pub menus: Box<dyn Menus>,
    pub game: Box<dyn Game>,
    pub audio: Box<dyn Audio>,
    pub presenter: Box<dyn Presenter>,
    pub host: Box<dyn Host>,
}
