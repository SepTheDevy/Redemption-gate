//! Immediate-mode drawing. A window says every frame again what it shows, in
//! its own units, and the calls become shapes in the pixels of the screen.
use super::{
    Action, Pos, nav,
    portrait::Face,
    ui::{
        kit::{Files, Kit, Wanted},
        letters::{Align, Style},
        memo,
        ornament::{self, Mark},
        room::Line,
    },
};
use crate::present::UiImages;
pub(super) use render::ui2d::Area;
use render::ui2d::{Bend, UiFrame, snap};

pub(super) type Box2 = [i32; 4];
pub(super) type Point = (i32, i32);
mod boots;
mod icons;
mod look;
mod mapsheet;
mod photo;
pub(in crate::gate) use photo::Photos;
mod scope;
mod shapes;
mod stone;
#[cfg(test)]
mod tests;
mod tips;
mod words;
#[cfg(test)]
use super::ui::check::ink;
pub(super) use boots::picture as boot;
#[allow(unused_imports)] // for the new windows
pub(super) use scope::{Scope, design_unit};
use tips::Caption;
pub(super) use tips::{TipFrame, wrap_text};
pub(in crate::gate) const SILVER: u32 = 0xffdbdae4;
pub(in crate::gate) const AMBER: u32 = 0xffffc274;
pub(in crate::gate) const RIM: u32 = 0xff8e8d9d;
pub(in crate::gate) const EDGE: u32 = 0xff484653;
pub(in crate::gate) const DIM: u32 = 0xffb7b4c3;
pub(in crate::gate) const IVORY: u32 = 0xfffffcff;
pub(in crate::gate) const INK: u32 = 0xff0a090f;
pub(in crate::gate) const RUBY: u32 = 0xffb01e39;
pub(in crate::gate) const RED: u32 = 0xffff8993;
pub(in crate::gate) const MINT: u32 = 0xff9fddd5;
pub(in crate::gate) const SEA: u32 = 0xff3d6c77;
pub(super) const SMALL: usize = 0;
pub(super) const BODY: usize = 1;
pub(super) const TITLE: usize = 2;
pub(super) const DISPLAY: usize = 3;
pub(super) const CAPS: usize = 4;
pub(in crate::gate) fn shade(c: u32, t: f32) -> u32 {
    let v = c.to_le_bytes();
    let f = |i: usize| (v[i] as f32 * t).clamp(0., 255.) as u8;
    u32::from_le_bytes([f(0), f(1), f(2), v[3]])
}
pub(super) fn inside([x, y, w, h]: Box2, (a, b): Point) -> bool {
    (x..x + w).contains(&a) && (y..y + h).contains(&b)
}
/// The same for a zone and the pointer, both in pixels.
pub(super) fn under([x, y, w, h]: Area, [a, b]: [f32; 2]) -> bool {
    a >= x && a < x + w && b >= y && b < y + h
}

/// Places and lengths may be whole units or parts of them.
pub(super) trait Num: Copy {
    fn f(self) -> f32;
}
impl Num for i32 {
    fn f(self) -> f32 {
        self as f32
    }
}
impl Num for f32 {
    fn f(self) -> f32 {
        self
    }
}

#[derive(Clone)]
pub(super) struct Tooltip {
    pub source: Box2,
    pub title: String,
    pub lines: Vec<String>,
    pub badge: Option<&'static str>,
    pub accent: u32,
    pub more: Option<String>,
    pub peek: Option<Box<super::combat_log::Peek>>,
}

/// The screen a frame is drawn for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct View {
    /// Its pixels.
    pub size: (u32, u32),
    /// Pixels for one unit.
    pub scale: f32,
    /// The same while no window limits it. The letters are cut for this one.
    pub free: f32,
    /// Size of body text, 1 is as usual.
    pub text: f32,
    /// The pointer in pixels.
    pub pointer: [f32; 2],
}

