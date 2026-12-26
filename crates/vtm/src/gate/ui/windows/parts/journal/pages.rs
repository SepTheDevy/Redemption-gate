//! Goals, people and clues: the list at the left, one page of a book at the
//! right.
use super::*;
use crate::gate::{Action, Phase, ui::look::Ink};

const LIST: f32 = 340.;
const GAP: f32 = 34.;
const BAR: f32 = 42.;
const GROUP: f32 = 30.;
const ROW: f32 = 58.;
/// The widest line that is still easy to read.
const WIDEST: f32 = 660.;
/// In a room lower than this the title moves along with the text.
const LOW: f32 = 260.;

fn track(page: u8) -> Track {
    Track::List(match page {
        PEOPLE => List::People,
        CLUES => List::Lines,
        _ => List::Quests,
    })
}

pub(super) fn show(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, page: u8) {
    list(g, p, [x, y, LIST, h], page);
    p.fill([x + LIST + GAP / 2., y, 1., h], 0xff3a3845);
    text(g, p, [x + LIST + GAP, y, w - LIST - GAP, h], page);
}

/// The first words that say something about the entry.
fn summary(e: &Entry) -> &str {
    let mut lines = e.text.iter();
    if e.done {
        let mut rest = e.text.iter();
        if rest.any(|b| *b == Block::Head("Outcome")) {
            lines = rest;
        }
    }
    lines
        .find_map(|b| match b {
            Block::Line(l) => Some(l.as_str()),
            Block::Head(_) => None,
        })
        .unwrap_or("")
}

fn list(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, page: u8) {
    let j = &p.ui.screen.windows.journal;
    let rows = j.rows.clone();
    let chosen = j.chosen(page).map(|e| e.id.clone());
    let mut top = y;
    if page == GOALS {
        let hide = g.campaign.notes.hide_finished;
        p.switch([x, y + 3.], Id::Button(Button::Other(HIDE)), hide, None);
        p.say([x + 52., y, 150., 32.], "Hide finished", strong(16., LABEL));
        p.put(
            [x + 48., y, 154., 32.],
            Id::Button(Button::Other(HIDE_LABEL)),
            Traits::NONE,
        );
        let j = &p.ui.screen.windows.journal;
        let open = j.listed().filter(|e| !e.done).count();
        let ink = lean(16., LABEL).right();
        p.say([x + 200., y, w - 204., 32.], &format!("{open} open"), ink);
        top += BAR;
    }
    if rows.is_empty() {
        p.nothing([x, top, w, 120.], "Nothing is known yet.");
        return;
    }
    let tall = |r: &Item| match r {
        Item::Group { .. } => GROUP + 4.,
        Item::Entry(_) => ROW + 2.,
    };
    let full: f32 = rows.iter().map(tall).sum();
    let area = [x, top, w, y + h - top];
    if std::mem::take(&mut p.ui.screen.windows.journal.reach) {
        let j = &p.ui.screen.windows.journal;
        let mine = |r: &Item| match r {
            Item::Entry(n) => j.entry(*n).is_some_and(|e| Some(&e.id) == chosen.as_ref()),
            Item::Group { .. } => false,
        };
        if let Some(n) = rows.iter().position(mine) {
            let above: f32 = rows[..n].iter().map(tall).sum();
            p.ui.scrolls.measure(track(page), area[3], full);
            p.ui.scrolls.show(track(page), above, ROW, p.now);
        }
    }
    p.scroll(track(page), area, full, |p, [rx, ry, rw, _], [from, to]| {
        let mut at = ry;
        let mut group = 0;
        for item in &rows {
            let seen = at + tall(item) >= from && at <= to;
            match *item {
                Item::Group { name, count, open } => {
                    if seen {
                        let id = Id::Button(Button::Other(GROUPS + group));
                        let room = p.fold([rx, at, rw, GROUP], id, name, open);
                        let ink = plain(15., LABEL).right();
                        p.say(room, &count.to_string(), ink);
                    }
                    group += 1;
                }
                Item::Entry(n) => {
                    if seen {
                        row(p, [rx, at, rw, ROW], page, n, chosen.as_deref());
                    }
                }
            }
            at += tall(item);
        }
    });
}

fn row(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, page: u8, n: usize, chosen: Option<&str>) {
    let j = &p.ui.screen.windows.journal;
    let Some(e) = j.entry(n) else {
        return;
    };
    let (title, note, done) = (e.title, summary(e).to_owned(), e.done);
    let new = !done && j.fresh(&e.id);
    let on = chosen == Some(e.id.as_str());
    let list = match page {
        PEOPLE => List::People,
        _ => List::Quests,
    };
    let id = Id::Row(list, n as u32);
    p.row([x, y, w, h], id, Traits::MENU | Traits::TIP, on, None);
    let (sign, tint) = if done {
        (Sign::Check, MINT)
    } else {
        match e_sign(page) {
            Sign::Goal => (Sign::Goal, AMBER),
            other => (other, SILVER),
        }
    };
    p.c.sign(sign, [x + 11., y + h / 2. - 9., 18., 18.], tint);
    let mark = if new { 48. } else { 0. };
    let ink = strong(16., if done { LABEL } else { IVORY });
    p.say([x + 40., y + 8., w - 48. - mark, 21.], title, ink);
    if new {
        let ink = strong(14., AMBER).right();
        p.say([x + w - 50., y + 8., 42., 21.], "New", ink);
    }
    let ink: Ink = plain(14., LABEL);
    p.say([x + 40., y + 32., w - 48., 19.], &note, ink);
}

