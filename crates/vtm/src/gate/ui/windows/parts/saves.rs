//! Saved games: the list with pictures at the left, the chosen save large at
//! the right. Reading and writing stand in `gate/slots`; here is only what is
//! shown and what a click asks for.
//!
//! From the title, and among the saves of the preview, the window only loads.
use super::*;
use crate::gate::{
    Person, Phase,
    keys::Bind,
    resume,
    slots::{Kind as Origin, Save},
    ui::{
        ask::Ask,
        field::{Code, Entry},
        look::{Button as Knob, Size, hue::*, lean, plain, sign::Sign, strong, stud::Stud, title},
        spot::{Field, Track},
    },
};
use std::time::SystemTime;

mod draw;
pub(in crate::gate) use draw::show;

pub const READY: bool = true;
const WIN: Win = Win::Saves;

/// The numbers of the buttons.
const NEW: u16 = 7500;
const FILTERS: u16 = 7501;
const LOAD: u16 = 7510;
const OVER: u16 = 7511;
const RENAME: u16 = 7512;
const DELETE: u16 = 7513;
const BACK: u16 = 7514;
const KEEP: u16 = 7515;
const DROP: u16 = 7516;
const MINE: u16 = 7517;
const PREVIEW: u16 = 7518;
/// The questions. The place they are about stands in [`State::asked`].
const SURE_LOAD: u16 = 7600;
const SURE_DELETE: u16 = 7601;
const SURE_OVER: u16 = 7602;
/// Rows of deleted saves and faces in the list of the window.
const GONE: u32 = 1000;
const FACE: u32 = 2000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Filter {
    #[default]
    All,
    Own,
    Quick,
    Automatic,
    Deleted,
}
const EVERY: [Filter; 5] = [
    Filter::All,
    Filter::Own,
    Filter::Quick,
    Filter::Automatic,
    Filter::Deleted,
];
impl Filter {
    fn takes(self, kind: Origin) -> bool {
        match self {
            Self::All => true,
            Self::Own => kind == Origin::Own,
            Self::Quick => kind == Origin::Quick,
            Self::Automatic => kind == Origin::Automatic,
            Self::Deleted => false,
        }
    }
    fn word(self) -> &'static str {
        ["All", "Own", "Quick", "Automatic", "Deleted"][self as usize]
    }
    fn sign(self) -> Option<Sign> {
        match self {
            Self::All => None,
            Self::Own => Some(Sign::Quill),
            Self::Quick => Some(Sign::Quick),
            Self::Automatic => Some(Sign::Auto),
            Self::Deleted => Some(Sign::Trash),
        }
    }
}

/// The name that is being written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    New,
    Rename(usize),
}

#[derive(Default)]
pub struct State {
    pub filter: Filter,
    /// The place of the chosen save. The newest while none was chosen.
    pub chosen: Option<usize>,
    pub edit: Option<Edit>,
    /// The last thing that went wrong here, and where it was about.
    pub said: Option<String>,
    /// The save the open question is about.
    asked: Option<usize>,
    /// The save that is being loaded, and whether that was shown already.
    pub loading: Option<(usize, bool)>,
    open: bool,
    /// The old way into the window has read the folders already.
    called: bool,
    /// The chosen row has to come into sight.
    follow: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Load(usize),
    Over(usize),
    Delete(usize),
    Rename(usize),
    /// A new save of the player: its name is asked first.
    New,
    Commit,
    Cancel,
    /// The deleted save at this place of their list.
    Restore(usize),
    /// The saves of the preview, or the own ones.
    Folder(bool),
}

impl Gate {
    /// The window of the saves is open.
    pub(in crate::gate) fn saves_open(&self) -> bool {
        self.ui.windows.open(WIN)
    }
}

