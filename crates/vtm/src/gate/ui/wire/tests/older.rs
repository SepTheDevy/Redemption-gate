//! The old windows stand in for the new ones that have not come over.
use super::*;
use crate::gate::{party::Person, ui::older::panel, ui::window::SHEET};

fn knob(n: u16) -> Id {
    Id::Button(Button::Other(n))
}
/// Nothing invisible is open, and the world goes on after Esc.
fn back(t: &mut Table, open: Panel) {
    assert_eq!(t.g.panel, open);
    assert!(!t.g.ui.windows.any());
    t.key(Dik::ESCAPE);
    t.frame();
    assert_eq!(t.g.panel, Panel::World);
    assert!(t.g.world_runs());
}

#[test]
fn a_button_opens_the_old_window_with_the_same_things() {
    let mut t = Table::new("world");
    for (id, open) in [
        (knob(3100), Panel::Map),
        (knob(3101), Panel::Sheet),
        (knob(3102), Panel::Inventory),
        (knob(3103), Panel::Journal),
        (knob(3104), Panel::Map),
        (knob(3200), Panel::Journal),
        (Id::Button(Button::Party), Panel::Sheet),
    ] {
        t.click(id);
        back(&mut t, open);
    }
}

/// The menu of a card shows the person of the card, who leads from then on.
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
    assert_eq!(t.g.campaign.party.lead, Person::Wilhem);
    back(&mut t, Panel::Inventory);
}

/// In a fight nobody takes the turn of another to look into a bag.
#[test]
fn in_a_fight_a_card_changes_nobody() {
    let mut t = Table::fight();
    let lead = t.g.campaign.party.lead;
    let other = t.g.members().into_iter().find(|&p| p != lead).unwrap();
    t.g.obey(&t.h, Order::Open(other, Win::Character, SHEET));
    assert_eq!((t.g.campaign.party.lead, t.g.panel), (lead, Panel::World));
    assert!(t.g.note.contains(lead.name()), "{}", t.g.note);
    t.g.obey(&t.h, Order::Open(lead, Win::Character, SHEET));
    back(&mut t, Panel::Sheet);
}

/// A window with an old one behind it never opens on its own.
#[test]
fn no_command_opens_an_invisible_window() {
    let mut t = Table::fight();
    for win in [Win::Character, Win::Party, Win::Journal, Win::Map] {
        let Some(old) = panel(win, 0) else { continue };
        t.g.order(&t.h, Order::Toggle(win, 0));
        back(&mut t, old);
    }
}
