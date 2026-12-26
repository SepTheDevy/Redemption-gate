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

/// The action is gone from the click on, not when the dice have fallen.
#[test]
fn a_blow_under_way_has_cost_its_action() {
    use crate::gate::{Attack, ui::view::cost::actions};
    let mut t = Table::duel();
    assert_eq!(actions(&t.g), 1);
    let (foe, _) = t.foe();
    t.g.act(&t.h, Action::Against(foe, Attack::Strike));
    assert_eq!(t.g.phase, Phase::Resolve, "{}", t.g.note);
    assert_eq!(actions(&t.g), 0);
}

/// Whoever strikes stands in the middle, where the question comes up. The
/// picture makes room for it once, and not again with every blow.
#[test]
fn the_picture_makes_room_for_a_question() {
    let mut t = Table::new("world reaction");
    t.wait(800);
    let room = t.g.covered();
    assert!((0.1..0.4).contains(&room), "{room}");
    t.g.phase = Phase::Player;
    t.wait(800);
    assert_eq!(t.g.covered(), room, "it stays until the fight is over");
    t.g.phase = Phase::Explore;
    t.wait(1500);
    assert_eq!(t.g.covered(), 0.);
}

/// Plate and window share the middle of the screen. A plate that looks out
/// half from below a window reads like a fault, so it goes as long as that.
#[test]
fn a_window_takes_the_place_of_the_plate_of_a_foe() {
    use crate::gate::ui::view::target::PLATE;
    let start = |g: &mut Gate| {
        g.target = Some(g.team());
        g.ui.wire.probe = None;
    };
    let shape = ((1920, 1080), 100);
    let mut t = Table::shaped("world fight", Fill::Plain, shape, start);
    assert!(t.g.ui.spot(PLATE).is_some());
    t.key(Dik::I);
    t.wait(300);
    assert!(t.g.ui.windows.open(Win::Character));
    assert!(t.g.ui.spot(PLATE).is_none(), "half of it would look out");
    t.key(Dik::ESCAPE);
    t.wait(300);
    assert!(t.g.ui.spot(PLATE).is_some());
}

/// A window that covers the beginning of every line of the log takes its
/// place.
#[test]
fn a_window_over_the_log_leaves_no_half_lines() {
    let shown = |t: &mut Table, id| {
        t.frame();
        t.g.ui.spot(id).is_some()
    };
    let start = |g: &mut Gate| g.ui.wire.probe = None;
    for (pixels, stays) in [((1280, 720), false), ((1920, 1080), true)] {
        let mut t = Table::shaped("world", Fill::Full, (pixels, 100), start);
        let log = crate::gate::ui::view::log::view(&t.g, &t.g.ui.screen, 5);
        let log = log.button.id;
        assert!(shown(&mut t, log), "{pixels:?}");
        t.key(Dik::I);
        t.wait(300);
        assert_eq!(shown(&mut t, log), stays, "{pixels:?}");
        t.key(Dik::ESCAPE);
        t.wait(300);
        assert!(shown(&mut t, log), "{pixels:?}");
    }
}

/// Why something does not work is said above the bar, where the foot of a large
/// window lies. Then it is said on top of the window.
#[test]
fn a_refusal_is_read_over_a_window() {
    use crate::gate::ui::look::words;
    let shape = ((1920, 1080), 100);
    let mut t = Table::shaped("world fight", Fill::Plain, shape, |g| {
        g.ui.wire.probe = None;
    });
    let told = |t: &mut Table| {
        t.g.note = "Too far away for that.".into();
        let said = words::listen(|| t.frame());
        let all: Vec<_> = said
            .iter()
            .filter(|s| s.whole.contains("Too far"))
            .collect();
        assert_eq!(all.len(), 1, "{all:?}");
        said.iter()
            .rposition(|s| s.whole.contains("Too far"))
            .map(|n| (n, said.len()))
            .unwrap()
    };
    let (free, _) = told(&mut t);
    t.key(Dik::I);
    t.wait(300);
    let (over, all) = told(&mut t);
    assert!(
        over > free && over + 3 >= all,
        "{over} of {all}: the last word"
    );
}

