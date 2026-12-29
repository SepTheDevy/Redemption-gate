//! Title, pause, questions, departure, defeat and the end of a chapter with the real hand.
use super::album::{Shot, album, fits};
use super::*;
use crate::gate::{
    Campaign,
    resume::SLOTS,
    ui::{ask, settings::tests::Folder},
};

/// One row of the title, of the pause menu or of an end screen.
fn row(n: u16) -> Id {
    Id::Button(Button::Other(7800 + n))
}
const YES: Id = Id::Answer(ask::OK);
const NOT: Id = Id::Answer(ask::NO);

/// The game's own windows instead of the probe of the other tests.
fn real(window: &str) -> Table {
    plain(window, |_| {})
}
fn plain(window: &str, change: fn(&mut Gate)) -> Table {
    let mut t = Table::with(window, Fill::Plain, change);
    t.g.ui.wire.probe = None;
    t.frame();
    t
}

impl Table {
    /// The words of the question that stands.
    fn question(&self) -> Option<&str> {
        self.g.ui.ask.as_ref().map(|a| a.title.as_str())
    }
    fn front(&self) -> Option<Win> {
        self.g.ui.windows.front()
    }
    /// Whether that window stands, new or, while it has not come over, old.
    fn shows(&self, win: Win) -> bool {
        let old = match win {
            Win::Saves => Panel::Saves,
            Win::Settings => Panel::Options,
            _ => return self.front() == Some(win),
        };
        self.front() == Some(win) || self.g.panel == old
    }
    fn rows(&self) -> u16 {
        let shown = |n: &u16| self.g.ui.spots.iter().any(|s| s.id == row(*n));
        (0..20).take_while(shown).count() as u16
    }
    fn greyed(&self, n: u16) -> bool {
        self.spot(row(n)).off.is_some()
    }
}

/// A save of the player in a folder of its own.
fn saved(t: &mut Table, f: &Folder) {
    t.g.saves = Some(f.0.clone());
    Campaign::default().save(&f.0.join(SLOTS[2])).unwrap();
    t.g.has_save = true;
    t.g.tend_saves();
    t.g.settle_saves();
    t.frame();
    t.frame();
}

// --- the title ----------------------------------------------------------------

#[test]
fn the_title_has_its_rows_and_no_old_ones() {
    let t = real("start");
    // New Game, Load My Saves, Settings, Quit Game.
    assert_eq!(t.rows(), 4);
    let old = |s: &Spot| matches!(s.id, Id::Act(Action::New | Action::Story));
    assert!(!t.g.ui.spots.iter().any(old));
    assert!(t.front().is_none() && t.question().is_none());
}

#[test]
fn a_first_game_starts_at_once() {
    for by_key in [false, true] {
        let mut t = real("start");
        if by_key {
            t.key(Dik::RETURN);
        } else {
            t.click(row(0));
        }
        t.wait(200);
        assert!(!t.g.startup, "by key {by_key}");
        assert_eq!(t.g.panel, Panel::World);
        assert!(t.question().is_none());
    }
}

#[test]
fn a_new_game_over_a_save_asks_first() {
    let mut t = plain("start", |g| g.has_save = true);
    // Continue comes first, New Game second.
    assert_eq!(t.rows(), 5);
    t.click(row(1));
    t.wait(300);
    assert_eq!(t.question(), Some("Start a new game?"));
    t.key(Dik::ESCAPE);
    t.wait(300);
    assert!(t.question().is_none() && t.g.startup);
    assert!(t.g.reload.is_none());
    assert_eq!(t.g.panel, Panel::Start);
    t.click(row(1));
    t.wait(300);
    t.click(NOT);
    t.wait(300);
    assert!(t.question().is_none() && t.g.reload.is_none());
    assert_eq!(t.rows(), 5);
}

#[test]
fn a_new_game_over_a_save_starts_after_yes() {
    let f = Folder::new();
    let mut t = real("start");
    saved(&mut t, &f);
    t.click(row(1));
    t.wait(300);
    t.click(YES);
    t.wait(300);
    assert!(t.g.reload.is_some());
}

