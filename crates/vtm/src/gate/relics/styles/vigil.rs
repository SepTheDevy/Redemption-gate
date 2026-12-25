//! Diamond. Patience is stored.
use super::*;

pub(super) const STYLE: Style = Style {
    name: "Vigil",
    cue: "Turn spent on guard",
    results: &[
        "+1 die on your next attack, up to 2",
        "With 2 stored, called shots cost no difficulty",
    ],
    rules: &[
        "A turn spent on guard stores a die for your next attack, up to two. A fall or a hold loses them.",
        "With two dice stored a called shot costs no extra difficulty.",
    ],
};

/// At most this many dice wait for the next attack.
pub(super) const STORE: u8 = 2;

pub(in crate::gate::relics) struct Vigil;
impl Part for Vigil {}
