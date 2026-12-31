//! The music of a fight that lasts over several scenes.
//!
//! A script starts it with the first conversation and ends it with the last. The Gate sets some
//! rooms up anew in between, and a saved game can begin in the middle. Then the music follows the
//! story.
use super::*;
use vtm_game::services::misc::MusicAmbient;
use vtm_script::natives::misc::{Loop, level_of_percent};

const VIRSTANIA: usize = 162;

/// What the room played before the music of the fight, and how loud.
pub(super) type Before = Option<(String, f32)>;

fn tune(j: &Journey) -> Option<&'static str> {
    let hex = &j.story.hex;
    match j.room {
        Place(59) if hex.erik.is_some() && !hex.fled => Some("da_boss_2.mp3"),
        Place(60) if hex.virstania && !j.story.floor(60).defeated.contains(&VIRSTANIA) => {
            Some("da_boss_3.mp3")
        }
        _ => None,
    }
}

impl Gate {
    /// Goes on with the music of the fight in a room that has just been set up.
    pub(super) fn resume_tune(&mut self, h: &Handle) {
        let known = tune(&self.campaign.journey);
        let saved = self.story.originals.tune.take();
        let Some(name) = known.map(str::to_owned).or(saved) else {
            return;
        };
        let before = (h.loop_name(Loop::Music), h.loop_level(Loop::Music));
        if h.start_loop(Loop::Music, &name) {
            h.set_loop_level(Loop::Music, level_of_percent(50));
            let own = &mut self.story.originals;
            own.before = Some(before);
            own.tune = Some(name);
            own.resumed = known.is_none();
        }
        if known.is_some() {
            self.story.originals.fighting = true;
        } else {
            self.note_fights();
        }
    }

    /// The music of the fight for a save in its middle.
    pub(in crate::gate) fn fight_tune(&self) -> Option<String> {
        self.story
            .originals
            .tune
            .clone()
            .filter(|_| self.fighting())
    }

    /// Takes the music of the fight from a save. The room starts it when its scripts are there.
    pub(in crate::gate) fn keep_tune(&mut self, name: Option<String>) {
        self.story.originals.tune = name;
    }

    /// Gives the room its music back when Virstania falls. The script knows how.
    pub(super) fn tune_ends(&mut self, h: &Handle) {
        let now = tune(&self.campaign.journey).is_some();
        let was = std::mem::replace(&mut self.story.originals.fighting, now);
        let over = was && !now && self.campaign.journey.room == Place(60);
        let calm = !self.fighting() && !self.cinematic();
        let own = &mut self.story.originals;
        if own.resumed && calm {
            // The script that would have ended it has forgotten it.
            own.resumed = false;
            own.tune = None;
            if let Some((name, level)) = own.before.take() {
                h.start_loop(Loop::Music, &name);
                h.set_loop_level(Loop::Music, level);
            }
        }
        if let Some(script) = own.script_of("HHX2_23_1").filter(|_| over) {
            let rival = h.run(|r, _| r.guid(VIRSTANIA)).unwrap_or(0);
            let args = [rival, self.player_id(), 0].map(Value::Int);
            self.tell_script(h, script, Mode::Scene, ("killed", "(III)V"), &args);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virstania_has_her_music_until_she_falls() {
        let mut j = Journey {
            room: Place(60),
            ..Default::default()
        };
        assert_eq!(tune(&j), None);
        j.story.hex.virstania = true;
        assert_eq!(tune(&j), Some("da_boss_3.mp3"));
        j.story.floors.entry(60).or_default().defeated.push(162);
        assert_eq!(tune(&j), None);
    }
}
