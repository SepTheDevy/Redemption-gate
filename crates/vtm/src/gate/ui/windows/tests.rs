//! Every gesture on things, played on the real rules.
use super::*;
use crate::gate::transfer::tests::{gate, loot::cellar, totals};
use Item::*;
use Person::{Christof, Serena, Wilhem};
use table::Table;

mod drawn;
mod storm;
mod table;
mod trade;
mod work;

const BAG: Grid = Grid::Bag(Christof);
const HIS: Grid = Grid::Bag(Wilhem);
const ME: Holder = Holder::Person(Christof);
const HIM: Holder = Holder::Person(Wilhem);
const HER: Holder = Holder::Person(Serena);

fn kind(i: Item) -> spot::Key {
    spot::Key::Kind(i)
}
fn bag() -> Table {
    let mut t = Table::new(gate());
    t.show(Win::Character);
    t
}
fn party() -> Table {
    let mut t = Table::new(gate());
    t.show(Win::Party);
    t
}
fn loot() -> Table {
    let mut t = Table::new(cellar());
    t.show(Win::Character);
    t.show(Win::Loot);
    t
}
/// The place on the floor whose holder this is.
fn found(t: &Table, h: Holder) -> Grid {
    let n = t.g.items.known.iter().position(|k| *k == h).expect("seen");
    Grid::Found(n as u32)
}

#[test]
fn clicks_choose_one_more_and_a_range() {
    let mut t = bag();
    let order = t.g.items_order(BAG);
    assert!(order.len() > 7, "{order:?}");
    let at = |n| Id::Cell(BAG, n);
    t.click(at(0));
    assert_eq!(t.ui.picked.keys, order[..1]);
    t.with("Ctrl", at(2));
    assert_eq!(t.ui.picked.keys, [order[0], order[2]]);
    t.with("Ctrl", at(0));
    assert_eq!(t.ui.picked.keys, [order[2]]);
    // A range starts at the thing clicked last without Shift.
    t.click(at(2));
    let last = order.len() - 2;
    t.with("Shift", at(last as u16));
    let loose = |all: &[spot::Key]| -> Vec<_> {
        let own = all.iter().copied();
        own.filter(|k| !t.g.items_equipped(BAG, *k)).collect()
    };
    let (part, all) = (loose(&order[2..=last]), loose(&order));
    assert!(!part.is_empty());
    assert_eq!(t.ui.picked.keys, part);
    t.key("Ctrl+A");
    // What is worn stays on, so nobody is stripped with the rest.
    assert_eq!(t.ui.picked.keys, all);
    assert!(all.len() < order.len());
    // Empty ground lets go of all.
    t.click(Id::Cell(BAG, VOID));
    assert!(t.ui.picked.keys.is_empty());
    assert_eq!(t.saves(), 0);
}

#[test]
fn a_group_is_dragged_to_a_face_in_one_batch() {
    let mut t = bag();
    let before = totals(&t.g.campaign);
    let (a, b) = (t.cell(BAG, kind(Arrow)), t.cell(BAG, kind(Minor)));
    let has = [Arrow, Minor].map(|i| (t.count(ME, i), t.count(HIM, i)));
    t.click(a);
    t.with("Ctrl", b);
    t.lift(b);
    t.hover(Id::Face(Wilhem));
    let word = t.word();
    assert!(
        matches!(&word, Ok(w) if w.starts_with("Give to Wilhem, then ")),
        "{word:?}"
    );
    t.release();
    let now = [Arrow, Minor].map(|i| (t.count(ME, i), t.count(HIM, i)));
    assert_eq!(now, has.map(|(mine, his)| (0, mine + his)));
    assert_eq!((t.saves(), t.said.last()), (1, Some(&Ok(()))));
    // Two stacks, however many pieces are in them.
    assert!(t.g.note.contains(": 2 items"), "{}", t.g.note);
    assert!(t.g.note.contains("Wilhem"), "{}", t.g.note);
    assert_eq!(totals(&t.g.campaign), before);
    // Both come back with one key.
    t.key("Ctrl+Z");
    let back = [Arrow, Minor].map(|i| (t.count(ME, i), t.count(HIM, i)));
    assert_eq!(back, has);
}

