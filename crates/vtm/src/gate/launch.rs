use super::{turns::Maneuver, *};
use crate::{
    clock::FrameClock,
    engine::Engine,
    play::play_setup,
    run::{ConfigStore, build_hooks, run_options},
};
use std::path::Path;
use vtm_platform::{
    input::{Injection, InputConfig},
    time::Clock,
};
use vtm_trace::writer::encode_png_rgb;
mod aiming;
mod builds;
mod camera;
mod chronicle;
mod continuity;
use builds::Build;
mod armoury_check;
mod declaration;
mod differs;
pub(super) use differs::differs;
mod experience;
mod hearing;
mod lessons;
mod light_check;
mod log_check;
mod motion;
mod opening;
mod pack_check;
pub(super) mod screens;
pub(crate) mod script;
mod spells;
mod spent;
mod tour_lights;
mod views;
use experience::WELCOME;
pub(super) use views::{spots, visited};

fn click(input: &mut Input, x: i32, y: i32, time: u32) {
    input.inject(Injection::MouseMove { x, y }, time);
    for down in [true, false] {
        input.inject(
            Injection::MouseButton {
                button: MouseButton::Left,
                down,
            },
            time,
        );
    }
}

/// The optional demo profile can be played alongside an older expedition.
/// Only settings are inherited. A quicksave or campaign never crosses profiles.
fn campaign_dir(root: &Path, separate: bool) -> Result<PathBuf, String> {
    let dir = root.join(if separate {
        "PragueSaves"
    } else {
        "SilverMinesSaves"
    });
    let first = separate && !dir.exists();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Cannot create campaign save directory. {e}"))?;
    if first {
        for name in ["interface.json", "controls.json"] {
            if let Ok(bytes) = std::fs::read(root.join("SilverMinesSaves").join(name)) {
                use std::io::Write;
                if let Ok(mut copy) = std::fs::File::create_new(dir.join(name)) {
                    copy.write_all(&bytes).map_err(|e| e.to_string())?;
                }
            }
        }
    }
    Ok(dir)
}