#[test]
fn continue_loads_the_newest_save() {
    for by_key in [false, true] {
        let f = Folder::new();
        let mut t = real("start");
        saved(&mut t, &f);
        if by_key {
            t.key(Dik::RETURN);
        } else {
            t.click(row(0));
        }
        assert!(t.g.reload.is_some(), "by key {by_key}");
    }
}

/// "Continue" and "Load the last save" say which save that is.
#[test]
fn a_row_that_loads_names_its_save() {
    let f = Folder::new();
    let mut t = real("start");
    saved(&mut t, &f);
    let title = t.g.desk.slots.newest().unwrap().title();
    use super::super::super::windows::parts::{Page, menus::Own};
    let tip = |t: &Table, n| Own.tip(&t.g, &t.g.ui.screen, row(n), false);
    let first = tip(&t, 0).unwrap();
    assert_eq!(first.title, title);
    assert!(first.foot.ends_with("just now"), "{}", first.foot);
    assert!(tip(&t, 1).is_none());
}

#[test]
fn continue_without_a_list_goes_on_with_the_autosave() {
    let mut t = plain("start", |g| g.has_save = true);
    t.click(row(0));
    t.wait(200);
    assert!(!t.g.startup);
    assert_eq!(t.g.panel, Panel::World);
}

#[test]
fn saves_and_settings_return_to_the_title() {
    let mut t = real("start");
    for (n, win) in [(1, Win::Saves), (2, Win::Settings)] {
        for cross in [false, true] {
            t.click(row(n));
            t.wait(400);
            assert!(t.shows(win), "{win:?}");
            // The old windows have no cross of the new kind.
            if cross && t.front() == Some(win) {
                t.click(Id::Close(win));
            } else {
                t.key(Dik::ESCAPE);
            }
            t.wait(400);
            assert!(!t.shows(win), "{win:?} cross {cross}");
            assert!(t.g.startup && t.question().is_none());
            assert_eq!((t.g.panel, t.rows()), (Panel::Start, 4));
        }
    }
}

#[test]
fn quitting_from_the_title_asks() {
    let mut t = real("start");
    t.click(row(3));
    t.wait(300);
    assert_eq!(t.question(), Some("Quit the game?"));
    t.key(Dik::ESCAPE);
    t.wait(300);
    assert!(t.question().is_none() && !t.g.exit);
    t.key(Dik::ESCAPE);
    t.wait(300);
    assert_eq!(t.question(), Some("Quit the game?"));
    t.click(YES);
    t.wait(100);
    assert!(t.g.exit);
}

#[test]
fn keys_alone_walk_the_title() {
    let mut t = real("start");
    // Up from the first row is the last one.
    t.key(Dik::UP);
    t.key(Dik::RETURN);
    t.wait(300);
    assert_eq!(t.question(), Some("Quit the game?"));
    t.key(Dik::ESCAPE);
    t.wait(300);
    // Down twice from the last: round to the second.
    t.key(Dik::DOWN);
    t.key(Dik::DOWN);
    t.key(Dik::SPACE);
    t.wait(400);
    assert!(t.shows(Win::Saves));
    t.key(Dik::ESCAPE);
    t.wait(400);
    // A first letter goes to its row.
    t.letter(Dik::S, "s");
    t.key(Dik::RETURN);
    t.wait(400);
    assert!(t.shows(Win::Settings));
}

#[test]
fn a_resting_pointer_does_not_take_the_mark_from_the_keys() {
    let mut t = real("start");
    t.over(row(3));
    t.frame();
    // The pointer marked the last row, the key goes on from there.
    t.key(Dik::UP);
    t.wait(200);
    t.key(Dik::RETURN);
    t.wait(400);
    assert!(t.shows(Win::Settings));
    t.key(Dik::ESCAPE);
    t.wait(400);
    // Moving the pointer takes the mark back.
    let [x, y] = t.middle(row(1));
    t.to([x + 3., y]);
    t.frame();
    t.key(Dik::RETURN);
    t.wait(400);
    assert!(t.shows(Win::Saves));
}

#[test]
fn a_save_that_cannot_be_read_says_so() {
    let f = Folder::new();
    let mut t = real("start");
    saved(&mut t, &f);
    std::fs::write(f.0.join(SLOTS[2]), "{ broken").unwrap();
    t.click(row(0));
    t.wait(200);
    assert!(t.g.reload.is_none() && t.g.startup);
}

