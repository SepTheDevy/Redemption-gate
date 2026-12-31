//! Separate persistent encounters for Old Town and the second attack on the
//! convent. Small ambient rats and the four knights are not the attack party.
use super::*;
use dialogue::Cue;

const STREET: &[usize] = &[106, 108, 118, 119, 130];
const CONVENT: &[usize] = &[61, 62, 66];

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Watch {
    pub reunion: bool,
    pub sworn: bool,
    pub sunset: bool,
    pub raid: bool,
    pub heard: bool,
    pub alarm: bool,
    pub witness: bool,
    pub locket: bool,
    pub street: campaign::Floor,
    pub convent: campaign::Floor,
}

fn cleared(f: &campaign::Floor, keys: &[usize]) -> bool {
    keys.iter().all(|k| f.defeated.contains(k))
}

fn encounter_valid(f: &campaign::Floor, keys: &[usize]) -> bool {
    f.opened.is_empty()
        && f.taken.is_empty()
        && f.fights as usize <= f.defeated.len()
        && f.defeated
            .iter()
            .enumerate()
            .all(|(i, k)| keys.contains(k) && !f.defeated[..i].contains(k))
}

impl Watch {
    pub fn valid(&self, reported: bool) -> bool {
        encounter_valid(&self.street, STREET)
            && encounter_valid(&self.convent, CONVENT)
            && (!self.reunion || reported)
            && (!self.sworn || self.reunion)
            && (!self.sunset || self.sworn)
            && (!self.raid || self.sunset)
            && (self.street.defeated.is_empty() || self.sunset)
            && (self.raid || !self.street.defeated.iter().any(|k| *k >= 118))
            && (!self.heard || self.street_clear())
            && (!self.alarm || self.heard)
            && (self.convent.defeated.is_empty() || self.alarm)
            && (!self.witness || self.rescued())
            && (!self.locket || self.witness)
    }
    pub fn street_clear(&self) -> bool {
        cleared(&self.street, STREET)
    }
    pub fn rescued(&self) -> bool {
        cleared(&self.convent, CONVENT)
    }

    pub fn population(room: Room) -> &'static [usize] {
        match room {
            Patrol => STREET,
            Assault => CONVENT,
            _ => &[],
        }
    }
    pub fn enemy_reward(room: Room, k: usize) -> u32 {
        match (room, k) {
            (Place(n), _) => chronicle::reward(n, k),
            (Patrol, 118 | 119 | 130) | (Assault, 62 | 66) => 40,
            _ => 20,
        }
    }
    pub fn foes(&self) -> u32 {
        [(Patrol, &self.street), (Assault, &self.convent)]
            .into_iter()
            .flat_map(|(room, level)| {
                level
                    .defeated
                    .iter()
                    .map(move |k| Self::enemy_reward(room, *k))
            })
            .sum::<u32>()
    }
    pub fn rewards(&self) -> u32 {
        // Original AnezkaVisit and the two scripted 50 point awards.
        // Settle PragueByNight once at the rescue, before the original
        // Embrace script would retire the quest from the journal.
        self.foes()
            + 150 * u32::from(self.reunion)
            + 300 * u32::from(self.rescued())
            + 50 * u32::from(self.locket)
    }
    pub fn pending(&self, room: Room) -> Option<Cue> {
        match room {
            Patrol if self.street_clear() && !self.heard => Some(Cue::Cry),
            Assault if !self.alarm => Some(Cue::Siege),
            Assault if self.rescued() && !self.witness => Some(Cue::Witness),
            Assault if self.witness && !self.locket => Some(Cue::Locket),
            _ => None,
        }
    }
}