pub fn launch(args: &[String]) -> Result<(), String> {
    let game = Path::new(
        args.first()
            .ok_or("Pass a directory with the original NOB archives")?,
    );
    let _saves = saver::Guard::new();
    let verify = args.iter().any(|a| a == "--verify");
    let mut script = script::Script::from_args(args)?;
    let tour = if verify {
        tour_lights::Tour::read(args)?
    } else {
        None
    };
    let mut tour = tour;
    let camera_test = verify && args.iter().any(|a| a == "--camera-test");
    let mut camera_check = camera::Check::new(args.iter().any(|a| a == "--air-sequence"));
    let workshop = args.iter().any(|a| a == "--world-lighting");
    let title_shot = verify && args.iter().any(|a| a == "--title-shot");
    let mut skyline = title_shot || (workshop && args.iter().any(|a| a == "--skyline"));
    let lighting = title_shot
        || workshop
        || tour.is_some()
        || args
            .iter()
            .any(|a| a == "--convent-lighting" || (verify && a == "--lighting-test"));
    let window_test = verify && args.iter().any(|a| a == "--window-test");
    let ray_test = verify && args.iter().any(|a| a == "--ray-test");
    let mut lighting_pass = light_check::Check::default();
    let turn_test = verify && args.iter().any(|a| a == "--light-turn-test");
    let mut light_turn = tour_lights::Turn::default();
    lighting_pass.benchmark = verify && args.iter().any(|a| a == "--lighting-bench");
    lighting_pass.ray = ray_test;
    let no_rt = args.iter().any(|a| a == "--no-rt");
    if ray_test && no_rt {
        return Err("Cannot combine --ray-test with --no-rt".into());
    }
    let sweep_test = verify && args.iter().any(|a| a == "--sweep-test");
    let mut sweep_tick;
    // Keep rendering between captures for long-running GPU and memory checks.
    let endurance = verify && args.iter().any(|a| a == "--endurance-test");
    const HOLD_FRAMES: u32 = 16_000;
    let mut held = 0u32;
    let mut decision = None;
    let mut motion = if verify {
        motion::Motion::read(args)?
    } else {
        None
    };
    let sound_trace = verify && args.iter().any(|a| a == "--sound-trace");
    if verify && args.iter().any(|a| a == "--audio-test") {
        return hearing::compare(game);
    }
    let mut recorded_audio = hearing::Recording::default();
    let mut log_probe =
        (verify && args.iter().any(|a| a == "--log-test")).then(log_check::Probe::default);
    let ui_only = verify && args.iter().any(|a| a == "--ui-only");
    let mut pack_probe = pack_check::Probe::default();
    let mut armoury_probe =
        (verify && args.iter().any(|a| a == "--armoury-test")).then(armoury_check::Probe::default);
    let mut screens = verify.then(|| screens::Probe::read(args)).flatten();
    let target_test = verify && args.iter().any(|a| a == "--target-test");
    let mut movie = if verify && !window_test && args.iter().any(|a| a == "--record") {
        use std::process::{Command, Stdio};
        Some(
            Command::new("ffmpeg")
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-y",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgb24",
                    "-s",
                    "1280x720",
                    "-r",
                    if motion.is_some() { "50" } else { "25" },
                    "-i",
                    "pipe:0",
                    "-an",
                    "-c:v",
                    "libx264",
                    "-preset",
                    "veryfast",
                    "-crf",
                    "16",
                    "-pix_fmt",
                    "yuv420p",
                    "-movflags",
                    "+faststart",
                    "target/mines-video.mp4",
                ])
                .stdin(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Cannot record preview. {e}"))?,
        )
    } else {
        None
    };
    let store = ConfigStore::create()?;
    let mut cfg = store.startup("-window -nocutscenes");
    // The HUD and the 3D picker share a widescreen viewport, even if the
    // base engine is set to the classic 4:3 aspect ratio.
    cfg.render.quality.classic_aspect = false;
    // Silver Mines sets the actual monitor dimensions before publishing
    // each scene. A second fit to the previous drawable causes a frame of lag.
    cfg.render.quality.native = false;
    // Let small windows and full-size displays use the same selected mode.
    cfg.render.quality.all_dlss_modes = true;
    let opts = run_options(&cfg, SIZE);
    // macOS does not search the app's Frameworks directory by library name.
    // Use the same bundled libraries and overrides as the classic launcher.
    let media = crate::paths::media_libs();
    let audio = if verify {
        None
    } else {
        use vtm_audio::openal::{BusOutput, OpenAl};
        OpenAl::load(media.as_deref())
            .and_then(|al| BusOutput::open_device(al, None, crate::sound::BUS_RATE))
            .map_err(|e| log::warn!("No sound output: {e}"))
            .ok()
    };
    let mut setup = play_setup(game, store.dir(), audio, media, true, None, false);
    setup.game_folder_saves = false;
    let step_ms = if let Some(s) = &script {
        s.step
    } else if motion.is_some() {
        motion::STEP
    } else if movie.is_some()
        || sweep_test
        || (tour.is_some() && args.iter().any(|a| a == "--air-sequence"))
    {
        40
    } else if tour.as_ref().is_some_and(|t| t.magic()) {
        spells::STEP
    } else {
        100
    };
    // With no device to drain the bus, samples would never finish in a test.
    setup.virtual_step = verify.then_some(step_ms);
    setup.keep_active = window_test;
    setup.config_dir = None;
    // Keep regression captures deterministic unless ray tracing is the test.
    // In play the hardware decision is made by the renderer. The saved
    // preference is applied before the first scene is prepared.
    setup.rt.try_rt = !no_rt && (!verify || ray_test);
    setup.rt.step = Some(0);
    let hd_test = verify && args.iter().any(|a| a == "--hd-test");
    let original_test = verify && args.iter().any(|a| a == "--original-test");
    if hd_test && original_test {
        return Err("Choose --hd-test or --original-test for a capture.".into());
    }
    let dlss_test = if verify && let Some(i) = args.iter().position(|a| a == "--dlss") {
        Some(crate::run::parse_dlss(
            args.get(i + 1).ok_or("Missing --dlss mode")?,
        )?)
    } else {
        None
    };
    setup.dlss.try_ngx = (!verify || dlss_test.is_some()) && !args.iter().any(|a| a == "--no-dlss");
    setup.dlss.step = dlss_test;
    // The kinds or the directions of the surfaces as colours instead of the world.
    if verify && let Some(i) = args.iter().position(|a| a == "--show-surfaces") {
        let view = args.get(i + 1).ok_or("Missing --show-surfaces view")?;
        setup.show_surfaces = Some(crate::run::parse_surface_view(view)?);
    }
    // play_setup already discovers the HD folder. Ordinary verification
    // stays independent of local artwork. The original comparison loads
    // the same pack and disables it through the player's texture switch.
    if verify && !hd_test && !original_test {
        setup.hd_textures = None;
    }
    let hooks = build_hooks(setup, game, &cfg, &opts, verify && !window_test)?;
    if !hooks.presenter.captures() {
        return Err("A graphics device is required to play Silver Mines.".into());
    }
    let clock = if verify {
        Clock::pinned(vtm_platform::time::ClockPins {
            step_ms,
            ..Default::default()
        })
    } else {
        Clock::real()
    };
    let input = Input::new(InputConfig {
        real_input: !verify || script.is_some(),
        game_size: SIZE,
        buffer_moves: false,
        ..Default::default()
    });
    let mut eng = Engine::new(FrameClock::start(clock), input, opts, hooks);
    let mut test_size = if verify && movie.is_none() {
        if args.iter().any(|a| a == "--small-test") {
            (960, 540)
        } else if args.iter().any(|a| a == "--wide-test") {
            (1680, 720)
        } else if args.iter().any(|a| a == "--1080p-test") {
            (1920, 1080)
        } else if args.iter().any(|a| a == "--1600p-test") {
            (2560, 1600)
        } else if args.iter().any(|a| a == "--tall-test") {
            (1280, 800)
        } else if args.iter().any(|a| a == "--classic-aspect-test") {
            (1280, 960)
        } else {
            SIZE
        }
    } else {
        SIZE
    };
    let play_save = verify && args.iter().any(|a| a == "--continue-test");
    let continuous = verify && args.iter().any(|a| a == "--campaign-test");
    let routed = continuous || play_save || verify && args.iter().any(|a| a == "--route-test");
    let mut seed = if routed && let Some(n) = args.iter().position(|a| a == "--seed") {
        args.get(n + 1)
            .ok_or("Pass a numeric scenario seed")?
            .parse::<u64>()
            .map_err(|e| e.to_string())?
            .max(1)
    } else if verify {
        // The tour covers a genuine loss and retry. With Anezka, the
        // standard seed can win even if Christof passes every turn.
        if args.iter().any(|a| a == "--tour-test") {
            4
        } else {
            1234
        }
    } else {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64
    };

    let mut saves = if verify {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir =
            PathBuf::from("target").join(format!("mines-check-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Some(dir)
    } else {
        Some(campaign_dir(
            game.parent().unwrap_or(game),
            args.iter().any(|a| a == "--prague-profile"),
        )?)
    };
    let mut load_check = if verify {
        continuity::LoadCheck::stage(args, &mut saves)?
    } else {
        None
    };
    let check_profile = verify && args.iter().any(|a| a == "--with-profile");
    let mut check_save = if verify && let Some(n) = args.iter().position(|a| a == "--check-save") {
        let path = Path::new(args.get(n + 1).ok_or("Pass a checkpoint to read")?);
        let expected = Campaign::read(path)?;
        if check_profile {
            let source = path.parent().ok_or("Missing saved profile directory")?;
            if source.join("lighting.json").is_file() {
                std::fs::copy(
                    source.join("lighting.json"),
                    saves.as_ref().unwrap().join("lighting.json"),
                )
                .map_err(|e| format!("Cannot copy lighting preferences. {e}"))?;
            }
            for name in ["quick.json", "controls.json", "interface.json"] {
                std::fs::copy(source.join(name), saves.as_ref().unwrap().join(name))
                    .map_err(|e| format!("Cannot copy {name}. {e}"))?;
            }
        }
        std::fs::copy(path, saves.as_ref().unwrap().join("autosave.json"))
            .map_err(|e| e.to_string())?;
        Some(expected)
    } else {
        None
    };
    if play_save && check_save.is_none() {
        return Err("--continue-test needs --check-save and a copy of the autosave.".into());
    }
    let mut startup = !lighting;
    let has_save = saves
        .as_ref()
        .is_some_and(|s| s.join("autosave.json").exists());
    let restored = saves
        .as_ref()
        .filter(|_| !lighting)
        .and_then(|dir| Campaign::read(&dir.join("autosave.json")).ok());
    let unreadable = has_save && restored.is_none();
    let build = if verify {
        Build::from_args(args)
    } else {
        Build::Standard
    };
    let loot_seed = if verify && let Some(idx) = args.iter().position(|a| a == "--loot-seed") {
        args.get(idx + 1)
            .ok_or("Pass a loot seed")?
            .parse::<u64>()
            .map_err(|e| e.to_string())?
            .max(1)
    } else {
        build.seed(seed)
    };
    let mut campaign = if lighting {
        if let Some(t) = &tour {
            t.first()
        } else if skyline {
            lighting::visit(crate::scene3d::atmosphere::Place::OldTown)
        } else if workshop {
            lighting::visit(crate::scene3d::atmosphere::Place::Smithy)
        } else {
            lighting::scene(false)
        }
    } else {
        restored.unwrap_or_else(|| Campaign::default().with_finds(loot_seed))
    };
    let mut review = None;
    let mut initial = Gate::new(seed, campaign.clone(), saves.clone());
    if original_test {
        initial.settings.hd_textures = false;
    }
    if let Some(step) = dlss_test {
        initial.settings.dlss = step;
    }
    let level = if verify && let Some(n) = args.iter().position(|a| a == "--level") {
        args.get(n + 1)
            .and_then(|name| Level::named(name))
            .ok_or("Pass story, standard or ruthless after --level")?
    } else {
        initial.settings.level
    };
    if lighting {
        initial.saves = None;
    }
    if let Some(mut w) = eng.hooks.host.window() {
        w.allow_resize(if window_test {
            "Silver Mines - display check"
        } else if lighting {
            "Redemption Gate | World lighting"
        } else if args.iter().any(|a| a == "--mine-start") {
            "Redemption Gate | Silver Mines - Dark Ages V20"
        } else {
            "Redemption Gate | Dark Ages V20"
        })
        .map_err(|e| e.to_string())?;
        let mode = Mode::from_args(args).unwrap_or(initial.settings.mode);
        initial.apply_window(&mut w, mode, window_test)?;
    }
    eng.core.gate = Some(initial);
    if !eng.frame() {
        return Err("Could not start engine".into());
    }
    let socket_test = verify && args.iter().any(|a| a == "--socket-test");
    let mut test = Check {
        first_cache: socket_test.then(armoury_check::FirstCache::default),
        build,
        first_arrow: sweep_test && build == Build::Bow,
        loot_seed,
        lessons: args
            .iter()
            .any(|a| a == "--training-test")
            .then(lessons::Lessons::default),
        double_health: args.iter().any(|a| a == "--double-health"),
        level,
        book: args.iter().any(|a| a == "--book-specialties"),
        window_test,
        volume_probe: ui_only.then_some(0),
        ray_test,
        quality_test: hd_test && dlss_test == Some(2),
        routed,
        probe: if routed { PROBES } else { 0 },
        expanded: args.iter().any(|a| a == "--expanded"),
        start_mode: Mode::from_args(args).unwrap_or_default(),
        tactics: args
            .iter()
            .any(|a| matches!(a.as_str(), "--tactics" | "--direct-pair")),
        direct_pair: args.iter().any(|a| a == "--direct-pair"),
        prepared: socket_test || build != Build::Standard || args.iter().any(|a| a == "--prepared"),
        ..Default::default()
    };
    test.story.bare = verify && args.iter().any(|a| a == "--torch-test");
    test.story.enabled =
        continuous || test.story.bare || verify && args.iter().any(|a| a == "--story-test");
    if test.story.enabled {
        // The mine-only preflight starts its own new campaigns.
        test.probe = PROBES;
    }
    test.story.tour = args.iter().any(|a| a == "--tour-test");
    test.story.alternate = args.iter().any(|a| a == "--alternate-test");
    test.story.listen = args.iter().any(|a| a == "--listen-test");
    let mut history = vec![];
    let mut feed = vec![];
    let mut book = story::log::Book::default();
    let mut resume = None;
    let mut retry_in_pack = false;
    let mut audit = chronicle::JourneyAudit::default();
    if verify && let Some(n) = args.iter().position(|v| v == "--chapter-test") {
        audit.check_turns = args.iter().any(|a| a == "--freeze-test");
        audit.company_test = args.iter().any(|a| a == "--company-test");
        audit.powers.enabled = args.iter().any(|a| a == "--discipline-test");
        audit.effects_test = args.iter().any(|a| a == "--effects-test");
        audit.loot_test = args.iter().any(|a| a == "--loot-test");
        audit.coverage = if args.iter().any(|a| a == "--clear-test") {
            2
        } else {
            u8::from(args.iter().any(|a| a == "--survey-test"))
        };
        audit.alternate = test.story.alternate;
        audit.skip =
            (audit.alternate && !test.story.listen) || args.iter().any(|a| a == "--skip-chapter");
        audit.phase = args
            .get(n + 1)
            .and_then(|s| s.parse().ok())
            .ok_or("Pass a phase number")?;
        if check_save.is_none() {
            return Err("Chapter check requires --check-save".into());
        }
        test.welcome = WELCOME;
        test.probe = PROBES;
    }
    if armoury_probe.is_some() && audit.phase == 0 {
        return Err("Use --armoury-test with --chapter-test and --check-save.".into());
    }
    let fresh_run = continuous && check_save.is_none();
    if continuous
        && (check_save.is_some() != (audit.phase > 0)
            || play_save
            || lighting
            || test.story.bare
            || window_test)
    {
        return Err(
            "Use --campaign-test alone or resume a debug leg with --check-save and --chapter-test."
                .into(),
        );
    }
    let mut focus = continuity::Focus::default();
    let mut legacy_step = 0;
    let restart = if continuous || args.iter().any(|a| a == "--new-story-test") {
        Action::Story
    } else {
        Action::New
    };
    let mut previous = None;
    let mut importing_preview = false;
    if let Some(s) = script.as_mut() {
        s.first(
            saves.as_deref(),
            &mut campaign,
            &mut resume,
            &mut startup,
            &mut seed,
        )?;
        test_size = s.size;
    }
    let mut spent = spent::Spent::default();
    'load: loop {
        spent.load();
        let n = campaign.floor;
        let (level, scene) = campaign.scene();
        let beginning = campaign.journey.room == prague::Room::Night && campaign.at.is_none();
        let mut gate = Gate::enter_campaign(seed, campaign, saves.clone());
        // Play always uses the current screen. Archived rehearsal scripts and
        // comparison checks can still exercise the previous drawing path.
        gate.hud.new_screen = match &script {
            Some(s) => s.new_screen(),
            None => !verify,
        } || args.iter().any(|a| a == "--new-screen");
        if verify
            && startup
            && gate.hud.new_screen
            && script.is_none()
            && load_check.is_none()
            && check_save.is_none()
            && test.welcome == 0
        {
            gate.settings.exploding = !test.book;
            gate.settings.double_health = test.double_health;
            gate.settings.level = test.level;
            gate.save_interface();
        }
        let whole = args.iter().any(|a| a == "--main-menu");
        gate.menu.story = if verify {
            whole || test.story.enabled || load_check.is_some() || restart == Action::Story
        } else {
            whole || !args.iter().any(|a| a == "--mine-start")
        };
        gate.menu.art = game
            .parent()
            .map(|root| root.join("Preview/World/02-4-golden.png"));
        if original_test {
            gate.settings.hd_textures = false;
        }
        if let Some(step) = dlss_test {
            gate.settings.dlss = step;
        }
        if lighting {
            // Nothing in the review loop may advance or replace a campaign.
            gate.saves = None;
            if let Some((previous, settings)) = review.take() {
                gate.lab = previous;
                gate.settings = settings;
            }
            if !camera_test {
                gate.lab.review(std::mem::take(&mut skyline));
            }
            if let Some(step) = tour.as_ref().and_then(|t| t.rt_step) {
                gate.settings.ray_tracing = step;
            }
        }
        gate.trails = !args.iter().any(|a| a == "--no-trails");
        gate.sound.trace = sound_trace;
        gate.sound.recording = sound_trace || movie.is_some() || motion.is_some();
        recorded_audio.cut();
        if startup {
            gate.startup = true;
            gate.has_save = has_save && !unreadable;
            gate.unreadable = unreadable;
            gate.panel = Panel::Start;
            startup = false;
        }
        gate.blood_bar();
        gate.resume = resume.take();
        let loading_quick = gate.resume.is_some();
        eng.core.gate = Some(gate);
        eng.developer_start(&level, &scene);
        let g = eng.core.gate.as_mut().unwrap();
        if let Some(h) = eng.hooks.game.live() {
            g.restore_chests(&h);
        }
        g.verify_fast = verify && !window_test && !endurance && !lighting && script.is_none();
        g.lab.eyes = !verify || args.iter().any(|a| a == "--eyes-test");
        if verify && args.iter().any(|a| a == "--classic") && test.probe >= PROBES - 1 {
            g.preset(keys::Set::Mines);
        }
        if g.units.is_empty()
            || g.units.iter().any(|u| u.alive() && u.id == 0)
            || g.map.faces.is_empty()
        {
            return Err(format!("Cannot load {scene} and its actors"));
        }
        if g.units.iter().filter(|u| u.alive()).count()
            + if g.campaign.population() == 0 {
                0
            } else {
                // Some only step out in their scenes.
                g.campaign.level().defeated.len() + g.campaign.waiting()
            }
            != g.campaign.population() + g.team()
        {
            return Err(format!("Unexpected actor count in {scene}"));
        }
        if !loading_quick {
            g.history = std::mem::take(&mut history);
            g.feed = std::mem::take(&mut feed);
            g.book = std::mem::take(&mut book);
            g.log(format!("Entered {}.", g.campaign.title()));
        }
        g.begin_scene(game, beginning && !lighting)?;
        // An exact turn carries its own retry point, even when exploring.
        // Simply inspecting a preview must also leave My Saves intact.
        if !lighting && !loading_quick && !importing_preview {
            g.save(false);
        }
        if std::mem::take(&mut retry_in_pack) {
            g.panel = Panel::Inventory;
            g.hud.filter = 1;
            g.note = if let Some(i) = g.campaign.bag.spare_armor() {
                format!("Before battle   /   {} available to equip.", i.name())
            } else {
                "Check your equipment before you re-enter the fight.".into()
            };
        }
        test.scene();
        let mut tactical_tick = 0;
        // A swing cut short by a load is filmed again from its start.
        sweep_tick = None;
        for tick in 0u32.. {
            let g = eng.core.gate.as_mut().unwrap();
            g.tend_saves();
            if g.exit {
                break 'load;
            }
            if let Some(mut w) = eng.hooks.host.window() {
                if let Some(m) = g.display.request.take() {
                    g.apply_window(&mut w, m, window_test)?;
                }
                if w.pixel_size().0 > 0 && w.pixel_size().1 > 0 {
                    g.display.pixels = w.pixel_size();
                }
                if window_test
                    && (w.actual_mode() != g.settings.mode.native()
                        || g.display.pixels.0 == 0
                        || g.display.pixels.1 == 0)
                {
                    return Err(format!(
                        "Unexpected native display {:?} {:?}",
                        w.actual_mode(),
                        g.display.pixels
                    ));
                }
            } else {
                g.display.pixels = test_size;
            }
            let logical = g.layout().size;
            if eng.core.input.config().game_size != logical {
                eng.core.input.set_game_size(logical.0, logical.1);
                g.hud.drag = None;
                g.hud.resize = None;
                g.hud.moving = None;
            }
            if let Some(next) = g.reload.take() {
                saver::flush();
                importing_preview = g.startup
                    && (g.panel == Panel::Saves || g.saves_open())
                    && g.hud.browsing_playtest;
                audit.entering(&next);
                if let Some(m) = &mut motion {
                    m.loading();
                }
                if !g.fresh && g.resume.is_none() && g.campaign.loot_seed == next.loot_seed {
                    g.sync_xp(next.xp(), "Chronicle");
                    g.announce_heirlooms(&next);
                }
                if lighting {
                    review = Some((std::mem::take(&mut g.lab), g.settings.clone()));
                }
                seed = if verify && test.probe == PROBES - 1 {
                    1234
                } else {
                    g.rng.wrapping_add(1)
                };
                campaign = next;
                resume = g.resume.take();
                retry_in_pack = g.retry_in_pack;
                book = if g.fresh {
                    Default::default()
                } else {
                    std::mem::take(&mut g.book)
                };
                feed = if g.fresh {
                    vec![]
                } else {
                    std::mem::take(&mut g.feed)
                };
                history = if g.fresh {
                    vec![]
                } else {
                    std::mem::take(&mut g.history)
                };
                continue 'load;
            }
            let mut shot = None;
            let mut frame = false;
            let tactical_frame = camera_test && !g.cinematic();
            if let Some(s) = script.as_mut() {
                match s.before(&mut eng)? {
                    script::Flow::Go => {}
                    script::Flow::Done => break 'load,
                    script::Flow::Restart => {
                        campaign = Campaign::default();
                        s.first(
                            saves.as_deref(),
                            &mut campaign,
                            &mut resume,
                            &mut startup,
                            &mut seed,
                        )?;
                        test_size = s.size;
                        (history, feed) = (vec![], vec![]);
                        book = Default::default();
                        continue 'load;
                    }
                }
                test_size = s.size;
            } else if let Some(probe) = screens.as_mut()
                && test.resumed.is_some()
            {
                let h = eng.hooks.game.live().ok_or("Missing live world")?;
                if probe.step(g, &h, &mut eng.core.input, tick, &mut shot)? {
                    break 'load;
                }
                eng.core.want_capture = !probe.cost;
                g.hud.views.capture = true;
            } else if let Some(probe) = armoury_probe.as_mut()
                && test.resumed.is_some()
            {
                if probe.step(g, &mut eng.core.input, tick, &mut shot)? {
                    break 'load;
                }
                eng.core.want_capture = true;
                g.hud.views.capture = true;
            } else if ui_only && test.welcome >= WELCOME && !pack_probe.complete {
                shot = pack_probe.step(g, &mut eng.core.input, tick)?;
                eng.core.want_capture = true;
                g.hud.views.capture = true;
            } else if let Some(probe) = log_probe.as_mut()
                && probe.active(g)
            {
                if probe.step(g, &mut eng.core.input, tick, &mut shot)? {
                    break 'load;
                }
                // The fast verifier skips rendering without a readback. The next
                // step needs fresh hit regions even when no PNG was requested.
                eng.core.want_capture = true;
                g.hud.views.capture = true;
            } else if camera_test && !tactical_frame {
                if tactical_tick != 0 || tick > 360 {
                    return Err(format!(
                        "Lost tactical camera to a scene at {} / {tactical_tick} / {tick}",
                        g.campaign.title()
                    ));
                }
                if g.story.talk.as_ref().is_some_and(|talk| talk.waiting) {
                    click_action(g, &mut eng.core.input, Action::Answer(0), tick)?;
                } else if tick % 5 == 1 {
                    press(&mut eng.core.input, Dik::ESCAPE, tick);
                }
            } else if camera_test {
                let t = tour.as_ref().unwrap();
                if tactical_tick == camera::TICKS {
                    let Some(next) = t.stop(camera_check.index + 1) else {
                        break 'load;
                    };
                    camera_check.next();
                    campaign = next;
                    continue 'load;
                }
                shot = camera_check.step(g, &mut eng.core.input, tactical_tick)?;
                g.hud.views.capture = shot.is_some();
                eng.core.want_capture = shot.is_some();
            } else if title_shot {
                // First-run setup renders the menu from the player's own Old Town.
                // This detached camera has no campaign writer or saved light profile.
                if tick == 8 {
                    g.light_edit(lighting::Edit::Preset(2));
                    g.light_edit(lighting::Edit::Hide);
                }
                if tick == 18 {
                    shot = Some("title".into());
                    g.hud.views.capture = true;
                    eng.core.want_capture = true;
                }
            } else if lighting && verify {
                shot = if let Some(t) = &mut tour {
                    t.step(g, &mut eng.core.input, tick, saves.as_deref().unwrap())?
                } else {
                    lighting_pass.step(g, &mut eng.core.input, tick, saves.as_deref().unwrap())?
                };
                g.hud.views.capture = shot.is_some();
                eng.core.want_capture = shot.is_some();
            } else if target_test {
                if test.aim.next_floor(g) {
                    if n == 3 {
                        test.aim.complete()?;
                        break 'load;
                    }
                    campaign = Campaign::default();
                    campaign.floor = n + 1;
                    continue 'load;
                }
                shot = test.aim.probe(g, &mut eng.core.input, tick)?;
                g.hud.views.capture = true;
                eng.core.want_capture = true;
            } else if let Some(load) = &mut load_check {
                if load.step(g, &mut eng.core.input, tick, &mut shot)? {
                    break 'load;
                }
                g.hud.views.capture = true;
                eng.core.want_capture = true;
            } else if let Some(c) = &check_save
                && test.resumed.is_none()
            {
                let step = if tick < 4 {
                    0
                } else {
                    legacy_step += 1;
                    legacy_step
                };
                let dir = g.saves.as_ref().unwrap();
                match step {
                    2 => {
                        if !g.startup || !g.has_save || g.panel != Panel::Start {
                            return Err("Missing autosave on title screen".into());
                        }
                        if check_profile {
                            let mut expected: Settings = serde_json::from_slice(
                                &saver::read(&dir.join("interface.json"))
                                    .map_err(|e| e.to_string())?,
                            )
                            .map_err(|e| e.to_string())?;
                            expected.sanitize();
                            Gate::apply_powers(&mut expected, &g.campaign);
                            if g.settings != expected {
                                let (a, b) = (
                                    serde_json::to_value(&expected).unwrap(),
                                    serde_json::to_value(&g.settings).unwrap(),
                                );
                                let changes = a
                                    .as_object()
                                    .unwrap()
                                    .iter()
                                    .filter(|(k, v)| b.get(*k) != Some(*v))
                                    .map(|(k, _)| k)
                                    .collect::<Vec<_>>();
                                return Err(format!(
                                    "Changed saved interface settings {changes:?}"
                                ));
                            }
                            let count = g.keys.verify_profile(&dir.join("controls.json"))?;
                            println!(
                                "Verified {count} saved bindings, {:?} display, {} rows and RT level {}.",
                                expected.mode, expected.rows, expected.ray_tracing
                            );
                        }
                        shot = Some("continue".to_string());
                    }
                    3 => click_action(g, &mut eng.core.input, restart, tick)?,
                    4 if g.new_screen() && g.ui.ask.is_none() && tick < 24 => legacy_step -= 1,
                    4 => {
                        if g.shown_panel() != Panel::Confirm {
                            return Err(format!(
                                "New did not ask before replacing the autosave. {:?}, active {:?}, question {}, {}",
                                g.shown_panel(),
                                g.ui.windows.front(),
                                g.ui.ask.is_some(),
                                g.note
                            ));
                        }
                        press(&mut eng.core.input, Dik::ESCAPE, tick);
                    }
                    5 if g.new_screen() && g.shown_panel() != Panel::Start && tick < 32 => {
                        legacy_step -= 1
                    }
                    5 => {
                        if g.shown_panel() != Panel::Start
                            || &Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?
                                != c
                        {
                            return Err(
                                "Starting then cancelling a new run changed the save".into()
                            );
                        }
                        click_action(g, &mut eng.core.input, Action::Open(Panel::Saves), tick)?;
                    }
                    6 if g.new_screen() => {
                        g.settle_slots();
                        shot = Some("load-menu".to_string());
                        if !choose_save(g, &mut eng.core.input, 0, tick)? && tick < 64 {
                            legacy_step -= 1;
                        }
                    }
                    6 => {
                        shot = Some("load-menu".to_string());
                        if restart == Action::Story {
                            press(&mut eng.core.input, Dik::HOME, tick);
                            press(&mut eng.core.input, Dik::RETURN, tick);
                        } else {
                            click_action(g, &mut eng.core.input, Action::ReadSlot(0), tick)?;
                        }
                    }
                    7 if g.new_screen() && g.startup && tick < 64 => legacy_step -= 1,
                    7 => shot = Some("resume".to_string()),
                    8 | 19 => {
                        // Exploration advances between the load and the proof frame.
                        // Verify the exact persisted clock as well as the live sheet.
                        let mut loaded = c.clone();
                        g.check_loaded_scene(&mut loaded)?;
                        // Loading a legacy save can immediately checkpoint recovered bodies.
                        // Compare against the independently validated migration, before time advances.
                        let checkpoint_changed = c.journey != g.checkpoint.journey
                            && loaded.journey != g.checkpoint.journey;
                        let mut expected = loaded.journey;
                        if expected.room == prague::Room::Place(63) {
                            // The first morning in Prague is told as soon as the room opens.
                            expected.story.marks.insert(prague::MORNING);
                        }
                        let mut placed = g.checkpoint.party.clone();
                        for (member, old) in placed.others.iter_mut().zip(&c.party.others) {
                            // A new companion receives a navigable place in the formation at first load.
                            if old.at.is_none()
                                && member.at.is_some_and(|p| distance(p, g.hero().at) <= 300.)
                            {
                                member.at = None;
                            } else if let Some(p) = old.at
                                && let ground = g.map.locate(p).1
                                && distance(ground, p) <= 16.
                                && member.at == Some(ground)
                            {
                                // A formation step interpolates across edges. Reopening it
                                // projects that point onto the walkable face.
                                member.at = Some(p);
                            }
                        }
                        if let Some(b) = expected.vitae.as_mut()
                            && let Some(live) = g.campaign.vitae()
                        {
                            b.elapsed(if live.spent == 0 {
                                3000 - b.clock
                            } else {
                                live.clock.saturating_sub(b.clock)
                            });
                        }
                        if g.startup
                            || g.panel != Panel::World
                            || c.floor != g.campaign.floor
                            || c.loot_seed != g.campaign.loot_seed
                            || c.training != g.campaign.training
                            || c.trained_gun != g.campaign.trained_gun
                            || c.study != g.campaign.study
                            || c.double_health != g.campaign.double_health
                            || c.exploding != g.campaign.exploding
                            || c.bag != g.campaign.bag
                            || checkpoint_changed
                            || expected != g.campaign.journey
                            || c.party != placed
                            || c.wounds != g.hero().f.wounds
                            || c.at.is_some_and(|p| {
                                distance(p, g.hero().at) > 2.
                                    && (distance(p, g.hero().at) > 16.
                                        || g.map.locate(p).1 != g.hero().at)
                            })
                            || loaded.floors != g.campaign.floors
                        {
                            return Err(format!(
                                "Checkpoint changed during scene load. Sheet {} / party {} / story {} / clock {} / wounds {}→{} / position {:?}→{:?}",
                                c.bag != g.campaign.bag
                                    || c.training != g.campaign.training
                                    || c.study != g.campaign.study
                                    || c.trained_gun != g.campaign.trained_gun,
                                c.party != placed,
                                checkpoint_changed,
                                expected != g.campaign.journey,
                                c.wounds,
                                g.hero().f.wounds,
                                c.at,
                                g.hero().at
                            ));
                        }
                        if audit.phase > 0 {
                            test.resumed = Some(g.campaign.floor);
                        } else if play_save && !check_profile && step == 8 {
                            test.continue_run(g)?;
                        } else if step == 19 {
                            println!(
                                "Verified New cancellation, Load My Saves, confirmed restart and recovery of {} from Previous with position, progress, equipment and health intact.",
                                g.campaign.title()
                            );
                            if !check_profile {
                                break 'load;
                            }
                            keypress(g, &mut eng.core.input, Bind::QuickLoad, tick);
                        } else {
                            previous = Some(g.snapshot());
                            press(&mut eng.core.input, Dik::ESCAPE, tick);
                        }
                    }
                    21 => {
                        g.verify_quick_restore(&dir.join("quick.json"))?;
                        shot = Some("previous-turn".to_string());
                    }
                    22 if play_save => test.continue_run(g)?,
                    22 => break 'load,
                    9 => click_action(g, &mut eng.core.input, Action::Title, tick)?,
                    11 if g.new_screen() && g.ui.ask.is_none() && tick < 90 => legacy_step -= 1,
                    11 if g.new_screen() => click_spot(g, &mut eng.core.input, "Answer(0)", tick)?,
                    10 | 11 => click_action(g, &mut eng.core.input, restart, tick)?,
                    12 if restart == Action::Story => {
                        if !g.cinematic() || g.campaign.journey.room != prague::Room::Night {
                            return Err("Starting the story did not open the convent.".into());
                        }
                        press(&mut eng.core.input, Dik::ESCAPE, tick);
                    }
                    13 => {
                        if g.panel != Panel::World
                            || g.campaign.total() != 0
                            || g.campaign.floor != 1
                            || g.campaign.loot_seed == 0
                            || g.campaign.loot_seed == c.loot_seed
                            || previous.as_ref()
                                != Some(&Campaign::read(&dir.join("previous.json"))?)
                        {
                            return Err("Starting over failed to retain the last checkpoint".into());
                        }
                        press(&mut eng.core.input, Dik::ESCAPE, tick);
                    }
                    14 => click_action(g, &mut eng.core.input, Action::Open(Panel::Saves), tick)?,
                    15 if g.new_screen() => {
                        g.settle_slots();
                        if g.desk.slots.get(6).is_none_or(|s| s.damaged.is_some()) {
                            return Err("Missing Previous checkpoint".into());
                        }
                        shot = Some("previous".to_string());
                    }
                    15 => {
                        if !g.hud.slots.get(6).is_some_and(|s| s.loadable)
                            || g.hud.regions().any(|(_, a)| a == Action::WriteSlot(6))
                        {
                            return Err("Previous must be loadable and read-only".into());
                        }
                        shot = Some("previous".to_string());
                    }
                    16 if g.new_screen() => {
                        if !choose_save(g, &mut eng.core.input, 6, tick)? && tick < 144 {
                            legacy_step -= 1;
                        }
                    }
                    17 if g.new_screen() => {
                        if g.ui.ask.is_some() {
                            click_spot(g, &mut eng.core.input, "Answer(0)", tick)?;
                        }
                    }
                    16 | 17 => click_action(g, &mut eng.core.input, Action::ReadSlot(6), tick)?,
                    _ => {}
                }
                g.hud.views.capture = true;
                eng.core.want_capture = true;
            } else if continuous
                && audit.phase == 0
                && g.shown_panel() == Panel::Victory
                && test.complete(g)?
            {
                // Use the same Return to Prague button as the player. A broken
                // link here must fail even when each chapter works in isolation.
                click_action(g, &mut eng.core.input, Action::Route, tick)?;
                check_save = Some(audit.advance(g)?);
                test.resumed = Some(g.campaign.floor);
                eng.core.want_capture = false;
                g.hud.views.capture = false;
            } else if fresh_run
                && (29..60).contains(&audit.phase)
                && let Some(name) = focus.check(g, &mut eng.core.input, tick)?
            {
                shot = Some(name);
                eng.core.want_capture = true;
                g.hud.views.capture = true;
            } else if audit.phase > 0 {
                let handle = eng.hooks.game.live().ok_or("Missing chapter world")?;
                // A new choice starts its short guard on the first *paint*.
                // Let that happen before counting an answer in a branch.
                let choice = g
                    .story
                    .talk
                    .as_ref()
                    .filter(|t| t.waiting && g.new_screen());
                let asking = choice.is_some();
                let guarded =
                    choice.is_some_and(|t| !t.pages.open(g.ui.wire.now)) || waiting_for_paint(g);
                if !guarded && !motion.as_mut().is_some_and(|m| m.begin(g)) {
                    shot = audit.step(
                        g,
                        &mut eng.core.input,
                        tick,
                        check_save.as_ref().unwrap(),
                        &handle,
                    )?;
                }
                if let Some(m) = motion.as_ref().filter(|m| m.active()) {
                    shot = m.frame(g, &mut eng.core.input);
                    frame = movie.is_some();
                }
                if continuous {
                    shot = shot.map(|name| format!("leg-{}-{name}", audit.phase));
                }
                if audit.finished {
                    if audit.powers.enabled && !audit.powers.verified() {
                        return Err("Discipline replay did not finish in this chapter.".into());
                    }
                    if !continuous || audit.phase == 60 {
                        break 'load;
                    }
                    check_save = Some(audit.advance(g)?);
                    continue;
                }
                // A freshly loaded room needs a HUD pass before the test can click its tracker.
                eng.core.want_capture = shot.is_some()
                    || frame
                    || tick == 2
                    || asking
                    || matches!(g.shown_panel(), Panel::Loot(_))
                    || g.new_screen()
                        && (g.ui.windows.any() || g.ui.ask.is_some() || g.ui.menu.is_some())
                    || (audit.company_test && !audit.formed)
                    || (audit.powers.enabled
                        && !audit.powers.verified()
                        && (matches!(g.phase, Phase::Player | Phase::React)
                            || (audit.phase == 55
                                && g.campaign.journey.room == prague::Room::Place(112))))
                    || (audit.loot_test
                        && matches!(g.campaign.journey.room, prague::Room::Place(29 | 30))
                        && g.phase == Phase::Explore
                        && g.ready());
                g.hud.views.capture = eng.core.want_capture;
            } else if verify {
                if ui_only && test.welcome >= WELCOME {
                    println!(
                        "Display and HUD checks finished. Final mode {:?}, drawable {:?}.",
                        g.settings.mode, g.display.pixels
                    );
                    break 'load;
                }
                if test.complete(g)? {
                    break 'load;
                }
                if g.phase == Phase::Player
                    && g.panel == Panel::World
                    && g.ready()
                    && !g.hero().acted
                    && g.rules.grip.is_some_and(|p| p.clinch)
                    && !g.can_plan(Plan::Escape)
                    && g.can_plan(Plan::Pain)
                {
                    keypress(g, &mut eng.core.input, Bind::Pain, tick);
                } else if g.phase == Phase::Player
                    && g.panel == Panel::World
                    && g.ready()
                    && g.rules.grip.is_some_and(|p| p.clinch)
                    && g.can_plan(Plan::Escape)
                {
                    let h = eng.hooks.game.live().ok_or("Missing clinch")?;
                    g.act(&h, Action::Plan(Plan::Escape));
                } else if turn_test && light_turn.active(g) {
                    shot = light_turn.check(g, &mut eng.core.input, tick)?;
                    if light_turn.finished() {
                        break 'load;
                    }
                } else if endurance
                    && held < HOLD_FRAMES
                    && g.phase == Phase::React
                    && g.panel == Panel::World
                {
                    let state = (g.rng, g.wits, g.round, g.current(), g.hero().f.wounds);
                    if *decision.get_or_insert(state) != state {
                        return Err("Combat advanced while waiting for a defense".into());
                    }
                    if held.is_multiple_of(1000) {
                        eprintln!("Defense held for {held} frames, RT {}", g.ray_tracing());
                    }
                    if held == 0 || held == HOLD_FRAMES - 1 {
                        shot = Some(format!("hold-{held}"));
                    }
                    held += 1;
                } else {
                    if held > 0 && held < HOLD_FRAMES {
                        return Err("Lost the incoming attack before a defense was chosen".into());
                    }
                    let handle = eng.hooks.game.live().ok_or("Missing mine world")?;
                    shot = test.step(g, &handle, &mut eng.core.input, tick, movie.is_some())?;
                }
                if sweep_test {
                    if sweep_tick.is_none()
                        && let Some(p) = g.pending.as_ref().filter(|p| p.who == HERO)
                    {
                        println!(
                            "Capturing {:?} with {:?} at 40 ms per frame, {} ms to impact.",
                            p.kind,
                            g.hero().f.weapon,
                            g.timer
                        );
                        if test.first_arrow && !p.kind.bow() {
                            return Err("Expected bow animation in the ranged comparison".into());
                        }
                        sweep_tick = Some(tick);
                    }
                    if let Some(first) = sweep_tick {
                        let j = tick - first;
                        if j >= 26 {
                            println!("Captured {j} consecutive frames including recovery.");
                            break 'load;
                        }
                        shot = Some(format!("swing-{j:02}"));
                    }
                }
                frame = movie.is_some() && test.record(g);
                eng.core.want_capture = shot.is_some() || frame || test.redraw;
                g.hud.views.capture = eng.core.want_capture;
            }
            let start = motion
                .as_ref()
                .filter(|m| m.active())
                .map(|_| std::time::Instant::now());
            let readback = eng.core.want_capture;
            let began = spent.begin();
            let running = eng.frame();
            spent.frame(began, readback);
            if !running {
                if verify {
                    return Err("Unexpected end of verification".into());
                }
                // Closing the window asks like Quit Game does when the last
                // autosave did not reach the disk.
                let h = eng.hooks.game.live();
                if let (Some(g), Some(h)) = (eng.core.gate.as_mut(), h)
                    && !g.may_leave(&h, Panel::Quit)
                {
                    eng.core.stay_open();
                    if let Some(mut w) = eng.hooks.host.window() {
                        w.keep_open();
                    }
                    continue;
                }
                break 'load;
            }
            if let Some(s) = script.as_mut() {
                s.after(&mut eng)?;
            }
            if shot.is_some()
                && let Some(t) = &tour
                && let Some(h) = eng.hooks.game.live()
                && let Some(line) = t.report(&h, eng.core.gate.as_ref().unwrap())
            {
                println!("{line}");
            }
            let mut sampled = false;
            if let (Some(m), Some(start)) = (&mut motion, start) {
                let handle = eng.hooks.game.live().ok_or("Missing motion world")?;
                sampled = m.inspect(&handle, eng.core.gate.as_ref().unwrap(), start, readback)?;
            }
            if tactical_frame {
                let h = eng.hooks.game.live().ok_or("Missing live world")?;
                camera_check.verify(&h, eng.core.gate.as_ref().unwrap(), tactical_tick)?;
                tactical_tick += 1;
            }
            if let Some(mixer) = eng
                .core
                .gate
                .as_ref()
                .and_then(|g| g.sound.capture.as_ref())
            {
                recorded_audio.capture(
                    mixer,
                    step_ms,
                    if motion.is_some() {
                        start.is_some()
                    } else {
                        frame || movie.is_none()
                    },
                );
            }
            if sound_trace {
                for event in &eng.core.events.events {
                    if let vtm_trace::dump::Event::Start(start) = event {
                        let listener = eng
                            .core
                            .gate
                            .as_ref()
                            .map(|g| g.hero().at)
                            .unwrap_or_default();
                        let metres = start
                            .pos
                            .map(|at| distance(listener, at.map(|x| x as f32)) / METRE);
                        println!(
                            "Sound {n} {tick} {} x{} gain {:.2} at {:?} m from {:?}",
                            start.name, start.loops, start.vol, metres, start.by
                        );
                    }
                }
            }
            eng.core.events.events.clear();
            if let Some(cap) = eng.core.take_capture() {
                let g = eng.core.gate.as_ref().unwrap();
                if lighting || test.welcome > 13 {
                    if (hd_test || original_test)
                        && (!g.display.hd_available
                            || g.display.hd_drawn != hd_test
                            || g.hd_textures() != hd_test)
                    {
                        return Err(format!(
                            "HD textures requested {}, device drew {}",
                            hd_test, g.display.hd_drawn
                        ));
                    }
                    if dlss_test.is_some()
                        && (g.display.dlss_drawn != g.dlss()
                            || match (g.dlss(), g.display.dlss_input) {
                                (0, None) => false,
                                (1, Some(size)) => size != g.target_size(),
                                (2.., Some((w, h))) => {
                                    w == 0 || h == 0 || w >= cap.width || h >= cap.height
                                }
                                _ => true,
                            })
                    {
                        return Err(format!(
                            "DLSS requested {}, device drew {} with input {:?} for output {:?}",
                            g.dlss(),
                            g.display.dlss_drawn,
                            g.display.dlss_input,
                            g.target_size()
                        ));
                    }
                }
                if ray_test
                    && test.welcome > 13
                    && (!g.display.rt_available || g.display.rt_drawn != g.ray_tracing())
                {
                    return Err(format!(
                        "Ray tracing requested {}, device drew {} on floor {}",
                        g.ray_tracing(),
                        g.display.rt_drawn,
                        g.campaign.floor
                    ));
                }
                let expected = g.target_size();
                if (cap.width, cap.height) != expected {
                    return Err(format!(
                        "Expected native {:?}, captured {}x{}",
                        expected, cap.width, cap.height
                    ));
                }
                if frame && motion.is_some() && g.reload.is_some() && shot.is_none() {
                    shot = Some("motion-door".into());
                }
                if frame && let Some(file) = &mut movie {
                    use std::io::Write;
                    file.stdin
                        .as_mut()
                        .ok_or("Missing video input")?
                        .write_all(&cap.rgb)
                        .map_err(|e| e.to_string())?;
                }
                if test.story.enabled
                    && g.phase == Phase::Ally
                    && matches!(
                        g.pop,
                        Some(Pop {
                            kind: PopKind::Fire,
                            remaining: 1150,
                            ..
                        })
                    )
                    && test.shots.insert("torch-contact".into())
                {
                    shot = Some("torch-contact".into());
                }
                if let Some(name) = shot
                    && !args.iter().any(|a| a == "--no-png")
                {
                    let began = std::time::Instant::now();
                    let png = encode_png_rgb(cap.width, cap.height, &cap.rgb)
                        .map_err(|e| e.to_string())?;
                    let own = if name.starts_with("view-") {
                        ""
                    } else {
                        "mines-"
                    };
                    std::fs::write(format!("target/{own}{name}.png"), png)
                        .map_err(|e| e.to_string())?;
                    spent.picture(began);
                    if title_shot && name == "title" {
                        break 'load;
                    }
                }
            } else if shot.is_some() || frame {
                return Err("Missing GPU capture".into());
            }
            if sampled {
                break 'load;
            }
        }
        unreachable!()
    }
    // Before the window and the graphics driver go.
    saver::flush();
    eng.shutdown();
    if verify {
        println!("{spent}");
    }
    if let Some(s) = script {
        if sound_trace {
            recorded_audio.save("mines-mix")?;
        }
        return s.finish();
    }
    if log_probe.is_some_and(|p| !p.complete) {
        return Err("No four-stage action inspected.".into());
    }
    if continuous {
        if audit.phase != 60 || !audit.finished {
            return Err(format!("Campaign ended early at phase {}.", audit.phase));
        }
        if fresh_run {
            focus.finish()?;
            println!(
                "Phase 63 verified. One process from New Game through the credits and the restored finale checkpoint."
            );
        }
    }
    if let Some(m) = &motion {
        m.finish()?;
    }
    if (sound_trace || motion.is_some()) && movie.is_none() {
        recorded_audio.save("mines-mix")?;
    }
    if endurance {
        if held != HOLD_FRAMES {
            return Err("No sustained defense decision was reached".into());
        }
        println!("Verified {held} rendered frames without advancing the incoming attack.");
    }
    if turn_test && !light_turn.finished() {
        return Err("No mine defense was tested with F7".into());
    }
    if sweep_test && sweep_tick.is_none() {
        return Err("No attack was captured".into());
    }
    if let Some(mut encoder) = movie {
        if !encoder.wait().map_err(|e| e.to_string())?.success() {
            return Err("The movie encoder stopped early.".into());
        }
        recorded_audio.mux()?;
    }
    Ok(())
}

