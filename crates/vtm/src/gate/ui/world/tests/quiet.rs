//! Between fights the world stays quiet, and a refusal is said where one looks.
use super::*;

fn stroll() -> Play {
    let mut p = Play::new(Phase::Explore, 300.);
    p.g.hud.new_screen = true;
    p.frames(1);
    p
}
/// The pointer rests there, as in a picture.
fn rest(p: &mut Play, at: Pointed) {
    let aim = p.aim(at, NONE);
    p.g.hud.world.aim = Some(std::rc::Rc::new(aim));
}

#[test]
fn a_refused_press_says_why_at_the_pointer_and_only_then() {
    let mut p = stroll();
    let nowhere = Pointed {
        ground: Some(([9000., 9000., 0.], false)),
        ..Pointed::default()
    };
    rest(&mut p, nowhere);
    assert!(p.g.hud.world.aim.as_ref().unwrap().reason().is_some());
    assert_eq!(p.g.pointer_words(&p.g.ui), None, "a hover says nothing");
    p.press(nowhere, NONE);
    let said = p.g.pointer_words(&p.g.ui).expect("the reason");
    assert!(!said.rows[0].0.is_empty());
    assert!(p.g.note.is_empty(), "it stands in one place: {}", p.g.note);
    p.g.ui.wire.now += 2000;
    assert_eq!(p.g.pointer_words(&p.g.ui), None);
    // The next press begins anew.
    p.press(nowhere, NONE);
    p.press(floor(-60., 0.), NONE);
    assert_eq!(p.g.refused(&p.g.ui), None);
    // The old screen keeps its line.
    p.g.hud.new_screen = false;
    p.press(nowhere, NONE);
    assert!(!p.g.note.is_empty() && p.g.refused(&p.g.ui).is_none());
}

#[test]
fn the_way_is_drawn_only_where_it_counts() {
    let mut p = stroll();
    assert!(!p.g.shows_way());
    p.g.phase = Phase::Player;
    assert!(p.g.shows_way());
    p.g.phase = Phase::Explore;
    p.g.rules.stepping = true;
    assert!(p.g.shows_way());
    p.g.rules.stepping = false;
    p.input.inject(
        Injection::Key {
            dik: Dik::LSHIFT,
            down: true,
        },
        p.now,
    );
    p.frames(1);
    assert!(p.g.shows_way());
}

#[test]
fn whoever_is_seen_across_a_hall_answers_the_pointer() {
    let mut p = stroll();
    p.chest([900., 0., 0.]);
    p.g.hud.views.visible = vec![true; 2];
    let far = |p: &mut Play| p.g.names(&p.h).iter().any(|n| n.text == "Chest");
    assert!(far(&mut p) && p.g.pointer_reach() > 900.);
    p.g.hud.new_screen = false;
    assert!(p.g.pointer_reach() < 900.);
}
