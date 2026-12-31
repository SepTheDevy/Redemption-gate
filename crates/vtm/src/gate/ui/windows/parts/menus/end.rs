//! A defeat and the end of a chapter: the picture goes dark, one large word
//! says which of the two, below it stands what the game knows about it, and the
//! answers come a moment later, so that no hasty click takes one.
use super::rows::{self, Row, Which, row};
use super::title::deed;
use super::*;
use crate::gate::ui::{
    field::Code,
    gesture::Ms,
    look::{Item as Card, hue::*, strong, title},
    spot::Reason,
    tip::Tip,
};
use crate::gate::{
    inventory::{Item, Slot},
    training::{BOOKS, chapter},
};

/// No answer can be taken before this.
const GUARD: Ms = 400;
/// The faces and finds, beside the rows.
const FACE: u16 = 7870;
const FIND: u16 = 7880;
const SHOWN: usize = 7;
/// The answers: how high, and how far above the lower edge.
const HIGH: f32 = 60.;
const FOOT: f32 = 33.;

#[derive(Default)]
pub(super) struct State {
    /// A chapter was won and nobody went on yet.
    won: bool,
    /// What the screen says, while it is open.
    facts: Option<Facts>,
    /// When it was drawn first, and whether its answers are there.
    since: Option<Ms>,
    ready: bool,
}
impl State {
    pub fn won(&mut self) {
        self.won = true;
    }
}

