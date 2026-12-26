//! The window Settings with the real hand.
use super::{
    album::{Shot, album, fits},
    *,
};
use crate::gate::{
    Panel,
    interface::{Adjust, Mode, Settings},
    keys::Bind,
    saver,
    ui::{ask, settings::tests::Folder, spot::List},
};

const SET: Win = Win::Settings;
const PICTURE: u16 = 0;
const INTERFACE: u16 = 1;
const CONTROLS: u16 = 2;
const SOUND: u16 = 3;
const GAME: u16 = 4;
/// Over the title the new windows are drawn once the menus have come over.
const TITLE: bool = crate::gate::ui::windows::parts::menus::READY;

fn other(n: u16) -> Id {
    Id::Button(Button::Other(n))
}
fn tab(n: u16) -> Id {
    other(7005 + n)
}
const HELP: u16 = 7000;
const RESET: u16 = 7002;
const UNDO: u16 = 7003;
const SWAP: u16 = 7025;
const TAKE: u16 = 7026;
const STOP: u16 = 7027;
const ACROSS: u16 = 7028;
const RESCUE: u16 = 7040;

fn index(t: &Table, id: &str) -> usize {
    let all = t.g.find_settings("");
    all.iter().position(|r| r.id == id).expect(id)
}
fn control(t: &Table, id: &str, choice: u16) -> Id {
    other(7100 + index(t, id) as u16 * 6 + choice)
}
fn row(t: &Table, id: &str) -> Id {
    Id::Row(List::Settings, index(t, id) as u32)
}
fn mark(t: &Table, id: &str) -> Id {
    Id::Row(List::Settings, 1000 + index(t, id) as u32)
}
fn value(t: &Table, id: &str) -> i32 {
    t.g.setting(id).expect(id)
}
fn number(bind: Bind) -> u32 {
    Bind::ALL.iter().position(|&b| b == bind).unwrap() as u32
}
fn key(bind: Bind, col: u32) -> Id {
    Id::Row(List::Keys, number(bind) * 2 + col)
}
fn key_of(t: &Table, bind: Bind, col: usize) -> String {
    let lines = t.g.keys.book("");
    let line = lines.iter().find(|l| l.bind == bind).unwrap();
    line.keys[col].clone()
}
fn seen(t: &Table, id: Id) -> bool {
    t.g.ui.spots.iter().any(|s| s.id == id && s.rect[3] > 8.)
}
impl Table {
    /// The wheel over the list, that many notches down.
    fn down(&mut self, notches: f32) {
        let mut rows = self.g.ui.spots.iter().filter(|s| s.wheel.is_some());
        if let Some(s) = rows.next() {
            let at = [s.rect[0] + 8., s.rect[1] + 8.];
            self.to(at);
            self.wheel(-notches);
            self.wait(250);
        }
    }
    /// Takes the test window away, so that the real one is drawn.
    fn real(mut self) -> Self {
        self.g.ui.wire.probe = None;
        self.frame();
        self
    }
    fn settings(&mut self) {
        // The hand of the test speaks in pixels and the game in units of its
        // picture; at other shapes than the first one the two differ.
        let (w, h) = self.g.layout().size;
        let (pw, ph) = self.g.display.pixels;
        let viewport = vtm_platform::input::Viewport {
            x: 0.,
            y: 0.,
            width: pw as f32,
            height: ph as f32,
        };
        self.input.set_game_size(w, h);
        self.input.set_viewport(viewport);
        self.g.ui.wire.probe = None;
        self.show(SET);
    }
    /// Turns the wheel over the list until the place stands in the picture.
    fn bring(&mut self, id: Id) {
        for notches in [1.5f32, -1.5] {
            for _ in 0..40 {
                if seen(self, id) {
                    return;
                }
                self.down(notches);
            }
        }
        let shape = (self.g.display.pixels, self.g.settings.interface_size);
        panic!(
            "{id:?} cannot be reached on page {} at {shape:?}",
            page(self)
        );
    }
    fn use_it(&mut self, id: Id) {
        self.bring(id);
        self.click(id);
    }
}
fn open_in(mut t: Table, page: u16) -> Table {
    t.settings();
    if page != 0 {
        t.click(tab(page));
    }
    t
}
fn on(page: u16) -> Table {
    open_in(Table::new("world"), page)
}
fn page(t: &Table) -> u8 {
    t.g.ui.windows.get(SET).unwrap().page
}
fn open(t: &Table) -> bool {
    t.g.ui.windows.open(SET)
}
fn words(t: &mut Table) -> String {
    let said = crate::gate::ui::look::words::listen(|| t.frame());
    let shown: Vec<_> = said.iter().map(|s| s.shown.as_str()).collect();
    shown.join(" | ")
}

