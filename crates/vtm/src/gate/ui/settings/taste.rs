//! What the player likes about the new windows. It stands in interface.json
//! beside the settings of before, every value with a default. How the main
//! screen is arranged stands in [`Wishes`](super::super::screen::Wishes).
use crate::gate::party::Formation;
use serde::{Deserialize, Serialize};

/// The camera of the story scenes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filming {
    /// Moving shots and soft backgrounds.
    Cinema,
    /// The fixed views of the year 2000.
    Original,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Taste {
    /// Damage and healing as numbers over a figure.
    pub rising: bool,
    pub less_motion: bool,
    /// How conversations and story scenes are filmed, see [`Filming`].
    pub scenes: u8,
    /// Friend and foe with a pattern as well as a colour.
    pub patterns: bool,
    /// The world waits while a window is open, also outside a fight.
    pub pause: bool,
    /// Loot goes to the storage.
    pub to_storage: bool,
    /// Keep the camera controls of earlier profiles until the player opts in.
    pub walking: bool,
    pub formation: Formation,
    pub tilt: u8,
    pub hints: bool,
    /// Hints that did their work, by name.
    pub learned: Vec<String>,
}
impl Default for Taste {
    fn default() -> Self {
        Self {
            rising: true,
            less_motion: false,
            scenes: 0,
            patterns: false,
            pause: false,
            to_storage: false,
            walking: false,
            formation: Formation::default(),
            tilt: 0,
            hints: true,
            learned: vec![],
        }
    }
}
impl Taste {
    pub fn filming(&self) -> Filming {
        match self.scenes {
            1 => Filming::Original,
            _ => Filming::Cinema,
        }
    }
    pub fn sanitize(&mut self) {
        // A name of a newer build stays, so that its hint does not come back.
        self.learned.sort();
        self.learned.dedup();
        if self.tilt > 4 {
            self.tilt = 0;
        }
        if self.scenes > 1 {
            self.scenes = 0;
        }
    }
}
