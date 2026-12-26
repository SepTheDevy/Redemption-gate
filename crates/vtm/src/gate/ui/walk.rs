//! Any window with the keys alone. The arrow keys carry the light from one
//! thing of the front window to the next, and Enter clicks what is lit. A page
//! with a list or grid of its own still answers them first.
use super::{
    Ui,
    flow::{Game, Out},
    gesture::{Hit, Kind, Mods, Ms, Touch},
    spot::{Id, Rect, Spot, Surface, Track, Traits, within},
    window::Win,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}
/// How long a list may roll before a step that waits for it is forgotten.
const ROLLS: Ms = 250;
/// Real pixels of a thing that must be in sight.
const SEEN: f32 = 10.;

/// Where the light of the keys is, and a step that waits for a rolling list.
#[derive(Clone, Copy, Debug, Default)]
pub struct Walk {
    at: Option<(Win, Id)>,
    due: Option<(Way, Ms)>,
}

fn middle([x, y, w, h]: Rect) -> [f32; 2] {
    [x + w / 2., y + h / 2.]
}
/// How far a thing lies in this direction, less for one straight ahead. None
/// for one that lies elsewhere.
fn far(from: Rect, to: Rect, way: Way) -> Option<f32> {
    // As if every way led to the right.
    let turned = |[x, y, w, h]: Rect| match way {
        Way::Right => [x, y, w, h],
        Way::Left => [-x - w, y, w, h],
        Way::Down => [y, x, h, w],
        Way::Up => [-y - h, x, h, w],
    };
    let (a, b) = (turned(from), turned(to));
    if b[0] < a[0] + a[2] / 2. {
        return None;
    }
    let ahead = (b[0] - a[0] - a[2]).max(0.);
    let beside = (b[1] - a[1] - a[3]).max(a[1] - b[1] - b[3]).max(0.);
    let bent = (middle(a)[1] - middle(b)[1]).abs();
    Some(ahead + 2.5 * beside + 0.05 * bent)
}
/// Whether the arrow keys go through this window.
fn goes_through(win: Win) -> bool {
    win.large() || matches!(win, Win::Help | Win::Storage | Win::Examine)
}

