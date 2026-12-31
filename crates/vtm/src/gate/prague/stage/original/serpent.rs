//! Lucretia's serpent is beaten, yet it only dies with the decision over her heart.
use super::*;

/// The serpent's place among the things of the temple hall.
const SERPENT: usize = 161;

impl Gate {
    /// It writhes while the coterie talks. First the heart is drained or crushed, and then the serpent dies of it.
    pub(in crate::gate::prague::stage) fn serpent_line(&self, h: &Handle, t: &Talk) {
        if t.cue != Cue::HeartChoice {
            return;
        }
        match (t.line, t.pauses) {
            (0, 0) => self.serpent(h, |h, id| Self::cast_motion(h, id, "special1", true)),
            (1, 2) => self.serpent_dies(h, false),
            _ => (),
        }
    }

    /// The end of the talk, watched or skipped, always leaves it dead.
    pub(in crate::gate) fn serpent_dies(&self, h: &Handle, skipped: bool) {
        self.serpent(h, |h, id| aftermath::fell(h, id, skipped));
    }

    /// Beaten, but the heart is still whole.
    pub(in crate::gate) fn writhing(&self, key: usize) -> bool {
        let j = &self.campaign.journey;
        key == SERPENT && j.room == Place(89) && !j.story.heart.decided()
    }

    fn serpent(&self, h: &Handle, act: impl Fn(&Handle, i32)) {
        if self.campaign.journey.room != Place(89) {
            return;
        }
        let id = h.run(|r, _| (!r.gone[SERPENT]).then(|| r.guid(SERPENT)));
        if let Some(id) = id.flatten() {
            act(h, id);
        }
    }
}
