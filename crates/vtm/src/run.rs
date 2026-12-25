//! `vtm run`: one neutral scenario under test mode into a run directory.
//!
//! Start-up order (startup_loop §2): the scenario is read and checked; the game's command line is formed from the
//! scenario (`-window`, `-nocutscenes` for `videos: false`, `extra_args`, then the options given after `run`) and the
//! configuration read;
//! the window is created; the pinned clock takes its first reading; then the frame loop runs with the scenario driver
//! until `quit`, the shutdown follows, and the run directory is written.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use vtm_audio::openal::BusOutput;
use vtm_formats::config::{CommandLine, GameConfig};
use vtm_game::sequences::boot::{DataVideos, ffmpeg_from_dir};
use vtm_platform::cfg::{Profile, RegistryStore};
use vtm_platform::fs::GameFs;
use vtm_platform::fs::roots::DataRoots;
use vtm_platform::input::{Input, InputConfig};
use vtm_platform::time::{Clock, ClockPins, LocalTime};
use vtm_trace::dump::{FORMAT, Header, Producer, Side, Status, StreamName, VERSION};
use vtm_trace::scenario::{Scenario, Selector};
use vtm_trace::writer::{sha256_hex, write_run};

use render::device::{DeviceOptions, RenderDevice};
use render::surface::SurfaceView;
use render::wgpu_device::WgpuDevice;

use crate::clock::FrameClock;
use crate::data::GameData;
use crate::driver::{ScenarioDriver, run};
use crate::engine::Engine;
use crate::game::WorldGame;
use crate::hooks::{Hooks, Host, HostState, RunOptions};
use crate::menus::{EngineUiHost, UiMenus};
use crate::present::{Presenter2d, shared_draw};
use crate::scene3d::shared_scene;
use crate::sound::{GameAudio, SoundSystem};
use crate::stubs;
use crate::videos::StartupSequence;

/// Options of `vtm run`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunArgs {
    pub scenario: PathBuf,
    pub out: PathBuf,
    /// `--res WxH`: the frame buffer size (overrides the scenario's `display`).
    pub res: Option<(u32, u32)>,
    /// `--game DIR`: the game install (default `$VTM_GAME_DIR`, else the usual install path).
    pub game: Option<PathBuf>,
    /// `--headless`: no window.
    pub headless: bool,
    /// `--saves DIR`: the run's save tree is `DIR/SaveGames` on disk (the steps of `fs` §10.5, as `vtm play`),
    /// not an empty one in memory; for checking the files the engine writes (never the install's own folder).
    pub saves: Option<PathBuf>,
    /// `--game-folder DIR`: the run's game folder on disk (a pair runner's role folder, `mp harness` §4.1):
    /// its `SaveGames` is the save tree (as `--saves DIR`), its `Crypt` folder and the `[multiplayer]` section of its
    /// `masquerade.ini` are the multiplayer files; the run's other settings stay in its
    /// own configuration store.
    pub game_folder: Option<PathBuf>,
    /// `--dlss <0..4>` (developer option, `dlss` §8): DLSS for this run, which test mode otherwise treats as
    /// unavailable.
    pub dlss: Option<u32>,
    /// `--path fast|exact` (developer option, `fast path` §1): the world drawn with the fast path; default
    /// the exact path (goldens, recorded streams).
    pub fast_path: bool,
    /// Game options given on the command line after the engine switches (single `-`, cmdline).
    pub game_args: Vec<String>,
}

/// Usage text.
pub const USAGE: &str = "usage: vtm run --scenario <file> --out <dir> [--res WxH] [--game DIR] [--headless] [--saves DIR] [--game-folder DIR] [--path fast|exact] [game options]";

/// `--path fast|exact` (developer option of `vtm run` and `vtm bench`, `fast path` §1): whether the world
/// is drawn with the fast path.
pub fn parse_path(v: &str) -> Result<bool, String> {
    match v {
        "fast" => Ok(true),
        "exact" => Ok(false),
        _ => Err(format!("bad --path {v:?} (fast or exact)")),
    }
}

/// `WxH` with both sizes above 0.
pub fn parse_res(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.split_once(['x', 'X'])?;
    let (w, h) = (w.parse().ok()?, h.parse().ok()?);
    (w > 0 && h > 0).then_some((w, h))
}

/// Parses the arguments after `run`.
pub fn parse_args<S: AsRef<str>>(args: &[S]) -> Result<RunArgs, String> {
    let mut r = RunArgs::default();
    let (mut scenario, mut out) = (None, None);
    let mut it = args.iter().map(AsRef::as_ref);
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .map(str::to_string)
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match a {
            "--scenario" => scenario = Some(PathBuf::from(value(a)?)),
            "--out" => out = Some(PathBuf::from(value(a)?)),
            "--res" => {
                let v = value(a)?;
                // An empty value (the runner's template without --res) means the scenario's size.
                if !v.is_empty() {
                    r.res = Some(parse_res(&v).ok_or_else(|| format!("bad --res {v:?}"))?);
                }
            }
            "--game" => r.game = Some(PathBuf::from(value(a)?)),
            "--headless" => r.headless = true,
            "--saves" => r.saves = Some(PathBuf::from(value(a)?)),
            "--game-folder" => r.game_folder = Some(PathBuf::from(value(a)?)),
            "--dlss" => r.dlss = Some(parse_dlss(&value(a)?)?),
            "--path" => r.fast_path = parse_path(&value(a)?)?,
            _ if a.starts_with("--") => return Err(format!("unknown switch {a}")),
            _ => r.game_args.push(a.to_string()),
        }
    }
    r.scenario = scenario.ok_or("--scenario is required")?;
    r.out = out.ok_or("--out is required")?;
    Ok(r)
}

