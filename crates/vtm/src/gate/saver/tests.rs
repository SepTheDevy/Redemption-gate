use super::super::{HERO, Kind, Unit, resume};
use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

const NEVER: Duration = Duration::from_secs(3600);

/// A folder of its own for every test, gone afterwards.
struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("vtm-saver-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn text(s: &str) -> Make {
    let bytes = s.as_bytes().to_vec();
    Box::new(move || Ok(bytes))
}
fn on_disk(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}
/// Waits without asking the writer, which would hurry it.
fn appears(path: &Path) -> bool {
    for _ in 0..500 {
        if path.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}
fn game(dir: &Path) -> Gate {
    let mut g = Gate::new(197, Campaign::default(), Some(dir.into()));
    let mut u = Unit::new(11, 32, Kind::Christof, [0.; 3], 7);
    u.f = u.kind.opponent(&g.campaign);
    g.units.push(u);
    g
}

#[test]
fn ten_quick_changes_make_one_write_and_the_newest_wins() {
    let (d, w) = (Folder::new(), Writer::new(NEVER));
    let file = d.at("autosave.json");
    for n in 0..10 {
        w.put(&file, When::Soon, text(&n.to_string()));
    }
    assert!(!file.exists());
    w.settle(&file);
    assert_eq!(on_disk(&file), "9");
    assert_eq!(w.take(&d.0).len(), 1);
}

#[test]
fn small_changes_wait_for_quiet_but_not_for_ever() {
    let start = Instant::now();
    let mut job = Job {
        path: PathBuf::new(),
        work: Box::new(|_| Ok(())),
        since: start,
        last: start,
        urgent: false,
        reply: None,
    };
    assert_eq!(job.due(QUIET), start + QUIET);
    job.last = start + Duration::from_secs(2);
    assert_eq!(job.due(QUIET), job.last + QUIET);
    job.last = start + Duration::from_secs(60);
    assert_eq!(job.due(QUIET), start + LATEST);
    job.urgent = true;
    assert_eq!(job.due(QUIET), start);

    let (d, w) = (Folder::new(), Writer::new(Duration::from_millis(30)));
    w.put(&d.at("a.json"), When::Soon, text("a"));
    assert!(appears(&d.at("a.json")));
}

#[test]
fn files_reach_the_disk_in_the_order_of_the_game() {
    let (d, w) = (Folder::new(), Writer::new(NEVER));
    let order = Arc::new(Mutex::new(Vec::new()));
    let step = |name: &'static str| -> Make {
        let order = order.clone();
        Box::new(move || {
            order.lock().unwrap().push(name);
            Ok(name.into())
        })
    };
    w.put(&d.at("autosave.json"), When::Soon, step("old autosave"));
    w.put(&d.at("finale.json"), When::Soon, step("finale"));
    w.put(&d.at("autosave.json"), When::Soon, step("autosave"));
    w.put(&d.at("interface.json"), When::Soon, step("interface"));
    // The urgent file takes along what was handed over before it.
    w.now(&d.at("quick.json"), step("quick")).unwrap();
    assert_eq!(
        *order.lock().unwrap(),
        ["finale", "autosave", "interface", "quick"]
    );
}

#[test]
fn a_newer_state_keeps_the_promise_to_write_at_once() {
    let (d, w) = (Folder::new(), Writer::new(NEVER));
    // Keeps the writer busy, so that the next two really wait.
    let (go, wait) = mpsc::channel::<()>();
    w.put(
        &d.at("first.json"),
        When::Now,
        Box::new(move || {
            let _ = wait.recv();
            Ok(vec![])
        }),
    );
    w.put(&d.at("a.json"), When::Now, text("1"));
    w.put(&d.at("a.json"), When::Soon, text("2"));
    go.send(()).unwrap();
    assert!(appears(&d.at("a.json")));
    assert_eq!(on_disk(&d.at("a.json")), "2");
}

