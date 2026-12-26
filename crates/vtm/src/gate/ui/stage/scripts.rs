//! What a player does, played on the stage from start to end.
use super::*;
use crate::gate::ui::{
    ask::{Ask, Then},
    gesture::{Kind, Touch},
    spot::within,
};

const BAG_OF_ONE: Grid = Grid::Bag(Person::Christof);
fn cell(i: u16) -> Id {
    Id::Cell(BAG_OF_ONE, i)
}
fn bag() -> Stage {
    let mut s = Stage::new([1920, 1080], 1., room);
    s.toggle(Win::Character, BAG);
    s.wait(200);
    s
}
fn exact(n: std::ops::Range<u64>) -> Vec<Key> {
    n.map(Key::Exact).collect()
}

#[test]
fn five_things_change_hands_with_four_inputs() {
    let mut s = bag();
    s.inputs = 0;
    s.click(cell(1));
    s.with("Shift", cell(5));
    s.lift(cell(3));
    s.hover(Id::Face(Person::Wilhem));
    let over = s.ui.carry.as_ref().unwrap().over.clone();
    assert_eq!(
        over,
        Some((Id::Face(Person::Wilhem), Verdict::Yes("Give".into())))
    );
    s.release();
    assert_eq!(s.inputs, 4);
    let given: Vec<Key> = s.toy.order(Grid::Bag(Person::Wilhem));
    assert_eq!(given, exact(100..105));
    assert_eq!(s.toy.all(BAG_OF_ONE).len(), 7);
    s.picture();
    assert_eq!(s.ui.picked, Picked::default(), "gone from the bag");
}

#[test]
fn a_drop_that_is_not_possible_says_why_and_moves_nothing() {
    let mut s = bag();
    let before = s.toy.bags.clone();
    s.drag(cell(1), Id::Face(Person::Erik));
    let last = s.outs.last().cloned();
    assert_eq!(
        last,
        Some(Out::Unfit(Id::Face(Person::Erik), "Too far away".into()))
    );
    s.drag(cell(2), Id::Title(Win::Character));
    assert_eq!(s.toy.bags, before);
    assert!(s.ui.carry.is_none());
    s.lift(cell(1));
    s.hover_at([1700., 500.]);
    s.release();
    assert!(matches!(
        s.outs.last(),
        Some(Out::Drop {
            onto: Id::World,
            ..
        })
    ));
}

#[test]
fn a_range_after_sorting_follows_what_is_shown() {
    let mut s = bag();
    s.click(cell(2));
    assert_eq!(s.keys(), exact(101..102));
    s.toy.sorted = true;
    s.picture();
    assert_eq!(s.keys(), exact(101..102), "sorting keeps the selection");
    s.with("Shift", cell(7));
    assert_eq!(
        s.keys(),
        exact(101..104).into_iter().rev().collect::<Vec<_>>()
    );
    s.with("Ctrl", cell(8));
    assert_eq!(s.keys().len(), 2);
    s.with("Ctrl+Shift", cell(10));
    assert_eq!(s.keys().len(), 4, "the range is added");
    s.key("Ctrl+A");
    assert_eq!(s.keys().len(), 12);
    s.click(cell(27));
    assert!(s.keys().is_empty(), "empty ground");
    s.key("Ctrl+A");
    assert_eq!(s.keys().len(), 12, "the grid under the pointer");
    s.click(cell(4));
    assert_eq!(s.keys().len(), 1, "a click without a drag leaves one");
}

#[test]
fn double_click_acts_on_the_first_click_already() {
    let mut s = bag();
    s.outs.clear();
    s.double(cell(3));
    let clicks: Vec<_> = s
        .outs
        .iter()
        .filter_map(|o| match o {
            Out::Touch(Touch {
                kind: Kind::Click(n),
                id,
                ..
            }) => Some((*n, *id)),
            _ => None,
        })
        .collect();
    assert_eq!(clicks, [(1, cell(3)), (2, cell(3))]);
    assert_eq!(s.keys(), exact(102..103));
}

