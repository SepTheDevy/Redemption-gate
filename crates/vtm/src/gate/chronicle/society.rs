//! SOC3_Main, SOC3_Awaken and SOC1_Father. Script actor 223 is a one-off
//! encounter. Weapons and original relic drops use the room inventory ledger.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Society {
    pub basement: bool,
    pub members: bool,
    pub relics: bool,
    pub gun: bool,
    pub father: bool,
    pub spilled: bool,
    pub exposed: bool,
}
impl Society {
    pub fn reward(&self) -> u32 {
        25 * u32::from(self.members) + 50 * u32::from(self.father)
    }
}
// Script order g0..g15, resolved against the placed SOC3 scene.
const SLOTS: [usize; 16] = [
    262, 261, 264, 265, 266, 267, 259, 258, 271, 260, 209, 268, 269, 273, 272, 270,
];
fn carried(i: Item) -> Option<&'static str> {
    use Item::*;
    Some(match i {
        Blessed => "broadswordholy",
        Ainkurn => "ainkurnsword",
        Ring => "griffinRing",
        Gloves => "gauntletAccuracy",
        Amulet => "amuletWIT",
        Hewer => "gauntletSTR",
        FineCut => "blackGloves",
        Swift => "gauntletDodge",
        Relay => "gauntletDEX",
        Vow => "holyCross",
        Hunter => "amuletPER",
        Maker => "amuletINT",
        Fang => "beserkerFang",
        Ash => "bloodNecklace",
        Sentinel => "ringChrysostom",
        Wrestler => "bloodRing",
        _ => return None,
    })
}
impl Story {
    pub fn escaped(&self) -> bool {
        self.society.spilled || self.floor(77).defeated.contains(&126)
    }
    pub fn society_valid(&self, i: u8) -> bool {
        let s = &self.society;
        if !self.legacy.as_ref().is_some_and(|l| l.first) {
            return *s == Society::default()
                && i <= 75
                && self.floors.keys().all(|n| *n <= 75)
                && self.floor(75).opened.is_empty();
        }
        let f = self.floor(77);
        let dead = f.defeated.contains(&126);
        let used = f.opened.contains(&105);
        (!dead || s.father && !s.spilled)
            && (s.spilled == used)
            && (!used || s.father)
            && (!s.exposed || used && f.opened.contains(&102))
            && (self.escaped() || i < 78 && self.floors.keys().all(|k| *k < 78))
            && (!s.gun
                || self.floor(75).opened.contains(&223)
                || self.floor(76).opened.contains(&38))
    }
    // A legacy is a read-only inventory snapshot. The ledger, not the current
    // bag, determines if a stack can still be recovered after trading it away.
    pub fn recovered_item(&self, key: usize) -> Option<(Item, u16)> {
        let pack = &self.legacy.as_ref()?.pack;
        let j = SLOTS.iter().position(|&x| x == key)?;
        let &item = pack
            .order
            .iter()
            .filter(|&&i| carried(i).is_some())
            .nth(j)?;
        Some((item, pack.count(item)))
    }
    pub fn society_pickup(&self, n: u8, key: usize) -> Option<(Item, u16)> {
        use Item::*;
        Some(match (n, key) {
            (75, 223) => (Pistol, 1),
            (75, 36 | 9 | 197 | 212 | 226) | (76, 148 | 161 | 172 | 223 | 229) => (Flask, 1),
            (75, 57 | 201 | 276 | 277) | (76, 37 | 121) => (Nine, 15),
            (75, 56) => (Cartridges, 6),
            (76, 38) => (Pistol, 1),
            (75, k) => return self.recovered_item(k),
            _ => return None,
        })
    }
    pub fn society_opened(&self, n: u8, k: usize) -> bool {
        self.society_pickup(n, k).is_some() || n == 77 && matches!(k, 102 | 105)
    }
    pub fn escape_goal(&self, i: u8) -> (&'static str, Visit) {
        match i {
            75 => {
                let opened = &self.floor(75).opened;
                if !opened.contains(&36) {
                    return ("Recover the plasma beside the worker.", Event(36));
                }
                if let Some(&k) = SLOTS.iter().find(|k| {
                    !opened.contains(k)
                        && self
                            .recovered_item(**k)
                            .is_some_and(|(x, _)| matches!(x, Item::Blessed | Item::Ainkurn))
                }) {
                    return ("Recover your blade.", Event(k));
                }
                if !opened.contains(&223) {
                    return ("Collect the worker's pistol.", Event(223));
                }
                ("Reach the Society archives.", Door(P(76)))
            }
            76 => ("Climb to the main hall.", Door(P(77))),
            77 if self.escaped() => ("Leave for West London.", Door(P(78))),
            77 if !self.society.father => ("Find Father Allatius upstairs.", Event(141)),
            77 => ("Break the blood vats or defeat Allatius.", Event(105)),
            _ => ("Trace the Prague shipments.", Door(P(79))),
        }
    }
}
impl Gate {
    pub(in crate::gate) fn society_scene(&self, r: &mut Running) {
        let j = &self.campaign.journey;
        if j.room == P(77) {
            r.gone[105] = j.story.escaped();
            r.gone[126] = j.story.escaped();
        }
    }
    pub(in crate::gate) fn society_region(&mut self, h: &Handle) -> bool {
        if self.phase != Phase::Explore || self.cinematic() || self.reload.is_some() {
            return false;
        }
        let j = &self.campaign.journey;
        let p = self.hero().at;
        let s = &j.story.society;
        let cue = match j.room {
            P(75) if !s.basement && distance(p, [-151., -889., 92.]) < 164. => Cue::Basement,
            P(75) if !s.members && distance(p, [-155., -1155., 79.]) < 183. => Cue::MeetMembers,
            P(75) if !s.relics && distance(p, [528., 1966., 168.]) < 190. => Cue::Relics,
            P(77) if !s.father && p[2] > -340. && distance(p, [5., 38., -124.]) < 268. => {
                Cue::Father
            }
            _ => return false,
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    pub(in crate::gate) fn society_alarm(&mut self, h: &Handle, ids: &[usize]) -> bool {
        let j = &self.campaign.journey;
        let cue = match j.room {
            P(75)
                if !j.story.society.members
                    && ids
                        .iter()
                        .any(|&i| matches!(self.units[i].key, 242 | 246 | 247)) =>
            {
                Cue::MeetMembers
            }
            P(77) if !j.story.society.father && ids.iter().any(|&i| self.units[i].key == 126) => {
                Cue::Father
            }
            _ => return false,
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    pub(super) fn society_visit(&mut self, h: &Handle, n: u8, v: Visit) -> bool {
        let s = &self.campaign.journey.story;
        if let Door(P(to)) = v {
            if let Some(msg) = s.sealed(n, to) {
                if (n, to) == (77, 78) {
                    self.opening_sound("locked_large_02", self.hero().at, 0.3);
                }
                self.message(msg);
                return true;
            }
            return false;
        }
        let Event(k) = v else { return false };
        if s.floor(n).opened.contains(&k) {
            return true;
        }
        if let Some((item, count)) = s.society_pickup(n, k) {
            let gun = item == Item::Pistol && !s.society.gun;
            let c = &mut self.campaign;
            // The read-only snapshot still determines the original recovery order.
            // Only a flagged relic gets its medieval roll and fitted stones back.
            if n == 75
                && SLOTS.contains(&k)
                && let Some(old) = &c.journey.story.legacy
            {
                c.bag.add(item, count);
                c.bag.pieces.copy_from(&old.pack.pieces, item, count);
            } else {
                c.receive(&c.loot_site("society", k), item, count);
            }
            let mut found = format!("Recovered / {} x{count}", item.name());
            if n == 75 && k == 223 {
                // The script fires once. Keep the remaining rounds finite.
                c.bag.add(Item::Nine, 14);
                c.bag.reload(Gun::Pistol);
                found = format!("{found}, {}", Item::Nine.counted(14));
            }
            c.level_mut().opened.push(k);
            self.log(found);
            self.hex_take(h, k);
            if gun {
                self.start_talk(h, Cue::ModernGun);
            }
            return true;
        }
        let cue = match (n, k) {
            (75, 204) => Cue::Document(0),
            (75, 202) => Cue::Document(5),
            (75, 274) => Cue::Document(1),
            (76, 157) => Cue::Document(2),
            (76, 156) => Cue::Document(3),
            (76, 155) => Cue::Document(4),
            (76, 154) => Cue::Document(6),
            (76, 153) => Cue::Document(7),
            (77, 104) => Cue::Document(8),
            (77, 103) => Cue::Document(9),
            (77, 102) => Cue::Document(10),
            (77, 141 | 105 | 126) if !s.society.father => Cue::Father,
            (77, 105) if !s.escaped() => Cue::Spill,
            (77, 126) if !s.escaped() => {
                if let Some(i) = self.units.iter().position(|u| u.key == 126 && u.alive()) {
                    self.alert(h, Some(i));
                }
                return true;
            }
            _ => {
                self.message(self.campaign.objective());
                return true;
            }
        };
        self.start_talk(h, cue);
        true
    }
    pub(super) fn end_society(&mut self, h: &Handle, cue: Cue) -> bool {
        let c = &mut self.campaign;
        let s = &mut c.journey.story.society;
        match cue {
            Cue::Basement => s.basement = true,
            Cue::MeetMembers => s.members = true,
            Cue::Relics => s.relics = true,
            Cue::ModernGun => s.gun = true,
            Cue::Father => s.father = true,
            Cue::Document(10) => {
                c.level_mut().opened.push(102);
                self.hex_take(h, 102);
            }
            Cue::Document(0..pages::GARINOL) => (),
            Cue::Spill if s.father && !s.spilled => {
                if c.level().opened.contains(&102) {
                    self.story.queued = Some(Cue::Exposure);
                    return true;
                }
                self.break_vats(h, false);
                return true;
            }
            Cue::Exposure => {
                self.break_vats(h, true);
                return true;
            }
            _ => return false,
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        if matches!(cue, Cue::MeetMembers | Cue::Father) && !self.resume_opening(h) {
            self.detect(h);
        }
        true
    }

    fn break_vats(&mut self, h: &Handle, exposed: bool) {
        if self.campaign.journey.story.escaped() {
            return;
        }
        self.campaign.level_mut().opened.push(105);
        let s = &mut self.campaign.journey.story.society;
        s.spilled = true;
        s.exposed = exposed;
        self.open_society(h);
        self.reload = Some(self.snapshot());
    }
    pub(in crate::gate) fn open_society(&mut self, h: &Handle) {
        h.run(|r, _| self.society_scene(r));
        self.log("Society doors open".into());
        self.note = self.campaign.objective().into();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "uses the local game archives"]
    fn only_flagged_gear_reaches_the_laboratory() {
        use vtm_game::rpg::items::{ItemData, flag};
        let root = std::env::var_os("VTM_DATA").unwrap();
        let game = Install::open(std::path::Path::new(&root)).unwrap();
        let mut count = 0;
        for &i in Item::ALL {
            if let Some(key) = carried(i) {
                let it = game
                    .tables
                    .item_template(key.as_bytes())
                    .unwrap_or_else(|| panic!("Missing template {key}"));
                assert_ne!(it.flags & flag::CARRYTOMODERNDAY, 0, "{i:?}");
                count += 1;
            }
        }
        assert_eq!(count, SLOTS.len());
        assert!(carried(Item::Sword).is_none());
    }
    #[test]
    fn the_vats_and_killing_the_priest_are_mutually_exclusive() {
        let mut s = Story {
            legacy: Some(Box::new(awakening::Legacy {
                version: 1,
                stored: Default::default(),
                first: true,
                companions: Vec::new(),
                pack: inventory::Bag::empty(),
                stash: [0; Item::ALL.len()],
            })),
            ..Story::default()
        };
        assert!(s.society_valid(77) && !s.society_valid(78));
        s.society.father = true;
        s.floors.entry(77).or_default().defeated.push(126);
        assert!(s.society_valid(78) && s.escaped());
        s.society.spilled = true;
        s.floors.get_mut(&77).unwrap().opened.push(105);
        assert!(!s.society_valid(78));
        s.floors.get_mut(&77).unwrap().defeated.clear();
        assert!(s.society_valid(78) && s.resident(77, 126).is_none());
        s.society.exposed = true;
        assert!(!s.society_valid(78));
        s.floors.get_mut(&77).unwrap().opened.push(102);
        assert!(s.society_valid(78));
    }
    #[test]
    fn the_workers_pistol_is_named_with_its_rounds() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut c = Campaign::default();
        c.journey.room = P(75);
        let mut g = Gate::new(1, c, None);
        g.units.push(Unit::new(1, 1, Kind::Christof, [0.; 3], 0));
        g.phase = Phase::Explore;
        let before = g.campaign.bag.clone();
        assert!(g.society_visit(&h, 75, Event(223)));
        let told = serde_json::to_string(&g.feed).unwrap();
        assert!(told.contains(Item::Pistol.name()));
        assert_eq!(
            g.campaign.bag.count(Item::Pistol),
            before.count(Item::Pistol) + 1
        );
        assert!(told.contains(&Item::Nine.counted(14)), "{told}");
    }
    #[test]
    fn short_burn_uses_only_fortitude_against_five() {
        use vtm_game::rpg::dark_ages::{Damage, strike};
        let mut gunner = Resident::Incinerator.fighter();
        let mut victim = Fighter {
            stamina: 5,
            armor: 4,
            fortitude: 1,
            vampire: true,
            ..KNIGHT
        };
        let fire = strike(&mut gunner, &mut victim, Defense::None, Attack::Jet, || 8);
        assert!(fire.connected);
        assert!(fire.damage.dice.is_empty());
        assert_eq!(
            (fire.damage.successes, fire.soak.dice.len(), fire.lost),
            (1, 1, 0)
        );
        victim.fortitude = 0;
        let fire = strike(&mut gunner, &mut victim, Defense::None, Attack::Jet, || 8);
        assert_eq!((fire.lost, fire.damage_type), (1, Damage::Aggravated));
        assert_eq!(victim.armor, 4);
        assert!(Attack::Jet.range_penalty(gunner.weapon, 4.1).is_none());
    }
}
