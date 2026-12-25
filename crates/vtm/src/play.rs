//! `vtm play`: the game in a window (or full screen) on the user's own install, in real time (startup_loop §2, §5).
//!
//! vtm is installed into the game folder: the game folder is the folder of the running executable, and a start from
//! anywhere else ends with a message saying to put vtm there (exit status 1). The game's saves are that folder's own
//! `SaveGames`, shared with the original. The bundled media libraries and the
//! script runtime are found next to the executable ([`crate::paths`]); a missing library ends the start with a
//! message saying what is missing and how to fix it (exit status 1).
//!
//! The configuration (`masquerade.ini`, the emulated registry `vtmreg.ini`, cfg §8.1) lives in the per-user
//! settings directory ([`crate::paths::config_dir`]), seeded with the shipped values on the first start. A second
//! `vtm play` on the same settings directory ends at once with exit status 1 (startup_loop §10).

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

use vtm_audio::openal::{BusOutput, OpenAl};
use vtm_formats::config::GameConfig;
use vtm_platform::fs::GameFs;
use vtm_platform::input::{Input, InputConfig};
use vtm_platform::time::Clock;
use vtm_trace::writer::encode_png_rgb;

use crate::clock::FrameClock;
use crate::engine::Engine;
use crate::paths::{self, Lookup};
use crate::run::{ConfigStore, HookSetup, build_hooks, run_options};
use crate::sound::BUS_RATE;

/// Usage text of `vtm play` (also `vtm` without a command).
pub const USAGE: &str =
    "usage: vtm [--res WxH] [--shot FILE] [--perf-hud] [game options]
  (plays; `vtm play ...` still works and is the same. vtm lives in the game folder, next to Resource.nob;
  the saves are that folder's SaveGames)
  --res WxH      window / screen size for this start (default: [render] screenWidth x screenHeight, which the
                 display options store; 640x480)
  --shot FILE    save a PNG picture of the main menu once it is shown (an installation check)
  --perf-hud     start with the performance overlay on (F12 shows and hides it: FPS, GPU busy, VRAM)
  F10            compare with graphics enhancements off during play
  game options   the game's own options, e.g. -window, -nocutscenes, -nosound
  HD textures are used by themselves when the game folder's HD holds images made by vtm-hd";

/// The lock file that keeps a second `vtm play` on the same settings out.
const LOCK_FILE: &str = "vtm.lock";
/// Files that every install holds (found case-insensitively, fs §10.3).
const INSTALL_MARKERS: [&str; 3] = ["Resource.nob", "Codex.nob", "classes.zip"];
/// Frames after the first opening of the main menu before `--shot` takes its picture.
const SHOT_DELAY_FRAMES: u64 = 30;

/// Options of `vtm play`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayArgs {
    pub res: Option<(u32, u32)>,
    pub shot: Option<PathBuf>,
    pub help: bool,
    /// `--dlss <0..4>` (developer option, not in the help, `dlss` §8): the DLSS step for this session.
    pub dlss: Option<u32>,
    /// `--perf-hud`: the performance overlay is on at start.
    pub perf_hud: bool,
    pub vx: Option<u32>,
    pub no_vx: bool,
    /// `--rt <0..4>` (developer option, not in the help, `raytracing` §9): the ray-tracing step for this
    /// session.
    pub rt: Option<u32>,
    /// `--no-rt`: ray tracing unavailable for the session (the device is made as without it, §1 layer 2).
    pub no_rt: bool,
    /// `--rt-debug <view>`.
    pub rt_debug: Option<render::device::RtDebug>,
    /// The game's own options (single `-`, cmdline).
    pub game_args: Vec<String>,
}

