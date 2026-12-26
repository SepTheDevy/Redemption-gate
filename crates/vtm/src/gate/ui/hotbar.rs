//! The bar of one person, without any drawing.
//!
//! Three decks lie side by side: moves, powers and items. Every deck owns
//! fourteen columns of four cells and shows some of them. The two dividers
//! decide how many. What the player sees and what a key presses is a place, 0
//! to 55: the top row from left to right, then the ones below it.
//!
//! Two to four rows are in sight. That and the lock are one setting for
//! everybody and come in from outside. A row that is taken away keeps its
//! cells, and nothing touches them until it is back.
//!
//! Nothing here moves by itself. Things change their cell only when the player
//! puts something down, and what cannot be used stays where it is.
mod lists;
mod store;
#[cfg(test)]
mod tests;
use super::super::{bar::Tile, *};
pub(in crate::gate) use lists::{Cost, LISTS as ONLY_ALL, Offers};
pub(in crate::gate) use store::Bars;

pub(in crate::gate) const COLUMNS: usize = 14;
/// The fewest rows and the most.
pub(in crate::gate) const ROWS: [usize; 2] = [2, 4];
pub(in crate::gate) const CELLS: usize = COLUMNS * ROWS[1];
pub(in crate::gate) const DECKS: usize = 3;
pub(in crate::gate) const MOVES: usize = 0;
pub(in crate::gate) const POWERS: usize = 1;
pub(in crate::gate) const ITEMS: usize = 2;
const WIDTHS: [usize; DECKS] = [8, 3, 3];
pub(in crate::gate) const LOCKED: &str = "The bar is locked.";
const STANDS: &str = "It is on the bar already.";

type Cells = [[Tile; CELLS]; DECKS];
/// What stands on the 56 places. The last ones may be out of sight.
pub(in crate::gate) type Picture = [Tile; CELLS];

