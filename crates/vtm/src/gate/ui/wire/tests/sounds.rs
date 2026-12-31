//! What a real hand hears: every touch and deed with its sound, and not one
//! more. The rules themselves are tested beside them.
use super::*;
use crate::gate::{
    acoustics::Line,
    inventory::{Item, Slot},
    transfer::{Holder, Pick as Take},
    ui::sounds::{Sound, Stuff},
};
use Sound::*;
use vtm_game::rpg::dark_ages::Attack;

/// Past the calm at the start, with the pointer in the world.
fn calm(mut t: Table) -> Table {
    t.wait(900);
    let ground = t.ground();
    t.to(ground);
    t.wait(500);
    t.g.ui.sounds.log.clear();
    t
}
fn world() -> Table {
    calm(Table::with("world", Fill::Full, |_| {}))
}
/// What was heard since the last question.
fn heard(t: &mut Table) -> Vec<Sound> {
    t.frame();
    std::mem::take(&mut t.g.ui.sounds.log)
}
/// The same without the pointer reaching something on its way.
fn deeds(t: &mut Table) -> Vec<Sound> {
    let mut all = heard(t);
    all.retain(|&s| s != Hover);
    all
}
/// Puts the pointer on it and forgets that it came there.
fn at(t: &mut Table, id: Id) {
    t.over(id);
    t.wait(500);
    t.g.ui.sounds.log.clear();
}

#[test]
fn a_start_and_a_new_place_are_silent() {
    let mut t = Table::with("world", Fill::Full, |_| {});
    t.key(Dik::I);
    t.key(Dik::ESCAPE);
    t.click(PLUS);
    assert_eq!(heard(&mut t), []);
    let mut t = world();
    t.key(Dik::I);
    assert_eq!(heard(&mut t), [Bag]);
    // Another map under the same screen, as after a door or a load.
    t.g.map.serial += 1;
    t.frame();
    t.key(Dik::ESCAPE);
    t.key(Dik::I);
    assert_eq!(heard(&mut t), []);
}

#[test]
fn a_button_clicks_down_and_up() {
    let mut t = world();
    at(&mut t, PLUS);
    t.button(LEFT, true);
    assert_eq!(heard(&mut t), [Press]);
    t.wait(200);
    assert_eq!(heard(&mut t), [], "nothing while it is held");
    t.button(LEFT, false);
    assert_eq!(heard(&mut t), [Release]);
    // Let go elsewhere it does nothing, so there is nothing to hear.
    t.wait(500);
    t.button(LEFT, true);
    t.frame();
    let ground = t.ground();
    t.to(ground);
    t.frame();
    t.button(LEFT, false);
    assert_eq!(heard(&mut t), [Press]);
}

#[test]
fn the_lock_has_its_switch_and_a_locked_bar_its_lock() {
    let mut t = world();
    t.g.settings.locked = true;
    t.frame();
    t.g.ui.sounds.log.clear();
    let to = t.middle(Id::Bar(3));
    t.carry(Id::Bar(1), to);
    t.release();
    assert!(!t.g.settings.locked || t.g.note == crate::gate::ui::hotbar::LOCKED);
    assert_eq!(deeds(&mut t).last(), Some(&Locked));
    at(&mut t, LOCK);
    t.push(LEFT);
    assert_eq!(heard(&mut t), [Press, Bolt]);
    assert!(!t.g.settings.locked);
    // Now the place can be carried. It is taken up without a word.
    at(&mut t, Id::Bar(1));
    t.carry(Id::Bar(1), to);
    let up = heard(&mut t);
    assert!(up.iter().all(|&s| s == Press), "{up:?}");
    t.release();
    assert_eq!(heard(&mut t), [Release]);
}

#[test]
fn every_window_opens_with_one_sound_of_its_own() {
    let mut t = world();
    for (key, sound) in [
        (Dik::I, Bag),
        (Dik::J, Book),
        (Dik::M, Scroll),
        (Dik::N, Press),
    ] {
        t.key(key);
        t.wait(300);
        let open = t.g.panel != Panel::World || t.g.ui.windows.any();
        assert!(open, "{key:?}");
        assert_eq!(heard(&mut t), [sound], "{key:?}");
        t.key(Dik::ESCAPE);
        t.wait(300);
        assert_eq!(heard(&mut t), [Shut], "{key:?}");
    }
    // By hand the button that does it is not heard as well.
    let bag = t.g.ui.spots.iter().find(|s| {
        let opens = matches!(s.act, Some(Action::Screen(_)));
        s.on == Surface::Screen && opens && s.off.is_none()
    });
    if let Some(id) = bag.map(|s| s.id) {
        at(&mut t, id);
        t.push(LEFT);
        t.wait(300);
        let all = heard(&mut t);
        assert_eq!(all.first(), Some(&Press));
        assert_eq!(all.len(), 2, "{all:?}");
    }
}

