//! Saves, help and the hints with the real hand.
use super::album::{Shot, album, fits};
use super::*;
use crate::gate::ui::check::stage::Fill;
use crate::gate::ui::spot::List;
use crate::gate::{
    Phase,
    resume::{PREVIOUS, SLOTS},
    slots::Kind as Origin,
    ui::{
        settings::tests::{Folder, game},
        windows::parts::{help as saves_help, saves},
    },
};

const WINDOW: Win = Win::Saves;
fn knob(n: u16) -> Id {
    Id::Button(Button::Other(n))
}
const NEW: Id = Id::Button(Button::Other(7500));
const LOAD: Id = Id::Button(Button::Other(7510));
const OVER: Id = Id::Button(Button::Other(7511));
const RENAME: Id = Id::Button(Button::Other(7512));
const DELETE: Id = Id::Button(Button::Other(7513));
const BACK: Id = Id::Button(Button::Other(7514));
const KEEP: Id = Id::Button(Button::Other(7515));
const DROP: Id = Id::Button(Button::Other(7516));
const QUICK: u16 = 7503;
const DELETED: u16 = 7505;

fn row(slot: u32) -> Id {
    Id::Row(List::Saves, slot)
}
fn state(t: &Table) -> &saves::State {
    &t.g.ui.screen.windows.saves
}
/// The place in the list each shown row has, from above.
fn shown(t: &Table) -> Vec<u32> {
    let mut rows: Vec<(f32, u32)> =
        t.g.ui
            .spots
            .iter()
            .filter_map(|s| match s.id {
                Id::Row(List::Saves, n) if n < 1000 => Some((s.rect[1], n)),
                _ => None,
            })
            .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|r| r.1).collect()
}
fn has(t: &Table, id: Id) -> bool {
    t.g.ui.spots.iter().any(|s| s.id == id)
}
fn off(t: &Table, id: Id) -> bool {
    t.spot(id).off.is_some()
}
fn title_of(t: &Table, slot: usize) -> String {
    t.g.desk.slots.get(slot).unwrap().title()
}
fn file(f: &Folder, slot: usize) -> std::path::PathBuf {
    f.0.join(SLOTS[slot])
}
fn age(f: &Folder, slot: usize, secs: u64) {
    let file = std::fs::File::options()
        .write(true)
        .open(file(f, slot))
        .unwrap();
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(secs);
    file.set_modified(then).unwrap();
}

/// A game with saves in a folder of its own: a named one (slot 3), a quick one
/// and the automatic one, the autosave the oldest.
fn kept(t: &mut Table, f: &Folder) {
    t.g.campaign.played.0 = 12_340_000;
    t.g.save_as(3, "Before the deep mine").unwrap();
    t.g.settle_saves();
    t.g.quicksave();
    t.g.settle_saves();
    t.g.save(false);
    t.g.settle_saves();
    age(f, 3, 60);
    age(f, 1, 120);
    age(f, 0, 3600);
}
/// A table with a game that can be saved, which the game of a stage cannot.
fn plain() -> (Table, Folder) {
    let f = Folder::new();
    let mut t = Table::new("world");
    let mut g = game(&f.0);
    g.settings.locked = true;
    // The table counts its pointer in this picture.
    g.display.pixels = SCREEN;
    g.hud.new_screen = true;
    g.hud.views.visible = vec![true; g.units.len()];
    t.g = g;
    t.frame();
    t.frame();
    (t, f)
}
fn table() -> (Table, Folder) {
    let (mut t, f) = plain();
    kept(&mut t, &f);
    (t, f)
}
/// What a key or a row for the saves does. The way through the pause menu
/// has its own test beside the menus.
fn open(t: &mut Table) {
    let h = t.h.clone();
    t.g.act(&h, Action::Open(Panel::Saves));
    t.wait(400);
    assert!(t.g.ui.windows.open(WINDOW), "{}", t.g.note);
    assert_eq!(t.g.panel, Panel::World, "the old window stays away");
}
fn opened() -> (Table, Folder) {
    let (mut t, f) = table();
    open(&mut t);
    done(&mut t);
    (t, f)
}
/// The work of the writer is done and in the picture.
fn done(t: &mut Table) {
    t.g.settle_saves();
    t.g.settle_slots();
    t.wait(100);
}

