use super::*;
use party::Person;
use vitae::{Power, Vitae};

mod costs;

/// The bar as it is at the start, but open.
const OPEN: Sight = Sight {
    rows: 2,
    locked: false,
};
const SHUT: Sight = Sight {
    rows: 2,
    locked: true,
};
/// A pulled divider is a change like every other one.
#[test]
fn undo_puts_a_divider_back() {
    let mut b = full();
    let (was, things) = (b.layout.dividers(), b.layout.picture());
    b.divide(0, 4, OPEN).unwrap();
    assert_ne!(b.layout.dividers(), was);
    b.undo(OPEN).unwrap();
    assert_eq!((b.layout.dividers(), b.layout.picture()), (was, things));
    // Put where it stood, it is no change and hides none.
    let mut b = full();
    b.divide(0, was[0], OPEN).unwrap();
    assert!(b.undo_reason(OPEN).is_some());
}

/// The places of two rows.
const SEEN: usize = 28;

/// Many different things without any meaning to the model.
fn t(n: usize) -> Tile {
    Tile::Use(Item::ALL[n])
}
fn spot(deck: usize, cell: usize) -> Spot {
    Spot { deck, cell }
}
/// A bar with things 0.. on the given cells of the first deck.
fn bar(cells: &[usize]) -> Bar {
    let mut b = Bar::default();
    for (n, &cell) in cells.iter().enumerate() {
        b.layout.set(spot(MOVES, cell), t(n));
    }
    b
}
/// Two full rows in the first deck.
fn full() -> Bar {
    bar(&(0..SEEN).collect::<Vec<_>>())
}
/// Every thing on the bar, in no order.
fn things(b: &Bar) -> Vec<String> {
    let mut all: Vec<_> = (b.layout.cells.iter().flatten())
        .filter(|&&t| t != Tile::Gap)
        .map(|t| format!("{t:?}"))
        .collect();
    all.sort();
    all
}
fn vampire(powers: bool) -> Campaign {
    let mut c = Campaign::starting(true, false, crate::gate::Level::Standard);
    let mut v = Vitae::christof(true);
    v.instructed = true;
    v.pool = 9;
    let dots = if powers { 2 } else { 0 };
    (v.celerity, v.potence) = (dots, dots);
    c.journey.vitae = Some(v);
    c
}
fn gate(c: Campaign) -> (Gate, Handle) {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut g = Gate::new(47, c, None);
    g.map = nav::Map::practice_floor();
    g.panel = Panel::World;
    let mut hero = Unit::new(1, 1, Kind::Christof, [0.; 3], 0);
    hero.f = Gate::equipped_fighter(&g.campaign, 0);
    hero.person = Some(Person::Christof);
    g.units = vec![hero];
    g.settings.tab = 0;
    g.blood_bar();
    (g, h)
}
/// The first turn against one near enemy.
fn battle() -> (Gate, Handle) {
    let (mut g, h) = gate(vampire(true));
    g.hud.views.visible = vec![true; 2];
    g.units[0].engaged = true;
    g.units[0].score = 12;
    let role = Resident::Adept;
    let mut foe = Unit::new(2, 2, Kind::Resident(role), [38., 0., 0.], 0);
    foe.assign(Role::Resident(role), &g.campaign);
    foe.score = 7;
    foe.engaged = true;
    g.units.push(foe);
    g.phase = Phase::Player;
    g.round = 2;
    g.order = vec![0, 1];
    g.target = Some(1);
    (g, h)
}
fn unlock(g: &mut Gate, h: &Handle) {
    g.act(h, Action::Adjust(Adjust::Lock));
    assert!(!g.bar_sight().locked);
}

