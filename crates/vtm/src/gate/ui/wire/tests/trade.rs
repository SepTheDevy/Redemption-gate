//! The trader's window with the real hand.
use super::album::{Shot, album, fits};
use super::*;
use crate::gate::{
    acoustics::Line,
    inventory::Item,
    party::Person,
    prague::{self, Visit},
    transfer::{Key as Thing, Pick},
    ui::spot,
};

const SHOP: Win = Win::Trade;
const FACE: u16 = 6200;
const SIDE: u16 = 6210;
const NEXT: u16 = 6209;
const SELL: Id = Id::Button(Button::Sell);
const BACK: Id = Id::Cell(Grid::Sold, 0);

/// Nothing in the packs but coins, arrows and draughts.
fn pack(g: &mut Gate) {
    for i in Item::ALL.iter().copied() {
        // Worn things cannot be taken and stay.
        for _ in 0..g.campaign.bag.count(i) {
            g.campaign.bag.take(i);
        }
    }
    g.campaign.bag.add(Item::Silver, 400);
    g.campaign.bag.add(Item::Arrow, 30);
    g.campaign.bag.add(Item::Minor, 4);
}

fn trading(v: Visit, percent: u32, change: impl FnOnce(&mut Gate)) -> Table {
    trading_on(v, (SCREEN, percent), change)
}
fn trading_on(v: Visit, shape: album::Shape, change: impl FnOnce(&mut Gate)) -> Table {
    let mut t = Table::shaped("world", Fill::Plain, shape, |g| g.ui.wire.probe = None);
    pack(&mut t.g);
    change(&mut t.g);
    t.g.story.shop = Some(v);
    t.wait(400);
    t
}
fn shop() -> Table {
    trading(Visit::Smith, 100, |_| {})
}
/// Leaves so many lots of a kind on the shelf.
fn thin(g: &mut Gate, v: Visit, item: Item, lots: u8) {
    while g.left(&g.campaign, v, item) > lots {
        let mut next = g.campaign.clone();
        g.take_lot(&mut next, v, item);
        g.campaign = next;
    }
}

impl Table {
    fn mine(&self) -> Grid {
        Grid::Bag(self.g.campaign.party.lead)
    }
    fn coins(&self) -> u32 {
        self.g.campaign.bag.wealth()
    }
    fn has(&self, i: Item) -> u16 {
        self.g.campaign.bag.count(i)
    }
    fn cell(&self, grid: Grid, item: Item) -> Id {
        let order = self.g.items_order(grid);
        let n = order.iter().position(|k| *k == spot::Key::Kind(item));
        let n = n.unwrap_or_else(|| panic!("{} is not in {grid:?}", item.name()));
        Id::Cell(grid, n as u16)
    }
    fn held(&mut self, dik: Dik, down: bool) {
        self.input.inject(Injection::Key { dik, down }, self.now);
        self.frame();
    }
    fn click_with(&mut self, dik: Dik, id: Id) {
        self.over(id);
        self.held(dik, true);
        self.click(id);
        self.held(dik, false);
    }
    pub(super) fn double(&mut self, id: Id) {
        self.over(id);
        self.push(LEFT);
        self.push(LEFT);
        self.wait(DOUBLE as u32 + FRAME);
    }
    fn mark(&mut self, id: Id, dik: Dik, letter: &str) {
        self.over(id);
        self.frame();
        self.letter(dik, letter);
        self.frame();
    }
    /// Clicks the row of the open menu with this text.
    fn choose(&mut self, text: &str) {
        let menu = self.g.ui.menu.as_ref().expect("a menu");
        let rows: Vec<String> = menu.rows.iter().map(|r| r.text.to_string()).collect();
        let row = rows.iter().position(|r| r == text);
        let row = row.unwrap_or_else(|| panic!("no {text} in {rows:?}"));
        self.click(Id::Menu(0, row as u8));
    }
    /// The words of the tooltip about a spot.
    fn read(&mut self, id: Id) -> String {
        self.to([2., 2.]);
        self.frame();
        self.rest(id);
        let tip = self.g.with_ui(|ui, game| ui.tip(ui.wire.now, game));
        format!("{:?}", tip.map(|t| (t.0.place, t.0.rows)))
    }
    fn good(&self, item: Item) -> (u16, u32) {
        let goods = self.g.goods();
        let cell = goods.iter().find(|c| c.item == item).expect("for sale");
        (cell.n, cell.price.expect("a price").coins)
    }
    /// What the shop pays for so many of a kind the leader carries.
    fn worth(&self, item: Item, n: u16) -> u32 {
        let lead = self.g.campaign.party.lead;
        self.g.trade_worth(lead, Pick::Kind(item, n)).0
    }
}

