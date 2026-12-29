//! The Blood Pearl. It robs a vampire of more than blood.
use super::*;

pub(super) const CARD: Card = Card {
    cue: "When you drink from a vampire",
    result: "It loses its next turn, once for each foe",
    rule: "Drink from a vampire and it loses its next turn, once for each foe.",
    price: "",
};

pub(in crate::gate::relics) struct Pearl;
impl Part for Pearl {}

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
