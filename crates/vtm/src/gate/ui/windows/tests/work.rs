//! Jewels, scrolls and the item card.
use super::*;
use crate::gate::ui::spot::List as Rows;
use crate::gate::ui::{
    flow::{Order, Verb},
    menu::Does,
};
use inventory::Piece;

const MARK: u64 = 7001;
const EXACT: spot::Key = spot::Key::Exact(MARK);

/// Christof has a mail with an open socket, and some jewels.
fn smith() -> Table {
    let mut own = Piece::example(Mail, MARK, Thorn);
    own.stones = [None; 4];
    let (mut g, h) = gate();
    g.campaign.bag.pieces.0.push(own);
    for (i, n) in [(Mail, 1), (Rain, 1), (Quill, 1)] {
        // The rolled copy counts as one of its kind.
        g.campaign.bag.add(i, n);
    }
    assert!(g.campaign.valid());
    let mut t = Table::new((g, h));
    t.show(Win::Character);
    t
}
fn stone(t: &Table) -> Option<Item> {
    let who = t.g.campaign.people().into_iter();
    let mut own = who.filter_map(|p| t.g.campaign.exact(Holder::Person(p), MARK));
    own.next().expect("the mail").stones[0]
}

#[test]
fn a_jewel_goes_into_a_piece_and_comes_out_on_its_card() {
    let mut t = smith();
    let mail = t.cell(BAG, EXACT);
    t.lift(t.cell(BAG, kind(Rain)));
    t.hover(mail);
    let into = format!("Set into {}", Mail.name());
    assert_eq!(t.word(), Ok(into));
    t.release();
    assert_eq!(stone(&t), Some(Rain), "{:?} {}", t.said, t.g.note);
    assert_eq!((t.count(ME, Rain), t.saves()), (0, 1));
    // Full: the next one is refused with the reason and lies where it lay.
    t.lift(t.cell(BAG, kind(Quill)));
    t.hover(t.cell(BAG, EXACT));
    assert!(t.word().is_err());
    t.release();
    assert_eq!((t.count(ME, Quill), t.saves()), (1, 1));
    // The card shows it and gives it back.
    t.hover(t.cell(BAG, EXACT));
    t.key("T");
    assert!(t.ui.windows.open(Win::Examine));
    let shown = &t.g.items.card.as_ref().expect("a card").shown;
    assert_eq!(shown.sockets[0].gem, Some(Rain));
    assert!(shown.sockets[0].does.contains("dodge"), "{shown:?}");
    t.click(Id::Row(Rows::Sockets, 0));
    t.choose("Take out");
    assert_eq!((stone(&t), t.count(ME, Rain)), (None, 1), "{:?}", t.said);
    let shown = &t.g.items.card.as_ref().expect("a card").shown;
    assert_eq!(shown.sockets[0].gem, None);
    // Dragged onto the open socket, and chosen from its list.
    t.drag(t.cell(BAG, kind(Rain)), Id::Row(Rows::Sockets, 0));
    assert_eq!(stone(&t), Some(Rain));
    t.click(Id::Row(Rows::Sockets, 0));
    t.choose("Take out");
    t.click(Id::Row(Rows::Sockets, 0));
    t.choose(Rain.name());
    assert_eq!(stone(&t), Some(Rain), "{:?} {}", t.said, t.g.note);
}

#[test]
fn a_jewel_finds_its_piece_from_the_menu() {
    let mut t = smith();
    t.right(t.cell(BAG, kind(Rain)));
    let set = Does::Order(Order::Items(Verb::Set(MARK)));
    t.choose_by("Set into", |l| l.does == Some(set));
    assert_eq!(stone(&t), Some(Rain), "{:?} {}", t.said, t.g.note);
    // Another member gives one for a piece of somebody else.
    let mut t = smith();
    t.drag(t.cell(BAG, kind(Rain)), Id::Face(Wilhem));
    t.ui.windows.show(Win::Party, 0, t.now);
    t.wait(400);
    t.drag(t.cell(HIS, kind(Rain)), t.cell(BAG, EXACT));
    assert_eq!(stone(&t), Some(Rain), "{:?} {}", t.said, t.g.note);
}

#[test]
fn a_card_follows_its_thing_and_closes_without_it() {
    let mut t = smith();
    t.hover(t.cell(BAG, EXACT));
    t.key("T");
    t.drag(t.cell(BAG, EXACT), Id::Face(Wilhem));
    let card = t.g.items.card.as_ref().expect("still open");
    assert_eq!((card.grid, card.shown.owner), (HIS, Some(Wilhem)));
    let b = t.g.campaign.bag_of_mut(Wilhem).expect("he is here");
    b.pieces.0.retain(|p| p.mark != MARK);
    b.take(Mail);
    t.wait(100);
    assert!(!t.ui.windows.open(Win::Examine));
}

#[test]
fn nothing_is_set_in_a_fight() {
    let mut t = smith();
    t.g.rules.stepping = true;
    t.picture();
    t.lift(t.cell(BAG, kind(Rain)));
    t.hover(t.cell(BAG, EXACT));
    assert_eq!(t.word(), Err("Leave turns first.".into()));
    t.release();
    assert_eq!((stone(&t), t.saves()), (None, 0));
}

#[test]
fn a_card_names_every_property_and_what_it_does() {
    let mut t = smith();
    for q in 0..40 {
        let mark = 7100 + q;
        let own = Piece {
            mark,
            ..Piece::roll(Sword, inventory::District::Mines, mark)
        };
        let b = &mut t.g.campaign.bag;
        b.pieces.0.push(own);
        b.add(Sword, 1);
        t.picture();
        let shown = t.g.card_of(BAG, spot::Key::Exact(mark)).expect("a card");
        assert_eq!(shown.sockets.len(), usize::from(own.slots));
        assert!(!shown.big.is_empty() && !shown.does.is_empty());
        for p in &shown.traits {
            assert!((1..=5).contains(&p.rank), "{p:?}");
            assert!(!p.gain.is_empty() && !p.often.is_empty(), "{p:?}");
        }
        t.g.campaign.bag.pieces.0.retain(|p| p.mark != mark);
        t.g.campaign.bag.take(Sword);
    }
}
