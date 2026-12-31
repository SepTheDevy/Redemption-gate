use super::super::ui::settings::tests::{Folder, game};
use super::*;
use crate::gate::{Panel, resume::SLOTS};
use change::{BIN, renamed};
use std::time::UNIX_EPOCH;

fn settled(g: &mut Gate) {
    g.settle_saves();
}
fn save(g: &mut Gate, slot: usize, name: &str) {
    g.save_as(slot, name).unwrap();
    settled(g);
}
fn order(g: &Gate) -> Vec<usize> {
    g.desk.slots.saves.iter().map(|s| s.slot).collect()
}
fn titles(g: &Gate) -> Vec<String> {
    g.desk.slots.saves.iter().map(|s| s.title()).collect()
}
/// Makes a file so many seconds old.
fn age(path: &Path, secs: u64) {
    let f = std::fs::File::options().write(true).open(path).unwrap();
    f.set_modified(UNIX_EPOCH + Duration::from_secs(2_000_000_000 - secs))
        .unwrap();
}
fn picture(g: &mut Gate, red: u8) {
    let rgb = [red, 40, 80].repeat(1920 * 1080);
    g.hand_picture(1920, 1080, rgb);
}

#[test]
fn the_list_tells_everything_about_a_save() {
    let f = Folder::new();
    let mut g = game(&f.0);
    g.tend_saves();
    settled(&mut g);
    assert!(g.desk.slots.known && g.desk.slots.saves.is_empty());
    g.campaign.played.0 = 12_340_000;
    save(&mut g, 3, "  Before   the deep\nmine ");
    g.quicksave();
    g.save(false);
    settled(&mut g);
    assert_eq!(order(&g).len(), 3);
    let s = g.desk.slots.get(3).unwrap();
    assert_eq!(
        (s.kind, s.title().as_str()),
        (Kind::Own, "Before the deep mine")
    );
    assert_eq!(s.place, "Silver Mines I");
    assert_eq!(s.chapter, "Silver Mines");
    assert_eq!(s.playing_time().unwrap(), "3 h 25 min");
    assert_eq!(s.date(SystemTime::now()), "Just now");
    assert!(s.damaged.is_none() && s.picture.is_none());
    assert_eq!(g.desk.slots.get(0).unwrap().kind, Kind::Automatic);
    assert_eq!(g.desk.slots.get(1).unwrap().kind, Kind::Quick);
    assert_eq!(g.desk.slots.free(), Some(2));
    assert_eq!(g.suggest_name(), "Silver Mines I");
}

#[test]
fn the_newest_save_comes_first_and_is_the_one_to_continue() {
    let f = Folder::new();
    let mut g = game(&f.0);
    let state = Campaign::default();
    for (slot, old) in [(0, 50), (1, 40), (2, 30), (4, 30), (5, 5), (6, 4), (8, 3)] {
        let path = f.0.join(SLOTS[slot]);
        state.save(&path).unwrap();
        age(&path, old);
    }
    std::fs::write(f.0.join(SLOTS[5]), "{ broken").unwrap();
    age(&f.0.join(SLOTS[5]), 5);
    g.tend_saves();
    settled(&mut g);
    assert_eq!(order(&g), [8, 6, 5, 2, 4, 1, 0]);
    assert!(g.desk.slots.get(5).unwrap().damaged.is_some());
    assert_eq!(g.desk.slots.newest().unwrap().slot, 2);
    g.load_slot(2).unwrap();
    assert!(g.reload.is_some());
    assert!(
        g.load_slot(5)
            .unwrap_err()
            .starts_with("Cannot load Slot 4.")
    );
}

/// The window opens with the list of before, and only changed files are read.
#[test]
fn the_list_is_kept() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "One");
    let old = g.desk.slots.saves[0].clone();
    g.refresh_slots();
    assert_eq!(titles(&g), ["One"], "at once");
    settled(&mut g);
    assert!(Arc::ptr_eq(&old, &g.desk.slots.saves[0]));
    std::fs::remove_file(f.0.join(SLOTS[2])).unwrap();
    g.refresh_slots();
    settled(&mut g);
    assert!(g.desk.slots.saves.is_empty());
}