#[test]
fn the_list_shows_the_newest_first_and_the_newest_is_chosen() {
    let (mut t, _f) = opened();
    assert_eq!(shown(&t), [3, 1, 0]);
    assert!(has(&t, LOAD) && !off(&t, LOAD));
    assert_eq!(state(&t).chosen, None);
    // The kinds are told apart by their filters.
    t.click(knob(QUICK));
    assert_eq!(shown(&t), [1]);
    t.key(Dik::LEFT);
    assert_eq!(state(&t).filter, saves::Filter::Own);
    assert_eq!(shown(&t), [3]);
    t.key(Dik::LEFT);
    assert_eq!(shown(&t), [3, 1, 0]);
    t.key(Dik::RIGHT);
    t.key(Dik::RIGHT);
    t.key(Dik::RIGHT);
    assert_eq!(state(&t).filter, saves::Filter::Automatic);
    assert_eq!(shown(&t), [0]);
    t.key(Dik::ESCAPE);
    assert!(!t.g.ui.windows.open(WINDOW) && t.g.world_runs());
}

#[test]
fn keys_move_the_choice() {
    let (mut t, _f) = opened();
    for (key, slot) in [
        (Dik::DOWN, 1),
        (Dik::DOWN, 0),
        (Dik::DOWN, 0),
        (Dik::UP, 1),
        (Dik::HOME, 3),
        (Dik::END, 0),
    ] {
        t.key(key);
        assert_eq!(state(&t).chosen, Some(slot), "{key:?}");
    }
    // The autosave belongs to the running game.
    assert!(off(&t, DELETE) && off(&t, RENAME) && off(&t, OVER) && !off(&t, LOAD));
    t.key(Dik::DELETE);
    t.wait(100);
    assert!(t.g.ui.ask.is_none());
}

/// Someone of another chapter is not in the world, so the window asks for him.
#[test]
fn a_save_asks_for_the_faces_it_shows() {
    let (mut t, _f) = table();
    assert_eq!(saves::faces(&t.g), None);
    open(&mut t);
    assert_eq!(saves::faces(&t.g), Some(crate::gate::Person::Christof));
}

#[test]
fn a_new_save_is_named_in_the_first_row() {
    let (mut t, f) = opened();
    t.click(NEW);
    assert_eq!(t.g.ui.focus, Some(Field::Search(WINDOW)));
    let suggested = t.g.ui.search(WINDOW).text();
    assert_eq!(suggested, t.g.suggest_name());
    for (dik, text) in [(Dik::A, "a"), (Dik::B, "b"), (Dik::C, "c")] {
        t.letter(dik, text);
    }
    // Esc only ends the name.
    t.key(Dik::ESCAPE);
    assert!(t.g.ui.windows.open(WINDOW) && state(&t).edit.is_none());
    assert!(!file(&f, 2).exists());
    t.key(Dik::N);
    for (dik, text) in [(Dik::A, "a"), (Dik::B, "b"), (Dik::C, "c")] {
        t.letter(dik, text);
    }
    t.key(Dik::RETURN);
    done(&mut t);
    assert!(file(&f, 2).exists());
    assert_eq!(title_of(&t, 2), "abc");
    assert_eq!(shown(&t)[0], 2);
    assert_eq!(state(&t).chosen, Some(2));
    assert_eq!(t.g.ui.focus, None);
    t.key(Dik::ESCAPE);
    assert!(!t.g.ui.windows.open(WINDOW));
}

#[test]
fn a_name_that_is_taken_cannot_be_kept() {
    let (mut t, f) = opened();
    t.click(NEW);
    *t.g.ui.search(WINDOW) = crate::gate::ui::field::Entry::new("Before the deep mine", 40);
    t.wait(100);
    assert!(off(&t, KEEP));
    t.key(Dik::RETURN);
    done(&mut t);
    assert!(!file(&f, 2).exists());
    assert!(state(&t).said.is_some(), "the reason is said");
    t.click(DROP);
    assert!(state(&t).edit.is_none() && t.g.ui.windows.open(WINDOW));
}

#[test]
fn a_save_gets_a_new_name_in_its_row() {
    let (mut t, _f) = opened();
    t.click(RENAME);
    assert_eq!(t.g.ui.search(WINDOW).text(), "Before the deep mine");
    t.letter(Dik::X, "x");
    t.click(KEEP);
    done(&mut t);
    assert_eq!(title_of(&t, 3), "x");
    // The quicksave names itself.
    t.click(row(1));
    assert!(off(&t, RENAME));
    t.key(Dik::F2);
    t.wait(100);
    assert!(state(&t).edit.is_none());
}

