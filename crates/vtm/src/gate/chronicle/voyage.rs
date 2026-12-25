//! CARG_32_1 uses flag 430 for the ambush. Interpol and the two
//! stowaways fight first. Only the latter are rewarded as opponents.
use super::*;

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
            P(93) => self.docks_scene(r),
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
            Cue::Nightmare => {
                h.run(|r, _| r.gone[2] = false);
            }
            _ => (),
        }
    }
    pub(in crate::gate) fn stowaway_tick(&mut self, h: &Handle, dt: u32, skip: bool) {
        let before = self.story.ship_ms;
        let now = if skip { 1800 } else { (before + dt).min(1800) };
        self.story.ship_ms = now;
        if before < 470 && now >= 470 {
            for k in [41, 44] {
                if let Some(id) = h.run(|r, _| r.guid(k)) {
                    Self::cast_motion(h, id, "deathquick", false);
                }
            }
            self.opening_sound("sword_armor_03", [-1785., 245., -64.], 0.19);
        }
        if now >= 1800 {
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
                self.story.ship_ms = 1;
                self.frame_speaker(h, 40, 41);
                for k in [40, 45] {
                    if let Some(id) = h.run(|r, _| r.guid(k)) {
                        Self::cast_motion(h, id, "punch", false);
                    }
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
