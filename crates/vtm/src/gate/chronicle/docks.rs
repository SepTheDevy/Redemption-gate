//! DOCK_33_1_Main. George starts the search for codes. Only rescuing
//! Samuel opens the apartment. Neither contact supplies warehouse access.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Docks {
    pub george: bool,
    pub homeless: bool,
    pub greeting: u8,
    pub ambush: bool,
    pub samuel: bool,
    pub hank: bool,
    pub emelia: bool,
    pub second: bool,
    pub goodbye: bool,
}

impl Docks {
    pub fn reward(&self) -> u32 {
        50 * (u32::from(self.george) + u32::from(self.ambush) + u32::from(self.emelia))
            + 25 * (u32::from(self.samuel) + u32::from(self.hank))
    }
}
impl Story {
    pub fn docks_valid(&self, n: u8) -> bool {
        let d = &self.ny;
        let dead = &self.floor(93).defeated;
        (self.voyage.arrived || *d == Docks::default())
            && (d.ambush || dead.is_empty())
            && (!d.samuel || d.ambush && [126, 130, 131].iter().all(|k| dead.contains(k)))
            && d.greeting < 4
            && (d.homeless || d.greeting == 0)
            && (d.emelia || !(d.second || d.goodbye))
            && (n < 93 || self.voyage.arrived)
    }
    pub fn docks_entry(&self, n: u8) -> Option<Cue> {
        (n == 93 && self.ny.ambush && !self.ny.samuel && self.floor(93).defeated.len() == 3)
            .then_some(Cue::SaveSamuel)
    }
    pub fn docks_goal(&self, n: u8) -> (&'static str, Visit) {
        let (msg, v) = if !self.ny.george {
            ("Find George Thorne on the docks.", Event(128))
        } else if !self.ny.ambush {
            ("Find Samuel on the north quay.", Event(127))
        } else if !self.ny.samuel {
            ("Save Samuel from the Sabbat.", Event(127))
        } else {
            ("Visit Dev Null’s apartment.", Door(P(112)))
        };
        (msg, if n == 93 { v } else { self.toward(n, 93) })
    }
}
/// Hank's two sliding walls and where they rest once he has shown his stock.
const WALLS: [(usize, Pos); 2] = [(54, [328., 968., -102.]), (53, [472., 856., -102.])];

