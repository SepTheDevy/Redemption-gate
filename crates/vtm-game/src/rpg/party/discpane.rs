//! The discipline pane's layout: its tabs, slots, the five visible tab
//! buttons `discTab0` … `discTab4` and slots, scrolled with `discTabScroll1` / `2` and `discScroll1` / `2`, on the
//! advancement screen (where the level −1 instances are shown, each slot with its "+" button `advDisc<n>`) and outside
//! it.

use vtm_script::bridge::Guid;

use super::data::PartyData;
use super::host::{DisciplineLevel, PartyHost};
use super::system::PartySystem;

/// The level-marks image of a discipline-pane slot: `discLevels<k>` with k = level + 1 (0 .. 5), and
/// `discLevels0` (five unlit marks) for a slot without a discipline.
pub fn marks_image(level: Option<i32>) -> String {
    let k = level.map_or(0, |l| (l + 1).clamp(0, 5));
    format!("discLevels{k}")
}

/// The virtual top of the level marks of visible slot n (§5.2 rev 6: layout y 343, 306, 269, 232, 195 from the pane's
/// bottom, boxes 56 × 12).
pub fn marks_top(n: usize) -> i32 {
    125 + 37 * n as i32
}

/// Tab buttons and slots visible at a time.
pub const VISIBLE: usize = 5;

/// The pane's scroll and selection state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PaneState {
    /// The first visible tab (index into the tabs).
    pub first_tab: usize,
    /// The current tab (index into the tabs).
    pub tab: usize,
    /// The first visible slot of the current tab.
    pub first_slot: usize,
}

/// A pane element that changes the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneControl {
    /// `discTab<k>` or the icon `discTabIcon<k>` lying over it (rev 8): the visible tab k becomes current.
    Tab(usize),
    /// `discTabScroll1` (back) / `discTabScroll2` (forward).
    TabScroll(bool),
    /// `discScroll1` (back) / `discScroll2` (forward).
    SlotScroll(bool),
}

impl PaneControl {
    /// The control of an element name (ASCII case ignored).
    pub fn of_element(element: &str) -> Option<PaneControl> {
        let e = element.to_ascii_lowercase();
        if let Some(k) = e.strip_prefix("disctabscroll") {
            return match k {
                "1" => Some(PaneControl::TabScroll(false)),
                "2" => Some(PaneControl::TabScroll(true)),
                _ => None,
            };
        }
        if let Some(k) = e
            .strip_prefix("disctabicon")
            .or_else(|| e.strip_prefix("disctab"))
        {
            return k
                .parse::<usize>()
                .ok()
                .filter(|&k| k < VISIBLE)
                .map(PaneControl::Tab);
        }
        match e.as_str() {
            "discscroll1" => Some(PaneControl::SlotScroll(false)),
            "discscroll2" => Some(PaneControl::SlotScroll(true)),
            _ => None,
        }
    }
}

/// The tabs of a player: the groups of which it has at least one instance (any level, −1 included), in
/// `game.ndg` group order.
pub fn tabs(data: &PartyData, instances: &[DisciplineLevel]) -> Vec<String> {
    data.group_order()
        .into_iter()
        .filter(|g| {
            instances
                .iter()
                .any(|(n, _)| data.discipline(n).is_some_and(|d| d.group == *g))
        })
        .collect()
}

/// The slots of a tab: the player's instances of the group's disciplines in the group's own order
/// (`game.ndd` order within the group); outside the advancement screen the instances at level −1 are left out.
pub fn slots(
    data: &PartyData,
    instances: &[DisciplineLevel],
    group: &str,
    advancement: bool,
) -> Vec<DisciplineLevel> {
    data.disciplines()
        .iter()
        .filter(|d| d.group == group)
        .filter_map(|d| {
            instances
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(&d.name))
        })
        .filter(|(_, l)| advancement || *l >= 0)
        .cloned()
        .collect()
}