#[test]
fn the_pages_are_five_and_each_shows_its_settings() {
    let mut t = on(PICTURE);
    let shows = [
        (PICTURE, "screen"),
        (INTERFACE, "interface_size"),
        (SOUND, "master"),
        (GAME, "enemies"),
    ];
    for (n, id) in shows {
        t.click(tab(n));
        assert_eq!(page(&t), n as u8);
        t.bring(row(&t, id));
    }
    t.click(tab(CONTROLS));
    t.bring(key(Bind::ALL[0], 0));
}

#[test]
fn every_setting_can_be_reached_and_stands_once() {
    let mut t = on(PICTURE);
    let all: Vec<_> = t.g.find_settings("").iter().map(|r| r.id).collect();
    let mut found = Vec::new();
    for n in [PICTURE, INTERFACE, SOUND, GAME] {
        t.click(tab(n));
        let mut here = Vec::new();
        for _ in 0..40 {
            for &id in &all {
                let at = match id.starts_with("show_") {
                    true => control(&t, id, 0),
                    false => row(&t, id),
                };
                if seen(&t, at) && !here.contains(&id) {
                    here.push(id);
                }
            }
            t.down(1.);
        }
        found.extend(here);
    }
    let mut once = found.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), found.len(), "{found:?}");
    let missing: Vec<_> = all.iter().filter(|id| !found.contains(id)).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn a_switch_turns_by_its_control_and_by_its_row() {
    let mut t = on(INTERFACE);
    let before = value(&t, "names");
    t.use_it(control(&t, "names", 0));
    assert_eq!(value(&t, "names"), 1 - before);
    t.use_it(row(&t, "names"));
    assert_eq!(value(&t, "names"), before);
}

#[test]
fn a_choice_takes_the_one_that_was_clicked() {
    let mut t = on(INTERFACE);
    for n in [2, 0, 1] {
        t.use_it(control(&t, "rows", n));
        assert_eq!(value(&t, "rows"), i32::from(n));
    }
}

#[test]
fn a_changed_row_has_a_mark_that_puts_it_back() {
    let mut t = on(INTERFACE);
    let start = value(&t, "names");
    assert!(!seen(&t, mark(&t, "names")));
    t.use_it(control(&t, "names", 0));
    let back = mark(&t, "names");
    t.rest(back);
    assert!(t.tip());
    t.click(back);
    assert_eq!(value(&t, "names"), start);
    assert!(!seen(&t, back));
}

#[test]
fn reset_this_page_can_be_taken_back() {
    let mut t = on(INTERFACE);
    t.use_it(control(&t, "names", 0));
    t.use_it(control(&t, "rows", 2));
    let changed = [value(&t, "names"), value(&t, "rows")];
    t.click(other(RESET));
    assert_ne!([value(&t, "names"), value(&t, "rows")], changed);
    assert!(
        t.g.find_settings("")
            .iter()
            .all(|r| r.id != "names" || !r.changed)
    );
    t.click(other(UNDO));
    assert_eq!([value(&t, "names"), value(&t, "rows")], changed);
}

