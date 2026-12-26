//! The Prague quest starts at the University. Only OldTown exit 3 changes chronicle.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Departure {
    pub ready: bool,
    pub abandoned: bool,
    pub farewell: bool,
    pub crossed: bool,
}

impl Departure {
    // UNIV_18_1 pays at ev_heart, OLDT_18_1 on the single farewell.
    // OLDT_EastGateClickExit completes the quest without paying it again.
    pub fn reward(&self) -> u32 {
        100 * u32::from(self.ready && !self.abandoned) + 50 * u32::from(self.farewell)
    }
}
impl Story {
    pub fn departure_valid(&self, i: u8) -> bool {
        let d = &self.departure;
        (!d.ready || self.chantry.done)
            && (!d.abandoned || d.ready)
            && (!d.farewell || d.ready)
            && (!d.crossed || d.farewell)
            && d.crossed == (i >= 40)
            && (d.crossed || self.floors.keys().all(|n| *n < 40))
    }
    pub fn departure_goal(&self, i: u8) -> (&'static str, Visit) {
        if self.departure.crossed {
            return self.vienna_goal(i);
        }
        (
            "Leave for Vienna through the East Gate.",
            if i == 12 {
                Door(P(11))
            } else {
                self.toward(i, 12)
            },
        )
    }
    pub fn resident(&self, i: u8, k: usize) -> Option<Kind> {
        if (i == 106 && k == 117 && !self.cathedral.zulo)
            || (i == 107 && k == 96 && !self.cathedral.duel)
        {
            return None;
        }
        if (i == 114 && !self.factory.met) || (i == 98 && !self.factory.office) {
            return None;
        }
        if (i == 101 && k == 298 && !self.sewer.lake) || (i == 102 && !self.sewer.chamber) {
            return None;
        }
        if i == 93 && !self.ny.ambush {
            return None;
        }
        if i == 92 && !self.voyage.ambush {
            return None;
        }
        if i == 89 && self.heart.found {
            return (k == 161 && self.heart.barter).then_some(Kind::Resident(Resident::Cobra));
        }
        if i == 83 && !self.heart.found {
            return None;
        }
        if i == 77 && k == 126 && self.society.spilled {
            return None;
        }
        if i == 73 && k == 106 && !self.castle.door {
            return None;
        }
        if i == 59 && (k == 53 && self.hex.erik.is_none() || k == 63 && !self.hex.duel) {
            return None;
        }
        // One earlier actor was removed in OLDT_18_1. The four named guards
        // move back one index. Slot 121 is now the player.
        occupant(
            i,
            if i == 12 && self.departure.ready {
                k.checked_add(1)?
            } else {
                k
            },
        )
    }
    fn commission(&mut self, abandoned: bool) {
        if self.departure.ready {
            return;
        }
        self.departure.ready = true;
        self.departure.abandoned = abandoned;
        if let Some(f) = self.floors.get_mut(&12) {
            for id in &mut f.defeated {
                *id -= 1;
            }
            for body in &mut f.fallen {
                body.key = body.key.saturating_sub(1);
            }
            for key in &mut f.left {
                *key = key.saturating_sub(1);
            }
        }
        self.mortis.leave_prague();
    }
}