fn e_sign(page: u8) -> Sign {
    match page {
        PEOPLE => Sign::Person,
        CLUES => Sign::Book,
        _ => Sign::Goal,
    }
}

/// One block of the page with the room it takes.
enum Part<'a> {
    Title(&'a Entry),
    Head(&'a str),
    /// A line, and whether it is a step: still to do or done.
    Line(&'a str, Option<bool>),
}

fn parts_of(e: &Entry) -> Vec<Part<'_>> {
    let mut step = None;
    e.text
        .iter()
        .map(|b| match b {
            Block::Head(name) => {
                step = match *name {
                    "Now" => Some(false),
                    "So far" => Some(true),
                    _ => None,
                };
                Part::Head(name)
            }
            Block::Line(l) => Part::Line(l, step),
        })
        .collect()
}

/// The title of an entry with its chapter at the right.
fn name(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, e: &Entry, size: f32) {
    let ink = lean(17., LABEL).right();
    let chapter = p.wide(e.chapter, ink).min(w * 0.35) + 1.;
    p.say(
        [x + w - chapter, y + h / 2. - 13., chapter, 28.],
        e.chapter,
        ink,
    );
    p.say([x, y, w - chapter - 16., h], e.title, title(size, IVORY));
}

fn text(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, page: u8) {
    let j = &p.ui.screen.windows.journal;
    let Some(e) = j.chosen(page).cloned() else {
        p.nothing([x, y, w, h * 0.6], "Nothing is known yet.");
        return;
    };
    if j.shown.as_deref() != Some(e.id.as_str()) {
        // Another entry starts at its top.
        let now = p.now;
        p.ui.scrolls.set(Track::Page(WIN), 0., now);
        p.ui.screen.windows.journal.shown = Some(e.id.clone());
    }
    let low = h < LOW;
    if !low {
        name(p, [x, y, w, 46.], &e, 34.);
        p.rule(x, y + 56., w);
    }
    let head = if low { 0. } else { 68. };
    let foot = if page == GOALS || place(g, &e).is_some() || e.title == "Controls" {
        if low { 50. } else { 60. }
    } else {
        0.
    };
    let area = [x, y + head, w, h - head - foot];
    let width = (w - 24.).min(WIDEST);
    let ink = plain(18., IVORY);
    let mut blocks = parts_of(&e);
    if low {
        blocks.insert(0, Part::Title(&e));
    }
    let tall = |p: &Paint<'_, '_>, n: usize, part: &Part<'_>| match part {
        Part::Title(_) => 38.,
        Part::Head(_) => 34. + if n <= usize::from(low) { 0. } else { 12. },
        Part::Line(l, step) => {
            let indent = if step.is_some() { 30. } else { 0. };
            p.tall(l, width - indent, ink) + 8.
        }
    };
    let full: f32 = blocks.iter().enumerate().map(|(n, b)| tall(p, n, b)).sum();
    p.scroll(
        Track::Page(WIN),
        area,
        full,
        |p, [rx, ry, _, _], [from, to]| {
            let mut at = ry;
            for (n, part) in blocks.iter().enumerate() {
                let high = tall(p, n, part);
                if at + high >= from && at <= to {
                    match part {
                        Part::Title(e) => name(p, [rx, at, width, 32.], e, 26.),
                        Part::Head(name) => {
                            let top = at + high - 34.;
                            p.heading([rx, top, width, 26.], name);
                        }
                        Part::Line(l, step) => {
                            let indent = match step {
                                Some(true) => {
                                    p.c.sign(Sign::Check, [rx + 3., at + 3., 18., 18.], MINT);
                                    30.
                                }
                                Some(false) => {
                                    p.border([rx + 5., at + 5., 14., 14.], SILVER);
                                    30.
                                }
                                None => 0.,
                            };
                            let tint = if *step == Some(true) { LABEL } else { IVORY };
                            let ink = plain(18., tint);
                            p.lines([rx + indent, at, width - indent], l, 60, ink);
                        }
                    }
                }
                at += high;
            }
        },
    );
    buttons(g, p, [x, y + h - 44., w, 44.], page, &e);
}

fn buttons(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, _]: Rect, page: u8, e: &Entry) {
    let mut at = x;
    if place(g, e).is_some() {
        let button = Press::new(Id::Button(Button::Other(SHOW)), "Show on map").sign(Sign::Map);
        at = p.button([at, y], button) + 12.;
    }
    if e.title == "Controls" {
        let button = Press::new(Id::Button(Button::Other(KEYS)), "Change keys");
        p.button([at, y], button);
    }
    if page != GOALS {
        return;
    }
    if e.place == Some(goals::Place::Objective) {
        let why = if g.usable(Action::Route) {
            None
        } else if g.phase == Phase::Explore {
            Some("You cannot walk now.")
        } else {
            Some("Not during a fight.")
        };
        let button = Press::new(Id::Button(Button::Other(FOLLOW)), "Go there").off(why);
        p.button([at, y], button);
    }
    let train = format!("Training, {} XP", g.campaign.available_xp());
    let button = Press::new(Id::Button(Button::Other(TRAIN)), &train);
    p.button_left_of([x + w, y], button);
}
