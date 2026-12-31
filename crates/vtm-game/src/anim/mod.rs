//! World animation: clips and their lengths, the two-layer animation player with its
//! update law in single precision, cross-fades, tag events, the pose evaluation and bone hierarchy, motion requests
//! and standard motions, saved-game state and the dump's `anim` field.
//!
//! The callers own the timing: a thing update calls [`Player::thing_update`] with the frame's dt
//! ([`num::dt_from_ms`]) after the thing's own work, and handles the [`AnimEvent`]s it raises. Scripts
//! (M5) and walking request motions through [`motion`].

pub mod clip;
pub mod dump;
pub mod gaze;
pub mod motion;
pub mod num;
pub mod player;
pub mod pose;
pub mod random;
pub mod save;
pub mod trace;

pub use clip::{Clip, ClipError, ClipLibrary, ClipSource};
pub use player::{AnimEvent, ClipOptions, EventHandler, Layer, LayerId, Player};
pub use random::{CRand, RandomSource};
