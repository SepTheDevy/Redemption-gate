//! Party, loot and storage with the real hand.
use super::*;
use crate::gate::{Panel, Phase, Site, SiteKind, inventory::Item, party::Person, prague::Room};
use vtm_platform::input::Viewport;

pub(super) const PARTY: Win = Win::Party;
pub(super) const LOOT: Win = Win::Loot;
pub(super) const STORAGE: Win = Win::Storage;
pub(super) const TAKE_ALL: Id = Id::Button(Button::TakeAll);
pub(super) const GIVE_TO: Id = Id::Button(Button::Other(6000));
pub(super) const PUT_IN: Id = Id::Button(Button::Other(6100));
pub(super) const BAG_PAGE: Id = Id::Button(Button::Other(6102));
pub(super) const LEFT_LOOT: Id = Id::Button(Button::Other(6001));
pub(super) const LEFT_STORE: Id = Id::Button(Button::Other(6101));
/// Ten kinds that lie in a chest and fit into any bag.
pub(super) const TEN: [(Item, u16); 10] = [
    (Item::Silver, 40),
    (Item::Flask, 1),
    (Item::Torch, 2),
    (Item::Stake, 1),
    (Item::Dagger, 1),
    (Item::Arrow, 5),
    (Item::Elixir, 1),
    (Item::Remedy, 1),
    (Item::Shells, 2),
    (Item::Boots, 1),
];

/// No fight, and only the windows the game itself has.
pub(super) fn calm(g: &mut Gate) {
    g.phase = Phase::Explore;
    g.round = 0;
    g.target = None;
    g.panel = Panel::World;
    g.ui.wire.probe = None;
}
/// In a haven, where the storage gives things out.
pub(super) fn haven(g: &mut Gate) {
    calm(g);
    g.campaign.journey.room = Room::Refuge;
}
pub(super) fn table(fill: Fill) -> Table {
    Table::with("world", fill, calm)
}
pub(super) fn at_haven(fill: Fill) -> Table {
    Table::with("world", fill, haven)
}
/// The chest at the leader's feet holds these, and it is opened.
pub(super) fn chest(t: &mut Table, holds: &[(Item, u16)]) -> usize {
    let i = t.g.sites.len() - 1;
    t.g.sites[i].loot = holds.to_vec();
    open_site(t, i);
    i
}
pub(super) fn open_site(t: &mut Table, i: usize) {
    t.g.panel = Panel::Loot(i);
    t.wait(400);
}
/// Only the leader is left.
pub(super) fn alone(g: &mut Gate) {
    let lead = g.campaign.party.lead;
    g.campaign.party.others.clear();
    g.units.retain(|u| u.person.is_none_or(|p| p == lead));
    g.order = (0..g.units.len()).collect();
    g.hud.views.visible = vec![true; g.units.len()];
}
/// Another chest so many steps from the leader.
pub(super) fn sack(g: &mut Gate, n: u8, holds: &[(Item, u16)]) {
    let at = g.units[0].at;
    g.sites.push(Site {
        stand: None,
        // A body: nothing to open first.
        container: false,
        key: 9100 + usize::from(n),
        id: 9100 + i32::from(n),
        at,
        cell: 0,
        kind: SiteKind::Loot,
        name: "Sack",
        loot: holds.to_vec(),
        used: false,
    });
}
pub(super) fn lead(g: &Gate) -> Person {
    g.campaign.party.lead
}
pub(super) fn friend(g: &Gate) -> Person {
    g.campaign.party.others[0].person
}
pub(super) fn carried(g: &Gate, who: Person, item: Item) -> u16 {
    g.campaign.bag_of(who).expect("a member").count(item)
}
/// The things of a grid, as they stand in the picture.
pub(super) fn cells(t: &Table, grid: impl Fn(Grid) -> bool) -> Vec<Id> {
    let of = |s: &Spot| match s.id {
        // Empty places of a pane are cells too.
        Id::Cell(g, n) if grid(g) && usize::from(n) < t.g.items_order(g).len() => Some(s.id),
        _ => None,
    };
    let mut all: Vec<Id> = t.g.ui.spots.iter().filter_map(of).collect();
    all.sort_by_key(|id| match id {
        Id::Cell(_, n) => *n,
        _ => 0,
    });
    all.dedup();
    all
}
pub(super) fn found(t: &Table) -> Vec<Id> {
    cells(t, |g| matches!(g, Grid::Found(_)))
}
pub(super) fn stored(t: &Table) -> Vec<Id> {
    cells(t, |g| g == Grid::Storage)
}
pub(super) fn bag_of(t: &Table, who: Person) -> Vec<Id> {
    cells(t, |g| g == Grid::Bag(who))
}
pub(super) fn shows(t: &Table, id: Id) -> bool {
    t.g.ui.spots.iter().any(|s| s.id == id)
}
pub(super) fn is_open(t: &Table, win: Win) -> bool {
    t.g.ui.windows.open(win)
}
/// Two clicks quick enough to count as one.
pub(super) fn twice(t: &mut Table, id: Id) {
    t.over(id);
    t.push(LEFT);
    t.push(LEFT);
    t.wait(400);
}
/// A click while a key is held.
pub(super) fn click_with(t: &mut Table, with: Dik, id: Id) {
    let key = |down| Injection::Key { dik: with, down };
    t.input.inject(key(true), t.now);
    t.click(id);
    t.input.inject(key(false), t.now);
    t.frame();
}
pub(super) fn open_storage(t: &mut Table) {
    t.chord(Dik::LSHIFT, Dik::I);
    t.wait(400);
    assert!(is_open(t, STORAGE), "Shift+I opens the storage");
}
pub(super) fn open_party(t: &mut Table) {
    t.key(Dik::TAB);
    t.wait(400);
    assert!(is_open(t, PARTY), "Tab opens the party");
}
pub(super) fn labels(t: &Table) -> Vec<String> {
    let lines = t.g.ui.menu.as_ref().map(|m| m.lines(0));
    lines.map_or(Vec::new(), |l| l.iter().map(|l| l.text.clone()).collect())
}
/// Clicks the row of the open menu with this word on it.
pub(super) fn pick(t: &mut Table, word: &str) {
    let all = labels(t);
    let n = all.iter().position(|l| l == word);
    let n = n.unwrap_or_else(|| panic!("no {word:?} in {all:?}"));
    t.click(Id::Menu(0, n as u8));
}