#[test]
fn the_shop_opens_the_window_and_each_way_out_leaves_it_once() {
    for way in 0..2 {
        let mut t = shop();
        assert!(t.g.ui.windows.open(SHOP));
        let saves = t.g.shelf.saves;
        match way {
            0 => t.click(Id::Close(SHOP)),
            _ => t.key(Dik::ESCAPE),
        }
        t.wait(600);
        assert!(t.g.story.shop.is_none(), "way {way}");
        assert!(!t.g.ui.windows.open(SHOP));
        assert_eq!(t.g.shelf.saves, saves + 1, "way {way}");
    }
    // Where the story takes the shop away the window goes with it.
    let mut t = shop();
    let saves = t.g.shelf.saves;
    t.g.story.shop = None;
    t.wait(600);
    assert!(!t.g.ui.windows.open(SHOP));
    assert_eq!(t.g.shelf.saves, saves);
}

#[test]
fn escape_closes_the_menu_and_the_question_before_the_shop() {
    let mut t = shop();
    let arrows = t.cell(t.mine(), Item::Arrow);
    t.menu(arrows);
    t.key(Dik::ESCAPE);
    assert!(t.g.ui.menu.is_none() && t.g.story.shop.is_some());
    t.menu(arrows);
    t.choose("Sell several");
    assert!(t.g.ui.ask.is_some());
    t.key(Dik::ESCAPE);
    t.wait(100);
    assert!(t.g.ui.ask.is_none() && t.g.story.shop.is_some());
    assert!(t.g.ui.windows.open(SHOP));
}

#[test]
fn another_window_over_the_shop_does_not_leave_it() {
    let mut t = shop();
    let now = t.g.ui.wire.now;
    t.g.ui.windows.show(Win::Character, 0, now);
    t.wait(600);
    assert!(t.g.story.shop.is_some());
    let now = t.g.ui.wire.now;
    t.g.ui.windows.close(Win::Character, now);
    t.wait(600);
    assert!(t.g.story.shop.is_some() && t.g.ui.windows.open(SHOP));
}

#[test]
fn a_click_sells_one_and_shift_the_stack() {
    let mut t = shop();
    let (rich, mine) = (t.coins(), t.mine());
    let arrows = t.cell(mine, Item::Arrow);
    let shown = t.read(arrows);
    t.click(arrows);
    // One click sells the least number that brings a coin, and says so.
    let sold = 30 - t.has(Item::Arrow);
    let paid = t.coins() - rich;
    assert!((1..30).contains(&sold) && paid >= 1, "{}", t.g.note);
    let line = format!("Sell {sold} for {paid} silver");
    assert!(shown.contains(&line), "{line} in {shown}");
    let (left, rich) = (t.has(Item::Arrow), t.coins());
    let all = t.worth(Item::Arrow, left);
    t.click_with(Dik::LSHIFT, arrows);
    assert_eq!(t.has(Item::Arrow), 0, "{}", t.g.note);
    assert_eq!(t.coins(), rich + all);
}

#[test]
fn a_double_click_sells_the_stack_at_one_price() {
    let mut t = shop();
    let (rich, mine) = (t.coins(), t.mine());
    let all = t.worth(Item::Arrow, 30);
    t.double(t.cell(mine, Item::Arrow));
    assert_eq!(t.has(Item::Arrow), 0, "{}", t.g.note);
    assert_eq!(t.coins(), rich + all);
    // One row, and it comes back for the same coins.
    assert_eq!(t.g.items_order(Grid::Sold).len(), 1);
    t.click(BACK);
    assert_eq!((t.has(Item::Arrow), t.coins()), (30, rich));
}

#[test]
fn a_click_buys_one_lot_at_the_price_on_the_thing() {
    let mut t = shop();
    let item = t.g.goods()[0].item;
    let (lot, price) = t.good(item);
    let ware = t.cell(Grid::Trader, item);
    let shown = t.read(ware);
    let (has, rich) = (t.has(item), t.coins());
    t.click(ware);
    assert_eq!(t.has(item), has + lot, "{}", t.g.note);
    assert_eq!(t.coins(), rich - price);
    let line = match lot {
        1 => format!("Buy for {price} silver"),
        n => format!("Buy {n} for {price} silver"),
    };
    assert!(shown.contains(&line), "{line} in {shown}");
    // A double click on the shelf stays one lot.
    let (has, rich) = (t.has(item), t.coins());
    t.double(t.cell(Grid::Trader, item));
    assert_eq!(t.has(item), has + lot);
    assert_eq!(t.coins(), rich - price);
}

