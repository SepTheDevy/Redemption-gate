//! Shops: creation, the stock and its roll, worth and prices, buying, selling,
//! restocking, and the dump's `shop` record.

use vtm_formats::ent::stores::{Offer as Source, Store};
use vtm_script::bridge::{Guid, InstanceId};

use super::data::{ItemData, flag};
use super::grid::Cell;
use super::host::ItemHost;
use super::price::{buy_price, effect_worth, offer_worth, owned_worth, sell_price};
use super::rng::TreasureRng;
use super::treasure::{Rolled, roll};
use super::world::{ItemWorld, stat};
use crate::services::codex::ShopRequest;

/// `BUYSELL_XFLAG_WANTFEEDBACK` (natives_codex §8).
pub const WANTFEEDBACK: i32 = 4;

/// The offer of a stock entry: the rolled or direct item, identified.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub rolled: Rolled,
    /// The template flags with `ITEM_FLAG_IDENTIFIED`.
    pub flags: u32,
}

/// One stock entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub source: Source,
    /// Copies of the store file (0 = unlimited).
    pub copies: u32,
    /// Copies left; an unlimited entry keeps no count: 0 from the shop's creation on, never changed, and its offer
    /// stays.
    pub left: u32,
    /// `None`: sold out, or the roll dropped nothing.
    pub offer: Option<Offer>,
}

/// A shop.
#[derive(Clone, Debug, PartialEq)]
pub struct Shop {
    /// The store file as requested; empty for a shop restored by a load, whose store file name is not saved (§9.1
    /// rev 3: its dump `store` is `?`, and a later `AddBuySell` of the keeper never matches it).
    pub file: Vec<u8>,
    pub keeper: Guid,
    /// The instance that owns the screen (the `ExecuteBuySell` caller).
    pub owner: InstanceId,
    pub title_key: Vec<u8>,
    pub flags: i32,
    pub buy_rate: f32,
    pub sell_rate: f32,
    pub buy_mask: i32,
    /// The customer while the trade screen is open.
    pub customer: Option<Guid>,
    pub entries: Vec<Entry>,
}

/// A `stock` entry of the dump.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StockRecord {
    pub tmpl: Option<String>,
    pub treasure: Option<String>,
    pub count: u32,
}

/// The dump's `shop` record (keys of things are the engine's).
#[derive(Clone, Debug, PartialEq)]
pub struct ShopRecord {
    pub store: String,
    pub owner: Guid,
    pub customer: Option<Guid>,
    pub buy: f32,
    pub sell: f32,
    /// Sorted (`tmpl`, `treasure`, `count`).
    pub stock: Vec<StockRecord>,
}

/// Why a purchase did not happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuyError {
    NoShop,
    NoOffer,
    Money,
    Room,
    Create,
}

/// Roll the offer of an entry: a direct entry's template, or one roll of the class.
pub fn roll_offer(
    source: &Source,
    rng: &mut TreasureRng,
    data: &(impl ItemData + ?Sized),
) -> Option<Offer> {
    let rolled = match source {
        Source::Direct(name) => Rolled::plain(data.item_template(name).filter(|t| t.is_item())?),
        Source::Random(class) => roll(*class as i32, false, rng, data)?,
    };
    let flags = rolled.template.flags | flag::IDENTIFIED;
    Some(Offer { rolled, flags })
}