#[test]
fn a_failed_write_keeps_the_old_file() {
    let (d, w) = (Folder::new(), Writer::new(NEVER));
    let file = d.at("manual-1.json");
    w.now(&file, text("old")).unwrap();
    // Nothing can be written beside the target.
    std::fs::create_dir(unfinished(&file)).unwrap();
    assert!(w.now(&file, text("new")).is_err());
    std::fs::remove_dir(unfinished(&file)).unwrap();
    assert!(
        w.now(&file, Box::new(|| Err("Invalid checkpoint".into())))
            .is_err()
    );
    let broken: Make = Box::new(|| panic!("expected in this test"));
    assert!(w.now(&file, broken).is_err());
    assert_eq!(on_disk(&file), "old");
    // The writer goes on afterwards, and reports a missing folder as well.
    assert!(w.now(&d.at("missing/a.json"), text("a")).is_err());
    w.now(&file, text("new")).unwrap();
    assert_eq!(on_disk(&file), "new");
    assert_eq!(std::fs::read_dir(&d.0).unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn a_locked_target_keeps_the_old_file_and_leaves_nothing_behind() {
    use std::os::windows::fs::OpenOptionsExt;
    let (d, w) = (Folder::new(), Writer::new(NEVER));
    let file = d.at("quick.json");
    w.now(&file, text("old")).unwrap();
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&file)
        .unwrap();
    assert!(w.now(&file, text("new")).is_err());
    drop(lock);
    assert_eq!(on_disk(&file), "old");
    assert_eq!(std::fs::read_dir(&d.0).unwrap().count(), 1);
}

/// Holds a file the way a virus scanner does, for longer than a blink.
#[cfg(windows)]
fn scanner(path: &Path) -> std::thread::JoinHandle<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        drop(lock);
    })
}

#[cfg(windows)]
#[test]
fn a_file_that_is_held_for_a_moment_is_still_replaced() {
    let (d, w) = (Folder::new(), Writer::new(NEVER));
    let file = d.at("quick.json");
    w.now(&file, text("old")).unwrap();
    let held = scanner(&file);
    w.now(&file, text("new")).unwrap();
    held.join().unwrap();
    assert_eq!(on_disk(&file), "new");
    // The old campaign is read before it is replaced. It is not damaged because somebody holds it.
    let file = d.at("autosave.json");
    let mut c = Campaign::default();
    c.save(&file).unwrap();
    let held = scanner(&file);
    c.double_health = !c.double_health;
    c.save(&file).unwrap();
    held.join().unwrap();
    let held = scanner(&file);
    assert_eq!(Campaign::read(&file).unwrap(), c);
    held.join().unwrap();
    assert_eq!(std::fs::read_dir(&d.0).unwrap().count(), 2);
}

#[test]
fn a_second_game_has_its_own_unfinished_file() {
    let (d, w) = (Folder::new(), Writer::new(NEVER));
    let file = d.at("autosave.json");
    let own = unfinished(&file);
    assert_eq!(own.parent(), file.parent());
    let name = own.file_name().unwrap().to_string_lossy();
    assert!(name.contains(&std::process::id().to_string()), "{name}");
    std::fs::write(d.at("autosave.tmp"), "half of the othe").unwrap();
    w.now(&file, text("whole")).unwrap();
    assert_eq!(on_disk(&file), "whole");
    assert_eq!(on_disk(&d.at("autosave.tmp")), "half of the othe");
}

#[test]
fn a_reader_waits_until_the_file_is_complete() {
    let (d, w) = (Folder::new(), Writer::new(NEVER));
    let file = d.at("quick.json");
    w.put(
        &file,
        When::Now,
        Box::new(|| {
            std::thread::sleep(Duration::from_millis(120));
            Ok(b"done".to_vec())
        }),
    );
    // The same file by another way.
    w.settle(&d.at(".").join("quick.json"));
    assert_eq!(on_disk(&file), "done");
}

#[test]
fn everything_is_on_disk_when_the_writer_goes() {
    let d = Folder::new();
    let w = Writer::new(NEVER);
    w.put(&d.at("a.json"), When::Soon, text("a"));
    w.put(&d.at("b.json"), When::Soon, text("b"));
    drop(w);
    assert_eq!(on_disk(&d.at("a.json")) + &on_disk(&d.at("b.json")), "ab");
}

#[test]
fn a_new_chapter_sends_waiting_changes_off() {
    let (d, w) = (Folder::new(), Writer::new(NEVER));
    w.put(&d.at("a.json"), When::Soon, text("a"));
    w.hurry();
    assert!(appears(&d.at("a.json")));

    let mut g = game(&d.0);
    let changes: [fn(&mut Gate); 4] = [
        |g| g.panel = Panel::Inventory,
        |g| g.panel = Panel::World,
        |g| g.rules.steps += 1,
        |g| g.phase = Phase::Player,
    ];
    for change in changes {
        let before = Beat::of(&g);
        assert!(before == Beat::of(&g));
        change(&mut g);
        assert!(before != Beat::of(&g));
    }
}

