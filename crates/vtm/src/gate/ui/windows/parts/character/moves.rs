//! The moves of a member with their dice, and below them the row in which up to
//! four of them become one. What is asked of the game is asked in `look`.
use super::powers::{Look, TOP, acts, filters, heading, on_bar, put, use_now};
use super::*;
use crate::gate::{
    bar::Tile,
    canvas::RUBY,
    figures::arms::Beat,
    series::{Series, Step},
    tactics::Plan,
    ui::ask::Ask,
    ui::{
        look::{BAR, faint, plain, sign::Sign, strong},
        spot::{Track, Traits},
        tip::{Cost, Row as Said},
    },
};

mod cards;
mod combine;
mod own;
pub(in crate::gate) mod row;
mod words;
use cards::Card;
use combine::Form;
use vtm_game::rpg::dark_ages::Attack;
use words::{FILTERS, GROUPS, Only};

/// What a kept row brings step by step, for its button on the bar.
pub(in crate::gate) fn kept_rows(g: &Gate, row: Series) -> Vec<Said> {
    let mut rows = words::each(&g.drafted_figures(row));
    rows.push(Said::Text(combine::advice(g, row)));
    rows
}

/// Whether this window has taken over from the old one.
pub const READY: bool = true;

/// The filters, the signs that put a move into the row, the places of the row
/// and what is done with it.
const ONLY: u16 = 5600;
const PLUS: u16 = 5620;
const STEP: u16 = 5700;
const CROSS: u16 = 5704;
const STRIKE: u16 = 5710;
const KEEP: u16 = 5711;
const CLEAR: u16 = 5712;
const NAME: u16 = 5713;
const ROOM: u16 = 5714;
/// The questions: a name for the row, another name, gone for good.
const ASK_NAME: u16 = 5720;
const ASK_OTHER: u16 = 5721;
const ASK_GONE: u16 = 5722;
/// The name where the row has no room for its field: with it the row is kept.
const ASK_KEEP: u16 = 5723;
/// No more signs than this have a number.
const SIGNS: usize = 80;

const HIGH: f32 = 56.;
const PITCH: f32 = 64.;
const HEAD: f32 = 37.;
const GAP: f32 = 12.;
/// The narrowest card.
const LEAST: f32 = 245.;

#[derive(Default)]
pub struct State {
    only: Only,
    cards: Vec<Card>,
    who: Person,
    /// The leading member is shown. Only that one acts and has a row.
    leads: bool,
    /// Why another one cannot act.
    idle: String,
    /// The present target.
    foe: String,
    /// What the cards were read for, and which of them have their turn.
    about: Option<cards::Mark>,
    round: usize,
    pub row: row::Row,
    /// How the row stood in the last picture.
    form: Form,
    /// The own move a question is about.
    asked: Option<Series>,
}
impl State {
    fn at(&self, id: Id) -> Option<&Card> {
        match id {
            Id::Row(List::Moves, n) => self.cards.get(n as usize),
            _ => None,
        }
    }
    fn plus(&self, id: Id) -> Option<&Card> {
        let Id::Button(Button::Other(n)) = id else {
            return None;
        };
        self.cards.get(usize::from(n.checked_sub(PLUS)?))
    }
    /// The spots of a move: its card and the sign that puts it into the row.
    #[cfg(test)]
    pub(in crate::gate) fn spots(&self, plan: Plan) -> [Id; 2] {
        let n = self.cards.iter().position(|c| c.plan == plan).unwrap() as u16;
        let plus = Id::Button(Button::Other(PLUS + n));
        [Id::Row(List::Moves, n.into()), plus]
    }
    /// Why the row cannot be done, where it has no line to say so itself.
    fn untold(&self) -> Option<&'static str> {
        let quiet = self.leads && self.form == Form::Line && self.row.count() > 0;
        self.row.why.filter(|_| quiet)
    }
    fn off(&self, card: &Card) -> Option<String> {
        if !self.leads {
            return Some(self.idle.clone());
        }
        card.why.map(str::to_owned)
    }
    fn shown(&self, card: &Card, word: &str) -> bool {
        let fits = self.only == Only::All || card.only == self.only;
        fits && (word.is_empty() || card.found(word))
    }
}

