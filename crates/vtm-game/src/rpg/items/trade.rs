//! The trade screen (`buySellPane.nui`, spec `items` §9.8, §10): opening, the store list, selecting a
//! line or an inventory item, Buy, Sell, scrolling and closing. The panes themselves are the UI's; this is the
//! screen's state and its rules.

use vtm_script::bridge::{Guid, InstanceId};

use super::data::ItemData;
use super::host::ItemHost;
use super::shop::WANTFEEDBACK;
use super::world::ItemWorld;

/// What is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    None,
    /// A stock entry (by its index in the stock).
    Line(usize),
    /// An inventory item of the customer.
    Item(Guid),
}

/// The open trade screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Trade {
    pub keeper: Guid,
    pub customer: Guid,
    pub selection: Selection,
    /// The stock entry drawn in red (the last selected line; it stays red when an item is selected).
    pub red_entry: Option<usize>,
    /// `bsValue`: the price shown and whether it is drawn in red.
    pub value: Option<(i32, bool)>,
    pub buy_enabled: bool,
    pub sell_enabled: bool,
    /// The first list line shown.
    pub top: usize,
    /// The template whose icon `bsDisplayBox` shows.
    pub display: Option<Vec<u8>>,
    /// How many times the list has been built (rev 14 §10): the UI scrolls a newly built list by the select-line rule.
    pub builds: u32,
}

/// One line of `bsStoreList`.
#[derive(Clone, Debug, PartialEq)]
pub struct TradeLine {
    /// The stock entry.
    pub entry: usize,
    /// "<shown name> (<buy price>)".
    pub text: Vec<u8>,
    pub price: i32,
    /// White when the money covers the price, grey otherwise.
    pub affordable: bool,
    /// Drawn in red (selected).
    pub red: bool,
}

/// What the trade screen shows.
#[derive(Clone, Debug, PartialEq)]
pub struct TradeView {
    /// `bsStoreName`: the title text.
    pub title: Vec<u8>,
    pub lines: Vec<TradeLine>,
    pub top: usize,
    pub value: Option<(i32, bool)>,
    pub buy_enabled: bool,
    pub sell_enabled: bool,
    pub display: Option<Vec<u8>>,
}

impl<D: ItemData, H: ItemHost> ItemWorld<D, H> {
    /// `Codex.ExecuteBuySell` (natives_codex §8, §10): open the trade screen between the keeper's shop and the
    /// controlled character; `flags` replace the shop's. False when the keeper has no shop or a shop is open.
    pub fn open_trade(&self, owner: InstanceId, keeper: Guid, flags: i32) -> bool {
        let customer = self.host.controlled();
        let ok = self.with(|s| {
            if s.trade.is_some() {
                return false;
            }
            let Some(shop) = s.shops.iter_mut().find(|x| x.keeper == keeper) else {
                return false;
            };
            shop.flags = flags;
            shop.owner = owner;
            shop.customer = Some(customer);
            s.trade = Some(Trade {
                keeper,
                customer,
                selection: Selection::None,
                red_entry: None,
                value: None,
                buy_enabled: false,
                sell_enabled: false,
                top: 0,
                display: None,
                builds: 0,
            });
            true
        });
        if ok {
            self.host.open_trade_screen();
            self.build_list();
        }
        ok
    }

    /// Rev 14 §10 "The selection when the list is built": the list is built (cleared and filled from the shop's current
    /// stock) at the opening, after every purchase and sale and when a player's manipulation changes; every build ends
    /// by selecting line 0 exactly as a click on it does (red line, `bsValue`, Buy when affordable, the display box,
    /// the list scrolled to its top). An empty list selects nothing.
    fn build_list(&self) {
        let Some(t) = self.trade() else { return };
        let first = self
            .shop(t.keeper)
            .and_then(|s| s.listed().first().copied());
        self.with(|s| {
            if let Some(t) = s.trade.as_mut() {
                t.top = 0;
                t.builds += 1;
            }
        });
        match first {
            Some(entry) => {
                self.select_entry(entry);
            }
            None => {
                self.clear_selection();
                self.with(|s| {
                    if let Some(t) = s.trade.as_mut() {
                        t.red_entry = None;
                    }
                });
            }
        }
    }

    /// Rev 14 §10: the manipulation (customer stat M, §1) of a player character changed while a shop is open: the
    /// controlled character becomes the customer again and the list is built with the prices of the new M.
    pub fn manipulation_changed(&self, actor: Guid) {
        if !self.trade_open() || !self.host.is_player_character(actor) {
            return;
        }
        let customer = self.host.controlled();
        self.with(|s| {
            if let Some(t) = s.trade.as_mut() {
                t.customer = customer;
                let keeper = t.keeper;
                if let Some(shop) = s.shops.iter_mut().find(|x| x.keeper == keeper) {
                    shop.customer = Some(customer);
                }
            }
        });
        self.build_list();
    }

