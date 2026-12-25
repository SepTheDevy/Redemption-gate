//! The windows: which are open, in what order, on which page, where, and whom
//! they show. Places are design pixels.
use super::super::party::Person;
use super::{
    ease::{CLOSE, Motion, OPEN, RISE, mix, part, soft},
    gesture::Ms,
    spot::{Point, Rect},
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Win {
    Character,
    Party,
    Trade,
    Journal,
    Map,
    Loot,
    Storage,
    Examine,
    /// A pinned tooltip.
    Tip(u8),
}
/// Pages of `Win::Character`.
pub const BAG: u8 = 0;
pub const SHEET: u8 = 1;
pub const POWERS: u8 = 2;
pub const MOVES: u8 = 3;
pub const DEFENSES: u8 = 4;

/// Left of the windows stands the party column, below them the bottom group,
/// above them the turn strip.
const LEFT: f32 = 136.;
const TOP: f32 = 128.;
const FOOT: f32 = 206.;
const EDGE: f32 = 16.;
/// Width of a small window with seven columns, their scroll bar and the edges.
const GRID: f32 = 416.;

impl Win {
    pub const NAMED: [Self; 8] = [
        Self::Character,
        Self::Party,
        Self::Trade,
        Self::Journal,
        Self::Map,
        Self::Loot,
        Self::Storage,
        Self::Examine,
    ];
    /// The large ones share one place.
    pub fn large(self) -> bool {
        matches!(
            self,
            Self::Character | Self::Party | Self::Trade | Self::Journal | Self::Map
        )
    }
    /// The smallest size, for windows that hold a grid and can be resized.
    pub fn least(self) -> Option<Point> {
        matches!(self, Self::Loot | Self::Storage).then_some([266., 244.])
    }
    /// The name its place is kept under. Pinned tooltips are not kept.
    pub fn name(self) -> Option<&'static str> {
        Some(match self {
            Self::Character => "character",
            Self::Party => "party",
            Self::Trade => "trade",
            Self::Journal => "journal",
            Self::Map => "map",
            Self::Loot => "loot",
            Self::Storage => "storage",
            Self::Examine => "examine",
            Self::Tip(_) => return None,
        })
    }
    /// Where it opens for the first time. The start places leave the party
    /// column, the bottom group and the turn strip free.
    pub fn start(self, [w, h]: Point) -> Rect {
        let top = TOP.min((h - FOOT - 480.).max(EDGE));
        let high = |most: f32| most.min(h - top - FOOT).max(240.);
        let wide = |most: f32| most.min(w - LEFT - EDGE).max(320.);
        let beside = (LEFT + 1040. + 24.).min(w - GRID - EDGE);
        match self {
            Self::Character | Self::Journal => [LEFT, top, wide(1040.), high(734.)],
            Self::Party => [LEFT, top, wide(4. * 385. + 60.), high(734.)],
            Self::Trade | Self::Map => [LEFT, top, wide(f32::MAX), high(734.)],
            Self::Loot => [beside, top, GRID, 344.],
            // Below the loot if that leaves the bottom group free.
            Self::Storage if top + 754. <= h - FOOT + EDGE => [beside, top + 360., GRID, 394.],
            Self::Storage => [beside - 40., top + 40., GRID, 394.],
            Self::Examine => {
                let y = top + 160.;
                let high = (h - FOOT - y).clamp(240., 460.);
                [w - 380. - EDGE, y, 380., high]
            }
            Self::Tip(n) => [w - 440. - EDGE, top + 40. * f32::from(n), 440., 240.],
        }
    }
}