#[test]
fn saving_over_and_deleting_ask_first() {
    let (mut t, f) = opened();
    t.g.campaign.played.0 = 90_000_000;
    let before = std::fs::read(file(&f, 3)).unwrap();
    t.click(OVER);
    assert!(t.g.ui.ask.is_some());
    t.key(Dik::ESCAPE);
    assert!(t.g.ui.ask.is_none() && t.g.ui.windows.open(WINDOW));
    done(&mut t);
    assert_eq!(std::fs::read(file(&f, 3)).unwrap(), before);
    t.key(Dik::O);
    t.key(Dik::RETURN);
    done(&mut t);
    assert_ne!(std::fs::read(file(&f, 3)).unwrap(), before);
    assert_eq!(title_of(&t, 3), "Before the deep mine", "the name stays");

    t.click(DELETE);
    t.key(Dik::ESCAPE);
    done(&mut t);
    assert!(file(&f, 3).exists());
    t.key(Dik::DELETE);
    t.key(Dik::RETURN);
    done(&mut t);
    assert!(!file(&f, 3).exists());
    assert_eq!(shown(&t), [1, 0]);
    // And it comes back.
    t.click(knob(DELETED));
    assert!(has(&t, row(1000)));
    t.click(BACK);
    done(&mut t);
    assert!(file(&f, 3).exists());
}

#[test]
fn double_click_loads_after_asking() {
    let (mut t, _f) = opened();
    t.over(row(3));
    t.push(LEFT);
    t.push(LEFT);
    assert!(t.g.ui.ask.is_some(), "what was done since is lost");
    t.key(Dik::ESCAPE);
    done(&mut t);
    assert!(t.g.reload.is_none());
    t.key(Dik::RETURN);
    assert!(t.g.ui.ask.is_some());
    t.key(Dik::RETURN);
    assert_eq!(state(&t).loading.map(|l| l.0), Some(3), "said at once");
    t.wait(100);
    assert!(t.g.reload.is_some());
}

/// Nothing is lost after a defeat, so nothing is asked.
#[test]
fn after_a_defeat_it_loads_without_asking() {
    let (mut t, _f) = table();
    t.g.phase = Phase::Defeat;
    open(&mut t);
    assert!(off(&t, NEW) && off(&t, OVER));
    t.key(Dik::RETURN);
    assert!(t.g.ui.ask.is_none());
    t.wait(100);
    assert!(t.g.reload.is_some());
}

#[test]
fn a_damaged_save_stays_and_says_why() {
    let (mut t, f) = table();
    std::fs::write(file(&f, 4), "{ broken").unwrap();
    open(&mut t);
    done(&mut t);
    assert_eq!(shown(&t)[0], 4);
    assert!(off(&t, LOAD) && off(&t, RENAME) && !off(&t, DELETE));
    t.over(row(4));
    t.push(LEFT);
    t.push(LEFT);
    done(&mut t);
    assert!(t.g.ui.ask.is_none() && t.g.reload.is_none());
    t.wait(DOUBLE as u32);
    t.menu(row(4));
    let menu = t.g.ui.menu.as_ref().expect("a menu");
    let load = menu.rows.iter().find(|r| r.text == "Load").unwrap();
    assert!(load.off.is_some());
    t.key(Dik::ESCAPE);
    assert!(t.g.ui.windows.open(WINDOW));
}

#[test]
fn the_menu_of_a_row_has_everything() {
    let (mut t, f) = opened();
    t.menu(row(1));
    let menu = t.g.ui.menu.as_ref().expect("a menu");
    let words: Vec<&str> = menu.rows.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(words, ["Load", "Save over it", "Rename", "Delete"]);
    let delete = menu.rows.iter().position(|r| r.text == "Delete").unwrap();
    t.click(Id::Menu(0, delete as u8));
    assert!(t.g.ui.ask.is_some());
    t.key(Dik::RETURN);
    done(&mut t);
    assert!(!file(&f, 1).exists());
}

#[test]
fn saving_waits_for_the_next_decision() {
    let (mut t, _f) = table();
    t.g.phase = Phase::Enemy;
    open(&mut t);
    assert!(off(&t, NEW) && off(&t, OVER) && !off(&t, LOAD));
    t.key(Dik::N);
    t.wait(100);
    assert!(state(&t).edit.is_none());
}

/// The window keeps its place and choice over closing.
#[test]
fn the_choice_survives_closing() {
    let (mut t, _f) = opened();
    t.click(row(1));
    t.key(Dik::ESCAPE);
    assert!(!t.g.ui.windows.open(WINDOW));
    open(&mut t);
    assert_eq!(state(&t).chosen, Some(1));
}

