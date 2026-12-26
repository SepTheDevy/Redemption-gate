//! Which key goes where while something of the interface is open.
use super::*;
use crate::gate::{party::Person, ui::ask::What};
use vtm_game::rpg::dark_ages::Defense;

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
    assert!(
        t.g.ui.windows.open(Win::Character),
        "the key opens the bag again"
    );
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
    // Beside the things of a body Space would take them all.
    let mut t = Table::fight();
    t.show(Win::Party);
    t.over(Id::Cell(own(&t.g), 0));
    t.frame();
    let turn = |t: &Table| (t.g.round, t.g.turn);
    let before = turn(&t);
    for dik in [Dik::RIGHT, Dik::RIGHT, Dik::SPACE] {
        t.key(dik);
    }
    assert_eq!(turn(&t), before, "it marks what the arrow keys have found");
    assert_eq!(t.g.ui.picked.keys.len(), 0, "the only mark is off again");
    t.over(Id::Cell(own(&t.g), 0));
    t.frame();
    let ground = t.ground();
    t.to(ground);
    t.frame();
    t.key(Dik::SPACE);
    assert_ne!(turn(&t), before);
    assert!(t.g.ui.windows.open(Win::Party));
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
    assert!(t.g.panel == Panel::World && !t.g.ui.windows.open(Win::Pause));
    t.key(Dik::ESCAPE);
    assert!(
        t.g.ui.windows.open(Win::Pause),
        "now it is a key of the game"
    );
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
    t.g.panel = Panel::Customize(0, None);
    t.frame();
    assert!(!t.g.stroke(&t.h.clone(), Dik::ESCAPE));
    t.key(Dik::ESCAPE);
    assert_eq!(t.g.panel, Panel::World);
    let _: Person = t.g.campaign.party.lead;
}

/// The bag closes and the map opens before anybody has seen another picture.
#[test]
fn a_key_right_after_a_window_counts() {
    let mut t = Table::new("world");
    t.key(Dik::I);
    assert!(t.g.ui.windows.open(Win::Character));
    for dik in [Dik::ESCAPE, Dik::M] {
        for down in [true, false] {
            t.input.inject(Injection::Key { dik, down }, t.now);
        }
    }
    t.frame();
    let open = |win| t.g.ui.windows.open(win);
    assert_eq!((open(Win::Character), open(Win::Map)), (false, true));
    assert_eq!(t.g.panel, Panel::World);
}

/// A window with things in it has keys for them. Pressed on a thing they
/// belong to it, anywhere else to the game.
#[test]
fn the_things_in_a_window_have_keys() {
    let mut t = Table::with("world", Fill::Full, |_| {});
    t.open();
    let grid = own(&t.g);
    let all = t.g.items_order(grid);
    let first = Id::Cell(grid, 0);
    t.over(first);
    t.frame();
    t.key(Dik::DELETE);
    assert!(!t.g.items_order(grid).contains(&all[0]), "{}", t.g.note);
    t.chord(Dik::LCONTROL, Dik::Z);
    assert_eq!(t.g.items_order(grid), all, "{}", t.g.note);
    // T shows it and puts it away again, also while its tooltip stands.
    t.rest(first);
    t.key(Dik::T);
    assert!(t.g.ui.windows.open(Win::Examine));
    t.rest(first);
    t.key(Dik::T);
    assert!(!t.g.ui.windows.open(Win::Examine) && t.is_open());
    // With nothing under the pointer and nothing marked.
    t.g.ui.picked.clear();
    let ground = t.ground();
    t.to(ground);
    t.frame();
    for dik in [Dik::V, Dik::H, Dik::T] {
        assert!(!t.g.stroke(&t.h.clone(), dik), "{dik:?}");
    }
}

#[test]
fn the_search_of_a_window_hides_things() {
    let mut t = Table::with("world", Fill::Full, |_| {});
    t.open();
    let grid = own(&t.g);
    let all = t.g.items_order(grid);
    t.chord(Dik::LCONTROL, Dik::F);
    assert_eq!(t.g.ui.focus, Some(Field::Search(WIN)));
    for _ in 0..3 {
        t.letter(Dik::Q, "q");
    }
    assert_eq!(t.g.ui.search(WIN).text(), "qqq");
    t.frame();
    assert!(t.g.items_order(grid).is_empty());
    // Leaving the field changes nothing, a new window shows everything.
    t.key(Dik::ESCAPE);
    assert!(t.is_open() && t.g.items_order(grid).is_empty());
    t.key(Dik::ESCAPE);
    t.wait(400);
    t.open();
    assert_eq!(t.g.items_order(grid), all);
}