#[test]
fn shift_asks_how_many_lots_and_offers_what_can_be_paid() {
    // The price of a lot of arrows is read in a first visit.
    let (lot, price) = shop().good(Item::Arrow);
    let mut t = trading(Visit::Smith, 100, |g| {
        let b = &mut g.campaign.bag;
        for i in [Item::Silver, Item::Gold] {
            for _ in 0..b.count(i) {
                b.take(i);
            }
        }
        b.add(Item::Silver, (3 * price + 1) as u16);
    });
    let ware = t.cell(Grid::Trader, Item::Arrow);
    let shown = t.read(ware);
    assert!(shown.contains("Choose how many to buy"), "{shown}");
    let (has, saves) = (t.has(Item::Arrow), t.g.shelf.saves);
    // Nothing is paid before the number is known.
    t.click_with(Dik::LSHIFT, ware);
    assert_eq!((t.has(Item::Arrow), t.g.shelf.saves), (has, saves));
    let ask = t.g.ui.ask.as_ref().expect("a question");
    let each = [1, 2, 3].map(|n| format!("Buy {} for {} silver", n * lot, n * price as u16));
    assert_eq!(ask.worth, each);
    t.letter(Dik::KEY3, "3");
    t.key(Dik::RETURN);
    t.wait(100);
    assert_eq!(t.has(Item::Arrow), has + 3 * lot, "{}", t.g.note);
    assert_eq!(t.coins(), 1);
    // With nothing left the thing says why, and a click takes nothing.
    let saves = t.g.shelf.saves;
    t.g.sound.voices = Default::default();
    t.click(ware);
    assert_eq!(t.g.note, "Not enough silver.");
    assert_eq!(t.g.sound.voices.waits(), Some(Line::Broke));
    assert_eq!((t.coins(), t.g.shelf.saves), (1, saves));
}

#[test]
fn shift_offers_no_more_than_the_shelf_holds() {
    let v = Visit::Smith;
    let mut t = trading(v, 100, |g| thin(g, v, Item::Arrow, 3));
    let (lot, price) = t.good(Item::Arrow);
    let ware = t.cell(Grid::Trader, Item::Arrow);
    let shown = t.read(ware);
    let line = format!("For sale, {} left", 3 * lot);
    assert!(shown.contains(&line), "{line} in {shown}");
    t.click_with(Dik::LSHIFT, ware);
    let ask = t.g.ui.ask.as_ref().expect("a question");
    let each = [1, 2, 3].map(|n| format!("Buy {} for {} silver", n * lot, n * price as u16));
    assert_eq!(ask.worth, each);
}

#[test]
fn a_sold_out_ware_keeps_its_place_and_says_when_there_is_more() {
    const WHY: &str = "Sold out. New goods arrive when you finish a quest.";
    let v = Visit::Smith;
    let mut t = trading(v, 100, |g| thin(g, v, Item::Arrow, 1));
    let ware = t.cell(Grid::Trader, Item::Arrow);
    let (lot, price) = t.good(Item::Arrow);
    let (has, rich) = (t.has(Item::Arrow), t.coins());
    t.click(ware);
    let now = |t: &Table| (t.has(Item::Arrow), t.coins(), t.g.shelf.saves);
    let after = now(&t);
    assert_eq!((after.0, after.1), (has + lot, rich - price));
    t.wait(600);
    // Nothing is taken for it any more, whatever the hand does.
    assert_eq!(t.cell(Grid::Trader, Item::Arrow), ware);
    let shown = t.read(ware);
    for words in ["For sale, none left", WHY] {
        assert!(shown.contains(words), "{words} in {shown}");
    }
    assert!(!shown.contains("Not enough"), "{shown}");
    t.click(ware);
    assert_eq!(t.g.note, WHY);
    t.wait(600);
    t.double(ware);
    t.click_with(Dik::LSHIFT, ware);
    assert!(t.g.ui.ask.is_none());
    let bag = t.middle(t.cell(t.mine(), Item::Minor));
    t.carry(ware, bag);
    t.release();
    t.wait(600);
    assert_eq!(now(&t), after, "{}", t.g.note);
    t.menu(ware);
    let rows = &t.g.ui.menu.as_ref().expect("a menu").rows;
    let off = |text: &str| {
        let row = rows.iter().find(|r| r.text == text);
        row.expect(text).off.clone()
    };
    for text in ["Buy", "Buy several"] {
        assert!(off(text).is_some_and(|w| w.contains("Sold out")), "{text}");
    }
    t.key(Dik::ESCAPE);
    // My own things can be laid on its place and are sold.
    let (minor, brings) = (t.cell(t.mine(), Item::Minor), t.worth(Item::Minor, 4));
    let rich = t.coins();
    let there = t.middle(ware);
    t.carry(minor, there);
    t.release();
    t.wait(100);
    assert_eq!(
        (t.has(Item::Minor), t.coins()),
        (0, rich + brings),
        "{}",
        t.g.note
    );
    // The next quest brings new ones.
    let quests = |t: &Table| crate::gate::story::goals::finished(&t.g.campaign);
    let before = quests(&t);
    let s = &mut t.g.campaign.journey.story;
    let first = !(s.joined && s.coffin && s.fed);
    (s.joined, s.coffin, s.fed) = (first, first, first);
    assert_ne!(quests(&t), before);
    t.wait(100);
    let has = t.has(Item::Arrow);
    t.click(ware);
    assert_eq!(t.has(Item::Arrow), has + lot, "{}", t.g.note);
}

