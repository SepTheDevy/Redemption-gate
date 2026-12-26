//! Every window with the keys alone: the arrows bring the light to everything
//! in it, Enter does what a click does, and the pointer takes the light back.
use super::*;
use crate::gate::ui::walk::Way;
use crate::gate::ui::window::{BAG, DEFENSES, GOALS, LOG, MOVES, PEOPLE, POWERS, SHEET};
use std::collections::BTreeSet;

fn opened(win: Win, page: u8) -> Table {
    let mut t = Table::with("world", Fill::Full, |g| g.ui.wire.probe = None);
    let now = t.g.ui.wire.now;
    t.g.ui.windows.show(win, page, now);
    t.wait(400);
    t
}
fn lit(t: &Table) -> Option<Id> {
    t.g.ui.hot.map(|h| h.0)
}
/// What the pointer could click in the front window now.
fn offered(t: &Table, win: Win) -> BTreeSet<String> {
    let still = |id: Id| {
        matches!(
            id,
            // The figure in the bag takes what is dropped and turns by hand.
            Id::Button(Button::Other(5101))
                | Id::Block(_)
                | Id::Title(_)
                | Id::Close(_)
                | Id::Grip(_)
                | Id::Thumb(_)
                | Id::Rail(_)
        )
    };
    let own = |s: &&Spot| {
        let [x, y, w, h] = s.rect;
        let seen = t.at([x + w / 2., y + h / 2.]) == s.id;
        s.on == Surface::Win(win) && !still(s.id) && w >= 10. && h >= 10. && seen
    };
    let spots = t.g.ui.spots.iter().filter(own);
    spots.map(|s| format!("{:?}", s.id)).collect()
}

/// Every window with a page that lies still.
const PAGES: [(Win, u8); 10] = [
    (Win::Character, BAG),
    (Win::Character, SHEET),
    (Win::Character, POWERS),
    (Win::Character, MOVES),
    (Win::Character, DEFENSES),
    (Win::Party, 0),
    (Win::Map, 0),
    (Win::Journal, GOALS),
    (Win::Journal, PEOPLE),
    (Win::Journal, LOG),
];

#[test]
fn the_arrows_reach_everything_in_a_window() {
    let mut short = vec![];
    for (win, page) in PAGES {
        let mut t = opened(win, page);
        let wanted = offered(&t, win);
        let now = t.g.ui.wire.now;
        assert!(t.g.ui.step(Way::Down, now), "{win:?} {page}");
        let mut open: Vec<Id> = t.g.ui.walk_spot().map(|s| s.id).into_iter().collect();
        let mut seen = BTreeSet::new();
        while let Some(id) = open.pop() {
            if !seen.insert(format!("{id:?}")) {
                continue;
            }
            for way in [Way::Up, Way::Down, Way::Left, Way::Right] {
                t.g.ui.walk_to(win, id);
                t.g.ui.step(way, now);
                open.extend(t.g.ui.walk_spot().map(|s| s.id));
            }
        }
        let never: Vec<_> = wanted.difference(&seen).cloned().collect();
        if !never.is_empty() {
            short.push((win, page, wanted.len(), never));
        }
    }
    assert!(short.is_empty(), "{short:#?}");
}

#[test]
fn a_long_list_rolls_under_the_arrows_to_its_end() {
    for (win, page) in [
        (Win::Character, POWERS),
        (Win::Character, MOVES),
        (Win::Journal, LOG),
    ] {
        let mut t = opened(win, page);
        let rows = |s: &&Spot| s.on == Surface::Win(win) && matches!(s.id, Id::Row(..));
        let first = t.g.ui.spots.iter().find(rows).expect("rows");
        let (id, track) = (first.id, first.wheel.expect("a list"));
        t.g.ui.walk_to(win, id);
        for _ in 0..90 {
            t.key(Dik::DOWN);
            t.wait(200);
            assert!(lit(&t).is_some(), "{win:?} {page}");
        }
        let end = t.g.ui.scrolls.get(track).to;
        assert!(end > 0., "{win:?} {page}");
        let now = t.g.ui.wire.now;
        t.g.ui.scrolls.wheel(track, -1., now);
        assert_eq!(t.g.ui.scrolls.get(track).to, end, "{win:?} {page}");
    }
}

#[test]
fn enter_clicks_what_the_arrows_lit_and_the_pointer_takes_over() {
    let mut t = opened(Win::Character, SHEET);
    t.key(Dik::RETURN);
    assert!(t.g.ui.windows.open(Win::Character), "nothing is lit yet");
    for _ in 0..60 {
        t.key(Dik::UP);
    }
    // The tabs stand above everything else.
    let tab = |t: &Table| matches!(lit(t), Some(Id::Page(Win::Character, _)));
    assert!(tab(&t), "{:?}", lit(&t));
    let bag = Id::Page(Win::Character, BAG);
    for _ in 0..6 {
        if lit(&t) != Some(bag) {
            t.key(Dik::LEFT);
        }
    }
    assert_eq!(lit(&t), Some(bag));
    t.key(Dik::RETURN);
    t.wait(200);
    let page = t.g.ui.windows.get(Win::Character).map(|w| w.page);
    assert_eq!(page, Some(BAG));
    // The pointer rests on the ground, so nothing is lit once it moves.
    t.to([3., 3.]);
    t.frame();
    assert_ne!(lit(&t), Some(bag));
}

/// A small window beside the world leaves the arrows to the camera.
#[test]
fn the_camera_keeps_its_arrows_beside_a_small_window() {
    let mut t = Table::new("world");
    t.g.ui.wire.probe = None;
    t.key(Dik::DOWN);
    assert!(!t.g.keys.taken.contains(&Dik::DOWN));
    assert!(lit(&t).is_none());
}
