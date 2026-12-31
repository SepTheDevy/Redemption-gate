//! Machines, pipes and live wires that run by themselves as long as somebody is in the room.
//!
//! The scripts of these things know nothing of the story. They spawn sparks, blood and steam and
//! send their movers round for ever, so they run as written, next to talks and fights alike.
use super::*;

/// The scripts that may run on their own.
const ENGINES: [&str; 5] = [
    "ConveyerHold",
    "FredVarneyCigar",
    "SEW2_ElectricPlate",
    "SEW2_ElectricVertical",
    "SteamBlast",
];

pub(super) fn is_engine(class: &str) -> bool {
    ENGINES.iter().any(|e| e.eq_ignore_ascii_case(class))
}

impl Gate {
    /// The wires over the live floor are dead once the third rail is off.
    pub(super) fn wire_is_dead(&mut self, h: &Handle, t: &Timer) -> bool {
        let script = (t.script - SCRIPT) as usize;
        let own = &self.story.originals;
        let plate = (own.cast.get(script)).is_some_and(|s| &*s.class == "SEW2_ElectricPlate");
        if !plate || self.campaign.journey.story.sewer.rail != 7 {
            return false;
        }
        let mut args = [0; 8].map(Value::Int);
        for a in &mut args[3..7] {
            *a = Value::Float(1.);
        }
        self.tell_script(h, script, t.mode, ("triggered", "(IIIFFFFI)V"), &args);
        true
    }

    /// Tells a machine's script that the company has come by.
    pub(in crate::gate) fn start_engine(&mut self, h: &Handle, class: &str) {
        self.open_originals(h);
        let own = &self.story.originals;
        let Some(script) = own.script_of(class) else {
            return;
        };
        let region = h.run(|r, _| r.guid(own.cast[script].key)).unwrap_or(0);
        let args = [region, self.player_id(), 0].map(Value::Int);
        self.tell_script(h, script, Mode::Life, ("entered", "(III)V"), &args);
    }

    /// The glow of the live rail on whoever has touched it.
    pub(in crate::gate) fn rail_glows(&mut self, h: &Handle, i: usize) {
        use vtm_script::natives::actor::{ActorPort, EffectStart, Magnitude};
        let port = vtm_game::services::actor::ServicesPort(Rc::new(h.clone()));
        port.add_effect(
            self.units[i].id,
            &EffectStart {
                name: "ef_dmg_electric".into(),
                duration_ms: 900,
                magnitude: Magnitude::Value(8.),
                creator: 0,
                flags: 0,
                iparam: 0,
                fparam: 0.,
            },
        );
        let at = self.units[i].at;
        self.opening_sound("electrical_arc_03", at, 0.3);
    }
}