/// Two wares are marked and one of them is sold out: the other is bought.
#[test]
fn a_batch_leaves_out_what_is_sold_out() {
    let v = Visit::Smith;
    let mut t = trading(v, 100, |g| thin(g, v, Item::Shield, 0));
    let gone = t.cell(Grid::Trader, Item::Shield);
    let there = t.cell(Grid::Trader, Item::Arrow);
    let (lot, price) = t.good(Item::Arrow);
    let had = (t.has(Item::Shield), t.has(Item::Arrow), t.coins());
    t.click_with(Dik::LCONTROL, gone);
    t.click_with(Dik::LCONTROL, there);
    let bag = t.middle(t.cell(t.mine(), Item::Minor));
    t.carry(there, bag);
    t.release();
    t.wait(100);
    let now = (t.has(Item::Shield), t.has(Item::Arrow), t.coins());
    assert_eq!(now, (had.0, had.1 + lot, had.2 - price), "{}", t.g.note);
}

#[test]
fn favourites_worn_things_and_relics_stay() {
    let relic = Item::ALL.iter().copied().find(|i| i.relic()).unwrap();
    let mut t = trading(Visit::Smith, 100, |g| g.campaign.bag.add(relic, 1));
    let mine = t.mine();
    let arrows = t.cell(mine, Item::Arrow);
    t.mark(arrows, Dik::H, "h");
    let rich = t.coins();
    let worn = t.g.items_order(mine).into_iter().find_map(|k| {
        let spot::Key::Kind(i) = k else { return None };
        let lead = t.g.campaign.party.lead;
        let why = t.g.trade_worth(lead, Pick::Kind(i, 1)).1;
        (why == Some("Equipped items are not for sale.")).then_some(i)
    });
    let mut kept = vec![(Item::Arrow, "Favourites are not for sale.")];
    kept.push((relic, "Named relics are not for sale."));
    kept.extend(worn.map(|i| (i, "Equipped items are not for sale.")));
    for (item, why) in kept {
        let id = t.cell(mine, item);
        let shown = t.read(id);
        assert!(shown.contains(why), "{why} in {shown}");
        let has = t.has(item);
        t.click(id);
        t.click_with(Dik::LSHIFT, id);
        t.double(id);
        assert_eq!((t.has(item), t.coins()), (has, rich), "{why}");
    }
}

#[test]
fn dragging_a_mark_sells_the_batch_in_one_step() {
    let mut t = shop();
    let mine = t.mine();
    let (arrows, draughts) = (t.cell(mine, Item::Arrow), t.cell(mine, Item::Minor));
    let all = t.worth(Item::Arrow, 30) + t.worth(Item::Minor, 4);
    t.click_with(Dik::LCONTROL, arrows);
    t.click_with(Dik::LCONTROL, draughts);
    assert_eq!((t.has(Item::Arrow), t.has(Item::Minor)), (30, 4));
    let (rich, saves) = (t.coins(), t.g.shelf.saves);
    let shelf = t.middle(Id::Cell(Grid::Trader, 0));
    t.carry(arrows, shelf);
    t.release();
    t.wait(100);
    assert_eq!(
        (t.has(Item::Arrow), t.has(Item::Minor)),
        (0, 0),
        "{}",
        t.g.note
    );
    assert_eq!((t.coins(), t.g.shelf.saves), (rich + all, saves + 1));
}

