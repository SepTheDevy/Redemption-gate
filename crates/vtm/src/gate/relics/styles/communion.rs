//! Bloodstone. The hungrier, the bolder.
use super::*;

pub(super) const STYLE: Style = Style {
    name: "Communion",
    cue: "Half health or worse",
    results: &[
        "Bite without holding your target first",
        "Wounds take no dice from your attacks",
    ],
    rules: &[
        "At half health or worse a vampire can bite without holding the target first.",
        "At half health or worse wounds take no dice from your attacks.",
    ],
};

pub(in crate::gate::relics) struct Communion;
impl Part for Communion {}
