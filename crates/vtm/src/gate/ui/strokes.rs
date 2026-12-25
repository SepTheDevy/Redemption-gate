//! Keys, in the order in which the interface may have them: a text field, a
//! question, a menu, something carried, the front window, the question box of
//! the screen. What nobody wants there is a key of the game, also while a
//! window is open.
use super::{
    field::{Code, Stroke},
    flow::Out,
    gesture::Mods,
    screen::hand,
};
use crate::{gate::Gate, live::Handle};
use vtm_platform::input::Dik;

impl Gate {
    /// Letters are being written now. They come as letters of the player's own
    /// keyboard, not as keys.
    fn typing(&self) -> bool {
        let ui = &self.ui;
        let entry = ui.ask.as_ref().is_some_and(|a| a.entry().is_some());
        self.awake() && (ui.focus.is_some() || entry)
    }
    /// A text field or a question has the keyboard. Keys that are only held,
    /// like those for the camera, must not reach the game either.
    pub(in crate::gate) fn keyboard_taken(&self) -> bool {
        self.awake() && (self.ui.focus.is_some() || self.ui.ask.is_some())
    }
    /// What was typed since the last frame. A letter belongs to a field that was
    /// open already: the key that opens one does not write into it.
    pub(in crate::gate) fn typed(&mut self, h: &Handle, letters: &[u8]) {
        for &c in letters {
            if !self.typing() {
                return;
            }
            let (code, text) = match c {
                8 => (Code::Back, None),
                b' ' => (Code::Space, Some(' ')),
                33..=126 | 160..=255 => {
                    let c = char::from(c);
                    (Code::Char(c.to_ascii_uppercase()), Some(c))
                }
                _ => continue,
            };
            let (mods, repeat) = (Mods::default(), false);
            self.strike(
                h,
                Stroke {
                    code,
                    mods,
                    text,
                    repeat,
                },
            );
        }
    }
    /// A key going down. False when it is one for the game.
    pub(in crate::gate) fn stroke(&mut self, h: &Handle, k: Dik) -> bool {
        if !self.awake() {
            return false;
        }
        let Some(code) = Code::of(k) else {
            return self.ui.ask.is_some() || self.ui.menu.is_some();
        };
        let mods = self.mods();
        let letter = matches!(code, Code::Char(_) | Code::Space | Code::Back);
        if letter && mods.ctrl == mods.alt && self.typing() {
            // It comes once more, as a letter.
            return true;
        }
        self.strike(h, Stroke::new(code, mods)) || self.new_screen() && self.screen_key(h, k)
    }
    /// Gives a key to the interface. True if it was of use there.
    fn strike(&mut self, h: &Handle, s: Stroke) -> bool {
        // An old window has closed since the last picture. Nobody sees the new
        // ones yet, so the key is meant for the game.
        if self.ui.sleeping() {
            return false;
        }
        let mut used = true;
        for out in self.with_ui(|ui, game| ui.key(s, ui.wire.now, game)) {
            match out {
                Out::Key(_) => used = false,
                out => self.touch(h, out),
            }
        }
        used
    }
    /// The question box answers to its own keys, and a part may want Esc.
    fn screen_key(&mut self, h: &Handle, k: Dik) -> bool {
        let mods = self.mods();
        if !mods.ctrl
            && !mods.alt
            && let Some(does) = self.with_screen(|g, s| hand::press(g, s, k))
        {
            if let Some(does) = does {
                self.does(h, does);
            }
            return true;
        }
        k == Dik::ESCAPE && self.with_screen(hand::escape)
    }
}