/// Parses the arguments after `play`.
pub fn parse_args<S: AsRef<str>>(args: &[S]) -> Result<PlayArgs, String> {
    let mut r = PlayArgs::default();
    let mut it = args.iter().map(AsRef::as_ref);
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .map(str::to_string)
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match a {
            "--install" | "--game" => {
                return Err(format!(
                    "{a} is gone: vtm plays the game in its own folder; put vtm into the game folder and start it \
                     there"
                ));
            }
            "--res" => {
                let v = value(a)?;
                r.res = Some(crate::run::parse_res(&v).ok_or_else(|| format!("bad --res {v:?}"))?);
            }
            "--shot" => r.shot = Some(PathBuf::from(value(a)?)),
            "--dlss" => r.dlss = Some(crate::run::parse_dlss(&value(a)?)?),
            "--perf-hud" => r.perf_hud = true,
            "--vx" => {
                let v = value(a)?;
                r.vx = Some(
                    v.parse::<u32>()
                        .ok()
                        .filter(|&n| n <= vtm_formats::config::VISUALS_MAX)
                        .ok_or_else(|| {
                            format!("bad --vx {v:?} (0 off, 1 deband, 2 double, 3 quadruple)")
                        })?,
                );
            }
            "--no-vx" => r.no_vx = true,
            "--rt" => r.rt = Some(crate::run::parse_rt(&value(a)?)?),
            "--no-rt" => r.no_rt = true,
            "--rt-debug" => r.rt_debug = Some(crate::run::parse_rt_debug(&value(a)?)?),
            "--help" | "-h" => r.help = true,
            _ if a.starts_with("--") => return Err(format!("unknown switch {a}")),
            _ => r.game_args.push(a.to_string()),
        }
    }
    Ok(r)
}

/// Checks that `dir` holds an install; returns its absolute path.
pub fn check_install(dir: &Path) -> Result<PathBuf, String> {
    let shown = dir.display();
    match std::fs::metadata(dir) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return Err(format!("{shown} is not a directory")),
        Err(e) => return Err(format!("{shown}: {e}")),
    }
    let fs = GameFs::new(dir).map_err(|e| format!("{shown}: {e}"))?;
    if let Some(missing) = INSTALL_MARKERS.iter().find(|m| !fs.exists(m)) {
        return Err(format!(
            "{shown} does not look like an install of Vampire: The Masquerade - Redemption (no {missing} in it)"
        ));
    }
    Ok(std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf()))
}

/// The game folder of `vtm play`: `exe_dir`, the folder of the running executable, when it holds an install;
/// otherwise the message that says to put vtm there.
pub fn game_folder(exe_dir: Option<&Path>) -> Result<PathBuf, String> {
    let Some(dir) = exe_dir else {
        return Err("the folder of the vtm executable cannot be found".into());
    };
    check_install(dir).map_err(|e| {
        format!(
            "{e}.\nvtm must be installed in the game folder: unpack it into the folder of your Vampire: The \
             Masquerade - Redemption install (the one that holds Resource.nob, Codex.nob and classes.zip) and start \
             vtm from there."
        )
    })
}

/// The folder of the running executable: symbolic links resolved (a link to vtm from elsewhere starts the game of
/// the folder the real executable is in); on Windows as the system reports it (no `\\?\` prefix).
pub fn exe_folder() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe = if cfg!(windows) {
        exe
    } else {
        exe.canonicalize().unwrap_or(exe)
    };
    exe.parent().map(Path::to_path_buf)
}

/// The game's command line of a play session: the given game options (`-window`, `-nocutscenes`, ...).
pub fn command_line(game_args: &[String]) -> String {
    game_args.join(" ")
}

/// The window size: `--res`, else `[render] screenWidth × screenHeight` (startup_loop §4), else 640 × 480.
pub fn window_size(given: Option<(u32, u32)>, cfg: &GameConfig) -> (u32, u32) {
    given.unwrap_or({
        let (w, h) = (cfg.render.screen_width, cfg.render.screen_height);
        if w == 0 || h == 0 { (640, 480) } else { (w, h) }
    })
}

/// `vtm play`. Returns the process exit status: 0 after the game window is closed, 1 when the game cannot start.
pub fn play_command(args: &PlayArgs) -> i32 {
    if args.help {
        println!("{USAGE}");
        return 0;
    }
    match play(args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("vtm: {e}");
            1
        }
    }
}