/// The answer never hides the words of the window: it takes the place of the
/// costs below it, or the foot of the picture when the window lies there too.
#[test]
fn a_refusal_leaves_the_window_free() {
    use crate::gate::ui::{look::words, window::Win};
    for (pixels, percent) in [
        ((2560, 1600), 100),
        ((1920, 1080), 100),
        ((1920, 1080), 200),
        ((1280, 720), 100),
    ] {
        let mut t = Table::shaped("world fight", Fill::Plain, (pixels, percent), |g| {
            g.ui.wire.probe = None;
        });
        t.key(Dik::I);
        t.wait(300);
        t.g.note = "Too far away for that.".into();
        let said = words::listen(|| t.frame());
        let at = said
            .iter()
            .find(|s| s.whole.contains("Too far"))
            .unwrap()
            .rect;
        let [_, y, _, h] = t.g.ui.windows.place(Win::Character);
        let scale = t.g.ui.unit.scale;
        // The words were heard in pixels.
        let at = at.map(|v| v / scale);
        let high = pixels.1 as f32 / scale;
        let line = y + h - 60.;
        assert!(
            at[1] > line,
            "{pixels:?} {percent}: {at:?}, window to {}",
            y + h
        );
        assert!(
            at[1] + at[3] <= high,
            "{pixels:?} {percent}: {at:?} of {high}"
        );
    }
}

/// Every page of a character tells the same experience: what is left of it.
#[test]
fn all_pages_tell_the_same_experience() {
    use crate::gate::ui::look::words;
    let mut t = Table::with("world", Fill::Full, |g| g.ui.wire.probe = None);
    let left = format!("{} XP", t.g.campaign.available_xp());
    for key in [Dik::N, Dik::K, Dik::L] {
        t.key(key);
        t.wait(300);
        let said = words::listen(|| t.frame());
        assert!(said.iter().any(|s| s.whole == left), "{key:?}: {left}");
    }
}

/// Whoever is asked for by name alone gets a face too: Christof sits as himself.
#[test]
fn every_member_has_a_face_by_name() {
    use crate::gate::{Person, portrait::Face};
    let mut t = Table::with("world", Fill::Full, |g| g.ui.wire.probe = None);
    t.key(Dik::TAB);
    let hero = t.g.hero().portrait();
    for who in t.g.members() {
        let face: Face = who.into();
        assert!(
            matches!(face, Face::Companion(_)) || face == hero,
            "{who:?}"
        );
        assert_eq!(who == Person::Christof, !matches!(face, Face::Companion(_)));
    }
}

/// The card of a thing leaves the grid of the bag free, is not higher than the
/// bag, and no tooltip says the same again.
#[test]
fn the_card_stands_beside_the_bag() {
    use crate::gate::ui::window::Win;
    for (shape, beside) in [
        (((1920, 1080), 100), true),
        (((2560, 1600), 100), true),
        (((1280, 720), 100), false),
        (((1920, 1080), 150), false),
    ] {
        let mut t = Table::shaped("world", Fill::Full, shape, |g| g.ui.wire.probe = None);
        t.key(Dik::I);
        t.wait(300);
        let grid = own(&t.g);
        let first = Id::Cell(grid, 0);
        t.rest(first);
        t.key(Dik::T);
        t.wait(300);
        let w = &t.g.ui.windows;
        assert!(w.open(Win::Character) && w.open(Win::Examine));
        let (bag, card) = (w.place(Win::Character), w.place(Win::Examine));
        let scale = t.g.ui.unit.scale;
        let cells = t.g.ui.spots.iter();
        let cells = cells.filter(|s| matches!(s.id, Id::Cell(g, _) if g == grid));
        let left = cells.map(|s| s.rect[0] / scale).fold(f32::MAX, f32::min);
        let free = if beside {
            bag[0] + bag[2] + 12. <= card[0]
        } else {
            card[0] + card[2] <= left
        };
        assert!(free, "{shape:?}: {bag:?} {card:?}, grid from {left}");
        assert!(card[3] <= bag[3] + 0.5, "{shape:?}: {bag:?} {card:?}");
        t.rest(first);
        let key = t.g.items_order(grid)[0];
        assert!(t.g.thing_tip(grid, key, false).is_none());
    }
}

/// The first press of an own turn ends it, however early it comes and whatever
/// window lies open.
#[test]
fn an_end_at_the_start_of_a_turn_counts() {
    for (wait, window) in [
        (0, false),
        (100, false),
        (400, false),
        (0, true),
        (400, true),
    ] {
        let mut t = Table::with("world fight", Fill::Plain, three);
        t.g.ui.wire.probe = None;
        t.over(END);
        t.push(LEFT);
        for _ in 0..4_000 {
            if t.g.phase == Phase::Player || t.g.phase == Phase::React {
                break;
            }
            t.frame();
        }
        if t.g.phase == Phase::React {
            t.wait(300);
            t.key(Dik::KEY4);
            for _ in 0..4_000 {
                if t.g.phase == Phase::Player {
                    break;
                }
                t.frame();
            }
        }
        if window {
            t.key(Dik::I);
            t.wait(300);
        }
        t.wait(wait);
        assert_eq!(t.g.phase, Phase::Player);
        let before = (t.g.round, t.g.turn);
        t.over(END);
        t.push(LEFT);
        let after = (t.g.round, t.g.turn);
        assert_ne!(before, after, "after {wait} ms, window {window}");
    }
}
