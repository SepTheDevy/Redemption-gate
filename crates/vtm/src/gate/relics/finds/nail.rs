//! The Dolorous Nail. It fixes a wounded foe to the ground.
use super::*;

pub(super) const CARD: Card = Card {
    cue: "When you wound a foe in the leg",
    result: "It cannot walk until you do",
    rule: "Wound a foe in the leg and it cannot walk until you do.",
    price: "",
};

pub(in crate::gate::relics) struct Nail;
impl Part for Nail {}

/// What it remembers about one fighter until the fight ends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {}

impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, _round: u32, _hero: bool) -> bool {
        true
    }
}
