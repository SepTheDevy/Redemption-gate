//! The Berserker Hammer. It feeds on the wounds of its wearer.
use super::*;

pub(super) const CARD: Card = Card {
    cue: "On a Great Blow while wounded",
    result: "Your wounds add up to 2 dice instead of taking them",
    rule: "The dice your wounds would take from a Great Blow are added instead, up to 2.",
    price: "Nothing heals you in a fight while you carry it.",
};

pub(in crate::gate::relics) struct Berserker;
impl Part for Berserker {}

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
