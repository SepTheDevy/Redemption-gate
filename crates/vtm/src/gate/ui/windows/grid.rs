//! One grid for everything that holds things. A window describes with a few
//! `Deal`s whose things it shows and what may be done with them. This file
//! keeps their lists and says where every cell lies. It draws nothing and
//! knows no rules.
use super::super::{
    flow::Verb,
    spot::{Grid, Key, Point, Rect},
    window::Win,
};
use crate::gate::{
    party::Person,
    transfer::{Cell, Holder},
};
use std::ops::Range;

/// `Id::Cell(grid, HEAD)` is the heading of a grid: a click folds it, a drop
/// goes to its owner.
pub const HEAD: u16 = u16::MAX;
/// `Id::Cell(grid, VOID)` is the ground between and below the cells.
pub const VOID: u16 = u16::MAX - 1;

pub const PADDING: f32 = 6.;
pub const HEADING: f32 = 34.;
/// Between one grid and the heading of the next.
pub const APART: f32 = 8.;

/// What a window shows of one holder, and what may be done there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deal {
    pub grid: Grid,
    pub win: Win,
    /// Grids with the same pane stand below each other and scroll together.
    pub pane: u8,
    /// What a double-click and Enter do.
    pub main: Verb,
    pub prices: bool,
    /// A search only dims what it does not find.
    pub pale: bool,
    /// Has a heading that folds it.
    pub head: bool,
    pub cols: u16,
    /// Empty places fill up to this many rows.
    pub rows: u16,
}
impl Deal {
    const fn new(grid: Grid, win: Win, main: Verb) -> Self {
        Self {
            grid,
            win,
            pane: 0,
            main,
            prices: false,
            pale: false,
            head: false,
            cols: 7,
            rows: 8,
        }
    }
    /// The bag of a member: wear, use, read.
    pub const fn bag(win: Win, who: Person) -> Self {
        Self::new(Grid::Bag(who), win, Verb::Main)
    }
    /// A place on the floor from `Gate::loot_deals`.
    pub const fn found(win: Win, n: u32) -> Self {
        Self::new(Grid::Found(n), win, Verb::Take)
            .headed()
            .size(7, 1)
    }
    pub const fn storage(win: Win) -> Self {
        Self::new(Grid::Storage, win, Verb::Take).size(9, 8)
    }
    /// The shelf of the merchant.
    pub const fn trader(win: Win) -> Self {
        Self::new(Grid::Trader, win, Verb::Buy).priced().size(9, 5)
    }
    /// What was sold here and can still be bought back.
    pub const fn sold(win: Win) -> Self {
        Self::new(Grid::Sold, win, Verb::Buy).priced().size(9, 1)
    }
    /// The bag of a member beside a merchant.
    pub const fn selling(win: Win, who: Person) -> Self {
        let own = Self::new(Grid::Bag(who), win, Verb::Sell);
        own.priced().headed().size(9, 1)
    }
    pub const fn main(self, main: Verb) -> Self {
        Self { main, ..self }
    }
    pub const fn pane(self, pane: u8) -> Self {
        Self { pane, ..self }
    }
    pub const fn size(self, cols: u16, rows: u16) -> Self {
        Self { cols, rows, ..self }
    }
    pub const fn priced(self) -> Self {
        Self {
            prices: true,
            ..self
        }
    }
    pub const fn headed(self) -> Self {
        Self { head: true, ..self }
    }
    pub const fn pale(self) -> Self {
        Self { pale: true, ..self }
    }
    /// One cell, and from one to the next.
    pub fn cell(&self) -> (Point, Point) {
        use super::super::look::{CELL, PITCH, PRICED};
        let gap = PITCH - CELL;
        match self.prices {
            true => (PRICED, PRICED.map(|n| n + gap)),
            false => ([CELL; 2], [PITCH; 2]),
        }
    }
    /// Width of the well with its padding.
    pub fn width(&self) -> f32 {
        let (cell, pitch) = self.cell();
        f32::from(self.cols.max(1) - 1) * pitch[0] + cell[0] + 2. * PADDING
    }
    fn height(&self, rows: usize) -> f32 {
        let (cell, pitch) = self.cell();
        rows.saturating_sub(1) as f32 * pitch[1] + cell[1] + 2. * PADDING
    }
    /// Height of a well that shows this many rows.
    pub fn tall(&self, rows: u16) -> f32 {
        self.height(rows.into())
    }
}

/// The things of one deal as they are shown now.
#[derive(Clone, Debug)]
pub struct List {
    pub deal: Deal,
    pub from: Holder,
    pub cells: Vec<Cell>,
    pub keys: Vec<Key>,
    /// Better or worse than the worn piece, worked out a few per picture.
    pub arrows: Vec<Option<bool>>,
    /// Which cells the search only dims. Empty when it dims none.
    pub dim: Vec<bool>,
    pub folded: bool,
    /// Of everything there, whatever the filter hides.
    pub things: usize,
    pub weight: u32,
    pub worth: u32,
    /// A shut chest, which has to be opened first.
    pub closed: bool,
}
impl List {
    pub fn shown(&self) -> &[Key] {
        if self.folded { &[] } else { &self.keys }
    }
    pub fn find(&self, key: Key) -> Option<&Cell> {
        self.keys
            .iter()
            .position(|&k| k == key)
            .and_then(|n| self.cells.get(n))
    }
    /// Takes the arrows of the list before it, until they are worked out anew.
    pub fn remember(&mut self, old: &Self) {
        let many = old.keys.len();
        for (n, key) in self.keys.iter().enumerate() {
            // Most things are still about where they were.
            let mut places = (0..many).map(|k| (n + k) % many);
            let was = places.find(|&k| old.keys[k] == *key);
            self.arrows[n] = was.and_then(|k| old.arrows[k]);
        }
    }
    pub fn dimmed(&self, n: usize) -> bool {
        self.dim.get(n).copied().unwrap_or(false)
    }
    fn rows(&self) -> usize {
        let cols = usize::from(self.deal.cols.max(1));
        let least = usize::from(self.deal.rows.max(1));
        self.cells.len().div_ceil(cols).max(least)
    }
}

