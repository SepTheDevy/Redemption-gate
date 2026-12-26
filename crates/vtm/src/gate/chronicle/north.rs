use super::*;

// ItemShem picks up once. NQTR_11_1 completes Mendel's request but only
// advances Garinol's. The Kabbalist explicitly returns the letters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(in crate::gate) enum Shem {
    #[default]
    Golem,
    Ground(Pos),
    Carried,
    Garinol,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct North {
    pub shem: Shem,
    pub met: bool,
    pub blessing: bool,
}
impl North {
    pub fn has_shem(&self) -> bool {
        matches!(self.shem, Shem::Carried | Shem::Garinol)
    }
    pub fn valid(&self, s: &Story, n: u8) -> bool {
        (s.warned() || n != 21 && self == &Self::default())
            && (s.floor(21).defeated.contains(&132) == (self.shem != Shem::Golem))
            && !matches!(self.shem,Shem::Ground(p) if !p.iter().all(|v| v.abs()<10000.))
            && (!self.blessing || self.has_shem())
    }
    pub fn reward(&self) -> u32 {
        25 * u32::from(self.met)
            + 250 * u32::from(self.shem != Shem::Golem)
            + 100 * u32::from(self.blessing)
            + 300 * u32::from(self.shem == Shem::Garinol)
    }
}
impl Story {
    pub fn course(&self, i: u8) -> Option<(&'static str, Visit)> {
        if !self.warned() {
            return None;
        }
        let n = &self.north;
        if self.departure.ready {
            return Some(self.departure_goal(i));
        }
        if self.tunnels.reported {
            return Some(self.chantry_goal(i));
        }
        if self.court.progress == Commission::Delivered {
            return Some(self.tunnel_goal(i));
        }
        if self.serena() {
            return Some(self.court_goal(i));
        }
        let to_hill = n.shem == Shem::Carried;
        let task = match n.shem {
            Shem::Golem => "Find the golem in the Northern Quarter.",
            Shem::Ground(_) => "Recover the shem in the Northern Quarter.",
            Shem::Carried if !n.blessing && i == 21 => {
                "Ask Mendel for his blessing or go straight to Garinol."
            }
            Shem::Carried => "Bring the shem to Garinol on Petrin Hill.",
            Shem::Garinol => "Meet Josef in the Northern Quarter.",
        };
        Some((
            task,
            match i {
                21 => match n.shem {
                    Shem::Golem if !n.met => Event(130),
                    Shem::Golem | Shem::Ground(_) => Event(132),
                    Shem::Carried if !n.blessing => Event(130),
                    Shem::Garinol => Event(133),
                    _ => Door(P(12)),
                },
                12 if to_hill => Door(P(15)),
                12 => Door(P(21)),
                15 if to_hill => Door(P(18)),
                18 if to_hill => Event(53),
                18 | 24 => Door(P(15)),
                16 => Door(P(24)),
                28 => Door(P(11)),
                31 => Door(P(30)),
                30 => Door(P(29)),
                29 => Door(P(18)),
                _ => Door(P(12)),
            },
        ))
    }
}
impl Gate {
    pub(super) fn northern_visit(&mut self, h: &Handle, i: usize, k: usize) {
        if k == 105 || k == 133 {
            self.meet_josef(h);
            return;
        }
        let n = &mut self.campaign.journey.story.north;
        let cue = match k {
            130 if n.shem == Shem::Carried && !n.blessing => Cue::MendelShem,
            130 if !n.met && !n.has_shem() => Cue::Mendel,
            130 if n.has_shem() => {
                self.message("Mendel leaves the choice to you.");
                return;
            }
            130 => Cue::MendelAgain,
            132 if matches!(n.shem, Shem::Ground(_)) => {
                n.shem = Shem::Carried;
                self.sites[i].used = true;
                Cue::Shem
            }
            132 => {
                if let Some(to) = self.units.iter().position(|u| u.key == k && u.alive()) {
                    self.act(h, Action::Target(to));
                }
                return;
            }
            53 if n.shem == Shem::Carried => Cue::GarinolShem,
            53 => Cue::GarinolReturn,
            _ => {
                self.message("Josef watches the tunnels.");
                return;
            }
        };
        self.start_talk(h, cue);
    }
    pub(super) fn end_north(&mut self, cue: Cue) -> bool {
        let n = &mut self.campaign.journey.story.north;
        match cue {
            Cue::Mendel => n.met = true,
            Cue::Shem | Cue::MendelAgain | Cue::GarinolReturn => (),
            Cue::MendelShem if n.shem == Shem::Carried && !n.blessing => {
                n.blessing = true;
                self.log("Mendel gave you the shem with his blessing.".into());
            }
            Cue::GarinolShem if n.shem == Shem::Carried => {
                n.shem = Shem::Garinol;
                let mut c = self.snapshot();
                c.recruit_serena();
                self.reload = Some(c);
                self.log("Serena joined you. Garinol has the shem.".into());
                return true;
            }
            _ => return false,
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        true
    }
}