/// From the title the window only loads. The title of the new screen is not
/// there yet, so until then the old window stands there.
#[test]
fn from_the_title_it_only_loads() {
    let (mut t, _f) = table();
    t.g.startup = true;
    t.g.panel = Panel::Start;
    t.frame();
    t.frame();
    if crate::gate::ui::windows::parts::menus::READY {
        t.g.ui.windows.show(WINDOW, 0, t.g.ui.wire.now);
        t.wait(400);
        assert!(has(&t, LOAD));
        for gone in [NEW, OVER, RENAME, DELETE] {
            assert!(!has(&t, gone));
        }
        t.key(Dik::RETURN);
        assert!(t.g.ui.ask.is_none(), "there is nothing to lose");
    } else {
        t.click(Id::Act(Action::Open(Panel::Saves)));
        assert_eq!(t.g.panel, Panel::Saves);
        assert!(!t.g.ui.windows.open(WINDOW));
    }
}

#[test]
fn a_kind_without_saves_says_so() {
    let (mut t, _f) = plain();
    open(&mut t);
    assert!(shown(&t).is_empty() && !has(&t, LOAD) && has(&t, NEW));
    assert!(t.g.desk.slots.saves.iter().all(|s| s.kind != Origin::Quick));
    t.key(Dik::RETURN);
    t.key(Dik::DELETE);
    t.wait(100);
    assert!(t.g.ui.ask.is_none() && t.g.reload.is_none());
}

// Help and the hints.

const HELP: Win = Win::Help;
const CROSS: Id = Id::Button(Button::Other(7900));
const LINE: Id = Id::Button(Button::Other(7901));
const KEYS_TAB: Id = Id::Button(Button::Other(7902));
const SWITCH: Id = Id::Button(Button::Other(7903));
const AGAIN: Id = Id::Button(Button::Other(7904));
const HINTS: [&str; 19] = [
    "walk", "cones", "sneak", "turns", "party", "attack", "dice", "next", "end", "swap", "heal",
    "names", "log", "leader", "camera", "journal", "map", "grapple", "feed",
];

/// What the help window writes, line by line.
fn words(t: &mut Table) -> Vec<String> {
    let said = crate::gate::ui::look::words::listen(|| t.frame());
    let help = said.into_iter().filter(|s| s.on == Surface::Win(HELP));
    help.map(|s| s.whole).collect()
}
fn says(t: &mut Table, part: &str) -> bool {
    words(t).iter().any(|w| w.contains(part))
}
fn hint(t: &Table) -> Option<&'static str> {
    t.g.ui.screen.windows.help.hint.as_ref().map(|s| s.id)
}
/// All hints but these are done already.
fn but(t: &mut Table, left: &[&str]) {
    let all = HINTS.iter().copied().chain(["bag", "save"]);
    for id in all.filter(|id| !left.contains(id)) {
        t.g.learn(id);
    }
}
fn helped() -> (Table, Folder) {
    let (mut t, f) = plain();
    t.key(Dik::F12);
    t.wait(400);
    assert!(t.g.ui.windows.open(HELP), "{}", t.g.note);
    (t, f)
}

#[test]
fn no_line_of_the_help_is_cut_short() {
    let (mut t, _f) = helped();
    let said = crate::gate::ui::look::words::listen(|| t.frame());
    let cut: Vec<_> = said
        .iter()
        .filter(|s| s.on == Surface::Win(HELP) && !s.clipped && s.shown != s.whole)
        .collect();
    assert!(said.iter().any(|s| s.whole.contains("turn by turn")));
    assert!(
        cut.is_empty(),
        "{:?}",
        cut.iter().map(|s| &s.shown).collect::<Vec<_>>()
    );
}

#[test]
fn over_the_start_picture_the_help_stands_in_the_middle() {
    let (mut t, _f) = helped();
    let mid = |t: &Table| {
        let [x, _, w, _] = t.g.ui.windows.place(HELP);
        (x + w / 2. - t.g.ui.windows.area[0] / 2.).abs()
    };
    assert!(mid(&t) > 1., "the party keeps its place in a game");
    t.g.startup = true;
    t.wait(400);
    assert!(mid(&t) <= 1.);
}

#[test]
fn f12_opens_the_help_and_puts_it_away() {
    let (mut t, _f) = helped();
    assert_eq!(t.g.panel, Panel::World);
    assert!(t.g.world_runs(), "looking something up stops nothing");
    t.key(Dik::F12);
    t.wait(400);
    assert!(!t.g.ui.windows.open(HELP));
    t.key(Dik::F12);
    t.wait(400);
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert!(!t.g.ui.windows.open(HELP));
    assert_eq!(t.g.panel, Panel::World, "Esc closed the help and no more");
    // The cross closes it too.
    t.key(Dik::F12);
    t.wait(400);
    t.click(Id::Close(HELP));
    t.wait(400);
    assert!(!t.g.ui.windows.open(HELP));
}

