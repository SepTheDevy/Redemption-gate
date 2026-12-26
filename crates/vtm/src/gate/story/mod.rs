//! What the journal, the log, the map and the talks have to say, without a
//! line of drawing: plain lists and answers for the windows that show them.
// The windows that show this come in a later step.
#![allow(dead_code)]
use super::*;

pub(in crate::gate) mod goals;
pub(in crate::gate) mod log;
pub(in crate::gate) mod notes;
mod people;
pub(in crate::gate) mod picture;
pub(in crate::gate) mod places;
mod quests;
pub(in crate::gate) mod talk;
mod unseen;
pub(in crate::gate) mod view;
pub(in crate::gate) use notes::Notes;

/// The quickest of a hundred runs. A busy computer slows most of them.
#[cfg(test)]
fn quickest(mut work: impl FnMut()) -> std::time::Duration {
    let one = |_| {
        let start = std::time::Instant::now();
        work();
        start.elapsed()
    };
    (0..100).map(one).min().unwrap()
}