/// What it does itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Strike,
    Keep,
    /// Into the row.
    Join(Plan),
    /// A step aims at this foe, or at whoever is the target then.
    Aim(u8, Option<usize>),
    Move(u8, u8),
    Remove(u8),
    /// An own move goes back into the row to be changed.
    Change(Series),
    Name,
    Rename(Series),
    Delete(Series),
}
fn deed(d: Deed) -> Does {
    Does::Order(Order::Deed(super::super::Deed::Moves(d)))
}
pub(in crate::gate) fn run(g: &mut Gate, h: &Handle, d: Deed) {
    let steps = g.ui.screen.windows.moves.row.steps;
    let next = match d {
        Deed::Strike => {
            match g.declare_row(h, steps) {
                Ok(()) => g.order(h, Order::Close(WIN)),
                Err(why) => g.note = why.into(),
            }
            return;
        }
        Deed::Keep => {
            let mine = &g.ui.screen.windows.moves;
            let nameless = mine.row.name.is_empty() && mine.form != Form::Full;
            if nameless && g.keep_reason(steps).is_none() {
                let now = g.own_name(steps);
                return ask_name(g, &now, "Name of the custom move", ASK_KEEP);
            }
            return keep(g);
        }
        Deed::Name => {
            let row = &g.ui.screen.windows.moves.row;
            let now = Some(&row.name).filter(|n| !n.is_empty());
            let now = now.or(row.stands.as_ref()).cloned().unwrap_or_default();
            return ask_name(g, &now, "Name of the custom move", ASK_NAME);
        }
        Deed::Rename(s) => {
            g.ui.screen.windows.moves.asked = Some(s);
            let now = g.own_name(s);
            return ask_name(g, &now, "Another name", ASK_OTHER);
        }
        Deed::Delete(s) => {
            g.ui.screen.windows.moves.asked = Some(s);
            let title = format!("Delete {}?", g.own_name(s));
            let text = "It also leaves the bar of everybody.";
            let then = Then::Game(ASK_GONE);
            let ask = Ask::confirm(&title, text, "Delete", "Keep it", then);
            return g.ui.question(ask);
        }
        Deed::Change(s) => {
            let name = g.own_name(s);
            let row = &mut g.ui.screen.windows.moves.row;
            row.name = if name == s.name() {
                String::new()
            } else {
                name
            };
            (row.steps, row.edits) = (s, Some(s));
            return;
        }
        Deed::Join(plan) => match row::steps_of(g, plan) {
            Some(new) => row::joined(steps, new, None),
            None => Err("This move stands alone."),
        },
        Deed::Aim(n, foe) => {
            let mut s = steps;
            if let Some(Some(Step::Attack(_, to))) = s.0.get_mut(usize::from(n)) {
                *to = foe;
            }
            Ok(s)
        }
        Deed::Move(from, to) => row::moved(steps, from.into(), to.into()),
        Deed::Remove(n) => Ok(row::without(steps, n.into())),
    };
    match next {
        Ok(s) => g.ui.screen.windows.moves.row.steps = s,
        Err(why) => g.note = why.into(),
    }
}
fn ask_name(g: &mut Gate, now: &str, title: &str, n: u16) {
    g.ui.question(Ask::name(title, now, Then::Game(n)));
}
fn keep(g: &mut Gate) {
    let row = &g.ui.screen.windows.moves.row;
    let (steps, name, old) = (row.steps, row.name.clone(), row.edits);
    match g.keep_own(steps, &name, old) {
        Ok(()) => {
            g.note = format!("{} is kept. It stands under Custom.", g.own_name(steps));
            let row = &mut g.ui.screen.windows.moves.row;
            // A new one is done with. What is built on from it is another one
            // and does not take its place.
            match old {
                Some(_) => row.edits = Some(steps.template()),
                None => row.name.clear(),
            }
        }
        Err(why) => g.note = why.into(),
    }
}