impl<H: PartyHost> PartySystem<H> {
    /// The player the pane shows: the advanced player on the screen, else the current player.
    pub fn pane_player(&self) -> Option<Guid> {
        self.advancing()
            .or_else(|| Some(self.current()).filter(|&p| p != 0))
    }

    /// The pane's state: rev 8 §5.2, the current tab and the tab row's scroll are those remembered for the player the
    /// pane shows (the first tab, unscrolled, for a player not shown before).
    pub fn pane_state(&self) -> PaneState {
        let player = self.pane_player();
        let st = self.st.borrow();
        let mut s = st.pane;
        if let Some(p) = player {
            let (tab, first_tab) = st.pane_tabs.get(&p).copied().unwrap_or((0, 0));
            s.tab = tab;
            s.first_tab = first_tab;
        }
        s
    }

    /// The tabs of the shown player.
    pub fn pane_tabs(&self) -> Vec<String> {
        self.pane_player()
            .map(|p| tabs(&self.data, &self.host.disciplines(p)))
            .unwrap_or_default()
    }

    /// The visible tab buttons 0..4: the group each shows.
    pub fn visible_tabs(&self) -> Vec<String> {
        let first = self.pane_state().first_tab;
        self.pane_tabs()
            .into_iter()
            .skip(first)
            .take(VISIBLE)
            .collect()
    }

    /// The slots of the current tab.
    pub fn pane_slots(&self) -> Vec<DisciplineLevel> {
        let Some(p) = self.pane_player() else {
            return Vec::new();
        };
        let inst = self.host.disciplines(p);
        let t = tabs(&self.data, &inst);
        let st = self.pane_state();
        match t.get(st.tab.min(t.len().saturating_sub(1))) {
            Some(g) => slots(&self.data, &inst, g, self.advancing().is_some()),
            None => Vec::new(),
        }
    }

    /// The discipline in visible slot `n` (0..4) of the pane, `None` for an empty slot.
    pub fn visible_discipline(&self, n: usize) -> Option<String> {
        if n >= VISIBLE {
            return None;
        }
        let first = self.pane_state().first_slot;
        self.pane_slots().get(first + n).map(|(d, _)| d.clone())
    }

    /// A tab or scroll button of the pane (D for the scrolling: one tab or slot per press, within the list). Rev 8
    /// §5.2 "Tab press": a press on visible tab k (a shown one) makes it current and fills its slots; then a press on
    /// the first visible tab scrolls the row one tab back and one on the last one tab on, each only as far as the row
    /// can scroll. The tab and the row's scroll are kept for the player the pane shows.
    pub fn pane_control(&self, c: PaneControl) {
        let n_tabs = self.pane_tabs().len();
        let n_slots = self.pane_slots().len();
        let player = self.pane_player();
        let mut state = self.pane_state();
        let s = &mut state;
        match c {
            PaneControl::Tab(k) => {
                if s.first_tab + k < n_tabs {
                    s.tab = s.first_tab + k;
                    s.first_slot = 0;
                    if k == 0 {
                        s.first_tab = s.first_tab.saturating_sub(1);
                    } else if k == VISIBLE - 1 && s.first_tab + VISIBLE < n_tabs {
                        s.first_tab += 1;
                    }
                }
            }
            PaneControl::TabScroll(forward) => {
                if forward {
                    if s.first_tab + VISIBLE < n_tabs {
                        s.first_tab += 1;
                    }
                } else {
                    s.first_tab = s.first_tab.saturating_sub(1);
                }
            }
            PaneControl::SlotScroll(forward) => {
                if forward {
                    if s.first_slot + VISIBLE < n_slots {
                        s.first_slot += 1;
                    }
                } else {
                    s.first_slot = s.first_slot.saturating_sub(1);
                }
            }
        }
        let mut st = self.st.borrow_mut();
        st.pane = state;
        if let Some(p) = player {
            st.pane_tabs.insert(p, (state.tab, state.first_tab));
        }
    }
}
