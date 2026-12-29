//! The Ring of Charisma. It gives the turn to a friend.
use super::*;

pub(super) const CARD: Card = Card {
    cue: "When you end a turn unused",
    result: "The last ally who acted takes another turn, once a fight",
    rule: "End your turn without doing anything and the last ally who acted takes another turn. \
            Once a fight.",
    price: "You cannot defend until your next turn.",
};

pub(in crate::gate::relics) struct Charisma;
impl Part for Charisma {}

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
