//! Everything that can be set, on five pages: Picture, Interface, Controls,
//! Sound and Game. The table of the settings and the book of the keys do the
//! work, this part shows them and passes the hand on.
mod book;
mod frame;
mod rows;
mod touch;

use super::*;
use crate::gate::{
    interface::Mode,
    keys::{Bind, Clash, Press, Set, Settle},
    ui::{
        ask::Ask,
        field::Entry,
        gesture::{Ms, Stage},
        settings::{Page as Sheet, Row as Setting, Way},
        spot::{Field, Track},
        window::{CONTROLS, SOUND},
    },
};

pub(in crate::gate) use frame::show;

/// Whether this window has taken over from the old one.
pub const READY: bool = true;
const WIN: Win = Win::Settings;
/// The rows of a page and the keys scroll here.
const TRACK: Track = Track::List(List::Settings);
/// The smallest window, in units, for the warning about a size that does not fit.
pub(in crate::gate) const LEAST: (u32, u32) = (758, 478);
/// How long a picture that may be unusable stays without an answer.
const KEEP_MS: Ms = 15_000;

/// Places of the window, `Button::Other`.
mod id {
    pub const HELP: u16 = 7000;
    /// Also the number of the question whether the picture stays.
    pub const KEEP: u16 = 7001;
    pub const RESET: u16 = 7002;
    pub const UNDO: u16 = 7003;
    pub const PAGE: u16 = 7005;
    pub const JUMP: u16 = 7010;
    pub const SET: u16 = 7020;
    pub const SWAP: u16 = 7025;
    pub const TAKE: u16 = 7026;
    pub const STOP: u16 = 7027;
    /// To the other half of a search.
    pub const ACROSS: u16 = 7028;
    pub const GAP: u16 = 7030;
    pub const RESCUE: u16 = 7040;
    /// Six for every setting: its choices, else the first one.
    pub const CONTROL: u16 = 7100;
}
/// The row numbers above this one are the marks that put a row back.
const MARK: u32 = 1000;
/// The number of the row with the parts of the screen.
const CHIP_ROW: u32 = 900;
/// The row that holds the switches of the parts.
const CHIPS: &str = "parts";
const PARTS: [&str; 8] = [
    "show_party",
    "show_turns",
    "show_target",
    "show_map",
    "show_goal",
    "show_log",
    "show_word",
    "show_dock",
];
type Group = (&'static str, &'static [&'static str]);
/// What stands on which page, under which heading.
const LAYOUT: [&[Group]; 5] = [
    &[
        ("Screen", &["screen", "window", "sync"]),
        (
            "Light and textures",
            &["rays", "dlss", "world_detail", "textures"],
        ),
    ],
    &[
        (
            "On the screen",
            &[
                "interface_size",
                "text_size",
                "rows",
                CHIPS,
                "swapped",
                "log_open",
                "locked",
                "tips",
                "names",
                "goal_mark",
                "rising",
                "less_motion",
                "patterns",
            ],
        ),
        ("In play", &["confirm", "foes", "pause", "to_storage"]),
    ],
    &[],
    &[(
        "Volume",
        &[
            "sound",
            "master",
            "music",
            "dialogue",
            "effects",
            "ambience",
            "interface",
        ],
    )],
    &[
        ("Fight", &["enemies", "answer"]),
        ("World", &["hints", "walk_keys", "formation", "tilt"]),
        ("New games only", &["health", "tens"]),
    ],
];
const TITLE_ONLY: &str = "Only on the title screen, before a game.";

/// What it remembers between two pictures.
#[derive(Default)]
pub struct State {
    /// The page and search seen last, so that each page keeps its place.
    shown: Option<(u8, String)>,
    scroll: [f32; 5],
    /// The row the arrow keys stand on, and whether to scroll to it.
    cursor: Option<&'static str>,
    follow: bool,
    /// The cursor was last moved by a key, so its frame is shown.
    by_keys: bool,
    /// A group of the keys to scroll to.
    jump: Option<u8>,
    /// The group last jumped to, with the place the list went to.
    jumped: Option<(u8, f32)>,
    listening: bool,
    /// A key another command has, with the column it was pressed for.
    clash: Option<(Clash, Bind, usize)>,
    /// The command and column a key of Windows was pressed for.
    refused: Option<(Bind, usize)>,
    /// The question about a key is to be brought into view.
    reveal: bool,
    /// How much of the key page's head scrolls with its list.
    head: f32,
    /// The keys were changed as a whole and can be taken back.
    keys_reset: bool,
    drag: Option<Drag>,
    keep: Option<Keep>,
}
/// The slider in the hand.
struct Drag {
    id: &'static str,
    before: i32,
    value: i32,
}
/// The picture as it was, until the player says that he sees the new one.
struct Keep {
    screen: i32,
    window: i32,
    since: Ms,
}
impl State {
    /// The screen mode and the window size of before, while the player has not
    /// said that he sees the new picture. Only these go to the disk, so that a
    /// game closed now starts with a picture he can see.
    pub fn unanswered(&self) -> Option<(Mode, usize)> {
        let keep = self.keep.as_ref()?;
        Some((Mode::at(keep.screen)?, usize::try_from(keep.window).ok()?))
    }
}

/// What it does itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Page(u8),
    Set(&'static str, i32),
    Step(&'static str, i32),
    /// One setting back to its start value.
    Start(&'static str),
    /// Every part of the screen shown.
    Parts,
    Reset,
    Undo,
    Listen(Bind, usize),
    Clear(Bind, usize),
    KeyStart(Bind),
    Settle(Settle),
    Cancel,
    Gap(Bind),
    Use(Set),
    UndoKeys,
    Rescue(Way),
    Jump(u8),
    Find,
    /// Shows what the search finds among the keys, or among the settings.
    Across,
    Cursor(&'static str),
    /// The row below or above.
    Move(i32),
    /// Notches down the list.
    Scroll(i32),
    Grab(&'static str, i32),
    Release,
    Help,
}

fn does(d: Deed) -> Does {
    Does::Order(Order::Deed(super::Deed::Settings(d)))
}
/// Health and tens count for a game that has not begun.
fn only_at_title(id: &str) -> bool {
    matches!(id, "health" | "tens")
}
fn allowed(g: &Gate, id: &str) -> bool {
    g.startup || !only_at_title(id)
}
/// Why this value cannot be taken now.
fn why(g: &Gate, id: &str, value: i32) -> Option<&'static str> {
    if !allowed(g, id) {
        return Some(TITLE_ONLY);
    }
    g.setting_blocked(id, value)
}
fn changed(g: &Gate, r: &Setting) -> bool {
    r.changed && allowed(g, r.id)
}
/// The window page of a setting.
fn page_of_id(id: &str) -> u8 {
    let id = if PARTS.contains(&id) { CHIPS } else { id };
    let holds = |n: &usize| LAYOUT[*n].iter().any(|(_, ids)| ids.contains(&id));
    (0..LAYOUT.len()).find(holds).unwrap_or(0) as u8
}
/// The settings in the order the window shows them: those of a page, or with
/// words to search for those of all pages that have them.
fn order(g: &Gate, page: u8, query: &str) -> Vec<&'static str> {
    let found: Vec<_> = if query.is_empty() {
        vec![]
    } else {
        g.find_settings(query).iter().map(|r| r.id).collect()
    };
    let pages = LAYOUT.iter().enumerate();
    pages
        .filter(|(n, _)| !query.is_empty() || *n == usize::from(page))
        .flat_map(|(_, groups)| groups.iter().flat_map(|g| g.1))
        .flat_map(|&id| {
            if id == CHIPS {
                PARTS.to_vec()
            } else {
                vec![id]
            }
        })
        .filter(|id| query.is_empty() || found.contains(id))
        .collect()
}
/// Deeds a double click must not do twice, or take back at once.
fn once(d: &Deed) -> bool {
    matches!(
        d,
        Deed::Reset
            | Deed::Undo
            | Deed::UndoKeys
            | Deed::Use(_)
            | Deed::Settle(_)
            | Deed::Gap(_)
            | Deed::Rescue(_)
    )
}
/// The keys that differ from the set of the player.
fn changed_keys(g: &Gate) -> usize {
    g.keys.book("").iter().filter(|l| l.changed).count()
}

pub(in crate::gate) fn run(g: &mut Gate, _: &Handle, d: Deed) {
    if !matches!(d, Deed::Listen(..)) {
        stop_listening(g);
    }
    let now = g.ui.wire.now;
    // One step can be taken back. After another change that is no longer the
    // choice of the whole set.
    if matches!(
        d,
        Deed::Clear(..) | Deed::KeyStart(_) | Deed::Settle(_) | Deed::Gap(_)
    ) {
        g.ui.screen.windows.settings.keys_reset = false;
    }
    match d {
        Deed::Page(n) => turn(g, n),
        Deed::Set(id, v) => change(g, |g| {
            if why(g, id, v).is_none() {
                g.set_setting(id, v);
            }
        }),
        Deed::Step(id, by) => {
            g.ui.screen.windows.settings.cursor = Some(id);
            change(g, |g| {
                if allowed(g, id) {
                    g.step_setting(id, by);
                }
            });
        }
        Deed::Start(id) => change(g, |g| {
            if allowed(g, id) {
                g.reset_setting(id);
            }
        }),
        Deed::Parts => change(g, |g| {
            g.reset_settings(Sheet::Interface, &PARTS);
        }),
        Deed::Reset => reset(g),
        Deed::Undo => change(g, |g| {
            let kept = [g.settings.double_health, g.settings.exploding];
            g.undo_reset();
            let [health, tens] = kept;
            if !g.startup && kept != [g.settings.double_health, g.settings.exploding] {
                (g.settings.double_health, g.settings.exploding) = (health, tens);
                g.save_interface();
            }
        }),
        Deed::Listen(bind, col) => {
            g.keys.listen = Some((bind, col));
            g.ui.focus = None;
            let s = &mut g.ui.screen.windows.settings;
            (s.listening, s.clash, s.refused) = (true, None, None);
        }
        Deed::Clear(bind, col) => {
            g.keys.listen = Some((bind, col));
            g.try_key(Dik::BACK, true);
        }
        Deed::KeyStart(bind) => g.reset_key(bind),
        Deed::Settle(how) => {
            if let Some((clash, ..)) = g.ui.screen.windows.settings.clash.take() {
                g.settle_key(clash, how);
            }
        }
        Deed::Cancel => {
            let s = &mut g.ui.screen.windows.settings;
            (s.clash, s.refused) = (None, None);
        }
        Deed::Gap(bind) => {
            if let Some(gap) = g.keys.gaps().into_iter().find(|x| x.bind == bind) {
                g.fill_gap(&gap);
            }
        }
        Deed::Use(set) => {
            g.use_set(set);
            let s = &mut g.ui.screen.windows.settings;
            (s.keys_reset, s.clash, s.refused) = (true, None, None);
        }
        Deed::UndoKeys => {
            g.undo_keys();
            g.ui.screen.windows.settings.keys_reset = false;
        }
        Deed::Rescue(way) => change(g, |g| g.rescue(way, LEAST)),
        Deed::Jump(group) => g.ui.screen.windows.settings.jump = Some(group),
        Deed::Find => g.ui.write_in(WIN),
        Deed::Across => across(g),
        Deed::Cursor(id) => {
            let s = &mut g.ui.screen.windows.settings;
            (s.cursor, s.by_keys) = (Some(id), false);
        }
        Deed::Move(by) => {
            let page = g.ui.windows.get(WIN).map_or(0, |w| w.page);
            let query = g.ui.search(WIN).text();
            let list = order(g, page, &query);
            let s = &mut g.ui.screen.windows.settings;
            let at = s.cursor.and_then(|c| list.iter().position(|&id| id == c));
            let next = match at {
                Some(n) => (n as i32 + by).clamp(0, list.len().max(1) as i32 - 1) as usize,
                None => 0,
            };
            (s.cursor, s.follow) = (list.get(next).copied(), true);
        }
        Deed::Scroll(by) => g.ui.scrolls.wheel(TRACK, -by as f32, now),
        Deed::Grab(id, value) => {
            let Some(before) = g.setting(id) else { return };
            g.ui.screen.windows.settings.drag = Some(Drag { id, before, value });
            slide(g, value);
        }
        Deed::Release => release(g),
        Deed::Help => {
            if stands(Win::Help, 0) {
                g.ui.windows.show(Win::Help, 0, now);
            } else {
                turn(g, CONTROLS);
            }
        }
    }
}

/// Shows another page. The search is put away.
fn turn(g: &mut Gate, page: u8) {
    g.ui.windows.turn(WIN, page.min(4));
    *g.ui.search(WIN) = Entry::new("", 40);
    g.ui.focus = None;
    let s = &mut g.ui.screen.windows.settings;
    (s.cursor, s.follow, s.jump, s.jumped) = (None, false, None, None);
    (s.clash, s.refused) = (None, None);
}
/// From the settings a search finds to the keys it finds, or back.
fn across(g: &mut Gate) {
    let query = g.ui.search(WIN).text();
    let on_keys = g.ui.windows.get(WIN).is_some_and(|w| w.page == CONTROLS);
    let page = match g.find_settings(&query).first() {
        Some(first) if on_keys => page_of_id(first.id),
        _ => CONTROLS,
    };
    turn(g, page);
    *g.ui.search(WIN) = Entry::new(&query, 40);
}
fn stop_listening(g: &mut Gate) {
    if std::mem::take(&mut g.ui.screen.windows.settings.listening) {
        g.keys.listen = None;
    }
}
/// The keys of the set, or every setting the page shows back to the start.
fn reset(g: &mut Gate) {
    let page = g.ui.windows.get(WIN).map_or(0, |w| w.page.min(4));
    if page == CONTROLS {
        g.use_set(g.keys.set());
        g.ui.screen.windows.settings.keys_reset = true;
        return;
    }
    let ids: Vec<_> = order(g, page, "")
        .into_iter()
        .filter(|id| allowed(g, id))
        .collect();
    change(g, |g| {
        g.reset_settings(Sheet::ALL[usize::from(page)], &ids);
    });
}
/// Makes a change and asks "Keep?" if the screen itself has changed.
fn change(g: &mut Gate, f: impl FnOnce(&mut Gate)) {
    let look = |g: &Gate| [g.setting("screen"), g.setting("window")].map(Option::unwrap_or_default);
    let [screen, window] = look(g);
    f(g);
    let [now_screen, now_window] = look(g);
    if screen != now_screen || window != now_window && now_screen == 0 {
        let since = g.ui.wire.now;
        g.ui.screen.windows.settings.keep = Some(Keep {
            screen,
            window,
            since,
        });
        // Until the answer the disk keeps the picture of before.
        g.save_interface();
        g.ui.question(Ask::confirm(
            "Keep this picture?",
            &counting(0),
            "Keep",
            "Go back",
            Then::Game(id::KEEP),
        ));
    }
}
fn counting(gone: Ms) -> String {
    let left = KEEP_MS.saturating_sub(gone).div_ceil(1000);
    format!("Going back in {left} seconds.")
}
/// Counts down the question about the picture and takes back what was not kept.
fn keep_watch(g: &mut Gate) {
    let Some(keep) = &g.ui.screen.windows.settings.keep else {
        return;
    };
    let (screen, window, since) = (keep.screen, keep.window, keep.since);
    let gone = g.ui.wire.now.saturating_sub(since);
    let asked = (g.ui.ask.as_ref()).is_some_and(|a| a.then == Then::Game(id::KEEP));
    // The computer refused the mode, so there is nothing to keep.
    let stayed = [g.setting("screen"), g.setting("window")] == [Some(screen), Some(window)];
    if asked && !stayed && gone < KEEP_MS && g.ui.windows.open(WIN) {
        if let Some(ask) = &mut g.ui.ask
            && let crate::gate::ui::ask::What::Confirm { text, .. } = &mut ask.what
        {
            *text = counting(gone);
        }
        return;
    }
    if asked {
        g.ui.ask = None;
    }
    g.ui.screen.windows.settings.keep = None;
    g.set_setting("window", window);
    g.set_setting("screen", screen);
    g.save_interface();
}
/// The value of the held slider goes to where the hand is. The size of the
/// interface waits for the release, or the window would run from the hand.
fn slide(g: &mut Gate, value: i32) {
    let Some(drag) = &mut g.ui.screen.windows.settings.drag else {
        return;
    };
    drag.value = value;
    let id = drag.id;
    if id != "interface_size" {
        g.set_setting(id, value);
    }
}
fn release(g: &mut Gate) {
    if let Some(drag) = g.ui.screen.windows.settings.drag.take() {
        g.set_setting(drag.id, drag.value);
    }
}
/// Follows the hand on a slider between press and release.
fn drag_watch(g: &mut Gate) {
    let Some(drag) = &g.ui.screen.windows.settings.drag else {
        return;
    };
    let (id, before) = (drag.id, drag.before);
    let Some(hold) = g.ui.gesture.hold() else {
        release(g);
        return;
    };
    if hold.stage == Stage::Spent || !g.ui.windows.open(WIN) {
        g.ui.screen.windows.settings.drag = None;
        g.restore_setting(id, before);
    } else if let Some(value) = touch::slid(g, hold.hit.id, g.ui.gesture.at[0]) {
        slide(g, value);
    }
}
/// Each page and search keeps the place it was scrolled to.
fn scroll_watch(g: &mut Gate) {
    let now = g.ui.wire.now;
    let page = g.ui.windows.get(WIN).map(|w| w.page.min(4));
    let shown = page.map(|p| (p, g.ui.search(WIN).text()));
    let to = g.ui.scrolls.get(TRACK).to;
    let s = &mut g.ui.screen.windows.settings;
    if s.shown == shown {
        // Read while the page stands: the first picture of the next one
        // already pulls the place back into its own length.
        if let Some((page, query)) = &shown
            && query.is_empty()
        {
            s.scroll[usize::from(*page)] = to;
        }
        return;
    }
    let to = match &shown {
        Some((page, query)) if query.is_empty() => Some(s.scroll[usize::from(*page)]),
        Some(_) => Some(0.),
        None => None,
    };
    s.shown = shown;
    if let Some(to) = to {
        // The next picture measures the page and pulls the place back.
        g.ui.scrolls.measure(TRACK, 0., f32::MAX / 4.);
        g.ui.scrolls.set(TRACK, to, now);
    }
}

impl Gate {
    /// A key while the window waits for one, before anything else reads it.
    pub(in crate::gate) fn settings_key(&mut self, k: Dik, down: bool) -> bool {
        if !READY || !self.new_screen() || !self.ui.windows.open(WIN) {
            return false;
        }
        if let Some((bind, col)) = self.keys.listen {
            let Some(press) = self.try_key(k, down) else {
                return true;
            };
            let s = &mut self.ui.screen.windows.settings;
            s.listening = false;
            match press {
                Press::Clash(clash) => (s.clash, s.reveal) = (Some((clash, bind, col)), true),
                Press::Reserved => (s.refused, s.reveal) = (Some((bind, col)), true),
                Press::Given | Press::Cleared => (s.clash, s.refused) = (None, None),
                Press::Cancelled => {}
            }
            if matches!(press, Press::Given | Press::Cleared) {
                s.keys_reset = false;
            }
            return true;
        }
        let free = self.ui.ask.is_none() && self.ui.focus.is_none() && self.ui.menu.is_none();
        let s = &mut self.ui.screen.windows.settings;
        if down && k == Dik::ESCAPE && free && (s.clash.is_some() || s.refused.is_some()) {
            (s.clash, s.refused) = (None, None);
            return true;
        }
        false
    }
}

pub struct Own;
impl Page for Own {
    fn touch(&self, g: &Gate, _: &mut view::State, t: &Touch) -> Vec<Does> {
        let deed = match t.kind {
            Kind::Lift => touch::grab(g, t),
            Kind::Drop => Some(Deed::Release),
            Kind::Click(1) => touch::click(g, t.id),
            // Quick clicks on a value all count, a deed is done once.
            Kind::Click(_) => touch::click(g, t.id).filter(|d| !once(d)),
            _ => None,
        };
        deed.map(does).into_iter().collect()
    }
    fn load(&self, g: &Gate, _: &view::State, id: Id) -> Option<Load> {
        touch::slider(g, id).map(|_| Load::Old)
    }
    fn tip(&self, g: &Gate, _: &view::State, id: Id, _: bool) -> Option<Tip> {
        touch::tip(g, id)
    }
    fn menu(&self, g: &Gate, _: &view::State, id: Id) -> Option<(String, Vec<Line>)> {
        touch::menu(g, id)
    }
    fn press(&self, g: &Gate, s: &mut view::State, k: Dik, m: Mods) -> Option<Vec<Does>> {
        // Only a row in sight obeys the arrows.
        let page = g.ui.windows.get(WIN)?.page;
        let mut words = g.ui.searches.iter();
        let query = words.find(|(f, _)| *f == Field::Search(WIN));
        let query = query.map_or(String::new(), |(_, e)| e.text());
        let row = s.windows.settings.cursor;
        let row = row.filter(|id| order(g, page, &query).contains(id));
        let deed = touch::key(g, row, k, m)?;
        if matches!(deed, Deed::Move(_) | Deed::Step(..) | Deed::Set(..)) {
            s.windows.settings.by_keys = true;
        }
        Some(vec![does(deed)])
    }
    fn watch(&self, g: &mut Gate, _: &Handle) {
        g.ui.motion.less = g.settings.taste.less_motion;
        if !g.ui.windows.open(WIN) {
            stop_listening(g);
            let s = &mut g.ui.screen.windows.settings;
            (s.clash, s.refused, s.keys_reset) = (None, None, false);
        }
        drag_watch(g);
        keep_watch(g);
        scroll_watch(g);
    }
    fn called(&self, g: &mut Gate, _: Panel) {
        *g.ui.search(WIN) = Entry::new("", 40);
        g.ui.focus = None;
        let s = &mut g.ui.screen.windows.settings;
        (s.cursor, s.by_keys) = (None, false);
    }
    fn reply(&self, g: &mut Gate, _: &Handle, n: u16, reply: &Reply) {
        if n == id::KEEP && *reply == Reply::Yes {
            g.ui.screen.windows.settings.keep = None;
            g.save_interface();
        }
    }
}