/// The game install directory.
pub fn game_dir(given: Option<&Path>) -> PathBuf {
    if let Some(p) = given {
        return p.to_path_buf();
    }
    if let Some(p) = std::env::var_os("VTM_GAME_DIR") {
        return PathBuf::from(p);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join("Games/Heroic/Vampire The Masquerade - Redemption")
}

/// The game's command line for a scenario (scenario_format §1.0, startup_loop §3): `-window` for a windowed
/// display, `-nocutscenes` for `videos: false`, then `extra_args`, then `extra`.
pub fn game_command_line(sc: &Scenario, extra: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    if sc.setup.display.windowed {
        parts.push("-window".into());
    }
    if !sc.setup.videos {
        parts.push("-nocutscenes".into());
    }
    parts.extend(sc.setup.extra_args.iter().cloned());
    parts.extend(extra.iter().cloned());
    parts.join(" ")
}

/// The test-mode clock settings of a scenario (scenario_format §3).
pub fn clock_pins(sc: &Scenario) -> Result<ClockPins, String> {
    let c = &sc.test_mode.clock;
    if !c.pinned {
        return Err("test_mode.clock.pinned must be true".into());
    }
    let ms_base =
        u32::try_from(c.ms_base).map_err(|_| format!("ms_base {} out of range", c.ms_base))?;
    let lt = parse_local_time(&c.local_time)
        .ok_or_else(|| format!("bad clock.local_time {:?}", c.local_time))?;
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    if DAYS.get(usize::from(lt.weekday)) != Some(&c.weekday.as_str()) {
        return Err(format!(
            "clock.weekday {:?} does not match {}",
            c.weekday, c.local_time
        ));
    }
    Ok(ClockPins {
        step_ms: c.step_ms,
        ms_base,
        local_time: lt,
    })
}

/// `YYYY-MM-DDTHH:MM:SS`.
fn parse_local_time(s: &str) -> Option<LocalTime> {
    let (date, time) = s.split_once('T')?;
    let d: Vec<&str> = date.split('-').collect();
    let h: Vec<&str> = time.split(':').collect();
    if d.len() != 3 || h.len() != 3 {
        return None;
    }
    let lt = LocalTime::new(
        d[0].parse().ok()?,
        d[1].parse().ok()?,
        d[2].parse().ok()?,
        h[0].parse().ok()?,
        h[1].parse().ok()?,
        h[2].parse().ok()?,
    );
    ((1..=12).contains(&lt.month)
        && (1..=31).contains(&lt.day)
        && lt.hour < 24
        && lt.minute < 60
        && lt.second < 60)
        .then_some(lt)
}

/// The configuration store of a test-mode run (scenario_format §3 "Configuration store", revision 6): a directory of
/// the run's own, outside the install, holding `masquerade.ini` and the emulated registry `vtmreg.ini`.
/// Every run starts from the same configuration, whatever the install's own `masquerade.ini` holds: `masquerade.ini`
/// with the values of the shipped file (written by the quit sequence from the defaults, which gives the shipped file
/// byte for byte, config §1, cfg §3.3) and the registry in the state of the GOG installation (the seed of cfg
/// §8.5, used when `vtmreg.ini` is absent). The directory is removed when the store is dropped, so no run changes the
/// configuration a later run starts from.
pub struct ConfigStore {
    dir: PathBuf,
    fs: GameFs,
    /// The directory is the run's own and removed with the store (test mode); `false` for the kept per-user store of
    /// `vtm play` ([`ConfigStore::open_kept`]).
    temporary: bool,
}

impl ConfigStore {
    /// A fresh, seeded store in a new directory under the system's temporary directory.
    pub fn create() -> Result<ConfigStore, String> {
        ConfigStore::create_in(&std::env::temp_dir())
    }

    /// A fresh, seeded store in a new directory under `parent`.
    pub fn create_in(parent: &Path) -> Result<ConfigStore, String> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        // The process id alone does not name a run: the pair runner's roles each run in a PID namespace of their own
        // over the same temporary directory, so two engine roles have the same id. The directory is made atomically
        // and a name already taken (another run's store, or one a crashed run left) is passed over, never removed.
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = loop {
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = parent.join(format!("vtm-config-{}-{stamp}-{n}", std::process::id()));
            match std::fs::create_dir(&dir) {
                Ok(()) => break dir,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("{}: {e}", dir.display())),
            }
        };
        let fs = GameFs::new(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let store = ConfigStore {
            dir,
            fs,
            temporary: true,
        };
        store.seed()?;
        Ok(store)
    }

    /// The kept store in `dir` (created when missing; seeded like a test-mode store only when it holds no
    /// `masquerade.ini` yet). Nothing is removed when it is dropped.
    pub fn open_kept(dir: &Path) -> Result<ConfigStore, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let fs = GameFs::new(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let store = ConfigStore {
            dir: dir.to_path_buf(),
            fs,
            temporary: false,
        };
        if !store.fs.exists("masquerade.ini") {
            store.seed()?;
        }
        Ok(store)
    }

    /// Writes the shipped `masquerade.ini`: the defaults with the device index the renderer settles on (config
    /// §1.3: the default 1 becomes 0 with a single 3D device; the shipped file stores 0).
    fn seed(&self) -> Result<(), String> {
        let mut seed = GameConfig::default();
        seed.read_render(&Default::default());
        seed.resolve_device(1);
        seed.write_at_quit(&self.fs, &self.profile(), true)
            .map_err(|e| format!("seeding masquerade.ini: {e}"))
    }

    /// The store's directory.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The store's `masquerade.ini`.
    pub fn profile(&self) -> Profile {
        Profile::masquerade(&self.fs)
    }

    /// The configuration start-up of config §2 on this store: `[render]`, the command line, `[gameOptions]`, the
    /// registry step (with the seed it changes nothing, cfg §8.5), `[mixer]` unless `-nosound`.
    pub fn startup(&self, command_line: &str) -> GameConfig {
        let cl = CommandLine::parse(command_line.as_bytes());
        let mut registry = RegistryStore::load(&self.fs, self.fs.current_dir());
        GameConfig::startup(&self.fs, &self.profile(), &mut registry, &cl)
    }
}

