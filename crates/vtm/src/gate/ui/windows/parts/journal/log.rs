//! The log page: filter and search at the top, the lines at the left, the
//! numbers of the chosen one at the right. Only the lines in view are
//! measured, however long the book is.
use super::*;
use crate::gate::{
    combat_log::{Kind, Mood, Rolled, Told},
    story::log::{Line as Entry, Reader},
    ui::{look::Ink, window::Win},
};

/// The five kinds of lines, as choices.
const KINDS: u16 = 6510;
const ONLY_OFF: u16 = 6520;
const NEWEST: u16 = 6521;
const HIGH: f32 = 26.;
const DIE: f32 = 26.;

#[derive(Default)]
pub struct State {
    reader: Reader,
    /// What stands in the search field, as the reader has it.
    typed: String,
    chosen: Option<u64>,
    /// The line the pointer rested on last: its rolls stand there until a
    /// click keeps others.
    seen: Option<u64>,
    /// Whose rolls stood there in the last picture.
    read: Option<u64>,
    /// The player scrolled up: new lines do not move the list.
    held: bool,
    /// Where the list was put in the last picture.
    at: f32,
    /// Go to the newest line now, also below the pointer.
    pub(super) turned: bool,
    /// The keys chose a line that may be out of sight.
    reach: bool,
    /// How many lines fit the filter, and how many there are.
    shown: usize,
    all: usize,
}
impl State {
    pub(in crate::gate) fn chosen(&self) -> Option<u64> {
        self.chosen
    }
    /// The line whose rolls stand at the right.
    pub(in crate::gate) fn told(&self) -> Option<u64> {
        self.chosen.or(self.seen)
    }
    pub(in crate::gate) fn shown(&self) -> usize {
        self.shown
    }
    /// The newest line again, and follow it.
    fn follow(&mut self) {
        (self.held, self.turned) = (false, true);
        self.reader.newest();
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// One line with its numbers, for the clipboard.
    Copy(u64),
    /// Every line the filter lets through.
    CopyAll,
    /// Only lines of this line's actor, or of its target.
    Only(u64, bool),
    Everybody,
}

pub(super) fn run(g: &mut Gate, d: Deed) {
    g.log_book();
    let book = &g.book;
    let j = &mut g.ui.screen.windows.journal;
    match d {
        Deed::Copy(n) => j.copy = book.line(n).map(|l| whole(&l)),
        Deed::CopyAll => {
            let lines = j.log.reader.page(book, usize::MAX).lines;
            let text: Vec<String> = lines.iter().map(brief).collect();
            j.copy = Some(text.join("\n"));
        }
        Deed::Only(n, target) => {
            if let Some(line) = book.line(n) {
                let name = if target { line.target() } else { line.who() };
                j.log.reader.filter.who = Some(name.to_owned());
                j.log.follow();
            }
        }
        Deed::Everybody => {
            j.log.reader.filter.who = None;
            j.log.follow();
        }
    }
}

/// The line as one row of text.
fn brief(l: &Entry<'_>) -> String {
    let mut text = String::new();
    for (before, part) in [
        ("", l.who()),
        (": ", l.action()),
        (" > ", l.target()),
        (" - ", l.outcome()),
    ] {
        if !part.is_empty() {
            if !text.is_empty() {
                text.push_str(before);
            }
            text.push_str(part);
        }
    }
    text
}
/// The line and everything behind it.
fn whole(l: &Entry<'_>) -> String {
    let mut text = brief(l);
    let told = l.told();
    for r in &told.rolls {
        let dice: Vec<String> = r.dice.iter().map(u8::to_string).collect();
        for part in [
            format!("{} {}", r.who, r.name),
            signs(&r.pool),
            r.details.clone(),
            difficulty(r),
            dice.join(" "),
            r.outcome.clone(),
        ] {
            if !part.trim().is_empty() {
                text.push('\n');
                text.push_str(part.trim());
            }
        }
        for reason in &r.reasons {
            text.push('\n');
            text.push_str(reason);
        }
    }
    for note in &told.notes {
        text.push('\n');
        text.push_str(note);
    }
    text
}
fn difficulty(r: &Rolled) -> String {
    let Some(d) = r.difficulty else {
        return String::new();
    };
    let n = r.successes;
    let many = if n == 1 { "success" } else { "successes" };
    let botch = if r.botch { ", botch" } else { "" };
    format!("Difficulty {d}: {n} {many}{botch}")
}

/// "240 lines" or "12 of 240 lines".
pub(super) fn count(s: &State) -> String {
    let lines = |n| if n == 1 { "line" } else { "lines" };
    if s.shown == s.all {
        format!("{} {}", s.all, lines(s.all))
    } else {
        format!("{} of {} {}", s.shown, s.all, lines(s.all))
    }
}

pub(super) fn look(g: &mut Gate, s: &mut State) {
    s.all = g.log_book().len();
}

fn number(id: Id) -> Option<u64> {
    match id {
        Id::Row(List::Lines, n) => Some(u64::from(n)),
        _ => None,
    }
}

pub(super) fn touch(_: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
    let j = &mut s.windows.journal.log;
    let crate::gate::ui::gesture::Kind::Click(times) = t.kind else {
        return vec![];
    };
    if let Some(n) = number(t.id) {
        // A click keeps the line, a second one lets it go.
        j.chosen = (times > 1 || j.chosen != Some(n)).then_some(n);
        return vec![];
    }
    let Id::Button(Button::Other(b)) = t.id else {
        return vec![];
    };
    match b {
        KINDS..=6514 => {
            j.reader.filter.toggle(Kind::ALL[usize::from(b - KINDS)]);
            j.follow();
        }
        ONLY_OFF => {
            j.reader.filter.who = None;
            j.follow();
        }
        NEWEST => j.follow(),
        _ => {}
    }
    vec![]
}

pub(super) fn menu(g: &Gate, _: &view::State, id: Id) -> Option<(String, Vec<Line>)> {
    let n = number(id)?;
    let line = g.book.line(n)?;
    let order = |d| order(super::Deed::Log(d));
    let mut all = vec![
        Line::new("Copy", order(Deed::Copy(n))).key("Ctrl+C"),
        Line::new("Copy all shown", order(Deed::CopyAll)),
    ];
    if !line.who().is_empty() {
        let text = format!("Only {}", line.who());
        all.push(Line::new(&text, order(Deed::Only(n, false))).gap());
    }
    if !line.target().is_empty() && line.target() != line.who() {
        let text = format!("Only {}", line.target());
        all.push(Line::new(&text, order(Deed::Only(n, true))));
    }
    all.push(Line::new("Everybody", order(Deed::Everybody)));
    let title = if line.who().is_empty() {
        "Log".to_owned()
    } else {
        line.who().to_owned()
    };
    Some((title, all))
}

pub(super) fn press(g: &Gate, s: &mut view::State, k: Dik, m: Mods) -> Option<Vec<Does>> {
    let j = &mut s.windows.journal;
    match k {
        Dik::C if m.ctrl => {
            match j.log.chosen.and_then(|n| g.book.line(n)) {
                Some(l) => j.copy = Some(whole(&l)),
                None => {
                    let lines = j.log.reader.page(&g.book, usize::MAX).lines;
                    let text: Vec<String> = lines.iter().map(brief).collect();
                    j.copy = Some(text.join("\n"));
                }
            }
            Some(vec![])
        }
        Dik::UP | Dik::DOWN => {
            let lines = j.log.reader.page(&g.book, usize::MAX).lines;
            let at = j
                .log
                .chosen
                .and_then(|n| lines.iter().position(|l| l.number == n));
            let next = match at {
                Some(at) if k == Dik::UP => at.saturating_sub(1),
                Some(at) => (at + 1).min(lines.len().saturating_sub(1)),
                None => lines.len().saturating_sub(1),
            };
            j.log.chosen = lines.get(next).map(|l| l.number);
            (j.log.reach, j.log.held) = (true, true);
            Some(vec![])
        }
        _ => None,
    }
}

fn tint(mood: Mood) -> u32 {
    match mood {
        Mood::Plain => IVORY,
        Mood::Good => MINT,
        Mood::Guard => SILVER,
        Mood::Bad => RED,
        Mood::Miss => LABEL,
        Mood::Reward => AMBER,
    }
}

pub(super) fn show(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    let typed = p.ui.search(WIN).text().to_owned();
    let st = &mut p.ui.screen.windows.journal.log;
    if typed != st.typed {
        st.typed = typed;
        st.reader.filter.search(&st.typed);
        st.follow();
    }
    let filter = st.reader.filter.clone();
    p.search([x, y, 250., 34.], WIN, "Search");
    let mut at = x + 266.;
    for (n, kind) in (0u16..).zip(Kind::ALL) {
        let id = Id::Button(Button::Other(KINDS + n));
        p.choice([at, y, 86., 34.], id, kind.name(), filter.shows(kind), None);
        at += 90.;
    }
    if let Some(who) = &filter.who {
        let text = format!("Only {who}");
        let id = Id::Button(Button::Other(ONLY_OFF));
        let button = Press::new(id, &text).sign(Sign::Close);
        let wide = p.button_wide(&button).min(x + w - at - 8.);
        p.button_in([at + 8., y, wide, 34.], button);
    }
    let left = (w * 0.56).floor();
    list(g, p, [x, y + 46., left, h - 46.]);
    p.fill([x + left + 16., y + 46., 1., h - 46.], 0xff3a3845);
    let rx = x + left + 34.;
    detail(g, p, [rx, y + 46., x + w - rx, h - 46.]);
}

fn list(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    let book = &g.book;
    let rows = (h / HIGH).ceil() as usize + 1;
    let now = p.now;
    let total =
        p.ui.screen
            .windows
            .journal
            .log
            .reader
            .page(book, rows)
            .total;
    p.ui.screen.windows.journal.log.shown = total;
    if total == 0 {
        let text = if book.is_empty() {
            "Nothing has happened yet."
        } else {
            "No line fits."
        };
        p.nothing([x, y, w, 140.], text);
        return;
    }
    let full = total as f32 * HIGH;
    p.ui.scrolls.measure(Track::Log, h, full);
    let scroll = p.ui.scrolls.get(Track::Log);
    let still = p.over([x, y, w, h]);
    let st = &mut p.ui.screen.windows.journal.log;
    if (scroll.to - st.at).abs() > 0.5 {
        st.held = scroll.to < scroll.most() - 0.5;
    }
    // Under the pointer the lines stand still: a new one must not push the
    // one away that is about to be clicked.
    let still = !std::mem::take(&mut st.turned) && still;
    if std::mem::take(&mut st.reach) {
        let all = st.reader.page(book, usize::MAX).lines;
        let at = all.iter().position(|l| Some(l.number) == st.chosen);
        if let Some(at) = at {
            p.ui.scrolls.show(Track::Log, at as f32 * HIGH, HIGH, now);
        }
    } else if !st.held && !still {
        p.ui.scrolls.set(Track::Log, scroll.most(), now);
    }
    p.ui.screen.windows.journal.log.at = p.ui.scrolls.get(Track::Log).to;
    p.scroll(Track::Log, [x, y, w, h], full, |p, [rx, ry, rw, _], _| {
        let st = &mut p.ui.screen.windows.journal.log;
        let first = ((y - ry) / HIGH).floor().max(0.) as usize;
        st.reader.scroll_to(book, rows, first);
        let page = st.reader.page(book, rows);
        let chosen = st.chosen;
        let mut at = ry + page.above as f32 * HIGH;
        for line in &page.lines {
            entry(g, p, [rx, at, rw, HIGH], line, chosen == Some(line.number));
            at += HIGH;
        }
    });
    let scroll = p.ui.scrolls.get(Track::Log);
    if scroll.to < scroll.most() - 0.5 {
        let id = Id::Button(Button::Other(NEWEST));
        let button = Press::new(id, "Newest").sign(Sign::Down);
        let wide = p.button_wide(&button);
        let at = [x + (w - wide) / 2., y + h - 42., wide, 34.];
        p.button_in(at, button);
    }
}

fn entry(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, line: &Entry<'_>, chosen: bool) {
    let id = Id::Row(List::Lines, line.number as u32);
    p.row([x, y, w, h], id, Traits::MENU, chosen, None);
    if line.kind() == Kind::Round {
        p.heading([x + 4., y, w - 8., h], line.action());
        return;
    }
    // What came of it stands at the right end.
    let outcome = line.outcome();
    let ink = strong(15., tint(line.mood())).right();
    let long = if outcome.is_empty() {
        0.
    } else {
        p.wide(outcome, ink).min(w * 0.4) + 1.
    };
    p.say([x + w - long - 6., y, long, h], outcome, ink);
    let room = w - long - 24.;
    // The same colours as in the small log.
    let who = if line.friendly() { MINT } else { RED };
    let quiet: Ink = plain(15., LABEL);
    let mut parts = vec![];
    if !line.who().is_empty() {
        parts.push((line.who(), strong(15., who)));
        parts.push(("  ", quiet));
    }
    // A line of its own is a sentence, as in the small log.
    let alone = line.who().is_empty() && outcome.is_empty() && line.target().is_empty();
    let told = line.action();
    // "Christof  Dazed": the whole line is about whoever it names.
    if line.who().is_empty() && ["Dazed", "Stumbled", "Defeated"].contains(&outcome) {
        let ours = g.units[..g.team()].iter().any(|u| u.name() == told);
        parts.push((told, strong(15., if ours { MINT } else { RED })));
    } else {
        parts.push((told, quiet));
    }
    if alone && told.ends_with(|c: char| c.is_alphanumeric()) {
        parts.push((".", quiet));
    }
    if !line.target().is_empty() && line.target() != line.who() {
        parts.push(("  >  ", quiet));
        parts.push((line.target(), plain(15., IVORY)));
    }
    p.mixed([x + 8., y, room, h], &parts);
}

fn detail(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    let under = p.ui.hot.and_then(|(id, _)| number(id));
    let st = &mut p.ui.screen.windows.journal.log;
    st.seen = under.or(st.seen);
    let told = st.told();
    if std::mem::replace(&mut st.read, told) != told {
        // The rolls of another line start at their top.
        p.ui.screen.windows.journal.shown = None;
        let now = p.now;
        p.ui.scrolls.set(Track::Page(Win::Journal), 0., now);
    }
    let Some(line) = told.and_then(|n| g.book.line(n)) else {
        p.nothing([x, y, w, 140.], "Point at a line to see its rolls.");
        return;
    };
    let told = line.told();
    let full = numbers(p, [x, y, w - 20.], &told, false);
    p.scroll(
        Track::Page(Win::Journal),
        [x, y, w, h],
        full,
        |p, [rx, ry, rw, _], _| {
            numbers(p, [rx, ry, (rw - 2.).min(w - 2.)], &told, true);
        },
    );
}

/// A paragraph, drawn or only measured. Returns where the next one starts.
fn words(p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3], s: &str, ink: Ink, draw: bool) -> f32 {
    if s.trim().is_empty() {
        return y;
    }
    let high = if draw {
        p.lines([x, y, w], s, 40, ink)
    } else {
        p.tall(s, w, ink)
    };
    y + high + 6.
}