pub struct Own;
impl Page for Own {
    fn touch(&self, g: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
        let mine = &mut s.windows.moves;
        if !matches!(t.kind, Kind::Click(_)) {
            return vec![];
        }
        if let Some(card) = mine.plus(t.id) {
            return vec![deed(Deed::Join(card.plan))];
        }
        match t.id {
            Id::Button(Button::Other(n)) => match n {
                STRIKE => return vec![deed(Deed::Strike)],
                KEEP => return vec![deed(Deed::Keep)],
                CLEAR => mine.row.clear(),
                NAME => return vec![deed(Deed::Name)],
                _ if (ONLY..ONLY + 7).contains(&n) => {
                    mine.only = FILTERS[usize::from(n - ONLY)].0;
                }
                _ if (CROSS..CROSS + 4).contains(&n) => {
                    return vec![deed(Deed::Remove((n - CROSS) as u8))];
                }
                _ if (STEP..STEP + 4).contains(&n) => {
                    return next_aim(g, mine, n - STEP).into_iter().collect();
                }
                _ => (),
            },
            _ => {
                let Some(card) = mine.at(t.id).filter(|_| mine.leads) else {
                    return vec![];
                };
                // A riposte alone answers nothing. It only goes into the row.
                let Some(tile) = card.tile() else {
                    return vec![deed(Deed::Join(card.plan))];
                };
                return use_now(g.face(tile).3);
            }
        }
        vec![]
    }
    fn tip(&self, g: &Gate, s: &view::State, id: Id, long: bool) -> Option<Tip> {
        let mine = &s.windows.moves;
        if let Some(card) = mine.at(id) {
            return Some(cards::tip(g, mine, card, long));
        }
        if let Some(card) = mine.plus(id) {
            return Some(cards::plus_tip(g, mine, card));
        }
        let Id::Button(Button::Other(n)) = id else {
            return None;
        };
        cards::row_tip(g, mine, n, long)
    }
    fn menu(&self, g: &Gate, s: &view::State, id: Id) -> Option<(String, Vec<Line>)> {
        let mine = &s.windows.moves;
        if let Some(card) = mine.at(id) {
            return Some((card.name.clone(), cards::menu(g, mine, card)));
        }
        let Id::Button(Button::Other(n)) = id else {
            return None;
        };
        let n = n.checked_sub(STEP).filter(|&n| n < 4)?;
        cards::step_menu(g, mine, n as u8)
    }
    fn load(&self, _: &Gate, s: &view::State, id: Id) -> Option<Load> {
        let mine = &s.windows.moves;
        if let Some(card) = mine.at(id).filter(|_| mine.leads) {
            return Some(match (card.tile(), card.steps.and_then(|s| s.0[0])) {
                (None, Some(step)) => Load::Step(row::FRESH, step),
                _ => Load::Card(card.plan),
            });
        }
        let Id::Button(Button::Other(n)) = id else {
            return None;
        };
        let n = n.checked_sub(STEP).filter(|&n| n < 4)?;
        let step = mine.row.steps.0[usize::from(n)]?;
        Some(Load::Step(n as u8, step))
    }
    fn takes(&self, g: &Gate, s: &view::State, load: Load, onto: Id) -> Option<Verdict> {
        let at = combine::place(onto)?;
        let after = row::landed(g, s.windows.moves.row.steps, load, at)?;
        Some(row::verdict(after, at))
    }
    fn drop(&self, g: &Gate, s: &mut view::State, load: Load, onto: Id) -> Option<Vec<Does>> {
        let at = combine::place(onto)?;
        let row = &mut s.windows.moves.row;
        row.steps = row::landed(g, row.steps, load, at)?.ok()?;
        Some(vec![])
    }
    fn press(&self, _: &Gate, s: &mut view::State, key: Dik, _: Mods) -> Option<Vec<Does>> {
        let mine = &mut s.windows.moves;
        let last = mine.row.count().checked_sub(1).filter(|_| mine.leads)?;
        if key != Dik::BACK {
            return None;
        }
        mine.row.steps = row::without(mine.row.steps, last);
        Some(vec![])
    }
    fn look(&self, g: &mut Gate, s: &mut view::State, _: &Windows) {
        let who = s.windows.frame.who;
        cards::refresh(g, &mut s.windows.moves, who);
    }
    fn called(&self, g: &mut Gate, old: Panel) {
        let only = match old {
            Panel::Maneuvers(2) => Only::Ranged,
            Panel::Maneuvers(4) => Only::Support,
            _ => Only::All,
        };
        g.ui.screen.windows.moves.only = only;
    }
    fn reply(&self, g: &mut Gate, _: &Handle, n: u16, reply: &Reply) {
        let asked = g.ui.screen.windows.moves.asked;
        match (n, reply, asked) {
            (ASK_NAME, Reply::Name(name), _) => {
                g.ui.screen.windows.moves.row.name = name.trim().to_owned();
            }
            (ASK_KEEP, Reply::Name(name), _) => {
                let row = &mut g.ui.screen.windows.moves.row;
                // Its steps are no name of its own. They may still change.
                let name = name.trim();
                let own = name != row.steps.template().name();
                row.name = if own { name.to_owned() } else { String::new() };
                keep(g);
            }
            (ASK_OTHER, Reply::Name(name), Some(s)) => {
                g.name_own(s, name);
                let row = &mut g.ui.screen.windows.moves.row;
                if row.edits == Some(s) {
                    row.name = name.trim().to_owned();
                }
            }
            (ASK_GONE, Reply::Yes, Some(s)) => {
                g.note = format!("{} is deleted.", g.own_name(s));
                g.forget_own(s);
                let row = &mut g.ui.screen.windows.moves.row;
                row.edits = row.edits.filter(|&e| e != s);
            }
            _ => (),
        }
    }
}
/// A click on a step looks for the next foe.
fn next_aim(g: &Gate, mine: &State, n: u16) -> Option<Does> {
    let Some(Step::Attack(_, to)) = mine.row.steps.0[usize::from(n)] else {
        return None;
    };
    let foe = g.next_draft_target(to.or(g.plan_target()), 1)?;
    Some(deed(Deed::Aim(n as u8, Some(foe))))
}

