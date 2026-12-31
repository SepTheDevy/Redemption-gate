//! The return from Petrin is a scripted visit. Preserve the fragment until
//! Ecaterina takes it and keep both choices after the University changes scene.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::gate) enum Warning {
    #[default]
    Pending,
    AtOnce,
    Delayed,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Return {
    pub asked: bool,
    pub visited: bool,
    pub warning: Warning,
    pub too_late: bool,
    /// The accessory is sold. One bit for the smith, two for the apothecary.
    pub stock: u8,
    /// The same for Orvus. Older saves counted his sale as the apothecary's.
    pub orvus: bool,
}
impl Return {
    /// The warning came too late.
    pub fn delayed(&self) -> bool {
        self.warning == Warning::Delayed
    }
    pub fn sold(&self, shop: inventory::Stall) -> bool {
        match shop {
            inventory::Stall::Orvus => self.orvus,
            _ => self.stock & 1 << shop as u8 != 0,
        }
    }
    pub fn trade(&mut self, shop: inventory::Stall) {
        match shop {
            inventory::Stall::Orvus => self.orvus = !self.orvus,
            _ => self.stock ^= 1 << shop as u8,
        }
    }
}

impl Story {
    pub fn warned(&self) -> bool {
        self.city.warning != Warning::Pending
    }
    pub fn returning_nod(&self) -> bool {
        self.abbey.fragment == Fragment::Carried && self.city.visited
    }
    pub fn university_first(&self) -> bool {
        self.abbey.hill && !self.abbey.read
    }
    pub fn scene_for(&self, n: u8) -> Option<&'static str> {
        match n {
            94 if self.factory.answer != 0 => Some("UTWN_40_1.nsd"),
            94 if self.warehouse.exposed => Some("UTWN_38_1.nsd"),
            113 if self.factory.penthouse => Some("LOBY_38_1.nsd"),
            113 if self.warehouse.exposed => Some("LOBY_37_4.nsd"),
            112 if self.sewer.attached => Some("DEVN_36_1.nsd"),
            79 if self.temple.heart => Some("EAST_32_1.nsd"),
            85 if self.heart.found => Some("BROT_31_1.nsd"),
            89 if self.heart.found => Some("SET4_31_1.nsd"),
            78 if self.london.pink => Some("WEST_28_4.nsd"),
            79 if self.london.pink => Some("EAST_28_4.nsd"),
            6 if self.chantry.done => Some("UNIV_18_1.nsd"),
            12 if self.departure.ready => Some("OLDT_18_1.nsd"),
            23 if self.tunnels.arm => Some("PRIN_16_1.nsd"),
            20 if self.serena() => Some("ANZK_14_1.nsd"),
            6 if self.asked_for_vitae() => Some("UNIV_14_3.nsd"),
            6 if self.court.progress >= Commission::Missing => Some("UNIV_14_1.nsd"),
            21 if self.commissioned() => Some("NQTR_14_3.nsd"),
            18 if self.north.has_shem() => Some("HILL_13_1.nsd"),
            17 if self.north.blessing || self.serena() => Some("HAVN_11_1.nsd"),
            6 if self.university_first() => Some("UNIV_8_1.nsd"),
            6 if self.abbey.read => Some("UNIV_9_1.nsd"),
            12 if self.city.warning == Warning::Delayed => Some("OLDT_11_1.nsd"),
            _ => None,
        }
    }
    pub fn return_valid(&self, n: u8) -> bool {
        (!self.city.asked || self.abbey.hill)
            && (!self.city.visited || self.abbey.returned)
            && (n != 20
                || self.abbey.returned && !self.city.visited
                || self.court.progress == Commission::Window)
            && self.warned() == (self.abbey.fragment == Fragment::Delivered)
            && (!self.warned() || self.city.visited)
            && (!self.city.too_late || self.city.warning == Warning::Delayed)
            && self.city.stock <= 3
            && (!self.city.orvus || self.hex.met)
    }
    pub fn return_reward(&self) -> u32 {
        // The initial convent quest was already paid on the rescue.
        25 * u32::from(self.city.asked)
            + 50 * u32::from(self.abbey.returned)
            + 50 * u32::from(self.city.visited)
            + 400 * u32::from(self.warned())
            + 50 * u32::from(self.city.warning == Warning::AtOnce)
    }
}
impl Gate {
    pub(super) fn end_return(&mut self, cue: Cue, result: i32) -> bool {
        let s = &mut self.campaign.journey.story;
        match cue {
            Cue::Retreat if s.abbey.read && !s.abbey.returned => {
                s.abbey.returned = true;
                self.reload = Some(self.snapshot().enter(P(20), 0));
                return true;
            }
            Cue::VisitAnezka if s.abbey.returned && !s.city.visited => {
                s.city.visited = true;
                self.reload = Some(self.snapshot().enter(P(12), 12));
                return true;
            }
            Cue::Teacher => s.city.asked = true,
            Cue::GolemCharge if s.returning_nod() => {
                s.abbey.fragment = Fragment::Delivered;
                let sin = story::talk::sin(cue, &[], result);
                s.city.warning = if sin.is_some() {
                    Warning::Delayed
                } else {
                    Warning::AtOnce
                };
                if let Some(sin) = sin {
                    // DA20 pp. 115, 123. Choosing to let people suffer is
                    // treated as a level-seven omission on this Road.
                    self.weigh(Person::Christof, sin);
                }
                self.log("Ecaterina has the fragment of Nod.".into());
            }
            Cue::TooLate => s.city.too_late = true,
            _ => return false,
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        true
    }
}