impl Drop for ConfigStore {
    fn drop(&mut self) {
        if !self.temporary {
            return;
        }
        if let Err(e) = std::fs::remove_dir_all(&self.dir) {
            log::warn!(
                "removing the run's configuration {}: {e}",
                self.dir.display()
            );
        }
    }
}

/// The run options the subsystems see.
pub fn run_options(cfg: &GameConfig, res: (u32, u32)) -> RunOptions {
    RunOptions {
        videos_off: cfg.session.videos_off,
        audio_off: cfg.session.audio_off,
        debug_keys: cfg.session.debug_keys,
        width: res.0,
        height: res.1,
    }
}

/// The dump header of a run.
pub fn header(sc: &Scenario, scenario_bytes: &[u8], res: (u32, u32), shots: bool) -> Header {
    Header {
        format: FORMAT.into(),
        version: VERSION,
        scenario: sc.name.clone(),
        scenario_sha256: sha256_hex(scenario_bytes),
        producer: Producer {
            side: Side::Clean,
            build: format!("vtm {}", vtm_platform::release::VERSION),
        },
        res: [res.0, res.1],
        // The frame buffer is 8-bit RGBA.
        bpp: 32,
        clock_step_ms: sc.test_mode.clock.step_ms,
        streams: vec![
            StreamName::Dialogue,
            StreamName::Files,
            StreamName::Natives,
            StreamName::Sound,
            StreamName::Ui,
            StreamName::Video,
        ],
        shots,
        realtime_video: sc.setup.videos,
    }
}

/// An engine for a scenario under test mode with the given subsystems (the clock start happens here).
pub fn test_engine(sc: &Scenario, options: RunOptions, hooks: Hooks) -> Result<Engine, String> {
    let pins = clock_pins(sc)?;
    // `mp harness` §3.4, §10.2: a role of a pair run runs its game clock on real time (`VTM_CLOCK=real`, set
    // by the pair runner); the scenario file is used unchanged.
    let real = std::env::var("VTM_CLOCK").is_ok_and(|v| v == "real");
    let clock = FrameClock::start(if real {
        Clock::real()
    } else {
        Clock::pinned(pins)
    });
    let input = Input::new(InputConfig {
        real_input: sc.test_mode.real_input,
        game_size: (options.width, options.height),
        ..InputConfig::default()
    });
    Ok(Engine::new(clock, input, options, hooks))
}

/// The SDL window as the engine's host (shared with the presenter, which draws into it).
struct WindowHost(Rc<RefCell<vtm_platform::window::Window>>);

impl Host for WindowHost {
    fn window(&mut self) -> Option<std::cell::RefMut<'_, vtm_platform::window::Window>> {
        Some(self.0.borrow_mut())
    }

    fn pump(&mut self, input: &mut Input, time_ms: u32) -> HostState {
        let mut w = self.0.borrow_mut();
        w.pump(input, time_ms);
        HostState {
            close_requested: w.close_requested(),
            active: w.is_active(),
        }
    }
}

/// The device options of a run: presenting on the vertical blank with `vsync` (the window's present mode,
/// `perf hud` rev 4 §6), DLSS as `dlss` asks, ray tracing as `rt` asks, with `show_surfaces` that test picture
/// instead of the world.
fn device_options(
    vsync: bool,
    dlss: DlssSetup,
    rt: RtSetup,
    show_surfaces: Option<SurfaceView>,
) -> DeviceOptions {
    DeviceOptions {
        no_vsync: !vsync,
        dlss: dlss.try_ngx,
        dlss_log: dlss.step.is_some(),
        ray_tracing: rt.try_rt,
        rt_debug: rt.debug,
        show_surfaces,
        ..DeviceOptions::default()
    }
}

/// Whether `vtm play` presents on the vertical blank at the start: not while value 8 of
/// the `optionFlags` in force (`-novsync`, kept in `masquerade.ini`) is set; afterwards the advanced page's vsync row
/// changes it at once. Test-mode runs never ask this:
/// they keep their present mode ([`HookSetup::test`]).
pub fn play_vsync(option_flags: u32) -> bool {
    option_flags & vtm_game::render_settings::OPTION_NO_VSYNC == 0
}

