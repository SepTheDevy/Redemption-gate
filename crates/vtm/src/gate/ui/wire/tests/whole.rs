//! The example window of the blocks in the running game, with the things of the
//! leader in it. The same code is played through on the stage in
//! `look/example.rs`.
use super::*;
use crate::gate::{
    party::Person,
    ui::{
        game::Eyes,
        look::example::{self, Chest},
        spot::Key,
        tip::Tone,
    },
};

const CHEST: Win = Win::Examine;

fn people(g: &Gate) -> Vec<Person> {
    let party = &g.campaign.party;
    let others = party.others.iter().map(|o| o.person);
    std::iter::once(party.lead).chain(others).collect()
}
fn chest(g: &Gate, p: &mut Paint<'_, '_>, _: Win) {
    let s = State::default();
    let faces = people(g);
    let looks = |key: Key| match key {
        Key::Kind(item) => (item.icon(), Tone::Common),
        Key::Exact(_) => ("rubiesIcon", Tone::Rare),
    };
    let here = Chest {
        game: &Eyes { g, s: &s },
        grid: own(g),
        looks,
        faces: &faces,
    };
    example::chest(p, &here);
}
fn table() -> Table {
    let mut t = Table::with("world", Fill::Full, |g| g.ui.wire.probe = Some(chest));
    let now = t.g.ui.wire.now;
    t.g.ui.windows.toggle(CHEST, 0, now);
    t.wait(400);
    t
}
fn things(t: &Table, who: Person) -> usize {
    t.g.items_order(Grid::Bag(who)).len()
}

#[test]
fn the_drawn_window_moves_things_in_the_game() {
    let mut t = table();
    let lead = t.g.campaign.party.lead;
    let other = people(&t.g)[1];
    let grid = own(&t.g);
    let last = things(&t, lead) as u16 - 1;
    assert!(last > 4, "a full bag");
    t.click(Id::Cell(grid, 1));
    assert_eq!(t.g.ui.picked.keys.len(), 1);
    t.input.inject(
        Injection::Key {
            dik: Dik::LSHIFT,
            down: true,
        },
        t.now,
    );
    t.click(Id::Cell(grid, 3));
    t.input.inject(
        Injection::Key {
            dik: Dik::LSHIFT,
            down: false,
        },
        t.now,
    );
    t.frame();
    // Whatever is equipped stays out of the range.
    let count = t.g.ui.picked.keys.len();
    assert!((2..=3).contains(&count), "{count}");
    let (mine, theirs) = (things(&t, lead), things(&t, other));
    let face = t.middle(Id::Face(other));
    t.carry(Id::Cell(grid, 3), face);
    let over = t.g.ui.carry.as_ref().and_then(|c| c.over.clone());
    assert!(over.is_some(), "the face answers");
    t.button(LEFT, false);
    t.wait(100);
    assert_eq!(things(&t, lead), mine - count, "{}", t.g.note);
    assert!(things(&t, other) >= theirs);
}

#[test]
fn the_drawn_window_covers_the_world_and_closes() {
    let mut t = table();
    let [x, y, w, h] = t.spot(Id::Block(Surface::Win(CHEST))).rect;
    for n in 0..100 {
        let at = [
            x + w * (0.5 + (n % 10) as f32) / 10.,
            y + h * (0.5 + (n / 10) as f32) / 10.,
        ];
        let id = t.at(at);
        assert!(!matches!(id, Id::World | Id::Act(_)), "{id:?} at {at:?}");
    }
    t.click(Id::Close(CHEST));
    assert!(!t.g.ui.windows.open(CHEST));
    assert_eq!(t.g.panel, Panel::World);
}