#[test]
fn a_new_name_changes_nothing_else() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "First");
    let path = f.0.join(SLOTS[2]);
    age(&path, 100);
    g.refresh_slots();
    settled(&mut g);
    let (old, when) = (
        std::fs::read_to_string(&path).unwrap(),
        g.desk.slots.saves[0].when,
    );
    g.rename_slot(2, "The \"second\" \\ Vyšehrad").unwrap();
    assert_eq!(titles(&g), ["The \"second\" \\ Vyšehrad"], "at once");
    settled(&mut g);
    assert_eq!(titles(&g), ["The \"second\" \\ Vyšehrad"]);
    assert_eq!(g.desk.slots.saves[0].when, when);
    let new = std::fs::read_to_string(&path).unwrap();
    let rest = |s: &str| s.splitn(3, '\n').nth(2).unwrap().to_owned();
    assert_eq!(rest(&old), rest(&new));
    // Without a name it is the file of an older build again.
    g.rename_slot(2, "  ").unwrap();
    settled(&mut g);
    assert_eq!(titles(&g), ["Slot 1"]);
    let bare = std::fs::read_to_string(&path).unwrap();
    assert_eq!(bare.split_once('\n').unwrap().1, rest(&new));
    assert!(resume::read_slot(&path).unwrap().1.is_some());
}

/// Files of an older build have no name and stand in any form.
#[test]
fn any_old_save_can_get_a_name() {
    let plain = saver::bytes(&Campaign::default()).unwrap();
    let compact = serde_json::to_vec(&Campaign::default()).unwrap();
    for old in [plain, compact] {
        let new = renamed(&old, "Mine").unwrap();
        assert_eq!(read::name(&new), "Mine");
        assert_eq!(read::name(&renamed(&new, "Yours").unwrap()), "Yours");
        assert_eq!(read::name(&renamed(&new, "").unwrap()), "");
        assert!(resume::decode_slot(&new).unwrap().0 == Campaign::default());
    }
    for bad in ["", "{", "[]", "{}", "{\"name\": 3}"] {
        assert!(renamed(bad.as_bytes(), "Mine").is_err(), "{bad}");
    }
}

#[test]
fn two_saves_never_share_a_name() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "Mine");
    let taken = "Another save is called Mine. Choose a different name.";
    assert_eq!(g.save_as(3, "mine ").unwrap_err(), taken);
    save(&mut g, 3, "Other");
    assert_eq!(g.rename_slot(3, "MINE").unwrap_err(), taken);
    // Its own name may change its letters, and a save may be replaced.
    g.rename_slot(2, "MINE").unwrap();
    save(&mut g, 2, "Mine");
    assert_eq!(g.desk.slots.saves.len(), 2);
    assert_eq!(g.suggest_name(), "Silver Mines I");
    save(&mut g, 4, "Silver Mines I");
    assert_eq!(g.suggest_name(), "Silver Mines I (2)");
    for slot in [0, 1, 6, 11, PLACES, PLACES + 1] {
        assert!(g.save_as(slot, "x").is_err() && g.rename_slot(slot, "x").is_err());
    }
}

#[test]
fn a_deleted_save_comes_back_with_its_picture() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "Mine");
    picture(&mut g, 200);
    settled(&mut g);
    let bytes = std::fs::read(f.0.join(SLOTS[2])).unwrap();
    g.delete_slot(2).unwrap();
    settled(&mut g);
    assert!(g.desk.slots.saves.is_empty());
    assert_eq!(g.desk.slots.notice, "Deleted Mine.");
    // The place was used again meanwhile.
    save(&mut g, 2, "New");
    assert_eq!(g.desk.slots.get(2).unwrap().picture, None);
    let gone = g.desk.slots.deleted[0].clone();
    assert_eq!(gone.title, "Mine");
    g.restore_slot(&gone.file).unwrap();
    settled(&mut g);
    assert!(g.desk.slots.deleted.is_empty());
    assert_eq!(std::fs::read(f.0.join(SLOTS[3])).unwrap(), bytes);
    let back = g.desk.slots.get(3).unwrap();
    assert!(back.title() == "Mine" && back.picture.is_some());
    assert_eq!(g.desk.slots.get(2).unwrap().title(), "New");
    assert!(g.delete_slot(0).is_err(), "the autosave stays");
}

