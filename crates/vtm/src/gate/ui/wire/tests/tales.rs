//! Journal, log, map and talks with the real hand.
use super::*;
use crate::gate::{
    Phase,
    combat_log::Entry as Line,
    ui::spot::List,
    ui::window::{CLUES, GOALS, LOG, PEOPLE},
};
use vtm_game::rpg::dark_ages::Roll;
use vtm_platform::input::{Injection, Viewport};

mod map;
mod shots;
mod talk;
use map::map;

const SHOW: Id = Id::Button(Button::Other(6500));
const TRAIN: Id = Id::Button(Button::Other(6502));
const KEYS: Id = Id::Button(Button::Other(6505));
const HIDE: Id = Id::Button(Button::Other(6503));
const HIDE_LABEL: Id = Id::Button(Button::Other(6504));
const FIRST_GROUP: Id = Id::Button(Button::Other(6600));

/// A table that draws the real windows, not the probe of the wiring tests.
fn table(name: &str) -> Table {
    let mut t = Table::new(name);
    t.g.ui.wire.probe = None;
    t.frame();
    t
}
/// A picture larger than 1280x720 is laid out in units, and the game's pointer
/// counts in them. The harness hands the hand pixels, so say which is which.
fn units_hand(t: &mut Table) {
    let layout = t.g.layout();
    let (w, h) = layout.pixels;
    t.input.set_game_size(layout.size.0, layout.size.1);
    t.input.set_viewport(Viewport::full(w, h));
    t.frame();
}
/// Everybody has been everywhere.
fn see_all(t: &mut Table) {
    let name = t.g.campaign.scene().0.to_ascii_lowercase();
    let level = name.trim_end_matches(".nil").to_owned();
    for face in 0..t.g.map.faces.len() {
        t.g.campaign.notes.see(&level, face);
    }
    t.frame();
}
fn journal(t: &Table) -> &crate::gate::ui::windows::parts::journal::State {
    &t.g.ui.screen.windows.journal
}
/// The ids of the listed entries, in order.
fn listed(t: &Table) -> Vec<String> {
    journal(t).listed().map(|e| e.id.clone()).collect()
}
fn row_of(t: &Table, id: &str) -> Id {
    let spot = t.g.ui.spots.iter().find(|s| match s.id {
        Id::Row(_, n) => journal(t).entry(n as usize).is_some_and(|e| e.id == id),
        _ => false,
    });
    spot.unwrap_or_else(|| panic!("{id} has no row")).id
}
fn chosen(t: &Table, page: u8) -> String {
    journal(t)
        .chosen(page)
        .map_or(String::new(), |e| e.id.clone())
}
fn open_on(t: &Table) -> Option<u8> {
    t.g.ui.windows.get(Win::Journal).map(|w| w.page)
}
fn there(t: &Table, id: Id) -> bool {
    t.g.ui.spots.iter().any(|s| s.id == id)
}

/// The journal of a party that has walked a long way.
fn far(t: &mut Table) {
    t.g.campaign.journey.night.defeated.push(0);
    t.key(Dik::J);
    t.wait(300);
}

#[test]
fn the_buttons_of_the_screen_open_the_map_and_the_journal() {
    let mut t = Table::new("world");
    for (n, win) in [
        (3100, Win::Map),
        (3103, Win::Journal),
        (3104, Win::Map),
        (3200, Win::Journal),
    ] {
        t.click(Id::Button(Button::Other(n)));
        t.frame();
        assert!(t.g.ui.windows.open(win), "button {n}");
        assert_eq!(t.g.panel, Panel::World);
        t.key(Dik::ESCAPE);
        for _ in 0..20 {
            t.frame();
        }
        assert!(!t.g.ui.windows.any());
    }
}