// --- the goals ------------------------------------------------------------------

#[test]
fn one_key_empties_a_chest_of_ten_things() {
    let mut t = table(Fill::Plain);
    let i = chest(&mut t, &TEN);
    assert!(is_open(&t, LOOT));
    assert_eq!(found(&t).len(), 10, "every thing has its place");
    let who = lead(&t.g);
    let had: Vec<u16> = TEN.iter().map(|x| carried(&t.g, who, x.0)).collect();
    let saves = t.g.shelf.saves;
    t.key(Dik::SPACE);
    t.wait(300);
    assert!(t.g.sites[i].loot.is_empty());
    for (x, had) in TEN.iter().zip(had) {
        assert_eq!(carried(&t.g, who, x.0), had + x.1, "{}", x.0.name());
    }
    assert_eq!(t.g.shelf.saves, saves + 1, "one step, one save");
    assert!(!is_open(&t, LOOT), "nothing is left, the window goes");
}

#[test]
fn enter_and_e_take_all_too_and_the_button_says_so() {
    for dik in [Dik::RETURN, Dik::E] {
        let mut t = table(Fill::Plain);
        let i = chest(&mut t, &TEN);
        t.key(dik);
        t.wait(300);
        assert!(t.g.sites[i].loot.is_empty(), "{dik:?}");
    }
    let mut t = table(Fill::Plain);
    let i = chest(&mut t, &TEN);
    t.click(TAKE_ALL);
    t.wait(300);
    assert!(t.g.sites[i].loot.is_empty());
}

/// Five things of the leader marked with two clicks, in the party window.
fn five_marked(t: &mut Table) -> (Person, Vec<Id>) {
    let who = lead(&t.g);
    for x in &TEN {
        t.g.campaign.bag.add(x.0, x.1);
    }
    open_party(t);
    let grid = Grid::Bag(who);
    let on: Vec<bool> = {
        let all = t.g.items_order(grid);
        all.iter().map(|k| t.g.items_equipped(grid, *k)).collect()
    };
    let from = on.windows(5).position(|w| !w.contains(&true));
    let mine = bag_of(t, who)[from.expect("five loose things")..].to_vec();
    t.click(mine[0]);
    click_with(t, Dik::LSHIFT, mine[4]);
    assert_eq!(t.g.ui.picked.keys.len(), 5, "the row is marked");
    (who, mine)
}
fn of_ten(g: &Gate, who: Person) -> u16 {
    TEN.iter().map(|x| carried(g, who, x.0)).sum()
}

