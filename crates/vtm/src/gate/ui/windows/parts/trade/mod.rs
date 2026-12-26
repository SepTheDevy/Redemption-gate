//! Buying and selling, for the whole party at once. A shop is a scene of the
//! game and not an old window: this one opens while a merchant is there, and
//! closing it takes leave of him the way the old window did.
use super::*;
use crate::gate::{
    Action,
    inventory::{Item, forge::Quality},
    prague::Visit,
    transfer::{Cell, Holder, Pick},
    ui::{
        gesture::{DOUBLE, Ms},
        spot::{self, Grid, Point},
    },
};

mod deal;
mod draw;
pub(in crate::gate) use draw::{columns, show};

pub const READY: bool = true;
const WIN: Win = Win::Trade;
/// `Button::Other` of this window: the faces, the sides and the wares.
const FACE: u16 = 6200;
/// The one face of a window too low for the row of them.
const NEXT: u16 = 6209;
const SIDE: u16 = 6210;
const WARE: u16 = 6220;

/// What one side of the window shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Side {
    #[default]
    Yours,
    Goods,
    Ammunition,
    Back,
}
const SIDES: [Side; 4] = [Side::Yours, Side::Goods, Side::Ammunition, Side::Back];

#[derive(Default)]
pub struct State {
    /// The merchant whose window was opened.
    shop: Option<Visit>,
    /// His name and his place.
    title: String,
    ammo: bool,
    /// Another large window stands where this one belongs.
    displaced: bool,
    side: Side,
    wares: Wares,
    /// The last click that traded, and the sale it made if more of the
    /// stack is left. A second one right after it must not hit whatever has
    /// moved under the pointer.
    last: Option<(Ms, Point, Grid, spot::Key, Option<usize>)>,
}
impl State {
    /// How many of the things the button would sell are this member's.
    pub(in crate::gate) fn wares_of(&self, who: Person) -> usize {
        self.wares.list.iter().filter(|w| w.owner == who).count()
    }
}
/// What is marked as ware and what it brings, summed by the rules.
#[derive(Default)]
struct Wares {
    turn: u32,
    list: Vec<Ware>,
    coins: u32,
}
struct Ware {
    owner: Person,
    pick: Pick,
    item: Item,
    n: u16,
    coins: u16,
    quality: Option<Quality>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Who buys and carries from now on.
    Buyer(Person),
    /// Sell one of the wares shown in the middle.
    SellWare(u16),
}
pub(in crate::gate) fn run(g: &mut Gate, h: &Handle, d: Deed) {
    match d {
        Deed::Buyer(p) => {
            g.ui.windows.viewed = Some(p);
            g.items.taker = None;
            g.items.folded.retain(|f| *f != (WIN, Grid::Bag(p)));
            g.items.stale();
        }
        Deed::SellWare(k) => {
            let wares = &g.ui.screen.windows.trade.wares;
            let Some(w) = wares.list.get(usize::from(k)) else {
                return;
            };
            let list = [(w.owner, w.pick)];
            // Why it does not work is in the note.
            let _ = g.sell(h, &list);
            g.items.stale();
        }
    }
}

pub struct Own;
impl Page for Own {
    fn watch(&self, g: &mut Gate, h: &Handle) {
        let now = g.ui.wire.now;
        let Some(v) = g.story.shop.filter(|_| super::scene(g)) else {
            if g.ui.screen.windows.trade.shop.take().is_some() {
                g.ui.windows.close(WIN, now);
            }
            return;
        };
        if g.ui.screen.windows.trade.shop != Some(v) {
            let title = g.shop_name().split('/').map(str::trim);
            let title = title.collect::<Vec<_>>().join(", ");
            let state = &mut g.ui.screen.windows.trade;
            *state = State {
                shop: Some(v),
                title,
                ammo: g.story.market_ammo,
                ..State::default()
            };
            g.campaign.one_purse();
            g.items.taker = None;
            g.items.stale();
            g.ui.windows.show(WIN, 0, now);
            return;
        }
        if g.ui.screen.windows.trade.ammo != g.story.market_ammo {
            g.ui.screen.windows.trade.ammo = g.story.market_ammo;
            g.items.stale();
        }
        if g.ui.windows.open(WIN) {
            g.ui.screen.windows.trade.displaced = false;
            return;
        }
        let covered = g.ui.windows.drawn().iter();
        if covered.filter(|w| w.dies.is_none()).any(|w| w.win.large()) {
            g.ui.screen.windows.trade.displaced = true;
        } else if g.ui.screen.windows.trade.displaced {
            g.ui.windows.show(WIN, 0, now);
        } else {
            // The player closed it: leave the shop, once.
            g.ui.screen.windows.trade.shop = None;
            g.trade(h, v, Action::Close);
        }
    }

    fn look(&self, g: &mut Gate, s: &mut view::State, _: &Windows) {
        let wares = &mut s.windows.trade.wares;
        if wares.turn != g.items.turn {
            *wares = g.trade_wares();
            wares.turn = g.items.turn;
        }
    }

    fn touch(&self, g: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
        let (Id::Button(Button::Other(n)), Kind::Click(clicks)) = (t.id, t.kind) else {
            return vec![];
        };
        let deed = |d| vec![Does::Order(Order::Deed(super::Deed::Trade(d)))];
        match n {
            NEXT => deed(Deed::Buyer(g.next_buyer())),
            FACE..SIDE => {
                let people = g.campaign.people();
                let who = people.get(usize::from(n - FACE));
                who.map_or_else(Vec::new, |&p| deed(Deed::Buyer(p)))
            }
            SIDE..WARE => {
                let Some(&side) = SIDES.get(usize::from(n - SIDE)) else {
                    return vec![];
                };
                s.windows.trade.side = side;
                let page = matches!(side, Side::Goods | Side::Ammunition)
                    && g.trade_market()
                    && (side == Side::Ammunition) != g.story.market_ammo;
                match page {
                    true => vec![Does::Act(Action::MarketPage)],
                    false => vec![],
                }
            }
            // The second click of a double click sells no second pile.
            _ if clicks > 1 => vec![],
            _ => deed(Deed::SellWare(n - WARE)),
        }
    }

    fn tip(&self, g: &Gate, s: &view::State, id: Id, long: bool) -> Option<Tip> {
        let Id::Button(Button::Other(n)) = id else {
            return None;
        };
        match n {
            NEXT => Some(g.next_buyer_tip()),
            FACE..SIDE => {
                let who = *g.campaign.people().get(usize::from(n - FACE))?;
                Some(g.buyer_tip(who))
            }
            WARE.. => {
                let ware = s.windows.trade.wares.list.get(usize::from(n - WARE))?;
                g.ware_tip(ware, long)
            }
            _ => None,
        }
    }
}
