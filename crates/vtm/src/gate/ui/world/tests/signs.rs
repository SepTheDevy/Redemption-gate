//! What the world shows by itself, asked of a running game.
use super::*;
use crate::gate::ui::{spot::Id, tip::Row};

fn fight() -> Play {
    let mut p = Play::new(Phase::Player, 90.);
    p.g.hud.new_screen = true;
    p.frames(1);
    p
}

#[test]
fn a_strike_leaves_one_number_and_a_vain_one_a_word() {
    let mut p = fight();
    p.g.units[1].f.wounds += 3;
    p.g.watch_harm();
    let now = p.g.ui.wire.now;
    // A place that nobody sees tells nothing, this one may lie outside.
    if p.g.hud.views.spot(p.g.units[1].at).is_some() {
        assert_eq!(p.g.hud.world.rise.texts(now), ["-3"]);
        let who = p.g.units[1].id;
        p.g.hud.world.rise.say(who, "Miss");
        p.g.watch_harm();
        assert_eq!(p.g.hud.world.rise.texts(now), ["-3", "Miss"]);
    }
    p.g.settings.taste.rising = false;
    p.g.units[1].f.wounds += 1;
    p.g.watch_harm();
    assert!(!p.g.hud.world.rise.texts(now).contains(&"-1"));
}

#[test]
fn signs_tell_what_hinders_a_foe() {
    let mut p = fight();
    assert!(p.g.plights(1).is_empty());
    let round = p.g.round;
    let c = &mut p.g.units[1].condition;
    c.unbalanced = round;
    c.crippled = 1;
    let words: Vec<_> = p.g.plights(1).iter().map(|p| p.word).collect();
    assert_eq!(words, ["Off balance", "Limping"]);
    // Every sign has a shape of its own.
    let signs: Vec<_> = p.g.plights(1).iter().map(|p| p.sign).collect();
    assert_ne!(signs[0], signs[1]);
    let tip = plates::tip(&p.g, 1).expect("something to tell");
    for w in words {
        let told = |r: &Row| matches!(r, Row::Text(t) if t.starts_with(w));
        assert!(tip.rows.iter().any(told), "{w}: {:?}", tip.rows);
    }
}

#[test]
fn everything_in_the_world_offers_a_menu() {
    let mut p = Play::new(Phase::Explore, 300.);
    p.chest([100., 40., 0.]);
    let (foe, chest) = (Action::Target(1), Action::Site(0));
    // The old screen keeps its own menu.
    assert_eq!(p.g.menu_at(chest), None);
    p.g.hud.new_screen = true;
    assert_eq!(p.g.menu_at(foe), Some(Target::Foe(1)));
    assert_eq!(p.g.menu_at(chest), Some(Target::Thing(0)));
    // The leader opens nothing in the world, his card does.
    assert_eq!(p.g.menu_at(Action::Target(HERO)), None);
    let choices = p.g.menu_for(&p.h, Target::Thing(0));
    p.g.hud.world.menu = Some(choices);
    let (title, lines) = p.g.world_menu(Target::Thing(0)).unwrap();
    assert_eq!(title, "Chest");
    assert!(!lines.is_empty());
    // Somebody who walks may be asked too, but a move in a fight runs out.
    p.press(floor(-90., 0.), NONE);
    assert!(p.g.walk.is_some());
    assert_eq!(p.g.menu_at(chest), Some(Target::Thing(0)));
    p.g.phase = Phase::Player;
    assert_eq!(p.g.menu_at(chest), None);
    p.g.walk = None;
    // A body has its menu too, and one that waits for a target has none.
    p.g.units[1].f.wounds = 99;
    p.g.phase = Phase::Explore;
    assert_eq!(p.g.menu_at(foe), Some(Target::Foe(1)));
    p.g.walk = None;
    p.g.phase = Phase::React;
    assert_eq!(p.g.menu_at(foe), None);
}

/// While others act the new screen never falls back to the old menu, and a foe
/// can still be examined, whoever walks at the moment.
#[test]
fn a_foe_can_be_looked_at_while_others_act() {
    let mut p = fight();
    p.chest([100., 40., 0.]);
    for phase in [Phase::Enemy, Phase::Ally, Phase::Resolve] {
        p.g.phase = phase;
        assert_eq!(p.g.menu_at(Action::Target(1)), Some(Target::Foe(1)));
        assert_eq!(p.g.menu_at(Action::Site(0)), None);
        assert_eq!(p.g.menu_at(Action::Target(HERO)), None);
        let menu = p.g.menu_for(&p.h, Target::Foe(1));
        assert!(menu.texts().any(|t| t == "Examine"));
        // An order may wait for the end of the own blow, for theirs it cannot.
        if phase == Phase::Resolve {
            continue;
        }
        // Nothing can be done now but looking, and every line says why.
        for l in &menu.lines {
            let looks = matches!(l.text.as_str(), "Examine" | "Show the place");
            let off = |l: &crate::gate::ui::menu::Line| l.off.is_some();
            assert!(looks != (off(l) || l.sub.iter().any(off)), "{l:?}");
        }
    }
    let at = p.input.cursor();
    for phase in [Phase::Player, Phase::Enemy, Phase::React, Phase::Resolve] {
        p.g.phase = phase;
        p.g.hud
            .lay(&[([at.0 - 9, at.1 - 9, 18, 18], Action::Target(1))]);
        let right = vtm_platform::input::MouseEventKind::Button(MouseButton::Right, true);
        p.g.pointer(&p.h, at, right);
        assert_eq!(p.g.panel, Panel::World, "{phase:?}");
    }
}

#[test]
fn a_row_of_signs_belongs_to_its_figure() {
    let p = fight();
    assert_eq!(plates::figure(&p.g, Id::Act(Action::Target(1))), Some(1));
    assert_eq!(plates::figure(&p.g, Id::Act(Action::Site(1))), None);
    assert_eq!(plates::press(&p.g, 1), Some(Action::Target(1)));
    assert_eq!(plates::press(&p.g, HERO), None);
}

#[test]
fn whoever_strikes_is_marked_while_the_question_is_open() {
    let mut p = fight();
    assert_eq!(p.g.threat(), None);
    p.g.phase = Phase::React;
    p.g.turn = 1;
    assert_eq!(p.g.threat(), Some((1, HERO)));
    let lines = p.g.outlined(&[]);
    assert!(lines.iter().any(|l| l.0 == Target::Foe(1)), "{lines:?}");
}
