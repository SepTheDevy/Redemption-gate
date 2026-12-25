//! Emerald. Whoever stands beside a friend leaves no open side.
use super::*;

pub(super) const STYLE: Style = Style {
    name: "Hedge",
    cue: "Ally within 3 m",
    results: &[
        "No dice for your open sides",
        "Your guard takes a blow for them",
    ],
    rules: &[
        "While an ally is within 3 m, nobody gains dice for your open side or theirs.",
        "While you hold a guard, one close blow a round aimed at an ally within 3 m meets it instead.",
    ],
};

pub(in crate::gate::relics) struct Hedge;
impl Part for Hedge {}