#[derive(Default)]
struct Check {
    first_cache: Option<armoury_check::FirstCache>,
    story: opening::JourneyCheck,
    build: Build,
    first_arrow: bool,
    loot_seed: u64,
    saw_bonus: bool,
    lessons: Option<lessons::Lessons>,
    aim: aiming::Audit,
    double_health: bool,
    level: Level,
    book: bool,
    window_test: bool,
    volume_probe: Option<usize>,
    ray_test: bool,
    quality_test: bool,
    routed: bool,
    resumed: Option<u8>,
    route_steps: [u32; 3],
    expanded: bool,
    reaction_click: u8,
    opened_reaction_log: bool,
    incoming_check: Option<Vec<u8>>,
    start_mode: Mode,
    welcome: usize,
    prepared: bool,
    tactics: bool,
    direct_pair: bool,
    compose: u8,
    undisturbed: Option<Vec<u8>>,
    paired: bool,
    hail: bool,
    item_test: Option<(Item, u16, u8)>,
    used_item: bool,
    followups: u32,
    follow_frame: bool,
    saved: Option<(Vec<u8>, bool)>,
    restored: [bool; 3],
    looting: Option<(u8, usize)>,
    /// A find that no sign on the map leads to: walk there in the world.
    direct: Option<usize>,
    tried: std::collections::BTreeSet<(u8, usize)>,
    /// Where the hero stood while looking for a place, what was seen by then,
    /// and how often in a row.
    waiting: (Pos, usize, u32),
    compared: bool,
    targeted: bool,
    sword_check: Option<(usize, Vec<u8>, u8)>,
    pinged: Option<usize>,
    probe: usize,
    post: usize,
    redraw: bool,
    frames: u32,
    retries: u32,
    stalls: u32,
    delay: u32,
    shots: std::collections::BTreeSet<String>,
    last: Option<(u8, Phase, u32, usize, usize)>,
    visited: Vec<u8>,
    steps: u32,
}
impl Check {
    fn scene(&mut self) {
        self.delay = 4;
        self.stalls = 0;
        self.last = None;
    }
    /// Play from the decision actually loaded by Continue or Quick Load in
    /// our disposable profile. Don't simulate earlier floors or change gear.
    fn continue_run(&mut self, g: &Gate) -> Result<(), String> {
        if g.campaign.floor > 2 || g.startup || g.panel != Panel::World {
            return Err("Supply a playable checkpoint before the crypt.".into());
        }
        self.resumed = Some(g.campaign.floor);
        if let Some(oath) = g.campaign.journey.oath {
            self.story.enabled = true;
            self.story.checked_mines = true;
            self.story.alternate = !oath;
        }
        self.welcome = WELCOME;
        self.double_health = g.campaign.double_health;
        self.level = g.campaign.level;
        self.book = !g.campaign.exploding;
        self.loot_seed = g.campaign.loot_seed;
        self.scene();
        println!(
            "Playing from {} after {} rounds, with {} enemies already defeated.",
            g.campaign.title(),
            g.campaign.rounds,
            g.campaign.total()
        );
        Ok(())
    }
    fn complete(&self, g: &Gate) -> Result<bool, String> {
        if g.waiting_for_results() || waiting_for_paint(g) {
            return Ok(false);
        }
        if self.story.torch_complete {
            return Ok(true);
        }
        if self.welcome >= 16
            && (g.campaign.double_health != self.double_health
                || g.campaign.level != self.level
                || g.checkpoint.level != self.level
                || g.campaign.exploding == self.book
                || g.checkpoint.double_health != self.double_health
                || g.checkpoint.exploding == self.book
                || g.units.iter().any(|u| {
                    u.f.mods.exploding == self.book
                        || u.f.health()
                            != (if g.campaign.city() && u.kind == Kind::Szlachta {
                                3
                            } else {
                                u.kind.health()
                            }) * (1 + u8::from(self.double_health))
                }))
        {
            return Err(format!(
                "Expedition rules changed at frame {} in {}.",
                self.frames,
                g.campaign.title()
            ));
        }
        if self.expanded
            && self.welcome >= WELCOME
            && self.probe >= PROBES
            && (g.settings.rows != 4 || g.settings.scale != 2)
        {
            return Err(format!(
                "Expanded action bar changed in {}",
                g.campaign.title()
            ));
        }
        if self.frames > 55000 || self.retries > 30 || self.stalls > 240 || g.round > 70 {
            return Err(format!(
                "Test stalled at {:?}, near {:?}, {} {:?} / {} / {:?} / {} / {} / {:?}, {:?}, menu {:?}, armed {:?}, acted {}, shots {:?}",
                g.hero().at,
                match g.shown_panel() {
                    Panel::Loot(i) => Some(i),
                    _ => g.nearby(),
                }
                .and_then(|i| g.sites.get(i))
                .map(|s| (s.key, s.kind, s.used, s.container, s.loot.clone())),
                g.campaign.title(),
                g.phase,
                g.note,
                g.target
                    .map(|i| (g.units[i].key, g.units[i].at, g.range(i))),
                g.campaign.total(),
                g.round,
                self.visited,
                g.shown_panel(),
                g.menu_words(),
                g.armed,
                g.hero().acted,
                self.shots
            ));
        }
        if self.routed && g.shown_panel() == Panel::Victory && self.shots.contains("victory") {
            let saved = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
            if self.story.enabled
                && (!self.story.checked_mines
                    || saved.journey.oath != Some(!self.story.alternate)
                    || !saved.journey.faced_ahzra
                    || !saved.journey.farewell
                    || saved.journey.xp() != 9)
            {
                return Err("Lost the opening or the last conversation".into());
            }
            let first = usize::from(self.resumed.unwrap_or(1) - 1);
            if self.visited != [1, 2, 3][first..]
                || self.route_steps[first..].contains(&0)
                || !g.campaign.lever
                || !g.campaign.done()
                || !self.compared
                || !g.campaign.bag.worn(Item::Blessed)
                || !saved.done()
                || saved.xp() != g.campaign.xp()
            {
                return Err(format!(
                    "Objective route incomplete. {:?}, {:?}",
                    self.visited, self.route_steps
                ));
            }
            println!(
                "XP at victory: {} earned, {} available.",
                saved.xp(),
                saved.available_xp()
            );
            println!(
                "Verified {} to boss via the tracker, map and Ctrl+J. {:?} route requests, {} enemies, {} rounds, {} retries. Confirmed the wheel, crypt chest, blessed sword and final autosave.",
                if self.resumed.is_some() {
                    "saved game"
                } else {
                    "new game"
                },
                self.route_steps,
                g.campaign.total(),
                g.campaign.rounds,
                self.retries
            );
            return Ok(true);
        }
        if self.post == 7 && g.campaign.floor == 3 && g.walk.is_none() {
            if self.reaction_click != 3 {
                return Err("Missed the direct reaction strip.".into());
            }
            println!(
                "Answered a reaction with the defense controls, hotbar and recent log visible."
            );
            if self.expanded {
                println!(
                    "Verified the four-row extra-large bar through all three floors, reloads and the final fight."
                );
            }
            if self.tactics && !(self.paired && self.hail && self.followups > 0) {
                return Err("Extra action sequence was not exercised.".into());
            }
            if self.tactics {
                if self.direct_pair && !self.shots.contains("one-click-pair") {
                    return Err("Missing direct parry and strike response.".into());
                }
                if self.incoming_check.is_some() || !self.shots.contains("incoming-roll") {
                    return Err("Missing incoming attack hover check.".into());
                }
                if !self.shots.contains("sword-clicked") {
                    return Err("Missing sword, cancel and enemy mouse test.".into());
                }
                if !self.used_item || !self.shots.contains("power-ready") {
                    return Err("Missing middle power or right-hand item check".into());
                }
                println!(
                    "Spent Willpower from the middle bar and used an elixir from the right, checking health and quantity."
                );
                if !self.restored.iter().all(|s| *s) || self.saved.is_some() {
                    return Err(format!(
                        "Missing combat quicksave coverage {:?}",
                        self.restored
                    ));
                }
                println!(
                    "Restored reactions, queued follow-ups and a mid-floor turn with defeated actors."
                );
                println!(
                    "Verified {} follow-up actions through the hotbar.",
                    self.followups
                );
            }
            if let Some(audit) = &self.lessons {
                audit.complete(g)?;
            }
            if self.first_cache.as_ref().is_some_and(|c| !c.fought) {
                return Err("The starter pair was never tested in a live encounter".into());
            }
            self.verify_finds(g)?;
            println!(
                "Full-clear XP: {} earned, {} available.",
                g.campaign.xp(),
                g.campaign.available_xp()
            );
            let kept = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
            let c = &g.campaign;
            for (ok, what) in [
                (c.total() == 59, "All 59 enemies"),
                (c.xp() == 244 + c.journey.xp(), "Experience of a full clear"),
                (
                    c.floors.each_ref().map(|f| f.opened.len()) == [18, 28, 6],
                    "All 52 loot sites",
                ),
                (c.bag.worn(Item::Blessed), "Blessed sword in hand"),
                (self.targeted, "Targeting"),
                (self.compared, "Equipment clicks"),
                (c.lever && c.done(), "Waterwheel and Ahzra"),
                (c.bag.valid(), "Valid inventory"),
                (c.shortcuts == [true, true], "Both shortcuts"),
                (c.journey.saint_jude, "Amulet of Saint Jude"),
                (g.units.len() == 1, "Empty floor"),
                (
                    !g.sites.iter().any(|s| c.level().opened.contains(&s.key)),
                    "Opened sites stay gone",
                ),
                (kept == g.snapshot(), "Cross-floor autosave"),
            ] {
                if !ok {
                    return Err(format!("Incomplete campaign. Failed at: {what}. {c:?}"));
                }
            }
            println!(
                "Verified targeting, equipment clicks, 52 loot sites, partial stacks, quicksave, quickload, cross-floor autosave and both shortcuts."
            );
            println!(
                "Verified all 59 enemies in {} encounters, {} rounds, {} retries, {} frames, {} rendered checks.",
                g.campaign.floors.iter().map(|f| f.fights).sum::<u32>(),
                g.campaign.rounds,
                self.retries,
                self.frames,
                self.shots
                    .iter()
                    .filter(|s| !s.starts_with("studied-"))
                    .count()
            );
            return Ok(true);
        }
        Ok(false)
    }
    fn record(&self, g: &Gate) -> bool {
        self.post == 0
            && self.probe >= PROBES
            && (g.campaign.total() < 2
                || (g.campaign.floor == 2 && g.campaign.level().defeated.len() < 2)
                || g.campaign.floor == 3
                    && (g.phase != Phase::Explore || g.shown_panel() != Panel::World))
    }
    fn step(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        input: &mut Input,
        t: u32,
        movie: bool,
    ) -> Result<Option<String>, String> {
        self.frames += 1;
        self.redraw = false;
        if g.waiting_for_results() || waiting_for_paint(g) {
            self.redraw = true;
            return Ok(None);
        }
        if let Some(name) = trophy_shown(g)
            && self.shots.insert(name.clone())
        {
            return Ok(Some(name));
        }
        if keep_trophy(g, input, t)? {
            self.redraw = true;
            return Ok(None);
        }
        if self.story.enabled && self.welcome >= 16 && (!self.story.checked_mines || g.cinematic())
        {
            self.welcome = WELCOME;
            return self.story_input(g, input, t);
        }
        if self.sword_check.is_some() {
            return self.check_sword(g, input, t, movie);
        }
        if let Panel::Targeting(i, k, origin) = g.shown_panel()
            && origin != targeting::Origin::Planner
            && self.probe != 76
        {
            self.redraw = true;
            let mode = k.aimed().ok_or("Missing aimed attack")?.0;
            let scene = format!("aim-{mode:?}");
            if g.units[i].kind == Kind::Captain
                && k.protected(g.profile(i))
                && self.shots.insert("captain-armour".into())
            {
                park(g, input, (40, 31), t);
                return Ok(Some("captain-armour".into()));
            }
            if self.shots.insert(scene.clone()) {
                park(g, input, (40, 31), t);
                return Ok(Some(scene));
            }
            if self.probe == PROBES && mode == Delivery::Melee {
                self.steps += u32::from(!self.targeted);
                self.targeted = true;
            }
            if self.build == Build::Bow
                && self.probe >= PROBES
                && mode == Delivery::Bow
                && g.campaign.bag.worn(Item::Star)
                && g.rules.extra.is_none()
            {
                if k == Attack::Shot
                    && g.possible(Attack::called(Delivery::Bow, Location::Head, false), i)
                {
                    press(input, Dik::KEY2, t);
                    return Ok(None);
                }
                if k.hits_helmet() && self.shots.insert("bow-head".into()) {
                    park(g, input, (40, 31), t);
                    return Ok(Some("bow-head".into()));
                }
            }
            if !g.possible(k, i) {
                return Err(format!("Invalid attack {k:?} in picker."));
            }
            keypress(g, input, Bind::Proceed, t);
            return Ok(None);
        }
        if self.welcome < WELCOME {
            if g.new_screen() {
                return self.current_welcome(g, input, t);
            }
            return self.welcome_step(g, input, t);
        }
        if self.probe < PROBES {
            return self.preflight(g, input, t);
        }
        if let Some(audit) = &mut self.lessons
            && audit.ready(g)
        {
            self.redraw = true;
            return audit.probe(g, input, t);
        }
        if let Some((i, amount, wounds)) = self.item_test.take() {
            if g.campaign.bag.count(i) + 1 != amount
                || g.hero().f.wounds != wounds.saturating_sub(g.hero().f.boxes(i.healing()))
            {
                return Err("Elixir did not heal or consume exactly one item".into());
            }
            self.used_item = true;
        }
        if self.reaction_click == 2 {
            if g.phase == Phase::React || !g.hero().acted {
                return Err("Parry from the reaction strip did not take effect".into());
            }
            if self.opened_reaction_log {
                click_action(g, input, Action::ToggleLog, t)?;
            }
            self.reaction_click = 3;
            self.redraw = true;
            return Ok(None);
        }
        if self.post > 0
            || (g.shown_panel() == Panel::Victory
                && self.shots.contains("victory")
                && self.delay == 0)
        {
            self.return_trip(g, h, input, t)?;
            return Ok(None);
        }
        let f = g.campaign.floor;
        if self.visited.last() != Some(&f) {
            self.visited.push(f);
        }
        let total = g.campaign.total();
        let state = (f, g.phase, g.round, g.current(), total);
        if self.last != Some(state) {
            self.stalls = 0;
            if movie && self.record(g) {
                self.delay = if g.shown_panel() == Panel::Victory {
                    46
                } else {
                    14
                };
            }
            self.last = Some(state);
        }
        if g.walk.is_none() {
            self.stalls += 1;
        }
        let shot = match (g.shown_panel(), g.phase) {
            (Panel::Context(..), _) => "context".into(),
            (Panel::Maneuvers(page), _) => format!("maneuvers-{page}"),
            (Panel::World, Phase::Player) if g.rules.extra.is_some() => "followup".into(),
            (Panel::Examine(i), _) => format!("inspect-{}", g.units[i].key),
            (Panel::World, Phase::Player | Phase::React) if g.order.len() >= 4 => "pack".into(),
            (Panel::Inventory, _) if g.campaign.bag.worn(Item::Blessed) => "blessed".into(),
            (Panel::Inventory, _) if self.retries > 0 && g.hud.filter == 1 => "retry-pack".into(),
            (Panel::Loot(_), _) if f == 3 && !g.campaign.level().taken.is_empty() => {
                "partial".into()
            }
            (Panel::World, Phase::Player) if g.armed.is_some() => "aim".into(),
            (Panel::Loot(_), _) => format!("loot-{f}"),
            (Panel::Victory, _) => "victory".into(),
            (Panel::Inventory, _) => format!("inventory-{f}"),
            (Panel::Map, _) => format!("map-{f}"),
            (Panel::Journal, _) => "journal".into(),
            (Panel::Log, _) => "log".into(),
            (Panel::World, Phase::Explore) if t == 2 => format!("entry-{f}"),
            (Panel::World, Phase::Explore)
                if g.walk
                    .as_ref()
                    .is_some_and(|w| w.who == HERO && w.left > METRE * 3.) =>
            {
                format!("walk-{f}")
            }
            (_, Phase::Player) if g.ready() && !g.hero().acted => format!("fight-{f}"),
            (_, Phase::React) => format!("reaction-{f}"),
            (_, Phase::Defeat) => "defeat".into(),
            (_, Phase::Resolve) if g.pop.is_some() => format!("impact-{f}"),
            _ => String::new(),
        };
        let shot = (!shot.is_empty() && self.shots.insert(shot.clone())).then_some(shot);
        if shot.is_some() {
            return Ok(shot);
        }
        if self.delay > 0 {
            self.delay -= 1;
            return Ok(shot);
        }
        if g.walk.is_some() || g.timer > 0 {
            return Ok(shot);
        }
        if let Some(cache) = &mut self.first_cache {
            if cache.acting(g) {
                self.redraw = true;
                return cache.step(g, input, t);
            }
            cache.witness(g)?;
        }
        // This player never holds the Beast back.
        if g.beast_rides() {
            if g.beast_asks() {
                self.redraw = true;
                if self.shots.insert("frenzy".into()) {
                    return Ok(Some("frenzy".into()));
                }
                keypress(g, input, Bind::End, t);
            }
            return Ok(None);
        }
        self.gear_log(g);
        if let Some(label) = self.show_find(g, input, t)? {
            return Ok(Some(label));
        }
        if self.tactics
            && g.shown_panel() == Panel::World
            && matches!(g.phase, Phase::Player | Phase::React)
        {
            if let Some((expected, loading)) = self.saved.take() {
                if loading {
                    if g.history.first().map(String::as_str) != Some("Saved turn restored.")
                        || g.turn_snapshot()? != expected
                    {
                        return Err(format!(
                            "Restored turn differs. {:?}, {:?}. {}",
                            g.phase,
                            g.history.first(),
                            differs::turns(&expected, &g.turn_snapshot()?)
                        ));
                    }
                } else {
                    g.settle_saves();
                    if g.note != "Quicksave written." {
                        return Err(format!("Combat save failed. {}", g.note));
                    }
                    self.saved = Some((expected, true));
                    keypress(g, input, Bind::QuickLoad, t);
                    return Ok(None);
                }
            }
            let case = if g.rules.extra.is_some() {
                Some(1)
            } else if g.phase == Phase::React && !self.restored[0] {
                Some(0)
            } else if g.units.iter().any(|u| !u.alive()) {
                Some(2)
            } else {
                None
            };
            if let Some(i) = case
                && !self.restored[i]
            {
                self.saved = Some((to_be_saved(g)?, false));
                self.restored[i] = true;
                keypress(g, input, Bind::QuickSave, t);
                return Ok(None);
            }
        }
        if self.tactics && g.shown_panel() == Panel::World && g.phase == Phase::React {
            if self.shots.insert("incoming-roll".into()) {
                let ([x, y, w, h], view) = (g.incoming_area(), g.layout());
                let (x, y) = (x + w / 2 + view.dx / 2, y + h / 2 + view.dy);
                let (x, y) = view.virtual_point((x, y));
                self.incoming_check = Some(g.turn_snapshot()?);
                input.inject(
                    Injection::MouseMove {
                        x: x.round() as i32,
                        y: y.round() as i32,
                    },
                    t,
                );
                self.redraw = true;
                return Ok(Some("incoming-roll".into()));
            }
            if let Some(snapshot) = self.incoming_check.take() {
                let k = g.maneuver();
                let attacker = g.offense(g.current(), k, HERO);
                let forecast = format!(
                    "{} dice   /   {}+ to hit",
                    attacker.attack_pool(k),
                    k.difficulty(attacker, g.profile(HERO))
                );
                if snapshot != g.turn_snapshot()?
                    || g.marked_foe() != Some(g.current())
                    || !g.hud.last_tip.as_ref().is_some_and(|(_, tip)| {
                        tip.title == g.response_title() && tip.lines.contains(&forecast)
                    })
                {
                    return Err(
                        "Incoming preview changed the turn or showed the wrong roll.".into(),
                    );
                }
                println!(
                    "Checked the incoming roll before answering. {}",
                    g.response_title()
                );
                park(g, input, (40, 30), t);
                self.redraw = true;
                return Ok(None);
            }
        }
        if let Panel::Context(i, ..) = g.shown_panel() {
            click_action(g, input, Action::Open(Panel::Examine(i)), t)?;
            self.shots.insert(format!("studied-{:?}", g.units[i].kind));
            self.redraw = true;
            self.delay = if movie { 24 } else { 0 };
            return Ok(None);
        }
        if g.phase == Phase::Player
            && !g.hero().acted
            && g.shown_panel() == Panel::World
            && g.armed.is_none()
            && let Some(i) = g.target
            && !self.shots.contains("context")
        {
            if !self.redraw && !self.shots.contains("context-aim") {
                self.shots.insert("context-aim".into());
                return Ok(Some("context-aim".into()));
            }
            let (x, y) = position(g, Action::Target(i))?;
            input.inject(Injection::MouseMove { x, y }, t);
            for down in [true, false] {
                input.inject(
                    Injection::MouseButton {
                        button: MouseButton::Right,
                        down,
                    },
                    t,
                );
            }
            self.redraw = true;
            self.delay = if movie { 28 } else { 0 };
            return Ok(None);
        }
        if let Panel::Examine(_) = g.shown_panel() {
            press(input, Dik::ESCAPE, t);
            self.redraw = true;
            return Ok(None);
        }
        if g.shown_panel() == Panel::World
            && matches!(g.phase, Phase::Player | Phase::React)
            && let Some(i) = g.target
            && !self.shots.contains(&format!("inspect-{}", g.units[i].key))
            && !self
                .shots
                .contains(&format!("studied-{:?}", g.units[i].kind))
        {
            self.shots.insert(format!("studied-{:?}", g.units[i].kind));
            keypress(g, input, Bind::Examine, t);
            self.redraw = true;
            self.delay = if movie { 32 } else { 0 };
            return Ok(None);
        }
        if self.tactics && matches!(g.phase, Phase::React | Phase::Player) {
            // The individual rat may now lose initiative. Use the same Delay
            // control as a player to keep Christof's action for the response.
            if self.direct_pair
                && !self.paired
                && g.phase == Phase::Player
                && g.shown_panel() == Panel::World
                && g.usable(Action::Delay)
            {
                keypress(g, input, Bind::Delay, t);
                return Ok(None);
            }
            if !self.paired
                && (!self.direct_pair || g.phase == Phase::React)
                && (self.compose > 0
                    || g.shown_panel() == Panel::World
                        && !g.hero().acted
                        && g.can_plan(Plan::Pair(Defense::Parry(0), Attack::Strike)))
            {
                if self.direct_pair {
                    if g.phase != Phase::React
                        || g.shown_panel() != Panel::World
                        || self.compose != 0
                    {
                        return Err(
                            "Expected the two-rat response before opening any moves.".into()
                        );
                    }
                    let pair = Action::Plan(Plan::Pair(Defense::Parry(0), Attack::Strike));
                    self.redraw = true;
                    if self.shots.insert("one-click-pair".into()) {
                        let (x, y) = position(g, pair)?;
                        self.undisturbed = Some(g.turn_snapshot()?);
                        input.inject(Injection::MouseMove { x, y }, t);
                        return Ok(Some("one-click-pair".into()));
                    }
                    if self.undisturbed.take() != Some(g.turn_snapshot()?)
                        || !g.hud.last_tip.as_ref().is_some_and(|(a, _)| *a == pair)
                    {
                        return Err(
                            "Hovering the pair changed the turn or missed the button.".into()
                        );
                    }
                    click_action(g, input, pair, t)?;
                    self.paired = true;
                    println!("Clicked Parry + strike directly on the response bar.");
                    return Ok(None);
                }
                return self.check_plan(g, input, t, movie);
            }
            if g.shown_panel() == Panel::Maneuvers(0) {
                click_action(g, input, Action::Open(Panel::Maneuvers(2)), t)?;
                self.redraw = true;
                return Ok(None);
            }
            if let Panel::Maneuvers(i) = g.shown_panel() {
                let p = if i == 1 {
                    Plan::Pair(Defense::Parry(0), Attack::Strike)
                } else {
                    Plan::Hail(2)
                };
                click_action(g, input, Action::Plan(p), t)?;
                if i == 1 {
                    self.paired = true;
                } else {
                    self.hail = true;
                }
                self.redraw = true;
                return Ok(None);
            }
            if g.shown_panel() == Panel::World && !g.hero().acted {
                if g.rules.extra.is_some() {
                    // Headless verification skips drawing between captures.
                    // A fresh scene after Quick Load has no hit regions until
                    // the first frame, even on a second or later follow-up.
                    if !self.follow_frame {
                        self.follow_frame = true;
                        self.redraw = true;
                        park(g, input, (60, 70), t);
                        let label = if self.followups == 0 {
                            "late-attack"
                        } else {
                            "late-shot"
                        };
                        return Ok(self.shots.insert(label.into()).then(|| label.into()));
                    }
                    self.follow_frame = false;
                    if g.hud.places.is_empty()
                        || !g.hud.regions().any(|(_, a)| matches!(a, Action::Tab(_)))
                    {
                        return Err(format!(
                            "Missing follow-up bar after redraw. {} cells, {} controls.",
                            g.hud.places.len(),
                            g.hud.zones.len()
                        ));
                    }
                    self.followups += 1;
                    if g.target
                        .is_some_and(|i| g.range(i) > g.reach(0) && !g.primary().ranged())
                    {
                        press(input, Dik::SPACE, t);
                    } else {
                        click_action(g, input, Action::QuickAttack, t)?;
                    }
                    self.redraw = true;
                    return Ok(None);
                }
                if !self.hail
                    && self.paired
                    && g.can_plan(Plan::Hail(2))
                    && g.order.len() >= 3
                    && !g.rules.spent
                    && g.campaign.willpower > 0
                {
                    if self.shots.insert("power-ready".into()) {
                        return Ok(Some("power-ready".into()));
                    }
                    click_action(g, input, Action::Plan(Plan::Will), t)?;
                    self.redraw = true;
                    return Ok(None);
                }
                if !self.hail && self.paired && g.can_plan(Plan::Hail(2)) && g.rules.willpower {
                    keypress(g, input, Bind::Skills, t);
                    self.redraw = true;
                    return Ok(None);
                }
            }
        }
        if g.phase == Phase::Defeat
            && g.shown_panel() == Panel::World
            && (self.retries == 0 || g.new_screen())
        {
            let again = if self.retries == 0 {
                Action::Prepare
            } else {
                Action::Restart
            };
            self.retries += 1;
            click_action(g, input, again, t)?;
            self.redraw = true;
            return Ok(None);
        }
        if self.prepared && f < 3 && g.phase == Phase::Explore {
            let b = &g.campaign.bag;
            let upgrade = self.build.upgrade(b);
            match g.shown_panel() {
                Panel::World if upgrade.is_some() => {
                    press(input, Dik::I, t);
                    self.redraw = true;
                    return Ok(None);
                }
                Panel::Inventory if upgrade.is_some() => {
                    click_gear(g, input, upgrade.unwrap(), t)?;
                    self.redraw = true;
                    if movie {
                        self.delay = 25;
                    }
                    return Ok(None);
                }
                _ => {}
            }
        }
        // The crypt chest is a side route. Loot the weapon separately to test
        // partial saves, then take the remaining stacks and equip it.
        if f == 3 && g.phase == Phase::Explore && !g.campaign.done() {
            match g.shown_panel() {
                Panel::Map if !g.campaign.level().opened.contains(&35) => {
                    let i = g
                        .sites
                        .iter()
                        .position(|s| s.key == 35)
                        .ok_or("Missing crypt chest")?;
                    if self.routed {
                        if !g
                            .objective_target()
                            .is_some_and(|(a, ..)| a == Action::Site(i))
                        {
                            return Err("Tracker missed the crypt chest".into());
                        }
                        self.route_steps[2] += 1;
                        click_action(g, input, Action::Route, t)?;
                    } else {
                        click_action(g, input, Action::Site(i), t)?;
                    }
                    return Ok(None);
                }
                Panel::Loot(i) if g.sites[i].key == 35 => {
                    if g.campaign.bag.count(Item::Blessed) == 0 {
                        click_action(g, input, Action::Take(Some(Item::Blessed)), t)?;
                    } else {
                        let c = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
                        if c.level().taken != [(35, Item::Blessed)]
                            || c.level().opened.contains(&35)
                        {
                            return Err("Lost partially looted chest".into());
                        }
                        self.compared = true;
                        click_action(g, input, Action::Take(None), t)?;
                    }
                    self.redraw = true;
                    self.delay = if movie { 25 } else { 0 };
                    return Ok(None);
                }
                Panel::Inventory
                    if g.campaign.bag.count(Item::Blessed) > 0
                        && !g.campaign.bag.worn(Item::Blessed) =>
                {
                    click_gear(g, input, Item::Blessed, t)?;
                    self.redraw = true;
                    self.delay = if movie { 35 } else { 0 };
                    return Ok(None);
                }
                Panel::World
                    if g.campaign.level().opened.contains(&35)
                        && !g.campaign.bag.worn(Item::Blessed) =>
                {
                    press(input, Dik::I, t);
                    self.redraw = true;
                    return Ok(None);
                }
                _ => {}
            }
        }
        if !self.targeted
            && !self.first_arrow
            && g.phase == Phase::Player
            && !g.hero().acted
            && g.shown_panel() == Panel::World
            && g.usable(Action::Select(Attack::Strike))
            && g.target.is_some_and(|i| g.range(i) < g.reach(0))
        {
            if self.shots.insert("targeting".into()) {
                return Ok(Some("targeting".into()));
            }
            if self.tactics && g.armed.is_none() && g.rules.extra.is_none() {
                self.sword_check = Some((g.target.unwrap(), g.turn_snapshot()?, 0));
            }
            let action = if g.armed.is_some() {
                Action::Target(g.target.unwrap())
            } else {
                Action::Select(Attack::Strike)
            };
            if matches!(action, Action::Target(_)) {
                self.targeted = true;
            }
            click_action(g, input, action, t)?;
            self.redraw = true;
            self.delay = if movie { 23 } else { 0 };
            self.steps += u32::from(self.targeted);
            return Ok(None);
        }
        if self.routed
            && g.phase == Phase::Explore
            && !g.campaign.done()
            && (g.shown_panel() == Panel::Map
                || g.shown_panel() == Panel::World
                    && self.shots.contains(&format!("map-{f}"))
                    && !(g.campaign.infected && g.campaign.bag.count(Item::Remedy) > 0)
                    && !(g.hero().f.wounds >= 1 && g.best_heal().is_some()))
        {
            let k = f as usize - 1;
            if g.objective_target().is_none() {
                return Err(format!("No objective. {}", g.campaign.objective()));
            }
            if g.shown_panel() == Panel::Map || self.route_steps[k] == 1 {
                let ready = format!("route-{f}");
                if g.shown_panel() == Panel::World && self.shots.insert(ready.clone()) {
                    park(g, input, (6, 65), t);
                    return Ok(Some(ready));
                }
                click_action(g, input, Action::Route, t)?;
            } else {
                keypress(g, input, Bind::Route, t);
            }
            self.route_steps[k] += 1;
            return Ok(None);
        }
        let key = match g.shown_panel() {
            Panel::Loot(i) if g.sites[i].used => Some(Dik::ESCAPE),
            Panel::Loot(_) => Some(Dik::SPACE),
            Panel::Victory => None,
            Panel::Inventory | Panel::Map | Panel::Journal | Panel::Log => Some(Dik::ESCAPE),
            Panel::World => match g.phase {
                Phase::Explore if !self.shots.contains(&format!("inventory-{f}")) => Some(Dik::I),
                Phase::Explore if !self.shots.contains(&format!("map-{f}")) => Some(Dik::M),
                Phase::Explore if !self.shots.contains("journal") => Some(Dik::J),
                Phase::Explore if total > 0 && !self.shots.contains("log") => Some(Dik::L),
                Phase::Explore if g.campaign.infected && g.campaign.bag.count(Item::Remedy) > 0 => {
                    Some(Dik::Z)
                }
                Phase::Explore if g.hero().f.wounds >= 1 && g.best_heal().is_some() => Some(Dik::Q),
                Phase::Explore if self.prepared && f < 3 && g.supply_route(true).is_some() => {
                    Some(Dik::O)
                }
                Phase::Explore
                    if g.nearby().is_some_and(|i| {
                        matches!(g.sites[i].kind, SiteKind::Loot | SiteKind::Lever)
                    }) =>
                {
                    Some(Dik::F)
                }
                Phase::Explore => Some(Dik::W),
                Phase::Player if g.hero().acted => Some(Dik::SPACE),
                Phase::Player if self.first_arrow && g.usable(Action::Attack(Attack::Shot)) => {
                    Some(Dik::B)
                }
                Phase::Player if g.rules.grip.is_some_and(|grip| grip.clinch) => Some(Dik::RETURN),
                Phase::Player
                    if g.can_guard(Defense::Parry(0), 0)
                        && g.hero().f.wounds < 4
                        && g.order
                            .iter()
                            .skip(g.turn + 1)
                            .filter(|&&i| {
                                i != HERO
                                    && g.units[i].alive()
                                    && g.offense(i, Attack::Strike, HERO)
                                        .attack_pool(Attack::Strike)
                                        > 0
                            })
                            .count()
                            > 1 =>
                {
                    Some(Dik::P)
                }
                Phase::Player if g.hero().f.wounds >= 4 && g.best_heal().is_some() => Some(Dik::Q),
                Phase::Player
                    if g.campaign.infected
                        && g.campaign.bag.count(Item::Remedy) > 0
                        && g.can_plan(Plan::Antidote)
                        && !g.usable(Action::Select(Attack::Strike)) =>
                {
                    Some(Dik::Z)
                }
                Phase::Player
                    if g.can_plan(Plan::Pain) && !g.usable(Action::Select(Attack::Strike)) =>
                {
                    keypress(g, input, Bind::Pain, t);
                    return Ok(None);
                }
                Phase::Player if g.target.is_some_and(|i| g.range(i) > g.reach(0) + 0.01) => {
                    Some(if g.remaining > 1. { Dik::W } else { Dik::SPACE })
                }
                Phase::Player if f == 3 && g.campaign.bag.count(Item::Holy) > 0 => Some(Dik::V),
                Phase::Player
                    if self.build == Build::Bow
                        && g.campaign.bag.worn(Item::Star)
                        && g.usable(Action::Attack(Attack::Shot))
                        && !self.steps.is_multiple_of(3) =>
                {
                    Some(Dik::B)
                }
                Phase::Player if !g.usable(Action::Select(Attack::Strike)) => Some(Dik::SPACE),
                Phase::Player => Some(if self.steps.is_multiple_of(3) {
                    Dik::G
                } else {
                    Dik::A
                }),
                Phase::React => Some(
                    if g.hero().f.defense_pool(Defense::Parry(0)) > 0
                        && (g.hero().f.wounds < 4 || g.best_heal().is_none())
                    {
                        Dik::P
                    } else {
                        Dik::SPACE
                    },
                ),
                Phase::Defeat => {
                    self.retries += 1;
                    Some(Dik::R)
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(dik) = key {
            if self.tactics
                && !self.used_item
                && dik == Dik::Q
                && let Some(i) = g.best_heal()
            {
                if self.shots.insert("items-ready".into()) {
                    return Ok(Some("items-ready".into()));
                }
                click_action(g, input, Action::Item(i), t)?;
                self.item_test = Some((i, g.campaign.bag.count(i), g.hero().f.wounds));
                self.steps += 1;
                self.redraw = true;
                return Ok(None);
            }
            if g.phase == Phase::React
                && dik == Dik::P
                && g.can_guard(Defense::Parry(0), 0)
                && self.reaction_click < 2
            {
                if self.shots.insert("reaction-ready".into()) {
                    return Ok(Some("reaction-ready".into()));
                }
                if self.reaction_click == 0 {
                    self.reaction_click = 1;
                    // Resumed profiles can already have the combat log open.
                    self.opened_reaction_log = if g.new_screen() {
                        script::place(g, "Button(Other(4001))").is_err()
                    } else {
                        !g.settings.log
                    };
                    if self.opened_reaction_log {
                        click_action(g, input, Action::ToggleLog, t)?;
                    }
                    self.redraw = true;
                    return Ok(None);
                }
                if self.shots.insert("react-log".into()) {
                    park(g, input, (6, 65), t);
                    return Ok(Some("react-log".into()));
                }
                let parry = Action::Defend(Defense::Parry(0));
                if g.new_screen() {
                    script::place(g, "Button(Other(4001))")?;
                    if g.marked_foe() != Some(g.current()) {
                        return Err("The reaction is aimed at the wrong attacker".into());
                    }
                    let tile = bar::Tile::Skill(Plan::Guard(Defense::Parry(0)));
                    let bar = on_bar(g, tile)?;
                    script::place(g, &bar)?;
                    // This is the live response in the strip above the bar.
                    click_action(g, input, parry, t)?;
                    self.steps += 1;
                    self.reaction_click = 2;
                    self.redraw = true;
                    return Ok(None);
                }
                let ([x, y, w, h], _) = g
                    .hud
                    .regions()
                    .find(|(_, a)| *a == parry)
                    .ok_or("Missing reaction strip")?;
                let point = (x + w / 2, y + h / 2);
                let tray = g.settings.bar_top() + g.layout().dy;
                let controls = g.hud.regions().filter(|(_, a)| *a == parry).count();
                if y < tray
                    || controls < 2
                    || g.hud.places.is_empty()
                    || !g.hud.cells().any(|(r, cell, _)| {
                        cell.tile == bar::Tile::Skill(Plan::Guard(Defense::Parry(0)))
                            && r[0] == x
                            && r[1] == y
                    })
                    || !g
                        .hud
                        .regions()
                        .any(|(r, a)| a == parry && r[1] + r[3] < tray)
                    || zone(g, Action::ToggleTurns).is_some()
                {
                    return Err(
                        "Missing original tray slot, separate response or combat clock lock."
                            .into(),
                    );
                }
                if g.marked_foe() != Some(g.current())
                    || g.hud
                        .regions()
                        .any(|(_, a)| matches!(a, Action::Select(_)) && g.usable(a))
                {
                    return Err("Defense focus or hotbar belongs to the wrong turn.".into());
                }
                if !g.settings.log {
                    return Err("The combat log is closed during the defense check".into());
                }
                if g.hud.hit(point) != Some(parry) {
                    return Err("Parry is obscured".into());
                }
                let (x, y) = g.layout().virtual_point(point);
                click(input, x.round() as i32, y.round() as i32, t);
                self.steps += 1;
                self.reaction_click = 2;
                self.redraw = true;
                return Ok(None);
            }
            if g.phase != Phase::Resolve {
                park(g, input, (463, 127), t);
            }
            self.steps += 1;
            control_key(g, input, dik, t);
            self.delay = if movie && self.record(g) { 18 } else { 1 };
        }
        Ok(shot)
    }
}

fn control_key(g: &Gate, input: &mut Input, dik: Dik, t: u32) {
    if dik == Dik::SPACE && !g.end_key_ready() {
        return;
    }
    let bind = match dik {
        Dik::L => Some(Bind::History),
        Dik::Z => Some(Bind::Antidote),
        Dik::Q => Some(Bind::Slot11),
        Dik::O => Some(Bind::Supplies),
        Dik::F => Some(Bind::Slot12),
        Dik::W => Some(Bind::Slot9),
        Dik::P => Some(Bind::Slot7),
        Dik::V => Some(Bind::Slot5),
        Dik::B => Some(Bind::Slot4),
        Dik::G => Some(Bind::Slot3),
        Dik::A => Some(Bind::Slot1),
        Dik::R => Some(Bind::Retry),
        _ => None,
    };
    if let Some(b) = bind {
        keypress(g, input, b, t)
    } else {
        press(input, dik, t);
    }
}
fn keypress(g: &Gate, input: &mut Input, b: Bind, t: u32) {
    if b == Bind::End && !g.end_key_ready() {
        return;
    }
    // Number keys choose places on the player's current bar. Resolve the
    // manoeuvre requested by older route scripts on every turn, even after
    // a change of leader or a load.
    let b = if g.keys.places_live() && b.slot().is_some() {
        match b {
            Bind::Slot9 => Bind::Scout,
            Bind::Slot10 => Bind::Next,
            Bind::Slot11 => Bind::Heal,
            Bind::Slot12 => Bind::Interact,
            _ => {
                let plan = match b {
                    Bind::Slot1 => Plan::Single(Attack::Strike),
                    Bind::Slot2 => Plan::Single(Attack::Head),
                    Bind::Slot3 => Plan::Single(Attack::Great),
                    Bind::Slot4 => Plan::Single(Attack::Shot),
                    Bind::Slot5 => Plan::Single(Attack::Water),
                    Bind::Slot6 => Plan::Single(Attack::Stake),
                    Bind::Slot7 => Plan::Guard(Defense::Parry(0)),
                    _ => Plan::Guard(Defense::Dodge(0)),
                };
                let tile = bar::Tile::Skill(plan);
                if let Some(place) = g.bar_picture().iter().position(|&a| a == tile) {
                    if place < keys::PLACES && g.keys.primary(Bind::numbered(place)) != 0 {
                        Bind::numbered(place)
                    } else {
                        let action = Action::Bar(ui::hotbar::Edit::Press(place));
                        if click_action(g, input, action, t).is_ok() {
                            return;
                        }
                        b
                    }
                } else {
                    b
                }
            }
        }
    } else {
        b
    };
    let c = g.keys.primary(b);
    let modifiers = [(256, Dik::LSHIFT), (512, Dik::LCONTROL), (1024, Dik::LMENU)];
    for (flag, dik) in modifiers {
        if c & flag != 0 {
            input.inject(Injection::Key { dik, down: true }, t);
        }
    }
    press(input, Dik(c as u8), t);
    for (flag, dik) in modifiers.into_iter().rev() {
        if c & flag != 0 {
            input.inject(Injection::Key { dik, down: false }, t);
        }
    }
}
fn press(input: &mut Input, dik: Dik, t: u32) {
    for down in [true, false] {
        input.inject(Injection::Key { dik, down }, t);
    }
}
/// The turn as the save about to be made will hold it: every save first
/// numbers the goods that came in, which is no change of the turn.
fn to_be_saved(g: &mut Gate) -> Result<Vec<u8>, String> {
    g.campaign.number_goods();
    g.turn_snapshot()
}

/// Where the screen offers an action, the topmost place if there are several.
/// The checks ask only here and in `blank`, never the lists of a window.
fn zone(g: &Gate, action: Action) -> Option<[i32; 4]> {
    let action = displayed(g, action);
    let all = script::zones(g).into_iter().rev();
    all.filter(|(_, a)| *a == action).map(|(r, _)| r).next()
}
/// Nothing on the screen takes the pointer.
fn blank(g: &Gate) -> bool {
    script::zones(g).is_empty()
}

/// A point at `percent` of the width of a control, for sliders.
fn along(g: &Gate, action: Action, percent: i32) -> Result<(i32, i32), String> {
    let (_, y) = position(g, action)?;
    let x = zone(g, action).map_or(0, |[x, _, w, _]| x + w * percent / 100);
    Ok((g.layout().virtual_point((x, 0)).0.round() as i32, y))
}

fn displayed(g: &Gate, action: Action) -> Action {
    if let Action::Give(who, gear) = action
        && gear.slot().is_some()
    {
        let mark = g
            .hud
            .copy
            .unwrap_or_else(|| g.campaign.bag.displayed(gear).map_or(0, |p| p.mark));
        return Action::GiveCopy(who, gear, mark);
    }
    if g.new_screen() && g.ui.windows.open(ui::window::Win::Map) {
        use ui::windows::parts::{Deed, map};
        let mapped = match action {
            Action::Route => Some(map::Deed::Route),
            Action::Site(i) => Some(map::Deed::Site(i)),
            Action::Target(i) => Some(map::Deed::Unit(i)),
            _ => None,
        };
        mapped.map_or(action, |d| Action::Ui(ui::Order::Deed(Deed::Map(d))))
    } else {
        action
    }
}

fn position(g: &Gate, action: Action) -> Result<(i32, i32), String> {
    if let Action::Target(i) = action
        && g.new_screen()
        && g.shown_panel() == Panel::World
        && let Ok(p) = script::unit(g, i)
    {
        let (x, y) = g.layout().virtual_point(p);
        return Ok((x.round() as i32, y.round() as i32));
    }
    let action = displayed(g, action);
    let Some([x, y, w, h]) = zone(g, action) else {
        return Err(format!(
            "Missing {action:?} in {:?} at {} ({})",
            g.shown_panel(),
            g.campaign.title(),
            g.note
        ));
    };
    let (a, b) = (x + w / 2, y + h / 2);
    let (width, height) = g.layout().size;
    let Some((a, b)) = script::zones(g)
        .into_iter()
        .rev()
        .filter(|(_, a)| *a == action)
        .find_map(|(r, _)| script::reach(g, r, action, (width as i32, height as i32)))
    else {
        return Err(format!(
            "Control obscured at ({a}, {b}): {action:?} in {:?}, hit {:?}, card {:?}",
            g.panel,
            script::hit(g, (a, b)),
            g.hud.hover.as_ref().map(|h| h.frame.rect)
        ));
    };
    let (a, b) = g.layout().virtual_point((a, b));
    Ok((a.round() as i32, b.round() as i32))
}
/// A spot of the small map, which has two buttons and the big map behind it.
fn on_small_map(g: &Gate) -> Result<(i32, i32), String> {
    let map = Action::Open(Panel::Map);
    let middle = |([x, y, w, h], _): ([i32; 4], Action)| (x + w / 2, y + h / 2);
    let (x, y) = script::zones(g)
        .into_iter()
        .filter(|r| r.1 == map)
        .map(middle)
        .find(|&p| g.hover_minimap(p))
        .ok_or("Missing small map")?;
    let (x, y) = g.layout().virtual_point((x, y));
    Ok((x.round() as i32, y.round() as i32))
}
/// The place nearest to `want` (640 by 480) without a control or an open card.
fn free_place(g: &Gate, want: (i32, i32)) -> (i32, i32) {
    let (w, h) = g.layout().size;
    let free = |&(x, y): &(i32, i32)| {
        let p = (x * w as i32 / 640, y * h as i32 / 480);
        !g.hud.over_card(p) && matches!(script::hit(g, p), None | Some(Action::Block))
    };
    let grid = (8..640)
        .step_by(16)
        .flat_map(|x| (8..480).step_by(16).map(move |y| (x, y)));
    std::iter::once(want)
        .chain(grid)
        .filter(free)
        .min_by_key(|(x, y)| (x - want.0).pow(2) + (y - want.1).pow(2))
        .unwrap_or(want)
}
/// Takes the pointer away from all controls, for a picture without a hint.
fn park(g: &Gate, input: &mut Input, want: (i32, i32), t: u32) {
    let (x, y) = free_place(g, want);
    input.inject(Injection::MouseMove { x, y }, t);
}
// A finder may already have more than a page of supplies by the crypt.
// Follow the same filter and page buttons that a player sees.
fn click_gear(g: &Gate, input: &mut Input, i: Item, t: u32) -> Result<(), String> {
    let cmd = Action::Item(i);
    if g.new_screen() {
        return click_action(g, input, cmd, t);
    }
    let next = if zone(g, cmd).is_some() {
        cmd
    } else if g.hud.filter != 1 {
        Action::Filter(1)
    } else if zone(g, Action::Scroll(1)).is_some() {
        Action::Scroll(1)
    } else {
        return Err(format!("Missing {i:?} after checking gear pages"));
    };
    click_action(g, input, next, t)
}

fn on_bar(g: &Gate, tile: bar::Tile) -> Result<String, String> {
    g.bar_picture()
        .iter()
        .position(|&a| a == tile)
        .map(|n| format!("Bar({n})"))
        .ok_or_else(|| format!("{tile:?} is missing from the action bar"))
}

fn visible_item(g: &Gate, item: Item, found: bool) -> Result<String, String> {
    use ui::spot::Grid;
    visible_grid_item(g, item, |grid| {
        matches!(
            (found, grid),
            (true, Grid::Found(_)) | (false, Grid::Bag(_))
        )
    })
}

fn visible_grid_item(
    g: &Gate,
    item: Item,
    allowed: impl Fn(ui::spot::Grid) -> bool,
) -> Result<String, String> {
    for l in &g.items.lists {
        let grid = l.deal.grid;
        if !allowed(grid) {
            continue;
        }
        for (i, c) in l.cells.iter().enumerate() {
            if c.item == item {
                let id = format!("Cell({grid:?},{i})");
                if script::place(g, &id).is_ok() {
                    return Ok(id);
                }
            }
        }
    }
    Err(format!("Missing {item:?} in {:?}", g.shown_panel()))
}

/// Run one real list interaction at a time, including scrolling a long list.
/// Returns true only for the press of Load.
fn choose_save(g: &Gate, input: &mut Input, index: usize, t: u32) -> Result<bool, String> {
    let rows = &g.desk.slots.saves;
    let at = |i| rows.iter().position(|s| s.slot == i);
    let Some(want) = at(index) else {
        return Ok(false);
    };
    let chosen = g.ui.screen.windows.saves.chosen;
    if chosen == Some(index) {
        click_spot(g, input, "Button(Other(7510))", t)?;
        return Ok(true);
    }
    let name = format!("Row(Saves,{index})");
    if script::place(g, &name).is_ok() {
        click_spot(g, input, &name, t)?;
    } else if t.is_multiple_of(3) {
        let current = chosen.and_then(at).unwrap_or_default();
        press(input, if current < want { Dik::DOWN } else { Dik::UP }, t);
    }
    Ok(false)
}

/// Choose through the same cell a player would use. The first paint after
/// opening, and the last paint after taking one, can have an empty grid.
/// The name for a picture of the three rewards, once they are painted.
fn trophy_shown(g: &Gate) -> Option<String> {
    let Panel::Loot(i) = g.shown_panel() else {
        return None;
    };
    let site = g.sites.get(i)?;
    let first = g.campaign.trophy_at(site.at)?.pieces.0.first()?;
    let ready = g.new_screen() && visible_item(g, first.item, true).is_ok();
    ready.then(|| format!("reward-{:?}", first.item).to_lowercase())
}

fn keep_trophy(g: &mut Gate, input: &mut Input, t: u32) -> Result<bool, String> {
    let Panel::Loot(i) = g.shown_panel() else {
        return Ok(false);
    };
    let Some(s) = g.sites.get(i).filter(|s| s.kind == SiteKind::Dropped) else {
        return Ok(false);
    };
    let Some(p) = g.campaign.trophy_at(s.at) else {
        return Ok(false);
    };
    let item = p.pieces.0[0].item;
    if g.new_screen() && visible_item(g, item, true).is_err() {
        return Ok(true);
    }
    // On a room change, the offer travels with the coterie. The legacy
    // HUD can still show the last scene until the first loot paint.
    if !g.new_screen() && !g.hud.regions().any(|(_, a)| matches!(a, Action::Take(_))) {
        return Ok(true);
    }
    if g.new_screen()
        && g.campaign
            .room_for(transfer::Holder::Person(g.campaign.party.lead), item)
            == 0
    {
        g.settings.taste.to_storage = true;
    }
    click_action(g, input, Action::Take(Some(item)), t)?;
    Ok(true)
}

/// What keeps the floor under a find off the map: how much ground around it
/// nobody has seen, and whether it can be seen from the known ground next to it.
fn unlisted(g: &Gate, h: &Handle, cell: usize) -> String {
    let seen = g.floors_seen();
    let mut dark = vec![cell];
    let mut edge = vec![];
    let mut k = 0;
    while let Some(&i) = dark.get(k) {
        k += 1;
        for (j, ..) in g.map.links(i) {
            if seen.has(j) {
                edge.push((i, j));
            } else if !dark.contains(&j) {
                dark.push(j);
            }
        }
    }
    let area = |i: usize| {
        let c = &g.map.faces[i].corners;
        let next = c.iter().cycle().skip(1);
        let twice: f32 = c
            .iter()
            .zip(next)
            .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
            .sum();
        twice.abs() / 2. / METRE / METRE
    };
    let of = |i: usize| g.map.faces[i].centre;
    let views: Vec<_> = edge
        .iter()
        .map(|&(i, j)| {
            (
                i,
                j,
                g.map.sight(h, of(j), of(i)),
                distance(of(i), of(j)) / METRE,
            )
        })
        .take(6)
        .collect();
    format!(
        "Floor {cell} is {:.1} square metres. {} dark floors, {:.1} square metres. Views {views:?}",
        area(cell),
        dark.len(),
        dark.iter().map(|&i| area(i)).sum::<f32>()
    )
}

fn waiting_for_paint(g: &Gate) -> bool {
    g.new_screen()
        && (g.ui.screen.windows.saves.loading.is_some()
            || g.ui.windows.open(ui::window::Win::Map) && !ui::windows::parts::map::populated(g))
}

/// A destination can be behind a marker or below the visible rows. Scroll
/// the same list the player sees, and try again after the next paint.
fn map_site(g: &Gate, input: &mut Input, i: usize, t: u32) -> Result<bool, String> {
    use ui::spot::{Id, List};
    let act = Action::Site(i);
    if !g.new_screen() || g.shown_panel() != Panel::Map {
        click_action(g, input, act, t)?;
        return Ok(true);
    }
    let places = ui::windows::parts::map::destinations(g, act);
    let goal = g.objective_target().is_some_and(|(a, ..)| a == act);
    if goal
        || places
            .iter()
            .any(|(id, _)| script::place(g, &format!("{id:?}")).is_ok())
    {
        click_action(g, input, act, t)?;
        return Ok(true);
    }
    let way = places
        .is_empty()
        .then(|| ui::windows::parts::map::explore_towards(g, g.sites[i].at))
        .flatten();
    if let Some(id) = way
        && click_spot(g, input, &format!("{id:?}"), t).is_ok()
    {
        click_spot(g, input, &format!("{id:?}"), t)?;
        return Ok(false);
    }
    let target = places
        .iter()
        .map(|&(id, _)| id)
        .chain(way)
        .find_map(|id| match id {
            Id::Row(List::Places, n) => Some(n),
            _ => None,
        });
    let visible: Vec<_> =
        g.ui.spots
            .iter()
            .filter_map(|s| match s.id {
                Id::Row(List::Places, n) if s.rect[3] > 16. => Some(n),
                _ => None,
            })
            .collect();
    if let Some(target) = target
        && let Some(&row) = visible.get(visible.len() / 2)
    {
        let p = script::place(g, &format!("Row(Places,{row})"))?;
        let (x, y) = g.layout().virtual_point(p);
        input.inject(
            Injection::MouseMove {
                x: x.round() as i32,
                y: y.round() as i32,
            },
            t,
        );
        let below = ui::windows::parts::map::row_below(g, row, target);
        input.inject(
            Injection::Wheel {
                notches: if below { -1 } else { 1 },
            },
            t,
        );
        return Ok(false);
    }
    let site = &g.sites[i];
    Err(format!(
        "Map has no reachable marker for {} #{} ({i}), seen {}, used {}, row {target:?} among {visible:?}, distance {:.0}, nearest {:?}, at {:?}",
        site.name,
        site.key,
        g.has_seen(site.cell),
        site.used,
        distance(g.hero().at, site.at),
        g.nearby(),
        g.hero().at
    ))
}

fn click_action(g: &Gate, input: &mut Input, action: Action, t: u32) -> Result<(), String> {
    if g.new_screen() {
        if let Action::ReadSlot(i) = action {
            return choose_save(g, input, i, t).map(|_| ());
        }
        let spot = match action {
            Action::AdvanceStory => Some(("Button(Other(5320))".into(), false)),
            Action::Recover(n) => Some((format!("Button(Other({}))", 5310 + n as u16), false)),
            Action::Train(i) => Some((format!("Button(Other({}))", 5200 + i), false)),
            Action::Trade(i, selling) => {
                use ui::spot::Grid;
                let shop = g.story.shop.ok_or("Not shopping")?;
                let item = g.rows(shop).get(i).ok_or("Trade row missing")?.0;
                let cell = visible_grid_item(g, item, |grid| {
                    matches!(
                        (selling, grid),
                        (false, Grid::Trader) | (true, Grid::Bag(_))
                    )
                })?;
                Some((cell, false))
            }
            Action::Depart if g.shown_panel() == Panel::Departure => {
                Some(("Answer(0)".to_owned(), false))
            }
            Action::Open(Panel::Saves) if g.shown_panel() == Panel::Menu => {
                Some(("Button(Other(7801))".to_owned(), false))
            }
            Action::Focus(person) if g.shown_panel() == Panel::World => {
                Some((format!("Face({person:?})"), false))
            }
            Action::Route if g.ui.windows.open(ui::window::Win::End) => {
                Some(("Button(Other(7801))".to_string(), false))
            }
            Action::ToggleLog => Some(("Button(Other(4006))".to_string(), false)),
            Action::Take(None) => Some(("Button(TakeAll)".to_string(), false)),
            Action::Take(Some(i)) => Some((visible_item(g, i, true)?, false)),
            Action::Item(i) if g.shown_panel() == Panel::Inventory => {
                Some((visible_item(g, i, false)?, true))
            }
            Action::Select(k) => Some((on_bar(g, bar::Tile::Skill(Plan::Single(k)))?, false)),
            Action::Blood(p) if g.shown_panel() == Panel::World => {
                Some((on_bar(g, bar::Tile::Blood(p))?, false))
            }
            Action::Slot(s) => Some((format!("Worn({:?},{s:?})", g.campaign.party.lead), true)),
            _ => None,
        };
        if let Some((id, twice)) = spot {
            click_spot(g, input, &id, t)?;
            if twice {
                click_spot(g, input, &id, t)?;
            }
            return Ok(());
        }
    }
    if g.new_screen()
        && g.shown_panel() == Panel::Map
        && matches!(action, Action::Route | Action::Site(_) | Action::Target(_))
    {
        let mut places = ui::windows::parts::map::destinations(g, action);
        if g.objective_target().is_some_and(|(a, ..)| a == action) {
            places.extend(ui::windows::parts::map::destinations(g, Action::Route));
        }
        for (id, twice) in places {
            let name = format!("{id:?}");
            if click_spot(g, input, &name, t).is_ok() {
                if twice {
                    click_spot(g, input, &name, t)?;
                }
                return Ok(());
            }
        }
    }
    if g.new_screen()
        && let Action::Answer(i) = action
    {
        return click_spot(g, input, &format!("Row(Answers,{i})"), t);
    }
    let (x, y) = position(g, action)?;
    click(input, x, y, t);
    Ok(())
}
fn click_spot(g: &Gate, input: &mut Input, name: &str, t: u32) -> Result<(), String> {
    let p = script::place(g, name)?;
    let (x, y) = g.layout().virtual_point(p);
    click(input, x.round() as i32, y.round() as i32, t);
    Ok(())
}
/// Clicks the free spot of the open map that leads closest to `at`.
fn click_map(g: &Gate, input: &mut Input, at: Pos, t: u32) -> Result<(), String> {
    let (w, h) = g.layout().size;
    let spots = (0..w as i32)
        .step_by(8)
        .flat_map(|x| (0..h as i32).step_by(8).map(move |y| (x, y)));
    let free = spots.filter(|&p| script::hit(g, p) == Some(Action::Block));
    let (_, (x, y)) = free
        .filter_map(|p| {
            let to = g.map_destination(g.layout().middle(p))?;
            Some((distance(to, at), p))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .ok_or("No free ground on the map")?;
    let (x, y) = g.layout().virtual_point((x, y));
    click(input, x.round() as i32, y.round() as i32, t);
    Ok(())
}
/// A foe on the open map. It shows the foes in sight and must keep quiet about
/// all others.
fn map_foe(g: &Gate) -> Result<usize, String> {
    let seen = |i: usize| g.hud.views.visible.get(i) == Some(&true);
    let shown = script::zones(g).into_iter().filter_map(|(_, a)| match a {
        Action::Target(i) if i >= g.team() => Some(i),
        _ => None,
    });
    let shown = shown.collect::<Vec<_>>();
    if let Some(&i) = shown.iter().find(|&&i| !seen(i)) {
        return Err(format!(
            "The map betrays {} out of sight.",
            g.units[i].name()
        ));
    }
    shown.last().copied().ok_or_else(|| {
        let all = 1..g.units.len();
        format!(
            "No foe in sight on the map, in the world {:?}",
            all.filter(|&i| seen(i)).collect::<Vec<_>>()
        )
    })
}
const PROBES: usize = 105;
impl Check {
    fn preflight(&mut self, g: &Gate, input: &mut Input, t: u32) -> Result<Option<String>, String> {
        self.redraw = true;
        match self.probe {
            0 if t < 3 => return Ok(None),
            0 => press(input, Dik::F5, t),
            1 => press(input, Dik::I, t),
            2 => click_action(g, input, Action::Item(Item::Dagger), t)?,
            3 => {
                if !g.campaign.bag.worn(Item::Dagger) {
                    return Err("Failed to equip dagger".into());
                }
                click_action(g, input, Action::Rotate(30), t)?;
            }
            4 => {
                if g.hud.yaw != 30. {
                    return Err("Failed to rotate preview".into());
                }
                click_action(g, input, Action::Filter(2), t)?;
            }
            5 => {
                if g.hud.filter != 2 {
                    return Err("Filter failed".into());
                }
                click_action(g, input, Action::Sort, t)?;
            }
            6 => {
                if g.hud.sort != 1 {
                    return Err("Sort failed".into());
                }
                click_action(g, input, Action::Filter(0), t)?;
            }
            7 => click_action(g, input, Action::Search, t)?,
            8 => input.inject(Injection::Text("broad".into()), t),
            9 => {
                if g.hud.query != "broad"
                    || g.hud
                        .regions()
                        .any(|(_, a)| a == Action::Item(Item::Dagger))
                {
                    return Err("Inventory search failed".into());
                }
                press(input, Dik::RETURN, t);
            }
            10 => {
                let (x, y) = position(g, Action::Item(Item::Sword))?;
                input.inject(Injection::MouseMove { x, y }, t);
                for down in [true, false] {
                    input.inject(
                        Injection::MouseButton {
                            button: MouseButton::Right,
                            down,
                        },
                        t,
                    );
                }
            }
            11 => click_action(g, input, Action::Pin(0), t)?,
            12 => {
                if g.campaign.belt[0] != Item::Sword {
                    return Err("Could not pin a weapon to the bar".into());
                }
                let (x, y) = position(g, Action::Item(Item::Sword))?;
                input.inject(Injection::MouseMove { x, y }, t);
                input.inject(
                    Injection::MouseButton {
                        button: MouseButton::Left,
                        down: true,
                    },
                    t,
                );
            }
            13 => {
                let (x, y) = position(g, Action::Slot(Slot::Main))?;
                input.inject(Injection::MouseMove { x, y }, t);
                input.inject(
                    Injection::MouseButton {
                        button: MouseButton::Left,
                        down: false,
                    },
                    t,
                );
            }
            14 => {
                if !g.campaign.bag.worn(Item::Sword) {
                    return Err("Drag and drop failed".into());
                }
                press(input, Dik::ESCAPE, t);
            }
            15 => keypress(g, input, Bind::Belt1, t),
            16 => {
                if g.campaign.bag.worn(Item::Sword) {
                    return Err("Hotbar shortcut failed".into());
                }
                keypress(g, input, Bind::Torch, t);
            }
            17 => {
                if !g.campaign.bag.lit {
                    return Err("Torch failed".into());
                }
                press(input, Dik::F11, t);
            }
            18 => click_action(g, input, Action::Search, t)?,
            19 => input.inject(Injection::Text("camera".into()), t),
            20 => {
                if g.keys.query != "camera" {
                    return Err("Key search failed".into());
                }
                press(input, Dik::RETURN, t);
            }
            21 => click_action(g, input, Action::Rebind(Bind::Camera, 1), t)?,
            22 => press(input, Dik::F7, t),
            23 => {
                if Keys::from_dir(g.saves.as_deref()).lookup(Dik::F7) != Some(Bind::Camera) {
                    return Err("Key rebind did not persist".into());
                }
                click_action(g, input, Action::Preset(keys::Set::Mines), t)?;
            }
            24 => {
                if g.keys.lookup(Dik::W) != Some(Bind::Slot9) {
                    return Err("Classic controls failed".into());
                }
                click_action(g, input, Action::Preset(keys::Set::Classic), t)?;
            }
            25 => press(input, Dik::ESCAPE, t),
            26 => press(input, Dik::O, t),
            27 => {
                if !g.hud.tactical {
                    return Err("Tactical camera not entered".into());
                }
                press(input, Dik::O, t);
            }
            28 => keypress(g, input, Bind::Step, t),
            29 => {
                if !g.rules.stepping {
                    return Err("Turn mode did not start".into());
                }
                press(input, Dik::SPACE, t);
            }
            30 => {
                if g.rules.steps != 2 {
                    return Err("Exploration turn did not advance".into());
                }
                keypress(g, input, Bind::Step, t);
            }
            31 => press(input, Dik::C, t),
            32 => {
                if !g.rules.sneaking || g.rules.stepping {
                    return Err("Hide failed".into());
                }
                keypress(g, input, Bind::Sneak, t);
            }
            33 => {
                if g.rules.sneaking || g.panel != Panel::World {
                    return Err("Reveal failed".into());
                }
                press(input, Dik::H, t);
            }
            34 => {
                if g.panel != Panel::World || g.walk.is_some() || !g.ready() || g.hero().acted {
                    return Err("A key without a function performs an action".into());
                }
                press(input, Dik::N, t);
            }
            35 => press(input, Dik::ESCAPE, t),
            36 => keypress(g, input, Bind::Camp, t),
            37 => click_action(g, input, Action::Stash(Item::Minor, 2), t)?,
            38 => click_action(g, input, Action::Retrieve(Item::Minor, 2), t)?,
            39 => press(input, Dik::ESCAPE, t),
            40 => press(input, Dik::F10, t),
            41 => {
                if !g.hud.hidden || !blank(g) {
                    return Err("UI hiding failed".into());
                }
                press(input, Dik::F10, t);
            }
            42 => press(input, Dik::P, t),
            43 => keypress(g, input, Bind::Powers, t),
            44 => press(input, Dik::ESCAPE, t),
            45 => {
                keypress(g, input, Bind::Belt1, t);
                press(input, Dik::R, t);
            }
            46 => {
                if !g.campaign.bag.dual {
                    return Err("Off-hand stance failed".into());
                }
                keypress(g, input, Bind::Camp, t);
            }
            47 => {
                input.inject(
                    Injection::Key {
                        dik: Dik::LSHIFT,
                        down: true,
                    },
                    t,
                );
                let i = Item::Arrow;
                click_action(g, input, Action::Stash(i, g.campaign.bag.spare(i)), t)?;
                input.inject(
                    Injection::Key {
                        dik: Dik::LSHIFT,
                        down: false,
                    },
                    t,
                );
            }
            48 => click_action(g, input, Action::ChangeCount(1), t)?,
            49 => {
                if g.hud.split != Some((Item::Arrow, Transfer::Store, 9, 16)) {
                    return Err(format!("Split dialog error {:?}", g.hud.split));
                }
                press(input, Dik::RETURN, t);
            }
            50 => {
                if g.campaign.bag.count(Item::Arrow) != 7 {
                    return Err("Wrong split count".into());
                }
                click_action(g, input, Action::Retrieve(Item::Arrow, 9), t)?;
            }
            51 => {
                if g.campaign.bag.count(Item::Arrow) != 16 {
                    return Err("Stack retrieval failed".into());
                }
                keypress(g, input, Bind::Skills, t);
            }
            52 => {
                input.inject(
                    Injection::Key {
                        dik: Dik::LSHIFT,
                        down: true,
                    },
                    t,
                );
                click_action(g, input, Action::Plan(Plan::Single(Attack::Sweep)), t)?;
                input.inject(
                    Injection::Key {
                        dik: Dik::LSHIFT,
                        down: false,
                    },
                    t,
                );
            }
            53 => click_action(g, input, Action::SetSlot(1), t)?,
            54 => {
                if Keys::from_dir(g.saves.as_deref()).override_plan(Bind::Slot2)
                    != Some(Plan::Single(Attack::Sweep))
                {
                    return Err("Hotbar failed to persist".into());
                }
                press(input, Dik::ESCAPE, t);
            }
            55 => {
                if g.settings.favourites() != Settings::default().favourites() {
                    return Err("Assigning a shortcut changed the middle bar".into());
                }
                if g.bound_key(Dik(g.keys.primary(Bind::Slot2) as u8))
                    != Some(Action::Plan(Plan::Single(Attack::Sweep)))
                {
                    return Err("Reassigned hotbar key ignored".into());
                }
                let (x, y) = position(g, Action::Select(Attack::Sweep))?;
                input.inject(Injection::MouseMove { x, y }, t);
                input.inject(
                    Injection::Key {
                        dik: Dik::LMENU,
                        down: true,
                    },
                    t,
                );
            }
            56 => {
                if !g
                    .hud
                    .last_tip
                    .as_ref()
                    .is_some_and(|(_, t)| t.lines.iter().any(|line| line.starts_with("Range   ")))
                {
                    return Err("Holding Alt did not expand the attack tooltip".into());
                }
                keypress(g, input, Bind::Examine, t);
                input.inject(
                    Injection::Key {
                        dik: Dik::LMENU,
                        down: false,
                    },
                    t,
                );
            }
            57 => {
                if !g
                    .hud
                    .pinned
                    .as_ref()
                    .is_some_and(|t| t.lines.iter().any(|line| line.starts_with("Range   ")))
                {
                    return Err("Expanded tooltip not pinned".into());
                }
                park(g, input, (630, 356), t);
            }
            58 => keypress(g, input, Bind::Examine, t),
            59 => keypress(g, input, Bind::Skills, t),
            60 => {
                let (x, y) = position(g, Action::SetSlot(1))?;
                input.inject(Injection::MouseMove { x, y }, t);
                for down in [true, false] {
                    input.inject(
                        Injection::MouseButton {
                            button: MouseButton::Right,
                            down,
                        },
                        t,
                    );
                }
            }
            61 => {
                if g.keys.override_plan(Bind::Slot2).is_some() {
                    return Err("Slot reset failed".into());
                }
                press(input, Dik::ESCAPE, t);
            }
            62 => press(input, Dik::G, t),
            63 => {
                if !g.hud.detached || g.hud.anchor.is_none() {
                    return Err("Detached camera failed".into());
                }
                press(input, Dik::HOME, t);
            }
            64 => {
                if g.hud.detached || g.hud.anchor.is_some() {
                    return Err("Camera did not recenter".into());
                }
                press(input, Dik::F11, t);
            }
            65 => click_action(g, input, Action::Gestures, t)?,
            66 => click_action(g, input, Action::Search, t)?,
            67 => input.inject(Injection::Text("ping".into()), t),
            68 => {
                if !g.keys.mouse || g.keys.query != "ping" || g.keys.gestures().count() != 2 {
                    return Err("Mouse gesture filter failed".into());
                }
                press(input, Dik::RETURN, t);
            }
            69 => click_action(g, input, Action::Gestures, t)?,
            70 => press(input, Dik::ESCAPE, t),
            71 => press(input, Dik::M, t),
            72 => {
                let i = map_foe(g)?;
                self.pinged = Some(i);
                let (x, y) = position(g, Action::Target(i))?;
                input.inject(Injection::MouseMove { x, y }, t);
                input.inject(
                    Injection::Key {
                        dik: Dik::LMENU,
                        down: true,
                    },
                    t,
                );
                for down in [true, false] {
                    input.inject(
                        Injection::MouseButton {
                            button: MouseButton::Right,
                            down,
                        },
                        t,
                    );
                }
                input.inject(
                    Injection::Key {
                        dik: Dik::LMENU,
                        down: false,
                    },
                    t,
                );
            }
            73 => {
                let foe = self.pinged.take().ok_or("Missing ping")?;
                if g.panel != Panel::Map || g.hud.ping.map(|v| v.0) != Some(g.units[foe].at) {
                    return Err("Map ping did not mark the selected enemy".into());
                }
                press(input, Dik::ESCAPE, t);
            }
            74 => {
                press(input, Dik::C, t);
            }
            75 => keypress(g, input, Bind::Slot4, t),
            76 => {
                if g.panel != Panel::World
                    || g.armed != Some(Attack::Shot)
                    || !g.rules.sneaking
                    || g.phase != Phase::Explore
                {
                    return Err(format!("Opening shot unavailable. {}", g.note));
                }
                let i = g.units.iter().position(|u| u.key == 137).unwrap();
                click_action(g, input, Action::Target(i), t)?;
            }
            77 => {
                if g.phase == Phase::Resolve && t < 220 {
                    return Ok(None);
                }
                if g.phase == Phase::Explore
                    || g.round != 1
                    || !g.history.iter().any(|e| e.starts_with("Ambush   "))
                    || !g.history.iter().any(|e| e.starts_with("Alertness   "))
                    || !g.history.iter().any(|e| e.contains("Bow shot"))
                    || g.campaign.bag.count(Item::Arrow) != 15
                {
                    return Err(format!("Ambush did not roll initiative. {}", g.note));
                }
                press(input, Dik::F8, t);
            }
            78 => {
                if g.rules.sneaking
                    || g.phase != Phase::Explore
                    || g.campaign.bag.count(Item::Arrow) != 16
                {
                    return Err("Quickload did not restore stealth and arrows.".into());
                }
                press(input, Dik::L, t);
            }
            79 | 80 | 86 | 87 => click_action(g, input, Action::ReactionMode, t)?,
            81 => {
                if Keys::from_dir(g.saves.as_deref()).reaction() != keys::Reaction::Dodge {
                    return Err("Reaction setting did not persist".into());
                }
                press(input, Dik::ESCAPE, t);
                press(input, Dik::F, t);
            }
            82 => {
                if !g.campaign.bag.ranged {
                    return Err("Failed to swap to shortbow".into());
                }
                let i = g.units.iter().position(|u| u.key == 137).unwrap();
                input.inject(
                    Injection::Key {
                        dik: Dik::LCONTROL,
                        down: true,
                    },
                    t,
                );
                click_action(g, input, Action::Target(i), t)?;
                input.inject(
                    Injection::Key {
                        dik: Dik::LCONTROL,
                        down: false,
                    },
                    t,
                );
            }
            83 => {
                // A foe that has not noticed the hero is ambushed, sneaking
                // or not. The shot must still be the first action, at the
                // chosen foe and without a step towards it.
                let i = g.units.iter().position(|u| u.key == 137).unwrap();
                let shot = format!(
                    "opens with {} on {}.",
                    Attack::Shot.label(),
                    g.units[i].name()
                );
                if g.phase == Phase::Explore
                    || g.round != 1
                    || !g.units[i].engaged
                    || g.rules.surprise.is_some_and(|(to, _)| to != i)
                    || !g.history.iter().any(|s| s.contains(&shot))
                    || g.hero().condition.moved > 0.
                {
                    return Err(format!("Ctrl attack did not engage at range. {}", g.note));
                }
            }
            84 => {
                // Ctrl+click can win initiative and spend the first turn on
                // the shot. Verify auto-dodge at the next legal opportunity.
                if !g.history.iter().any(|s| s.starts_with("Auto dodge")) {
                    if t >= 360 || matches!(g.phase, Phase::React | Phase::Explore | Phase::Defeat)
                    {
                        return Err(format!("Auto defense failed {:?} / {}", g.phase, g.note));
                    }
                    if g.phase == Phase::Player && g.ready() {
                        if g.usable(Action::Delay) {
                            keypress(g, input, Bind::Delay, t);
                        } else {
                            press(input, Dik::SPACE, t);
                        }
                    }
                    return Ok(None);
                }
                if !g.hero().acted {
                    return Err("Auto-dodge did not spend the defense.".into());
                }
            }
            85 => press(input, Dik::L, t),
            88 => {
                if g.keys.reaction() != keys::Reaction::Ask {
                    return Err("Ask preference not restored".into());
                }
                press(input, Dik::ESCAPE, t);
            }
            89 | 103 => {
                if self.probe == 103 && (!g.rules.sneaking || g.phase != Phase::Explore) {
                    return Err("Manual load failed to restore stealth".into());
                }
                press(input, Dik::F8, t);
            }
            90 | 98 => press(input, Dik::C, t),
            91 | 96 | 97 | 99 => press(input, Dik::ESCAPE, t),
            92 | 100 => click_action(g, input, Action::Open(Panel::Saves), t)?,
            93 | 94 => click_action(g, input, Action::WriteSlot(2), t)?,
            95 => {
                if !g.hud.slots[2].loadable || g.hud.confirm_slot != Some(Action::WriteSlot(2)) {
                    return Err("Manual save or overwrite prompt failed".into());
                }
                press(input, Dik::ESCAPE, t);
            }
            101 | 102 => {
                if g.rules.sneaking {
                    return Err("Manual slot test needs a different state".into());
                }
                click_action(g, input, Action::ReadSlot(2), t)?;
            }
            104 => {
                if g.rules.sneaking || g.phase != Phase::Explore || g.campaign.bag.ranged {
                    return Err("Quickload did not restore stealth state.".into());
                }
                println!(
                    "Verified presets, mouse search, map ping, hotbar assignment, expanded tooltips, storage transfer, camera, ranged ambush, Ctrl attack, auto dodge, keys without a function, turn mode, manual save, overwrite cancellation and quickload."
                );
                park(g, input, (468, 145), t);
                if !g.campaign.bag.worn(Item::Sword)
                    || g.campaign.bag.worn(Item::Dagger)
                    || g.campaign.floor != 1
                    || g.campaign.belt[0] != Item::Minor
                    || g.campaign.bag.lit
                {
                    return Err("Quicksave failed to restore".into());
                }
                if self.expanded {
                    for bind in [Bind::AddRow, Bind::AddRow, Bind::Bigger, Bind::Bigger] {
                        keypress(g, input, bind, t);
                    }
                }
            }
            _ => unreachable!(),
        }
        let name = match self.probe {
            3 => "dagger",
            5 => "filter",
            10 => "details",
            8 => "search",
            16 => "torch",
            17 => "controls",
            20 => "key-search",
            21 => "rebind",
            26 => "overhead",
            28 => "step",
            31 => "sneak",
            34 => "sheet",
            37 => "camp",
            40 => "clean",
            42 => "resources",
            43 => "tactics",
            48 => "split",
            53 => "custom",
            55 => "expanded",
            57 => "pinned",
            65 => "mouse",
            67 => "gestures",
            72 => "map-ping",
            75 => "opening",
            76 => "ambush",
            80 => "auto",
            82 => "ctrl",
            93 => "saves",
            94 => "replace",
            101 => "load",
            _ => "",
        };
        if !name.is_empty() {
            self.shots.insert(name.into());
        }
        self.probe += 1;
        Ok((!name.is_empty()).then(|| name.into()))
    }
    fn return_trip(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        input: &mut Input,
        t: u32,
    ) -> Result<(), String> {
        // Every floor builds a fresh Gate. Clear the remaining caches
        // with "Send to storage" across the whole verification route.
        if g.new_screen() {
            g.settings.taste.to_storage = true;
        }
        if self.post == 0 {
            press(input, Dik::ESCAPE, t);
            self.post = 1;
            return Ok(());
        }
        if g.walk.is_some() {
            return Ok(());
        }
        // Leaving the crypt finds the amulet first. The voice plays, Space
        // skips it, and the hero takes the passage without a second click.
        // The dead knight's shield in the second mine has a line of its own.
        if let Some(talk) = &g.story.talk {
            use prague::dialogue::Cue::{SaintJude, Shield};
            let expected = match talk.cue {
                SaintJude => self.post == 2,
                Shield => g.campaign.floor == 2,
                _ => false,
            };
            if !expected || !talk.voiced && !talk.delay {
                return Err(format!("Unexpected or silent dialogue {:?}", talk.cue));
            }
            if !talk.delay {
                press(input, Dik::SPACE, t);
            }
            return Ok(());
        }
        if matches!(g.shown_panel(), Panel::Loot(_)) {
            if g.new_screen() {
                // Loot closes on the next inventory refresh. Never click
                // through a window whose last item has just been taken.
                if script::place(g, "Button(TakeAll)").is_ok() {
                    click_action(g, input, Action::Take(None), t)?;
                }
                self.redraw = true;
            } else {
                press(input, Dik::SPACE, t);
            }
            return Ok(());
        }
        let (floor, index) = match self.post {
            1 => (3, 31),
            2 => (1, 30),
            3 => (2, 103),
            4 => (1, 3),
            5 => (2, 17),
            6 => (1, 5),
            _ => unreachable!(),
        };
        if g.campaign.floor != floor {
            return Err(format!(
                "Expected level {floor} on return trip. {:?}, at {:?}, movable {}, speed divisor {}, load {}/{}",
                g.note,
                g.hero().at,
                g.movable(),
                g.hero().f.mods.speed_divisor,
                g.campaign.bag.weight_tenths(),
                g.campaign.capacity()
            ));
        }
        if let Some((from, idx)) = self.looting.take()
            && (floor != from
                || !(g.campaign.level().opened.contains(&idx)
                    || g.map
                        .pickups
                        .get(&idx)
                        .is_some_and(|p| g.campaign.searched.contains_key(&p.id))
                        && g.sites.iter().any(|s| s.key == idx && s.used)))
        {
            return Err(format!(
                "Unreachable loot {from} / {idx}, {:?} at {:?}, site {:?}, window {:?}",
                g.note,
                g.hero().at,
                g.sites
                    .iter()
                    .find(|s| s.key == idx)
                    .map(|s| (s.name, s.used, &s.loot)),
                g.ui.windows.front(),
            ));
        }
        if g.shown_panel() == Panel::World {
            if let Some(key) = self.direct.take()
                && let Some(site) = g.sites.iter().position(|s| s.key == key)
            {
                if g.sites[site].kind == SiteKind::Loot {
                    self.looting = Some((floor, key));
                } else {
                    self.post += 1;
                }
                g.use_site(h, site);
                return Ok(());
            }
            press(input, Dik::M, t);
            self.redraw = true;
            return Ok(());
        }
        // The new map only lists what somebody has seen. Go to those chests
        // first, then explore towards the others as a player would.
        let seen = |s: &Site| !g.new_screen() || g.has_seen(s.cell);
        let mut chests: Vec<usize> = (0..g.sites.len())
            .filter(|&i| g.sites[i].kind == SiteKind::Loot && !g.sites[i].used)
            .collect();
        chests.sort_by_key(|&i| {
            let s = &g.sites[i];
            (!seen(s), distance(g.hero().at, s.at) as i32)
        });
        let map = g.shown_panel() == Panel::Map;
        let next = chests.iter().copied().find(|&i| {
            let s = &g.sites[i];
            seen(s) || !map || ui::windows::parts::map::explore_towards(g, s.at).is_some()
        });
        if let Some(site) = next {
            let key = g.sites[site].key;
            if map_site(g, input, site, t)? {
                self.looting = Some((floor, key));
            } else {
                self.seeking(g, site)?;
            }
            return Ok(());
        }
        let ways = g.map.tree(g.hero().at);
        if map
            && let Some(s) = chests
                .iter()
                .map(|&i| &g.sites[i])
                .find(|s| ways.cost[s.cell] != u32::MAX && !self.tried.contains(&(floor, s.key)))
        {
            println!(
                "{} #{} on level {floor} is not on the map. {}",
                s.name,
                s.key,
                unlisted(g, h, s.cell)
            );
            self.tried.insert((floor, s.key));
            self.direct = Some(s.key);
            press(input, Dik::ESCAPE, t);
            self.redraw = true;
            return Ok(());
        }
        let site = g
            .sites
            .iter()
            .position(|s| s.key == index)
            .ok_or("Passage missing on return trip")?;
        // Stairs in the dark are not on the map. Whoever stands beside them
        // clicks them in the world.
        let s = &g.sites[site];
        if map
            && !seen(s)
            && ui::windows::parts::map::explore_towards(g, s.at).is_none()
            && ways.cost[s.cell] != u32::MAX
            && self.tried.insert((floor, s.key))
        {
            println!("{} is not on the map. {}", s.name, unlisted(g, h, s.cell));
            self.direct = Some(s.key);
            press(input, Dik::ESCAPE, t);
            self.redraw = true;
            return Ok(());
        }
        if map_site(g, input, site, t)? {
            for s in chests.iter().map(|&i| &g.sites[i]) {
                let cost = g.map.tree(g.hero().at).cost[s.cell];
                println!(
                    "Left {} #{} on level {floor} at {:?}. No way on the map leads there. Way {}, dry {}.",
                    s.name,
                    s.key,
                    s.at,
                    if cost == u32::MAX { "shut" } else { "open" },
                    !g.map.flood(s.cell)
                );
            }
            self.post += 1;
        } else {
            self.seeking(g, site)?;
        }
        Ok(())
    }
    /// The map has to scroll or the hero has to explore before the click.
    /// Say so now and then, so a run that goes nowhere names its goal.
    fn seeking(&mut self, g: &Gate, site: usize) -> Result<(), String> {
        use ui::windows::parts::map;
        /// Longer than scrolling the longest list from end to end.
        const PATIENCE: u32 = 1200;
        self.redraw = true;
        let s = &g.sites[site];
        let (at, seen) = (g.hero().at, g.floors_seen().count());
        let same = (self.waiting.0, self.waiting.1) == (at, seen);
        self.waiting = (at, seen, if same { self.waiting.2 + 1 } else { 0 });
        if self.waiting.2 > PATIENCE {
            return Err(format!(
                "Stuck at {at:?} on the way to {} #{} at {:?}. {:?}",
                s.name, s.key, s.at, g.note
            ));
        }
        if self.frames.is_multiple_of(64) {
            println!(
                "Seeking {} #{} on {} at {:?}, map {:?}, route {:?}, panel {:?}. Hero at {:?}, {} floors seen, {:?}.",
                s.name,
                s.key,
                g.campaign.floor,
                s.at,
                map::destinations(g, Action::Site(site)),
                map::explore_towards(g, s.at),
                g.shown_panel(),
                at,
                seen,
                g.note
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;
    #[test]
    fn the_parked_pointer_stays_off_every_control() {
        let mut g = Gate::new(1, Campaign::default(), None);
        assert_eq!(free_place(&g, (9, 362)), (9, 362));
        let (w, h) = g.layout().size;
        let (w, h) = (w as i32, h as i32);
        g.hud.lay(&[([0, h / 2, w / 2, h / 2], Action::End)]);
        let (x, y) = free_place(&g, (9, 362));
        assert!(g.hud.hit((x * w / 640, y * h / 480)).is_none());
        assert!(x < 32 && y < 240, "{x} {y}");
    }
    #[test]
    fn the_map_check_wants_a_foe_and_only_those_in_sight() {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.units.push(Unit::new(15, 100, Kind::Christof, [0.; 3], 0));
        g.units
            .push(Unit::new(16, 101, Kind::Leader, [9., 0., 0.], 0));
        g.hud.views.visible = vec![true, false];
        assert!(map_foe(&g).unwrap_err().contains("No foe in sight"));
        g.hud.lay(&[([0, 0, 9, 9], Action::Target(1))]);
        assert!(map_foe(&g).unwrap_err().contains("out of sight"));
        g.hud.views.visible[1] = true;
        assert_eq!(map_foe(&g), Ok(1));
    }
    #[test]
    fn prague_profile_inherits_only_preferences_once() {
        let root = std::env::temp_dir().join(format!(
            "vtm-profiles-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let normal = campaign_dir(&root, false).unwrap();
        for file in [
            "interface.json",
            "controls.json",
            "autosave.json",
            "quick.json",
            "previous.json",
        ] {
            std::fs::write(normal.join(file), b"original").unwrap();
        }
        let demo = campaign_dir(&root, true).unwrap();
        assert_ne!(demo, normal);
        assert_eq!(std::fs::read_dir(&demo).unwrap().count(), 2);
        for file in ["interface.json", "controls.json"] {
            assert_eq!(std::fs::read(demo.join(file)).unwrap(), b"original");
            std::fs::write(demo.join(file), b"changed").unwrap();
        }
        std::fs::write(demo.join("autosave.json"), b"new story").unwrap();
        let demo = campaign_dir(&root, true).unwrap();
        assert_eq!(
            std::fs::read(demo.join("controls.json")).unwrap(),
            b"changed"
        );
        assert_eq!(
            std::fs::read(demo.join("autosave.json")).unwrap(),
            b"new story"
        );
        assert_eq!(
            std::fs::read(normal.join("autosave.json")).unwrap(),
            b"original"
        );
        assert_eq!(
            std::fs::read(normal.join("interface.json")).unwrap(),
            b"original"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