#[test]
fn a_slider_follows_the_hand_and_the_size_waits_for_the_release() {
    let mut t = on(SOUND);
    let master = control(&t, "master", 0);
    let [x, y, w, h] = t.spot(master).rect;
    let left = [x + h / 2., y + h / 2.];
    let right = [x + w - h / 2., y + h / 2.];
    let before = value(&t, "master");
    t.carry(master, left);
    assert_eq!(value(&t, "master"), 0);
    t.to(right);
    t.wait(100);
    assert_eq!(value(&t, "master"), 100);
    t.release();
    assert_eq!(value(&t, "master"), 100);
    assert_ne!(before, 0);

    let mut t = on(INTERFACE);
    let size = control(&t, "interface_size", 0);
    t.bring(size);
    let [x, y, w, h] = t.spot(size).rect;
    let before = value(&t, "interface_size");
    t.carry(size, [x + w - h / 2., y + h / 2.]);
    assert_eq!(value(&t, "interface_size"), before);
    assert_eq!(t.spot(size).rect, [x, y, w, h], "the window ran away");
    t.release();
    assert!(value(&t, "interface_size") > before);
}

#[test]
fn a_slider_that_loses_the_window_keeps_its_old_value() {
    let mut t = on(SOUND);
    let master = control(&t, "master", 0);
    let [x, y, _, h] = t.spot(master).rect;
    // Between two steps, as an older version could leave it.
    t.g.settings.audio.values[0] = 73;
    let before = 73;
    t.carry(master, [x, y + h / 2.]);
    assert_eq!(value(&t, "master"), 0);
    t.key(Dik::ESCAPE);
    t.release();
    assert_eq!(value(&t, "master"), before);
}

#[test]
fn the_keys_move_the_cursor_and_change_its_row() {
    let mut t = on(SOUND);
    t.key(Dik::DOWN);
    t.key(Dik::DOWN);
    let before = value(&t, "master");
    t.key(Dik::LEFT);
    let less = value(&t, "master");
    assert!(less < before, "{before} {less}");
    t.key(Dik::HOME);
    assert_eq!(value(&t, "master"), 0);
    t.key(Dik::END);
    assert_eq!(value(&t, "master"), 100);
    let sound = value(&t, "sound");
    t.key(Dik::SPACE);
    assert_eq!(value(&t, "sound"), 1 - sound);
    t.key(Dik::UP);
    t.key(Dik::UP);
    t.key(Dik::SPACE);
    assert_eq!(value(&t, "sound"), sound);
    // And Tab turns the pages, once around.
    let page = |t: &Table| u16::from(t.g.ui.windows.get(Win::Settings).unwrap().page);
    for n in [GAME, PICTURE, INTERFACE, CONTROLS, SOUND] {
        t.key(Dik::TAB);
        assert_eq!(page(&t), n);
    }
}

#[test]
fn a_new_screen_asks_to_be_kept_and_goes_back_by_itself() {
    let mut t = on(PICTURE);
    let before = value(&t, "screen");
    t.click(control(&t, "screen", 1));
    assert_eq!(value(&t, "screen"), 1);
    assert!(words(&mut t).contains("Keep this picture?"));
    t.wait(8_000);
    assert!(
        words(&mut t).contains("Going back in 7 seconds"),
        "{}",
        words(&mut t)
    );
    t.wait(8_000);
    assert_eq!(value(&t, "screen"), before);
    assert!(t.g.ui.ask.is_none());

    t.click(control(&t, "screen", 1));
    t.click(Id::Answer(ask::OK));
    t.wait(16_000);
    assert_eq!(value(&t, "screen"), 1);

    t.click(control(&t, "screen", 2));
    t.key(Dik::ESCAPE);
    t.wait(100);
    assert_eq!(value(&t, "screen"), 1);
    assert!(open(&t), "Esc answers the question only");
}

#[test]
fn a_game_closed_before_the_answer_starts_with_the_picture_of_before() {
    let f = Folder::new();
    let file = || {
        saver::flush();
        Settings::load(Some(&f.0))
    };
    let mut t = on(PICTURE);
    t.g.saves = Some(f.0.clone());
    let before = value(&t, "window");
    // The window follows one picture later and saves by itself.
    let follow = |t: &mut Table| {
        t.g.settings.mode = t.g.display.request.take().unwrap();
        t.g.save_interface();
        t.wait(100);
    };
    t.click(control(&t, "screen", 2));
    follow(&mut t);
    assert_eq!(value(&t, "screen"), 2);
    assert_eq!(file().mode, Mode::Windowed);
    t.click(Id::Answer(ask::OK));
    t.wait(100);
    assert_eq!(file().mode, Mode::Fullscreen);

    t.click(control(&t, "screen", 0));
    follow(&mut t);
    t.click(Id::Answer(ask::OK));
    t.click(control(&t, "window", 3));
    follow(&mut t);
    assert_eq!(file().window as i32, before);
    t.click(Id::Answer(ask::OK));
    t.wait(100);
    assert_eq!(file().window, 3);
}

