//! Vienna, TEU4 to TEU1. The capture jump leaves equipment on each sheet.
//! Serena works the lever through the dead guard, without a new learned power.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Prison {
    pub orsi: bool,
    pub raised: bool,
    pub free: bool,
    pub patrol: bool,
    pub amulet: bool,
    pub armory: bool,
    pub sword: bool,
    pub war: bool,
    pub escaped: bool,
}
impl Prison {
    pub fn reward(&self) -> u32 {
        50 * u32::from(self.orsi) + 25 * u32::from(self.war) + 2000 * u32::from(self.escaped)
    }
}
impl Story {
    pub fn prison_valid(&self, i: u8) -> bool {
        let p = &self.prison;
        if !self.tower.captured {
            return *p == Prison::default() && !(49..=52).contains(&i);
        }
        if !p.escaped && !(49..=52).contains(&i) && i != 45 {
            return false;
        }
        (!p.orsi || i != 45)
            && (!p.raised || p.orsi)
            && (!p.free || p.raised)
            && (!p.patrol || p.free)
            && (p.free || i == 52 || i == 45)
            && p.amulet == self.floor(51).defeated.contains(&279)
            && (!p.amulet || p.free)
            && (p.amulet || !(matches!(i, 49 | 50) || p.armory || p.war || p.escaped))
            && (!p.sword || p.armory)
    }
    pub fn prison_goal(&self, i: u8) -> (&'static str, Visit) {
        let p = &self.prison;
        match i {
            52 if !p.free => ("Have Serena reach the lever through the dead.", Event(363)),
            52 => ("Escape the cells.", Door(P(51))),
            51 if !p.amulet => ("Take the amulet from the Tremere.", Event(203)),
            51 => ("Follow the stairs beyond the seal.", Door(P(50))),
            50 => ("Find the upper garrison.", Door(P(49))),
            49 if !p.escaped => ("Pull the lever above the main gate.", Event(302)),
            49 => ("Return to the Inner Stadt.", Door(P(41))),
            _ => ("Reach the Order of Hermes.", self.toward(i, 46)),
        }
    }
}