#[test]
fn the_menu_asks_for_a_number_and_says_what_it_brings() {
    let mut t = shop();
    let arrows = t.cell(t.mine(), Item::Arrow);
    let (rich, seven) = (t.coins(), t.worth(Item::Arrow, 7));
    t.menu(arrows);
    t.choose("Sell several");
    t.letter(Dik::KEY7, "7");
    let line = format!("Sell 7 for {seven} silver");
    let ask = t.g.ui.ask.as_ref().expect("a question");
    assert!(ask.worth.contains(&line), "{:?}", ask.worth);
    t.key(Dik::RETURN);
    t.wait(100);
    assert_eq!(t.has(Item::Arrow), 23, "{}", t.g.note);
    assert_eq!(t.coins(), rich + seven);
}

#[test]
fn ten_marked_things_go_with_one_click_after_opening() {
    let junk: Vec<Item> = Item::ALL
        .iter()
        .copied()
        .filter(|i| i.trade().is_some())
        .take(10)
        .collect();
    assert_eq!(junk.len(), 10);
    let mut t = trading(Visit::Smith, 100, |g| {
        for &i in &junk {
            g.campaign.bag.add(i, 1);
            g.campaign.tags.set_ware(Thing::Kind(i), true);
        }
    });
    let brings: u32 = junk.iter().map(|&i| t.worth(i, 1)).sum();
    let (rich, saves) = (t.coins(), t.g.shelf.saves);
    let shown = t.read(SELL);
    let line = format!("Sells 10 items for {brings} silver.");
    assert!(shown.contains(&line), "{line} in {shown}");
    t.click(SELL);
    assert!(junk.iter().all(|&i| t.has(i) == 0), "{}", t.g.note);
    assert_eq!((t.coins(), t.g.shelf.saves), (rich + brings, saves + 1));
    assert_eq!((t.has(Item::Arrow), t.has(Item::Minor)), (30, 4));
    // The button is grey with its reason when nothing is left to sell.
    let off = t.read(SELL);
    assert!(off.contains("Nothing is marked as ware."), "{off}");
    t.click(SELL);
    assert_eq!(t.coins(), rich + brings, "{off}");
    // Leaving saves everything.
    let saves = t.g.shelf.saves;
    t.click(Id::Close(SHOP));
    t.wait(600);
    assert!(t.g.story.shop.is_none());
    assert_eq!(t.g.shelf.saves, saves + 1);
}

#[test]
fn one_key_takes_the_last_sale_back() {
    let mut t = shop();
    let goods = |t: &Table| (t.has(Item::Arrow), t.has(Item::Minor), t.coins());
    let had = goods(&t);
    // One arrow lot by mistake.
    let arrows = t.cell(t.mine(), Item::Arrow);
    t.click(arrows);
    assert_ne!(goods(&t), had);
    t.wait(600);
    t.chord(Dik::LCONTROL, Dik::Z);
    assert_eq!(goods(&t), had, "{}", t.g.note);
    // All wares at once, and only one of the two sales before.
    let minor = t.cell(t.mine(), Item::Minor);
    t.click(minor);
    let kept = goods(&t);
    t.wait(600);
    for i in [Item::Arrow, Item::Minor] {
        t.g.campaign.tags.set_ware(Thing::Kind(i), true);
    }
    t.click(SELL);
    assert_eq!((t.has(Item::Arrow), t.has(Item::Minor)), (0, 0));
    let saves = t.g.shelf.saves;
    t.chord(Dik::LCONTROL, Dik::Z);
    assert_eq!(goods(&t), kept, "{}", t.g.note);
    assert_eq!(t.g.shelf.saves, saves + 1);
    t.chord(Dik::LCONTROL, Dik::Z);
    assert_eq!(goods(&t), kept, "only the last one");
}
/// One click buys, so a click on the wrong ware has to be free.
#[test]
fn one_key_takes_the_last_purchase_back() {
    let mut t = trading(Visit::Smith, 100, |g| {
        g.campaign.bag.add(Item::Silver, 4000);
    });
    let rare = t.g.unique(Visit::Smith).expect("a piece of its own");
    // Something with a rolled copy, the one rare piece and a plain lot.
    let rolled =
        t.g.goods()
            .into_iter()
            .find(|c| c.piece.is_some() && c.item != rare);
    let rolled = rolled.expect("a rolled copy").item;
    for item in [rolled, rare, Item::Arrow] {
        // All but the notes on what the player has seen.
        let state = |t: &Table| {
            let mut c = t.g.campaign.clone();
            c.tags = Default::default();
            serde_json::to_string(&c).unwrap()
        };
        let (had, saves) = (state(&t), t.g.shelf.saves);
        let offered = t.g.campaign.shop_piece(item);
        let ware = t.cell(Grid::Trader, item);
        t.click(ware);
        assert_ne!(state(&t), had, "{}", item.name());
        t.wait(600);
        t.chord(Dik::LCONTROL, Dik::Z);
        assert_eq!(state(&t), had, "{}: {}", item.name(), t.g.note);
        assert_eq!(t.g.shelf.saves, saves + 2);
        assert!(t.g.in_stock(Visit::Smith, item));
        assert!(t.g.campaign.shop_piece(item) == offered, "rolled anew");
        t.wait(600);
    }
    // A thing in use is no longer a mistake, and a shop that was left has
    // closed its book.
    let ware = t.cell(Grid::Trader, Item::Arrow);
    t.click(ware);
    let has = t.has(Item::Arrow);
    t.g.campaign.bag.take(Item::Arrow);
    assert!(!t.g.can_undo());
    t.g.campaign.bag.add(Item::Arrow, 1);
    assert!(t.g.can_undo());
    t.g.trade(&t.h, Visit::Smith, crate::gate::Action::Close);
    assert!(!t.g.can_undo());
    assert_eq!(t.has(Item::Arrow), has);
}
#[test]
fn a_mark_made_in_the_window_counts_at_once() {
    let mut t = shop();
    let arrows = t.cell(t.mine(), Item::Arrow);
    t.mark(arrows, Dik::V, "v");
    let all = t.worth(Item::Arrow, 30);
    let ware = Id::Button(Button::Other(6220));
    let shown = t.read(ware);
    assert!(shown.contains(&format!("Sell for {all} silver")), "{shown}");
    let rich = t.coins();
    t.click(ware);
    assert_eq!(
        (t.has(Item::Arrow), t.coins()),
        (0, rich + all),
        "{}",
        t.g.note
    );
}

