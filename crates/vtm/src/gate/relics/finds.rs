//! Nine relics that lie on the way from Prague to New York and belong to nobody.
//! They work like the first eight, for anybody and from the first day. Each has
//! its words, its rule and its record in a file of its own below.
use super::*;

mod berserker;
mod bullet;
mod charisma;
mod gauntlets;
mod ivory;
mod nail;
mod pearl;
mod soles;
mod thief;
#[cfg(test)]
mod tests;

pub(super) use berserker::Berserker;
pub(super) use bullet::Bullet;
pub(super) use charisma::Charisma;
pub(super) use gauntlets::Gauntlets;
pub(super) use ivory::Ivory;
pub(super) use nail::Nail;
pub(super) use pearl::Pearl;
pub(super) use soles::Soles;
pub(super) use thief::Thief;

/// The card of one of the nine.
pub(super) fn card(item: Item) -> Option<Card> {
    Some(match item {
        Item::Nail => nail::CARD,
        Item::IvoryBow => ivory::CARD,
        Item::ThiefHand => thief::CARD,
        Item::BerserkerHammer => berserker::CARD,
        Item::SixthBullet => bullet::CARD,
        Item::Soles => soles::CARD,
        Item::BloodPearl => pearl::CARD,
        Item::Charisma => charisma::CARD,
        Item::Gauntlets => gauntlets::CARD,
        _ => return None,
    })
}

/// What the nine finds remember about one fighter until the fight ends. Each has its
/// own small record in its own file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    #[serde(skip_serializing_if = "nail::Memory::empty")]
    pub nail: nail::Memory,
    #[serde(skip_serializing_if = "ivory::Memory::empty")]
    pub ivory: ivory::Memory,
    #[serde(skip_serializing_if = "thief::Memory::empty")]
    pub thief: thief::Memory,
    #[serde(skip_serializing_if = "berserker::Memory::empty")]
    pub berserker: berserker::Memory,
    #[serde(skip_serializing_if = "bullet::Memory::empty")]
    pub bullet: bullet::Memory,
    #[serde(skip_serializing_if = "soles::Memory::empty")]
    pub soles: soles::Memory,
    #[serde(skip_serializing_if = "pearl::Memory::empty")]
    pub pearl: pearl::Memory,
    #[serde(skip_serializing_if = "charisma::Memory::empty")]
    pub charisma: charisma::Memory,
    #[serde(skip_serializing_if = "gauntlets::Memory::empty")]
    pub gauntlets: gauntlets::Memory,
}

impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, round: u32, hero: bool) -> bool {
        self.nail.valid(round, hero)
            && self.ivory.valid(round, hero)
            && self.thief.valid(round, hero)
            && self.berserker.valid(round, hero)
            && self.bullet.valid(round, hero)
            && self.soles.valid(round, hero)
            && self.pearl.valid(round, hero)
            && self.charisma.valid(round, hero)
            && self.gauntlets.valid(round, hero)
    }
}
