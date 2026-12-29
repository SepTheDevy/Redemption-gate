//! The Gauntlets of Fortitude. Bare arms stop a bullet.
use super::*;

pub(super) const CARD: Card = Card {
    cue: "When you Block",
    result: "Your arms stop bullets, arrows and thrown blades",
    rule: "You may Block bullets, arrows and thrown blades with your arms.",
    price: "Attacks with a weapon roll 2 dice fewer.",
};

pub(in crate::gate::relics) struct Gauntlets;
impl Part for Gauntlets {}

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