#[test]
fn a_face_says_who_buys() {
    let mut t = shop();
    let other = t.g.campaign.people()[1];
    let count = |t: &Table| t.g.campaign.bag_of(other).unwrap().count(Item::Arrow);
    t.click(Id::Button(Button::Other(FACE + 1)));
    let (had, mine) = (count(&t), t.has(Item::Arrow));
    let (lot, price) = t.good(Item::Arrow);
    let rich = t.coins();
    t.click(t.cell(Grid::Trader, Item::Arrow));
    assert_eq!(count(&t), had + lot, "{}", t.g.note);
    assert_eq!((t.has(Item::Arrow), t.coins()), (mine, rich - price));
    assert_ne!(other, Person::Christof);
    // Everybody buys from the same shelf.
    assert_eq!(t.g.left(&t.g.campaign, Visit::Smith, Item::Arrow), 11);
}

#[test]
fn a_market_has_a_page_for_ammunition() {
    let mut t = trading(Visit::Event(65), 100, |_| {});
    let shown = |t: &Table| t.g.trade_goods().iter().map(|c| c.item).collect::<Vec<_>>();
    assert!(shown(&t).contains(&Item::Pistol) && !shown(&t).contains(&Item::Nine));
    t.click(Id::Button(Button::Other(SIDE + 2)));
    t.wait(100);
    assert!(t.g.story.market_ammo);
    assert!(shown(&t).contains(&Item::Nine), "{:?}", shown(&t));
    t.click(t.cell(Grid::Trader, Item::Nine));
    assert!(t.has(Item::Nine) > 0, "{}", t.g.note);
    t.click(Id::Button(Button::Other(SIDE + 1)));
    t.wait(100);
    assert!(!t.g.story.market_ammo);
}

/// Where only one side fits, switches reach all three lists.
#[test]
fn a_small_screen_shows_one_side_at_a_time() {
    let mut t = trading_on(Visit::Smith, ((1280, 960), 200), |_| {});
    let arrows = t.cell(t.mine(), Item::Arrow);
    let tab = |k: u16| Id::Button(Button::Other(SIDE + k));
    t.click(arrows);
    assert_eq!(t.g.items_order(Grid::Sold).len(), 1, "{}", t.g.note);
    t.click(tab(1));
    let ware = t.cell(Grid::Trader, Item::Arrow);
    let has = t.has(Item::Arrow);
    t.click(ware);
    assert!(t.has(Item::Arrow) > has, "{}", t.g.note);
    t.click(tab(3));
    t.click(BACK);
    assert!(t.g.items_order(Grid::Sold).is_empty(), "{}", t.g.note);
    t.click(tab(0));
    assert!(t.g.ui.spots.iter().any(|s| s.id == arrows));
}