impl Gate {
    pub(in crate::gate) fn prison_scene(&self, r: &mut Running) {
        let s = &self.campaign.journey.story.prison;
        if self.campaign.journey.room == P(52) {
            r.gone[407] = s.orsi;
            r.gone[363] = false;
            if s.raised {
                world::place(r, 363, [864., 32., 0.]);
            }
        }
    }
    pub(in crate::gate) fn prison_region(&mut self, h: &Handle) -> bool {
        if self.phase != Phase::Explore || self.cinematic() {
            return false;
        }
        let p = &self.campaign.journey.story.prison;
        let near = |xyz| distance(self.hero().at, xyz) < 188.;
        let cue = match self.campaign.journey.room {
            P(52) if p.free && !p.patrol && near([724., -1152., 0.]) => Cue::TeutonPatrol,
            P(50) if !p.war && near([1264., 1248., 128.]) => Cue::WarRoom,
            P(50) if !p.armory && near([1024., 4016., -16.]) => Cue::AinkurnRoom,
            _ => return false,
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    pub(super) fn prison_visit(&mut self, h: &Handle, n: u8, v: Visit) -> bool {
        let p = &mut self.campaign.journey.story.prison;
        match (n, v) {
            (52, Event(363)) if !p.free && p.orsi => self.start_talk(h, Cue::SerenaCorpse),
            (52, Event(364)) if p.free && !p.patrol => self.start_talk(h, Cue::TeutonPatrol),
            (51, Event(203 | 185)) => {
                if p.amulet {
                    self.message("The amulet broke the seal.")
                } else {
                    self.opening_sound("locked_large_02", self.hero().at, 0.3);
                    self.message("The Tremere carries the amulet.");
                    if let Some(at) = self
                        .units
                        .iter()
                        .find(|u| u.key == 279 && u.alive())
                        .map(|u| u.at)
                    {
                        self.walk_to(h, HERO, at, Goal::Ground);
                    }
                }
            }
            (50, Event(225)) if !p.war => self.start_talk(h, Cue::WarRoom),
            (50, Event(223 | 211)) if !p.armory => self.start_talk(h, Cue::AinkurnRoom),
            (50, Event(211)) if !p.sword => {
                p.sword = true;
                self.campaign
                    .receive(&self.campaign.loot_site("relic", 211), Item::Ainkurn, 1);
                if let Some(site) = self.sites.iter_mut().find(|s| s.key == 211) {
                    site.used = true;
                }
                h.run(|r, _| {
                    r.discard_thing(211);
                });
                self.message("You took Ainkurn.");
                self.save(false);
            }
            (49, Event(302)) if !p.escaped => {
                p.escaped = true;
                self.open_handle(h, 302);
                self.message("Gate opened");
                self.save(false);
            }
            (52, Event(363 | 364)) | (50, Event(223 | 225 | 211)) | (49, Event(302)) => {
                self.message(self.campaign.objective())
            }
            _ => return false,
        }
        true
    }
    pub(super) fn end_prison(&mut self, h: &Handle, cue: Cue) -> bool {
        let p = &mut self.campaign.journey.story.prison;
        match cue {
            Cue::CellOrsi => {
                p.orsi = true;
                h.run(|r, _| {
                    r.discard_thing(407);
                });
                // Serena sees the dead guard as soon as Orsi has left.
                self.story.queued = Some(Cue::SerenaCorpse);
            }
            Cue::SerenaCorpse => {
                p.raised = true;
                self.story.queued = Some(Cue::CellFreedom);
            }
            Cue::CellFreedom => {
                p.free = true;
                self.map.faces[545].locked = false;
                self.open_handle(h, 408);
            }
            Cue::TeutonPatrol => p.patrol = true,
            Cue::WarRoom => p.war = true,
            Cue::AinkurnRoom => p.armory = true,
            _ => return false,
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custody_never_grants_a_key_or_the_gate() {
        let mut s = Story::default();
        assert!(!s.prison_valid(52));
        s.tower.captured = true;
        assert!(s.prison_valid(52) && !s.prison_valid(51));
        s.prison.orsi = true;
        s.prison.raised = true;
        s.prison.free = true;
        assert!(s.prison_valid(51) && !s.prison_valid(50));
        s.prison.amulet = true;
        assert!(!s.prison_valid(50));
        s.floors.entry(51).or_default().defeated.push(279);
        assert!(s.prison_valid(50));
        assert!(s.sealed(49, 41).is_some());
        s.prison.escaped = true;
        assert!(s.prison_valid(41));
        assert_eq!(s.prison.reward(), 2050);
        s.prison.armory = true;
        assert_eq!(s.prison.reward(), 2050);
        s.prison.war = true;
        assert_eq!(s.prison.reward(), 2075);
    }
    #[test]
    #[ignore = "Uses installed scenes in VTM_DATA"]
    fn cell_latches_on_the_only_walkable_threshold() {
        let root = std::env::var_os("VTM_DATA").unwrap();
        let mut install = vtm_game::world::Install::open(std::path::Path::new(&root)).unwrap();
        let (level, scene) = scene(52);
        let w = install
            .chronicle_location(level.as_bytes(), Some(scene.as_bytes()), 0, b"christof")
            .unwrap();
        let mut map = nav::Map::new(&w.level, 1, true);
        let point = |key| {
            w.entrance_places()
                .iter()
                .find(|p| p.key == key && p.order == 0)
                .unwrap()
                .position
        };
        let inside = map.locate(point(1)).1;
        let stairs = map.locate(point(0)).1;
        for free in [false, true] {
            map.faces[545].locked = !free;
            let tree = map.tree(inside);
            assert!(map.route(&tree, inside, [654., 850., 0.]).is_some());
            assert_eq!(map.route(&tree, inside, stairs).is_some(), free);
        }
    }
    #[test]
    fn mortal_guards_and_knight_commanders() {
        for guard in [
            Resident::TeutonSword,
            Resident::TeutonMace,
            Resident::TeutonHammer,
        ] {
            let f = guard.fighter();
            assert!(!f.vampire && !f.ghoul);
            assert_eq!(f.armor, 2);
            let unarmed = Fighter {
                weapon: Weapon::Unarmed,
                shield: false,
                ..KNIGHT
            };
            assert!(unarmed.can_defend(Defense::Dodge(0), Attack::Strike, f));
            assert!(!unarmed.can_defend(Defense::Parry(0), Attack::Strike, f));
        }
        for r in [Resident::RedKnight, Resident::BlackKnight] {
            assert!(r.fighter().vampire);
        }
    }
}