#[test]
fn a_deleted_save_waits_when_all_places_are_taken() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "Old");
    g.delete_slot(2).unwrap();
    save(&mut g, 2, "New");
    for n in own_places().skip(1) {
        std::fs::copy(f.0.join(file_name(2)), f.0.join(file_name(n))).unwrap();
    }
    g.refresh_slots();
    settled(&mut g);
    let file = g.desk.slots.deleted[0].file.clone();
    let no = g.restore_slot(&file).unwrap_err();
    assert_eq!(no, "All places are taken. Delete another save first.");
    settled(&mut g);
    assert_eq!(g.desk.slots.deleted.len(), 1);
    assert_eq!(g.desk.slots.saves.len(), OWN);
}

/// The first four are full, as an older build leaves them. The fifth is a save
/// like every other.
#[test]
fn there_is_room_for_more_than_four_saves() {
    let f = Folder::new();
    let mut g = game(&f.0);
    for n in 2..6 {
        save(&mut g, n, &format!("Night {n}"));
    }
    let next = g.desk.slots.free().unwrap();
    assert_eq!(file_name(next), "manual-5.json");
    assert_eq!(resume::slot_label(next), "Slot 5");
    g.campaign.willpower = 3;
    save(&mut g, next, "Night 6");
    assert_eq!(g.note, "Saved as Night 6.");
    assert_eq!(g.desk.slots.get(next).unwrap().kind, Kind::Own);
    assert_ne!(g.desk.slots.free(), Some(next));
    for n in 2..6 {
        g.delete_slot(n).unwrap();
    }
    settled(&mut g);
    assert_eq!(g.desk.slots.newest().unwrap().slot, next);
    g.rename_slot(next, "Night 7").unwrap();
    g.delete_slot(next).unwrap();
    settled(&mut g);
    assert!(!f.0.join("manual-5.json").exists());
    let file = g.desk.slots.deleted[0].file.clone();
    g.restore_slot(&file).unwrap();
    settled(&mut g);
    assert_eq!(g.desk.slots.get(next).unwrap().title(), "Night 7");
    g.load_slot(next).unwrap();
    assert_eq!(g.reload.unwrap().willpower, 3);
}

#[test]
fn every_place_has_a_file_of_its_own() {
    assert_eq!(own_places().count(), OWN);
    assert_eq!(file_name(PLACES - 1), format!("manual-{OWN}.json"));
    for n in 0..PLACES {
        assert_eq!(place_of(&file_name(n)), Some(n));
    }
    for strange in ["manual-0.json", "manual-05.json", "manual-100.json", "x"] {
        assert_eq!(place_of(strange), None, "{strange}");
    }
}

/// Everything is ordered at once, while the writer has not even begun.
#[test]
fn orders_in_a_row_are_carried_out_in_their_order() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "One");
    g.campaign.willpower = 4;
    g.save_as(2, "Two").unwrap();
    // The new name must not swallow the save that still waits.
    g.rename_slot(2, "Three").unwrap();
    g.delete_slot(2).unwrap();
    g.campaign.willpower = 5;
    g.save_as(2, "Four").unwrap();
    g.delete_slot(2).unwrap();
    settled(&mut g);
    let bin = |n: usize| {
        let file = &g.desk.slots.deleted[n].file;
        let path = f.0.join(BIN).join(file);
        resume::read_slot(&path).unwrap().0.willpower
    };
    // Both saves of the same second are still there.
    assert_eq!((bin(0), bin(1)), (5, 4));
    assert_eq!(g.desk.slots.deleted[1].title, "Three");
    assert!(g.desk.slots.saves.is_empty());
}

#[test]
fn a_fault_of_the_disk_costs_no_save() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "Mine");
    let path = f.0.join(SLOTS[2]);
    let old = std::fs::read(&path).unwrap();
    let same = || assert_eq!(std::fs::read(&path).unwrap(), old);
    // The disk takes no new file.
    let block = saver::unfinished(&path);
    std::fs::create_dir(&block).unwrap();
    g.save_as(2, "Lost").unwrap();
    settled(&mut g);
    same();
    assert!(g.desk.slots.notice.contains("The previous save is intact."));
    assert_eq!(titles(&g), ["Mine"]);
    g.rename_slot(2, "Lost").unwrap();
    settled(&mut g);
    same();
    assert!(
        g.desk
            .slots
            .notice
            .starts_with("Could not rename. The save is unchanged.")
    );
    assert_eq!(titles(&g), ["Mine"]);
    std::fs::remove_dir(&block).unwrap();
    // The folder for deleted saves cannot be made.
    std::fs::write(f.0.join(BIN), "in the way").unwrap();
    g.delete_slot(2).unwrap();
    settled(&mut g);
    same();
    assert!(
        g.desk
            .slots
            .notice
            .starts_with("Could not delete. The save is unchanged.")
    );
    assert_eq!(titles(&g), ["Mine"]);
    assert!(!g.slots_busy());
}