/// Every good of every trader in every town that changes prices: the price on
/// the shelf is paid, selling it back never earns, buying back undoes.
#[test]
fn no_way_round_in_a_circle_earns_money() {
    // The traders where the story has them. None is the room of the stage.
    let traders = [
        (None, Visit::Smith),
        (None, Visit::Unorna),
        (Some(47), Visit::Unorna),
        (Some(56), Visit::Smith),
        (Some(78), Visit::Event(53)),
        (Some(79), Visit::Event(65)),
        (Some(90), Visit::Event(53)),
        (Some(91), Visit::Event(45)),
        (Some(109), Visit::Event(55)),
        (Some(111), Visit::Event(33)),
    ];
    let mut t = Table::new("world");
    pack(&mut t.g);
    t.g.campaign.bag.add(Item::Gold, 2000);
    let start = t.g.campaign.clone();
    let lead = start.party.lead;
    let (mut goods, mut kinds) = (0, 0);
    for (room, visit) in traders {
        t.g.campaign = start.clone();
        if let Some(place) = room {
            t.g.campaign.journey.room = prague::Room::Place(place);
        }
        t.g.story.shop = Some(visit);
        let here = t.g.campaign.clone();
        for ware in t.g.goods() {
            t.g.campaign = here.clone();
            let (price, before) = (ware.price.unwrap().coins, t.coins());
            let marks: Vec<u64> = here.bag.pieces.0.iter().map(|p| p.mark).collect();
            let at = format!("{} at {visit:?} {room:?}", ware.item.name());
            t.g.buy(&t.h, &[(ware.item, 1)], lead)
                .unwrap_or_else(|why| panic!("{at}: {why}"));
            assert_eq!(before - t.coins(), price, "{at}");
            goods += 1;
            let new = t.g.campaign.bag.pieces.0.iter();
            let new = new.map(|p| p.mark).find(|m| !marks.contains(m));
            let pick = new.map_or(Pick::Kind(ware.item, ware.n), Pick::Exact);
            let (worth, _) = t.g.trade_worth(lead, pick);
            assert!(worth <= price, "{at}: bought {price}, sold {worth}");
            if worth == 0 {
                continue;
            }
            let rich = t.coins();
            t.g.sell(&t.h, &[(lead, pick)]).unwrap();
            assert_eq!(t.coins(), rich + worth, "{at}: {}", t.g.note);
            t.g.buy_back(&t.h, 0).unwrap();
            assert_eq!(t.coins(), rich, "{at}");
        }
    }
    // Every kind out of the pack, the price shown being the price paid.
    t.g.story.shop = Some(Visit::Smith);
    for &item in Item::ALL {
        t.g.campaign = start.clone();
        if t.has(item) == 0 {
            t.g.campaign
                .bag
                .add(item, if item.slot().is_some() { 1 } else { 40 });
        }
        let pick = Pick::Kind(item, t.has(item));
        let (worth, _) = t.g.trade_worth(lead, pick);
        if worth == 0 {
            continue;
        }
        let (rich, has) = (t.coins(), t.has(item));
        let sale = t.g.sell(&t.h, &[(lead, pick)]).unwrap();
        assert_eq!(u32::from(sale.coins), worth, "{}", item.name());
        assert_eq!(t.coins(), rich + worth, "{}", item.name());
        t.g.buy_back(&t.h, 0).unwrap();
        assert_eq!((t.coins(), t.has(item)), (rich, has), "{}", item.name());
        kinds += 1;
    }
    println!("{goods} goods bought and sold back, {kinds} kinds sold and bought back");
    assert!(goods > 30 && kinds > 50);
}

/// Thirty arrows are one item on the button, as in the heading of the bag.
#[test]
fn the_button_counts_wares_as_the_bags_count_them() {
    let mut t = trading(Visit::Smith, 100, |g| {
        for i in [Item::Arrow, Item::Minor] {
            g.campaign.tags.set_ware(Thing::Kind(i), true);
        }
        // Marked and equipped: not for sale, so nobody counts it.
        let bag = &g.campaign.bag;
        let worn = bag.order.iter().copied().find(|&i| bag.in_use(i));
        let worn = worn.expect("something equipped");
        g.campaign.tags.set_ware(Thing::Kind(worn), true);
    });
    let sold = t.g.campaign.wares();
    let stacks = sold.len();
    assert!(stacks >= 2);
    let said = t.read(SELL);
    assert!(said.contains(&format!("{stacks} items")), "{said}");
    // The bag says so in its heading, in words: a bare coin reads as money.
    let lead = t.g.campaign.party.lead;
    let mine = sold.iter().filter(|w| w.0 == lead).count();
    let written = crate::gate::ui::look::words::listen(|| t.frame());
    let word = format!("{mine} ware");
    assert!(written.iter().any(|s| s.whole.starts_with(&word)), "{word}");
    let rich = t.coins();
    t.click(SELL);
    let coins = t.coins() - rich;
    assert!(said.contains(&format!("for {coins} ")), "{said}");
}

