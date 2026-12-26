//! Levels apply to active voices without restarting a sound or shifting dialogue.
use super::*;
use serde::{Deserialize, Serialize};
use vtm_audio::mixer::Levels;
const LABELS: [&str; 5] = ["Master", "Music", "Dialogue", "Effects", "Ambience"];
const LEFT: i32 = 503;
const WIDTH: i32 = 386;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Audio {
    pub values: [u8; 5],
    pub muted: bool,
    /// Buttons, windows and things in the hand. Only the new settings show it.
    pub interface: u8,
}
impl Default for Audio {
    fn default() -> Self {
        Self {
            values: [100; 5],
            muted: false,
            interface: 100,
        }
    }
}
impl Audio {
    pub fn sanitize(&mut self) {
        for v in &mut self.values {
            *v = (*v).min(100);
        }
        self.interface = self.interface.min(100);
    }
    pub fn levels(&self) -> Levels {
        let [master, music, dialogue, effects, ambience] = self.values;
        Levels {
            master: if self.muted { 0 } else { master },
            music,
            dialogue,
            effects,
            ambience,
            interface: self.interface,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Edit {
    Slider(usize),
    Mute,
    Reset,
}

impl Gate {
    pub(in crate::gate) fn apply_audio(&self) {
        if let Some(mixer) = &self.menu.mixer {
            mixer
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .set_levels(self.settings.audio.levels());
        }
    }
    pub(in crate::gate) fn edit_audio(&mut self, edit: Edit) {
        if self.panel != Panel::Audio {
            return;
        }
        let audio = &mut self.settings.audio;
        match edit {
            Edit::Slider(i) if i < LABELS.len() => {
                self.menu.drag = Some(i);
                self.menu.audio_row = i;
                return;
            }
            Edit::Mute => audio.muted = !audio.muted,
            Edit::Reset => *audio = Audio::default(),
            _ => return,
        }
        self.apply_audio();
        self.save_interface();
    }
    pub(in crate::gate) fn drag_volume(&mut self, cursor: Point, held: bool) {
        let Some(row) = self.menu.drag else {
            return;
        };
        let pos = (self.layout().middle(cursor).0 - LEFT).clamp(0, WIDTH);
        let value = ((pos * 100 + WIDTH / 2) / WIDTH) as u8;
        if self.settings.audio.values[row] != value {
            self.settings.audio.values[row] = value;
            self.apply_audio();
        }
        if !held {
            self.release_volume();
        }
    }
    pub(in crate::gate) fn release_volume(&mut self) {
        if self.menu.drag.take().is_some() {
            self.save_interface();
        }
    }
    pub(in crate::gate) fn nudge_volume(&mut self, i: usize, by: i32) {
        if let Some(value) = self.settings.audio.values.get_mut(i) {
            self.menu.audio_row = i;
            *value = (*value as i32 + by).clamp(0, 100) as u8;
            self.apply_audio();
            self.save_interface();
        }
    }
    pub(super) fn audio_key(&mut self, h: &Handle, k: Dik) -> bool {
        let i = self.menu.audio_row;
        match k {
            Dik::ESCAPE | Dik::RETURN | Dik::NUMPADENTER => self.act(h, Action::Close),
            Dik::UP => self.menu.audio_row = (i + LABELS.len() - 1) % LABELS.len(),
            Dik::DOWN | Dik::TAB => self.menu.audio_row = (i + 1) % LABELS.len(),
            Dik::LEFT | Dik::MINUS => self.nudge_volume(i, -5),
            Dik::RIGHT | Dik::EQUALS => self.nudge_volume(i, 5),
            Dik::HOME => self.nudge_volume(i, -100),
            Dik::END => self.nudge_volume(i, 100),
            Dik::SPACE => self.edit_audio(Edit::Mute),
            _ => {}
        }
        true
    }
    pub(in crate::gate) fn sound_panel(&self, c: &mut Canvas) {
        let audio = self.settings.audio;
        frame(c, [224, 80, 832, 560]);
        c.heading(640, 147, "Sound", 134, PALE);
        flourish(c, 640, 170, 215);
        for (i, label) in LABELS.iter().enumerate() {
            let y = 218 + 60 * i as i32 + if i == 0 { 0 } else { 16 };
            let value = audio.values[i];
            let hot = c.zone(
                [LEFT - 10, y - 23, WIDTH + 20, 46],
                Action::Audio(Edit::Slider(i)),
            );
            let active = hot || self.menu.drag == Some(i) || self.menu.audio_row == i;
            let col = if active { PALE } else { SILVER };
            if active {
                c.rect([260, y - 24, 760, 48], 0x742f1923);
                c.diamond(282, y, 3, GOLD);
            }
            c.txt(300, y + 7, label, col, TITLE);
            let x = LEFT + (WIDTH * value as i32 + 50) / 100;
            c.rect([LEFT, y - 3, WIDTH, 7], 0xff49363b);
            c.rect(
                [LEFT, y - 3, x - LEFT, 7],
                if audio.muted { 0xff725557 } else { RUBY },
            );
            c.line(
                (LEFT, y - 3),
                (x, y - 3),
                if audio.muted { BRONZE } else { 0xffde7481 },
            );
            for j in 0..=4 {
                let t = LEFT + WIDTH * j / 4;
                c.line((t, y - 6), (t, y + 6), BRONZE);
            }
            c.diamond(x, y, 12, INK);
            c.diamond(x, y, 10, if active { PALE } else { GOLD });
            c.diamond(x, y, 6, WINE);
            c.diamond(x - 1, y - 1, 2, PALE);
            c.right(985, y + 6, &format!("{value}%"), col, BODY);
            if i == 0 {
                c.line((290, y + 37), (990, y + 37), 0xff583438);
            }
        }
        flourish(c, 640, 525, 300);
        c.button(
            [295, 558, 205, 45],
            if audio.muted { "Unmute" } else { "Mute All" },
            Action::Audio(Edit::Mute),
            audio.muted,
        );
        c.button(
            [537, 558, 206, 45],
            "Reset Sound",
            Action::Audio(Edit::Reset),
            false,
        );
        c.button([780, 558, 205, 45], "Back", Action::Close, false);
        if audio.muted {
            c.center(640, 192, "Muted", RED, CAPS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_preferences_and_muted_mix_round_trip() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.audio.levels(), Levels::default());
        let mut a = Audio {
            values: [122, 76, 45, 21, 0],
            muted: true,
            interface: 140,
        };
        a.sanitize();
        assert_eq!(
            a.levels(),
            Levels {
                master: 0,
                music: 76,
                dialogue: 45,
                effects: 21,
                ambience: 0,
                interface: 100
            }
        );
        let mut loaded: Audio = serde_json::from_slice(&serde_json::to_vec(&a).unwrap()).unwrap();
        loaded.muted = false;
        assert_eq!(loaded.levels().master, 100);
        assert_eq!(loaded.values, [100, 76, 45, 21, 0]);
        // An older file does not name the level of the interface.
        let old: Audio = serde_json::from_str(r#"{"values":[1,2,3,4,5]}"#).unwrap();
        assert_eq!((old.values, old.interface), ([1, 2, 3, 4, 5], 100));
    }
}
