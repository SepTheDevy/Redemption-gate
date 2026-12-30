//! Preferences are independent of character progress. Only verified display
//! changes are saved. Camera, HUD and pointer share a single aspect ratio.
use super::{
    canvas::*,
    ui::screen::{Wishes, place},
    *,
};
use render::device::VSync;
use serde::{Deserialize, Serialize};
use vtm_platform::window::{DisplayMode, Window};

pub(super) const TABS: [&str; 6] = ["All", "Moves", "Powers", "Items", "Defense", "Custom"];
pub(super) const SIZES: [(u32, u32); 5] = [
    (960, 540),
    (1280, 720),
    (1600, 900),
    (1920, 1080),
    (2560, 1440),
];
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Mode {
    #[default]
    Windowed,
    Borderless,
    Fullscreen,
}
impl Mode {
    pub fn from_args(args: &[String]) -> Option<Self> {
        args.iter().rev().find_map(|s| match s.as_str() {
            "--windowed" => Some(Self::Windowed),
            "--borderless" => Some(Self::Borderless),
            "--fullscreen" => Some(Self::Fullscreen),
            _ => None,
        })
    }
    /// The mode at a place of the settings window.
    pub fn at(n: i32) -> Option<Self> {
        let all = [Self::Windowed, Self::Borderless, Self::Fullscreen];
        all.get(usize::try_from(n).ok()?).copied()
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Windowed => "Windowed",
            Self::Borderless => "Borderless",
            Self::Fullscreen => "Fullscreen",
        }
    }
    pub fn native(self) -> DisplayMode {
        match self {
            Self::Windowed => DisplayMode::Windowed,
            Self::Borderless => DisplayMode::Fullscreen,
            Self::Fullscreen => DisplayMode::Exclusive,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Adjust {
    RayTracing(u32),
    Dlss(u32),
    Hd(bool),
    Sync(VSync),
    /// How fast the turns of others run.
    Foes(usize),
    Rows(i32),
    Scale(i32),
    Pixels(usize, i32),
    ResetSizes,
    Page(i32),
    Lock,
    Zoom(i32),
    /// The small map turns with the camera, or north stays up.
    MapTurn,
    Objective,
    /// Shows or hides a part of the main screen.
    Part(place::Part),
    /// Portrait and End Turn change their sides.
    Swap,
    LogSize(place::LogSize),
    /// The first click on a foe shows the strike, the second does it.
    Confirm,
    /// The names over things stay on without the key.
    Names,
    Reset,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(super) struct Settings {
    pub audio: menu::Audio,
    pub double_health: bool,
    pub exploding: bool,
    pub level: Level,
    pub mode: Mode,
    pub window: usize,
    pub ray_tracing: u32,
    pub dlss: u32,
    pub world_detail: usize,
    pub hd_textures: bool,
    /// A place in `VSync::ALL`.
    pub sync: usize,
    /// Percent of the usual size, see [`Settings::sizes`].
    pub interface_size: u32,
    pub text_size: u32,
    /// How the new main screen is arranged.
    pub screen: Wishes,
    /// A place in `pace::SPEEDS`.
    pub foes: usize,
    pub rows: i32,
    pub scale: usize,
    pub pitch_px: i32,
    pub portrait_px: i32,
    pub figure_px: i32,
    pub initiative_px: i32,
    pub badge_px: i32,
    pub tab: usize,
    pub locked: bool,
    pub cuts: [i32; 2],
    pub zoom: usize,
    /// The small map turns with the camera.
    pub map_turns: bool,
    pub objective: bool,
    /// The first press on a foe shows the strike, the second does it.
    pub confirm: bool,
    /// Names over everything that can be used, without holding a key.
    pub names: bool,
    pub log: bool,
    pub log_size: [i32; 2],
    /// What the new screen and the new windows read.
    #[serde(flatten)]
    pub taste: ui::settings::Taste,
    #[serde(skip_serializing)]
    pub order: Option<[Vec<usize>; 6]>,
    #[serde(deserialize_with = "bar::read_slots")]
    pub slots: [Vec<bar::Tile>; 5],
    /// What the player calls his own combined moves.
    pub own_names: Vec<(series::Series, String)>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Windowed,
            audio: menu::Audio::default(),
            double_health: false,
            exploding: true,
            level: Level::Standard,
            window: 1,
            ray_tracing: 3,
            dlss: 2,
            world_detail: 0,
            hd_textures: true,
            sync: 0,
            interface_size: 100,
            text_size: 100,
            screen: Wishes::default(),
            foes: 0,
            rows: 2,
            scale: 0,
            pitch_px: 0,
            portrait_px: 124,
            figure_px: 60,
            initiative_px: 56,
            badge_px: 22,
            tab: 0,
            locked: true,
            cuts: [5, 10],
            zoom: 1,
            map_turns: false,
            objective: true,
            confirm: false,
            names: false,
            log: false,
            log_size: [346, 155],
            taste: Default::default(),
            order: None,
            slots: bar::defaults(),
            own_names: Vec::new(),
        }
    }
}
impl Settings {
    pub fn load(dir: Option<&std::path::Path>) -> Self {
        let file = dir.map(|d| d.join("interface.json"));
        let Some(bytes) = file.as_deref().and_then(|f| saver::read(f).ok()) else {
            return Self::default();
        };
        let mut s = serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            log::warn!("interface.json: {e}. What can be read is kept.");
            if let Some(f) = &file {
                let _ = std::fs::write(f.with_extension("unreadable.json"), &bytes);
            }
            Self::salvage(&bytes)
        });
        s.sanitize();
        s
    }
    /// The settings of a damaged file, or of a build that knows more: a value
    /// that cannot be read costs only itself.
    fn salvage(bytes: &[u8]) -> Self {
        let Ok(serde_json::Value::Object(all)) = serde_json::from_slice(bytes) else {
            return Self::default();
        };
        let mut kept = serde_json::Map::new();
        for (name, value) in all {
            kept.insert(name.clone(), value);
            if serde_json::from_value::<Self>(kept.clone().into()).is_err() {
                kept.remove(&name);
            }
        }
        serde_json::from_value(kept.into()).unwrap_or_default()
    }
    pub fn sanitize(&mut self) {
        self.audio.sanitize();
        self.ray_tracing = render::device::RayTracing::new(self.ray_tracing).step();
        self.dlss = vtm_formats::config::dlss_step(self.dlss);
        self.world_detail = self.world_detail.min(3);
        self.sync = self.sync.min(VSync::ALL.len() - 1);
        self.foes = self.foes.min(pace::SPEEDS.len() - 1);
        self.taste.sanitize();
        self.rows = self.rows.clamp(2, 4);
        self.scale = self.scale.min(2);
        self.sanitize_sizes();
        self.interface_size = percent(self.interface_size, INTERFACE_SIZE);
        self.text_size = percent(self.text_size, TEXT_SIZE);
        self.zoom = self.zoom.min(3);
        self.window = self.window.min(SIZES.len() - 1);
        self.tab = self.tab.min(TABS.len() - 1);
        let max = self.columns();
        self.cuts[0] = self.cuts[0].clamp(2, max - 4);
        self.cuts[1] = self.cuts[1].clamp(self.cuts[0] + 2, max - 2);
        self.validate_bar();
    }
    pub fn pitch(&self) -> i32 {
        if self.pitch_px == 0 {
            [40, 47, 56][self.scale]
        } else {
            self.pitch_px
        }
    }
    pub fn columns(&self) -> i32 {
        (568 / self.pitch()).clamp(10, 14)
    }
    pub fn bar_top(&self) -> i32 {
        676 - self.scale as i32 * 3 - self.rows * self.pitch()
    }
    /// The height of the log. Older builds only know whether it is open.
    pub fn open_log(&mut self, size: place::LogSize) {
        self.screen.log = size;
        self.log = size != place::LogSize::Shut;
    }
    pub fn log_rect(&self, top: i32) -> Box2 {
        let [w, h] = self.log_size;
        let y = (top - 10 - h).max(237);
        [1265 - w, y, w, top - 10 - y]
    }
    pub fn reset_widths(&mut self) {
        self.cuts = [[5, 10], [5, 9], [4, 7]][self.scale];
    }
}
#[derive(Default, Debug)]
pub(super) struct Display {
    pub request: Option<Mode>,
    pub pixels: (u32, u32),
    pub message: String,
    pub rt_available: bool,
    pub rt_drawn: u32,
    pub dlss_available: bool,
    pub dlss_drawn: u32,
    pub dlss_input: Option<(u32, u32)>,
    pub hd_available: bool,
    pub hd_drawn: bool,
    /// The choices of `VSync::ALL` this display offers.
    pub syncs: [bool; 4],
}
/// Smallest, largest and one step of the two sizes a player can choose.
pub(super) const INTERFACE_SIZE: [u32; 3] = [80, 200, 10];
pub(super) const TEXT_SIZE: [u32; 3] = [100, 150, 10];
fn percent(v: u32, [least, most, step]: [u32; 3]) -> u32 {
    (v.clamp(least, most) + step / 2) / step * step
}
/// The first windows are laid out for this many units.
pub(super) const DESIGN: (u32, u32) = SIZE;
/// Retain the game's 1280 by 720 design area and grow the canvas on the
/// longer axis. All input, projections, anchors and tooltip limits use it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Layout {
    /// The screen in units.
    pub size: (u32, u32),
    pub dx: i32,
    pub dy: i32,
    pub pixels: (u32, u32),
    /// Pixels for one unit.
    pub scale: f32,
}
impl Layout {
    /// The size of a unit for the chosen percentage. A window that is open
    /// and needs `least` units gets them, whatever was chosen.
    pub fn fit((w, h): (u32, u32), percent: u32, least: (u32, u32)) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        let (a, b) = (f64::from(w), f64::from(h));
        let side = |n: u32| f64::from(n.max(1));
        let usual = (a / side(DESIGN.0)).min(b / side(DESIGN.1));
        let scale = (usual * f64::from(percent) / 100.)
            .min(a / side(least.0))
            .min(b / side(least.1));
        let long = |v: f64| ((v / scale).round() as u32).max(1);
        let size = (long(a), long(b));
        Self {
            size,
            dx: size.0 as i32 - DESIGN.0 as i32,
            dy: size.1 as i32 - DESIGN.1 as i32,
            pixels: (w, h),
            scale: scale as f32,
        }
    }
    /// The pointer in pixels, from its place in the picture (0 to 1). Every
    /// place of the pointer in the interface comes from here.
    pub fn pointer(self, (x, y): (f32, f32)) -> [f32; 2] {
        // The way there costs some digits. Without rounding the first pixel
        // of a button would now and then belong to its neighbour.
        let exact = |v: f32, side: u32| (v * side as f32 * 64.).round() / 64.;
        [exact(x, self.pixels.0), exact(y, self.pixels.1)]
    }
    pub fn center(self) -> Point {
        (self.dx / 2, self.dy / 2)
    }
    pub fn bar(self, (x, y): Point) -> Point {
        (x - self.dx / 2, y - self.dy)
    }
    pub fn right(self, (x, y): Point) -> Point {
        (x - self.dx, y - self.dy)
    }
    pub fn middle(self, (x, y): Point) -> Point {
        (x - self.dx / 2, y - self.dy / 2)
    }
    pub fn virtual_point(self, (x, y): Point) -> (f32, f32) {
        (
            x as f32 * 640. / self.size.0 as f32,
            y as f32 * 480. / self.size.1 as f32,
        )
    }
}
impl Gate {
    pub(crate) fn ray_tracing(&self) -> u32 {
        self.settings.ray_tracing
    }

