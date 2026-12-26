//! The keyboard in the item windows. The keys mean the thing under the pointer
//! or, after an arrow key, the one in the frame.
use super::*;
use crate::gate::ui::{
    field::{Code, Stroke},
    gesture::Mods,
    spot::{Button, Field, Surface, Track},
};

/// Key, what it does, and its name in the help. `Enter`, `T` and `Ctrl+Z` are
/// the same keys as in the rest of the game.
pub const KEYS: [(Code, Verb, &str); 6] = [
    (Code::Enter, Verb::Main, "Equip, use or take"),
    (Code::Char('T'), Verb::Examine, "Examine"),
    (Code::Char('Z'), Verb::Store, "To storage"),
    (Code::Char('V'), Verb::Ware, "Mark as ware"),
    (Code::Char('H'), Verb::Favourite, "Favourite"),
    (Code::Delete, Verb::Drop, "Drop"),
];

impl Items {
    /// The rail of a pane: the first grid stands for all of it.
    pub fn track(&self, win: Win, pane: u8) -> Option<Track> {
        let mut all = self.lists.iter().map(|l| l.deal);
        let first = all.find(|d| d.win == win && d.pane == pane)?;
        Some(Track::Grid(first.grid))
    }
    /// The search Ctrl+F means: that of the side the pointer or the frame of
    /// the arrow keys is on.
    fn searched(&self, ui: &Ui, win: Win) -> Field {
        let x = ui.gesture.at[0];
        let here = ui.spots.iter().filter(|s| s.on == Surface::Win(win));
        let mut below = here.filter(|s| s.rect[0] <= x && x < s.rect[0] + s.rect[2]);
        let grid = below.find_map(|s| match s.wheel {
            Some(Track::Grid(grid)) => Some(grid),
            _ => None,
        });
        let grid = ui.led.map(|l| l.0).or(grid);
        let deals: Vec<Deal> = self.lists.iter().map(|l| l.deal).collect();
        grid.map_or(Field::Search(win), |g| searched_by(&deals, win, g))
    }
}