#[test]
fn shift_and_drag_asks_how_many() {
    let mut s = bag();
    s.click(cell(0));
    s.mods.shift = true;
    s.drag(cell(0), Id::Face(Person::Serena));
    s.mods.shift = false;
    assert!(s.ui.ask.is_some());
    s.key("5");
    s.wheel(Id::Answer(0), -1.);
    assert_eq!(s.ui.ask.as_ref().unwrap().number(), Some(4));
    s.click(ask::SLIDER);
    assert_eq!(s.ui.ask.as_ref().unwrap().number(), Some(7), "the middle");
    s.key("3");
    s.click_at([5., 5.]);
    assert!(s.ui.ask.is_some(), "a click beside it does nothing");
    s.key("Enter");
    let gift = s.toy.all(Grid::Bag(Person::Serena));
    assert_eq!(gift.iter().map(|b| b.1).collect::<Vec<_>>(), [3]);
    assert_eq!(s.toy.all(BAG_OF_ONE)[0].1, 9);
    // The things are gone before the answer, and no picture came between.
    s.mods.shift = true;
    s.drag(cell(0), Id::Face(Person::Serena));
    s.mods.shift = false;
    s.toy.bags.clear();
    s.outs.clear();
    s.key("Enter");
    assert!(s.ui.ask.is_none() && s.outs.is_empty());
}

#[test]
fn esc_goes_from_the_front_to_the_back() {
    let mut s = bag();
    s.toggle(Win::Loot, 0);
    // A search field is left first, the windows stay.
    s.click(Id::Field(Field::Search(Win::Character)));
    s.key("s");
    s.key("Esc");
    assert_eq!((s.ui.focus, s.open().len()), (None, 2));
    assert_eq!(s.ui.search(Win::Character).text(), "s");
    // A question closes before a menu can exist again.
    s.ui.question(Ask::confirm("Sure", "", "Yes", "No", Then::Game(1)));
    s.picture();
    s.key("Esc");
    assert!(s.ui.ask.is_none() && s.open().len() == 2);
    s.right(cell(1));
    s.key("Esc");
    assert!(s.ui.menu.is_none() && s.open().len() == 2);
    s.lift(cell(1));
    s.key("Esc");
    assert!(s.ui.carry.is_none() && s.open().len() == 2);
    s.release();
    assert!(s.toy.all(BAG_OF_ONE).len() == 12, "nothing was dropped");
    s.key("Esc");
    assert_eq!(s.open(), [Win::Character]);
    s.key("Esc");
    assert!(s.open().is_empty());
    s.outs.clear();
    s.key("Esc");
    assert!(matches!(s.outs[..], [Out::Key(_)]), "now the game's menu");
}

#[test]
fn esc_order_when_everything_is_there_at_once() {
    let mut s = bag();
    s.lift(cell(1));
    let carry = s.ui.carry.clone();
    s.release();
    s.right(cell(1));
    let menu = s.ui.menu.clone();
    s.ui.question(Ask::capture("Key", Then::Game(1)));
    (s.ui.menu, s.ui.carry) = (menu, carry);
    s.ui.focus = Some(Field::Search(Win::Character));
    let state = |s: &Stage| {
        [
            s.ui.focus.is_some(),
            s.ui.ask.is_some(),
            s.ui.menu.is_some(),
            s.ui.carry.is_some(),
            s.ui.windows.any(),
        ]
    };
    for left in (0..5).rev() {
        assert_eq!(state(&s).iter().filter(|b| **b).count(), left + 1);
        assert!(state(&s)[4 - left], "{:?}", state(&s));
        let esc = Stroke::parse("Esc").unwrap();
        s.ui.key(esc, s.now, &s.toy);
    }
    assert_eq!(state(&s), [false; 5]);
}

#[test]
fn tooltips_come_after_0_200_and_500_ms() {
    for delay in [0, 200, 500] {
        let mut s = bag();
        s.ui.tips.delay = delay;
        s.hover(cell(1));
        if delay > 0 {
            s.wait(delay - 10);
            assert_eq!(s.tip(), None, "{delay}");
            s.wait(10);
        }
        let one = s.tip();
        assert!(one.is_some(), "{delay}");
        s.hover(cell(2));
        assert!(s.tip().is_some() && s.tip() != one, "the next at once");
        let at = s.centre(cell(2));
        s.send(Motion::Down(Side::Left), at);
        assert_eq!(s.tip(), None, "gone at the press");
        s.send(Motion::Up(Side::Left), at);
        s.wait(900);
        assert_eq!(s.tip(), None, "and not back before the pointer moves");
        s.hover_at([at[0] + 2., at[1]]);
        s.wait(delay);
        assert!(s.tip().is_some());
        s.wheel(cell(2), -1.);
        assert_eq!(s.tip().is_some(), delay == 0, "gone at the wheel");
        s.wait(delay);
        assert!(s.tip().is_some(), "the wait starts anew");
    }
}

