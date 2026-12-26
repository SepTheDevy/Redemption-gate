//! Tooltips: when one shows, what it holds, and where it goes. Content is data,
//! the drawing decides how a row looks.
use super::{
    ease::{self, Motion},
    gesture::Ms,
    spot::{Id, Point, Rect, overlap},
};

/// Delays the player can choose from.
pub const DELAYS: [Ms; 3] = [0, 200, 500];
/// This long after one was showing the next comes at once.
pub const WARM: Ms = 300;
/// Pinned tooltips at the same time.
pub const PINS: usize = 4;
pub const GAP: f32 = 8.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Common,
    Fine,
    Rare,
    Epic,
    Relic,
    Foe,
    Friend,
}
/// What something costs. Drawn as a symbol with the number beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cost {
    Action(u8),
    /// Metres.
    Move(f32),
    Blood(u8),
    Will(u8),
    Arrows(u16),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// Value, unit, label: the numbers that matter, large.
    Big(String, String, String),
    Text(String),
    Rule,
    Compare {
        label: String,
        now: String,
        then: String,
        /// `None` if neither is better.
        better: Option<bool>,
    },
    /// Why it cannot be done now.
    Reason(String),
    Lore(String),
    Key(String, String),
    Cost(Vec<Cost>),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tip {
    /// Where the thing is, if not where one looks: "In the iron chest, 6 m".
    pub place: String,
    pub icon: Option<&'static str>,
    pub title: String,
    pub tone: Tone,
    pub kind: String,
    pub rows: Vec<Row>,
    /// At the lower edge: weight and other plain facts.
    pub foot: String,
    /// What it costs or brings, at the right end of the lower edge.
    pub price: Option<u32>,
    /// The worn thing it is compared with.
    pub twin: Option<Box<Tip>>,
}

#[derive(Clone, Debug)]
pub struct Tips {
    pub delay: Ms,
    /// The spot the pointer rests on, and since when.
    rest: Option<(Id, Ms)>,
    shown: Option<(Id, Ms)>,
    /// When the last one went away by moving on.
    gone: Option<Ms>,
    /// Put away until the pointer moves again.
    mute: bool,
}
impl Default for Tips {
    fn default() -> Self {
        Self {
            delay: 200,
            rest: None,
            shown: None,
            gone: None,
            mute: false,
        }
    }
}
impl Tips {
    /// The spot with a tooltip under the pointer, if any. `moved` says that the
    /// pointer moved, not that the picture changed below it.
    pub fn rest(&mut self, id: Option<Id>, moved: bool, now: Ms) {
        self.now(now);
        if moved {
            self.mute = false;
        }
        if self.mute {
            return;
        }
        if self.rest.map(|r| r.0) != id {
            if self.shown.take().is_some() {
                self.gone = Some(now);
            }
            self.rest = id.map(|id| (id, now));
        }
    }
    /// A press, a drag, a menu or the wheel puts it away.
    pub fn hush(&mut self) {
        (self.rest, self.shown, self.gone) = (None, None, None);
        self.mute = true;
    }
    /// The wheel puts it away, but the wait for the next one starts at once.
    pub fn again(&mut self) {
        (self.rest, self.shown, self.gone) = (None, None, None);
    }
    /// So does an arrow key, also after a click.
    pub fn led(&mut self) {
        self.again();
        self.mute = false;
    }
    /// What shows now, and since when.
    pub fn now(&mut self, now: Ms) -> Option<(Id, Ms)> {
        if self.shown.is_none()
            && let Some((id, since)) = self.rest
        {
            let warm = self.gone.is_some_and(|g| since.saturating_sub(g) <= WARM);
            let due = if warm { since } else { since + self.delay };
            if now >= due {
                self.shown = Some((id, due));
            }
        }
        self.shown
    }
    pub fn strength(&self, now: Ms, motion: Motion) -> f32 {
        self.shown.map_or(0., |s| {
            ease::part(ease::begun(s.1), now, motion.span(ease::TIP))
        })
    }
}

/// Up to four pinned tooltips; a fifth takes the place of the oldest.
#[derive(Clone, Debug, Default)]
pub struct Pins {
    list: [Option<Tip>; PINS],
    /// Slots, oldest first.
    order: Vec<u8>,
}
impl Pins {
    /// The slot it went to, for `Win::Tip`.
    pub fn pin(&mut self, tip: Tip) -> u8 {
        let free = self.list.iter().position(Option::is_none);
        let slot = free.map_or_else(|| self.order.first().copied().unwrap_or(0), |i| i as u8);
        self.drop(slot);
        self.list[usize::from(slot)] = Some(tip);
        self.order.push(slot);
        slot
    }
    pub fn drop(&mut self, slot: u8) {
        self.order.retain(|s| *s != slot);
        if let Some(p) = self.list.get_mut(usize::from(slot)) {
            *p = None;
        }
    }
    pub fn get(&self, slot: u8) -> Option<&Tip> {
        self.list.get(usize::from(slot))?.as_ref()
    }
    pub fn slots(&self) -> &[u8] {
        &self.order
    }
}

