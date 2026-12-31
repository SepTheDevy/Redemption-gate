//! What a room answers when the company comes in or touches something.
//!
//! What a click on a gate, a lever or a stone means belongs to the Gate's own rules. What it
//! looks like is told by the original's scripts. A deed that needs the way free first waits for
//! the end of the scene.
use super::*;

pub(in crate::gate) const CLICKED: (&str, &str) = ("clicked", "(III)V");

/// A deed of the Gate's own rules that waits until the scene has been seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) enum Then {
    /// Goes on with what was clicked.
    Visit(Visit),
    /// Goes to an entrance of a room.
    Enter(Room, i32),
    /// Clears away what the shards of the Haus de Hexe have opened.
    Hex,
    /// Luther Black is ashes.
    Dawn,
}

/// The mark of the first morning back in Prague.
pub(in crate::gate) const MORNING: i32 = 9010;

/// The switches of the scripts that the Gate's own rules keep. Each is set before its script
/// receives the company.
fn switches(j: &Journey) -> Option<(&'static str, &'static str, i32)> {
    match j.room {
        Place(43) => Some((
            "STE1_Pendulum",
            "bTrapActive",
            i32::from(!j.story.tower.brake),
        )),
        _ => None,
    }
}

impl Originals {
    /// A number or a switch that a script keeps under a name.
    pub(in crate::gate) fn kept(&self, class: &str, field: &str) -> i32 {
        let script = self.script_of(class);
        let kept = script.and_then(|i| self.cast[i].object.field(field));
        kept.map_or(0, |v| v.int())
    }

    pub(in crate::gate) fn keep(&self, class: &str, field: &str, value: i32) {
        if let Some(i) = self.script_of(class) {
            self.cast[i].object.set(field, Value::Int(value));
        }
    }
}

impl Gate {
    pub(in crate::gate) fn set_switches(&self) {
        if let Some((class, field, value)) = switches(&self.campaign.journey) {
            self.story.originals.keep(class, field, value);
        }
    }

    /// How a script opens its room. The hall of Vyšehrad shakes for everyone who comes in.
    pub(super) fn opens(&self, class: &str) -> Mode {
        if class == "VYC4_25_1" && !self.campaign.journey.story.castle.fallen {
            return Mode::Scene;
        }
        hand::opening(class)
    }

    /// The picture rises slowly out of the dark on the first return to Prague.
    pub(super) fn first_light(&mut self, h: &Handle) {
        let j = &mut self.campaign.journey;
        if j.room == Place(63) && j.story.marks.insert(MORNING) {
            h.camera_do(|cam| cam.add_fade(0., 255., 5., false));
        }
    }

    /// Lets a script show what happens to a thing of the room. True while there is something to
    /// see.
    pub(in crate::gate) fn room_answers(
        &mut self,
        h: &Handle,
        class: &str,
        event: (&str, &str),
        key: usize,
    ) -> bool {
        self.open_originals(h);
        let own = &self.story.originals;
        let Some(script) = own.script_of(class) else {
            log::debug!("original: {class} is not in this room");
            return false;
        };
        let thing = h.run(|r, _| r.guid(key)).unwrap_or(0);
        let args = [thing, self.hero().id, own.value_of(script, thing)];
        self.show_moment(h, script, event, args);
        self.hold_beat(h)
    }

    /// Plays the scene with which a room receives the company. True when it has one.
    pub(in crate::gate) fn room_receives(&mut self, h: &Handle, class: &str) -> bool {
        self.open_originals(h);
        let Some(script) = self.story.originals.script_of(class) else {
            return false;
        };
        let args = [self.player_id(), 0].map(Value::Int);
        self.story.originals.asked = None;
        self.tell_script(h, script, Mode::Scene, ("beginscene", "(II)V"), &args);
        self.follow_script_path(h);
        self.hold_beat(h)
    }

    /// Stops the game as long as a script has something to show.
    fn hold_beat(&mut self, h: &Handle) -> bool {
        let own = &self.story.originals;
        if own.beat.is_none() && (own.lingers() || own.walking()) {
            self.stop(h);
            self.story.originals.beat = Some(0);
        }
        self.story.originals.beat.is_some()
    }

    /// Does the deed that has waited for the end of the scene.
    pub(super) fn do_then(&mut self, h: &Handle) {
        match self.story.originals.then.take() {
            Some(Then::Enter(room, n)) => self.reload = Some(self.snapshot().enter(room, n)),
            Some(Then::Hex) => {
                h.run(|r, _| self.hex_scene(r));
            }
            Some(Then::Dawn) => self.luther_burns(h),
            Some(Then::Visit(v)) => {
                let kind = SiteKind::Prague(v);
                if let Some(i) = self.sites.iter().position(|s| s.kind == kind && !s.used) {
                    self.visit(h, i, v);
                }
            }
            None => (),
        }
    }
}
