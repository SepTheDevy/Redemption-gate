//! The journal: goals, people, clues and the log of what happened.
use super::*;
use crate::gate::{
    keys::Bind,
    story::goals::{self, Block, Entry, Section},
    ui::windows::parts,
    ui::{
        look::{Button as Press, hue::*, lean, plain, sign::Sign, strong, title},
        spot::Track,
        window::{CLUES, GOALS, LOG, PEOPLE},
    },
};

pub mod log;
mod pages;

/// Whether this window has taken over from the old one.
pub const READY: bool = true;
pub const WIN: Win = Win::Journal;
const SHOW: u16 = 6500;
const FOLLOW: u16 = 6501;
const TRAIN: u16 = 6502;
const HIDE: u16 = 6503;
const HIDE_LABEL: u16 = 6504;
const KEYS: u16 = 6505;
/// The heads of the groups of a list start here.
const GROUPS: u16 = 6600;
const PAGES: [&str; 4] = ["Goals", "People", "Clues", "Log"];
const FINISHED: &str = "Finished";
const NOTES: &str = "Notes";
/// Pictures between two readings of the entries while nothing is pressed.
const AGE: u32 = 30;

/// A line of the list at the left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Group {
        name: &'static str,
        count: usize,
        open: bool,
    },
    /// An entry, by its place among all of them.
    Entry(usize),
}

