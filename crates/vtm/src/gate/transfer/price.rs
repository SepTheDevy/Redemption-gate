//! Selling, and buying the same things back until the shop is left. A shop
//! pays half the price, as it always did. Its own shelf stays with the old
//! window, which asks the same prices.
use super::*;
use inventory::{Bag, Piece};

/// What is asked for some of a kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) struct Price {
    pub coins: u32,
    pub lot: u32,
}
impl Price {
    /// What a shop pays for so many. Halves are lost, so splitting a stack
    /// never pays.
    pub fn paid(self, n: u16) -> u16 {
        let coins = self.coins * u32::from(n) / (2 * self.lot);
        coins.try_into().unwrap_or(u16::MAX)
    }
    /// Silver for one, for lists and sorting.
    pub fn each(self) -> f32 {
        self.coins as f32 / self.lot as f32
    }
}

/// Plain price of one kind. None means that nobody buys it, a named relic
/// among them.
pub(in crate::gate) fn plain(i: Item, modern: bool) -> Option<Price> {
    if i.relic() || values::NOT_FOR_SALE.contains(&i) {
        return None;
    }
    let one = |coins: u16| Price {
        coins: coins.into(),
        lot: 1,
    };
    if let Some(cut) = i.cut() {
        let k = usize::from(cut.tier).clamp(1, 5) - 1;
        return Some(one(values::STONES[k]));
    }
    if i.trade().is_some() {
        return Some(one(if modern {
            values::MODERN_FINDS
        } else {
            values::FINDS
        }));
    }
    let late: &[values::Row] = if modern { values::MODERN } else { &[] };
    let mut rows = late.iter().chain(values::TABLE);
    let &(coins, lot, _) = rows.find(|r| r.2.contains(&i))?;
    Some(Price {
        coins: coins.into(),
        lot: lot.into(),
    })
}
/// A rolled copy by its quality. Its stones go back to the seller, so they
/// have their own price.
pub(in crate::gate) fn of_piece(p: &Piece, modern: bool) -> Option<Price> {
    let own = plain(p.item, modern)?;
    Some(Price {
        coins: own.coins * values::quality(p.quality) / 100,
        ..own
    })
}

/// Pay in silver, breaking gold as it is needed.
pub(in crate::gate) fn pay(b: &mut Bag, price: u16) -> bool {
    if b.wealth() < u32::from(price) {
        return false;
    }
    while b.count(Item::Silver) < price {
        b.take(Item::Gold);
        b.add(Item::Silver, 20);
    }
    for _ in 0..price {
        b.take(Item::Silver);
    }
    true
}

/// One sold stack or copy, kept for as long as the shop is open.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Sold {
    pub owner: Person,
    pub item: Item,
    pub n: u16,
    pub coins: u16,
    pub piece: Option<Piece>,
    /// It stands on the shelf again as the one thing this shop has only once.
    pub shelved: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::gate) struct Sale {
    pub sold: Vec<Sold>,
    pub refused: Vec<Refusal>,
    pub coins: u16,
}

impl Campaign {
    pub(in crate::gate) fn modern_prices(&self) -> bool {
        matches!(self.journey.room, prague::Room::Place(75..))
    }
    /// Price of what a pick names in this holder.
    pub(in crate::gate) fn price_of(&self, h: Holder, pick: Pick) -> Option<Price> {
        match pick {
            Pick::Kind(i, _) => plain(i, self.modern_prices()),
            Pick::Exact(m) => of_piece(&self.exact(h, m)?, self.modern_prices()),
        }
    }

