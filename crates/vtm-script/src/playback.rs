//! Playback of the original scene scripts without a Java runtime.
//!
//! The scenes of the game are small Java classes: on each line of a conversation they set a gesture, hand over a
//! prop, walk somebody across the room or start a sound. [`machine`] reads those classes from the player's own
//! `Codex.nob` and carries out their methods; everything a script asks of the game goes through one [`World`], which
//! decides what to do with it. Nothing of the scripts is stored here.

pub mod class;
pub mod machine;

pub use machine::{Call, Fault, Instance, Machine, Value, World, arguments};