#[derive(Default)]
pub struct State {
    all: Vec<Entry>,
    rows: Vec<Item>,
    /// The entry chosen on each of the three pages.
    chosen: [Option<String>; 3],
    folded: Vec<(u8, &'static str)>,
    /// What was new in this look. Its mark stays until the window closes.
    fresh: Vec<String>,
    open: bool,
    page: u8,
    age: u32,
    /// Whose text the right page shows: it starts at its top.
    shown: Option<String>,
    /// Text for the clipboard, taken by the pointer of the frame.
    pub copy: Option<String>,
    pub log: log::State,
    /// The keys chose an entry that may be out of sight.
    reach: bool,
}

impl State {
    pub(in crate::gate) fn chosen(&self, page: u8) -> Option<&Entry> {
        let id = self.chosen.get(usize::from(page))?.as_ref()?;
        self.all.iter().find(|e| &e.id == id)
    }
    /// The entries of the list, in the order they stand there.
    pub(in crate::gate) fn listed(&self) -> impl Iterator<Item = &Entry> {
        self.rows.iter().filter_map(|r| match r {
            Item::Entry(n) => self.all.get(*n),
            Item::Group { .. } => None,
        })
    }
    pub(in crate::gate) fn entry(&self, n: usize) -> Option<&Entry> {
        self.all.get(n)
    }
    fn fresh(&self, id: &str) -> bool {
        self.fresh.iter().any(|f| f == id)
    }
    fn choose(&mut self, page: u8, id: &str) {
        if let Some(c) = self.chosen.get_mut(usize::from(page)) {
            *c = Some(id.to_owned());
        }
        self.age = 0;
    }
    /// Sorts the entries of a page into groups: open ones by town, then the
    /// finished ones, and the notes about the party after the clues.
    fn arrange(&mut self, page: u8, hide: bool) {
        let section = match page {
            PEOPLE => Section::People,
            CLUES => Section::Clues,
            _ => Section::Goals,
        };
        let mut groups: Vec<(&'static str, Vec<usize>)> = vec![];
        let mine = |e: &Entry| e.section == section;
        for (n, e) in self.all.iter().enumerate() {
            if !mine(e) || e.done {
                continue;
            }
            match groups.iter_mut().find(|g| g.0 == e.chapter) {
                Some(g) => g.1.push(n),
                None => groups.push((e.chapter, vec![n])),
            }
        }
        let done: Vec<usize> = (0..self.all.len())
            .filter(|&n| mine(&self.all[n]) && self.all[n].done)
            .filter(|_| !(hide && page == GOALS))
            .collect();
        if !done.is_empty() {
            groups.push((FINISHED, done));
        }
        if page == CLUES {
            let notes: Vec<usize> = (0..self.all.len())
                .filter(|&n| self.all[n].section == Section::Notes)
                .collect();
            groups.push((NOTES, notes));
        }
        self.rows.clear();
        for (name, entries) in groups {
            let open = !self.folded.contains(&(page, name));
            self.rows.push(Item::Group {
                name,
                count: entries.len(),
                open,
            });
            if open {
                self.rows.extend(entries.into_iter().map(Item::Entry));
            }
        }
    }
}

/// The whole entry as plain text.
fn words(e: &Entry) -> String {
    let mut text = e.title.to_owned();
    for b in &e.text {
        text.push('\n');
        match b {
            Block::Head(h) => text.push_str(h),
            Block::Line(l) => text.push_str(l),
        }
    }
    text
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Finished goals in the list or not. Saved with the game.
    Hide,
    ReadAll,
    /// The map in place of the journal, with this spot in the middle.
    Show(crate::gate::Pos),
    /// The entry of this number as text for the clipboard.
    Copy(u32),
    Say(&'static str),
    Log(log::Deed),
}
pub(in crate::gate) fn run(g: &mut Gate, _: &Handle, d: Deed) {
    let now = g.ui.now;
    match d {
        Deed::Hide => {
            let notes = &mut g.campaign.notes;
            notes.hide_finished = !notes.hide_finished;
        }
        Deed::ReadAll => goals::read_all(&mut g.campaign),
        Deed::Show(at) => {
            g.ui.screen.windows.map.aim = Some(at);
            g.ui.windows.close(WIN, now);
            g.ui.windows.show(Win::Map, 0, now);
        }
        Deed::Copy(n) => {
            let j = &mut g.ui.screen.windows.journal;
            j.copy = j.entry(n as usize).map(words);
        }
        Deed::Say(why) => {
            g.note = why.to_owned();
            g.hear_no();
        }
        Deed::Log(d) => log::run(g, d),
    }
    g.ui.screen.windows.journal.age = 0;
}

/// Why the map cannot show this entry.
fn unplaced(e: &Entry) -> &'static str {
    if e.done {
        "This is finished."
    } else if e.place.is_some() {
        "Nobody has seen this place yet."
    } else {
        "This entry has no place."
    }
}
/// Where the chosen goal waits, if anybody has seen it.
fn place(g: &Gate, e: &Entry) -> Option<crate::gate::Pos> {
    e.place.and_then(|p| g.page_place(p))
}
fn order(d: Deed) -> Does {
    Does::Order(Order::Deed(parts::Deed::Journal(d)))
}

pub struct Own;
impl Own {
    fn row_entry(s: &State, id: Id) -> Option<&Entry> {
        match id {
            Id::Row(List::Quests | List::People, n) => s.entry(n as usize),
            _ => None,
        }
    }
    fn group(s: &State, n: u16) -> Option<&'static str> {
        let at = usize::from(n.checked_sub(GROUPS)?);
        s.rows
            .iter()
            .filter_map(|r| match r {
                Item::Group { name, .. } => Some(*name),
                Item::Entry(_) => None,
            })
            .nth(at)
    }
}
impl Page for Own {
    fn touch(&self, g: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
        let page = s.windows.journal.page;
        if page == LOG {
            return log::touch(g, s, t);
        }
        let Kind::Click(n) = t.kind else {
            return vec![];
        };
        if let Some(e) = Self::row_entry(&s.windows.journal, t.id).cloned() {
            s.windows.journal.choose(page, &e.id);
            if n != 2 {
                return vec![];
            }
            let show = place(g, &e).map(Deed::Show);
            return vec![order(show.unwrap_or(Deed::Say(unplaced(&e))))];
        }
        let Id::Button(Button::Other(b)) = t.id else {
            return vec![];
        };
        let chosen = s.windows.journal.chosen(page).and_then(|e| place(g, e));
        let j = &mut s.windows.journal;
        match b {
            HIDE | HIDE_LABEL => vec![order(Deed::Hide)],
            SHOW => chosen.map(Deed::Show).map(order).into_iter().collect(),
            FOLLOW => vec![
                Does::Order(Order::Close(WIN)),
                Does::Act(crate::gate::Action::Route),
            ],
            TRAIN => vec![Does::Act(crate::gate::Action::Open(Panel::Training))],
            KEYS => vec![Does::Act(crate::gate::Action::Open(Panel::Keys))],
            GROUPS.. => {
                if let Some(name) = Self::group(j, b) {
                    let key = (page, name);
                    match j.folded.iter().position(|&f| f == key) {
                        Some(at) => drop(j.folded.remove(at)),
                        None => j.folded.push(key),
                    }
                    j.arrange(page, g.campaign.notes.hide_finished);
                }
                vec![]
            }
            _ => vec![],
        }
    }
    fn tip(&self, _: &Gate, s: &view::State, id: Id, _: bool) -> Option<Tip> {
        let j = &s.windows.journal;
        if j.page == LOG {
            return None;
        }
        let e = Self::row_entry(j, id)?;
        Some(Tip {
            title: e.title.into(),
            kind: e.chapter.into(),
            ..Tip::default()
        })
    }
    fn menu(&self, g: &Gate, s: &view::State, id: Id) -> Option<(String, Vec<Line>)> {
        let j = &s.windows.journal;
        if j.page == LOG {
            return log::menu(g, s, id);
        }
        let e = Self::row_entry(j, id)?;
        let Id::Row(_, n) = id else {
            return None;
        };
        let show = match place(g, e) {
            Some(at) => Line::new("Show on map", order(Deed::Show(at))).main(),
            None => Line::new("Show on map", order(Deed::Say(unplaced(e)))).off(unplaced(e)),
        };
        let read = Line::new("Mark all as read", order(Deed::ReadAll));
        let read = match goals::unread(&g.campaign) {
            0 => read.off("Nothing is new."),
            _ => read,
        };
        let copy = Line::new("Copy", order(Deed::Copy(n))).key("Ctrl+C");
        Some((e.title.into(), vec![show, read, copy]))
    }
    fn press(&self, g: &Gate, s: &mut view::State, k: Dik, m: Mods) -> Option<Vec<Does>> {
        if s.windows.journal.page == LOG {
            return log::press(g, s, k, m);
        }
        let j = &mut s.windows.journal;
        let page = j.page;
        match k {
            Dik::UP | Dik::DOWN => {
                let ids: Vec<&str> = j.listed().map(|e| e.id.as_str()).collect();
                let at = j
                    .chosen(page)
                    .and_then(|c| ids.iter().position(|&i| i == c.id));
                let next = match (at, k) {
                    (Some(at), Dik::UP) => at.saturating_sub(1),
                    (Some(at), _) => (at + 1).min(ids.len().saturating_sub(1)),
                    (None, _) => 0,
                };
                let next = ids.get(next).map(|i| (*i).to_owned());
                if let Some(id) = next {
                    j.choose(page, &id);
                    j.reach = true;
                }
                Some(vec![])
            }
            Dik::C if m.ctrl => {
                j.copy = j.chosen(page).map(words);
                Some(vec![])
            }
            _ => None,
        }
    }
    fn look(&self, g: &mut Gate, s: &mut view::State, w: &Windows) {
        let Some(page) = w.get(WIN).map(|w| w.page) else {
            return;
        };
        let j = &mut s.windows.journal;
        if page == LOG {
            j.log.turned |= !j.open || j.page != page;
            (j.open, j.page) = (true, page);
            log::look(g, &mut j.log);
            return;
        }
        let turned = !j.open || j.page != page;
        if !j.open {
            j.fresh.clear();
        }
        (j.open, j.page) = (true, page);
        if turned || j.age == 0 {
            j.all = g.journal_entries();
            let new = j.all.iter().filter(|e| e.new && !j.fresh(&e.id));
            let new: Vec<String> = new.map(|e| e.id.clone()).collect();
            j.fresh.extend(new);
            j.arrange(page, g.campaign.notes.hide_finished);
        }
        j.age = (j.age + 1) % AGE;
        // The chosen entry stays while it is listed or its group is folded.
        let known = j
            .chosen(page)
            .is_some_and(|c| page != GOALS || !(c.done && g.campaign.notes.hide_finished));
        if !known {
            let first = j.listed().next().map(|e| e.id.clone());
            if let Some(c) = j.chosen.get_mut(usize::from(page)) {
                *c = first;
            }
        }
        // Its words are on the screen now, so they count as read.
        let read = j.chosen(page).filter(|e| e.new).map(|e| e.id.clone());
        if let Some(id) = read {
            goals::read(&mut g.campaign, &id);
            if let Some(e) = j.all.iter_mut().find(|e| e.id == id) {
                e.new = false;
            }
        }
    }
    fn watch(&self, g: &mut Gate, _: &Handle) {
        if !g.ui.windows.open(WIN) {
            g.ui.screen.windows.journal.open = false;
        }
    }
}

/// A window lower than this has no room for a row of hints.
const LOW: f32 = 400.;

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>) {
    let Some(page) = p.ui.windows.drawn().iter().find(|w| w.win == WIN) else {
        return;
    };
    let page = page.page;
    let keys = [g.keys.name(Bind::Journal), g.keys.name(Bind::History)];
    let tabs: Vec<Tab> = (0..4)
        .map(|n| Tab {
            id: Id::Page(WIN, n),
            text: PAGES[usize::from(n)],
            key: match n {
                GOALS => &keys[0],
                LOG => &keys[1],
                _ => "",
            },
            on: n == page,
        })
        .collect();
    let right = match page {
        GOALS => {
            let j = &p.ui.screen.windows.journal;
            let goals = j.all.iter().filter(|e| e.section == Section::Goals);
            let (done, all) = goals.fold((0, 0), |(d, a), e| (d + usize::from(e.done), a + 1));
            format!("{done} of {all} finished")
        }
        LOG => log::count(&p.ui.screen.windows.journal.log),
        _ => String::new(),
    };
    let foot: &[(&str, &str)] = match page {
        LOG => &[("Click", "Keep in view"), ("Ctrl+C", "Copy")],
        _ => &[("Click", "Read"), ("Right-click", "More")],
    };
    // A low window gives the hints' row to the page; the count moves up.
    let low = p.ui.windows.place(WIN)[3] < LOW;
    let (keys, right, note) = if low {
        (&[][..], "", right.as_str())
    } else {
        (foot, right.as_str(), "")
    };
    let head = Head {
        title: "Journal",
        sub: note,
        tabs: &tabs,
        foot: Foot { keys, right },
        ..Head::default()
    };
    p.window(WIN, &head, |p, body| match page {
        LOG => log::show(g, p, body),
        _ => pages::show(g, p, body, page),
    });
}
