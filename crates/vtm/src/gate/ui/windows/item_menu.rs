//! The menu of one thing or of several. The rows always stand in the same
//! order. What is not possible stays there, grey, with the reason that the
//! rule itself gives.
use super::*;
use crate::gate::ui::{
    flow::Order,
    look::sign::Sign,
    menu::{Does, Line},
    spot::{Button, List as Rows},
};

const ONE: &str = "Pick one item";
/// Longer lists of pieces or jewels are of no use in a menu.
const MOST: usize = 12;

fn row(text: &str, verb: Verb) -> Line {
    Line::new(text, Does::Order(Order::Items(verb)))
}
/// A reason in a row stands without its full stop.
fn short(why: &str) -> &str {
    why.strip_suffix('.').unwrap_or(why)
}
fn unless(line: Line, why: Option<String>) -> Line {
    match why {
        Some(why) => line.off(short(&why)),
        None => line,
    }
}

impl Gate {
    /// `flow::Game::menu` for the spots of the item windows.
    pub(in crate::gate) fn items_menu(
        &self,
        id: Id,
        picked: &Picked,
    ) -> Option<(String, Vec<Line>)> {
        if !matches!(id, Id::Cell(..) | Id::Worn(..)) {
            return None;
        }
        let grid = picked.grid?;
        let first = *picked.keys.first()?;
        let cell = self.items_cell(grid, first)?;
        let title = match picked.keys.len() {
            1 => cell.item.counted(cell.n),
            n => format!("{n} items"),
        };
        let rows = match grid {
            Grid::Trader | Grid::Sold => self.shop_rows(grid, picked, &cell),
            Grid::Found(_) => self.found_rows(grid, picked, &cell),
            _ => self.own_rows(grid, picked, &cell),
        };
        Some((title, rows))
    }
    /// What the rule says against it, if anything.
    fn against(&self, goal: Result<drops::Goal, &'static str>, picked: &Picked) -> Option<String> {
        let grid = picked.grid?;
        match goal {
            Ok(drops::Goal::Stay) => Some("Already there".into()),
            Ok(goal) => self.word(goal, grid, picked).err(),
            Err(why) => Some(why.into()),
        }
    }
    fn compare_row(&self, picked: &Picked, cell: &Cell) -> Line {
        let line = row("Compare", Verb::Compare).sign(Sign::Swap);
        let worn = |s| {
            self.items
                .fitting
                .as_ref()
                .is_some_and(|f| f.worn(s).is_some())
        };
        let why = if picked.keys.len() > 1 {
            ONE
        } else if cell.worn && picked.grid.is_some_and(|g| self.items.mine(g)) {
            "Already equipped"
        } else if cell.item.slot().is_none() {
            "Cannot be equipped"
        } else if !cell.item.slot().is_some_and(worn) {
            "Nothing equipped there"
        } else {
            return line;
        };
        line.off(why)
    }
    fn split_row(&self, text: &str, picked: &Picked, cell: &Cell) -> Line {
        let line = row(text, Verb::Split).sign(Sign::Split);
        let shut = picked.grid.filter(|&g| g == Grid::Storage);
        if let Some(why) = shut.and_then(|_| self.storage_shut()) {
            return line.off(short(&why));
        }
        let most = picked.grid.map_or(0, |g| match picked.keys[..] {
            [key] => self.items_count(g, key),
            _ => 0,
        });
        match most {
            0 if picked.keys.len() > 1 => line.off("Pick one stack"),
            0 => line.off("None left"),
            1 if cell.n > 1 => line.off("Only as a whole"),
            1 => line.off("Only one"),
            _ => line,
        }
    }
    /// One row per member with what each would carry then.
    fn people_row(&self, text: &str, grid: Grid, picked: &Picked) -> Line {
        let owner = match grid {
            Grid::Bag(p) | Grid::Worn(p) => Some(p),
            _ => None,
        };
        let cells = picked.keys.iter().map(|&k| self.items_cell(grid, k));
        let cells: Vec<Cell> = cells.flatten().collect();
        let people = self.campaign.people().into_iter();
        let rows: Vec<Line> = people
            .filter(|&p| owner != Some(p))
            .map(|p| {
                let load = self.would_carry(p, &cells);
                let note = format!("{} of {} kg", kilos(load.now), kilos(load.limit));
                let mut line = row(p.name(), Verb::Give(p)).note(&note);
                line.who = Some(p);
                unless(line, self.against(self.hand(grid, p), picked))
            })
            .collect();
        // What holds for everybody is said at once, not in every row.
        let first = rows.first().map(|r| r.off.clone());
        let same = first.flatten().filter(|_| {
            let mut pairs = rows.windows(2);
            pairs.all(|w| w[0].off == w[1].off)
        });
        let line = |rows| Line::more(text, rows).sign(Sign::Give);
        match same {
            _ if rows.is_empty() => line(rows).off("You are alone"),
            Some(why) => line(rows).off(&why),
            None => line(rows),
        }
    }
    fn examine_row(&self, picked: &Picked) -> Line {
        let line = row("Examine", Verb::Examine)
            .sign(Sign::Look)
            .key("T")
            .gap();
        match picked.keys.len() {
            1 => line,
            _ => line.off(ONE),
        }
    }
    fn shop_rows(&self, grid: Grid, picked: &Picked, cell: &Cell) -> Vec<Line> {
        let to = match grid {
            Grid::Sold => Ok(drops::Goal::Back),
            _ => self.hand(grid, self.items_taker()),
        };
        let buy = row("Buy", Verb::Buy).sign(Sign::Coin).main();
        let why = self.against(to, picked);
        // What cannot be bought once cannot be bought twice.
        let several = match why {
            Some(_) if picked.keys.len() == 1 => row("Buy several", Verb::Split).sign(Sign::Split),
            _ => self.split_row("Buy several", picked, cell),
        };
        vec![
            unless(buy, why.clone()),
            self.compare_row(picked, cell),
            unless(several, why),
            self.people_row("Buy for", grid, picked),
            self.examine_row(picked),
        ]
    }
    fn found_rows(&self, grid: Grid, picked: &Picked, cell: &Cell) -> Vec<Line> {
        let to = self.taking(grid);
        let stored = to == Ok(drops::Goal::Hold(Holder::Storage));
        let take = row("Take", Verb::Take).sign(Sign::Hand).main();
        let take = take.note(if stored { "To storage" } else { "" });
        // The other of the two places it may go to.
        let (other, there) = match stored {
            true => {
                let who = self.items_taker();
                let text = format!("To {}'s bag", who.name());
                let line = row(&text, Verb::Give(who)).sign(Sign::Give);
                (line, self.hand(grid, who))
            }
            false => {
                let line = row("To storage", Verb::Store).sign(Sign::Chest).key("Z");
                (line, self.goal_of(grid, Grid::Storage))
            }
        };
        let mut rows = vec![unless(take, self.against(to, picked))];
        if cell.item.slot().is_some() {
            rows.push(self.wear_row(grid, picked, cell));
        }
        rows.extend([
            self.compare_row(picked, cell),
            self.split_row("Split", picked, cell),
            self.people_row("Give to", grid, picked),
            unless(other, self.against(there, picked)),
            self.examine_row(picked),
        ]);
        rows
    }
    fn own_rows(&self, grid: Grid, picked: &Picked, cell: &Cell) -> Vec<Line> {
        let one = picked.keys.len() == 1;
        let storage = grid == Grid::Storage;
        let mut rows = Vec::new();
        if storage {
            let to = self.hand(grid, self.items_taker());
            let take = row("Take", Verb::Take).sign(Sign::Hand).main();
            rows.push(unless(take, self.against(to, picked)));
        } else if self
            .items
            .list(grid)
            .is_some_and(|l| l.deal.main == Verb::Sell)
        {
            let sell = row("Sell", Verb::Sell).sign(Sign::Coin).main();
            rows.push(unless(sell, self.against(Ok(drops::Goal::Sell), picked)));
        }
        let strong = rows.is_empty();
        let mut wear = self.wear_row(grid, picked, cell);
        wear.strong = strong && one && self.main_verb(grid, cell) == Verb::Main;
        rows.push(wear);
        if let (Grid::Bag(p), true) = (grid, one && cell.item.is_stone()) {
            rows.push(parts::character::bag::recut::row(self, p, cell.item));
        }
        rows.push(self.compare_row(picked, cell));
        let shop = picked.grid.and_then(|g| self.items.list(g));
        let shop = shop.is_some_and(|l| l.deal.win == Win::Trade);
        let split = if shop { "Sell several" } else { "Split" };
        rows.push(self.split_row(split, picked, cell));
        rows.push(self.people_row("Give to", grid, picked));
        let store = row("To storage", Verb::Store).sign(Sign::Chest).key("Z");
        rows.push(unless(
            store,
            self.against(self.goal_of(grid, Grid::Storage), picked),
        ));
        let floor = Ok(drops::Goal::Hold(Holder::Ground(self.hero().at)));
        let drop = row("Drop", Verb::Drop).sign(Sign::Down).key("Delete");
        rows.push(unless(drop, self.against(floor, picked)));
        rows.extend(self.mark_rows(grid, picked, cell));
        rows.push(self.examine_row(picked));
        rows
    }
    fn wear_row(&self, grid: Grid, picked: &Picked, cell: &Cell) -> Line {
        let i = cell.item;
        let word = self.wear_word(grid, cell);
        let first = row(&word, Verb::Wear);
        let first = match kinds::sign(i) {
            Some(sign) => first.sign(sign),
            None => first,
        };
        if picked.keys.len() > 1 {
            return first.off(ONE);
        }
        let from = self.items_holder(grid);
        if i.is_stone() {
            return self.set_row(from, i);
        }
        if i.is_scroll() {
            return self.read_row(grid, i);
        }
        if i.slot().is_some() {
            let who = self.items.who.zip(from);
            let why = who.and_then(|(who, from)| self.may_wear(from, Some(i), who).err());
            return unless(first, why);
        }
        if !bar::USABLE.contains(&i) {
            return first.off("Nothing to do with it");
        }
        match grid {
            Grid::Bag(p) => unless(first, self.use_reason(p, i)),
            _ => first.off("Take it first"),
        }
    }
    /// Every piece of the company with a socket for this jewel.
    fn set_row(&self, from: Option<Holder>, gem: Item) -> Line {
        let into = |rows| Line::more("Set into", rows).sign(Sign::Gem);
        if let Err(why) = self.may_rework() {
            return into(vec![]).off(short(&why));
        }
        let mut rows = Vec::new();
        for p in self.campaign.people() {
            let Some(bag) = self.campaign.bag_of(p) else {
                continue;
            };
            let fits = |own: &&inventory::Piece| transfer::refuses(own, gem).is_none();
            let other = from.filter(|&f| f != Holder::Person(p));
            let why = other.and_then(|f| self.may_move(f, Holder::Person(p)).err());
            rows.extend(bag.pieces.0.iter().filter(fits).map(|own| {
                let mut line = row(own.item.name(), Verb::Set(own.mark));
                line.who = Some(p);
                // Two of the same name stand apart.
                let line = line.note(if own.worn { "Equipped" } else { "" });
                unless(line, why.clone())
            }));
        }
        rows.truncate(MOST);
        match rows.is_empty() {
            true => into(rows).off("No open socket for it"),
            false => into(rows),
        }
    }
    fn read_row(&self, grid: Grid, scroll: Item) -> Line {
        let read = |rows| Line::more("Read", rows).sign(Sign::Scroll);
        let Grid::Bag(p) = grid else {
            return read(vec![]).off("Take it first");
        };
        if let Err(why) = self.may_rework() {
            return read(vec![]).off(short(&why));
        }
        let line = |&path: &usize| {
            let line = row(training::lesson_name(path), Verb::Learn(path as u8));
            unless(line, self.scroll_reason(p, scroll, path).map(str::to_owned))
        };
        read(scroll.schools().iter().map(line).collect())
    }
    fn mark_rows(&self, grid: Grid, picked: &Picked, cell: &Cell) -> [Line; 3] {
        let keys = || picked.keys.iter().copied();
        let tags = &self.campaign.tags;
        let ware = match keys().all(|k| tags.ware(k)) {
            true => "No longer a ware",
            false => "Mark as ware",
        };
        let dear = match keys().all(|k| tags.favourite(k)) {
            true => "No longer a favourite",
            false => "Favourite",
        };
        let bar = row("Put on the bar", Verb::Bar).sign(Sign::Bar);
        let why = match picked.keys.len() {
            1 => self.bar_reason(grid, cell.item),
            _ => Some(ONE),
        };
        [
            row(ware, Verb::Ware).sign(Sign::Coin).key("V").gap(),
            row(dear, Verb::Favourite).sign(Sign::Star).key("H"),
            unless(bar, why.map(str::to_owned)),
        ]
    }