/// Moves and, if it must, shrinks a window until it lies inside the area.
pub fn pull([x, y, w, h]: Rect, [aw, ah]: Point) -> Rect {
    let (w, h) = (w.min(aw), h.min(ah));
    [x.clamp(0., aw - w), y.clamp(0., ah - h), w, h]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub win: Win,
    pub page: u8,
    /// Set when it shows somebody else than the others do.
    pub person: Option<Person>,
    pub born: Ms,
    /// When it began to close. From then on it gets no input.
    pub dies: Option<Ms>,
}
impl Window {
    /// Strength of its colours and how far it still has to rise.
    pub fn look(&self, now: Ms, motion: Motion) -> (f32, f32) {
        let open = soft(part(self.born, now, motion.span(OPEN)));
        let gone = self.dies.map_or(0., |d| part(d, now, motion.span(CLOSE)));
        (open * (1. - gone), mix(RISE, 0., open))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Windows {
    /// Back to front. A large window always lies behind the small ones, so none
    /// of them can get lost behind it.
    list: Vec<Window>,
    /// Places the player chose, as chosen: a small screen only pulls the shown
    /// place in, and the old one returns with the old size.
    kept: Vec<(Win, Rect)>,
    pub area: Point,
    /// Whom the windows show. Never changes who acts; `None` is the acting one.
    pub viewed: Option<Person>,
}
impl Windows {
    /// All that are drawn, back to front, closing ones included.
    pub fn drawn(&self) -> &[Window] {
        &self.list
    }
    pub fn get(&self, win: Win) -> Option<&Window> {
        self.list.iter().find(|w| w.win == win && w.dies.is_none())
    }
    pub fn open(&self, win: Win) -> bool {
        self.get(win).is_some()
    }
    pub fn any(&self) -> bool {
        self.list.iter().any(|w| w.dies.is_none())
    }
    /// The one that gets keys and Esc.
    pub fn front(&self) -> Option<Win> {
        let front = self.list.iter().rev().find(|w| w.dies.is_none());
        front.map(|w| w.win)
    }
    /// Whether a good part of it lies below another window. Two windows side by
    /// side are both in use, whichever was touched last.
    pub fn covered(&self, win: Win) -> bool {
        let Some(at) = self.list.iter().position(|w| w.win == win) else {
            return false;
        };
        let [x, y, w, h] = self.place(win);
        let below = |over: &Window| {
            let [a, b, c, d] = self.place(over.win);
            let wide = (x + w).min(a + c) - x.max(a);
            let high = (y + h).min(b + d) - y.max(b);
            wide > 0. && high > 0. && wide * high > w * h * 0.1
        };
        let above = self.list[at + 1..].iter();
        above.filter(|w| w.dies.is_none()).any(below)
    }
    pub fn place(&self, win: Win) -> Rect {
        pull(
            self.chosen(win).unwrap_or_else(|| win.start(self.area)),
            self.area,
        )
    }
    /// The place the player chose, as chosen.
    pub fn chosen(&self, win: Win) -> Option<Rect> {
        self.kept.iter().find(|(w, _)| *w == win).map(|(_, r)| *r)
    }
    /// Back to what was chosen before, or to the start place.
    pub fn unput(&mut self, win: Win, before: Option<Rect>) {
        match before {
            Some(place) => self.put(win, place),
            None => self.kept.retain(|(w, _)| *w != win),
        }
    }
    pub fn put(&mut self, win: Win, place: Rect) {
        if !place.iter().all(|n| n.is_finite()) {
            return;
        }
        match self.kept.iter_mut().find(|(w, _)| *w == win) {
            Some((_, r)) => *r = place,
            None => self.kept.push((win, place)),
        }
    }
    pub fn show(&mut self, win: Win, page: u8, now: Ms) {
        let mut born = now;
        if win.large() {
            // The new one takes the place of the old one in the same picture.
            self.list.retain(|w| {
                let other = w.win.large() && w.win != win;
                if other && w.dies.is_none() {
                    born = w.born;
                }
                !other
            });
        }
        if let Some(w) = self.list.iter_mut().find(|w| w.win == win) {
            w.page = page;
            if let Some(died) = w.dies.take() {
                // It comes back from as far as it had faded, without a flash.
                let left = soft(part(w.born, now, OPEN)) * (1. - part(died, now, CLOSE));
                let past = (1. - (1. - left).cbrt()) * OPEN as f32;
                w.born = now.saturating_sub(past as Ms);
            }
        } else {
            self.list.push(Window {
                win,
                page,
                person: None,
                born,
                dies: None,
            });
        }
        self.raise(win);
    }
    pub fn raise(&mut self, win: Win) {
        if let Some(i) = self.list.iter().position(|w| w.win == win) {
            let w = self.list.remove(i);
            let at = if win.large() { 0 } else { self.list.len() };
            self.list.insert(at, w);
        }
    }
    /// Closed: open. On another page: go there. On this page: close.
    pub fn toggle(&mut self, win: Win, page: u8, now: Ms) {
        if self.get(win).is_some_and(|w| w.page == page) {
            self.close(win, now);
        } else {
            self.show(win, page, now);
        }
    }
    pub fn turn(&mut self, win: Win, page: u8) {
        if let Some(w) = self.list.iter_mut().find(|w| w.win == win) {
            w.page = page;
        }
    }
    /// Shows somebody in this window only. `None` follows the others again.
    pub fn show_person(&mut self, win: Win, person: Option<Person>) {
        if let Some(w) = self.list.iter_mut().find(|w| w.win == win) {
            w.person = person;
        }
    }
    pub fn close(&mut self, win: Win, now: Ms) -> bool {
        match self
            .list
            .iter_mut()
            .find(|w| w.win == win && w.dies.is_none())
        {
            Some(w) => {
                w.dies = Some(now);
                true
            }
            None => false,
        }
    }
    pub fn close_front(&mut self, now: Ms) -> Option<Win> {
        let win = self.front()?;
        self.close(win, now);
        Some(win)
    }
    /// Forgets windows whose closing is over. With the
    /// last one ends the look at somebody else.
    pub fn tick(&mut self, now: Ms, motion: Motion) {
        let span = motion.span(CLOSE);
        self.list
            .retain(|w| w.dies.is_none_or(|d| part(d, now, span) < 1.));
        if self.list.iter().all(|w| matches!(w.win, Win::Tip(_))) {
            self.viewed = None;
        }
    }
    /// Whom this window shows, if not the acting one.
    pub fn person(&self, win: Win) -> Option<Person> {
        self.get(win).and_then(|w| w.person).or(self.viewed)
    }
    /// The world goes on behind windows, except in a fight or if the player
    /// wants it to wait. A pinned tooltip never stops it.
    pub fn world_runs(&self, fight: bool, pause: bool) -> bool {
        let open = |w: &Window| w.dies.is_none() && !matches!(w.win, Win::Tip(_));
        !(fight || pause) || !self.list.iter().any(open)
    }
    /// Chosen places by name, for interface.json.
    pub fn places(&self) -> BTreeMap<String, Rect> {
        let named = |(w, r): &(Win, Rect)| Some((w.name()?.to_owned(), *r));
        self.kept.iter().filter_map(named).collect()
    }
    pub fn restore(&mut self, places: &BTreeMap<String, Rect>) {
        for win in Win::NAMED {
            if let Some(r) = win.name().and_then(|n| places.get(n))
                && r[2] >= 100.
                && r[3] >= 100.
            {
                self.put(win, *r);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(area: Point) -> Windows {
        Windows {
            area,
            ..Windows::default()
        }
    }
    const FULL: Point = [1920., 1080.];
    const M: Motion = Motion { less: false };

    #[test]
    fn a_key_opens_turns_and_closes() {
        let mut w = at(FULL);
        w.toggle(Win::Character, BAG, 0);
        w.toggle(Win::Character, POWERS, 500);
        assert_eq!(w.get(Win::Character).map(|w| w.page), Some(POWERS));
        assert_eq!(w.get(Win::Character).map(|w| w.born), Some(0));
        w.toggle(Win::Character, POWERS, 600);
        assert!(!w.open(Win::Character) && w.drawn().len() == 1);
        w.tick(699, M);
        assert_eq!(w.drawn().len(), 1);
        w.tick(700, M);
        assert!(w.drawn().is_empty());
    }

    #[test]
    fn large_ones_replace_each_other_and_small_ones_stay_in_front() {
        let mut w = at(FULL);
        w.show(Win::Loot, 0, 0);
        w.show(Win::Character, BAG, 0);
        w.show(Win::Storage, 0, 0);
        w.show(Win::Map, 0, 500);
        let order = |w: &Windows| w.drawn().iter().map(|w| w.win).collect::<Vec<_>>();
        assert_eq!(order(&w), [Win::Map, Win::Loot, Win::Storage]);
        assert_eq!(
            w.get(Win::Map).unwrap().look(500, M),
            (1., 0.),
            "no flicker"
        );
        w.raise(Win::Loot);
        w.raise(Win::Map);
        assert_eq!(order(&w), [Win::Map, Win::Storage, Win::Loot]);
        let mut closed = vec![];
        while let Some(win) = w.close_front(600) {
            closed.push(win);
        }
        assert_eq!(closed, [Win::Loot, Win::Storage, Win::Map]);
    }

    #[test]
    fn opening_and_closing_fade() {
        let mut w = at(FULL);
        w.show(Win::Loot, 0, 0);
        assert_eq!(w.drawn()[0].look(0, M), (0., RISE));
        assert_eq!(w.drawn()[0].look(0, Motion { less: true }), (1., 0.));
        w.close(Win::Loot, 200);
        assert_eq!(w.drawn()[0].look(250, M), (0.5, 0.));
        w.show(Win::Loot, 0, 260);
        assert!(w.open(Win::Loot), "reopened while it was closing");
        let alpha = w.drawn()[0].look(260, M).0;
        assert!((0.35..0.45).contains(&alpha), "no flash: {alpha}");
        w.close(Win::Loot, 400);
        w.tick(400, Motion { less: true });
        assert!(w.drawn().is_empty());
    }

    #[test]
    fn start_places_leave_the_fixed_parts_free() {
        for area in [
            FULL,
            [1920., 1200.],
            [1600., 900.],
            [2100., 900.],
            [3200., 900.],
        ] {
            for win in Win::NAMED {
                let [x, y, w, h] = win.start(area);
                let r = pull([x, y, w, h], area);
                assert_eq!(r, [x, y, w, h], "{win:?} fits into {area:?}");
                assert!(x >= LEFT, "{win:?} {area:?}");
                assert!(y >= 118., "{win:?} {area:?}");
                assert!(y + h <= area[1] - 190., "{win:?} {area:?}");
            }
        }
        let [x, .., w, h] = Win::Character.start(FULL);
        assert_eq!((x, w, h), (136., 1040., 734.));
    }

    #[test]
    fn chosen_places_survive_a_small_screen_and_a_file() {
        let mut w = at(FULL);
        w.put(Win::Loot, [1400., 600., 416., 344.]);
        w.area = [960., 600.];
        assert_eq!(w.place(Win::Loot), [544., 256., 416., 344.]);
        w.area = FULL;
        assert_eq!(w.place(Win::Loot), [1400., 600., 416., 344.]);
        let before = w.chosen(Win::Loot);
        w.put(Win::Loot, [0., 0., 416., 344.]);
        w.unput(Win::Loot, before);
        assert_eq!(w.place(Win::Loot), [1400., 600., 416., 344.]);
        w.put(Win::Map, [0., 0., 900., 600.]);
        w.unput(Win::Map, None);
        assert_eq!(w.chosen(Win::Map), None);
        w.put(Win::Tip(0), [1., 2., 300., 300.]);
        w.put(Win::Map, [f32::NAN, 0., 1., 1.]);
        let mut file = w.places();
        assert_eq!(file.len(), 1);
        file.insert("party".into(), [0., 0., 0., 0.]);
        let mut again = at(FULL);
        again.restore(&file);
        assert_eq!(again.place(Win::Loot), w.place(Win::Loot));
        assert_eq!(again.place(Win::Party), Win::Party.start(FULL));
    }

    #[test]
    fn the_world_waits_only_when_it_should() {
        let mut w = at(FULL);
        assert!(w.world_runs(true, true));
        w.show(Win::Tip(0), 0, 0);
        assert!(w.world_runs(true, true));
        w.show(Win::Loot, 0, 0);
        assert!(w.world_runs(false, false));
        assert!(!w.world_runs(true, false) && !w.world_runs(false, true));
        w.close(Win::Loot, 9);
        assert!(w.world_runs(true, false));
    }
}
