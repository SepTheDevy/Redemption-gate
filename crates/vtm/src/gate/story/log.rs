//! Every line of today. The short feed of the save keeps 160 lines; this book
//! keeps thousands, but only as long as the game runs. A reader looks into it
//! with a filter and a search and touches only the lines that are new.
use super::*;
use combat_log::{Entry, Kind, Mood, Told};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicU64, Ordering},
};

pub const LIMIT: usize = 5000;
/// Lines dropped at a time, so that a full book does not move with each line.
const BATCH: usize = 250;
/// Every book has its own number, so that a reader notices another one.
static BOOKS: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub(in crate::gate) struct Book {
    /// Zero until the first line.
    id: u64,
    lines: Vec<Entry>,
    /// The words of each line in small letters, for the search.
    words: Vec<String>,
    /// Number of the first line. Numbers never come back.
    first: u64,
    people: BTreeMap<String, (bool, usize)>,
    /// Counts changes of a line that was already written.
    edits: u64,
}
impl Book {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
    pub fn len(&self) -> usize {
        self.lines.len()
    }
    /// Writes the entry that is about to join the feed. A book that starts
    /// after a load takes over what the save remembers.
    pub fn follow(&mut self, feed: &[Entry], entry: &Entry) {
        if self.is_empty() {
            self.id = BOOKS.fetch_add(1, Ordering::Relaxed);
            self.lines.reserve(feed.len() + 1);
            for e in feed {
                self.lines.push(e.clone());
                self.added();
            }
        }
        if entry.clone().put(&mut self.lines) {
            self.added();
        } else if let (Some(e), Some(w)) = (self.lines.last(), self.words.last_mut()) {
            *w = e.search_text();
            self.edits += 1;
        }
        if self.lines.len() > LIMIT {
            for e in self.lines.drain(..BATCH) {
                for name in names(&e) {
                    if let Some(p) = self.people.get_mut(name) {
                        p.1 -= 1;
                    }
                }
            }
            self.people.retain(|_, p| p.1 > 0);
            self.words.drain(..BATCH);
            self.first += BATCH as u64;
        }
    }
    fn added(&mut self) {
        let Some(e) = self.lines.last() else {
            return;
        };
        self.words.push(e.search_text());
        for (i, name) in names(e).enumerate() {
            // Only the one who acts tells the side.
            let side = i == 0 && e.friendly();
            match self.people.get_mut(name) {
                Some(p) => (p.0, p.1) = (p.0 || side, p.1 + 1),
                None => {
                    self.people.insert(name.to_owned(), (side, 1));
                }
            }
        }
    }
    fn end(&self) -> u64 {
        self.first + self.lines.len() as u64
    }
    pub fn line(&self, number: u64) -> Option<Line<'_>> {
        let i = usize::try_from(number.checked_sub(self.first)?).ok()?;
        self.lines.get(i).map(|entry| Line { number, entry })
    }
    /// Names for the filter: the group first, then the others.
    pub fn people(&self) -> Vec<&str> {
        let mut all: Vec<_> = self.people.iter().collect();
        all.sort_by_key(|(_, p)| !p.0);
        all.into_iter().map(|(name, _)| name.as_str()).collect()
    }
}
fn names(e: &Entry) -> impl Iterator<Item = &str> {
    let [actor, target] = e.people();
    let twice = actor == target;
    [actor, if twice { "" } else { target }]
        .into_iter()
        .filter(|n| !n.is_empty())
}
/// One line as the log shows it.
#[derive(Clone, Copy)]
pub(in crate::gate) struct Line<'a> {
    /// Keep this to find the line again.
    pub number: u64,
    entry: &'a Entry,
}
impl<'a> Line<'a> {
    pub fn kind(&self) -> Kind {
        self.entry.kind()
    }
    pub fn mood(&self) -> Mood {
        self.entry.mood()
    }
    pub fn round(&self) -> u32 {
        self.entry.round()
    }
    /// True when somebody of the group acts.
    pub fn friendly(&self) -> bool {
        self.entry.friendly()
    }
    pub fn who(&self) -> &'a str {
        self.entry.people()[0]
    }
    pub fn target(&self) -> &'a str {
        self.entry.people()[1]
    }
    pub fn action(&self) -> &'a str {
        self.entry.action_name()
    }
    pub fn outcome(&self) -> &'a str {
        self.entry.outcome_text()
    }
    /// A click opens something.
    pub fn has_more(&self) -> bool {
        self.entry.has_more()
    }
    /// The rolls with dice and difficulty, and what they meant.
    pub fn told(&self) -> Told {
        self.entry.whole()
    }
}