#[test]
fn t_pins_a_tooltip_and_alt_shows_the_long_form() {
    let mut s = bag();
    s.hover(cell(1));
    s.wait(200);
    let long = |s: &mut Stage| s.ui.tip(s.now, &s.toy).unwrap().0.rows;
    let short = long(&mut s);
    s.mods.alt = true;
    s.raw(Motion::Move, s.at);
    assert_ne!(long(&mut s), short);
    s.mods.alt = false;
    s.outs.clear();
    s.key("T");
    assert!(
        matches!(s.outs[..], [Out::Key(_)]),
        "its window examines it"
    );
    s.key("Alt+T");
    assert_eq!(s.open(), [Win::Character, Win::Tip(0)]);
    let (tip, place) = (s.ui.windows.place(Win::Tip(0)), s.centre(cell(1)));
    assert!(!within(tip, place), "beside the place");
    assert!(s.ui.pins.get(0).is_some());
    s.outs.clear();
    s.key("Alt+T");
    assert!(matches!(s.outs[..], [Out::Key(_)]), "nothing to pin");
    s.key("Esc");
    assert!(s.ui.pins.get(0).is_none() && s.open() == [Win::Character]);
}

#[test]
fn a_menu_from_the_right_button_and_by_keys() {
    let mut s = bag();
    s.click(cell(1));
    s.with("Shift", cell(3));
    s.right(cell(2));
    assert_eq!(s.ui.menu.as_ref().unwrap().title, "3 items");
    assert_eq!(s.keys().len(), 3, "the group stays");
    s.hover(Id::Menu(0, 2));
    s.click(Id::Menu(1, 0));
    assert!(s.ui.menu.is_none());
    assert_eq!(s.toy.order(Grid::Bag(Person::Wilhem)).len(), 3);

    s.right(cell(1));
    assert_eq!(s.keys().len(), 1, "a thing outside the group is selected");
    s.outs.clear();
    s.click(Id::Menu(0, 1));
    assert!(matches!(&s.outs[..], [Out::Refused(_, why)] if why == "Only one"));
    assert!(s.ui.menu.is_some());
    s.outs.clear();
    s.click_at([1000., 1000.]);
    assert!(
        s.ui.menu.is_none() && s.outs.is_empty(),
        "End was not pressed"
    );
    s.click_at([1000., 1000.]);
    assert_eq!(s.outs, [Out::Do(Does::Act(Action::End))]);

    // The same by keys: thing under the pointer, down to "Give to", Serena.
    s.hover(cell(0));
    let twelve = s.toy.all(BAG_OF_ONE)[0];
    for key in ["Shift+F10", "Down", "Down", "Right", "Down", "Enter"] {
        s.key(key);
    }
    assert_eq!(s.toy.all(Grid::Bag(Person::Serena)), [twelve]);
    // Splitting from the menu asks in front of everything.
    s.toy = Toy::new();
    s.picture();
    s.right(cell(0));
    s.key("Down");
    s.key("Down");
    s.key("Enter");
    s.key("2");
    s.key("Enter");
    assert_eq!(
        s.outs.last(),
        Some(&Out::Reply(Then::Items(Verb::Split), ask::Reply::Number(2)))
    );
}

