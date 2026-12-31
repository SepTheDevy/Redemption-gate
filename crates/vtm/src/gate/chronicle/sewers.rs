//! The police data tap. Scene flags 480, 470, 471, 510–513, 472 and 481.
//! The chamber opens the street. DEVN_36_1 supplies the warehouse codes.
use super::*;
use vtm_game::rpg::dark_ages::Damage;

/// The first crossing. The scripts row for 45 seconds, and halfway across the camera leaves the
/// skiff for the alligator. The same tracks run here one and a half times as fast.
const RIDE: u32 = 30_000;
const HALFWAY: u32 = RIDE / 2;
const STROKE: u32 = 2_200;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Sewers {
    pub device: bool,
    pub entered: bool,
    pub gate: u8,
    pub subway: bool,
    pub mural: bool,
    pub rail: u8,
    pub shock: bool,
    pub lake: bool,
    pub far: bool,
    pub chamber: bool,
    pub attached: bool,
    pub codes: bool,
}
impl Sewers {
    pub fn reward(&self) -> u32 {
        50 * u32::from(self.device) + 10000 * u32::from(self.attached) + 150 * u32::from(self.codes)
    }
    fn switch(&mut self, n: u8, k: usize) -> &'static str {
        match (n, k) {
            (99, 182 | 183) => {
                self.gate |= if k == 183 { 1 } else { 2 };
                if self.gate == 3 {
                    "Floodgate open."
                } else {
                    "One more switch."
                }
            }
            (100, _) if self.rail == 7 => "Rail isolated.",
            (100, 269) => {
                self.rail |= 1;
                "Floor isolated. Find the remote feed."
            }
            (100, 270) => {
                self.rail |= 4;
                "Remote feed cut."
            }
            (100, 268) if self.rail == 5 => {
                self.rail = 7;
                "Rail isolated."
            }
            (100, 268) => {
                self.rail = 0;
                "Breakers reset. Cut both feeds first."
            }
            _ => "No connection.",
        }
    }
    pub(super) fn entry(&self, n: u8) -> Option<Cue> {
        (n == 101 && self.far && !self.lake).then_some(Cue::Lake)
    }
}
impl Story {
    pub fn sewer_valid(&self, n: u8) -> bool {
        let a = &self.sewer;
        let allowed = |x| match x {
            112 => self.ny.samuel,
            99 => a.device,
            100 => a.gate == 3,
            101 => a.rail == 7,
            102 => a.lake,
            103..=105 => a.codes,
            _ => true,
        };
        allowed(n)
            && self.floors.keys().copied().all(allowed)
            && (self.ny.samuel || *a == Sewers::default())
            && (a.device || *a == Sewers::default())
            && a.gate <= 3
            && matches!(a.rail, 0 | 1 | 4 | 5 | 7)
            && (a.gate == 3 || !(a.mural || a.shock || a.rail != 0))
            && (a.rail == 7 || !(a.far || a.lake))
            && (!a.far || a.lake || n == 101)
            && (!a.chamber || a.lake)
            && (!a.attached || a.chamber)
            && (!a.codes || a.attached && self.ny.george)
    }
    pub fn sewer_goal(&self, n: u8) -> (&'static str, Visit) {
        let a = &self.sewer;
        if !self.ny.george || !self.ny.samuel {
            return self.docks_goal(n);
        }
        if self.warehouse.entered || n == 103 {
            return self.warehouse_goal(n);
        }
        if a.codes {
            return (
                "Use Dev Null’s codes at the warehouse.",
                self.toward(n, 103),
            );
        }
        if !a.device || a.attached {
            return (
                if a.attached {
                    "Collect the codes from Dev Null."
                } else {
                    "Meet Dev Null in his apartment."
                },
                if n == 112 {
                    Event(33)
                } else {
                    self.toward(n, 112)
                },
            );
        }
        let (msg, room, v) = if !a.entered && a.gate == 0 {
            ("Enter the sewers at the docks.", 99, Event(177))
        } else if a.gate != 3 {
            (
                "Release both floodgate switches.",
                99,
                Event(if a.gate & 1 == 0 { 183 } else { 182 }),
            )
        } else if a.rail != 7 {
            if a.rail & 1 == 0 {
                ("Cut floor power.", 100, Event(269))
            } else if a.rail & 4 == 0 {
                ("Cut the remote feed.", 100, Event(270))
            } else {
                ("Isolate the third rail.", 100, Event(268))
            }
        } else if !a.lake || n == 101 && !a.far {
            ("Cross the lake by skiff.", 101, Event(362))
        } else if !a.chamber {
            ("Find the Underprince’s chamber.", 102, Event(54))
        } else {
            ("Attach the tap to FBI CC line 204.", 102, Event(52))
        };
        (msg, if room == n { v } else { self.toward(n, room) })
    }
}
impl Gate {
    pub(in crate::gate) fn sewer_scene(&self, r: &mut Running) {
        let j = &self.campaign.journey;
        let a = &j.story.sewer;
        match j.room {
            P(99) => {
                for (bit, k) in [(1, 183), (2, 182)] {
                    if a.gate & bit != 0 {
                        r.sim.move_to_frame(k, 1, 1000.);
                    }
                }
                if a.subway {
                    for k in [178, 184, 185, 186, 187, 188, 189, 190, 207] {
                        r.sim.move_to_frame(k, 1, 10000.);
                    }
                }
            }
            P(100) => {
                for (bit, k) in [(1, 269), (2, 268), (4, 270)] {
                    if a.rail & bit != 0 {
                        r.sim.move_to_frame(k, 1, 1000.);
                    }
                }
            }
            P(101) => {
                r.gone[298] = !a.lake;
                if a.far {
                    world::place(r, 362, [-2800., 1816., -1320.]);
                }
            }
            P(102) => {
                r.gone[50] = !a.chamber;
            }
            P(112) => r.gone[33] = false,
            _ => (),
        }
    }
    pub(in crate::gate) fn sewer_region(&mut self, h: &Handle) -> bool {
        let j = &self.campaign.journey;
        if !matches!(j.room, P(99..=102))
            || self.phase != Phase::Explore
            || self.cinematic()
            || self.reload.is_some()
        {
            return false;
        }
        let a = &j.story.sewer;
        let at = self.hero().at;
        let cue = match j.room {
            P(99) if !a.entered && distance(at, [2368., 1720., 172.]) < 228. => Cue::EnterSewers,
            P(99) if !a.subway && distance(at, [-1632., 1056., 24.]) < 367. => {
                // It is heard long before it is seen.
                self.campaign.journey.story.sewer.subway = true;
                self.start_engine(h, "SEW1_Subway");
                return false;
            }
            P(100) if !a.mural && distance(at, [1504., 2400., -192.]) < 300. => Cue::Artwork,
            P(100)
                if a.rail & 1 != 0
                    && a.rail != 7
                    && !a.shock
                    && distance(at, [-636., -2140., -466.]) < 176. =>
            {
                self.rail_shock(h);
                if self.felled(h) {
                    return true;
                }
                Cue::ThirdRail
            }
            P(102) if !a.chamber && distance(at, [1536., 320., -1192.]) < 318. => Cue::Chamber,
            _ => return false,
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    // A brief contact replaces the old continuous, real-time electrical effect.
    fn rail_shock(&mut self, h: &Handle) {
        let f = self.hero().f;
        let hit = Roll::make(3, 6, false, &mut || self.die());
        let soak = Roll::make(f.soak(Damage::Bashing, 0, true), 6, false, &mut || {
            self.die()
        });
        let lost = hit.successes.saturating_sub(soak.successes) / 2;
        self.units[HERO].f.injure(Damage::Bashing, lost);
        self.refresh(h);
        self.rail_glows(h, HERO);
        self.hazard(
            "Live rail",
            Damage::Bashing,
            Some(&hit),
            (&soak, 6),
            f,
            lost,
        );
        self.trace(format!(
            "Live rail / {} damage, {} soaked / {lost} bashing",
            hit.successes, soak.successes
        ));
    }
    pub(super) fn sewer_visit(&mut self, h: &Handle, n: u8, v: Visit) -> bool {
        let a = &self.campaign.journey.story.sewer;
        match (n, v) {
            (112, Coffin) => {
                self.campaign.journey.story.coffin = true;
                self.panel = Panel::Training;
                self.note = "Dev Null’s haven. You can train here.".into();
                self.save(false);
            }
            (112, Event(28)) => {
                self.hud.scroll = 0;
                self.panel = Panel::Camp;
            }
            (112, Event(29)) => self.save(true),
            (112, Event(33)) => {
                let cue = if !a.device {
                    Cue::MeetDev
                } else if !a.attached {
                    Cue::DevReturn
                } else if !a.codes {
                    Cue::GetCodes
                } else {
                    Cue::DevAfter
                };
                if cue == Cue::GetCodes && !self.campaign.journey.story.ny.george {
                    self.message("Speak to George on the docks first.")
                } else {
                    self.start_talk(h, cue)
                }
            }
            (99, Event(177)) if !a.entered => self.start_talk(h, Cue::EnterSewers),
            (100, Event(250)) if !a.mural => self.start_talk(h, Cue::Artwork),
            (99, Event(k @ (182 | 183))) | (100, Event(k @ (268..=270))) => {
                let a = &mut self.campaign.journey.story.sewer;
                let msg = a.switch(n, k);
                h.run(|r, _| {
                    if n == 100 && a.rail == 0 {
                        for key in [268, 269, 270] {
                            r.sim.move_to_frame(key, 0, 2.);
                        }
                    } else {
                        r.sim.move_to_frame(k, 1, 2.);
                    }
                });
                if n == 99 {
                    self.map.faces[103].locked = a.gate != 3;
                }
                self.message(msg);
                self.save(false);
            }
            (101, Event(362)) => self.board_skiff(h),
            (102, Event(54)) if !a.chamber => self.start_talk(h, Cue::Chamber),
            (102, Event(52)) if !a.chamber => self.message("Reach the chamber first."),
            (102, Event(52)) if a.attached => self.message("Tap online. Dev Null has the signal."),
            (102, Event(52)) if a.device => self.start_talk(h, Cue::AttachTrans),
            _ => return false,
        }
        true
    }
    pub(super) fn end_sewer(&mut self, cue: Cue) -> bool {
        let a = &mut self.campaign.journey.story.sewer;
        match cue {
            Cue::MeetDev if !a.device => a.device = true,
            Cue::DevReturn | Cue::DevAfter => (),
            Cue::EnterSewers => a.entered = true,
            Cue::Artwork => a.mural = true,
            Cue::ThirdRail => a.shock = true,
            Cue::Lake if a.far && !a.lake => {
                a.lake = true;
                self.reload = Some(self.snapshot());
            }
            Cue::Chamber if !a.chamber => {
                a.chamber = true;
                self.reload = Some(self.snapshot());
            }
            Cue::AttachTrans if a.device && !a.attached && a.chamber => {
                a.attached = true;
            }
            Cue::GetCodes if a.attached => a.codes = true,
            _ => return false,
        }
        true
    }
}

use vtm_game::{camera::path, services::thing::Animation};
impl Gate {
    pub(super) fn story_path(h: &Handle, name: &[u8], duration: Option<u32>) {
        h.run(|r, i| {
            let p = path::load(&i.res, &i.fs, name);
            let speed = duration
                .zip(p.as_ref().ok())
                .map_or(1., |(ms, path)| path.end_time * 1000. / ms.max(1) as f32);
            r.camera.play_path(
                p,
                speed,
                path::PathCaller {
                    instance: 0,
                    viewer: 0,
                },
            );
        });
    }
    pub(in crate::gate) fn sewer_shot(&mut self, h: &Handle, cue: Cue) {
        match cue {
            Cue::MeetDev
            | Cue::DevReturn
            | Cue::DevAfter
            | Cue::GetCodes
            | Cue::EnterSewers
            | Cue::Artwork
            | Cue::Lake => self.pose_company(h, Some(0)),
            Cue::Chamber => {
                h.run(|r, _| r.gone[50] = false);
                self.pose_company(h, Some(0));
            }
            Cue::AttachTrans => self.pose_company(h, Some(1)),
            _ => (),
        }
    }
    fn board_skiff(&mut self, h: &Handle) {
        self.stop(h);
        self.opening_sound("wood_creak_big_01", self.hero().at, 0.12);
        if self.campaign.journey.story.sewer.lake {
            // The player has already seen the crossing.
            self.opening_sound("dirgePaddle_01", self.hero().at, 0.22);
            self.story.road = Some((0, Box::new(self.far_bank())));
            return;
        }
        self.story.skiff_ms = 1;
        Self::story_path(h, b"SewerLakeSkiff.ncp", Some(RIDE));
        self.row(h);
    }
    /// The company on the other shore.
    fn far_bank(&self) -> Campaign {
        let far = !self.campaign.journey.story.sewer.far;
        let marks = if far {
            [
                [-3303., 1864., -1240.],
                [-3391., 1896., -1240.],
                [-3399., 1768., -1240.],
                [-3311., 1728., -1240.],
            ]
        } else {
            [
                [-535., 1696., -1248.],
                [-535., 1616., -1248.],
                [-567., 1784., -1248.],
                [-575., 1536., -1248.],
            ]
        };
        let mut c = self.snapshot();
        c.at = Some(self.map.locate(marks[0]).1);
        for (m, p) in c.party.others.iter_mut().zip(&marks[1..]) {
            m.at = Some(self.map.locate(*p).1);
        }
        c.journey.story.sewer.far = far;
        c
    }
    fn row(&self, h: &Handle) {
        for u in &self.units[..self.team()] {
            Animation::stop_action(h, u.id);
            Animation::play_script_motion(
                h,
                u.id,
                if u.person == Some(Person::Christof) {
                    158
                } else {
                    117
                },
                false,
                20.,
            );
        }
    }
    pub(in crate::gate) fn skiff_tick(&mut self, h: &Handle, dt: u32, skip: bool) {
        let before = self.story.skiff_ms;
        let ms = if skip { RIDE } else { (before + dt).min(RIDE) };
        let t = ms as f32 / RIDE as f32;
        let swum = ms.saturating_sub(HALFWAY) as f32 / (RIDE - HALFWAY) as f32;
        // Read the original NSD translation tracks directly. The walk mesh
        // has no link over the lake. Only commit the party at a landing.
        h.run(|r, _| {
            let at = |index: usize, f: f32| {
                let scene = r.world.scenes.iter().flatten().next_back()?;
                let frames = &scene.things.get(index)?.frames;
                let x = f.clamp(0., 1.) * (frames.len().checked_sub(1)? as f32);
                let a = frames.get(x.floor() as usize)?.position;
                let b = frames.get(x.ceil() as usize)?.position;
                Some(nav::mix(a, b, x.fract()))
            };
            let boat = at(71, t);
            let gator = at(7, swum);
            if let Some(p) = boat {
                world::place(r, 362, p);
                for (u, (x, y)) in self.units[..self.team()].iter().zip([
                    (-67., 0.),
                    (-15., -28.),
                    (2., 28.),
                    (67., 0.),
                ]) {
                    world::place(r, u.key, [p[0] + x, p[1] + y, p[2] + 26.]);
                }
            }
            if let Some(p) = gator {
                r.gone[298] = ms < HALFWAY;
                world::place(r, 298, p);
            }
        });
        if ms < RIDE && ms / STROKE != before / STROKE {
            self.row(h);
            let oar = if (ms / STROKE).is_multiple_of(2) {
                "dirgePaddle_01"
            } else {
                "dirgePaddle_03"
            };
            self.opening_sound(oar, self.hero().at, 0.22);
        }
        if before < HALFWAY && ms >= HALFWAY && !skip {
            Self::story_path(h, b"SewerLakeAlligator.ncp", Some(RIDE - HALFWAY));
            self.opening_sound("harbor_lappingWater_lp_01", [-2125., 2136., -1270.], 0.15);
        }
        self.story.skiff_ms = ms;
        if ms < RIDE {
            return;
        }
        self.story.skiff_ms = 0;
        self.release_shot(h);
        self.reload = Some(self.far_bank());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tap_and_two_hatches_advance_independently() {
        let mut s = Story::default();
        s.ny.samuel = true;
        s.ny.george = true;
        assert!(s.sealed(93, 112).is_none());
        assert!(s.sealed(93, 99).is_some());
        s.sewer.device = true;
        assert!(s.sealed(93, 99).is_none() && s.sealed(94, 102).is_some());
        assert!(s.sewer_valid(99) && !s.sewer_valid(100));
        for k in [182, 182, 183] {
            s.sewer.switch(99, k);
        }
        assert!(s.sewer_valid(100) && !s.sewer_valid(101));
        s.sewer.switch(100, 269);
        s.sewer.switch(100, 268);
        assert_eq!(s.sewer.rail, 0);
        for k in [269, 270, 268] {
            s.sewer.switch(100, k);
        }
        assert!(s.sewer_valid(101) && !s.sewer_valid(102));
        s.sewer.far = true;
        assert_eq!(s.sewer.entry(101), Some(Cue::Lake));
        s.sewer.lake = true;
        assert_eq!(s.toward(101, 112), Event(362));
        s.sewer.chamber = true;
        assert_eq!(s.toward(101, 112), Door(P(102)));
        s.sewer.far = false;
        assert_eq!(s.toward(101, 112), Door(P(100)));
        assert_eq!(s.toward(101, 102), Event(362));
        assert!(s.sealed(94, 102).is_none() && s.sealed(93, 103).is_some());
        assert_eq!(s.quest_object().unwrap().1, "Transponder");
        s.sewer.codes = true;
        assert!(!s.sewer_valid(102));
        s.sewer.codes = false;
        s.sewer.attached = true;
        assert!(s.sewer_valid(102) && s.quest_object().is_none());
        assert_eq!(s.sewer.reward(), 10050);
        assert!(s.sealed(93, 103).is_some());
        s.sewer.codes = true;
        assert!(s.sewer_valid(103) && s.sealed(93, 103).is_none());
        assert_eq!(s.sewer.reward(), 10200);
        assert_eq!(s.quest_object().unwrap().1, "Access codes");
    }
    #[test]
    fn alligator_uses_its_own_track_and_a_lethal_bite() {
        let mut f = Resident::Alligator.fighter();
        assert_eq!(
            (
                f.strength,
                f.dex,
                f.stamina,
                f.wits,
                f.brawl,
                f.damage,
                f.innate_soak
            ),
            (4, 2, 4, 3, 2, 7, 1)
        );
        assert_eq!(f.track.levels(), 9);
        assert_eq!(Attack::Strike.damage_type(f), Damage::Lethal);
        f.wounds = 4;
        assert_eq!(f.penalty(), 1);
        assert_eq!(Resident::SewerGun.gunner().unwrap().0, Gun::Smg);
    }

    #[test]
    fn a_live_rail_that_takes_the_last_health_ends_in_defeat() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut c = Campaign::default();
        c.journey.vitae = Some(vitae::Vitae::christof(true));
        c.journey.room = P(100);
        c.journey.story.sewer.rail = 1;
        let mut outcomes = [0; 2];
        for seed in 1..=512 {
            let mut g = Gate::new(seed, c.clone(), None);
            let mut u = Unit::new(1, 1, Kind::Christof, [-636., -2140., -466.], 0);
            u.f = Gate::equipped_fighter(&g.campaign, 6);
            g.units.push(u);
            assert!(g.sewer_region(&h));
            let fell = !g.hero().alive();
            outcomes[usize::from(fell)] += 1;
            assert_eq!(g.phase == Phase::Defeat, fell, "seed {seed}");
            // Only a hero who still stands talks about the shock.
            assert_eq!(g.story.queued.is_none(), fell, "seed {seed}");
        }
        assert!(outcomes.iter().all(|&n| n > 0), "{outcomes:?}");
    }
}