    pub(crate) fn report_ray_tracing(&mut self, available: bool, drawn: u32) {
        self.display.rt_available = available;
        self.display.rt_drawn = drawn;
    }

    pub(crate) fn dlss(&self) -> u32 {
        self.settings.dlss
    }

    pub(crate) fn hd_textures(&self) -> bool {
        self.settings.hd_textures
    }

    pub(crate) fn report_image_quality(
        &mut self,
        dlss_available: bool,
        dlss: u32,
        input: Option<(u32, u32)>,
        hd_available: bool,
        hd: bool,
    ) {
        self.display.dlss_available = dlss_available;
        self.display.dlss_drawn = dlss;
        self.display.dlss_input = input;
        self.display.hd_available = hd_available;
        self.display.hd_drawn = hd;
    }

    /// Keep full-size colour, depth and picking. Change the light passes only.
    pub(crate) fn fast_lighting(&self) -> bool {
        self.settings.world_detail == 3
            && self.display.dlss_drawn == 0
            && self.display.rt_drawn == 0
    }

    /// The two speed presets target a regular 60 Hz even on ProMotion.
    pub(crate) fn pace_camera(&self, scaled: bool) -> bool {
        cfg!(target_os = "macos")
            && self.settings.sync == VSync::On as usize
            && (self.fast_lighting() || (self.settings.world_detail == 2 && scaled))
    }

