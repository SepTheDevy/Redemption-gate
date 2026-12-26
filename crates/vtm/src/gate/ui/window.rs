//! The windows: which are open, in what order, on which page, where, and whom
//! they show. Places are design pixels.
use super::super::party::Person;
use super::{
    ease::{CLOSE, Motion, OPEN, RISE, begun, mix, part, soft},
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
    /// What is known about a creature, by its number.
    Foe(u8),
    Settings,
    Saves,
    /// The keys and the rules, to look up.
    Help,
    /// The menu of a running game.
    Pause,
    /// A defeat or the end of a chapter.
    End,
    /// A pinned tooltip.
    Tip(u8),
}
/// Pages of `Win::Character`.
pub const BAG: u8 = 0;
pub const SHEET: u8 = 1;
pub const POWERS: u8 = 2;
pub const MOVES: u8 = 3;
pub const DEFENSES: u8 = 4;
/// Pages of `Win::Journal`.
pub const GOALS: u8 = 0;
pub const PEOPLE: u8 = 1;
pub const CLUES: u8 = 2;
pub const LOG: u8 = 3;
/// Pages of `Win::Settings`.
pub const PICTURE: u8 = 0;
pub const INTERFACE: u8 = 1;
pub const CONTROLS: u8 = 2;
pub const SOUND: u8 = 3;
pub const GAME: u8 = 4;

/// Left of the windows stands the party column, below them the bottom group,
/// above them the turn strip.
const LEFT: f32 = 152.;
const TOP: f32 = 128.;
pub const FOOT: f32 = 206.;
const EDGE: f32 = 16.;
/// Half the width of the hotbar. Only it rises with more rows, what stands
/// beside it in the bottom group stays.
const HALF_BAR: f32 = 438.;
/// The lines above the hotbar end here, so much lower stands what is beside it.
const GROUP: f32 = 60.;
/// How far a small window steps aside when another one has its place.
const STEP: f32 = 48.;
/// How far the seal of a menu stands above its frame.
const SEAL: f32 = 40.;
/// The map and the log at the right edge, which a creature leaves free.
const MAPS: f32 = 420. + EDGE;
/// The height most windows are made for.
const HIGH: f32 = 736.;
/// The height every page still works at.
const LEAST: f32 = 480.;
/// A lower picture has no room for that above the hotbar. There a window takes
/// the whole height, and the hotbar lies behind it until it closes.
const LOW: f32 = LEAST + FOOT + EDGE;
/// Between the two frames of a window that has a second one.
pub const WING_GAP: f32 = 18.;

/// How far the fixed parts stand inwards from both edges of a very wide
/// picture. The windows open between them there, see `screen::place::lay`.
pub fn inset([w, h]: Point) -> f32 {
    ((w - h * 2.4) / 2.).max(0.).round()
}
/// Whether something from `x` on, so `wide`, reaches over the hotbar.
fn over_bar(area: Point, x: f32, wide: f32) -> bool {
    let middle = area[0] / 2.;
    x < middle + HALF_BAR && x + wide > middle - HALF_BAR
}
/// The top of a window and the room it has below that, when the hotbar stands
/// `higher` than with its two rows. The window goes up from its `usual` top
/// first and gets lower then. `least` it keeps, and rather hides a row.
pub fn above_bar(h: f32, higher: f32, usual: f32, high: f32, least: f32) -> (f32, f32) {
    let room = h - usual - FOOT;
    if higher <= 0. {
        return (usual, room);
    }
    let foot = h - FOOT - higher;
    let top = usual
        .min((foot - high).max(TOP))
        .min((foot - least).max(EDGE));
    (top, (foot - top).max(room.min(least)))
}

