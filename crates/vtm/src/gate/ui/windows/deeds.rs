//! What an event does with things. Everything ends in `transfer.rs`: one batch,
//! one save, one line of text.
use super::drops::Goal;
use super::*;
use crate::gate::ui::{
    ask::{Ask, Reply, Then},
    carry::Load,
    flow::{Order, Part},
    gesture::{Kind, Mods, Touch},
    menu::{Does, Line},
    spot::{Button, List as Rows},
};
use transfer::{Halt, Sort};

/// `Button::Other` of the item windows, and the question before a favourite
/// is dropped.
pub const SORT: u16 = 0x4000;
pub const TAKE_OUT: u16 = 0x4010;
pub const SET_IN: u16 = 0x4100;
const WISH: u16 = 0x4001;
const GONE: &str = "That is no longer there.";
const ONE: &str = "Pick one item.";

impl Gate {
    /// Gives every event of the connection to the item windows. None means that
    /// it is not theirs. An error is said at the pointer.
    pub(in crate::gate) fn items_do(
        &mut self,
        h: &Handle,
        ui: &mut Ui,
        out: &Out,
        now: Ms,
    ) -> Option<Result<(), String>> {
        match out {
            Out::Touch(t) => self.items_touched(h, ui, t, now),
            Out::Do(Does::Order(Order::Items(verb))) => Some(self.verb(h, ui, *verb, now)),
            Out::Do(Does::Order(Order::Press(b))) => self.pressed(h, ui, *b),
            Out::Drop {
                load: Load::Items(grid),
                onto,
                count,
                ..
            } => {
                let picked = ui.picked.clone();
                let goal = self.goal(*grid, &picked, *onto)?;
                Some(match goal {
                    Ok(goal) => self.put(h, ui, *grid, &picked, goal, *count),
                    Err(why) => Err(why.into()),
                })
            }
            Out::Reply(Then::Items(Verb::Split | Verb::Sell | Verb::Buy), Reply::Number(n)) => {
                Some(self.divide(h, ui, *n))
            }
            Out::Reply(Then::Game(WISH), Reply::Yes) => {
                let w = self.items.wish.take()?;
                Some(self.shift(h, ui, w, true))
            }
            Out::Key(s) => self.item_key(h, ui, *s, now),
            _ => None,
        }
    }
    fn items_touched(
        &mut self,
        h: &Handle,
        ui: &mut Ui,
        t: &Touch,
        now: Ms,
    ) -> Option<Result<(), String>> {
        let Kind::Click(clicks) = t.kind else {
            return None;
        };
        let plain = t.mods == Mods::default();
        match t.id {
            Id::Cell(grid, HEAD) => {
                let win = self.items.list(grid)?.deal.win;
                let folded = &mut self.items.folded;
                match folded.iter().position(|f| *f == (win, grid)) {
                    Some(at) => drop(folded.remove(at)),
                    None => folded.push((win, grid)),
                }
            }
            Id::Cell(grid, n) => {
                let list = self.items.list(grid)?;
                let key = list.shown().get(usize::from(n)).copied();
                // In the loot window one click takes; the second of a double
                // click would take what moved into the cell.
                let win = list.deal.win;
                let loot = win == Win::Loot && matches!(grid, Grid::Found(_));
                self.items.frame = key.map(|k| (grid, k));
                if win == Win::Trade
                    && let Some(key) = key
                {
                    return Some(self.trade_click(h, ui, (grid, key), t, now));
                }
                if clicks == if loot { 1 } else { 2 } && plain && key.is_some() {
                    return Some(self.verb(h, ui, Verb::Main, now));
                }
            }
            // One click belongs to the window: it lists what fits there.
            Id::Worn(p, s) if clicks == 2 && plain => {
                let done = self.take_off(h, p, s);
                self.items.stale();
                return Some(done);
            }
            Id::Button(b) => return self.pressed(h, ui, b),
            Id::Row(Rows::Sockets, n) => return Some(self.socket_menu(ui, n as u16)),
            _ => return None,
        }
        Some(Ok(()))
    }
    pub(super) fn pressed(
        &mut self,
        h: &Handle,
        ui: &mut Ui,
        b: Button,
    ) -> Option<Result<(), String>> {
        let done = match b {
            Button::TakeAll => {
                let to = self.loot_home();
                let moved = self.take_all(h, to);
                ui.sounds.moved(&moved, true);
                match moved {
                    Ok(m) if m.done.is_empty() && !m.refused.is_empty() => Err(self.note.clone()),
                    moved => moved.map(drop),
                }
            }
            Button::Sell => {
                let sale = self.sell_wares(h);
                sale.and_then(|s| self.sold_any(&s))
            }
            Button::Filter(grid, k) => {
                let wish = Filter::ALL.get(usize::from(k)).copied()?;
                let now = &mut self.items.filters[side(grid)];
                // The lit one goes out with a second click.
                *now = if *now == wish { Filter::All } else { wish };
                return Some(Ok(()));
            }
            Button::Sort(_) => {
                let row = |(k, s): (usize, Sort)| {
                    let press = Order::Press(Button::Other(SORT + k as u16));
                    let mut line = Line::new(s.name(), Does::Order(press));
                    line.strong = s == self.campaign.tags.sort;
                    line
                };
                let rows = Sort::ALL.into_iter().enumerate().map(row).collect();
                ui.show_menu(Some(Id::Button(b)), "Order".into(), rows);
                return Some(Ok(()));
            }
            Button::Other(n) if (SORT..TAKE_OUT).contains(&n) => {
                let sort = *Sort::ALL.get(usize::from(n - SORT))?;
                self.set_sort(sort);
                Ok(())
            }
            Button::Other(n) if (TAKE_OUT..SET_IN).contains(&n) => {
                let own = self.items.card.as_ref().and_then(card::Card::piece);
                let own = own.ok_or_else(|| GONE.to_owned());
                own.and_then(|own| self.lift_gem(h, own, usize::from(n - TAKE_OUT)))
            }
            Button::Other(n) if n >= SET_IN => {
                let own = self.items.card.as_ref().and_then(card::Card::piece)?;
                let gem = *Item::ALL.get(usize::from(n - SET_IN))?;
                let mut from = self.gems_for(own).into_iter();
                match from.find(|g| g.0 == gem) {
                    Some((_, from)) => self.set_gem(h, own, from, gem),
                    None => Err(GONE.into()),
                }
            }
            _ => return None,
        };
        self.items.stale();
        Some(done)
    }
    /// Who gets what is taken or bought.
    pub(in crate::gate) fn items_taker(&self) -> Person {
        let with = |p: &Person| self.campaign.bag_of(*p).is_some();
        let own = self.items.taker.or(self.items.who).filter(with);
        own.unwrap_or(self.campaign.party.lead)
    }