#[test]
fn two_small_windows_and_a_large_one() {
    let mut s = bag();
    s.toggle(Win::Loot, 0);
    s.toggle(Win::Storage, 0);
    s.wait(200);
    assert_eq!(s.open(), [Win::Character, Win::Loot, Win::Storage]);
    // Moving raises, and the place holds.
    let from = s.ui.windows.place(Win::Loot);
    s.pull(Id::Title(Win::Loot), [-60., 100.]);
    let moved = [from[0] - 60., from[1] + 100., from[2], from[3]];
    assert_eq!(s.ui.windows.place(Win::Loot), moved);
    assert_eq!(s.open().last(), Some(&Win::Loot));
    // Resizing gives more columns, never less than the smallest size.
    s.pull(Id::Grip(Win::Loot), [100., 50.]);
    let wide = s.ui.windows.place(Win::Loot);
    assert_eq!([wide[2], wide[3]], [moved[2] + 100., moved[3] + 50.]);
    s.pull(Id::Grip(Win::Loot), [-900., -900.]);
    let small = s.ui.windows.place(Win::Loot);
    assert_eq!([small[2], small[3]], [266., 244.]);
    // Esc during a move puts it back.
    s.lift(Id::Title(Win::Loot));
    s.hover_at([300., 300.]);
    assert_ne!(s.ui.windows.place(Win::Loot), small);
    s.key("Esc");
    assert_eq!(s.ui.windows.place(Win::Loot), small);
    s.release();
    // Another large window replaces the bag, the small ones stay.
    s.toggle(Win::Map, 0);
    assert_eq!(s.open(), [Win::Map, Win::Storage, Win::Loot]);
    s.click(Id::Close(Win::Storage));
    s.key("Esc");
    assert_eq!(s.open(), [Win::Map]);
    s.wait(200);
    assert_eq!(s.ui.windows.drawn().len(), 1);
    s.toggle(Win::Loot, 0);
    assert_eq!(s.ui.windows.place(Win::Loot), small, "it remembers");
}

#[test]
fn looking_at_somebody_and_turning_pages() {
    let mut s = bag();
    s.right(Id::Face(Person::Wilhem));
    s.click(Id::Menu(0, 0));
    assert_eq!(s.ui.windows.person(Win::Character), Some(Person::Wilhem));
    assert!(
        s.ui.spots
            .iter()
            .any(|p| p.id == Id::Cell(Grid::Bag(Person::Wilhem), 0))
    );
    s.click(Id::Page(Win::Character, POWERS));
    s.toggle(Win::Character, BAG);
    assert_eq!(s.open(), [Win::Character]);
    s.toggle(Win::Character, BAG);
    s.wait(200);
    assert_eq!(s.ui.windows.viewed, None, "nothing is open");
}

#[test]
fn the_scroll_bar_follows_the_pointer() {
    let mut s = bag();
    s.toggle(Win::Storage, 0);
    s.wait(200);
    let track = Track::Grid(Grid::Storage);
    let cell = Id::Cell(Grid::Storage, 0);
    s.wheel(cell, -1.);
    assert_eq!(s.ui.scrolls.get(track).to, s.ui.scrolls.get(track).most());
    s.wheel(Id::Cell(Grid::Storage, 39), 9.);
    assert_eq!(s.ui.scrolls.get(track).to, 0.);
    s.pull(Id::Thumb(track), [0., 5000.]);
    assert_eq!(s.ui.scrolls.get(track).to, s.ui.scrolls.get(track).most());
    // Esc puts it back, a press on the rail jumps there.
    s.lift(Id::Thumb(track));
    s.hover_at([0., 0.]);
    assert_eq!(s.ui.scrolls.get(track).to, 0.);
    s.key("Esc");
    assert_eq!(s.ui.scrolls.get(track).to, s.ui.scrolls.get(track).most());
    s.release();
    let rail = s.ui.spots.iter().find(|p| p.id == Id::Rail(track)).unwrap();
    let top = [rail.rect[0] + 5., rail.rect[1] + 1.];
    s.click_at(top);
    assert_eq!(s.ui.scrolls.get(track).to, 0.);
}

#[test]
fn off_spots_answer_with_the_reason_and_the_world_at_once() {
    let mut s = Stage::new([1920, 1080], 1., room);
    s.click(Id::Button(Button::Sneak));
    assert_eq!(
        s.outs,
        [Out::Refused(
            Id::Button(Button::Sneak),
            "Not in a fight".into()
        )]
    );
    s.outs.clear();
    s.send(Motion::Down(Side::Left), [1500., 600.]);
    assert!(matches!(
        s.outs[..],
        [Out::Touch(Touch {
            id: Id::World,
            kind: Kind::Click(1),
            ..
        })]
    ));
    assert!(s.ui.gesture.held_in_world().is_some());
    s.send(Motion::Up(Side::Left), [900., 700.]);
    assert_eq!(s.outs.len(), 1);
    s.wheel(Id::Actor(3), 1.);
    assert!(matches!(s.outs[1], Out::Touch(_)), "the camera zooms");
}