impl Kind {
    pub const ALL: [Self; 5] = [
        Self::Fight,
        Self::Roll,
        Self::Reward,
        Self::Round,
        Self::Note,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Fight => "Attacks",
            Self::Roll => "Rolls",
            Self::Reward => "Rewards",
            Self::Round => "Rounds",
            Self::Note => "Notes",
        }
    }
    fn bit(self) -> u8 {
        1 << self as u8
    }
}
#[derive(Clone, PartialEq, Debug, Default)]
pub(in crate::gate) struct Filter {
    /// Kinds left out.
    hidden: u8,
    pub who: Option<String>,
    search: Vec<String>,
}
impl Filter {
    pub fn shows(&self, kind: Kind) -> bool {
        self.hidden & kind.bit() == 0
    }
    pub fn toggle(&mut self, kind: Kind) {
        self.hidden ^= kind.bit();
    }
    /// Every word has to be in the line, in any order.
    pub fn search(&mut self, text: &str) {
        self.search = text.split_whitespace().map(str::to_lowercase).collect();
    }
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
    fn fits(&self, e: &Entry, words: &str) -> bool {
        self.shows(e.kind())
            && self
                .who
                .as_ref()
                .is_none_or(|w| e.people().contains(&w.as_str()))
            && self.search.iter().all(|w| words.contains(w.as_str()))
    }
}
/// The window into the book: which lines fit, and which of them are visible.
#[derive(Default)]
pub(in crate::gate) struct Reader {
    pub filter: Filter,
    /// The last visible line, or none to follow the newest one.
    bottom: Option<u64>,
    book: u64,
    asked: Filter,
    hits: Vec<u64>,
    next: u64,
    edits: u64,
}
pub(in crate::gate) struct Page<'a> {
    pub lines: Vec<Line<'a>>,
    /// Lines above the visible ones, for the scroll bar.
    pub above: usize,
    pub total: usize,
}
impl Reader {
    fn update(&mut self, book: &Book) {
        // After a load there is another book with other lines.
        let other = self.book != book.id;
        if other {
            (self.book, self.edits, self.bottom) = (book.id, book.edits, None);
        }
        if other || self.asked != self.filter || self.next < book.first {
            self.asked = self.filter.clone();
            self.hits.clear();
            self.next = book.first;
        }
        if self.edits != book.edits {
            // Only the newest line ever changes, and of the lines read before
            // that is the last one, even when others came after it.
            self.edits = book.edits;
            self.next = self.next.saturating_sub(1).max(book.first);
        }
        while self.hits.last().is_some_and(|&n| n >= self.next) {
            self.hits.pop();
        }
        let old = self.hits.partition_point(|&n| n < book.first);
        self.hits.drain(..old);
        let from = (self.next - book.first) as usize;
        for (i, e) in book.lines.iter().enumerate().skip(from) {
            if self.asked.fits(e, &book.words[i]) {
                self.hits.push(book.first + i as u64);
            }
        }
        self.next = book.end();
    }
    /// Lines up to and including the last visible one.
    fn upto(&self, rows: usize) -> usize {
        let end = match self.bottom {
            Some(b) => self.hits.partition_point(|&n| n <= b),
            None => self.hits.len(),
        };
        end.max(rows.min(self.hits.len()))
    }
    /// The visible lines, the oldest on top. It stays where the player left
    /// it while new lines arrive.
    pub fn page<'a>(&mut self, book: &'a Book, rows: usize) -> Page<'a> {
        self.update(book);
        let end = self.upto(rows);
        let above = end.saturating_sub(rows);
        Page {
            lines: self.hits[above..end]
                .iter()
                .filter_map(|&n| book.line(n))
                .collect(),
            above,
            total: self.hits.len(),
        }
    }
    /// Moves by lines. Positive goes back in time.
    pub fn scroll(&mut self, book: &Book, rows: usize, back: i32) {
        self.update(book);
        let end = self.upto(rows) as i64 - i64::from(back);
        self.set_end(rows, end);
    }
    /// The scroll bar was dragged: so many lines are above the page.
    pub fn scroll_to(&mut self, book: &Book, rows: usize, above: usize) {
        self.update(book);
        self.set_end(rows, above.saturating_add(rows).min(self.hits.len()) as i64);
    }
    fn set_end(&mut self, rows: usize, end: i64) {
        let last = self.hits.len();
        let end = end.clamp(rows.min(last) as i64, last as i64) as usize;
        self.bottom = (end < last && end > 0).then(|| self.hits[end - 1]);
    }
    /// Shows the newest line again and follows it.
    pub fn newest(&mut self) {
        self.bottom = None;
    }
    pub fn follows(&self) -> bool {
        self.bottom.is_none()
    }
}
impl Gate {
    /// The book for the log. It takes over the feed after a load.
    pub(in crate::gate) fn log_book(&mut self) -> &Book {
        if self.book.is_empty()
            && let Some((last, rest)) = self.feed.split_last()
        {
            self.book.follow(rest, last);
        }
        &self.book
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vtm_game::rpg::dark_ages::Roll;
    fn roll() -> Roll {
        Roll {
            dice: vec![1, 7, 10, 8],
            extra_dice: 1,
            cancelled: 1,
            successes: 2,
            ..Default::default()
        }
    }
    fn write(book: &mut Book, i: u32) {
        let who = ["Christof", "Wilhem", "Serena"][i as usize % 3];
        let what = ["Climb", "Force the lock", "Listen", "Conscience", "Search"][i as usize % 5];
        book.follow(&[], &Entry::plain(i / 10, who, what, &roll()));
    }
    fn full(n: u32) -> Book {
        let mut b = Book::default();
        (0..n).for_each(|i| write(&mut b, i));
        b
    }
    #[test]
    fn the_whole_roll_stands_behind_a_line() {
        let b = full(1);
        let line = b.line(0).unwrap();
        assert_eq!((line.who(), line.action()), ("Christof", "Climb"));
        assert_eq!((line.kind(), line.outcome()), (Kind::Roll, "2 successes"));
        let told = line.told();
        let r = &told.rolls[0];
        assert_eq!((r.dice.as_slice(), r.base), ([1, 7, 10, 8].as_slice(), 3));
        assert_eq!((r.difficulty, r.successes, r.botch), (Some(6), 2, false));
        assert_eq!((r.pool.as_str(), r.who.as_str()), ("Wits 3", "Christof"));
        assert_eq!(
            r.reasons,
            ["A 10 gave one extra die.", "A 1 cancelled one success."]
        );
        assert_eq!(told.outcome, "2 successes");
    }
    #[test]
    fn filters_and_words_work_together() {
        let b = full(60);
        let mut r = Reader::default();
        assert_eq!(r.page(&b, 10).total, 60);
        r.filter.who = Some("Wilhem".into());
        assert_eq!(r.page(&b, 10).total, 20);
        r.filter.search("LOCK force");
        let page = r.page(&b, 10);
        assert_eq!(page.total, 4);
        assert!(page.lines.iter().all(|l| l.action() == "Force the lock"));
        r.filter.search("lock climb");
        assert_eq!(r.page(&b, 10).total, 0);
        r.filter = Filter::default();
        r.filter.toggle(Kind::Roll);
        assert_eq!(r.page(&b, 10).total, 0);
        assert_eq!(b.people(), ["Christof", "Serena", "Wilhem"]);
    }
    #[test]
    fn the_page_stays_while_new_lines_come() {
        let mut b = full(50);
        let mut r = Reader::default();
        r.scroll(&b, 10, 5);
        let seen: Vec<_> = r.page(&b, 10).lines.iter().map(|l| l.number).collect();
        assert_eq!(seen, (35..45).collect::<Vec<_>>());
        (50..60).for_each(|i| write(&mut b, i));
        let now: Vec<_> = r.page(&b, 10).lines.iter().map(|l| l.number).collect();
        assert_eq!(seen, now);
        assert!(!r.follows());
        r.scroll(&b, 10, -500);
        assert!(r.follows());
        assert_eq!(r.page(&b, 10).lines.last().unwrap().number, 59);
        r.scroll(&b, 10, 500);
        assert_eq!(r.page(&b, 10).above, 0);
        r.scroll_to(&b, 10, 20);
        assert_eq!(r.page(&b, 10).above, 20);
        r.scroll_to(&b, 10, usize::MAX);
        assert!(r.follows());
    }
    #[test]
    fn the_book_forgets_the_oldest_and_keeps_its_size() {
        let mut b = Book::default();
        let mut r = Reader::default();
        for i in 0..12_000 {
            write(&mut b, i);
            if i % 700 == 0 {
                assert_eq!(r.page(&b, 9).total, b.len());
            }
            assert!(b.len() <= LIMIT);
        }
        assert!(b.len() > LIMIT - BATCH);
        assert_eq!(r.page(&b, 9).lines.last().unwrap().number, 11_999);
        assert!(b.line(0).is_none());
    }
    #[test]
    fn another_book_is_read_from_its_start() {
        let b = full(40);
        let mut r = Reader::default();
        r.filter.search("climb");
        r.scroll(&b, 3, 2);
        assert_eq!(r.page(&b, 3).total, 8);
        // A load brings a book of the same length with other lines in it.
        let mut other = Book::default();
        (0..40).for_each(|i| write(&mut other, i / 20));
        let page = r.page(&other, 3);
        assert_eq!(page.total, 20);
        assert!(page.lines.iter().all(|l| l.action() == "Climb"));
        assert_eq!(page.lines.last().unwrap().number, 19);
        assert!(r.follows());
        assert_eq!(r.page(&Book::default(), 3).total, 0);
    }
    /// A kill and its reward become one line while the window is closed.
    #[test]
    fn a_line_that_changed_is_read_again_after_others_came() {
        let (mut g, _) = ui::check::stage::scene(ui::check::stage::Fill::Plain);
        g.feed.clear();
        g.book = Book::default();
        g.log("The gate is open.".into());
        g.log("Rat defeated.".into());
        let mut r = Reader::default();
        r.filter.search("xp");
        assert_eq!(r.page(g.log_book(), 9).total, 0);
        g.log("Rat +2 XP.".into());
        g.log("The gate is shut.".into());
        assert_eq!(g.book.len(), 3);
        let page = r.page(&g.book, 9);
        assert_eq!((page.total, page.lines[0].action()), (1, "Rat defeated"));
        assert_eq!(r.page(&g.book, 9).total, 1);
    }
    #[test]
    fn a_quick_load_brings_back_its_own_lines() {
        let (mut g, _) = ui::check::stage::scene(ui::check::stage::Fill::Plain);
        g.feed.clear();
        g.book = Book::default();
        g.log("The gate is open.".into());
        let saved = resume::Quick::capture(&g);
        g.log("The gate is shut.".into());
        g.log("The gate is broken.".into());
        assert_eq!(g.log_book().len(), 3);
        g.hud.new_screen = true;
        g.note = "Saved as Mine.".into();
        resume::tests::lines_back(&mut g, saved);
        assert_eq!(g.note, "", "a word about the save is not news");
        assert_eq!((g.log_book().len(), g.feed.len()), (1, 1));
        g.log("The gate is shut.".into());
        assert_eq!(g.log_book().len(), 2);
    }
    /// Everything the card of today shows for a line of the feed.
    #[test]
    fn a_round_tells_its_dice_in_words() {
        let (mut g, _) = ui::check::stage::scene(ui::check::stage::Fill::Plain);
        for u in &mut g.units {
            let line = dice::initiative_log(u.name(), u.f, 7, 13, false, false);
            (u.score, u.condition.initiative) = (13, line);
        }
        g.initiative_entry();
        let last = g.log_book().len() as u64 - 1;
        let round = g.log_book().line(last).unwrap();
        assert_eq!(round.kind(), Kind::Round);
        let told = round.told();
        assert_eq!(told.rolls.len(), g.units.len(), "{told:?}");
        for r in &told.rolls {
            assert_eq!((r.name.as_str(), r.dice.len()), ("Initiative", 1));
            assert!(r.pool.starts_with("Rating ") && r.reasons[0].ends_with(&r.outcome));
        }
        assert!(told.notes.iter().all(|n| !n.contains("d10")));
    }
    #[test]
    fn the_same_lines_as_in_the_feed() {
        let (mut g, _) = ui::check::stage::scene(ui::check::stage::Fill::Full);
        g.feed.clear();
        g.book = Book::default();
        g.log("The gate is open.".into());
        for n in 0..3 {
            g.record_test(HERO, "Climb", &roll(), 6, "Dexterity 3".into(), "Up");
            g.round += n;
        }
        let count = g.feed.len();
        assert_eq!(g.log_book().len(), count);
        // After a load only the feed is there.
        g.book = Book::default();
        assert_eq!(g.log_book().len(), count);
        g.book = Book::default();
        g.log("The gate is shut.".into());
        assert_eq!(g.log_book().len(), g.feed.len());
        for (i, e) in g.feed.iter().enumerate() {
            let line = g.book.line(i as u64).unwrap();
            assert_eq!(line.action(), e.action_name());
            assert_eq!(line.outcome(), e.outcome_text());
            // Nothing opens without something behind it.
            let told = line.told();
            let more = !told.rolls.is_empty() || !told.notes.is_empty();
            assert_eq!(line.has_more(), more, "{told:?}");
        }
        assert_eq!(g.book.line(0).unwrap().kind(), Kind::Note);
    }
    /// Run alone and optimized for the number that counts.
    #[test]
    fn five_thousand_lines_cost_next_to_nothing() {
        let b = full(LIMIT as u32);
        let mut r = Reader::default();
        r.filter.search("force lock");
        let whole = std::time::Instant::now();
        assert_eq!(r.page(&b, 30).total, 1000);
        let first = whole.elapsed();
        let time = std::time::Instant::now();
        for _ in 0..1000 {
            assert_eq!(r.page(&b, 30).lines.len(), 30);
        }
        let each = time.elapsed().as_secs_f64();
        println!(
            "log: search {:.3} ms, page {each:.5} ms",
            first.as_secs_f64() * 1e3
        );
        assert!(each < 0.2, "{each} ms");
    }
}
