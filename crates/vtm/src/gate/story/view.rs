//! Where the map window looks: plain arithmetic between the floor of a level
//! and the pixels of the window, counted from its upper left corner.
use super::super::ui::{
    ease::{Motion, part, soft},
    gesture::Ms,
};

pub(in crate::gate) type Flat = [f32; 2];
/// One click of the wheel.
const STEP: f32 = 1.25;
/// The closest look: this many pixels for one metre.
const CLOSE: f32 = 40.;
const GLIDE: Ms = 320;
/// Free space round the level when all of it is shown.
const EDGE: f32 = 24.;

/// The floor of the level and the window that shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Frame {
    pub lo: Flat,
    pub hi: Flat,
    pub size: Flat,
}
impl Frame {
    pub fn new(lo: Flat, hi: Flat, size: Flat) -> Self {
        let hi = [hi[0].max(lo[0] + 1.), hi[1].max(lo[1] + 1.)];
        Self {
            lo,
            hi,
            size: size.map(|v| v.max(1.)),
        }
    }
    fn span(&self, axis: usize) -> f32 {
        self.hi[axis] - self.lo[axis]
    }
    /// Pixels for one unit of the world when the whole level fits.
    pub fn fit(&self) -> f32 {
        let one = |k: usize| (self.size[k] - 2. * EDGE).max(self.size[k] * 0.5) / self.span(k);
        one(0).min(one(1))
    }
    /// The closest look allowed. A small level may be larger than that already.
    pub fn close(&self) -> f32 {
        (CLOSE / super::METRE).max(self.fit())
    }
    pub fn whole(&self) -> View {
        View {
            centre: [0, 1].map(|k| (self.lo[k] + self.hi[k]) / 2.),
            scale: self.fit(),
        }
    }
    /// Look at a place without changing how close the map is.
    pub fn on(&self, place: Flat, scale: f32) -> View {
        View {
            centre: place,
            scale,
        }
        .limit(self)
    }
}

/// The part of the level in the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct View {
    /// The place in the middle of the window.
    pub centre: Flat,
    /// Pixels for one unit of the world.
    pub scale: f32,
}
impl View {
    /// Never past the edges, never closer or farther than allowed. An axis on
    /// which the whole level fits stays in the middle.
    pub fn limit(self, f: &Frame) -> Self {
        let scale = if self.scale.is_finite() {
            self.scale.clamp(f.fit(), f.close())
        } else {
            f.fit()
        };
        let centre = [0, 1].map(|k| {
            let half = (f.size[k] / 2. - EDGE).max(f.size[k] / 4.) / scale;
            let (lo, hi) = (f.lo[k] + half, f.hi[k] - half);
            if lo >= hi || !self.centre[k].is_finite() {
                (f.lo[k] + f.hi[k]) / 2.
            } else {
                self.centre[k].clamp(lo, hi)
            }
        });
        Self { centre, scale }
    }
    /// A place of the world in the window. North is up.
    pub fn project(&self, f: &Frame, place: Flat) -> Flat {
        [
            f.size[0] / 2. + (place[0] - self.centre[0]) * self.scale,
            f.size[1] / 2. - (place[1] - self.centre[1]) * self.scale,
        ]
    }
    pub fn place(&self, f: &Frame, pixel: Flat) -> Flat {
        [
            self.centre[0] + (pixel[0] - f.size[0] / 2.) / self.scale,
            self.centre[1] - (pixel[1] - f.size[1] / 2.) / self.scale,
        ]
    }
    /// The wheel: what is under the pointer stays under the pointer, unless an
    /// edge of the level is in the way.
    pub fn zoom(self, f: &Frame, pointer: Flat, clicks: f32) -> Self {
        let place = self.place(f, pointer);
        let scale = (self.scale * STEP.powf(clicks)).clamp(f.fit(), f.close());
        Self {
            centre: [
                place[0] - (pointer[0] - f.size[0] / 2.) / scale,
                place[1] + (pointer[1] - f.size[1] / 2.) / scale,
            ],
            scale,
        }
        .limit(f)
    }
    /// The floor follows the hand by this many pixels.
    pub fn drag(self, f: &Frame, by: Flat) -> Self {
        Self {
            centre: [
                self.centre[0] - by[0] / self.scale,
                self.centre[1] + by[1] / self.scale,
            ],
            scale: self.scale,
        }
        .limit(f)
    }
    /// Where the finished picture of the `whole` level lies in the window:
    /// left, top, width, height. Parts of it can be outside.
    pub fn picture(&self, f: &Frame, whole: &Frame) -> [f32; 4] {
        let a = self.project(f, [whole.lo[0], whole.hi[1]]);
        let [w, h] = [0, 1].map(|k| whole.span(k) * self.scale);
        [a[0], a[1], w, h]
    }
}