#[test]
fn a_mode_the_computer_refuses_asks_nothing() {
    let mut t = on(PICTURE);
    t.click(control(&t, "screen", 2));
    assert!(t.g.ui.ask.is_some());
    t.g.display.request = None;
    t.wait(100);
    assert!(t.g.ui.ask.is_none());
    assert_eq!(value(&t, "screen"), 0);
}

#[test]
fn closing_the_window_before_the_answer_takes_the_picture_back() {
    let mut t = on(PICTURE);
    let before = value(&t, "screen");
    t.click(control(&t, "screen", 1));
    let now = t.g.ui.wire.now;
    t.g.ui.windows.close(SET, now);
    t.wait(100);
    assert_eq!(value(&t, "screen"), before);
    assert!(t.g.ui.ask.is_none());
}

#[test]
fn what_cannot_be_chosen_says_why() {
    let mut t = on(PICTURE);
    let rays = control(&t, "rays", 4);
    t.bring(rays);
    let before = value(&t, "rays");
    assert!(t.spot(rays).off.is_some());
    t.rest(rays);
    assert!(words(&mut t).contains("Ray tracing unavailable"));
    t.click(rays);
    assert_eq!(value(&t, "rays"), before);
}

#[test]
fn double_health_and_tens_are_for_a_new_game_only() {
    let mut t = on(GAME);
    let health = control(&t, "health", 0);
    t.bring(health);
    let before = value(&t, "health");
    assert!(t.spot(health).off.is_some());
    t.click(health);
    assert_eq!(value(&t, "health"), before);
    assert!(words(&mut t).contains("Only on the title screen"));

    if !TITLE {
        return;
    }
    let mut t = open_in(Table::new("start"), GAME);
    let health = control(&t, "health", 1 - value_at_title(&t, "health"));
    t.use_it(health);
    assert_ne!(value(&t, "health"), before);
}
/// Which of the two places of a choice or switch turns it.
fn value_at_title(t: &Table, id: &str) -> u16 {
    let row =
        t.g.find_settings("")
            .into_iter()
            .find(|r| r.id == id)
            .unwrap();
    match row.kind {
        crate::gate::ui::settings::Kind::Switch => 1,
        _ => row.value as u16,
    }
}

#[test]
fn a_part_of_the_screen_can_be_hidden_and_all_shown_again() {
    let mut t = on(INTERFACE);
    let map = control(&t, "show_map", 0);
    t.use_it(map);
    assert_eq!(value(&t, "show_map"), 0);
    t.use_it(control(&t, "show_log", 0));
    let all = Id::Row(List::Settings, 1900);
    t.bring(all);
    t.rest(all);
    assert!(words(&mut t).contains("Show every part"));
    t.click(all);
    assert_eq!([value(&t, "show_map"), value(&t, "show_log")], [1, 1]);
}

#[test]
fn a_window_too_small_for_its_size_offers_the_one_it_holds() {
    let mut t = open_in(
        Table::with("world", Fill::Plain, |g| g.settings.interface_size = 200),
        PICTURE,
    );
    assert!(words(&mut t).contains("This window has room for"));
    t.click(other(RESCUE));
    assert!(value(&t, "interface_size") < 200);
    assert!(!words(&mut t).contains("This window has room for"));
}

#[test]
fn a_key_is_taken_from_the_next_press() {
    let mut t = on(CONTROLS);
    let cap = key(Bind::Journal, 0);
    t.use_it(cap);
    assert!(t.g.keys.listen.is_some());
    assert!(words(&mut t).contains("Press"));
    t.key(Dik::F6);
    assert!(t.g.keys.listen.is_none());
    assert!(key_of(&t, Bind::Journal, 0).contains("F6"));
    assert!(open(&t));
    t.bring(Id::Row(List::Keys, 1000 + number(Bind::Journal)));
    t.click(Id::Row(List::Keys, 1000 + number(Bind::Journal)));
    assert!(!key_of(&t, Bind::Journal, 0).contains("F6"));
}

