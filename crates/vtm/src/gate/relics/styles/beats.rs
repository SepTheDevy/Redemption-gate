//! Ruby. The answer to a blow has a second beat.
use super::*;

pub(super) const STYLE: Style = Style {
    name: "Two Beats",
    cue: "Your riposte wounds",
    results: &[
        "One more strike at that foe",
        "If it wounds too, the foe loses its next turn",
    ],
    rules: &[
        "A Riposte that wounds earns a strike at that foe when the round ends. It counts as a second action.",
        "If that strike wounds too, the foe loses its next turn. A named foe loses only one turn in a fight.",
    ],
};

pub(in crate::gate::relics) struct Beats;
impl Part for Beats {}