// --- pause --------------------------------------------------------------------

fn paused() -> Table {
    let mut t = real("world");
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert_eq!(t.front(), Some(Win::Pause));
    t
}
/// The rows of the pause menu by their place.
const RESUME: u16 = 0;
const SAVES: u16 = 1;
const SETTINGS: u16 = 2;
/// Without the lighting row and with help.
fn main_menu(t: &Table) -> u16 {
    t.rows() - 2
}
fn quit(t: &Table) -> u16 {
    t.rows() - 1
}

#[test]
fn escape_pauses_and_escape_goes_on() {
    let mut t = paused();
    assert!(!t.g.world_runs());
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert_eq!(t.front(), None);
    assert!(t.g.world_runs());
}

/// Nobody needs a key to save or to leave.
#[test]
fn a_hand_alone_finds_the_menu_of_the_game() {
    let mut t = real("world");
    t.click(crate::gate::ui::view::map::GAME);
    t.wait(400);
    assert_eq!(t.front(), Some(Win::Pause));
    t.click(row(RESUME));
    t.wait(400);
    assert_eq!(t.front(), None);
}

#[test]
fn resume_goes_on_by_hand_and_by_key() {
    let mut t = paused();
    t.click(row(RESUME));
    t.wait(400);
    assert_eq!(t.front(), None);
    let mut t = paused();
    t.key(Dik::RETURN);
    t.wait(400);
    assert_eq!(t.front(), None);
}

#[test]
fn the_pause_menu_takes_no_click_through() {
    let t = paused();
    // A place beside the menu belongs to its veil, not to the world.
    assert!(matches!(t.at([30., 360.]), Id::Block(_)));
}

#[test]
fn saves_and_settings_return_to_the_pause_menu() {
    let mut t = paused();
    for (n, win) in [(SAVES, Win::Saves), (SETTINGS, Win::Settings)] {
        for cross in [false, true] {
            t.click(row(n));
            t.wait(400);
            assert!(t.shows(win), "{win:?}");
            if cross && t.front() == Some(win) {
                t.click(Id::Close(win));
            } else {
                t.key(Dik::ESCAPE);
            }
            t.wait(400);
            assert_eq!(t.front(), Some(Win::Pause), "{win:?} cross {cross}");
            assert_eq!(t.g.panel, Panel::World);
            assert!(!t.g.world_runs());
        }
    }
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert_eq!(t.front(), None);
}

#[test]
fn settings_opened_from_the_world_return_to_the_world() {
    let mut t = real("world");
    let now = t.g.ui.wire.now;
    t.g.ui.windows.show(Win::Settings, 0, now);
    t.wait(400);
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert_eq!(t.front(), None);
}

#[test]
fn leaving_for_the_title_in_peace_goes_at_once() {
    let mut t = paused();
    let n = main_menu(&t);
    t.click(row(n));
    t.wait(300);
    assert!(t.question().is_none() && t.g.startup);
    assert_eq!((t.g.panel, t.front()), (Panel::Start, None));
}

#[test]
fn leaving_for_the_title_in_a_fight_asks_and_goes_back() {
    let mut t = real("world fight");
    t.key(Dik::ESCAPE);
    t.wait(400);
    let n = main_menu(&t);
    t.click(row(n));
    t.wait(300);
    assert_eq!(t.question(), Some("Go to the main menu?"));
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert!(t.question().is_none() && !t.g.startup);
    assert_eq!(t.front(), Some(Win::Pause));
    t.click(row(n));
    t.wait(300);
    t.click(YES);
    t.wait(300);
    assert!(t.g.startup);
    assert_eq!((t.g.panel, t.front()), (Panel::Start, None));
}

#[test]
fn quitting_from_the_pause_menu_asks() {
    let mut t = paused();
    let n = quit(&t);
    t.click(row(n));
    t.wait(300);
    assert_eq!(t.question(), Some("Quit the game?"));
    t.click(NOT);
    t.wait(400);
    assert_eq!(t.front(), Some(Win::Pause));
    assert!(!t.g.exit);
    t.click(row(n));
    t.wait(300);
    t.key(Dik::RETURN);
    t.wait(100);
    assert!(t.g.exit);
}

