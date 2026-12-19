//! Readers for the game data formats: one module per data-format family (added in M2 from the specifications).
//!
//! * [`archive`]: `.nob` archives and the resource lookup.
//! * [`config`]: masquerade.ini values and the command line as a typed [`config::GameConfig`] (config,
//!   cmdline).
//! * [`ent`]: the entity tables (templates, characters, effects, clans, disciplines, particles, treasure, stores,
//!   foley sets, AI classes, explosion scripts; ent common and the per-format specs).
//! * [`discdata`]: the disc-check and CD-key outcomes, a documented no-op.
//! * [`nod`], [`nad`], [`nms`], [`tga`], [`nam`]: models, animations, motion sets, textures and material scripts,
//!   each with its loaded-data summary.
//! * [`model_census`]: the census of the model family over an install (`census.tsv`).
//! * [`text`], [`summary`]: shared line reading and summary helpers.
//! * [`nui`], [`nfd`], [`lipsync`]: UI layouts, bitmap fonts and lip-sync files, each
//!   with its loaded-data summary. The WAV and MP3 readers are in `vtm-audio`.
//! * [`world`]: levels, scenes and camera paths with byte accounting and their `loaded`
//!   summaries.
//! * Story: [`chronicle`] (`.nsc`,
//!   `.nmf`, `.nss`, `.nst`), [`conv`] (`.nco`), [`quest`] (`.nqd`), [`strings`] (`.nls`, `.ntx`), [`voice`]
//!   (`.nvo`), with the shared line and number rules of [`story_text`].
//! * [`save`]: save game files `!main.nsg` and `location_<i>.nsw`.

pub mod archive;
pub mod chronicle;
pub mod config;
pub mod conv;
pub mod discdata;
pub mod ent;
pub mod lipsync;
pub mod model_census;
pub mod nad;
pub mod nam;
pub mod nfd;
pub mod nms;
pub mod nod;
pub mod nui;
pub mod quest;
pub mod save;
pub mod story_text;
pub mod strings;
pub mod summary;
pub mod text;
pub mod tga;
pub mod voice;
pub mod world;