/// An arrow key that leads through a window does not move the camera as well,
/// and it goes on while it is held.
#[test]
fn a_held_arrow_goes_on_in_the_window_alone() {
    let mut t = Table::with("world", Fill::Full, |_| {});
    let hold = |t: &mut Table, down: bool| {
        let dik = Dik::RIGHT;
        t.input.inject(Injection::Key { dik, down }, t.now);
        t.frame();
    };
    t.open();
    let all = t.g.items_order(own(&t.g));
    let at = |t: &Table| {
        let [key] = t.g.ui.picked.keys[..] else {
            panic!("{:?}", t.g.ui.picked)
        };
        all.iter().position(|k| *k == key).expect("in the bag")
    };
    hold(&mut t, true);
    assert_eq!(at(&t), 0);
    t.wait(300);
    assert_eq!(at(&t), 0, "not at once");
    t.wait(300);
    let n = at(&t);
    assert!((3..=6).contains(&n), "{n}");
    hold(&mut t, false);
    t.wait(300);
    assert_eq!(at(&t), n);
    assert_eq!(t.g.hud.anchor, None, "the camera stays");
    // Without a window it is a key for the camera.
    t.key(Dik::ESCAPE);
    hold(&mut t, true);
    t.frame();
    assert!(t.g.hud.anchor.is_some());
}

/// The mouse rests on one foe and the key goes on to the next. Whoever is
/// named, marked and struck is the same one, until the mouse moves again.
#[test]
fn a_foe_chosen_by_key_counts_until_the_mouse_moves() {
    use crate::gate::ui::view::{bits::pointed, target::view};
    let mut t = Table::with("world fight", Fill::Full, |g| {
        let foe = g.team();
        assert!(g.units.len() > foe + 1, "two foes are needed");
        for i in foe..g.units.len() {
            g.units[i].engaged = true;
        }
        g.order = (0..g.units.len()).collect();
    });
    t.wait(400);
    let (under, at) = t.foe();
    t.to(at);
    t.wait(100);
    let named = |t: &Table| pointed(&t.g, t.g.ui.hot.map(|h| h.0));
    assert_eq!(named(&t), Some(under));
    for _ in 0..3 {
        t.key(Dik::RBRACKET);
        t.wait(100);
        assert_eq!(named(&t), t.g.target);
        // The picture itself, and not only what is asked between two pictures.
        assert_eq!(t.g.ui.screen.hover, t.g.target);
        let panel = view(&t.g, &t.g.ui.screen).expect("somebody is chosen");
        assert_eq!(Some(panel.unit), t.g.target);
        if t.g.target != Some(under) {
            assert_eq!(t.g.pointer_words(&t.g.ui), None);
        }
    }
    if t.g.target == Some(under) {
        t.key(Dik::RBRACKET);
        t.wait(100);
    }
    assert_ne!(t.g.target, Some(under));
    t.to([at[0] + 1., at[1]]);
    t.wait(100);
    assert_eq!(named(&t), Some(under));
}

/// F10 puts everything away. A key for a window shows it again, also one that
/// was open all the time, and Esc brings the rest back before it closes it.
#[test]
fn a_window_called_while_all_is_hidden_is_seen() {
    let mut t = Table::new("world");
    t.g.ui.wire.probe = None;
    let floor = |t: &Table, w| t.g.ui.spots.iter().any(|s| s.on == Surface::Win(w));
    t.show(Win::Character);
    t.wait(300);
    assert!(floor(&t, Win::Character));
    for key in [Dik::I, Dik::ESCAPE] {
        t.key(Dik::F10);
        t.wait(100);
        assert!(t.g.hud.hidden && !floor(&t, Win::Character));
        t.key(key);
        t.wait(300);
        assert!(!t.g.hud.hidden && floor(&t, Win::Character), "{key:?}");
    }
    t.key(Dik::ESCAPE);
    t.wait(300);
    assert!(!t.g.ui.windows.any());
}

