//! Places of everything that scrolls. All lengths are design pixels.
use super::{
    ease::{SCROLL, begun, mix, part, soft},
    gesture::Ms,
    spot::Track,
};

/// One notch of the wheel: two rows of cells.
pub const NOTCH: f32 = 100.;
/// So long after the last move the content settles. A touchpad moves it in
/// small steps, and none of them may be taken back.
const REST: Ms = 160;
/// The thumb never gets smaller than the smallest target.
pub const THUMB: f32 = 30.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scroll {
    /// Where the content is going.
    pub to: f32,
    from: f32,
    since: Ms,
    pub view: f32,
    pub full: f32,
}
impl Scroll {
    pub fn most(&self) -> f32 {
        (self.full - self.view).max(0.)
    }
    /// Where the content is drawn now. `span` is 90 ms or 0.
    pub fn at(&self, now: Ms, span: Ms) -> f32 {
        mix(self.from, self.to, soft(part(self.since, now, span)))
    }
    fn go(&mut self, to: f32, now: Ms, glide: bool) {
        self.from = self.at(now, SCROLL);
        self.to = to.clamp(0., self.most());
        self.since = begun(now);
        if !glide {
            self.from = self.to;
        }
    }
    /// Place and length of the thumb on a rail of this length.
    pub fn thumb(&self, rail: f32, at: f32) -> (f32, f32) {
        if self.most() <= 0. {
            return (0., rail);
        }
        let len = (rail * self.view / self.full).max(THUMB).min(rail);
        ((rail - len) * (at / self.most()).clamp(0., 1.), len)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Scrolls {
    list: Vec<(Track, Scroll)>,
}
impl Scrolls {
    pub fn get(&self, track: Track) -> Scroll {
        self.list
            .iter()
            .find(|(t, _)| *t == track)
            .map_or_else(Scroll::default, |(_, s)| *s)
    }
    fn entry(&mut self, track: Track) -> &mut Scroll {
        let i = self
            .list
            .iter()
            .position(|(t, _)| *t == track)
            .unwrap_or_else(|| {
                self.list.push((track, Scroll::default()));
                self.list.len() - 1
            });
        &mut self.list[i].1
    }
    /// Told by the drawing: the visible and the whole length. Pulls the place
    /// back when the content became shorter.
    pub fn measure(&mut self, track: Track, view: f32, full: f32) {
        let s = self.entry(track);
        (s.view, s.full) = (view.max(0.), full.max(0.));
        let most = s.most();
        (s.to, s.from) = (s.to.clamp(0., most), s.from.clamp(0., most));
    }
    /// Once nobody moves it any more, the content goes on to a better place
    /// close by, such as the edge of a row.
    pub fn rest(&mut self, track: Track, now: Ms, place: impl FnOnce(&Scroll) -> f32) {
        let s = self.entry(track);
        if now.saturating_sub(s.since) < REST {
            return;
        }
        let to = place(s).clamp(0., s.most());
        if (to - s.to).abs() > 0.25 {
            s.go(to, now, true);
        }
    }
    /// Notches, up is positive.
    pub fn wheel(&mut self, track: Track, steps: f32, now: Ms) {
        let s = self.entry(track);
        s.go(s.to - steps * NOTCH, now, true);
    }
    pub fn set(&mut self, track: Track, to: f32, now: Ms) {
        self.entry(track).go(to, now, false);
    }
    /// The thumb was moved by `by` on its rail since the content stood at `start`.
    pub fn slide(&mut self, track: Track, start: f32, by: f32, rail: f32, now: Ms) {
        let s = self.entry(track);
        let free = rail - s.thumb(rail, 0.).1;
        if free > 0. {
            s.go(start + by * s.most() / free, now, false);
        }
    }
    /// Scrolls just far enough to show a row.
    pub fn show(&mut self, track: Track, top: f32, height: f32, now: Ms) {
        let s = self.entry(track);
        let to = s.to.max(top + height - s.view).min(top);
        if to != s.to {
            s.go(to, now, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_glides_and_stops_at_the_ends() {
        let mut s = Scrolls::default();
        s.measure(Track::Log, 200., 450.);
        s.wheel(Track::Log, -1., 0);
        assert_eq!(s.get(Track::Log).at(0, SCROLL), 0.);
        assert_eq!(s.get(Track::Log).at(90, SCROLL), 100.);
        assert_eq!(s.get(Track::Log).at(0, 0), 100., "less movement");
        s.wheel(Track::Log, -9., 100);
        assert_eq!(s.get(Track::Log).to, 250.);
        s.measure(Track::Log, 200., 220.);
        assert_eq!(s.get(Track::Log).to, 20.);
        s.wheel(Track::Log, 5., 300);
        assert_eq!(s.get(Track::Log).to, 0.);
        s.wheel(Track::Page(super::super::window::Win::Map), -3., 0);
        assert_eq!(s.list[1].1.to, 0., "never measured, nothing to scroll");
    }

    #[test]
    fn the_thumb_and_the_content_agree() {
        let mut s = Scrolls::default();
        s.measure(Track::Log, 200., 1000.);
        assert_eq!(s.get(Track::Log).thumb(200., 800.), (160., 40.));
        s.slide(Track::Log, 0., 80., 200., 0);
        assert_eq!(s.get(Track::Log).to, 400.);
        s.slide(Track::Log, 400., 999., 200., 0);
        assert_eq!(s.get(Track::Log).to, 800.);
        s.show(Track::Log, 100., 50., 0);
        assert_eq!(s.get(Track::Log).to, 100.);
        s.show(Track::Log, 400., 50., 0);
        assert_eq!(s.get(Track::Log).to, 250.);
        assert_eq!(Scroll::default().thumb(100., 0.), (0., 100.));
    }

    #[test]
    fn content_settles_only_after_the_last_move() {
        let mut all = Scrolls::default();
        let track = Track::Page(crate::gate::ui::window::Win::Loot);
        all.measure(track, 100., 1000.);
        let mut now = 1000;
        let row = |s: &Scroll| (s.to / 50.).round() * 50.;
        // Small steps of a touchpad add up.
        for _ in 0..6 {
            all.wheel(track, -0.1, now);
            all.rest(track, now, row);
            now += 30;
        }
        assert_eq!(all.get(track).to, 60.);
        now += REST;
        all.rest(track, now, row);
        assert_eq!(all.get(track).to, 50.);
        assert_eq!(all.get(track).at(now + SCROLL, SCROLL), 50.);
    }
}
