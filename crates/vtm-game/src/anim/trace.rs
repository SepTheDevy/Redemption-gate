//! The animation side of the walker trace record: while a trace
//! is asked for, every clip asked of a layer of a watched player (a start, a start of the base layer's own clip that
//! only replaces its options, a request that could not have its clip) is noted with the layer's frame and speed right
//! after the request. A diagnostic view only: nothing here is read by a rule, and with no player watched nothing is
//! noted (one flag test per request).
//!
//! The players are watched by their place in memory ([`watch`]): the caller hands the players of the walkers it
//! traces, with the thing each belongs to, and hands them again whenever they may have moved.

use std::cell::{Cell, RefCell};

use super::player::{LayerId, Player};
use crate::sim::walk::trace::next_seq;

/// One clip asked of a layer.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipNote {
    pub layer: LayerId,
    /// The clip's file name as the dump writes it (`None` when the request found no clip to name).
    pub clip: Option<String>,
    /// The base layer already held the clip: only its options were replaced.
    pub kept: bool,
    /// `false`: the clip could not be had and nothing changed.
    pub ok: bool,
    /// The layer's frame and speed right after the request (`None` for an empty layer).
    pub frame: Option<f32>,
    pub speed: Option<f32>,
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static WATCH: RefCell<Vec<(usize, usize)>> = const { RefCell::new(Vec::new()) };
    static NOTES: RefCell<Vec<(u64, usize, ClipNote)>> = const { RefCell::new(Vec::new()) };
}

fn place(p: &Player) -> usize {
    p as *const Player as usize
}

/// Watches these players (each with the thing it belongs to) from now on, in place of those watched before; an empty
/// list stops the notes.
pub fn watch<'a>(players: impl IntoIterator<Item = (&'a Player, usize)>) {
    let list: Vec<(usize, usize)> = players.into_iter().map(|(p, t)| (place(p), t)).collect();
    ON.with(|o| o.set(!list.is_empty()));
    WATCH.with(|w| *w.borrow_mut() = list);
}

/// The notes made since the last take: (note number, thing, note), in the order made.
pub fn take() -> Vec<(u64, usize, ClipNote)> {
    NOTES.with(|n| std::mem::take(&mut *n.borrow_mut()))
}

/// The thing a watched player belongs to.
fn watched(p: &Player) -> Option<usize> {
    if !ON.with(Cell::get) {
        return None;
    }
    let at = place(p);
    WATCH.with(|w| w.borrow().iter().find(|(x, _)| *x == at).map(|&(_, t)| t))
}

/// A clip's file name as the dump writes it (`Clip::dump_name`): lower case, without a path.
pub(crate) fn file_name(name: &[u8]) -> String {
    let part = name
        .rsplit(|&b| b == b'\\' || b == b'/')
        .next()
        .unwrap_or(name);
    String::from_utf8_lossy(&part.to_ascii_lowercase()).into_owned()
}

/// Whether notes are being made (a player is watched).
pub(crate) fn on() -> bool {
    ON.with(Cell::get)
}

/// Notes a request of layer `layer` of player `p` (after it was made).
pub(crate) fn note(p: &Player, layer: LayerId, clip: Option<String>, kept: bool, ok: bool) {
    let Some(thing) = watched(p) else {
        return;
    };
    let l = p.layer(layer);
    let n = ClipNote {
        layer,
        clip,
        kept,
        ok,
        frame: l.map(|l| l.frame),
        speed: l.map(|l| l.speed),
    };
    NOTES.with(|v| v.borrow_mut().push((next_seq(), thing, n)));
}
