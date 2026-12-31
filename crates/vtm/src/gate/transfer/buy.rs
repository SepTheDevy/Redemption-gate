//! The shelf of a merchant as plain cells, and buying from it for anybody.
//! Goods and prices are the rows of the old window. One payment and one save
//! for everything that is bought at once.
use super::*;
use crate::gate::ui::sounds::Sound as Heard;
use inventory::shelves::{DELIVERY, SOLD_OUT};
use prague::Visit;

impl Gate {
    /// Everything for sale here. A cell is one lot at its full price. Goods
    /// that come again keep their place while they are sold out.
    pub(in crate::gate) fn goods(&self) -> Vec<Cell> {
        let Some(v) = self.story.shop else {
            return Vec::new();
        };
        let mut rows = self.page(v, false);
        if matches!(v, Visit::Event(65 | 55)) {
            rows.extend(self.page(v, true));
        }
        rows.retain(|r| self.restocks(v, r.0) || self.in_stock(v, r.0));
        let c = &self.campaign;
        let cell = |(i, n, coins): (Item, u16, u16)| Cell {
            price: Some(Price {
                coins: coins.into(),
                lot: n.max(1).into(),
            }),
            left: self.restocks(v, i).then(|| self.left(c, v, i)),
            favourite: false,
            ware: false,
            new: false,
            ..c.cell(Pick::Kind(i, n), i, c.shop_piece(i), false)
        };
        rows.into_iter().map(cell).collect()
    }
    /// How many lots of a kind are there and the purse pays for.
    pub(in crate::gate) fn lots(&self, item: Item) -> u16 {
        let goods = self.goods();
        let price = goods.iter().find(|g| g.item == item).and_then(|g| g.price);
        let (Some(price), Some(v)) = (price, self.story.shop) else {
            return 0;
        };
        let n = self.campaign.bag.wealth() / price.coins.max(1);
        n.min(self.left(&self.campaign, v, item).into()) as u16
    }

    /// Buy lots for one member. The leader pays. What cannot be paid or
    /// carried is named, the rest is bought.
    pub(in crate::gate) fn buy(
        &mut self,
        h: &Handle,
        list: &[(Item, u16)],
        to: Person,
    ) -> Result<Moved, String> {
        self.shop_open().inspect_err(|e| self.note = e.clone())?;
        let (mut out, mut coins) = (Moved::default(), 0);
        let before = self.campaign.clone();
        for &(item, lots) in list {
            for left in (1..=lots).rev() {
                match self.buy_lot(item, to) {
                    Ok((line, paid)) => {
                        coins += u32::from(paid);
                        let same = out.done.iter_mut().find(|l| l.pick == line.pick);
                        match (same, line.pick) {
                            (Some(l), Pick::Kind(..)) => l.n += line.n,
                            _ => out.done.push(line),
                        }
                    }
                    Err(reason) => {
                        out.refused.push(Refusal {
                            pick: Pick::Kind(item, left),
                            item: Some(item),
                            n: left,
                            reason,
                        });
                        break;
                    }
                }
            }
        }
        let what = match &out.done[..] {
            [] => {
                let why = out.refused.first();
                let why = why.map_or("Nothing was bought.".into(), |r| r.reason.clone());
                self.note = why.clone();
                return Err(why);
            }
            [l] if l.n == 1 => l.item.name().to_owned(),
            [l] => format!("{} x{}", l.item.name(), l.n),
            many => format!("{} items", many.len()),
        };
        let bought = |v| Last::bought(&before, v, &self.campaign, out.done.clone(), to);
        (self.shelf.last, self.shelf.batch) = (self.story.shop.map(bought), 0);
        let currency = self.campaign.currency();
        let mut text = format!("Bought {what} for {coins} {currency}.");
        if let Some(r) = out.refused.first() {
            text = format!("{text} {}", r.reason);
        }
        self.settle(h, text);
        self.hear(Heard::Trade);
        Ok(out)
    }

    /// One lot on a trial copy: all of it or nothing.
    fn buy_lot(&mut self, item: Item, to: Person) -> Result<(Line, u16), String> {
        let (next, line, coins) = self.after_lot(&self.campaign, item, to)?;
        self.campaign = next;
        Ok((line, coins))
    }
    /// The campaign as it is after one lot more, with what came and its price.
    /// The window asks this too, to say what a click will do.
    pub(in crate::gate) fn after_lot(
        &self,
        before: &Campaign,
        item: Item,
        to: Person,
    ) -> Result<(Campaign, Line, u16), String> {
        const GONE: &str = "It is already sold.";
        let v = self.story.shop.ok_or(GONE)?;
        let row = self.goods().into_iter().find(|g| g.item == item);
        let row = row.ok_or(GONE)?;
        if self.left(before, v, item) == 0 {
            return Err(match self.restocks(v, item) {
                true => format!("{SOLD_OUT} {DELIVERY}"),
                false => GONE.into(),
            });
        }
        let coins = row.price.ok_or(GONE)?.coins as u16;
        let lead = Holder::Person(before.party.lead);
        let mut c = before.clone();
        if c.bag_of(to).is_none() {
            return Err(format!("{} is not with you.", to.name()));
        }
        // The weight of the coins leaves the purse first.
        if !transfer::pay(&mut c.bag, coins) {
            return Err(format!("Not enough {}.", c.currency()));
        }
        if c.room_for(Holder::Person(to), item) < row.n {
            return Err(format!("{} cannot carry more.", to.name()));
        }
        if c.bag.count(item).checked_add(row.n).is_none() {
            return Err(format!("{} cannot carry more.", c.party.lead.name()));
        }
        let old = c.bag.pieces.0.len();
        c.bag.add(item, row.n);
        c.bought(item);
        let own = c.bag.pieces.0.get(old).map(|p| Pick::Exact(p.mark));
        let mut line = Line {
            pick: own.unwrap_or(Pick::Kind(item, row.n)),
            item,
            n: row.n,
        };
        if lead != Holder::Person(to) {
            let moved = c.move_items(&[line.pick], lead, Holder::Person(to))?;
            line = moved.done.into_iter().next().ok_or(GONE)?;
        }
        self.take_lot(&mut c, v, item);
        if !c.bags_valid() {
            return Err("Nothing was bought.".into());
        }
        Ok((c, line, coins))
    }
}
