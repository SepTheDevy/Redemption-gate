//! The two fights that keep the music of the talk before them until the rival falls.
use super::*;

/// The script, its own name for the rival, and the note it keeps once the talk has been held.
/// The script forgets the note with a reload. `note_fights` sets it again.
const FIGHTS: [(&str, &str, &str); 2] = [
    ("MON3_Main", "_Mercurio", "bMercurioConversation"),
    ("ARC4_Main", "_Ardan", "bArdanConversation"),
];

impl Gate {
    /// Tells the scripts that the talk was held before the game was loaded.
    pub(super) fn note_fights(&self) {
        let own = &self.story.originals;
        for (class, _, note) in FIGHTS {
            if let Some(script) = own.script_of(class) {
                own.cast[script].object.set(note, Value::Int(1));
            }
        }
    }

    /// Gives the room its music back as soon as the rival has fallen.
    pub(super) fn end_fights(&mut self, h: &Handle) {
        if self.story.talk.is_some() || self.story.film.is_some() {
            return;
        }
        for (class, rival, note) in FIGHTS {
            let own = &self.story.originals;
            let Some(script) = own.script_of(class) else {
                continue;
            };
            let object = own.cast[script].object.clone();
            let held = matches!(object.field(note), Some(Value::Int(n)) if n != 0);
            let id = own.thing_of(script, rival);
            let key = h.run(|r, _| r.index_of(id)).flatten();
            let fallen = |u: &Unit| Some(u.key) == key && !u.alive();
            if !held || !self.units.iter().any(fallen) {
                continue;
            }
            object.set(note, Value::Int(0));
            let args = [id, self.player_id(), 0].map(Value::Int);
            self.tell_script(h, script, Mode::Scene, ("killed", "(III)V"), &args);
            // The talk after the fight is the Gate's own business.
            let own = &mut self.story.originals;
            own.asked = None;
            own.timers.retain(|t| t.mode != Mode::Scene);
        }
    }
}