#[test]
fn f12_kept_by_the_input_layer_opens_the_help_and_ctrl_f12_stays() {
    let (mut t, _f) = plain();
    assert!(t.g.take_f12());
    t.wait(400);
    assert!(t.g.ui.windows.open(HELP));
    assert!(t.g.take_f12());
    t.wait(400);
    assert!(!t.g.ui.windows.open(HELP));
    t.chord(Dik::LCONTROL, Dik::F12);
    t.input.inject(
        Injection::Key {
            dik: Dik::LCONTROL,
            down: true,
        },
        t.now,
    );
    t.frame();
    assert!(!t.g.take_f12(), "the overlay of the program keeps it");
    t.wait(400);
    assert!(!t.g.ui.windows.open(HELP));
    t.g.hud.new_screen = false;
    assert!(!t.g.take_f12(), "the old screen knows no help");
}

#[test]
fn the_help_shows_what_to_press_and_searches() {
    let (mut t, _f) = helped();
    for part in [
        "Walking and looking",
        "Bag and trade",
        "Fighting",
        "Windows and saving",
        "Home",
        "New hints",
    ] {
        assert!(says(&mut t, part), "{part}: {:?}", words(&mut t));
    }
    let done = format!("1 of {} hints done", saves_help::done(&t.g).1);
    assert!(!says(&mut t, "hints done"), "nothing to count yet");
    t.g.learn("walk");
    assert!(says(&mut t, &done));
    t.chord(Dik::LCONTROL, Dik::F);
    assert_eq!(t.g.ui.focus, Some(Field::Search(HELP)));
    for (dik, c) in [(Dik::S, "s"), (Dik::A, "a"), (Dik::V, "v"), (Dik::E, "e")] {
        t.letter(dik, c);
    }
    assert!(says(&mut t, "F5"), "{:?}", words(&mut t));
    for _ in 0..4 {
        t.key(Dik::BACK);
        t.input.inject(Injection::Char(8), t.now);
        t.frame();
    }
    for (dik, c) in [(Dik::S, "s"), (Dik::T, "t"), (Dik::A, "a"), (Dik::C, "c")] {
        t.letter(dik, c);
    }
    assert!(says(&mut t, "part of a stack"));
    assert!(!says(&mut t, "Walking and looking"));
    for (dik, c) in [(Dik::Q, "q"), (Dik::Q, "q")] {
        t.letter(dik, c);
    }
    assert!(says(&mut t, "Nothing found."));
    // Esc first leaves the line, then the window.
    t.key(Dik::ESCAPE);
    t.wait(100);
    assert!(t.g.ui.windows.open(HELP) && t.g.ui.focus.is_none());
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert!(!t.g.ui.windows.open(HELP));
}

#[test]
fn the_keys_page_is_one_click_away_and_the_switch_turns_hints_off() {
    let (mut t, _f) = helped();
    assert!(off(&t, AGAIN), "nothing was seen yet");
    t.g.learn("walk");
    t.wait(50);
    assert!(!off(&t, AGAIN));
    t.click(SWITCH);
    t.wait(50);
    assert!(!t.g.settings.taste.hints);
    t.click(SWITCH);
    t.wait(50);
    assert!(t.g.settings.taste.hints);
    t.click(AGAIN);
    t.wait(50);
    assert!(!t.g.hint_learned("walk"));
    t.click(KEYS_TAB);
    t.wait(400);
    assert!(!t.g.ui.windows.open(HELP));
    assert!(t.g.panel == Panel::Keys || t.g.ui.windows.open(Win::Settings));
}

#[test]
fn a_hint_stands_on_the_screen_until_it_is_clicked_away() {
    for id in [CROSS, LINE] {
        let (mut t, _f) = plain();
        assert_eq!(hint(&t), None);
        t.wait(1600);
        assert_eq!(hint(&t), Some("walk"));
        assert!(has(&t, CROSS) && has(&t, LINE));
        // The open help page marks it in its list, no line lies beside it.
        t.key(Dik::F12);
        t.wait(400);
        assert!(!has(&t, LINE));
        t.key(Dik::F12);
        t.wait(400);
        // Under any other window it waits.
        assert!(t.g.pass_on(Panel::Saves, false));
        t.wait(400);
        assert!(t.g.ui.windows.any() && !has(&t, LINE));
        t.key(Dik::ESCAPE);
        t.wait(400);
        assert_eq!(hint(&t), Some("walk"), "it waited");
        t.click(id);
        t.wait(100);
        assert_eq!(hint(&t), None);
        assert!(!has(&t, LINE));
        assert!(t.g.hint_learned("walk"), "each comes once");
    }
}