#[test]
fn things_go_from_bag_to_bag() {
    let mut t = party();
    let n = t.count(ME, Arrow);
    let his = t.count(HIM, Arrow);
    t.drag(t.cell(BAG, kind(Arrow)), Id::Cell(HIS, VOID));
    assert_eq!((t.count(ME, Arrow), t.count(HIM, Arrow)), (0, n + his));
    // Dropped where it already lies nothing happens and nothing is said.
    let note = t.g.note.clone();
    t.drag(t.cell(HIS, kind(Arrow)), Id::Cell(HIS, VOID));
    assert_eq!((t.saves(), t.g.note.clone()), (1, note));
    // A double-click hands it to the person whose figures are shown.
    t.double(t.cell(HIS, kind(Arrow)));
    assert_eq!(t.count(ME, Arrow), n + his);
}

#[test]
fn the_world_takes_things_and_a_favourite_asks_first() {
    let mut t = bag();
    let floor = Holder::Ground(t.g.hero().at);
    let n = t.count(ME, Arrow);
    t.throw(t.cell(BAG, kind(Arrow)));
    assert_eq!((t.count(ME, Arrow), t.count(floor, Arrow)), (0, n));
    let minor = t.cell(BAG, kind(Minor));
    let n = t.count(ME, Minor);
    t.hover(minor);
    t.key("H");
    assert!(t.g.campaign.tags.favourite(transfer::Key::Kind(Minor)));
    t.throw(t.cell(BAG, kind(Minor)));
    assert!(t.ui.ask.is_some());
    t.key("Esc");
    assert_eq!((t.count(ME, Minor), t.count(floor, Minor)), (n, 0));
    t.throw(t.cell(BAG, kind(Minor)));
    t.key("Enter");
    assert_eq!((t.count(ME, Minor), t.count(floor, Minor)), (0, n));
}

#[test]
fn worn_places_take_and_give() {
    let mut t = bag();
    let on = |t: &Table| t.g.items_worn(Christof, Slot::Main);
    if on(&t).is_some() {
        t.double(Id::Worn(Christof, Slot::Main));
    }
    assert_eq!(on(&t), None, "{:?}", t.said);
    t.drag(t.cell(BAG, kind(Sword)), Id::Worn(Christof, Slot::Main));
    assert_eq!(on(&t), Some(kind(Sword)), "{:?}", t.said);
    // The wrong place says so and changes nothing.
    let saves = t.saves();
    t.drag(t.cell(BAG, kind(Sword)), Id::Worn(Christof, Slot::Feet));
    assert_eq!(t.saves(), saves);
    assert_eq!(on(&t), Some(kind(Sword)));
    // Dragged from the worn place into the bag it comes off.
    t.drag(Id::Worn(Christof, Slot::Main), Id::Cell(BAG, VOID));
    assert_eq!(on(&t), None);
    // A double-click in the bag wears it, a second one takes it off.
    t.double(t.cell(BAG, kind(Sword)));
    assert_eq!(on(&t), Some(kind(Sword)));
    t.double(t.cell(BAG, kind(Sword)));
    assert_eq!(on(&t), None);
}

#[test]
fn only_one_of_a_worn_kind_leaves_its_place() {
    let mut t = bag();
    if t.g.items_worn(Christof, Slot::Main) != Some(kind(Sword)) {
        t.double(t.cell(BAG, kind(Sword)));
    }
    let n = t.count(ME, Sword);
    assert!(n > 1);
    t.drag(Id::Worn(Christof, Slot::Main), Id::Face(Wilhem));
    assert_eq!(t.count(ME, Sword), n - 1, "{:?} {}", t.said, t.g.note);
}

