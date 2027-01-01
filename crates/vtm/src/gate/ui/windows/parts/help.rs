//! The keys and the rules, to look up: two columns by theme with the player's
//! own keys, a line to search them, and the switch for the hints.
//!
//! The page Controls (F11) stays where every key is changed.
use super::*;
use crate::gate::{
    keys::{Bind, Keys},
    ui::{
        gesture::Ms,
        hints::{self, KEY_OPEN, KEY_SHUT, Sight},
        look::{Button as Knob, Size, beside_tabs, hue::*, plain, sign::Sign, strong},
        spot::{Field, Track},
        window::CONTROLS,
    },
};

/// Whether this window has taken over from the old one.
pub const READY: bool = true;
pub(in crate::gate) const WIN: Win = Win::Help;

/// The numbers of the buttons, those of the line of a hint among them.
pub(in crate::gate) const CROSS: u16 = 7900;
pub(in crate::gate) const LINE: u16 = 7901;
const KEYS_TAB: u16 = 7902;
const SWITCH: u16 = 7903;
const AGAIN: u16 = 7904;
const HERE: u16 = 7905;

/// What it remembers between two pictures.
#[derive(Default)]
pub struct State {
    /// The hint to draw at the place it speaks of.
    pub hint: Option<Sight>,
    /// There was no free place for it: its time does not run.
    pub hidden: bool,
    /// F12 was pressed where the game does not see it as a key.
    pub asked: bool,
    last: Ms,
}

/// What it does itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Put the line of the hint away.
    Dismiss,
    /// New hints, yes or no.
    Hints(bool),
    /// Every hint comes once more.
    Again,
    /// Write into the search line.
    Find,
}
pub(in crate::gate) fn run(g: &mut Gate, _: &Handle, d: Deed) {
    match d {
        Deed::Dismiss => {
            g.close_hint();
            g.ui.screen.windows.help.hint = None;
        }
        Deed::Hints(on) => {
            g.set_hints(on);
            g.ui.screen.windows.help.hint = None;
        }
        Deed::Again => g.show_hints_again(),
        Deed::Find => g.ui.write_in(WIN),
    }
}

fn order(d: Deed) -> Does {
    Does::Order(Order::Deed(super::Deed::Help(d)))
}

pub struct Own;
impl Page for Own {
    fn touch(&self, g: &Gate, _: &mut view::State, t: &Touch) -> Vec<Does> {
        if !matches!(t.kind, Kind::Click(_)) {
            return vec![];
        }
        let Id::Button(Button::Other(n)) = t.id else {
            return vec![];
        };
        match n {
            CROSS | LINE => vec![order(Deed::Dismiss)],
            SWITCH => vec![order(Deed::Hints(!g.settings.taste.hints))],
            AGAIN => vec![order(Deed::Again)],
            KEYS_TAB => vec![
                Does::Order(Order::Close(WIN)),
                Does::Order(Order::Toggle(Win::Settings, CONTROLS)),
            ],
            _ => vec![],
        }
    }
    fn press(&self, _: &Gate, _: &mut view::State, k: Dik, m: Mods) -> Option<Vec<Does>> {
        (k == Dik::F && m.ctrl && !m.alt).then(|| vec![order(Deed::Find)])
    }
    fn watch(&self, g: &mut Gate, h: &Handle) {
        let now = g.ui.wire.now;
        let mine = &mut g.ui.screen.windows.help;
        let since = now.saturating_sub(std::mem::replace(&mut mine.last, now));
        // A hint nobody can see does not use up its time.
        let ms = if mine.hidden { 0 } else { since.min(250) };
        if std::mem::take(&mut mine.asked) {
            g.order(h, Order::Toggle(WIN, 0));
        }
        // The line stands beside the help page, under any other window never.
        let other = g.ui.windows.drawn().iter().any(|w| w.win != WIN);
        let asking = g.ui.ask.is_some() || g.ui.menu.is_some() || other;
        let due = g.hint_line(u32::try_from(ms).unwrap_or(0), asking);
        let sight = due.and_then(|_| g.hint_sight(g.hint_now()?));
        g.ui.screen.windows.help.hint = sight;
        // Over the start picture it stands in the middle, and in a game where
        // it leaves the party and the hotbar free.
        let w = &g.ui.windows;
        let mut start = WIN.start_above(w.area, w.higher);
        if g.startup {
            start[0] = ((w.area[0] - start[2]) / 2.).max(0.);
            start[1] = ((w.area[1] - start[3]) / 2.).max(0.);
        }
        g.ui.windows.want(WIN, start, 0.);
    }
}