#[test]
fn keys_alone_walk_the_pause_menu() {
    let mut t = paused();
    t.key(Dik::DOWN);
    t.key(Dik::RETURN);
    t.wait(400);
    assert!(t.shows(Win::Saves));
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert_eq!(t.front(), Some(Win::Pause));
    // The mark stands where it was.
    t.key(Dik::RETURN);
    t.wait(400);
    assert!(t.shows(Win::Saves));
}
#[test]
fn a_key_for_the_help_leaves_no_empty_menu_behind_it() {
    let mut t = paused();
    t.key(Dik::F12);
    t.wait(600);
    assert!(t.shows(Win::Help) && !t.shows(Win::Pause));
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert_eq!(t.front(), Some(Win::Pause));
}

// --- questions ----------------------------------------------------------------

#[test]
fn every_old_confirmation_is_a_question_now() {
    for (start, title) in [
        ("confirm", "Start a new game?"),
        ("return to title", "Go to the main menu?"),
        ("quit", "Quit the game?"),
        ("departure", "Leave Vienna?"),
    ] {
        let mut t = real(start);
        t.wait(300);
        let asked = t.question().map(str::to_string);
        if start != "departure" {
            assert_eq!(asked.as_deref(), Some(title), "{start}");
        } else {
            assert!(asked.is_some(), "{start}");
        }
        // No old window, and the world stands.
        assert!(matches!(t.g.panel, Panel::World | Panel::Start), "{start}");
        assert!(!t.g.world_runs(), "{start}");
        t.spot(YES);
        t.spot(NOT);
        t.key(Dik::ESCAPE);
        t.wait(300);
        assert!(t.question().is_none(), "{start}");
        assert!(t.g.world_runs(), "{start}");
        assert!(!t.g.exit && !t.g.startup && t.g.reload.is_none(), "{start}");
    }
}

/// Leaving says what becomes of the progress: written first, or lost in a fight.
#[test]
fn leaving_says_what_becomes_of_the_progress() {
    for (start, text) in [
        ("world", "Your progress is saved first."),
        ("world fight", "What you did since your last save is lost."),
    ] {
        let mut t = real(start);
        t.g.panel = Panel::Quit;
        t.wait(300);
        let what = &t.g.ui.ask.as_ref().unwrap().what;
        assert!(matches!(what, ask::What::Confirm { text: said, .. } if said == text));
    }
}

/// A new game keeps the last one, and says when an older one makes room for it.
#[test]
fn a_new_game_says_which_older_one_goes() {
    use crate::gate::resume::PREVIOUS;
    for older in [false, true] {
        let mut t = real("start");
        let f = Folder::new();
        for slot in std::iter::once(0).chain(older.then_some(PREVIOUS)) {
            Campaign::default().save(&f.0.join(SLOTS[slot])).unwrap();
        }
        t.g.saves = Some(f.0.clone());
        t.g.has_save = true;
        t.g.tend_saves();
        t.g.settle_saves();
        t.click(row(1));
        t.wait(300);
        let ask = t.g.ui.ask.as_ref().unwrap();
        assert_eq!(ask.about.starts_with("It replaces the one saved"), older);
        assert_eq!(ask.about == "Your other saves stay in place.", !older);
    }
}

/// The hero has one portrait, whoever asks for it.
#[test]
fn a_save_shows_the_face_of_its_hero() {
    use crate::gate::{Kind, Person, portrait::Face};
    assert_eq!(Face::from(Person::Christof), Kind::Christof.into());
    assert_ne!(Face::from(Person::Wilhem), Kind::Christof.into());
}

#[test]
fn a_disk_that_failed_is_told_in_the_question() {
    let mut t = real("world");
    t.g.menu.warned = true;
    t.g.panel = Panel::Quit;
    t.wait(300);
    let ask = t.g.ui.ask.as_ref().unwrap();
    assert_eq!(ask.about, "Leaving now loses your latest progress.");
    t.click(NOT);
    t.wait(300);
    assert!(!t.g.menu.warned);
}

