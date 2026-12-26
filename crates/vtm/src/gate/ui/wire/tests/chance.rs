//! One blow has one chance, wherever it is told: at the pointer, on the plate
//! at the top, in the menu and in the window of the creature.
use super::*;
use crate::gate::{
    figures::{hundredths, percent},
    instinct::Intent,
    ui::{
        look::words,
        view::target,
        world::{Held, Pointed},
    },
};

/// A picture as the game makes it: the chances are weighed before it is drawn.
fn look(t: &mut Table) {
    t.frame();
    t.g.look_at(&t.h, Pointed::default());
}
/// The chance of a plain click on this foe, as the pointer would say it.
fn asked(t: &mut Table, foe: usize) -> Option<f32> {
    let at = Pointed::at(Action::Target(foe));
    t.g.aim(&t.h, at, Held::default()).chance
}
/// What the window of the creature writes about the blow.
fn written(t: &mut Table, foe: usize) -> Vec<String> {
    let on = Surface::Win(Win::Foe(foe as u8));
    let said = words::listen(|| t.frame());
    (said.into_iter().filter(|s| s.on == on))
        .map(|s| s.whole)
        .collect()
}

#[test]
fn a_blow_has_the_same_chance_everywhere() {
    let mut t = Table::duel();
    t.g.ui.wire.probe = None;
    t.wait(400);
    let (foe, _) = t.foe();
    // A foe who guards himself, so the bare roll is another number.
    for armour in [0, 3] {
        t.g.units[foe].f.armor = armour;
        t.g.target = Some(foe);
        assert!(t.g.pass_on(Panel::Examine(foe), false));
        t.wait(600);
        t.g.units[foe].condition.intent = Intent::Guard;
        look(&mut t);
        let chance = asked(&mut t, foe).expect("a foe in reach can be struck");
        let bare = {
            let k = t.g.usual_blow(foe);
            t.g.blow(crate::gate::HERO, k, Some(foe)).roll.chance
        };
        assert_ne!(bare.map(hundredths), Some(hundredths(chance)), "no guard");
        let lines = written(&mut t, foe);
        let hit = format!("{} to hit", percent(chance));
        assert!(lines.contains(&hit), "{hit}: {lines:?}");
        let plate = target::view(&t.g, &t.g.ui.screen).expect("the plate");
        let told = plate.strike.as_ref().and_then(|s| s.chance);
        assert_eq!(told, Some(hundredths(chance)), "the plate at the top");
    }
}

/// Who is too far away is not promised a chance in one place and refused in
/// the other.
#[test]
fn a_foe_out_of_reach_says_so_in_its_window() {
    let mut t = Table::duel();
    t.g.ui.wire.probe = None;
    t.wait(400);
    let (foe, _) = t.foe();
    t.g.remaining = 0.;
    t.g.units[foe].at[0] += 9. * crate::gate::METRE;
    assert!(t.g.pass_on(Panel::Examine(foe), false));
    t.wait(600);
    look(&mut t);
    assert_eq!(asked(&mut t, foe), None);
    let lines = written(&mut t, foe);
    assert!(!lines.iter().any(|l| l.ends_with("to hit")), "{lines:?}");
}

/// While somebody else acts the window says so. "Unavailable" helps nobody.
#[test]
fn a_blow_that_must_wait_says_for_whom() {
    let mut t = Table::duel();
    let (foe, _) = t.foe();
    let k = t.g.usual_blow(foe);
    for (phase, why) in [
        (Phase::React, "Choose a defense first."),
        (Phase::Enemy, "Enemy turn."),
        (Phase::Ally, "Ally turn."),
    ] {
        t.g.phase = phase;
        assert_eq!(t.g.strike_reason(k, foe).as_deref(), Some(why));
    }
}

/// Never certain while it can fail, never hopeless while it can work.
#[test]
fn a_chance_is_rounded_with_care() {
    for (p, n) in [
        (0., 0),
        (0.001, 1),
        (0.004, 1),
        (0.246, 25),
        (0.995, 99),
        (0.9999, 99),
        (0.999_999_9, 100),
        (1., 100),
        (1.000_000_1, 100),
    ] {
        assert_eq!(hundredths(p), n, "{p}");
        assert_eq!(percent(p), format!("{n}%"));
    }
}
