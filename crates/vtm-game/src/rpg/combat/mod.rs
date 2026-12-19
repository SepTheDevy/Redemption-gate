//! Combat: attacks, projectiles, damage, explosions, death and
//! stakes.
//!
//! * [`types`]: damage types, hit kinds, actor kinds, the draw scale and the foley events combat plays;
//! * [`rolls`]: the rolls of §7 (damage dice, hit margin, projectile quality, soak, spread) and their probabilities;
//! * [`rules`]: the pure rules (who takes damage, soak terms, modifiers, wound levels, frenzy gain, stagger, reach,
//!   strike frames, reload, blast fall-off);
//! * [`data`]: the weapon, projectile, explosion and actor data of templates;
//! * [`explosion`]: the explosion script runner;
//! * [`world`]: [`CombatWorld`], what combat needs from the engine (defined here; implemented by the engine
//!   integration, m6-int-scn, and by fakes in the tests);
//! * [`system`]: [`Combat`], the system itself;
//! * [`service`]: [`CombatService`], the `ActorCombat` service of the `CodexActor` natives (`natives actor` §4.5,
//!   §9) on top of [`Combat`].

pub mod data;
pub mod explosion;
pub mod rolls;
pub mod rules;
pub mod service;
pub mod system;
pub mod types;
pub mod world;

pub use service::CombatService;
pub use system::{Aim, Combat, Hit, Touch};
pub use world::CombatWorld;