    /// Limit expensive world lighting by pixel count. Keep the viewport, picking,
    /// text and interface in the original coordinate system.
    pub(crate) fn world_resolution(&self) -> Option<(u32, u32)> {
        if self.display.dlss_drawn != 0 || self.display.rt_drawn != 0 {
            return None;
        }
        let budget = match self.settings.world_detail {
            1 => 2_073_600.,
            2 => 1_140_000.,
            _ => return None,
        };
        let (w, h) = self.target_size();
        let scale = (budget / (f64::from(w) * f64::from(h))).sqrt();
        let edge = |n| (f64::from(n) * scale).round().max(1.) as u32;
        (scale < 1.).then(|| (edge(w), edge(h)))
    }

    pub(crate) fn target_size(&self) -> (u32, u32) {
        let (w, h) = self.display.pixels;
        if w == 0 || h == 0 {
            return SIZE;
        }
        // Keep extreme dragged window shapes usable without allocating a
        // huge virtual image. Ordinary, 16:10 and ultrawide use every pixel.
        (w.min(h.saturating_mul(32) / 9).max(1), h.min(w).max(1))
    }
    pub(super) fn layout(&self) -> Layout {
        Layout::fit(
            self.target_size(),
            self.settings.interface_size,
            self.room(),
        )
    }
    /// The units that what is open now needs at least.
    fn room(&self) -> (u32, u32) {
        DESIGN
    }
    /// The interface size that is possible with what is open now.
    pub(super) fn shown_percent(&self) -> u32 {
        let whole = Layout::fit(self.target_size(), 100, DESIGN);
        (self.layout().scale / whole.scale * 100.).round() as u32
    }
    /// What a frame of the interface is drawn for.
    pub(super) fn screen(&self, pointer: (f32, f32)) -> canvas::View {
        let layout = self.layout();
        let percent = self.settings.interface_size;
        canvas::View {
            size: layout.pixels,
            scale: layout.scale,
            free: Layout::fit(layout.pixels, percent, (1, 1)).scale,
            text: self.settings.text_size as f32 / 100.,
            pointer: layout.pointer(pointer),
        }
    }
    pub(super) fn save_interface(&mut self) {
        if let Some(dir) = &self.saves {
            let mut settings = self.settings.clone();
            if let Some(shown) = self.ui.screen.windows.settings.unanswered() {
                (settings.mode, settings.window) = shown;
            }
            saver::put(&dir.join("interface.json"), saver::When::Soon, move || {
                saver::bytes(&settings)
            });
        }
    }
    pub(super) fn apply_window(
        &mut self,
        w: &mut Window,
        mode: Mode,
        strict: bool,
    ) -> Result<(), String> {
        let (width, height) = w.fit_window(SIZES[self.settings.window]);
        let mut error = None;
        let mut actual = None;
        for m in [mode, Mode::Borderless, Mode::Windowed] {
            if m != mode && mode == Mode::Windowed {
                continue;
            }
            match w.set_resolution(width, height, m.native()) {
                Ok(()) if w.actual_mode() == m.native() => {
                    if m == Mode::Windowed {
                        w.centre_window();
                    }
                    actual = Some(m);
                    break;
                }
                result => {
                    let msg = format!(
                        "{} unavailable. {}",
                        m.name(),
                        result.err().map(|e| e.to_string()).unwrap_or_default()
                    );
                    log::warn!("{msg}");
                    if strict {
                        return Err(msg);
                    }
                    error = Some(msg);
                }
            }
        }
        let current = actual.ok_or("Could not restore a usable display mode")?;
        self.settings.mode = current;
        let (x, y) = w.pixel_size();
        self.display.pixels = (x, y);
        self.display.message = if let Some(msg) = error {
            format!("Using {}. {msg}", current.name())
        } else if self.new_screen() {
            // The window of the settings shows both all the time.
            String::new()
        } else {
            format!("{}   /   {x} x {y}   /   Settings saved", current.name())
        };
        if self.panel == Panel::World {
            self.note = self.display.message.clone();
        }
        log::info!(
            "Display {}. SDL {:?}  window {:?}  output {x}x{y}",
            current.name(),
            w.actual_mode(),
            w.size()
        );
        self.save_interface();
        Ok(())
    }
    pub(super) fn adjust(&mut self, a: Adjust) {
        // The keys that made the old bar bigger make all of the new screen so.
        if let Adjust::Scale(n) = a
            && self.new_screen()
        {
            self.step_setting("interface_size", n);
            self.size_to_room();
            return;
        }
        let s = &mut self.settings;
        match a {
            Adjust::RayTracing(step) => {
                if !self.display.rt_available {
                    return;
                }
                s.ray_tracing = step;
                self.display.message.clear();
            }
            Adjust::Dlss(step) => {
                if !self.display.dlss_available {
                    return;
                }
                s.dlss = step;
                self.display.message.clear();
            }
            Adjust::Hd(enabled) => {
                if !self.display.hd_available {
                    return;
                }
                if s.hd_textures != enabled {
                    s.hd_textures = enabled;
                    self.hud.views.refresh_portraits();
                }
                self.display.message.clear();
            }
            Adjust::Sync(sync) => {
                s.sync = sync as usize;
                self.display.message.clear();
            }
            Adjust::Foes(speed) => s.foes = speed,
            Adjust::Rows(n) => s.rows += n,
            Adjust::Scale(n) => {
                let scale = (s.scale as i32 + n).clamp(0, 2) as usize;
                if s.pitch_px != 0 || scale != s.scale {
                    s.pitch_px = 0;
                    s.scale = scale;
                    s.reset_widths();
                }
            }
            Adjust::Pixels(i, n) => {
                self.menu.selection = i;
                if n == 0 {
                    return;
                }
                s.resize(i, n);
            }
            Adjust::ResetSizes => s.reset_sizes(),
            Adjust::Page(n) => {
                let pages = self.hud.pages.max(1);
                self.hud.page = (self.hud.page as i32 + n).rem_euclid(pages as i32) as usize;
                return;
            }
            Adjust::Lock => s.locked = !s.locked,
            Adjust::Zoom(n) => s.zoom = (s.zoom as i32 + n).clamp(0, 3) as usize,
            Adjust::MapTurn => s.map_turns = !s.map_turns,
            Adjust::Objective => s.objective = !s.objective,
            Adjust::Part(part) => s.screen.toggle(part),
            Adjust::Swap => s.screen.swapped = !s.screen.swapped,
            Adjust::LogSize(size) => s.open_log(size),
            Adjust::Confirm => s.confirm = !s.confirm,
            Adjust::Names => s.names = !s.names,
            Adjust::Reset => {
                *s = Settings {
                    mode: s.mode,
                    window: s.window,
                    ray_tracing: s.ray_tracing,
                    dlss: s.dlss,
                    world_detail: s.world_detail,
                    hd_textures: s.hd_textures,
                    sync: s.sync,
                    foes: s.foes,
                    audio: s.audio,
                    double_health: s.double_health,
                    exploding: s.exploding,
                    level: s.level,
                    interface_size: s.interface_size,
                    text_size: s.text_size,
                    confirm: s.confirm,
                    names: s.names,
                    screen: Wishes {
                        tip_delay: s.screen.tip_delay,
                        ..Default::default()
                    },
                    taste: s.taste.clone(),
                    ..Default::default()
                };
                self.display.message =
                    "Restored the original layout. Your keyboard assignments are unchanged.".into();
            }
        }
        if matches!(
            a,
            Adjust::Rows(_)
                | Adjust::Scale(_)
                | Adjust::Pixels(0, _)
                | Adjust::ResetSizes
                | Adjust::Reset
        ) {
            self.hud.page = 0;
        }
        self.hud.moving = None;
        self.hud.resize = None;
        self.hud.log_scroll = 0;
        s.sanitize();
        self.blood_bar();
        self.save_interface();
    }
    pub(super) fn display_panel(&self, c: &mut Canvas) {
        let s = &self.settings;
        c.panel([174, 23, 932, 674]);
        c.txt(219, 87, "Display and interface", SILVER, DISPLAY);
        c.button(
            [717, 55, 196, 40],
            "Interface",
            Action::Open(Panel::HudSize),
            false,
        );
        c.button([933, 55, 125, 40], "Back", Action::Close, false);
        c.line((220, 107), (1060, 107), RIM);
        c.txt(220, 144, "Screen mode", IVORY, TITLE);
        for (i, m) in [Mode::Windowed, Mode::Borderless, Mode::Fullscreen]
            .into_iter()
            .enumerate()
        {
            let r = [450 + 204 * i as i32, 119, 198, 39];
            c.button(r, m.name(), Action::Screen(m), s.mode == m);
            c.tooltip(
                r,
                m.name(),
                vec![
                    match m {
                        Mode::Windowed => "Resize from a window edge or choose a size below.",
                        Mode::Borderless => {
                            "Use the desktop without a frame. Keep the desktop mode."
                        }
                        Mode::Fullscreen => {
                            "Use an exclusive mode matching the desktop resolution."
                        }
                    }
                    .into(),
                ],
            );
        }
        let (w, h) = self.display.pixels;
        c.txt(222, 183, &format!("Output    {w} x {h}"), MINT, BODY);
        c.txt(
            452,
            183,
            &format!(
                "{}   Fullscreen        {}   Borderless",
                self.keys.name(Bind::Fullscreen),
                self.keys.name(Bind::Borderless)
            ),
            DIM,
            BODY,
        );
        c.txt(220, 228, "Window size", IVORY, TITLE);
        for (i, (w, h)) in SIZES.iter().enumerate() {
            c.button(
                [450 + 123 * i as i32, 202, 118, 39],
                &format!("{w} x {h}"),
                Action::WindowSize(i),
                i == s.window,
            );
        }
        c.line((220, 252), (1060, 252), EDGE);
        c.txt(220, 289, "Hotbar rows", IVORY, TITLE);
        c.txt(220, 341, "Icons and tabs", IVORY, TITLE);
        for n in 0..3 {
            let x = 450 + 204 * n;
            c.button(
                [x, 263, 198, 39],
                &(n + 2).to_string(),
                Action::Adjust(Adjust::Rows(n + 2 - s.rows)),
                s.rows == n + 2,
            );
            c.button(
                [x, 315, 198, 39],
                ["Standard", "Large", "Extra large"][n as usize],
                Action::Adjust(Adjust::Scale(n - s.scale as i32)),
                s.scale as i32 == n && s.pitch_px == 0,
            );
        }
        c.txt(220, 396, "Layout", IVORY, TITLE);
        c.button(
            [450, 370, 117, 39],
            if s.locked { "Locked" } else { "Editing" },
            Action::Adjust(Adjust::Lock),
            s.locked,
        );
        c.button(
            [572, 370, 117, 39],
            if s.objective {
                "Objective on"
            } else {
                "Objective off"
            },
            Action::Adjust(Adjust::Objective),
            s.objective,
        );
        c.button(
            [816, 370, 117, 39],
            if s.confirm { "Two clicks" } else { "One click" },
            Action::Adjust(Adjust::Confirm),
            s.confirm,
        );
        c.button(
            [938, 370, 117, 39],
            if s.names { "Names on" } else { "Names off" },
            Action::Adjust(Adjust::Names),
            s.names,
        );
        c.button(
            [694, 370, 117, 39],
            if s.log {
                "Rolls visible"
            } else {
                "Rolls hidden"
            },
            Action::ToggleLog,
            s.log,
        );
        c.txt(220, 449, "Ray tracing", IVORY, TITLE);
        let rt = self.display.rt_drawn;
        let levels = ["Off", "Shadows", "Lights", "High", "Ultra"];
        if self.display.rt_available {
            for (i, label) in levels.iter().enumerate() {
                let r = [450 + 123 * i as i32, 423, 118, 39];
                c.button(
                    r,
                    label,
                    Action::Adjust(Adjust::RayTracing(i as u32)),
                    rt == i as u32,
                );
                c.tooltip(
                    r,
                    format!("Ray tracing   /   {label}"),
                    vec![
                        [
                            "Keep world lighting and contact shadows without rays.",
                            "Trace shadows cast by actors and objects.",
                            "Trace shadows and dynamic lights.",
                            "Trace occlusion beyond the camera’s view.",
                            "Add reflections and a second shadow ray per sample.",
                        ][i]
                            .into(),
                    ],
                );
            }
        } else {
            c.txt(
                451,
                449,
                "Off    /    Ray tracing unavailable in this session.",
                DIM,
                BODY,
            );
        }
        c.tooltip(
            [450, 370, 198, 39],
            "Hotbar layout",
            vec!["Unlock to drag dividers or fill an empty middle slot.".into()],
        );
        c.txt(220, 499, "NVIDIA DLSS", IVORY, TITLE);
        let modes = ["Off", "DLAA", "Quality", "Balanced", "Performance"];
        let dlss = self.display.dlss_drawn;
        if self.display.dlss_available {
            for (i, label) in modes.iter().enumerate() {
                let r = [450 + 123 * i as i32, 473, 118, 39];
                c.button(
                    r,
                    label,
                    Action::Adjust(Adjust::Dlss(i as u32)),
                    dlss == i as u32,
                );
                c.tooltip(
                    r,
                    format!("NVIDIA   /   {label}"),
                    vec![
                        [
                            "Render the scene at output resolution without DLSS.",
                            "Smooth edges at native resolution.",
                            "Upscale the 3D scene while keeping fine detail.",
                            "Trade a little more detail for speed.",
                            "Use the lowest internal resolution for more speed.",
                        ][i]
                            .into(),
                    ],
                );
            }
        } else {
            c.txt(
                451,
                499,
                "Native    /    DLSS unavailable in this session.",
                DIM,
                BODY,
            );
        }
        c.txt(220, 549, "Textures", IVORY, TITLE);
        if self.display.hd_available {
            for (i, label) in ["Original", "Neural HD"].iter().enumerate() {
                let r = [450 + 204 * i as i32, 523, 198, 39];
                c.button(
                    r,
                    label,
                    Action::Adjust(Adjust::Hd(i == 1)),
                    self.display.hd_drawn == (i == 1),
                );
                c.tooltip(
                    r,
                    *label,
                    vec![
                        if i == 0 {
                            "Use the original textures from the game archives."
                        } else {
                            "Use the installed HD pack wherever a match exists."
                        }
                        .into(),
                    ],
                );
            }
        } else {
            c.txt(
                451,
                549,
                "Original    /    No HD texture pack loaded.",
                DIM,
                BODY,
            );
        }
        self.sync_choice(c);
        self.foes_choice(c);
        c.line((220, 579), (1060, 579), EDGE);
        let reset = [221, 598, 210, 41];
        c.button(
            reset,
            "Reset HUD layout",
            Action::Adjust(Adjust::Reset),
            false,
        );
        c.tooltip(
            reset,
            "Reset HUD layout",
            vec![
                "Restores the starting powers, item order, sizes and dividers.".into(),
                "Keeps your graphics, controls and campaign rules.".into(),
            ],
        );
        c.center(
            748,
            624,
            &c.fit(
                if self.display.message.is_empty() {
                    "Changes are saved automatically."
                } else {
                    &self.display.message
                },
                BODY,
                601,
            ),
            MINT,
            BODY,
        );
        let render_size = self
            .display
            .dlss_input
            .map_or_else(String::new, |(iw, ih)| {
                if (iw, ih) == (w, h) {
                    format!("   {iw} x {ih}")
                } else {
                    format!("   {iw} x {ih}  to  {w} x {h}")
                }
            });
        c.center(
            640,
            666,
            &format!(
                "Active    /    RT {}    /    {}{render_size}    /    {}",
                levels[rt as usize],
                [
                    "Native",
                    "DLAA",
                    "DLSS Quality",
                    "DLSS Balanced",
                    "DLSS Performance"
                ][dlss as usize],
                if self.display.hd_drawn {
                    "Neural HD"
                } else {
                    "Original textures"
                }
            ),
            SILVER,
            BODY,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anchors_and_targets_round_trip_at_desktop_aspects() {
        for (physical, logical) in [
            ((1920, 1080), (1280, 720)),
            ((2560, 1600), (1280, 800)),
            ((1024, 768), (1280, 960)),
            ((3360, 1440), (1680, 720)),
            ((5120, 1440), (2560, 720)),
        ] {
            let l = Layout::fit(physical, 100, DESIGN);
            assert_eq!(l.size, logical);
            let (mx, my) = l.center();
            assert_eq!(l.middle((640 + mx, 360 + my)), (640, 360));
            assert_eq!(l.bar((913 + mx, 684 + l.dy)), (913, 684));
            assert_eq!(l.right((1200 + l.dx, 607 + l.dy)), (1200, 607));
            assert_eq!(
                l.virtual_point((logical.0 as i32 / 2, logical.1 as i32 / 2)),
                (320., 240.)
            );
        }
    }
    #[test]
    fn layout_limits_keep_the_hud_on_screen() {
        for scale in 0..=3 {
            for rows in 0..=6 {
                let mut s = Settings {
                    rows,
                    scale,
                    cuts: [-34, 430],
                    log_size: [i32::MAX, i32::MAX],
                    ..Default::default()
                };
                s.sanitize();
                let [a, b] = s.cuts;
                assert!(a >= 2 && b - a >= 2 && s.columns() - b >= 2);
                assert!(s.bar_top() >= 445 && s.bar_top() <= 600);
                let [_, y, _, h] = s.log_rect(s.bar_top());
                assert!(y >= 237 && h >= 104 && y + h < s.bar_top());
            }
        }
    }
    #[test]
    fn older_profiles_start_on_high_and_explicit_off_survives_reload() {
        let mut s: Settings = serde_json::from_str(r#"{"rows":3,"mode":"Borderless"}"#).unwrap();
        s.sanitize();
        assert_eq!((s.rows, s.mode, s.ray_tracing), (3, Mode::Borderless, 3));
        s.ray_tracing = 0;
        let s: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(s.ray_tracing, 0);
    }

    #[test]
    fn a_chosen_size_never_takes_the_room_a_window_needs() {
        let scale = |size, percent, least| Layout::fit(size, percent, least).scale;
        assert_eq!(scale((2560, 1440), 100, DESIGN), 2.);
        assert_eq!(scale((2560, 1440), 80, DESIGN), 1.6);
        assert_eq!(scale((2560, 1440), 200, DESIGN), 2.);
        assert_eq!(scale((2560, 1440), 150, (1, 1)), 3.);
        assert_eq!(scale((3840, 1440), 200, (960, 720)), 2.);
        let l = Layout::fit((2560, 1440), 80, DESIGN);
        assert_eq!((l.size, l.dx, l.dy), ((1600, 900), 320, 180));
        // Between two pixels the pointer keeps its place.
        assert_eq!(l.pointer((0.25 + 1. / 8192., 0.5)), [640.3125, 720.]);
        assert!(Layout::fit((0, 0), 100, (0, 0)).scale > 0.);
    }
    #[test]
    fn sizes_start_at_a_hundred_and_stay_on_their_steps() {
        let read = |text: &str| {
            let mut s: Settings = serde_json::from_str(text).unwrap();
            s.sanitize();
            (s.interface_size, s.text_size)
        };
        assert_eq!(read(r#"{"rows":3}"#), (100, 100));
        assert_eq!(read(r#"{"interface_size":0,"text_size":7}"#), (80, 100));
        assert_eq!(
            read(r#"{"interface_size":4294967295,"text_size":999}"#),
            (200, 150)
        );
        assert_eq!(
            read(r#"{"interface_size":117,"text_size":144}"#),
            (120, 140)
        );
    }

    #[test]
    fn modes_have_distinct_native_requests() {
        assert_ne!(Mode::Fullscreen.native(), Mode::Borderless.native());
        assert_ne!(Mode::Borderless.native(), Mode::Windowed.native());
        assert_eq!(
            Mode::from_args(&["--borderless".into(), "--windowed".into()]),
            Some(Mode::Windowed)
        );
        let mut s: Settings =
            serde_json::from_str(r#"{"order":[[1,2,2,999,1,3],[],[],[],[],[]]}"#).unwrap();
        s.sanitize();
        assert!(s.order.is_none());
        assert!(s.slots[0].starts_with(&[
            bar::Tile::Skill(Plan::Single(Attack::Head)),
            bar::Tile::Skill(Plan::Single(Attack::Great)),
            bar::Tile::Skill(Plan::Single(Attack::Shot)),
        ]));
        assert_eq!(s.rows, 2);
    }
}
