//! The convent under attack: who cowers, and what Anezka holds when it is over.
use super::*;
use vtm_script::natives::actor::ActorPort;

/// Anezka in the hall on the night of the attack.
const ANEZKA: &str = "anezka";
const LOCKET: &str = "weapLocket";

fn anezka(h: &Handle) -> Option<i32> {
    h.run(|r, _| {
        let key = r.world.things.iter().position(|t| t.tmpl == ANEZKA)?;
        Some(r.guid(key))
    })
    .flatten()
}

fn holds_locket(h: &Handle, id: i32) -> bool {
    h.on(id, |r, i, _| {
        let held = r.world.things[i].wielded.as_deref();
        held.is_some_and(|w| w.eq_ignore_ascii_case(LOCKET))
    })
    .unwrap_or(false)
}

impl Gate {
    /// The first fight starts by sight here, often before anybody has come to the place where the
    /// script waits. The women are afraid from its first moment.
    pub(in crate::gate) fn women_cower(&mut self, h: &Handle) {
        if self.campaign.journey.room != Room::Night {
            return;
        }
        let own = &self.story.originals;
        let Some(script) = own.script_of("CNVT_3_1") else {
            return;
        };
        let region = own.thing_of(script, "_OtherRoomRegion");
        let args = [region, self.hero().id, own.value_of(script, region)];
        // The script has a mark of its own and does this only once.
        self.show_moment(h, script, ("entered", "(III)V"), args);
    }

    /// Whether the attack on the convent is over. Torch and shield have no place in what follows.
    pub(in crate::gate) fn convent_calm(&self) -> bool {
        let j = &self.campaign.journey;
        let talk = self.story.talk.as_ref().map(|t| t.cue);
        j.room == Room::Assault
            && (j.watch.witness || matches!(talk, Some(Cue::Witness | Cue::Locket)))
    }

    /// The scene before gives Anezka the locket. Whoever loads a game in between sees it too.
    pub(super) fn locket_in_hand(&self, h: &Handle) {
        if let Some(id) = anezka(h).filter(|id| !holds_locket(h, *id)) {
            hand::actors(h).override_weapon(id, LOCKET, false, false);
        }
    }

    /// Christof has it now, also when nobody has watched.
    pub(in crate::gate) fn locket_given(&self, h: &Handle) {
        if let Some(id) = anezka(h).filter(|id| holds_locket(h, *id)) {
            hand::actors(h).cancel_weapon_override(id);
        }
    }
}
