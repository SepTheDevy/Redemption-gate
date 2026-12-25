//! A group of calls with its own unit, strength, place or part of the screen.
//! The new windows are laid out in these; the first ones do not need them.
use super::*;

/// Pixels for one unit of the new windows: one at 1920 x 1080, `size` is the
/// chosen interface size (1 is 100 percent). A window that needs `least` units
/// gets them, whatever was chosen.
#[allow(dead_code)]
pub(in crate::gate) fn design_unit((w, h): (u32, u32), size: f32, least: (f32, f32)) -> f32 {
    let (w, h) = (w as f32, h as f32);
    let unit = (w / 1920.).min(h / 1080.).max(0.8) * size.clamp(0.8, 2.);
    unit.min(w / least.0.max(1.)).min(h / least.1.max(1.))
}

/// What a group of calls changes. Lengths are in units of the group.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(dead_code)]
pub(in crate::gate) struct Scope {
    /// Pixels for one unit, see [`design_unit`].
    pub unit: Option<f32>,
    /// All colours are drawn with this part of their strength.
    pub fade: Option<f32>,
    /// Moves everything, click zones as well.
    pub shift: [f32; 2],
    /// Nothing is drawn or clicked outside. A place before the shift.
    pub clip: Option<Area>,
}

#[allow(dead_code)]
impl Canvas<'_> {
    /// Runs a group of calls. Inside, the corner of the screen is the first
    /// unit; afterwards everything is as it was.
    pub fn scoped<R>(&mut self, scope: Scope, group: impl FnOnce(&mut Self) -> R) -> R {
        let old = (self.unit, self.origin, self.shift, self.bounds);
        if let Some(unit) = scope.unit {
            self.unit = unit.max(0.05);
        }
        self.origin = if scope.unit.is_some() {
            self.shift
        } else {
            self.origin
        };
        if let Some([x, y, w, h]) = scope.clip {
            let [left, top] = self.at(x, y).map(snap);
            let [right, bottom] = self.at(x + w, y + h).map(snap);
            let area = [left, top, right - left, bottom - top];
            // Nothing at all is still a part of the screen.
            self.bounds = Some(self.seen(area).unwrap_or([left, top, 0., 0.]));
            self.kit.frame.push_clip(area);
        }
        if let Some(fade) = scope.fade {
            self.kit.frame.push_alpha(fade);
        }
        for k in 0..2 {
            let by = scope.shift[k] * self.unit;
            self.shift[k] += by;
            self.origin[k] += by;
        }
        self.aim();
        let result = group(self);
        if scope.fade.is_some() {
            self.kit.frame.pop_alpha();
        }
        if scope.clip.is_some() {
            self.kit.frame.pop_clip();
        }
        (self.unit, self.origin, self.shift, self.bounds) = old;
        self.aim();
        result
    }
    /// The screen in units, not rounded.
    pub fn room(&self) -> [f32; 2] {
        let (w, h) = self.view.size;
        [w as f32 / self.unit, h as f32 / self.unit]
    }
    /// The pointer in parts of a unit from the anchor, for dragging.
    pub fn pointer(&self) -> [f32; 2] {
        [0, 1].map(|k| (self.view.pointer[k] - self.origin[k]) / self.unit)
    }
}
