//! Source flags 30–33. The rebels and the revenants have independent regions.
//! The last door is latched by the death event, never by entering its room.
use super::*;
use vtm_game::camera::path;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Castle {
    pub mob: bool,
    pub guards: bool,
    pub tome: bool,
    pub door: bool,
    pub fallen: bool,
}
impl Castle {
    pub fn reward(&self) -> u32 {
        if self.fallen { 3500 + 50 } else { 0 }
    }
    pub fn hidden(&self, i: u8, k: usize) -> bool {
        match (i, k) {
            (70, 17) => self.mob,
            (71, 202) => self.guards,
            (72, 190) => self.tome,
            (73, 104) => self.door,
            (74, 45) => self.fallen,
            _ => false,
        }
    }
}
impl Story {
    pub fn vozhd_down(&self) -> bool {
        self.castle.door && self.floor(73).defeated.contains(&106)
    }
    pub fn castle_valid(&self, i: u8) -> bool {
        let a = &self.castle;
        let touched = |limit| i >= limit || self.floors.keys().any(|&k| k >= limit);
        if !self.council {
            return *a == Castle::default() && !touched(70);
        }
        if !a.mob && (touched(71) || a.guards || a.tome || a.door) {
            return false;
        }
        if !a.guards
            && self
                .floor(71)
                .defeated
                .iter()
                .any(|k| matches!(k, 201 | 222..=224))
        {
            return false;
        }
        (!touched(74) || self.vozhd_down()) && (!a.fallen || i >= 74) && (i <= 74 || a.fallen)
    }
    pub fn castle_goal(&self, i: u8) -> (&'static str, Visit) {
        match i {
            70 if !self.castle.mob => ("Speak to the rebels.", Event(17)),
            70 => ("Enter Vyšehrad.", Door(P(71))),
            71 | 72 => ("Descend into the castle.", Door(P(i + 1))),
            73 if !self.castle.door => ("Open the iron doors.", Event(104)),
            73 if !self.vozhd_down() => ("Slay the Vozhd.", Door(P(74))),
            73 => ("Find Anezka.", Door(P(74))),
            _ if self.castle.fallen => ("The castle has fallen.", Event(45)),
            _ => ("Reach Anezka.", Event(45)),
        }
    }
}
impl Gate {
    pub(in crate::gate) fn castle_scene(&self, r: &mut Running) {
        let a = &self.campaign.journey.story.castle;
        match self.campaign.journey.room {
            P(70) => r.gone[17..20].fill(false),
            P(72) => r.gone[190] = a.tome,
            P(73) => {
                if !a.door {
                    r.gone[106] = true;
                }
            }
            P(74) => {
                r.gone[48] = false;
                r.gone[50] = false;
            }
            _ => (),
        }
    }
    pub(in crate::gate) fn castle_region(&mut self, h: &Handle) -> bool {
        if self.phase != Phase::Explore || self.cinematic() || self.reload.is_some() {
            return false;
        }
        let a = &self.campaign.journey.story.castle;
        let p = self.hero().at;
        let cue = match self.campaign.journey.room {
            P(70) if !a.mob && distance(p, [512., -1536., 20.]) < 208. => Cue::MountainMob,
            P(71) if !a.guards && distance(p, [2348., 768., -100.]) < 214. => Cue::Revenants,
            P(73)
                if !a.door
                    && p[2] < -320.
                    && (p[0] - 224.).abs() < 179.
                    && p[1] >= -1376.
                    && p[1] < -800. =>
            {
                self.stop(h);
                self.story.castle_ms = 1;
                return true;
            }
            P(74) if !a.fallen && p[1] >= 1150. => Cue::CastleFall,
            _ => return false,
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    pub(super) fn castle_visit(&mut self, h: &Handle, i: u8, v: Visit) -> bool {
        let a = &self.campaign.journey.story.castle;
        match (i, v) {
            (70, Event(17) | Door(P(71))) if !a.mob => self.start_talk(h, Cue::MountainMob),
            (71, Event(202)) if !a.guards => self.start_talk(h, Cue::Revenants),
            (72, Event(190)) if !a.tome => {
                self.campaign.journey.story.castle.tome = true;
                self.blood_bar();
                self.log("Hands of Destruction   /   Christof learned Decay".into());
                self.hex_take(h, 190);
            }
            (73, Event(104)) if !a.door => self.story.castle_ms = 1,
            (74, Event(45)) if !a.fallen => self.start_talk(h, Cue::CastleFall),
            _ => return false,
        }
        true
    }
    pub(super) fn end_castle(&mut self, h: &Handle, cue: Cue) -> bool {
        let a = &mut self.campaign.journey.story.castle;
        match cue {
            Cue::MountainMob => a.mob = true,
            Cue::Revenants => a.guards = true,
            Cue::CastleFall if !a.fallen => {
                self.story.castle_ms = 1;
                return true;
            }
            _ => return false,
        }
        self.pose_company(h, None);
        self.sites
            .iter_mut()
            .filter(|v| matches!(v.kind, SiteKind::Prague(Event(17 | 202))))
            .for_each(|v| v.used = true);
        self.note = self.campaign.objective().into();
        self.save(false);
        if let Some((target, kind)) = self.story.opener.take() {
            self.open_attack(h, target, kind);
        } else {
            self.detect(h);
        }
        true
    }
    pub(in crate::gate) fn castle_shot(&mut self, h: &Handle, line: usize) {
        // Leave the party's tactical and checkpoint positions intact during the close-up.
        if line == 1
            && let Some(chris) = self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Christof))
        {
            h.run(|r, _| world::place(r, chris.key, [65., 2440., -160.]));
        }
        if matches!(line, 2 | 4 | 8 | 16 | 18) {
            self.opening_sound("explosion_firey", [416., 2112., -156.], 0.20);
        }
        if line == 10
            && let Some(id) = h.run(|r, _| r.guid(48))
        {
            Self::cast_motion(h, id, "special1", false);
        }
        if line == 11 {
            self.opening_sound("rumble_earth_02", [224., 2440., -160.], 0.23);
        }
    }
    pub(in crate::gate) fn castle_tick(&mut self, h: &Handle, dt: u32, skip: bool) {
        let door = self.campaign.journey.room == P(73);
        let duration = if door { 2850 } else { 2400 };
        let old = self.story.castle_ms;
        let now = if skip {
            duration
        } else {
            old.saturating_add(dt).min(duration)
        };
        self.story.castle_ms = now;
        if door {
            if old == 1 {
                h.run(|r, i| {
                    r.gone[106] = false;
                    let shot = path::load(&i.res, &i.fs, b"VYC3VozhdIntro.ncp");
                    r.camera.play_path(
                        shot,
                        1.,
                        path::PathCaller {
                            instance: 0,
                            viewer: 0,
                        },
                    );
                });
                self.opening_sound("rumble_earth_02", [224., -1352., -432.], 0.25);
            }
            if old < 1230 && now >= 1230 {
                if let Some(id) = h.run(|r, _| r.guid(106)) {
                    Self::cast_motion(h, id, "special1", false);
                }
                self.opening_sound("vozhd_idle_02", [248., -280., -448.], 0.27);
            }
        } else {
            if old == 1 {
                self.opening_sound("rumble_earth_02", self.hero().at, 0.22);
                h.run(|r, i| {
                    let shot = path::load(&i.res, &i.fs, b"VysChrisLookAtAnezka.ncp");
                    r.camera.play_path(
                        shot,
                        1.,
                        path::PathCaller {
                            instance: 0,
                            viewer: 0,
                        },
                    );
                });
            }
            if old < 810 && now >= 810 {
                self.opening_sound("explosion_huge_stereo", self.hero().at, 0.28);
            }
            // Move the five pieces of the broken wall only in the collapse shot.
            h.run(|r, _| {
                for (j, k) in [44, 51, 52, 53, 54].into_iter().enumerate() {
                    let mut p = r.world.things[k].position;
                    let t = (now as f32 - 530. - j as f32 * 110.).max(0.) / 1000.;
                    p[2] = (400. - 460. * t * t).max(-320.);
                    world::place(r, k, p);
                }
            });
        }
        if now < duration {
            return;
        }
        self.story.castle_ms = 0;
        self.release_shot(h);
        let mut next = self.snapshot();
        if door {
            next.journey.story.castle.door = true;
        } else {
            next.journey.story.castle.fallen = true;
            self.log("Vyšehrad".into());
        }
        self.reload = Some(next);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn castle_requires_the_boss_and_preserves_a_quiet_route() {
        let mut s = Story {
            council: true,
            ..Default::default()
        };
        assert!(!s.castle_valid(71));
        s.castle.mob = true;
        assert!(s.castle_valid(73));
        assert!(!s.castle_valid(74));
        assert!(s.resident(73, 106).is_none());
        s.castle.door = true;
        assert!(s.resident(73, 106).is_some());
        assert!(!s.castle_valid(74));
        assert!(s.sealed(73, 74).is_some());
        s.floors.entry(73).or_default().defeated.push(106);
        assert!(s.castle_valid(74));
        assert!(s.sealed(73, 74).is_none());
        assert_eq!(s.castle.reward(), 0);
        s.castle.fallen = true;
        assert_eq!(s.castle.reward(), 3550);
        assert!(!s.castle_valid(73));
        assert!(s.sealed(74, 73).is_some());
        s.floors.entry(71).or_default().defeated.push(222);
        assert!(!s.castle_valid(74));
        s.castle.guards = true;
        assert!(s.castle_valid(74));
    }
    #[test]
    fn castle_bestiary() {
        let wolf = Resident::Wolf.fighter();
        let boss = Resident::Vozhd.fighter();
        assert_eq!((wolf.health(), wolf.damage, wolf.brawl), (6, 4, 3));
        assert!(!wolf.ghoul && !wolf.vampire);
        assert_eq!(
            (boss.health(), boss.potence, boss.fortitude, boss.armor),
            (12, 6, 4, 5)
        );
        assert_eq!(
            (boss.armor_penalty(), boss.attack_pool(Attack::Strike)),
            (0, 4)
        );
        assert!(boss.ghoul && !boss.vampire);
        assert_eq!(boss.attack_pool(Attack::Clinch), 4);
        assert_eq!(Fighter { wounds: 4, ..boss }.attack_pool(Attack::Clinch), 3);
        assert_eq!(boss.strength_dice(), 14);
        assert_eq!(population(71) + population(72) + population(73), 82);
    }
}