    /// What goes, and how many of the wanted ones stay for which reason.
    /// Ordinary copies first, rolled ones only when more is asked for than
    /// there are ordinary ones. Worn things and favourites are never part of
    /// it, and nothing else goes in their place.
    fn for_sale(&self, p: Person, pick: Pick) -> (Vec<Pick>, Option<(u16, &'static str)>) {
        const KEPT: &str = "Favourites are not for sale.";
        const WORN: &str = "Equipped items are not for sale.";
        let none = |n, why| (Vec::new(), Some((n, why)));
        let Some(b) = self.bag_of(p) else {
            return none(1, "Nobody there.");
        };
        let (i, n) = match pick {
            Pick::Exact(m) => {
                return match b.by_mark(m) {
                    None => none(1, "That item is no longer there."),
                    Some(_) if self.tags.favourite(pick.into()) => none(1, KEPT),
                    Some(own) if own.in_use(b) => none(1, WORN),
                    Some(_) => (vec![pick], None),
                };
            }
            Pick::Kind(i, n) => (i, n.min(b.count(i))),
        };
        if n == 0 {
            return none(1, "That stack has changed.");
        }
        let (all, idle) = holder::ordinary(b, i);
        let kept = self.tags.favourite(Key::Kind(i));
        let plain = if kept { 0 } else { idle.min(n) };
        let mut out = Vec::new();
        if plain > 0 {
            out.push(Pick::Kind(i, plain));
        }
        let own = b.pieces.0.iter().filter(|p| p.item == i && !p.in_use(b));
        let own = own.map(|p| Pick::Exact(p.mark));
        let own = own.filter(|&m| !self.tags.favourite(m.into()));
        let own: Vec<Pick> = own.take(n.saturating_sub(all).into()).collect();
        let left = n - plain - own.len() as u16;
        out.extend(own);
        let why = if b.spare(i) < b.count(i) { WORN } else { KEPT };
        (out, (left > 0).then_some((left, why)))
    }

    /// One part of a sale on a trial copy.
    fn sell_one(&mut self, p: Person, pick: Pick) -> Result<Sold, &'static str> {
        const FULL: &str = "The purse is full.";
        let from = Holder::Person(p);
        let price = self.price_of(from, pick).ok_or("Nobody buys that here.")?;
        let piece = match pick {
            Pick::Exact(m) => self.exact(from, m),
            Pick::Kind(..) => None,
        };
        let (item, n) = match pick {
            Pick::Kind(i, n) => (i, n),
            Pick::Exact(_) => (piece.ok_or("That item is no longer there.")?.item, 1),
        };
        let coins = price.paid(n);
        if coins == 0 {
            return Err("That is too little to sell.");
        }
        let b = self.bag_of_mut(p).ok_or("Nobody there.")?;
        if !holder::holds_rounds(b, item, n) {
            return Err("Make room for the ammunition first.");
        }
        let mut gone = inventory::Stock::default();
        match pick {
            Pick::Exact(m) => b.send_piece(m, &mut gone)?,
            Pick::Kind(..) => {
                if !(0..n).all(|_| b.move_one(item, &mut gone)) || !gone.is_empty() {
                    return Err("That stack has changed.");
                }
            }
        }
        for gem in piece.iter().flat_map(|p| p.stones).flatten() {
            if b.count(gem) == u16::MAX {
                return Err("No room for its gems.");
            }
            b.add(gem, 1);
        }
        self.bag
            .count(Item::Silver)
            .checked_add(coins)
            .ok_or(FULL)?;
        self.bag.add(Item::Silver, coins);
        Ok(Sold {
            owner: p,
            item,
            n,
            coins,
            piece: piece.map(|p| Piece {
                stones: Default::default(),
                ..p
            }),
            shelved: false,
        })
    }

    /// Sell from the bags of any members. Money goes to the leader.
    pub(in crate::gate) fn sell_items(&mut self, list: &[(Person, Pick)]) -> Sale {
        let mut sale = Sale::default();
        for &(p, pick) in list {
            let item = self.item_of(Holder::Person(p), pick);
            let mut refuse = |pick, n, reason: &str| {
                sale.refused.push(Refusal {
                    pick,
                    item,
                    n,
                    reason: reason.into(),
                });
            };
            let (parts, left) = self.for_sale(p, pick);
            if let Some((n, why)) = left {
                refuse(pick, n, why);
            }
            for part in parts {
                let mut trial = self.clone();
                match trial.sell_one(p, part) {
                    Ok(s) if trial.bags_valid() => {
                        sale.coins += s.coins;
                        sale.sold.push(s);
                        *self = trial;
                    }
                    Ok(_) => (),
                    Err(e) => match part {
                        Pick::Kind(_, n) => refuse(part, n, e),
                        Pick::Exact(_) => refuse(part, 1, e),
                    },
                }
            }
        }
        sale
    }

