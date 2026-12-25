//! Bargains: gear that gives a lot and takes something for it. A copy found
//! since edition 1 can carry one in place of its written lines, see
//! `Piece::bargain`. What it costs counts for the rest of the fight, also when
//! the piece comes off.
use super::*;
use crate::gate::inventory::{Bag, Item, Piece, Slot, forge::mix};
use inventory::{District, forge::Quality};

/// The rules of these five.
pub(super) struct Bargains;
impl Part for Bargains {}

/// What a piece asks for what it gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::gate) enum Bargain {
    Moneylender,
    Candle,
    Muzzle,
    Judas,
    Sworn,
}
/// Of a thousand rare or better pieces of the right kind, so many carry one.
const SHARE: u64 = 330;

impl Bargain {
    pub(in crate::gate) const ALL: [Self; 5] = [
        Self::Moneylender,
        Self::Candle,
        Self::Muzzle,
        Self::Judas,
        Self::Sworn,
    ];
    #[allow(dead_code)] // The trigger list of the Armoury will show both.
    pub(in crate::gate) fn name(self) -> &'static str {
        match self {
            Self::Moneylender => "The Moneylender",
            Self::Candle => "Both Ends of the Candle",
            Self::Muzzle => "The Red Muzzle",
            Self::Judas => "Judas Hand",
            Self::Sworn => "Sworn Enemy",
        }
    }
    #[allow(dead_code)]
    pub(in crate::gate) fn card(self) -> Card {
        match self {
            Self::Moneylender => Card {
                cue: "Potence or Celerity",
                result: "Costs no blood now. You pay after the fight",
                rule: "Potence and Celerity cost no blood in a fight, up to four times.",
                price: "When the fight ends you owe 2 blood for each time. Where the blood \
                    runs out you pay with a wound. It never kills you.",
            },
            Self::Candle => Card {
                cue: "Round 1",
                result: "A second turn. None in round 2",
                rule: "In round 1 you act a second time at the end of the round, with full dice.",
                price: "In round 2 you have no turn and cannot defend.",
            },
            Self::Muzzle => Card {
                cue: "Your first wound in a fight",
                result: "2 more attack dice for 2 rounds, and no defence",
                rule: "Your first wound in a fight sets you off. For 2 rounds you roll 2 more \
                    attack dice, and wounds cost you no dice.",
                price: "For those 2 rounds you cannot defend.",
            },
            Self::Judas => Card {
                cue: "Strike from behind",
                result: "2 more attack dice. No Block or Parry",
                rule: "You roll 2 more dice against a foe you strike from behind.",
                price: "You cannot Block or Parry. You can still Dodge.",
            },
            Self::Sworn => Card {
                cue: "The first foe you strike",
                result: "2 more dice against it, 2 fewer against others",
                rule: "The first foe you strike is sworn. You roll 2 more dice against it until \
                    it falls. Then the next one you strike is sworn.",
                price: "Until then you roll 2 fewer dice against everyone else.",
            },
        }
    }
    /// Where it can be written: on this kind of gear, found in this region.
    fn fits(self, item: Item, region: District) -> bool {
        use District::*;
        let on = |slots: &[Slot]| item.slot().is_some_and(|s| slots.contains(&s));
        match self {
            Self::Moneylender => {
                on(&[Slot::Body, Slot::Neck, Slot::Ring]) && matches!(region, Vienna | London)
            }
            Self::Candle => {
                on(&[Slot::Head, Slot::Body, Slot::Neck]) && matches!(region, London | NewYork)
            }
            Self::Muzzle => on(&[Slot::Head, Slot::Neck]) && matches!(region, Vienna | Castle),
            Self::Judas => {
                on(&[Slot::Hands, Slot::Feet]) && matches!(region, Prague | London | NewYork)
            }
            Self::Sworn => {
                on(&[Slot::Main, Slot::Body, Slot::Neck, Slot::Ring])
                    && matches!(region, Prague | Castle)
            }
        }
    }
}

impl Piece {
    /// The bargain on this copy. It follows from the mark, like everything else
    /// that is written on gear. A piece with a rule of its own never has one,
    /// nor a cursed one, nor the gear of the story.
    pub(in crate::gate) fn bargain(self) -> Option<Bargain> {
        let plain = !self.item.relic()
            && !self.item.woken()
            && !matches!(self.item, Item::Blessed | Item::Ainkurn | Item::Bracelet);
        let fine = !matches!(self.quality, Quality::Common | Quality::Fine);
        if self.edition == 0 || !plain || !fine || self.curse.is_some() {
            return None;
        }
        let seed = mix(self.mark ^ 0x2b_a26a_1ca5);
        if seed % 1000 >= SHARE {
            return None;
        }
        let fits = |b: &Bargain| b.fits(self.item, self.district);
        let open = Bargain::ALL.into_iter().filter(fits);
        let n = open.clone().count() as u64;
        open.clone().nth((mix(seed ^ 0xde_a1) % n.max(1)) as usize)
    }
}
impl Bag {
    /// The bargains on this body. A blade has to be drawn for its own.
    pub(in crate::gate) fn bargains(&self) -> impl Iterator<Item = Bargain> + '_ {
        let worn = self.pieces.0.iter().filter(|p| p.active(self, false));
        worn.filter_map(|p| p.bargain())
    }
}

/// What these remember, see `State`. All numbers are rounds, zero means never.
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
