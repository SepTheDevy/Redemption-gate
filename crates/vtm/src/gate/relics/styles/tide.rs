//! Sapphire. Strike and be gone.
use super::*;

pub(super) const STYLE: Style = Style {
    name: "Tide",
    cue: "After your attack",
    results: &[
        "Walk on with the movement you have left",
        "End your turn 5 m clear and keep a Dodge",
    ],
    rules: &[
        "After a single attack you can still walk the movement you have left.",
        "End that turn with no foe within 5 m and you keep a Dodge for the next close blow. It counts as a second action.",
    ],
};

pub(in crate::gate::relics) struct Tide;
impl Part for Tide {}