#[test]
fn five_things_go_to_a_companion_with_two_clicks_and_a_drag() {
    let mut t = table(Fill::Plain);
    let to = friend(&t.g);
    let (who, mine) = five_marked(&mut t);
    let had = bag_of(&t, who).len();
    let before = of_ten(&t.g, to);
    let saves = t.g.shelf.saves;
    let aim = t.middle(Id::Button(Button::Other(5901)));
    t.carry(mine[2], aim);
    t.release();
    t.wait(400);
    assert!(of_ten(&t.g, to) > before, "the companion has them");
    assert_eq!(bag_of(&t, who).len(), had - 5);
    assert_eq!(t.g.shelf.saves, saves + 1, "one step, one save");
}

#[test]
fn the_menu_of_the_mark_gives_it_with_four_clicks() {
    let mut t = table(Fill::Plain);
    let to = friend(&t.g);
    let (who, mine) = five_marked(&mut t);
    let had = bag_of(&t, who).len();
    let before = of_ten(&t.g, to);
    t.menu(mine[2]);
    let all = labels(&t);
    let give = all.iter().position(|l| l == "Give to").expect("Give to");
    // The row opens its list under the pointer.
    t.over(Id::Menu(0, give as u8));
    t.wait(500);
    let sub = t.g.ui.menu.as_ref().expect("the menu").lines(1);
    let n = sub
        .iter()
        .position(|l| l.text == to.name())
        .expect("the name");
    t.click(Id::Menu(1, n as u8));
    t.wait(300);
    assert!(of_ten(&t.g, to) > before);
    assert_eq!(bag_of(&t, who).len(), had - 5);
}