/// One cell of a deck, whether it is in sight or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) struct Spot {
    pub deck: usize,
    pub cell: usize,
}
/// What the settings say about every bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) struct Sight {
    pub rows: usize,
    pub locked: bool,
}
impl Sight {
    /// The places from 0 on that the player sees.
    pub fn places(self) -> usize {
        self.rows * COLUMNS
    }
}
/// Where a thing comes from that is put on the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) enum Source {
    Place(usize),
    Window(Tile),
}
/// What a click, a drag or a key does to the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) enum Edit {
    Press(usize),
    /// On a locked bar only from a window, and without moving anything.
    Put(Source, usize),
    /// First free cell of the deck it belongs to. Works on a locked bar too.
    Add(Tile),
    Clear(usize),
    Undo,
    /// Deck and columns.
    Scroll(usize, i32),
    /// Divider 0 or 1 and the column it should stand in front of.
    Divide(usize, usize),
    Filter(Option<Cost>),
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Layout {
    cells: Cells,
    widths: [usize; DECKS],
    /// The first column in sight. A wider deck shows from further left without
    /// forgetting this, so that a divider moved there and back changes nothing.
    first: [usize; DECKS],
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            cells: [[Tile::Gap; CELLS]; DECKS],
            widths: WIDTHS,
            first: [0; DECKS],
        }
    }
}
impl Layout {
    pub fn width(&self, deck: usize) -> usize {
        self.widths[deck]
    }
    pub fn first(&self, deck: usize) -> usize {
        self.first[deck].min(COLUMNS - self.widths[deck])
    }
    /// The columns the two dividers stand in front of.
    pub fn dividers(&self) -> [usize; 2] {
        [self.widths[0], self.widths[0] + self.widths[1]]
    }
    pub fn spot(&self, place: usize) -> Option<Spot> {
        if place >= CELLS {
            return None;
        }
        let mut column = place % COLUMNS;
        for deck in 0..DECKS {
            if column < self.widths[deck] {
                return Some(Spot {
                    deck,
                    cell: place / COLUMNS * COLUMNS + self.first(deck) + column,
                });
            }
            column -= self.widths[deck];
        }
        None
    }
    /// The place that shows a cell now.
    pub fn place(&self, spot: Spot) -> Option<usize> {
        (0..CELLS).find(|&n| self.spot(n) == Some(spot))
    }
    pub fn at(&self, spot: Spot) -> Tile {
        self.cells[spot.deck][spot.cell]
    }
    fn set(&mut self, spot: Spot, tile: Tile) {
        self.cells[spot.deck][spot.cell] = tile;
    }
    pub fn picture(&self) -> Picture {
        std::array::from_fn(|n| self.spot(n).map_or(Tile::Gap, |s| self.at(s)))
    }
    pub fn find(&self, tile: Tile) -> Option<Spot> {
        (0..DECKS).find_map(|deck| {
            let cell = self.cells[deck].iter().position(|&t| t == tile)?;
            (tile != Tile::Gap).then_some(Spot { deck, cell })
        })
    }
    /// The columns up to the last one that holds something in these rows.
    fn used(&self, deck: usize, rows: usize) -> usize {
        let cells = &self.cells[deck][..rows * COLUMNS];
        let last = (cells.iter().enumerate())
            .filter(|(_, t)| **t != Tile::Gap)
            .map(|(n, _)| n % COLUMNS + 1);
        last.max().unwrap_or(0)
    }
    /// Whether something waits left and right of the columns in sight. While
    /// things are being arranged a free column counts as well.
    pub fn beyond(&self, deck: usize, sight: Sight) -> [bool; 2] {
        let (first, width) = (self.first(deck), self.widths[deck]);
        if !sight.locked {
            return [first > 0, first + width < COLUMNS];
        }
        let cells = &self.cells[deck][..sight.rows * COLUMNS];
        let any = |hidden: &dyn Fn(usize) -> bool| {
            let mut all = cells.iter().enumerate();
            all.any(|(n, t)| *t != Tile::Gap && hidden(n % COLUMNS))
        };
        [any(&|c| c < first), any(&|c| c >= first + width)]
    }
    /// How many things wait in rows that are not in sight.
    pub fn waiting(&self, rows: usize) -> usize {
        (self.cells.iter())
            .flat_map(|deck| &deck[rows * COLUMNS..])
            .filter(|&&t| t != Tile::Gap)
            .count()
    }
    /// The cells of a deck in the order they are filled: what is in sight
    /// first, so that a new thing is seen, then page by page. The rows that
    /// are not shown come last.
    fn order(&self, deck: usize, rows: usize) -> Vec<usize> {
        let (first, width) = (self.first(deck), self.widths[deck]);
        let shown: Vec<_> = (first..first + width).collect();
        let hidden: Vec<_> = (0..COLUMNS).filter(|c| !shown.contains(c)).collect();
        let mut cells = Vec::with_capacity(CELLS);
        for rows in [0..rows, rows..ROWS[1]] {
            for page in std::iter::once(shown.as_slice()).chain(hidden.chunks(width)) {
                for row in rows.clone() {
                    cells.extend(page.iter().map(|c| row * COLUMNS + c));
                }
            }
        }
        cells
    }
    fn free(&self, deck: usize, rows: usize) -> Option<usize> {
        self.order(deck, rows)
            .into_iter()
            .find(|&c| self.cells[deck][c] == Tile::Gap)
    }
    /// The same, but only where the player can see it.
    fn free_in_sight(&self, deck: usize, rows: usize) -> Option<usize> {
        self.free(deck, rows).filter(|&c| c < rows * COLUMNS)
    }
    /// Lays a list into the free cells. What finds none is left out.
    fn fill(&mut self, deck: usize, tiles: &[Tile], rows: usize) {
        let mut cells = self.order(deck, rows).into_iter();
        for &tile in tiles {
            if tile == Tile::Gap || self.find(tile).is_some() {
                continue;
            }
            let Some(cell) = cells.find(|&c| self.cells[deck][c] == Tile::Gap) else {
                return;
            };
            self.cells[deck][cell] = tile;
        }
    }
    /// The bar with one more thing and everything else where it was. It goes to
    /// the wished cell, or to the first free one of the same deck.
    fn joined(&self, tile: Tile, wish: Spot, rows: usize) -> Result<Self, &'static str> {
        let old = self.find(tile);
        if old.is_some_and(|s| s.cell < rows * COLUMNS) {
            return Err(STANDS);
        }
        let cell = (self.at(wish) == Tile::Gap)
            .then_some(wish.cell)
            .or_else(|| self.free_in_sight(wish.deck, rows))
            .ok_or(if rows < ROWS[1] {
                "This part of the bar is full. Add a row."
            } else {
                "This part of the bar is full."
            })?;
        let mut next = self.clone();
        if let Some(old) = old {
            next.set(old, Tile::Gap);
        }
        next.cells[wish.deck][cell] = tile;
        next.show(wish.deck, cell);
        Ok(next)
    }
    /// Scrolls a deck just as far as it takes to see this cell.
    fn show(&mut self, deck: usize, cell: usize) {
        let (first, width, column) = (self.first(deck), self.widths[deck], cell % COLUMNS);
        if column < first {
            self.first[deck] = column;
        } else if column >= first + width {
            self.first[deck] = column + 1 - width;
        }
    }
    /// The bar after something is put down. None when nothing would change.
    /// Rows out of sight take no part in it.
    pub fn dropped(&self, source: Source, place: usize, rows: usize) -> Option<Self> {
        let end = rows * COLUMNS;
        let to = self.spot(place).filter(|_| place < end)?;
        let (tile, from) = match source {
            Source::Place(n) => {
                let from = self.spot(n)?;
                (self.at(from), Some(from))
            }
            // A thing stands on the bar once. Dragged in again, it moves.
            Source::Window(tile) => (tile, self.find(tile)),
        };
        if tile == Tile::Gap || from == Some(to) {
            return None;
        }
        let mut next = self.clone();
        if let Some(from) = from {
            next.set(from, Tile::Gap);
        }
        let old = next.at(to);
        next.set(to, tile);
        if old == Tile::Gap {
            return Some(next);
        }
        // The cell the thing just left does not count. In a full deck two
        // cells swap, and a thing from a window replaces the old one.
        if !self.cells[to.deck][..end].contains(&Tile::Gap) {
            if let Some(from) = from {
                next.set(from, old);
            }
            return Some(next);
        }
        // The others move up to the next free cell in sight. Without one only
        // the thing that stood here goes elsewhere.
        let (first, width) = (self.first(to.deck), self.widths[to.deck]);
        let seen: Vec<_> = (to.cell + 1..end)
            .filter(|c| (first..first + width).contains(&(c % COLUMNS)))
            .collect();
        let row = &mut next.cells[to.deck];
        if let Some(gap) = seen.iter().position(|&c| row[c] == Tile::Gap) {
            let mut moved = old;
            for &c in &seen[..=gap] {
                std::mem::swap(&mut moved, &mut row[c]);
            }
        } else if let Some(cell) = next.free(to.deck, rows) {
            next.cells[to.deck][cell] = old;
        }
        Some(next)
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(from = "serde_json::Value", into = "serde_json::Value")]
pub(in crate::gate) struct Bar {
    layout: Layout,
    /// What arrived by itself and was not looked at yet.
    fresh: Vec<Tile>,
    /// All that was ever offered. What the player cleared, or what found no
    /// cell, does not come back by itself.
    seen: Vec<Tile>,
    /// Cells and widths before the last change, and whether the bar was locked
    /// then. Not saved.
    before: Option<(Cells, [usize; DECKS], bool)>,
}
impl Bar {
    pub fn layout(&self) -> &Layout {
        &self.layout
    }
    pub fn is_new(&self, tile: Tile) -> bool {
        self.fresh.contains(&tile)
    }
    pub fn notice(&mut self, tile: Tile) {
        self.fresh.retain(|&t| t != tile);
    }
    /// All of a deck that this person ever had, in the order it came.
    fn known(&self, deck: usize) -> Vec<Tile> {
        let mut all = self.seen.clone();
        all.retain(|&t| lists::deck(t) == deck);
        all
    }
    fn change(&mut self, next: Layout, locked: bool) {
        self.before = Some((self.layout.cells, self.layout.widths, locked));
        self.layout = next;
    }
    /// The bar after the drop, or why it is refused. None when nothing would
    /// change. A locked bar still takes something in from a window, but it
    /// gives nothing away and no other thing moves.
    fn after(
        &self,
        source: Source,
        place: usize,
        sight: Sight,
    ) -> Result<Option<Layout>, &'static str> {
        if !sight.locked {
            return Ok(self.layout.dropped(source, place, sight.rows));
        }
        let Source::Window(tile) = source else {
            return Err(LOCKED);
        };
        let Some(to) = (self.layout.spot(place)).filter(|_| place < sight.places()) else {
            return Ok(None);
        };
        if tile == Tile::Gap {
            return Ok(None);
        }
        (self.layout.joined(tile, to, sight.rows))
            .map(Some)
            .map_err(|why| match why {
                STANDS => "It is on the bar already. Unlock the bar to move it.",
                why => why,
            })
    }
    /// The places as they would be after the drop, for the screen to show.
    pub fn preview(
        &self,
        source: Source,
        place: usize,
        sight: Sight,
    ) -> Result<Option<Picture>, &'static str> {
        Ok(self.after(source, place, sight)?.map(|l| l.picture()))
    }
    pub fn put(&mut self, source: Source, place: usize, sight: Sight) -> Result<(), &'static str> {
        if let Some(next) = self.after(source, place, sight)? {
            let tile = match source {
                Source::Place(n) => self.layout.picture()[n],
                Source::Window(tile) => tile,
            };
            self.change(next, sight.locked);
            self.know(tile);
        }
        Ok(())
    }
    pub fn add(&mut self, tile: Tile, sight: Sight) -> Result<(), &'static str> {
        if tile == Tile::Gap {
            return Ok(());
        }
        let deck = lists::deck(tile);
        let cell = self.layout.first(deck);
        let next = self.layout.joined(tile, Spot { deck, cell }, sight.rows)?;
        self.change(next, sight.locked);
        self.know(tile);
        Ok(())
    }
    /// Why `add` would be refused.
    pub fn add_reason(&self, tile: Tile, sight: Sight) -> Option<&'static str> {
        let deck = lists::deck(tile);
        let cell = self.layout.first(deck);
        (self.layout.joined(tile, Spot { deck, cell }, sight.rows)).err()
    }
    pub fn clear(&mut self, place: usize, sight: Sight) -> Result<(), &'static str> {
        if sight.locked {
            return Err(LOCKED);
        }
        let Some(spot) = (self.layout.spot(place)).filter(|_| place < sight.places()) else {
            return Ok(());
        };
        let tile = self.layout.at(spot);
        if tile != Tile::Gap {
            let mut next = self.layout.clone();
            next.set(spot, Tile::Gap);
            self.change(next, false);
            self.know(tile);
        }
        Ok(())
    }
    /// The player had this in hand, so it is neither new nor offered again.
    fn know(&mut self, tile: Tile) {
        self.notice(tile);
        if tile != Tile::Gap && !self.seen.contains(&tile) {
            self.seen.push(tile);
        }
    }
    /// The player changed or deleted a move of his own: it stands nowhere any
    /// more, and an undo does not bring it back.
    fn exchange(&mut self, old: Tile, new: Tile) {
        let there = self.layout.find(new).is_some();
        let cell = if there { Tile::Gap } else { new };
        for c in self.layout.cells.iter_mut().flatten() {
            if *c == old {
                *c = cell;
            }
        }
        for list in [&mut self.fresh, &mut self.seen] {
            let known = list.contains(&new);
            for t in list.iter_mut().filter(|t| **t == old) {
                *t = if known { Tile::Gap } else { new };
            }
            list.retain(|&t| t != Tile::Gap);
        }
        self.before = None;
    }
    /// Takes the last change back. A second time brings it again. On a locked
    /// bar that is only possible for what came in under the lock.
    pub fn undo(&mut self, sight: Sight) -> Result<(), &'static str> {
        if let Some(why) = self.undo_reason(sight) {
            return Err(why);
        }
        if let Some((cells, widths, _)) = &mut self.before {
            std::mem::swap(cells, &mut self.layout.cells);
            std::mem::swap(widths, &mut self.layout.widths);
        }
        Ok(())
    }
    /// Why `undo` would be refused.
    pub fn undo_reason(&self, sight: Sight) -> Option<&'static str> {
        match self.before {
            None => Some("Nothing to undo."),
            Some((.., locked)) => (sight.locked && !locked).then_some(LOCKED),
        }
    }
    pub fn scroll(&mut self, deck: usize, by: i32, sight: Sight) {
        if deck < DECKS {
            let now = self.layout.first(deck);
            // Empty columns are only of use while things are being arranged.
            let end = match sight.locked {
                true => self.layout.used(deck, sight.rows),
                false => COLUMNS,
            };
            let last = end.saturating_sub(self.layout.widths[deck]).max(now);
            let to = (now as i32).saturating_add(by).clamp(0, last as i32);
            self.layout.first[deck] = to as usize;
        }
    }
    pub fn divide(
        &mut self,
        divider: usize,
        column: usize,
        sight: Sight,
    ) -> Result<(), &'static str> {
        if sight.locked {
            return Err(LOCKED);
        }
        let [mut a, mut b] = self.layout.dividers();
        match divider {
            0 => a = column.clamp(1, b - 1),
            1 => b = column.clamp(a + 1, COLUMNS - 1),
            _ => return Ok(()),
        }
        let widths = [a, b - a, COLUMNS - b];
        if widths != self.layout.widths {
            let next = Layout {
                widths,
                ..self.layout.clone()
            };
            self.change(next, false);
        }
        Ok(())
    }
    /// Gives a first free cell to everything the person can do and never could
    /// before.
    pub fn offer(&mut self, offers: &Offers, rows: usize) {
        for (deck, tiles) in offers.decks().iter().enumerate() {
            for &tile in tiles {
                if self.seen.contains(&tile) {
                    continue;
                }
                self.seen.push(tile);
                if self.layout.find(tile).is_some() {
                    continue;
                }
                if let Some(cell) = self.layout.free(deck, rows) {
                    self.layout.set(Spot { deck, cell }, tile);
                    self.fresh.push(tile);
                    // An older picture does not know the new thing.
                    self.before = None;
                }
            }
        }
    }
    /// The bar a person starts with.
    pub fn starter(offers: &Offers, rows: usize) -> Self {
        let mut bar = Self::default();
        for (deck, tiles) in offers.decks().iter().enumerate() {
            bar.layout.fill(deck, tiles, rows);
            bar.seen.extend(tiles);
        }
        bar
    }
    /// The arrangement of the build before, once. `keys` are the moves the
    /// player had tied to the twelve number keys.
    pub fn taken_over(
        slots: &[Vec<Tile>; 5],
        keys: [Option<Plan>; 12],
        offers: &Offers,
        rows: usize,
    ) -> Self {
        let mut bar = Self::default();
        let standard = bar::defaults();
        let keep = |t: &&Tile| match t {
            Tile::Skill(_) => true,
            t => offers.contains(**t),
        };
        let pins = &slots[bar::CUSTOM - 1];
        if slots[bar::MOVES - 1] != standard[bar::MOVES - 1] {
            // A pinned move was shown among the pins and not a second time.
            let moves: Vec<_> = slots[bar::MOVES - 1]
                .iter()
                .filter(|t| !pins.contains(t))
                .copied()
                .collect();
            bar.layout.fill(MOVES, &moves, rows);
        }
        let old =
            |lane: usize| -> Vec<_> { slots[lane - 1].iter().filter(keep).copied().collect() };
        bar.layout.fill(POWERS, &old(bar::CUSTOM), rows);
        if slots[bar::POWERS - 1]
            .iter()
            .filter(|t| matches!(t, Tile::Skill(_)))
            .ne(&standard[bar::POWERS - 1])
        {
            bar.layout.fill(POWERS, &old(bar::POWERS), rows);
        }
        bar.layout.fill(ITEMS, &old(bar::ITEMS), rows);
        for (deck, tiles) in offers.decks().iter().enumerate() {
            bar.layout.fill(deck, tiles, rows);
            bar.seen.extend(tiles);
        }
        for (place, plan) in keys.into_iter().enumerate() {
            if let Some(plan) = plan {
                bar.layout.fix(place, Tile::Skill(plan), rows);
            }
        }
        for tile in bar.layout.cells.into_iter().flatten() {
            bar.know(tile);
        }
        bar
    }
}
impl Layout {
    /// Puts a thing on a place. What stood there takes its old cell, or a free
    /// one, in another deck if need be. Out of sight is the last choice.
    fn fix(&mut self, place: usize, tile: Tile, rows: usize) {
        let Some(to) = self.spot(place) else { return };
        let from = self.find(tile);
        let old = self.at(to);
        self.set(to, tile);
        if let Some(from) = from.filter(|&f| f != to) {
            self.set(from, old);
        } else if from.is_none() {
            let mut decks = (to.deck..to.deck + DECKS).map(|deck| deck % DECKS);
            let free = (decks.clone())
                .find_map(|deck| Some((deck, self.free_in_sight(deck, rows)?)))
                .or_else(|| decks.find_map(|deck| Some((deck, self.free(deck, rows)?))));
            if let Some((deck, cell)) = free {
                self.cells[deck][cell] = old;
            }
        }
    }
}