#[test]
fn esc_leaves_the_question_for_a_key_and_is_never_one() {
    let mut t = on(CONTROLS);
    let before = key_of(&t, Bind::Journal, 0);
    t.use_it(key(Bind::Journal, 0));
    t.key(Dik::ESCAPE);
    assert!(t.g.keys.listen.is_none());
    assert_eq!(key_of(&t, Bind::Journal, 0), before);
    assert!(open(&t), "the first Esc only ends the question");
    t.key(Dik::ESCAPE);
    assert!(!open(&t), "the next one closes the window");
}

#[test]
fn a_key_in_use_is_named_and_can_be_swapped_or_taken() {
    for take in [false, true] {
        let mut t = on(CONTROLS);
        let journal = key_of(&t, Bind::Journal, 0);
        let map = key_of(&t, Bind::Map, 0);
        t.use_it(key(Bind::Map, 0));
        t.key(Dik::J);
        assert_eq!(key_of(&t, Bind::Map, 0), map, "nothing changes unasked");
        let text = words(&mut t);
        assert!(text.contains(&journal), "{text}");
        t.bring(other(SWAP));
        t.click(other(if take { TAKE } else { SWAP }));
        assert_eq!(key_of(&t, Bind::Map, 0), journal);
        let left = key_of(&t, Bind::Journal, 0);
        assert_eq!(left, if take { String::new() } else { map });
        assert!(!seen(&t, other(SWAP)));
    }
}

#[test]
fn a_clash_can_be_left_as_it_is() {
    let mut t = on(CONTROLS);
    let map = key_of(&t, Bind::Map, 0);
    t.use_it(key(Bind::Map, 0));
    t.key(Dik::J);
    t.bring(other(STOP));
    t.click(other(STOP));
    assert_eq!(key_of(&t, Bind::Map, 0), map);
    assert!(!seen(&t, other(STOP)));
    t.use_it(key(Bind::Map, 0));
    t.key(Dik::J);
    t.key(Dik::ESCAPE);
    assert!(!seen(&t, other(SWAP)));
    assert!(open(&t));
}

#[test]
fn the_question_about_a_key_is_brought_into_view() {
    // A low window with a large interface has few rows, and the one that was
    // clicked is the last of them.
    for (dik, answer) in [(Dik::J, SWAP), (Dik::LWIN, 0)] {
        let mut t = open_in(
            Table::with("world", Fill::Plain, |g| g.settings.interface_size = 200),
            CONTROLS,
        );
        t.use_it(key(Bind::Map, 0));
        t.key(dik);
        t.wait(600);
        if answer == 0 {
            assert!(words(&mut t).contains("Windows needs that key"));
        } else {
            assert!(seen(&t, other(answer)), "the question is out of sight");
        }
    }
}

#[test]
fn the_line_about_the_mark_stands_only_where_a_mark_is() {
    let mut t = on(PICTURE);
    t.chord(Dik::LCONTROL, Dik::F);
    for (dik, text) in [(Dik::Q, "q"), (Dik::Q, "q"), (Dik::X, "x")] {
        t.letter(dik, text);
    }
    let text = words(&mut t);
    assert!(text.contains("Nothing matches that."), "{text}");
    assert!(!text.contains("Changed. Click it"), "{text}");
}

#[test]
fn a_key_of_windows_is_refused_with_a_word() {
    let mut t = on(CONTROLS);
    let before = key_of(&t, Bind::Journal, 0);
    t.use_it(key(Bind::Journal, 0));
    t.key(Dik::LWIN);
    assert_eq!(key_of(&t, Bind::Journal, 0), before);
    assert!(words(&mut t).contains("Windows needs that key"));
}

