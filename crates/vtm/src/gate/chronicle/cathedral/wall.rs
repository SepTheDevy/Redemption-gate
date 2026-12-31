//! FLS3_WallOfMemory: the company falls out of the heart one by one, and eight faces speak.
use super::*;
use vtm_game::services::thing::Animation;

pub(super) const FALL: u32 = 5_000;
const LANDING: i32 = 252;
const WAKES: i32 = 140;
/// They lie for a moment before they stand up.
const LIES: u32 = 2_200;
/// Who drops when, and with which scream.
const DROPS: [(Person, u32, Option<&str>); 4] = [
    (Person::Christof, 300, None),
    (Person::Lily, 900, Some("Lily_Scream_6")),
    (Person::Samuel, 1_500, Some("Samuel_FScream_2")),
    (Person::Wilhem, 2_100, None),
];
/// The flesh moves two seconds after a face wakes, each in its own way.
const FLESH_MS: u32 = 2_000;
const FLESH: [&str; 8] = [
    "wetFlesh_01",
    "wetFlesh_02",
    "wetFlesh_03",
    "wetFlesh_03",
    "wetFlesh_01",
    "wetFlesh_04",
    "wetFlesh_02",
    "wetFlesh_03",
];

impl Gate {
    pub(super) fn fall_tick(&mut self, h: &Handle, last: u32, now: u32) {
        if last == 1 {
            Self::story_path(h, b"FLS3Fall.ncp", None);
            self.show_company(h, false);
        }
        let crossed = |t| last < t && now >= t;
        for (who, at, scream) in DROPS {
            let Some((id, key)) = (self.units[..self.team()].iter())
                .find(|u| u.person == Some(who) && u.alive())
                .map(|u| (u.id, u.key))
            else {
                continue;
            };
            if crossed(at) {
                Animation::play_script_motion(h, id, LANDING, false, 30.);
                if let Some(scream) = scream {
                    self.opening_sound(scream, self.hero().at, 0.34);
                }
            }
            // The first frames of the motion show them standing.
            if crossed(at + 100) {
                h.run(|r, _| r.gone[key] = false);
            }
            if crossed(at + LIES) {
                Animation::stop_action(h, id);
            }
        }
    }

    pub(super) fn fall_ends(&mut self, h: &Handle) {
        self.show_company(h, true);
        for u in &self.units[..self.team()] {
            Animation::stop_action(h, u.id);
        }
    }

    fn show_company(&self, h: &Handle, shown: bool) {
        h.run(|r, _| {
            for u in self.units[..self.team()].iter().filter(|u| u.alive()) {
                r.gone[u.key] = !shown;
            }
        });
    }

    /// Wakes the face of this memory. The script has to know which one it was, for its answer
    /// and for the picture that shows it.
    pub(super) fn face_wakes(&mut self, h: &Handle, i: usize) {
        let k = self.story.memory;
        let Some((id, at)) = h.run(|r, _| (r.guid(k), r.world.things[k].position)) else {
            return;
        };
        Animation::play_script_motion(h, id, WAKES, false, 30.);
        self.open_originals(h);
        for (field, value) in [("currentWallGUID", id), ("currentCaptureID", i as i32 + 1)] {
            self.story
                .originals
                .remember("FLS3_WallOfMemory", field, value);
        }
        self.sound_later(FLESH_MS, FLESH[i], at, 0.12);
    }

    /// Libussa and the faces speak without a new loading of the room. The fallen, the loot and
    /// the last pose of the speaker stay.
    pub(super) fn cathedral_goes_on(&mut self, h: &Handle) {
        self.story.memory = 0;
        self.sites
            .retain(|s| !matches!(s.kind, SiteKind::Prague(_)));
        h.run(|r, _| {
            self.cathedral_scene(r);
            self.prague_sites(r);
        });
        self.save(false);
    }
}
