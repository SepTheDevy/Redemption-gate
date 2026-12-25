//! What the hand costs: one event, and one picture handed over. The time is a
//! measurement for the optimised build; what must not grow back is counted.
use super::*;
use crate::gate::ui::check::alloc::spent;
use std::time::{Duration, Instant};

/// As many spots as the largest window and the whole screen have together.
const MANY: usize = 600;

/// The list of the last picture again, filled up with cells of the bag.
fn crowd(t: &mut Table) -> Spots {
    let spots = t.g.begin_picture(SCREEN);
    filled(t, spots)
}
fn filled(t: &Table, mut spots: Spots) -> Spots {
    let old = &t.g.ui.spots;
    spots.list.extend(old.iter().cloned());
    let model = t.spot(Id::Cell(own(&t.g), 0)).clone();
    let grid = own(&t.g);
    for n in spots.list.len()..MANY {
        let mut one = model.clone();
        one.id = Id::Cell(grid, (n % 200) as u16);
        spots.list.push(one);
    }
    spots
}
/// The middle of all times, for a computer that is busy with other things.
fn middle(mut times: Vec<Duration>) -> f64 {
    times.sort();
    times[times.len() / 2].as_secs_f64() * 1e3
}

#[test]
fn a_still_hand_allocates_next_to_nothing() {
    let mut t = Table::fight();
    t.open();
    t.to(t.ground());
    t.wait(500);
    let rests = spent(|| t.g.mouse_rests(&t.h, &t.input)).0;
    assert!(rests <= 2, "{rests} allocations for a mouse at rest");
    let spots = crowd(&mut t);
    let first = spots.list.capacity();
    t.g.take_spots(spots);
    let again = crowd(&mut t);
    t.g.take_spots(again);
    // The two lists take turns, so neither grows a second time.
    let third = t.g.begin_picture(SCREEN);
    assert!(third.list.capacity() >= first.min(MANY));
    let third = filled(&t, third);
    t.g.take_spots(third);
    let spots = crowd(&mut t);
    let (n, _) = spent(|| t.g.take_spots(spots));
    assert!(n <= 8, "{n} allocations for a picture");
}

#[test]
#[ignore = "A measurement for the optimised build"]
fn one_event_and_one_picture_in_time() {
    let mut t = Table::fight();
    t.open();
    let cell = t.middle(Id::Cell(own(&t.g), 1));
    let places = [t.ground(), cell, t.middle(END), t.middle(LOCK)];
    let spots = crowd(&mut t);
    t.g.take_spots(spots);
    let mut moved = vec![];
    for n in 0..2000 {
        t.g.hud.mouse = places[n % places.len()];
        let start = Instant::now();
        t.g.mouse_rests(&t.h, &t.input);
        moved.push(start.elapsed());
    }
    let mut turned = vec![];
    for n in 0..2000 {
        let v = if n % 2 == 0 { 120 } else { -120 };
        let at = t.g.hud.mouse;
        let start = Instant::now();
        let out =
            t.g.feed(Motion::Wheel(v as f32 / 120.), at, t.g.ui.wire.now);
        turned.push(start.elapsed());
        drop(out);
    }
    let mut handed = vec![];
    for _ in 0..500 {
        let spots = crowd(&mut t);
        assert!(spots.list.len() >= MANY);
        let start = Instant::now();
        t.g.take_spots(spots);
        handed.push(start.elapsed());
    }
    let [a, b, c] = [moved, turned, handed].map(middle);
    println!("a move {a:.4} ms, a wheel {b:.4} ms, {MANY} spots {c:.4} ms");
    assert!(a <= 0.05 && b <= 0.05, "an event: {a:.4} {b:.4} ms");
    assert!(c <= 0.1, "a picture: {c:.4} ms");
}