#[test]
fn a_picture_belongs_to_the_save_it_was_taken_for() {
    let f = Folder::new();
    let mut g = game(&f.0);
    settled(&mut g);
    assert!(!g.wants_picture());
    // The window hides the world, so its picture is taken before it opens.
    g.ask_picture();
    assert!(g.wants_picture());
    picture(&mut g, 200);
    settled(&mut g);
    g.panel = Panel::Saves;
    save(&mut g, 2, "Mine");
    settled(&mut g);
    let shot = g.desk.slots.get(2).unwrap().picture.clone().unwrap();
    assert_eq!((shot.width, shot.height), (640, 360));
    assert_eq!(&shot.rgba[..4], [200, 40, 80, 255]);
    // A quicksave takes the next picture of the world.
    g.panel = Panel::World;
    assert!(!g.wants_picture());
    g.quicksave();
    settled(&mut g);
    assert!(g.wants_picture());
    picture(&mut g, 90);
    settled(&mut g);
    assert_eq!(
        g.desk.slots.get(1).unwrap().picture.as_ref().unwrap().rgba[0],
        90
    );
    // An older build saves without a picture: the old one would be wrong.
    age(&f.0.join("manual-1.png"), 900_000_000);
    g.refresh_slots();
    settled(&mut g);
    assert_eq!(g.desk.slots.get(2).unwrap().picture, None);
}

#[test]
fn a_bad_picture_does_no_harm() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "Mine");
    let mut huge = picture::encode(&picture::shrink(4, 4, &[7; 48]).unwrap()).unwrap();
    huge[16..20].copy_from_slice(&60_000u32.to_be_bytes());
    for bytes in [&b"no picture"[..], &huge, &[]] {
        std::fs::write(f.0.join("manual-1.png"), bytes).unwrap();
        g.refresh_slots();
        settled(&mut g);
        let s = g.desk.slots.get(2).unwrap();
        assert!(s.picture.is_none() && s.damaged.is_none());
    }
    g.hand_picture(1920, 1080, vec![0; 5]);
    settled(&mut g);
    assert!(picture::shrink(0, 5, &[]).is_none());
    let wide = picture::shrink(3440, 10, &vec![9; 3440 * 30]).unwrap();
    assert_eq!((wide.width, wide.height), (640, 2));
    assert!(wide.rgba.chunks_exact(4).all(|p| p == [9, 9, 9, 255]));
}

#[test]
fn playing_time_counts_on_through_saves_and_second_tries() {
    let f = Folder::new();
    let mut g = game(&f.0);
    g.play_on(Duration::from_millis(16));
    g.play_on(Duration::from_secs(3600));
    assert_eq!(
        g.campaign.played.0, 1_016,
        "a sleeping computer does not play"
    );
    assert_eq!(g.checkpoint.played.0, 1_016);
    save(&mut g, 2, "Mine");
    let (c, q) = resume::read_slot(&f.0.join(SLOTS[2])).unwrap();
    assert!(c.played.0 >= 1_016 && q.is_some());
    // The time is no part of the state that checks compare.
    let mut longer = Campaign::default();
    longer.played = Played(5);
    assert!(longer == Campaign::default());
    let old = saver::bytes(&Campaign::default()).unwrap();
    assert!(!String::from_utf8(old.clone()).unwrap().contains("played"));
    assert!(Campaign::decode(&old).unwrap().played.is_zero());
    // The title screen does not count.
    let mut g = game(&f.0);
    g.startup = true;
    g.tend_saves();
    std::thread::sleep(Duration::from_millis(5));
    g.tend_saves();
    assert!(g.campaign.played.is_zero());
}

/// The saves of the preview can be loaded but never changed.
#[test]
fn the_saves_of_the_preview_are_only_read() {
    let f = Folder::new();
    let own = f.0.join("PragueSaves");
    let preview = f.0.join("Playtest/PragueSaves");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::create_dir_all(&preview).unwrap();
    Campaign::default().save(&preview.join(SLOTS[2])).unwrap();
    let mut g = game(&own);
    g.startup = true;
    g.open_slots();
    g.hud.browsing_playtest = true;
    g.tend_saves();
    settled(&mut g);
    assert_eq!(order(&g), [2]);
    assert!(g.rename_slot(2, "x").is_err() && g.delete_slot(2).is_err());
    g.load_slot(2).unwrap();
}