/// A place outside the window keeps its sign on the rim, with the direction to
/// it as an angle (0 is right, a quarter turn is down). None when it is inside.
pub(in crate::gate) fn rim(f: &Frame, pixel: Flat, inset: f32) -> Option<(Flat, f32)> {
    let half = f.size.map(|v| (v / 2. - inset).max(1.));
    let d = [pixel[0] - f.size[0] / 2., pixel[1] - f.size[1] / 2.];
    let over = (d[0].abs() / half[0]).max(d[1].abs() / half[1]);
    (over > 1.).then(|| {
        (
            [f.size[0] / 2. + d[0] / over, f.size[1] / 2. + d[1] / over],
            d[1].atan2(d[0]),
        )
    })
}

/// A soft way from one view to another. Time comes from outside.
#[derive(Clone, Copy, Debug)]
pub(in crate::gate) struct Glide {
    from: View,
    to: View,
    since: Ms,
    span: Ms,
}
impl Glide {
    pub fn new(from: View, to: View, now: Ms, motion: Motion) -> Self {
        Self {
            from,
            to,
            since: now,
            span: motion.span(GLIDE),
        }
    }
    pub fn at(&self, now: Ms) -> View {
        let t = soft(part(self.since, now, self.span));
        if t >= 1. {
            return self.to;
        }
        let mix = |a: f32, b: f32| a + (b - a) * t;
        View {
            centre: [0, 1].map(|k| mix(self.from.centre[k], self.to.centre[k])),
            scale: self.from.scale * (self.to.scale / self.from.scale).powf(t),
        }
    }
    pub fn over(&self, now: Ms) -> bool {
        part(self.since, now, self.span) >= 1.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> Frame {
        Frame::new([-2000., -1000.], [6000., 3000.], [1000., 600.])
    }
    fn near(a: Flat, b: Flat, by: f32) -> bool {
        (a[0] - b[0]).abs() < by && (a[1] - b[1]).abs() < by
    }

    #[test]
    fn story_the_whole_level_fits_and_north_is_up() {
        let f = frame();
        let v = f.whole();
        let [x, y, w, h] = v.picture(&f, &f);
        assert!(x >= 0. && y >= 0. && x + w <= 1000. && y + h <= 600.);
        assert!(v.project(&f, [0., 3000.])[1] < v.project(&f, [0., -1000.])[1]);
        assert_eq!(v.limit(&f), v);
        let p = [1234., 567.];
        assert!(near(v.place(&f, v.project(&f, p)), p, 0.1));
    }
    #[test]
    fn story_the_wheel_keeps_the_place_under_the_pointer() {
        let f = frame();
        let mut v = f.whole().zoom(&f, [500., 300.], 5.);
        let pointer = [620., 250.];
        let place = v.place(&f, pointer);
        for _ in 0..3 {
            v = v.zoom(&f, pointer, 1.);
            assert!(near(v.place(&f, pointer), place, 0.5));
        }
        for _ in 0..60 {
            v = v.zoom(&f, [1., 1.], 1.);
        }
        assert_eq!(v.scale, f.close());
        for _ in 0..60 {
            v = v.zoom(&f, [990., 3.], -1.);
        }
        assert_eq!(v, f.whole());
    }
    #[test]
    fn story_dragging_stops_at_the_edges() {
        let f = frame();
        let v = f.whole().zoom(&f, [500., 300.], 6.);
        let moved = v.drag(&f, [30., -20.]);
        let p = [2000., 1000.];
        let (a, b) = (v.project(&f, p), moved.project(&f, p));
        assert!(near([b[0] - a[0], b[1] - a[1]], [30., -20.], 0.1));
        for by in [[9e6, 0.], [-9e6, 0.], [0., 9e6], [0., -9e6], [f32::NAN, 1.]] {
            let v = v.drag(&f, by);
            let [x, y, w, h] = v.picture(&f, &f);
            assert!(
                x <= 25. && y <= 25. && x + w >= 975. && y + h >= 575.,
                "{by:?}"
            );
        }
        // Nothing moves while the whole level is in the window.
        assert_eq!(f.whole().drag(&f, [300., 300.]), f.whole());
    }
    #[test]
    fn story_a_glide_arrives_and_can_be_switched_off() {
        let f = frame();
        let (a, b) = (f.whole(), f.on([5000., -500.], f.close()));
        let g = Glide::new(a, b, 1000, Motion { less: false });
        assert_eq!(g.at(1000), a);
        assert!(!g.over(1200) && g.over(1500));
        assert_eq!(g.at(1500), b);
        let mut last = a.scale;
        for now in (1000..1400).step_by(16) {
            let v = g.at(now);
            assert!(v.scale >= last);
            last = v.scale;
        }
        assert_eq!(Glide::new(a, b, 1000, Motion { less: true }).at(1000), b);
    }
    #[test]
    fn story_a_place_outside_keeps_its_sign_on_the_rim() {
        let f = frame();
        assert_eq!(rim(&f, [500., 300.], 16.), None);
        let (at, angle) = rim(&f, [5000., 300.], 16.).unwrap();
        assert!(near(at, [984., 300.], 0.1) && angle.abs() < 0.01);
        let (at, angle) = rim(&f, [500., -900.], 16.).unwrap();
        assert!(near(at, [500., 16.], 0.1) && angle < -1.5);
        let (at, _) = rim(&f, [-700., 1900.], 16.).unwrap();
        assert!(at[0] >= 15.9 && at[1] <= 584.1);
    }
}