#[test]
fn j_opens_the_journal_and_closes_it() {
    let mut t = table("world");
    assert_eq!(open_on(&t), None);
    t.key(Dik::J);
    t.wait(300);
    assert_eq!(open_on(&t), Some(GOALS));
    assert!(!listed(&t).is_empty());
    assert_eq!(chosen(&t, GOALS), listed(&t)[0], "the first is chosen");
    t.key(Dik::J);
    t.wait(300);
    assert_eq!(open_on(&t), None);
    t.key(Dik::J);
    t.wait(300);
    t.key(Dik::ESCAPE);
    assert_eq!(open_on(&t), None);
}

#[test]
fn the_tabs_turn_the_pages_and_the_page_stays() {
    let mut t = table("world");
    t.key(Dik::J);
    t.wait(300);
    for page in [PEOPLE, CLUES, LOG, GOALS, CLUES] {
        t.click(Id::Page(Win::Journal, page));
        assert_eq!(open_on(&t), Some(page));
    }
    t.key(Dik::ESCAPE);
    t.key(Dik::J);
    t.wait(300);
    assert_eq!(open_on(&t), Some(GOALS), "J asks for the goals");
}

#[test]
fn a_click_reads_an_entry_and_the_mark_stays_once() {
    let mut t = table("world");
    far(&mut t);
    t.key(Dik::ESCAPE);
    // Something new: the words of the goals are unread again.
    t.g.campaign.notes = serde_json::from_str::<serde_json::Value>(r#"{"begun":true}"#)
        .map(Into::into)
        .unwrap();
    t.key(Dik::J);
    t.wait(300);
    t.click(Id::Page(Win::Journal, PEOPLE));
    t.wait(300);
    let ids = listed(&t);
    assert!(ids.len() > 1, "{ids:?}");
    let unread = |t: &Table, id: &str| {
        crate::gate::story::goals::entries(&t.g.campaign)
            .into_iter()
            .any(|e| e.id == id && e.new)
    };
    assert!(!unread(&t, &ids[0]), "shown, so read");
    assert!(unread(&t, &ids[1]));
    t.click(row_of(&t, &ids[1]));
    assert_eq!(chosen(&t, PEOPLE), ids[1]);
    assert!(!unread(&t, &ids[1]));
}

#[test]
fn arrows_walk_through_the_list() {
    let mut t = table("world");
    far(&mut t);
    let ids = listed(&t);
    t.key(Dik::DOWN);
    assert_eq!(chosen(&t, GOALS), ids[1]);
    t.key(Dik::UP);
    t.key(Dik::UP);
    assert_eq!(chosen(&t, GOALS), ids[0]);
    t.key(Dik::ESCAPE);
    t.key(Dik::J);
    t.wait(300);
    assert_eq!(chosen(&t, GOALS), ids[0]);
}

#[test]
fn hide_finished_is_a_switch_that_is_saved() {
    let mut t = table("world");
    far(&mut t);
    let all = listed(&t).len();
    assert!(!t.g.campaign.notes.hide_finished);
    t.click(HIDE);
    t.frame();
    assert!(t.g.campaign.notes.hide_finished);
    let done = |t: &Table| journal(t).listed().filter(|e| e.done).count();
    assert_eq!(done(&t), 0);
    assert!(listed(&t).len() < all, "{all}");
    t.click(HIDE_LABEL);
    t.frame();
    assert_eq!(listed(&t).len(), all, "the words switch it as well");
}

#[test]
fn a_group_folds_and_opens_again() {
    let mut t = table("world");
    far(&mut t);
    let all = listed(&t).len();
    t.click(FIRST_GROUP);
    t.frame();
    assert!(listed(&t).len() < all);
    t.click(FIRST_GROUP);
    t.frame();
    assert_eq!(listed(&t).len(), all);
}

#[test]
fn the_right_button_offers_everything_about_a_line() {
    let mut t = table("world");
    far(&mut t);
    let ids = listed(&t);
    t.menu(row_of(&t, &ids[0]));
    let rows: Vec<_> = t.g.ui.menu.as_ref().unwrap().rows.iter().collect();
    let texts: Vec<&str> = rows.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(texts, ["Show on map", "Mark all as read", "Copy"]);
    let copy = Id::Menu(0, 2);
    t.click(copy);
    let text = journal(&t).copy.clone().expect("copied");
    assert!(text.starts_with(journal(&t).entry(0).map_or("", |_| "")));
    assert!(text.contains('\n'), "{text}");
}

#[test]
fn ctrl_c_copies_the_chosen_entry() {
    let mut t = table("world");
    far(&mut t);
    t.chord(Dik::LCONTROL, Dik::C);
    let title = journal(&t).chosen(GOALS).unwrap().title;
    assert!(journal(&t).copy.as_deref().unwrap().starts_with(title));
}

#[test]
fn show_on_map_leaves_the_journal_for_the_map() {
    let mut t = table("world");
    // A place nobody has seen is not offered.
    t.key(Dik::J);
    t.wait(300);
    assert!(!there(&t, SHOW));
    let goal = row_of(&t, &chosen(&t, GOALS));
    t.double(goal);
    assert_eq!(t.g.note, "Nobody has seen this place yet.");
    assert_eq!(open_on(&t), Some(GOALS));
    t.key(Dik::J);
    t.wait(300);
    // The goal of the first floor is the mine lift.
    let at = t.g.units[0].at;
    t.g.sites.push(crate::gate::Site {
        stand: None,
        container: false,
        key: 30,
        id: 30,
        at,
        cell: t.g.map.locate(at).0,
        kind: crate::gate::SiteKind::Lever,
        name: "Mine lift",
        loot: vec![],
        used: false,
    });
    see_all(&mut t);
    t.key(Dik::J);
    t.wait(300);
    assert!(there(&t, SHOW), "the first goal has a known place");
    t.click(SHOW);
    t.wait(300);
    assert_eq!(open_on(&t), None);
    assert!(t.g.ui.windows.open(Win::Map));
    // The map takes the place with its next picture and looks there.
    t.wait(600);
    assert!(t.g.ui.screen.windows.map.aim.is_none());
    assert!(map(&t).test_chosen());
}

#[test]
fn training_leads_to_the_sheet() {
    let mut t = table("world");
    t.key(Dik::J);
    t.wait(300);
    t.click(TRAIN);
    t.wait(300);
    assert!(
        t.g.ui.windows.open(Win::Character) || t.g.panel == crate::gate::Panel::Training,
        "{:?}",
        t.g.panel
    );
}

fn fill_log(t: &mut Table, n: u32) {
    let roll = Roll {
        dice: vec![1, 7, 10, 8],
        extra_dice: 1,
        cancelled: 1,
        successes: 2,
        ..Default::default()
    };
    for i in 0..n {
        let who = ["Christof", "Wilhem"][i as usize % 2];
        let what = ["Climb", "Listen", "Search"][i as usize % 3];
        t.g.record(Line::plain(i / 4, who, what, &roll));
    }
    t.g.log("A quiet note.".into());
}
/// The numbers of the log lines in the picture, top first.
fn lines(t: &Table) -> Vec<u32> {
    let mut all: Vec<_> =
        t.g.ui
            .spots
            .iter()
            .filter_map(|s| match s.id {
                Id::Row(List::Lines, n) => Some((s.rect[1], n)),
                _ => None,
            })
            .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter().map(|l| l.1).collect()
}

#[test]
fn an_ellipsis_keeps_the_last_line_of_a_long_warning() {
    let mut t = Table::shaped("world fight", Fill::Plain, ((1280, 720), 100), |_| {});
    let mut show = |text| {
        t.g.feed.clear();
        t.g.log(text);
        t.frame();
        t.spot(Id::Log(0)).rect[3]
    };
    let one = show("A call.".into());
    let two = show("Virstania calls a gargoyle. Wound her arm or hand before she acts.".into());
    let old = show("Virstania calls a gargoyle. Wound her from behind or target her arm or hand before she acts. If she goes first, you have until round two.".into());
    assert!(one < two && two < old, "log heights {one} {two} {old}");
    for word in ["a ", "die ", "help ", "hold "] {
        let last = show(word.repeat(100));
        assert_eq!(last, old, "ellipsis dropped a whole row of {word}");
    }
}

#[test]
fn the_log_follows_the_newest_line_until_the_wheel_leaves_it() {
    let mut t = table("world");
    fill_log(&mut t, 200);
    t.key(Dik::J);
    t.wait(300);
    t.click(Id::Page(Win::Journal, LOG));
    t.frame();
    let shown = lines(&t);
    assert!(shown.len() > 10 && shown.len() < 40, "{}", shown.len());
    let last = *shown.last().unwrap();
    t.g.log("Newer.".into());
    t.frame();
    t.frame();
    assert!(*lines(&t).last().unwrap() > last, "follows");
    t.over(Id::Row(List::Lines, lines(&t)[3]));
    t.wheel(3.);
    t.wait(400);
    let held = lines(&t);
    assert!(*held.last().unwrap() < last, "went back");
    t.g.log("Newest.".into());
    t.wait(300);
    assert_eq!(lines(&t), held, "stays where the player left it");
}

#[test]
fn the_log_waits_under_the_pointer_and_a_button_leads_to_the_newest() {
    let mut t = table("world");
    fill_log(&mut t, 200);
    t.key(Dik::J);
    t.wait(300);
    t.click(Id::Page(Win::Journal, LOG));
    t.frame();
    let newest = Id::Button(Button::Other(6521));
    let back = |t: &Table| t.g.ui.spots.iter().any(|s| s.id == newest);
    assert!(!back(&t), "it follows, nothing to go back to");
    let shown = lines(&t);
    let row = Id::Row(List::Lines, shown[3]);
    t.over(row);
    t.frame();
    let place = t.spot(row).rect;
    for _ in 0..3 {
        t.g.log("Newer.".into());
        t.frame();
    }
    let after = t.spot(row).rect;
    assert_eq!(after, place, "no row moves below the pointer");
    let last = *shown.last().unwrap();
    t.click(newest);
    t.wait(300);
    assert!(*lines(&t).last().unwrap() > last);
    assert!(!back(&t));
}

#[test]
fn the_pointer_shows_the_rolls_and_a_click_keeps_them() {
    let mut t = table("world");
    fill_log(&mut t, 30);
    t.key(Dik::J);
    t.wait(300);
    t.click(Id::Page(Win::Journal, LOG));
    t.frame();
    let told = |t: &Table| journal(t).log.told().map(|n| n as u32);
    let shown = lines(&t);
    let [a, b] = [shown[2], shown[4]];
    let row = |n| Id::Row(List::Lines, n);
    t.over(row(a));
    t.frame();
    assert_eq!(told(&t), Some(a), "no click needed");
    t.click(row(b));
    t.wait(600);
    t.over(row(a));
    t.frame();
    assert_eq!(told(&t), Some(b), "a click keeps the line");
    t.click(row(b));
    t.wait(600);
    t.over(row(a));
    t.frame();
    assert_eq!(told(&t), Some(a), "the second click lets it go");
}

#[test]
fn the_arrow_keys_bring_the_chosen_row_into_view() {
    let mut t = table("world");
    fill_log(&mut t, 200);
    t.key(Dik::J);
    t.wait(300);
    t.click(Id::Page(Win::Journal, LOG));
    t.frame();
    for _ in 0..60 {
        t.key(Dik::UP);
    }
    t.wait(300);
    let chosen = journal(&t).log.chosen().unwrap() as u32;
    assert!(lines(&t).contains(&chosen), "{chosen} in {:?}", lines(&t));
}

#[test]
fn the_kinds_and_the_search_narrow_the_log() {
    let mut t = table("world");
    fill_log(&mut t, 30);
    t.key(Dik::J);
    t.wait(300);
    t.click(Id::Page(Win::Journal, LOG));
    t.frame();
    let all = journal(&t).log.shown();
    // Rolls out.
    t.click(Id::Button(Button::Other(6511)));
    t.wait(300);
    assert!(journal(&t).log.shown() < all);
    t.click(Id::Button(Button::Other(6511)));
    t.wait(300);
    assert_eq!(journal(&t).log.shown(), all);
    t.click(Id::Field(Field::Search(Win::Journal)));
    for (dik, letter) in [(Dik::C, 'c'), (Dik::L, 'l'), (Dik::I, 'i'), (Dik::M, 'm')] {
        t.letter(dik, &letter.to_string());
    }
    t.wait(300);
    let found = journal(&t).log.shown();
    assert!(found > 0 && found < all, "{found} of {all}");
    t.key(Dik::ESCAPE);
    t.wait(100);
    assert!(
        t.g.ui.windows.open(Win::Journal),
        "Esc leaves the field first"
    );
}

#[test]
fn a_click_on_a_line_shows_its_numbers_and_copies() {
    let mut t = table("world");
    fill_log(&mut t, 6);
    t.key(Dik::J);
    t.wait(300);
    t.click(Id::Page(Win::Journal, LOG));
    t.frame();
    // The last line is the note, the one above it a roll.
    let all = lines(&t);
    let n = all[all.len() - 2];
    t.click(Id::Row(List::Lines, n));
    assert_eq!(journal(&t).log.chosen(), Some(u64::from(n)));
    t.chord(Dik::LCONTROL, Dik::C);
    let text = journal(&t).copy.clone().unwrap();
    assert!(text.contains("success"), "{text}");
    assert!(text.contains("1 7 10 8"), "{text}");
    t.key(Dik::DOWN);
    assert_ne!(journal(&t).log.chosen(), Some(u64::from(n)));
}

#[test]
fn the_right_button_on_a_line_filters_by_name() {
    let mut t = table("world");
    fill_log(&mut t, 12);
    t.key(Dik::J);
    t.wait(300);
    t.click(Id::Page(Win::Journal, LOG));
    t.frame();
    let all = journal(&t).log.shown();
    t.menu(Id::Row(List::Lines, lines(&t)[0]));
    let texts: Vec<String> =
        t.g.ui
            .menu
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .map(|r| r.text.clone())
            .collect();
    assert_eq!(texts[0], "Copy");
    assert_eq!(texts[1], "Copy all shown");
    let only = texts.iter().position(|t| t.starts_with("Only ")).unwrap();
    t.click(Id::Menu(0, only as u8));
    t.wait(300);
    assert!(journal(&t).log.shown() < all);
    t.click(Id::Button(Button::Other(6520)));
    t.wait(300);
    assert_eq!(journal(&t).log.shown(), all, "the chip takes the name away");
    t.menu(Id::Row(List::Lines, lines(&t)[0]));
    t.click(Id::Menu(0, 1));
    let text = journal(&t).copy.clone().unwrap();
    assert!(text.lines().count() >= all.min(10), "{text}");
}

#[test]
fn the_note_on_controls_leads_to_the_keys() {
    let mut t = table("world");
    far(&mut t);
    t.click(Id::Page(Win::Journal, CLUES));
    let shown = journal(&t).listed().find(|e| e.title == "Controls");
    let id = shown.expect("the note on controls").id.clone();
    let row = row_of(&t, &id);
    t.click(row);
    t.click(KEYS);
    // The old page of the keys, or the new window that has taken its place.
    let w = t.g.ui.windows.get(Win::Settings).map(|w| w.page);
    assert!(
        t.g.panel == crate::gate::Panel::Keys || w == Some(2),
        "{w:?}"
    );
}

/// In a low window the goal itself is what one reads, not its title.
#[test]
fn a_low_window_shows_the_goal_and_not_only_its_title() {
    let mut t = Table::shaped("world", Fill::Full, ((1920, 1080), 200), |_| {});
    units_hand(&mut t);
    t.g.ui.wire.probe = None;
    t.key(Dik::J);
    t.wait(300);
    // The title, the heading and one line: 38, 34 and 32 units.
    let page = t.g.ui.scrolls.get(Track::Page(Win::Journal));
    assert!(page.view > 104., "{}", page.view);
}