impl Win {
    pub const NAMED: [Self; 11] = [
        Self::Character,
        Self::Party,
        Self::Trade,
        Self::Journal,
        Self::Map,
        Self::Loot,
        Self::Storage,
        Self::Examine,
        Self::Settings,
        Self::Saves,
        Self::Help,
    ];
    /// The large ones share one place.
    pub fn large(self) -> bool {
        matches!(
            self,
            Self::Character
                | Self::Party
                | Self::Trade
                | Self::Journal
                | Self::Map
                | Self::Settings
                | Self::Saves
                | Self::Pause
                | Self::End
        )
    }
    /// The world waits while it is open, in a fight or not.
    pub fn halts(self) -> bool {
        matches!(self, Self::Settings | Self::Saves | Self::Pause | Self::End)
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
            Self::Settings => "settings",
            Self::Saves => "saves",
            Self::Help => "help",
            Self::Foe(_) | Self::Pause | Self::End | Self::Tip(_) => return None,
        })
    }
    /// Where it opens for the first time. The start places leave the party
    /// column, the bottom group and the turn strip free.
    pub fn start(self, area: Point) -> Rect {
        self.start_above(area, 0.)
    }
    /// The same over a hotbar that stands `higher` than with its two rows.
    pub fn start_above(self, [w, h]: Point, higher: f32) -> Rect {
        let inset = inset([w, h]);
        let [x, y, wide, high] = self.start_between([w - 2. * inset, h], higher);
        [x + inset, y, wide, high]
    }
    fn start_between(self, area: Point, higher: f32) -> Rect {
        let h = area[1];
        // A creature is looked at while the fight goes on beside it.
        if h < LOW && matches!(self, Self::Foe(_)) {
            return self.start_at(area, EDGE, h - EDGE - FOOT + GROUP);
        } else if h < LOW {
            return self.start_at(area, EDGE, h - 2. * EDGE);
        }
        let usual = (h - HIGH - 252.).max(TOP).min((h - FOOT - LEAST).max(EDGE));
        let r = self.start_at(area, usual, h - usual - FOOT);
        // What holds the game still may hide the hotbar, and a trader has none.
        let apart = matches!(self, Self::Pause | Self::End | Self::Tip(_) | Self::Trade);
        if higher <= 0. || apart || !over_bar(area, r[0], r[2]) {
            return r;
        }
        let (top, room) = above_bar(h, higher, usual, HIGH, LEAST);
        self.start_at(area, top, room)
    }
    fn start_at(self, [w, h]: Point, top: f32, room: f32) -> Rect {
        let high = |most: f32| most.min(room).max(240.);
        let wide = |most: f32| most.min(w - LEFT - EDGE).max(320.);
        let right = |wide: f32| w - wide - EDGE;
        // Beside the character window, so that both are in use together.
        let beside = |wide: f32| (LEFT + 1120. + 24.).min(right(wide));
        let middle = |wide: f32| ((w - wide) / 2.).max(0.);
        match self {
            // What holds the game still has a low picture for itself.
            Self::Settings | Self::Saves if h < LOW => {
                let wide = (w - 2. * EDGE).min(1280.);
                [middle(wide), EDGE, wide, (h - 2. * EDGE).max(240.)]
            }
            Self::Character | Self::Journal => [LEFT, top, wide(1120.), high(HIGH)],
            Self::Party => [LEFT, top, wide(1744.), high(HIGH)],
            // The party and the hotbar are away while a trader speaks. The
            // window has the whole picture, less the stud on its upper edge.
            Self::Trade => {
                let wide = (w - 2. * EDGE).clamp(320., 1320.);
                let high = (h - 3. * EDGE).clamp(240., 840.);
                [middle(wide), (h - high) / 2. + EDGE / 2., wide, high]
            }
            Self::Map => [LEFT, top, wide(f32::MAX), high(HIGH)],
            Self::Loot => [beside(406.), top, 406., high(HIGH)],
            Self::Storage => [beside(506.), top, 506., high(HIGH)],
            Self::Examine => {
                // Beside the bag, a little narrower if need be. In a small
                // picture over the figure, so that the grid stays free.
                let free = w - EDGE - (LEFT + 1120. + 24.);
                if free >= 560. {
                    let wide = free.min(640.);
                    [right(wide), top, wide, high(HIGH)]
                } else {
                    let wide = (wide(1120.) - 440.).clamp(440., 640.);
                    [LEFT, top, wide, high(HIGH)]
                }
            }
            Self::Foe(n) => {
                let by = 28. * f32::from(n % 5);
                // Left of the map, the goal and the log, if there is room.
                let free = right(420.) - MAPS;
                [
                    if free >= LEFT { free } else { right(420.) } - by,
                    top + by,
                    420.,
                    (high(HIGH) - by).max(240.),
                ]
            }
            Self::Settings | Self::Saves => {
                let wide = wide(1280.);
                [middle(wide).max(LEFT), top, wide, high(HIGH)]
            }
            Self::Help => [LEFT, top, wide(1040.), high(HIGH)],
            Self::Pause => [middle(680.), top + 20., 680., 668.],
            Self::End => [middle(960.), (top - 60.).max(EDGE), 960., 648.],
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
    /// How many steps it stands aside, so that no title bar hides another.
    pub aside: u8,
    /// It stands over the map and the log, as another window has its place.
    pub far: bool,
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
    /// Where windows whose size follows what they hold ask to open, with the
    /// width of their second frame.
    wanted: Vec<(Win, Rect, f32)>,
    /// When the last one came or went.
    turned: Ms,
    pub area: Point,
    /// How much higher the hotbar stands than with its two rows.
    pub higher: f32,
    /// Whom the windows show. Never changes who acts; `None` is the acting one.
    pub viewed: Option<Person>,
}
impl Windows {
    /// All that are drawn, back to front, closing ones included.
    pub fn drawn(&self) -> &[Window] {
        &self.list
    }
    /// Whatever was said before this moment was said about something else.
    pub fn turned(&self) -> Ms {
        self.turned
    }
    /// The player shut a window. One that shuts itself, as an empty chest does,
    /// leaves the word about it standing.
    pub fn shut_by_hand(&mut self, now: Ms) {
        self.turned = now;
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
    /// The one in front whose page gets keys: a kept tooltip has none.
    pub fn page(&self) -> Option<Win> {
        let mut open = self.list.iter().rev().filter(|w| w.dies.is_none());
        open.find(|w| !matches!(w.win, Win::Tip(_))).map(|w| w.win)
    }
    /// Whether an open window holds the game still.
    pub fn halted(&self) -> bool {
        let mut open = self.list.iter().filter(|w| w.dies.is_none());
        open.any(|w| w.win.halts())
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
    /// How strongly a window lies over this `share` of a place of the screen:
    /// 0 for none, 1 for one that stands there. What would only be half seen
    /// below it goes away with the same strength.
    pub fn over(&self, [x, y, w, h]: Rect, share: f32, now: Ms, motion: Motion) -> f32 {
        let hides = |[a, b, c, d]: Rect| {
            let wide = (x + w).min(a + c) - x.max(a);
            let high = (y + h).min(b + d) - y.max(b);
            wide > 0. && high > 0. && wide * high > w * h * share
        };
        let mut most = 0f32;
        for o in &self.list {
            let (main, wing) = self.frames(o.win);
            // The seal of a menu stands above its frame.
            let seal = if matches!(o.win, Win::Pause | Win::End) {
                [main[0], main[1] - SEAL, main[2], main[3] + SEAL]
            } else {
                main
            };
            if hides(seal) || wing.is_some_and(hides) {
                most = most.max(o.look(now, motion).0);
            }
        }
        most
    }
    pub fn place(&self, win: Win) -> Rect {
        let own = self.list.iter().find(|w| w.win == win);
        let (aside, far) = own.map_or((0, false), |w| (w.aside, w.far));
        let start = || self.beside(win, aside, far);
        let mut r = self.chosen(win).unwrap_or_else(start);
        // What cannot be resized keeps the asked size where the player put it.
        if win.least().is_none()
            && let Some((_, asked, _)) = self.wanted(win)
        {
            [r[2], r[3]] = [asked[2], asked[3]];
        }
        pull(r, self.area)
    }
    /// A window says where it would like to open. `wing` is the width of a
    /// second frame at its right, or 0. A place the player chose still wins.
    pub fn want(&mut self, win: Win, start: Rect, wing: f32) {
        match self.wanted.iter_mut().find(|w| w.0 == win) {
            Some(w) => *w = (win, start, wing),
            None => self.wanted.push((win, start, wing)),
        }
    }
    fn wanted(&self, win: Win) -> Option<(Win, Rect, f32)> {
        self.wanted.iter().copied().find(|w| w.0 == win)
    }
    /// The frame of a window and, if it has one, its second frame.
    pub fn frames(&self, win: Win) -> (Rect, Option<Rect>) {
        let [x, y, w, h] = self.place(win);
        let wing = self.wanted(win).map_or(0., |w| w.2);
        if wing <= 0. {
            return ([x, y, w, h], None);
        }
        let wing = wing.min((w - WING_GAP) / 2.);
        let main = [x, y, w - wing - WING_GAP, h];
        (main, Some([x + w - wing, y, wing, h]))
    }
    /// Its start place, so many steps lower and to the side.
    fn beside(&self, win: Win, steps: u8, far: bool) -> Rect {
        let start = self.wanted(win).map(|w| w.1);
        let [x, y, w, h] = start.unwrap_or_else(|| win.start_above(self.area, self.higher));
        let x = if far { x + MAPS } else { x };
        if steps == 0 {
            return [x, y, w, h];
        }
        let by = STEP * f32::from(steps);
        let right = x + by + w <= self.area[0] - EDGE;
        let x = if right { x + by } else { x - by };
        let over = over_bar(self.area, x, w);
        let foot = FOOT + if over { self.higher } else { 0. };
        let most = (self.area[1] - foot - y - by).max(240.);
        [x, y + by, w, h.min(most)]
    }
    /// Whether a creature covers less of the other windows over the map and the
    /// log than beside them.
    fn far(&self, win: Win) -> bool {
        let hides = |far: bool| {
            let [x, y, w, h] = self.beside(win, 0, far);
            let other = |o: &&Window| {
                o.win != win && o.dies.is_none() && !matches!(o.win, Win::Tip(_) | Win::Foe(_))
            };
            let lost = |o: &Window| {
                let [a, b, c, d] = self.place(o.win);
                let wide = (x + w).min(a + c) - x.max(a);
                let high = (y + h).min(b + d) - y.max(b);
                wide.max(0.) * high.max(0.)
            };
            self.list.iter().filter(other).map(lost).sum::<f32>()
        };
        let room = self.beside(win, 0, true);
        matches!(win, Win::Foe(_))
            && room[0] + room[2] <= self.area[0]
            && hides(true) < hides(false)
    }
    /// The first step on which it leaves the title bars of the others free.
    fn steps(&self, win: Win, far: bool) -> u8 {
        if win.large() || matches!(win, Win::Tip(_)) || self.chosen(win).is_some() {
            return 0;
        }
        let hides = |steps: u8| {
            let [x, y, w, _] = self.beside(win, steps, far);
            let others = self.list.iter().filter(|o| {
                let small = !o.win.large() && !matches!(o.win, Win::Tip(_));
                o.win != win && o.dies.is_none() && small
            });
            others.map(|o| self.place(o.win)).any(|[a, b, c, _]| {
                let wide = (x + w).min(a + c) - x.max(a);
                (b - y).abs() < STEP && wide > c / 2.
            })
        };
        (0..4).find(|n| !hides(*n)).unwrap_or(0)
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
        let mut born = begun(now);
        if self.get(win).is_none_or(|w| w.page != page) {
            self.turned = now;
        }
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
            let far = self.far(win);
            let aside = self.steps(win, far);
            self.list.push(Window {
                win,
                page,
                person: None,
                born,
                dies: None,
                aside,
                far,
            });
        }
        self.raise(win);
    }
    pub fn raise(&mut self, win: Win) {
        if let Some(i) = self.list.iter().position(|w| w.win == win) {
            let w = self.list.remove(i);
            let back = win.large() && !win.halts();
            let at = if back { 0 } else { self.list.len() };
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
        let stops = |w: &Window| {
            let own = !matches!(w.win, Win::Tip(_)) && (fight || pause);
            w.dies.is_none() && (own || w.win.halts())
        };
        !self.list.iter().any(stops)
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

    /// Large letters on a small screen: these two take all of it.
    #[test]
    fn what_holds_the_game_still_uses_a_low_screen_whole() {
        for area in [[640., 360.], [853., 480.]] {
            for win in [Win::Settings, Win::Saves] {
                let [x, y, w, h] = win.start(area);
                assert_eq!([x, y], [EDGE, EDGE]);
                assert_eq!([w, h], [area[0] - 2. * EDGE, area[1] - 2. * EDGE]);
            }
        }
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
        let mut late = at(FULL);
        late.show(Win::Loot, 0, 5000);
        let first = late.drawn()[0].look(5000, M).0;
        assert!(first > 0.25, "nothing in the first picture: {first}");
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
            [2580., 1080.],
        ] {
            for win in Win::NAMED {
                let [x, y, w, h] = win.start(area);
                let r = pull([x, y, w, h], area);
                assert_eq!(r, [x, y, w, h], "{win:?} fits into {area:?}");
                if win == Win::Trade {
                    continue;
                }
                let edge = inset(area);
                assert!(x >= edge + LEFT, "{win:?} {area:?}");
                assert!(x + w <= area[0] - edge - EDGE, "{win:?} {area:?}");
                assert!(y >= 118., "{win:?} {area:?}");
                assert!(y + h <= area[1] - 190., "{win:?} {area:?}");
            }
        }
        let [x, .., w, h] = Win::Character.start(FULL);
        assert_eq!((x, w, h), (152., 1120., 736.));
    }

    /// A full HD screen at 200 % has 540 points of height. A window takes all of
    /// it, only a foe leaves the hotbar free, for the fight.
    #[test]
    fn a_low_picture_belongs_to_the_open_window() {
        for higher in [0., 108.] {
            for win in Win::NAMED.into_iter().filter(|w| *w != Win::Trade) {
                let r = win.start_above([960., 540.], higher);
                assert_eq!(pull(r, [960., 540.]), r, "{win:?}");
                assert_eq!((r[1], r[3]), (16., 508.), "{win:?} {higher}");
            }
            assert_eq!(Win::Foe(0).start_above([960., 540.], higher)[3], 378.);
        }
    }

    /// With three and four rows no window opens over the hotbar, as long as it
    /// keeps the height its page needs.
    #[test]
    fn a_higher_hotbar_stays_free_too() {
        for area in [FULL, [1920., 1200.], [1600., 900.], [2100., 900.]] {
            for higher in [0., 54., 108.] {
                let foot = area[1] - FOOT - higher;
                for win in Win::NAMED.into_iter().filter(|w| *w != Win::Trade) {
                    let two = win.start(area);
                    let r = win.start_above(area, higher);
                    assert_eq!((r[0], r[2]), (two[0], two[2]), "{win:?} {area:?}");
                    assert!(r[1] >= 64. && r[1] <= two[1], "{win:?} {area:?} {r:?}");
                    assert!(r[3] >= two[3].min(480.), "{win:?} {area:?} {r:?}");
                    let free = !over_bar(area, r[0], r[2]) || r[1] + r[3] <= foot;
                    assert!(free, "{win:?} {area:?} {higher}: {r:?}");
                }
            }
        }
        // A trader's window stands in the middle, as nothing else is there.
        let [x, y, w, h] = Win::Trade.start([960., 540.]);
        assert_eq!([x, w, y + h], [16., 928., 524.]);
        assert!(y >= 24. && h >= 480.);
        // There is room above: it goes up and stays as high as it was.
        let r = Win::Character.start_above([1920., 1200.], 108.);
        assert_eq!((r[1], r[3]), (150., 736.));
        // In a low picture the page goes before the row.
        let low = Win::Character.start_above([1280., 720.], 72.);
        assert_eq!((low[1], low[3]), (16., 480.));
        // Beside the hotbar nothing changes, and where a menu lies it may.
        for win in [Win::Pause, Win::End, Win::Trade] {
            assert_eq!(win.start_above(FULL, 108.), win.start(FULL), "{win:?}");
        }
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
        for win in [Win::Settings, Win::Saves, Win::Pause, Win::End] {
            w.show(win, 0, 20);
            assert!(!w.world_runs(false, false), "{win:?}");
            w.close(win, 30);
            assert!(w.world_runs(false, false), "{win:?}");
        }
    }

    /// What is known about a creature is read beside the map and the log. With
    /// the bag open it stands beside the bag.
    #[test]
    fn a_creature_leaves_the_map_or_the_bag_free() {
        for area in [FULL, [1920., 1200.], [1600., 900.]] {
            let mut w = at(area);
            w.show(Win::Foe(0), 0, 0);
            let [x, _, wide, _] = w.place(Win::Foe(0));
            assert!(x + wide <= area[0] - 436. && x >= LEFT, "{area:?}: {x}");
        }
        let mut w = at(FULL);
        w.show(Win::Character, BAG, 0);
        w.show(Win::Foe(0), 0, 0);
        assert!(w.place(Win::Foe(0))[0] > 152. + 1120.);
        assert!(!w.covered(Win::Character));
    }

    /// Large letters on a small picture leave little height. A window has at
    /// least what its page needs then, and the hotbar gives way.
    #[test]
    fn no_window_opens_lower_than_its_page_needs() {
        for h in [540., 600., 640., 675., 700., 702., 720., 900.] {
            let area = [h * 16. / 9., h];
            for (win, higher) in Win::NAMED.into_iter().flat_map(|w| [(w, 0.), (w, 108.)]) {
                let r = win.start_above(area, higher);
                assert_eq!(pull(r, area), r, "{win:?} at {area:?}");
                assert!(r[3] >= LEAST, "{win:?} at {area:?}: {r:?}");
            }
            let [_, y, _, high] = Win::Foe(0).start(area);
            assert!(high >= 370. && y + high <= h - 140., "{area:?}: {high}");
        }
    }

    /// The seal of a menu and the edge of a window hide a plate behind them.
    #[test]
    fn a_window_tells_what_lies_below_it() {
        let mut w = at(FULL);
        let plate = [770., 100., 380., 72.];
        assert_eq!(w.over(plate, 0.1, 0, M), 0.);
        w.show(Win::Loot, 0, 0);
        assert_eq!(w.over(plate, 0.1, 500, M), 0., "it stands beside it");
        w.show(Win::Character, BAG, 1000);
        assert_eq!(w.over(plate, 0.1, 1500, M), 1.);
        w.close(Win::Character, 2000);
        let half = w.over(plate, 0.1, 2050, M);
        assert!(half > 0. && half < 1., "it comes back as the window goes");
        w.tick(2200, M);
        assert_eq!(w.over(plate, 0.1, 2200, M), 0.);
    }

    /// Loot, the storage and a creature open at the same place. None may hide
    /// the title bar of another, or it could not be taken away.
    #[test]
    fn small_windows_step_aside() {
        let areas = [FULL, [1920., 1200.], [1600., 900.], [3200., 900.]];
        for (area, higher) in areas.into_iter().flat_map(|a| [(a, 0.), (a, 108.)]) {
            let mut w = at(area);
            w.higher = higher;
            let all = [Win::Loot, Win::Storage, Win::Foe(0)];
            for win in all {
                w.show(win, 0, 0);
            }
            assert_eq!(w.place(Win::Loot), Win::Loot.start_above(area, higher));
            for (i, below) in all.iter().enumerate() {
                let [x, y, wide, _] = w.place(*below);
                for above in &all[i + 1..] {
                    let [a, b, c, d] = w.place(*above);
                    let hidden = (x + wide).min(a + c) - x.max(a);
                    let free = b >= y + STEP || b + d <= y || hidden <= wide / 2.;
                    assert!(free, "{above:?} over {below:?} at {area:?}");
                    assert!(b + d <= area[1] - 190., "{above:?} at {area:?}");
                }
            }
            // It keeps its place when the other one is gone.
            let place = w.place(Win::Storage);
            w.close(Win::Loot, 10);
            w.tick(500, M);
            assert_eq!(w.place(Win::Storage), place);
            w.close(Win::Storage, 510);
            w.tick(900, M);
            w.show(Win::Storage, 0, 1000);
            let start = Win::Storage.start_above(area, higher);
            assert_eq!(w.place(Win::Storage), start);
        }
    }
}