#[test]
fn the_game_saves_and_a_reader_sees_the_last_change() {
    let d = Folder::new();
    let mut g = game(&d.0);
    for n in 1..=5 {
        g.units[HERO].at = [n as f32, 2., 3.];
        g.save(false);
    }
    let read = Campaign::read(&d.at("autosave.json")).unwrap();
    assert_eq!(read, g.snapshot());
    assert_eq!(read.at, Some([5., 2., 3.]));
    g.settings.rows = 4;
    g.save_interface();
    assert_eq!(super::super::Settings::load(Some(&d.0)).rows, 4);
}

#[test]
fn the_player_is_told_how_a_save_ended() {
    let d = Folder::new();
    let mut g = game(&d.0);
    g.save(true);
    g.settle_saves();
    assert_eq!(g.note, "Quicksave written.");
    assert!(resume::read_slot(&d.at("quick.json")).unwrap().1.is_some());

    let old = std::fs::read(d.at("quick.json")).unwrap();
    std::fs::create_dir(unfinished(&d.at("quick.json"))).unwrap();
    std::fs::create_dir(unfinished(&d.at("autosave.json"))).unwrap();
    g.units[HERO].at = [9.; 3];
    g.save(true);
    g.settle_saves();
    assert!(
        g.note
            .starts_with("Quicksave failed. The previous save is intact. "),
        "{}",
        g.note
    );
    assert_eq!(std::fs::read(d.at("quick.json")).unwrap(), old);
    g.save(false);
    g.settle_saves();
    assert!(g.note.starts_with("Save failed. "), "{}", g.note);
}

#[test]
fn a_manual_slot_shows_its_result() {
    let d = Folder::new();
    let mut g = game(&d.0);
    g.panel = Panel::Saves;
    g.open_slots();
    let write = super::super::Action::WriteSlot(2);
    g.use_slot(2, write);
    assert_eq!(g.hud.slot_message, "Saving Slot 1.");
    assert!(g.hud.slots[2].loadable);
    let promised = g.hud.slots[2].detail.clone();
    g.settle_saves();
    assert_eq!(
        g.hud.slot_message,
        "Slot 1 saved. Your quicksave is unchanged."
    );
    g.list_slots();
    assert_eq!(g.hud.slots[2].detail, promised);

    std::fs::create_dir(unfinished(&d.at("manual-2.json"))).unwrap();
    g.use_slot(3, super::super::Action::WriteSlot(3));
    g.settle_saves();
    assert!(g.hud.slot_message.starts_with("Could not save Slot 2. "));
    assert!(!g.hud.slots[3].occupied);
}

#[test]
fn a_damaged_old_file_is_set_aside_before_it_is_replaced() {
    let d = Folder::new();
    let file = d.at("autosave.json");
    std::fs::write(&file, b"{ half").unwrap();
    Campaign::default().save_soon(&file);
    assert_eq!(Campaign::read(&file).unwrap(), Campaign::default());
    let kept = std::fs::read_dir(&d.0)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().contains("unreadable-"))
        .unwrap();
    assert_eq!(on_disk(&kept), "{ half");
}

/// The writer runs out of space in the middle of a file.
#[test]
fn a_full_disk_keeps_the_old_file_and_leaves_nothing_behind() {
    let d = Folder::new();
    let file = d.at("autosave.json");
    std::fs::write(&file, b"old").unwrap();
    let full = replace_by(&file, |mut f| {
        f.write_all(b"ha")?;
        Err(std::io::ErrorKind::StorageFull.into())
    });
    assert!(full.is_err());
    assert_eq!(on_disk(&file), "old");
    assert_eq!(std::fs::read_dir(&d.0).unwrap().count(), 1);
}

fn world() -> super::super::Handle {
    super::super::Handle(crate::live::Live::new(Default::default()))
}

#[test]
fn leaving_waits_for_the_writer_and_asks_when_it_failed() {
    use super::super::Action;
    let (d, h) = (Folder::new(), world());
    let mut g = game(&d.0);
    let file = d.at("autosave.json");
    g.units[HERO].at = [4., 5., 6.];
    g.act(&h, Action::Exit);
    assert!(g.exit);
    // Read past the writer: the file was there before the game let go.
    let saved = Campaign::decode(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved.at, Some([4., 5., 6.]));

    let old = std::fs::read(&file).unwrap();
    std::fs::create_dir(unfinished(&file)).unwrap();
    g.exit = false;
    g.units[HERO].at = [7., 8., 9.];
    g.act(&h, Action::Exit);
    assert!(!g.exit && g.unsaved && g.panel == Panel::Quit);
    assert_eq!(std::fs::read(&file).unwrap(), old);
    // Leaving works again as soon as the disk does.
    std::fs::remove_dir(unfinished(&file)).unwrap();
    g.menu.clear();
    g.act(&h, Action::Exit);
    assert!(g.exit && !g.unsaved);
}

