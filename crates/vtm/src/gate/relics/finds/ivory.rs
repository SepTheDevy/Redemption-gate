//! The Ivory Bow. It finds the soft spot of somebody who cannot get away.
use super::*;

pub(super) const CARD: Card = Card {
    cue: "On a called shot",
    result: "Held, prone or off balance costs 1 extra difficulty at most",
    rule: "A called shot at a held, prone or off-balance foe costs 1 extra difficulty at most.",
    price: "",
};

pub(in crate::gate::relics) struct Ivory;
impl Part for Ivory {}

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