    /// "Wear", "Take off", "Drink": the first row and the hint of a tooltip.
    pub(super) fn main_word(&self, grid: Grid, cell: &Cell) -> String {
        match self.main_verb(grid, cell) {
            Verb::Main => self.wear_word(grid, cell),
            Verb::Give(p) => format!("Give to {}", p.name()),
            Verb::Take => "Take".into(),
            Verb::Buy => "Buy".into(),
            Verb::Sell => "Sell".into(),
            Verb::Store => "To storage".into(),
            _ => "Examine".into(),
        }
    }
    fn wear_word(&self, grid: Grid, cell: &Cell) -> String {
        let i = cell.item;
        let other = match grid {
            Grid::Bag(p) | Grid::Worn(p) => self.items.who.filter(|&who| who != p),
            _ => self.items.who.filter(|_| self.campaign.people().len() > 1),
        };
        let word = match i {
            _ if i.slot().is_some() && cell.worn => return "Unequip".into(),
            _ if i.slot().is_some() => {
                return match other {
                    Some(who) => format!("{} equips it", who.name()),
                    None => "Equip".into(),
                };
            }
            Item::Minor | Item::Elixir | Item::Major | Item::Flask | Item::Remedy => "Drink",
            Item::Holy => "Throw",
            _ => "Use",
        };
        word.into()
    }