/// Beside the spot: right, left, below, above; top edges level, inside the area
/// and never over the spot. A side that covers one of the surfaces in `free` is
/// taken only if every other side does so too.
pub fn place(spot: Rect, [w, h]: Point, area: Point, free: &[Rect]) -> Point {
    let [x, y, sw, sh] = spot;
    let slide = |v: f32, size: f32, room: f32| v.clamp(0., (room - size).max(0.));
    let (level, along) = (slide(y, h, area[1]), slide(x, w, area[0]));
    let sides = [
        ([x + sw + GAP, level], area[0] - x - sw - GAP - w),
        ([x - GAP - w, level], x - GAP - w),
        ([along, y + sh + GAP], area[1] - y - sh - GAP - h),
        ([along, y - GAP - h], y - GAP - h),
    ];
    let fits = || sides.iter().filter(|s| s.1 >= 0.);
    let clear = |s: &&(Point, f32)| {
        let r = [s.0[0], s.0[1], w, h];
        !free.iter().any(|f| overlap(*f, r))
    };
    // A spot on one of these surfaces, such as a cell of the bar: above all of it.
    let above = || {
        let on = free.iter().find(|f| overlap(**f, spot))?;
        let top = on[1] - GAP - h;
        (top >= 0.).then_some(([along, top], top))
    };
    // At the upper edge, such as the order of the turns: below all of it.
    let below = || {
        let on = free.iter().find(|f| overlap(**f, spot))?;
        let mut top = on[1] + on[3] + GAP;
        for f in free.iter().filter(|f| f[1] >= on[1] + on[3] - 1.) {
            if overlap(*f, [along, top, w, h]) {
                top = f[1] + f[3] + GAP;
            }
        }
        (top + h <= area[1]).then_some(([along, top], top))
    };
    // A knob on the round map or below the portraits: beside all of it, where
    // that is nearer than above it.
    let beside = || {
        let on = free.iter().find(|f| overlap(**f, spot))?;
        let (left, right) = (on[0] - GAP - w, on[0] + on[2] + GAP);
        let ways = [(x - on[0], left), (on[0] + on[2] - x - sw, right)];
        let fits = |at: f32| {
            let r = [at, level, w, h];
            at >= 0. && at + w <= area[0] && !free.iter().any(|f| overlap(*f, r))
        };
        let near = ways.into_iter().filter(|s| fits(s.1));
        let (way, at) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let deep = on[1] < h + GAP && 2. * on[3] > on[2];
        (way <= y - on[1] || deep).then_some(([at, level], 0.))
    };
    if let Some(s) = (fits().find(clear).copied())
        .or_else(beside)
        .or_else(above)
        .or_else(below)
        .or_else(|| fits().next().copied())
    {
        return s.0;
    }
    // Larger than any side: inside the area counts, on the roomiest side.
    let best = sides
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or([0., 0.], |s| s.0);
    [slide(best[0], w, area[0]), slide(best[1], h, area[1])]
}
/// A tooltip and the worn twin beside it, the first one next to the spot.
pub fn place_pair(
    spot: Rect,
    first: Point,
    twin: Point,
    area: Point,
    free: &[Rect],
) -> (Point, Point) {
    let both = [first[0] + GAP + twin[0], first[1].max(twin[1])];
    let at = place(spot, both, area, free);
    if at[0] + both[0] <= spot[0] {
        ([at[0] + twin[0] + GAP, at[1]], at)
    } else {
        (at, [at[0] + first[0] + GAP, at[1]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Option<Id> = Some(Id::Bar(1));
    const B: Option<Id> = Some(Id::Bar(2));
    fn after(delay: Ms) -> Tips {
        Tips {
            delay,
            ..Tips::default()
        }
    }

    #[test]
    fn it_waits_for_the_chosen_delay() {
        for delay in DELAYS {
            let mut t = after(delay);
            t.rest(A, true, 1000);
            if delay > 0 {
                assert_eq!(t.now(1000 + delay - 1), None);
            }
            assert_eq!(t.now(1000 + delay), Some((Id::Bar(1), 1000 + delay)));
        }
    }

    #[test]
    fn the_next_one_comes_at_once_while_it_is_warm() {
        let mut t = after(200);
        t.rest(A, true, 0);
        t.now(200);
        t.rest(B, true, 400);
        assert_eq!(t.now(400), Some((Id::Bar(2), 400)));
        t.rest(None, true, 500);
        assert_eq!(t.now(500), None);
        t.rest(A, true, 800);
        assert!(t.now(800).is_some(), "300 ms later");
        t.rest(None, true, 900);
        t.rest(B, true, 1201);
        assert!(t.now(1201).is_none() && t.now(1401).is_some());
    }

    #[test]
    fn a_press_puts_it_away_until_the_pointer_moves() {
        let mut t = after(200);
        t.rest(A, true, 0);
        t.now(200);
        t.hush();
        t.rest(A, false, 300);
        assert_eq!(t.now(5000), None);
        t.rest(A, true, 5000);
        assert!(t.now(5199).is_none() && t.now(5200).is_some());
    }

    #[test]
    fn after_the_wheel_a_resting_pointer_waits_anew() {
        let mut t = after(200);
        t.rest(A, true, 0);
        t.now(200);
        t.again();
        t.rest(B, false, 300);
        assert!(t.now(499).is_none() && t.now(500).is_some());
    }

    #[test]
    fn beside_the_spot_and_never_over_it() {
        let (size, area) = ([300., 200.], [1000., 700.]);
        let at = |spot: Rect, free: &[Rect]| place(spot, size, area, free);
        assert_eq!(at([100., 50., 46., 46.], &[]), [154., 50.]);
        assert_eq!(at([900., 650., 46., 46.], &[]), [592., 500.]);
        assert_eq!(at([100., 50., 800., 46.], &[]), [100., 104.]);
        assert_eq!(at([100., 600., 800., 46.], &[]), [100., 392.]);
        let right = [[440., 0., 560., 400.]];
        assert_eq!(at([400., 50., 46., 46.], &right), [92., 50.]);
        for i in 0..400 {
            let n = |k: i32| ((i * k) % 97) as f32 / 97.;
            let spot = [n(31) * 954., n(53) * 654., 46., 46.];
            let [x, y] = at(spot, &[]);
            assert!(x >= 0. && y >= 0. && x + 300. <= 1000. && y + 200. <= 700.);
            assert!(!overlap(spot, [x, y, 300., 200.]), "{spot:?}");
        }
        let [x, y] = place([10., 10., 980., 680.], size, area, &[]);
        assert!(x >= 0. && y >= 0. && x + 300. <= 1000. && y + 200. <= 700.);
    }

    #[test]
    fn a_tooltip_stands_beside_the_map_the_portraits_and_the_log() {
        let (map, party) = ([1580., 0., 340., 330.], [10., 170., 110., 560.]);
        let (log, dock) = ([1480., 670., 430., 170.], [240., 900., 1250., 170.]);
        let free = [map, party, log, dock];
        let at = |spot: Rect| place(spot, [380., 110.], [1920., 1080.], &free);
        // The knob that makes the map larger, and one on its left side.
        for spot in [[1860., 170., 34., 34.], [1600., 100., 34., 34.]] {
            assert_eq!(at(spot), [1580. - GAP - 380., spot[1]]);
        }
        // The two below the portraits, whose place is longer than a small company.
        assert_eq!(at([20., 550., 34., 34.]), [120. + GAP, 550.]);
        // A line of the log, a knob in its head, a cell of the bar.
        assert_eq!(at([1490., 740., 400., 24.])[0], 1480. - GAP - 380.);
        assert_eq!(at([1850., 675., 30., 30.])[1], 675. - GAP - 110.);
        assert_eq!(at([700., 920., 46., 46.])[1], 900. - GAP - 110.);
    }

    #[test]
    fn the_worn_twin_stands_on_the_far_side() {
        let area = [1000., 700.];
        let (a, b) = place_pair([100., 0., 46., 46.], [300., 200.], [280., 90.], area, &[]);
        assert_eq!((a, b), ([154., 0.], [462., 0.]));
        let (a, b) = place_pair([900., 0., 46., 46.], [300., 200.], [280., 90.], area, &[]);
        assert_eq!((a, b), ([592., 0.], [304., 0.]));
    }

    #[test]
    fn a_fifth_pin_replaces_the_oldest() {
        let mut p = Pins::default();
        let tip = |n: u8| Tip {
            title: n.to_string(),
            ..Tip::default()
        };
        let slots: Vec<u8> = (0..5).map(|n| p.pin(tip(n))).collect();
        assert_eq!(slots, [0, 1, 2, 3, 0]);
        assert_eq!(p.get(0).map(|t| t.title.as_str()), Some("4"));
        p.drop(2);
        assert_eq!(p.pin(tip(9)), 2);
        assert_eq!(p.pin(tip(9)), 1);
    }

    #[test]
    fn below_the_order_of_the_turns_and_never_over_it() {
        let (strip, target) = ([330., 0., 1260., 104.], [770., 104., 380., 72.]);
        for x in (340..1500).step_by(70) {
            let spot = [x as f32, 10., 62., 86.];
            for h in [120., 300., 600.] {
                let at = place(spot, [384., h], [1920., 1080.], &[strip, target]);
                let r = [at[0], at[1], 384., h];
                assert!(!overlap(r, strip) && !overlap(r, target), "{x}: {r:?}");
            }
        }
    }
}
