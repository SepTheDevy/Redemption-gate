//! In the hold of the freighter Christof hears a heart beat, once a second.
use super::*;

const BEAT_MS: u32 = 1_000;

impl Gate {
    /// It beats from the first sight of the hold until the nightmare lets go of him.
    pub(in crate::gate::prague::stage) fn pulse(&mut self, dt: u32) {
        let own = &mut self.story.originals;
        own.pulse += dt;
        if own.pulse >= BEAT_MS {
            own.pulse %= BEAT_MS;
            self.opening_sound("blood_drain_fast_lp", self.hero().at, 0.26);
        }
    }

    pub(super) fn dream_pulse(&mut self, dt: u32) {
        if matches!(&self.story.talk, Some(t) if t.cue == Cue::Nightmare) {
            self.pulse(dt);
        }
    }
}