/// What the game does by itself is silent.
#[test]
fn a_window_the_game_closes_makes_no_sound() {
    let mut t = world();
    t.key(Dik::I);
    t.frame();
    t.g.ui.sounds.log.clear();
    t.g.panel = Panel::World;
    assert_eq!(heard(&mut t), []);
    t.open();
    let now = t.g.ui.wire.now;
    t.g.ui.sounds.log.clear();
    t.g.ui.windows.close(WIN, now);
    t.wait(300);
    assert_eq!(heard(&mut t), []);
}

#[test]
fn the_pointer_is_heard_on_controls_and_nowhere_else() {
    let mut t = world();
    t.over(Id::Bar(1));
    assert_eq!(heard(&mut t), [Hover]);
    t.wait(500);
    assert_eq!(heard(&mut t), [], "it rests there");
    // A window under the resting pointer, and its things.
    let mut t = world();
    let ground = t.ground();
    t.open();
    let cell = Id::Cell(own(&t.g), 0);
    let to = t.middle(cell);
    let now = t.g.ui.wire.now;
    t.g.ui.windows.close(WIN, now);
    t.wait(400);
    t.to(ground);
    t.wait(500);
    t.open();
    t.wait(300);
    t.g.ui.sounds.log.clear();
    t.to(to);
    t.wait(200);
    assert_eq!(heard(&mut t), []);
    t.over(Id::Close(WIN));
    assert_eq!(heard(&mut t), [Hover]);
    // With a thing in the hand nothing answers.
    t.wait(500);
    let over = t.middle(PLUS);
    t.carry(cell, over);
    t.wait(200);
    let all = heard(&mut t);
    assert!(!all.contains(&Hover), "{all:?}");
    // A window that moves beneath the resting pointer.
    t.key(Dik::ESCAPE);
    t.release();
    t.to(ground);
    t.wait(500);
    t.g.ui.sounds.log.clear();
    let [x, y, w, h] = t.spot(Id::Close(WIN)).rect;
    let kept = t.g.ui.windows.place(WIN);
    let by = [ground[0] - x - w / 2., ground[1] - y - h / 2.];
    t.g.ui
        .windows
        .put(WIN, [kept[0] + by[0], kept[1] + by[1], kept[2], kept[3]]);
    t.wait(200);
    assert_eq!(heard(&mut t), []);
}

/// The whole bar in half a second, there and back.
#[test]
fn a_sweep_over_the_bar_is_a_few_ticks() {
    let mut t = world();
    for n in (0..12).chain((0..12).rev()) {
        t.over(Id::Bar(n));
        t.frame();
        t.frame();
    }
    let all = heard(&mut t);
    assert!(all.iter().all(|&s| s == Hover), "{all:?}");
    assert!((2..=6).contains(&all.len()), "{all:?}");
}

#[test]
fn a_thing_is_lifted_and_put_down_with_its_own_sound() {
    let mut t = world();
    t.open();
    let grid = own(&t.g);
    let bottle =
        |t: &Table| Stuff::of(t.g.items_cell(grid, t.g.items_order(grid)[0]).unwrap().item);
    let kind = bottle(&t);
    let cell = Id::Cell(grid, 0);
    at(&mut t, cell);
    t.push(LEFT);
    assert_eq!(heard(&mut t), [Row]);
    t.wait(500);
    // Lifted and put back where it was: only the first is heard.
    let near = t.middle(Id::Cell(grid, 2));
    t.carry(cell, near);
    assert_eq!(heard(&mut t), [Pick(kind)]);
    let home = t.middle(cell);
    t.to(home);
    t.frame();
    t.release();
    t.wait(100);
    assert_eq!(heard(&mut t), []);
    // Down on the ground.
    let ground = t.ground();
    t.carry(cell, ground);
    t.release();
    t.wait(100);
    assert_eq!(heard(&mut t), [Pick(kind), Put(kind)], "{}", t.g.note);
    // The key does it without the hand. Taken back it is the undo of a deed.
    at(&mut t, cell);
    let kind = bottle(&t);
    t.key(Dik::DELETE);
    assert_eq!(heard(&mut t), [Put(kind)], "{}", t.g.note);
}

#[test]
fn gear_and_drink_sound_like_what_they_are() {
    let mut t = world();
    let g = &mut t.g;
    let me = g.campaign.party.lead;
    let h = t.h.clone();
    let slot = Slot::Main;
    if g.campaign.bag.get(slot).is_some() {
        g.take_off(&h, me, slot).unwrap();
    }
    heard(&mut t);
    t.g.campaign.bag.add(Item::Sword, 1);
    let own = Holder::Person(me);
    let pick = Take::Kind(Item::Sword, 1);
    t.g.wear(&h, own, pick, me, slot).unwrap();
    assert_eq!(heard(&mut t), [Wear(Stuff::Blade)]);
    // The same again changes nothing.
    t.wait(100);
    t.g.wear(&h, own, pick, me, slot).unwrap();
    assert_eq!(heard(&mut t), []);
    t.g.take_off(&h, me, slot).unwrap();
    assert_eq!(heard(&mut t), [Off(Stuff::Blade)]);
    t.wait(100);
    t.g.campaign.bag.add(Item::Remedy, 1);
    t.g.campaign.infected = true;
    t.g.use_item(&h, Item::Remedy);
    assert_eq!(heard(&mut t), [Drink], "{}", t.g.note);
    // The torch crackles in the world.
    t.g.campaign.bag.add(Item::Torch, 1);
    t.g.use_item(&h, Item::Torch);
    assert_eq!(heard(&mut t), [], "{}", t.g.note);
}

