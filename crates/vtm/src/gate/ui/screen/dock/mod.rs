//! The group at the lower edge: portrait, weapons, costs, bar and the end of
//! the turn.
//!
//! [`lay`] is the only place with numbers. It answers in whole pixels of the
//! picture; [`Dock::at`] and [`Dock::inside`] turn them into the units of this
//! part, which is what the blocks want.
use super::{super::look::Paint, place::Place};
use crate::gate::{
    Gate,
    ui::spot::{Point, Rect},
};
use lay::{Group, Spot};

pub mod arms;
pub mod bar;
pub mod close;
pub mod cost;
pub mod lay;
pub mod portrait;

/// The group in one picture.
#[derive(Clone, Copy, Debug)]
pub struct Dock {
    pub group: Group,
    /// Upper left corner in pixels, and pixels per unit.
    corner: Point,
    unit: f32,
}
impl Dock {
    pub fn of(g: &Gate, at: Place) -> Self {
        let cuts = g.own_bar().layout().dividers().map(|n| n as u8);
        let rows = g.bar_sight().rows as u8;
        Self {
            group: Group::new(at, rows, cuts, g.settings.screen.swapped),
            corner: [at.rect[0], at.rect[1]],
            unit: at.unit,
        }
    }
    /// The box of a thing in units.
    pub fn at(&self, spot: Spot) -> Rect {
        self.inside(self.group.at(spot))
    }
    /// Pixels of the picture as units of this part.
    pub fn inside(&self, [x, y, w, h]: Rect) -> Rect {
        let unit = self.unit.max(0.05);
        [
            (x - self.corner[0]) / unit,
            (y - self.corner[1]) / unit,
            w / unit,
            h / unit,
        ]
    }
}

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, at: Place) {
    let dock = Dock::of(g, at);
    portrait::show(g, p, &dock);
    arms::show(g, p, &dock);
    cost::show(g, p, &dock);
    bar::show(g, p, &dock);
    close::show(g, p, &dock);
}
