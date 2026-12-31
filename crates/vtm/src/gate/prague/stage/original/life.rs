//! What goes on in a room by itself: guards, policemen and foes on their rounds, rats, machines
//! that never stop, drips and far bells. The original scripts repeat these for ever.
//!
//! Machines and sounds go on through scenes and fights. Whoever is on his feet waits while there
//! is a fight, and keeps clear of a scene. A foe on his round looks about him as he goes, and
//! leaves the round for good when a fight finds him.
use super::*;
use vtm_game::services::{actor::ActorMovement, thing::Movement};

/// The scripts that only bring a room to life.
const AMBIENT: [&str; 13] = [
    "WalkCycle",
    "WalkCycleLawmen",
    "ClassWander",
    "FeederRatClassWander",
    "RotateAlways",
    "ConveyerBelt",
    "ClassBobbing",
    "ParticleMover",
    "SteamBlast",
    "BatFlying",
    "TorchBearer",
    "StingerSound",
    "StingerSoundMultiWav",
];
/// Nobody walks through a scene that plays this close to him.
const CLEAR: f32 = 700.;
/// Close enough to where he was sent.
const THERE: f32 = 24.;
/// Whoever is held up tries again after this long, and gives up after so many times.
const HELD_UP: i32 = 1_500;
const TRIES: u8 = 4;
/// A foe on his round looks for the company this often.
const LOOKS: i32 = 300;

pub(super) fn ambient(class: &str) -> bool {
    AMBIENT.iter().any(|c| c.eq_ignore_ascii_case(class))
}

/// Somebody on his round.
pub(super) struct Round {
    id: i32,
    to: Pos,
    speed: f32,
    /// He stands still for a scene or a fight.
    waits: bool,
    held: i32,
    tries: u8,
}

impl Gate {
    /// Whether a script of the room may move this person or thing by itself.
    pub(super) fn stirs(&self, h: &Handle, id: i32) -> bool {
        let Some(u) = self.units.iter().find(|u| u.id == id) else {
            // Foes slain on an earlier visit are bodies now, and nobody counts them any more.
            let key = h.run(|r, _| r.index_of(id)).flatten();
            return key.is_none_or(|key| !self.campaign.rests(key));
        };
        let free = u.kind.neutral()
            || !u.dormant()
                && u.kind != Kind::Resident(Resident::Allatius)
                && !self.campaign.journey.scene_waiting(u.key);
        free && u.person.is_none() && u.alive() && !u.engaged
    }

    /// Sends somebody on. The script hears of it when he is there.
    pub(super) fn strolls(&mut self, h: &Handle, id: i32, to: Pos, speed: f32) -> bool {
        let waits = self.must_wait(Movement::position(h, id));
        let went = waits || h.send_to_pos(id, to, speed);
        let rounds = &mut self.story.originals.rounds;
        rounds.retain(|r| r.id != id);
        rounds.push(Round {
            id,
            to,
            speed,
            waits,
            held: 0,
            tries: 0,
        });
        went
    }

    /// A foe who joins a fight leaves his round and stands where he is.
    pub(in crate::gate) fn breaks_off(&mut self, h: &Handle, id: i32) {
        let rounds = &mut self.story.originals.rounds;
        let Some(i) = rounds.iter().position(|r| r.id == id) else {
            return;
        };
        rounds.remove(i);
        hand::things(h).stop(id);
        self.carry_along(id, Movement::position(h, id));
        world::stand(h, id);
    }

    /// Whether a foe who has just moved could notice the company from where he is now.
    fn looks_up(&self, id: i32) -> bool {
        let at = self.hero().at;
        self.units.iter().any(|u| {
            let delta = [at[0] - u.at[0], at[1] - u.at[1]];
            u.id == id
                && !u.kind.neutral()
                && u.detects_at(
                    delta,
                    distance(at, u.at),
                    self.rules.sneaking,
                    self.silence(),
                )
        })
    }