/// Only loading: from the title, and among the saves of the preview.
fn only_loads(g: &Gate) -> bool {
    g.startup
}
/// Why the game cannot be saved now.
fn no_save(g: &Gate) -> Option<&'static str> {
    if g.can_save_turn() {
        None
    } else if g.phase == Phase::Defeat {
        Some("There is nothing to save after a defeat.")
    } else if g.mid_scene() {
        Some("You can save when this scene is over.")
    } else {
        Some("Finish moving or wait for the next decision to save.")
    }
}
fn no_new(g: &Gate) -> Option<&'static str> {
    no_save(g).or_else(|| {
        let full = g.desk.slots.free().is_none();
        full.then_some("All your places are taken. Save over one or delete one.")
    })
}
/// The saves the filter lets through, the newest first.
pub fn listed(g: &Gate, filter: Filter) -> impl Iterator<Item = &Save> {
    let all = g.desk.slots.saves.iter().map(AsRef::as_ref);
    all.filter(move |s| filter.takes(s.kind))
}
/// The save shown large: the chosen one, or the first of the list.
pub fn chosen<'g>(g: &'g Gate, s: &State) -> Option<&'g Save> {
    let picked = s
        .chosen
        .and_then(|n| listed(g, s.filter).find(|x| x.slot == n));
    picked.or_else(|| listed(g, s.filter).next())
}
/// Someone in the save shown large whose portrait is still missing.
pub(in crate::gate) fn faces(g: &Gate) -> Option<Person> {
    let shown = || chosen(g, &g.ui.screen.windows.saves);
    let all = &g.saves_open().then(shown)??.facts.party;
    let missing = |p: &&Person| !g.hud.views.ready((**p).into());
    all.iter().find(missing).copied()
}
/// The deleted save shown large, by its place in their list.
fn chosen_gone(g: &Gate, s: &State) -> Option<usize> {
    let n = s.chosen.unwrap_or(0);
    let many = g.desk.slots.deleted.len();
    (many > 0).then(|| n.min(many - 1))
}
fn label(slot: usize) -> String {
    resume::slot_label(slot)
}

// --- what can be done with a save -----------------------------------------
fn no_load(s: &Save) -> Option<&'static str> {
    s.damaged
        .is_some()
        .then_some("This save is damaged and cannot be loaded.")
}
/// Why the game may not write into this place.
fn not_own(s: &Save) -> Option<&'static str> {
    (s.kind != Origin::Own).then_some("The game writes this save itself.")
}
fn no_over<'a>(g: &'a Gate, s: &Save) -> Option<&'a str> {
    not_own(s).or_else(|| no_save(g))
}
fn no_rename(s: &Save) -> Option<&'static str> {
    not_own(s).or_else(|| {
        s.damaged
            .is_some()
            .then_some("This save is damaged and cannot get a new name.")
    })
}
fn no_delete(s: &Save) -> Option<&'static str> {
    (s.slot == 0).then_some("The autosave belongs to the running game.")
}

fn order(d: Deed) -> Does {
    Does::Order(Order::Deed(super::Deed::Saves(d)))
}

/// Place, date and playing time, as far as the save knows them.
fn when(s: &Save, now: SystemTime) -> Vec<String> {
    let mut all = vec![s.date(now)];
    if !s.place.is_empty() {
        all = vec![s.place.clone(), s.since(now)];
    }
    all.extend(s.playing_time());
    all
}
/// Place and date for a sentence. A damaged save does not know its place.
fn made(s: &Save, now: SystemTime) -> String {
    if s.place.is_empty() {
        s.date(now)
    } else {
        format!("{}, {}", s.place, s.since(now))
    }
}
/// "Your turn, round 3" of a save made in a fight, or nothing.
fn turn(s: &Save) -> Option<&str> {
    let part = s.detail.split("  /  ").nth(1)?;
    (part != "Exploring").then_some(part)
}

fn say(g: &mut Gate, line: String) {
    g.ui.screen.windows.saves.said = Some(line);
}
fn state(g: &mut Gate) -> &mut State {
    &mut g.ui.screen.windows.saves
}
/// Puts a name into the field and the caret with it.
fn write(g: &mut Gate, edit: Edit, name: &str) {
    *g.ui.search(WIN) = Entry::new(name, 40);
    g.ui.write_in(WIN);
    let s = state(g);
    (s.edit, s.said, s.follow) = (Some(edit), None, true);
}
fn finish(g: &mut Gate) {
    state(g).edit = None;
    if g.ui.focus == Some(Field::Search(WIN)) {
        g.ui.focus = None;
    }
}
/// Loading is shown first and done with the next picture.
fn load(g: &mut Gate, slot: usize) {
    let s = state(g);
    (s.loading, s.said) = (Some((slot, false)), None);
}
/// What is gone when the game is left as it is.
pub(super) fn lost(g: &Gate, now: SystemTime) -> String {
    let newest = g.desk.slots.saves.first().map(|s| s.since(now));
    match newest.filter(|d| d != "just now") {
        Some(d) => format!("What you did since your last save, {d}, is lost."),
        None => "What you did since your last save is lost.".into(),
    }
}
/// A save in the tooltip of a row that loads it.
pub(super) fn told(s: &Save, now: SystemTime) -> Tip {
    Tip {
        title: s.title(),
        foot: when(s, now).join(", "),
        ..Tip::default()
    }
}
/// Loading loses what happened since the last save, unless there is nothing.
fn loses(g: &Gate) -> bool {
    !g.startup && g.phase != Phase::Defeat
}

