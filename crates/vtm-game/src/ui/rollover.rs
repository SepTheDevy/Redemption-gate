//! The description panes in play: the world rollover and the delayed large pane.
//!
//! The game finds the thing under the cursor (§13.1 points 2 and 3: the ray from the camera eye, the qualifying
//! rules, the interactions and their highlight colours, the rollover lines) and hands the result to
//! [`Ui::world_hover`] once per frame, after [`Ui::update`] (the pane update of that frame), so that a fade requested
//! here in frame f is first advanced in frame f + 1. This module carries out points 1, 4 and
//! 5 and the 1.5 s mode of §13.2.

use super::pane::{Fade, Pane};
use super::{Ui, UiHost, screens};

/// The small description pane (one line, text box `descText`).
pub const DESC_SMALL: &str = "descSmall.nui";
/// The large description pane (the further lines) of the single-player build.
pub const DESC_LARGE: &str = "descLargeSP.nui";
/// The large description pane of a network game's builds.
pub const DESC_LARGE_MP: &str = "descLargeMP.nui";
/// The delay of the large pane for an item target, real time.
pub const LARGE_DELAY_MS: f64 = 1500.0;

/// One rollover line and its colour.
pub type Line = (Vec<u8>, [u8; 3]);

/// The target the game found in this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldTarget {
    /// The thing's identity (unchanged target: same key).
    pub key: i64,
    /// An item, weapon or armour (starts the 1.5 s mode, §13.2).
    pub item: bool,
    /// Rollover lines: line 1 for the small pane, lines 2 … 8 for the large pane's box.
    pub lines: Vec<Line>,
}

/// What the game saw under the cursor in a frame of the running game view.
#[derive(Clone, Debug, PartialEq)]
pub enum WorldHover {
    /// The search does not apply this frame (camera not in follow mode, a cursor pane, not the game view).
    Skip,
    /// The cursor is over an effect icon of the viewer (point 1): the effect's display name.
    EffectIcon(Vec<u8>),
    /// No target (point 4).
    Nothing,
    /// A target (point 5).
    Target(WorldTarget),
}

/// The rollover's state across frames.
#[derive(Clone, Debug)]
pub(super) struct RolloverState {
    /// The target of the previous frame.
    target: Option<i64>,
    /// The descriptions were hidden (point 4) since they were last shown.
    hidden: bool,
    /// The 1.5 s mode: the real time of the target change.
    large_due: Option<f64>,
}

impl Default for RolloverState {
    fn default() -> Self {
        RolloverState {
            target: None,
            hidden: true,
            large_due: None,
        }
    }
}

/// Rewrites a text box: the first text box element of the pane (the `descText` of the small pane, the line box of
/// the large one).
pub(super) fn write_box(p: &mut Pane, lines: &[Line]) {
    let Some(e) = (0..p.elems.len()).find(|&e| p.elems[e].def.kind.is_text_box()) else {
        return;
    };
    p.set_lines(e, &[]);
    for (t, c) in lines {
        p.add_line(e, t, *c);
    }
}

impl RolloverState {
    /// Starts the 1.5 s mode of the large pane for a rollover shown outside the world (a belt icon, `hud` rev 6
    /// §13.5): the large pane fades in at the real time `due`.
    pub(super) fn delay_large(&mut self, due: f64) {
        self.hidden = false;
        self.large_due = Some(due);
    }

    /// A hide of the description panes ends a running 1.5 s mode (§13.2: the large pane
    /// fades in "unless the descriptions were hidden in between"; O `m6/items_probe`: the belt icon's mode of t 402
    /// does not open the large pane at t 448 after the hide of t 406).
    pub(super) fn cancel_large(&mut self) {
        self.large_due = None;
    }
}

impl<H: UiHost> Ui<H> {
    /// Whether a pane holds the cursor in this frame: the world rollover applies only without one.
    pub fn has_cursor_pane(&self) -> bool {
        self.live(self.cursor_pane).is_some()
    }

    /// The world rollover of this frame, after [`Ui::update`].
    pub fn world_hover(&mut self, hover: WorldHover) {
        // While the status bar pane is not open, points 1 and 5 open no description pane and clear no text box; the
        // advancement screen is the exception.
        // Rev 4: "not open" includes open on a covered layer.
        let bar = screens::descs_can_show(self);
        match hover {
            WorldHover::Skip => {
                self.rollover.target = None;
            }
            WorldHover::EffectIcon(name) => {
                // Rev 4 point 1: the small pane's text is cleared and the effect's display name written again in
                // every frame over the icon, in the box colour; the remembered target is neither cleared nor
                // changed (returning to the same target leaves the effect name shown).
                if bar && let Some(id) = self.pane_id(DESC_SMALL) {
                    let p = self.pane_mut_id(id);
                    let colour = (0..p.elems.len())
                        .find(|&e| p.elems[e].def.kind.is_text_box())
                        .map_or([255, 255, 255], |e| p.text_color(e));
                    write_box(p, &[(name, colour)]);
                    screens::fade_in(self, id);
                    self.rollover.hidden = false;
                }
            }
            WorldHover::Nothing => {
                self.rollover.target = None;
                self.rollover.hidden = true;
                self.rollover.large_due = None;
                screens::fade_out_descs(self);
            }
            WorldHover::Target(t) => {
                if self.rollover.target != Some(t.key) {
                    self.rollover.target = Some(t.key);
                    let show = bar && self.rollover.hidden;
                    if bar {
                        // The texts of both panes are cleared and rewritten (also while the large pane is closed).
                        let small: Vec<Line> = t.lines.iter().take(1).cloned().collect();
                        let large: Vec<Line> = t.lines.iter().skip(1).take(7).cloned().collect();
                        if let Some(id) = self.pane_id(DESC_SMALL) {
                            write_box(self.pane_mut_id(id), &small);
                        }
                        if let Some(id) = self.pane_id(self.desc_large_file()) {
                            write_box(self.pane_mut_id(id), &large);
                        }
                    }
                    if show {
                        if let Some(id) = self.pane_id(DESC_SMALL) {
                            screens::fade_in(self, id);
                        }
                        self.rollover.hidden = false;
                        self.rollover.large_due = t.item.then_some(self.real_ms + LARGE_DELAY_MS);
                    }
                }
            }
        }
        // §13.2: the large pane fades in in the first frame whose real-time clock reaches the due time.
        if let Some(due) = self.rollover.large_due
            && self.real_ms >= due
        {
            self.rollover.large_due = None;
            if bar && let Some(id) = self.pane_id(self.desc_large_file()) {
                screens::fade_in(self, id);
            }
        }
    }

    /// The opacity and fade direction of an open pane (tests and diagnostics).
    pub fn pane_fade(&self, file: &str) -> Option<(f32, Fade)> {
        let id = self.find_open(&super::pane::stem_of(file))?;
        let p = self.pane_ref(id);
        Some((p.opacity, p.fade))
    }
}