// --- sane ends --------------------------------------------------------------

#[test]
fn several_events_in_one_picture() {
    let mut s = bag();
    let (down, up) = (Motion::Down(Side::Left), Motion::Up(Side::Left));
    // Two things clicked and one closed window before the next picture.
    let (a, b) = (s.centre(cell(1)), s.centre(cell(2)));
    s.mods.ctrl = true;
    for (what, at) in [(down, a), (up, a), (down, b), (up, b)] {
        s.raw(what, at);
    }
    s.mods.ctrl = false;
    assert_eq!(s.keys(), exact(100..102));
    let close = s.centre(Id::Close(Win::Character));
    s.outs.clear();
    for (what, at) in [(down, close), (up, close), (down, close), (up, close)] {
        s.raw(what, at);
    }
    assert!(s.open().is_empty());
    assert!(s.outs.is_empty(), "a double-click on the cross only closes");
    s.now += 400;
    s.raw(down, close);
    assert!(
        matches!(s.outs[..], [Out::Touch(Touch { id: Id::World, .. })]),
        "a closing window lets the pointer through"
    );
    s.raw(up, close);
    // A question that nobody has seen yet cannot be answered.
    s.ui.question(Ask::confirm("One", "", "", "", Then::Game(1)));
    s.picture();
    let yes = s.centre(Id::Answer(0));
    s.raw(down, yes);
    s.raw(up, yes);
    s.ui.question(Ask::confirm("Two", "", "", "", Then::Game(2)));
    s.raw(down, yes);
    s.raw(up, yes);
    assert!(s.ui.ask.is_some());
    s.picture();
    s.click(Id::Answer(0));
    assert!(s.ui.ask.is_none());
}

#[test]
fn an_event_means_the_thing_that_was_seen() {
    let (down, up) = (Motion::Down(Side::Left), Motion::Up(Side::Left));
    let mut s = bag();
    let at = s.centre(cell(2));
    // The bag is sorted while the button is down.
    s.raw(down, at);
    s.toy.sorted = true;
    s.picture();
    s.raw(up, at);
    assert!(s.keys().is_empty() && s.outs.is_empty());
    // It is sorted, but the player has not seen it yet.
    s.toy.sorted = false;
    s.wait(400);
    s.toy.sorted = true;
    s.raw(down, at);
    s.raw(up, at);
    assert_eq!(s.keys(), exact(101..102), "the thing that was shown");
    s.picture();
    // The second click finds another thing there: no double-click.
    s.outs.clear();
    s.now += 100;
    s.click_at(at);
    let kinds = |s: &Stage| match s.outs[..] {
        [Out::Touch(t)] => Some(t.kind),
        _ => None,
    };
    assert_eq!(kinds(&s), Some(Kind::Click(1)));
    // It was taken away, and the next one has not been drawn there yet.
    s.wait(400);
    s.toy.sorted = false;
    s.picture();
    s.toy.bag(BAG_OF_ONE).unwrap().remove(2);
    s.outs.clear();
    for what in [down, up, down, Motion::Move, up] {
        s.raw(what, at);
    }
    s.raw(Motion::Down(Side::Right), at);
    s.raw(Motion::Up(Side::Right), at);
    assert!(s.outs.is_empty() && s.ui.menu.is_none());
}

#[test]
fn a_row_of_another_submenu_is_not_run() {
    let (down, up) = (Motion::Down(Side::Left), Motion::Up(Side::Left));
    let mut s = bag();
    s.right(cell(1));
    s.hover(Id::Menu(0, 2));
    let first = s.centre(Id::Menu(1, 0));
    // The next submenu opens and nobody has seen it.
    s.raw(Motion::Move, s.centre(Id::Menu(0, 3)));
    assert_eq!(s.ui.menu.as_ref().unwrap().hot, Some(3));
    s.outs.clear();
    s.raw(down, first);
    s.raw(up, first);
    assert!(s.outs.is_empty() && s.ui.menu.is_some());
    s.picture();
    s.click(Id::Menu(1, 0));
    let ware = Does::Order(Order::Items(Verb::Ware));
    assert_eq!(s.outs, [Out::Do(ware)]);
}