pub(in crate::gate) fn run(g: &mut Gate, _: &Handle, d: Deed) {
    let now = SystemTime::now();
    match d {
        Deed::Load(slot) => {
            let Some(save) = g.desk.slots.get(slot) else {
                return;
            };
            if save.damaged.is_some() || g.ui.screen.windows.saves.loading.is_some() {
                return;
            }
            if !loses(g) {
                load(g, slot);
                return;
            }
            let text = lost(g, now);
            let about = format!("{}, {}", save.title(), when(save, now).join(", "));
            let ask = Ask::confirm(
                "Load this save?",
                &text,
                "Load",
                "Cancel",
                Then::Game(SURE_LOAD),
            );
            state(g).asked = Some(slot);
            g.ui.question(ask.about(&about, None));
        }
        Deed::Over(slot) => {
            let Some(save) = g.desk.slots.get(slot) else {
                return;
            };
            if no_over(g, save).is_some() {
                return;
            }
            let title = format!("Save over {}?", save.title());
            let text = format!(
                "{}. The game as it is now takes its place.",
                made(save, now)
            );
            let ask = Ask::confirm(
                &title,
                &text,
                "Save over it",
                "Cancel",
                Then::Game(SURE_OVER),
            );
            state(g).asked = Some(slot);
            g.ui.question(ask);
        }
        Deed::Delete(slot) => {
            let Some(save) = g.desk.slots.get(slot) else {
                return;
            };
            if only_loads(g) || no_delete(save).is_some() {
                return;
            }
            let title = format!("Delete {}?", save.title());
            let text = format!(
                "{}. It goes to the deleted saves and can be brought back.",
                made(save, now)
            );
            let then = Then::Game(SURE_DELETE);
            state(g).asked = Some(slot);
            g.ui.question(Ask::confirm(&title, &text, "Delete", "Cancel", then));
        }
        Deed::New => {
            if only_loads(g) {
                return;
            }
            if let Some(why) = no_new(g) {
                say(g, why.into());
                return;
            }
            let name = g.suggest_name();
            let s = state(g);
            (s.filter, s.chosen) = (Filter::All, None);
            write(g, Edit::New, &name);
        }
        Deed::Rename(slot) => {
            let Some(save) = g.desk.slots.get(slot) else {
                return;
            };
            if only_loads(g) || no_rename(save).is_some() {
                return;
            }
            let name = save.title();
            state(g).chosen = Some(slot);
            write(g, Edit::Rename(slot), &name);
        }
        Deed::Commit => commit(g),
        Deed::Cancel => finish(g),
        Deed::Restore(n) => {
            let Some(file) = g.desk.slots.deleted.get(n).map(|d| d.file.clone()) else {
                return;
            };
            match g.restore_slot(&file) {
                Ok(()) => state(g).said = None,
                Err(e) => say(g, e),
            }
        }
        Deed::Folder(preview) => {
            if !g.startup || preview && g.hud.playtest.is_none() {
                return;
            }
            g.hud.browsing_playtest = preview;
            g.refresh_slots();
            let s = state(g);
            (s.filter, s.chosen, s.said) = (Filter::All, None, None);
        }
    }
}
fn commit(g: &mut Gate) {
    let Some(edit) = state(g).edit else { return };
    let name = g.ui.search(WIN).text().trim().to_owned();
    let (slot, done) = match edit {
        Edit::New => {
            let Some(slot) = g.desk.slots.free() else {
                return;
            };
            let name = if name.is_empty() {
                g.suggest_name()
            } else {
                name
            };
            (slot, g.save_as(slot, &name))
        }
        Edit::Rename(slot) => (slot, g.rename_slot(slot, &name)),
    };
    match done {
        Ok(()) => {
            finish(g);
            let s = state(g);
            (s.chosen, s.said, s.follow) = (Some(slot), None, true);
        }
        // The name stays in the field for another try.
        Err(e) => {
            say(g, e);
            g.ui.write_in(WIN);
        }
    }
}