/// Copies of real saves: set VTM_SAVES to a folder. Only a copy is touched.
#[test]
#[ignore = "needs a folder with saves"]
fn real_saves_load_and_take_a_name() {
    let from = PathBuf::from(std::env::var("VTM_SAVES").expect("VTM_SAVES"));
    let f = Folder::new();
    let mut count = 0;
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let name = e.file_name().into_string().unwrap();
        let bytes = std::fs::read(e.path()).unwrap();
        std::fs::write(f.0.join(&name), &bytes).unwrap();
        let other = ["controls.json", "interface.json", "lighting.json"].contains(&name.as_str());
        if other || !name.ends_with(".json") {
            continue;
        }
        let (c, q) = resume::decode_slot(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let new = renamed(&bytes, "A name").unwrap_or_else(|e| panic!("{name}: {e}"));
        let (d, r) = resume::decode_slot(&new).unwrap();
        assert!(c == d && q.is_some() == r.is_some(), "{name}");
        count += 1;
    }
    let mut g = game(&f.0);
    g.tend_saves();
    let start = Instant::now();
    settled(&mut g);
    println!("{count} files, list in {:?}", start.elapsed());
    for s in &g.desk.slots.saves {
        println!(
            "{} {:?} {} {} {:?}",
            s.slot, s.kind, s.chapter, s.place, s.damaged
        );
        assert!(s.damaged.is_none());
    }
    assert!(count > 0);
}

/// Many checks compare the state before and after some pictures.
#[test]
fn the_clock_is_no_change_of_the_game() {
    let f = Folder::new();
    let mut g = game(&f.0);
    // Every start and every load does this before the game is made.
    g.campaign.number_goods();
    let before = g.turn_snapshot().unwrap();
    g.play_on(Duration::from_millis(16));
    assert!(g.turn_snapshot().unwrap() == before);
    g.quicksave();
    settled(&mut g);
    let path = f.0.join(SLOTS[1]);
    g.history.insert(0, "Saved turn restored.".into());
    g.play_on(Duration::from_millis(16));
    g.verify_quick_restore(&path).unwrap();
}

/// Holds the writer, so that all that follows waits in its order.
fn hold(f: &Folder) -> mpsc::Sender<()> {
    let (go, wait) = mpsc::channel();
    let _ = saver::act(&f.0.join("held"), move |_| {
        let _ = wait.recv();
        Ok(())
    });
    go
}

#[test]
fn a_list_from_before_an_order_does_not_cover_it() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "Mine");
    save(&mut g, 3, "Gone");
    let go = hold(&f);
    g.refresh_slots();
    g.tend_saves();
    g.rename_slot(2, "Ours").unwrap();
    g.delete_slot(3).unwrap();
    assert!(g.slots_busy());
    let (tx, rx) = mpsc::channel();
    let _ = saver::act(&f.0.join("held"), move |_| {
        let _ = rx.recv();
        Ok(())
    });
    go.send(()).unwrap();
    // The first list arrives while the rest still waits or is under way.
    let until = Instant::now() + Duration::from_secs(5);
    while g.desk.slots.reading.is_some() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(2));
        g.collect_slots();
        assert_eq!(titles(&g), ["Ours"]);
    }
    tx.send(()).unwrap();
    settled(&mut g);
    assert_eq!(titles(&g), ["Ours"]);
    assert!(!g.slots_busy());
}

#[test]
fn a_save_on_its_way_has_its_place_and_its_name() {
    let f = Folder::new();
    let mut g = game(&f.0);
    g.tend_saves();
    settled(&mut g);
    let go = hold(&f);
    let first = g.desk.slots.free().unwrap();
    g.save_as(first, "One").unwrap();
    assert!(g.slots_busy());
    let second = g.desk.slots.free().unwrap();
    assert_ne!(first, second);
    assert!(g.save_as(second, "one").is_err());
    g.save_as(second, "Two").unwrap();
    let s = g.desk.slots.get(second).unwrap();
    assert_eq!(
        (s.title().as_str(), s.place.as_str()),
        ("Two", "Silver Mines I")
    );
    go.send(()).unwrap();
    settled(&mut g);
    let mut all = titles(&g);
    all.sort();
    assert_eq!(all, ["One", "Two"]);
}