    /// Everything marked as ware in the bags of those who are present.
    pub(in crate::gate) fn wares(&self) -> Vec<(Person, Pick)> {
        let mut out = Vec::new();
        for p in self.people() {
            let Some(b) = self.bag_of(p) else { continue };
            for &i in &b.order {
                let n = holder::ordinary(b, i).1;
                if n > 0 && self.tags.ware(Key::Kind(i)) {
                    out.push((p, Pick::Kind(i, n)));
                }
            }
            let own = b.pieces.0.iter().filter(|c| !c.in_use(b));
            let own = own.filter(|c| self.tags.ware(Key::Exact(c.mark)));
            out.extend(own.map(|c| (p, Pick::Exact(c.mark))));
        }
        out
    }

    /// The old owner gets it back for what was paid, or the leader when the
    /// owner cannot carry it.
    fn buy_one(&mut self, s: &Sold) -> Result<Person, String> {
        let fits = |p: &Person| self.room_for(Holder::Person(*p), s.item) >= s.n;
        let to = [s.owner, self.party.lead].into_iter().find(fits);
        let to = to.ok_or_else(|| format!("{} cannot carry more.", s.owner.name()))?;
        if !pay(&mut self.bag, s.coins) {
            return Err("Not enough money.".into());
        }
        let b = self.bag_of_mut(to).ok_or("Nobody there.")?;
        b.add(s.item, s.n);
        b.pieces.0.extend(s.piece);
        Ok(to)
    }
}

impl Gate {
    fn shop_open(&self) -> Result<(), String> {
        if self.story.shop.is_none() {
            return Err("There is no merchant here.".into());
        }
        self.may_move_now()
    }
    /// One sale, one save. Nothing is written when nothing was sold.
    pub(in crate::gate) fn sell(
        &mut self,
        h: &Handle,
        list: &[(Person, Pick)],
    ) -> Result<Sale, String> {
        self.shop_open().inspect_err(|e| self.note = e.clone())?;
        let mut sale = self.campaign.sell_items(list);
        for s in &mut sale.sold {
            s.shelved = self.back_on_the_shelf(s.item);
        }
        let Some(first) = sale.sold.first() else {
            let why = sale.refused.first();
            self.note = why.map_or("Nothing is marked as ware.".into(), |r| r.reason.clone());
            return Ok(sale);
        };
        let what = match sale.sold.len() {
            1 if first.n == 1 => first.item.name().to_owned(),
            1 => format!("{} x{}", first.item.name(), first.n),
            n => format!("{n} things"),
        };
        self.shelf.sold.extend(sale.sold.iter().cloned());
        self.shelf.last = None;
        self.settle(h, format!("Sold {what} for {} silver.", sale.coins));
        Ok(sale)
    }
    /// The accessory a shop has only once can be sold back to it once.
    fn back_on_the_shelf(&mut self, i: Item) -> bool {
        let shop = self.story.shop.filter(|&v| !self.in_stock(v, i));
        shop.is_some_and(|v| self.unique_traded(v, i))
    }
    pub(in crate::gate) fn sell_wares(&mut self, h: &Handle) -> Result<Sale, String> {
        let list = self.campaign.wares();
        self.sell(h, &list)
    }
    /// What can be bought back here, the last sale at the end.
    pub(in crate::gate) fn sold_here(&self) -> &[Sold] {
        &self.shelf.sold
    }
    pub(in crate::gate) fn buy_back(&mut self, h: &Handle, k: usize) -> Result<Person, String> {
        let trial = self.shop_open().and_then(|()| {
            const GONE: &str = "It is already sold on.";
            let s = self.shelf.sold.get(k).ok_or(GONE)?;
            let mut c = self.campaign.clone();
            if s.shelved && !self.story.shop.is_some_and(|v| self.in_stock(v, s.item)) {
                return Err(GONE.into());
            }
            let to = c.buy_one(s)?;
            c.bags_valid()
                .then_some((c, to))
                .ok_or_else(|| "Nothing was bought.".into())
        });
        let (c, to) = trial.inspect_err(|e| self.note = e.clone())?;
        self.campaign = c;
        let s = self.shelf.sold.remove(k);
        if let Some(v) = self.story.shop.filter(|_| s.shelved) {
            self.unique_traded(v, s.item);
        }
        self.settle(
            h,
            format!("{} is back for {} silver.", s.item.name(), s.coins),
        );
        Ok(to)
    }
}
