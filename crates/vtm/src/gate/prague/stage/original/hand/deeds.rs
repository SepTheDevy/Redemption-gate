//! Shots, deaths and exits of people who only belong to a scene.
//!
//! The scripts call the game's own attacks for them. Here nobody of a scene enters the fight's
//! ledger: a shot is seen and heard, whoever it is meant for falls, and no numbers change.
use super::*;

/// Damage from which a script means death.
const DEADLY: f32 = 1_000.;
/// Scripts whose people leave the scene for good when it is over. The scripts of all other
/// rooms only tidy up what the Gate's own story decides.
const EXITS: [&str; 9] = [
    "WEST_28_1_Main",
    "SET4_29_2_Main",
    "SET4_31_1_Main",
    "CARG_32_1",
    "FAC4_Main",
    "SEW3_Main",
    "WAR3_Main",
    "FLS1_Main",
    "SEW4_Main",
];

impl Hand<'_> {
    pub(super) fn deed(&mut self, c: &Call<'_>) -> Option<Value> {
        if self.mode != Mode::Scene {
            return None;
        }
        let id = c.guid();
        let done = match c.name {
            "ActorActionAttack" => self.shoot(id, c.int(0), c.int(1)),
            "DamageActor" if c.float(0) >= DEADLY => self.fell(id),
            "Remove" => self.leaves(id),
            _ => false,
        };
        done.then_some(Value::Int(1))
    }

    /// Nobody of the company and nobody who fights.
    fn extra(&self, id: i32) -> Option<usize> {
        let fights = self.gate.units.iter().any(|u| u.id == id);
        self.key(id).filter(|_| !fights)
    }

    fn shoot(&mut self, id: i32, target: i32, motion: i32) -> bool {
        let Some(shooter) = self.extra(id).filter(|_| self.key(target).is_some()) else {
            return false;
        };
        if self.gate.story.originals.hushed {
            return true;
        }
        let mut at = self.things.get_position(id);
        let to = self.things.get_position(target);
        CombatWorld::face(self.h, id, to);
        self.pose(id, motion, false, 30.);
        self.gate.opening_sound("pistol_small_01", at, 0.28);
        let far = (to[0] - at[0]).hypot(to[1] - at[1]).max(1.);
        at[0] += (to[0] - at[0]) / far * 29.;
        at[1] += (to[1] - at[1]) / far * 29.;
        at[2] += 52.;
        self.h.run(|r, _| {
            let now = r.scene.game_ms;
            r.scene.sweep.flash(now, at.map(f64::from), 1);
        });
        self.gate.film_shot(self.h, shooter, target);
        true
    }

    /// Falls and stays where he fell. The scripts hear of it as of any other death.
    fn fell(&mut self, id: i32) -> bool {
        if self.extra(id).is_none() {
            return false;
        }
        self.own().posed.remove(&id);
        aftermath::fell(self.h, id, self.gate.story.originals.hushed);
        self.own().fallen.push(id);
        true
    }

    fn leaves(&mut self, id: i32) -> bool {
        let own = &self.gate.story.originals;
        let exit =
            (own.cast.iter()).any(|s| EXITS.iter().any(|e| e.eq_ignore_ascii_case(&s.class)));
        let Some(key) = self
            .extra(id)
            .filter(|_| exit && !own.spawned.contains(&id))
        else {
            return false;
        };
        self.own().posed.remove(&id);
        self.own().walks.retain(|w| w.thing != id);
        self.h.run(|r, _| {
            r.sim.stop(key);
            r.gone[key] = true;
        });
        true
    }
}