/// The render device of a run: presenting into `window`, or offscreen without one.
fn render_device(
    window: Option<&Rc<RefCell<vtm_platform::window::Window>>>,
    res: (u32, u32),
    vsync: bool,
    dlss: DlssSetup,
    rt: RtSetup,
    show_surfaces: Option<SurfaceView>,
) -> Result<WgpuDevice, String> {
    let options = device_options(vsync, dlss, rt, show_surfaces);
    match window {
        Some(w) => {
            let w = w.borrow();
            let surface = w.pixel_size();
            // SAFETY: the presenter keeps the window (its `Rc`) and drops the device first (field order).
            unsafe { WgpuDevice::new_with_window(&*w, surface, res.0, res.1, options) }
                .map_err(|e| e.to_string())
        }
        None => WgpuDevice::new_offscreen(res.0, res.1, options).map_err(|e| e.to_string()),
    }
}

/// NVIDIA DLSS of a run (engine extension, `dlss`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DlssSetup {
    /// Try to make DLSS available (NGX on Vulkan): normal play; a test-mode run only with `--dlss` (§1: otherwise
    /// DLSS is unavailable there, so no golden changes; Q907 (m8-dlss)).
    pub try_ngx: bool,
    /// `--dlss <0..4>`: the session's step instead of the stored `dlss`, not written; logs NGX's version, the
    /// render size and each reset.
    pub step: Option<u32>,
}

/// Hardware ray tracing of a run (engine extension, `raytracing`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RtSetup {
    /// Try to make ray tracing available: normal play and the bench, unless `--no-rt`; never test mode or a
    /// scenario run.
    pub try_rt: bool,
    /// `--rt <0..4>`: the session's step instead of the stored `rayTracing`, not written.
    pub step: Option<u32>,
    /// `--rt-debug <view>`: a buffer or term shown instead of the scene colour.
    pub debug: Option<render::device::RtDebug>,
}

/// `--rt <0..4>`.
pub fn parse_rt(v: &str) -> Result<u32, String> {
    match v.parse::<u32>() {
        Ok(n) if n <= vtm_formats::config::RAY_TRACING_MAX => Ok(n),
        _ => Err(format!(
            "bad --rt {v:?} (0 off, 1 shadows, 2 lights, 3 high, 4 ultra)"
        )),
    }
}

/// `--rt-debug <view>`.
pub fn parse_rt_debug(v: &str) -> Result<render::device::RtDebug, String> {
    render::device::RtDebug::from_name(v).ok_or_else(|| {
        let names: Vec<&str> = render::device::RtDebug::ALL
            .iter()
            .map(|d| d.name())
            .collect();
        format!("bad --rt-debug {v:?} ({})", names.join(", "))
    })
}

/// `--show-surfaces <view>`.
pub fn parse_surface_view(v: &str) -> Result<SurfaceView, String> {
    SurfaceView::from_name(v).ok_or_else(|| {
        let names = SurfaceView::ALL.map(SurfaceView::name);
        format!("bad --show-surfaces {v:?} ({})", names.join(", "))
    })
}

/// `vtm rt-selftest`: the ray-tracing self-test on this machine's GPU, its
/// report on standard output; exit status 0 when it passes.
pub fn rt_selftest_command() -> i32 {
    #[cfg(feature = "raytracing")]
    {
        match render::rt::selftest::standalone() {
            Ok(r) => {
                for line in r.lines() {
                    println!("{line}");
                }
                if r.passed() { 0 } else { 1 }
            }
            Err(e) => {
                println!("ray tracing unavailable: {e}");
                1
            }
        }
    }
    #[cfg(not(feature = "raytracing"))]
    {
        println!(
            "ray tracing unavailable: this build has no ray tracing (cargo feature `raytracing`)"
        );
        1
    }
}

/// `--dlss <0..4>`.
pub fn parse_dlss(v: &str) -> Result<u32, String> {
    match v.parse::<u32>() {
        Ok(n) if n <= vtm_formats::config::DLSS_MAX => Ok(n),
        _ => Err(format!(
            "bad --dlss {v:?} (0 off, 1 DLAA, 2 Quality, 3 Balanced, 4 Performance)"
        )),
    }
}

