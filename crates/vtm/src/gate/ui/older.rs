//! Old windows for new commands, and the other way round. A new window that has
//! not come over yet would be open and invisible: it would stop a fight and
//! take Esc without a sign. Until then the old window with the same things
//! opens in its place. Whoever brings a window over sets `READY` in its own
//! file in `windows/parts`, nothing else.
use super::{
    flow::Order,
    window::{
        BAG, CONTROLS, DEFENSES, GOALS, INTERFACE, LOG, MOVES, PICTURE, POWERS, SHEET, SOUND, Win,
    },
    windows::parts,
};
use crate::{
    gate::{Action, Gate, Panel, Phase},
    live::Handle,
};

/// The old window with the same things. None for those that have come over, and
/// for those that never had one.
pub(super) fn panel(win: Win, page: u8) -> Option<Panel> {
    if parts::stands(win, page) {
        return None;
    }
    subject(win, page)
}

fn subject(win: Win, page: u8) -> Option<Panel> {
    Some(match win {
        Win::Character => match page {
            BAG => Panel::Inventory,
            SHEET => Panel::Sheet,
            POWERS => Panel::Maneuvers(3),
            DEFENSES => Panel::Maneuvers(1),
            _ => Panel::Maneuvers(0),
        },
        Win::Party => Panel::Sheet,
        Win::Journal if page == LOG => Panel::Log,
        Win::Journal => Panel::Journal,
        Win::Map => Panel::Map,
        Win::Foe(n) => Panel::Examine(n.into()),
        Win::Settings => match page {
            PICTURE => Panel::Display,
            INTERFACE => Panel::HudSize,
            CONTROLS => Panel::Keys,
            SOUND => Panel::Audio,
            _ => Panel::Options,
        },
        Win::Saves => Panel::Saves,
        Win::Help => Panel::Keys,
        Win::Pause => Panel::Menu,
        Win::End => Panel::Victory,
        Win::Storage => Panel::Camp,
        _ => return None,
    })
}
/// The new window with the same things and its page, once it has come over.
pub(in crate::gate) fn newer(panel: Panel) -> Option<(Win, u8)> {
    twin(panel).filter(|to| parts::stands(to.0, to.1))
}
/// The same, whether it has come over or not.
pub(super) fn twin(panel: Panel) -> Option<(Win, u8)> {
    Some(match panel {
        Panel::Inventory | Panel::Jewels => (Win::Character, BAG),
        Panel::Sheet | Panel::Training => (Win::Character, SHEET),
        Panel::Maneuvers(3) => (Win::Character, POWERS),
        Panel::Maneuvers(1) => (Win::Character, DEFENSES),
        Panel::Maneuvers(_) | Panel::Planner => (Win::Character, MOVES),
        Panel::Loot(_) => (Win::Loot, 0),
        Panel::Camp => (Win::Storage, 0),
        Panel::Examine(n) => (Win::Foe(u8::try_from(n).ok()?), 0),
        Panel::Journal => (Win::Journal, GOALS),
        Panel::Log => (Win::Journal, LOG),
        Panel::Map => (Win::Map, 0),
        Panel::Display | Panel::Options => (Win::Settings, PICTURE),
        Panel::HudSize => (Win::Settings, INTERFACE),
        Panel::Keys => (Win::Settings, CONTROLS),
        Panel::Audio => (Win::Settings, SOUND),
        Panel::Saves => (Win::Saves, 0),
        Panel::Menu => (Win::Pause, 0),
        Panel::Victory => (Win::End, 0),
        _ => return None,
    })
}

impl Gate {
    /// What a player can see in front, for the input replays. The simulation
    /// can still be in the world while a window is taking the keys.
    pub(in crate::gate) fn shown_panel(&self) -> Panel {
        let windows = &self.ui.windows;
        if self.new_screen()
            && let Some(p) = parts::menus::question(self)
        {
            return p;
        }
        if self.new_screen()
            && self.ui.menu.is_some()
            && let Some(i) = self.clickable().into_iter().find_map(|(_, a)| match a {
                Action::Open(Panel::Examine(i)) => Some(i),
                _ => None,
            })
        {
            return Panel::Context(i, 0, 0);
        }
        if self.new_screen()
            && let Some(win) = windows.page()
            && let Some(open) = windows.get(win)
        {
            if win == Win::End && self.phase == Phase::Defeat {
                return Panel::World;
            }
            if win == Win::Character && open.page == SHEET && self.at_coffin() {
                return Panel::Training;
            }
            if win == Win::Loot
                && let Some(k) = self
                    .shelf
                    .trophy
                    .and_then(|at| self.dropped_site(at))
                    .or_else(|| self.items.first_site())
            {
                return Panel::Loot(k);
            }
            if let Some(panel) = subject(win, open.page) {
                return panel;
            }
        }
        self.panel
    }

    /// Opens the new window with the same things instead of an old one, and
    /// tells its page which one was meant. `again`: a second command closes it.
    /// False while it has not come over.
    pub(in crate::gate) fn pass_on(&mut self, old: Panel, again: bool) -> bool {
        if !self.new_screen() {
            return false;
        }
        if parts::menus::asks(self, old) {
            return true;
        }
        let Some((win, page)) = newer(old) else {
            return false;
        };
        let was = (self.panel, self.hud.hidden);
        self.panel = if self.startup {
            Panel::Start
        } else {
            Panel::World
        };
        self.hud.hidden = false;
        if self.backdrop().is_none() {
            // Nothing new can be seen here yet.
            (self.panel, self.hud.hidden) = was;
            return false;
        }
        (self.hud.pinned, self.hud.assigning, self.hud.details) = (None, None, None);
        self.menu.back.clear();
        self.menu.warned = false;
        let now = self.ui.wire.now;
        // What nobody could see is shown first, not closed.
        if again && !was.1 {
            self.ui.windows.toggle(win, page, now);
        } else {
            self.ui.windows.show(win, page, now);
        }
        if self.ui.windows.open(win) {
            parts::called(self, win, page, old);
        }
        true
    }
    /// The game opens many windows by itself: a chest, a body, after a rest.
    pub(super) fn bring_over(&mut self) {
        if self.panel != Panel::World {
            self.pass_on(self.panel, false);
        }
    }
    /// Opens the old window for a command. False when there is none.
    pub(super) fn open_older(&mut self, h: &Handle, order: Order) -> bool {
        let (who, win, page) = match order {
            Order::Toggle(win, page) => (None, win, page),
            Order::Open(who, win, page) => (Some(who), win, page),
            _ => return false,
        };
        let Some(panel) = panel(win, page) else {
            return false;
        };
        // An old window can only show the one who leads.
        if let Some(p) = who.filter(|&p| p != self.campaign.party.lead) {
            if self.phase == Phase::Explore {
                self.act(h, Action::Lead(p));
            } else {
                let lead = self.campaign.party.lead.name();
                self.note = format!("In a fight this shows only {lead}, whose turn it is.");
            }
            // The game may refuse another leader and says why itself.
            if p != self.campaign.party.lead {
                return true;
            }
        }
        self.act(h, Action::Open(panel));
        true
    }
}
