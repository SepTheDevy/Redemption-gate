//! Sounds that follow a sight after a moment, as the timers of the scripts do.
use super::*;

pub(in crate::gate) struct Later {
    left: u32,
    name: &'static str,
    at: Pos,
    gain: f32,
}

impl Gate {
    pub(in crate::gate) fn sound_later(
        &mut self,
        left: u32,
        name: &'static str,
        at: Pos,
        gain: f32,
    ) {
        self.story.originals.later.push(Later {
            left,
            name,
            at,
            gain,
        });
    }

    /// A skipped scene does not make itself heard any more.
    pub(super) fn later_tick(&mut self, dt: u32, skip: bool) {
        let own = &mut self.story.originals;
        if skip {
            own.later.clear();
            return;
        }
        for sound in &mut own.later {
            sound.left = sound.left.saturating_sub(dt);
        }
        let (due, wait): (Vec<_>, Vec<_>) = std::mem::take(&mut own.later)
            .into_iter()
            .partition(|s| s.left == 0);
        own.later = wait;
        for s in due {
            self.opening_sound(s.name, s.at, s.gain);
        }
    }
}
