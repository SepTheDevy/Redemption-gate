//! The building blocks of the new interface: everything between the pointer and
//! a command, without rules of the game, and what every window is drawn with.
//! Time and input always come from outside.
// The first window that uses the kit removes this line.
#![allow(dead_code)]

mod above;
mod ahead;
mod ask;
mod bags;
mod carry;
pub(in crate::gate) mod chart;
#[cfg(test)]
pub(super) mod check;
mod draw;
pub(super) mod ease;
mod field;
mod flow;
#[cfg(test)]
mod frame_tests;
mod game;
pub(super) mod gesture;
pub(super) mod hints;
pub(super) mod hotbar;
pub(in crate::gate) mod kit;
pub(in crate::gate) mod letters;
pub(in crate::gate) mod look;
pub(in crate::gate) mod memo;
mod menu;
mod older;
pub(in crate::gate) mod ornament;
mod outside;
mod pick;
pub(in crate::gate) mod picture;
pub(super) mod pointer;
pub(super) mod queue;
mod readout;
pub(in crate::gate) mod room;
pub(in crate::gate) mod screen;
mod scroll;
pub(super) mod settings;
mod shelf;
pub(in crate::gate) mod shots;
mod spot;
pub(super) use {flow::Order, spot::Surface};
#[cfg(test)]
mod stage;
pub(in crate::gate) mod stock;
mod strokes;
mod sync;
pub(super) mod tip;
pub(super) mod view;
mod window;
mod wire;
pub(super) mod world;

/// What the settings and the saves remember while the game runs.
#[derive(Default)]
pub struct Desk {
    pub undo: Option<settings::Undo>,
    pub keys: Option<super::keys::Kept>,
    pub slots: super::slots::Slots,
    pub hints: hints::Hints,
}

/// The whole state of the new interface.
#[derive(Default)]
pub struct Ui {
    /// The time of the picture that is drawn.
    pub now: gesture::Ms,
    pub unit: spot::Unit,
    /// The picture the player sees.
    pub spots: Vec<spot::Spot>,
    pub gesture: gesture::Gesture,
    pub hot: Option<(spot::Id, gesture::Ms)>,
    pub carry: Option<carry::Carry>,
    pub picked: pick::Picked,
    pub windows: window::Windows,
    pub tips: tip::Tips,
    pub pins: tip::Pins,
    pub menu: Option<menu::Menu>,
    pub ask: Option<ask::Ask>,
    pub scrolls: scroll::Scrolls,
    pub searches: Vec<(window::Win, field::Entry)>,
    /// The search field that gets the keys.
    pub focus: Option<window::Win>,
    pub motion: ease::Motion,
    pub glow: ease::Glow,
    /// What the main screen itself remembers.
    pub screen: view::State,
    /// What the last event was recognised as.
    pub said: Vec<gesture::Touch>,
    pub wire: wire::Wire,
    layers: flow::Layers,
}