/// "Dexterity 4 + Melee 3 -1 armour" with the same room beside every sign.
fn signs(pool: &str) -> String {
    let mut out = String::with_capacity(pool.len() + 8);
    let mut before = ' ';
    let mut all = pool.chars().peekable();
    while let Some(c) = all.next() {
        out.push(c);
        let digit = all.peek().is_some_and(char::is_ascii_digit);
        if matches!(c, '+' | '-') && before == ' ' && digit && out.len() > 1 {
            out.push(' ');
        }
        before = c;
    }
    out
}

/// The outcome stands in the line above the dice or in the reason below them.
fn repeats(r: &Rolled) -> bool {
    let said = r.outcome.trim();
    difficulty(r).ends_with(&format!(": {said}"))
        || r.reasons.iter().any(|w| w.ends_with(&format!("= {said}")))
}

/// The title, every roll with its dice, and what it meant.
fn numbers(p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3], told: &Told, draw: bool) -> f32 {
    let top = y;
    // A line of its own is a sentence.
    let alone = told.outcome.is_empty() && told.rolls.is_empty();
    let stop = alone && told.title.ends_with(char::is_alphanumeric);
    let title = format!("{}{}", told.title, if stop { "." } else { "" });
    let mut y = words(p, [x, y, w], &title, strong(19., IVORY), draw);
    let outcome = told.outcome.replace("  /  ", ", ");
    y = words(p, [x, y, w], &outcome, plain(16., IVORY), draw);
    for r in &told.rolls {
        y += 8.;
        if draw {
            let name = if r.who.is_empty() {
                r.name.clone()
            } else {
                format!("{}: {}", r.who, r.name)
            };
            p.heading([x, y, w, 24.], &name);
        }
        y += 30.;
        y = words(p, [x, y, w], &signs(&r.pool), plain(15., IVORY), draw);
        y = words(p, [x, y, w], &r.details, plain(15., LABEL), draw);
        y = words(p, [x, y, w], &difficulty(r), strong(15., IVORY), draw);
        if !r.dice.is_empty() {
            y = dice(p, [x, y, w], r, draw) + 6.;
        }
        if !repeats(r) {
            y = words(p, [x, y, w], &r.outcome, plain(15., IVORY), draw);
        }
        for reason in &r.reasons {
            y = words(p, [x, y, w], reason, lean(14., LABEL), draw);
        }
    }
    for note in &told.notes {
        y = words(p, [x, y, w], note, lean(15., LABEL), draw);
    }
    if told.rolls.is_empty() {
        y = words(p, [x, y, w], "No dice were rolled.", lean(15., LABEL), draw);
    }
    y - top
}

