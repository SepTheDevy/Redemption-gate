//! The frame loop: frames, modes, the opening of the main menu,
//! requests and the tick they are carried out in, location starts with the clock re-base, and the quit path.
//!
//! A frame is [`Engine::frame`]; the moment between two frames is the tick point, where a scenario driver acts
//! ([`crate::driver`]). `t` is the tick of the next frame (= the tick point before it).

use vtm_platform::input::Input;

use crate::clock::{FrameClock, FrameTimes};
use crate::hooks::{
    Capture, Ctx, EventLog, Hooks, LocationRequest, Mode, Request, Requests, RunOptions,
};

/// The engine state the hooks share.
pub struct Core {
    pub gate: Option<crate::gate::Gate>,
    pub clock: FrameClock,
    pub input: Input,
    pub events: EventLog,
    pub requests: Requests,
    pub options: RunOptions,
    /// The tick of the next frame (the current tick point).
    pub t: u64,
    pub mode: Mode,
    /// Whether the main menu has opened at least once (module start done, §2.4, §8).
    pub main_menu_opened: bool,
    /// The first tick point of the most recent location (scenario format §4.2 `t_l`), until a driver takes it.
    location_event: Option<u64>,
    /// The location was left without a new one (return to the main menu).
    location_left: bool,
    /// The window was closed: no further frame or tick point runs.
    closed: bool,
    /// The game is active (input focus or `keep_active`).
    active: bool,
    /// The capture of the frame just presented, if one was asked for.
    capture: Option<Capture>,
    /// Whether the last frame presented a picture.
    presented: bool,
    /// Ask the presenter for a capture of the next presented frame.
    pub want_capture: bool,
    /// The last frame's clock measurement.
    pub last_frame: Option<FrameTimes>,
    /// A cursor position put in the virtual screen since the last UI update (scenario_format §6.4).
    pub cursor: Option<(f32, f32)>,
    /// Whether the current frame is being run (the real-time delta applies) rather than a tick point.
    in_frame: bool,
    /// The video playing in video mode is a script video (startup_loop §6.4): its end resumes the game.
    script_video: bool,
}

impl Core {
    /// A hook context for the current tick.
    pub fn ctx(&mut self) -> Ctx<'_> {
        let (real_dt_ms, game_dt_ms) = match (self.in_frame, self.last_frame) {
            (true, Some(f)) => (f64::from(f.real_delta), f.game_delta),
            _ => (0.0, 0),
        };
        Ctx {
            gate: self.gate.as_mut(),
            t: self.t,
            mode: self.mode,
            clock: &mut self.clock,
            input: &mut self.input,
            events: &mut self.events,
            requests: &mut self.requests,
            options: &self.options,
            cursor: &mut self.cursor,
            real_dt_ms,
            game_dt_ms,
        }
    }

    /// Takes the pending location event: `Some(t_l)` when a location became current at or before this tick point.
    pub fn take_location_event(&mut self) -> Option<u64> {
        match self.location_event {
            Some(tl) if tl <= self.t => self.location_event.take(),
            _ => None,
        }
    }

    /// Takes the "location left" flag (return to the main menu).
    pub fn take_location_left(&mut self) -> bool {
        std::mem::take(&mut self.location_left)
    }

    /// Runs on after a close was turned down.
    pub fn stay_open(&mut self) {
        self.closed = false;
    }

    /// Whether the window was closed.
    pub fn closed(&self) -> bool {
        self.closed
    }

    /// The capture of the frame just presented.
    pub fn take_capture(&mut self) -> Option<Capture> {
        self.capture.take()
    }

    /// Whether the last frame presented a picture.
    pub fn presented(&self) -> bool {
        self.presented
    }
}

/// The engine: shared state plus the subsystems.
pub struct Engine {
    pub core: Core,
    pub hooks: Hooks,
}

impl Engine {
    /// The engine start: `clock` has taken its first reading; configuration, display, input and audio are
    /// ready. No frame has run.
    pub fn new(clock: FrameClock, input: Input, options: RunOptions, hooks: Hooks) -> Engine {
        // `neutral dump` §5.3: the scene instance numbers of the dump identity count from the start.
        vtm_game::world::thing::dump_instance::start(0);
        Engine {
            core: Core {
                gate: None,
                clock,
                input,
                events: EventLog::default(),
                requests: Requests::default(),
                options,
                t: 0,
                mode: Mode::Start,
                main_menu_opened: false,
                location_event: None,
                location_left: false,
                closed: false,
                active: true,
                capture: None,
                presented: false,
                want_capture: false,
                last_frame: None,
                cursor: None,
                in_frame: false,
                script_video: false,
            },
            hooks,
        }
    }

