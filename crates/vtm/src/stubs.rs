//! Placeholder subsystems for the hook points of [`crate::hooks`], used until the batches that own them land:
//! no start-up videos (as if the first video could not be opened, §6.3), a main menu that is only an open pane, a
//! game that records the location it was asked to start without loading anything, silent audio, no presentation,
//! and a headless host.

use vtm_platform::input::Input;
use vtm_trace::dump::{Money, Party, Src};
use vtm_trace::scenario::Target;
use vtm_trace::writer::CheckpointData;

use crate::hooks::{
    Audio, Capture, CodexCall, Ctx, Game, Host, HostState, Location, LocationRequest, Menus,
    Presenter, StartupVideos, VideoFrame,
};

/// No start-up video can be played (m3-c-boot replaces this).
#[derive(Debug, Default)]
pub struct NoVideos;

impl StartupVideos for NoVideos {
    fn begin(&mut self, _ctx: &mut Ctx) -> bool {
        false
    }

    fn frame(&mut self, _ctx: &mut Ctx) -> VideoFrame {
        VideoFrame {
            presented: false,
            finished: true,
        }
    }
}

/// The main-menu pane only (m3-c-ui replaces this): `mainmenu` opens and closes, nothing else.
#[derive(Debug, Default)]
pub struct MainMenuOnly {
    open: bool,
}

impl Menus for MainMenuOnly {
    fn open_main_menu(&mut self, ctx: &mut Ctx, _first: bool) {
        if !self.open {
            self.open = true;
            ctx.events.pane(ctx.t, Src::Engine, true, "mainmenu");
        }
    }

    fn close_main_menu(&mut self, ctx: &mut Ctx) {
        if self.open {
            self.open = false;
            ctx.events.pane(ctx.t, Src::Engine, false, "mainmenu");
        }
    }

    fn main_menu_open(&self) -> bool {
        self.open
    }

    fn update(&mut self, _ctx: &mut Ctx) {}

    fn pauses_game(&self) -> bool {
        false
    }

    fn covers_game(&self) -> bool {
        false
    }

    fn open_panes(&self) -> Vec<String> {
        if self.open {
            vec!["mainmenu".into()]
        } else {
            Vec::new()
        }
    }

    fn pane_open(&self, layout_file: &str) -> bool {
        self.open && layout_file.eq_ignore_ascii_case("mainmenu.nui")
    }

    fn resolve_target(&self, _target: &Target) -> Option<(f32, f32)> {
        None
    }

    fn cursor_carries_item(&self) -> bool {
        false
    }

    fn answer_list_shown(&self) -> bool {
        false
    }
}

/// The file stem of a data file name, lowercased.
pub fn stem(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let s = base.rsplit_once('.').map_or(base, |(s, _)| s);
    s.to_ascii_lowercase()
}

/// A game without modules (the m4 batches replace this): a developer start makes its level and scene current
/// without loading them; other location requests fail.
#[derive(Debug, Default)]
pub struct NoWorld {
    location: Option<Location>,
}

impl Game for NoWorld {
    fn module_start(&mut self, _ctx: &mut Ctx) {}

    fn start_location(&mut self, _ctx: &mut Ctx, request: &LocationRequest) -> bool {
        match request {
            LocationRequest::DeveloperStart { level, scene } => {
                self.location = Some(Location {
                    chronicle: None,
                    level: Some(stem(level)),
                    scene: Some(stem(scene)),
                });
                true
            }
            _ => false,
        }
    }

    fn leave_location(&mut self, _ctx: &mut Ctx) {
        self.location = None;
    }

    fn update(&mut self, _ctx: &mut Ctx) {}

    fn paused(&self) -> bool {
        false
    }

    fn chronicle_running(&self) -> bool {
        false
    }

    fn location(&self) -> Option<Location> {
        self.location.clone()
    }

    fn conversation(&self) -> Option<String> {
        None
    }

    fn codex_call(&mut self, _ctx: &mut Ctx, call: &CodexCall) -> Result<Option<i64>, String> {
        Err(format!(
            "{}.{}: no script VM in this build",
            call.class, call.method
        ))
    }

    fn checkpoint_state(&mut self, data: &mut CheckpointData) {
        // No world: an empty party and no gold.
        data.party = Some(Party {
            cp: String::new(),
            slots: [None, None, None, None],
            members: Vec::new(),
        });
        data.money = Some(Money {
            cp: String::new(),
            gold: 0,
        });
    }

    fn shutdown(&mut self, _ctx: &mut Ctx) {}
}

/// No sound system.
#[derive(Debug, Default)]
pub struct Silent;

impl Audio for Silent {
    fn update(&mut self, _ctx: &mut Ctx) {}
    fn stop_all(&mut self, _ctx: &mut Ctx) {}
}

/// No presentation and no captures (m3-c-r2d replaces this).
#[derive(Debug, Default)]
pub struct NoPresenter;

impl Presenter for NoPresenter {
    fn captures(&self) -> bool {
        false
    }

    fn present(
        &mut self,
        _ctx: &mut Ctx,
        _picture: Option<&[u8]>,
        _want_capture: bool,
    ) -> Option<Capture> {
        None
    }
}

/// No window: always active, never closed.
#[derive(Debug, Default)]
pub struct Headless;

impl Host for Headless {
    fn pump(&mut self, _input: &mut Input, _time_ms: u32) -> HostState {
        HostState {
            close_requested: false,
            active: true,
        }
    }
}

/// The placeholder set.
pub fn placeholder_hooks() -> crate::hooks::Hooks {
    crate::hooks::Hooks {
        videos: Box::new(NoVideos),
        menus: Box::new(MainMenuOnly::default()),
        game: Box::new(NoWorld::default()),
        audio: Box::new(Silent),
        presenter: Box::new(NoPresenter),
        host: Box::new(Headless),
    }
}
