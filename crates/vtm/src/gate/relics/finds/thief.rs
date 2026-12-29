//! The Thief's Hand. It throws what it takes.
use super::*;

pub(super) const CARD: Card = Card {
    cue: "When you disarm a foe",
    result: "Throw its weapon at another foe when the round ends",
    rule: "Disarm a foe and you throw its weapon at the nearest other foe within 20 m when the \
            round ends.",
    price: "",
};

pub(in crate::gate::relics) struct Thief;
impl Part for Thief {}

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