#[test]
fn the_menu_of_a_key_clears_it_and_gives_it_back() {
    let mut t = on(CONTROLS);
    let before = key_of(&t, Bind::Journal, 0);
    t.bring(key(Bind::Journal, 0));
    t.menu(key(Bind::Journal, 0));
    t.click(Id::Menu(0, 1));
    assert_eq!(key_of(&t, Bind::Journal, 0), "");
    t.bring(key(Bind::Journal, 0));
    t.menu(key(Bind::Journal, 0));
    t.click(Id::Menu(0, 2));
    assert_eq!(key_of(&t, Bind::Journal, 0), before);
}

#[test]
fn a_whole_set_of_keys_can_be_taken_and_taken_back() {
    let mut t = on(CONTROLS);
    t.use_it(key(Bind::Journal, 0));
    t.key(Dik::F6);
    let own = key_of(&t, Bind::Journal, 0);
    let classic = crate::gate::keys::Set::ALL
        .iter()
        .position(|&s| s != t.g.keys.set())
        .unwrap() as u16;
    t.click(other(7020 + classic));
    assert_ne!(key_of(&t, Bind::Journal, 0), own);
    t.click(other(UNDO));
    assert_eq!(key_of(&t, Bind::Journal, 0), own);
}

#[test]
fn search_finds_on_every_page_and_goes_over_to_the_keys() {
    let mut t = on(PICTURE);
    t.chord(Dik::LCONTROL, Dik::F);
    for (dik, text) in [(Dik::M, "m"), (Dik::A, "a"), (Dik::P, "p")] {
        t.letter(dik, text);
    }
    t.wait(300);
    t.bring(row(&t, "show_map"));
    t.bring(other(ACROSS));
    t.click(other(ACROSS));
    assert_eq!(page(&t), CONTROLS as u8);
    t.bring(key(Bind::Map, 0));
    assert!(!seen(&t, key(Bind::Journal, 0)));
}

#[test]
fn the_old_commands_open_their_page() {
    let pages = [
        (Panel::Display, PICTURE),
        (Panel::Options, PICTURE),
        (Panel::HudSize, INTERFACE),
        (Panel::Keys, CONTROLS),
        (Panel::Audio, SOUND),
    ];
    for (panel, n) in pages {
        let mut t = Table::new("world").real();
        t.g.panel = panel;
        t.wait(400);
        assert!(open(&t), "{panel:?}");
        assert_eq!(page(&t), n as u8, "{panel:?}");
        assert!(t.g.panel == Panel::World, "{panel:?}");
    }
}

#[test]
fn it_opens_over_the_title_and_esc_goes_back_there() {
    if !TITLE {
        return;
    }
    let mut t = Table::new("start options").real();
    t.wait(400);
    assert!(open(&t));
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert!(!open(&t));
    assert!(t.g.startup);
}

#[test]
fn esc_closes_the_menu_first_and_the_window_after() {
    let mut t = on(SOUND);
    let at = row(&t, "master");
    t.menu(at);
    assert!(t.g.ui.menu.is_some());
    t.key(Dik::ESCAPE);
    assert!(t.g.ui.menu.is_none() && open(&t));
    t.key(Dik::ESCAPE);
    assert!(!open(&t));
}

#[test]
fn the_page_and_the_place_in_it_survive_closing() {
    let mut t = on(INTERFACE);
    let last = row(&t, "to_storage");
    t.bring(last);
    let at = t.spot(last).rect;
    t.key(Dik::ESCAPE);
    t.wait(400);
    // The command that opens it names the page.
    let now = t.g.ui.wire.now;
    t.g.ui.windows.toggle(SET, INTERFACE as u8, now);
    t.wait(400);
    assert_eq!(t.spot(last).rect, at);
    t.click(tab(SOUND));
    t.click(tab(INTERFACE));
    assert_eq!(t.spot(last).rect, at);
}

#[test]
fn help_opens_from_the_left() {
    let mut t = on(PICTURE);
    t.click(other(HELP));
    assert!(t.g.ui.windows.open(Win::Help) || page(&t) == CONTROLS as u8);
}

