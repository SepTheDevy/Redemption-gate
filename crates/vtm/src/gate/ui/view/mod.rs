//! What the parts of the main screen say and what a hand on them does, without
//! a single pixel.
//!
//! Every part is built in three steps. The first and the last live here, one
//! file per part: `view` reads the game and gives plain data with the finished
//! words, `touch` says what a gesture on one of its spots means. The step in
//! between, drawing, lives in `gate/ui/screen` and needs nothing but the data
//! from here, so the same view always gives the same picture.
use super::tip::Cost;

pub mod arms;
pub mod bar;
pub mod bits;
pub mod choice;
pub mod close;
pub mod cost;
pub mod goal;
pub mod line;
pub mod log;
pub mod map;
pub mod party;
pub mod portrait;
pub mod target;
#[cfg(test)]
mod tests_sides;
pub mod turns;
pub mod word;

#[cfg(test)]
mod edge_tests;

/// Which things the bar shows. Set by the tabs below it and by a click on a cost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show {
    #[default]
    All,
    Moves,
    Defense,
    Powers,
    Custom,
    Items,
    /// Only what takes this.
    Taking(Toll),
}

/// A part of the row of costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toll {
    Action,
    Move,
    Blood,
    Will,
    Arrows,
}

/// What the screen itself remembers between two pictures. Nothing of it is saved.
#[derive(Default)]
pub struct State {
    /// What the thing under the pointer would take, else the one being aimed.
    /// Written by the bar, shown in the row of costs.
    pub wants: Vec<Cost>,
    /// Its blood may go past the limit of a turn.
    pub past: bool,
    pub show: Show,
    pub bar: bar::State,
    pub choice: choice::State,
    pub log: log::State,
    pub map: map::State,
    pub party: party::State,
    pub turns: turns::State,
    pub target: target::State,
    pub word: word::State,
    pub said: line::Said,
    /// Where names and signs stand in the world, for the sign at the pointer.
    pub tags: Vec<[f32; 4]>,
    /// The place in reach that has its name and key over it in this picture.
    pub named: Option<usize>,
    /// The fighter under the pointer: a card, a tile or the figure itself.
    /// Written before every picture from `bits::fighter` or the pointer.
    pub hover: Option<usize>,
    /// What the parts of the windows remember.
    pub windows: super::windows::parts::Memory,
}
