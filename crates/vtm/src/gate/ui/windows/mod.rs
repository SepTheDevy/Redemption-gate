//! The windows full of things. Everything they share is here: the grids, their
//! tooltip and menu, the item card, the keys, and what a gesture does with
//! things. Rules, prices and the save are asked of `transfer.rs`.
//!
//! A window gives its `Deal`s to `Gate::items_frame` before it is drawn and
//! draws the lists of the `Items`. Every event goes to `Gate::items_do`.
use super::{
    Ui,
    flow::{Out, Verb},
    gesture::Ms,
    look::Say,
    pick::Picked,
    spot::{self, Grid, Id},
    tip::Tone,
    window::Win,
};
use crate::{gate::*, live::Handle};
use inventory::{Item, Slot};
use party::Person;
use std::cell::RefCell;
use transfer::{Cell, Filter, Fitting, Holder, Pick, Price, Sold, Tags};

pub mod card;
mod card_paint;
pub mod crowd;
mod deeds;
mod drops;
pub mod grid;
mod host;
pub mod item_keys;
mod item_menu;
mod item_tip;
pub mod kinds;
pub mod paint;
pub mod parts;
mod split;
#[cfg(test)]
mod tests;

pub use grid::{Deal, HEAD, List, VOID};

/// What the shown lists were made from. They are made again only when one of
/// these changes, not in every picture.
#[derive(PartialEq)]
struct Stamp {
    deals: Vec<Deal>,
    words: Vec<(spot::Field, String)>,
    filters: [Filter; 2],
    folded: Vec<(Win, Grid)>,
    kept: transfer::Kept,
    tags: Tags,
    sold: Vec<Sold>,
    shop: Option<prague::Visit>,
    near: Vec<(u32, usize, bool)>,
    who: Person,
}

/// A place on the floor within reach.
struct Near {
    n: u32,
    place: transfer::Place,
    /// Metres from the leader.
    far: f32,
}

/// A batch that waits for a yes.
#[derive(Clone, Debug, PartialEq)]
struct Wish {
    list: Vec<Pick>,
    from: Holder,
    to: Holder,
    /// The place on the figure that it comes from.
    off: Option<Slot>,
}

/// What the item windows remember between two pictures. Nothing of it is saved.
#[derive(Default)]
pub struct Items {
    pub lists: Vec<List>,
    /// Every place seen on this level. `Grid::Found(n)` is the n-th of them.
    known: Vec<Holder>,
    near: Vec<Near>,
    /// Where the leader stood when the floor was last looked over.
    looked: Option<Pos>,
    /// For our things and for those of the others.
    filters: [Filter; 2],
    folded: Vec<(Win, Grid)>,
    /// The cell the arrow keys are on, and its place in the list.
    pub frame: Option<(Grid, spot::Key)>,
    framed: usize,
    who: Option<Person>,
    stamp: Option<Stamp>,
    fitting: Option<Fitting>,
    /// The next list and cell to be compared with the worn piece.
    weighed: [usize; 2],
    pub card: Option<card::Card>,
    /// Who gets what is taken or bought. None is the person shown.
    pub taker: Option<Person>,
    /// Counts the times the lists were made again.
    turn: u32,
    wish: Option<Wish>,
    /// The test window lies in the place of the party.
    pub crowd: bool,
    /// The last tooltip, asked for many times and made once.
    told: RefCell<Option<item_tip::Told>>,
    /// The last answer that no line of the log repeats.
    said: Option<(String, Say)>,
}
impl Items {
    pub(super) fn first_site(&self) -> Option<usize> {
        self.near.iter().find_map(|n| match n.place.from {
            Holder::Site(k) => Some(k),
            _ => None,
        })
    }