/// A second click before the disk has answered.
#[test]
fn nothing_can_be_ordered_twice() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "Mine");
    g.delete_slot(2).unwrap();
    assert!(g.delete_slot(2).is_err());
    settled(&mut g);
    assert_eq!(g.desk.slots.notice, "Deleted Mine.");
    let file = g.desk.slots.deleted[0].file.clone();
    let go = hold(&f);
    g.restore_slot(&file).unwrap();
    assert!(g.restore_slot(&file).is_err());
    // A new save meanwhile does not land on the one that comes back.
    let free = g.desk.slots.free().unwrap();
    g.save_as(free, "New").unwrap();
    go.send(()).unwrap();
    settled(&mut g);
    let mut all = titles(&g);
    all.sort();
    assert_eq!(all, ["Mine", "New"]);
    assert!(g.desk.slots.deleted.is_empty());
}

#[test]
fn a_save_that_comes_back_does_not_share_a_name() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "Mine");
    g.delete_slot(2).unwrap();
    save(&mut g, 2, "Mine");
    let file = g.desk.slots.deleted[0].file.clone();
    g.restore_slot(&file).unwrap();
    settled(&mut g);
    let mut all = titles(&g);
    all.sort();
    assert_eq!(all, ["Mine", "Mine (2)"]);
    // A place without a name shows its number, which may be a name as well.
    g.rename_slot(2, "Slot 3").unwrap();
    assert!(g.name_problem(4, "").is_some());
    assert!(g.name_problem(5, "").is_none());
}

/// The list knows nothing of it yet, and nobody was asked.
#[test]
fn a_save_from_elsewhere_is_not_replaced_unseen() {
    let f = Folder::new();
    let path = f.0.join(SLOTS[2]);
    Campaign::default().save(&path).unwrap();
    let old = std::fs::read(&path).unwrap();
    // Before the first list has arrived.
    let mut g = game(&f.0);
    assert!(g.save_as(2, "Lost").is_err());
    settled(&mut g);
    assert_eq!(std::fs::read(&path).unwrap(), old);
    let other = f.0.join(SLOTS[3]);
    Campaign::default().save(&other).unwrap();
    assert!(g.save_as(3, "Lost").is_err());
    settled(&mut g);
    assert_eq!(std::fs::read(&other).unwrap(), old);
    assert!(g.desk.slots.get(3).is_some());
}

#[test]
fn a_failure_is_not_covered_by_the_next_success() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "One");
    save(&mut g, 3, "Two");
    let block = saver::unfinished(&f.0.join(SLOTS[2]));
    std::fs::create_dir(&block).unwrap();
    g.rename_slot(2, "Lost").unwrap();
    g.rename_slot(3, "Good").unwrap();
    settled(&mut g);
    assert!(g.desk.slots.notice.starts_with("Could not rename."));
    std::fs::remove_dir(&block).unwrap();
}

/// The result of a save can arrive in the game that was loaded after it.
/// In the first moment of a place the hero still glows. The autosave of the
/// arrival waits for the light, a quicksave does not.
#[test]
fn the_autosave_of_an_arrival_waits_for_the_light() {
    let f = Folder::new();
    let mut g = game(&f.0);
    settled(&mut g);
    let s = &mut g.desk.slots;
    s.autosaved = Some(Instant::now());
    s.seen = Duration::ZERO;
    s.bare = vec![0];
    assert!(!g.wants_picture());
    g.desk.slots.bare.push(1);
    assert!(g.wants_picture());
    let s = &mut g.desk.slots;
    s.bare = vec![0];
    // Ten slow pictures are a long time, but the light has hardly moved.
    for _ in 0..10 {
        g.play_on(Duration::from_secs(1));
    }
    assert!(!g.wants_picture());
    for _ in 0..20 {
        g.play_on(Duration::from_secs(1));
    }
    assert!(g.wants_picture());
    // What a new save will show is the world of now, not the chosen save.
    assert!(g.desk.slots.view().is_none());
    picture(&mut g, 90);
    settled(&mut g);
    assert_eq!(g.desk.slots.view().unwrap().rgba[0], 90);
}

