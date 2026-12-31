//! Where the item windows meet the running game: which grids every window
//! shows, and that every event of the mouse and the keys is offered to them.
//! A window that needs other grids changes its line in `window_deals`.
use super::*;

impl Gate {
    /// The grids of every open window, for `items_frame`.
    pub(in crate::gate) fn window_deals(&mut self, ui: &Ui) -> Vec<Deal> {
        let mut all = Vec::new();
        for n in 0..ui.windows.drawn().len() {
            let w = ui.windows.drawn()[n];
            let who = w.person.or(ui.windows.viewed);
            let who = who.unwrap_or(self.campaign.party.lead);
            // The window the tests of the hand bring along shows one bag.
            #[cfg(test)]
            if ui.wire.probe.is_some() {
                all.push(Deal::bag(w.win, who));
                continue;
            }
            match w.win {
                Win::Character if w.page == super::super::window::BAG => {
                    all.push(parts::character::bag::deal(ui, who))
                }
                Win::Party if self.items.crowd => all.extend(crowd::deals(ui)),
                Win::Party => all.extend(parts::party::deals(self, ui, w.win)),
                Win::Loot => all.extend(parts::loot::deals(self, ui, w.win, who)),
                Win::Storage => all.extend(parts::storage::deals(self, ui, w.win, who)),
                Win::Trade => {
                    let own = self.campaign.people();
                    // Fewer columns where the window is narrow.
                    let cols = parts::trade::columns(ui.windows.place(w.win));
                    let own = own.into_iter().map(|p| Deal::selling(w.win, p));
                    all.extend(own.map(|d| d.size(cols, 1)));
                    all.push(Deal::trader(w.win).pane(1).size(cols, 5));
                    all.push(Deal::sold(w.win).pane(2).size(cols, 1).headed());
                }
                _ => {}
            }
        }
        all
    }
    /// Before every picture of the running game. Without an open window
    /// nothing is read.
    pub(in crate::gate) fn windows_frame(&mut self, ui: &mut Ui, now: Ms) {
        let deals = self.window_deals(ui);
        self.items_frame(ui, &deals, now);
    }
    /// Offers an event to the item windows. False when it is not theirs.
    pub(in crate::gate) fn windows_touch(&mut self, h: &Handle, out: &Out, now: Ms) -> bool {
        let before = self.note.clone();
        let mut ui = std::mem::take(&mut self.ui);
        let done = self.items_do(h, &mut ui, out, now);
        ui.sounds.join(&self.ui.sounds);
        self.ui = ui;
        if let Some(Err(why)) = &done {
            self.note.clone_from(why);
            self.hear_no();
        } else if done.is_some() && self.note != before {
            // Of many things some may have stayed.
            self.answer_no();
        }
        self.windows_heard(&before, matches!(done, Some(Err(_))));
        done.is_some()
    }
    /// The line above the bar lies behind the windows. What a click in one of
    /// them was answered is said there too, see [`Gate::answer`].
    pub(in crate::gate) fn windows_heard(&mut self, before: &str, no: bool) {
        if self.note.is_empty() || (self.note == before && !no) {
            return;
        }
        let say = if no { Say::Bad } else { Say::Plain };
        self.items.said = Some((self.note.clone(), say));
    }
}