pub struct Own;
impl Page for Own {
    fn touch(&self, g: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
        let Kind::Click(clicks) = t.kind else {
            return vec![];
        };
        let mine = &mut s.windows.saves;
        match t.id {
            Id::Row(List::Saves, n) if n >= FACE => vec![],
            Id::Row(List::Saves, n) if n >= GONE => {
                mine.chosen = Some((n - GONE) as usize);
                if clicks == 2 {
                    vec![order(Deed::Restore((n - GONE) as usize))]
                } else {
                    vec![]
                }
            }
            Id::Row(List::Saves, n) => {
                let slot = n as usize;
                if mine.edit.is_some_and(|e| e != Edit::Rename(slot)) {
                    mine.edit = None;
                }
                mine.chosen = Some(slot);
                if clicks == 2 {
                    vec![order(Deed::Load(slot))]
                } else {
                    vec![]
                }
            }
            // The second click of a double click is no second order.
            Id::Button(_) if clicks > 1 => vec![],
            Id::Button(Button::Other(n)) => {
                if let Some(f) = n.checked_sub(FILTERS)
                    && let Some(&f) = EVERY.get(usize::from(f))
                {
                    if mine.filter != f {
                        (mine.filter, mine.chosen, mine.edit) = (f, None, None);
                    }
                    return vec![];
                }
                let slot = chosen(g, mine).map(|s| s.slot);
                let of = |d: fn(usize) -> Deed| slot.map(|n| vec![order(d(n))]).unwrap_or_default();
                match n {
                    NEW => vec![order(Deed::New)],
                    LOAD => of(Deed::Load),
                    OVER => of(Deed::Over),
                    RENAME => of(Deed::Rename),
                    DELETE => of(Deed::Delete),
                    BACK => chosen_gone(g, mine)
                        .map(|n| vec![order(Deed::Restore(n))])
                        .unwrap_or_default(),
                    KEEP => vec![order(Deed::Commit)],
                    DROP => vec![order(Deed::Cancel)],
                    MINE => vec![order(Deed::Folder(false))],
                    PREVIEW => vec![order(Deed::Folder(true))],
                    _ => vec![],
                }
            }
            _ => vec![],
        }
    }

    fn press(&self, g: &Gate, s: &mut view::State, k: Dik, m: Mods) -> Option<Vec<Does>> {
        let mine = &mut s.windows.saves;
        // While a name is written every key is meant for it.
        if mine.edit.is_some() {
            return match Code::of(k) {
                Some(Code::Enter) => Some(vec![order(Deed::Commit)]),
                Some(Code::Esc) => Some(vec![order(Deed::Cancel)]),
                Some(Code::F(_)) => None,
                _ => Some(vec![]),
            };
        }
        if m.ctrl || m.alt {
            return None;
        }
        let gone = mine.filter == Filter::Deleted;
        let keys: Vec<usize> = if gone {
            (0..g.desk.slots.deleted.len()).collect()
        } else {
            listed(g, mine.filter).map(|s| s.slot).collect()
        };
        let current = if gone {
            chosen_gone(g, mine)
        } else {
            chosen(g, mine).map(|s| s.slot)
        };
        let at = current.and_then(|c| keys.iter().position(|&k| k == c));
        let step = |to: usize, mine: &mut State| {
            if let Some(&n) = keys.get(to) {
                (mine.chosen, mine.follow) = (Some(n), true);
            }
            Some(vec![])
        };
        let save = current.filter(|_| !gone);
        let on = |d: fn(usize) -> Deed| Some(save.map(|n| vec![order(d(n))]).unwrap_or_default());
        let last = keys.len().saturating_sub(1);
        match k {
            Dik::UP => step(at.map_or(0, |a| a.saturating_sub(1)), mine),
            Dik::DOWN => step(at.map_or(0, |a| (a + 1).min(last)), mine),
            Dik::HOME => step(0, mine),
            Dik::END => step(last, mine),
            Dik::LEFT | Dik::RIGHT => {
                let shown: Vec<Filter> = filters(g).collect();
                let now = shown.iter().position(|&f| f == mine.filter).unwrap_or(0);
                let next = if k == Dik::LEFT {
                    now.saturating_sub(1)
                } else {
                    (now + 1).min(shown.len() - 1)
                };
                if shown[next] != mine.filter {
                    (mine.filter, mine.chosen, mine.follow) = (shown[next], None, true);
                }
                Some(vec![])
            }
            Dik::RETURN | Dik::NUMPADENTER if gone => Some(
                current
                    .map(|n| vec![order(Deed::Restore(n))])
                    .unwrap_or_default(),
            ),
            Dik::RETURN | Dik::NUMPADENTER => on(Deed::Load),
            Dik::DELETE => on(Deed::Delete),
            Dik::F2 => on(Deed::Rename),
            Dik::O => on(Deed::Over),
            Dik::N => Some(vec![order(Deed::New)]),
            _ => None,
        }
    }