// --- defeat -------------------------------------------------------------------

fn lost() -> Table {
    let mut t = real("world defeat");
    t.wait(100);
    assert_eq!(t.front(), Some(Win::End));
    t
}

#[test]
fn defeat_shows_no_answer_for_a_moment() {
    let mut t = lost();
    assert_eq!(t.rows(), 0);
    t.key(Dik::RETURN);
    t.key(Dik::ESCAPE);
    assert_eq!(t.front(), Some(Win::End));
    assert!(t.g.reload.is_none());
    t.wait(500);
    assert_eq!(t.rows(), 4);
    assert!(!t.g.world_runs());
}

#[test]
fn the_key_that_hurries_the_foes_answers_no_defeat() {
    let mut t = real("world defeat");
    t.wait(1_200);
    t.key(Dik::SPACE);
    t.wait(300);
    assert!(t.g.ui.windows.open(Win::End) && t.g.reload.is_none());
    assert_eq!(t.g.phase, Phase::Defeat);
}

#[test]
fn defeat_stays_on_escape() {
    let mut t = lost();
    t.wait(500);
    t.key(Dik::ESCAPE);
    t.wait(300);
    assert_eq!(t.front(), Some(Win::End));
    assert!(t.g.reload.is_none());
}

#[test]
fn the_fight_again_by_hand_and_by_key() {
    // Retry and open equipment, Retry encounter.
    for (n, pack) in [(0, true), (3, false)] {
        let mut t = lost();
        t.wait(500);
        t.click(row(n));
        assert!(t.g.reload.is_some(), "{n}");
        assert_eq!(t.g.retry_in_pack, pack);
    }
    // Enter takes the marked answer, which is the last one at first.
    let mut t = lost();
    t.wait(500);
    t.key(Dik::RETURN);
    assert!(t.g.reload.is_some());
    assert!(!t.g.retry_in_pack);
}

#[test]
fn the_last_save_is_grey_without_one() {
    let mut t = lost();
    t.wait(500);
    assert!(t.greyed(1));
    t.click(row(1));
    t.wait(100);
    assert!(t.g.reload.is_none());
    assert_eq!(t.front(), Some(Win::End));
}

#[test]
fn the_last_save_loads_from_defeat() {
    let f = Folder::new();
    let mut t = lost();
    saved(&mut t, &f);
    t.wait(500);
    assert!(!t.greyed(1));
    t.click(row(1));
    assert!(t.g.reload.is_some());
}

#[test]
fn the_menu_opens_from_defeat_and_closes_back_to_it() {
    let mut t = lost();
    t.wait(500);
    t.click(row(2));
    t.wait(400);
    assert_eq!(t.front(), Some(Win::Pause));
    t.key(Dik::ESCAPE);
    t.wait(500);
    assert_eq!(t.front(), Some(Win::End));
}

#[test]
fn arrows_move_among_the_answers_of_defeat() {
    let mut t = lost();
    t.wait(500);
    // Up from "Retry encounter" is the row above, on the right.
    t.key(Dik::UP);
    t.key(Dik::LEFT);
    t.key(Dik::RETURN);
    assert!(t.g.reload.is_some());
    assert!(t.g.retry_in_pack);
}

// --- the end of a chapter -----------------------------------------------------

fn won() -> Table {
    let mut t = real("victory");
    t.wait(600);
    assert_eq!(t.front(), Some(Win::End));
    t
}

#[test]
fn the_end_of_a_chapter_keeps_exploring() {
    for by_key in [false, true] {
        let mut t = won();
        assert!(!t.g.world_runs());
        if by_key {
            t.key(Dik::ESCAPE);
        } else {
            let last = t.rows() - 1;
            t.click(row(last));
        }
        t.wait(500);
        assert_eq!(t.front(), None, "by key {by_key}");
        assert_eq!(t.g.panel, Panel::World);
        assert!(t.g.world_runs());
    }
}

