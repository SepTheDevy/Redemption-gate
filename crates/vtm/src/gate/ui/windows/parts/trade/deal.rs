//! What a trade costs and brings, and what a click, a tooltip and a cell make
//! of it. Every sum is asked of the rules, none is kept a second time.
use super::*;
use crate::gate::ui::{
    Ui,
    ask::{Ask, Then},
    flow::Verb,
    look::{Item as Look, Shine},
    tip::Row,
    windows::{kilos, sold_key},
};

impl Gate {
    pub(super) fn trade_market(&self) -> bool {
        matches!(self.story.shop, Some(Visit::Event(65 | 55)))
    }
    /// The goods on the open page. Modern dealers have one page for weapons
    /// and one for ammunition.
    pub(in crate::gate) fn trade_goods(&self) -> Vec<Cell> {
        let mut goods = self.goods();
        if let Some(v) = self.story.shop.filter(|_| self.trade_market()) {
            let page = self.stock(v);
            goods.retain(|c| page.iter().any(|row| row.0 == c.item));
        }
        goods
    }

    /// What the shop pays for this, and why some of it stays.
    pub(in crate::gate) fn trade_worth(
        &self,
        p: Person,
        pick: Pick,
    ) -> (u32, Option<&'static str>) {
        let (parts, left) = self.campaign.for_sale(p, pick);
        let from = Holder::Person(p);
        let relic = |i: Item| i.relic();
        let mut why = left.map(|l| l.1);
        let mut coins = 0;
        for part in parts {
            let n = match part {
                Pick::Kind(_, n) => n,
                Pick::Exact(_) => 1,
            };
            match self
                .campaign
                .price_of(from, part)
                .map(|price| price.paid(n))
            {
                None if self.campaign.item_of(from, part).is_some_and(relic) => {
                    why = why.or(Some("Named relics are not for sale."));
                }
                None => why = why.or(Some("Nobody buys that here.")),
                Some(0) => why = why.or(Some("That is too little to sell.")),
                Some(paid) => coins += u32::from(paid),
            }
        }
        (coins, why)
    }
    /// The least of a stack the shop pays a coin for: what one click sells.
    pub(super) fn trade_one(&self, p: Person, pick: Pick) -> Pick {
        let Pick::Kind(i, n) = pick else {
            return pick;
        };
        let price = self.campaign.price_of(Holder::Person(p), pick);
        let least = price.map_or(1, |c| (2 * c.lot).div_ceil(c.coins.max(1)));
        Pick::Kind(i, least.clamp(1, n.max(1).into()) as u16)
    }
    /// The most lots that Shift offers. Things that are worn come one at a time.
    fn trade_stack(&self, item: Item) -> u16 {
        match item.slot() {
            Some(_) => 1,
            None => self.lots(item),
        }
    }
    /// How many of those lots the purse and the pack take, tried one by one.
    fn trade_most(&self, item: Item, to: Person, most: u16) -> u16 {
        let mut trial = self.campaign.clone();
        for n in 0..most {
            match self.after_lot(&trial, item, to) {
                Ok((next, ..)) => trial = next,
                Err(_) => return n,
            }
        }
        most
    }

    /// Everything marked as ware and what each of it brings.
    pub(super) fn trade_wares(&self) -> Wares {
        let mut trial = self.campaign.clone();
        let list = trial.wares();
        let sale = trial.sell_items(&list);
        let ware = |s: &crate::gate::transfer::Sold| Ware {
            owner: s.owner,
            pick: s
                .piece
                .map_or(Pick::Kind(s.item, s.n), |p| Pick::Exact(p.mark)),
            item: s.item,
            n: s.n,
            coins: s.coins,
            quality: s.piece.map(|p| p.quality),
        };
        Wares {
            turn: 0,
            list: sale.sold.iter().map(ware).collect(),
            coins: sale.coins.into(),
        }
    }

