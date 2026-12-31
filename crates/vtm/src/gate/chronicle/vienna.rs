//! Ringstrasse. Access follows Triplets, not possession of a piece of clothing.
use super::*;

const HAUS_GATE: &str = "SOUT_20_1_HausGate";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Vienna {
    pub church: bool,
    pub smith: bool,
    pub invited: bool,
    pub arrived: bool,
    pub met: bool,
    pub agreed: bool,
    pub mission: bool,
    pub haus_seen: bool,
    pub home: bool,
    /// Arrivals already shown. One bit for the inn, one for the reception.
    #[serde(skip_serializing_if = "unseen")]
    pub intros: u8,
}
fn unseen(bits: &u8) -> bool {
    *bits == 0
}
impl Vienna {
    pub fn reward(&self) -> u32 {
        50 * u32::from(self.smith)
            + 25 * u32::from(self.invited)
            + 50 * u32::from(self.agreed)
            + 25 * u32::from(self.mission)
    }
}
impl Story {
    pub fn vienna_valid(&self, i: u8) -> bool {
        let v = &self.vienna;
        if v.home != (i >= 63)
            || v.home && !self.hex.journal
            || !v.home && self.floors.keys().any(|&n| n >= 63)
        {
            return false;
        }
        if !self.departure.crossed {
            return *v == Vienna::default();
        }
        (i != 54 || v.arrived)
            && (!v.arrived || v.invited)
            && (!v.met || v.arrived && (v.mission || i == 54))
            && (!v.agreed || v.met)
            && (!v.mission || v.met)
    }
    pub fn vienna_quest(&self) -> &'static str {
        if self.tower.captured {
            if self.prison.escaped {
                self.hex.title()
            } else {
                "Escape the Teutonic base"
            }
        } else if self.vienna.mission {
            self.tower.title()
        } else if self.vienna.invited {
            "Orsi’s reception"
        } else {
            "The Ringstrasse"
        }
    }
    pub fn vienna_goal(&self, i: u8) -> (&'static str, Visit) {
        let v = &self.vienna;
        if v.home {
            return self.home_goal(i);
        }
        if self.hex.journal && i == 40 {
            return ("Take the road to Prague.", Event(42));
        }
        if self.tower.captured {
            return if self.prison.escaped {
                self.hex_goal(i)
            } else {
                self.prison_goal(i)
            };
        }
        if v.mission {
            return self.tower_goal(i);
        }
        let (goal, dest, target) = if v.invited {
            ("Meet Count Orsi on the western Ringstrasse.", 54, Event(40))
        } else if !v.church && i == 40 {
            ("Find the church on the Ringstrasse.", 55, Coffin)
        } else {
            ("Find the sisters at the Green Frog Inn.", 48, Event(56))
        };
        (
            goal,
            if i == dest {
                target
            } else {
                self.toward(i, dest)
            },
        )
    }
}
impl Gate {
    pub(super) fn vienna_visit(&mut self, h: &Handle, i: u8, v: Visit) -> bool {
        let city = &self.campaign.journey.story.vienna;
        if (i, v) == (40, Event(42)) {
            if self.campaign.can_return_home() {
                self.act(h, Action::Open(Panel::Departure));
            } else {
                self.opening_sound("locked_large_02", self.hero().at, 0.17);
                self.message("Find Etrius’s journal first.");
            }
            return true;
        }
        let cue = match (i, v) {
            (56, Smith) if !city.smith => Cue::Friedrich,
            (48, Keeper) => Cue::FrogKeeper,
            (48, Event(56)) if !city.invited => Cue::Triplets,
            (53, Door(P(54))) if city.invited && !city.arrived => Cue::EnterParty,
            (54, Event(40 | 43)) if !city.met => Cue::MeetOrsi,
            (54, Event(43)) => Cue::KaziReturn,
            (54, Event(40)) => Cue::OrsiReturn,
            (58, Event(53)) => {
                // The gate's bolt is only seen. In a game of turns it costs no blood.
                if !self.room_answers(h, HAUS_GATE, CLICKED, 53)
                    && self.story.queued.is_none()
                    && !self.campaign.told(self.campaign.flag(71))
                {
                    self.start_talk(h, Cue::HausGate);
                }
                return true;
            }
            _ => return false,
        };
        self.start_talk(h, cue);
        true
    }
    /// Swings the gate of the Haus de Hexe out of the way before the company goes on.
    pub(super) fn haus_gate_opens(&mut self, h: &Handle) -> bool {
        self.open_originals(h);
        if self.story.originals.kept(HAUS_GATE, "bOpen") != 0
            || !self.room_answers(h, HAUS_GATE, CLICKED, 53)
        {
            return false;
        }
        self.story.originals.then = Some(Then::Visit(Door(P(59))));
        true
    }

