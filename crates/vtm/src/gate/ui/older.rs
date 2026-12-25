//! Old windows for new commands. A new window that has not come over yet would
//! be open and invisible: it would stop a fight and take Esc without a sign.
//! Until then the old window with the same things opens in its place. Whoever
//! brings a window over takes it out of [`panel`], nothing else.
use super::{
    flow::Order,
    window::{BAG, DEFENSES, POWERS, SHEET, Win},
};
use crate::{
    gate::{Action, Gate, Panel, Phase},
    live::Handle,
};

/// The old window with the same things. None for those that have come over, and
/// for those that never had one.
pub(super) fn panel(win: Win, page: u8) -> Option<Panel> {
    Some(match win {
        Win::Character => match page {
            BAG => Panel::Inventory,
            SHEET => Panel::Sheet,
            POWERS => Panel::Maneuvers(3),
            DEFENSES => Panel::Maneuvers(1),
            _ => Panel::Maneuvers(0),
        },
        Win::Party => Panel::Sheet,
        Win::Journal => Panel::Journal,
        Win::Map => Panel::Map,
        _ => return None,
    })
}

impl Gate {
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