#[test]
fn a_hint_goes_when_the_player_has_done_it() {
    let (mut t, _f) = plain();
    but(&mut t, &["bag"]);
    t.g.campaign.played.0 = 5 * 60_000;
    t.wait(2000);
    assert_eq!(hint(&t), Some("bag"), "{}", t.g.note);
    t.key(Dik::I);
    t.wait(400);
    t.key(Dik::ESCAPE);
    t.wait(1600);
    assert_eq!(hint(&t), None);
    assert!(t.g.hint_learned("bag"));

    let (mut t, _f) = plain();
    but(&mut t, &["save"]);
    t.g.campaign.played.0 = 9 * 60_000;
    t.wait(2000);
    assert_eq!(hint(&t), Some("save"), "{}", t.g.note);
    t.key(Dik::F5);
    t.g.settle_saves();
    t.wait(1600);
    assert_eq!(hint(&t), None);
}

#[test]
fn the_end_turn_prompt_leaves_the_feeding_lesson_visible() {
    use crate::gate::ui::screen::place::Part;
    for (size, scale) in [((1280, 720), 100), ((1920, 1080), 125)] {
        let mut t = Table::shaped("world fight", Fill::Plain, (size, scale), |_| {});
        t.g.ui.wire.probe = None;
        but(&mut t, &["end"]);
        t.g.units[0].acted = true;
        t.g.note.clear();
        t.wait(2000);
        assert_eq!(hint(&t), Some("end"));
        let [x, y, w, h] = t.spot(LINE).rect;
        let [a, b, c, d] = t.g.arranged(size).at(Part::Log).rect;
        assert!(
            x + w <= a || x >= a + c || y + h <= b || y >= b + d,
            "hint covers the log at {size:?}, {scale}%"
        );
    }
}

#[test]
fn in_a_fight_the_line_leaves_the_foes_free() {
    let mut t = Table::fight();
    t.g.ui.wire.probe = None;
    but(&mut t, &["attack"]);
    t.wait(2000);
    assert_eq!(hint(&t), Some("attack"), "{}", t.g.note);
    let line = t.spot(LINE).rect;
    let foes: Vec<_> = (t.g.team()..t.g.units.len()).collect();
    for s in &t.g.ui.spots {
        let foe = matches!(s.id, Id::Actor(n) if foes.contains(&(n as usize)));
        let [a, b, c, d] = s.rect;
        let [x, y, w, h] = line;
        assert!(
            !(foe && a < x + w && x < a + c && b < y + h && y < b + d),
            "{:?} lies under the line",
            s.id
        );
    }
    let (_, at) = t.foe();
    t.to(at);
    t.button(MouseButton::Right, true);
    t.button(MouseButton::Right, false);
    t.wait(400);
    assert!(t.g.hint_learned("attack"));
    assert_eq!(hint(&t), None);
}

// Pictures, and the check of every shape and size.