impl Gate {
    pub(in crate::gate) fn docks_scene(&self, r: &mut Running) {
        let d = &self.campaign.journey.story.ny;
        if self.campaign.journey.room == P(109) && d.hank {
            for (wall, at) in WALLS {
                world::place(r, wall, at);
            }
        }
        if self.campaign.journey.room != P(93) {
            return;
        }
        for k in [126, 130, 131] {
            r.gone[k] = !d.ambush;
        }
        r.gone[127] = true;
        r.gone[128] = false;
        r.gone[120] = false;
    }
    pub(in crate::gate) fn docks_region(&mut self, h: &Handle) -> bool {
        let j = &self.campaign.journey;
        if j.room != P(93)
            || self.phase != Phase::Explore
            || self.cinematic()
            || self.reload.is_some()
        {
            return false;
        }
        let d = &j.story.ny;
        let p = self.hero().at;
        let cue = if !d.george && distance(p, [-944., -1548., 24.]) < 185. {
            Cue::MeetGeorge
        } else if !d.homeless && distance(p, [-2144., -1120., 24.]) < 185. {
            Cue::Homeless
        } else if !d.ambush
            && (distance(p, [-3400., 628., 248.]) < 225.
                || distance(p, [-3544., 1040., 240.]) < 310.)
        {
            Cue::SabbatAttack
        } else {
            return false;
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    pub(in crate::gate) fn docks_shot(&mut self, h: &Handle, cue: Cue) {
        match cue {
            Cue::MeetGeorge | Cue::GeorgeReturn => self.pose_company(h, Some(0)),
            Cue::Homeless | Cue::Homeless1 | Cue::Homeless2 | Cue::Homeless3 | Cue::Homeless4 => {
                self.pose_company(h, Some(1))
            }
            Cue::SabbatAttack | Cue::SaveSamuel => {
                self.pose_company(h, Some(3));
                h.run(|r, _| {
                    r.gone[127] = false;
                    // Move the speaking model clear of the dumpster at the alley wall.
                    world::place(
                        r,
                        127,
                        if cue == Cue::SaveSamuel {
                            [-3544., 1040., 240.]
                        } else {
                            [-3650., 1052., 245.]
                        },
                    );
                    for k in [126, 130, 131] {
                        r.gone[k] = cue == Cue::SaveSamuel;
                    }
                });
            }
            Cue::Hank
            | Cue::MeetEmelia
            | Cue::MeetEmeliaNoPink
            | Cue::SecondEmelia
            | Cue::EmeliaGoodbye => self.pose_company(h, Some(0)),
            _ => (),
        }
    }
    pub(super) fn docks_visit(&mut self, h: &Handle, n: u8, v: Visit) -> bool {
        let s = &self.campaign.journey.story;
        let d = &s.ny;
        match (n, v) {
            (_, Door(P(to))) => {
                if let Some(msg) = s.sealed(n, to) {
                    self.message(msg)
                } else {
                    return false;
                }
            }
            (93, Event(128)) => self.start_talk(
                h,
                if d.george {
                    Cue::GeorgeReturn
                } else {
                    Cue::MeetGeorge
                },
            ),
            (93, Event(120)) => self.start_talk(
                h,
                if !d.homeless {
                    Cue::Homeless
                } else {
                    [
                        Cue::Homeless1,
                        Cue::Homeless2,
                        Cue::Homeless3,
                        Cue::Homeless4,
                    ][d.greeting as usize]
                },
            ),
            (93, Event(127)) if !d.ambush => self.start_talk(h, Cue::SabbatAttack),
            (93, Event(127)) if s.docks_entry(n).is_some() => self.start_talk(h, Cue::SaveSamuel),
            (93, Event(127)) => self.message("Drive off the Sabbat."),
            (109, Event(55)) if !d.hank && self.campaign.party.has(Person::Pink) => {
                self.start_talk(h, Cue::Hank)
            }
            (111, Event(33)) if !d.emelia => self.start_talk(
                h,
                if self.campaign.party.has(Person::Pink) {
                    Cue::MeetEmelia
                } else {
                    Cue::MeetEmeliaNoPink
                },
            ),
            (111, Event(33)) if !d.second => self.start_talk(h, Cue::SecondEmelia),
            (109, Event(55)) | (111, Event(33)) => self.story.shop = Some(v),
            _ => return false,
        }
        true
    }
    pub(super) fn end_docks(&mut self, cue: Cue) -> bool {
        let ready = self.campaign.journey.story.docks_entry(93) == Some(cue);
        let d = &mut self.campaign.journey.story.ny;
        match cue {
            Cue::MeetGeorge => d.george = true,
            Cue::GeorgeReturn => (),
            Cue::Homeless => d.homeless = true,
            Cue::Homeless1 | Cue::Homeless2 | Cue::Homeless3 | Cue::Homeless4 => {
                d.greeting = (d.greeting + 1) % 4
            }
            Cue::SabbatAttack if !d.ambush => {
                d.ambush = true;
                self.reload = Some(self.snapshot());
            }
            Cue::SaveSamuel if ready => {
                let mut c = self.snapshot();
                c.recruit_samuel();
                self.reload = Some(c);
            }
            Cue::Hank => {
                d.hank = true;
                self.story.shop = Some(Event(55));
            }
            Cue::MeetEmelia | Cue::MeetEmeliaNoPink | Cue::SecondEmelia => {
                d.emelia = true;
                d.second |= cue == Cue::SecondEmelia;
                self.story.shop = Some(Event(33));
            }
            Cue::EmeliaGoodbye => d.goodbye = true,
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn samuel_requires_the_three_ambushers_and_does_not_supply_codes() {
        let mut s = Story::default();
        s.voyage.arrived = true;
        s.ny.george = true;
        assert_eq!(s.ny.reward(), 50);
        assert!(s.sealed(93, 103).is_some() && s.sealed(93, 112).is_some());
        s.ny.ambush = true;
        s.floors.entry(93).or_default().defeated = vec![126, 130];
        assert_eq!(s.docks_entry(93), None);
        s.ny.samuel = true;
        assert!(!s.docks_valid(93));
        s.ny.samuel = false;
        s.floors.get_mut(&93).unwrap().defeated.push(131);
        assert_eq!(s.docks_entry(93), Some(Cue::SaveSamuel));
        s.ny.samuel = true;
        assert!(s.docks_valid(93) && s.docks_entry(93).is_none());
        assert_eq!(s.ny.reward(), 125);
        assert!(s.sealed(93, 103).is_some());
        s.ny.greeting = 4;
        assert!(!s.docks_valid(93));
    }
}