#[test]
fn a_loaded_game_takes_no_picture_for_the_one_before() {
    let f = Folder::new();
    let mut g = game(&f.0);
    g.save_as(2, "Mine").unwrap();
    g.quicksave();
    saver::flush();
    let mut next = game(&f.0);
    settled(&mut next);
    assert_eq!(next.desk.slots.saves.len(), 2);
    assert!(!next.wants_picture());
    next.quicksave();
    settled(&mut next);
    assert!(next.wants_picture());
}

/// The place looks free as soon as the player has deleted its save.
#[test]
fn a_save_that_could_not_be_deleted_is_not_written_over() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "Mine");
    let old = std::fs::read(f.0.join(SLOTS[2])).unwrap();
    std::fs::write(f.0.join(BIN), "in the way").unwrap();
    g.delete_slot(2).unwrap();
    assert!(g.save_as(2, "New").is_err());
    settled(&mut g);
    assert_eq!(std::fs::read(f.0.join(SLOTS[2])).unwrap(), old);
    assert_eq!(titles(&g), ["Mine"]);
}

/// Every value of a save becomes nonsense once. A panic would hide the whole
/// list, not only the bad file.
#[test]
fn nonsense_in_a_save_does_not_hide_the_others() {
    fn places(v: &serde_json::Value, at: &str, out: &mut Vec<String>) {
        let mut inside = |k: &str, v| places(v, &format!("{at}/{k}"), out);
        match v {
            serde_json::Value::Object(m) => m.iter().for_each(|(k, v)| inside(k, v)),
            serde_json::Value::Array(l) => l.iter().take(1).for_each(|v| inside("0", v)),
            _ => {}
        }
        if !at.is_empty() {
            out.push(at.to_owned());
        }
    }
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "Mine");
    let good = std::fs::read(f.0.join(SLOTS[2])).unwrap();
    let mut save: serde_json::Value = serde_json::from_slice(&good).unwrap();
    let mut all = vec![];
    places(&save, "", &mut all);
    for at in &all {
        for bad in [
            (-1).into(),
            u32::MAX.into(),
            "".into(),
            serde_json::json!([]),
        ] {
            let old = std::mem::replace(save.pointer_mut(at).unwrap(), bad);
            let bytes = save.to_string().into_bytes();
            let shown = std::panic::catch_unwind(|| read::shown(&bytes).is_ok());
            let bad = std::mem::replace(save.pointer_mut(at).unwrap(), old);
            assert!(shown.is_ok(), "{at} {bad}");
        }
    }
}

#[test]
fn a_protected_file_stays_as_it_is() {
    let f = Folder::new();
    let mut g = game(&f.0);
    save(&mut g, 2, "Mine");
    let path = f.0.join(SLOTS[2]);
    let old = std::fs::read(&path).unwrap();
    let protect = |yes| {
        let mut p = std::fs::metadata(&path).unwrap().permissions();
        p.set_readonly(yes);
        std::fs::set_permissions(&path, p).unwrap();
    };
    protect(true);
    g.save_as(2, "Lost").unwrap();
    settled(&mut g);
    let kept = std::fs::read(&path).unwrap() == old;
    protect(false);
    if cfg!(windows) {
        assert!(kept && titles(&g) == ["Mine"]);
        assert!(g.desk.slots.notice.contains("The previous save is intact."));
    }
}

#[test]
fn a_picture_is_ordered_only_when_one_is_wanted() {
    let f = Folder::new();
    let mut g = game(&f.0);
    g.tend_saves();
    settled(&mut g);
    g.panel = Panel::World;
    let image = || Some((4, 2, vec![90; 24]));
    assert!(!g.scene_arrived(None), "nothing asks for one");
    g.quicksave();
    settled(&mut g);
    assert!(g.scene_arrived(None), "the quick save has none yet");
    assert!(g.scene_arrived(None), "still on its way");
    assert!(!g.scene_arrived(image()));
    settled(&mut g);
    assert!(f.0.join(SLOTS[1]).with_extension("png").exists());
    assert!(!g.scene_arrived(None), "it has its picture");
    g.ask_picture();
    assert!(g.scene_arrived(None));
    g.panel = Panel::Menu;
    assert!(!g.scene_arrived(image()), "a picture of a menu is none");
    g.panel = Panel::World;
    assert!(g.scene_arrived(None), "it is still wanted");
}