#[test]
fn a_flask_is_drunk_with_a_double_click() {
    let mut t = bag();
    let full = |t: &mut Table, less: u8| {
        let v = t.g.campaign.journey.vitae.as_mut().expect("a vampire");
        v.pool = v.limits().0 - less;
        t.g.campaign.bag.count(Flask)
    };
    t.g.campaign.bag.add(Flask, 2);
    let n = full(&mut t, 0);
    t.picture();
    t.double(t.cell(BAG, kind(Flask)));
    assert_eq!(t.last(), Some("Blood pool full."));
    assert_eq!((t.count(ME, Flask), t.saves()), (n, 0));
    full(&mut t, 4);
    t.double(t.cell(BAG, kind(Flask)));
    assert_eq!(t.count(ME, Flask), n - 1, "{:?} {}", t.said, t.g.note);
    assert_eq!(t.saves(), 1);
}

#[test]
fn the_menu_has_its_order_and_every_line_works() {
    let mut t = bag();
    t.right(t.cell(BAG, kind(Arrow)));
    let rows = &t.ui.menu.as_ref().expect("a menu").rows;
    let words: Vec<&str> = rows.iter().map(|l| l.text.as_str()).collect();
    let after = [
        "Compare",
        "Split",
        "Give to",
        "To storage",
        "Drop",
        "Mark as ware",
        "Favourite",
        "Put on the bar",
        "Examine",
    ];
    assert_eq!(words[1..], after);
    let gaps: Vec<bool> = rows.iter().map(|l| l.gap).collect();
    assert_eq!(gaps.iter().filter(|g| **g).count(), 2);
    assert!(gaps[6] && gaps[9]);
    let n = t.count(ME, Arrow);
    let stored = t.count(Holder::Storage, Arrow);
    t.choose("To storage");
    assert_eq!(t.count(Holder::Storage, Arrow), stored + n);
    t.key("Ctrl+Z");
    let his = t.count(HIM, Arrow);
    t.right(t.cell(BAG, kind(Arrow)));
    t.choose("Wilhem");
    assert_eq!(t.count(HIM, Arrow), his + n);
    t.key("Ctrl+Z");
    t.right(t.cell(BAG, kind(Arrow)));
    t.choose("Mark as ware");
    let arrows = transfer::Key::Kind(Arrow);
    assert!(t.g.campaign.tags.ware(arrows));
    t.right(t.cell(BAG, kind(Arrow)));
    t.choose("No longer a ware");
    assert!(!t.g.campaign.tags.ware(arrows));
    t.right(t.cell(BAG, kind(Arrow)));
    t.choose("Favourite");
    assert!(t.g.campaign.tags.favourite(arrows));
    t.right(t.cell(BAG, kind(Arrow)));
    t.choose("Examine");
    assert!(t.ui.windows.open(Win::Examine));
    let card = t.g.items.card.as_ref().expect("a card");
    let name = &card.shown.name;
    assert!(name.starts_with(Arrow.name()), "{name}");
    t.right(t.cell(BAG, kind(Minor)));
    t.choose("Drop");
    assert_eq!(t.count(ME, Minor), 0);
}

#[test]
fn a_menu_for_several_greys_what_needs_one() {
    let mut t = bag();
    t.click(t.cell(BAG, kind(Arrow)));
    t.with("Ctrl", t.cell(BAG, kind(Minor)));
    // The right button on one of them means all of them.
    t.right(t.cell(BAG, kind(Minor)));
    let menu = t.ui.menu.as_ref().expect("a menu");
    assert_eq!((&*menu.title, menu.icons.len()), ("2 items", 2));
    assert!(menu.note.ends_with(" kg"), "{}", menu.note);
    for (text, why) in [
        ("Compare", "Pick one item"),
        ("Split", "Pick one stack"),
        ("Put on the bar", "Pick one item"),
        ("Examine", "Pick one item"),
    ] {
        assert_eq!(t.line(text).off.as_deref(), Some(why), "{text}");
    }
    assert!(t.line("Give to").off.is_none());
    t.choose("To storage");
    assert_eq!((t.count(ME, Arrow), t.count(ME, Minor)), (0, 0));
    assert_eq!(t.saves(), 1);
    // On another thing it means that one alone.
    t.click(Id::Cell(BAG, 0));
    t.right(Id::Cell(BAG, 1));
    assert_eq!(t.ui.picked.keys.len(), 1);
}