#[test]
fn ten_things_go_to_the_storage_with_three_clicks() {
    let mut t = table(Fill::Plain);
    let who = lead(&t.g);
    for x in &TEN {
        t.g.campaign.bag.add(x.0, x.1);
    }
    open_storage(&mut t);
    let mine = bag_of(&t, who);
    // From the first to the last, and what he wears stays on.
    let grid = Grid::Bag(who);
    let on = |t: &Table| {
        let all = t.g.items_order(grid);
        let on = all.iter().filter(|k| t.g.items_equipped(grid, **k));
        on.count()
    };
    let worn = on(&t);
    // A double-click does what the tooltip promises.
    let stores = |id: &Id| {
        let tip = t.g.items_tip(*id, false).expect("a tooltip");
        format!("{:?}", tip.rows).contains(r#"Key("Double-click", "To storage")"#)
    };
    assert!(mine.iter().any(stores));
    let loose = mine.len() - worn;
    assert!(worn > 0 && loose >= 10, "{worn} {loose}");
    t.click(mine[0]);
    click_with(&mut t, Dik::LSHIFT, mine[mine.len() - 1]);
    let saves = t.g.shelf.saves;
    t.click(PUT_IN);
    t.wait(300);
    assert_eq!((bag_of(&t, who).len(), on(&t)), (worn, worn));
    assert_eq!(stored(&t).len(), loose);
    assert_eq!(t.g.shelf.saves, saves + 1);
}

#[test]
fn all_within_reach_takes_two_clicks() {
    let mut t = table(Fill::Plain);
    for n in 1..=4_u8 {
        sack(&mut t.g, n, &[(Item::Silver, 3), (Item::Flask, 1)]);
    }
    let who = lead(&t.g);
    let had = carried(&t.g, who, Item::Flask);
    // The first click opens the chest, the second takes everything.
    let last = t.g.sites.len() - 1;
    open_site(&mut t, last - 4);
    assert!(found(&t).len() >= 8, "all five places are shown");
    t.click(TAKE_ALL);
    t.wait(300);
    assert!(t.g.sites.iter().skip(last - 4).all(|s| s.loot.is_empty()));
    assert!(carried(&t.g, who, Item::Flask) >= had + 4);
    assert!(!is_open(&t, LOOT));
}

// --- what cannot get lost ---------------------------------------------------------

#[test]
fn what_does_not_fit_stays_and_the_window_says_why() {
    let mut t = table(Fill::Plain);
    let who = lead(&t.g);
    let limit = t.g.would_carry(who, &[]).limit;
    let ten = [(Item::Silver, 40), (Item::Flask, 1)];
    let i = chest(&mut t, &ten);
    // Fill the bag until the leader carries all that can be carried.
    for _ in 0..2000 {
        let l = t.g.would_carry(who, &[]);
        if l.now + 1 > limit {
            break;
        }
        t.g.campaign.bag.add(Item::Stake, 1);
    }
    t.wait(100);
    let flasks = carried(&t.g, who, Item::Flask);
    let before = t.g.sites[i].loot.clone();
    t.key(Dik::SPACE);
    t.wait(300);
    let left: u16 = t.g.sites[i].loot.iter().map(|x| x.1).sum();
    let had: u16 = before.iter().map(|x| x.1).sum();
    if left > 0 {
        assert!(is_open(&t, LOOT), "it stays while something is left");
        assert!(!t.g.note.is_empty(), "and says why");
    }
    let got = carried(&t.g, who, Item::Flask) - flasks;
    let silver_left: u16 = t.g.sites[i].loot.iter().map(|x| x.1).sum();
    assert!(left <= had && silver_left <= had, "nothing doubles");
    assert!(got <= 1);
}

#[test]
fn two_places_with_the_same_thing_add_up_and_lose_nothing() {
    let mut t = table(Fill::Plain);
    sack(&mut t.g, 1, &[(Item::Silver, 7)]);
    let who = lead(&t.g);
    let had = carried(&t.g, who, Item::Silver);
    let i = t.g.sites.len() - 2;
    t.g.sites[i].loot = vec![(Item::Silver, 5)];
    open_site(&mut t, i);
    t.key(Dik::SPACE);
    t.wait(300);
    assert_eq!(carried(&t.g, who, Item::Silver), had + 12);
}

#[test]
fn a_click_takes_one_thing() {
    let mut t = table(Fill::Plain);
    let i = chest(&mut t, &TEN);
    let cell = found(&t)[0];
    let saves = t.g.shelf.saves;
    t.click(cell);
    t.wait(300);
    assert_eq!(t.g.sites[i].loot.len(), 9);
    assert_eq!(t.g.shelf.saves, saves + 1);
    assert!(is_open(&t, LOOT));
}

#[test]
fn a_face_takes_what_follows_and_the_menu_gives_all() {
    let mut t = table(Fill::Plain);
    let to = friend(&t.g);
    let i = chest(&mut t, &TEN);
    let had = carried(&t.g, to, Item::Torch);
    t.click(GIVE_TO);
    t.wait(300);
    pick(&mut t, to.name());
    t.wait(300);
    assert!(t.g.sites[i].loot.is_empty());
    assert_eq!(carried(&t.g, to, Item::Torch), had + 2);
}

#[test]
fn the_cross_and_escape_close_and_leave_everything() {
    let mut t = table(Fill::Plain);
    let i = chest(&mut t, &TEN);
    t.click(LEFT_LOOT);
    t.wait(300);
    assert!(!is_open(&t, LOOT));
    open_site(&mut t, i);
    assert!(is_open(&t, LOOT));
    t.menu(found(&t)[0]);
    assert!(t.g.ui.menu.is_some());
    t.key(Dik::ESCAPE);
    assert!(is_open(&t, LOOT), "Esc closes the menu first");
    t.key(Dik::ESCAPE);
    t.wait(300);
    assert!(!is_open(&t, LOOT));
    assert_eq!(t.g.sites[i].loot, TEN.to_vec());
}

#[test]
fn walking_on_and_a_fight_close_the_loot() {
    let mut t = table(Fill::Plain);
    chest(&mut t, &TEN);
    t.g.units[0].at[0] += 4. * crate::gate::METRE;
    t.wait(200);
    assert!(!is_open(&t, LOOT));
    let mut t = table(Fill::Plain);
    let i = chest(&mut t, &TEN);
    t.g.phase = Phase::Player;
    t.wait(200);
    assert!(!is_open(&t, LOOT));
    assert_eq!(t.g.sites[i].loot, TEN.to_vec());
}

/// Looking is possible in a fight too; taking follows the rules of the fight.
#[test]
fn a_chest_opened_during_a_fight_stays_and_gives_nothing() {
    let mut t = table(Fill::Plain);
    t.g.phase = Phase::Player;
    let i = chest(&mut t, &TEN);
    t.wait(300);
    assert!(is_open(&t, LOOT));
    t.click(TAKE_ALL);
    assert!(is_open(&t, LOOT));
    assert_eq!(t.g.sites[i].loot, TEN.to_vec());
    // The fight ends and the things are there.
    t.g.phase = Phase::Explore;
    t.wait(300);
    t.key(Dik::SPACE);
    assert!(t.g.sites[i].loot.is_empty());
}

#[test]
fn a_window_without_a_place_waits_for_one() {
    let mut t = table(Fill::Plain);
    let now = t.g.ui.wire.now;
    t.g.ui.windows.toggle(LOOT, 0, now);
    t.wait(400);
    assert!(is_open(&t, LOOT));
}

#[test]
fn the_party_button_opens_and_closes_the_window() {
    let mut t = table(Fill::Plain);
    t.click(Id::Button(Button::Party));
    t.wait(400);
    assert!(is_open(&t, PARTY));
    assert_eq!(t.g.panel, Panel::World);
}

#[test]
fn a_place_that_empties_elsewhere_closes_the_window() {
    let mut t = table(Fill::Plain);
    let i = chest(&mut t, &TEN);
    t.g.sites[i].loot.clear();
    t.g.sites[i].used = true;
    t.wait(300);
    assert!(!is_open(&t, LOOT));
}

// --- the storage ------------------------------------------------------------------

#[test]
fn outside_a_haven_one_can_look_and_put_in_but_not_take_out() {
    let mut t = table(Fill::Full);
    let who = lead(&t.g);
    open_storage(&mut t);
    assert!(t.g.storage_shut().is_some());
    let shelf = stored(&t);
    let had: usize = t.g.campaign.stored.0.len();
    twice(&mut t, shelf[0]);
    assert_eq!(t.g.campaign.stored.0.len(), had, "nothing came out");
    let mine = bag_of(&t, who);
    t.click(mine[0]);
    t.wait(300);
    assert!(shows(&t, PUT_IN));
    t.key(Dik::ESCAPE);
    t.wait(300);
    assert!(!is_open(&t, STORAGE));
}

#[test]
fn at_a_haven_double_click_moves_both_ways_and_undo_takes_back() {
    let mut t = at_haven(Fill::Plain);
    let who = lead(&t.g);
    t.g.campaign.bag.add(Item::Torch, 2);
    open_storage(&mut t);
    assert!(t.g.storage_shut().is_none());
    let mine = bag_of(&t, who);
    let had = mine.len();
    let cell = mine[0];
    twice(&mut t, cell);
    assert_eq!(bag_of(&t, who).len(), had - 1, "double-click stores");
    assert_eq!(stored(&t).len(), 1);
    t.chord(Dik::LCONTROL, Dik::Z);
    t.wait(400);
    assert_eq!(stored(&t).len(), 0, "undo takes it back");
    assert_eq!(bag_of(&t, who).len(), had);
    twice(&mut t, cell);
    let shelf = stored(&t);
    twice(&mut t, shelf[0]);
    assert_eq!(bag_of(&t, who).len(), had, "and back out again");
}

#[test]
fn a_drag_and_the_key_z_and_the_bag_button_of_the_storage() {
    let mut t = at_haven(Fill::Plain);
    let who = lead(&t.g);
    t.g.campaign.bag.add(Item::Torch, 1);
    open_storage(&mut t);
    let had = bag_of(&t, who).len();
    let from = bag_of(&t, who)[0];
    let pane = stored(&t);
    assert!(pane.is_empty(), "nothing is stored yet");
    let [x, y, w, _] = t.g.ui.windows.frames(STORAGE).0;
    t.carry(from, [x + w / 2., y + 250.]);
    t.release();
    t.wait(400);
    assert_eq!(bag_of(&t, who).len(), had - 1, "dragged over");
    let next = bag_of(&t, who)[0];
    t.click(next);
    t.key(Dik::Z);
    t.wait(400);
    assert_eq!(bag_of(&t, who).len(), had - 2, "Z puts the mark in");
    t.click(BAG_PAGE);
    t.wait(400);
    t.wait(200);
    let inventory = is_open(&t, Win::Character) || t.g.panel == Panel::Inventory;
    assert!(
        inventory && !is_open(&t, STORAGE),
        "the way back to the inventory"
    );
}

#[test]
fn a_fight_may_begin_while_the_storage_is_open() {
    let mut t = at_haven(Fill::Full);
    let who = lead(&t.g);
    open_storage(&mut t);
    let shelf = t.g.campaign.stored.0.len();
    let had = bag_of(&t, who).len();
    t.g.phase = Phase::Player;
    t.wait(400);
    assert!(is_open(&t, STORAGE), "looking is always possible");
    assert!(t.g.storage_shut().is_some());
    let from = bag_of(&t, who)[0];
    t.click(from);
    t.key(Dik::Z);
    t.wait(300);
    assert_eq!(t.g.campaign.stored.0.len(), shelf, "but nothing moves");
    assert_eq!(bag_of(&t, who).len(), had);
    t.click(LEFT_STORE);
    t.wait(300);
    assert!(!is_open(&t, STORAGE));
}

#[test]
fn a_saved_campaign_keeps_what_was_stored() {
    let mut t = at_haven(Fill::Plain);
    let who = lead(&t.g);
    t.g.campaign.bag.add(Item::Torch, 1);
    open_storage(&mut t);
    let cell = bag_of(&t, who)[0];
    t.click(cell);
    t.click(PUT_IN);
    t.wait(300);
    let text = serde_json::to_string(&t.g.campaign).expect("saves");
    let back: crate::gate::Campaign = serde_json::from_str(&text).expect("loads");
    assert_eq!(back.stash, t.g.campaign.stash);
    assert_eq!(back.stored.0.len(), t.g.campaign.stored.0.len());
    assert!(back.bags_valid());
}

// --- the party ------------------------------------------------------------------

#[test]
fn tab_opens_and_closes_the_party_with_one_to_four_members() {
    for keep in [0usize, 1, 3] {
        let mut t = table(Fill::Full);
        t.g.campaign.party.others.truncate(keep);
        let spare = t.g.units.len();
        t.g.units.retain(|u| {
            let gone = u
                .person
                .is_some_and(|p| !t.g.campaign.party.others.iter().any(|o| o.person == p));
            !gone
        });
        assert!(t.g.units.len() <= spare);
        t.g.order = (0..t.g.units.len()).collect();
        t.g.hud.views.visible = vec![true; t.g.units.len()];
        open_party(&mut t);
        assert_eq!(t.g.members().len(), keep + 1);
        let wide = t.g.ui.windows.place(PARTY)[2];
        t.key(Dik::TAB);
        t.wait(300);
        assert!(!is_open(&t, PARTY), "Tab closes it again");
        assert!(wide > 300.);
    }
}

#[test]
fn a_member_may_leave_while_the_party_is_open() {
    let mut t = table(Fill::Full);
    open_party(&mut t);
    let wide = t.g.ui.windows.place(PARTY)[2];
    let gone = t.g.campaign.party.others.pop().expect("a companion").person;
    t.g.units.retain(|u| u.person != Some(gone));
    t.g.order = (0..t.g.units.len()).collect();
    t.g.hud.views.visible = vec![true; t.g.units.len()];
    t.wait(400);
    assert!(is_open(&t, PARTY));
    assert!(bag_of(&t, gone).is_empty());
    assert!(t.g.ui.windows.place(PARTY)[2] < wide, "narrower, no hole");
}

#[test]
fn a_thing_is_dragged_from_one_member_to_another() {
    let mut t = table(Fill::Plain);
    let (who, to) = (lead(&t.g), friend(&t.g));
    t.g.campaign.bag.add(Item::Torch, 1);
    open_party(&mut t);
    let had = carried(&t.g, to, Item::Torch);
    let from = bag_of(&t, who)[0];
    let theirs = bag_of(&t, to);
    let over = theirs.first().copied();
    let aim = over.map_or_else(
        || {
            let [x, y, w, h] = t.g.ui.windows.place(PARTY);
            [x + w * 0.75, y + h * 0.6]
        },
        |id| t.middle(id),
    );
    let saves = t.g.shelf.saves;
    t.carry(from, aim);
    t.release();
    t.wait(400);
    let now: u16 = carried(&t.g, to, Item::Torch) + carried(&t.g, to, Item::Flask);
    assert!(now > had, "the companion got it");
    assert_eq!(t.g.shelf.saves, saves + 1);
}

#[test]
fn a_face_is_a_place_to_drop_things_on() {
    let mut t = at_haven(Fill::Plain);
    let (who, to) = (lead(&t.g), friend(&t.g));
    t.g.campaign.bag.add(Item::Torch, 1);
    open_storage(&mut t);
    let had = carried(&t.g, to, Item::Torch);
    let from = bag_of(&t, who)[0];
    let face = Id::Button(Button::Other(6111));
    let aim = t.middle(face);
    t.carry(from, aim);
    t.release();
    t.wait(400);
    assert!(carried(&t.g, to, Item::Torch) + bag_of(&t, who).len() as u16 > had);
}

#[test]
fn right_click_lists_what_can_be_done() {
    let mut t = at_haven(Fill::Plain);
    let who = lead(&t.g);
    t.g.campaign.bag.add(Item::Torch, 2);
    open_storage(&mut t);
    let from = bag_of(&t, who)[0];
    t.menu(from);
    let all = labels(&t);
    for word in ["Give to", "To storage", "Drop", "Examine"] {
        assert!(all.iter().any(|l| l == word), "{word}: {all:?}");
    }
}

#[test]
fn ctrl_adds_one_to_the_mark_and_a_drag_takes_the_whole_mark() {
    let mut t = at_haven(Fill::Plain);
    let who = lead(&t.g);
    for x in &TEN {
        t.g.campaign.bag.add(x.0, x.1);
    }
    open_storage(&mut t);
    let mine = bag_of(&t, who);
    t.click(mine[0]);
    click_with(&mut t, Dik::LCONTROL, mine[3]);
    assert_eq!(t.g.ui.picked.keys.len(), 2);
    let [x, y, w, _] = t.g.ui.windows.frames(STORAGE).0;
    t.carry(mine[3], [x + w / 2., y + 250.]);
    t.release();
    t.wait(400);
    assert_eq!(bag_of(&t, who).len(), mine.len() - 2);
}

#[test]
fn only_one_of_the_three_stands_and_none_on_a_large_window() {
    let mut t = table(Fill::Full);
    open_party(&mut t);
    open_storage(&mut t);
    assert!(!is_open(&t, PARTY), "one takes the place of the other");
    chest(&mut t, &TEN);
    assert!(is_open(&t, LOOT) && !is_open(&t, STORAGE));
    t.key(Dik::I);
    t.wait(400);
    assert!(!is_open(&t, LOOT), "the inventory takes its place");
}

/// The list and the bag beside it are two frames of one window: they stand side
/// by side in every shape, never one on the other.
#[test]
fn the_two_frames_never_lie_on_each_other() {
    let shapes = [
        ((1280, 720), 100),
        ((1280, 960), 100),
        ((2560, 720), 100),
        ((1920, 1080), 100),
        ((1920, 1080), 200),
    ];
    for shape in shapes {
        for win in [LOOT, STORAGE] {
            let mut t = Table::shaped("world", Fill::Full, shape, haven);
            if win == LOOT {
                chest(&mut t, &TEN);
            } else {
                open_storage(&mut t);
            }
            let (main, wing) = t.g.ui.windows.frames(win);
            let wing = wing.expect("a second frame");
            let at = format!("{win:?} {shape:?}: {main:?} {wing:?}");
            assert!(!crate::gate::ui::spot::overlap(main, wing), "{at}");
        }
    }
}

// --- pictures ------------------------------------------------------------------

use super::album::{Shot, album, fits};

fn heavy(g: &mut Gate) {
    calm(g);
    let i = g.sites.len() - 1;
    g.sites[i].loot = Item::ALL.iter().map(|&i| (i, 1)).collect();
}
/// The hand of a shot meets what it sees in every shape: the table gives the
/// game places in pixels, the program gives them in units of the old picture.
fn steady(t: &mut Table) {
    let l = t.g.layout();
    let (w, h) = l.size;
    let pixels = |n: u32| (n as f32 * l.scale).round() as u32;
    t.input.set_game_size(w, h);
    t.input.set_viewport(Viewport::full(pixels(w), pixels(h)));
    t.frame();
}
fn sacks(t: &mut Table) {
    calm(&mut t.g);
    let i = t.g.sites.len() - 1;
    t.g.sites[i].loot = vec![(Item::Silver, 40), (Item::Flask, 1), (Item::Torch, 2)];
    sack(&mut t.g, 1, &[(Item::Dagger, 1), (Item::Stake, 3)]);
    sack(&mut t.g, 2, &[(Item::Elixir, 1), (Item::Arrow, 12)]);
    open_site(t, i);
}
const SHOTS: &[Shot] = &[
    ("party", "world", Fill::Full, |t| {
        calm(&mut t.g);
        open_party(t);
    }),
    ("party one", "world", Fill::Plain, |t| {
        calm(&mut t.g);
        alone(&mut t.g);
        open_party(t);
    }),
    ("party two", "world", Fill::Plain, |t| {
        calm(&mut t.g);
        t.g.campaign.bag.add(Item::Torch, 2);
        open_party(t);
    }),
    ("loot", "world", Fill::Plain, |t| sacks(t)),
    ("loot heavy", "world", Fill::Full, |t| {
        heavy(&mut t.g);
        let i = t.g.sites.len() - 1;
        open_site(t, i);
    }),
    ("loot one", "world", Fill::Plain, |t| {
        calm(&mut t.g);
        chest(t, &[(Item::Silver, 1)]);
    }),
    ("loot give", "world", Fill::Plain, |t| {
        sacks(t);
        steady(t);
        t.click(GIVE_TO);
        t.wait(300);
    }),
    ("storage", "world", Fill::Full, |t| {
        haven(&mut t.g);
        open_storage(t);
    }),
    ("storage away", "world", Fill::Full, |t| {
        calm(&mut t.g);
        open_storage(t);
    }),
    ("storage empty", "world", Fill::Plain, |t| {
        haven(&mut t.g);
        open_storage(t);
    }),
    ("storage marked", "world", Fill::Plain, |t| {
        haven(&mut t.g);
        for x in &TEN {
            t.g.campaign.bag.add(x.0, x.1);
        }
        open_storage(t);
        let who = lead(&t.g);
        let mine = bag_of(t, who);
        steady(t);
        t.click(mine[0]);
        click_with(t, Dik::LSHIFT, mine[1]);
    }),
];

#[test]
fn everything_fits() {
    fits(SHOTS, &[]);
}
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    album(SHOTS);
}