fn play(args: &PlayArgs) -> Result<(), String> {
    let settings = paths::config_dir();
    // A second instance on the same settings ends at once (startup_loop §10); the lock goes with the process.
    let _lock = match &settings {
        Some(dir) => Some(lock_settings(dir)?),
        None => None,
    };

    let game = game_folder(exe_folder().as_deref())?;
    log::info!("game folder {}", game.display());

    let store = match &settings {
        Some(dir) => ConfigStore::open_kept(dir),
        None => {
            log::warn!("no settings directory (HOME is not set): the settings start from the shipped values");
            ConfigStore::create()
        }
    }
    .map_err(|e| format!("configuration: {e}"))?;
    let cfg = store.startup(&command_line(&args.game_args));
    let res = window_size(args.res, &cfg);
    let options = run_options(&cfg, res);

    // The libraries, before any window opens.
    let lookup = Lookup::current();
    let runtime = lookup.runtime_image().ok_or_else(|| {
        format!(
            "the script runtime is missing: no {} in {}.\nThe package's jre/ directory must stay \
             next to the vtm executable (or set VTM_JRE21 to a runtime image).",
            native_names().0,
            lookup.jre_searched()
        )
    })?;
    if let Err(e) = runtime.check_patch() {
        log::warn!("{e}: script random numbers will not follow the original's seeding");
    }
    let media = lookup.media_libs();
    if !options.videos_off && vtm_game::sequences::boot::ffmpeg_from_dir(media.as_deref()).is_none()
    {
        return Err(format!(
            "the FFmpeg libraries ({}) are missing from {}.\n\
             Keep the package's lib/ directory next to the vtm executable, set VTM_MEDIA_LIBS, or start with \
             -nocutscenes.",
            native_names().1,
            lookup.media_searched()
        ));
    }
    let audio_output = if options.audio_off {
        None
    } else {
        let al = OpenAl::load(media.as_deref()).map_err(|e| {
            format!(
                "the OpenAL Soft library ({}) is missing from {} ({e}).\nKeep the package's lib/ \
                 directory next to the vtm executable, set VTM_MEDIA_LIBS, or start with -nosound.",
                native_names().2,
                lookup.media_searched()
            )
        })?;
        match BusOutput::open_device(al, None, BUS_RATE) {
            Ok(out) => Some(out),
            Err(e) => {
                log::warn!("no audio device ({e}): playing without sound");
                None
            }
        }
    };

    let vsync = crate::run::play_vsync(cfg.effective_option_flags());
    if !vsync {
        log::info!("presenting without vsync (render/optionFlags value 8, -novsync)");
    }
    let mut setup = play_setup(
        &game,
        store.dir(),
        audio_output,
        media,
        vsync,
        args.dlss,
        args.perf_hud,
    );
    // Ray tracing where it is available, unless `--no-rt`.
    setup.rt = crate::run::RtSetup {
        try_rt: !args.no_rt,
        step: args.rt,
        debug: args.rt_debug,
    };
    if args.no_vx {
        setup.lightmaps = crate::display::LightmapSetting::Disabled;
    } else if let Some(step) = args.vx {
        setup.lightmaps = crate::display::LightmapSetting::Override(step);
    }
    let hooks = build_hooks(setup, &game, &cfg, &options, false)?;
    let clock = FrameClock::start(Clock::real());
    let input = Input::new(InputConfig {
        real_input: true,
        game_size: res,
        // F12 is the overlay's toggle and never reaches the game.
        overlay_key: true,
        ..InputConfig::default()
    });
    let mut engine = Engine::new(clock, input, options, hooks);
    run_loop(&mut engine, args.shot.as_deref());
    engine.shutdown();
    drop(store);
    Ok(())
}