impl Journey {
    pub fn watch_role(&self, key: usize) -> Option<Role> {
        match (self.room, key) {
            (Night, 62 | 63) => Some(Role::Convent),
            (Patrol, 108) => Some(Role::Feeder),
            (Patrol, 106) | (Assault, 61) => Some(Role::Guard),
            (Patrol, 118 | 119 | 130) | (Assault, 62 | 66) => Some(Role::Revenant),
            _ => None,
        }
    }
    pub fn city_level(&self) -> &campaign::Floor {
        match self.room {
            Place(i) => self.story.floor(i),
            Patrol => &self.watch.street,
            Assault => &self.watch.convent,
            _ => &self.night,
        }
    }
    pub fn city_level_mut(&mut self) -> &mut campaign::Floor {
        match self.room {
            Place(i) => self.story.floors.entry(i).or_default(),
            Patrol => &mut self.watch.street,
            Assault => &mut self.watch.convent,
            _ => &mut self.night,
        }
    }
    pub fn enemy(&self, i: usize, tmpl: &str) -> bool {
        match self.room {
            Place(n) => self.story.resident(n, i).is_some(),
            Mines => true,
            Night => tmpl == "szlachtaconvent",
            _ => Watch::population(self.room).contains(&i),
        }
    }
    pub(super) fn markers(
        &self,
    ) -> impl Iterator<Item = &'static (usize, &'static str, Visit, &'static str)> + '_ {
        self.speakers()
            .iter()
            .filter(|(k, _, _, name)| match self.room {
                Place(n @ 106..=108) => self.story.cathedral_marker(n, *k),
                Place(94 | 98 | 110 | 113 | 114) => self.story.factory_marker(self.room, *k),
                Place(103) => {
                    let w = &self.story.warehouse;
                    match *k {
                        248 => !w.exposed && !w.smack,
                        250 => !w.exposed && !w.thorne,
                        252 => !w.exposed,
                        246 => w.exposed && !w.gone,
                        _ => true,
                    }
                }
                Place(105) if *k == 77 => !self.story.warehouse.exposed,
                Place(105) if *k == 85 => self.story.warehouse.exposed,
                Place(99) if *k == 177 => !self.story.sewer.entered,
                Place(100) if *k == 250 => !self.story.sewer.mural,
                Place(102) if *k == 54 => !self.story.sewer.chamber,
                Place(93) if *k == 127 => !self.story.ny.samuel,
                Place(92) if *k == 42 => !self.story.voyage.ambush,
                Place(92) => self.story.voyage.ambush && !self.story.voyage.debrief,
                Place(80..=83) => !self.story.heart_hidden(self.room, *k),
                Place(85) if self.story.heart.found => !self.story.heart.guard,
                Place(89) if self.story.heart.found => {
                    if *k == 164 {
                        !self.story.heart.barter
                    } else {
                        self.story.heart.barter && !self.story.floor(89).defeated.contains(&161)
                    }
                }
                Place(85) => {
                    !(*k == 108 && self.story.temple.lily
                        || *k == 97 && self.story.temple.proposition)
                }
                Place(89) if *k == 174 => !self.story.temple.met,
                Place(89) if *k == 176 => {
                    self.story.temple.met && !self.story.floor(89).defeated.contains(&176)
                }
                Place(78) => !self.story.london.pink && !self.story.london.mugger,
                Place(91) if *k == 48 => !self.story.london.pink,
                Place(75) if *name == "Relic" => self.story.recovered_item(*k).is_some(),
                Place(77) => {
                    !(*k == 141 && self.story.society.father
                        || matches!(*k, 105 | 126) && self.story.escaped())
                }
                Place(i) => !self.story.hex.hidden(i, *k) && !self.story.castle.hidden(i, *k),
                _ => true,
            })
    }
    fn speakers(&self) -> &'static [(usize, &'static str, Visit, &'static str)] {
        match self.room {
            Place(79) if self.story.temple.heart => &[(82, "otto", Visit::Event(65), "Otto")],
            Place(85) if self.story.heart.found => {
                &[(102, "setite_guardconv1", Visit::Event(102), "Temple guard")]
            }
            Place(89) if self.story.heart.found => &[
                (164, "lucretia", Visit::Event(164), "Lucretia"),
                (161, "giantcobra", Visit::Event(161), "Serpent"),
            ],
            Place(58) if self.story.hex.accepted => &[],
            Place(41) if self.story.prison.escaped => &[],
            Place(48) if self.story.vienna.invited => {
                &[(58, "barkeep_vienna", Visit::Keeper, "Innkeeper")]
            }
            Place(34) if self.story.chantry.erik => &[],
            Place(33) if self.story.chantry.prisoners => &[],
            Place(6) if self.story.chantry.done => &[(35, "ecaterina", Visit::Mentor, "Ecaterina")],
            Place(23) if self.story.tunnels.arm => {
                &[(29, "princerudolf", Visit::Event(29), "Prince Brandl")]
            }
            Place(21) if self.story.commissioned() => &[(105, "josef", Visit::Event(105), "Josef")],
            Place(6) if self.story.asked_for_vitae() => {
                &[(35, "ecaterina", Visit::Mentor, "Ecaterina")]
            }
            Place(6) if self.story.court.progress >= chronicle::Commission::Missing => {
                &[(38, "ecaterina", Visit::Mentor, "Ecaterina")]
            }
            Place(18) if self.story.north.has_shem() => {
                &[(53, "garinol", Visit::Event(53), "Garinol")]
            }
            Place(6) if self.story.university_first() => {
                &[(33, "ecaterina", Visit::Mentor, "Ecaterina")]
            }
            Place(12) => match self.libussa() {
                Some(106) => &[(106, "libussa", Visit::Event(107), "Libussa")],
                Some(_) => &[(107, "libussa", Visit::Event(107), "Libussa")],
                None => &[],
            },
            Convent if self.reported => &[
                (41, "anezka", Visit::Anezka, "Anezka"),
                (40, "archbishop", Visit::Archbishop, "Archbishop Geza"),
            ],
            OldTown if self.reported => &[],
            _ => self.room.people(),
        }
    }
}