thread_local! {
    /// The folders of the pictures, gone with the thread.
    static KEPT: std::cell::RefCell<Vec<Folder>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// A night scene of its own for each save, so the rows can be told apart.
fn scene(hue: u32) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(640 * 400 * 3);
    for y in 0..400u32 {
        for x in 0..640u32 {
            let sky = (400 - y) / 8;
            let house = y > 150 + (x / 80 * 37 + hue * 53) % 120;
            let lit =
                house && x % 40 > 26 && y % 46 > 30 && (x / 40 + y / 46 + hue).is_multiple_of(4);
            let c = if lit {
                [214, 164, 88]
            } else if house {
                [22 + hue * 7, 18 + hue * 3, 30]
            } else {
                [28 + sky + hue * 9, 34 + sky, 62 + sky]
            };
            rgb.extend(c.map(|c| c.min(255) as u8));
        }
    }
    rgb
}
/// One save with its picture, of a company of so many.
fn one_save(dir: &std::path::Path, slot: usize, name: &str, members: usize, secs: u64) {
    use crate::gate::{Campaign, Gate, Kind, Unit};
    let mut g = game(dir);
    g.campaign = match members {
        1 => Campaign::default(),
        _ => Campaign::with_wilhem(),
    };
    g.campaign.played.0 = 3_600_000 * (slot as u64 % 5 + 1) + 1_234_000;
    g.units.clear();
    let mut people = vec![g.campaign.party.lead];
    people.extend(g.campaign.party.others.iter().map(|m| m.person));
    for (k, &p) in people.iter().enumerate() {
        let at = [60. * k as f32, 90., 0.];
        let mut u = Unit::new(k as i32 + 11, k, Kind::Christof, at, 0);
        u.person = Some(p);
        u.f = Gate::equipped_fighter(&g.campaign.sheet(k), 0);
        g.units.push(u);
    }
    g.turns = vec![Default::default(); g.team() - 1];
    // A retry goes back to this campaign, so both have to agree.
    g.checkpoint = g.campaign.clone();
    // The first look at the folder, as the first frame of a game has it.
    g.settle_saves();
    match slot {
        0 => g.save(false),
        1 => g.quicksave(),
        2..PREVIOUS => g.save_as(slot, name).unwrap(),
        // The game writes these itself, at the start of a chapter.
        _ => g.campaign.save(&dir.join(SLOTS[slot])).unwrap(),
    }
    // The writer says which saves wait for a picture.
    g.settle_saves();
    g.hand_picture(640, 400, scene(slot as u32 % 6));
    g.settle_saves();
    let path = dir.join(SLOTS[slot]);
    let file = std::fs::File::options().write(true).open(path).unwrap();
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(secs);
    file.set_modified(then).unwrap();
}
const LONGEST: &str = "Before Wilhem goes down into the deepest mine with all";
/// The window over the world of the stage, with saves of every kind.
fn many(t: &mut Table) {
    let f = Folder::new();
    one_save(&f.0, 3, "Before the deep mine", 2, 60);
    one_save(&f.0, 1, "", 2, 200_000);
    one_save(&f.0, 0, "", 1, 90_000);
    one_save(&f.0, 2, LONGEST, 2, 4_000);
    one_save(&f.0, 4, "The night at the chantry", 2, 900_000);
    one_save(&f.0, 5, "Prague", 1, 3_000_000);
    one_save(&f.0, 9, "", 2, 9_000_000);
    std::fs::write(f.0.join(SLOTS[7]), b"not a save").unwrap();
    age(&f, 7, 50_000);
    t.g.saves = Some(f.0.clone());
    KEPT.with_borrow_mut(|all| all.push(f));
    shown_at_once(t);
    // A company of four needs the last chapters of the story. The list only
    // draws who is in it, so the larger ones are written into what it read.
    use crate::gate::Person::*;
    for s in &mut t.g.desk.slots.saves {
        let s = std::sync::Arc::make_mut(s);
        match s.slot {
            2 | 3 => s.facts.party = vec![Christof, Wilhem, Pink, Samuel],
            4 => s.facts.party = vec![Christof, Wilhem, Serena],
            _ => {}
        }
        // The stage has neither a goal nor silver of its own.
        if s.damaged.is_none() {
            (s.facts.goal, s.facts.wealth) = ("Find the descent to the second level.", 386);
        }
    }
}
/// The harness shows one bag in every window unless told otherwise.
fn real(t: &mut Table) {
    t.g.ui.wire.probe = None;
    t.frame();
}
/// The stage may have a mode of its own open, which Escape would close
/// first. The pictures open the window the way the menu entry does.
fn shown_at_once(t: &mut Table) {
    real(t);
    assert!(t.g.pass_on(Panel::Saves, false), "{}", t.g.note);
    t.wait(400);
    done(t);
}
/// One save, so that there is a free place to write a new one.
fn few(t: &mut Table) {
    let f = Folder::new();
    one_save(&f.0, 3, "Before the deep mine", 2, 60);
    t.g.saves = Some(f.0.clone());
    KEPT.with_borrow_mut(|all| all.push(f));
    shown_at_once(t);
}
fn none(t: &mut Table) {
    let f = Folder::new();
    t.g.saves = Some(f.0.clone());
    KEPT.with_borrow_mut(|all| all.push(f));
    shown_at_once(t);
}
/// The world with one hint due.
fn told(t: &mut Table, id: &str, minutes: u64) {
    real(t);
    but(t, &[id]);
    t.g.campaign.played.0 = minutes * 60_000;
    t.g.hud.views.visible = vec![true; t.g.units.len()];
    t.wait(2500);
    assert!(hint(t) == Some(id), "{id}: {:?} {}", hint(t), t.g.note);
}

#[test]
fn large_letters_keep_the_words_off_the_buttons() {
    for (pixels, size) in [((1920, 1080), 200), ((2560, 1440), 200), ((1280, 720), 160)] {
        let mut t = Table::shaped("world", Fill::Full, (pixels, size), |_| {});
        many(&mut t);
        let said = crate::gate::ui::look::words::listen(|| t.frame());
        let keys: Vec<_> = [7510, 7511, 7512, 7513]
            .into_iter()
            .map(|n| t.spot(Id::Button(Button::Other(n))).rect)
            .collect();
        for s in said
            .iter()
            .filter(|s| s.on == Surface::Win(WINDOW) && !s.clipped)
        {
            let [x, y, w, h] = s.rect;
            for [a, b, c, d] in &keys {
                let inside = x >= *a && y >= *b - 1. && x + w <= a + c && y + h <= b + d + 1.;
                let over = x < a + c && *a < x + w && y + 2. < b + d && *b < y + h - 2.;
                assert!(inside || !over, "{:?} {size} lies on a button", s.shown);
            }
        }
    }
}

