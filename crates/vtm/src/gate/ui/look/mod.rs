//! The drawn blocks of the new screen and the new windows.
//!
//! A [`Paint`] holds the canvas, the list of spots and the state of the
//! interface. Every block is one call on it: it draws itself, registers its
//! spot and shows by itself whether the pointer is over it, whether it is
//! pressed, chosen or not possible now. Lengths are design units from the upper
//! left corner of the current surface.
use super::super::canvas::{Canvas, Scope};
use super::{
    Ui,
    gesture::Ms,
    spot::{Id, Point, Reason, Rect, Spot, Spots, Traits, Unit},
};

mod ask;
mod bar;
mod button;
mod cell;
#[cfg(test)]
pub(super) mod example;
mod field;
mod focus;
mod frame;
#[cfg(test)]
mod gallery;
mod ghost;
mod ground;
mod menu;
mod meter;
mod outlines;
mod plate;
mod set;
pub(in crate::gate) mod sign;
#[cfg(test)]
mod speed;
pub(in crate::gate) mod stud;
#[cfg(test)]
mod tests;
mod tip;
pub(super) mod words;

pub(in crate::gate) use bar::{Dues, Power};
pub(in crate::gate) use button::{Button, Medal, Size, Tab};
// Some of these wait for the windows of the items.
#[allow(unused_imports)]
pub(in crate::gate) use cell::{CELL, Item, Note, PITCH, PRICED, Shine, WORN};
#[allow(unused_imports)]
pub(in crate::gate) use field::BAR;
#[allow(unused_imports)]
pub(in crate::gate) use frame::{Foot, Head, around, beside_tabs};
pub(in crate::gate) use ghost::Held;
pub(in crate::gate) use ground::Edge;
pub(in crate::gate) use meter::{Bar, Points, Pour};
pub(in crate::gate) use plate::{Named, Say};
pub(in crate::gate) use tip::reason;
pub(in crate::gate) use words::{Digits, Ink, lean, plain, strong, title};

/// Colours of the design. Edges and grounds never carry text.
pub(in crate::gate) mod hue {
    pub(in crate::gate) use super::super::super::canvas::{
        AMBER, DIM, IVORY, MINT, RED, RIM, SEA, SILVER,
    };
    /// Labels: quieter than a value, well readable on every ground.
    pub const LABEL: u32 = 0xffc9c6d5;
    /// Rows that are not possible now.
    pub const OFF: u32 = 0xff9d9aaa;
    /// The black line around every silver one.
    pub const NIGHT: u32 = 0xff05040a;
    pub const COMMON: u32 = 0xffcabfae;
    pub const FINE: u32 = 0xff69c8c0;
    pub const RARE: u32 = 0xff82aaff;
    pub const EPIC: u32 = 0xffc399ff;
    pub const RELIC: u32 = 0xffedb45d;
}

/// How a block is touched at this moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::gate) struct Feel {
    /// How far the light of the pointer has come up, 0 to 1.
    pub hot: f32,
    /// Under the pressed button.
    pub sunk: bool,
}

pub(in crate::gate) struct Paint<'p, 'a> {
    pub c: &'p mut Canvas<'a>,
    pub spots: &'p mut Spots,
    pub ui: &'p mut Ui,
    pub now: Ms,
    /// Shows all blocks as touched like this, for the page with all states.
    pose: Option<Feel>,
}

impl<'p, 'a> Paint<'p, 'a> {
    pub fn new(c: &'p mut Canvas<'a>, spots: &'p mut Spots, ui: &'p mut Ui, now: Ms) -> Self {
        Self {
            c,
            spots,
            ui,
            now,
            pose: None,
        }
    }