#[test]
fn a_place_is_a_deck_and_a_cell() {
    let mut b = full();
    let at = |b: &Bar, n| b.layout.spot(n).map(|s| (s.deck, s.cell));
    assert_eq!(at(&b, 0), Some((MOVES, 0)));
    assert_eq!(at(&b, 8), Some((POWERS, 0)));
    assert_eq!(at(&b, 13), Some((ITEMS, 2)));
    assert_eq!(at(&b, 14), Some((MOVES, 14)));
    assert_eq!(at(&b, 27), Some((ITEMS, 16)));
    assert_eq!(at(&b, 28), Some((MOVES, 28)));
    assert_eq!(at(&b, 55), Some((ITEMS, 44)));
    assert_eq!(at(&b, 56), None);
    b.scroll(MOVES, 2, OPEN);
    b.scroll(ITEMS, 99, OPEN);
    assert_eq!(at(&b, 0), Some((MOVES, 2)));
    assert_eq!(at(&b, 13), Some((ITEMS, 13)));
    for n in 0..CELLS {
        assert_eq!(b.layout.place(b.layout.spot(n).unwrap()), Some(n));
    }
}
#[test]
fn dividers_and_scrolling_move_no_cell() {
    let mut b = full();
    b.scroll(MOVES, 6, OPEN);
    let (cells, picture) = (b.layout.cells, b.layout.picture());
    b.divide(0, 99, OPEN).unwrap();
    assert_eq!(b.layout.widths, [10, 1, 3]);
    assert_eq!(b.layout.first(MOVES), 4);
    b.divide(1, 0, OPEN).unwrap();
    assert_eq!(b.layout.widths, [10, 1, 3]);
    b.divide(0, 0, OPEN).unwrap();
    assert_eq!(b.layout.widths, [1, 10, 3]);
    b.divide(1, 99, OPEN).unwrap();
    assert_eq!(b.layout.widths, [1, 12, 1]);
    b.divide(1, 11, OPEN).unwrap();
    b.divide(0, 8, OPEN).unwrap();
    assert_eq!(b.layout.cells, cells);
    assert_eq!(b.layout.picture(), picture);
    b.scroll(MOVES, i32::MIN, OPEN);
    b.scroll(MOVES, i32::MAX, OPEN);
    b.scroll(7, 1, OPEN);
    assert_eq!(b.layout.first(MOVES), 6);
    assert_eq!(b.layout.cells, cells);
}
#[test]
fn a_free_cell_takes_it_and_a_taken_one_makes_room() {
    // 0 1 2 _ 3
    let mut b = bar(&[0, 1, 2, 4]);
    let shown = b.preview(Source::Window(t(9)), 1, OPEN).unwrap().unwrap();
    b.put(Source::Window(t(9)), 1, OPEN).unwrap();
    assert_eq!(b.layout.picture(), shown);
    assert_eq!(shown[..6], [t(0), t(9), t(1), t(2), t(3), Tile::Gap]);
    b.put(Source::Place(4), 20, OPEN).unwrap();
    assert_eq!(b.layout.picture()[20], t(3));
    assert_eq!(b.layout.picture()[4], Tile::Gap);
    // Its own old cell is room enough, the rest of the row stays.
    let mut b = bar(&[0, 1, 2, 3, 4]);
    b.put(Source::Place(3), 1, OPEN).unwrap();
    assert_eq!(
        b.layout.picture()[..6],
        [t(0), t(3), t(1), t(2), t(4), Tile::Gap]
    );
    // From the other side the first free cell is the end.
    b.put(Source::Place(0), 2, OPEN).unwrap();
    assert_eq!(
        b.layout.picture()[..6],
        [Tile::Gap, t(3), t(0), t(1), t(2), t(4)]
    );
}
#[test]
fn a_row_with_room_only_before_it_loses_nothing() {
    let mut b = bar(&(1..SEEN).collect::<Vec<_>>());
    b.put(Source::Window(t(40)), 14, OPEN).unwrap();
    assert_eq!(b.layout.cells[MOVES][0], t(13));
    assert_eq!(b.layout.cells[MOVES][14], t(40));
    assert_eq!(things(&b).len(), SEEN);
    assert_eq!(b.layout.waiting(2), 0);
}
/// Eight columns of the first deck are in sight. A drop there moves nothing
/// out of sight that could stay.
#[test]
fn a_drop_pushes_nothing_out_of_sight() {
    let cells: Vec<_> = (0..8).chain(14..22).collect();
    let mut b = bar(&cells);
    let seen = |b: &Bar| {
        let all = b.layout.picture()[..SEEN].to_vec();
        all.into_iter().filter(|&t| t != Tile::Gap).count()
    };
    b.put(Source::Place(1), 3, OPEN).unwrap();
    assert_eq!(b.layout.picture()[1..4], [t(3), t(2), t(1)]);
    assert_eq!(seen(&b), 16);
    b.put(Source::Place(16), 5, OPEN).unwrap();
    assert_eq!(b.layout.picture()[5..8], [t(10), t(5), t(6)]);
    assert_eq!(b.layout.picture()[14..17], [t(7), t(8), t(9)]);
    assert_eq!(seen(&b), 16);
    // From a window only the thing it lands on has to go.
    let was = b.layout.picture();
    b.put(Source::Window(t(40)), 3, OPEN).unwrap();
    let now = b.layout.picture();
    assert_eq!(
        (0..SEEN).filter(|&n| was[n] != now[n]).collect::<Vec<_>>(),
        [3]
    );
    assert!(b.layout.find(t(1)).is_some());
}
#[test]
fn a_full_deck_swaps_or_replaces() {
    let mut b = full();
    let before = things(&b);
    b.put(Source::Place(2), 0, OPEN).unwrap();
    assert_eq!(b.layout.picture()[..3], [t(2), t(1), t(0)]);
    assert_eq!(things(&b), before);
    // Across decks as well.
    b.layout.set(spot(ITEMS, 0), t(40));
    b.put(Source::Place(11), 1, OPEN).unwrap();
    assert_eq!(
        (b.layout.picture()[1], b.layout.picture()[11]),
        (t(40), t(1))
    );
    b.put(Source::Window(t(41)), 0, OPEN).unwrap();
    assert_eq!(b.layout.picture()[0], t(41));
    assert_eq!(b.layout.find(t(2)), None);
    // What is on the bar already moves and does not double.
    b.put(Source::Window(t(41)), 1, OPEN).unwrap();
    assert_eq!(b.layout.picture()[..2], [t(40), t(41)]);
    assert_eq!(things(&b).len(), SEEN + 1);
    assert_eq!(b.layout.waiting(2), 0);
}
#[test]
fn any_order_of_drops_keeps_every_thing_once() {
    let mut b = bar(&[0, 1, 3, 8, 14, 15, 20, 27, 30, 44]);
    b.layout.set(spot(ITEMS, 1), t(30));
    b.layout.set(spot(POWERS, 9), t(31));
    b.layout.set(spot(ITEMS, 50), t(32));
    let before = things(&b);
    let mut n = 7usize;
    for step in 0..2000 {
        n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
        let sight = Sight {
            rows: 2 + step / 7 % 3,
            locked: false,
        };
        let places = sight.places();
        let (from, to) = (n / 64 % places, n / 4096 % places);
        let hidden = b.layout.cells.map(|deck| deck[places..].to_vec());
        let shown = b.preview(Source::Place(from), to, sight).unwrap();
        b.put(Source::Place(from), to, sight).unwrap();
        assert!(shown.is_none_or(|p| p == b.layout.picture()));
        assert_eq!(things(&b), before, "step {step}, {from} to {to}");
        assert_eq!(hidden, b.layout.cells.map(|deck| deck[places..].to_vec()));
        b.scroll(step % DECKS, (n % 5) as i32 - 2, sight);
        b.divide(step % 2, n / 16 % 15, sight).unwrap();
    }
}
#[test]
fn a_locked_bar_keeps_everything_and_undo_takes_one_step_back() {
    let mut b = bar(&[0, 1]);
    assert_eq!(b.preview(Source::Place(0), 5, SHUT), Err(LOCKED));
    assert_eq!(b.put(Source::Place(0), 5, SHUT), Err(LOCKED));
    assert_eq!(b.clear(0, SHUT), Err(LOCKED));
    assert_eq!(b.divide(0, 4, SHUT), Err(LOCKED));
    assert!(b.undo(OPEN).is_err());
    let old = b.layout.picture();
    b.put(Source::Place(0), 5, OPEN).unwrap();
    // Dropping a thing on itself is no step.
    b.put(Source::Place(5), 5, OPEN).unwrap();
    let new = b.layout.picture();
    // The key must not bring an old arrangement back under the lock.
    assert_eq!(b.undo(SHUT), Err(LOCKED));
    assert_eq!(b.layout.picture(), new);
    b.undo(OPEN).unwrap();
    assert_eq!(b.layout.picture(), old);
    b.undo(OPEN).unwrap();
    assert_eq!(b.layout.picture(), new);
    b.clear(1, OPEN).unwrap();
    assert_eq!(b.layout.find(t(1)), None);
    b.undo(OPEN).unwrap();
    assert_eq!(b.layout.picture(), new);
}
#[test]
fn a_locked_bar_takes_things_in_and_moves_nothing() {
    // 0 1 2 _ 3
    let mut b = bar(&[0, 1, 2, 4]);
    let old = b.layout.picture();
    let mut wanted = old;
    // A free place takes it, a taken one sends it to the first free place.
    b.put(Source::Window(t(9)), 20, SHUT).unwrap();
    wanted[20] = t(9);
    assert_eq!(b.layout.picture(), wanted);
    let shown = b.preview(Source::Window(t(10)), 1, SHUT).unwrap();
    b.put(Source::Window(t(10)), 1, SHUT).unwrap();
    let before = wanted;
    wanted[3] = t(10);
    assert_eq!(b.layout.picture(), wanted);
    assert_eq!(shown, Some(wanted));
    // What came in under the lock can go again, and come back.
    b.undo(SHUT).unwrap();
    assert_eq!(b.layout.picture(), before);
    b.undo(SHUT).unwrap();
    assert_eq!(b.layout.picture(), wanted);
    // A thing that stands there does not move.
    let why = b.put(Source::Window(t(0)), 6, SHUT).unwrap_err();
    assert!(why.contains("Unlock"));
    assert_eq!(b.layout.picture(), wanted);
    // Nothing is pushed out of a full deck, and nothing goes out of sight.
    let mut b = full();
    let old = b.clone();
    let why = b.put(Source::Window(t(40)), 0, SHUT).unwrap_err();
    assert!(why.contains("Add a row"));
    assert_eq!(b, old);
    let more = Sight { rows: 3, ..SHUT };
    b.put(Source::Window(t(40)), 0, more).unwrap();
    assert_eq!(b.layout.picture()[SEEN], t(40));
    assert_eq!(b.layout.picture()[..SEEN], old.layout.picture()[..SEEN]);
    // With room only in the columns beside those in sight the deck shows them.
    let width = WIDTHS[MOVES];
    let seen: Vec<_> = (0..SEEN).filter(|n| n % COLUMNS < width).collect();
    let mut wide = bar(&seen);
    let next = wide.preview(Source::Window(t(40)), 0, SHUT).unwrap();
    wide.put(Source::Window(t(40)), 0, SHUT).unwrap();
    assert_eq!(wide.layout.place(spot(MOVES, width)), Some(width - 1));
    assert_eq!(wide.layout.picture()[width - 1], t(40));
    assert_eq!(next, Some(wide.layout.picture()));
    assert_eq!(wide.layout.beyond(MOVES, SHUT), [true, false]);
    // Below the last row there is nothing to put anything on.
    assert_eq!(b.preview(Source::Window(t(41)), 30, SHUT), Ok(None));
    assert_eq!(b.preview(Source::Window(t(41)), 30, OPEN), Ok(None));
}
#[test]
fn a_row_that_is_taken_away_comes_back_as_it_was() {
    let four = Sight { rows: 4, ..OPEN };
    let mut b = full();
    b.put(Source::Window(t(40)), 30, four).unwrap();
    b.put(Source::Window(t(41)), 50, four).unwrap();
    assert_eq!((b.layout.waiting(2), b.layout.waiting(3)), (2, 1));
    assert_eq!(b.layout.waiting(4), 0);
    // Much happens in the two rows that are left.
    b.put(Source::Place(2), 0, OPEN).unwrap();
    b.put(Source::Window(t(42)), 5, OPEN).unwrap();
    b.clear(3, OPEN).unwrap();
    b.clear(30, OPEN).unwrap();
    b.put(Source::Window(t(43)), 1, OPEN).unwrap();
    let p = b.layout.picture();
    assert_eq!((p[30], p[50]), (t(40), t(41)));
    assert_eq!(p[SEEN..].iter().filter(|&&x| x != Tile::Gap).count(), 2);
    // Asked for by name, a thing that waits steps into sight.
    b.clear(7, OPEN).unwrap();
    b.put(Source::Window(t(40)), 7, OPEN).unwrap();
    let p = b.layout.picture();
    assert_eq!((p[7], p[30]), (t(40), Tile::Gap));
    assert_eq!(b.layout.waiting(2), 1);
}
#[test]
fn the_plus_the_minus_and_the_lock_count_for_everybody() {
    let (mut g, h) = gate(vampire(true));
    assert_eq!(g.bar_sight(), SHUT);
    let old = g.own_bar().clone();
    // Out of sight there is nothing to press.
    g.act(&h, Action::Adjust(Adjust::Rows(2)));
    assert_eq!(g.bar_sight().rows, 4);
    unlock(&mut g, &h);
    g.act(&h, Action::Bar(Edit::Put(Source::Place(0), 40)));
    let Some(Tile::Skill(_)) = g.bar_picture().get(40) else {
        panic!("{}", g.note);
    };
    g.act(&h, Action::Adjust(Adjust::Rows(-1)));
    g.act(&h, Action::Adjust(Adjust::Rows(-5)));
    assert_eq!(g.bar_sight().rows, 2);
    assert_eq!(g.own_bar().layout().waiting(2), 1);
    assert_eq!(g.bar_picture()[40], Tile::Gap);
    assert_eq!(g.place_reason(40), Some("Nothing here."));
    g.act(&h, Action::Adjust(Adjust::Rows(9)));
    assert_eq!(g.bar_sight().rows, 4);
    g.act(&h, Action::Bar(Edit::Undo));
    assert_eq!(g.own_bar().layout(), old.layout());
    // The next person finds the same rows and the same open lock.
    g.campaign.party.lead = Person::Wilhem;
    g.blood_bar();
    assert_eq!(g.bar_sight(), Sight { rows: 4, ..OPEN });
}
#[test]
fn more_rows_make_room_for_more_powers() {
    let (mut g, _) = gate(vampire(true));
    let bar = g.own_bar_mut().unwrap();
    for &a in discipline::Art::ALL {
        bar.know(Tile::Blood(Power::Art(a)));
    }
    g.settings.tab = bar::POWERS;
    let mut last: Option<Picture> = None;
    for rows in 2..=4usize {
        g.settings.rows = rows as i32;
        let p = g.bar_picture();
        assert!(p[rows * COLUMNS..].iter().all(|&t| t == Tile::Gap));
        let count = |p: &Picture| p.iter().filter(|&&t| t != Tile::Gap).count();
        if let Some(last) = last {
            assert_eq!(p[..COLUMNS], last[..COLUMNS], "the keys stay");
            assert!(count(&p) >= count(&last));
        }
        last = Some(p);
    }
}
#[test]
fn new_things_take_the_first_free_cell_once() {
    let (mut g, h) = gate(vampire(false));
    let silent = |g: &Gate| things(g.own_bar());
    let power = Tile::Blood(Power::Potence);
    let (first, before) = (g.own_bar().clone(), silent(&g));
    assert!(first.layout.find(power).is_none() && !first.is_new(power));
    g.sync_bar();
    assert_eq!(*g.own_bar(), first);
    g.campaign.journey.vitae.as_mut().unwrap().potence = 1;
    let free = first.layout.free(POWERS, 2).unwrap();
    g.sync_bar();
    assert_eq!(
        g.own_bar().layout.find(power),
        Some(Spot {
            deck: POWERS,
            cell: free
        })
    );
    assert!(g.own_bar().is_new(power));
    assert_eq!(silent(&g).len(), before.len() + 1);
    // A found item as well, and cleared it stays away.
    let flask = Tile::Use(Item::Flask);
    let had = g.campaign.bag.count(Item::Flask);
    if had == 0 {
        g.campaign.bag.add(Item::Flask, 1);
        g.sync_bar();
    }
    let spot = g.own_bar().layout.find(flask).unwrap();
    unlock(&mut g, &h);
    let place = g.own_bar().layout.place(spot).unwrap();
    g.act(&h, Action::Bar(Edit::Clear(place)));
    g.sync_bar();
    assert_eq!(g.own_bar().layout.find(flask), None);
    // The player can bring it back from a window.
    g.act(&h, Action::Bar(Edit::Add(flask)));
    assert!(g.own_bar().layout.find(flask).is_some() && !g.own_bar().is_new(flask));
}
#[test]
fn a_full_deck_takes_nothing_new() {
    let mut b = full();
    let strike = Tile::Skill(Plan::Single(Attack::Strike));
    // What comes by itself waits in the next row, and only when that is full
    // too it stays away.
    b.offer(&lists::Offers([vec![t(40)], vec![], vec![]]), 2);
    assert_eq!(b.layout.find(t(40)), Some(spot(MOVES, SEEN)));
    assert_eq!(b.layout.waiting(2), 1);
    let why = b.add(strike, SHUT).unwrap_err();
    assert!(why.contains("Add a row"));
    b.clear(3, OPEN).unwrap();
    b.offer(&lists::Offers([vec![t(40), t(41)], vec![], vec![]]), 2);
    assert_eq!(b.layout.at(spot(MOVES, 3)), t(41));
    assert!(b.is_new(t(41)) && b.is_new(t(40)));
    for cell in SEEN..CELLS {
        b.layout.set(spot(MOVES, cell), t(cell + 20));
    }
    b.offer(&lists::Offers([vec![t(90)], vec![], vec![]]), 2);
    assert_eq!(b.layout.find(t(90)), None);
    let all = Sight { rows: 4, ..SHUT };
    let why = b.add(strike, all).unwrap_err();
    assert!(!why.contains("Add a row"));
    // Asked for, a waiting thing comes into sight.
    b.clear(9, OPEN).unwrap();
    b.clear(4, OPEN).unwrap();
    b.layout.set(spot(MOVES, 40), strike);
    b.add(strike, SHUT).unwrap();
    assert_eq!(b.layout.find(strike), Some(spot(MOVES, 4)));
    assert_eq!(b.add(strike, SHUT), Err(STANDS));
}
#[test]
fn everyone_starts_with_what_they_can_do() {
    let (g, _) = gate(Campaign::starting(
        true,
        false,
        crate::gate::Level::Standard,
    ));
    let p = g.own_bar().layout.picture();
    use Attack::*;
    let first = [Strike, Head, Great, Shot, Sweep].map(|k| Tile::Skill(Plan::Single(k)));
    assert_eq!(p[..5], first);
    let row = [Defense::Block(0), Defense::Parry(0), Defense::Dodge(0)];
    assert_eq!(p[5..8], row.map(|d| Tile::Skill(Plan::Guard(d))));
    assert_eq!(p[8], Tile::Skill(Plan::Will));
    assert!(!things(g.own_bar()).iter().any(|t| t.starts_with("Blood")));
    assert!(g.bar_sight().locked);
    let (g, _) = gate(vampire(true));
    let p = g.own_bar().layout.picture();
    assert_eq!(
        p[8..11],
        [Power::Mend, Power::Feed, Power::Strength].map(Tile::Blood)
    );
    assert!(
        g.own_bar()
            .layout
            .find(Tile::Blood(Power::Celerity))
            .is_some()
    );
    assert!(!g.own_bar().is_new(Tile::Blood(Power::Celerity)));
}
#[test]
fn every_person_has_an_own_bar() {
    let (mut g, h) = gate(vampire(true));
    unlock(&mut g, &h);
    g.act(&h, Action::Bar(Edit::Clear(0)));
    let mine = g.own_bar().clone();
    g.campaign.party.lead = Person::Wilhem;
    g.blood_bar();
    assert_ne!(g.own_bar().layout.picture()[0], Tile::Gap);
    g.campaign.party.lead = Person::Christof;
    g.blood_bar();
    assert_eq!(*g.own_bar(), mine);
    // A retry starts from the checkpoint and keeps the arrangement.
    assert_eq!(g.checkpoint.bars.of(Person::Christof), Some(&mine));
}
#[test]
fn a_save_brings_the_bar_back_and_survives_strange_lines() {
    let (mut g, h) = gate(vampire(true));
    unlock(&mut g, &h);
    g.act(&h, Action::Bar(Edit::Put(Source::Place(0), 3)));
    g.act(&h, Action::Bar(Edit::Divide(0, 6)));
    g.act(&h, Action::Bar(Edit::Scroll(ITEMS, 2)));
    let mut wanted = g.own_bar().clone();
    wanted.before = None;
    let mut v = serde_json::to_value(&g.campaign).unwrap();
    let back: Campaign = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(back.bars.of(Person::Christof), Some(&wanted));
    assert!(back.bars.begun());
    // A later build may know tiles, people and shapes this one does not.
    let lines = &mut v["bars"]["people"];
    lines[0]["bar"]["cells"][0][1] = serde_json::json!({"Skill": "Teleport"});
    lines[0]["bar"]["cells"][0][4] = lines[0]["bar"]["cells"][0][0].clone();
    lines[0]["bar"]["widths"] = serde_json::json!([14, 0, 0]);
    lines[0]["bar"]["first"] = serde_json::json!("left");
    let extra = serde_json::json!({"who": "Nobody", "bar": 3});
    lines.as_array_mut().unwrap().push(extra);
    let back: Campaign = serde_json::from_value(v).unwrap();
    let b = back.bars.of(Person::Christof).unwrap();
    assert_eq!(b.layout.widths, WIDTHS);
    assert_eq!(b.layout.first, [0; DECKS]);
    let row = b.layout.cells[MOVES];
    assert_eq!((row[1], row[4]), (Tile::Gap, Tile::Gap));
    assert_eq!(row[2], wanted.layout.cells[MOVES][2]);
}
#[test]
fn the_lower_rows_are_saved_and_wait_for_their_turn() {
    let (mut g, h) = gate(vampire(true));
    unlock(&mut g, &h);
    g.settings.rows = 4;
    let moved = g.bar_picture()[0];
    let low = 3 * COLUMNS + 2;
    g.act(&h, Action::Bar(Edit::Put(Source::Place(0), low)));
    assert_eq!(g.bar_picture()[low], moved);
    let v = serde_json::to_value(&g.campaign).unwrap();
    g.campaign = serde_json::from_value(v).unwrap();
    assert_eq!(g.bar_picture()[low], moved);
    // With two rows it is out of sight, but not gone.
    g.settings.rows = 2;
    assert!(!g.bar_picture().contains(&moved));
    assert!(g.own_bar().layout.find(moved).is_some());
    g.settings.rows = 4;
    assert_eq!(g.bar_picture()[low], moved);
}
/// A campaign as the build before wrote it, without any bar.
fn old_save(c: &Campaign) -> Campaign {
    let mut v = serde_json::to_value(c).unwrap();
    v.as_object_mut().unwrap().remove("bars");
    let old: Campaign = serde_json::from_value(v.clone()).unwrap();
    assert!(old.bars.is_empty());
    // Nothing is written for it either as long as there is no bar.
    assert_eq!(serde_json::to_value(&old).unwrap(), v);
    old
}
#[test]
fn an_old_arrangement_is_taken_over_once() {
    let (mut g, h) = gate(vampire(true));
    g.campaign = old_save(&g.campaign);
    let skill = |k| Tile::Skill(Plan::Single(k));
    let own = Tile::Skill(Plan::Series(series::Series([
        Some(series::Step::Attack(Attack::Kick, None)),
        Some(series::Step::Guard(Defense::Dodge(0))),
        None,
        None,
    ])));
    g.settings.slots[bar::CUSTOM - 1] = vec![
        own,
        Tile::Gap,
        Tile::Blood(Power::Celerity),
        // Pinned once, but not learned by this person.
        Tile::Blood(Power::Senses),
        skill(Attack::Kick),
    ];
    g.settings.slots[bar::MOVES - 1].swap(0, 3);
    let slots = g.settings.slots.clone();
    let taken = Bar::taken_over(
        &slots,
        std::array::from_fn(|n| (n == 1).then_some(Plan::Aim)),
        &Offers::of(&g.campaign),
        2,
    );
    assert_eq!(taken.layout.picture()[1], Tile::Skill(Plan::Aim));
    g.sync_bar();
    let p = g.own_bar().layout.picture();
    assert_eq!(
        p[8..11],
        [own, Tile::Blood(Power::Celerity), skill(Attack::Kick)]
    );
    assert_eq!((p[0], p[3]), (skill(Attack::Shot), skill(Attack::Strike)));
    assert_eq!(
        things(g.own_bar())
            .iter()
            .filter(|t| **t == format!("{own:?}"))
            .count(),
        1
    );
    assert_eq!(g.own_bar().layout.find(Tile::Blood(Power::Senses)), None);
    // The old fields stay for the old build, and later changes there do not
    // come over a second time.
    assert_eq!(g.settings.slots, slots);
    unlock(&mut g, &h);
    g.act(&h, Action::Bar(Edit::Clear(8)));
    let bar = g.own_bar().clone();
    g.sync_bar();
    assert_eq!(*g.own_bar(), bar);
}
#[test]
fn tabs_are_fixed_lists_and_the_keys_press_what_is_seen() {
    let (mut g, h) = gate(vampire(true));
    let mut kinds = vec![];
    for tab in 0..=bar::CUSTOM {
        g.settings.tab = tab;
        let p = g.bar_picture();
        assert_eq!(p, g.bar_picture());
        kinds.push(p);
        if tab > 0 {
            unlock(&mut g, &h);
            let before = g.own_bar().clone();
            g.act(&h, Action::Bar(Edit::Clear(0)));
            assert!(g.note.contains("All"));
            assert_eq!(*g.own_bar(), before);
            g.act(&h, Action::Adjust(Adjust::Lock));
        }
    }
    let skill = |p| Tile::Skill(p);
    assert_eq!(kinds[bar::MOVES][0], skill(Plan::Single(Attack::Strike)));
    assert!(matches!(
        kinds[bar::REACTIONS][0],
        Tile::Skill(Plan::Guard(_))
    ));
    assert!(matches!(kinds[bar::POWERS][0], Tile::Blood(_)));
    assert!(
        kinds[bar::ITEMS]
            .iter()
            .all(|t| matches!(t, Tile::Use(_) | Tile::Gap))
    );
    assert!(kinds[bar::CUSTOM].contains(&skill(Plan::Rise(true))));
    // A key follows the tab.
    g.keys.places = true;
    let key = g.keys.primary(Bind::Slot1);
    let k = Dik(key as u8);
    assert_eq!(g.bound_key(k), Some(Action::Bar(Edit::Press(0))));
    g.settings.tab = bar::POWERS;
    let Tile::Blood(power) = g.bar_picture()[0] else {
        panic!("no power");
    };
    let why = g.blood_reason(power);
    assert_eq!(g.place_reason(0), why);
    g.note.clear();
    g.act(&h, Action::Bar(Edit::Press(0)));
    if let Some(why) = why {
        assert_eq!(g.note, why);
    }
}
#[test]
fn a_press_does_what_the_place_shows_and_unusable_things_stay() {
    let (mut g, h) = battle();
    let place = |g: &Gate, t| g.bar_picture().iter().position(|&x| x == t);
    let potence = Tile::Blood(Power::Potence);
    unlock(&mut g, &h);
    g.act(&h, Action::Bar(Edit::Put(Source::Window(potence), 0)));
    assert_eq!(place(&g, potence), Some(0));
    assert_eq!(g.place_reason(0), None);
    g.act(&h, Action::Bar(Edit::Press(0)));
    assert_eq!(g.profile(HERO).automatic_strength(), 2);
    let before = g.campaign.vitae().unwrap().pool;
    let why = g.blood_reason(Power::Potence);
    assert!(why.is_some());
    assert_eq!(g.place_reason(0), why);
    g.act(&h, Action::Bar(Edit::Press(0)));
    assert_eq!(g.campaign.vitae().unwrap().pool, before);
    assert_eq!(g.note, why.unwrap());
    assert_eq!(place(&g, potence), Some(0));
    // A move answers with the words of the rule for moves.
    let hold = Tile::Skill(Plan::Single(Attack::Crush));
    assert_eq!(
        g.tile_reason(hold),
        Some(g.plan_reason(Plan::Single(Attack::Crush)))
    );
    // An empty place does nothing and says why when asked.
    assert_eq!(g.tile_reason(Tile::Gap), Some("Nothing here."));
    g.act(&h, Action::Bar(Edit::Press(CELLS + 5)));
}
#[test]
fn a_cost_filter_shows_only_what_takes_it() {
    let (mut g, h) = gate(vampire(true));
    let strike = Tile::Skill(Plan::Single(Attack::Strike));
    let (will, run) = (Tile::Skill(Plan::Will), Tile::Skill(Plan::Run));
    let (hail, blood) = (Tile::Skill(Plan::Hail(2)), Tile::Blood(Power::Strength));
    let all = [strike, will, run, hail, blood];
    let lit = |g: &Gate| all.map(|t| g.bar_picture().contains(&t));
    let own = g.bar_picture();
    for (c, want) in [
        (Cost::Action, [true, false, true, true, false]),
        // Running takes the turn and gives movement.
        (Cost::Movement, [false; 5]),
        (Cost::Blood, [false, false, false, false, true]),
        (Cost::Willpower, [false, true, false, false, false]),
        (Cost::Arrows, [false, false, false, true, false]),
    ] {
        g.act(&h, Action::Bar(Edit::Filter(Some(c))));
        assert_eq!(lit(&g), want, "{}", c.label());
    }
    // The same one again takes it off.
    g.act(&h, Action::Bar(Edit::Filter(Some(Cost::Arrows))));
    assert_eq!(g.bar_picture(), own);
}
#[test]
fn undo_has_a_key_only_with_the_new_bar() {
    let (mut g, h) = gate(vampire(true));
    unlock(&mut g, &h);
    let old = g.own_bar().layout.picture();
    g.act(&h, Action::Bar(Edit::Clear(0)));
    let undo = Action::Bar(Edit::Undo);
    let n = g.keys.primary(Bind::Undo);
    g.keys.modifiers = n & 0xff00;
    let key = Dik(n as u8);
    assert_eq!(g.bound_key(key), None);
    g.keys.places = true;
    assert_eq!(g.bound_key(key), Some(undo));
    g.act(&h, undo);
    assert_eq!(g.own_bar().layout.picture(), old);
    // The lock and the rows have the keys they always had.
    for (bind, edit) in [
        (Bind::Lock, Adjust::Lock),
        (Bind::AddRow, Adjust::Rows(1)),
        (Bind::LessRow, Adjust::Rows(-1)),
    ] {
        let n = g.keys.primary(bind);
        g.keys.modifiers = n & 0xff00;
        assert_eq!(g.bound_key(Dik(n as u8)), Some(Action::Adjust(edit)));
    }
}
#[test]
fn a_list_only_grows_at_its_end() {
    let mut c = vampire(false);
    c.bag.add(Item::Elixir, 1);
    c.bag.add(Item::Flask, 1);
    let (mut g, h) = gate(c);
    let look = |g: &mut Gate, tab| {
        g.settings.tab = tab;
        g.bar_picture()
    };
    let items = look(&mut g, bar::ITEMS);
    let powers = look(&mut g, bar::POWERS);
    let flask = items.iter().position(|&t| t == Tile::Use(Item::Flask));
    let flask = flask.expect("a vampire drinks");
    // The last one is gone. Its place stays and says why nothing happens.
    while g.campaign.bag.take(Item::Flask) {}
    g.campaign.bag.add(Item::Holy, 1);
    if let Some(v) = &mut g.campaign.journey.vitae {
        (v.celerity, v.potence) = (1, 1);
    }
    g.sync_bar();
    let now = look(&mut g, bar::ITEMS);
    assert_eq!(g.place_reason(flask), Some("None left in this pack."));
    let kept = |old: Picture, new: Picture| {
        (old.iter().zip(&new)).all(|(&a, b)| a == Tile::Gap || a == *b) && old != new
    };
    assert!(kept(items, now));
    let now = look(&mut g, bar::POWERS);
    assert!(kept(powers, now));
    assert!(now.contains(&Tile::Blood(Power::Celerity)));
    // The wheel and the dividers change nothing behind a list.
    unlock(&mut g, &h);
    let before = g.own_bar().clone();
    g.act(&h, Action::Bar(Edit::Scroll(MOVES, 2)));
    g.act(&h, Action::Bar(Edit::Divide(0, 4)));
    assert_eq!(*g.own_bar(), before);
}
#[test]
fn many_powers_all_find_a_place_in_their_list() {
    let (mut g, _) = gate(vampire(true));
    let bar = g.own_bar_mut().unwrap();
    for &a in discipline::Art::ALL {
        bar.know(Tile::Blood(Power::Art(a)));
    }
    let known = bar.known(POWERS);
    g.settings.tab = bar::POWERS;
    let p = g.bar_picture();
    let blood = known.iter().filter(|t| matches!(t, Tile::Blood(_)));
    assert!(blood.take(SEEN).all(|t| p.contains(t)));
    // Someone without any starts with the moves on the first keys.
    let (mut g, _) = gate(Campaign::starting(
        true,
        false,
        crate::gate::Level::Standard,
    ));
    g.settings.tab = bar::POWERS;
    assert_eq!(g.bar_picture()[0], Tile::Skill(Plan::Will));
    for tab in [bar::MOVES, bar::REACTIONS] {
        assert!(bar::defaults()[tab - 1].len() <= SEEN);
    }
}
#[test]
fn everyone_can_do_belongs_to_the_deck_it_is_offered_in() {
    let offers = Offers::of(&vampire(true));
    for (n, tiles) in offers.decks().iter().enumerate() {
        for &t in tiles {
            assert_eq!(lists::deck(t), n, "{t:?}");
        }
    }
}
#[test]
fn an_old_key_never_pushes_a_thing_off_the_bar() {
    let (g, _) = gate(vampire(true));
    let mut slots = bar::defaults();
    slots[bar::CUSTOM - 1] = (discipline::Art::ALL.iter())
        .map(|&a| Tile::Blood(Power::Art(a)))
        .collect();
    let mut offers = Offers::of(&g.campaign);
    offers.0[POWERS] = slots[bar::CUSTOM - 1].clone();
    let none = Bar::taken_over(&slots, [None; 12], &offers, 2);
    assert!(
        none.layout.cells[POWERS][..SEEN]
            .iter()
            .all(|&t| t != Tile::Gap)
    );
    let own = Plan::Pair(Defense::Dodge(0), Attack::Kick);
    let keys = std::array::from_fn(|n| (n == 9).then_some(own));
    let taken = Bar::taken_over(&slots, keys, &offers, 2);
    assert_eq!(taken.layout.picture()[9], Tile::Skill(own));
    let (old, new) = (things(&none), things(&taken));
    assert!(old.iter().all(|t| new.contains(t)));
    assert_eq!(new.len(), old.len() + 1);
}