    /// The line of the question "how many": what that number costs or brings.
    pub(in crate::gate) fn trade_asked(
        &self,
        grid: Grid,
        key: spot::Key,
        then: &Then,
        most: u16,
    ) -> Vec<String> {
        let trading = self.items.list(grid).is_some_and(|l| l.deal.win == WIN);
        // Handed to a companion no money moves.
        let given = matches!(grid, Grid::Bag(_))
            && matches!(then, Then::Drop(_, onto, _)
                if !matches!(onto, Id::Cell(Grid::Trader | Grid::Sold, _)));
        let Some(cell) = self.items_cell(grid, key).filter(|_| trading && !given) else {
            return Vec::new();
        };
        let money = self.campaign.currency();
        match (grid, cell.pick, cell.price) {
            (Grid::Bag(p), Pick::Kind(item, _), _) => (1..=most)
                .map(|n| match self.trade_worth(p, Pick::Kind(item, n)) {
                    (coins, None) => format!("Sell {n} for {coins} {money}"),
                    (_, Some(why)) => why.to_owned(),
                })
                .collect(),
            (Grid::Trader, _, Some(price)) => {
                let to = self.items_taker();
                let can = self.trade_most(cell.item, to, most);
                (1..=most)
                    .map(|n| {
                        let things = u32::from(n) * u32::from(cell.n);
                        let coins = u32::from(n) * price.coins;
                        match n <= can {
                            true => format!("Buy {things} for {coins} {money}"),
                            false => format!("Only {can} can be bought"),
                        }
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// One click on a thing of the window: sell it, buy it or take it back.
    pub(in crate::gate) fn trade_click(
        &mut self,
        h: &Handle,
        ui: &mut Ui,
        (grid, key): (Grid, spot::Key),
        t: &Touch,
        now: Ms,
    ) -> Result<(), String> {
        let Kind::Click(clicks) = t.kind else {
            return Ok(());
        };
        // Ctrl and Alt only mark.
        if t.mods.ctrl || t.mods.alt {
            return Ok(());
        }
        let near = |at: Point| (at[0] - t.at[0]).hypot(at[1] - t.at[1]) <= 6. * ui.unit.scale;
        let recent = ui.screen.windows.trade.last;
        let recent = recent.filter(|l| now.saturating_sub(l.0) <= DOUBLE && near(l.1));
        if recent.is_some_and(|l| (l.2, l.3) != (grid, key)) {
            return Ok(());
        }
        // Only an own stack has a second step, to all of it.
        let first = recent.and_then(|l| l.4);
        if clicks > 1 && first.is_none() {
            return Ok(());
        }
        let Some(cell) = self.items_cell(grid, key) else {
            return Ok(());
        };
        let mut more = None;
        let done = match grid {
            Grid::Bag(p) => {
                let pick = match (first.filter(|_| clicks > 1), t.mods.shift) {
                    // One price for the whole stack: the first sale is
                    // taken back and all of it sold at once.
                    (Some(k), _) => {
                        self.take_back(k);
                        self.trade_whole(p, cell.pick)
                    }
                    (None, true) => cell.pick,
                    (None, false) => self.trade_one(p, cell.pick),
                };
                let before = self.sold_here().len();
                let sale = self.sell(h, &[(p, pick)]);
                sale.and_then(|s| match s.sold.first() {
                    None => Err(self.note.clone()),
                    Some(sold) => {
                        let left = clicks < 2 && sold.n < cell.n;
                        more = left.then_some(before);
                        Ok(())
                    }
                })
            }
            Grid::Trader => {
                let to = self.items_taker();
                let most = match t.mods.shift {
                    true => self.trade_most(cell.item, to, self.trade_stack(cell.item)),
                    false => 1,
                };
                if most > 1 {
                    // More than one lot costs money that is asked for first.
                    ui.picked.only(grid, key);
                    let then = Then::Items(Verb::Buy);
                    let icon = Some(cell.item.icon());
                    let mut ask = Ask::split(cell.item.name(), most, then).about("", icon);
                    ask.worth = self.trade_asked(grid, key, &ask.then, most);
                    ui.question(ask);
                    return Ok(());
                }
                self.buy(h, &[(cell.item, 1)], to).map(drop)
            }
            Grid::Sold => {
                let sold = self.sold_here();
                let Some(k) = (0..sold.len()).find(|&k| sold_key(sold, k) == key) else {
                    return Ok(());
                };
                self.buy_back(h, k).map(drop)
            }
            _ => return Ok(()),
        };
        ui.screen.windows.trade.last = Some((now, t.at, grid, key, more));
        if done.is_ok() {
            ui.picked.clear();
        }
        self.items.stale();
        done
    }
    /// All of a stack that may be sold. Pieces with a make of their own have
    /// cells of their own.
    fn trade_whole(&self, p: Person, pick: Pick) -> Pick {
        match pick {
            Pick::Kind(i, n) => {
                let bag = self.campaign.bag_of(p);
                Pick::Kind(
                    i,
                    bag.map_or(n, |b| crate::gate::transfer::ordinary(b, i).0),
                )
            }
            exact => exact,
        }
    }

    pub(in crate::gate) fn trade_look(
        &self,
        grid: Grid,
        cell: &Cell,
        mut look: Look<'static>,
    ) -> Look<'static> {
        let fits = match grid {
            Grid::Bag(p) => {
                let coins = self.trade_worth(p, cell.pick).0;
                // A dash where nothing is paid.
                look = look.price(coins, coins > 0);
                coins > 0
            }
            Grid::Trader if cell.left == Some(0) => {
                look = look.sold();
                false
            }
            Grid::Trader => {
                let to = Holder::Person(self.items_taker());
                self.campaign.room_for(to, cell.item) >= cell.n
                    && cell
                        .price
                        .is_some_and(|c| c.coins <= self.campaign.bag.wealth())
            }
            _ => true,
        };
        if !fits && look.shine == Shine::None {
            look = look.shine(Shine::Dim);
        }
        look
    }

    /// The rows of a tooltip about what a click does here. False when the
    /// thing does not lie in the trade window.
    pub(in crate::gate) fn trade_tip(&self, grid: Grid, cell: &Cell, tip: &mut Tip) -> bool {
        if !self.items.list(grid).is_some_and(|l| l.deal.win == WIN) {
            return false;
        }
        match grid {
            Grid::Bag(p) => self.sale_tip(p, cell, tip),
            Grid::Trader => self.buy_tip(cell, tip),
            Grid::Sold => self.back_tip(cell, tip),
            _ => return false,
        }
        true
    }
    fn sale_tip(&self, p: Person, cell: &Cell, tip: &mut Tip) {
        let money = self.campaign.currency();
        let (all, why) = self.trade_worth(p, cell.pick);
        tip.price = (all > 0).then_some(all);
        if all > 0 {
            let one = self.trade_one(p, cell.pick);
            let mut row = |key: &str, does: String| tip.rows.push(Row::Key(key.into(), does));
            match one {
                Pick::Kind(_, n) if one != cell.pick => {
                    let single = self.trade_worth(p, one).0;
                    row("Click", format!("Sell {n} for {single} {money}"));
                    row("Shift + click", format!("Sell all for {all} {money}"));
                }
                _ => row("Click", format!("Sell for {all} {money}")),
            }
        }
        if let Some(why) = why {
            tip.rows.push(Row::Reason(why.into()));
        }
        let stones = |p: crate::gate::inventory::Piece| p.stones.iter().any(Option::is_some);
        if cell.piece.is_some_and(stones) {
            tip.rows.push(Row::Text("Gems return to your bag.".into()));
        }
    }
    fn buy_tip(&self, cell: &Cell, tip: &mut Tip) {
        let money = self.campaign.currency();
        // That nothing is left is named above.
        let Some(price) = cell.price.filter(|_| cell.left != Some(0)) else {
            return;
        };
        let to = self.items_taker();
        match self.after_lot(&self.campaign, cell.item, to) {
            // The missing money is named above.
            Err(_) if price.coins > self.campaign.bag.wealth() => {}
            Err(why) => tip.rows.push(Row::Reason(why)),
            Ok(_) => {
                let buy = match cell.n {
                    1 => format!("Buy for {} {money}", price.coins),
                    n => format!("Buy {n} for {} {money}", price.coins),
                };
                tip.rows.push(Row::Key("Click".into(), buy));
                let most = self.trade_stack(cell.item).min(2);
                if self.trade_most(cell.item, to, most) > 1 {
                    let several = "Choose how many to buy".into();
                    tip.rows.push(Row::Key("Shift + click".into(), several));
                }
            }
        }
        // Named already where the tooltip compares.
        let whom = Row::Text(format!("For {}", to.name()));
        if self.campaign.people().len() > 1 && !tip.rows.contains(&whom) {
            tip.rows.push(whom);
        }
    }
    fn back_tip(&self, cell: &Cell, tip: &mut Tip) {
        let money = self.campaign.currency();
        let Some(price) = cell.price else { return };
        let sold = self.sold_here();
        let same = |s: &&crate::gate::transfer::Sold| match s.piece {
            Some(p) => Pick::Exact(p.mark) == cell.pick,
            None => Pick::Kind(s.item, s.n) == cell.pick && u32::from(s.coins) == price.coins,
        };
        let Some(s) = sold.iter().find(same) else {
            return;
        };
        match self.campaign.clone().buy_one(s, None) {
            Err(_) if price.coins > self.campaign.bag.wealth() => {}
            Err(why) => tip.rows.push(Row::Reason(why)),
            Ok(_) => {
                let does = format!("Buy it back for {} {money}", price.coins);
                tip.rows.push(Row::Key("Click".into(), does));
            }
        }
    }

    /// What the button for the wares will do.
    pub(in crate::gate) fn wares_tip(&self) -> Tip {
        let wares = self.trade_wares();
        // Stacks, as the headings of the bags count them.
        let n = wares.list.len();
        let things = if n == 1 { "item" } else { "items" };
        let money = self.campaign.currency();
        let text = match n {
            0 => "Nothing is marked as ware.".to_owned(),
            _ => format!("Sells {n} {things} for {} {money}.", wares.coins),
        };
        Tip {
            title: "Sell wares".to_owned(),
            rows: vec![Row::Text(text)],
            ..Tip::default()
        }
    }

    /// Who the one face of a low window turns to.
    pub(super) fn next_buyer(&self) -> Person {
        let people = self.campaign.people();
        let now = self.items_taker();
        let at = people.iter().position(|&p| p == now).unwrap_or(0);
        people
            .get((at + 1) % people.len().max(1))
            .map_or(now, |&p| p)
    }
    pub(super) fn next_buyer_tip(&self) -> Tip {
        let now = self.items_taker();
        let mut tip = self.buyer_tip(now);
        let does = format!("Let {} buy", self.next_buyer().name());
        tip.rows.push(Row::Key("Click".into(), does));
        tip
    }
    pub(super) fn buyer_tip(&self, who: Person) -> Tip {
        let load = self.would_carry(who, &[]);
        Tip {
            title: who.name().into(),
            rows: vec![Row::Text("Buys and carries what you buy.".into())],
            foot: format!("{} of {} kg", kilos(load.now), kilos(load.limit)),
            ..Tip::default()
        }
    }
    /// The tooltip of the thing, with what a click on it here does.
    pub(super) fn ware_tip(&self, ware: &Ware, long: bool) -> Option<Tip> {
        let key = match ware.pick {
            Pick::Exact(_) => ware.pick.into(),
            Pick::Kind(i, _) => spot::Key::Kind(i),
        };
        let mut tip = self.thing_tip(Grid::Bag(ware.owner), key, long)?;
        tip.rows.retain(|r| !matches!(r, Row::Key(..)));
        let does = format!("Sell for {} {}", ware.coins, self.campaign.currency());
        tip.rows.push(Row::Key("Click".into(), does));
        tip.price = Some(ware.coins.into());
        tip.place = format!("Carried by {}", ware.owner.name());
        Some(tip)
    }
}