    /// A socket on the item card: what is in it comes out, an empty one offers
    /// the jewels that fit.
    pub(super) fn socket_menu(&mut self, ui: &mut Ui, n: u16) -> Result<(), String> {
        let gone = || "That is no longer there.".to_owned();
        let own = self.items.card.as_ref().and_then(card::Card::piece);
        let own = own.ok_or("Take it into a bag first.")?;
        let piece = self.campaign.exact(Holder::Person(own.0), own.1);
        let set = piece.ok_or_else(gone)?.stones;
        let set = set.get(usize::from(n)).copied().ok_or_else(gone)?;
        self.may_rework()?;
        let press = |b: u16| Does::Order(Order::Press(Button::Other(b)));
        let (title, rows) = match set {
            Some(gem) => {
                let out = Line::new("Take out", press(deeds::TAKE_OUT + n)).sign(Sign::Hand);
                (gem.name().to_owned(), vec![out.main()])
            }
            None => {
                let line = |(gem, from): (Item, Holder)| {
                    let place = match from {
                        Holder::Person(p) => p.name(),
                        _ => "Storage",
                    };
                    let mut line = Line::new(gem.name(), press(deeds::SET_IN + gem as u16));
                    line.icon = Some(gem.icon());
                    line.note(place)
                };
                let all = self.gems_for(own).into_iter();
                let rows: Vec<Line> = all.take(MOST).map(line).collect();
                if rows.is_empty() {
                    return Err("You have no gem that fits.".into());
                }
                ("Set in a gem".to_owned(), rows)
            }
        };
        ui.show_menu(Some(Id::Row(Rows::Sockets, n.into())), title, rows);
        Ok(())
    }
}
