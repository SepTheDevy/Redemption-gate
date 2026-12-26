//! A player can never lock himself out. Esc always opens the menu and can get
//! no other job (see `keys/book.rs`), the answer to an attack cannot be hidden,
//! and what makes the game hard to use is named here with one click to mend it.
use super::{
    super::super::{Gate, interface::INTERFACE_SIZE, menu::Audio},
    super::{screen::place::Part, windows::parts::settings::LEAST},
};

/// What one click mends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Show every part of the screen.
    Parts,
    /// Sound on, and loud enough to hear.
    Sound,
    /// The biggest interface this window holds.
    Size,
}
/// A warning above the settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rescue {
    pub way: Way,
    pub text: String,
    pub button: &'static str,
}

/// The size of the interface a window really gets, in percent of the usual one.
/// `least` is what the open windows need, in units.
pub fn shown_size((w, h): (u32, u32), chosen: u32, least: (u32, u32)) -> u32 {
    let side = |a: u32, b: u32| f64::from(a.max(1)) / f64::from(b.max(1));
    let usual = side(w, 1280).min(side(h, 720));
    let most = side(w, least.0).min(side(h, least.1)) / usual * 100.;
    chosen.min((most + 0.001) as u32)
}

impl Gate {
    /// Everything that could lock the player out now. `least` as in
    /// [`shown_size`], for the settings window itself.
    pub(in crate::gate) fn rescues(&self, least: (u32, u32)) -> Vec<Rescue> {
        let s = &self.settings;
        let mut list = vec![];
        let mut warn = |way, text: String, button| list.push(Rescue { way, text, button });
        let gone = |p: Part| p == Part::Choice || !s.screen.shows(p);
        if Part::ALL.into_iter().all(gone) {
            let text = "All parts of the screen are hidden. Esc still opens the menu.";
            warn(Way::Parts, text.into(), "Show all");
        }
        if s.audio.muted {
            warn(Way::Sound, "The sound is off.".into(), "Sound on");
        } else if s.audio.values[0] == 0 {
            let text = "The volume of everything is at zero.";
            warn(Way::Sound, text.into(), "Sound on");
        } else if s.audio.values[1..] == [0; 4] {
            let text = "Music, speech, effects and surroundings are all at zero.";
            warn(Way::Sound, text.into(), "Sound on");
        }
        let shown = self.fitting(least);
        if self.display.pixels.0 > 0 && shown < s.interface_size {
            let text = format!("This window has room for {shown}% of the interface size.");
            warn(Way::Size, text, "Use that");
        }
        list
    }
    /// The size this window has room for. There is none below the smallest one,
    /// so nothing can be mended there.
    fn fitting(&self, least: (u32, u32)) -> u32 {
        let shown = shown_size(self.display.pixels, self.settings.interface_size, least);
        shown.max(INTERFACE_SIZE[0])
    }
    /// After a key changed the size: never more than this window shows, so the
    /// key back is seen at the first press.
    pub(in crate::gate) fn size_to_room(&mut self) {
        let set = self.settings.interface_size;
        let known = self.display.pixels.0 > 0;
        let shown = if known { self.fitting(LEAST) } else { set };
        self.note = if shown < set {
            let most = shown / 10 * 10;
            self.tune(|s| s.interface_size = most);
            format!("This window has no room for more than {most}%.")
        } else {
            format!("Interface size {set}%.")
        };
    }
    pub(in crate::gate) fn rescue(&mut self, way: Way, least: (u32, u32)) {
        match way {
            Way::Parts => self.tune(|s| s.screen.hidden.clear()),
            Way::Sound => {
                self.tune(|s| {
                    s.audio.muted = false;
                    if s.audio.values[0] == 0 {
                        s.audio.values[0] = 50;
                    }
                    if s.audio.values[1..] == [0; 4] {
                        s.audio.values[1..].copy_from_slice(&Audio::default().values[1..]);
                    }
                });
                self.apply_audio();
            }
            Way::Size => {
                let shown = self.fitting(least);
                // Down to a whole step, the next one would not fit.
                self.tune(|s| s.interface_size = shown / 10 * 10);
            }
        }
    }
}
