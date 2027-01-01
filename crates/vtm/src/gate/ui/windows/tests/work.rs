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
fn death_knell_halberd_keeps_its_roll_and_accounts_for_the_shared_limit() {
    use inventory::{
        District,
        affix::{Curse, Line},
        forge::Quality,
    };
    use vtm_game::rpg::dark_ages::Edge::*;
    let mut t = smith();
    let line = |stat, rank| Some(Line { stat, rank });
    let piece = Piece {
        mark: 82245,
        quality: Quality::Epic,
        stats: [
            line(Blade, 5),
            line(Limb, 2),
            line(Quarry, 2),
            line(Hunter, 5),
            line(Opening, 5),
        ],
        curse: Some(Curse::Toll),
        slots: 3,
        stones: [Some(Chalice), Some(Quill), Some(Fencer), None],
        ..Piece::roll(Halberd, District::Prague, 82245)
    };
    let b = &mut t.g.campaign.bag;
    b.add(Halberd, 1);
    b.pieces.0.push(piece);
    assert!(t.g.campaign.valid());
    t.picture();
    let key = spot::Key::Exact(piece.mark);
    let shown = t.g.card_of(BAG, key).unwrap();
    assert!(!shown.removing && !shown.changes.is_empty());
    assert_eq!(shown.origin.as_deref(), Some("Prague · 3 sockets"));
    let roll = shown.roll.as_deref().unwrap();
    assert!(
        roll.contains("to hit") && roll.contains("damage") && roll.contains("before soak"),
        "{roll}"
    );
    assert_eq!(shown.traits[1].often, "2 of 5 rounds");
    assert_eq!(shown.traits[4].name, "Round 1 attacks");
    assert_eq!(shown.traits[4].often, "Whenever it applies");
    use vtm_game::rpg::dark_ages::Contribution::*;
    assert_eq!(
        shown
            .traits
            .iter()
            .map(|t| t.contribution)
            .collect::<Vec<_>>(),
        [
            Some(Counts),
            Some(Condition),
            Some(Condition),
            Some(Condition),
            Some(AtLimit)
        ]
    );
    let curse = &shown.curse.unwrap().1;
    assert!(
        curse.contains("Armed melee +1 die") && curse.contains("Initiative -2"),
        "{curse}"
    );
    let note = shown.attack.unwrap();
    assert!(
        note.contains("+2 to hit") && note.contains("over the limit"),
        "{note}"
    );
    assert_eq!(shown.sockets.len(), 3);
    let quick = format!("{:?}", t.g.thing_tip(BAG, key, false).unwrap().rows);
    let details = format!("{:?}", t.g.thing_tip(BAG, key, true).unwrap().rows);
    assert!(
        quick.contains("Examine powers and gem sets") && quick.contains("+2 to hit"),
        "{quick}"
    );
    assert!(!quick.contains("With 3:") && details.contains("With 5:"));
    assert!(shown.sets.iter().any(|s| s.contains("With 5:")));
    for socket in &shown.sockets {
        assert!(
            quick.contains(&socket.name) && quick.contains(&socket.trigger.as_ref().unwrap().0)
        );
    }
    assert!(
        shown
            .sockets
            .iter()
            .all(|s| s.trigger.is_some() && !s.does.is_empty())
    );
    assert_eq!(t.g.campaign.bag.by_mark(piece.mark), Some(piece));
    assert!(t.g.campaign.bag.put_on(Halberd, piece.mark));
    t.picture();
    let on = t.g.card_of(BAG, key).unwrap();
    assert!(on.removing && !on.changes.is_empty());
    assert_eq!(on.attack.as_deref(), Some(note.as_str()));
    assert_eq!(t.g.campaign.bag.get(Slot::Main), Some(Halberd));
    // Same weapon against a wounded vampire. The vampire bonus now
    // qualifies, but the shared +2 limit still applies.
    let target = t.g.units.len();
    let mut foe = Unit::new(73, 73, Kind::Ahzra, [85., 8., 0.], 0);
    foe.engaged = true;
    foe.f.vampire = true;
    foe.f.wounds = 1;
    t.g.units.push(foe);
    t.g.round = 2;
    t.g.phase = Phase::Player;
    t.g.target = Some(target);
    t.g.hud.views.visible = vec![true; t.g.units.len()];
    let against = t.g.card_of(BAG, key).unwrap();
    let example = against.attack.unwrap();
    assert!(
        example.contains(t.g.units[target].name()) && example.contains("Round 2"),
        "{example}"
    );
    assert_eq!(against.traits[3].contribution, Some(AtLimit));
    assert_eq!(against.traits[4].contribution, Some(Condition));
    assert_ne!(against.traits[2].contribution, Some(Condition));
    t.g.hud.views.visible[target] = false;
    let hidden = t.g.card_of(BAG, key).unwrap();
    assert!(hidden.attack.unwrap().contains("an unhurt mortal"));
    assert_eq!(hidden.traits[3].contribution, Some(Condition));
    let read: Piece = serde_json::from_slice(&serde_json::to_vec(&piece).unwrap()).unwrap();
    assert_eq!(read, piece);
    assert!(!read.lines().join(" ").contains("first stat"));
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
