//! The plate of the marked foe tells the chance the click has.
use super::*;
use crate::gate::ui::view;

fn plate(p: &Play) -> view::target::Strike {
    let v = view::target::view(&p.g, &view::State::default()).expect("a foe is marked");
    v.strike.expect("a strike is possible")
}

#[test]
fn the_plate_and_the_click_tell_one_chance() {
    // Beside the hero and a few steps away: the pointer is elsewhere, then on
    // the foe. The numbers of the plate never change.
    for away in [45., 200.] {
        let mut p = Play::new(Phase::Player, away);
        p.g.hud.new_screen = true;
        p.g.target = Some(1);
        p.g.look_at(&p.h, Pointed::default());
        assert!(p.g.hud.world.marked.is_some());
        let far = plate(&p);
        p.g.look_at(&p.h, Pointed::at(Action::Target(1)));
        assert!(p.g.hud.world.marked.is_none(), "nothing is asked twice");
        let near = plate(&p);
        assert!(near.chance.is_some_and(|n| n > 0));
        assert_eq!(far, near, "{away}");
    }
}

#[test]
fn the_way_to_the_pointer_stays_known() {
    let mut p = Play::new(Phase::Player, 200.);
    p.g.hud.new_screen = true;
    p.g.target = Some(1);
    let floor = Pointed {
        on: None,
        ground: Some(([-120., 0., 0.], true)),
    };
    p.g.look_at(&p.h, floor);
    let counts = |g: &Gate| (g.hud.world.search.count, g.hud.world.beside.count);
    let first = counts(&p.g);
    for _ in 0..5 {
        p.g.look_at(&p.h, floor);
    }
    assert_eq!(counts(&p.g), first, "no way is searched again");
}
