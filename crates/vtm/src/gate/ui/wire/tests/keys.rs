//! Which key goes where while something of the interface is open.
use super::*;
use crate::gate::{party::Person, ui::ask::What};

fn number(t: &Table) -> Option<String> {
    let ask = t.g.ui.ask.as_ref()?;
    Some(ask.entry()?.text())
}

/// Nothing else reacts, and what is typed goes into the number.
#[test]
fn a_question_has_everything() {
    let mut t = Table::fight();
    let at = t.ground();
    t.g.ui.question(Ask::split("Arrows", 20, Then::Game(1)));
    t.frame();
    t.frame();
    assert_eq!(number(&t).as_deref(), Some("10"));
    t.click(PLUS);
    assert_eq!(t.g.settings.rows, 2);
    t.to(at);
    t.push(LEFT);
    assert!(t.g.ui.ask.is_some(), "a click beside it changes nothing");
    t.g.ui.wire.log.clear();
    let before = (t.g.armed, t.g.note.clone(), t.g.panel);
    t.letter(Dik::KEY1, "1");
    t.letter(Dik::KEY7, "7");
    assert_eq!(number(&t).as_deref(), Some("17"));
    t.letter(Dik::I, "i");
    t.key(Dik::SPACE);
    t.key(Dik::F2);
    assert_eq!((t.g.armed, t.g.note.clone(), t.g.panel), before);
    assert_eq!((t.g.phase, t.g.current()), (Phase::Player, 0));
    assert_eq!(t.g.ui.wire.log.len(), 0);
    assert_eq!(number(&t).as_deref(), Some("17"));
    t.key(Dik::BACK);
    t.input.inject(Injection::Char(8), t.now);
    t.frame();
    assert_eq!(number(&t).as_deref(), Some("1"));
    t.key(Dik::ESCAPE);
    assert!(t.g.ui.ask.is_none());
    assert_eq!(t.g.panel, Panel::World, "Esc closed only the question");
}

#[test]
fn a_question_for_a_key_takes_any_key() {
    let mut t = Table::fight();
    let mut ask = Ask::split("Press a key", 1, Then::Game(2));
    ask.what = What::Capture;
    t.g.ui.question(ask);
    t.frame();
    t.letter(Dik::I, "i");
    assert!(t.g.ui.ask.is_none());
    assert_eq!(t.g.panel, Panel::World);
}

/// Letters are letters while a text is being written, and keys again after it.
#[test]
fn a_text_field_keeps_the_letters() {
    let mut t = Table::new("world");
    t.open();
    t.click(Id::Field(Field::Search(WIN)));
    assert!(t.g.ui.focus.is_some());
    assert!(t.g.keyboard_taken());
    t.letter(Dik::I, "i");
    t.letter(Dik::KEY2, "2");
    t.letter(Dik::SPACE, " ");
    t.letter(Dik::C, "ü");
    assert_eq!(t.g.ui.search(WIN).text(), "i2 ü");
    assert_eq!((t.g.panel, t.g.rules.stepping), (Panel::World, false));
    // A key that is held for the camera is a letter as well.
    t.input.inject(
        Injection::Key {
            dik: Dik::W,
            down: true,
        },
        t.now,
    );
    t.frame();
    assert!(t.g.keys.quiet);
    assert_eq!(t.g.hud.anchor, None);
    t.input.inject(
        Injection::Key {
            dik: Dik::W,
            down: false,
        },
        t.now,
    );
    t.key(Dik::RETURN);
    assert!(t.g.ui.focus.is_none());
    assert!(t.is_open(), "Enter leaves the field, not the window");
    t.letter(Dik::I, "i");
    assert_eq!(t.g.ui.search(WIN).text(), "i2 ü");
    assert_ne!(t.g.panel, Panel::World, "the key opens the bag again");
}

/// The bar, the party and the end of the turn work beside an open window.
#[test]
fn the_keys_of_the_game_work_beside_a_window() {
    let mut t = Table::with("world", Fill::Full, |_| {});
    t.open();
    let second = *t.g.members().get(1).expect("a party");
    assert_ne!(second, t.g.campaign.party.lead);
    t.key(Dik::F2);
    t.frame();
    assert_eq!(t.g.campaign.party.lead, second);
    assert!(t.is_open());

    let mut t = Table::duel();
    t.open();
    let place = t.ready_place();
    assert!(place < 10);
    t.g.timer = 5_000;
    t.key(Dik(2 + place));
    assert!(t.g.queue.waiting(), "a number key reached the bar");
    let mut t = Table::fight();
    t.open();
    let before = (t.g.round, t.g.turn);
    t.key(Dik::SPACE);
    assert_ne!((t.g.round, t.g.turn), before);
    assert!(t.is_open());
}

#[test]
fn esc_goes_from_the_front_to_the_back() {
    let mut t = Table::fight();
    t.open();
    let cell = Id::Cell(own(&t.g), 0);
    t.over(cell);
    t.push(RIGHT);
    t.g.ui.question(Ask::split("Arrows", 20, Then::Game(1)));
    t.frame();
    t.key(Dik::ESCAPE);
    assert!(t.g.ui.ask.is_none() && t.is_open());
    if t.g.ui.menu.is_some() {
        t.key(Dik::ESCAPE);
        assert!(t.g.ui.menu.is_none() && t.is_open());
    }
    t.key(Dik::ESCAPE);
    assert!(!t.is_open());
    assert_eq!(t.g.panel, Panel::World);
    t.key(Dik::ESCAPE);
    assert_ne!(t.g.panel, Panel::World, "now it is a key of the game");
}

/// The question box of the screen answers to its own keys.
#[test]
fn the_choice_box_has_its_keys() {
    let mut t = Table::new("world reaction");
    assert_eq!(t.g.phase, Phase::React);
    t.key(Dik::RETURN);
    let answered = !t.g.ui.wire.log.is_empty() || t.g.phase != Phase::React;
    assert!(answered, "Enter takes the marked answer");
}

/// The old windows keep their own keys and never see the new order.
#[test]
fn an_old_window_has_the_old_keys() {
    let mut t = Table::fight();
    t.g.panel = Panel::Inventory;
    t.frame();
    assert!(!t.g.stroke(&t.h.clone(), Dik::ESCAPE));
    t.key(Dik::ESCAPE);
    assert_eq!(t.g.panel, Panel::World);
    let _: Person = t.g.campaign.party.lead;
}

/// The bag closes and the map opens before anybody has seen another picture.
#[test]
fn a_key_right_after_an_old_window_counts() {
    let mut t = Table::new("world");
    t.key(Dik::I);
    assert_eq!(t.g.panel, Panel::Inventory);
    for dik in [Dik::ESCAPE, Dik::M] {
        for down in [true, false] {
            t.input.inject(Injection::Key { dik, down }, t.now);
        }
    }
    t.frame();
    assert_eq!(t.g.panel, Panel::Map);
}