/// What differs between a scenario run under test mode and normal play when the subsystems are made.
pub struct HookSetup {
    /// Test mode: the pinned clock's step; the mixer then runs on the virtual clock (mixer §10.2). `None`: normal
    /// play, the mixer on the device clock.
    pub virtual_step: Option<u32>,
    /// Behave as if the window always had the focus (scenario format §3 `keep_active`).
    pub keep_active: bool,
    /// The seed of the engine's C-library random generator (scenario format §3 `rand_seed`; 1 is its default state).
    pub rand_seed: u32,
    /// The scenario's named thing selectors (none in normal play).
    pub things: BTreeMap<String, Selector>,
    /// The audio device the mixer bus plays on (normal play only).
    pub audio_output: Option<BusOutput>,
    /// The directory of the media libraries (`None`: by name from the system library path).
    pub media_libs: Option<PathBuf>,
    /// Present on the display's vertical blank (at the start).
    pub vsync: bool,
    /// The window's present mode follows the advanced page's vsync row (`vtm play`, `vsync` §3); `false` in
    /// test mode and scenario runs, which keep `vsync` whatever the row says.
    pub vsync_follows_row: bool,
    /// Save and load in the game folder's own `SaveGames` on disk (`vtm play`, `fs` §10.5); `false`: the save
    /// tree lives in memory for the run (a test-mode run starts with an empty `SaveGames` of its own, scenario format
    /// §2).
    pub game_folder_saves: bool,
    /// A folder whose `SaveGames` on disk is the save tree instead (`vtm run --saves`).
    pub save_folder: Option<PathBuf>,
    /// The HD folder of a `vtm play` session, set when the game folder's `HD` holds PNG files at startup;
    /// always `None` in test mode and scenario runs.
    pub hd_textures: Option<PathBuf>,
    /// The configuration store's directory ([`ConfigStore::dir`]): the display options write the render sections
    /// there when confirmed. `None`: nothing is written.
    pub config_dir: Option<PathBuf>,
    /// NVIDIA DLSS: unavailable in test mode unless `--dlss` asks for it.
    pub dlss: DlssSetup,
    /// Hardware ray tracing: never in test mode or scenario runs.
    pub rt: RtSetup,
    /// `--show-surfaces <view>`: the kinds or the directions of the surfaces as colours instead of the world, for
    /// test captures.
    pub show_surfaces: Option<SurfaceView>,
    pub lightmaps: crate::display::LightmapSetting,
    /// The performance overlay of F12: `Some(on at start)` in `vtm play` (`--perf-hud`),
    /// `None` in test mode and scenario runs, which never show it.
    pub perf_hud: Option<bool>,
    /// The world drawn with the fast path: `vtm play` always (no option, R8); test mode and
    /// scenario runs never, unless `--path fast` asks for it (`vtm run`, `vtm bench`).
    pub fast_path: bool,
    /// Where the lobby and the sessions send (`None`: the game's own ports, `crate::mpnet::NetMode::Game`); a test
    /// gives an in-memory LAN.
    pub net: Option<crate::mpnet::NetMode>,
    /// The folder of the multiplayer files (`Crypt`, `[multiplayer]` of its `masquerade.ini`) when it is not the
    /// configuration store's directory (`vtm run --game-folder`).
    pub mp_folder: Option<PathBuf>,
}

impl HookSetup {
    /// The setup of a scenario run under test mode.
    pub fn test(sc: &Scenario) -> HookSetup {
        HookSetup {
            virtual_step: Some(sc.test_mode.clock.step_ms),
            keep_active: sc.test_mode.keep_active,
            rand_seed: sc.test_mode.rand_seed,
            things: sc.things.clone(),
            audio_output: None,
            media_libs: crate::paths::media_libs(),
            vsync: false,
            vsync_follows_row: false,
            game_folder_saves: false,
            save_folder: None,
            hd_textures: None,
            config_dir: None,
            dlss: DlssSetup::default(),
            rt: RtSetup::default(),
            show_surfaces: None,
            lightmaps: Default::default(),
            perf_hud: None,
            fast_path: false,
            net: None,
            mp_folder: None,
        }
    }
}

