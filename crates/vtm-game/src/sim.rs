//! Simulation: the per-frame update of entities and systems.
//!
//! * [`walk`]: thing movement per frame (walk orders, step law, blocked-step responses, trackers, physics, the
//!   movement part of the frame loop; `movement`).
//! * [`collide`]: overlap tests between thing shapes and the collision search order (movement §4.1).
//! * [`path`]: level geometry for movement, destination lookup and the path search (movement §6, §9).

pub mod collide;
pub mod path;
pub mod walk;