pub(super) struct Canvas<'a> {
    kit: &'a mut Kit,
    files: Files<'a>,
    /// Click zones in pixels, so that a new scale cannot move them.
    pub regions: Vec<(Area, Action)>,
    pub cells: Vec<(Area, super::bar::Cell, &'static str)>,
    pub pages: usize,
    /// The pointer in whole units from the anchor.
    pub cursor: Point,
    view: View,
    /// Pixels for one unit, and the pixels where its first unit starts.
    unit: f32,
    origin: [f32; 2],
    /// Pixels by which a group of calls is moved.
    shift: [f32; 2],
    /// The part of the screen a group of calls may use, in pixels.
    bounds: Option<Area>,
    pub tip: Option<Tooltip>,
    pub overflow: Option<(Box2, String)>,
    pub path_fade: Option<((f32, f32), (f32, f32))>,
    /// What is drawn now lays out its own lines at the size of the text.
    flowing: bool,
}
impl<'a> Canvas<'a> {
    pub fn new(assets: &'a mut UiImages, view: View) -> Self {
        let (kit, files) = assets.kit();
        kit.begin(view.size, view.free, view.text);
        let (mut regions, mut cells) = (
            std::mem::take(&mut kit.zones),
            std::mem::take(&mut kit.cells),
        );
        regions.clear();
        cells.clear();
        #[cfg(test)]
        {
            let long = |v: u32| (v as f32 / view.scale.max(0.01)).round() as u32;
            ink::sheet(long(view.size.0), long(view.size.1));
        }
        let mut c = Self {
            kit,
            files,
            regions,
            cells,
            pages: 1,
            cursor: (0, 0),
            view,
            unit: view.scale,
            origin: [0.; 2],
            shift: [0.; 2],
            bounds: None,
            tip: None,
            overflow: None,
            path_fade: None,
            flowing: false,
        };
        c.aim();
        c
    }
    /// Hands the click zones over and keeps the memory of the last ones.
    pub fn finish(
        &mut self,
        regions: &mut Vec<(Area, Action)>,
        cells: &mut Vec<(Area, super::bar::Cell, &'static str)>,
    ) {
        std::mem::swap(regions, &mut self.regions);
        std::mem::swap(cells, &mut self.cells);
        self.kit.zones = std::mem::take(&mut self.regions);
        self.kit.cells = std::mem::take(&mut self.cells);
    }
    /// The unit under the pointer.
    fn aim(&mut self) {
        let at = |k: usize| ((self.view.pointer[k] - self.origin[k]) / self.unit).floor() as i32;
        self.cursor = (at(0), at(1));
    }
    pub fn anchor(&mut self, x: impl Num, y: impl Num) {
        self.origin = [
            self.shift[0] + x.f() * self.unit,
            self.shift[1] + y.f() * self.unit,
        ];
        self.aim();
    }
    /// A place in pixels.
    pub fn at(&self, x: impl Num, y: impl Num) -> [f32; 2] {
        [
            self.origin[0] + x.f() * self.unit,
            self.origin[1] + y.f() * self.unit,
        ]
    }
    /// The pixels of the screen.
    pub fn size(&self) -> (u32, u32) {
        self.view.size
    }
    /// Pixels for one unit.
    pub fn unit(&self) -> f32 {
        self.unit
    }
    /// The shapes of this frame, for what has no call of its own. In pixels.
    pub fn frame(&mut self) -> &mut UiFrame {
        &mut self.kit.frame
    }
    /// The same box from the corner of the screen, in the units of the first
    /// windows. Tooltips are laid out in these.
    pub fn absolute(&self, r: Box2) -> Box2 {
        let [x, y] = self.at(r[0], r[1]);
        let home = |v: f32| (v / self.view.scale).round() as i32;
        let long = |v: i32| home(v as f32 * self.unit);
        [home(x), home(y), long(r[2]), long(r[3])]
    }
    /// A box in pixels in the units of the first windows, as [`super::hud::Hud::regions`] gives it.
    #[cfg(test)]
    fn logical(&self, [x, y, w, h]: Area) -> Box2 {
        let unit = |v: f32| (v / self.view.scale.max(0.01)).round() as i32;
        [
            unit(x),
            unit(y),
            unit(x + w) - unit(x),
            unit(y + h) - unit(y),
        ]
    }
    /// The whole screen in units from the anchor.
    pub fn whole(&self) -> Box2 {
        let (w, h) = self.view.size;
        let back = |v: f32| (-v / self.unit).round() as i32;
        let long = |v: u32| (v as f32 / self.unit).round() as i32;
        [back(self.origin[0]), back(self.origin[1]), long(w), long(h)]
    }

    /// One side of a box in pixels. Its edges are snapped, and what is thin
    /// has the same width everywhere, whatever the size of a unit.
    fn span(&self, axis: usize, from: f32, long: f32) -> (f32, f32) {
        let start = snap(self.origin[axis] + from * self.unit);
        if long <= 0. {
            return (start, 0.);
        }
        if long <= 3. {
            return (start, self.thin(long));
        }
        let end = self.origin[axis] + (from + long) * self.unit;
        // The screen need not have a whole number of units.
        let side = [self.view.size.0, self.view.size.1][axis] as f32;
        let end = if (end - side).abs() <= self.unit * 0.51 {
            side
        } else {
            snap(end)
        };
        (start, end - start)
    }
    /// Pixels of a thin line, at least one.
    fn thin(&self, long: f32) -> f32 {
        (long * self.unit * 0.99).round().max(1.)
    }
    /// A box in pixels, as it is drawn.
    pub fn area(&self, [x, y, w, h]: [impl Num; 4]) -> Area {
        let (left, width) = self.span(0, x.f(), w.f());
        let (top, height) = self.span(1, y.f(), h.f());
        [left, top, width, height]
    }
    /// The pointer is over a box.
    pub fn hot(&self, r: [impl Num; 4]) -> bool {
        let r = self.area(r);
        self.seen(r)
            .is_some_and(|area| under(area, self.view.pointer))
    }
    /// The part of a zone that a scrolled window shows.
    fn seen(&self, r: Area) -> Option<Area> {
        let Some([x, y, w, h]) = self.bounds else {
            return Some(r);
        };
        let (left, top) = (r[0].max(x), r[1].max(y));
        let (right, bottom) = ((r[0] + r[2]).min(x + w), (r[1] + r[3]).min(y + h));
        (right > left && bottom > top).then_some([left, top, right - left, bottom - top])
    }
    /// What a click would do now.
    pub fn action(&self) -> Option<Action> {
        let pointer = self.view.pointer;
        let zone = self.regions.iter().rev().find(|z| under(z.0, pointer));
        zone.map(|z| z.1)
    }
    pub fn zone(&mut self, rect: [impl Num; 4], cmd: Action) -> bool {
        let area = self.area(rect);
        let Some(area) = self.seen(area) else {
            return false;
        };
        #[cfg(test)]
        ink::zone(self.logical(area), cmd);
        self.regions.push((area, cmd));
        let hot = under(area, self.view.pointer);
        if hot {
            self.tip = None;
            self.overflow = None;
        }
        hot
    }
    /// A place on the bar, for dragging.
    pub fn cell(&mut self, rect: Box2, cell: super::bar::Cell, icon: &'static str) {
        // Like a click zone: what is scrolled away takes nothing.
        if let Some(area) = self.seen(self.area(rect)) {
            self.cells.push((area, cell, icon));
        }
    }
    pub fn tooltip(&mut self, r: Box2, title: impl Into<String>, lines: Vec<String>) {
        if self.hot(r) {
            self.tip = Some(Tooltip {
                source: self.absolute(r),
                title: title.into(),
                lines,
                badge: None,
                accent: SILVER,
                more: None,
                peek: None,
            });
        }
    }
}
