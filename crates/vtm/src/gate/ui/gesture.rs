//! From samples of the pointer to touches: press, click, lift, drop, menu and
//! wheel. Knows nothing about what lies under the pointer beyond the answer to
//! "what is hit here". Time and place come with every sample.
use super::spot::{Id, Key, Point, Spot, Surface, Traits, apart};

/// Milliseconds on one clock that never runs backwards.
pub type Ms = u64;
/// A movement up to this many design pixels is still a click.
pub const SLOP: f32 = 6.;
/// Two presses on the same thing within this time are a double-click.
pub const DOUBLE: Ms = 350;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    Move,
    Down(Side),
    Up(Side),
    /// Notches, up is positive.
    Wheel(f32),
    /// The window lost the focus: no release will follow.
    Lost,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub what: Motion,
    /// Real pixels.
    pub at: Point,
    pub ms: Ms,
    pub mods: Mods,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// The spot sinks and owns the pointer until the button is up.
    Press,
    /// 1, or 2 for the second click. The first one has already acted.
    /// In the world it comes with the press.
    Click(u8),
    Lift,
    /// The drag moved, `id` is what lies under the pointer now.
    Carry,
    /// The drag ended over `id`.
    Drop,
    /// The press on `id` ends without a click or drop.
    Cancel,
    Menu,
    Wheel(f32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub kind: Kind,
    pub id: Id,
    pub at: Point,
    pub mods: Mods,
}

/// What lies at the place of a sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub id: Id,
    pub traits: Traits,
    pub on: Surface,
    /// The thing the player saw there.
    pub key: Option<Key>,
}
impl Hit {
    pub const WORLD: Self = Self {
        id: Id::World,
        traits: Traits::NONE,
        on: Surface::World,
        key: None,
    };
    /// The same place with the same thing in it. A cell that shows another
    /// thing since the press is another target.
    pub fn same(&self, other: &Self) -> bool {
        self.id == other.id && self.key == other.key
    }
    pub fn block(on: Surface) -> Self {
        Self {
            id: Id::Block(on),
            traits: Traits::NONE,
            on,
            key: None,
        }
    }
}
impl From<&Spot> for Hit {
    fn from(s: &Spot) -> Self {
        Self {
            id: s.id,
            traits: s.traits,
            on: s.on,
            key: s.key,
        }
    }
}

/// The press that owns the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    pub hit: Hit,
    pub at: Point,
    pub since: Ms,
    pub stage: Stage,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Pressed,
    Lifted,
    /// The world answered the press at once. Holding it on means walking on.
    Held,
    /// Already answered or cancelled, only the release is still to come.
    Spent,
}

