//! The London streets use different scene overlays after Pink joins.
//! Reward flags follow the conversation that paid them, independent of room visits.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub(in crate::gate) enum Curio {
    #[default]
    New,
    Alone,
    AloneReturn,
    Together,
    Outside,
    TogetherReturn,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct London {
    pub intro: bool,
    pub mugger: bool,
    pub pink: bool,
    pub modern: bool,
    pub update: bool,
    pub answer: bool,
    pub feeding: bool,
    pub van: bool,
    pub front: bool,
    pub otto: bool,
    pub curio: Curio,
}
impl London {
    pub fn reward(&self) -> u32 {
        // The 50 in EAST_28_4_Main is on event 2 line 0, not on approach to the van.
        50 * (u32::from(self.mugger) + u32::from(self.modern) + u32::from(self.answer))
            + 100 * u32::from(self.pink)
            + match self.curio {
                Curio::New => 0,
                Curio::Alone | Curio::AloneReturn => 100,
                _ => 50,
            }
    }
    fn sumner(&self) -> Option<Cue> {
        match (self.curio, self.pink) {
            (Curio::New, false) => Some(Cue::MeetSumnerAlone),
            (Curio::New, true) => Some(Cue::MeetSumner),
            (Curio::Alone, true) => Some(Cue::SecondSumnerAlone),
            (Curio::Outside, true) => Some(Cue::SecondSumner),
            _ => None,
        }
    }
    fn valid(&self) -> bool {
        (self.intro || self == &Self::default())
            && (self.pink
                || !(self.modern || self.update || self.otto)
                    && matches!(self.curio, Curio::New | Curio::Alone))
            && (self.update
                || !(self.feeding || self.van || self.front || self.otto || self.answer))
            && (!self.update || self.modern)
    }
}
impl Story {
    pub fn london_valid(&self, n: u8) -> bool {
        let l = &self.london;
        l.valid()
            && (self.escaped() || l == &London::default())
            && (n <= 78 || l.intro)
            && (n != 92 || self.heart.free)
    }
    pub fn london_entry(&self, n: u8) -> Option<Cue> {
        let l = &self.london;
        match n {
            78 if !l.intro => Some(Cue::LondonIntro),
            78 if l.pink && !l.modern => Some(Cue::PinkModern),
            78 if l.curio == Curio::Together => Some(Cue::AfterCurio),
            79 if l.pink && !l.update => Some(Cue::PinkUpdate),
            _ => None,
        }
    }
    pub fn london_goal(&self, n: u8) -> (&'static str, Visit) {
        let l = &self.london;
        if n >= 92 {
            return self.voyage_goal(n);
        }
        if self.temple.heart {
            return self.heart_goal(n);
        }
        if self.temple.lily || (85..=89).contains(&n) {
            return self.temple_goal(n);
        }
        if !l.pink {
            if n == 91 {
                return ("Speak to Pink.", Event(48));
            }
            return ("Find Pink at Club Tenebrae.", self.toward(n, 91));
        }
        if n == 90 && l.sumner().is_some() {
            return ("Ask Sumner about the shipment.", Event(53));
        }
        if !l.otto && !l.front {
            return (
                "Ask Otto in East London.",
                if n == 79 {
                    Event(65)
                } else {
                    self.toward(n, 79)
                },
            );
        }
        ("Find the Setites at the theatre.", self.toward(n, 85))
    }
}
impl Gate {
    pub(in crate::gate) fn london_scene(&self, r: &mut Running) {
        let j = &self.campaign.journey;
        match j.room {
            P(78) if !j.story.london.pink && j.story.london.mugger => r.gone[53] = true,
            P(91) => r.gone[48] = j.story.london.pink,
            _ => (),
        }
    }
    pub(in crate::gate) fn london_region(&mut self, h: &Handle) -> bool {
        let j = &self.campaign.journey;
        if !matches!(j.room, P(78 | 79))
            || self.phase != Phase::Explore
            || self.cinematic()
            || self.reload.is_some()
        {
            return false;
        }
        let p = self.hero().at;
        let l = &j.story.london;
        let cue = match j.room {
            P(78) if !l.pink && !l.mugger && distance(p, [-1520., -1504., 16.]) < 186. => {
                Cue::Mugger
            }
            P(79) if l.update && !l.feeding && distance(p, [-1760., -640., 440.]) < 238. => {
                Cue::EastFeed
            }
            P(79) if l.update && !l.van && distance(p, [928., -64., 56.]) < 206. => Cue::FirstOtto,
            P(79) if l.update && !l.front && distance(p, [-4800., -560., 568.]) < 198. => {
                Cue::OutsideTheatre
            }
            _ => return false,
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    pub(super) fn london_visit(&mut self, h: &Handle, n: u8, v: Visit) -> bool {
        let story = &self.campaign.journey.story;
        let l = &story.london;
        match (n, v) {
            (79, Door(P(85))) if l.update && !l.front => self.start_talk(h, Cue::OutsideTheatre),
            (_, Door(P(to))) => {
                if let Some(msg) = story.sealed(n, to) {
                    self.message(msg)
                } else {
                    return false;
                }
            }
            (78, Event(53)) if !l.pink && !l.mugger => self.start_talk(h, Cue::Mugger),
            (91, Event(48)) if !l.pink => self.start_talk(h, Cue::MeetPink),
            (91, Event(45)) => self.start_talk(h, Cue::ClubBar),
            (79, Event(65)) if l.update && !l.van => self.start_talk(h, Cue::FirstOtto),
            (79, Event(65)) if l.update && !l.otto => self.start_talk(h, Cue::BrothelLead),
            (79, Event(65)) => self.story.shop = Some(v),
            (90, Event(53)) => {
                if let Some(cue) = l.sumner() {
                    self.start_talk(h, cue)
                } else {
                    self.story.shop = Some(v)
                }
            }
            (84, Coffin) => {
                self.campaign.journey.story.coffin = true;
                self.panel = Panel::Training;
                self.note = "Your haven at the bridge. Train or store equipment here.".into();
                self.save(false);
            }
            _ => return false,
        }
        true
    }
    pub(super) fn end_london(&mut self, _h: &Handle, cue: Cue, branch: &[u8]) -> bool {
        let l = &mut self.campaign.journey.story.london;
        match cue {
            Cue::LondonIntro => l.intro = true,
            Cue::Mugger if !l.mugger => {
                l.mugger = true;
                self.reload = Some(self.snapshot());
                return true;
            }
            Cue::MeetPink if !l.pink => {
                let mut c = self.snapshot();
                c.recruit_pink();
                self.reload = Some(c);
                return true;
            }
            Cue::PinkModern => l.modern = true,
            Cue::PinkUpdate if !l.update => {
                l.update = true;
                l.answer = branch == b"ev_2";
            }
            Cue::EastFeed => l.feeding = true,
            Cue::FirstOtto => l.van = true,
            Cue::OutsideTheatre => l.front = true,
            Cue::BrothelLead => {
                l.otto = true;
                self.story.shop = Some(Event(65));
            }
            Cue::ClubBar => self.story.shop = Some(Event(45)),
            Cue::MeetSumnerAlone | Cue::SecondSumnerAlone | Cue::MeetSumner | Cue::SecondSumner
                if l.sumner() == Some(cue) =>
            {
                l.curio = match cue {
                    Cue::MeetSumner => Curio::Together,
                    Cue::SecondSumner => Curio::TogetherReturn,
                    Cue::MeetSumnerAlone => Curio::Alone,
                    _ => Curio::AloneReturn,
                };
                self.story.shop = Some(Event(53));
            }
            Cue::AfterCurio if l.curio == Curio::Together => l.curio = Curio::Outside,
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
    fn sumner_keeps_each_first_meeting_and_one_return() {
        let mut l = London {
            intro: true,
            ..Default::default()
        };
        assert_eq!(l.sumner(), Some(Cue::MeetSumnerAlone));
        l.curio = Curio::Alone;
        assert!(l.sumner().is_none());
        assert_eq!(l.reward(), 100);
        l.pink = true;
        assert_eq!(l.sumner(), Some(Cue::SecondSumnerAlone));
        l.curio = Curio::AloneReturn;
        assert!(l.sumner().is_none());
        assert_eq!(l.reward(), 200);
        l.curio = Curio::New;
        assert_eq!(l.sumner(), Some(Cue::MeetSumner));
        l.curio = Curio::Together;
        assert!(l.sumner().is_none());
        l.curio = Curio::Outside;
        assert_eq!(l.sumner(), Some(Cue::SecondSumner));
        l.curio = Curio::TogetherReturn;
        assert_eq!(l.reward(), 150);
        assert!(l.valid());
        l.answer = true;
        assert!(!l.valid());
    }
    #[test]
    fn pink_joins_only_once() {
        let mut c = Campaign::default();
        c.recruit_pink();
        c.recruit_pink();
        assert_eq!(c.party.size(), 2);
        let p = &c.party.others[0];
        assert!(p.valid(&c));
        assert_eq!(p.vitality.unwrap().limits(), (15, 3));
        assert_eq!(p.bag.count(Item::Flask), 4);
        assert_eq!(p.bag.load(Gun::Shotgun).total(), 6);
    }
}
