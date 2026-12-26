//! The log in the lower right corner, in three heights.
use super::super::super::{
    Action, Adjust, Gate, Panel,
    combat_log::say::{Ink, Part as Word},
    keys::Bind,
};
use super::super::{
    gesture::{Kind, Touch},
    menu::{Does, Line},
    screen::place::{LogSize, Part},
    spot::{Button, Id},
    tip::{Row, Tip},
};
use super::bits::{self, Knob, line};

const FIRST: u16 = 4000;
/// The names in the lines come after the buttons, two for a line.
const NAMES: u16 = 4100;
/// Lines of one step of the wheel.
const STEP: usize = 2;

/// Which entries are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Chip {
    #[default]
    All,
    Fight,
    Loot,
}
impl Chip {
    pub const ALL: [Self; 3] = [Self::All, Self::Fight, Self::Loot];
    fn name(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Fight => "Fight",
            Self::Loot => "Loot",
        }
    }
}
/// What this part remembers between two pictures.
#[derive(Default)]
pub struct State {
    pub chip: Chip,
}

/// One entry, newest last.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: Id,
    /// Its place in the whole history.
    pub n: usize,
    pub words: Vec<Word>,
    /// A new round begins: drawn as a heading.
    pub round: bool,
}
impl Entry {
    /// The spot of a name in this line, for a word that has one.
    pub fn name(&self, word: usize) -> Option<Id> {
        self.words.get(word)?.who?;
        let before = self.words[..word].iter().filter(|w| w.who.is_some());
        let Id::Log(row) = self.id else { return None };
        let n = row as u16 * 4 + before.count().min(3) as u16;
        Some(Id::Button(Button::Other(NAMES + n)))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub size: LogSize,
    pub chips: [Knob; 3],
    /// One height more, or less. At the last one it goes back to the smallest.
    pub height: Knob,
    /// The whole history with every roll.
    pub book: Knob,
    /// The small button that shuts the log and opens it again.
    pub button: Knob,
    /// Back to the newest line. Only while older ones are read.
    pub latest: Option<Knob>,
    pub entries: Vec<Entry>,
    /// Stands there as long as there is nothing to show.
    pub empty: &'static str,
    /// Entries before and after the ones above.
    pub older: usize,
    pub newer: usize,
    /// Where one step of the wheel leads, up and down.
    steps: [usize; 2],
    pub menu: Vec<Line>,
}
impl View {
    pub(super) fn knobs(&self) -> impl Iterator<Item = &Knob> {
        self.chips
            .iter()
            .chain([&self.height, &self.book, &self.button])
            .chain(&self.latest)
    }
    /// The ground of the whole panel.
    pub fn ground(&self) -> Id {
        Id::Button(Button::Other(FIRST + 9))
    }
    pub fn tip(&self, g: &Gate, id: Id) -> Option<Tip> {
        if let Some(e) = self.entries.iter().find(|e| e.id == id) {
            let mut tip = g.feed.get(e.n)?.explain();
            // Nothing is repeated that already stands there in full.
            let long: usize = e.words.iter().map(|w| w.text.len()).sum();
            if long < WHOLE && tip.rows.iter().all(|r| *r == Row::Rule) {
                return None;
            }
            tip.foot = "Double-click: the whole log".into();
            return Some(tip);
        }
        if let Some(i) = self.named(id) {
            return Some(Tip {
                title: g.log_name(i),
                rows: vec![Row::Key("Click".into(), "Show on screen".into())],
                ..Tip::default()
            });
        }
        self.knobs().find(|k| k.id == id).map(|k| k.tip.clone())
    }
    /// The fighter a name in a line belongs to. Also for the light on the figure.
    pub fn named(&self, id: Id) -> Option<usize> {
        self.entries.iter().find_map(|e| {
            (0..e.words.len())
                .find(|&w| e.name(w) == Some(id))
                .and_then(|w| e.words[w].who)
        })
    }
    pub fn menu(&self, id: Id) -> Option<(String, Vec<Line>)> {
        let mine =
            id == self.ground() || id == self.button.id || self.entries.iter().any(|e| e.id == id);
        mine.then(|| ("Log".into(), self.menu.clone()))
    }
}

/// So many letters are never cut in a line of the log.
const WHOLE: usize = 70;

/// `room` is the number of lines the place can hold, the drawing shows as many
/// of the last ones as fit.
pub fn view(g: &Gate, s: &super::State, room: usize) -> View {
    let size = g.settings.screen.log;
    let shut = size == LogSize::Shut;
    let chip = s.log.chip;
    let act =
        |n: u16, text: &str, a| Knob::new(Id::Button(Button::Other(FIRST + n)), text, Does::Act(a));
    let other = |to| Action::Adjust(Adjust::LogSize(to));
    let (next, word) = match size {
        LogSize::Shut | LogSize::Small => (LogSize::Middle, "Taller"),
        LogSize::Middle => (LogSize::Tall, "Taller"),
        LogSize::Tall => (LogSize::Small, "Smaller"),
    };
    let mut entries = Vec::new();
    let (mut older, mut newer) = (0, 0);
    let mut steps = [0; 2];
    if !shut && room > 0 {
        let wanted = |n: usize| {
            let e = &g.feed[n];
            match chip {
                Chip::All => true,
                Chip::Fight => e.fight(),
                Chip::Loot => e.loot(),
            }
        };
        let all: Vec<_> = (0..g.feed.len()).filter(|&n| wanted(n)).collect();
        // The history counts all entries. The filter keeps the same moment.
        let end = g.feed.len().saturating_sub(g.hud.log_scroll);
        let end = all.partition_point(|&n| n < end).max(room.min(all.len()));
        let from = end.saturating_sub(room);
        (older, newer) = (from, all.len() - end);
        // So many entries are left out when this one of the shown is the last.
        let skip = |end: usize| match end {
            0 => 0,
            n if n == all.len() => 0,
            n => g.feed.len() - all[n - 1] - 1,
        };
        steps = [
            skip(end.saturating_sub(STEP).max(room.min(all.len()))),
            skip((end + STEP).min(all.len())),
        ];
        entries = all[from..end]
            .iter()
            .enumerate()
            .map(|(row, &n)| Entry {
                id: Id::Log(row as u32),
                n,
                words: g.feed[n].sentence(g),
                round: g.feed[n].is_round(),
            })
            .collect();
    }
    let toggle = if shut {
        ("Open the log", LogSize::Small)
    } else {
        ("Close the log", LogSize::Shut)
    };
    let mut menu = vec![line(
        "Open the whole log",
        Does::Act(Action::Open(Panel::Log)),
        None,
    )];
    menu.extend([LogSize::Small, LogSize::Middle, LogSize::Tall].map(|to| {
        let name = match to {
            LogSize::Middle => "Medium log",
            LogSize::Tall => "Tall log",
            _ => "Small log",
        };
        let why = (to == size).then(|| "It has this height now.".into());
        let mut l = line(name, Does::Act(other(to)), why);
        l.gap = to == LogSize::Small;
        l
    }));
    menu.extend(bits::ground(g, Part::Log));
    View {
        size,
        chips: Chip::ALL.map(|c| {
            let says = match c {
                Chip::All => "Everything that happened.",
                Chip::Fight => "Attacks, rolls and wounds.",
                Chip::Loot => "Finds and experience.",
            };
            act(1 + c as u16, c.name(), Action::Block)
                .on(c == chip)
                .say(says)
        }),
        height: act(4, word, other(next)),
        book: act(5, "Whole log", Action::Open(Panel::Log))
            .key(g.keys.name(Bind::History))
            .say("Every line with all its rolls."),
        button: act(6, "Log", other(toggle.1)).on(!shut).say(toggle.0),
        latest: (newer > 0)
            .then(|| act(7, "Newest", Action::LogTo(0)).say(format!("{newer} newer below."))),
        empty: match chip {
            Chip::All => "What happens is written here.",
            Chip::Fight => "No fight yet.",
            Chip::Loot => "Nothing found yet.",
        },
        entries,
        older,
        newer,
        steps,
        menu,
    }
}

/// What a hand on this part does.
pub fn touch(v: &View, s: &mut super::State, t: &Touch) -> Option<Does> {
    let to = |n: usize| Some(Does::Act(Action::LogTo(n)));
    match t.kind {
        Kind::Click(1) => {
            if let Some(n) = v.chips.iter().position(|k| k.id == t.id) {
                s.log.chip = Chip::ALL[n];
                return to(0);
            }
            if let Some(i) = v.named(t.id) {
                return Some(Does::Act(Action::Centre(i)));
            }
            bits::press(t.id, v.knobs())
        }
        Kind::Click(2) if let Some(e) = v.entries.iter().find(|e| e.id == t.id) => {
            Some(Does::Act(Action::LogRow(e.n)))
        }
        // Quick clicks on the buttons that go step by step all count.
        Kind::Click(_) => bits::press(t.id, [&v.height].into_iter().chain(&v.latest)),
        Kind::Wheel(n) if n > 0. && v.older > 0 => to(v.steps[0]),
        Kind::Wheel(n) if n < 0. && v.newer > 0 => to(v.steps[1]),
        _ => None,
    }
}
/// The colours of the words, for the drawing.
pub type Shade = Ink;