    fn must_wait(&self, at: Pos) -> bool {
        self.fighting()
            || self.panel != Panel::World
            || self.startup
            || self.reload.is_some()
            || self.cinematic() && distance(at, self.hero().at) < CLEAR
    }

    pub(super) fn rounds_tick(&mut self, h: &Handle, step: i32) {
        if self.story.originals.rounds.is_empty() {
            return;
        }
        let things = hand::things(h);
        let mut there = Vec::new();
        let mut near_us = false;
        for mut round in std::mem::take(&mut self.story.originals.rounds) {
            let id = round.id;
            if !self.stirs(h, id) {
                things.stop(id);
                continue;
            }
            let at = Movement::position(h, id);
            let near = distance([at[0], at[1], round.to[2]], round.to) < THERE;
            let wait = self.must_wait(at);
            if wait != round.waits {
                round.waits = wait;
                if wait {
                    things.stop(id);
                } else {
                    h.send_to_pos(id, round.to, round.speed);
                }
            } else if !wait && !things.is_moving(id) {
                round.held += step;
                if near || round.tries >= TRIES {
                    there.push(id);
                    self.carry_along(id, at);
                    continue;
                }
                if round.held >= HELD_UP {
                    round.held = 0;
                    round.tries += 1;
                    h.send_to_pos(id, round.to, round.speed);
                }
            }
            self.carry_along(id, at);
            near_us |= !wait && self.looks_up(id);
            self.story.originals.rounds.push(round);
        }
        for id in there {
            self.has_arrived(h, id, 0);
        }
        let free = self.phase == Phase::Explore && self.ready();
        let looked = &mut self.story.originals.looked;
        *looked += step;
        if near_us && *looked >= LOOKS && free {
            *looked = 0;
            self.detect(h);
        }
    }

    /// Tells the script of a thing that it has got where it was sent.
    pub(super) fn has_arrived(&mut self, h: &Handle, id: i32, frame: i32) -> bool {
        let Some(key) = h.run(|r, _| r.index_of(id)).flatten() else {
            return false;
        };
        let cast = &self.story.originals.cast;
        let Some(script) = (cast.iter()).position(|s| s.key == key && ambient(&s.class)) else {
            return false;
        };
        self.tell_script(
            h,
            script,
            Mode::Life,
            ("arrived", "(III)V"),
            &[Value::Int(id), Value::Int(frame), Value::Int(0)],
        );
        true
    }

    /// Where everything stands that moves by itself, for tests.
    pub(in crate::gate) fn life_told(&self, h: &Handle) -> Vec<String> {
        let cast = &self.story.originals.cast;
        (cast.iter().filter(|s| ambient(&s.class)))
            .filter_map(|s| {
                let id = h.run(|r, _| r.guid(s.key))?;
                let at = Movement::position(h, id);
                let (yaw, turned) = h.run(|r, _| {
                    let t = &r.sim.things[s.key];
                    (t.yaw, t.angles)
                })?;
                Some(format!(
                    "life {} {} at {:.0},{:.0},{:.0} faces {yaw:.2} turned {:.0},{:.0},{:.0}",
                    s.class, s.key, at[0], at[1], at[2], turned[0], turned[1], turned[2]
                ))
            })
            .collect()
    }

    /// The Gate's own idea of where somebody stands goes along with him.
    fn carry_along(&mut self, id: i32, at: Pos) {
        let moved = |from: Pos| distance(from, at) > 1.;
        let unit = (self.units.iter()).position(|u| u.id == id && moved(u.at));
        let site = (self.sites.iter()).position(|s| s.id == id && moved(s.at));
        if unit.is_none() && site.is_none() {
            return;
        }
        let cell = self.map.locate(at).0;
        if let Some(u) = unit.map(|i| &mut self.units[i]) {
            u.condition.face(u.at, at);
            u.at = at;
            u.cell = cell;
        }
        if let Some(s) = site.map(|i| &mut self.sites[i]) {
            s.at = at;
            s.cell = cell;
        }
    }
}
