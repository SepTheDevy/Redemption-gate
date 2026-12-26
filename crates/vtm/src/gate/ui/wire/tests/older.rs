//! Every way that led to an old window leads to the new one.
use super::*;
use crate::gate::{
    party::Person,
    ui::older::panel,
    ui::window::{BAG, SHEET},
};

fn knob(n: u16) -> Id {
    Id::Button(Button::Other(n))
}
/// The page a window shows, `None` if it is not open.
fn page(t: &Table, win: Win) -> Option<u8> {
    t.g.ui.windows.get(win).map(|w| w.page)
}
/// This page is open and nothing else, and the world goes on after Esc.
fn back(t: &mut Table, win: Win, wanted: u8) {
    t.wait(400);
    assert_eq!(t.g.panel, Panel::World, "{win:?}: the old one stays away");
    assert_eq!(page(t, win), Some(wanted), "{win:?}");
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert!(!t.g.ui.windows.any(), "{win:?}");
    assert_eq!(t.g.panel, Panel::World, "{win:?}");
    assert!(t.g.world_runs());
}

#[test]
fn a_button_opens_the_window_with_the_same_things() {
    let mut t = Table::new("world");
    for (id, win, page) in [
        (knob(3100), Win::Map, 0),
        (knob(3101), Win::Character, SHEET),
        (knob(3102), Win::Character, BAG),
        (knob(3103), Win::Journal, 0),
        (knob(3104), Win::Map, 0),
        (knob(3200), Win::Journal, 0),
        (Id::Button(Button::Party), Win::Party, 0),
    ] {
        t.click(id);
        back(&mut t, win, page);
    }
}

/// The menu of a card shows the person of the card. Nobody else leads for it.
#[test]
fn the_menu_of_a_card_opens_the_window_of_this_person() {
    let mut t = Table::new("world");
    assert_eq!(t.g.campaign.party.lead, Person::Christof);
    t.over(Id::Face(Person::Wilhem));
    t.push(RIGHT);
    t.frame();
    let menu = t.g.ui.menu.as_ref().expect("the card has a menu");
    let row = menu.rows.iter().position(|r| r.text == "Open bag");
    t.click(Id::Menu(0, row.unwrap() as u8));
    assert_eq!(t.g.campaign.party.lead, Person::Christof);
    assert_eq!(page(&t, Win::Character), Some(BAG));
    assert_eq!(t.g.ui.windows.person(Win::Character), Some(Person::Wilhem));
}

/// In a fight nobody takes the turn of another to look into a bag.
#[test]
fn in_a_fight_a_card_changes_nobody() {
    let mut t = Table::fight();
    let lead = t.g.campaign.party.lead;
    let other = t.g.members().into_iter().find(|&p| p != lead).unwrap();
    for who in [other, lead] {
        let h = t.h.clone();
        t.g.order(&h, Order::Open(who, Win::Character, SHEET));
        t.frame();
        assert_eq!(t.g.campaign.party.lead, lead);
        assert_eq!(t.g.panel, Panel::World);
        assert_eq!(page(&t, Win::Character), Some(SHEET));
        assert_eq!(t.g.ui.windows.person(Win::Character), Some(who));
    }
}

/// None of the windows of the game has an old one behind it any more.
#[test]
fn a_command_opens_the_new_window() {
    let mut t = Table::new("world");
    for win in [Win::Character, Win::Party, Win::Journal, Win::Map] {
        assert_eq!(panel(win, 0), None, "{win:?}");
        let h = t.h.clone();
        t.g.order(&h, Order::Toggle(win, 0));
        back(&mut t, win, 0);
    }
}