    pub fn list(&self, grid: Grid) -> Option<&List> {
        self.lists.iter().find(|l| l.deal.grid == grid)
    }
    /// The grids of one pane of a window, top to bottom.
    pub fn pane(&self, win: Win, pane: u8) -> Vec<&List> {
        let own = |l: &&List| l.deal.win == win && l.deal.pane == pane;
        self.lists.iter().filter(own).collect()
    }
    pub fn filter(&self, grid: Grid) -> Filter {
        self.filters[side(grid)]
    }
    /// Whose bag, figures and comparison are meant.
    pub fn who(&self) -> Option<Person> {
        self.who
    }
    fn mine(&self, grid: Grid) -> bool {
        let who = self.who;
        matches!(grid, Grid::Bag(p) | Grid::Worn(p) if Some(p) == who)
    }
    /// Name and distance of a place on the floor.
    pub fn found_place(&self, n: u32) -> Option<(&'static str, f32)> {
        let near = self.near.iter().find(|p| p.n == n)?;
        Some((near.place.name, near.far))
    }
    /// The bags or the floor changed: look again.
    fn stale(&mut self) {
        (self.stamp, self.looked) = (None, None);
        *self.told.borrow_mut() = None;
    }
}
/// Our things and theirs have a filter each.
fn side(grid: Grid) -> usize {
    match grid {
        Grid::Bag(_) | Grid::Worn(_) | Grid::Goods => 0,
        _ => 1,
    }
}

/// The search field for a grid. A window with our things and theirs has one on
/// each side, any other has one for all it shows.
fn searched_by(deals: &[Deal], win: Win, grid: Grid) -> spot::Field {
    let ours = |d: &Deal| d.win == win && side(d.grid) == 0;
    match side(grid) == 1 && deals.iter().any(ours) {
        true => spot::Field::Theirs(win),
        false => spot::Field::Search(win),
    }
}

/// Tenths of a kilogram as the player reads them: 8.2, or 30.
pub fn kilos(tenths: u32) -> String {
    match tenths % 10 {
        0 => (tenths / 10).to_string(),
        n => format!("{}.{n}", tenths / 10),
    }
}
/// Name and frame colour of a thing follow its workmanship.
pub fn tone(c: &Cell) -> Tone {
    tone_of(c.piece.map(|p| p.quality))
}
pub fn tone_of(q: Option<inventory::forge::Quality>) -> Tone {
    use inventory::forge::Quality::*;
    match q {
        Some(Fine) => Tone::Fine,
        Some(Rare) => Tone::Rare,
        Some(Epic) => Tone::Epic,
        Some(Relic) => Tone::Relic,
        _ => Tone::Common,
    }
}

/// A sold thing is named by what it is, so that the row may close up.
fn sold_key(all: &[Sold], k: usize) -> spot::Key {
    let s = &all[k];
    if let Some(p) = s.piece {
        return spot::Key::Exact(p.mark);
    }
    let same = all[..k].iter().filter(|o| *o == s).count() as u64;
    let parts = [(s.item as u64, 16), (s.n.into(), 16), (s.coins.into(), 16)];
    let name = parts.iter().fold(s.owner as u64, |a, p| a << p.1 | p.0);
    spot::Key::Exact(1 << 63 | same.min(0xff) << 54 | name & ((1 << 54) - 1))
}

impl Gate {
    /// Once per picture, before the windows are drawn. `deals` are the grids of
    /// all open windows, the front window last.
    pub(in crate::gate) fn items_frame(&mut self, ui: &mut Ui, deals: &[Deal], now: Ms) {
        let here = |p: &Person| self.campaign.bag_of(*p).is_some();
        let who = ui.windows.viewed.filter(here);
        let who = who.unwrap_or(self.campaign.party.lead);
        self.items.who = Some(who);
        if deals.is_empty() {
            // The next window starts without a filter.
            self.items.filters = Default::default();
            (self.items.frame, ui.led) = (None, None);
            if ui.windows.drawn().is_empty() {
                // Without a window the interface costs nothing.
                self.items.lists.clear();
                (self.items.stamp, self.items.card) = (None, None);
                return;
            }
        }
        // A new thing keeps its dot until the pointer has been on it.
        let hot = ui.hot.filter(|h| now.saturating_sub(h.1) > 150);
        if let Some(s) = hot.and_then(|h| ui.spot(h.0))
            && matches!(s.id, Id::Cell(..) | Id::Worn(..))
            && let Some(key) = s.key
            && self.campaign.tags.unseen(key)
        {
            self.mark_seen(key);
        }
        let words = ui.searches.iter().map(|(f, e)| (*f, e.text()));
        self.fill_desk(deals, words.collect(), who);
        self.keep_frame(ui);
        self.card_frame(ui, now);
        self.weigh_up();
    }