#[test]
fn walking_after_the_pointer_ends_with_a_question_and_the_right_button() {
    let mut s = Stage::new([1920, 1080], 1., room);
    let at = [1500., 600.];
    s.send(Motion::Down(Side::Left), at);
    assert!(s.ui.gesture.held_in_world().is_some());
    s.ui.question(Ask::confirm("Sure", "", "", "", Then::Game(1)));
    assert!(s.ui.gesture.held_in_world().is_none());
    s.send(Motion::Up(Side::Left), at);
    s.key("Esc");
    s.send(Motion::Down(Side::Left), at);
    s.outs.clear();
    s.send(Motion::Down(Side::Right), at);
    s.send(Motion::Up(Side::Right), at);
    assert!(s.ui.gesture.held_in_world().is_none() && s.outs.is_empty());
    s.send(Motion::Up(Side::Left), at);
    assert!(s.ui.gesture.hold().is_none());
}

#[test]
fn small_things_a_hand_notices() {
    let mut s = bag();
    // Alt alone, without moving the pointer.
    s.hover(cell(1));
    s.wait(300);
    let text = |s: &mut Stage| s.ui.tip(s.now, &s.toy).map(|t| t.0.rows);
    assert_eq!(text(&mut s), Some(vec![Row::Text("short".into())]));
    s.ui.held(Mods {
        alt: true,
        ..Mods::default()
    });
    assert_eq!(text(&mut s), Some(vec![Row::Text("long".into())]));
    s.key("Alt+T");
    assert_eq!(s.open().len(), 2, "the long form can be pinned");
    s.key("Esc");
    // Ctrl beside a cell does not throw the selection away.
    s.click(cell(1));
    s.with("Shift", cell(4));
    s.with("Ctrl", cell(20));
    assert_eq!(s.keys().len(), 4);
    s.click(cell(20));
    assert!(s.keys().is_empty());
    // A cancelled move leaves the window without a chosen place.
    s.lift(Id::Title(Win::Character));
    s.hover_at([900., 500.]);
    s.key("Esc");
    s.release();
    assert!(s.ui.windows.places().is_empty());
    // The decks of the bar scroll in the game.
    s.outs.clear();
    s.wheel(Id::Bar(2), -1.);
    assert!(matches!(
        s.outs[..],
        [Out::Touch(Touch {
            id: Id::Bar(2),
            kind: Kind::Wheel(-1.),
            ..
        })]
    ));
    // Four quarters of a notch are one notch.
    s.right(cell(0));
    s.click(Id::Menu(0, 1));
    let ask = |s: &Stage| s.ui.ask.as_ref().unwrap().number();
    assert!(!s.ui.ask.as_ref().unwrap().title.is_empty());
    for _ in 0..4 {
        assert_eq!(ask(&s), Some(6));
        s.wheel(Id::Answer(0), 0.25);
    }
    assert_eq!(ask(&s), Some(7));
}

#[test]
fn losing_the_focus_in_a_drag() {
    let mut s = bag();
    s.lift(cell(1));
    s.hover(Id::Face(Person::Wilhem));
    s.send(Motion::Lost, [0., 0.]);
    assert!(s.ui.carry.is_none() && s.ui.gesture.hold().is_none() && s.ui.hot.is_none());
    s.send(Motion::Up(Side::Left), s.centre(Id::Face(Person::Wilhem)));
    assert!(s.toy.all(Grid::Bag(Person::Wilhem)).is_empty());
    s.drag(cell(1), Id::Face(Person::Wilhem));
    assert_eq!(s.toy.all(Grid::Bag(Person::Wilhem)).len(), 1, "and again");
}

