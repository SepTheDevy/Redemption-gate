//! While others act only the commands of the figures wait. Looking never does.
use super::*;
use crate::gate::ui::check::stage::{self, Fill, Stage};

fn elsewhere() -> [(&'static str, Bout); 2] {
    let mut walking = Bout::new(442, 1, 16);
    walking.g.units[1].at = [-420., 90., 0.];
    walking.g.act(&walking.h, Action::End);
    walking.until(|g| g.walk.is_some());
    let mut asked = Bout::new(442, 1, 16);
    asked.g.act(&asked.h, Action::End);
    asked.until(|g| g.phase == Phase::React);
    asked.wait(400);
    [("a foe walks", walking), ("a question waits", asked)]
}

#[test]
fn every_window_opens_and_closes_while_others_act() {
    for (when, mut b) in elsewhere() {
        let state = (b.g.phase, b.g.turn, b.g.round);
        for panel in [
            Panel::Inventory,
            Panel::Sheet,
            Panel::Map,
            Panel::Log,
            Panel::Journal,
            Panel::Maneuvers(1),
            Panel::Planner,
            Panel::Keys,
        ] {
            b.g.act(&b.h, Action::Open(panel));
            assert_eq!(b.g.panel, panel, "{when}, {panel:?}");
            b.wait(100);
            assert_eq!((b.g.phase, b.g.turn, b.g.round), state, "{when}");
            b.g.act(&b.h, Action::Open(panel));
            if b.g.panel != Panel::World {
                b.g.act(&b.h, Action::Close);
            }
            assert_eq!(b.g.panel, Panel::World, "{when}, {panel:?}");
        }
        assert!(!b.g.note.contains("Wait"), "{}", b.g.note);
        b.decision();
    }
}

#[test]
fn a_walking_foe_can_be_right_clicked() {
    let [(_, mut b), _] = elsewhere();
    let at = b.input.cursor();
    b.g.hud
        .lay(&[([at.0 - 9, at.1 - 9, 18, 18], Action::Target(1))]);
    b.g.pointer(&b.h, at, MouseEventKind::Button(MouseButton::Right, true));
    assert_eq!(b.g.panel, Panel::Context(1, at.0, at.1));
}

#[test]
fn a_line_of_the_log_opens_it_without_a_refusal() {
    let [(_, mut b), _] = elsewhere();
    b.g.note.clear();
    b.g.act(&b.h, Action::LogRow(0));
    assert_eq!((b.g.panel, b.g.note.as_str()), (Panel::Log, ""));
}

#[test]
fn the_camera_and_the_choice_of_a_foe_work_while_others_act() {
    for (when, mut b) in elsewhere() {
        b.g.hud.anchor = Some([0.; 3]);
        b.g.act(&b.h, Action::Recenter);
        assert!(b.g.hud.anchor.is_none(), "{when}");
        for (cmd, on) in [(Action::Group, true), (Action::Group, false)] {
            b.g.act(&b.h, cmd);
            assert_eq!(b.g.hud.detached, on, "{when}");
        }
        b.g.act(&b.h, Action::Group);
        let phase = b.g.phase;
        b.press(Dik::UP, true);
        b.wait(200);
        assert!(b.g.hud.anchor.is_some(), "{when}");
        assert_eq!(b.g.phase, phase, "{when}");
        b.press(Dik::UP, false);
        b.g.target = None;
        b.g.act(&b.h, Action::Next);
        assert_eq!(b.g.target, Some(1), "{when}");
    }
}

/// Which of these places tell something about themselves.
fn tips(phase: Phase, walking: bool) -> Vec<(Action, bool)> {
    let (mut g, h) = stage::scene(Fill::Plain);
    let mut drawing = Stage::bare();
    g.phase = phase;
    let foe = g.team();
    if phase != Phase::Player {
        g.turn = g.order.iter().position(|&i| i == foe).unwrap();
    }
    if walking {
        g.timer = 100;
    }
    let mut places = Vec::new();
    drawing.draw(&mut g, stage::AWAY);
    for (r, a) in g.hud.regions().collect::<Vec<_>>() {
        // The two buttons that plan an attack belong to the own turn.
        if matches!(
            a,
            Action::Target(_) | Action::Slot(_) | Action::Open(_) | Action::Recenter
        ) && !matches!(a, Action::Open(Panel::Maneuvers(0) | Panel::Planner))
        {
            places.push((r, a));
        }
    }
    let told = places.iter().map(|(r, a)| {
        g.hud.clear_hover();
        drawing.draw(&mut g, (r[0] + r[2] / 2, r[1] + r[3] / 2));
        (*a, g.hud.last_tip.is_some())
    });
    let told = told.collect();
    drop(h);
    told
}

#[test]
fn everything_explains_itself_while_others_act() {
    let own = tips(Phase::Player, false);
    let told = own.iter().filter(|t| t.1).count();
    assert!(told > 10, "{told} of {}", own.len());
    for (phase, walking) in [
        (Phase::Enemy, true),
        (Phase::Resolve, true),
        (Phase::React, false),
    ] {
        assert_eq!(tips(phase, walking), own, "{phase:?}");
    }
}
