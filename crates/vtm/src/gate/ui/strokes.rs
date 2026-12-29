//! Keys, in the order in which the interface may have them: a text field, a
//! question, a menu, something carried, the front window, the question box of
//! the screen. What nobody wants there is a key of the game, also while a
//! window is open.
use super::{
    field::{Code, Stroke},
    flow::Out,
    gesture::{Mods, Ms},
    screen::hand,
    walk::Way,
    windows::parts,
    wire::Behind,
};
use crate::{
    gate::{Bind, Gate},
    live::Handle,
};
use vtm_platform::input::{Dik, Input};

/// How long a key is held before it goes on by itself, and how fast it does.
const HELD: Ms = 400;
const AGAIN: Ms = 45;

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
        self.ui.wire.held = None;
        let used = self.pressed_key(h, k, false);
        if used && !self.keys.taken.contains(&k) {
            self.keys.taken.push(k);
        }
        if used && self.key_repeats(k) {
            self.ui.wire.held = Some((k, self.ui.wire.now + HELD));
        }
        used
    }
    /// Nothing is played behind a menu that holds the game still. Its keys to
    /// leave, to save, to load and to go to another window still count.
    pub(in crate::gate) fn held_still(&self, k: Dik) -> bool {
        let goes = |a: crate::gate::Action| {
            use crate::gate::Action::*;
            matches!(a, Close | Screen(_) | Save | Load | Open(_))
        };
        self.new_screen()
            && !self.ui.sleeping()
            && self.ui.windows.halted()
            && !self.bound_key(k).is_some_and(goes)
    }
    /// Keys that stay down. What the interface has used does not move the
    /// camera as well, and an arrow key goes on through a list by itself.
    pub(in crate::gate) fn held_keys(&mut self, h: &Handle, input: &Input) {
        self.keys.quiet = self.keyboard_taken();
        self.keys.taken.retain(|k| input.key_down(*k));
        let Some((k, due)) = self.ui.wire.held else {
            return;
        };
        let now = self.ui.wire.now;
        if !self.keys.taken.contains(&k) || !self.key_repeats(k) {
            self.ui.wire.held = None;
        } else if now >= due {
            self.ui.wire.held = Some((k, now + AGAIN));
            self.pressed_key(h, k, true);
        }
    }
    /// Everything else does one thing each time it goes down. Only in a text
    /// does Delete go on.
    fn key_repeats(&self, k: Dik) -> bool {
        match Code::of(k) {
            Some(Code::Up | Code::Down | Code::Left | Code::Right) => true,
            Some(Code::PageUp | Code::PageDown | Code::Char('+' | '-' | '=')) => true,
            Some(Code::Delete) => self.typing(),
            _ => false,
        }
    }
    fn pressed_key(&mut self, h: &Handle, k: Dik, repeat: bool) -> bool {
        if k == Dik::ESCAPE && self.hud.world.selection.take().is_some() {
            return true;
        }
        if !self.awake() {
            return false;
        }
        let Some(code) = Code::of(k) else {
            let above = self.ui.ask.is_some() || self.ui.menu.is_some() || self.typing();
            return above || self.new_screen() && self.screen_key(h, k);
        };
        let mods = self.mods();
        let letter = matches!(code, Code::Char(_) | Code::Space | Code::Back);
        if letter && mods.ctrl == mods.alt && self.typing() {
            // It comes once more, as a letter.
            return true;
        }
        // A map that is being marked ends that before it closes.
        if code == Code::Esc && self.new_screen() && parts::map::step_back(&mut self.ui) {
            return true;
        }
        let s = Stroke {
            repeat,
            ..Stroke::new(code, mods)
        };
        // A page may have something of its own to take back first.
        if code == Code::Esc && self.new_screen() && self.page_takes(h, k) {
            return true;
        }
        // While a text is written only these may mean something else.
        let writes = self.typing() && !matches!(code, Code::Esc | Code::Enter | Code::F(_));
        self.strike(h, s) || self.new_screen() && self.screen_key(h, k) || writes
    }
    /// Gives a key to the interface. True if it was of use there.
    fn strike(&mut self, h: &Handle, s: Stroke) -> bool {
        // An old window has closed since the last picture. Nobody sees the new
        // ones yet, so the key is meant for the game.
        if self.ui.sleeping() {
            return false;
        }
        // The list of a worn place closes before its window.
        if s.code == Code::Esc && parts::character::bag::escape(&mut self.ui) {
            return true;
        }
        let mut used = true;
        for out in self.with_ui(|ui, game| ui.key(s, ui.wire.now, game)) {
            match out {
                // The things in the front window know keys of their own.
                Out::Key(_) => used = self.windows_touch(h, &out, self.ui.wire.now),
                out => self.touch(h, out),
            }
        }
        used
    }
    /// Esc goes to the page in front before it closes anything, unless a
    /// question, a menu, a drag or a text field is above that page.
    fn page_takes(&mut self, h: &Handle, k: Dik) -> bool {
        let ui = &self.ui;
        let above = ui.ask.is_some() || ui.menu.is_some() || ui.carry.is_some();
        if above || ui.focus.is_some() || ui.sleeping() {
            return false;
        }
        let mods = self.mods();
        let Some(all) = self.with_screen(|g, s| parts::press(g, s, k, mods)) else {
            return false;
        };
        for does in all {
            self.does(h, does);
        }
        true
    }
    /// The arrows go through the window in front, and Enter uses what is lit.
    fn walk_key(&mut self, h: &Handle, k: Dik, mods: Mods) -> bool {
        if mods != Mods::default() {
            return false;
        }
        let now = self.ui.wire.now;
        let way = match k {
            Dik::UP => Way::Up,
            Dik::DOWN => Way::Down,
            Dik::LEFT => Way::Left,
            Dik::RIGHT => Way::Right,
            Dik::RETURN | Dik::NUMPADENTER => {
                let Some(all) = self.with_ui(|ui, game| ui.step_in(now, game)) else {
                    return false;
                };
                for out in all {
                    self.touch(h, out);
                }
                return true;
            }
            _ => return false,
        };
        self.ui.step(way, now)
    }
    /// Enter strikes or ends the turn. A window to read keeps it from that,
    /// unless the player gave the key another job.
    fn enter_stays(&self, k: Dik) -> bool {
        let strikes = matches!(self.keys.lookup(k), None | Some(Bind::Proceed | Bind::End));
        matches!(k, Dik::RETURN | Dik::NUMPADENTER)
            && self.mods() == Mods::default()
            && strikes
            && self.ui.holds_enter()
    }
    /// The question box answers to its own keys, and a part may want Esc.
    fn screen_key(&mut self, h: &Handle, k: Dik) -> bool {
        if self.help_key(h, k) {
            return true;
        }
        let mods = self.mods();
        // Whoever goes through a window by keys goes on.
        if self.ui.walking() && self.walk_key(h, k, mods) {
            return true;
        }
        // The page in front knows its own keys.
        if !self.ui.sleeping()
            && let Some(all) = self.with_screen(|g, s| parts::press(g, s, k, mods))
        {
            for does in all {
                self.does(h, does);
            }
            return true;
        }
        if self.walk_key(h, k, mods) {
            return true;
        }
        if self.backdrop() != Some(Behind::World) || self.ui.windows.halted() {
            return self.enter_stays(k);
        }
        if !mods.ctrl && !mods.alt && parts::party::toggle_key(self, k) {
            return true;
        }
        // Shift and a number is a move with a name of its own.
        let named = mods.shift && self.keys.lookup(k).is_some();
        if !mods.ctrl
            && !mods.alt
            && let Some(does) = self.with_screen(|g, s| hand::press(g, s, k, named))
        {
            if let Some(does) = does {
                self.does(h, does);
            }
            return true;
        }
        k == Dik::ESCAPE && self.with_screen(hand::escape) || self.enter_stays(k)
    }
}