/// The subsystems of a run over the install `game`: the sound system on the engine mixer, the menu runtime, the
/// start-up videos with their sound on the mixer, the window, the 2D presenter and the game modules.
pub fn build_hooks(
    setup: HookSetup,
    game: &Path,
    cfg: &GameConfig,
    options: &RunOptions,
    headless: bool,
) -> Result<Hooks, String> {
    let mut hooks = stubs::placeholder_hooks();
    let user = cfg.session.user_dir.as_deref();
    let data = || GameData::open(game, user);
    // Test mode: the mixer runs on the virtual clock of the pinned step (mixer §10.2). `-nosound`: no device and
    // no sound data, so nothing plays.
    let sound_data = if options.audio_off { None } else { data() };
    let output = if options.audio_off {
        None
    } else {
        setup.audio_output
    };
    let sound = Rc::new(RefCell::new(SoundSystem::new(
        sound_data,
        cfg.mixer.clone(),
        setup.virtual_step,
        output,
    )));
    hooks.audio = Box::new(GameAudio(Rc::clone(&sound)));

    if !options.videos_off {
        // The start-up videos: found through the data roots, decoded by FFmpeg, their sound on the mixer.
        let fs = GameFs::new(game).map_err(|e| format!("game install {}: {e}", game.display()))?;
        let roots = DataRoots::configure(&fs, user, None);
        let mut source = DataVideos::new(fs, roots, ffmpeg_from_dir(setup.media_libs.as_deref()));
        source.set_sound_output(sound.borrow().mixer());
        hooks.videos = Box::new(StartupSequence::new(source));
    }

    let res = (options.width, options.height);
    let window = if headless {
        None
    } else {
        use vtm_platform::window::{DisplayMode, Window, WindowConfig};
        let wc = WindowConfig {
            title: "Vampire".into(),
            width: res.0,
            height: res.1,
            mode: if cfg.session.windowed {
                DisplayMode::Windowed
            } else {
                DisplayMode::Fullscreen
            },
            keep_active: setup.keep_active,
            hidden: false,
        };
        let w = Window::open(&wc).map_err(|e| e.to_string())?;
        // The game draws its own cursor.
        w.show_cursor(false);
        let w = Rc::new(RefCell::new(w));
        hooks.host = Box::new(WindowHost(Rc::clone(&w)));
        Some(w)
    };

    // The display options' mode list: the modes the display reports.
    let reported_modes = window
        .as_ref()
        .map(|w| w.borrow().fullscreen_modes())
        .unwrap_or_default();
    // The game resolution every subsystem follows; the display options change it at run time.
    let display = crate::display::DisplayState::shared(res);
    // The stored anti-aliasing step (engine addition, `antiAlias`); the presenter applies it before the first frame.
    display.set_anti_alias(cfg.render.anti_alias);
    display.start_quality(cfg.render.quality, setup.lightmaps);
    // The present mode the device is made with; in `vtm play` the advanced page's vsync row changes it.
    display.set_vsync(setup.vsync);
    // The session's DLSS step: `--dlss`, else the stored `dlss`; drawn with only where DLSS
    // is available.
    display.set_dlss_step(setup.dlss.step.unwrap_or(cfg.render.dlss));
    if !setup.dlss.try_ngx {
        log::info!("NVIDIA DLSS unavailable: test mode");
    }
    // The session's ray-tracing step: `--rt`, else the stored `rayTracing`; drawn
    // with only where ray tracing is available (never in test mode, §1).
    display.set_rt_step(setup.rt.step.unwrap_or(cfg.render.ray_tracing));
    if !setup.rt.try_rt {
        log::info!("ray tracing unavailable: test mode or --no-rt");
    }
    let window_resize = window.as_ref().map(|w| {
        let w = Rc::clone(w);
        Box::new(move |(width, height): (u32, u32)| {
            let mut w = w.borrow_mut();
            // The run stays windowed or full screen (full screen keeps the desktop size; the presenter scales).
            let mode = w.display_mode();
            match w.set_resolution(width, height, mode) {
                Ok(()) => log::info!("window {:?} {:?}", w.size(), mode),
                Err(e) => log::warn!("window {width}x{height}: {e}"),
            }
        }) as crate::menus::WindowResize
    });
    let draw = shared_draw();
    let scene = shared_scene();
    let menu_view = crate::scene3d::shared_menu_view();
    let mut device_name = b"Display".to_vec();
    match render_device(
        window.as_ref(),
        res,
        setup.vsync,
        setup.dlss,
        setup.rt,
        setup.show_surfaces,
    ) {
        Ok(dev) => {
            let info = dev.adapter_info();
            // Which graphics API the device runs on (Vulkan, Direct3D 12, Metal): a support aid only.
            log::info!(
                "render device: {} ({:?}, {:?})",
                info.name,
                info.backend,
                info.device_type
            );
            device_name = info.name.clone().into_bytes();
            crate::bench::note("device", || {
                format!(
                    "{} ({:?}, {:?}), driver {} {}",
                    info.name, info.backend, info.device_type, info.driver, info.driver_info
                )
            });
            // The adapter the overlay's GPU figures are of.
            let gpu = crate::perfhud::GpuId {
                vendor: info.vendor,
                device: info.device,
                pci_bus_id: Some(info.device_pci_bus_id.clone()).filter(|b| !b.is_empty()),
            };
            let sizes = window.as_ref().map(|w| {
                let w = Rc::clone(w);
                Box::new(move || {
                    let w = w.borrow();
                    crate::present::WindowSizes {
                        pixels: w.pixel_size(),
                        window: w.size(),
                    }
                }) as Box<dyn Fn() -> crate::present::WindowSizes>
            });
            let keep = window.map(|w| w as Rc<dyn std::any::Any>);
            let dev: Box<dyn RenderDevice> = Box::new(dev);
            let mut presenter = Presenter2d::new(dev, keep, Rc::clone(&draw), data())
                .with_world(Rc::clone(&scene), data())
                .with_menu_view(Rc::clone(&menu_view));
            if let Some(dir) = &setup.hd_textures {
                presenter = presenter.with_hd_textures(crate::hd::HdFolder::open(dir));
            }
            if setup.fast_path {
                presenter = presenter.with_fast_path(true);
            }
            if setup.vsync_follows_row {
                presenter = presenter.with_vsync(setup.vsync);
            }
            if let Some(sizes) = sizes {
                presenter = presenter.with_output(sizes);
                if let Some(on) = setup.perf_hud {
                    presenter = presenter.with_perf_hud(crate::perfhud::PerfHud::new(gpu, on));
                }
            }
            hooks.presenter = Box::new(presenter.with_display(Rc::clone(&display)));
        }
        Err(e) => {
            log::warn!("no render device ({e}); frames are not presented and no shots are taken")
        }
    }

    let ui_link: crate::live::UiLink = Rc::default();
    let mut world = WorldGame::new(game, setup.rand_seed, setup.things)
        .with_ui(Rc::clone(&ui_link))
        .with_user_dir(cfg.session.user_dir.clone())
        .with_scene(scene, res, &cfg.render.values)
        .with_display(Rc::clone(&display))
        .with_sound(Rc::clone(&sound))
        .with_fast_path(setup.fast_path);
    if setup.game_folder_saves {
        world = world.with_game_folder_saves(game)?;
    } else if let Some(dir) = &setup.save_folder {
        let same = |a: &Path, b: &Path| {
            a.canonicalize()
                .ok()
                .zip(b.canonicalize().ok())
                .is_some_and(|(a, b)| a == b)
        };
        if same(dir, game) {
            return Err("--saves must not name the game install".into());
        }
        world = world.with_game_folder_saves(dir)?;
    }
    crate::ptrace::attach(&world.live);
    crate::wtrace::attach(&world.live);
    hooks.game = Box::new(world);

    let assets = UiMenus::install_assets(game).ok_or("the UI layouts cannot be read")?;
    let mut host = EngineUiHost::new(data(), cfg.clone(), Rc::clone(&sound), res, device_name)
        .with_modes(&reported_modes)
        .with_display(display);
    if let Some(resize) = window_resize {
        host = host.with_window(resize);
    }
    if let Some(dir) = &setup.config_dir {
        host = host.with_config_dir(dir);
        // `mp screens`, `mp files` §2.1: the character files live in the run's game folder; the lobby and
        // the sessions use the game's own ports, opened only when the lobby opens.
        host = host.with_multiplayer(
            crate::mp::MpState::new(
                setup.mp_folder.as_deref().unwrap_or(dir),
                game,
                setup.net.clone().unwrap_or(crate::mpnet::NetMode::Game),
            )
            .with_character_view(menu_view),
        );
    }
    hooks.menus = Box::new(UiMenus::new(assets, host, sound, draw, res).with_link(ui_link));
    Ok(hooks)
}

