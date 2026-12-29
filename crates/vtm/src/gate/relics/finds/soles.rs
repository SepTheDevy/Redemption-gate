//! The Courier's Soles. They trade places with an ally.
use super::*;

pub(super) const CARD: Card = Card {
    cue: "When a Run ends beside an ally",
    result: "They stand where your turn began, and no hold keeps them",
    rule: "End a Run beside an ally and they stand where your turn began. Any hold on them \
            breaks. Once a round.",
    price: "",
};

pub(in crate::gate::relics) struct Soles;
impl Part for Soles {}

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
