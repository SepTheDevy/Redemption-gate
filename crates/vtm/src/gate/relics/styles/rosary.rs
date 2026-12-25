//! One stone of each colour. No two prayers alike.
use super::*;

// The row in the workbench shows it.
#[allow(dead_code)]
pub(in crate::gate) const STYLE: Style = Style {
    name: "Rosary",
    cue: "Another kind than last time",
    results: &["2 more dice on that attack"],
    rules: &[
        "One stone of each colour and no three alike: an attack of another kind than your last action rolls 2 more dice. Blows, shots, grips, tricks and guarding are the kinds.",
    ],
};

/// The kinds of action the Rosary tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::gate) enum Manner {
    /// A strike of any weight, whatever part of the body it aims at.
    Blow,
    /// Everything fired or thrown.
    Shot,
    /// Holds, bites and what follows from them.
    Grip,
    /// Kicks, sweeps, feints and whatever else unbalances.
    Trick,
    /// A turn spent on guard.
    Guard,
}

pub(in crate::gate::relics) struct Rosary;
impl Part for Rosary {}