/// The next place starts with a new game state. It must still tell the player
/// that the last file of the old place did not reach the disk.
#[test]
fn a_write_error_during_a_change_of_place_is_told_in_the_new_one() {
    let d = Folder::new();
    let mut g = game(&d.0);
    let file = d.at("autosave.json");
    std::fs::create_dir(unfinished(&file)).unwrap();
    g.save(false);
    drop(g);
    let mut g = game(&d.0);
    g.settle_saves();
    assert!(g.unsaved);
    assert!(g.note.starts_with("Save failed. "), "{}", g.note);
    std::fs::remove_dir(unfinished(&file)).unwrap();
    g.save(false);
    g.settle_saves();
    assert!(!g.unsaved);
}

/// A state that cannot be saved must not push a good one out of the queue.
#[test]
fn a_refused_state_does_not_replace_a_good_one_that_still_waits() {
    let d = Folder::new();
    let mut g = game(&d.0);
    g.units[HERO].at = [1., 2., 3.];
    g.save(false);
    g.campaign.willpower = 200;
    g.units[HERO].at = [9.; 3];
    g.save(false);
    assert!(g.unsaved);
    assert_eq!(g.note, "Save failed. Your last save is kept.");
    g.message("Something else.");
    g.save(false);
    assert_eq!(g.note, "Something else.", "told once");
    let kept = Campaign::read(&d.at("autosave.json")).unwrap();
    assert_eq!(kept.at, Some([1., 2., 3.]));
}

fn median(mut run: impl FnMut()) -> f64 {
    let mut all: Vec<f64> = (0..61)
        .map(|_| {
            let t = Instant::now();
            run();
            t.elapsed().as_secs_f64() * 1000.
        })
        .collect();
    all.sort_by(f64::total_cmp);
    all[all.len() / 2]
}
/// How a file was written before there was a writer.
fn direct(path: &Path, state: &impl Serialize) {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes(state).unwrap()).unwrap();
    std::fs::rename(tmp, path).unwrap();
}

/// VTM_SAVES names a folder of real saves. Only copies are used.
#[test]
#[ignore = "needs a folder of real saves"]
fn real_saves_load_and_cost_little_time() {
    let from = PathBuf::from(std::env::var_os("VTM_SAVES").expect("VTM_SAVES"));
    let d = Folder::new();
    let mut largest: Option<(usize, Campaign)> = None;
    for name in resume::SLOTS {
        let Ok(old) = std::fs::read(from.join(name)) else {
            continue;
        };
        std::fs::write(d.at(name), &old).unwrap();
        let (c, turn) = resume::read_slot(&d.at(name)).unwrap();
        c.save(&d.at("again.json")).unwrap();
        assert_eq!(Campaign::read(&d.at("again.json")).unwrap(), c);
        let size = bytes(&c).unwrap().len();
        println!("{name}: {} bytes, campaign {size}", old.len());
        if let Some(turn) = turn {
            let ms = median(|| direct(&d.at("turn.json"), &turn));
            println!("Writing this turn, now off the main thread: {ms:.3} ms.");
        }
        if largest.as_ref().is_none_or(|(n, _)| *n < size) {
            largest = Some((size, c));
        }
    }
    let (size, c) = largest.expect("a save");
    let mut g = game(&d.0);
    g.campaign = c;
    let file = d.at("autosave.json");
    direct(&file, &g.snapshot());
    let before = median(|| {
        let s = g.snapshot();
        g.checkpoint = s.clone();
        assert!(s.valid());
        assert!(file.exists() && Campaign::decode(&std::fs::read(&file).unwrap()).is_ok());
        direct(&file, &s);
    });
    let copy = median(|| drop(std::hint::black_box(g.snapshot())));
    let after = median(|| g.save(false));
    let to_disk = median(|| {
        g.save(false);
        flush();
    });
    println!(
        "Autosave of {size} bytes on the main thread: {before:.3} ms before, {after:.3} ms now ({copy:.3} ms for one copy). Change to disk {to_disk:.3} ms."
    );
    // The test stage holds the hero alone. A larger party has no turn on it.
    if g.capture_turn().is_err() {
        return println!("No quicksave of this party without its place.");
    }
    let quick = d.at("quick.json");
    let before = median(|| direct(&quick, &g.capture_turn().unwrap()));
    let after = median(|| g.quicksave());
    flush();
    println!(
        "Quicksave of {} bytes: {before:.3} ms before, {after:.3} ms now.",
        std::fs::metadata(&quick).unwrap().len()
    );
}