impl Campaign {
    pub(in crate::gate) fn can_return_home(&self) -> bool {
        let s = &self.journey.story;
        self.journey.room == P(40)
            && !s.vienna.home
            && s.hex.journal
            && s.hex.fled
            && s.hex.erik.is_some()
            && self.party.size() == 3
            && [Person::Christof, Person::Wilhem, Person::Serena]
                .into_iter()
                .all(|p| self.party.has(p))
    }
    // NRTH_23_1 checks journal flag 308. EGNT_25_1 destroys the quest without awarding its listed XP.
    pub(in crate::gate) fn returning_home(&self) -> Option<Self> {
        if !self.can_return_home() || !self.valid() {
            return None;
        }
        let mut next = self.clone().enter(P(63), 0);
        next.journey.story.vienna.home = true;
        next.valid().then_some(next)
    }
}
impl Gate {
    pub(in crate::gate) fn leaving_vienna(&self) -> bool {
        self.campaign.journey.room == P(40)
    }
    fn depart_vienna(&mut self) {
        let now = self.snapshot();
        self.panel = Panel::World;
        let Some(next) = now.returning_home() else {
            self.message("Check the journal and the coterie.");
            return;
        };
        if let Some(dir) = self.saves.as_ref()
            && let Err(e) = now.save(&dir.join(resume::VIENNA))
        {
            self.message(format!("Still in Vienna. Departure save failed. {e}"));
            return;
        }
        self.story.road = Some((0, Box::new(next)));
    }
    pub(super) fn end_departure(&mut self, cue: Cue, branch: &[u8]) -> bool {
        let s = &mut self.campaign.journey.story;
        match cue {
            Cue::Commission if s.chantry.done && !s.departure.ready => {
                let sin = story::talk::sin(cue, branch, 0);
                s.commission(sin.is_some());
                if let Some(sin) = sin {
                    // Story flag 107. A conscience check replaces the scripted
                    // automatic loss for abandoning a mortal to danger.
                    self.log("You forsook Anezka. Your conscience is tested.".into());
                    self.conscience(sin);
                } else {
                    self.log("You stand by Anezka.".into());
                }
            }
            Cue::Leave | Cue::Farewell if s.departure.ready && !s.departure.farewell => {
                s.departure.farewell = true;
                self.log("The coterie is ready".into());
            }
            _ => return false,
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        true
    }
    pub(in crate::gate) fn departure_warning(&self) -> &'static str {
        let s = &self.campaign.journey.story;
        if self.leaving_vienna() {
            if !s.hex.reclaimed {
                "Erik’s things will stay in Haus de Hexe."
            } else if !s.hex.reported {
                "You can still show Orvus the journal."
            } else {
                "Christof, Wilhem and Serena will travel together."
            }
        } else if !s.chantry.prisoners {
            "The chantry prisoners are still captive."
        } else if !s.tunnels.shortcut {
            "The Golden Lane shortcut is still barred."
        } else if !s.coffin {
            "You can still train at the haven."
        } else {
            "The prisoners are free. The road is open."
        }
    }
    pub(in crate::gate) fn depart(&mut self) {
        if self.panel == Panel::Departure
            && self.phase == Phase::Explore
            && self.leaving_vienna()
            && self.reload.is_none()
            && !self.cinematic()
        {
            self.depart_vienna();
            return;
        }
        if self.panel != Panel::Departure
            || self.phase != Phase::Explore
            || self.campaign.journey.room != P(12)
            || !self.campaign.journey.story.departure.farewell
            || self.campaign.journey.story.departure.crossed
            || self.reload.is_some()
        {
            return;
        }
        let mut next = self.snapshot();
        if let Some(dir) = self.saves.as_ref()
            && let Err(e) = next.save(&dir.join(resume::DEPARTURE))
        {
            self.panel = Panel::World;
            self.message(format!("Still in Prague. Departure save failed. {e}"));
            return;
        }
        next.journey.story.departure.crossed = true;
        self.panel = Panel::World;
        self.reload = Some(next.enter(P(40), 0));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vienna_and_prague_return_cannot_share_a_live_location() {
        let mut s = Story::default();
        s.departure.crossed = true;
        assert!(!s.vienna_valid(63));
        s.vienna.home = true;
        assert!(!s.vienna_valid(63));
        s.hex.journal = true;
        assert!(s.vienna_valid(63));
        assert!(!s.vienna_valid(40));
        s.vienna.home = false;
        s.floors.entry(63).or_default();
        assert!(!s.vienna_valid(40));
    }
    #[test]
    fn travel_clears_scene_powers_and_an_incomplete_party_cannot_return() {
        let mut c = Campaign::default();
        c.journey.room = P(40);
        c.journey.story.chantry.erik = true;
        c.journey.vitae = Some(vitae::Vitae {
            instructed: true,
            ..vitae::Vitae::christof(true)
        });
        c.recruit_wilhem();
        c.recruit_erik();
        let i = c.party.index(Person::Erik).unwrap();
        c.swap_sheet(i);
        c.journey.vitae.as_mut().unwrap().feral = true;
        c.swap_sheet(i);
        c.journey.vitae.as_mut().unwrap().strength = 2;
        let mut next = c.enter(P(63), 0);
        assert_eq!(next.journey.vitae.unwrap().strength, 0);
        assert!(!next.party.others.iter().any(|m| m.vitality.unwrap().feral));
        assert!(!next.can_return_home());
        next.journey.room = P(40);
        assert!(next.returning_home().is_none());
    }
    #[test]
    fn old_town_keeps_guard_identities_and_the_gate_never_pays_twice() {
        let mut s = Story::default();
        s.chantry.done = true;
        s.floors.entry(12).or_default().defeated = vec![114, 116, 121];
        assert!(!s.departure_valid(40));
        assert_eq!(s.departure.reward(), 0);
        s.commission(false);
        s.commission(true);
        assert_eq!(s.floor(12).defeated, [113, 115, 120]);
        assert_eq!(s.resident(12, 121), None);
        assert_eq!(s.resident(12, 116), None);
        assert_eq!(s.resident(12, 113), Some(Kind::Knight));
        assert_eq!(s.departure.reward(), 100);
        s.departure.crossed = true;
        assert!(!s.departure_valid(40));
        s.departure.farewell = true;
        assert!(!s.departure_valid(12));
        assert!(s.departure_valid(40));
        assert_eq!(s.departure.reward(), 150);
        s.departure.abandoned = true;
        assert_eq!(s.departure.reward(), 50);
    }
    #[test]
    fn two_old_town_guards_never_drop_the_same_rolled_copy() {
        let mut both = 0;
        for seed in 1..=4000 {
            let mut c = Campaign::default().with_finds(seed);
            c.journey.room = P(12);
            // One guard falls before the commission. Afterwards the next one
            // answers to the same number.
            c.spoils(114, false);
            c.journey.story.commission(false);
            c.spoils(114, false);
            both += usize::from(c.bag.pieces.0.len() == 2);
            assert!(c.bag.valid() && c.unique_pieces(), "campaign {seed}");
        }
        assert!(both > 100, "only {both} campaigns with two pieces");
    }
}