/// The hooks' setup of `vtm play` for the game folder `game` and the kept settings directory `settings` (public for
/// the tests that run the play setup through the real menus).
pub fn play_setup(
    game: &Path,
    settings: &Path,
    audio_output: Option<BusOutput>,
    media: Option<PathBuf>,
    vsync: bool,
    dlss: Option<u32>,
    perf_hud: bool,
) -> HookSetup {
    HookSetup {
        virtual_step: None,
        keep_active: false,
        // The C-library generator's default state; the game never reseeds it (scenario format §3).
        rand_seed: 1,
        things: Default::default(),
        audio_output,
        media_libs: media,
        // On the vertical blank unless value 8 of the `optionFlags` in force (`-novsync`) is set;
        // the advanced page's vsync row changes it at once.
        vsync,
        vsync_follows_row: true,
        // The saves are the game folder's own `SaveGames`, shared with the original.
        game_folder_saves: true,
        save_folder: None,
        // On by itself when the game folder's `HD` holds PNG files.
        hd_textures: crate::hd::startup_folder(game),
        // The display options write the render sections to the kept store when confirmed; the next
        // start without `--res` uses the size they stored.
        config_dir: Some(settings.to_path_buf()),
        // DLSS where it is available.
        dlss: crate::run::DlssSetup {
            try_ngx: true,
            step: dlss,
        },
        // Ray tracing where it is available; `play_command` gives `--rt`, `--no-rt`.
        rt: crate::run::RtSetup {
            try_rt: true,
            ..Default::default()
        },
        show_surfaces: None,
        // The overlay of F12, off unless `--perf-hud`.
        perf_hud: Some(perf_hud),
        lightmaps: crate::display::LightmapSetting::Stored,
        // The world drawn with the fast path, always.
        fast_path: true,
        // Multiplayer as in the original: the main menu's button opens the multiplayer selection, the lobby and the
        // sessions use the game's own ports, opened only when the lobby opens.
        net: None,
        mp_folder: None,
    }
}

/// The file names of this platform's VM library (inside the runtime image), FFmpeg libraries and OpenAL Soft library,
/// for the messages above (the names the loaders use: `RuntimeImage::libjvm`, `vtm_video::ffi::library_names`,
/// `vtm_audio::openal::library_names`).
fn native_names() -> (&'static str, &'static str, &'static str) {
    if cfg!(windows) {
        (
            "bin\\server\\jvm.dll",
            "avutil-58.dll, avcodec-60.dll, avformat-60.dll",
            "soft_oal.dll",
        )
    } else if cfg!(target_os = "macos") {
        (
            "lib/server/libjvm.dylib",
            "libavutil.58.dylib, libavcodec.60.dylib, libavformat.60.dylib",
            "libopenal.1.dylib",
        )
    } else {
        (
            "lib/server/libjvm.so",
            "libavutil.so.58, libavcodec.so.60, libavformat.so.60",
            "libopenal.so.1",
        )
    }
}

/// Takes the lock of the settings directory, or fails when another `vtm play` holds it.
fn lock_settings(dir: &Path) -> Result<File, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(LOCK_FILE);
    let f = File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(TryLockError::WouldBlock) => Err(format!(
            "the game is already running (settings {} in use)",
            dir.display()
        )),
        Err(TryLockError::Error(e)) => {
            log::warn!("{}: {e}: no single-instance check", path.display());
            Ok(f)
        }
    }
}

/// The frame loop until the window is closed (startup_loop §5, §8). Nothing reads the observation streams here, so
/// their events are dropped after every frame.
fn run_loop(engine: &mut Engine, shot: Option<&Path>) {
    let mut menu_at: Option<u64> = None;
    let mut shot = shot;
    while engine.frame() {
        // A frame that presented nothing (a start-up video between two of its pictures) has not waited for the
        // display; give the processor back for a moment instead of spinning (no effect on game time, §5.3).
        if !engine.core.presented() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        engine.core.events.events.clear();
        let _ = engine.core.take_location_event();
        let _ = engine.core.take_location_left();
        let t = engine.core.t;
        if menu_at.is_none() && engine.menu_idle() {
            log::info!("main menu shown at frame {t}");
            menu_at = Some(t);
        }
        if let (Some(path), Some(m)) = (shot, menu_at) {
            if let Some(cap) = engine.core.take_capture() {
                match encode_png_rgb(cap.width, cap.height, &cap.rgb)
                    .map_err(|e| e.to_string())
                    .and_then(|png| std::fs::write(path, png).map_err(|e| e.to_string()))
                {
                    Ok(()) => log::info!("main menu picture written to {}", path.display()),
                    Err(e) => log::warn!("{}: {e}", path.display()),
                }
                shot = None;
            } else if t >= m + SHOT_DELAY_FRAMES {
                engine.core.want_capture = true;
            }
        }
    }
}
