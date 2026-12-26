//! The bright line: who gets one, how it comes and goes, and that nothing is
//! left when nothing is pointed at.
use super::*;
use crate::scene3d::outline::OutlineKind;

fn things(g: &Gate) -> Vec<Target> {
    (0..g.sites.len()).map(Target::Thing).collect()
}

#[test]
fn a_line_comes_and_goes_in_80_ms() {
    let (foe, mut glow) = (Target::Foe(1), outline::Glow::default());
    let wanted = [(foe, OutlineKind::Foe, false)];
    glow.step(&[], 1000);
    assert!(glow.lit.is_empty());
    glow.step(&wanted, 1020);
    assert!((glow.lit[0].strength - 0.25).abs() < 0.01);
    glow.step(&wanted, 1080);
    assert_eq!(glow.lit[0].strength, 1.);
    glow.step(&[], 1120);
    assert!((glow.lit[0].strength - 0.5).abs() < 0.01);
    glow.step(&[], 1160);
    assert!(glow.lit.is_empty());
}

#[test]
fn every_kind_has_its_line() {
    let mut p = Play::new(Phase::Player, 400.);
    p.chest([200., 0., 0.]);
    let g = &mut p.g;
    assert_eq!(g.outline_kind(Target::Friend(0)), Some(OutlineKind::Party));
    assert_eq!(g.outline_kind(Target::Foe(1)), Some(OutlineKind::Foe));
    assert_eq!(g.outline_kind(Target::Thing(0)), Some(OutlineKind::Thing));
    assert_eq!(g.outline_kind(Target::Thing(9)), None);
    assert_eq!(g.outline_kind(Target::Nothing), None);
    g.units[1].f.wounds = 99;
    assert!(!g.units[1].alive());
    assert_eq!(g.outline_kind(Target::Foe(1)), Some(OutlineKind::Thing));
}

#[test]
fn nothing_pointed_at_means_no_line() {
    let mut p = Play::new(Phase::Explore, 900.);
    p.g.hud.world.aim = None;
    p.g.ui.hot = None;
    assert!(p.g.outlined(&[]).is_empty());
}

#[test]
fn the_names_show_every_thing_but_at_most_forty() {
    let mut p = Play::new(Phase::Explore, 900.);
    for i in 0..60 {
        p.chest([100. + 8. * i as f32, 60., 0.]);
    }
    p.g.look_for_things(&p.h);
    assert!(p.g.hud.world.glow.borrow().things.is_none());
    p.g.hud.labels = true;
    p.g.look_for_things(&p.h);
    let found = p.g.hud.world.glow.borrow().things.clone().unwrap().1;
    assert!(
        !found.is_empty() && found.len() <= outline::MOST,
        "{}",
        found.len()
    );
    p.g.panel = Panel::Inventory;
    p.g.look_for_things(&p.h);
    assert!(p.g.hud.world.glow.borrow().things.is_none());
}

#[test]
fn a_thing_pointed_at_has_one_line_only() {
    let mut p = Play::new(Phase::Explore, 900.);
    p.chest([200., 0., 0.]);
    p.g.panel = Panel::Examine(1);
    let all = p.g.outlined(&things(&p.g));
    assert_eq!(
        all,
        [
            (Target::Foe(1), OutlineKind::Foe, false),
            (Target::Thing(0), OutlineKind::Thing, true),
        ]
    );
    p.g.phase = Phase::Defeat;
    assert!(p.g.outlined(&things(&p.g)).is_empty());
}

/// Whoever is being read about is marked, also while the pointer is elsewhere.
#[test]
fn the_creature_of_an_open_window_keeps_its_line() {
    let mut p = Play::new(Phase::Explore, 300.);
    p.g.hud.new_screen = true;
    p.g.hud.world.aim = None;
    p.g.ui.hot = None;
    p.g.ui
        .windows
        .show(crate::gate::ui::window::Win::Foe(1), 0, 0);
    let line = [(Target::Foe(1), OutlineKind::Foe, false)];
    assert_eq!(p.g.outlined(&[]), line);
    p.g.ui
        .windows
        .close(crate::gate::ui::window::Win::Foe(1), 10);
    assert!(p.g.outlined(&[]).is_empty());
}