    /// Where found things go when nobody is named: the storage when the
    /// settings say so, or the bag of who takes.
    pub(in crate::gate) fn loot_home(&self) -> Holder {
        match self.settings.taste.to_storage {
            true => Holder::Storage,
            false => self.items_taker().into(),
        }
    }
    /// What taking or buying the things of this grid means.
    pub(super) fn taking(&self, grid: Grid) -> Result<Goal, &'static str> {
        match grid {
            Grid::Found(_) => Ok(Goal::Hold(self.loot_home())),
            _ => self.hand(grid, self.items_taker()),
        }
    }

    /// A line of the menu, a key or a double-click on the picked things.
    pub(super) fn verb(
        &mut self,
        h: &Handle,
        ui: &mut Ui,
        verb: Verb,
        now: Ms,
    ) -> Result<(), String> {
        let picked = ui.picked.clone();
        let grid = picked.grid.filter(|_| !picked.keys.is_empty());
        let grid = grid.ok_or("Pick something first.")?;
        let floor = Holder::Ground(self.hero().at);
        let goal = match verb {
            Verb::Main => return self.main_deed(h, ui, grid, &picked, now),
            Verb::Wear => return self.use_or_wear(h, grid, &picked),
            Verb::Compare => {
                let [key] = picked.keys[..] else {
                    return Err(ONE.into());
                };
                let tip = self.thing_tip(grid, key, true).ok_or(GONE)?;
                let at = self.spot_of(ui, grid, key).ok_or(GONE)?;
                ui.keep_tip(tip, at, now);
                return Ok(());
            }
            Verb::Examine => {
                let [key] = picked.keys[..] else {
                    return Err(ONE.into());
                };
                self.items.card = Some(card::Card::new(grid, key));
                ui.windows.show(Win::Examine, 0, now);
                self.card_frame(ui, now);
                return Ok(());
            }
            Verb::Ware | Verb::Favourite => return self.mark_picked(&picked, verb),
            Verb::Bar => return self.set_on_bar(grid, &picked),
            Verb::Learn(path) => {
                let ([spot::Key::Kind(scroll)], Grid::Bag(p)) = (&picked.keys[..], grid) else {
                    return Err("Take it into a bag first.".into());
                };
                let done = self.read_scroll(h, p, *scroll, path.into());
                self.items.stale();
                return done;
            }
            Verb::Set(mark) => {
                let people = self.campaign.people().into_iter();
                let mut own =
                    people.filter(|&p| self.campaign.exact(Holder::Person(p), mark).is_some());
                Goal::Set(own.next().ok_or(GONE)?, mark)
            }
            Verb::Part(n, part) => {
                let goal = match part {
                    Part::Give(p) => self.hand(grid, p)?,
                    Part::Store => Goal::Hold(Holder::Storage),
                    Part::Drop => Goal::Hold(floor),
                    Part::Sell => Goal::Sell,
                };
                return self.put(h, ui, grid, &picked, goal, Some(n));
            }
            Verb::Split => return Ok(()),
            Verb::Give(p) => self.hand(grid, p)?,
            Verb::Buy if grid == Grid::Sold => Goal::Back,
            Verb::Take | Verb::Buy => self.taking(grid)?,
            Verb::Store => self.goal_of(grid, Grid::Storage)?,
            Verb::Drop => Goal::Hold(floor),
            Verb::Sell => self.goal_of(grid, Grid::Trader)?,
        };
        self.put(h, ui, grid, &picked, goal, None)
    }
    /// The most useful thing for one item: what a double-click and Enter do.
    pub(super) fn main_verb(&self, grid: Grid, cell: &Cell) -> Verb {
        let deal = self.items.list(grid).map(|l| l.deal.main);
        match deal {
            Some(Verb::Main) | None => {}
            Some(verb) => return verb,
        }
        let owner = match grid {
            Grid::Bag(p) | Grid::Worn(p) => p,
            Grid::Trader | Grid::Sold => return Verb::Buy,
            _ => return Verb::Take,
        };
        let i = cell.item;
        if i.is_stone() || i.is_scroll() {
            Verb::Examine
        } else if i.slot().is_some() || bar::USABLE.contains(&i) && self.items.who == Some(owner) {
            Verb::Main
        } else {
            match self.items.who {
                Some(who) if who != owner => Verb::Give(who),
                _ => Verb::Examine,
            }
        }
    }
    fn main_deed(
        &mut self,
        h: &Handle,
        ui: &mut Ui,
        grid: Grid,
        picked: &Picked,
        now: Ms,
    ) -> Result<(), String> {
        let first = *picked.keys.first().ok_or(GONE)?;
        let cell = self.items_cell(grid, first).ok_or(GONE)?;
        let verb = self.main_verb(grid, &cell);
        if verb != Verb::Main {
            let all = matches!(verb, Verb::Take | Verb::Buy | Verb::Sell | Verb::Give(_));
            if picked.keys.len() > 1 && !all {
                return Err(ONE.into());
            }
            return self.verb(h, ui, verb, now);
        }
        self.use_or_wear(h, grid, picked)
    }
    /// Put on, take off or use, whatever a double-click does in this place.
    /// What lies in the storage can only be put on.
    fn use_or_wear(&mut self, h: &Handle, grid: Grid, picked: &Picked) -> Result<(), String> {
        let [key] = picked.keys[..] else {
            return Err(ONE.into());
        };
        let cell = self.items_cell(grid, key).ok_or(GONE)?;
        let from = self.items_holder(grid).ok_or(GONE)?;
        let owner = match from {
            Holder::Person(p) => Some(p),
            _ => None,
        };
        let on = owner.and_then(|p| Some((p, self.on_at(p, key)?)));
        let done = match (cell.item.slot(), owner) {
            (None, Some(p)) => self.use_for(h, p, cell.item),
            (None, None) => Err("Take it into a bag first.".into()),
            (Some(s), _) => match on {
                Some((p, at)) => self.take_off(h, p, at),
                None => {
                    let who = self.items.who.or(owner).unwrap_or(self.campaign.party.lead);
                    self.wear(h, from, cell.pick, who, s)
                }
            },
        };
        self.items.stale();
        done
    }
    /// Where this person has this very thing on.
    pub(super) fn on_at(&self, p: Person, key: spot::Key) -> Option<Slot> {
        let mut all = Slot::ALL.into_iter();
        all.find(|&s| self.items_worn(p, s) == Some(key))
    }

    /// Carries out what `goal` promised.
    pub(super) fn put(
        &mut self,
        h: &Handle,
        ui: &mut Ui,
        grid: Grid,
        picked: &Picked,
        goal: Goal,
        count: Option<u16>,
    ) -> Result<(), String> {
        let from = self.items_holder(grid).ok_or(GONE)?;
        let mut picks = self.picks(picked);
        if picks.is_empty() {
            return Err(GONE.into());
        }
        // Of two alike the one on the figure goes, not its spare.
        let off = match (grid, &picked.keys[..]) {
            (Grid::Worn(p), [key]) => self.on_at(p, *key),
            _ => None,
        };
        if let (Some(n), [Pick::Kind(_, all)]) = (count, &mut picks[..]) {
            *all = n.clamp(1, (*all).max(1));
        }
        let done = match goal {
            Goal::Stay => return Ok(()),
            Goal::Place(onto) => {
                self.campaign.lay_out(from, &picked.keys, onto);
                Ok(())
            }
            Goal::Hold(to) => {
                let wish = Wish {
                    list: picks,
                    from,
                    to,
                    off,
                };
                return self.shift(h, ui, wish, false);
            }
            Goal::Off => {
                let (Some(at), Grid::Worn(p)) = (off, grid) else {
                    return Err(ONE.into());
                };
                self.take_off(h, p, at)
            }
            Goal::Sell => {
                let Holder::Person(p) = from else {
                    return Err("Take it into a bag first.".into());
                };
                if off.is_some() {
                    return Err(transfer::WORN.into());
                }
                let list: Vec<_> = picks.into_iter().map(|pick| (p, pick)).collect();
                let sale = self.sell(h, &list);
                sale.and_then(|s| self.sold_any(&s))
            }
            Goal::Buy(_) | Goal::Back if grid == Grid::Sold => {
                let all = self.sold_here();
                let row = |key| (0..all.len()).find(|&k| sold_key(all, k) == key);
                let rows: Vec<_> = picked.keys.iter().filter_map(|&k| row(k)).collect();
                let named = match goal {
                    Goal::Buy(p) => Some(p),
                    _ => None,
                };
                self.buy_back_some(h, &rows, named).map(drop)
            }
            Goal::Back => Err(GONE.into()),
            Goal::Buy(p) => {
                let lots = count.unwrap_or(1);
                let kind = |k: &spot::Key| match k {
                    spot::Key::Kind(i) => Some((*i, lots)),
                    spot::Key::Exact(_) => None,
                };
                let all: Vec<_> = picked.keys.iter().filter_map(kind).collect();
                // What is sold out stays behind, unless there is nothing else.
                let shop = self.story.shop;
                let there = |l: &&(Item, u16)| shop.is_some_and(|v| self.in_stock(v, l.0));
                let some: Vec<_> = all.iter().filter(there).copied().collect();
                let list = if some.is_empty() { all } else { some };
                self.buy(h, &list, p).map(drop)
            }
            Goal::Wear(p, s) => self.stripped(from, off, |g| g.wear(h, from, picks[0], p, s)),
            Goal::Set(p, mark) => match picks[0] {
                Pick::Kind(gem, _) => self.set_gem(h, (p, mark), from, gem),
                Pick::Exact(_) => Err("Only gems go into a socket.".into()),
            },
        };
        self.items.stale();
        done
    }
    /// One move from one holder to another. A favourite asks before it falls.
    fn shift(&mut self, h: &Handle, ui: &mut Ui, w: Wish, sure: bool) -> Result<(), String> {
        let loose = matches!(w.from, Holder::Ground(_) | Holder::Site(_));
        let moved = match w.to {
            Holder::Person(_) | Holder::Storage if loose => {
                let list: Vec<_> = w.list.iter().map(|&pick| (w.from, pick)).collect();
                self.take(h, &list, w.to)
            }
            _ => match self.stripped(w.from, w.off, |g| {
                g.transfer_batch(h, &w.list, w.from, w.to, sure)
            }) {
                Ok(moved) => Ok(moved),
                Err(Halt::No(why)) => Err(why),
                Err(Halt::Ask(text)) => {
                    self.items.wish = Some(w);
                    let then = Then::Game(WISH);
                    ui.question(Ask::confirm("Drop", &text, "Drop", "Keep", then));
                    return Ok(());
                }
            },
        };
        self.items.stale();
        ui.sounds.moved(&moved, loose);
        match moved?.done.is_empty() {
            true => Err(self.note.clone()),
            false => Ok(()),
        }
    }
    /// Takes this place empty and goes on, in one change that one undo takes
    /// back. It stays as it was when nothing comes of it.
    fn stripped<T, E: From<String>>(
        &mut self,
        from: Holder,
        off: Option<Slot>,
        then: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let (Holder::Person(p), Some(at)) = (from, off) else {
            return then(self);
        };
        let before = transfer::Kept::of(&self.campaign);
        self.campaign.take_off_for(p, at).map_err(E::from)?;
        let bare = transfer::Kept::of(&self.campaign);
        let done = then(self);
        if bare.same(&self.campaign) {
            before.restore(&mut self.campaign);
        } else {
            self.began_with(before);
        }
        done
    }
    fn sold_any(&self, sale: &transfer::Sale) -> Result<(), String> {
        match sale.sold.is_empty() {
            true => Err(self.note.clone()),
            false => Ok(()),
        }
    }
    /// The same mark on all of them. They lose it only when all have it.
    fn mark_picked(&mut self, picked: &Picked, verb: Verb) -> Result<(), String> {
        if !matches!(
            picked.grid,
            Some(Grid::Bag(_) | Grid::Worn(_) | Grid::Storage)
        ) {
            return Err("Take it first.".into());
        }
        let keys = picked.keys.clone();
        let tags = &self.campaign.tags;
        if verb == Verb::Ware {
            let on = !keys.iter().all(|&k| tags.ware(k));
            self.mark_all(&keys, Tags::set_ware, on);
        } else {
            let on = !keys.iter().all(|&k| tags.favourite(k));
            self.mark_all(&keys, Tags::set_favourite, on);
        }
        self.items.stale();
        Ok(())
    }
    /// Why the thing has no place on the bar of its owner.
    pub(super) fn bar_reason(&self, grid: Grid, item: Item) -> Option<&'static str> {
        let (Grid::Bag(p) | Grid::Worn(p)) = grid else {
            return Some("Take it first");
        };
        if !bar::USABLE.contains(&item) {
            Some("Not for the bar")
        } else if self.campaign.bars.of(p).is_none() {
            Some("No bar yet")
        } else {
            None
        }
    }
    fn set_on_bar(&mut self, grid: Grid, picked: &Picked) -> Result<(), String> {
        let ([spot::Key::Kind(item)], Grid::Bag(p)) = (&picked.keys[..], grid) else {
            return Err(ONE.into());
        };
        if let Some(why) = self.bar_reason(grid, *item) {
            return Err(format!("{why}."));
        }
        let sight = self.bar_sight();
        let bar = self.campaign.bars.of_mut(p).ok_or(GONE)?;
        bar.add(bar::Tile::Use(*item), sight)?;
        self.checkpoint.bars = self.campaign.bars.clone();
        self.save(false);
        self.message(format!("{} is on the bar of {}.", item.name(), p.name()));
        Ok(())
    }
    /// The place on the screen where a thing is drawn.
    fn spot_of(&self, ui: &Ui, grid: Grid, key: spot::Key) -> Option<spot::Rect> {
        let id = match grid {
            Grid::Worn(p) => Id::Worn(p, self.on_at(p, key)?),
            _ => {
                let at = self.items.list(grid)?.keys.iter().position(|k| *k == key)?;
                Id::Cell(grid, at as u16)
            }
        };
        ui.spot(id).map(|s| s.rect)
    }
}