    /// Menu idle (scenario format §4.2, startup_loop §7): the main-menu pane is open, no chronicle is running, no
    /// location is loaded and no request is pending.
    pub fn menu_idle(&self) -> bool {
        self.hooks.menus.main_menu_open()
            && !self.hooks.game.chronicle_running()
            && self.hooks.game.location().is_none()
            && self.core.requests.pending().is_none()
    }

    /// Runs frame `t` and advances `t`. Returns `false` (and runs nothing) when the window is closed.
    pub fn frame(&mut self) -> bool {
        if self.core.closed {
            return false;
        }
        vtm_formats::archive::lookup::load_log::set_frame(self.core.t);
        vtm_game::world::thing::dump_instance::set_tick(self.core.t);
        // §5.2: while inactive no frames run at all (never in test mode: keep_active).
        while !self.core.active {
            let s = {
                let c = &mut self.core;
                self.hooks.host.pump(&mut c.input, c.clock.last_reading())
            };
            if s.close_requested {
                self.core.closed = true;
                return false;
            }
            self.core.active = s.active;
            if !s.active {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        // The Gate waits for the display first and reads the clock and the input after it, so this frame's picture
        // shows this frame's hand. The original modes wait at the end of the frame as before.
        if self.core.gate.is_some() && matches!(self.core.mode, Mode::Game | Mode::Covered) {
            self.hooks.presenter.await_picture();
        }
        // `mp screens` rev 4 §4.5 item 5: in the menus the typed characters delivered since the last
        // frame reach the focus element before the frame reads its clock (a screen they open pauses this frame
        // already). In play they stay with the frame's input (Q3160: the console's Enter, O `console` `scn_addthing`,
        // runs its line after the frame's thing updates).
        if self.core.mode == Mode::Menu {
            let mut ctx = self.core.ctx();
            self.hooks.menus.typed_chars(&mut ctx);
        }
        // startup_loop rev 4 §6.5: game time runs on through a script video (the clock advances in every frame
        // mode, although nothing of the game is updated in video mode); a pause in force still holds it.
        let paused = self.hooks.menus.pauses_game() || self.hooks.game.paused();
        self.core.clock.set_paused(paused);
        let times = self.core.clock.begin_frame();
        self.core.last_frame = Some(times);
        self.core.in_frame = true;

        let host = {
            let c = &mut self.core;
            self.hooks.host.pump(&mut c.input, times.reading)
        };
        self.core.active = host.active;

        let mut present = true;
        match self.core.mode {
            Mode::Start => {
                // §2.3: frame 0 starts the first start-up video, or opens the main menu at once.
                let playing = !self.core.options.videos_off && {
                    let mut ctx = self.core.ctx();
                    self.hooks.videos.begin(&mut ctx)
                };
                if playing {
                    self.core.mode = Mode::Video;
                    {
                        let mut ctx = self.core.ctx();
                        self.hooks.audio.video_started(&mut ctx);
                    }
                    present = self.video_frame();
                } else {
                    self.open_main_menu();
                }
            }
            Mode::Video => present = self.video_frame(),
            Mode::Menu => {
                // Outside the world no camera look mode holds the cursor still.
                self.core.input.set_look(false);
                let mut ctx = self.core.ctx();
                self.hooks.audio.update(&mut ctx);
                self.hooks.menus.update(&mut ctx);
            }
            Mode::Game | Mode::Covered => {
                {
                    let mut ctx = self.core.ctx();
                    // The bench's CPU split (`render::perf`; nothing while bench mode is off).
                    let update = render::perf::scope(render::perf::Step::Update);
                    // `animation` rev 19 §6.3: the input step (keys, mouse, pane clicks) before the thing
                    // updates of the frame.
                    self.hooks.game.frame_start(&mut ctx);
                    if ctx.gate.is_none() {
                        self.hooks.menus.input_step(&mut ctx);
                    }
                    self.hooks.game.update(&mut ctx);
                    self.hooks.audio.update(&mut ctx);
                    if ctx.gate.is_none() {
                        self.hooks.menus.update(&mut ctx);
                    }
                    drop(update);
                    let _build = render::perf::scope(render::perf::Step::SceneBuild);
                    self.hooks.game.build_scene(&mut ctx);
                }
                self.core.mode = if self.core.gate.is_none() && self.hooks.menus.covers_game() {
                    Mode::Covered
                } else {
                    Mode::Game
                };
            }
        }

        if self.core.gate.as_ref().is_some_and(|g| g.verify_fast) && !self.core.want_capture {
            present = false;
        }
        self.core.presented = present;
        if present {
            let want = self.core.want_capture;
            let mut ctx = self.core.ctx();
            let picture = if ctx.mode == Mode::Video {
                self.hooks.videos.picture()
            } else {
                None
            };
            let cap = self.hooks.presenter.present(&mut ctx, picture, want);
            if want && cap.is_some() {
                self.core.capture = cap;
                self.core.want_capture = false;
            }
        }

        if let Some(gate) = self.core.gate.as_mut()
            && let Some(mut w) = self.hooks.host.window()
        {
            let live = matches!(self.core.mode, Mode::Game | Mode::Covered);
            gate.follow_pointer(&mut w, &mut self.core.input, live);
        }

        // §5.6: a request made during the frame is carried out at its end: a script's location request first.
        if matches!(self.core.mode, Mode::Game | Mode::Covered) {
            let began = {
                let mut ctx = self.core.ctx();
                self.hooks.game.end_of_frame(&mut ctx)
            };
            let scene_began = began.is_some();
            if let Some((req, event)) = began {
                self.core.clock.rebase();
                if event {
                    self.core.location_event = Some(self.core.t + 1);
                }
                let mut ctx = self.core.ctx();
                self.hooks.menus.location_started(&mut ctx, &req);
            }
            // natives_codex §9.2, startup_loop rev 4 §6.4: the script video of the frame shares the one request slot
            // with the location requests (the last request of the frame wins: the live state keeps only one of them);
            // a request of the UI pending at the end of the frame replaces it, and a replaced video's owner is never
            // told.
            if let Some(name) = self.hooks.game.take_script_video() {
                let replaced = scene_began || self.core.requests.pending().is_some();
                self.start_script_video(&name, replaced);
            }
        }
        self.carry_out_request(false);
        self.hooks.game.tick_end(self.core.t);
        // Developer diagnostic (`VTM_LOG_DEBUG`): the engine generator's draws so far, at the end of every frame.
        log::debug!(target: "vtm::draws", "draws t={} c={}", self.core.t, crate::game::c_draws());
        self.core.in_frame = false;
        if host.close_requested {
            self.core.closed = true;
        }
        self.core.t += 1;
        // The checkpoint records written between two frames are keyed at the next frame's tick.
        vtm_game::world::thing::dump_instance::set_tick(self.core.t);
        true
    }

    /// One video-mode frame; opens the main menu in the frame the sequence ends. Returns whether a picture
    /// was presented.
    fn video_frame(&mut self) -> bool {
        let vf = {
            let mut ctx = self.core.ctx();
            let vf = self.hooks.videos.frame(&mut ctx);
            // The mixer's time runs on (the video's own sound, §5.1).
            self.hooks.audio.update(&mut ctx);
            vf
        };
        if vf.finished {
            {
                let mut ctx = self.core.ctx();
                self.hooks.audio.video_ended(&mut ctx);
            }
            if std::mem::take(&mut self.core.script_video) {
                // startup_loop §6.4: the requesting script is told and the game mode resumes in this frame.
                self.core.mode = Mode::Game;
                let mut ctx = self.core.ctx();
                self.hooks.game.script_video_ended(&mut ctx);
                return true;
            }
            self.open_main_menu();
            return true;
        }
        vf.presented
    }

    /// A script video at the end of its request frame, or at the tick point of a driver's request (startup_loop rev 4
    /// §6.4, §6.5; natives_codex §9.2): with videos on it plays full screen in video mode (every game sound stops, the
    /// music is muted); with videos off or a file that cannot be played the requesting script is told at once. A
    /// request `replaced` by a later one is not played and its script is never told (rev 4, Q78).
    fn start_script_video(&mut self, name: &str, replaced: bool) {
        let mut ctx = self.core.ctx();
        if replaced {
            self.hooks.game.script_video_dropped(&mut ctx);
            return;
        }
        let playing = !ctx.options.videos_off && self.hooks.videos.begin_script(&mut ctx, name);
        if !playing {
            self.hooks.game.script_video_not_played(&mut ctx);
            return;
        }
        self.hooks.audio.video_started(&mut ctx);
        self.core.mode = Mode::Video;
        self.core.script_video = true;
    }

    /// Opens the main menu: the module start at the first opening, then the main-menu pane; menu mode.
    pub fn open_main_menu(&mut self) {
        let first = !self.core.main_menu_opened;
        self.core.mode = Mode::Menu;
        let mut ctx = self.core.ctx();
        if first {
            self.hooks.game.module_start(&mut ctx);
        }
        self.hooks.menus.open_main_menu(&mut ctx, first);
        self.core.main_menu_opened = true;
    }

    /// The developer start of a level-mode scenario, issued at the `menu_ready` tick point and carried out there.
    pub fn developer_start(&mut self, level: &str, scene: &str) {
        self.core
            .requests
            .post(Request::Location(LocationRequest::DeveloperStart {
                level: level.to_string(),
                scene: scene.to_string(),
            }));
        self.carry_out_request(true);
    }

    /// Carries out the pending request: at a tick point (`at_tick_point`) or at the end of the frame. At a tick
    /// point a script video a driver's Codex call requested is carried out there too (rev 4 §6.4, Q78): the video opens
    /// and is first waited on in the next frame.
    pub fn carry_out_request(&mut self, at_tick_point: bool) {
        if at_tick_point
            && matches!(self.core.mode, Mode::Game | Mode::Covered)
            && let Some(name) = self.hooks.game.take_script_video()
        {
            let replaced = self.core.requests.pending().is_some();
            self.start_script_video(&name, replaced);
        }
        let Some(r) = self.core.requests.take() else {
            return;
        };
        // A location that becomes current at the end of frame t has its first tick point at t + 1; one started at
        // tick point t has it at t.
        let first_tick = if at_tick_point {
            self.core.t
        } else {
            self.core.t + 1
        };
        match r {
            Request::Location(req) => {
                // The load screen is presented once while the location loads; a shot asked for at
                // this tick point takes it (it is the first frame presented after the checkpoint).
                let shown = {
                    let mut ctx = self.core.ctx();
                    self.hooks.menus.load_screen(&mut ctx)
                };
                if shown {
                    let want = self.core.want_capture;
                    let mut ctx = self.core.ctx();
                    let cap = self.hooks.presenter.present(&mut ctx, None, want);
                    if want && cap.is_some() {
                        self.core.capture = cap;
                        self.core.want_capture = false;
                    }
                }
                {
                    let mut ctx = self.core.ctx();
                    if self.hooks.menus.main_menu_open() {
                        self.hooks.menus.close_main_menu(&mut ctx);
                    }
                    if self.hooks.game.location().is_some()
                        && !self.hooks.game.start_keeps_location(&req)
                    {
                        self.hooks.game.leave_location(&mut ctx);
                    }
                }
                if self.hooks.game.restarts_game_time(&req) {
                    self.core.clock.restart_game_time();
                }
                let ok = {
                    let mut ctx = self.core.ctx();
                    self.hooks.game.start_location(&mut ctx, &req)
                };
                if ok {
                    let restored = match &req {
                        LocationRequest::LoadSave { .. } => self.hooks.game.take_loaded_clock(),
                        _ => None,
                    };
                    match restored {
                        // A save-game load: the stored clock state, re-based at the restored counter.
                        Some(state) => self.core.clock.restore_and_rebase(&state),
                        None => self.core.clock.rebase(),
                    }

                    self.core.mode = Mode::Game;
                    self.core.location_event = Some(first_tick);
                    let mut ctx = self.core.ctx();
                    self.hooks.menus.location_started(&mut ctx, &req);
                } else {
                    log::warn!("location request {req:?} failed; back to the main menu");
                    self.open_main_menu();
                }
            }
            Request::ReturnToMainMenu => {
                if self.hooks.game.location().is_some() {
                    let mut ctx = self.core.ctx();
                    self.hooks.game.leave_location(&mut ctx);
                    self.core.location_left = true;
                }
                self.open_main_menu();
            }
            Request::EndGame => {
                // natives_seq §6.4, startup_loop §8 ("end of the game"): every voice stops, the running game is left
                // for the main menu, and the credits open over it.
                {
                    let mut ctx = self.core.ctx();
                    self.hooks.audio.stop_all(&mut ctx);
                }
                if self.hooks.game.location().is_some() {
                    let mut ctx = self.core.ctx();
                    self.hooks.game.leave_location(&mut ctx);
                    self.core.location_left = true;
                }
                self.open_main_menu();
                let mut ctx = self.core.ctx();
                self.hooks.menus.open_credits(&mut ctx);
            }
            Request::CloseWindow => self.core.closed = true,
            Request::ReturnToLobby => {
                if self.hooks.game.location().is_some() {
                    let mut ctx = self.core.ctx();
                    self.hooks.game.leave_location(&mut ctx);
                    self.core.location_left = true;
                }
                self.core.mode = Mode::Menu;
                let mut ctx = self.core.ctx();
                self.hooks.menus.open_lobby(&mut ctx);
            }
        }
    }

    /// The shutdown when the frame loop has ended.
    pub fn shutdown(&mut self) {
        if !self.core.main_menu_opened {
            // A close before the main menu ever opened: no game shutdown.
            return;
        }
        self.core.requests.shutting_down = true;
        let mut ctx = self.core.ctx();
        self.hooks.menus.closing(&mut ctx);
        if self.hooks.game.location().is_some() {
            self.hooks.game.leave_location(&mut ctx);
            // `menus` rev 14 §2.6 "Session end": the panes the leave closes, at this (the `quit`) tick.
            self.hooks.menus.session_end(&mut ctx);
        }
        self.hooks.audio.stop_all(&mut ctx);
        self.hooks.game.shutdown(&mut ctx);
        // `masquerade.ini` in the order of config §3: `[mixer]`, `[gameOptions]`, `[render]`, `[renderCustom]`.
        self.hooks.menus.shutdown(&mut ctx);
    }
}