#[test]
fn the_field_with_the_name_stays_inside_a_narrow_list() {
    let mut t = Table::shaped("world", Fill::Full, ((1920, 1080), 200), |_| {});
    many(&mut t);
    let right = |t: &Table, id| {
        let [x, _, w, _] = t.spot(id).rect;
        x + w
    };
    let list = right(&t, row(2));
    t.key(Dik::F2);
    t.wait(200);
    assert!(right(&t, KEEP) < list && right(&t, DROP) <= list);
}

/// What a round of the program costs with one of the two windows open, beside
/// the same round without it, the best of many. Run with VOPT=2 --nocapture.
#[test]
#[ignore = "A measurement, run with VOPT=2"]
fn time_of_a_picture_with_saves_and_help() {
    let help = |t: &mut Table| {
        real(t);
        t.key(Dik::F12);
        t.wait(400);
    };
    for (name, open) in [("saves", many as fn(&mut Table)), ("help", help)] {
        let best = |t: &mut Table| {
            (0..300)
                .map(|_| {
                    let from = std::time::Instant::now();
                    t.frame();
                    from.elapsed().as_secs_f64() * 1e3
                })
                .fold(f64::MAX, f64::min)
        };
        let mut t = Table::shaped("world", Fill::Full, ((2560, 1600), 100), |_| {});
        open(&mut t);
        t.wait(500);
        let with = best(&mut t);
        t.key(Dik::ESCAPE);
        t.wait(800);
        let without = best(&mut t);
        println!("{name}: a picture {with:.3} ms, without the window {without:.3} ms");
        assert!(
            with <= 2. || with - without <= 2.,
            "{name} {with} {without}"
        );
    }
}

const SHOTS: &[Shot] = &[
    // The windows are asked with keys: where a unit of the interface is not a
    // pixel, the clicks of the table land elsewhere.
    ("saves", "world", Fill::Full, many),
    // Chosen with the arrows: a small picture shows only a row or two.
    ("saves-long", "world", Fill::Full, |t| {
        many(t);
        t.key(Dik::DOWN);
        t.wait(100);
    }),
    ("saves-damaged", "world", Fill::Full, |t| {
        many(t);
        t.key(Dik::DOWN);
        t.key(Dik::DOWN);
        t.wait(100);
    }),
    ("saves-delete", "world", Fill::Full, |t| {
        many(t);
        t.key(Dik::DELETE);
        t.wait(400);
    }),
    ("saves-over", "world", Fill::Full, |t| {
        many(t);
        t.key(Dik::O);
        t.wait(400);
    }),
    ("saves-name", "world", Fill::Full, |t| {
        few(t);
        t.key(Dik::N);
        t.wait(400);
    }),
    ("saves-rename", "world", Fill::Full, |t| {
        many(t);
        t.key(Dik::F2);
        t.wait(400);
    }),
    ("saves-none", "world", Fill::Full, none),
    ("help", "world", Fill::Full, |t| {
        real(t);
        t.g.learn("walk");
        t.g.learn("journal");
        t.key(Dik::F12);
        t.wait(400);
    }),
    ("help-search", "world", Fill::Full, |t| {
        real(t);
        t.key(Dik::F12);
        t.wait(400);
        t.chord(Dik::LCONTROL, Dik::F);
        for (dik, c) in [(Dik::S, "s"), (Dik::N, "n"), (Dik::E, "e"), (Dik::A, "a")] {
            t.letter(dik, c);
        }
    }),
    ("hint-walk", "world", Fill::Full, |t| told(t, "walk", 0)),
    ("hint-leader", "world", Fill::Full, |t| told(t, "leader", 0)),
    ("hint-map", "world", Fill::Full, |t| told(t, "map", 3)),
    ("hint-journal", "world", Fill::Full, |t| {
        told(t, "journal", 2)
    }),
    ("hint-attack", "world fight", Fill::Full, |t| {
        told(t, "attack", 0)
    }),
    ("hint-turns", "world", Fill::Full, |t| {
        t.g.rules.sneaking = true;
        told(t, "turns", 0);
    }),
];

#[test]
fn everything_fits() {
    fits(SHOTS, &[]);
}

#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    album(SHOTS);
}
