//! What the player likes about the new windows. It stands in interface.json
//! beside the settings of before, every value with a default. How the main
//! screen is arranged stands in [`Wishes`](super::super::screen::Wishes).
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Taste {
    /// Damage and healing as numbers over a figure.
    pub rising: bool,
    pub less_motion: bool,
    /// Friend and foe with a pattern as well as a colour.
    pub patterns: bool,
    /// The world waits while a window is open, also outside a fight.
    pub pause: bool,
    /// Loot goes to the storage.
    pub to_storage: bool,
    pub hints: bool,
    /// Hints that did their work, by name.
    pub learned: Vec<String>,
}
impl Default for Taste {
    fn default() -> Self {
        Self {
            rising: true,
            less_motion: false,
            patterns: false,
            pause: false,
            to_storage: false,
            hints: true,
            learned: vec![],
        }
    }
}
impl Taste {
    pub fn sanitize(&mut self) {
        // A name of a newer build stays, so that its hint does not come back.
        self.learned.sort();
        self.learned.dedup();
    }
}