    /// Where the framed thing was taken away, the next one takes its place:
    /// the keys go on from there.
    fn keep_frame(&mut self, ui: &mut Ui) {
        let Some((grid, key)) = self.items.frame else {
            return;
        };
        let shown = self.items.list(grid).map_or(&[][..], List::shown);
        match shown.iter().position(|k| *k == key) {
            Some(n) => self.items.framed = n,
            None => {
                let n = self.items.framed.min(shown.len().saturating_sub(1));
                self.items.frame = shown.get(n).map(|k| (grid, *k));
                if ui.led.is_some() {
                    ui.led = self.items.frame;
                }
            }
        }
    }

    fn fill_desk(&mut self, deals: &[Deal], words: Vec<(spot::Field, String)>, who: Person) {
        // The front window comes first where two show the same bag.
        let mut own: Vec<Deal> = Vec::new();
        for d in deals.iter().rev() {
            if !own.iter().any(|o| o.grid == d.grid) {
                own.push(*d);
            }
        }
        own.reverse();
        let near = self.items.near.iter();
        let near = near.map(|n| (n.n, n.place.goods.len(), n.place.closed));
        let near = near.collect();
        let sold = self.sold_here();
        if let Some(s) = &self.items.stamp
            && s.near == near
            && s.deals == own
            && s.words == words
            && s.filters == self.items.filters
            && s.folded == self.items.folded
            && s.shop == self.story.shop
            && s.who == who
            && s.sold == sold
            && s.tags == self.campaign.tags
            && s.kept.same(&self.campaign)
        {
            return;
        }
        let stamp = Stamp {
            sold: sold.to_vec(),
            kept: transfer::Kept::of(&self.campaign),
            tags: self.campaign.tags.clone(),
            shop: self.story.shop,
            deals: own,
            words,
            filters: self.items.filters,
            folded: self.items.folded.clone(),
            near,
            who,
        };
        let lists = stamp.deals.iter().filter_map(|&d| self.fill(d, &stamp));
        let mut lists: Vec<List> = lists.collect();
        if self.items.stamp.as_ref().is_some_and(|s| s.who == who) {
            for l in &mut lists {
                if let Some(old) = self.items.list(l.deal.grid) {
                    l.remember(old);
                }
            }
        }
        self.items.lists = lists;
        self.items.fitting = Fitting::new(&self.campaign, who);
        self.items.stamp = Some(stamp);
        self.items.weighed = [0; 2];
        self.items.turn = self.items.turn.wrapping_add(1);
        *self.items.told.borrow_mut() = None;
    }
    fn fill(&self, deal: Deal, stamp: &Stamp) -> Option<List> {
        let from = self.items_holder(deal.grid)?;
        let mut closed = false;
        let mut keyed: Vec<(spot::Key, Cell)> = match deal.grid {
            Grid::Trader => {
                let mut goods = self.trade_goods();
                transfer::sort(&mut goods, self.campaign.tags.sort);
                let key = |c: Cell| (spot::Key::Kind(c.item), c);
                goods.into_iter().map(key).collect()
            }
            Grid::Sold => {
                let all = self.sold_here();
                let cell = |(k, s): (usize, &Sold)| (sold_key(all, k), self.sold_cell(s));
                all.iter().enumerate().map(cell).rev().collect()
            }
            Grid::Found(n) => {
                let near = self.items.near.iter().find(|p| p.n == n)?;
                closed = near.place.closed;
                let mut goods = near.place.goods.clone();
                transfer::sort(&mut goods, self.campaign.tags.sort);
                goods.into_iter().map(|c| (c.key(), c)).collect()
            }
            _ => {
                let all = self.campaign.grid(from, Filter::All, "");
                all.into_iter().map(|c| (c.key(), c)).collect()
            }
        };
        let things = keyed.len();
        let weight = keyed.iter().map(|c| c.1.weight()).sum();
        let worth = keyed.iter().map(|c| c.1.value()).sum();
        let filter = self.items.filters[side(deal.grid)];
        let field = searched_by(&stamp.deals, deal.win, deal.grid);
        let words = stamp.words.iter().find(|w| w.0 == field);
        let words = words.map_or("", |w| w.1.trim());
        let fits = |c: &Cell| filter.shows(c.item) && c.found(words);
        let mut dim = Vec::new();
        if deal.pale {
            dim = keyed.iter().map(|c| !fits(&c.1)).collect();
        } else {
            keyed.retain(|c| fits(&c.1));
        }
        let (keys, cells): (Vec<_>, Vec<Cell>) = keyed.into_iter().unzip();
        Some(List {
            folded: deal.head && stamp.folded.contains(&(deal.win, deal.grid)),
            deal,
            from,
            arrows: vec![None; cells.len()],
            cells,
            keys,
            dim,
            things,
            weight,
            worth,
            closed,
        })
    }
    fn sold_cell(&self, s: &Sold) -> Cell {
        let pick = match s.piece {
            Some(p) => Pick::Exact(p.mark),
            None => Pick::Kind(s.item, s.n),
        };
        Cell {
            // What it costs to have it back is what was paid for it.
            price: Some(Price {
                coins: s.coins.into(),
                lot: s.n.max(1).into(),
            }),
            favourite: false,
            ware: false,
            new: false,
            ..self.campaign.cell(pick, s.item, s.piece, false)
        }
    }
    /// A few arrows per picture, so that a full chest opens at once.
    fn weigh_up(&mut self) {
        const EACH: usize = 12;
        let items = &self.items;
        let Some(f) = &items.fitting else { return };
        let ([mut k, mut n], mut tried, mut new) = (items.weighed, 0, Vec::new());
        while let Some(l) = items.lists.get(k).filter(|_| tried < EACH) {
            let Some(c) = l.cells.get(n) else {
                (k, n) = (k + 1, 0);
                continue;
            };
            let mine = items.mine(l.deal.grid);
            let better = if c.item.slot().is_none() || mine && c.worn {
                None
            } else {
                tried += 1;
                f.try_on(self, c, mine).and_then(|t| t.better())
            };
            new.push((k, n, better));
            n += 1;
        }
        self.items.weighed = [k, n];
        for (k, n, better) in new {
            let list = self.items.lists.get_mut(k);
            if let Some(a) = list.and_then(|l| l.arrows.get_mut(n)) {
                *a = better;
            }
        }
    }