impl Ui {
    /// The pointer leads again.
    pub(super) fn walk_off(&mut self) {
        self.walk = Walk::default();
    }
    #[cfg(test)]
    pub(super) fn walk_to(&mut self, win: Win, id: Id) {
        self.walk.at = Some((win, id));
    }
    pub fn walking(&self) -> bool {
        self.walk.at.is_some()
    }
    /// Another window has come in front.
    pub(super) fn walk_ends(&mut self) {
        if self
            .walk
            .at
            .is_some_and(|w| self.windows.page() != Some(w.0))
        {
            self.walk_off();
        }
    }
    /// The front window, if the keys can go through it. The small ones beside
    /// the world leave the arrows to the camera.
    fn ground(&self) -> Option<Win> {
        let win = self.windows.page()?;
        let free = !self.sleeping() && self.ask.is_none() && self.menu.is_none();
        let free = free && self.focus.is_none() && self.carry.is_none();
        (goes_through(win) && free).then_some(win)
    }
    /// Enter belongs to the window in front, also while nothing is lit there:
    /// nobody who reads a page wants to strike with it. A menu that holds the
    /// game still has its own use for the key.
    pub fn holds_enter(&self) -> bool {
        let own = |win: Win| goes_through(win) && !win.halts();
        !self.sleeping() && self.windows.page().is_some_and(own)
    }
    /// Whether the light can stand on this.
    fn stands_on(&self, s: &Spot) -> bool {
        let still = matches!(
            s.id,
            Id::World
                | Id::Block(_)
                | Id::Title(_)
                | Id::Close(_)
                | Id::Grip(_)
                | Id::Divider(_)
                | Id::Thumb(_)
                | Id::Rail(_)
        );
        let [_, _, w, h] = s.rect;
        !still
            && !s.traits.has(Traits::SLIDE)
            && w >= SEEN
            && h >= SEEN
            && self.hit(middle(s.rect)).on == s.on
    }
    pub(super) fn walk_spot(&self) -> Option<&Spot> {
        let on = Surface::Win(self.ground()?);
        self.spot(self.walk.at?.1).filter(|s| s.on == on)
    }
    /// One step of an arrow key. False when there is nowhere to go.
    pub fn step(&mut self, way: Way, now: Ms) -> bool {
        self.walk.due = None;
        self.stride(way, now, true)
    }
    /// After a new picture: the list has rolled on.
    pub(super) fn step_on(&mut self, now: Ms) {
        if let Some((way, until)) = self.walk.due
            && (now > until || self.stride(way, now, false))
        {
            self.walk.due = None;
        }
    }
    fn stride(&mut self, way: Way, now: Ms, roll: bool) -> bool {
        let Some(win) = self.ground() else {
            return false;
        };
        let on = Surface::Win(win);
        let hot = self.hot.and_then(|h| self.spot(h.0));
        let hot = hot.filter(|s| s.on == on && self.stands_on(s));
        let from = self.walk_spot().or(hot).cloned();
        let all: Vec<&Spot> = self.spots.iter().filter(|s| s.on == on).collect();
        let track = match &from {
            Some(s) => s.wheel,
            None => all.iter().find_map(|s| s.wheel),
        };
        let upright = matches!(way, Way::Up | Way::Down);
        let known = |s: &&&Spot| self.stands_on(s) && from.as_ref().is_none_or(|f| f.id != s.id);
        let next = |inside: bool| {
            let fits = |s: &&&Spot| !inside || s.wheel == track;
            let open = all.iter().filter(known).filter(fits);
            match &from {
                // The first thing of the list, or else of the window.
                None => {
                    let place = |s: &Spot| s.rect[1] + s.rect[0] * 0.01;
                    open.min_by(|a, b| place(a).total_cmp(&place(b)))
                        .map(|s| s.id)
                }
                Some(f) => open
                    .filter_map(|s| Some((far(f.rect, s.rect, way)?, s.id)))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|n| n.1),
            }
        };
        let inside = track.is_some() && (upright || from.is_none());
        let (near, any) = (inside.then(|| next(true)).flatten(), next(false));
        let mut to = near;
        if to.is_none() {
            if upright && roll && track.is_some_and(|t| self.roll(t, way, now)) {
                self.walk.due = from.map(|_| (way, now + ROLLS));
                return true;
            }
            if self.walk.due.is_none() {
                to = any;
            }
        }
        let Some(to) = to else {
            return from.is_some() && self.walking();
        };
        // The light stays off the edge of a list that goes on.
        let edge = self.spot(to).map(|s| (s.rect, s.wheel));
        if let (Some((r, Some(t))), true) = (edge, upright)
            && let Some(rail) = self.spot(Id::Rail(t)).map(|s| s.rect)
            && match way {
                Way::Up => r[1] - rail[1] < r[3] / 2.,
                _ => rail[1] + rail[3] - r[1] - r[3] < r[3] / 2.,
            }
        {
            self.roll(t, way, now);
        }
        self.led = None;
        self.walk.at = Some((win, to));
        self.tips.led();
        true
    }
    /// Moves a list by one notch. False at its end.
    fn roll(&mut self, track: Track, way: Way, now: Ms) -> bool {
        let old = self.scrolls.get(track).to;
        let by = if way == Way::Up { 1. } else { -1. };
        self.scrolls.wheel(track, by, now);
        self.scrolls.get(track).to != old
    }
    /// Enter: a click on what the keys have lit. None when nothing is.
    pub fn step_in(&mut self, now: Ms, game: &dyn Game) -> Option<Vec<Out>> {
        let spot = self.walk_spot()?;
        let (hit, at) = (Hit::from(spot), middle(spot.rect));
        debug_assert!(within(spot.rect, at));
        let mut out = vec![];
        if let Id::Field(f) = hit.id {
            self.write(f);
            return Some(out);
        }
        let touch = Touch {
            kind: Kind::Click(1),
            id: hit.id,
            at,
            mods: Mods::default(),
        };
        self.touch(touch, hit, now, game, &mut out);
        Some(out)
    }
}
