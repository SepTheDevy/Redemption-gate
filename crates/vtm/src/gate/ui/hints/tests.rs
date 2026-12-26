use super::super::super::{Kind, Unit};
use super::super::settings::tests::{Folder, game};
use super::*;
use crate::gate::saver;
use crate::gate::ui::ease::Motion;

/// Lets the time run and gives the last line drawn.
fn pass(g: &mut Gate, ms: u32) -> Option<String> {
    let mut last = None;
    for _ in 0..ms / 100 {
        last = g.hint_line(100, false);
    }
    last
}
fn foe(g: &mut Gate, engaged: bool) {
    let mut u = Unit::new(20 + g.units.len() as i32, 372, Kind::Rat, [55., 0., 0.], 7);
    u.f = Kind::Rat.opponent(&g.campaign);
    u.engaged = engaged;
    g.units.push(u);
    g.hud.views.visible = vec![true; g.units.len()];
}

#[test]
fn a_hint_comes_once_and_goes_when_the_player_has_done_it() {
    let f = Folder::new();
    let mut g = game(&f.0);
    assert_eq!(pass(&mut g, 900), None, "too early");
    let walk = Some("Click the ground to walk there.".to_owned());
    assert_eq!(pass(&mut g, 1_000), walk);
    g.learn("walk");
    assert_eq!(pass(&mut g, 60_000), None);
    // The next game remembers it.
    saver::flush();
    let mut g = game(&f.0);
    assert_eq!(pass(&mut g, 60_000), None);
    g.show_hints_again();
    assert_eq!(pass(&mut g, 2_000), walk);
    // Nobody follows it: it goes by itself and does not come back.
    assert_eq!(pass(&mut g, 13_000), None);
    assert_eq!(pass(&mut g, 60_000), None);
}

#[test]
fn hints_wait_for_questions_windows_and_enemies() {
    let f = Folder::new();
    let mut g = game(&f.0);
    assert!(pass(&mut g, 2_000).is_some());
    assert_eq!(g.hint_line(100, true), None, "a question is open");
    for phase in [
        Phase::Enemy,
        Phase::Ally,
        Phase::React,
        Phase::Resolve,
        Phase::Defeat,
    ] {
        g.phase = phase;
        assert_eq!(pass(&mut g, 30_000), None);
    }
    g.phase = Phase::Explore;
    g.panel = Panel::Inventory;
    assert_eq!(pass(&mut g, 30_000), None);
    g.panel = Panel::World;
    assert!(
        g.hint_line(100, false).is_some(),
        "the time stood still meanwhile"
    );
    // The switch for never.
    g.set_setting("hints", 0);
    assert_eq!(pass(&mut g, 60_000), None);
}

#[test]
fn a_hint_shows_the_players_own_key() {
    let f = Folder::new();
    let mut g = game(&f.0);
    g.learn("walk");
    g.learn("sneak");
    g.rules.sneaking = true;
    g.rules.stepping = true;
    g.desk.hints = Hints::default();
    foe(&mut g, false);
    let line = pass(&mut g, 2_000).unwrap();
    assert_eq!(line, "Hold Shift to see what the guards see.");
    // Another hint fits now as well, but there is only ever one.
    g.campaign.played.0 = 60 * MINUTE;
    assert_eq!(pass(&mut g, 1_000), Some(line));
    g.hud.cones = true;
    assert_eq!(g.hint_line(100, false), None, "done");
    assert_eq!(pass(&mut g, REST - 1_000), None, "peace after a hint");
    assert!(pass(&mut g, 3_000).is_some());
}