/// Whether a scenario opens the multiplayer lobby: one of its steps names the LAN button of the multiplayer screen
/// (`mpSelectLan`, `mp screens`), the only way from the menus into the lobby.
pub fn opens_lobby(scenario: &[u8]) -> bool {
    String::from_utf8_lossy(scenario)
        .to_ascii_lowercase()
        .contains("mpselectlan")
}

/// Whether network interfaces with these names are a private network namespace's: the
/// loopback device alone, or the loopback device and one role interface `vr<n>` of the pair runner.
pub fn private_interfaces(names: &[String]) -> bool {
    let others: Vec<&String> = names.iter().filter(|n| *n != "lo").collect();
    names.iter().any(|n| n == "lo")
        && match others.as_slice() {
            [] => true,
            [one] => one
                .strip_prefix("vr")
                .is_some_and(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit())),
            _ => false,
        }
}

/// Whether this process runs in a private network namespace ([`private_interfaces`] of the interfaces in
/// `/proc/self/net/dev`, which are those of the process's own network namespace; `/sys/class/net` shows the namespace
/// sysfs was mounted in); false where that cannot be told.
pub fn private_network() -> bool {
    let Ok(text) = std::fs::read_to_string("/proc/self/net/dev") else {
        return false;
    };
    private_interfaces(&net_dev_names(&text))
}

/// The interface names of a `/proc/net/dev` text (each line after the two header lines: `<name>: <counters>`).
pub fn net_dev_names(text: &str) -> Vec<String> {
    text.lines()
        .skip(2)
        .filter_map(|l| l.split_once(':').map(|(n, _)| n.trim().to_string()))
        .filter(|n| !n.is_empty())
        .collect()
}

/// The environment variables that change a run beyond its scenario, as lines for the run's output:
/// `VTM_CLOCK=real` (the game clock on real time, `mp harness` §3.4), `VTM_FRAME_MS` (the pace of such a
/// run) and `VTM_CHECKPOINT_LOG` (the wall-clock checkpoint log, §10.6).
pub fn run_env_notes() -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(c) = std::env::var("VTM_CLOCK") {
        v.push(if c == "real" {
            "VTM_CLOCK=real: the game clock runs on real time, not the scenario's pinned clock"
                .to_string()
        } else {
            format!("VTM_CLOCK={c}: not \"real\", the scenario's pinned clock is kept")
        });
        if let Ok(f) = std::env::var("VTM_FRAME_MS") {
            v.push(format!("VTM_FRAME_MS={f}: the pace of a real-time run"));
        }
    }
    if let Some(p) = std::env::var_os("VTM_CHECKPOINT_LOG") {
        v.push(format!(
            "VTM_CHECKPOINT_LOG={}: each checkpoint's wall-clock time is appended there",
            p.to_string_lossy()
        ));
    }
    v
}

