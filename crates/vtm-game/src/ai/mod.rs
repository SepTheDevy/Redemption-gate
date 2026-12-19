//! Actor AI: brains, AI configurations, perception, events, enemy,
//! pedestrian, pet, party and effect-mode behaviour.
//!
//! * [`config`]: the effective parameters of a `.nai` class and the start mode;
//! * [`consts`]: modes, stances, master-flag and mind-flag bits, effect types and the fixed values of the rules;
//! * [`world`]: [`AiWorld`], what the AI needs from the engine (implemented by the engine integration, m6-int-scn, and
//!   by fakes in the tests);
//! * [`brain`]: the state of one brain;
//! * [`perception`]: sight, hiding, friend or foe, threat and power, the thresholds;
//! * [`system`]: [`Ai`], the brains, think steps, targets, wake-up, events, notifications and party alerts (§3, §6,
//!   §11.5); the mode steps are in `enemy`, `ped`, `party`, `modes` and `cast`;
//! * [`service`]: [`AiService`], the `ActorAi` service of the `CodexActor` natives;
//! * [`sight`]: [`sight::SightLevel`], the level part of the sight, floor and sphere queries for the engine's
//!   world.

pub mod brain;
mod cast;
pub mod config;
pub mod consts;
mod enemy;
mod modes;
pub mod party;
pub mod ped;
pub mod perception;
pub mod service;
pub mod sight;
pub mod system;
pub mod world;

pub use config::AiConfig;
pub use consts::{Mode, Stance};
pub use service::AiService;
pub use system::{Ai, Event};
pub use world::AiWorld;
