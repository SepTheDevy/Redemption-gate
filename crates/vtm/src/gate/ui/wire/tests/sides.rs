//! The places around the bar under a real hand.
use super::*;
use crate::gate::ui::view::choice;

/// Three people, so that a second End would cost the next one the turn.
fn three(g: &mut Gate) {
    let foe = g.team();
    g.order = vec![0, foe, 0];
}
fn turn(t: &Table) -> (Phase, usize) {
    (t.g.phase, t.g.turn)
}

/// A double click on the medallion ends one turn, not two.
#[test]
fn a_hasty_second_press_ends_no_second_turn() {
    let mut t = Table::with("world fight", Fill::Plain, |g| g.order = vec![0, 0]);
    assert_eq!(turn(&t), (Phase::Player, 0));
    t.over(END);
    t.push(LEFT);
    let after = (t.g.round, t.g.turn);
    assert_ne!(after, (1, 0), "the first press acts at once");
    t.push(LEFT);
    t.key(Dik::SPACE);
    assert_eq!((t.g.round, t.g.turn), after);
}

/// While others act the same press only lets them hurry.
#[test]
fn a_press_during_their_turn_does_not_touch_the_next_own_one() {
    let mut t = Table::with("world fight", Fill::Plain, three);
    t.over(END);
    t.push(LEFT);
    assert!(t.g.others_act());
    for _ in 0..4 {
        t.wait(80);
        if !t.g.others_act() {
            break;
        }
        t.push(LEFT);
    }
    assert!(!t.g.queue.waiting(), "no End is kept for the own turn");
}

/// However long the way is, the turn ends at its end.
#[test]
fn an_end_pressed_on_the_way_waits_for_the_last_step() {
    let mut t = Table::fight();
    let before = (t.g.round, t.g.turn);
    t.g.timer = 3_000;
    t.over(END);
    t.push(LEFT);
    assert!(t.g.queue.holds(Action::End));
    t.wait(2_000);
    assert!(t.g.queue.holds(Action::End), "still kept: {}", t.g.note);
    t.wait(1_600);
    assert!(!t.g.queue.waiting());
    assert_ne!((t.g.round, t.g.turn), before);
}

/// The box for a drink answers to the mouse, the numbers and Esc. The bar
/// behind it does nothing.
#[test]
fn the_box_for_a_drink_is_alive_and_the_bar_is_not() {
    for name in ["feeding offer", "feeding foe"] {
        let mut t = Table::new(name);
        let shown = |t: &Table| choice::view(&t.g, &t.g.ui.screen).expect(name);
        let rows = shown(&t).rows.len();
        let last = choice::row(rows - 1);
        assert!(!t.spot(last).off.is_some(), "{name}");
        for id in [Id::Bar(0), END] {
            assert!(t.g.ui.spot(id).is_none(), "{name}: {id:?}");
        }
        assert!(matches!(t.g.panel, Panel::Feeding(_)));
        t.click(last);
        assert_eq!(t.g.panel, Panel::World, "{name}: let go");

        let mut t = Table::new(name);
        t.key(Dik::ESCAPE);
        assert_eq!(t.g.panel, Panel::World, "{name}: Esc");

        let mut t = Table::new(name);
        t.key(Dik(rows as u8 + 1));
        assert_eq!(t.g.panel, Panel::World, "{name}: number");
    }
}