/// The words of a place on the bar do not lie over the window a key just called,
/// and come back as soon as the pointer moves.
#[test]
fn a_new_window_puts_the_resting_words_away() {
    let mut t = Table::with("world", Fill::Full, |g| g.ui.wire.probe = None);
    let says = |s: &&Spot| s.traits.has(Traits::TIP) && s.rect[1] > 400.;
    let ids: Vec<Id> = t.g.ui.spots.iter().filter(says).map(|s| s.id).collect();
    let place = ids.into_iter().find(|&id| {
        t.rest(id);
        t.tip()
    });
    let place = place.expect("a place on the bar with words");
    t.key(Dik::I);
    t.wait(600);
    assert!(t.g.ui.windows.front().is_some());
    assert!(!t.tip());
    t.key(Dik::I);
    t.wait(600);
    t.to([3., 3.]);
    t.frame();
    t.rest(place);
    assert!(t.tip());
}

/// Enter strikes or ends the turn. Nobody who reads a page means that, but a
/// question in the middle still gets its answer, and a card about a foe is
/// there to fight by.
#[test]
fn enter_does_not_strike_from_behind_a_page() {
    let state = |t: &Table| (t.g.round, t.g.turn, t.g.phase, t.g.hero().acted);
    let quiet = |t: &Table| !t.g.queue.waiting() && t.g.walk.is_none();
    for dik in [Dik::I, Dik::N, Dik::K, Dik::L, Dik::J, Dik::M, Dik::TAB] {
        let mut t = Table::duel();
        t.g.ui.wire.probe = None;
        let ground = t.ground();
        t.to(ground);
        let before = state(&t);
        t.key(dik);
        t.wait(300);
        assert!(t.g.ui.windows.any(), "{dik:?} opens a window");
        for enter in [Dik::RETURN, Dik::NUMPADENTER] {
            t.key(enter);
            t.wait(100);
            assert_eq!(state(&t), before, "{dik:?}: {}", t.g.note);
            assert!(quiet(&t), "{dik:?}: {}", t.g.note);
        }
        while t.g.ui.windows.any() {
            t.key(Dik::ESCAPE);
            t.wait(300);
        }
        t.key(Dik::RETURN);
        t.frame();
        assert_ne!(state(&t), before, "{dik:?}: free again: {}", t.g.note);
    }
    let mut t = Table::duel();
    t.g.ui.wire.probe = None;
    let (foe, _) = t.foe();
    let before = state(&t);
    assert!(t.g.pass_on(Panel::Examine(foe), false));
    t.wait(300);
    assert!(t.g.ui.windows.any());
    t.key(Dik::RETURN);
    t.frame();
    assert_ne!(state(&t), before, "beside a card: {}", t.g.note);

    let mut t = Table::new("world reaction");
    t.g.ui.wire.probe = None;
    t.key(Dik::I);
    t.wait(400);
    assert!(t.g.ui.windows.any() && t.g.phase == Phase::React);
    t.g.ui.wire.log.clear();
    t.key(Dik::RETURN);
    let answered = !t.g.ui.wire.log.is_empty() || t.g.phase != Phase::React;
    assert!(answered, "the question is not part of the window");
}

/// Shift and a number are moves with a name of their own, also while the box
/// asks. The same number alone answers it.
#[test]
fn a_named_move_is_no_row_of_the_box() {
    let answers = |t: &Table| {
        let defends = |d: &Does| matches!(d, Does::Act(Action::Defend(_)));
        t.g.ui.wire.log.iter().any(defends)
    };
    for (shift, row) in [(true, false), (false, true)] {
        let mut t = Table::new("world reaction");
        t.wait(400);
        t.g.ui.wire.log.clear();
        t.g.note.clear();
        if shift {
            t.chord(Dik::LSHIFT, Dik::KEY1);
        } else {
            t.key(Dik::KEY1);
        }
        t.frame();
        assert_eq!(answers(&t), row, "{:?}", t.g.ui.wire.log);
        // Both parry. The named move strikes back once everybody has acted.
        assert_eq!(t.g.phase, Phase::Resolve);
        assert_eq!(t.g.guard, Defense::Parry(0));
        assert_eq!(t.g.rules.queue.len(), usize::from(shift));
    }
}