impl Gate {
    /// The key of the help page, F12 unless the player has chosen another.
    /// Opens it and puts it away.
    pub(in crate::gate) fn help_key(&mut self, h: &Handle, k: Dik) -> bool {
        let takes = self.new_screen() && self.keys.lookup(k) == Some(Bind::Help);
        if takes {
            self.order(h, Order::Toggle(WIN, 0));
        }
        takes
    }
    /// F12 where the input layer keeps it from the game. False leaves it to
    /// the overlay of the program, which also keeps Ctrl F12.
    pub(crate) fn take_f12(&mut self) -> bool {
        let takes =
            self.new_screen() && self.awake() && self.keys.lookup(Dik::F12) == Some(Bind::Help);
        if takes {
            self.ui.screen.windows.help.asked = true;
        }
        takes
    }
}

/// Where a row comes from.
#[derive(Clone, Copy)]
enum Source {
    /// A hint as it stands on the screen.
    Hint(&'static str),
    /// A hint told in other words here.
    Told(&'static str, Sign, &'static str, &'static [Bind]),
    /// A rule that has no hint: `{0}` stands for the first key.
    Rule(Sign, &'static str, &'static [Bind]),
}
use Source::{Hint, Rule, Told};

const WALKING: &[Source] = &[
    Hint("walk"),
    Hint("cones"),
    Hint("names"),
    Told(
        "camera",
        Sign::MouseWheel,
        "Turn the view with {0} {1} or the middle button.",
        &[Bind::RotateLeft, Bind::RotateRight],
    ),
    Rule(
        Sign::Look,
        "Move the view with {0} {1} {2} {3}.",
        &[Bind::Forward, Bind::Left, Bind::Backward, Bind::Right],
    ),
    Rule(
        Sign::Person,
        "Press {0} to find your leader.",
        &[Bind::Home],
    ),
    Hint("leader"),
    Hint("party"),
    Hint("sneak"),
    Hint("turns"),
    Hint("hunt"),
];
const BAG_AND_TRADE: &[Source] = &[
    Hint("bag"),
    Rule(
        Sign::Person,
        "{0} {1} {2} {3} switch whose bag or sheet you see.",
        &Bind::PEOPLE,
    ),
    Rule(
        Sign::Hand,
        "Double-click an item to equip or use it. One click takes loot.",
        &[],
    ),
    Rule(
        Sign::MouseRight,
        "Right-click an item for all you can do with it.",
        &[],
    ),
    Rule(
        Sign::Coat,
        "Click I, II or III beside the figure to save an outfit or put it on.",
        &[],
    ),
    Rule(
        Sign::Parted,
        "Hold \u{1}Shift\u{2} and drag to take part of a stack.",
        &[],
    ),
    Rule(
        Sign::Coin,
        "Press \u{1}V\u{2} on an item to mark it as ware.",
        &[],
    ),
];
const FIGHTING: &[Source] = &[
    Hint("attack"),
    Told(
        "grapple",
        Sign::Blood,
        "To feed, first land Hold, Clinch or Tackle.",
        &[],
    ),
    Told(
        "feed",
        Sign::Blood,
        "Next round, right-click within 1 m and choose Feed.",
        &[],
    ),
    Rule(
        Sign::MouseLeft,
        "Left-click a foe to use the weapon in hand.",
        &[],
    ),
    Hint("dice"),
    Hint("next"),
    Rule(
        Sign::Step,
        "\u{1}Esc\u{2} puts a strike away. It costs nothing.",
        &[],
    ),
    Hint("end"),
    Hint("swap"),
    Hint("heal"),
];
const WINDOWS_AND_SAVING: &[Source] = &[
    Hint("journal"),
    Hint("log"),
    Hint("map"),
    Rule(
        Sign::Person,
        "Press {0} for the character sheet.",
        &[Bind::Sheet],
    ),
    Rule(Sign::Die, "Press {0} for your powers.", &[Bind::Powers]),
    Told(
        "save",
        Sign::Quill,
        "Press {0} to save at once, {1} to load it.",
        &[Bind::QuickSave, Bind::QuickLoad],
    ),
    Rule(Sign::Keys, "Press {0} to change the keys.", &[Bind::Keys]),
    Rule(
        Sign::Look,
        "{0} and {1} change the letter size.",
        &[Bind::Bigger, Bind::Smaller],
    ),
];
type Group = (&'static str, &'static [Source]);
/// The two columns, what a beginner needs on top.
const COLUMNS: [[Group; 2]; 2] = [
    [
        ("Walking and looking", WALKING),
        ("Bag and trade", BAG_AND_TRADE),
    ],
    [
        ("Fighting", FIGHTING),
        ("Windows and saving", WINDOWS_AND_SAVING),
    ],
];

/// One line of the page.
struct Line {
    sign: Sign,
    /// With its keys marked.
    text: String,
    hint: Option<&'static str>,
}

/// The names of the keys in the text. None while one of them has no key.
fn filled(keys: &Keys, text: &str, binds: &[Bind]) -> Option<String> {
    let mut text = text.to_owned();
    for (n, &bind) in binds.iter().enumerate() {
        let key = keys.name(bind);
        if key.is_empty() {
            return None;
        }
        let marked = format!("{KEY_OPEN}{key}{KEY_SHUT}");
        text = text.replace(&format!("{{{n}}}"), &marked);
    }
    Some(text)
}

fn line(g: &Gate, from: Source) -> Option<Line> {
    match from {
        Hint(id) => g.hint_sight(id).map(|s| Line {
            sign: s.icon,
            text: s.text,
            hint: Some(s.id),
        }),
        Told(id, sign, text, binds) => Some(Line {
            sign,
            text: filled(&g.keys, text, binds)?,
            hint: Some(id),
        }),
        Rule(sign, text, binds) => Some(Line {
            sign,
            text: filled(&g.keys, text, binds)?,
            hint: None,
        }),
    }
}

/// The words of a line as they are read, for the search.
fn read(text: &str) -> String {
    let words = text.chars().filter(|c| ![KEY_OPEN, KEY_SHUT].contains(c));
    words.collect::<String>().to_lowercase()
}

type Column = Vec<(&'static str, Vec<Line>)>;

/// The two columns with what the search finds. A group without a line is left
/// out.
fn columns(g: &Gate, wanted: &str) -> [Column; 2] {
    let wanted = wanted.trim().to_lowercase();
    COLUMNS.map(|column| {
        let groups = column.into_iter().filter_map(|(name, froms)| {
            let all = wanted.is_empty() || name.to_lowercase().contains(&wanted);
            let lines: Vec<_> = froms
                .iter()
                .filter_map(|&f| line(g, f))
                .filter(|l| all || read(&l.text).contains(&wanted))
                .collect();
            (!lines.is_empty()).then_some((name, lines))
        });
        groups.collect()
    })
}

/// How many of the hints of the page the player has followed.
pub(in crate::gate) fn done(g: &Gate) -> (usize, usize) {
    let all = columns(g, "");
    let lines = all.iter().flatten().flat_map(|(_, l)| l);
    let hints: Vec<_> = lines.filter_map(|l| l.hint).collect();
    let done = hints.iter().filter(|id| g.hint_learned(id)).count();
    (done, hints.len())
}

const ROW: f32 = 28.;
const HEADING: f32 = 32.;
const BETWEEN: f32 = 6.;
/// Below this width of the window all stands in one column.
const NARROW: f32 = 900.;

fn high(column: &Column) -> f32 {
    let groups = column.iter();
    groups.fold(0., |h, (_, l)| h + HEADING + ROW * l.len() as f32 + BETWEEN)
}

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>) {
    let narrow = p.ui.windows.place(WIN)[2] < NARROW;
    let (done, all) = done(g);
    // Before the first one there is nothing to count.
    let right = match done {
        0 => String::new(),
        _ => format!("{done} of {all} hints done"),
    };
    let key = g.keys.name(Bind::Keys);
    let tabs = [
        Tab {
            id: Id::Button(Button::Other(HERE)),
            text: "Hints",
            key: "",
            on: true,
        },
        Tab {
            id: Id::Button(Button::Other(KEYS_TAB)),
            text: "Keys",
            key: &key,
            on: false,
        },
    ];
    let head = Head {
        title: "Help",
        tabs: &tabs,
        side: if narrow { 0. } else { 600. },
        foot: Foot {
            keys: &[("Ctrl+F", "Search")],
            right: &right,
        },
        ..Head::default()
    };
    p.window(WIN, &head, |p, body| {
        let [x, y, w, h] = [body[0] + 14., body[1] + 8., body[2] - 28., body[3] - 16.];
        let (y, h) = if narrow && w < 620. {
            p.search([x, y, w, 34.], WIN, "Search");
            switches(g, p, [x, y + 40., w, 34.]);
            (y + 82., h - 82.)
        } else if narrow {
            // Large letters on a small picture: one line for both, the rows
            // need the height.
            p.search([x, y, 240., 34.], WIN, "Search");
            switches(g, p, [x + 260., y, w - 260., 34.]);
            (y + 42., h - 42.)
        } else {
            let [sx, sy, sw, sh] = beside_tabs(body, 600.);
            p.search([sx + 20., sy + 4., 240., 34.], WIN, "Search");
            switches(g, p, [sx + 260., sy + 4., sw - 260., sh - 8.]);
            (y, h)
        };
        let wanted = p.ui.entry(Field::Search(WIN)).text();
        let shown = columns(g, &wanted);
        if shown.iter().all(Vec::is_empty) {
            p.say([x, y, w, 40.], "Nothing found.", plain(16., LABEL));
            return;
        }
        let full = if narrow {
            shown.iter().map(high).sum()
        } else {
            shown.iter().map(high).fold(0., f32::max)
        };
        let now = g.hint_now();
        p.scroll(
            Track::Page(WIN),
            [x, y, w, h],
            full,
            |p, [x, y, w, _], _| {
                let gap = 24.;
                let each = if narrow { w } else { (w - gap) / 2. };
                let mut at = y;
                let mut n = 0;
                for (side, column) in shown.iter().enumerate() {
                    let x = if narrow {
                        x
                    } else {
                        at = y;
                        x + side as f32 * (each + gap)
                    };
                    for (name, lines) in column {
                        p.heading([x, at, each, 28.], name);
                        at += HEADING;
                        for l in lines {
                            let r = [x, at, each, ROW];
                            let current = l.hint.is_some() && l.hint == now;
                            let learned = l.hint.is_some_and(|id| g.hint_learned(id));
                            one(p, r, l, n, current, learned);
                            at += ROW;
                            n += 1;
                        }
                        at += BETWEEN;
                    }
                }
            },
        );
    });
}

/// New hints or not, and all of them once more.
fn switches(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    let off = g
        .settings
        .taste
        .learned
        .is_empty()
        .then_some("No hint has been seen yet");
    let b = Knob::new(Id::Button(Button::Other(AGAIN)), "Show again")
        .size(Size::Small)
        .off(off);
    let at = p.button_left_of([x + w, y + (h - Size::Small.high()) / 2.], b) - 18.;
    let on = g.settings.taste.hints;
    p.switch(
        [at - 48., y + (h - 26.) / 2.],
        Id::Button(Button::Other(SWITCH)),
        on,
        None,
    );
    let words = "New hints";
    let wide = p.wide(words, strong(16., IVORY));
    let from = (at - 58. - wide).max(x);
    p.say([from, y, at - 58. - from, h], words, strong(16., IVORY));
}

/// One line: its sign, the words with the keys, and whether it was done.
fn one(p: &mut Paint<'_, '_>, r: Rect, l: &Line, n: u32, current: bool, learned: bool) {
    let [x, y, w, h] = r;
    if current {
        p.row(r, Id::Row(List::Help, n), Traits::NONE, true, None);
    } else {
        p.fill([x, y + h - 1., w, 1.], 0x30dbdae4);
    }
    let sign = if current { IVORY } else { SILVER };
    p.c.sign(l.sign, [x + 8., y + (h - 18.) / 2., 18., 18.], sign);
    let ink = plain(16., 0xffdbdae4);
    hints::line::keyed(p, [x + 36., y, w - 36. - 26., h], &l.text, ink);
    if learned {
        p.c.sign(
            Sign::Check,
            [x + w - 22., y + (h - 16.) / 2., 16., 16.],
            MINT,
        );
    }
}
