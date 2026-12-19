//! The conversation screen on the UI runtime: the subtitle
//! pane `subtitle.nui` with its text box `subtitleTextBox`, and the conversation pane `conversationPane.nui` (a dialog
//! pane, menus §2.3) with its answer list `convResponse`. A press on an answer line comes back from the UI as
//! [`crate::ui::Request::PickAnswer`] (menus §5.5: the selection action runs at the press).
//!
//! The answer pane is shown with the mouse cursor, and the pick and the end hide both ([`Ui::set_cursor_shown`],
//! §5.1, §5.3, §7.6; O: in `conv_choice` SPACE skips with the cursor left on the strip after a pick, t = 76, and after
//! an `EndConversation` that closed a shown list, t = 228). The start leaves the cursor's visibility as it is (it sets
//! the cursor's kind, which the UI runtime does not model).
//!
//! The panes are persistent (menus §2.1); the strip is emptied when the subtitle pane opens at a start, as the lists of
//! a persistent pane are refilled on each open, so the colour alternation starts with the first line after it
//! opened.

use std::cell::RefCell;

use super::ports::ConvScreen;
use super::{ANSWER_LIST, CONVERSATION_PANE, SUBTITLE_BOX, SUBTITLE_PANE};
use crate::ui::{Ui, UiHost};

/// The panes closed at a start: the escape menu, the HUD's status-bar pane, the two description
/// panes and the in-game panes, whichever of them are open; no other pane. They stay closed after the end.
pub const CLOSED_AT_START: [&str; 8] = [
    "escapeMenu.nui",
    "statusBarSP.nui",
    "descSmall.nui",
    "descLargeSP.nui",
    "characterPane.nui",
    "questPane.nui",
    "inventoryPane.nui",
    "disciplinePane.nui",
];

fn set_list<H: UiHost>(ui: &mut Ui<H>, pane: &str, element: &str, lines: &[Vec<u8>]) {
    if let Some(p) = ui.pane_mut(pane)
        && let Some(e) = p.find(element)
    {
        p.set_lines(e, lines);
    }
}

impl<H: UiHost> ConvScreen for RefCell<Ui<H>> {
    fn begin(&self) {
        let mut ui = self.borrow_mut();
        for file in CLOSED_AT_START {
            ui.close(file);
        }
        // `hud` §38.5: a network build's large description pane is `descLargeMP`.
        ui.close(crate::ui::rollover::DESC_LARGE_MP);
        ui.build(CONVERSATION_PANE);
        ui.open(SUBTITLE_PANE);
        set_list(&mut ui, SUBTITLE_PANE, SUBTITLE_BOX, &[]);
    }

    fn add_subtitle(&self, text: &[u8], color: [u8; 3]) {
        let mut ui = self.borrow_mut();
        if let Some(p) = ui.pane_mut(SUBTITLE_PANE)
            && let Some(e) = p.find(SUBTITLE_BOX)
        {
            p.add_line(e, text, color);
        }
    }

    fn add_answer(&self, text: &[u8]) {
        let mut ui = self.borrow_mut();
        ui.open(CONVERSATION_PANE);
        ui.set_cursor_shown(true);
        if let Some(p) = ui.pane_mut(CONVERSATION_PANE)
            && let Some(e) = p.find(ANSWER_LIST)
        {
            let color = p.text_color(e);
            p.add_line(e, text, color);
        }
    }

    fn clear_answers(&self) {
        let mut ui = self.borrow_mut();
        set_list(&mut ui, CONVERSATION_PANE, ANSWER_LIST, &[]);
        ui.close(CONVERSATION_PANE);
        ui.set_cursor_shown(false);
    }

    fn end(&self) {
        self.clear_answers();
        self.borrow_mut().close(SUBTITLE_PANE);
    }
}