/// `vtm run`. Returns the process exit status: 0 after a clean run, 1 for a failed start-up or run, 2 for a bad
/// scenario, or a scenario that opens the multiplayer lobby outside a private network namespace.
pub fn run_command(args: &RunArgs) -> i32 {
    let bytes = match std::fs::read(&args.scenario) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("vtm: {}: {e}", args.scenario.display());
            return 2;
        }
    };
    let sc = match std::str::from_utf8(&bytes)
        .map_err(|e| e.to_string())
        .and_then(|t| Scenario::parse(t).map_err(|e| e.to_string()))
    {
        Ok(sc) => sc,
        Err(e) => {
            eprintln!("vtm: {}: {e}", args.scenario.display());
            return 2;
        }
    };
    let stem = args.scenario.file_stem().and_then(|s| s.to_str());
    if let Err(e) = sc.validate(stem) {
        eprintln!("vtm: {}: {e}", args.scenario.display());
        return 2;
    }

    // `mp harness` §2: the multiplayer lobby and its sessions bind the game's fixed ports, which a run may do
    // only inside a private network namespace (the pair runner's roles), never on the caller's network.
    let private = private_network();
    if opens_lobby(&bytes) && !private {
        eprintln!(
            "vtm: {}: the scenario opens the multiplayer lobby, which binds the game's fixed ports; `vtm run` does \
             that only inside a private network namespace (interfaces `lo` only, or `lo` and one pair-runner role \
             interface `vr<n>`); refused",
            args.scenario.display()
        );
        return 2;
    }
    // What changes a run beyond its scenario, noted so that the run's output says so.
    for note in run_env_notes() {
        eprintln!("vtm: {note}");
    }

    let game = game_dir(args.game.as_deref());
    if let Err(e) = GameFs::new(&game) {
        eprintln!("vtm: game install {}: {e}", game.display());
        return 1;
    }
    let res = args
        .res
        .unwrap_or((sc.setup.display.width, sc.setup.display.height));
    // The run's own configuration store (scenario_format §3): the install is never written and its own
    // `masquerade.ini` does not change the start values.
    let store = match ConfigStore::create() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("vtm: configuration store: {e}");
            return 1;
        }
    };
    let cfg = store.startup(&game_command_line(&sc, &args.game_args));
    let options = run_options(&cfg, res);

    // every load from the process start on (the data roots mount with the hooks).
    vtm_formats::archive::lookup::load_log::enable();
    let setup = HookSetup {
        save_folder: args.saves.clone().or_else(|| args.game_folder.clone()),
        config_dir: Some(store.dir().to_path_buf()),
        mp_folder: args.game_folder.clone(),
        dlss: DlssSetup {
            try_ngx: args.dlss.is_some(),
            step: args.dlss,
        },
        fast_path: args.fast_path,
        // Outside a private namespace no way into the lobby binds anything (the lobby hears nobody, hosting and
        // joining fail): `vtm play` is not concerned.
        net: Some(if private {
            crate::mpnet::NetMode::Game
        } else {
            crate::mpnet::NetMode::Off
        }),
        ..HookSetup::test(&sc)
    };
    // `neutral dump` §6.7: the attributed draw record, a debug output outside the run directory, written when
    // `VTM_DRAW_RECORD` names its file.
    if let Some(path) = std::env::var_os("VTM_DRAW_RECORD")
        && let Err(e) = vtm_platform::draws::start(std::path::Path::new(&path))
    {
        eprintln!("vtm: draw record {}: {e}", path.to_string_lossy());
    }
    // `neutral dump` rev 28 §6.8: the particle trace record, a debug output outside the run directory, written
    // when `VTM_PTRACE` names its file and `VTM_PTRACE_REQUEST` the request `T0:T1:TYPES[:KEYS]`.
    if let Some(path) = std::env::var_os("VTM_PTRACE") {
        let req = std::env::var("VTM_PTRACE_REQUEST")
            .map_err(|e| e.to_string())
            .and_then(|r| crate::ptrace::Request::parse(&r));
        match req {
            Ok(req) => {
                if let Err(e) = crate::ptrace::start(std::path::Path::new(&path), req, &sc.name) {
                    eprintln!("vtm: particle trace {}: {e}", path.to_string_lossy());
                }
            }
            Err(e) => eprintln!("vtm: particle trace: VTM_PTRACE_REQUEST: {e}"),
        }
    }
    // `neutral dump` rev 30 §6.9: the walker trace record, a debug output outside the run directory, written
    // when `VTM_WTRACE` names its file and `VTM_WTRACE_REQUEST` the request `T0:T1:WALKERS[:THINGS]`.
    if let Some(path) = std::env::var_os("VTM_WTRACE") {
        let req = std::env::var("VTM_WTRACE_REQUEST")
            .map_err(|e| e.to_string())
            .and_then(|r| crate::wtrace::Request::parse(&r));
        match req {
            Ok(req) => {
                if let Err(e) = crate::wtrace::start(std::path::Path::new(&path), req, &sc.name) {
                    eprintln!("vtm: walker trace {}: {e}", path.to_string_lossy());
                }
            }
            Err(e) => eprintln!("vtm: walker trace: VTM_WTRACE_REQUEST: {e}"),
        }
    }
    let hooks = match build_hooks(setup, &game, &cfg, &options, args.headless) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("vtm: {e}");
            return 1;
        }
    };
    let shots = hooks.presenter.captures();
    let mut engine = match test_engine(&sc, options, hooks) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("vtm: {}: {e}", args.scenario.display());
            return 2;
        }
    };
    let header = header(&sc, &bytes, res, shots);
    let mut driver = ScenarioDriver::new(sc, shots, res);
    let status = run(&mut engine, &mut driver);
    for f in &driver.failed_steps {
        eprintln!("vtm: step failed: {f}");
    }
    let mut data = driver.finish(&mut engine, header);
    if let Err(e) = vtm_platform::draws::finish() {
        eprintln!("vtm: draw record: {e}");
    }
    if let Err(e) = crate::ptrace::finish() {
        eprintln!("vtm: particle trace: {e}");
    }
    if let Err(e) = crate::wtrace::finish() {
        eprintln!("vtm: walker trace: {e}");
    }
    drop(engine);
    data.loaded = loaded_records(&game, &data.checkpoints);
    if let Err(e) = write_run(&args.out, &mut data) {
        eprintln!("vtm: writing {}: {e}", args.out.display());
        return 1;
    }
    eprintln!(
        "vtm: {} ended at t = {} with status {}",
        data.header.scenario, data.end_t, status
    );
    if status == Status::Clean { 0 } else { 1 }
}

/// The `loaded` records of the run: one per locator loaded, with the checkpoint its first load
/// belongs to (§2.3: a load in frame f to the first checkpoint whose `t` is greater than f; a load before the first
/// frame to the first checkpoint).
fn loaded_records(
    game: &Path,
    checkpoints: &[vtm_trace::writer::CheckpointData],
) -> Vec<vtm_trace::dump::Loaded> {
    let loads = vtm_formats::archive::lookup::load_log::take();
    let Some(p) = vtm_tools::loaded::Producer::new(game) else {
        return Vec::new();
    };
    let first_cp = |frame: Option<u64>| {
        let c = match frame {
            None => checkpoints.first(),
            Some(f) => checkpoints.iter().find(|c| c.checkpoint.t > f),
        };
        c.map(|c| c.checkpoint.cp.clone())
    };
    loads
        .into_iter()
        .filter_map(|(res, frame)| p.record(&res, first_cp(frame)))
        .collect()
}