/// One grid of a pane, as far as it can be seen.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub deal: Deal,
    /// Where the heading is, if any of it can be seen.
    pub head: Option<Rect>,
    pub well: Rect,
    /// The places that can be seen, empty ones included.
    pub places: Range<usize>,
}
impl Part {
    pub fn place(&self, n: usize) -> Rect {
        let (cell, pitch) = self.deal.cell();
        let cols = usize::from(self.deal.cols.max(1));
        let [x, y] = [n % cols, n / cols].map(|k| k as f32);
        [
            self.well[0] + PADDING + x * pitch[0],
            self.well[1] + PADDING + y * pitch[1],
            cell[0],
            cell[1],
        ]
    }
}

/// All grids of a pane below each other. `view` is what can be seen of it and
/// `scroll` how far it has been moved. Returns the visible parts and the full
/// height. Only visible rows are ever touched.
pub fn plan(lists: &[&List], view: Rect, scroll: f32) -> (Vec<Part>, f32) {
    let mut out = Vec::new();
    let mut top = 0.;
    for (k, l) in lists.iter().enumerate() {
        if k > 0 {
            top += APART;
        }
        let y = view[1] + top - scroll;
        let seen = |from: f32, tall: f32| from < view[1] + view[3] && from + tall > view[1];
        let mut head = None;
        let mut under = y;
        if l.deal.head {
            head = seen(y, HEADING).then_some([view[0], y, l.deal.width(), HEADING]);
            under += HEADING;
        }
        let rows = if l.folded { 0 } else { l.rows() };
        let tall = if l.folded { 0. } else { l.deal.height(rows) };
        let well = [view[0], under, l.deal.width(), tall];
        let (cell, pitch) = l.deal.cell();
        let row = |y: f32| ((y - under - PADDING) / pitch[1]).floor().max(0.) as usize;
        // The padding of a well that ends with a row reaches into the next one.
        // So little of it is not drawn: only its frame would show.
        const SLIVER: f32 = 2.5;
        let first = view[1] + pitch[1] - cell[1] + SLIVER;
        let cols = usize::from(l.deal.cols.max(1));
        let places = if tall > 0. && seen(under, tall) {
            let last = row(view[1] + view[3] - SLIVER).saturating_add(1);
            row(first).min(rows) * cols..last.min(rows) * cols
        } else {
            0..0
        };
        if head.is_some() || !places.is_empty() {
            out.push(Part {
                deal: l.deal,
                head,
                well,
                places,
            });
        }
        top = under + tall - view[1] + scroll;
    }
    (out, top)
}

/// Every place of a pane where a row begins and ends, the headings included.
/// With the padding of the well around it, as `Deal::tall` counts it.
fn edges(lists: &[&List]) -> impl Iterator<Item = [f32; 2]> {
    let far = [0., 0., 0., f32::MAX];
    let (parts, _) = plan(lists, far, 0.);
    parts.into_iter().flat_map(|part| {
        let (cell, pitch) = part.deal.cell();
        let cols = usize::from(part.deal.cols.max(1));
        let rows = part.places.len().div_ceil(cols);
        let head = part.head.map(|r| [r[1], r[1] + r[3]]);
        let row = move |n: usize| {
            let y = part.well[1] + n as f32 * pitch[1];
            [y, y + cell[1] + 2. * PADDING]
        };
        head.into_iter().chain((0..rows).map(row))
    })
}
/// The height of a well in `room` that cuts no row in the middle. Where not
/// even one row has room below its heading, the well keeps all of it.
pub fn whole(lists: &[&List], room: f32) -> f32 {
    let ends = edges(lists).filter(|[_, end]| *end <= room + 0.5);
    let (last, row) = ends.fold((0., false), |(last, row), [from, end]| {
        (end.max(last), row || end - from > HEADING + 0.5)
    });
    if row { last } else { room }
}
/// The place near `to` where a row lies whole at the upper or the lower edge.
pub fn settle(lists: &[&List], to: f32, view: f32, most: f32) -> f32 {
    let stops = edges(lists).flat_map(|[from, end]| [from, end - view]);
    let stops = stops.filter(|s| (0. ..=most).contains(s)).chain([0., most]);
    let near = stops.min_by(|a, b| (a - to).abs().total_cmp(&(b - to).abs()));
    near.unwrap_or(to)
}

/// Top and height of one cell inside the whole pane, for scrolling to it.
pub fn reach(lists: &[&List], grid: Grid, n: usize) -> Option<(f32, f32)> {
    let far = [0., 0., 0., f32::MAX];
    let (parts, _) = plan(lists, far, 0.);
    let part = parts.iter().find(|p| p.deal.grid == grid)?;
    let [_, y, _, h] = part.place(n);
    Some((y - PADDING, h + 2. * PADDING))
}
