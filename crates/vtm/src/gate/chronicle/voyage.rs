//! CARG_32_1 uses flag 430 for the ambush. Interpol and the two
//! stowaways fight first. Only the latter are rewarded as opponents.
use super::*;
use vtm_formats::ent::foley;
use vtm_game::services::{
    actor::ActorMovement,
    thing::{Animation, Movement, ThingRegistry},
};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Voyage {
    pub boarded: bool,
    pub ambush: bool,
    pub debrief: bool,
    pub identified: bool,
    pub dream: bool,
    pub arrived: bool,
}
impl Voyage {
    pub fn reward(&self) -> u32 {
        100 * u32::from(self.boarded) + 50 * u32::from(self.debrief)
    }
}
impl Story {
    pub fn voyage_valid(&self, n: u8) -> bool {
        let a = &self.voyage;
        let dead = &self.floor(92).defeated;
        (self.heart.free || *a == Voyage::default())
            && (a.boarded || !(a.ambush || n >= 92 || self.floors.keys().any(|k| *k >= 92)))
            && (a.ambush || dead.is_empty())
            && (!a.debrief || dead.contains(&40) && dead.contains(&45) && n >= 92)
            && (!a.identified || a.debrief)
            && (!a.dream || a.identified)
            && (!a.arrived || a.dream)
            && (a.arrived == (n >= 93))
            && (a.arrived || self.floors.keys().all(|k| *k < 93))
    }
    pub fn voyage_entry(&self) -> Option<Cue> {
        let a = &self.voyage;
        if self.floor(92).defeated.len() != 2 {
            return None;
        }
        if !a.debrief {
            Some(Cue::InterpolDie)
        } else if !a.identified {
            Some(Cue::LilyIdent)
        } else if !a.dream {
            Some(Cue::Nightmare)
        } else {
            None
        }
    }
    pub fn voyage_goal(&self, n: u8) -> (&'static str, Visit) {
        if n >= 93 {
            return self.sewer_goal(n);
        }
        if self.voyage.ambush {
            ("Stop the stowaways.", Event(39))
        } else {
            ("Investigate the cargo hold.", Event(42))
        }
    }
}
/// The vampires kill two of the agents before they turn on the company. The original lets them
/// fight for three seconds, then a scratch is enough, and two seconds later the bodies are gone.
const MASSACRE: u32 = 7_500;
/// Where each of the vampires stands when he strikes, and how fast he comes.
const STEPS: [(usize, Pos, f32); 2] = [
    (40, [-1904., 202., -64.], 200.),
    (45, [-1700., 132., -64.], 130.),
];
/// When somebody does something, who it is, the motion, and what is heard from them.
const BLOWS: [(u32, usize, &str, &str); 9] = [
    (350, 40, "claw", "vox_attack"),
    (350 + LANDS, 41, "hurt", "vox_damage"),
    (1_500, 41, "confused", ""),
    (1_900, 45, "claw", "vox_attack"),
    (1_900 + LANDS, 44, "hurt", "vox_damage"),
    (3_600, 45, "claw", "vox_damage"),
    (3_600 + LANDS, 44, "deathquick", "vox_death"),
    (5_350, 40, "claw", "vox_attack"),
    (5_350 + LANDS, 41, "deathquick", "vox_death_aggravated"),
];
/// How long a claw takes to reach the other one.
const LANDS: u32 = 450;
/// The pages of the fight in the shot book: when each begins, its name, whom it shows, how long.
const PAGES: [(u32, &str, (usize, usize), u32); 3] = [
    (1, "(they attack)", (40, 41), 2_100),
    (2_100, "(the second falls)", (45, 44), 3_200),
    (5_300, "(the first falls)", (40, 41), 2_200),
];
impl Campaign {
    pub(in crate::gate) fn land(self) -> Option<Self> {
        if self.journey.room != P(92) || !self.journey.story.voyage.dream || !self.valid() {
            return None;
        }
        let mut c = self.enter(P(93), 0);
        c.journey.story.voyage.arrived = true;
        c.valid().then_some(c)
    }
}
impl Gate {
    pub(in crate::gate) fn voyage_scene(&self, r: &mut Running) {
        let j = &self.campaign.journey;
        match j.room {
            P(92) => {
                r.gone[2] = true;
                r.gone[39] = true;
                r.gone[41] = true;
                r.gone[44] = true;
                r.gone[40] = !j.story.voyage.ambush;
                r.gone[45] = !j.story.voyage.ambush;
            }
            P(93) | P(109) => self.docks_scene(r),
            _ => (),
        }
    }
    pub(in crate::gate) fn ship_region(&mut self, h: &Handle) -> bool {
        let j = &self.campaign.journey;
        if j.room != P(92)
            || j.story.voyage.ambush
            || self.phase != Phase::Explore
            || self.cinematic()
            || self.reload.is_some()
        {
            return false;
        }
        let p = self.hero().at;
        if p[0] > -1070. && distance(p, [-1024., 320., -40.]) > 190. {
            return false;
        }
        self.start_talk(h, Cue::Stowaways);
        true
    }
    pub(in crate::gate) fn voyage_shot(&mut self, h: &Handle, cue: Cue) {
        match cue {
            Cue::Stowaways => {
                self.pose_company(h, Some(0));
                h.run(|r, _| {
                    for k in [40, 41, 44, 45] {
                        r.gone[k] = false;
                    }
                });
            }
            Cue::InterpolDie => {
                // Frame the surviving agent on the open side of the cargo stack.
                self.pose_company(h, Some(1));
                h.run(|r, _| {
                    r.gone[39] = false;
                    r.gone[40] = true;
                    r.gone[45] = true;
                    world::place(r, 39, [-1904., 136., -64.]);
                });
            }
            Cue::LilyIdent => self.pose_company(h, Some(3)),
            Cue::Nightmare => self.wake_pose(h),
            _ => (),
        }
    }
    /// Lily holds Christof. The fixed camera looks at the second mark of the
    /// sitting agent, and both bodies share the motion made for that spot.
    fn wake_pose(&self, h: &Handle) {
        const MARK: [f32; 3] = [-1984., -288., -56.];
        h.run(|r, _| r.gone[2] = true);
        for who in [Person::Christof, Person::Lily] {
            if let Some(u) = self.units.iter().find(|u| u.person == Some(who)) {
                Movement::set_position(h, u.id, MARK);
                ThingRegistry::set_orientation(h, u.id, [0.; 3]);
                Animation::stop_action(h, u.id);
                Animation::play_script_motion(h, u.id, 255, false, 30.);
            }
        }
    }
    pub(in crate::gate) fn stowaway_tick(&mut self, h: &Handle, dt: u32, skip: bool) {
        let before = self.story.ship_ms;
        let now = if skip {
            MASSACRE
        } else {
            (before + dt).min(MASSACRE)
        };
        self.story.ship_ms = now;
        for (_, name, pair, ms) in PAGES.iter().filter(|p| before < p.0 && now >= p.0) {
            if !skip {
                self.film_page(h, (Cue::Stowaways, name), *pair, *ms);
            }
        }
        for (_, who, motion, cry) in BLOWS.iter().filter(|b| before < b.0 && now >= b.0) {
            let Some(id) = h.run(|r, _| r.guid(*who)) else {
                continue;
            };
            Self::cast_motion(h, id, motion, false);
            if skip {
                continue;
            }
            if matches!(*motion, "hurt" | "deathquick") {
                self.opening_sound("claw_flesh_01", Movement::position(h, id), 0.35);
            }
            if let Some(event) = foley::event_of(cry.as_bytes()) {
                h.play_foley_event(id, i32::from(event.index()));
            }
        }
        if now >= MASSACRE {
            self.release_shot(h);
            self.pose_company(h, None);
            self.story.ship_ms = 0;
            self.campaign.journey.story.voyage.ambush = true;
            self.reload = Some(self.snapshot());
        }
    }
    pub(super) fn voyage_visit(&mut self, h: &Handle, n: u8, v: Visit) -> bool {
        match (n, v) {
            (79, Door(P(92))) if self.campaign.journey.story.heart.free => {
                if let Some(dir) = &self.saves {
                    let path = dir.join(resume::LONDON);
                    if let Err(e) = self.snapshot().save(&path) {
                        self.message(format!("London checkpoint failed. {e}"));
                        return true;
                    }
                }
                self.reload = Some(self.snapshot().enter(P(92), 0))
            }
            (92, Event(42)) if !self.campaign.journey.story.voyage.ambush => {
                self.start_talk(h, Cue::Stowaways)
            }
            (92, Event(39)) => {
                if let Some(j) = self
                    .units
                    .iter()
                    .position(|v| v.alive() && matches!(v.key, 40 | 45))
                {
                    self.alert(h, Some(j));
                }
            }
            _ => return false,
        }
        true
    }
    pub(super) fn end_voyage(&mut self, h: &Handle, cue: Cue) -> bool {
        let s = &mut self.campaign.journey.story;
        match cue {
            Cue::Stowaways if !s.voyage.ambush => {
                let (at, name, pair, ms) = PAGES[0];
                self.story.ship_ms = at;
                self.film_page(h, (cue, name), pair, ms);
                for (who, to, speed) in STEPS {
                    if let Some(id) = h.run(|r, _| r.guid(who)) {
                        h.send_to_pos(id, to, speed);
                    }
                }
                if let Some(id) = h.run(|r, _| r.guid(44)) {
                    CombatWorld::face(h, id, STEPS[1].1);
                }
                return true;
            }
            Cue::InterpolDie if s.voyage_entry() == Some(cue) => {
                s.voyage.debrief = true;
                h.run(|r, _| r.gone[39] = true);
                self.story.queued = Some(Cue::LilyIdent);
            }
            Cue::LilyIdent if s.voyage_entry() == Some(cue) => {
                s.voyage.identified = true;
                self.story.queued = Some(Cue::Nightmare);
                self.story.introduce(Cue::Nightmare);
            }
            Cue::Nightmare if s.voyage_entry() == Some(cue) => {
                s.voyage.dream = true;
                self.pose_company(h, None);
                self.save(false);
                self.reload = Some(self.snapshot());
                return true;
            }
            _ => return false,
        }
        self.pose_company(h, None);
        self.save(false);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_blow_of_the_stowaways_lands_in_the_picture() {
        assert!(BLOWS.is_sorted_by_key(|b| b.0) && PAGES.is_sorted_by_key(|p| p.0));
        for (at, who, motion, cry) in BLOWS {
            assert!(vtm_game::rpg::combat::world::body_key(motion).is_some());
            assert!(cry.is_empty() || foley::event_of(cry.as_bytes()).is_some());
            let page = PAGES.iter().rfind(|p| p.0 <= at).unwrap();
            if motion == "claw" {
                let (key, to, speed) = STEPS.into_iter().find(|s| s.0 == who).unwrap();
                assert!(key == who && to[2] == -64. && speed > 0.);
            } else {
                assert!([page.2.0, page.2.1].contains(&who), "{who} at {at}");
            }
            if matches!(motion, "hurt" | "deathquick") {
                let claws = BLOWS.iter().filter(|b| b.2 == "claw" && b.0 + LANDS == at);
                let from: Vec<usize> = claws.map(|b| b.1).collect();
                assert_eq!(from, [page.2.0], "who strikes {who} at {at}");
            }
        }
        for agent in [41, 44] {
            let last = BLOWS.iter().rfind(|b| b.1 == agent).unwrap();
            assert!(last.2 == "deathquick" && last.0 + 1_500 < MASSACRE);
            // The fall itself takes a little more than a second.
            let cut = PAGES.iter().map(|p| p.0).find(|at| *at > last.0);
            assert!(
                cut.is_none_or(|at| at >= last.0 + 1_200),
                "{agent} falls unseen"
            );
        }
        for (i, page) in PAGES.iter().enumerate() {
            let next = PAGES.get(i + 1).map_or(MASSACRE, |p| p.0);
            assert!(page.0 + page.3 >= next && page.0 + page.3 <= next + 1);
            assert!(Gate::has_page(Cue::Stowaways, page.1), "{}", page.1);
        }
    }
    #[test]
    fn voyage_requires_both_stowaways_and_each_interlude() {
        let mut s = Story::default();
        assert!(!s.voyage_valid(92));
        s.heart.free = true;
        s.voyage.boarded = true;
        assert!(s.voyage_valid(92) && s.voyage_valid(79));
        assert_eq!(s.voyage.reward(), 100);
        assert!(s.resident(92, 40).is_none());
        s.voyage.ambush = true;
        for k in [45, 40] {
            assert!(s.voyage_entry().is_none());
            assert!(s.resident(92, k).is_some());
            s.floors.entry(92).or_default().defeated.push(k);
        }
        assert_eq!(s.voyage_entry(), Some(Cue::InterpolDie));
        s.voyage.debrief = true;
        assert_eq!(s.voyage.reward(), 150);
        assert!(s.sealed(92, 79).is_some());
        assert_eq!(s.voyage_entry(), Some(Cue::LilyIdent));
        s.voyage.identified = true;
        assert_eq!(s.voyage_entry(), Some(Cue::Nightmare));
        s.voyage.dream = true;
        assert!(s.voyage_entry().is_none());
        assert!(s.voyage_valid(92) && !s.voyage_valid(93));
        s.voyage.arrived = true;
        assert!(!s.voyage_valid(92) && s.voyage_valid(93));
        s.floors.get_mut(&92).unwrap().defeated.pop();
        assert!(!s.voyage_valid(93));
    }
}
