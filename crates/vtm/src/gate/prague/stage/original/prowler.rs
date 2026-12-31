//! The werewolf behind the fence.
//!
//! When the company comes back from the Setites with the heart, a werewolf breaks through the
//! boards of an alley. The original starts a fight there. The Gate knows the foes of every room
//! beforehand, so here the beast shows itself and leaves the way it came.
use super::*;
use vtm_game::sim::walk::stub::MoveKind;

/// The mark of the story that the beast has been seen.
const SEEN: i32 = 9401;
const CLASS: &str = "EAST_30_1_Main";
/// When it stands in the alley, when it turns back and when it is out of sight.
const ROARS: u32 = 1_400;
const TURNS: u32 = 4_200;
const GONE: u32 = 5_500;
/// The gap in the fence, and how far it comes on through it: it stops short of the hero, but
/// near enough to be seen through the rain.
const GAP: Pos = [1188., 1830., 0.];
const FARTHEST: f32 = 1_990.;
const REACH: f32 = 160.;
const SPEED: f32 = 260.;

pub(super) struct Prowl {
    wolf: i32,
    den: Pos,
    ms: u32,
}

impl Gate {
    fn in_wolf_alley(&self) -> bool {
        self.campaign.journey.room == Place(79) && self.campaign.journey.story.heart.found
    }

    /// The boards of the fence, as the scripts of its three parts name them.
    fn boards(&self, h: &Handle) -> Vec<usize> {
        let own = &self.story.originals;
        let parts = (own.cast.iter().enumerate())
            .filter(|(_, s)| s.class.eq_ignore_ascii_case("ClassBreakable"))
            .map(|(i, _)| i);
        let names = ["_gib1", "_gib2", "_gib3", "_gib4", "_gib5"];
        let ids: Vec<_> = parts
            .flat_map(|i| names.map(|n| own.thing_of(i, n)))
            .collect();
        h.run(|r, _| ids.iter().filter_map(|id| r.index_of(*id)).collect())
            .unwrap_or_default()
    }

    /// The fence stays broken once the beast has come through.
    pub(super) fn mend_no_fence(&self, h: &Handle) {
        if self.in_wolf_alley() && self.campaign.told(SEEN) {
            shards::clear_away(h, &self.boards(h));
        }
    }

    /// Lets the beast out when somebody comes by. True when it has come.
    pub(super) fn wolf_comes(&mut self, h: &Handle) -> bool {
        if !self.in_wolf_alley()
            || self.campaign.told(SEEN)
            || self.cinematic()
            || self.may_move_now().is_err()
        {
            return false;
        }
        let own = &self.story.originals;
        let Some(script) = own.script_of(CLASS) else {
            return false;
        };
        let (region, hero) = (own.cast[script].key, self.hero().key);
        let den = own.thing_of(script, "_werewolfGhost");
        if h.run(|r, _| r.stands_in(region, hero)) != Some(true) {
            return false;
        }
        self.campaign.journey.story.marks.insert(SEEN);
        let things = hand::things(h);
        let wolf = things.spawn_thing(den, Some("werewolf"));
        if wolf == 0 {
            log::debug!("original: no werewolf");
            return false;
        }
        self.stop(h);
        // A living thing walks by itself. This one runs along a line.
        let key = h.run(|r, _| {
            let key = r.index_of(wolf)?;
            r.sim.things.get_mut(key)?.move_kind = MoveKind::Tracker;
            Some(key)
        });
        let from = things.get_position(den);
        let [_, y, ground] = self.hero().at;
        let stop = (y - REACH).clamp(GAP[1], FARTHEST);
        things.allocate_frames(wolf, 2);
        things.set_frame_position(wolf, 0, Some(&from));
        things.set_frame_position(wolf, 1, Some(&[GAP[0], stop, ground]));
        things.move_to_frame(wolf, 1, SPEED);
        Self::cast_motion(h, wolf, "run", true);
        self.burst(h, &self.boards(h), [0., 420., 240.], 80.);
        self.opening_sound("crate_smash", from, 0.6);
        self.opening_sound("werewolf_attack_01", from, 0.5);
        let own = &mut self.story.originals;
        own.spawned.insert(wolf);
        own.beat = Some(0);
        own.prowl = Some(Prowl {
            wolf,
            den: from,
            ms: 0,
        });
        if let Some(key) = key.flatten() {
            self.frame_speaker(h, key, hero);
        }
        true
    }

    /// Moves the beast. Nobody has to wait for it when the scene is skipped.
    pub(super) fn prowl_tick(&mut self, h: &Handle, dt: u32, skip: bool) -> bool {
        let Some(p) = &mut self.story.originals.prowl else {
            return false;
        };
        let (before, wolf, den) = (p.ms, p.wolf, p.den);
        p.ms += dt;
        let now = if skip { GONE } else { p.ms };
        let reached = |at: u32| before < at && now >= at;
        let things = hand::things(h);
        if now >= GONE {
            self.story.originals.prowl = None;
            if let Some(key) = h.run(|r, _| r.index_of(wolf)).flatten() {
                shards::clear_away(h, &[key]);
            }
            return false;
        }
        if reached(ROARS) {
            let hero = self.hero();
            let (hero, there) = (hero.key, hero.at);
            CombatWorld::face(h, wolf, there);
            Self::cast_motion(h, wolf, "clawspecial", false);
            // The wide picture of the alley stays: close by, the crouching beast drops out of it.
            if let Some(key) = h.run(|r, _| r.index_of(wolf)).flatten() {
                self.frame_speaker(h, key, hero);
            }
            let at = things.get_position(wolf);
            self.opening_sound("werewolf_howl_02", at, 0.7);
        }
        if reached(TURNS) {
            Animation::stop_action(h, wolf);
            CombatWorld::face(h, wolf, den);
            Self::cast_motion(h, wolf, "run", true);
            things.move_to_frame(wolf, 0, SPEED);
        }
        true
    }
}
