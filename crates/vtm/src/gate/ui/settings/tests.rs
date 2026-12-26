use super::*;
use crate::gate::{
    self, Campaign, Unit,
    interface::{Adjust, INTERFACE_SIZE, Mode, SIZES},
    saver,
    ui::screen::place::{LogSize, Part},
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// A folder of its own for every test, gone afterwards.
pub(in crate::gate) struct Folder(pub PathBuf);
impl Folder {
    pub fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("vtm-shelf-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        saver::flush();
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// A computer that can do everything.
pub(in crate::gate) fn game(dir: &Path) -> Gate {
    let mut g = Gate::new(197, Campaign::default(), Some(dir.into()));
    let mut u = Unit::new(11, 32, gate::Kind::Christof, [0.; 3], 7);
    u.f = u.kind.opponent(&g.campaign);
    g.units.push(u);
    let d = &mut g.display;
    (d.rt_available, d.dlss_available, d.hd_available) = (true, true, true);
    (d.syncs, d.pixels) = ([true; 4], (1920, 1080));
    g
}
fn all() -> impl Iterator<Item = &'static Item> {
    Page::ALL.iter().flat_map(|p| p.items())
}
/// Every value a setting can have.
fn values(kind: Kind) -> Vec<i32> {
    match kind {
        Kind::Switch => vec![0, 1],
        Kind::Choice(list) => (0..list.len() as i32).collect(),
        Kind::Slider {
            least, most, step, ..
        } => (least..=most).step_by(step as usize).collect(),
    }
}
/// The mode of the window is taken over by the window itself, one picture later.
fn window_follows(g: &mut Gate) {
    if let Some(mode) = g.display.request.take() {
        g.settings.mode = mode;
        g.save_interface();
    }
}
fn again(dir: &Path) -> Gate {
    saver::flush();
    game(dir)
}

#[test]
fn every_setting_is_written_read_back_reset_and_undone() {
    let f = Folder::new();
    for item in all() {
        // The level of the enemies belongs to the running campaign. Only the
        // front door reads it from interface.json.
        let door = |mut g: Gate| {
            g.startup = item.id == "enemies";
            g.keys.places = true;
            g
        };
        let again = |dir| door(again(dir));
        let mut g = door(game(&f.0));
        let start = item.start(&START);
        assert_eq!(item.read(&g), start, "{} starts elsewhere", item.id);
        for v in values(item.kind) {
            assert!(g.set_setting(item.id, v), "{}", item.id);
            assert_eq!(g.setting(item.id), Some(v), "{}", item.id);
            window_follows(&mut g);
            assert_eq!(item.read(&again(&f.0)), v, "{} on disk", item.id);
        }
        let other = values(item.kind).into_iter().find(|&v| v != start).unwrap();
        g.set_setting(item.id, other);
        let page = Page::ALL
            .into_iter()
            .find(|p| p.items().iter().any(|i| i.id == item.id))
            .unwrap();
        let row = |g: &Gate| {
            let rows = g.settings_page(page);
            rows.into_iter().find(|r| r.id == item.id).unwrap()
        };
        assert!(row(&g).changed && row(&g).value == other);
        assert!(g.reset_setting(item.id));
        window_follows(&mut g);
        assert!(!row(&g).changed, "{}", item.id);
        assert_eq!(item.read(&again(&f.0)), start, "{} reset on disk", item.id);
        assert!(g.undo_reset());
        window_follows(&mut g);
        assert_eq!(item.read(&again(&f.0)), other, "{} undone", item.id);
        assert!(g.reset_page(page));
        window_follows(&mut g);
        assert_eq!(item.read(&again(&f.0)), start);
    }
}

#[test]
fn a_page_resets_alone_and_undo_keeps_what_was_set_since() {
    let f = Folder::new();
    let mut g = game(&f.0);
    for (id, v) in [
        ("text_size", 120),
        ("rows", 2),
        ("show_map", 0),
        ("log_open", 3),
        ("music", 35),
    ] {
        assert!(g.set_setting(id, v));
    }
    g.settings.cuts = [3, 6];
    let before = g.settings.clone();
    assert!(g.reset_page(Page::Interface));
    let undo = g.settings_undo().unwrap();
    assert_eq!(undo.page, Some(Page::Interface));
    assert!(g.settings_page(Page::Interface).iter().all(|r| !r.changed));
    assert_eq!(g.setting("music"), Some(35));
    assert!(g.undo_reset());
    assert_eq!(g.settings, before);
    assert!(!g.undo_reset(), "once");

    g.reset_page(Page::Interface);
    g.set_setting("rows", 1);
    g.undo_reset();
    assert_eq!(
        (g.setting("rows"), g.setting("show_map")),
        (Some(1), Some(0))
    );
    // Nothing to reset leaves the last undo in place.
    g.reset_page(Page::Sound);
    assert!(!g.reset_page(Page::Sound) && g.settings_undo().is_some());
}

#[test]
fn an_uneven_value_of_before_comes_back_as_it_was() {
    let f = Folder::new();
    let mut g = game(&f.0);
    g.settings.audio.values[0] = 73;
    assert!(g.reset_page(Page::Sound));
    assert_ne!(g.setting("master"), Some(73));
    assert!(g.undo_reset());
    assert_eq!(g.setting("master"), Some(73));
    // A step of the player goes on to the marks.
    g.step_setting("master", 1);
    assert_eq!(g.setting("master"), Some(80));
}

#[test]
fn the_table_explains_itself() {
    let f = Folder::new();
    let g = game(&f.0);
    let mut seen = std::collections::BTreeSet::new();
    for item in all() {
        assert!(seen.insert(item.id), "{} twice", item.id);
        for text in [item.name, item.hint, item.group] {
            assert!(!text.is_empty() && !text.contains(['—', '!']), "{text}");
        }
        assert!(
            item.hint.ends_with('.') && item.hint.len() <= 80,
            "{}",
            item.hint
        );
        assert!(!item.name.ends_with('.') && item.name.len() <= 28);
    }
    for page in Page::ALL {
        let rows = g.settings_page(page);
        let mut groups: Vec<_> = rows.iter().map(|r| r.group).collect();
        groups.dedup();
        let count = groups.len();
        groups.sort_unstable();
        groups.dedup();
        assert_eq!(count, groups.len(), "a heading of {page:?} comes twice");
    }
    for (choice, (w, h)) in picture::WINDOWS.iter().zip(SIZES) {
        assert_eq!(choice.0, format!("{w} x {h}"));
    }
    assert_eq!(picture::WINDOWS.len(), SIZES.len());
    // The words of the log and of the search.
    let ids = |q: &str| -> Vec<_> { g.find_settings(q).iter().map(|r| r.id).collect() };
    assert_eq!(ids("dlss"), ["dlss"]);
    assert_eq!(ids("SIZE text"), ["text_size"]);
    assert!(ids("borderless").contains(&"screen"));
    assert_eq!(ids("").len(), seen.len());
    assert!(ids("no such thing").is_empty());
    // What a player calls them.
    assert_eq!(ids("letters"), ["interface_size", "text_size"]);
    assert_eq!(ids("font too small"), ["interface_size", "text_size"]);
    for (words, id) in [
        ("vsync", "sync"),
        ("resolution", "screen"),
        ("difficulty", "enemies"),
        ("tutorial", "hints"),
        ("volume", "music"),
        ("color blind", "patterns"),
    ] {
        assert!(ids(words).contains(&id), "{words}");
    }
}

#[test]
fn undo_leaves_dividers_that_were_moved_since() {
    let f = Folder::new();
    let mut g = game(&f.0);
    g.set_setting("rows", 2);
    g.settings.cuts = [3, 6];
    g.reset_page(Page::Interface);
    g.settings.cuts = [4, 8];
    assert!(g.undo_reset());
    assert_eq!((g.setting("rows"), g.settings.cuts), (Some(2), [4, 8]));
}

/// The image scaler: number, words and effect as on the page before.
#[test]
fn the_image_scaler_is_the_one_of_before() {
    let words = [
        ("Off", "Render the scene at output resolution without DLSS."),
        ("DLAA", "Smooth edges at native resolution."),
        ("Quality", "Upscale the 3D scene while keeping fine detail."),
        ("Balanced", "Trade a little more detail for speed."),
        (
            "Performance",
            "Use the lowest internal resolution for more speed.",
        ),
    ];
    assert_eq!(picture::SCALER, words);
    let f = Folder::new();
    let (mut a, mut b) = (game(&f.0), game(&f.0));
    for step in 0..5 {
        a.set_setting("dlss", step);
        b.adjust(Adjust::Dlss(step as u32));
        assert_eq!((a.settings.dlss, &a.settings), (step as u32, &b.settings));
    }
    a.set_setting("dlss", 2);
    a.display.dlss_available = false;
    assert!(!a.set_setting("dlss", 4) && a.settings.dlss == 2);
    let rows = a.settings_page(Page::Picture);
    let row = rows.iter().find(|r| r.id == "dlss").unwrap();
    assert_eq!(row.blocked, Some("DLSS unavailable in this session."));
    assert!(row.open.iter().all(|&o| !o));
}

#[test]
fn steps_go_round_past_what_the_monitor_lacks_and_sliders_stop() {
    let f = Folder::new();
    let mut g = game(&f.0);
    g.display.syncs = [true, false, false, true];
    assert!(!g.set_setting("sync", 1));
    assert!(g.step_setting("sync", 1) && g.settings.sync == 3);
    assert!(g.step_setting("sync", 1) && g.settings.sync == 0);
    assert!(g.step_setting("sync", -1) && g.settings.sync == 3);
    g.set_setting("master", 98);
    assert_eq!(g.setting("master"), Some(100));
    g.step_setting("master", 1);
    assert_eq!(g.setting("master"), Some(100));
    g.step_setting("master", -1);
    assert_eq!(g.setting("master"), Some(95));
    assert!(!g.set_setting("nothing", 1) && !g.step_setting("nothing", 1));
    g.set_setting("interface_size", 9999);
    assert_eq!(g.settings.interface_size, INTERFACE_SIZE[1]);
}

#[test]
fn a_new_size_reaches_a_window_at_once_and_waits_otherwise() {
    let f = Folder::new();
    let mut g = game(&f.0);
    g.set_setting("window", 3);
    assert_eq!(g.display.request.take(), Some(Mode::Windowed));
    g.set_setting("screen", 1);
    assert_eq!(g.display.request, Some(Mode::Borderless));
    g.set_setting("window", 2);
    assert_eq!(
        (g.display.request, g.settings.window),
        (Some(Mode::Borderless), 2)
    );
}

/// The worst file a player can make, or a hand at the wrong place.
#[test]
fn nobody_can_lock_himself_out() {
    let f = Folder::new();
    let worst = r#"{"interface_size":200,"text_size":900,"window":0,
        "foes":12,"audio":{"values":[0,0,0,0,0],"muted":true},
        "screen":{"tip_delay":99999,"log":"huge","swapped":7,"hidden":
        ["party","turns","target","map","goal","log","word","dock","choice","dock","?"]}}"#;
    std::fs::write(f.0.join("interface.json"), worst).unwrap();
    let mut g = game(&f.0);
    let s = &g.settings;
    assert!(s.screen.shows(Part::Choice) && s.screen.hidden.len() == Part::ALL.len() - 1);
    assert_eq!(
        (s.text_size, s.screen.tip_delay, s.screen.log),
        (150, 200, LogSize::Small)
    );
    assert_eq!(s.foes, 2);
    // The settings window needs 758 by 478 units and gets them.
    let least = (758, 478);
    g.display.pixels = (960, 540);
    assert_eq!(shown_size((960, 540), 200, least), 150);
    assert_eq!(shown_size((1920, 1080), 200, least), 150);
    assert_eq!(shown_size((1920, 1080), 200, (0, 0)), 200);
    assert_eq!(shown_size((0, 0), 100, least), 100);
    let ways: Vec<_> = g.rescues(least).iter().map(|r| r.way).collect();
    assert_eq!(ways, [Way::Parts, Way::Sound, Way::Size]);
    for way in ways {
        g.rescue(way, least);
    }
    assert!(g.rescues(least).is_empty());
    assert!(!g.settings.audio.muted && g.settings.audio.values[0] == 50);
    assert_eq!(g.settings.interface_size, 150);
    let g = again(&f.0);
    assert!(g.settings.screen.hidden.is_empty());
}

/// Four sliders at zero are as silent as the first one.
#[test]
fn silence_by_single_levels_is_named_too() {
    let f = Folder::new();
    let mut g = game(&f.0);
    let single = ["music", "dialogue", "effects", "ambience"];
    for id in single {
        assert!(g.rescues((1, 1)).is_empty());
        g.set_setting(id, 0);
    }
    let ways: Vec<_> = g.rescues((1, 1)).iter().map(|r| r.way).collect();
    assert_eq!(ways, [Way::Sound]);
    g.rescue(Way::Sound, (1, 1));
    assert!(g.rescues((1, 1)).is_empty());
    assert!(single.iter().all(|id| g.setting(id) > Some(0)));
}

/// A window too small for any size gets no button that does nothing.
#[test]
fn the_smallest_size_is_not_offered_again() {
    let f = Folder::new();
    let mut g = game(&f.0);
    let least = (2_000, 1_200);
    g.set_setting("interface_size", 120);
    assert_eq!(g.rescues(least).len(), 1);
    g.rescue(Way::Size, least);
    assert_eq!(g.setting("interface_size"), Some(80));
    assert!(g.rescues(least).is_empty());
}

/// What the keys for the size store is what the window shows, so the first
/// press back is seen.
#[test]
fn the_size_keys_stop_where_the_window_is_full() {
    let f = Folder::new();
    let mut g = game(&f.0);
    g.hud.new_screen = true;
    g.display.pixels = (1280, 720);
    for _ in 0..12 {
        g.adjust(Adjust::Scale(1));
    }
    assert_eq!(g.setting("interface_size"), Some(150));
    assert_eq!(g.note, "This window has no room for more than 150%.");
    g.adjust(Adjust::Scale(-1));
    assert_eq!(g.note, "Interface size 140%.");
    // Twice the pixels, the same room: a big screen is no reason to refuse.
    g.display.pixels = (2560, 1440);
    g.adjust(Adjust::Scale(1));
    assert_eq!(g.note, "Interface size 150%.");
}

#[test]
fn the_layout_button_of_before_keeps_taste_and_speed() {
    let f = Folder::new();
    let mut g = game(&f.0);
    for (id, v) in [
        ("show_map", 0),
        ("less_motion", 1),
        ("foes", 2),
        ("patterns", 1),
        ("interface_size", 130),
        ("text_size", 120),
        ("confirm", 1),
        ("names", 1),
    ] {
        g.set_setting(id, v);
    }
    g.adjust(Adjust::Reset);
    let taste = ["show_map", "less_motion", "foes", "patterns"].map(|id| g.setting(id).unwrap());
    assert_eq!(taste, [1, 1, 2, 1]);
    let sizes = ["interface_size", "text_size", "confirm", "names"].map(|id| g.setting(id));
    assert_eq!(sizes, [130, 120, 1, 1].map(Some));
}

/// What an older build needs is written as it knows it, and it skips the rest.
#[test]
fn an_older_build_reads_what_this_one_writes() {
    #[derive(serde::Deserialize)]
    struct Before {
        mode: Mode,
        window: usize,
        dlss: u32,
        rows: i32,
        log: bool,
        log_size: [i32; 2],
        audio: crate::gate::menu::Audio,
    }
    let f = Folder::new();
    let mut g = game(&f.0);
    for (id, v) in [("rows", 1), ("music", 40), ("show_map", 0), ("log_open", 3)] {
        g.set_setting(id, v);
    }
    saver::flush();
    let bytes = std::fs::read(f.0.join("interface.json")).unwrap();
    let old: Before = serde_json::from_slice(&bytes).unwrap();
    assert_eq!((old.mode, old.window, old.dlss), (Mode::Windowed, 1, 2));
    assert_eq!((old.rows, old.log, old.log_size), (3, true, [346, 155]));
    assert_eq!(old.audio.values[1], 40);
    let raw: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(raw["screen"]["hidden"], serde_json::json!(["map"]));
}

#[test]
fn a_full_disk_says_so_and_the_choice_still_works() {
    let f = Folder::new();
    let mut g = game(&f.0);
    let file = f.0.join("interface.json");
    std::fs::create_dir(saver::unfinished(&file)).unwrap();
    g.set_setting("rows", 2);
    g.settle_saves();
    assert!(g.display.message.starts_with("Could not save interface."));
    assert_eq!(g.setting("rows"), Some(2));
    std::fs::remove_dir(saver::unfinished(&file)).unwrap();
    g.set_setting("rows", 1);
    assert_eq!(again(&f.0).setting("rows"), Some(1));
}

/// Copies of real files: set VTM_SAVES to a folder. Only a copy is touched.
#[test]
#[ignore = "needs a folder with saves"]
fn real_settings_keep_every_value() {
    let from = PathBuf::from(std::env::var("VTM_SAVES").expect("VTM_SAVES"));
    let f = Folder::new();
    let files = ["interface.json", "controls.json"];
    let read = |dir: &Path, name: &str| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(dir.join(name)).unwrap()).unwrap()
    };
    for name in files {
        std::fs::copy(from.join(name), f.0.join(name)).unwrap();
    }
    let mut g = game(&f.0);
    let answer = g.setting("answer").unwrap();
    assert!(g.set_setting("tips", 2) && g.set_setting("answer", answer));
    assert_eq!(again(&f.0).setting("tips"), Some(2));
    let same = [
        (
            "interface.json",
            "audio double_health exploding mode window ray_tracing dlss",
        ),
        (
            "interface.json",
            "hd_textures rows scale locked cuts zoom objective log",
        ),
        ("controls.json", "reaction hotbar"),
    ];
    for (name, keys) in same {
        let (old, new) = (read(&from, name), read(&f.0, name));
        for key in keys.split(' ') {
            let (old, new) = (old.get(key), new.get(key));
            // Audio got one more line since. The old ones keep what they say.
            let same = match old.and_then(|v| v.as_object()) {
                Some(parts) => parts.iter().all(|(k, v)| new.unwrap().get(k) == Some(v)),
                None => old.is_none() || old == new,
            };
            assert!(same, "{name}: {key} {old:?} {new:?}");
        }
    }
}
