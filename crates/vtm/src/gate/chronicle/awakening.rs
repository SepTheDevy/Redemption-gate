//! VYC4 → Awakening → SOC3. Keep the medieval inventory in escrow.
//! 420/421 are a scripted awakening, not a way to heal by changing rooms.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(in crate::gate) struct Legacy {
    pub version: u8,
    pub companions: Vec<party::Partner>,
    pub pack: inventory::Bag,
    #[serde(with = "inventory::counts")]
    pub stash: [u16; Item::ALL.len()],
    #[serde(default, skip_serializing_if = "inventory::Stock::is_empty")]
    pub stored: inventory::Stock,
    pub first: bool,
}
impl Legacy {
    pub fn holds(&self, p: Person) -> bool {
        self.companions.iter().any(|m| m.person == p)
    }
    pub fn valid(&self, c: &Campaign) -> bool {
        self.version == 1
            && self.pack.valid()
            && self.stored.valid(|i| self.stash[i as usize], |_| false)
            && self.companions.len()
                == if c.journey.story.warehouse.exposed {
                    1
                } else {
                    2
                }
            && self.holds(Person::Wilhem) != c.journey.story.warehouse.exposed
            && self.holds(Person::Serena)
            && self
                .companions
                .iter()
                .all(|m| m.at.is_none() && m.valid(c) && !c.party.has(m.person))
    }
}
impl Campaign {
    pub(in crate::gate) fn to_london(&self) -> Option<Self> {
        if self.journey.room != P(74) || !self.journey.story.castle.fallen || !self.valid() {
            return None;
        }
        let mut next = self.clone().enter(P(75), 0);
        next.journey.story.legacy = Some(Box::new(Legacy {
            version: 1,
            companions: std::mem::take(&mut next.party.others),
            pack: std::mem::replace(&mut next.bag, inventory::Bag::empty()),
            stash: std::mem::replace(&mut next.stash, [0; Item::ALL.len()]),
            stored: std::mem::take(&mut next.stored),
            first: false,
        }));
        next.growth(Item::Knot).given = false;
        next.inherit_trophies();
        next.bring_heirlooms();
        let v = next.journey.vitae.as_mut()?;
        // SOC3_Main subtracts 50 from the original 100-point scale.
        v.pool = v.pool.saturating_sub(v.limits().0 / 2);
        v.clock = 0;
        v.spent = 0;
        next.valid().then_some(next)
    }
}
impl Gate {
    pub(in crate::gate) fn first_member(&mut self, h: &Handle, line: usize) {
        let key = self.hero().key;
        let pos = [-714., -632., 8.];
        match line {
            1 => {
                self.opening_sound("pistol_small_01", pos, 0.28);
                if let Some(id) = h.run(|r, _| r.guid(223)) {
                    Self::cast_motion(h, id, "pistol", false);
                }
            }
            2 => {
                h.run(|r, _| world::place(r, key, pos));
            }
            3 => {
                if let Some(id) = h.run(|r, _| r.guid(key)) {
                    Self::cast_motion(h, id, "punch", false);
                }
                if let Some(id) = h.run(|r, _| r.guid(223)) {
                    Self::cast_motion(h, id, "deathquick", false);
                }
            }
            _ => (),
        }
    }
}