/// The file stem of a store file name, lower case (the dump's `store`).
pub fn store_stem(file: &[u8]) -> String {
    let name = file
        .rsplit(|&b| b == b'\\' || b == b'/')
        .next()
        .unwrap_or_default();
    let stem = match name.iter().rposition(|&b| b == b'.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    };
    String::from_utf8_lossy(&stem.to_ascii_lowercase()).into_owned()
}

impl Shop {
    /// A new shop with its whole stock rolled (the caller has seeded the generator, §8.1).
    pub fn new(
        req: &ShopRequest,
        store: &Store,
        rng: &mut TreasureRng,
        data: &(impl ItemData + ?Sized),
    ) -> Shop {
        let entries = store
            .entries
            .iter()
            .map(|e| Entry {
                offer: roll_offer(&e.offer, rng, data),
                source: e.offer.clone(),
                copies: e.copies,
                left: e.copies,
            })
            .collect();
        Shop {
            file: req.file.clone(),
            keeper: req.keeper,
            owner: req.owner,
            title_key: req.title_key.clone(),
            flags: req.flags,
            buy_rate: req.buy_rate,
            sell_rate: req.sell_rate,
            buy_mask: req.buy_mask,
            customer: None,
            entries,
        }
    }

    /// Roll an offer for every entry without one and reset its copies.
    pub fn refill(&mut self, rng: &mut TreasureRng, data: &(impl ItemData + ?Sized)) {
        for e in &mut self.entries {
            if e.offer.is_none() {
                e.offer = roll_offer(&e.source, rng, data);
                e.left = e.copies;
            }
        }
    }

    /// The indices of the entries that have an offer, in stock order (the list lines, §10).
    pub fn listed(&self) -> Vec<usize> {
        (0..self.entries.len())
            .filter(|&i| self.entries[i].offer.is_some())
            .collect()
    }

    /// Whether the shop buys an item of these flags and sell flags.
    pub fn accepts(&self, flags: u32, sell_flags: i32) -> bool {
        flags & flag::NOSELL == 0 && (self.buy_mask == 0 || self.buy_mask & sell_flags != 0)
    }

    /// The dump record.
    pub fn record(&self) -> ShopRecord {
        let mut stock: Vec<StockRecord> = self
            .entries
            .iter()
            .map(|e| {
                let count = e.left;
                match (&e.source, &e.offer) {
                    (Source::Direct(name), _) => StockRecord {
                        tmpl: Some(
                            String::from_utf8_lossy(&name.to_ascii_lowercase()).into_owned(),
                        ),
                        treasure: None,
                        count,
                    },
                    (Source::Random(_), Some(o)) => StockRecord {
                        tmpl: None,
                        treasure: Some(
                            String::from_utf8_lossy(&o.rolled.template.desc.to_ascii_lowercase())
                                .into_owned(),
                        ),
                        count,
                    },
                    (Source::Random(_), None) => StockRecord {
                        tmpl: None,
                        treasure: Some("?".to_owned()),
                        count,
                    },
                }
            })
            .collect();
        stock.sort();
        ShopRecord {
            store: if self.file.is_empty() {
                "?".to_owned()
            } else {
                store_stem(&self.file)
            },
            owner: self.keeper,
            customer: self.customer,
            buy: self.buy_rate,
            sell: self.sell_rate,
            stock,
        }
    }
}

impl<D: ItemData, H: ItemHost> ItemWorld<D, H> {
    /// `Codex.AddBuySell`: the keeper's shop exists afterwards; false when the store file is
    /// missing.
    pub fn add_shop(&self, req: &ShopRequest) -> bool {
        let same = self.with(|s| {
            let shop = s.shops.iter_mut().find(|x| x.keeper == req.keeper)?;
            if !shop.file.eq_ignore_ascii_case(&req.file) {
                return None;
            }
            shop.flags = req.flags;
            shop.buy_rate = req.buy_rate;
            shop.sell_rate = req.sell_rate;
            shop.buy_mask = req.buy_mask;
            Some(())
        });
        if same.is_some() {
            return true;
        }
        let Some(store) = self.host.store_file(&req.file) else {
            return false;
        };
        let seed = self.host.local_ms_in_hour();
        let mut rng = self.with(|s| {
            s.rng.seed(seed);
            std::mem::take(&mut s.rng)
        });
        let shop = Shop::new(req, &store, &mut rng, &self.data);
        self.with(|s| {
            s.rng = rng;
            match s.shops.iter_mut().find(|x| x.keeper == req.keeper) {
                Some(old) => *old = shop,
                None => s.shops.push(shop),
            }
        });
        true
    }

    /// `Codex.RefillAllBuySells`: every shop in creation order, without reseeding.
    pub fn refill_all(&self) {
        let (mut shops, mut rng) =
            self.with(|s| (std::mem::take(&mut s.shops), std::mem::take(&mut s.rng)));
        for shop in &mut shops {
            shop.refill(&mut rng, &self.data);
        }
        self.with(|s| {
            s.shops = shops;
            s.rng = rng;
        });
    }

    /// A copy of the keeper's shop.
    pub fn shop(&self, keeper: Guid) -> Option<Shop> {
        self.with(|s| s.shops.iter().find(|x| x.keeper == keeper).cloned())
    }

    /// The dump's `shop` records, in creation order (the engine sorts by store and owner key).
    pub fn shop_records(&self) -> Vec<ShopRecord> {
        self.with(|s| s.shops.iter().map(Shop::record).collect())
    }

    /// The customer stat M.
    pub(super) fn manipulation(&self, customer: Guid) -> f32 {
        self.host.stat(customer, stat::MANIPULATION)
    }

    /// The effects' worth: each effect's integer worth, summed as integers.
    fn effects_worth(&self, effects: &[super::data::ItemEffect], amount: i32) -> i64 {
        effects
            .iter()
            .map(|e| effect_worth(e, self.data.effect(&e.name), amount))
            .fold(0i64, i64::saturating_add)
    }

    /// The buy price of an entry's offer for the customer.
    pub fn offer_price(&self, keeper: Guid, entry: usize, customer: Guid) -> Option<i32> {
        let shop = self.shop(keeper)?;
        let offer = shop.entries.get(entry)?.offer.as_ref()?;
        let worth = offer_worth(
            offer.rolled.template.value,
            offer.flags,
            self.effects_worth(&offer.rolled.all_effects(), offer.rolled.amount),
        );
        Some(buy_price(
            worth,
            offer.flags,
            shop.buy_rate,
            self.manipulation(customer),
        ))
    }

    /// The console's `totals`: what an item adds to the scene sums — a money item
    /// (INSTANTCASH) its amount to the money sum (`(true, amount)`), another item, weapon or armour its worth as an
    /// owned item to the item sum (`(false, worth)`); `None` for a thing that is not an item.
    pub fn totals_value(&self, item: Guid) -> Option<(bool, i32)> {
        let it = self.item(item)?;
        if it.flags & flag::INSTANTCASH != 0 {
            return Some((true, it.amount));
        }
        let worth = owned_worth(
            it.template.value,
            it.flags,
            self.effects_worth(&it.effects, it.amount),
        );
        Some((false, worth))
    }

    /// The console's `totals`: a drop made for the sums is removed at once.
    pub fn remove_made(&self, item: Guid) {
        self.delete(item);
    }

    /// The sell price of an owned item.
    pub fn item_price(&self, keeper: Guid, item: Guid, customer: Guid) -> Option<i32> {
        let shop = self.shop(keeper)?;
        let it = self.item(item)?;
        let worth = owned_worth(
            it.template.value,
            it.flags,
            self.effects_worth(&it.effects, it.amount),
        );
        Some(sell_price(
            worth,
            it.flags,
            shop.sell_rate,
            self.manipulation(customer),
        ))
    }

    /// Buy an entry's offer for the customer: the new item and its pack cell.
    pub fn buy(
        &self,
        keeper: Guid,
        entry: usize,
        customer: Guid,
    ) -> Result<(Guid, Cell), BuyError> {
        let shop = self.shop(keeper).ok_or(BuyError::NoShop)?;
        let offer = shop
            .entries
            .get(entry)
            .and_then(|e| e.offer.clone())
            .ok_or(BuyError::NoOffer)?;
        let price = self
            .offer_price(keeper, entry, customer)
            .ok_or(BuyError::NoOffer)?;
        // §10 rev 23: a request whose price is above the gold plays the purchase
        // sound of the setting and buys nothing (the greyed Buy button makes no such request); one with enough gold
        // plays `CANTBUY` (`ui_cantbuy.wav`) first, also when the purchase then fails for room in the pack.
        if price > self.money() {
            self.host.ui_event(self.setting_event("AFTERPURCHASE"));
            return Err(BuyError::Money);
        }
        self.host.ui_event("CANTBUY");
        let size = offer.rolled.template.cells();
        if self
            .with(|s| s.inv(customer).pack.first_free(size))
            .is_none()
        {
            self.host.actor_voice(customer, "vox_inventoryfull");
            return Err(BuyError::Room);
        }
        let id = self
            .create(&offer.rolled, flag::IDENTIFIED)
            .ok_or(BuyError::Create)?;
        let cell = self.with(|s| {
            let cell = s.inv(customer).pack.first_free(size)?;
            s.attach_grid(customer, id, super::data::Loc::Pack, cell);
            s.money -= price;
            if let Some(shop) = s.shops.iter_mut().find(|x| x.keeper == keeper) {
                let e = &mut shop.entries[entry];
                if e.copies != 0 {
                    e.left = e.left.saturating_sub(1);
                    if e.left == 0 {
                        e.offer = None;
                    }
                }
            }
            Some(cell)
        });
        cell.map(|c| (id, c)).ok_or(BuyError::Room)
    }

    /// Whether the keeper's shop buys the item from the customer.
    pub fn shop_accepts(&self, keeper: Guid, item: Guid, customer: Guid) -> bool {
        let Some(shop) = self.shop(keeper) else {
            return false;
        };
        let Some(it) = self.item(item) else {
            return false;
        };
        it.place.holder() == Some(customer) && shop.accepts(it.flags, it.template.sell_flags)
    }

    /// Sell an item of the customer: the price paid, `None` when refused.
    pub fn sell(&self, keeper: Guid, item: Guid, customer: Guid) -> Option<i32> {
        if !self.shop_accepts(keeper, item, customer) {
            return None;
        }
        let shop = self.shop(keeper)?;
        if shop.flags & WANTFEEDBACK != 0 && !self.host.buysell_query(shop.owner, item) {
            return None;
        }
        let price = self.item_price(keeper, item, customer)?;
        let holder = self.take_out(item)?;
        debug_assert_eq!(holder, customer);
        self.with(|s| s.money = s.money.saturating_add(price));
        self.money_gained(customer, price);
        self.forget(item);
        self.host.delete_thing(item);
        // §10 rev 23: a sale that goes through plays the sale sound of the setting.
        self.host.ui_event(self.setting_event("AFTERSELL"));
        Some(price)
    }

    /// The `MD` or `DA` variant of a `ui.nag` event.
    fn setting_event(&self, stem: &str) -> &'static str {
        match (stem, self.host.modern_setting()) {
            ("AFTERPURCHASE", true) => "AFTERPURCHASEMD",
            ("AFTERPURCHASE", false) => "AFTERPURCHASEDA",
            (_, true) => "AFTERSELLMD",
            (_, false) => "AFTERSELLDA",
        }
    }
}
