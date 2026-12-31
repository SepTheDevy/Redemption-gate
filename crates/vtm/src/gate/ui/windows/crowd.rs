//! The test window, for the interface scripts and the tests only: two grids with
//! hundreds of invented things side by side and the worn places between them.
//! It shows how a window is put together from the shared parts.
use super::*;
use crate::gate::{
    campaign::Campaign,
    ui::look::{BAR, Foot, Head, PITCH, Paint, WORN, hue::*, left, strong, top},
};
use inventory::Piece;

/// The window that lends its place to the test.
pub const WIN: Win = Win::Party;
/// The room for the worn places between the grids.
const MIDDLE: f32 = 2. * WORN + 13. + 2. * 26.;

/// Puts as many different things into the leader's bag and into the storage.
fn fill(c: &mut Campaign, many: usize) {
    let slots = |i: &Item| i.slot().is_some();
    let wear: Vec<Item> = Item::ALL.iter().copied().filter(slots).collect();
    let loose = [
        Item::Arrow,
        Item::Remedy,
        Item::Torch,
        Item::Rain,
        Item::Thorn,
    ];
    for (side, first) in [(0, 20_000), (1, 40_000)] {
        for (n, i) in loose.into_iter().chain([Item::SCROLLS[0]]).enumerate() {
            match side {
                0 => c.bag.add(i, 12 - n as u16),
                _ => c.stash[i as usize] += 90 - n as u16,
            }
        }
        for n in 0..many {
            // The two sides show different things in the first rows.
            let i = wear[(n * 7 + side * 3) % wear.len()];
            let mut own = Piece::roll(i, inventory::District::Mines, first + n as u64);
            // The scripts and tests ask for them by these numbers.
            own.mark = first + n as u64;
            let gem = [Item::Rain, Item::Thorn][n / 5 % 2];
            if n % 5 == 0 && gem.cut().is_some_and(|c| c.fits(i)) {
                own.slots = own.slots.max(1);
                own.stones[0] = Some(gem);
            }
            if side == 0 {
                c.bag.pieces.0.push(own);
                c.bag.add(i, 1);
            } else {
                c.stored.0.push(own);
                c.stash[i as usize] += 1;
            }
        }
    }
    c.number_goods();
}
impl Gate {
    /// Opens the test window over the running game.
    pub(in crate::gate) fn open_crowd(&mut self, many: usize, now: Ms) {
        fill(&mut self.campaign, many);
        self.items.crowd = true;
        self.ui.windows.show(WIN, 0, now);
    }
}

/// Both grids, as wide as the window lets them be.
pub fn deals(ui: &Ui) -> Vec<Deal> {
    if !ui.windows.open(WIN) {
        return vec![];
    }
    let wide = ui.windows.place(WIN)[2] - 32. - MIDDLE;
    let who = ui.windows.viewed.unwrap_or_default();
    let fit = |d: Deal| {
        let cols = paint::columns(&d, wide / 2. - BAR);
        d.size(cols, 8)
    };
    vec![fit(Deal::bag(WIN, who)), fit(Deal::storage(WIN).pane(1))]
}

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>) {
    let (keys, says) = g.items_foot(p.ui, WIN);
    let (things, weight, _) = g.items.sum(WIN, 1);
    let all = format!("{things} items, {} kg", kilos(weight));
    let head = Head {
        title: "Storage",
        sub: "a window for tests",
        foot: Foot {
            keys,
            right: says.as_deref().unwrap_or(&all),
        },
        ..Head::default()
    };
    let who = p.ui.windows.viewed.unwrap_or_default();
    p.window(WIN, &head, |p, body| {
        let half = g.items.pane_wide(WIN, 0) + BAR;
        let (own, rest) = left(body, half + 26.);
        let (between, other) = left(rest, MIDDLE - 26.);
        side(
            g,
            p,
            [own[0], own[1], half, own[3] - paint::WEIGHT - 12.],
            0,
        );
        g.items_weight(
            p,
            [own[0], own[1] + own[3] - paint::WEIGHT, half - 18.],
            who,
        );
        side(g, p, [other[0], other[1], half, other[3]], 1);
        let ([x, y, ..], places) = top(between, 44.);
        g.small_face(p, [x, y + 3., 30., 30.], who);
        p.say([x + 38., y, 110., 36.], who.name(), strong(16., IVORY));
        for (n, slot) in Slot::ALL.into_iter().enumerate() {
            let at = [n % 2, n / 2].map(|k| k as f32 * (WORN + 13.));
            let r = [places[0] + at[0], places[1] + at[1], WORN, WORN];
            g.items_worn_place(p, r, who, slot);
        }
    });
}
fn side(g: &Gate, p: &mut Paint<'_, '_>, r: spot::Rect, pane: u8) {
    let Some(grid) = g.items.pane(WIN, pane).first().map(|l| l.deal.grid) else {
        return;
    };
    let wide = g.items.pane_wide(WIN, pane);
    let hint = ["Search the bag", "Search the storage"][usize::from(pane)];
    g.items_tools(p, [r[0], r[1], wide], WIN, grid, hint);
    let below = top(r, paint::TOOLS).1;
    // Whole rows, so that no cell is cut while nothing is scrolled.
    let rows = ((below[3] - 12. + 4.) / PITCH).floor();
    g.items_pane(
        p,
        [below[0], below[1], wide, rows * PITCH - 4. + 12.],
        WIN,
        pane,
    );
}