    /// The places on the floor within reach, as deals for a window, and as
    /// `Items::places` for their headings. Looks around again only when the
    /// leader has moved or things have changed.
    pub(in crate::gate) fn loot_deals(&mut self, win: Win) -> Vec<Deal> {
        let here = self.hero().at;
        let still = |at: &Pos| distance(*at, here) < 0.25 * METRE;
        if !self.items.looked.as_ref().is_some_and(still) {
            let old: Vec<u32> = self.items.near.iter().map(|n| n.n).collect();
            let mut near: Vec<Near> = Vec::new();
            for place in self.loot_places() {
                let known = &mut self.items.known;
                let n = known.iter().position(|h| *h == place.from);
                let n = n.unwrap_or_else(|| {
                    known.push(place.from);
                    known.len() - 1
                });
                let at = match place.from {
                    Holder::Ground(at) => Some(at),
                    Holder::Site(k) => self.sites.get(k).map(|s| s.at),
                    _ => None,
                };
                let far = at.map_or(0., |at| distance(at, here) / METRE);
                near.push(Near {
                    n: n as u32,
                    place,
                    far,
                });
            }
            // What was shown keeps its place while the window is open.
            near.sort_by_key(|p| old.iter().position(|&n| n == p.n).unwrap_or(usize::MAX));
            self.items.near = near;
            self.items.looked = Some(here);
        }
        let near = self.items.near.iter();
        near.map(|p| Deal::found(win, p.n)).collect()
    }
    /// A new level has other chests.
    pub(in crate::gate) fn forget_loot(&mut self) {
        self.items.known.clear();
        self.items.near.clear();
        self.items.stale();
    }

