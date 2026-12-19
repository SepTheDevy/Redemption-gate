//! Inventory grids, the placement rule and the cursor-to-cell rule.

use vtm_script::bridge::Guid;

/// A cell: (column, row).
pub type Cell = (u8, u8);

/// One placed item: its cell (the icon's lower-left cell, rows counted up from the grid's bottom row, §3.1 rev 14)
/// and icon size (columns, rows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub item: Guid,
    pub cell: Cell,
    pub size: (u8, u8),
}

impl Placed {
    fn overlaps(&self, cell: Cell, size: (u8, u8)) -> bool {
        let (ax, ay) = (u16::from(self.cell.0), u16::from(self.cell.1));
        let (aw, ah) = (u16::from(self.size.0), u16::from(self.size.1));
        let (bx, by) = (u16::from(cell.0), u16::from(cell.1));
        let (bw, bh) = (u16::from(size.0), u16::from(size.1));
        ax < bx + bw && bx < ax + aw && ay < by + bh && by < ay + ah
    }
}

/// The cell size of the pack grid in pixels: 270 × 128 for 10 × 4 cells (`inventoryPane.nui`, §11).
pub const PACK_CELL_PX: (f32, f32) = (27.0, 32.0);

/// The hot spot of the negative cursor (`cursorNegative`, a 32 × 32 image): its centre.
pub const NEGATIVE_HOT_SPOT: (f32, f32) = (16.0, 16.0);

/// How long a refusal flashes the negative cursor, in ms of the millisecond clock.
pub const NEGATIVE_FLASH_MS: u64 = 250;

/// The negative-cursor flash of a refusal. A refusal starts it at the millisecond
/// clock reading of its frame; the frame's cursor update ([`NegativeFlash::cursor_update`], after the frame's clicks)
/// ends it in the first frame whose reading is at least [`NEGATIVE_FLASH_MS`] after the refusing frame's. A click
/// handled before that update still uses the negative cursor, so a click j frames after the refusal sees the flash
/// when step·(j − 1) < 250 ms (j ≤ 8 under the pinned 33 ms step; O: `m6/flash_end`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NegativeFlash {
    /// The clock reading of the refusing frame while the flash is current.
    since_ms: Option<u64>,
}

impl NegativeFlash {
    /// A refusal in the frame whose clock reads `now_ms` (a refusal during a flash starts it again).
    pub fn refuse(&mut self, now_ms: u64) {
        self.since_ms = Some(now_ms);
    }

    /// Whether the negative cursor is the current cursor image (what a click in this frame uses).
    pub fn current(&self) -> bool {
        self.since_ms.is_some()
    }

    /// The frame's cursor update, after its clicks: the flash ends once the clock reads 250 ms or more past the
    /// refusing frame's reading.
    pub fn cursor_update(&mut self, now_ms: u64) {
        if self
            .since_ms
            .is_some_and(|t| now_ms.saturating_sub(t) >= NEGATIVE_FLASH_MS)
        {
            self.since_ms = None;
        }
    }
}

/// The hot spot of a carried item's icon as the cursor image: its centre, half of 27 × columns by 32 × rows (icon
/// size class, §2 id 17; §11).
pub fn icon_hot_spot(size: (u8, u8)) -> (f32, f32) {
    (
        PACK_CELL_PX.0 * f32::from(size.0) / 2.0,
        PACK_CELL_PX.1 * f32::from(size.1) / 2.0,
    )
}

/// The cell a click in a grid targets: the cell nearest to the lower-left corner of the
/// cursor image as drawn. With `point` the cursor point relative to the grid's lower-left corner (x to the right, y
/// up, rows counted up as in §3.1), `hot` the hot spot's offset from the cursor image's lower-left corner (the centre
/// for every image that can be current when an item is put down) and `cell` the cell size, per axis
/// ⌊(p − h + c / 2) / c⌋ with truncation toward zero:
/// a value just below 0 gives 0, one of −1 or less is outside the grid (`None`). Whether the item's rectangle at the
/// cell lies inside the grid is the placement's test.
pub fn cursor_cell(point: (f32, f32), hot: (f32, f32), cell: (f32, f32)) -> Option<Cell> {
    let axis = |p: f32, h: f32, c: f32| {
        let v = ((f64::from(p) - f64::from(h) + f64::from(c) / 2.0) / f64::from(c)).trunc();
        (0.0..=f64::from(u8::MAX)).contains(&v).then_some(v as u8)
    };
    Some((axis(point.0, hot.0, cell.0)?, axis(point.1, hot.1, cell.1)?))
}

/// A grid of cells holding items that never overlap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    pub cols: u8,
    pub rows: u8,
    /// The placed items, in placement order.
    pub items: Vec<Placed>,
}

impl Grid {
    pub fn new(cols: u8, rows: u8) -> Grid {
        Grid {
            cols,
            rows,
            items: Vec::new(),
        }
    }

    /// Whether the rectangle lies inside the grid.
    pub fn inside(&self, cell: Cell, size: (u8, u8)) -> bool {
        u16::from(cell.0) + u16::from(size.0) <= u16::from(self.cols)
            && u16::from(cell.1) + u16::from(size.1) <= u16::from(self.rows)
            && size.0 > 0
            && size.1 > 0
    }

    /// The distinct items overlapping the rectangle, in placement order.
    pub fn occupants(&self, cell: Cell, size: (u8, u8)) -> Vec<Guid> {
        self.items
            .iter()
            .filter(|p| p.overlaps(cell, size))
            .map(|p| p.item)
            .collect()
    }

    /// Whether the rectangle lies inside and overlaps no item.
    pub fn fits(&self, cell: Cell, size: (u8, u8)) -> bool {
        self.inside(cell, size) && self.occupants(cell, size).is_empty()
    }

    /// The first free spot: rows from row 0 (the grid's bottom row on the screen) upwards, cells left to
    /// right in a row; `None` when the grid is full for that size.
    pub fn first_free(&self, size: (u8, u8)) -> Option<Cell> {
        (0..self.rows)
            .flat_map(|r| (0..self.cols).map(move |c| (c, r)))
            .find(|&cell| self.fits(cell, size))
    }

    /// Put an item at a cell (the caller has checked that it fits).
    pub fn place(&mut self, item: Guid, cell: Cell, size: (u8, u8)) {
        self.items.push(Placed { item, cell, size });
    }

    /// Take an item out; its former placement.
    pub fn remove(&mut self, item: Guid) -> Option<Placed> {
        let i = self.items.iter().position(|p| p.item == item)?;
        Some(self.items.remove(i))
    }

    /// The placement of an item.
    pub fn get(&self, item: Guid) -> Option<Placed> {
        self.items.iter().copied().find(|p| p.item == item)
    }
}
