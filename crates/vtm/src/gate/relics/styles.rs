//! Gem colours as ways of fighting. Three stones of a colour wake its style, five
//! make it whole, and one of each colour makes a Rosary. A stone counts wherever
//! it is worn, the stowed weapon included. The rules live in the files below.
//! What they share is here: the words, the count and the record of a fight.
use super::*;
use inventory::gems::{Colours, Family};

mod beats;
mod communion;
mod hedge;
mod rosary;
mod tide;
mod vigil;

pub(super) use beats::Beats;
pub(super) use communion::Communion;
pub(super) use hedge::Hedge;
pub(in crate::gate) use rosary::Manner;
pub(super) use rosary::Rosary;
// The trigger list will show it.
#[allow(unused_imports)]
pub(in crate::gate) use rosary::STYLE as ROSARY;
pub(super) use tide::Tide;
pub(super) use vigil::Vigil;

/// A style in words. The list in the workbench and the log read the same card.
#[derive(Clone, Copy, Debug)]
pub(in crate::gate) struct Style {
    pub name: &'static str,
    /// What wakes it, one short line.
    pub cue: &'static str,
    /// What it does with three stones and what five add, one short line each.
    /// The Rosary has only the first.
    // The rows in the workbench show them.
    #[allow(dead_code)]
    pub results: &'static [&'static str],
    /// The same as whole sentences.
    #[allow(dead_code)]
    pub rules: &'static [&'static str],
}

impl Family {
    pub(in crate::gate) fn style(self) -> Style {
        match self {
            Self::Emerald => hedge::STYLE,
            Self::Ruby => beats::STYLE,
            Self::Sapphire => tide::STYLE,
            Self::Diamond => vigil::STYLE,
            Self::Bloodstone => communion::STYLE,
        }
    }
}

impl Item {
    /// The name under which its rule appears. A gem speaks for the style of
    /// its colour.
    pub(in crate::gate) fn rule_name(self) -> &'static str {
        self.cut().map_or(self.name(), |c| c.family.style().name)
    }
    /// What wakes that rule, for the log.
    pub(in crate::gate) fn rule_cue(self) -> Option<&'static str> {
        let card = self.card().map(|c| c.cue);
        card.or_else(|| self.cut().map(|c| c.family.style().cue))
    }
    /// It can promise a strike for the end of the round, see `Gate::earn`.
    pub(in crate::gate) fn promises(self) -> bool {
        self.relic() || self.cut().is_some_and(|c| c.family == Family::Ruby)
    }
}

/// What the styles remember about one hero until the fight ends. Every round is
/// a number, zero means never.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    /// Hedge: the last round in which the guard met a blow for somebody.
    #[serde(skip_serializing_if = "super::never")]
    pub met: u32,
    /// Hedge: the last round in which the log told of a closed side.
    #[serde(skip_serializing_if = "super::never")]
    pub told: u32,
    /// Tide: the round in which this hero may walk on after the attack.
    #[serde(skip_serializing_if = "super::never")]
    pub walk: u32,
    /// Tide: the last round in which a Dodge was kept at the end of the turn.
    #[serde(skip_serializing_if = "super::never")]
    pub dodge: u32,
    /// Vigil: the dice stored for the next attack.
    #[serde(skip_serializing_if = "none")]
    pub dice: u8,
    /// Rosary: what the last action was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<Manner>,
}

fn none(dice: &u8) -> bool {
    *dice == 0
}

impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`. Foes have no styles.
    pub(super) fn valid(&self, round: u32, hero: bool) -> bool {
        let rounds = [self.met, self.told, self.walk, self.dodge];
        self.empty() || hero && rounds.iter().all(|&n| n <= round) && self.dice <= vigil::STORE
    }
}

impl Gate {
    /// The stones at work on this hero, counted by colour.
    pub(in crate::gate) fn colours(&self, i: usize) -> Colours {
        if self.able(i) {
            self.kit_bag(i).colours()
        } else {
            Colours::default()
        }
    }
    /// The stone that stands for the style of a colour while three are worn. It
    /// goes wherever a rule has to say which piece of gear it came from.
    // The rules below call it.
    #[allow(dead_code)]
    pub(super) fn stone(&self, i: usize, family: Family) -> Option<Item> {
        self.colours(i)
            .three(family)
            .then(|| self.kit_bag(i).stone(family))
            .flatten()
    }
    /// Five stones of the colour are worn, so both halves of the style work.
    #[allow(dead_code)]
    pub(super) fn whole(&self, i: usize, family: Family) -> bool {
        self.colours(i).five(family)
    }
}
