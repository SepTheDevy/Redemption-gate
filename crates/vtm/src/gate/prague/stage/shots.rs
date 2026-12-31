//! The camera of the great moments, written by hand in `shots.txt`. Every other line is filmed by the director of the
//! engine alone, and it also finds the place for the lens here.
use crate::gate::prague::dialogue::Cue;
use std::sync::OnceLock;
use vtm_game::camera::director::{Angle, Kind, Move};
use vtm_game::rpg::conversation::reading::Reading;

#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    /// With the first word.
    Start,
    /// When these words are heard.
    Words(&'static str),
    /// After this part of the line.
    Part(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Who {
    Speaker,
    Listener,
    /// The name in the script.
    Named(&'static str),
    /// The number in the level, for people without a line.
    Key(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shot {
    when: When,
    pub who: Who,
    pub kind: Kind,
    pub angle: Option<Angle>,
    pub act: Option<Move>,
    pub power: f32,
    pub flow: Option<u32>,
}

/// The takes of one line.
#[derive(Debug)]
struct Page {
    /// The scenes with this line.
    cues: &'static str,
    /// Words by which the line is known.
    line: &'static str,
    shots: Vec<Shot>,
}

/// A take begins a moment before the word that belongs to it.
const LEAD: f32 = 0.012;

fn shot(row: &'static str) -> Result<Shot, String> {
    let row = row.trim();
    let (when, rest) = if let Some(quoted) = row.strip_prefix('"') {
        let (words, rest) = quoted.split_once('"').ok_or("open quotation mark")?;
        (When::Words(words), rest)
    } else {
        match row.split_once(' ') {
            Some((at, rest)) if at.ends_with('%') => {
                let part: f32 = at[..at.len() - 1].parse().map_err(|_| "no percentage")?;
                (When::Part(part / 100.), rest)
            }
            _ => (When::Start, row),
        }
    };
    let mut words = rest.split_whitespace().peekable();
    // A view of the whole room needs no name.
    let whole = words.peek().is_some_and(|w| Kind::named(w).is_some());
    let who = match if whole {
        "speaker"
    } else {
        words.next().ok_or("nobody")?
    } {
        "speaker" => Who::Speaker,
        "listener" => Who::Listener,
        name if name.starts_with(char::is_uppercase) => Who::Named(name),
        key if key.starts_with('#') => Who::Key(key[1..].parse().map_err(|_| "no number")?),
        other => return Err(format!("who is {other}")),
    };
    let kind = words.next().and_then(Kind::named).ok_or("no size")?;
    let mut shot = Shot {
        when,
        who,
        kind,
        angle: None,
        act: None,
        power: 1.,
        flow: None,
    };
    while let Some(word) = words.next() {
        if let Some(angle) = Angle::named(word) {
            shot.angle = Some(angle);
        } else if let Some(act) = Move::named(word) {
            shot.act = Some(act);
        } else if let Some(power) = word.strip_prefix('x').and_then(|n| n.parse().ok()) {
            shot.power = power;
        } else if word == "flow" {
            let ms = words.next().and_then(|n| n.parse().ok());
            shot.flow = Some(ms.ok_or("flow needs milliseconds")?);
        } else {
            return Err(format!("what is {word}"));
        }
    }
    Ok(shot)
}

fn parse(text: &'static str) -> Result<Vec<Page>, String> {
    let mut book: Vec<Page> = Vec::new();
    let mut cues = "";
    for (n, row) in text.lines().enumerate() {
        let row = row.trim();
        // `#12` is a person and `# 12` a remark.
        let remark =
            (row.strip_prefix('#')).is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_digit()));
        if row.is_empty() || remark {
            continue;
        }
        if let Some(name) = row.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            cues = name;
        } else if let Some(line) = row.strip_prefix('>') {
            book.push(Page {
                cues,
                line: line.trim(),
                shots: Vec::new(),
            });
        } else {
            let page = book.last_mut().filter(|p| p.cues == cues);
            let page = page.ok_or_else(|| format!("line {}: no spoken line", n + 1))?;
            let shot = shot(row).map_err(|e| format!("line {}: {e}", n + 1))?;
            page.shots.push(shot);
        }
    }
    Ok(book)
}

fn book() -> &'static [Page] {
    static BOOK: OnceLock<Vec<Page>> = OnceLock::new();
    BOOK.get_or_init(|| {
        parse(include_str!("shots.txt")).unwrap_or_else(|e| {
            log::error!("shots.txt: {e}");
            Vec::new()
        })
    })
}

impl Page {
    fn is_in(&self, scene: &str) -> bool {
        self.cues.split_whitespace().any(|c| c == scene)
    }
}

fn has(text: &str, words: &str) -> bool {
    text.to_lowercase().contains(&words.to_lowercase())
}

/// The takes for a line, each with the part of the line that is over when it begins.
pub(super) fn of(cue: Cue, text: &str, reading: &Reading) -> Vec<(f32, Shot)> {
    let name = format!("{cue:?}");
    let page = (book().iter()).find(|p| p.is_in(&name) && has(text, p.line));
    let mut out: Vec<(f32, Shot)> = page
        .map_or(&[][..], |p| &p.shots)
        .iter()
        .filter_map(|s| {
            let at = match s.when {
                When::Start => 0.,
                When::Part(part) => part,
                When::Words(w) => (reading.heard(text, w)? - LEAD).max(0.),
            };
            Some((at, *s))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::prague::dialogue::{self, Talk};

    #[test]
    fn the_book_can_be_read() {
        let book = parse(include_str!("shots.txt")).unwrap();
        assert!(!book.is_empty());
        for page in &book {
            assert!(!page.shots.is_empty(), "{} > {}", page.cues, page.line);
            for name in page.cues.split_whitespace() {
                assert!(
                    Cue::ALL.iter().any(|c| format!("{c:?}") == name),
                    "{name} is no scene"
                );
            }
        }
    }

    #[test]
    fn a_row_says_when_whom_and_how() {
        let s = shot("\"the wall\" listener close low push x0.7 flow 1400").unwrap();
        assert_eq!(s.when, When::Words("the wall"));
        assert_eq!((s.who, s.kind), (Who::Listener, Kind::Close));
        assert_eq!((s.angle, s.act), (Some(Angle::Low), Some(Move::Push)));
        assert_eq!((s.power, s.flow), (0.7, Some(1400)));
        let s = shot("45% Anezka face").unwrap();
        assert_eq!(s.when, When::Part(0.45));
        assert_eq!(s.who, Who::Named("Anezka"));
        assert_eq!(shot("#101 full").unwrap().who, Who::Key(101));
        assert!(shot("#barkeeper full").is_err());
        assert_eq!(shot("wide high").unwrap().who, Who::Speaker);
        assert!(shot("speaker enormous").is_err());
        assert!(shot("speaker close sideways").is_err());
        let book = parse("[Awaken]\n# 12 is a remark\n> words\n#12 close\n").unwrap();
        assert_eq!(book[0].shots.len(), 1);
        assert_eq!(book[0].shots[0].who, Who::Key(12));
    }

    #[test]
    fn no_page_hides_another() {
        for (n, page) in book().iter().enumerate() {
            let earlier = |p: &&Page| {
                has(page.line, p.line) && page.cues.split_whitespace().any(|c| p.is_in(c))
            };
            let hidden = book()[..n].iter().find(earlier);
            assert!(hidden.is_none(), "[{}] > {}", page.cues, page.line);
        }
    }

    #[test]
    #[ignore = "Compare the shot lists with the talks of the separate VTM_DATA copy"]
    fn every_page_finds_its_line() {
        let root = std::env::var_os("VTM_DATA").unwrap();
        let install = vtm_game::world::Install::open(std::path::Path::new(&root)).unwrap();
        let table = dialogue::voices(&install);
        assert!(!book().is_empty());
        let mut faults = Vec::new();
        // A page for several scenes only has to be in one of them. A deed in brackets is not said at all.
        let said = |p: &&Page| !p.line.starts_with('(');
        let mut lost: Vec<&Page> = book().iter().filter(said).collect();
        for &cue in Cue::ALL.iter() {
            let name = format!("{cue:?}");
            let lines = Talk::load(cue, &install).map_or(vec![], |t| t.lines(&table));
            for (event, node, speaker, text) in &lines {
                println!("LINE\t{name}\t{event}\t{node}\t{speaker}\t{text}");
            }
            let first = |text: &str| book().iter().find(|p| p.is_in(&name) && has(text, p.line));
            for page in book().iter().filter(|p| p.is_in(&name)) {
                // A line belongs to the first page that has its words.
                let own =
                    |l: &&(_, _, _, String)| first(&l.3).is_some_and(|p| std::ptr::eq(p, page));
                let Some((.., text)) = lines.iter().find(own) else {
                    continue;
                };
                lost.retain(|p| !std::ptr::eq(*p, page));
                let found = of(cue, text, &Reading::of(text)).len();
                if found != page.shots.len() {
                    faults.push(format!("{name}: words are missing in {text}"));
                }
            }
        }
        faults.extend((lost.iter()).map(|p| format!("{}: nobody says {}", p.cues, p.line)));
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    /// `(0.8)` is the ninth node of the first event.
    fn silence(page: &Page) -> Option<(usize, usize)> {
        let (event, node) = page
            .line
            .strip_prefix('(')?
            .strip_suffix(')')?
            .split_once('.')?;
        Some((event.parse().ok()?, node.parse().ok()?))
    }

    #[test]
    #[ignore = "Compare the shot lists with the silences of the separate VTM_DATA copy"]
    fn every_page_for_a_silence_finds_one() {
        let root = std::env::var_os("VTM_DATA").unwrap();
        let install = vtm_game::world::Install::open(std::path::Path::new(&root)).unwrap();
        let (mut found, mut faults) = (0, Vec::new());
        for page in book().iter() {
            let Some((event, node)) = silence(page) else {
                continue;
            };
            for name in page.cues.split_whitespace() {
                let cue = Cue::ALL.iter().find(|c| format!("{c:?}") == name).unwrap();
                let silences = Talk::load(*cue, &install).unwrap().silences();
                let Some(&(.., ms)) = silences.iter().find(|s| (s.0, s.1) == (event, node)) else {
                    faults.push(format!("{name}: somebody speaks in {}", page.line));
                    continue;
                };
                found += 1;
                // Every take is long enough to be read.
                let mut ends = page.shots.iter().map(|s| match s.when {
                    When::Part(part) => part,
                    _ => 0.,
                });
                let first = ends.next().unwrap();
                let mut before = first;
                for at in ends.chain([1.]) {
                    if (at - before) * (ms as f32) < 900. {
                        faults.push(format!("{name} {}: a take is too short", page.line));
                    }
                    before = at;
                }
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
        assert!(found > 5, "{found} pages for silences");
    }
}