    /// `messages seq` §6.1 on a network game's host: a client customer's shop session: the keeper's shop takes
    /// the call's flags, owner and customer (its trade screen is the client's). The shop's flags word before, `None`
    /// when the keeper has no shop or it has a customer.
    pub fn open_remote_trade(
        &self,
        owner: InstanceId,
        keeper: Guid,
        customer: Guid,
        flags: i32,
    ) -> Option<i32> {
        self.with(|s| {
            let shop = s.shops.iter_mut().find(|x| x.keeper == keeper)?;
            if shop.customer.is_some() {
                return None;
            }
            let before = shop.flags;
            shop.flags = flags;
            shop.owner = owner;
            shop.customer = Some(customer);
            Some(before)
        })
    }

    /// The end of a client customer's shop session on the host: the shop
    /// forgets its customer; with WANTFEEDBACK the owner gets `buysellended(true)`.
    pub fn close_remote_trade(&self, keeper: Guid) {
        let shop = self.with(|s| {
            let shop = s.shops.iter_mut().find(|x| x.keeper == keeper)?;
            shop.customer = None;
            Some((shop.owner, shop.flags))
        });
        if let Some((owner, flags)) = shop
            && flags & WANTFEEDBACK != 0
        {
            self.host.buysell_ended(owner, true);
        }
    }

    /// A client sets the copies left of a shop's first entries from the host's `0x42`: an
    /// entry set to 0 with an offer and a limited count loses its offer.
    pub fn set_shop_left(&self, keeper: Guid, left: &[i8]) {
        self.with(|s| {
            let Some(shop) = s.shops.iter_mut().find(|x| x.keeper == keeper) else {
                return;
            };
            for (e, &n) in shop.entries.iter_mut().zip(left) {
                e.left = u32::try_from(n).unwrap_or(0);
                if e.left == 0 && e.copies != 0 {
                    e.offer = None;
                }
            }
        });
    }

    /// Whether the trade screen is open.
    pub fn trade_open(&self) -> bool {
        self.with(|s| s.trade.is_some())
    }

    /// A copy of the trade screen state.
    pub fn trade(&self) -> Option<Trade> {
        self.with(|s| s.trade.clone())
    }

    /// What the screen shows now.
    pub fn trade_view(&self) -> Option<TradeView> {
        let t = self.trade()?;
        let shop = self.shop(t.keeper)?;
        let money = self.money();
        let lines = shop
            .listed()
            .into_iter()
            .filter_map(|entry| {
                let offer = shop.entries[entry].offer.as_ref()?;
                let price = self.offer_price(t.keeper, entry, t.customer)?;
                let mut text = self.host.text(offer.rolled.template.shown_key());
                text.extend_from_slice(format!(" ({price})").as_bytes());
                Some(TradeLine {
                    entry,
                    text,
                    price,
                    affordable: price <= money,
                    red: t.red_entry == Some(entry),
                })
            })
            .collect();
        Some(TradeView {
            title: self.host.text(&shop.title_key),
            lines,
            top: t.top,
            value: t.value,
            buy_enabled: t.buy_enabled,
            sell_enabled: t.sell_enabled,
            display: t.display,
        })
    }

    /// Every selection change first clears the selection and disables both buttons.
    fn clear_selection(&self) {
        self.with(|s| {
            if let Some(t) = s.trade.as_mut() {
                t.selection = Selection::None;
                t.value = None;
                t.buy_enabled = false;
                t.sell_enabled = false;
                t.display = None;
            }
        });
    }

    /// Select a stock entry (by stock index): red line, price in `bsValue`, Buy enabled when affordable.
    fn select_entry(&self, entry: usize) -> bool {
        let Some(t) = self.trade() else {
            return false;
        };
        self.clear_selection();
        let Some(price) = self.offer_price(t.keeper, entry, t.customer) else {
            return false;
        };
        let template = self.shop(t.keeper).and_then(|s| {
            s.entries[entry]
                .offer
                .as_ref()
                .map(|o| o.rolled.template.name.clone())
        });
        let affordable = price <= self.money();
        self.with(|s| {
            if let Some(t) = s.trade.as_mut() {
                t.selection = Selection::Line(entry);
                t.red_entry = Some(entry);
                t.value = Some((price, !affordable));
                t.buy_enabled = affordable;
                t.display = template;
            }
        });
        true
    }