#[test]
fn what_does_not_work_says_so_once() {
    let mut t = calm(Table::with("world fight", Fill::Full, |g| {
        g.units[0].acted = true;
    }));
    let grey = |t: &Table| {
        (0..20u8).find(|&n| {
            let s = t.g.ui.spots.iter().find(|s| s.id == Id::Bar(n));
            s.is_some_and(|s| s.off.is_some())
        })
    };
    let place = grey(&t).expect("the action is spent");
    at(&mut t, Id::Bar(place));
    t.push(LEFT);
    let all = heard(&mut t);
    assert_eq!(all, [No], "{}", t.g.note);
    // No hero has a word for this one.
    assert_eq!(t.g.sound.voices.waits(), None);
    if place < 10 {
        t.wait(100);
        t.key(Dik(2 + place));
        t.wait(60);
        assert_eq!(heard(&mut t), [No], "{}", t.g.note);
    }
}

/// The one who leads says that the blood is gone, at the click and not before.
#[test]
fn a_hero_has_a_word_for_missing_blood() {
    let mut t = calm(Table::with("world fight", Fill::Full, |g| {
        g.settings.tab = crate::gate::bar::POWERS;
        g.campaign.journey.vitae.as_mut().unwrap().pool = 0;
    }));
    let all: Vec<_> = (0..20).map(|n| t.g.place_reason(n)).collect();
    let place = all.iter().position(|why| *why == Some("No blood left."));
    let place = place.unwrap_or_else(|| panic!("{all:?}"));
    at(&mut t, Id::Bar(place as u8));
    assert_eq!(t.g.sound.voices.waits(), None);
    t.push(LEFT);
    assert_eq!(t.g.note, "No blood left.");
    assert_eq!(t.g.sound.voices.waits(), Some(Line::Dry));
}

#[test]
fn a_move_in_the_hand_a_new_leader_and_the_end_of_the_turn() {
    let mut t = world();
    let second = *t.g.members().get(1).expect("a party");
    t.key(Dik::F2);
    t.wait(100);
    assert_eq!(t.g.campaign.party.lead, second);
    assert_eq!(heard(&mut t), [Hero]);

    let mut t = calm(Table::duel());
    t.g.act(&t.h.clone(), Action::Select(Attack::Strike));
    t.g.ui.sounds.key(true);
    assert!(t.g.armed.is_some(), "{}", t.g.note);
    assert_eq!(heard(&mut t), [InHand]);
    // Laid away it is quiet.
    t.g.disarm();
    t.g.ui.sounds.key(true);
    assert_eq!(heard(&mut t), []);

    let mut t = calm(Table::with("world fight", Fill::Full, |g| {
        g.order = vec![0, 0];
    }));
    assert_eq!(t.g.phase, Phase::Player);
    // The second turn in one round, as after an ambush.
    t.g.turn = 1;
    assert_eq!(heard(&mut t), [YourTurn]);
    t.g.turn = 0;
    at(&mut t, END);
    t.push(LEFT);
    let all = heard(&mut t);
    assert_eq!(all, [Press, EndTurn, YourTurn], "{}", t.g.note);
    t.wait(1000);
    t.key(Dik::SPACE);
    assert_eq!(deeds(&mut t).first(), Some(&EndTurn));
}

#[test]
fn a_menu_opens_with_nothing_and_a_row_clicks() {
    let mut t = world();
    t.open();
    let cell = Id::Cell(own(&t.g), 0);
    at(&mut t, cell);
    t.push(RIGHT);
    t.wait(200);
    assert!(t.g.ui.menu.is_some());
    assert_eq!(heard(&mut t), []);
    // The first row that works.
    let row = t.g.ui.spots.iter().find(|s| {
        let whole = matches!(s.id, Id::Menu(0, _));
        whole && s.off.is_none()
    });
    let row = row.expect("a line").id;
    at(&mut t, row);
    t.button(LEFT, true);
    assert_eq!(heard(&mut t), [Press]);
    t.button(LEFT, false);
    let all = heard(&mut t);
    assert_eq!(all.len(), 1, "{all:?}");
}

/// Without a touch the whole thing asks for nothing and keeps nothing.
#[test]
fn an_idle_minute_is_silent() {
    let mut t = world();
    t.wait(3000);
    assert_eq!(heard(&mut t), []);
}
