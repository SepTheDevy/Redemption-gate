//! Things that change while something is being carried.
use super::*;
use crate::gate::{
    bar::Tile,
    ui::{
        hotbar::{CELLS, Edit},
        view::bar,
    },
};

fn tiles(t: &Table) -> Vec<String> {
    let cells = bar::view(&t.g, &t.g.ui.screen).cells;
    cells.iter().map(|c| format!("{:?}", c.tile)).collect()
}
fn release(t: &mut Table) {
    t.button(LEFT, false);
    t.frame();
    t.frame();
    assert!(t.g.ui.carry.is_none());
    assert!(t.g.ui.gesture.hold().is_none());
}

/// Closed: nothing leaves the bar. Things from a window still go in.
#[test]
fn the_lock_lets_things_in_but_not_out() {
    let mut t = Table::with("world fight", Fill::Full, |_| {});
    // What the bag offers does not stand on the bar yet.
    t.g.settings.locked = false;
    for n in 0..CELLS {
        if matches!(t.g.bar_picture().get(n), Some(Tile::Use(_))) {
            t.g.edit_bar(&t.h, Edit::Clear(n));
        }
    }
    t.g.settings.locked = true;
    t.frame();
    let was = tiles(&t);
    let to = t.middle(Id::Bar(3));
    for place in [to, t.ground()] {
        t.g.note.clear();
        t.carry(Id::Bar(1), place);
        release(&mut t);
        assert_eq!(tiles(&t), was);
        assert_eq!(t.g.note, crate::gate::ui::hotbar::LOCKED);
    }
    // The next try says it at the hand, not in two places.
    t.carry(Id::Bar(1), to);
    assert_eq!(t.g.note, "");
    release(&mut t);
    // Once it is open nothing is locked.
    t.g.settings.locked = false;
    t.frame();
    assert_eq!(t.g.note, "");
    t.g.settings.locked = true;

    t.open();
    let drink = Id::Cell(own(&t.g), usable(&t.g));
    t.carry(drink, t.middle(Id::Bar(12)));
    release(&mut t);
    let now = tiles(&t);
    assert!(now[12].starts_with("Use("), "{} {}", now[12], t.g.note);
    assert_eq!(now[..12], was[..12]);

    // Open: the same pull moves the place.
    let mut t = Table::with("world fight", Fill::Full, |g| g.settings.locked = false);
    let was = tiles(&t);
    let to = t.middle(Id::Bar(3));
    t.carry(Id::Bar(1), to);
    assert!(t.g.ui.carry.is_some());
    release(&mut t);
    assert_eq!(tiles(&t)[3], was[1]);
}

#[test]
fn the_turn_changes_during_a_pull() {
    let mut t = Table::with("world fight", Fill::Full, |g| g.settings.locked = false);
    let mut was = tiles(&t);
    let to = t.middle(Id::Bar(3));
    t.carry(Id::Bar(1), to);
    t.g.phase = Phase::Enemy;
    t.g.turn = t.g.team();
    t.see();
    t.see();
    release(&mut t);
    let mut now = tiles(&t);
    was.sort();
    now.sort();
    assert_eq!(now, was, "nothing was lost and nothing doubled");
}

#[test]
fn another_person_steps_forward_during_a_pull() {
    let mut t = Table::with("world", Fill::Full, |g| g.settings.locked = false);
    let (first, was) = (t.g.campaign.party.lead, tiles(&t));
    let other = t.g.campaign.party.others[0].person;
    t.g.campaign.party.lead = other;
    t.see();
    let theirs = tiles(&t);
    t.g.campaign.party.lead = first;
    t.see();
    let to = t.middle(Id::Bar(3));
    t.carry(Id::Bar(1), to);
    assert!(t.g.ui.carry.is_some());
    t.g.campaign.party.lead = other;
    t.see();
    assert!(t.g.ui.carry.is_none(), "the hand lets go");
    release(&mut t);
    assert_eq!(tiles(&t), theirs, "nobody touched this bar");
    t.g.campaign.party.lead = first;
    t.see();
    assert_eq!(tiles(&t), was);
    // Another thing on the same place, and the button goes up at once.
    t.carry(Id::Bar(1), to);
    t.g.edit_bar(&t.h, Edit::Clear(1));
    let now = tiles(&t);
    release(&mut t);
    assert_eq!(tiles(&t), now);
}

#[test]
fn the_thing_disappears_during_a_pull() {
    let mut t = Table::with("world fight", Fill::Full, |_| {});
    t.open();
    let grid = own(&t.g);
    let to = t.middle(Id::Cell(grid, 4));
    t.carry(Id::Cell(grid, 0), to);
    assert!(t.g.ui.carry.is_some());
    let order = t.g.items_order(grid);
    let bag = &mut t.g.campaign.bag;
    *bag = Default::default();
    t.frame();
    assert!(t.g.items_order(grid).len() < order.len());
    release(&mut t);
    assert!(t.g.ui.ask.is_none());
}

#[test]
fn the_window_closes_during_a_pull() {
    let mut t = Table::with("world fight", Fill::Full, |_| {});
    t.open();
    let grid = own(&t.g);
    let before = t.g.items_order(grid);
    let to = t.ground();
    t.carry(Id::Cell(grid, 0), to);
    assert!(t.g.ui.carry.is_some());
    let now = t.g.ui.wire.now;
    t.g.ui.windows.close(WIN, now);
    t.frame();
    t.frame();
    release(&mut t);
    assert_eq!(t.g.items_order(grid), before);
}

#[test]
fn esc_during_a_pull_ends_only_the_pull() {
    let mut t = Table::with("world fight", Fill::Full, |_| {});
    t.open();
    let grid = own(&t.g);
    let was = (t.g.items_order(grid), tiles(&t));
    let to = t.middle(Id::Bar(3));
    t.carry(Id::Cell(grid, 0), to);
    assert!(t.g.ui.carry.is_some());
    t.key(Dik::ESCAPE);
    assert!(t.g.ui.carry.is_none());
    assert!(t.is_open());
    release(&mut t);
    assert_eq!((t.g.items_order(grid), tiles(&t)), was);
    t.key(Dik::ESCAPE);
    assert!(!t.is_open());
}

/// The computer takes the mouse away in the middle of it.
#[test]
fn the_focus_is_lost_during_a_pull() {
    let mut t = Table::with("world fight", Fill::Full, |g| g.settings.locked = false);
    let was = tiles(&t);
    let to = t.middle(Id::Bar(3));
    t.carry(Id::Bar(1), to);
    t.input.device(DeviceInput::FocusLost, t.now);
    t.frame();
    assert!(t.g.ui.carry.is_none());
    release(&mut t);
    assert_eq!(tiles(&t), was);
}

/// A window goes where the hand puts it, and stays inside the picture.
#[test]
fn a_window_follows_its_title() {
    let mut t = Table::fight();
    t.open();
    let was = t.spot(Id::Title(WIN)).rect;
    let from = t.middle(Id::Title(WIN));
    t.carry(Id::Title(WIN), [from[0] - 90., from[1] + 40.]);
    release(&mut t);
    let now = t.spot(Id::Title(WIN)).rect;
    assert!((was[0] - now[0] - 90.).abs() < 2., "{was:?} {now:?}");
    assert!((now[1] - was[1] - 40.).abs() < 2., "{was:?} {now:?}");
}