#[test]
fn a_hint_whose_moment_passed_comes_again_only_if_nobody_could_read_it() {
    let f = Folder::new();
    let mut g = game(&f.0);
    for id in ["attack", "dice", "next", "end"] {
        g.learn(id);
    }
    let walk = |line: Option<String>| line.is_some_and(|l| l.starts_with("Click the ground"));
    assert!(walk(pass(&mut g, 2_000)));
    g.phase = Phase::Player;
    assert_eq!(pass(&mut g, 5_000), None);
    g.phase = Phase::Explore;
    assert!(walk(pass(&mut g, 2_000)), "it was too short to read");
    pass(&mut g, 4_000);
    g.phase = Phase::Player;
    assert_eq!(pass(&mut g, 5_000), None);
    g.phase = Phase::Explore;
    assert_eq!(pass(&mut g, 60_000), None, "once");
}

#[test]
fn a_command_without_a_key_has_no_hint() {
    let f = Folder::new();
    let mut g = game(&f.0);
    let all = g.hint_book();
    assert_eq!(all.len(), HINTS.len());
    assert!(all.iter().all(|l| !l.text.contains('{') && !l.learned));
    let map = g.keys.name(Bind::Map);
    let line = format!("Press {map} to open the map.");
    assert!(all.iter().any(|l| l.text == line));
    g.keys.listen = Some((Bind::Map, 0));
    g.try_key(vtm_platform::input::Dik::BACK, true);
    assert_eq!(g.hint_book().len(), HINTS.len() - 1);
}

#[test]
fn the_fight_has_its_own_hints() {
    let f = Folder::new();
    let mut g = game(&f.0);
    foe(&mut g, true);
    foe(&mut g, true);
    (g.phase, g.round, g.order) = (Phase::Player, 1, vec![0, 1, 2]);
    // The first strike is a click. The way on comes first, and the menu with
    // the other strikes is still news.
    g.note.clear();
    g.units[0].acted = true;
    g.hint_done(Action::Against(1, crate::gate::Attack::Strike));
    let end = pass(&mut g, 2_000).unwrap();
    assert!(end.ends_with("to end your turn."), "{end}");
    g.learn("end");
    pass(&mut g, REST);
    assert_eq!(pass(&mut g, 2_000), None, "nothing left to do in this turn");
    (g.round, g.units[0].acted) = (2, false);
    assert!(
        pass(&mut g, 2_000)
            .unwrap()
            .starts_with("Right-click a foe")
    );
    g.learn("attack");
    g.learn("dice");
    pass(&mut g, REST);
    assert!(pass(&mut g, 2_000).unwrap().ends_with("pick the next foe."));
}

#[test]
fn the_log_is_no_news_before_the_first_fight() {
    let f = Folder::new();
    let mut g = game(&f.0);
    let log = |g: &Gate| (Hint::find("log").unwrap().when)(g);
    assert!(!log(&g), "a line about the place is nothing to look up");
    let roll = crate::gate::Roll::default();
    g.feed = vec![crate::gate::combat_log::Entry::torch(
        "Rat".into(),
        &roll,
        3,
    )];
    assert!(log(&g));
}

#[test]
fn the_new_windows_teach_their_own_keys() {
    let f = Folder::new();
    let mut g = game(&f.0);
    let learned = |g: &Gate, id: &str| (Hint::find(id).unwrap().learned)(g);
    for (id, win, tab) in [
        ("log", Win::Journal, LOG),
        ("journal", Win::Journal, 0),
        ("map", Win::Map, 0),
        ("bag", Win::Character, BAG),
        ("bag", Win::Party, 0),
    ] {
        assert!(!learned(&g, id), "{id}");
        g.ui.windows.show(win, tab, 0);
        assert!(learned(&g, id), "{id}");
        g.ui.windows.close(win, 0);
        g.ui.windows.tick(10_000, Motion { less: false });
    }
}

#[test]
fn hints_are_short_and_have_their_own_names() {
    for (n, h) in HINTS.iter().enumerate() {
        assert!(h.text.len() <= 70 && h.text.ends_with('.'), "{}", h.text);
        assert!(!h.text.contains(['!', '\u{2014}']), "{}", h.text);
        assert_eq!(h.text.contains("{key}"), h.key.is_some(), "{}", h.id);
        assert!(HINTS[..n].iter().all(|o| o.id != h.id), "{}", h.id);
    }
}