    /// Who has the things of a grid.
    pub(in crate::gate) fn items_holder(&self, grid: Grid) -> Option<Holder> {
        match grid {
            Grid::Bag(p) | Grid::Worn(p) => {
                self.campaign.bag_of(p)?;
                Some(Holder::Person(p))
            }
            Grid::Storage => Some(Holder::Storage),
            Grid::Found(n) => self.items.known.get(n as usize).copied(),
            Grid::Trader | Grid::Sold => self.story.shop.map(Holder::Merchant),
            Grid::Goods => None,
        }
    }
    /// The thing worn at a place, by its own mark if it has one.
    pub(in crate::gate) fn items_worn(&self, p: Person, s: Slot) -> Option<spot::Key> {
        let b = self.campaign.bag_of(p)?;
        let second = s == Slot::Off && b.dual;
        // The knife in the other hand is not marked as worn.
        let knife = |p: &&inventory::Piece| p.item == Item::Dagger && !p.worn && p.in_use(b);
        if let Some(own) = second.then(|| b.pieces.0.iter().find(knife)).flatten() {
            return Some(spot::Key::Exact(own.mark));
        }
        let i = b.get(s).or(second.then_some(Item::Dagger))?;
        let own = b.pieces.0.iter().find(|p| p.item == i && p.worn);
        Some(own.map_or(spot::Key::Kind(i), |p| spot::Key::Exact(p.mark)))
    }
    /// `flow::Game::order` for the grids of the item windows.
    pub(in crate::gate) fn items_order(&self, grid: Grid) -> Vec<spot::Key> {
        if let Grid::Worn(p) = grid {
            let own = Slot::ALL.iter().filter_map(|&s| self.items_worn(p, s));
            return own.collect();
        }
        let list = self.items.list(grid);
        list.map_or(Vec::new(), |l| l.shown().to_vec())
    }
    /// `flow::Game::equipped`.
    pub(in crate::gate) fn items_equipped(&self, grid: Grid, key: spot::Key) -> bool {
        matches!(grid, Grid::Bag(_)) && self.items_cell(grid, key).is_some_and(|c| c.worn)
    }
    /// `flow::Game::found`: without what a search only dims.
    pub(in crate::gate) fn items_found(&self, grid: Grid) -> Vec<spot::Key> {
        let all = self.items_order(grid);
        let Some(l) = self.items.list(grid) else {
            return all;
        };
        let clear = |(n, k)| (!l.dimmed(n)).then_some(k);
        all.into_iter().enumerate().filter_map(clear).collect()
    }
    /// How many can be asked for with the question for a number.
    pub(in crate::gate) fn items_count(&self, grid: Grid, key: spot::Key) -> u16 {
        let Some(cell) = self.items_cell(grid, key) else {
            return 0;
        };
        match grid {
            // A stack in a chest goes as a whole.
            Grid::Found(n) => match self.items.known.get(n as usize) {
                Some(Holder::Ground(_)) => cell.n,
                _ => 1,
            },
            Grid::Trader => self.lots(cell.item),
            Grid::Sold | Grid::Worn(_) => 1,
            _ => cell.n,
        }
    }
    /// The thing behind a key, also when it is worn and in no list.
    pub(in crate::gate) fn items_cell(&self, grid: Grid, key: spot::Key) -> Option<Cell> {
        if let Some(c) = self.items.list(grid).and_then(|l| l.find(key)) {
            return Some(c.clone());
        }
        let c = &self.campaign;
        let (from, bag) = match grid {
            Grid::Bag(p) | Grid::Worn(p) => (Holder::Person(p), Some(c.bag_of(p)?)),
            Grid::Storage => (Holder::Storage, None),
            _ => return None,
        };
        match key {
            spot::Key::Exact(m) => {
                let own = c.exact(from, m)?;
                let used = bag.is_some_and(|b| own.in_use(b));
                Some(c.cell(Pick::Exact(m), own.item, Some(own), used))
            }
            spot::Key::Kind(i) => {
                let own = c.pieces_in(from).iter().filter(|p| p.item == i).count();
                let n = c.count_in(from, i).saturating_sub(own as u16);
                // On the figure there is one of it.
                let n = match grid {
                    Grid::Worn(_) => n.min(1),
                    _ => n,
                };
                let worn = bag.is_some_and(|b| b.in_use(i));
                (n > 0).then(|| c.cell(Pick::Kind(i, n), i, None, worn))
            }
        }
    }
    /// What the selected things are for `transfer.rs`: whole stacks, except
    /// that only the worn one of a kind leaves a worn place.
    fn picks(&self, picked: &Picked) -> Vec<Pick> {
        let Some(grid) = picked.grid else {
            return Vec::new();
        };
        let cells = picked.keys.iter().map(|&k| self.items_cell(grid, k));
        cells
            .flatten()
            .map(|c| match (grid, c.pick) {
                (Grid::Worn(_), Pick::Kind(i, _)) => Pick::Kind(i, 1),
                (_, pick) => pick,
            })
            .collect()
    }
}
