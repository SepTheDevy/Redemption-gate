//! The cards with everything beside them, painted without the game.
use super::super::shots::{AWAY, draw, powers};
use super::*;
use crate::gate::{
    Person,
    ui::{
        Ui,
        check::stage::{self, Fill, Stage},
        spot::Spot,
        view::State,
        window::{SHEET, Win},
    },
};

const SIZES: [(u32, u32); 3] = [(1920, 1080), (1280, 720), (3440, 1440)];

/// Four heroes in a fight, with more effects on the first than fit beside him.
fn fight(pixels: (u32, u32)) -> Gate {
    let mut all = stage::WINDOWS.iter();
    let open = all.find(|w| w.0 == "world fight").unwrap().1;
    let (mut g, _h) = stage::open(open, pixels, Fill::Full);
    powers(&mut g);
    g
}
/// Where the squares beside the first card stand, in the order of the view.
fn squares(g: &Gate, ui: &Ui, all: &[Spot]) -> Vec<Rect> {
    let v = view(g, &ui.screen);
    let at = |m: &Mark| all.iter().find(|s| s.id == m.id).unwrap().rect;
    v.cards[0].marks.iter().map(at).collect()
}

#[test]
fn a_second_column_opens_while_nothing_stands_there() {
    let mut stage = Stage::bare();
    for pixels in SIZES {
        let g = fight(pixels);
        let mut ui = Ui::default();
        let all = draw(&mut stage.images, &g, &mut ui, AWAY, 1000);
        let free = squares(&g, &ui, &all);
        assert_eq!(free.len(), 2 * MARKS, "{pixels:?}");
        let left = |n: usize| free[n][0];
        assert!((0..MARKS).all(|n| left(n) == left(0) && left(MARKS + n) == left(MARKS)));
        assert!(left(MARKS) >= left(0) + free[0][2], "{pixels:?}");
        // A window comes to lie there: one column is left, where it was.
        ui.windows.show(Win::Journal, 0, 1000);
        ui.windows.put(Win::Journal, [0., 0., 900., 700.]);
        let all = draw(&mut stage.images, &g, &mut ui, AWAY, 3000);
        assert_eq!(squares(&g, &ui, &all), free[..MARKS], "{pixels:?}");
        // It leaves again.
        ui.windows.close(Win::Journal, 3000);
        let all = draw(&mut stage.images, &g, &mut ui, AWAY, 9000);
        assert_eq!(squares(&g, &ui, &all), free, "{pixels:?}");
    }
}

#[test]
fn the_card_of_whoever_the_windows_show_is_marked() {
    let mut stage = Stage::bare();
    let g = fight(SIZES[0]);
    let mut ui = Ui::default();
    let mut marked = |ui: &mut Ui, now| {
        draw(&mut stage.images, &g, ui, AWAY, now);
        let v = view(&g, &ui.screen);
        let mut all = v.cards.iter().filter(|c| c.selected).map(|c| c.person);
        (all.next(), all.next())
    };
    assert_eq!(marked(&mut ui, 1000), (Some(Person::Christof), None));
    ui.windows.show(Win::Character, SHEET, 1000);
    ui.windows.viewed = Some(Person::Serena);
    assert_eq!(marked(&mut ui, 2000), (Some(Person::Serena), None));
    ui.windows.close(Win::Character, 2000);
    assert_eq!(marked(&mut ui, 9000), (Some(Person::Christof), None));
}

/// Nothing is lost: what has no square of its own stands in the last one, and
/// everything says how long it stays.
#[test]
fn every_effect_is_told_with_its_time() {
    let mut g = fight(SIZES[0]);
    let mut s = State::default();
    for wide in [false, true] {
        s.party.wide = wide;
        for c in view(&g, &s).cards {
            let all = g.effects(c.unit);
            let own = c.marks.iter().filter(|m| !m.icon.is_empty()).count();
            for (m, e) in c.marks.iter().zip(&all).take(own) {
                assert_eq!(m.tip.title, e.label);
                assert_eq!(m.tip.foot, e.lasts.words().unwrap_or_default());
            }
            let rest = c.marks.get(own).map_or(0, |m| m.tip.rows.len());
            assert_eq!(own + rest, all.len(), "{} wide {wide}", c.name);
        }
    }
    // Without armour that comes first, and all keep a number of their own.
    g.campaign.journey.vitae = None;
    g.units[0].f.armor = 0;
    for (wide, room) in [(false, MARKS), (true, 2 * MARKS)] {
        s.party.wide = wide;
        let marks = &view(&g, &s).cards[0].marks;
        assert!(marks[0].broken && marks.len() == room, "{}", marks.len());
        let twice = |m: &&Mark| marks.iter().filter(|o| o.id == m.id).count() > 1;
        assert!(!marks.iter().any(|m| twice(&m)));
    }
}
