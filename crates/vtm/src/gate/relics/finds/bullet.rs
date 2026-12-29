//! The Sixth Bullet. The last round is the good one.
use super::*;

pub(super) const CARD: Card = Card {
    cue: "On the last round in your gun",
    result: "It ignores cover, wounds vampires and loads the gun",
    rule: "The last round in your gun ignores cover and wounds vampires like the living. If it \
            wounds, the gun is loaded again at once.",
    price: "",
};

pub(in crate::gate::relics) struct Bullet;
impl Part for Bullet {}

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