const SHOTS: &[Shot] = &[
    ("picture", "world", Fill::Full, |t| t.settings()),
    ("interface", "world", Fill::Full, |t| {
        t.settings();
        t.click(tab(INTERFACE));
        for (id, n) in [("names", 0), ("show_map", 0)] {
            let at = control(t, id, n);
            t.use_it(at);
        }
        let at = row(t, "interface_size");
        t.bring(at);
        t.over(at);
    }),
    ("interface-end", "world", Fill::Full, |t| {
        t.settings();
        t.click(tab(INTERFACE));
        let at = row(t, "to_storage");
        t.bring(at);
    }),
    ("controls", "world", Fill::Full, |t| {
        t.settings();
        t.click(tab(CONTROLS));
    }),
    ("controls-clash", "world", Fill::Full, |t| {
        t.settings();
        t.click(tab(CONTROLS));
        t.use_it(key(Bind::Map, 0));
        t.key(Dik::J);
        t.wait(200);
    }),
    ("controls-jump", "world", Fill::Full, |t| {
        t.settings();
        t.click(tab(CONTROLS));
        // The third group of the keys: World and fight. A small window has no
        // room for the groups.
        let group = Id::Button(Button::Other(7012));
        if t.g.ui.spots.iter().any(|s| s.id == group) {
            t.click(group);
            t.wait(600);
        }
    }),
    ("cursor", "world", Fill::Full, |t| {
        t.settings();
        t.key(Dik::DOWN);
        t.key(Dik::DOWN);
        t.wait(200);
    }),
    ("sound", "world", Fill::Full, |t| {
        t.settings();
        t.click(tab(SOUND));
    }),
    ("game", "world", Fill::Full, |t| {
        t.settings();
        t.click(tab(GAME));
    }),
    ("search", "world", Fill::Full, |t| {
        t.settings();
        t.chord(Dik::LCONTROL, Dik::F);
        for (dik, text) in [(Dik::M, "m"), (Dik::A, "a"), (Dik::P, "p")] {
            t.letter(dik, text);
        }
    }),
    ("nothing", "world", Fill::Full, |t| {
        t.settings();
        t.chord(Dik::LCONTROL, Dik::F);
        for (dik, text) in [(Dik::Q, "q"), (Dik::Q, "q"), (Dik::X, "x")] {
            t.letter(dik, text);
        }
    }),
    ("keep", "world", Fill::Full, |t| {
        t.settings();
        t.use_it(control(t, "screen", 1));
    }),
    ("menu", "world", Fill::Full, |t| {
        t.settings();
        t.click(tab(SOUND));
        let at = row(t, "master");
        t.bring(at);
        t.menu(at);
    }),
];

#[test]
fn everything_fits() {
    fits(SHOTS, &[]);
}

/// The middle of many pictures, in milliseconds.
fn drawing(t: &mut Table) -> f64 {
    let share = t.input.cursor_share();
    let mut times: Vec<f64> = (0..201)
        .map(|_| {
            let from = std::time::Instant::now();
            assert!(t.g.draw(&mut t.board.images, share));
            from.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[100]
}

#[test]
#[ignore = "Measures time; run it alone with VOPT=2"]
fn time_of_a_picture() {
    for page in [PICTURE, INTERFACE, CONTROLS, SOUND, GAME] {
        let shape = ((2560, 1600), 100);
        let table = Table::shaped("world", Fill::Full, shape, |_| {});
        let mut t = open_in(table, page);
        t.wait(600);
        let with = drawing(&mut t);
        t.key(Dik::ESCAPE);
        t.wait(600);
        assert!(!open(&t));
        let without = drawing(&mut t);
        println!("page {page}: with the window {with:.3} ms, without it {without:.3} ms");
    }
}

#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    album(SHOTS);
}

/// Ctrl and an arrow, for letters that are too small anywhere in the game.
#[test]
fn two_keys_make_the_whole_interface_bigger_and_smaller() {
    let mut t = Table::new("world");
    let before = t.g.settings.interface_size;
    t.g.adjust(Adjust::Scale(1));
    assert_eq!(t.g.settings.interface_size, before + 10);
    assert!(t.g.note.ends_with("%."), "{}", t.g.note);
    t.g.adjust(Adjust::Scale(-1));
    assert_eq!(t.g.settings.interface_size, before);
    t.g.settings.interface_size = 80;
    t.g.adjust(Adjust::Scale(-1));
    assert_eq!(t.g.settings.interface_size, 80);
}