struct Member {
    person: Person,
    gained: String,
    left: String,
    fell: bool,
}
struct Facts {
    won: bool,
    line: String,
    more: String,
    members: Vec<Member>,
    book: &'static str,
    town: &'static str,
    counted: Vec<(&'static str, String)>,
    finds: Vec<(Item, u32)>,
}

/// Whether the new screen draws the end instead of the old box.
pub(in crate::gate) fn ends(g: &Gate) -> bool {
    g.new_screen() && READY
}

impl Gate {
    /// The results sheet catches input before its buttons appear.
    pub(in crate::gate) fn waiting_for_results(&self) -> bool {
        ends(self)
            && if self.ui.windows.open(Win::End) {
                !self.ui.screen.windows.menus.end.ready
            } else {
                // The game can finish between two HUD paints.
                self.phase == Phase::Defeat && self.panel == Panel::World
            }
    }
}

/// Everybody of the party, the one who leads first.
fn people(c: &crate::gate::Campaign) -> Vec<Person> {
    let others = c.party.others.iter().map(|m| m.person);
    std::iter::once(c.party.lead).chain(others).collect()
}
fn names(all: &[Person]) -> String {
    let names: Vec<&str> = all.iter().map(|p| p.name()).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}
/// How many of a thing the party has.
fn held(c: &crate::gate::Campaign, i: Item) -> u32 {
    let others = c.party.others.iter().map(|m| u32::from(m.bag.count(i)));
    u32::from(c.bag.count(i)) + others.sum::<u32>()
}

/// Everybody of the party: what this book brought each, what each has still to
/// spend and who is down.
fn members(g: &Gate, book: usize) -> Vec<Member> {
    let c = &g.campaign;
    let mut one = c.ledger();
    for (i, awards) in one.0.iter_mut().enumerate() {
        if i != book {
            *awards = Default::default();
        }
    }
    let gained = one.earned();
    let member = |(i, person): (usize, Person)| {
        let left = c.sheet(i).available_xp();
        let team = g.units.iter().take(g.team());
        let mut down = team.filter(|u| !u.alive());
        Member {
            person,
            gained: format!("+{gained}"),
            left: if left == 0 {
                "all spent".into()
            } else {
                format!("{left} to spend")
            },
            fell: down.any(|u| u.person == Some(person)),
        }
    };
    people(c).into_iter().enumerate().map(member).collect()
}

fn facts(g: &Gate, won: bool) -> Facts {
    let c = &g.campaign;
    let book = chapter(c.journey.room);
    let mut facts = Facts {
        won,
        line: String::new(),
        more: String::new(),
        members: vec![],
        book: BOOKS[book],
        town: c.region(),
        counted: vec![],
        finds: vec![],
    };
    facts.members = members(g, book);
    if !won {
        facts.line = g.defeat() + ".";
        facts.more = if g.lost_soul().is_some() {
            "No Humanity is left. Go back and choose another way.".into()
        } else if g.checkpoint.bag.get(Slot::Body).is_some() {
            "Check your armour and shield before trying again.".into()
        } else if let Some(name) = g.checkpoint.bag.spare_armor().map(Item::name) {
            format!("No armour equipped. {name} is in your bag.")
        } else {
            "No body armour. Look for protection or supplies before fighting.".into()
        };
        return facts;
    }
    facts.line = if c.city() {
        c.title().to_string()
    } else if c.staked {
        "Ahzra lies paralysed by your stake.".into()
    } else {
        "You defeated Ahzra in the crypt.".into()
    };
    let before = people(&g.checkpoint);
    let now = people(c);
    let joined: Vec<Person> = now
        .iter()
        .copied()
        .filter(|p| !before.contains(p))
        .collect();
    let team = g.units.iter().take(g.team());
    let fell: Vec<&str> = team.filter(|u| !u.alive()).map(|u| u.name()).collect();
    let mut news = Vec::new();
    if !joined.is_empty() {
        news.push(format!("{} joined.", names(&joined)));
    }
    if !fell.is_empty() {
        news.push(format!("{} fell.", fell.join(", ")));
    }
    facts.more = news.join(" ");

    let goals = crate::gate::story::goals::entries(c);
    let here: Vec<bool> = goals
        .iter()
        .filter(|e| e.section == crate::gate::story::goals::Section::Goals)
        .filter(|e| e.chapter == facts.town)
        .map(|e| e.done)
        .collect();
    if !here.is_empty() {
        let done = here.iter().filter(|&&d| d).count();
        facts
            .counted
            .push(("Goals done", format!("{done} of {}", here.len())));
    }
    if !c.city() {
        facts
            .counted
            .push(("Foes defeated", format!("{} of 59", c.total())));
        facts.counted.push(("Rounds", c.rounds.to_string()));
    }
    let coins = if c.currency() == "cash" {
        "Cash"
    } else {
        "Silver"
    };
    facts.counted.push((coins, c.bag.wealth().to_string()));
    if let Some(played) = crate::gate::slots::span(c.played.0 / 1000) {
        facts.counted.push(("Time played", played));
    }

    let mut finds: Vec<(Item, u32)> = Item::ALL
        .iter()
        .copied()
        .filter(|&i| !matches!(i, Item::Silver | Item::Gold))
        .filter_map(|i| {
            let more = held(c, i).saturating_sub(held(&g.checkpoint, i));
            (more > 0).then_some((i, more))
        })
        .collect();
    // Things to wear and wield first.
    finds.sort_by_key(|&(i, _)| i.slot().is_none());
    finds.truncate(SHOWN);
    facts.finds = finds;
    facts
}

pub(super) fn rows(g: &Gate, s: &State) -> Vec<Row> {
    let act = |a| Does::Act(a);
    let menu = row("Menu", act(Action::Open(Panel::Menu)));
    if s.facts.as_ref().is_some_and(|f| f.won) {
        let on = if g.campaign.returning() {
            row("Return to Prague", deed(Deed::ReturnToPrague))
        } else {
            row("Keep exploring", deed(Deed::Stay))
        };
        return vec![menu, on];
    }
    let newest = g.desk.slots.newest().map(|s| s.slot);
    let mut load = row(
        "Load the last save",
        deed(Deed::Load(newest.unwrap_or_default())),
    );
    if newest.is_none() {
        load.off = Some("No save yet");
    }
    vec![
        row("Try again, bag open", act(Action::Prepare)),
        load,
        menu,
        row("Try again", act(Action::Restart)),
    ]
}

pub(super) fn stay(g: &mut Gate) {
    let now = g.ui.wire.now;
    state(g).end.won = false;
    g.ui.windows.close(Win::End, now);
}

/// Opens the screen when the game is at such an end and nothing else is open,
/// and takes it away when the game has left it.
pub(super) fn watch(g: &mut Gate) {
    let now = g.ui.wire.now;
    let defeat = g.phase == Phase::Defeat;
    if g.startup {
        state(g).end.won = false;
    }
    let due = !g.startup && (defeat || state(g).end.won);
    let open = g.ui.windows.get(Win::End).is_some_and(|w| w.dies.is_none());
    if !due {
        if open {
            g.ui.windows.close(Win::End, now);
        }
        let end = &mut state(g).end;
        (end.facts, end.since, end.ready) = (None, None, false);
        return;
    }
    // The end of a chapter opens the window before its words are there.
    let filled = open && state(g).end.facts.is_some();
    if filled || g.panel != Panel::World || g.reload.is_some() || super::holds(g) {
        return;
    }
    // A window somebody opened from here has the screen until it is closed.
    if !open && g.ui.windows.front().is_some_and(|w| w.large()) {
        return;
    }
    let facts = facts(g, !defeat);
    let s = state(g);
    // The mark starts on the way on, which is the last row.
    let last = if facts.won { 1 } else { 3 };
    s.mark = rows::Mark::default();
    s.mark.on(Which::End, last);
    (s.end.facts, s.end.since, s.end.ready) = (Some(facts), None, false);
    if !open {
        g.ui.windows.show(Win::End, 0, now);
    }
}

pub(super) fn press(g: &Gate, s: &mut super::State, k: Dik, m: Mods) -> Option<Vec<Does>> {
    // Quick save and load stay at hand, the rest waits for the answers.
    let code = Code::of(k);
    if matches!(code, Some(Code::F(_))) {
        return None;
    }
    let rows = rows(g, &s.end);
    if !s.end.ready {
        return Some(vec![]);
    }
    let four = rows.len() == 4;
    let at = s.mark.at.min(rows.len().saturating_sub(1));
    // Two rows of two: up and down go between them.
    match code {
        Some(Code::Up | Code::Down) if four => {
            s.mark.at = (at + 2) % 4;
            return Some(vec![]);
        }
        Some(Code::Left) => {
            s.mark.at = if four { at ^ 1 } else { 0 };
            return Some(vec![]);
        }
        Some(Code::Right) => {
            s.mark.at = if four { at ^ 1 } else { 1 };
            return Some(vec![]);
        }
        // Esc goes on after a chapter. A defeat cannot be put away.
        Some(Code::Esc) => {
            let on = s.end.facts.as_ref().is_some_and(|f| f.won);
            return Some(if on { vec![deed(Deed::Stay)] } else { vec![] });
        }
        // Space hurries the foes. Whoever still taps it when somebody falls
        // must not start the fight again unread.
        Some(Code::Space) if four => return Some(vec![]),
        _ => {}
    }
    let fire = s.mark.key(k, m, &rows)?;
    Some(match rows.get(s.mark.at) {
        Some(row) if fire && row.off.is_none() => vec![row.does],
        _ => vec![],
    })
}

pub(super) fn tip(_: &Gate, s: &super::State, id: Id) -> Option<Tip> {
    let Id::Button(Button::Other(n)) = id else {
        return None;
    };
    let facts = s.end.facts.as_ref()?;
    let &(item, more) = facts.finds.get(usize::from(n.checked_sub(FIND)?))?;
    Some(Tip {
        icon: Some(item.icon()),
        title: item.name().to_string(),
        foot: if more > 1 {
            format!("{more} of them")
        } else {
            String::new()
        },
        ..Tip::default()
    })
}

pub(in crate::gate) fn end(g: &Gate, p: &mut Paint<'_, '_>) {
    let now = p.now;
    let s = &mut p.ui.screen.windows.menus;
    let since = *s.end.since.get_or_insert(now);
    let ready = now.saturating_sub(since) >= GUARD;
    s.end.ready = ready;
    let rows = rows(g, &s.end);
    let failed = s.failed.clone();
    // The facts are lent to the picture and handed back after it.
    let Some(facts) = s.end.facts.take() else {
        return;
    };
    p.menu_window(Win::End, |p, [x, y, w, h]| {
        let mid = x + w / 2.;
        let (word, color) = if facts.won {
            ("Victory", IVORY)
        } else {
            ("Defeat", RED)
        };
        // A low picture moves the head up.
        let low = h < 648.;
        let [head, rule, first] = if low {
            [30., 100., 116.]
        } else {
            [65., 137., 158.]
        };
        p.say(
            [x + 40., y + head, w - 80., 66.],
            word,
            title(56., color).center(),
        );
        p.cross_rule([mid, y + rule], 230.);
        let mut at = y + first;
        at += p.lines(
            [x + 60., at, w - 120.],
            &facts.line,
            2,
            strong(20., IVORY).center(),
        );
        // Why a save could not be loaded matters more than the advice.
        let (more, tone) = if failed.is_empty() {
            (&facts.more, LABEL)
        } else {
            (&failed, RED)
        };
        if !more.is_empty() {
            at += 6.;
            at += p.lines([x + 60., at, w - 120.], more, 3, strong(16., tone).center());
        }
        // The columns stand at a fixed height unless the words above need it.
        let under = at + 8.;
        let heads = if low { under } else { under.max(y + 206.) };
        // What would reach the answers is left out.
        let most = y + h - FOOT - HIGH - 6.;
        if facts.won {
            let apart = if low { 40. } else { 48. };
            won(p, &facts, [x, heads, w], apart, most);
        } else {
            fallen(p, &facts, [x, heads + 16., w], most);
        }
        if ready {
            answers(p, &rows, [x, y + h, w]);
        } else {
            // The pointer may rest where an answer will come.
            let mark = &mut p.ui.screen.windows.menus.mark;
            mark.on(Which::End, rows.len() - 1);
        }
    });
    p.ui.screen.windows.menus.end.facts = Some(facts);
}

/// A heading with its line beside it, which ends at `to`.
fn heading(p: &mut Paint<'_, '_>, [x, y]: [f32; 2], text: &str, to: f32) {
    let ink = title(24., IVORY);
    let long = p.wide(text, ink);
    p.say([x, y, long + 1., 30.], text, ink);
    let from = x + long + 18.;
    if to > from {
        p.fill([from, y + 15., to - from, 1.], 0xff6d6b7b);
    }
}

/// What the chapter brought: experience on the left, the rest on the right,
/// below both the things found.
fn won(p: &mut Paint<'_, '_>, facts: &Facts, [x, y, w]: [f32; 3], apart: f32, most: f32) {
    let (label, value) = (strong(16., LABEL), strong(17., IVORY));
    let wide = (w - 184.) / 2.;
    let (left, right) = (x + 64., x + w - 64. - wide);
    heading(p, [left, y], "Experience", left + wide);
    heading(p, [right, y], &format!("In {}", facts.book), right + wide);
    let line = 0x30d8_d6e2;
    for (i, m) in facts.members.iter().enumerate().take(4) {
        let at = y + 34. + i as f32 * apart;
        let mid = at + apart / 2.;
        let size = apart - 8.;
        let id = Id::Button(Button::Other(FACE + i as u16));
        p.face([left + size / 2., mid], size, id, m.person, false, None);
        let row = [left + size + 16., at, wide - size - 236., apart];
        p.say(row, m.person.name(), value);
        p.say(
            [left + wide - 220., at, 92., apart],
            &m.gained,
            strong(18., AMBER).right(),
        );
        p.say(
            [left + wide - 116., at, 116., apart],
            &m.left,
            strong(15., LABEL).right(),
        );
        if i < 3 {
            p.fill([left, at + apart - 1., wide, 1.], line);
        }
    }
    // As high as the four faces beside them, also when they are five.
    let rows = facts.counted.len();
    let each = (4. * apart / rows.max(4) as f32).floor();
    for (i, (what, n)) in facts.counted.iter().enumerate() {
        let at = y + 34. + i as f32 * each;
        p.say([right, at, wide, each], what, label);
        p.say([right, at, wide, each], n, value.right());
        if i + 1 < rows {
            p.fill([right, at + each - 1., wide, 1.], line);
        }
    }
    let top = y + 34. + 4. * apart + 14.;
    if facts.finds.is_empty() || top + 56. > most {
        return;
    }
    let step = 62.;
    let from = right + wide - (facts.finds.len() as f32 * step - 6.);
    heading(p, [left, top + 13.], "New finds", from - 18.);
    for (i, &(item, more)) in facts.finds.iter().enumerate() {
        let r = [from + i as f32 * step, top, 56., 56.];
        let id = Id::Button(Button::Other(FIND + i as u16));
        let feel = p.feel(id);
        p.put(r, id, Traits::TIP);
        let mut card = Card::new(item.icon(), Default::default());
        card.count = more;
        p.thing(r, &card, feel);
    }
}

/// Who was there at a defeat, and who of them fell.
fn fallen(p: &mut Paint<'_, '_>, facts: &Facts, [x, y, w]: [f32; 3], most: f32) {
    // With nobody down the line above has said all there is.
    if y + 112. > most || facts.members.iter().all(|m| !m.fell) {
        return;
    }
    let apart = 150.;
    let from = x + (w - facts.members.len() as f32 * apart) / 2.;
    for (i, m) in facts.members.iter().enumerate().take(4) {
        let at = from + i as f32 * apart;
        let id = Id::Button(Button::Other(FACE + i as u16));
        p.face([at + apart / 2., y + 32.], 64., id, m.person, false, None);
        let name = [at, y + 70., apart, 22.];
        p.say(name, m.person.name(), strong(17., IVORY).center());
        let (state, ink) = if m.fell {
            ("fell", strong(15., RED))
        } else {
            ("standing", strong(15., LABEL))
        };
        p.say([at, y + 92., apart, 20.], state, ink.center());
    }
}

/// The answers on the lower edge, which never moves.
fn answers(p: &mut Paint<'_, '_>, rows: &[Row], [x, low, w]: [f32; 3]) {
    let (wide, high, gap) = (322., HIGH, 16.);
    let left = x + (w - 2. * wide - gap) / 2.;
    let foot = low - FOOT - high;
    let boxes: Vec<Rect> = (0..rows.len())
        .map(|i| {
            let up = if rows.len() == 4 && i < 2 {
                high + 12.
            } else {
                0.
            };
            let side = (i % 2) as f32;
            [left + side * (wide + gap), foot - up, wide, high]
        })
        .collect();
    let pointer = p.pointer();
    let mark = &mut p.ui.screen.windows.menus.mark;
    mark.on(Which::End, rows.len().saturating_sub(1));
    mark.point(pointer, &boxes);
    let at = mark.at;
    for (i, (row, &r)) in rows.iter().zip(&boxes).enumerate() {
        match row.off {
            None => p.banner(r, rows::id(i), row.label, "", i == at),
            Some(why) => {
                p.put(r, rows::id(i), Traits::NONE).off = Some(Reason::Owned(why.to_owned()));
                let [x, y, w, _] = r;
                p.say([x, y + 8., w, 26.], row.label, title(24., OFF).center());
                p.say([x, y + 36., w, 18.], why, strong(14., OFF).center());
                if i == at {
                    p.fill([x + 40., y + 58., w - 80., 1.], 0xffd8d6e2);
                }
            }
        }
    }
}