impl Gate {
    pub(super) fn item_key(
        &mut self,
        h: &Handle,
        ui: &mut Ui,
        s: Stroke,
        now: Ms,
    ) -> Option<Result<(), String>> {
        let full = |win| self.items.lists.iter().any(|l| l.deal.win == win);
        // The window with the thing under the pointer, or the one in front.
        let under = ui.hot.and_then(|h| ui.spot(h.0));
        let under = under.filter(|s| s.key.is_some()).and_then(|s| match s.on {
            Surface::Win(win) => Some(win).filter(|w| full(*w)),
            _ => None,
        });
        let win = under.or(ui.windows.page())?;
        let full = full(win);
        if !full && win != Win::Examine {
            return None;
        }
        let Mods { ctrl, shift, .. } = s.mods;
        match s.code {
            Code::Char('Z') if ctrl => {
                let done = self.undo(h);
                self.items.stale();
                return Some(done);
            }
            Code::Char('F') if ctrl && full => {
                ui.write(self.items.searched(ui, win));
                return Some(Ok(()));
            }
            // One key empties everything in reach, held down it does so once.
            // On the way with the arrow keys Enter takes the one thing they led to.
            // With nothing there the key stays the game's.
            Code::Space | Code::Enter | Code::Char('E')
                if win == Win::Loot
                    && (s.code != Code::Enter || ui.led.is_none())
                    && self.items.near.iter().any(|n| !n.place.goods.is_empty()) =>
            {
                return match s.repeat {
                    true => Some(Ok(())),
                    false => self.pressed(h, ui, Button::TakeAll),
                };
            }
            // Only on the way with the arrow keys. A hand that has moved the
            // pointer since ends the turn with it.
            Code::Space if full && ui.led.is_some() => {
                let (grid, key) = ui.led?;
                let order = self.items_order(grid);
                let mods = Mods {
                    ctrl: true,
                    ..Mods::default()
                };
                ui.picked.click(grid, key, mods, &order);
                return Some(Ok(()));
            }
            _ => {}
        }
        // Over the figure they turn it, which its page does.
        let figure = ui.hot.is_some_and(|h| h.0 == parts::character::bag::NICHE);
        if full
            && !figure
            && let Some((n, grid)) = self.step(win, s.code)
        {
            let key = *self.items.list(grid)?.shown().get(n)?;
            self.items.frame = Some((grid, key));
            ui.lead(grid, key);
            if shift || !ctrl {
                let order = self.items_order(grid);
                ui.picked.click(grid, key, s.mods, &order);
                if shift {
                    ui.picked.loosen(|g, k| self.items_equipped(g, k));
                }
            }
            self.follow_frame(ui, grid, n, now);
            return Some(Ok(()));
        }
        if ctrl {
            return None;
        }
        let verb = KEYS.iter().find(|k| k.0 == s.code)?.1;
        let card = self.items.card.as_ref().map(|c| (c.grid, c.key));
        if win == Win::Examine && !full {
            let (grid, key) = card?;
            ui.picked.only(grid, key);
        } else {
            self.point_at(ui, win);
        }
        // The button names this key, so it answers like the button.
        if verb == Verb::Store && win == Win::Storage && ui.picked.keys.is_empty() {
            return Some(Err("Select items in the bag first.".into()));
        }
        // Without a thing it is a key of the game.
        let grid = ui.picked.grid.filter(|_| !ui.picked.keys.is_empty())?;
        // T closes what T has opened.
        if verb == Verb::Examine
            && ui.windows.open(Win::Examine)
            && ui.picked.keys.iter().any(|key| card == Some((grid, *key)))
        {
            ui.windows.close(Win::Examine, now);
            return Some(Ok(()));
        }
        Some(self.verb(h, ui, verb, now))
    }
    /// What the keys mean: the thing under the pointer with its group, the
    /// selection, or the framed cell.
    fn point_at(&self, ui: &mut Ui, win: Win) {
        let hot = ui.hot.map(|h| h.0).filter(|_| ui.led.is_none());
        let under = hot.and_then(|id| match id {
            Id::Cell(grid, n) => Some((grid, *self.items.list(grid)?.shown().get(usize::from(n))?)),
            Id::Worn(p, s) => Some((Grid::Worn(p), self.items_worn(p, s)?)),
            _ => None,
        });
        if let Some((grid, key)) = under {
            return ui.picked.grab(grid, key);
        }
        let here = |g: Grid| {
            self.items
                .lists
                .iter()
                .any(|l| l.deal.win == win && l.deal.grid == g)
        };
        if ui.picked.keys.is_empty()
            && let Some((grid, key)) = self.items.frame.filter(|f| here(f.0))
        {
            ui.picked.only(grid, key);
        }
    }
    /// Where an arrow key leads. At the edge of a list it goes on in the next
    /// one of the same pane.
    fn step(&self, win: Win, code: Code) -> Option<(usize, Grid)> {
        let far = matches!(code, Code::Home | Code::End | Code::PageUp | Code::PageDown);
        if !far && !matches!(code, Code::Left | Code::Right | Code::Up | Code::Down) {
            return None;
        }
        let full = |l: &&List| l.deal.win == win && !l.shown().is_empty();
        let at = self.items.frame.and_then(|(grid, key)| {
            let l = self.items.list(grid).filter(|l| l.deal.win == win)?;
            Some((l, l.shown().iter().position(|k| *k == key)?))
        });
        let Some((l, n)) = at else {
            // The first arrow key puts the frame on the first thing.
            return Some((0, self.items.lists.iter().find(full)?.deal.grid));
        };
        let pane = self.items.pane(win, l.deal.pane);
        let pane: Vec<&List> = pane.into_iter().filter(|l| !l.shown().is_empty()).collect();
        let k = pane.iter().position(|o| o.deal.grid == l.deal.grid)?;
        let (cols, len) = (usize::from(l.deal.cols.max(1)), l.shown().len());
        let down = |by: usize| {
            let last = (len - 1) / cols;
            if n / cols < last {
                return (k, (n + by * cols).min(len - 1));
            }
            match pane.get(k + 1) {
                Some(next) => (k + 1, (n % cols).min(next.shown().len() - 1)),
                None => (k, n),
            }
        };
        let up = |by: usize| {
            if n >= cols {
                return (k, n.saturating_sub(by * cols).max(n % cols));
            }
            match k.checked_sub(1) {
                Some(k) => {
                    let all = pane[k].shown().len();
                    let start = (all - 1) / cols * cols;
                    (k, (start + n % cols).min(all - 1))
                }
                None => (0, n),
            }
        };
        const PAGE: usize = 6;
        let (k, n) = match code {
            Code::Right if n + 1 < len => (k, n + 1),
            Code::Right if k + 1 < pane.len() => (k + 1, 0),
            Code::Left if n > 0 => (k, n - 1),
            Code::Left if k > 0 => (k - 1, pane[k - 1].shown().len() - 1),
            Code::Down => down(1),
            Code::Up => up(1),
            Code::PageDown => down(PAGE),
            Code::PageUp => up(PAGE),
            Code::Home => (0, 0),
            Code::End => (pane.len() - 1, pane[pane.len() - 1].shown().len() - 1),
            _ => (k, n),
        };
        Some((n, pane[k].deal.grid))
    }
    fn follow_frame(&self, ui: &mut Ui, grid: Grid, n: usize, now: Ms) {
        let Some(deal) = self.items.list(grid).map(|l| l.deal) else {
            return;
        };
        let pane = self.items.pane(deal.win, deal.pane);
        let place = grid::reach(&pane, grid, n);
        if let Some(((top, height), track)) = place.zip(self.items.track(deal.win, deal.pane)) {
            ui.scrolls.show(track, top, height, now);
        }
    }
}