    fn menu(&self, g: &Gate, _: &view::State, id: Id) -> Option<(String, Vec<Line>)> {
        let Id::Row(List::Saves, n) = id else {
            return None;
        };
        if n >= FACE {
            return None;
        }
        if n >= GONE {
            let d = g.desk.slots.deleted.get((n - GONE) as usize)?;
            let back = order(Deed::Restore((n - GONE) as usize));
            let line = Line::new("Bring back", back).key("Enter").main();
            return Some((d.title.clone(), vec![line]));
        }
        let slot = n as usize;
        let save = g.desk.slots.get(slot)?;
        let row = |text: &str, d: Deed, key: &str, why: Option<&str>| {
            let line = Line::new(text, order(d)).key(key);
            why.map_or(line.clone(), |w| line.off(w))
        };
        let mut rows = vec![row("Load", Deed::Load(slot), "Enter", no_load(save)).main()];
        if !only_loads(g) {
            let why = no_over(g, save);
            rows.push(row("Save over it", Deed::Over(slot), "O", why).gap());
            rows.push(row("Rename", Deed::Rename(slot), "F2", no_rename(save)));
            rows.push(row("Delete", Deed::Delete(slot), "Del", no_delete(save)).gap());
        }
        Some((save.title(), rows))
    }

    fn tip(&self, g: &Gate, _: &view::State, id: Id, _: bool) -> Option<Tip> {
        let Id::Row(List::Saves, n) = id else {
            return None;
        };
        if n >= FACE {
            let (slot, who) = (((n - FACE) / 10) as usize, ((n - FACE) % 10) as usize);
            let person = *g.desk.slots.get(slot)?.facts.party.get(who)?;
            return Some(Tip {
                title: person.name().into(),
                kind: "In the company when this was saved".into(),
                ..Tip::default()
            });
        }
        if n >= GONE {
            let d = g.desk.slots.deleted.get((n - GONE) as usize)?;
            return Some(Tip {
                title: d.title.clone(),
                kind: "Deleted. Double-click to bring it back.".into(),
                ..Tip::default()
            });
        }
        let save = g.desk.slots.get(n as usize)?;
        let kind = match &save.damaged {
            Some(_) => "Damaged".to_owned(),
            None => format!("{}. Double-click to load.", save.kind.name()),
        };
        Some(Tip {
            title: save.title(),
            kind,
            ..Tip::default()
        })
    }

    fn look(&self, _: &mut Gate, s: &mut view::State, _: &Windows) {
        if let Some((_, shown)) = &mut s.windows.saves.loading {
            *shown = true;
        }
    }

    fn watch(&self, g: &mut Gate, _: &Handle) {
        let open = g.ui.windows.open(WIN);
        let mine = state(g);
        let was = std::mem::replace(&mut mine.open, open);
        if !open {
            mine.called = false;
            if was {
                (mine.edit, mine.said, mine.loading) = (None, None, None);
                if g.ui.focus == Some(Field::Search(WIN)) {
                    g.ui.focus = None;
                }
                // "Continue" means the saves of the player, never the preview
                // whose list was looked at.
                if g.hud.browsing_playtest && g.reload.is_none() {
                    g.hud.browsing_playtest = false;
                    g.refresh_slots();
                }
            }
            return;
        }
        if !was {
            if !std::mem::take(&mut mine.called) {
                g.find_preview();
            }
            g.refresh_slots();
            g.ask_picture();
        }
        if let Some((slot, true)) = state(g).loading {
            state(g).loading = None;
            if let Err(e) = g.load_slot(slot) {
                say(g, e);
            }
        }
    }

    fn called(&self, g: &mut Gate, _: Panel) {
        g.find_preview();
        state(g).called = true;
    }

    fn reply(&self, g: &mut Gate, _: &Handle, n: u16, reply: &Reply) {
        let Some(slot) = state(g).asked.take() else {
            return;
        };
        if *reply != Reply::Yes {
            return;
        }
        if n == SURE_OVER {
            let Some(save) = g.desk.slots.get(slot) else {
                return;
            };
            let name = save.name.clone();
            match g.save_as(slot, &name) {
                Ok(()) => state(g).said = None,
                Err(e) => say(g, e),
            }
        } else if n == SURE_DELETE {
            match g.delete_slot(slot) {
                Ok(()) => {
                    let s = state(g);
                    (s.chosen, s.edit, s.said) = (None, None, None);
                }
                Err(e) => say(g, e),
            }
        } else if n == SURE_LOAD {
            load(g, slot);
        }
    }
}

/// The filters that have a place in the line: the deleted ones only if there
/// are any to bring back.
fn filters(g: &Gate) -> impl Iterator<Item = Filter> {
    let gone = !only_loads(g) && !g.desk.slots.deleted.is_empty();
    EVERY
        .into_iter()
        .filter(move |&f| f != Filter::Deleted || gone)
}