impl Gate {
    pub(in crate::gate) fn street_alarm(&mut self, h: &Handle, group: &[usize]) -> bool {
        let j = &self.campaign.journey;
        if j.room == Patrol
            && !j.watch.raid
            && group
                .iter()
                .any(|&i| matches!(self.units[i].key, 118 | 119 | 130))
        {
            self.stop(h);
            self.story.queued = Some(Cue::Raid);
            return true;
        }
        false
    }
    pub(in crate::gate) fn after_street_fight(&mut self, h: &Handle) {
        let c = &self.campaign;
        if c.journey.room == Night {
            if c.level().defeated.len() == 2 {
                self.stop(h);
                self.story.queued = Some(Cue::Collapse);
            } else {
                self.message("One Szlachta remains.");
                self.detect(h);
            }
            return;
        }
        let cue = match c.journey.room {
            Place(i) => c.journey.story.entry(i),
            room => c.journey.watch.pending(room),
        };
        self.note = c.objective().into();
        if let Some(cue) = cue {
            if cue == Cue::EtriusEnd {
                // His combat body has just left the simulation. The final exchange still needs a living speaker.
                self.reload = Some(self.snapshot());
                return;
            }
            if cue == Cue::Witness {
                self.log("The convent is safe   /   +30 XP".into());
            }
            self.story.queued = Some(cue);
        } else {
            self.detect(h);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mortal_has_no_unarmoured_lethal_soak_against_a_revenant() {
        use vtm_game::rpg::dark_ages::Damage;
        let revenant = Role::Revenant.fighter();
        assert_eq!(
            (revenant.weapon, revenant.potence, revenant.skill),
            (Weapon::Sword, 1, 1)
        );
        assert_eq!(revenant.damage, revenant.strength + 2);
        let victim = Fighter {
            armor: 0,
            stamina: 5,
            ..KNIGHT
        };
        assert_eq!(
            Attack::Strike.inflicted_damage(revenant, victim),
            Damage::Lethal
        );
        assert_eq!(Attack::Strike.soak_pool(revenant, victim), 0);
    }
    #[test]
    fn patrol_has_no_early_or_repeat_payout() {
        let mut w = Watch {
            reunion: true,
            sworn: true,
            sunset: true,
            raid: true,
            ..Default::default()
        };
        assert!(!w.valid(false));
        assert!(w.valid(true));
        w.street.defeated.extend(STREET);
        assert_eq!(w.pending(Patrol), Some(Cue::Cry));
        w.heard = true;
        w.alarm = true;
        w.convent.defeated = vec![61, 62, 62];
        assert!(!w.valid(true));
        assert!(!w.rescued());
        w.convent.defeated[2] = 66;
        assert!(w.rescued());
        assert_eq!(w.rewards(), 710);
        w.witness = true;
        w.locket = true;
        assert_eq!(w.pending(Assault), None);
        assert_eq!(w.rewards(), 760);
        let loaded: Watch = serde_json::from_slice(&serde_json::to_vec(&w).unwrap()).unwrap();
        assert_eq!(loaded.rewards(), 760);
        assert!(loaded.valid(true));
        w.street.defeated[0] = 61;
        assert!(!w.valid(true));
    }
    #[test]
    #[ignore = "requires local Prague data in VTM_DATA"]
    fn night_gate_matches_original_door_groups() {
        let data = std::env::var_os("VTM_DATA").unwrap();
        let mut install = Install::open(std::path::Path::new(&data)).unwrap();
        let mut gate = |overlay: Option<&[u8]>| {
            install
                .chronicle_location(b"p1_egnt.nil", overlay, 0, b"christof")
                .unwrap()
        };
        let base = gate(None);
        let wrong = gate(Some(b"EGAT_7_1.nsd"));
        let scene = gate(Some(b"EGNT_7_1.nsd"));
        assert!(wrong.scenes[1].is_none() && scene.scenes[1].is_some());
        assert_eq!(wrong.things.len(), base.things.len());
        assert_eq!(scene.things.len(), base.things.len() + 1);
        assert_eq!(scene.things[55].tmpl, "cartempty");
        for room in [Patrol, Assault] {
            let (level, overlay) = room.scene(1);
            let world = install
                .chronicle_location(level.as_bytes(), Some(overlay.as_bytes()), 0, b"christof")
                .unwrap();
            let mut active = 0;
            let j = Journey {
                room,
                ..Default::default()
            };
            for (key, t) in world.things.iter().enumerate() {
                if !j.enemy(key, &t.tmpl) {
                    continue;
                }
                active += 1;
                let kind = Kind::from(&t.tmpl).unwrap();
                let role =
                    Role::from_scene(kind, 1, &t.tmpl, t.class.as_deref().unwrap_or_default());
                let armed = t.default_weapon.as_deref() == Some(&b"Scimitar"[..]);
                assert_eq!(role == Role::Revenant, armed);
                let xp = vtm_game::rpg::combat::data::ActorCombatData::from_mods(&t.modifiers).xp;
                assert_eq!(xp as u32, Watch::enemy_reward(room, key));
            }
            assert_eq!(active, if room == Patrol { 5 } else { 3 });
        }
        for group in 0..=2 {
            assert!(NightGate.point(&base, group).is_some());
            assert_eq!(
                NightGate.point(&base, group),
                NightGate.point(&scene, group)
            );
        }
    }
}