#[test]
fn a_grey_line_says_why() {
    let mut t = bag();
    t.right(t.cell(BAG, kind(Arrow)));
    assert_eq!(t.line("Compare").off.as_deref(), Some("Cannot be equipped"));
    assert_eq!(
        t.line("Put on the bar").off.as_deref(),
        Some("Not for the bar")
    );
    let saves = t.saves();
    t.choose("Compare");
    assert!(t.ui.menu.is_some(), "a grey line leaves the menu open");
    assert_eq!(t.saves(), saves);
}

#[test]
fn a_stack_is_divided_with_a_number() {
    let mut t = bag();
    let n = t.count(ME, Arrow);
    let stored = t.count(Holder::Storage, Arrow);
    // From the menu: how many, then where to.
    t.right(t.cell(BAG, kind(Arrow)));
    t.choose("Split");
    assert!(t.ui.ask.is_some());
    t.answer(7);
    t.choose("To storage");
    assert_eq!(t.count(ME, Arrow), n - 7, "{:?} {}", t.said, t.g.note);
    assert_eq!(t.count(Holder::Storage, Arrow), stored + 7);
    // With Shift the place is known and only the number is asked for.
    let his = t.count(HIM, Arrow);
    t.lift(t.cell(BAG, kind(Arrow)));
    t.mods = table::held("Shift");
    t.hover(Id::Face(Wilhem));
    t.release();
    t.mods = Default::default();
    assert!(t.ui.ask.is_some());
    t.answer(5);
    assert_eq!(t.count(HIM, Arrow), his + 5, "{:?} {}", t.said, t.g.note);
    assert_eq!(t.count(ME, Arrow), n - 12);
    // Escape divides nothing.
    t.right(t.cell(BAG, kind(Arrow)));
    t.choose("Split");
    t.key("Esc");
    assert_eq!((t.count(ME, Arrow), t.saves()), (n - 12, 2));
}

#[test]
fn keys_mean_the_thing_under_the_pointer() {
    let mut t = bag();
    let n = t.count(ME, Arrow);
    let stored = t.count(Holder::Storage, Arrow);
    t.click(t.cell(BAG, kind(Minor)));
    t.hover(t.cell(BAG, kind(Arrow)));
    t.key("V");
    assert!(t.g.campaign.tags.ware(transfer::Key::Kind(Arrow)));
    assert!(!t.g.campaign.tags.ware(transfer::Key::Kind(Minor)));
    t.key("Z");
    assert_eq!(t.count(Holder::Storage, Arrow), stored + n);
    t.hover(t.cell(BAG, kind(Minor)));
    t.key("Delete");
    assert_eq!(t.count(ME, Minor), 0, "{:?} {}", t.said, t.g.note);
    assert_eq!(t.saves(), 3);
    t.hover(t.cell(BAG, kind(Sword)));
    let on = t.g.items_worn(Christof, Slot::Main) == Some(kind(Sword));
    t.key("Enter");
    let now = t.g.items_worn(Christof, Slot::Main) == Some(kind(Sword));
    assert_ne!(on, now);
}

