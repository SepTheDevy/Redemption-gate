//! What a press of End Turn does, and when.
use super::*;

/// The first moment of a foe's turn, with the foe far enough away to walk.
fn their_turn(foes: usize, frame: u32) -> Bout {
    let mut b = Bout::new(442, foes, frame);
    b.g.units[1].at = [-420., 90., 0.];
    b.g.act(&b.h, Action::End);
    b.picture();
    assert_eq!((b.g.phase, b.g.turn), (Phase::Enemy, 1));
    b
}

/// Two own figures and a foe who comes last.
fn pair() -> Bout {
    let mut b = Bout::new(442, 2, 16);
    let c = &mut b.g.campaign;
    c.party.others.push(party::Partner::wilhem());
    b.g.units[1].kind = Kind::Christof;
    b.g.units[1].person = Some(party::Person::Wilhem);
    b.g.units[1].at = [60., -200., 0.];
    b.g.units[1].f = Kind::Christof.opponent(&b.g.campaign);
    b.g.turns = vec![Default::default()];
    b.g.target = Some(2);
    b
}

#[test]
fn end_turn_acts_in_the_same_picture() {
    let mut b = Bout::new(442, 1, 16);
    b.tap(Dik::SPACE);
    b.picture();
    assert_eq!((b.g.phase, b.g.turn), (Phase::Enemy, 1));
}

#[test]
fn the_next_own_member_can_act_in_the_next_picture() {
    let mut b = pair();
    b.tap(Dik::SPACE);
    b.picture();
    assert_eq!((b.g.phase, b.g.turn), (Phase::Player, 1));
    assert_eq!(b.g.campaign.party.lead, party::Person::Wilhem);
    assert!(b.g.ready());
}

#[test]
fn a_nervous_second_press_does_not_end_the_turn_of_the_next_member() {
    let mut b = pair();
    b.tap(Dik::SPACE);
    b.wait(pace::QUIET - 60);
    b.tap(Dik::SPACE);
    b.wait(1_000);
    assert_eq!((b.g.phase, b.g.turn), (Phase::Player, 1));
    // One that comes later was meant.
    b.tap(Dik::SPACE);
    b.picture();
    assert_eq!((b.g.phase, b.g.turn), (Phase::Enemy, 2));
}

#[test]
fn a_press_from_before_the_own_turn_ends_nothing() {
    let foe = |g: &Gate| g.others_act();
    // Taps at every moment of the others' turns.
    for every in [16, 48, 112, 400] {
        let mut b = their_turn(2, 16);
        while foe(&b.g) || b.g.phase == Phase::React {
            if foe(&b.g) {
                b.tap(Dik::SPACE);
            } else {
                b.g.act(&b.h, Action::End);
            }
            b.wait(every);
        }
        let turn = (b.g.round, b.g.turn);
        b.wait(2_000);
        assert_eq!((b.g.round, b.g.turn), turn, "tapped every {every} ms");
        assert_eq!(b.g.phase, Phase::Player);
    }
    // And a key held from there into the own turn.
    let mut b = their_turn(2, 16);
    b.press(Dik::SPACE, true);
    while foe(&b.g) || b.g.phase == Phase::React {
        if b.g.phase == Phase::React {
            b.g.act(&b.h, Action::End);
        }
        b.picture();
    }
    let turn = (b.g.round, b.g.turn);
    b.wait(2_000);
    assert_eq!((b.g.round, b.g.turn), turn);
    assert_eq!(b.g.phase, Phase::Player);
}

#[test]
fn a_press_before_a_question_does_not_answer_it() {
    let mut b = their_turn(1, 16);
    while b.g.others_act() {
        b.tap(Dik::SPACE);
        b.picture();
    }
    assert_eq!(b.g.phase, Phase::React);
    let round = b.g.history.len();
    b.tap(Dik::SPACE);
    b.wait(400);
    assert_eq!((b.g.phase, b.g.history.len()), (Phase::React, round));
}

#[test]
fn space_makes_the_turn_of_a_foe_four_times_as_fast_until_a_question() {
    let plain = their_turn(1, 4).decision();
    let mut b = their_turn(1, 4);
    b.tap(Dik::SPACE);
    let quick = b.decision();
    assert!(
        quick.abs_diff(plain / pace::HURRY) <= 8,
        "{quick} of {plain}"
    );
    assert_eq!(b.g.phase, Phase::React);
    assert!(!b.g.tempo.hurry, "the hurry ends with the question");
    // Held down, it counts from a moment later, so that the press that ended
    // the own turn does not hurry the next one by itself.
    let mut b = Bout::new(442, 1, 4);
    b.g.units[1].at = [-420., 90., 0.];
    b.press(Dik::SPACE, true);
    b.picture();
    assert_eq!((b.g.phase, b.g.tempo.hurry), (Phase::Enemy, false));
    let held = b.decision();
    let expected = pace::HOLD + (plain - pace::HOLD) / pace::HURRY;
    assert!(held.abs_diff(expected) <= 16, "{held}, not {expected}");
}

#[test]
fn the_setting_changes_the_turns_of_others_only() {
    let turn = |foes| {
        let mut b = their_turn(1, 4);
        b.g.settings.foes = foes;
        b.decision()
    };
    let normal = turn(0);
    for (i, (name, rate)) in pace::SPEEDS.iter().enumerate() {
        let took = turn(i);
        assert!(took.abs_diff(normal * 1_000 / rate) <= 8, "{name} {took}");
    }
    // An own walk and an own blow take their time as before.
    let own = |foes| {
        let mut b = Bout::new(442, 1, 4);
        b.g.settings.foes = foes;
        b.g.units[1].at = [500., 0., 0.];
        b.g.attack(&b.h, Attack::Strike);
        assert!(b.g.walk.is_some() || b.g.pending.is_some());
        b.until(|g| g.ready())
    };
    assert_eq!(own(0), own(2));
}

#[test]
fn the_clips_of_others_keep_step_and_own_ones_never_change() {
    let mut b = their_turn(2, 16);
    b.g.settings.foes = 2;
    assert_eq!(b.g.foe_time(100), 250);
    b.g.phase = Phase::React;
    assert_eq!(b.g.foe_time(100), 100, "an answer has its time");
    b.g.phase = Phase::Player;
    assert_eq!(b.g.foe_time(100), 100);
    b.g.phase = Phase::Resolve;
    b.g.turn = HERO;
    assert_eq!(b.g.foe_time(100), 100, "an own blow lands at its own speed");
    b.g.turn = 1;
    assert_eq!(b.g.foe_time(100), 250);
}

#[test]
fn the_setting_is_kept_and_an_old_file_means_normal() {
    let mut b = Bout::new(1, 1, 16);
    b.g.act(&b.h, Action::Adjust(Adjust::Foes(2)));
    let text = serde_json::to_string(&b.g.settings).unwrap();
    let mut read: interface::Settings = serde_json::from_str(&text).unwrap();
    assert_eq!(read.foes, 2);
    read.foes = 70;
    read.sanitize();
    assert_eq!(read.foes, 2);
    let mut old: serde_json::Value = serde_json::from_str(&text).unwrap();
    old.as_object_mut().unwrap().remove("foes").unwrap();
    let old: interface::Settings = serde_json::from_value(old).unwrap();
    assert_eq!(old.foes, 0);
}