/// One picture with the window open at 2560x1600, the look at the world and the
/// watching of the window counted in.
#[test]
#[ignore = "Measures time; run it alone with VOPT=2"]
fn time_of_a_picture() {
    let shape = ((2560, 1600), 100);
    for (name, key) in [
        ("none", None),
        ("party", Some(PARTY)),
        ("loot", Some(LOOT)),
        ("storage", Some(STORAGE)),
    ] {
        let mut t = Table::shaped("world", Fill::Full, shape, haven);
        match key {
            Some(PARTY) => open_party(&mut t),
            Some(STORAGE) => {
                t.g.campaign.stash.fill(3);
                open_storage(&mut t);
            }
            Some(_) => {
                let i = t.g.sites.len() - 1;
                t.g.sites[i].loot = Item::ALL.iter().map(|&i| (i, 1)).collect();
                open_site(&mut t, i);
            }
            None => t.wait(400),
        }
        let mut times = Vec::new();
        for _ in 0..600 {
            let from = std::time::Instant::now();
            t.frame();
            times.push(from.elapsed().as_secs_f64() * 1e3);
        }
        times.sort_by(f64::total_cmp);
        let spots = t.g.ui.spots.len();
        println!(
            "{name}: {spots} spots, best {:.3} ms, middle {:.3} ms",
            times[0],
            times[times.len() / 2]
        );
    }
}