/// Opens the shop on the board of a picture.
fn visit(t: &mut Table, v: Visit) {
    t.g.ui.wire.probe = None;
    t.g.story.shop = Some(v);
    t.wait(400);
}

/// A press and the time after it in which a second one would be a double click.
fn tap(t: &mut Table, id: Id, button: MouseButton) {
    t.over(id);
    t.push(button);
    t.wait(500);
}

/// Some things wait to be sold and two have just been.
pub(super) fn busy(t: &mut Table, v: Visit) {
    visit(t, v);
    let order = t.g.items_order(t.mine());
    for &k in order.iter().skip(2).take(9) {
        t.g.campaign.tags.set_ware(k, true);
    }
    for n in [0, 1] {
        tap(t, Id::Cell(t.mine(), n), LEFT);
    }
}

/// Rests on the trader's first thing, turning to his side if need be.
fn look_at_his(t: &mut Table) {
    look_at(t, Id::Cell(Grid::Trader, 0));
}
fn look_at(t: &mut Table, id: Id) {
    if !t.g.ui.spots.iter().any(|s| s.id == id) {
        tap(t, Id::Button(Button::Other(SIDE + 1)), LEFT);
    }
    t.rest(id);
}

#[test]
fn a_low_window_hands_the_buying_on_by_the_one_face() {
    let shape = ((1920, 1080), 200);
    let mut t = Table::shaped("world", Fill::Plain, shape, pack);
    visit(&mut t, Visit::Smith);
    let people = t.g.campaign.people();
    assert_eq!(t.g.items_taker(), people[0]);
    tap(&mut t, Id::Button(Button::Other(NEXT)), LEFT);
    assert_eq!(t.g.items_taker(), people[1]);
    tap(&mut t, Id::Button(Button::Other(NEXT)), LEFT);
    assert_eq!(t.g.items_taker(), people[0]);
}

const SHOTS: &[Shot] = &[
    ("trade", "world", Fill::Full, |t| busy(t, Visit::Smith)),
    ("trade-tip", "world", Fill::Full, |t| {
        busy(t, Visit::Smith);
        look_at_his(t);
    }),
    ("trade-sold", "world", Fill::Full, |t| {
        let v = Visit::Smith;
        for (item, lots) in [(Item::Shield, 1), (Item::Helm, 0), (Item::Arrow, 0)] {
            thin(&mut t.g, v, item, lots);
        }
        busy(t, v);
        look_at(t, t.cell(Grid::Trader, Item::Arrow));
    }),
    ("trade-empty", "world", Fill::Plain, |t| {
        pack(&mut t.g);
        visit(t, Visit::Smith);
    }),
    ("trade-poor", "world", Fill::Plain, |t| {
        pack(&mut t.g);
        for _ in 0..t.g.campaign.bag.count(Item::Silver) {
            t.g.campaign.bag.take(Item::Silver);
        }
        t.g.campaign.tags.set_ware(Thing::Kind(Item::Arrow), true);
        visit(t, Visit::Unorna);
        look_at_his(t);
    }),
    ("trade-market", "world", Fill::Full, |t| {
        t.g.story.market_ammo = true;
        busy(t, Visit::Event(65));
    }),
    ("trade-menu", "world", Fill::Plain, |t| {
        pack(&mut t.g);
        visit(t, Visit::Smith);
        let id = t.cell(t.mine(), Item::Arrow);
        tap(t, id, RIGHT);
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

/// One picture with the full window at the largest size, against the same
/// screen without it.
#[test]
#[ignore = "A measurement: run it alone with VOPT=2"]
fn time_of_a_picture() {
    let shape = ((2560, 1600), 100);
    let mut t = Table::shaped("world", Fill::Full, shape, |_| {});
    let best = |t: &mut Table| {
        let mut best = [f64::MAX; 2];
        for _ in 0..400 {
            let from = std::time::Instant::now();
            t.g.update(&t.h, &mut t.input, 0);
            let read = from.elapsed().as_secs_f64() * 1e3;
            let from = std::time::Instant::now();
            t.see();
            let drawn = from.elapsed().as_secs_f64() * 1e3;
            best = [best[0].min(read), best[1].min(drawn)];
        }
        best
    };
    let [read, drawn] = best(&mut t);
    println!("without the shop: round {read:.3} ms, picture {drawn:.3} ms");
    busy(&mut t, Visit::Smith);
    look_at_his(&mut t);
    assert!(t.g.ui.windows.open(SHOP));
    let [read, drawn] = best(&mut t);
    println!("with the shop: round {read:.3} ms, picture {drawn:.3} ms");
}