/// The keys that work here and one remark, for the lower edge.
pub(in crate::gate) fn foot(_: &Gate, ui: &Ui) -> Low {
    let mine = &ui.screen.windows.moves;
    Low {
        keys: if mine.leads {
            vec![
                ("Drag".into(), "Into a step or onto the bar"),
                ("Click".into(), "Use"),
                ("Right-click".into(), "Menu"),
            ]
        } else {
            vec![("Right-click".into(), "Menu")]
        },
        right: if let Some(why) = mine.untold() {
            why.into()
        } else if mine.foe.is_empty() {
            "No target".into()
        } else {
            format!("Against {}", mine.foe)
        },
    }
}

enum Put {
    Head(usize),
    Card(usize),
    /// The hint where an own move comes from.
    Hint,
}
/// Where the groups and cards stand in a list of this width.
fn plan(mine: &State, word: &str, w: f32) -> (Vec<(Rect, Put)>, f32) {
    let columns = (((w + GAP) / (LEAST + GAP)).floor() as usize).clamp(1, 5);
    let wide = (w - GAP * (columns - 1) as f32) / columns as f32;
    let mut all = Vec::with_capacity(mine.cards.len() + GROUPS.len());
    let mut y = 0.;
    for (g, (only, ..)) in GROUPS.iter().enumerate() {
        let seen = mine.cards.iter().enumerate();
        let seen = seen.filter(|(_, c)| c.only == *only && mine.shown(c, word));
        let mut n = 0;
        let at = |n: usize| {
            let x = (n % columns) as f32 * (wide + GAP);
            [x, y + HEAD + (n / columns) as f32 * PITCH, wide, HIGH]
        };
        let from = all.len();
        for (c, _) in seen {
            all.push((at(n), Put::Card(c)));
            n += 1;
        }
        let own = *only == Only::Own && mine.leads && word.is_empty();
        // Among all moves an empty group would only point at the row below.
        if own && mine.only == Only::Own {
            all.push((at(n), Put::Hint));
            n += 1;
        }
        if n > 0 {
            all.insert(from, ([0., y, w, 28.], Put::Head(g)));
            y += HEAD + n.div_ceil(columns) as f32 * PITCH + 8.;
        }
    }
    (all, (y - 16.).max(0.))
}

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>, body: Rect, who: Person) {
    let mut mine = std::mem::take(&mut p.ui.screen.windows.moves);
    let form = Form::of(body);
    mine.form = form;
    let low = if mine.leads { form.high() } else { 40. };
    let [x, y, w, h] = body;
    let list = [x, y, w, h - low - 14.];
    combine::show(g, p, [x, y + h - low, w, low], form, &mine);
    let word = p.ui.search(WIN).text().trim().to_lowercase();
    // In a low window the filters scroll away with the list.
    let small = list[3] < super::powers::LOW;
    let top = if small { TOP } else { 0. };
    if !small {
        above(p, list, &mine);
    }
    let area = [x, y + TOP - top, w, list[3] - TOP + top];
    if mine.cards.is_empty() {
        p.nothing(area, &format!("{} has no moves here.", who.name()));
    } else {
        let tall = plan(&mine, &word, w).1 + top;
        let bar = if tall > area[3] { BAR } else { 0. };
        let (all, tall) = plan(&mine, &word, w - bar);
        p.scroll(Track::List(List::Moves), area, tall + top, |p, r, seen| {
            if small {
                above(p, r, &mine);
            }
            if all.is_empty() {
                p.nothing([r[0], r[1] + top, r[2], 60.], "Nothing here fits.");
            }
            for (at, what) in all {
                let r = [r[0] + at[0], r[1] + top + at[1], at[2], at[3]];
                if r[1] + r[3] < seen[0] - 4. || r[1] > seen[1] + 4. {
                    continue;
                }
                match what {
                    Put::Head(n) => heading(p, r, GROUPS[n].1, GROUPS[n].2),
                    Put::Card(n) => cards::show(p, r, n, &mine),
                    Put::Hint => hint(p, r),
                }
            }
        });
    }
    p.ui.screen.windows.moves = mine;
}
fn hint(p: &mut Paint<'_, '_>, r: Rect) {
    p.fill(r, 0x50100e15);
    p.dashes(r, 0xff57546a);
    let middle = r[1] + r[3] / 2.;
    p.c.sign(Sign::Plus, [r[0] + 21., middle - 10., 20., 20.], LABEL);
    let at = [r[0] + 62., r[1], r[2] - 70., r[3]];
    p.say(at, "Combine below", plain(16., LABEL));
}
/// The filters and the search field, in two lines where one is too short.
fn above(p: &mut Paint<'_, '_>, [x, y, w, _]: Rect, mine: &State) {
    let tabs = FILTERS.map(|(only, text)| (text, only == mine.only));
    let from = filters(p, [x, y], ONLY, &tabs) + GAP;
    let left = x + w - from;
    if left > 120. {
        p.search([from, y, left, 36.], WIN, "Search the moves");
    }
}