#[test]
fn arrows_space_and_range_need_no_mouse() {
    let mut t = bag();
    let order = t.g.items_order(BAG);
    t.key("Right");
    assert_eq!(t.g.items.frame, Some((BAG, order[0])));
    t.key("Right");
    t.key("Shift+Right");
    let mut row = order[1..3].to_vec();
    if row.iter().any(|k| !t.g.items_equipped(BAG, *k)) {
        row.retain(|k| !t.g.items_equipped(BAG, *k));
    }
    assert_eq!(t.ui.picked.keys, row);
    t.key("Ctrl+Home");
    assert_eq!(t.g.items.frame, Some((BAG, order[0])));
    assert_eq!(t.ui.picked.keys, row, "only the frame moved");
    t.key("Space");
    assert!(t.ui.picked.keys.contains(&order[0]));
    t.key("End");
    assert_eq!(t.ui.picked.keys, order[order.len() - 1..]);
    // The keys mean the framed thing although the pointer rests elsewhere.
    t.hover(Id::Cell(BAG, 0));
    t.wait(300);
    t.key("Home");
    t.key("Right");
    t.key("V");
    assert!(t.g.campaign.tags.ware(order[1]), "{:?}", t.said);
    assert!(!t.g.campaign.tags.ware(order[0]));
}

#[test]
fn arrow_keys_take_the_light_from_the_pointer() {
    let mut t = bag();
    let order = t.g.items_order(BAG);
    let lit = |t: &Table| t.ui.hot.map(|h| h.0);
    t.hover(Id::Cell(BAG, 4));
    t.wait(300);
    assert!(t.ui.tips.now(t.now).is_some());
    t.key("Right");
    t.key("Right");
    t.picture();
    assert_eq!(lit(&t), Some(Id::Cell(BAG, 1)));
    assert_eq!(t.ui.tips.now(t.now), None, "the wait starts anew");
    t.wait(300);
    let told = t.ui.tips.now(t.now).map(|s| s.0);
    assert_eq!(told, Some(Id::Cell(BAG, 1)));
    // One step of the pointer and it leads again.
    t.hover(Id::Cell(BAG, 5));
    assert_eq!(lit(&t), Some(Id::Cell(BAG, 5)));
    assert_eq!(t.ui.led, None);
    t.key("V");
    assert!(t.g.campaign.tags.ware(order[5]));
}

#[test]
fn the_next_thing_takes_the_place_of_one_that_went_away() {
    let mut t = bag();
    let order = t.g.items_order(BAG);
    t.key("Right");
    t.key("Right");
    t.key("Z");
    t.picture();
    let left = t.g.items_order(BAG);
    assert!(!left.contains(&order[1]), "{:?} {}", t.said, t.g.note);
    assert_eq!(t.g.items.frame, Some((BAG, left[1])));
    assert_eq!(t.ui.led, t.g.items.frame);
    // At the end of the list it steps back.
    t.key("End");
    t.key("Z");
    t.picture();
    let left = t.g.items_order(BAG);
    assert_eq!(t.g.items.frame, left.last().map(|k| (BAG, *k)));
}

#[test]
fn search_and_filter_hide_and_dim() {
    let mut t = bag();
    let all = t.g.items_order(BAG).len();
    t.key("Ctrl+F");
    for c in "arrow".chars() {
        t.ui.search(Win::Character).write(c);
    }
    t.picture();
    // The bow speaks of arrows too.
    let found = t.g.items_order(BAG);
    assert!(found.contains(&kind(Arrow)) && found.len() < 4, "{found:?}");
    t.key("Esc");
    t.key("Ctrl+A");
    // The bow is in his hand and stays there.
    assert_eq!(t.ui.picked.keys, [kind(Arrow)]);
    let b = spot::Button::Filter(BAG, 1);
    t.ui.searches.clear();
    t.g.pressed(&t.h, &mut t.ui, b);
    t.picture();
    let some = t.g.items_order(BAG);
    assert!(!some.is_empty() && some.len() < all);
    // In the window of the party everything keeps its place.
    let mut t = party();
    let all = t.g.items_order(BAG);
    t.g.pressed(&t.h, &mut t.ui, b);
    t.picture();
    assert_eq!(t.g.items_order(BAG), all);
    assert_eq!(t.g.items_found(BAG), some);
}

