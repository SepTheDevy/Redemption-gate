//! Automatic checks of every window: controls, words, colours, pictures,
//! random input, old settings files and memory. Faults that existed when the
//! checks were written stand in `known`; anything else fails.
//!
//! The ignored ones need the folder of the game in `VTM_DATA`, and `golden`
//! a folder outside the source tree in `VTM_GOLDEN`:
//!
//! `cargo test --locked -p vtm --lib ui::check -- --include-ignored`
pub(in crate::gate) mod alloc;
pub(in crate::gate) mod clicks;
mod contrast;
mod faces;
mod golden;
pub(in crate::gate) mod ink;
mod known;
mod regions;
mod settings;
pub(in crate::gate) mod stage;
mod survey;
mod words;

/// One fault, in words that stay the same from run to run.
#[derive(PartialEq)]
struct Finding(String);
