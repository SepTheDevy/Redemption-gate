use super::*;

// HILL_13_1 adds Serena, HAVN_11_1 sets up advancement and ANZK_14_1
// destroys the reminder. PRIN_14_1 changes the quarter *before* Josef asks.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize)]
pub(in crate::gate) enum Commission {
    #[default]
    Haven,
    Ready,
    Window,
    Missing,
    Letter,
    Reply,
    Audience,
    Quest,
    Asked,
    Carrying,
    Delivered,
}
use Commission::*;

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Court {
    pub progress: Commission,
    pub met_josef: bool,
    pub accord: bool,
}
impl Court {
    pub fn reward(&self) -> u32 {
        // The advancement reminder is destroyed, never completed.
        50 * u32::from(self.met_josef)
            + 50 * u32::from(self.progress >= Ready)
            + 50 * u32::from(self.progress >= Audience)
            + 50 * u32::from(self.accord)
            + 100 * u32::from(self.progress >= Delivered)
    }
}
impl Story {
    pub fn serena(&self) -> bool {
        self.north.shem == Shem::Garinol
    }
    pub fn awaiting_serena(&self) -> bool {
        self.serena() && self.court.progress == Haven
    }
    pub fn summoned(&self) -> bool {
        self.court.progress >= Audience
    }
    pub fn commissioned(&self) -> bool {
        self.court.progress >= Quest
    }
    pub fn asked_for_vitae(&self) -> bool {
        self.court.progress >= Asked
    }
    pub fn ready_to_advance(&self) -> bool {
        self.court.progress == Ready
    }
    pub fn court_valid(&self, i: u8) -> bool {
        let p = self.court.progress;
        (!self.court.met_josef || self.north.shem != Shem::Golem)
            && (!self.court.accord || self.commissioned())
            && (p == Haven || self.serena())
            && (!matches!(i, 22 | 23) || self.summoned())
            && match p {
                Window => i == 20,
                Missing | Letter | Reply => i == 6,
                Audience => i == 23,
                _ => true,
            }
    }
    pub fn court_entry(&self, i: u8) -> Option<Cue> {
        match (i, self.court.progress) {
            (17, Haven) if self.serena() => Some(Cue::SerenaHaven),
            (20, Window) => Some(Cue::MissingWindow),
            (6, Missing) => Some(Cue::Missing),
            (6, Letter) => Some(Cue::AnezkaLetter),
            (6, Reply) => Some(Cue::Missing2),
            (23, Audience) => Some(Cue::Brandl),
            _ => None,
        }
    }
    pub fn court_goal(&self, i: u8) -> (&'static str, Visit) {
        let (goal, dest) = match self.court.progress {
            Haven => ("Return to the Brujah haven with Serena.", 17),
            Ready => ("Continue at the sarcophagus in the haven.", 17),
            Window | Missing | Letter | Reply => ("Learn what happened to Anezka.", 6),
            Audience => ("Speak with Prince Brandl.", 23),
            Quest => ("Ask Josef about the tunnels.", 21),
            Asked => ("Request elder vitae at the University.", 6),
            Carrying => ("Deliver Ecaterina’s sealed vitae to Josef.", 21),
            Delivered => ("Enter Josef’s tunnels.", 36),
        };
        (
            goal,
            match i {
                12 => Door(P(if dest == 36 { 21 } else { dest })),
                6 if dest == 6 => Mentor,
                17 if dest == 17 => Coffin,
                21 if dest == 21 => Event(105),
                21 if dest == 36 => Door(P(36)),
                23 => Door(P(22)),
                22 | 18 | 24 => Door(P(15)),
                16 => Door(P(24)),
                28 => Door(P(11)),
                31 => Door(P(30)),
                30 => Door(P(29)),
                29 => Door(P(18)),
                _ => Door(P(12)),
            },
        )
    }
}
impl Gate {
    pub(in crate::gate) fn advance_story(&mut self) {
        self.campaign.journey.story.court.progress = Window;
        self.reload = Some(self.snapshot().enter(P(20), 0));
    }
    pub(super) fn meet_josef(&mut self, h: &Handle) {
        let s = &self.campaign.journey.story;
        let cue = match s.court.progress {
            // Whoever has met him before only hears what he wants.
            Quest if s.court.met_josef => Cue::Request,
            Quest => Cue::RequestReturn,
            Asked => Cue::WrongVitae,
            Carrying => Cue::Exchange,
            Delivered => {
                if !self.josef_gives(h) {
                    self.message("The way into the tunnels is open.");
                }
                return;
            }
            _ if s.north.shem == Shem::Golem => {
                self.message("Josef is hiding from the golem.");
                return;
            }
            _ if s.court.met_josef => Cue::JosefAgain,
            _ => Cue::JosefFirst,
        };
        self.start_talk(h, cue);
    }
    pub(super) fn end_court(&mut self, cue: Cue, result: i32) -> bool {
        let c = &mut self.campaign.journey.story.court;
        match (cue, c.progress) {
            (Cue::JosefFirst, _) => self.story.queued = Some(Cue::JosefSecond),
            (Cue::JosefSecond, _) => c.met_josef = true,
            (Cue::JosefAgain | Cue::WrongVitae | Cue::BrandlAgain, _) => (),
            (Cue::SerenaHaven, Haven) => c.progress = Ready,
            (Cue::MissingWindow, Window) => {
                c.progress = Missing;
                self.reload = Some(self.snapshot().enter(P(6), 0));
                return true;
            }
            (Cue::Missing, Missing) => {
                c.progress = Letter;
                self.story.queued = Some(Cue::AnezkaLetter);
            }
            (Cue::AnezkaLetter, Letter) => {
                c.progress = Reply;
                self.story.queued = Some(Cue::Missing2);
            }
            (Cue::Missing2, Reply) => {
                c.progress = Audience;
                self.reload = Some(self.snapshot().enter(P(23), 1));
                return true;
            }
            (Cue::Brandl, Audience) => {
                c.progress = Quest;
                c.accord = result == 1;
            }
            (Cue::Request | Cue::RequestReturn, Quest) => c.progress = Asked,
            (Cue::Elder, Asked) => {
                c.progress = Carrying;
                self.log("You carry Ecaterina’s sealed vitae.".into());
            }
            (Cue::Exchange, Carrying) => {
                c.progress = Delivered;
                self.log("Josef opened the tunnels".into());
            }
            _ => return false,
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        true
    }
}