    pub(super) fn end_vienna(&mut self, h: &Handle, cue: Cue, branch: &[u8]) -> bool {
        let city = &mut self.campaign.journey.story.vienna;
        match cue {
            Cue::Friedrich => {
                city.smith = true;
                self.story.shop = Some(Smith);
            }
            Cue::Triplets if !city.invited => {
                city.invited = true;
                // The sisters stay at their table. They are gone when the company comes back.
                h.run(|r, _| r.gone[57] = false);
                for site in &mut self.sites {
                    if site.key == 56 {
                        site.used = true;
                    }
                    if site.key == 57 && site.kind == SiteKind::Loot {
                        site.used = false;
                    }
                }
                self.log("Orsi invited you to his mansion on the western Ringstrasse.".into());
            }
            Cue::EnterParty => city.arrived = true,
            Cue::MeetOrsi if !city.met => {
                city.met = true;
                city.agreed = branch == b"ev_agree";
                self.story.queued = Some(Cue::OrsiMission);
            }
            Cue::OrsiMission if city.met => {
                city.mission = true;
                for site in &mut self.sites {
                    if site.key == 40 {
                        site.stand = None;
                    }
                }
                self.log("Find Luther Black. Reach the clock from the roofs.".into());
            }
            Cue::HausLook => city.haus_seen = true,
            Cue::OrsiReturn | Cue::KaziReturn | Cue::FrogKeeper | Cue::HausGate => (),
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
    fn watchmen_are_mortal_and_their_crossbows_follow_dark_ages_349() {
        let guard = Resident::WatchBow.fighter();
        assert_eq!(Attack::Shot.rated_damage(guard), 3);
        assert_eq!(Attack::Shot.range(guard.weapon), 90.);
        assert_eq!(Attack::Shot.piercing(guard), 2);
        let (_, tip) = Resident::WatchBow.tip();
        assert!(tip.contains("90 m range, pierces 2 armor"), "{tip}");
        assert!(!guard.vampire && !guard.ghoul);
        assert_eq!(guard.track, HealthTrack::Standard);
        assert!(Kind::Resident(Resident::WatchBow).neutral());
        assert!(!Kind::Resident(Resident::BoneBow).neutral());
    }
    #[test]
    fn ring_roads_and_party_access() {
        let mut s = Story::default();
        s.departure.crossed = true;
        assert!(s.sealed(53, 54).is_some());
        assert_eq!(s.toward(41, 48), Door(P(46)));
        assert_eq!(s.toward(53, 48), Door(P(42)));
        assert_eq!(
            P(42)
                .exits()
                .filter(|e| e.1 == P(41))
                .map(|e| e.2)
                .collect::<Vec<_>>(),
            [0, 1]
        );
        assert!(!P(41).exits().any(|e| e.1 == P(42)));
        s.vienna.invited = true;
        assert!(s.sealed(53, 54).is_none());
        assert!(!s.vienna_valid(54));
        s.vienna.arrived = true;
        s.vienna.met = true;
        assert_eq!(s.entry(54), Some(Cue::OrsiMission));
        assert!(!s.vienna_valid(53));
        s.vienna.mission = true;
        assert_eq!(s.vienna.reward(), 50);
        s.vienna.agreed = true;
        assert_eq!(s.vienna.reward(), 100);
        assert!(s.vienna_valid(53));
    }
}