#[test]
fn a_full_bag_says_who_and_who_else() {
    let mut t = bag();
    let bag = t.g.campaign.bag_of_mut(Wilhem).expect("he is here");
    while bag.weight_tenths() < 4000 {
        bag.add(Mail, 1);
    }
    t.picture();
    let had = t.count(HIM, Arrow);
    t.lift(t.cell(BAG, kind(Arrow)));
    t.hover(Id::Face(Wilhem));
    let word = t.word();
    assert_eq!(word, Err("Wilhem cannot carry more. Serena can.".into()));
    t.release();
    assert_eq!(t.saves(), 0);
    assert_eq!(t.count(HIM, Arrow), had);
}

#[test]
fn chests_and_floor_give_in_one_batch() {
    let mut t = loot();
    let near = found(&t, Holder::Site(1));
    let n = t.count(ME, Minor);
    // One click takes what lies here.
    t.click(t.cell(near, kind(Minor)));
    assert_eq!(t.count(ME, Minor), n + 2, "{:?} {}", t.said, t.g.note);
    // Arrows go back onto the pile, but not into a chest.
    let floor = Holder::Ground(t.g.hero().at);
    let pile = found(&t, floor);
    t.drag(t.cell(BAG, kind(Minor)), Id::Cell(pile, HEAD));
    assert_eq!(t.count(floor, Minor), n + 2, "{:?} {}", t.said, t.g.note);
    let chest = found(&t, Holder::Site(0));
    let saves = t.saves();
    t.drag(t.cell(BAG, kind(Arrow)), Id::Cell(chest, VOID));
    assert_eq!(t.saves(), saves);
    // Space takes everything that is left.
    t.key("Space");
    assert_eq!(t.saves(), saves + 1);
    assert!(t.count(ME, Silver) >= 5 && t.count(ME, Gold) >= 1);
    assert_eq!(t.count(floor, Minor), 0);
}

#[test]
fn a_heading_folds_its_list() {
    let mut t = loot();
    let chest = found(&t, Holder::Site(0));
    let n = t.g.items_order(chest).len();
    assert!(n > 1);
    t.click(Id::Cell(chest, HEAD));
    assert!(t.g.items_order(chest).is_empty());
    t.click(Id::Cell(chest, HEAD));
    assert_eq!(t.g.items_order(chest).len(), n);
}

#[test]
fn a_new_thing_loses_its_dot_under_the_pointer() {
    let mut t = loot();
    t.key("Space");
    let silver = transfer::Key::Kind(Silver);
    if t.g.campaign.tags.unseen(silver) {
        t.hover(t.cell(BAG, kind(Silver)));
        t.wait(400);
    }
    assert!(!t.g.campaign.tags.unseen(silver));
}

#[test]
fn a_tooltip_says_where_what_and_how() {
    let mut t = bag();
    t.hover(t.cell(BAG, kind(Sword)));
    t.wait(900);
    let tip = t.tip().expect("a tooltip");
    let n = t.count(ME, Sword);
    assert_eq!(tip.title, format!("{} x{n}", Sword.name()));
    assert!(tip.place.contains("bag"), "{}", tip.place);
    assert!(!tip.foot.is_empty());
}

#[test]
fn a_picture_of_five_hundred_things_is_quick() {
    let mut t = Table::new(gate());
    for n in 0..500 {
        let i = [Sword, Mail, Boots][n % 3];
        let own = inventory::Piece::example(i, 5000 + n as u64, Thorn);
        t.g.campaign.stored.0.push(own);
    }
    t.show(Win::Storage);
    t.wait(5000);
    assert!(t.g.items_order(Grid::Storage).len() >= 500);
    let deals = [Deal::storage(Win::Storage)];
    let start = std::time::Instant::now();
    for _ in 0..200 {
        t.g.items_frame(&mut t.ui, &deals, t.now);
    }
    let each = start.elapsed().as_secs_f64() * 1000. / 200.;
    println!("500 things: {each:.4} ms per picture");
    assert!(each < if cfg!(debug_assertions) { 4. } else { 0.4 });
}