#[derive(Clone, Debug, Default)]
pub struct Gesture {
    hold: Option<Hold>,
    right: Option<(Hit, Point)>,
    /// The last first click: what, where, when.
    first: Option<(Hit, Point, Ms)>,
    pub at: Point,
    pub mods: Mods,
}
impl Gesture {
    pub fn hold(&self) -> Option<Hold> {
        self.hold
    }
    pub fn carrying(&self) -> bool {
        self.hold.is_some_and(|h| h.stage == Stage::Lifted)
    }
    /// Where and when a press in the world began that is still held, for walking
    /// after the pointer.
    pub fn held_in_world(&self) -> Option<Hold> {
        self.hold.filter(|h| h.stage == Stage::Held)
    }
    /// What the click before hit, if a press here and now is the second half of
    /// a double-click.
    pub fn second_of(&self, at: Point, ms: Ms, scale: f32) -> Option<Hit> {
        let (was, from, when) = self.first?;
        let soon = ms.saturating_sub(when) <= DOUBLE;
        (soon && apart(from, at) <= SLOP * scale.max(0.1)).then_some(was)
    }
    /// `scale` is the number of real pixels in a design pixel.
    pub fn feed(&mut self, s: Sample, hit: Hit, scale: f32) -> Vec<Touch> {
        let slop = SLOP * scale.max(0.1);
        self.mods = s.mods;
        if s.what == Motion::Lost {
            self.mods = Mods::default();
            return self.lose();
        }
        self.at = s.at;
        let touch = |kind, id| Touch {
            kind,
            id,
            at: s.at,
            mods: s.mods,
        };
        let mut out = vec![];
        match s.what {
            Motion::Move => self.travel(s, hit, slop, &mut out),
            Motion::Down(Side::Left) => {
                // A release that never arrived must not leave two owners.
                out.extend(self.cancel());
                self.right = None;
                out.push(touch(Kind::Press, hit.id));
                let mut stage = Stage::Pressed;
                if hit.on == Surface::World {
                    out.push(touch(
                        Kind::Click(self.count(hit, s.at, s.ms, scale)),
                        hit.id,
                    ));
                    stage = Stage::Held;
                } else if hit.traits.has(Traits::SLIDE) {
                    out.push(touch(Kind::Lift, hit.id));
                    out.push(touch(Kind::Carry, hit.id));
                    stage = Stage::Lifted;
                }
                self.hold = Some(Hold {
                    hit,
                    at: s.at,
                    since: s.ms,
                    stage,
                });
            }
            Motion::Up(Side::Left) => {
                self.travel(s, hit, slop, &mut out);
                match self.hold.take() {
                    Some(h) if h.stage == Stage::Lifted => out.push(touch(Kind::Drop, hit.id)),
                    Some(h) if h.stage == Stage::Pressed && h.hit.same(&hit) => {
                        let n = self.count(hit, h.at, h.since, scale);
                        out.push(touch(Kind::Click(n), hit.id));
                    }
                    _ => {}
                }
            }
            Motion::Down(Side::Right) => {
                // Over a held left button it only cancels.
                self.right = match self.hold {
                    None => Some((hit, s.at)),
                    Some(_) => None,
                };
                out.extend(self.cancel());
            }
            Motion::Up(Side::Right) => {
                if let Some((from, at)) = self.right.take()
                    && from.same(&hit)
                    && apart(at, s.at) < slop
                {
                    out.push(touch(Kind::Menu, hit.id));
                }
            }
            Motion::Wheel(steps) => out.push(touch(Kind::Wheel(steps), hit.id)),
            Motion::Lost => {}
        }
        out
    }
    fn travel(&mut self, s: Sample, hit: Hit, slop: f32, out: &mut Vec<Touch>) {
        if self.right.is_some_and(|(_, at)| apart(at, s.at) >= slop) {
            self.right = None;
        }
        let Some(h) = &mut self.hold else { return };
        let mut say = |kind, id| {
            out.push(Touch {
                kind,
                id,
                at: s.at,
                mods: s.mods,
            })
        };
        if h.stage == Stage::Pressed && h.hit.traits.has(Traits::LIFT) && apart(h.at, s.at) > slop {
            h.stage = Stage::Lifted;
            self.first = None;
            say(Kind::Lift, h.hit.id);
        }
        if h.stage == Stage::Lifted {
            say(Kind::Carry, hit.id);
        }
    }
    /// 2 for the second press on the same thing soon after the first.
    fn count(&mut self, hit: Hit, at: Point, ms: Ms, scale: f32) -> u8 {
        let second = self.second_of(at, ms, scale);
        if second.is_some_and(|was| was.same(&hit)) {
            self.first = None;
            return 2;
        }
        self.first = Some((hit, at, ms));
        1
    }
    /// Ends the press now. The button may still be down: it stays the owner of
    /// the pointer until the release, but nothing more comes of it.
    pub fn cancel(&mut self) -> Option<Touch> {
        let h = self.hold.as_mut().filter(|h| h.stage != Stage::Spent)?;
        let was = std::mem::replace(&mut h.stage, Stage::Spent);
        self.first = None;
        // The world has had its click, only the walking ends.
        if was == Stage::Held {
            return None;
        }
        Some(Touch {
            kind: Kind::Cancel,
            id: h.hit.id,
            at: self.at,
            mods: self.mods,
        })
    }
    /// The press has done its work, without a word.
    pub fn spend(&mut self) {
        self.first = None;
        if let Some(h) = &mut self.hold {
            h.stage = Stage::Spent;
        }
    }
    fn lose(&mut self) -> Vec<Touch> {
        let out = self.cancel().into_iter().collect();
        self.forget();
        out
    }
    /// As if no button had ever been down.
    pub fn forget(&mut self) {
        (self.hold, self.right, self.first) = (None, None, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIFTS: Hit = Hit {
        id: Id::Bar(1),
        traits: Traits::LIFT,
        on: Surface::Screen,
        key: None,
    };
    const PLAIN: Hit = Hit {
        id: Id::Log(1),
        traits: Traits::NONE,
        on: Surface::Screen,
        key: None,
    };
    fn at(what: Motion, x: f32, ms: Ms) -> Sample {
        Sample {
            what,
            at: [x, 0.],
            ms,
            mods: Mods::default(),
        }
    }
    const DOWN: Motion = Motion::Down(Side::Left);
    const UP: Motion = Motion::Up(Side::Left);
    fn kinds(t: &[Touch]) -> Vec<Kind> {
        t.iter().map(|t| t.kind).collect()
    }

    #[test]
    fn the_press_only_sinks_and_the_release_acts() {
        let mut g = Gesture::default();
        assert_eq!(kinds(&g.feed(at(DOWN, 0., 0), PLAIN, 1.)), [Kind::Press]);
        assert_eq!(kinds(&g.feed(at(UP, 40., 60), PLAIN, 1.)), [Kind::Click(1)]);
        g.feed(at(DOWN, 0., 900), PLAIN, 1.);
        assert!(
            g.feed(at(UP, 0., 950), LIFTS, 1.).is_empty(),
            "left the spot"
        );
        assert!(g.hold().is_none());
    }

    #[test]
    fn a_second_click_counts_only_soon_near_and_on_the_same_thing() {
        for (x, ms, hit, n) in [
            (6., 350, PLAIN, 2),
            (7., 100, PLAIN, 1),
            (0., 351, PLAIN, 1),
            (0., 100, LIFTS, 1),
        ] {
            let mut g = Gesture::default();
            g.feed(at(DOWN, 0., 0), PLAIN, 1.);
            g.feed(at(UP, 0., 30), PLAIN, 1.);
            g.feed(at(DOWN, x, ms), hit, 1.);
            let got = g.feed(at(UP, x, ms + 200), hit, 1.);
            assert_eq!(kinds(&got), [Kind::Click(n)], "{x} {ms}");
        }
        let mut g = Gesture::default();
        let mut n = vec![];
        for i in 0..4 {
            g.feed(at(DOWN, 0., i * 100), PLAIN, 1.);
            n.extend(kinds(&g.feed(at(UP, 0., i * 100 + 20), PLAIN, 1.)));
        }
        assert_eq!(n, [1, 2, 1, 2].map(Kind::Click));
    }

    #[test]
    fn a_drag_starts_after_six_design_pixels() {
        let mut g = Gesture::default();
        g.feed(at(DOWN, 0., 0), LIFTS, 2.);
        assert!(g.feed(at(Motion::Move, 12., 10), LIFTS, 2.).is_empty());
        let got = g.feed(at(Motion::Move, 13., 20), PLAIN, 2.);
        assert_eq!(kinds(&got), [Kind::Lift, Kind::Carry]);
        assert_eq!((got[0].id, got[1].id), (LIFTS.id, PLAIN.id));
        let got = g.feed(at(UP, 90., 30), PLAIN, 2.);
        assert_eq!(kinds(&got), [Kind::Carry, Kind::Drop]);
        assert!(g.hold().is_none());
    }

    #[test]
    fn a_fast_flick_without_a_move_between_is_still_a_drag() {
        let mut g = Gesture::default();
        g.feed(at(DOWN, 0., 0), LIFTS, 1.);
        let got = g.feed(at(UP, 80., 8), PLAIN, 1.);
        assert_eq!(kinds(&got), [Kind::Lift, Kind::Carry, Kind::Drop]);
    }

    #[test]
    fn the_right_button_opens_on_release_and_cancels_a_held_left_one() {
        let (down, up) = (Motion::Down(Side::Right), Motion::Up(Side::Right));
        let mut g = Gesture::default();
        assert!(g.feed(at(down, 0., 0), PLAIN, 1.).is_empty());
        assert_eq!(kinds(&g.feed(at(up, 5., 9), PLAIN, 1.)), [Kind::Menu]);
        g.feed(at(down, 0., 20), PLAIN, 1.);
        g.feed(at(Motion::Move, 9., 21), PLAIN, 1.);
        assert!(g.feed(at(up, 0., 22), PLAIN, 1.).is_empty(), "moved away");

        g.feed(at(DOWN, 0., 30), LIFTS, 1.);
        g.feed(at(Motion::Move, 20., 31), PLAIN, 1.);
        assert_eq!(kinds(&g.feed(at(down, 20., 32), PLAIN, 1.)), [Kind::Cancel]);
        assert!(g.feed(at(up, 20., 33), PLAIN, 1.).is_empty(), "no menu");
        assert!(g.feed(at(UP, 20., 34), PLAIN, 1.).is_empty(), "no drop");
    }

    #[test]
    fn losing_the_focus_ends_everything_and_a_late_release_does_nothing() {
        let mut g = Gesture::default();
        g.feed(at(DOWN, 0., 0), LIFTS, 1.);
        g.feed(at(Motion::Move, 20., 1), PLAIN, 1.);
        let got = g.feed(at(Motion::Lost, 0., 2), Hit::WORLD, 1.);
        assert_eq!(kinds(&got), [Kind::Cancel]);
        assert!(g.hold().is_none() && g.mods == Mods::default());
        assert!(g.feed(at(UP, 20., 3), PLAIN, 1.).is_empty());
        // A release that was swallowed elsewhere must not leave two owners.
        g.feed(at(DOWN, 0., 10), PLAIN, 1.);
        let got = g.feed(at(DOWN, 0., 20), LIFTS, 1.);
        assert_eq!(kinds(&got), [Kind::Cancel, Kind::Press]);
        assert_eq!(g.hold().map(|h| h.hit), Some(LIFTS));
    }

    #[test]
    fn the_world_answers_the_press_and_a_slider_follows_it() {
        let mut g = Gesture::default();
        let got = g.feed(at(DOWN, 0., 0), Hit::WORLD, 1.);
        assert_eq!(kinds(&got), [Kind::Press, Kind::Click(1)]);
        assert!(g.held_in_world().is_some());
        assert!(g.feed(at(UP, 0., 40), Hit::WORLD, 1.).is_empty());
        assert!(g.held_in_world().is_none());
        let bar = Hit {
            traits: Traits::SLIDE,
            ..PLAIN
        };
        let got = g.feed(at(DOWN, 0., 500), bar, 1.);
        assert_eq!(kinds(&got), [Kind::Press, Kind::Lift, Kind::Carry]);
    }
}