    /// Draws a group with its own place, strength or part of the screen. Its
    /// spots follow: moved ones are hit where they are seen, and what is cut
    /// off cannot be hit.
    pub fn within<R>(&mut self, scope: Scope, group: impl FnOnce(&mut Paint<'_, 'a>) -> R) -> R {
        let Self {
            c,
            spots,
            ui,
            now,
            pose,
        } = self;
        let (now, pose) = (*now, *pose);
        c.scoped(scope, |c| {
            let unit = Unit {
                scale: c.unit(),
                origin: c.at(0, 0),
            };
            let old = spots.enter(unit, c.bounds());
            let result = group(&mut Paint {
                c,
                spots,
                ui,
                now,
                pose,
            });
            spots.leave(old);
            result
        })
    }
    /// Draws a part of the screen: the first unit is the corner of `rect`,
    /// which is given in pixels, and a unit has `unit` pixels.
    pub fn part<R>(
        &mut self,
        rect: Rect,
        unit: f32,
        group: impl FnOnce(&mut Paint<'_, 'a>) -> R,
    ) -> R {
        let unit = unit.max(0.05);
        let scope = Scope {
            unit: Some(unit),
            shift: [rect[0] / unit, rect[1] / unit],
            ..Scope::default()
        };
        self.within(scope, group)
    }
    /// Draws a group that is cut to a box, for everything that scrolls.
    pub fn cut<R>(&mut self, r: Rect, group: impl FnOnce(&mut Paint<'_, 'a>) -> R) -> R {
        let scope = Scope {
            clip: Some(r),
            ..Scope::default()
        };
        self.within(scope, group)
    }
    /// Draws a group with a part of its strength.
    pub fn faded<R>(&mut self, by: f32, group: impl FnOnce(&mut Paint<'_, 'a>) -> R) -> R {
        let scope = Scope {
            fade: Some(by.clamp(0., 1.)),
            ..Scope::default()
        };
        self.within(scope, group)
    }
    /// Draws a group as if it were touched like this.
    pub fn posed<R>(&mut self, feel: Feel, group: impl FnOnce(&mut Self) -> R) -> R {
        let old = self.pose.replace(feel);
        let result = group(self);
        self.pose = old;
        result
    }

    /// Registers a spot. What follows can change it.
    pub fn put(&mut self, r: Rect, id: Id, traits: Traits) -> &mut Spot {
        self.spots.put(r, id, traits)
    }
    pub fn feel(&self, id: Id) -> Feel {
        self.pose.unwrap_or_else(|| Feel {
            hot: self.ui.glow.of(id, self.now, self.ui.motion),
            sunk: self.ui.sunk(id),
        })
    }
    /// The pointer in units, and whether it is over a box.
    pub fn pointer(&self) -> Point {
        self.c.pointer()
    }
    pub fn over(&self, r: Rect) -> bool {
        let [x, y] = self.pointer();
        x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
    }
    /// Registers a spot that is not possible now if there is a reason.
    fn spot(&mut self, r: Rect, id: Id, traits: Traits, off: Option<&str>) -> Feel {
        let feel = self.feel(id);
        let why = off.map(|w| Reason::Owned(w.to_owned()));
        self.spots.put(r, id, traits).off = why;
        if off.is_some() {
            Feel {
                sunk: false,
                ..feel
            }
        } else {
            feel
        }
    }
}

/// A box this much smaller on all sides.
pub(in crate::gate) fn inner([x, y, w, h]: Rect, by: f32) -> Rect {
    [x + by, y + by, (w - 2. * by).max(0.), (h - 2. * by).max(0.)]
}
/// The upper part of a box and what is left below it.
pub(in crate::gate) fn top([x, y, w, h]: Rect, high: f32) -> (Rect, Rect) {
    let high = high.min(h);
    ([x, y, w, high], [x, y + high, w, h - high])
}
/// The left part of a box and what is left beside it.
pub(in crate::gate) fn left([x, y, w, h]: Rect, wide: f32) -> (Rect, Rect) {
    let wide = wide.min(w);
    ([x, y, wide, h], [x + wide, y, w - wide, h])
}
/// The colour between two, each part for itself.
pub(super) fn blend(a: u32, b: u32, t: f32) -> u32 {
    let (a, b) = (a.to_le_bytes(), b.to_le_bytes());
    let t = t.clamp(0., 1.);
    u32::from_le_bytes(
        [0, 1, 2, 3]
            .map(|k| (f32::from(a[k]) + (f32::from(b[k]) - f32::from(a[k])) * t).round() as u8),
    )
}
/// The colour with this strength, 0 to 1.
pub(super) fn faint(c: u32, by: f32) -> u32 {
    let a = (c >> 24) as f32 * by.clamp(0., 1.);
    c & 0xffffff | (a.round() as u32) << 24
}