#[test]
fn returning_to_prague_releases_the_paused_results_sheet() {
    let mut t = plain("victory", |g| {
        g.campaign.floors[2].defeated = vec![43];
        g.campaign.journey.oath = Some(true);
    });
    t.wait(600);
    assert!(t.g.campaign.returning());
    assert_eq!(t.front(), Some(Win::End));
    t.click(row(1));
    t.wait(500);
    assert_eq!(t.front(), None);
    assert!(t.g.world_runs());
}

#[test]
fn the_end_of_a_chapter_opens_the_menu() {
    let mut t = won();
    t.click(row(0));
    t.wait(400);
    assert_eq!(t.front(), Some(Win::Pause));
}

#[test]
fn without_the_switch_the_old_windows_stand() {
    for start in ["menu", "victory", "quit"] {
        let t = plain(start, |g| g.hud.new_screen = false);
        assert_ne!(t.g.panel, Panel::World, "{start}");
        assert_eq!(t.g.ui.windows.front(), None, "{start}");
    }
}

// --- pictures -----------------------------------------------------------------

/// The shots start from the probe too.
fn mine(t: &mut Table) {
    t.g.ui.wire.probe = None;
    t.frame();
}

const SHOTS: &[Shot] = &[
    ("title", "start", Fill::Plain, mine),
    ("title-continue", "start", Fill::Plain, |t| {
        mine(t);
        t.g.has_save = true;
        t.frame();
        t.over(row(1));
    }),
    // By key: the hand of this table only clicks true at 1280x720.
    ("title-quit", "start", Fill::Plain, |t| {
        mine(t);
        t.key(Dik::ESCAPE);
    }),
    ("pause", "world", Fill::Full, |t| {
        mine(t);
        let f = Folder::new();
        saved(t, &f);
        t.g.campaign.played.0 = (12 * 60 + 41) * 60 * 1000;
        t.key(Dik::ESCAPE);
        t.wait(400);
        t.over(row(1));
    }),
    ("new-game", "start", Fill::Plain, |t| {
        mine(t);
        t.g.has_save = true;
        t.frame();
        t.key(Dik::DOWN);
        t.key(Dik::RETURN);
    }),
    ("leave-fight", "world fight", Fill::Full, |t| {
        mine(t);
        t.g.panel = Panel::Quit;
    }),
    ("leave-failed", "world", Fill::Full, |t| {
        mine(t);
        t.g.menu.warned = true;
        t.g.panel = Panel::ReturnToTitle;
    }),
    ("departure", "departure", Fill::Full, mine),
    ("defeat", "world defeat", Fill::Full, |t| {
        mine(t);
        let hero = &mut t.g.units[0].f;
        hero.wounds = hero.health();
        hero.vampire = false;
        let now = t.g.ui.wire.now;
        t.g.ui.windows.close(Win::End, now);
        t.wait(900);
    }),
    ("defeat-one", "world defeat", Fill::Plain, |t| {
        mine(t);
        t.wait(600);
    }),
    ("victory", "victory", Fill::Full, |t| {
        mine(t);
        // As if the bags had been empty when the chapter began.
        t.g.checkpoint.bag = Default::default();
        for m in &mut t.g.checkpoint.party.others {
            m.bag = Default::default();
        }
        let now = t.g.ui.wire.now;
        t.g.ui.windows.close(Win::End, now);
        t.wait(900);
    }),
    ("victory-one", "victory", Fill::Plain, |t| {
        mine(t);
        t.wait(600);
    }),
];

/// A question is not a window, so `fits` does not look at it.
#[test]
fn a_question_stays_on_the_screen_when_the_interface_is_large() {
    let questions = [
        "title-quit",
        "new-game",
        "leave-fight",
        "leave-failed",
        "departure",
    ];
    for (name, start, fill, hand) in SHOTS {
        if !questions.contains(name) {
            continue;
        }
        let mut t = Table::shaped(start, *fill, ((1920, 1080), 200), |_| {});
        hand(&mut t);
        t.wait(500);
        for answer in [YES, NOT] {
            let [x, y, w, h] = t.spot(answer).rect;
            let inside = x >= 0. && y >= 0. && x + w <= 1920. && y + h <= 1080.;
            assert!(inside, "{name}: {x} {y} {w} {h}");
        }
    }
}

#[test]
fn everything_fits() {
    fits(SHOTS, &[]);
}

#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    album(SHOTS);
}
