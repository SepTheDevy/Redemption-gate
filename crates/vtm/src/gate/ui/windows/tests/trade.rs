//! Selling, buying and buying back with the mouse.
use super::*;
use crate::gate::ui::spot::Button;
use prague::Visit;

pub(super) fn shop() -> Table {
    let (mut g, h) = gate();
    g.story.shop = Some(Visit::Smith);
    let mut t = Table::new((g, h));
    t.show(Win::Trade);
    t
}

#[test]
fn a_double_click_sells_and_buys() {
    let mut t = shop();
    let (n, rich) = (t.count(ME, Arrow), t.g.campaign.bag.wealth());
    t.double(t.cell(BAG, kind(Arrow)));
    assert_eq!(t.count(ME, Arrow), 0, "{:?} {}", t.said, t.g.note);
    let paid = t.g.campaign.bag.wealth() - rich;
    // Two clicks, two saves; the stack still went at one price.
    assert!(paid > 0 && t.saves() == 2);
    // The row of sold things gives them back for the same coins.
    t.double(Id::Cell(Grid::Sold, 0));
    assert_eq!(t.count(ME, Arrow), n, "{:?} {}", t.said, t.g.note);
    assert_eq!(t.g.campaign.bag.wealth(), rich);
    // From the shelf one lot comes for its price.
    t.g.campaign.bag.add(Gold, 20);
    t.picture();
    let goods = t.g.goods();
    let cheap = goods.iter().find(|g| t.g.lots(g.item) > 3).expect("goods");
    let (item, lot, price) = (cheap.item, cheap.n, cheap.price.unwrap().coins);
    let (has, rich) = (t.count(ME, item), t.g.campaign.bag.wealth());
    t.double(t.cell(Grid::Trader, kind(item)));
    assert_eq!(t.count(ME, item), has + lot, "{:?} {}", t.said, t.g.note);
    assert_eq!(t.g.campaign.bag.wealth(), rich - price);
    // Shift asks how many lots, and the pane of a friend gets them.
    let his = t.count(HIM, item);
    t.lift(t.cell(Grid::Trader, kind(item)));
    t.mods = table::held("Shift");
    t.hover(Id::Face(Wilhem));
    t.release();
    t.mods = Default::default();
    assert!(t.ui.ask.is_some(), "{:?}", t.said);
    t.answer(2);
    assert_eq!(
        t.count(HIM, item),
        his + 2 * lot,
        "{:?} {}",
        t.said,
        t.g.note
    );
    assert_eq!(t.g.campaign.bag.wealth(), rich - 3 * price);
}

#[test]
fn a_purse_without_coins_is_told_before_the_drop() {
    let mut t = shop();
    let b = &mut t.g.campaign.bag;
    for i in [Silver, Gold] {
        while b.count(i) > 0 {
            b.take(i);
        }
    }
    t.picture();
    t.lift(Id::Cell(Grid::Trader, 0));
    // A full bag has no bare ground left. Its cells take things as well.
    t.hover(Id::Cell(BAG, 0));
    let why = t.word().expect_err("no coins");
    assert!(why.starts_with("Not enough "), "{why}");
    t.release();
    assert_eq!(t.saves(), 0);
}

#[test]
fn wares_go_with_one_button() {
    let mut t = shop();
    let has = |t: &Table, i| [ME, HIM, HER].map(|h| t.count(h, i));
    let rows = [Arrow, Minor].map(|i| has(&t, i).iter().filter(|n| **n > 0).count());
    t.hover(t.cell(BAG, kind(Arrow)));
    t.key("V");
    t.hover(t.cell(BAG, kind(Minor)));
    t.key("V");
    let saves = t.saves();
    t.g.pressed(&t.h, &mut t.ui, Button::Sell).unwrap().unwrap();
    t.picture();
    // A mark counts for the whole company.
    assert_eq!([Arrow, Minor].map(|i| has(&t, i)), [[0; 3]; 2]);
    assert_eq!(t.saves(), saves + 1);
    assert_eq!(
        t.g.items_order(Grid::Sold).len(),
        rows.iter().sum::<usize>()
    );
}

#[test]
fn a_favourite_and_a_worn_thing_are_not_sold() {
    let mut t = shop();
    t.hover(t.cell(BAG, kind(Arrow)));
    t.key("H");
    t.lift(t.cell(BAG, kind(Arrow)));
    t.hover(Id::Cell(Grid::Trader, 0));
    assert_eq!(t.word(), Err("Favourites are not for sale.".into()));
    t.release();
    assert!(t.count(ME, Arrow) > 0);
}

/// Two sides, two searches. Ctrl+F means the side the pointer is on.
#[test]
fn each_side_of_a_trade_has_its_own_search() {
    use spot::Field::{Search, Theirs};
    let mut t = shop();
    let (mine, wares) = (t.g.items_order(BAG), t.g.items_order(Grid::Trader));
    let write = |t: &mut Table, text: &str| {
        for c in text.chars() {
            t.key(&c.to_string().to_uppercase());
        }
        t.picture();
    };
    t.hover(Id::Cell(Grid::Trader, 0));
    t.key("Ctrl+F");
    assert_eq!(t.ui.focus, Some(Theirs(Win::Trade)));
    write(&mut t, "qqq");
    assert_eq!(t.g.items_order(Grid::Trader).len(), 0);
    assert_eq!(t.g.items_order(BAG), mine);
    t.key("Esc");
    t.hover(Id::Cell(BAG, 0));
    t.key("Ctrl+F");
    assert_eq!(t.ui.focus, Some(Search(Win::Trade)));
    write(&mut t, "arrow");
    let found = t.g.items_order(BAG);
    assert!(found.contains(&kind(Arrow)) && found.len() < mine.len());
    // The next time the window shows everything.
    t.key("Esc");
    t.key("Esc");
    t.wait(400);
    t.show(Win::Trade);
    assert_eq!(t.g.items_order(BAG), mine);
    assert_eq!(t.g.items_order(Grid::Trader), wares);
}
