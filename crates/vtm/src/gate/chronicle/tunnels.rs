//! Josef's passages and the commission. The arm is a single quest object.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Tunnels {
    pub shortcut: bool,
    pub met: bool,
    pub aftermath: bool,
    pub arm: bool,
    pub reported: bool,
    pub mercy: bool,
}
impl Tunnels {
    pub fn reward(&self) -> u32 {
        1000 * u32::from(self.reported)
    }
}

// Target entrance on each of the 14 region scripts in JOS3_15_1. A bad
// choice loops or returns the party to a different arm of the labyrinth.
const PORTALS: [i32; 14] = [11, 13, 10, 13, 2, 11, 13, 12, 15, 14, 12, 0, 10, 12];
impl Story {
    pub fn tunnels_valid(&self, i: u8) -> bool {
        let t = &self.tunnels;
        let dead = self.floor(38).defeated.contains(&211);
        (self.court.progress == Commission::Delivered
            || (!matches!(i, 36..=38)
                && t == &Tunnels::default()
                && !(36..=38).any(|n| self.floors.contains_key(&n))))
            && (!dead || t.met)
            && (!t.aftermath || dead)
            && (!t.arm || t.aftermath)
            && (!t.reported || t.arm)
            && (!t.mercy || t.reported)
    }
    pub fn sealed(&self, i: u8, to: u8) -> Option<&'static str> {
        match (i, to) {
            (106, 107) if !self.iris_open() => {
                Some("The iris is shut. Kill the Vozhd in the north chamber.")
            }
            (107, 106) if self.cathedral.duel => Some("Vukodlak blocks the way."),
            (108, 106) if !self.cathedral.help => Some("Seek Libussa."),
            (106, 94 | 107) if self.cathedral.help => Some("Face Vukodlak."),
            (94, 106) if self.factory.answer == 0 => {
                Some("No entrance to the Cathedral is in sight.")
            }
            (94, 98) if !self.factory.permit => Some("The factory guards want an invitation."),
            (113, 110) if !self.factory.fred => Some("Ask at the desk for the penthouse."),
            (94, 114) if !self.factory.palette => Some("Find the trail of the artist first."),
            (103, 105) | (105, 103) if !self.warehouse.exposed => {
                Some("The service lift is locked from the office.")
            }
            (93, 103) if !self.sewer.codes => Some("Warehouse locked. Access codes required."),
            (93, 99) if !self.sewer.device => Some("Ask Dev Null about the sewers."),
            (93, 112) if !self.ny.samuel => Some("Find Samuel first."),
            (94, 102) | (102, 94) if !self.sewer.chamber => Some("Open the passage from below."),
            (99, 100) if self.sewer.gate != 3 => Some("Release both floodgate switches."),
            (100, 101) if self.sewer.rail != 7 => Some("Isolate the live rail first."),
            (101, 102) if !self.sewer.lake => Some("Take the skiff across the lake."),
            (92, 79) if self.voyage.debrief => Some("The ship is under way."),
            (79, 80) if !self.temple.heart => Some("Ask Lucretia about her heart."),
            (79, 92) if !self.heart.free => Some("Find the shipping records first."),
            (85, 86) if self.heart.found && !self.heart.guard => Some("Speak to the temple guard."),
            (79, 85) if !self.london.pink => Some("Ask Pink at Club Tenebrae."),
            (85, 86) if !self.temple.lily => Some("Speak to Lily first."),
            (85, 86) if !self.temple.passage => Some("Pull the lever by the hidden door."),
            (77, 78) if !self.escaped() => Some("Break the blood vats or defeat Allatius."),
            (70, 71) if !self.castle.mob => Some("Speak to the rebels."),
            (73, 74) if !self.vozhd_down() => Some("The Vozhd guards the way."),
            (74, 73) if self.castle.fallen => Some("The vault has collapsed."),
            (64, 67..=69) => Some("The street is barricaded."),
            (64, 70) if !self.council => Some("Speak to Ecaterina first."),
            (58, 59) if !self.hex.accepted => Some("Orvus knows the way in."),
            (41, 49) if !self.prison.escaped => Some("Barred from within."),
            (49, 41) if !self.prison.escaped => Some("Look above the gate."),
            (51, 50) if !self.prison.amulet => Some("The amulet opens this seal."),
            (52, 51) if !self.prison.free => Some("Ask Serena about the body."),
            (41, 57 | 43) if !self.vienna.mission => Some("Count Orsi holds the key to the house."),
            (41, 43) if self.tower.sunrise => Some("The clock has sealed the roof."),
            (43, 41) => Some("The clock sealed the way back."),
            (43, 44) if !self.tower.first_open() => Some("The three levers control this door."),
            (44, 45) if !self.tower.second_open() => Some("The five stones control this door."),
            (53, 54) if !self.vienna.invited => Some("Find the sisters at the Green Frog Inn."),
            (21, 36) if self.court.progress != Commission::Delivered => {
                Some("Josef guards the cemetery gate.")
            }
            (24, 32) if !self.tunnels.reported => Some("The prince has not opened the chantry."),
            (34, 35) if !self.chantry.erik => Some("Free Erik to break the ward."),
            (24, 37) if !self.tunnels.shortcut => Some("Barred from the tunnels."),
            _ => None,
        }
    }
    pub fn tunnel_entry(&self, i: u8) -> Option<Cue> {
        let t = &self.tunnels;
        match i {
            38 if self.floor(38).defeated.contains(&211) && !t.aftermath => Some(Cue::AfterVaclav),
            23 if t.arm && !t.reported => Some(Cue::ReturnArm),
            _ => None,
        }
    }

    /// The same room links and locks drive the compass and travel.
    pub fn toward(&self, from: u8, dest: u8) -> Visit {
        // The two lakeshores have no walkable link. Both surface hatches
        // are equally close once opened, so use the one on this bank.
        if from == 101 && !(99..=102).contains(&dest) && self.sewer.chamber {
            return Door(P(if self.sewer.far { 102 } else { 100 }));
        }
        let mut queue = std::collections::VecDeque::from([(from, from)]);
        let mut seen = std::collections::BTreeSet::from([from]);
        while let Some((at, first)) = queue.pop_front() {
            for (_, next, _) in P(at).exits() {
                let P(next) = next else { continue };
                if self.sealed(at, next).is_some() || !seen.insert(next) {
                    continue;
                }
                let step = if at == from { next } else { first };
                if next == dest {
                    if from == 101 && self.sewer.far != (step == 102) {
                        return Event(362);
                    }
                    return Door(P(step));
                }
                queue.push_back((next, step));
            }
        }
        Door(P(dest))
    }
    pub fn maze_goal(&self, entry: i32) -> Visit {
        if self.tunnels.arm && matches!(entry, 0 | 10 | 15) {
            return Door(P(37));
        }
        Event(match entry {
            0 | 10 | 15 => 31,
            11 => 38,
            12 => 37,
            13 => 40,
            14 => 35,
            _ => 209,
        })
    }
    pub fn tunnel_goal(&self, i: u8) -> (&'static str, Visit) {
        let t = &self.tunnels;
        if t.reported {
            return (
                "Investigate the chantry beneath Golden Lane.",
                self.toward(i, 32),
            );
        }
        if t.arm {
            return (
                "Return the reliquary to Prince Brandl.",
                if i == 23 {
                    Event(29)
                } else {
                    self.toward(i, 23)
                },
            );
        }
        match i {
            38 if t.aftermath => ("Take the reliquary of St. George.", Event(209)),
            38 => ("Follow the passages to Václav.", self.maze_goal(0)),
            37 => ("Descend into the labyrinth.", Door(P(38))),
            36 => ("Follow the tunnels beneath Prague.", Door(P(37))),
            _ => ("Enter Josef’s tunnels.", self.toward(i, 37)),
        }
    }
}
impl Gate {
    pub(super) fn tunnel_event(&mut self, h: &Handle, i: u8, k: usize) {
        match (i, k) {
            (37, 135) => self.start_talk(h, Cue::Derelict),
            (38, 31..=44) => {
                let entry = PORTALS[k - 31];
                self.reload = Some(self.snapshot().enter(P(38), entry));
            }
            (38, 209) => {
                let t = &mut self.campaign.journey.story.tunnels;
                if !t.aftermath {
                    self.message("Václav guards the reliquary.");
                    return;
                }
                if t.arm {
                    return;
                }
                t.arm = true;
                if let Some(s) = self.sites.iter_mut().find(|s| s.key == 209) {
                    s.used = true;
                    CombatWorld::remove(h, s.id);
                }
                self.note = self.campaign.objective().into();
                self.log("You have the reliquary of St. George.".into());
                self.save(false);
            }
            _ => (),
        }
    }
    pub(super) fn end_tunnel(&mut self, h: &Handle, cue: Cue, branch: &[u8]) -> bool {
        let t = &mut self.campaign.journey.story.tunnels;
        match cue {
            Cue::Derelict | Cue::PrinceReturn => (),
            Cue::Vaclav => t.met = true,
            Cue::AfterVaclav => t.aftermath = true,
            Cue::ReturnArm if t.arm && !t.reported => {
                t.reported = true;
                t.mercy = branch == b"ev_lib";
                if t.mercy {
                    let c = &mut self.campaign;
                    let v = if c.party.lead == Person::Christof {
                        c.journey.vitae.as_mut()
                    } else {
                        c.party
                            .others
                            .iter_mut()
                            .find(|m| m.person == Person::Christof)
                            .and_then(|m| m.vitality.as_mut())
                    };
                    if let Some(v) = v {
                        v.humanity = (v.humanity + 1).min(10);
                    }
                }
                self.log("Reliquary returned".into());
            }
            _ => return false,
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        if matches!(cue, Cue::Vaclav) {
            if let Some((to, k)) = self.story.opener.take() {
                self.open_attack(h, to, k)
            } else {
                self.detect(h);
            }
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maze_uses_real_region_targets_and_retains_resets() {
        let s = Story::default();
        for start in [0, 10, 11, 12, 13, 14, 15] {
            let mut e = start;
            for _ in 0..5 {
                if e == 2 {
                    break;
                }
                let Event(k) = s.maze_goal(e) else { panic!() };
                e = PORTALS[k - 31];
            }
            assert_eq!(e, 2);
        }
        assert_eq!(PORTALS[43 - 31], 10);
        assert_eq!(PORTALS[42 - 31], 0);
        assert_eq!(PORTALS[39 - 31], 15);
    }
    #[test]
    fn shortcuts_and_payment_require_the_right_story() {
        let mut s = Story::default();
        assert!(s.sealed(21, 36).is_some());
        assert!(!s.tunnels_valid(36));
        s.court.progress = Commission::Delivered;
        assert!(s.sealed(21, 36).is_none());
        assert!(s.sealed(24, 37).is_some());
        assert_eq!(s.toward(24, 37), Door(P(15)));
        s.tunnels.shortcut = true;
        assert_eq!(s.toward(24, 37), Door(P(37)));
        s.tunnels.arm = true;
        assert!(!s.tunnels_valid(38));
        s.tunnels.met = true;
        s.floors.entry(38).or_default().defeated.push(211);
        s.tunnels.aftermath = true;
        assert!(s.tunnels_valid(38));
        assert_eq!(s.tunnels.reward(), 0);
        let earned = s.reward();
        s.tunnels.reported = true;
        assert_eq!(s.reward(), earned + 1000);
        assert_eq!(s.tunnel_entry(23), None);
    }
    #[test]
    fn original_tunnel_rosters_and_rewards_do_not_overlap() {
        for (i, n, xp) in [(36, 54, 2720), (37, 23, 1840), (38, 12, 900)] {
            assert_eq!(population(i), n);
            assert_eq!((0..400).filter(|&k| occupant(i, k).is_some()).count(), n);
            assert_eq!((0..400).map(|k| reward(i, k)).sum::<u32>(), xp);
        }
        let thrall = Resident::Thrall.fighter();
        assert!(!thrall.vampire && thrall.ghoul);
        assert!(Resident::Vaclav.fighter().vampire);
    }
}