    /// A click on list line `line` (0-based among the listed entries).
    pub fn trade_click_line(&self, line: usize) -> bool {
        let Some(t) = self.trade() else {
            return false;
        };
        let Some(entry) = self
            .shop(t.keeper)
            .and_then(|s| s.listed().get(line).copied())
        else {
            return false;
        };
        self.select_entry(entry)
    }

    /// A click on an inventory icon while the screen is open: select the item for a sale, or flash the
    /// negative cursor when the shop refuses it.
    pub(super) fn trade_select_item(&self, item: Guid) -> bool {
        let Some(t) = self.trade() else {
            return false;
        };
        self.clear_selection();
        if !self.shop_accepts(t.keeper, item, t.customer) {
            self.host.negative();
            return false;
        }
        let Some(price) = self.item_price(t.keeper, item, t.customer) else {
            return false;
        };
        let template = self.item(item).map(|i| i.template.name);
        self.with(|s| {
            if let Some(t) = s.trade.as_mut() {
                t.selection = Selection::Item(item);
                t.value = Some((price, false));
                t.sell_enabled = true;
                t.display = template;
            }
        });
        true
    }

    /// `bsBuyButton`: buy the selected line when the button is enabled; then the list is rebuilt and the
    /// same line selected again when it still holds the same offer (rev 5: the screen scrolls the list by the
    /// select-line rule of `menus` §5.5). Whether something was bought.
    pub fn trade_buy(&self) -> bool {
        let Some(t) = self.trade() else {
            return false;
        };
        let Selection::Line(entry) = t.selection else {
            return false;
        };
        if !t.buy_enabled {
            return false;
        }
        if self.host.net_trade(0, entry as u32) {
            return false;
        }
        self.trade_apply_buy(entry)
    }

    /// The purchase of the open trade screen's entry (`bsBuyButton`, or a network game's client applying the host's
    /// answer, `messages seq` §6.2): bought, the list rebuilt and the line selected again. Whether something
    /// was bought.
    pub fn trade_apply_buy(&self, entry: usize) -> bool {
        let Some(t) = self.trade() else {
            return false;
        };
        let bought = self.buy(t.keeper, entry, t.customer).is_ok();
        if bought {
            // Rev 14: the list is built (line 0 selected), then the bought line is selected again when it still holds
            // the same offer; else the selection is dropped while line 0 stays drawn red, with `bsValue` and the
            // display box empty and both buttons disabled.
            self.build_list();
            let exists = self
                .shop(t.keeper)
                .is_some_and(|s| s.entries[entry].offer.is_some());
            if exists {
                self.select_entry(entry);
            } else {
                self.clear_selection();
            }
        }
        bought
    }

    /// `bsSellButton`: sell the selected item; the price, `None` when nothing was sold.
    pub fn trade_sell(&self) -> Option<i32> {
        let t = self.trade()?;
        let Selection::Item(item) = t.selection else {
            return None;
        };
        if !t.sell_enabled {
            return None;
        }
        if self.host.net_trade(1, item as u32) {
            return None;
        }
        self.trade_apply_sell(item)
    }

    /// The sale of an item at the open trade screen (`bsSellButton`, or a network game's client applying the host's
    /// answer); the price, `None` when nothing was sold.
    pub fn trade_apply_sell(&self, item: Guid) -> Option<i32> {
        let t = self.trade()?;
        let price = self.sell(t.keeper, item, t.customer)?;
        // Rev 14: the list is built after a sale; line 0 stays selected.
        self.build_list();
        Some(price)
    }

    /// The scroll bar: the list's first shown line.
    pub fn trade_scroll(&self, top: usize) {
        self.with(|s| {
            if let Some(t) = s.trade.as_mut() {
                t.top = top;
            }
        });
    }

    /// Close the trade screen (Done, ESCAPE, a pane reset; §9.8): the shop forgets its customer and, with
    /// WANTFEEDBACK, the owner gets `buysellended(true)`.
    pub fn trade_close(&self) {
        let Some(t) = self.with(|s| s.trade.take()) else {
            return;
        };
        // `messages seq` §6.2: a client's close of the host's shop is reported (sub-kind 2).
        self.host.net_trade(2, 0);
        let shop = self.with(|s| {
            let shop = s.shops.iter_mut().find(|x| x.keeper == t.keeper)?;
            shop.customer = None;
            Some((shop.owner, shop.flags))
        });
        self.host.close_trade_screen();
        if let Some((owner, flags)) = shop
            && flags & WANTFEEDBACK != 0
        {
            self.host.buysell_ended(owner, true);
        }
    }
}