#[test]
fn a_pressed_spot_disappears() {
    let mut s = bag();
    let at = s.centre(Id::Page(Win::Character, POWERS));
    s.send(Motion::Down(Side::Left), at);
    assert!(s.ui.sunk(Id::Page(Win::Character, POWERS)));
    s.draw = |ui, _, spots| {
        spots.on(Surface::Win(Win::Character));
        let r = ui.windows.place(Win::Character);
        spots.put(r, Id::Block(Surface::Win(Win::Character)), Traits::NONE);
    };
    s.picture();
    assert_eq!(s.ui.said.last().map(|t| t.kind), Some(Kind::Cancel));
    s.draw = room;
    s.picture();
    s.send(Motion::Up(Side::Left), at);
    assert_eq!(s.ui.windows.get(Win::Character).unwrap().page, BAG);
    assert!(s.ui.gesture.hold().is_none());
}

#[test]
fn a_window_closes_under_the_pointer() {
    let mut s = bag();
    s.toggle(Win::Loot, 0);
    s.wait(200);
    let thing = Id::Cell(BODY, 0);
    // Under a press.
    let at = s.centre(thing);
    s.send(Motion::Down(Side::Left), at);
    s.toggle(Win::Loot, 0);
    s.send(Motion::Up(Side::Left), at);
    assert!(s.keys().is_empty() && s.ui.gesture.hold().is_none());
    // Under a drag, a menu and a tooltip.
    s.toggle(Win::Loot, 0);
    s.wait(200);
    s.lift(thing);
    s.hover(Id::Face(Person::Wilhem));
    s.toggle(Win::Loot, 0);
    assert!(s.ui.carry.is_none());
    s.release();
    assert!(s.toy.all(Grid::Bag(Person::Wilhem)).is_empty());
    s.toggle(Win::Loot, 0);
    s.wait(200);
    s.right(thing);
    assert!(s.ui.menu.is_some());
    s.toggle(Win::Loot, 0);
    assert!(s.ui.menu.is_none());
    s.toggle(Win::Loot, 0);
    s.wait(200);
    s.hover_at([1500., 900.]);
    s.hover(thing);
    s.wait(200);
    assert!(s.tip().is_some());
    s.toggle(Win::Loot, 0);
    assert_eq!(s.tip(), None);
}

#[test]
fn the_scale_changes_during_a_drag() {
    let mut s = bag();
    s.ui.windows.put(Win::Loot, [1286., 128., 416., 344.]);
    s.toggle(Win::Loot, 0);
    s.wait(200);
    s.lift(Id::Title(Win::Loot));
    let seen = |s: &Stage| s.ui.spot(Id::Title(Win::Loot)).unwrap().rect;
    let before = s.ui.windows.place(Win::Loot);
    s.size = 1.6;
    s.picture();
    s.picture();
    // The way of the pointer so far keeps its length on the glass.
    let now = s.ui.windows.place(Win::Loot);
    assert!((now[1] - before[1]).abs() < 0.1, "{before:?} {now:?}");
    assert_eq!(seen(&s)[1], now[1] * 1.6);
    s.hover_at([1500., 700.]);
    let [x, y, w, h] = s.ui.windows.place(Win::Loot);
    let [aw, ah] = s.ui.windows.area;
    assert!(x >= 0. && y >= 0. && x + w <= aw && y + h <= ah);
    s.release();
    assert!(s.ui.carry.is_none() && s.ui.gesture.hold().is_none());
    s.size = 1.;
    s.picture();
    s.wait(200);
    s.lift(cell(1));
    s.screen = [1280, 720];
    s.picture();
    s.hover(Id::Face(Person::Wilhem));
    s.release();
    assert_eq!(s.toy.all(Grid::Bag(Person::Wilhem)).len(), 1);
}

#[test]
fn an_old_window_puts_the_new_ones_to_sleep() {
    let mut s = bag();
    let there = s.centre(cell(1));
    s.lift(cell(1));
    s.ui.sleep(true);
    s.outs.clear();
    s.release();
    s.click_at(there);
    s.click_at([1500., 600.]);
    s.key("Esc");
    // The old window hears what falls through, the new ones hear nothing.
    let world = |o: &Out| matches!(o, Out::Touch(t) if t.id == Id::World);
    assert!(s.outs.iter().all(world), "{:?}", s.outs);
    assert_eq!(s.open(), [Win::Character]);
    assert_eq!(s.keys(), []);
    s.ui.sleep(false);
    s.click(cell(1));
    assert_eq!(s.keys().len(), 1);
}