/// Every die with its face. A scoring one is filled and framed, a one is red,
/// an extra one that a ten brought has an amber frame.
fn dice(p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3], r: &Rolled, draw: bool) -> f32 {
    let step = DIE + 4.;
    let each = ((w / step) as usize).max(1);
    if draw {
        for (i, &d) in r.dice.iter().enumerate() {
            let at = [x + (i % each) as f32 * step, y + (i / each) as f32 * step];
            let rect = [at[0], at[1], DIE, DIE];
            let scores = r.difficulty.is_some_and(|need| d >= need);
            let (ground, edge, ink) = if d == 1 {
                (0xff53222e, 0xff8a3a48, RED)
            } else if scores {
                (0xff1a4042, MINT, IVORY)
            } else {
                (0xff201e28, 0xff57546a, LABEL)
            };
            p.fill(rect, ground);
            p.border(rect, if i >= r.base { AMBER } else { edge });
            if scores && d != 1 {
                p.fill([rect[0] + 4., rect[1] + DIE - 4., DIE - 8., 2.], MINT);
            }
            p.say(rect, &d.to_string(), strong(15., ink).center());
        }
    }
    y + r.dice.len().div_ceil(each) as f32 * step
}

#[test]
fn every_sign_of_a_pool_stands_alone() {
    assert_eq!(
        signs("Dexterity 4 + Melee 3 -1 armour +2 bonus"),
        "Dexterity 4 + Melee 3 - 1 armour + 2 bonus"
    );
    assert_eq!(signs("-1 armour, 5-6 m"), "-1 armour, 5-6 m");
}
