//! Tables for the baseline and for later comparisons.
//!
//! [`write`] puts four files into a folder: `fights.csv` with a row for each
//! fight, `fights.json` with the same and more for [`load`], `summary.json` and
//! `summary.txt`. [`compare`] takes two sets of fights on the same seeds.
use super::measure::{
    Fight, Line, Mean, Rate, SKILLS, Summary, VALUES, VERSION, Worn, needed_pairs,
};
use super::*;
use crate::gate::choice::Act;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::{fs, io};

const DID: [&str; 4] = ["Attack", "Cast", "Move", "Other"];
const ACTS: [Act; 16] = [
    Act::Attack,
    Act::Advance,
    Act::Circle,
    Act::Guard,
    Act::Retreat,
    Act::Rise,
    Act::Cast,
    Act::Earth,
    Act::Reload,
    Act::Struggle,
    Act::Vanish,
    Act::Pinned,
    Act::Swayed,
    Act::Lost,
    Act::Idle,
    Act::Flee,
];

/// A name and a value for each fight. An empty cell means unknown or
/// undefined, never zero. Read the columns by name. Names stay, and a change of
/// meaning raises [`VERSION`].
type Column = (&'static str, fn(&Fight) -> String);
const COLUMNS: &[Column] = &[
    ("version", |_| VERSION.to_string()),
    ("encounter", |f| f.encounter.clone()),
    ("skill", |f| format!("{:?}", f.skill)),
    ("seed", |f| f.seed.to_string()),
    ("end", |f| format!("{:?}", f.end)),
    ("rounds", |f| f.rounds.to_string()),
    ("steps", |f| f.steps.to_string()),
    ("boss", |f| f.boss.to_string()),
    ("worn", |f| f.worn.to_string()),
    ("party", |f| f.party.to_string()),
    ("recorded", |f| f.recorded.to_string()),
    ("down", |f| f.down.to_string()),
    ("wounds", |f| f.wounds.to_string()),
    ("wounds_left", |f| f.wounds_left.to_string()),
    ("blood_spent", |f| f.blood_spent.to_string()),
    ("blood_drained", |f| f.blood_drained.to_string()),
    ("willpower", |f| f.willpower.to_string()),
    ("items", |f| f.items.to_string()),
    ("ammo", |f| f.ammo.to_string()),
    ("turns", |f| f.turns.to_string()),
    ("rows", |f| if_known(f, f.rows)),
    ("mismatch", |f| if_known(f, f.mismatch)),
    ("idle", |f| maybe(f.idle)),
    ("helpless", |f| maybe(f.helpless)),
    ("prone", |f| f.prone.to_string()),
    ("wasted", |f| f.wasted.to_string()),
    ("foolish", |f| maybe(f.foolish)),
    ("exposed", |f| f.exposed.to_string()),
    ("attacks", |f| f.attacks.to_string()),
    ("connected", |f| f.connected.to_string()),
    ("hurt", |f| f.hurt.to_string()),
    ("unread", |f| f.unread.to_string()),
    ("stuck", |f| f.stuck.to_string()),
    ("open", |f| f.open.to_string()),
    ("top", |f| f.top.to_string()),
    ("even", |f| format!("{:.3}", f.even)),
    ("same", |f| f.same.to_string()),
    ("same_even", |f| format!("{:.3}", f.same_even)),
    ("lost_turns", |f| f.lost_turns.to_string()),
    ("lost_twice", |f| f.lost_twice.to_string()),
    ("held_turns", |f| f.held_turns.to_string()),
    ("held_twice", |f| f.held_twice.to_string()),
    ("aims", |f| {
        list(f.aims.iter().map(|(k, n)| format!("{k}={n}")))
    }),
    ("openings", |f| {
        let of = |x: &measure::Foe| Some(format!("{}={}", x.name, x.opening.as_ref()?));
        list(f.foes.iter().filter_map(of))
    }),
    ("powers", |f| {
        list(f.foes.iter().flat_map(|x| x.powers.keys().cloned()))
    }),
    ("think_worst_us", |f| maybe(f.think.0.iter().max().copied())),
];

fn maybe(n: Option<u32>) -> String {
    n.map_or_else(String::new, |n| n.to_string())
}
fn if_known(f: &Fight, n: u32) -> String {
    maybe(f.recorded.then_some(n))
}
fn list(rows: impl Iterator<Item = String>) -> String {
    rows.collect::<Vec<_>>().join("; ")
}
fn quoted(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.into()
    }
}

/// One row for each fight. After the plain columns come `did_*`, how enemy
/// turns looked, and `end_*`, how they ended according to the decisions.
pub(super) fn fights_csv(fights: &[Fight]) -> String {
    let did = DID.map(|d| format!("did_{}", d.to_lowercase()));
    let ends = ACTS.map(|a| format!("end_{a:?}").to_lowercase());
    let names = COLUMNS.iter().map(|c| c.0.to_string());
    let head: Vec<_> = names.chain(did).chain(ends).collect();
    let mut out = head.join(",") + "\n";
    for f in fights {
        let plain = COLUMNS.iter().map(|c| quoted(&c.1(f)));
        let count = |m: &measure::Count, k: &str| m.get(k).copied().unwrap_or(0);
        let did = DID.map(|d| count(&f.did, d).to_string());
        let ends = ACTS.map(|a| if_known(f, count(&f.ends, &format!("{a:?}"))));
        let row: Vec<_> = plain.chain(did).chain(ends).collect();
        out += &(row.join(",") + "\n");
    }
    out
}

/// Everything known about each fight, for [`load`].
#[derive(Deserialize, Serialize)]
struct Saved<T> {
    version: u32,
    fights: T,
}

pub(super) fn fights_json(fights: &[Fight]) -> String {
    let all = Saved {
        version: VERSION,
        fights,
    };
    serde_json::to_string(&all).expect("plain data")
}

/// Fields that could not be measured are null.
pub(super) fn summary_json(s: &Summary) -> String {
    serde_json::to_string_pretty(s).expect("plain data")
}

/// Write all four files, replacing older ones.
pub(super) fn write(dir: &Path, fights: &[Fight], s: &Summary, level: Level) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join("fights.csv"), fights_csv(fights))?;
    fs::write(dir.join("fights.json"), fights_json(fights))?;
    fs::write(dir.join("summary.json"), summary_json(s))?;
    fs::write(dir.join("summary.txt"), head(level) + &table(s))
}

/// Read a `fights.json` back. Numbers from another version are refused, since
/// they may mean something else. So is a file without one of today's fields.
pub(super) fn load(path: &Path) -> Result<Vec<Fight>, String> {
    let read = || -> Result<Vec<Fight>, String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let v: Saved<serde_json::Value> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if v.version != VERSION {
            return Err(format!(
                "version {} is not {VERSION}. Its numbers mean something else, so play it again.",
                v.version
            ));
        }
        serde_json::from_value(v.fights).map_err(|e| e.to_string())
    };
    read().map_err(|e| format!("{}: {e}", path.display()))
}

fn row(out: &mut String, name: &str, cells: [String; 3]) {
    let [a, b, c] = cells;
    let line = format!("{name:<16}{a:<34}{b:<34}{c}");
    let _ = writeln!(out, "{}", line.trim_end());
}

/// Such as `12/20  60% 39-78  4.2r !1`: won, all, share with its interval, the
/// average length in rounds and the unfinished fights.
fn cell(l: Option<&Line>) -> String {
    let Some((l, w)) = l.and_then(|l| Some((l, l.wins?))) else {
        return "-".into();
    };
    let mut s = format!("{}/{}  {}", l.won, l.fights, percent(&w));
    if let Some(m) = l.means.get("rounds") {
        let _ = write!(s, "  {:.1}r", m.mean);
    }
    if l.unfinished > 0 {
        let _ = write!(s, " !{}", l.unfinished);
    }
    s
}

fn percent(r: &Rate) -> String {
    let p = |x: f64| 100. * x;
    if r.high < 0.1 {
        return format!("{:.1}% {:.1}-{:.1}", p(r.rate), p(r.low), p(r.high));
    }
    format!("{:.0}% {:.0}-{:.0}", p(r.rate), p(r.low), p(r.high))
}
fn rate(r: Option<&Rate>) -> String {
    r.map_or_else(
        || "unknown".into(),
        |r| format!("{} ({}/{})", percent(r), r.count, r.of),
    )
}
fn mean(m: Option<&Mean>) -> String {
    let Some(m) = m else { return "unknown".into() };
    match (m.low, m.high) {
        (Some(a), Some(b)) => format!("{:.1} ({a:.1} to {b:.1})", m.mean),
        _ => format!("{:.1}", m.mean),
    }
}

/// Who fights and how to read the numbers. The first part repeats what
/// [`company`] does, and a test compares the two.
const INTRO: &str = "\
Simulated players of three levels fight the enemies of the installed rooms.

Who arrives: every hero has 1 open wound, 2 in the Teutonic base and none on the
first floor of the mines. No wound is aggravated. Vampires have three quarters of
their blood, Christof alone in London has half. At most three quarters of the
experience is spent. The win rates hold for this party only.

Each cell: fights won/all fights, the share with its 95% range, the average rounds
until one side won, and after an ! the fights that never ended.

";

const ADVICE: &str = "
Where every level wins 97% or more, the win rate cannot move much. Read the rounds
first there. Wounds say something only as a total over many encounters.
";

/// Names the level of the enemies, unless it is the usual one.
pub(super) fn head(level: Level) -> String {
    if level.standard() {
        return String::new();
    }
    format!("Enemies: {}\n\n", level.name())
}

/// The report for the console: a row for each encounter, a column for each
/// skill, then the questions with their answers.
pub(super) fn table(s: &Summary) -> String {
    let mut out = String::from(INTRO);
    row(&mut out, "", SKILLS.map(|k| format!("{k:?}")));
    let mut names: Vec<&str> = s
        .rows
        .iter()
        .filter_map(|l| l.encounter.as_deref())
        .collect();
    names.dedup();
    for name in names {
        let at = |k| {
            s.rows
                .iter()
                .find(|l| l.encounter.as_deref() == Some(name) && l.skill == Some(k))
        };
        row(&mut out, name, SKILLS.map(|k| cell(at(k))));
    }
    let of = |k| s.skills.iter().find(|l| l.skill == Some(k));
    row(&mut out, "all", SKILLS.map(|k| cell(of(k))));
    out += ADVICE;
    out += &worn(&s.worn);
    out += &by_chapter(s);
    out += QUESTIONS;
    for (what, now, goal) in questions(s) {
        let goal = if goal.is_empty() {
            String::new()
        } else {
            format!("   [{goal}]")
        };
        let _ = writeln!(out, "{what:<34}{now}{goal}");
    }
    if !s.warnings.is_empty() {
        out += "\nTake care:\n";
        for w in &s.warnings {
            let _ = writeln!(out, "  {w}");
        }
    }
    out
}

/// The average player with a rested and with a worn party.
fn worn(rows: &[Worn]) -> String {
    let mut out = String::new();
    if rows.is_empty() {
        return out;
    }
    out += "
The average player once more on the same dice, now with a worn party: 3 open wounds
each, for a vampire 2 of them aggravated. No other table counts these fights, but the
warnings about fights that went wrong do.

";
    row(
        &mut out,
        "",
        ["Rested", "Worn", "Went differently"].map(Into::into),
    );
    for w in rows {
        let name = w.worn.encounter.as_deref().unwrap_or("all of these");
        let differ = format!("{} of {}", w.changed, w.worn.fights);
        row(
            &mut out,
            name,
            [cell(Some(&w.rested)), cell(Some(&w.worn)), differ],
        );
    }
    out
}

const LEGEND: &str = "
All three levels together:
  won       share of the fights won
  rounds    average length of the fights that ended
  turns     enemy turns in an average fight
  no turn   enemies that never had a turn
  differ    of two fights by the same level, how often the second one looks different
  one hero  attacks on the hero who got the most, where the enemy could have reached
            another one. A dash means that fewer than 20 fights had 4 such attacks.
  foolish   enemy turns that were idle, wasted a power or walked into fire without
            cover or guard

";

/// Fewer fights with a choice of hero say too little about one encounter.
const BUSY: u32 = 20;

/// How each group fights today, whoever plays, in the order of the story.
fn by_chapter(s: &Summary) -> String {
    let short = |r: Option<Rate>| r.map_or("-".into(), |r| format!("{:.0}%", 100. * r.rate));
    let mut out = String::from(LEGEND);
    let mut line = |cells: [String; 9]| {
        let [
            name,
            won,
            rounds,
            turns,
            unseen,
            differ,
            top,
            foolish,
            title,
        ] = cells;
        let line = format!(
            "{name:<18}{won:>6}{rounds:>8}{turns:>7}{unseen:>9}{differ:>8}{top:>10}{foolish:>9}  {title}"
        );
        let _ = writeln!(out, "{}", line.trim_end());
    };
    let head = [
        "", "won", "rounds", "turns", "no turn", "differ", "one hero", "foolish", "",
    ];
    line(head.map(Into::into));
    let mut chapter = None;
    for l in &s.rooms {
        let id = l.encounter.as_deref().unwrap_or_default();
        let e = rooms::ENCOUNTERS.iter().find(|e| e.id == id);
        if e.is_some_and(|e| chapter.replace(e.chapter) != Some(e.chapter)) {
            let name = format!("{:?}", chapter.unwrap());
            line([name.as_str(), "", "", "", "", "", "", "", ""].map(Into::into));
        }
        let average = |k: &str| {
            let m = l.means.get(k);
            m.map_or("-".into(), |m| format!("{:.1}", m.mean))
        };
        line([
            format!("  {id}"),
            short(l.wins),
            average("rounds"),
            average("enemy_turns"),
            short(l.unseen),
            short(l.differ.map(|d| d.whole)),
            short(l.top.filter(|_| l.busy >= BUSY)),
            short(l.foolish),
            e.map_or("", |e| e.title).into(),
        ]);
    }
    out.push('\n');
    out
}

const QUESTIONS: &str = "\
All encounters and levels together, unless a line names others. A share comes with
its 95% range and (count/all). The brackets hold the target of the later phases.

";

/// What is asked, the answer and the target of the later phases.
fn questions(s: &Summary) -> Vec<(&'static str, String, &'static str)> {
    let a = &s.all;
    let average = s.skills.iter().find(|l| l.skill == Some(Skill::Average));
    let rounds = |l: &Line| {
        let Some(r) = &l.timely else {
            return "none played".into();
        };
        let length = mean(l.means.get("rounds"));
        format!("{length} on average, on target in {}", rate(Some(r)))
    };
    let differ =
        |v: fn(&measure::Differ) -> Option<Rate>| rate(a.differ.and_then(|d| v(&d)).as_ref());
    let kinds = |k: &Option<measure::Kinds>| {
        k.as_ref().map_or_else(
            || "unknown".into(),
            |k| {
                format!(
                    "{}, {} kinds from {} of {} encounters, blind guesses {:.0}%",
                    rate(Some(&k.right)),
                    k.kinds,
                    k.rooms,
                    s.rooms.len(),
                    100. * k.chance
                )
            },
        )
    };
    // Kinds from a few rooms say nothing about the rest.
    let every = |k: &measure::Kinds| k.rooms as usize == rooms::ENCOUNTERS.len();
    let lost = |twice, all, how| format!("{twice} times. In all {all} turns were {how}");
    let think = a.think.map_or_else(
        || "unknown".into(),
        |t| {
            format!(
                "median {:.2} ms, one in twenty over {:.2}, worst {:.2}",
                t.median, t.slow, t.worst
            )
        },
    );
    let even = |e: Option<f64>| {
        e.map_or_else(String::new, |e| {
            format!(", {:.0}% by chance alone", 100. * e)
        })
    };
    let counts = |m: &measure::Count| {
        let mut v: Vec<_> = m.iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        let row = v.iter().map(|(k, n)| format!("{k} {n}"));
        row.collect::<Vec<_>>().join(", ")
    };
    let mut out = vec![
        (
            "Party wins, average player",
            rate(average.and_then(|l| l.wins.as_ref())),
            "within 5 points of the earlier report",
        ),
        ("Rounds, normal fights", rounds(&s.normal), "3 to 4"),
        ("Rounds, bosses", rounds(&s.bosses), "5 to 7"),
        ("Enemies told apart, same fight", kinds(&s.kinds_here), ""),
        (
            "Enemies told apart, all",
            kinds(&s.kinds),
            if s.kinds.as_ref().is_some_and(every) {
                "80% or more"
            } else {
                ""
            },
        ),
        (
            "Factions told apart",
            kinds(&s.factions),
            if s.factions.as_ref().is_some_and(every) {
                "80% or more"
            } else {
                ""
            },
        ),
        (
            "Repeats that differ",
            differ(|d| Some(d.whole)),
            "50% or more",
        ),
        ("  in the opening", differ(|d| d.opening), ""),
        ("  in the targets", differ(|d| d.targets), ""),
        ("  in the powers", differ(|d| d.powers), ""),
        ("Foolish enemy turns", rate(a.foolish.as_ref()), "under 1%"),
        ("  idle", maybe_known(a.idle), ""),
        (
            "    of them held or out of dice",
            maybe_known(a.helpless),
            "",
        ),
        ("  wasted powers", a.wasted.to_string(), ""),
        ("  walked into fire", rate(a.exposed.as_ref()), ""),
        ("Enemy turns on the ground", rate(a.prone.as_ref()), ""),
        (
            "Attacks on one hero",
            format!(
                "{}{}, from {} fights with 4 or more",
                rate(a.top.as_ref()),
                even(a.even),
                a.busy
            ),
            "50% or less",
        ),
        (
            "  fights with over half",
            rate(a.bullied.as_ref()) + ", not counting an odd attack",
            "",
        ),
        (
            "  pairs on the same hero",
            rate(a.same.as_ref()) + &even(a.same_even),
            "",
        ),
        (
            "Turn lost twice running",
            lost(
                a.lost_twice,
                a.lost_turns,
                "lost: knocked down, held or dazed, also by plain damage",
            ),
            "never",
        ),
        (
            "  lost or held twice running",
            lost(a.held_twice, a.held_turns, "lost, or begun held or bound"),
            "",
        ),
        ("Step with an enemy decision", think, "not noticeable"),
        ("Enemies without a single turn", rate(a.unseen.as_ref()), ""),
        ("Fights in which no enemy acted", rate(a.quiet.as_ref()), ""),
        ("Enemy attacks that landed", rate(a.hits.as_ref()), ""),
        ("Enemy attacks that wounded", rate(a.hurt.as_ref()), ""),
    ];
    for (what, key) in [
        ("Wounds taken", "wounds"),
        ("Heroes down", "down"),
        ("Blood spent", "blood_spent"),
        ("Blood drained", "blood_drained"),
        ("Willpower spent", "willpower"),
        ("Items used", "items"),
        ("Ammunition used", "ammo"),
    ] {
        out.push((what, mean(a.means.get(key)) + " per fight", ""));
    }
    out.push(("Enemy turns, as seen", counts(&a.did), ""));
    let ends = a.ends.as_ref().map_or_else(|| "unknown".into(), counts);
    out.push(("Enemy turns, as recorded", ends, ""));
    let ground = a.ground.as_ref().map_or_else(|| "unknown".into(), counts);
    out.push(("Use of the ground", ground, ""));
    let plans = a.plans.as_ref().map_or_else(|| "unknown".into(), counts);
    out.push(("Parts in a group plan", plans, ""));
    let nerve = a.nerve.as_ref().map_or_else(|| "unknown".into(), counts);
    out.push(("Nerve", nerve, ""));
    out.push(("Unfinished fights", a.unfinished.to_string(), "0"));
    out
}

fn maybe_known(n: Option<u32>) -> String {
    n.map_or_else(|| "unknown".into(), |n| n.to_string())
}

/// How far five points are away. Only the whole interval can answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Verdict {
    /// The change is less than 5 points, whatever the truth in the interval.
    Within,
    Outside,
    /// Too few fights to say.
    Unclear,
}

const POINTS: f64 = 0.05;

/// A change from old to new, with its 95 per cent interval.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(super) struct Change {
    pub pairs: u32,
    pub old: f64,
    pub new: f64,
    pub change: f64,
    pub low: Option<f64>,
    pub high: Option<f64>,
}

impl Change {
    /// Each group holds old and new values which began with the same dice.
    fn new(groups: &[Vec<(f64, f64)>]) -> Option<Self> {
        let each = |v: fn(&(f64, f64)) -> f64| {
            Mean::new(groups.iter().map(|g| g.iter().map(v).collect()).collect())
        };
        let d = each(|p| p.1 - p.0)?;
        Some(Self {
            pairs: d.n,
            old: each(|p| p.0)?.mean,
            new: each(|p| p.1)?.mean,
            change: d.mean,
            low: d.low,
            high: d.high,
        })
    }
    /// The same for wins. Agresti and Min's half a pair more of each sort keeps
    /// the interval honest when few or none changed sides. Pairs of one group
    /// count as one. Where the groups say that it should be wider, it is.
    fn wins(groups: &[Vec<(f64, f64)>]) -> Option<Self> {
        let mut c = Self::new(groups)?;
        let real = groups.iter().filter(|g| !g.is_empty()).count() as f64;
        let share = real / f64::from(c.pairs);
        let n = real + 2.;
        let flips = |v: f64| {
            let rows = groups.iter().flatten().filter(|p| p.1 - p.0 == v);
            rows.count() as f64 * share
        };
        let (up, down) = (flips(1.) + 0.5, flips(-1.) + 0.5);
        let mid = (up - down) / n;
        let half = measure::Z * (up + down - (up - down).powi(2) / n).sqrt() / n;
        c.low = Some(c.low.map_or(-1., |l| l.min(mid - half)).max(-1.));
        c.high = Some(c.high.map_or(1., |h| h.max(mid + half)).min(1.));
        Some(c)
    }
    fn verdict(&self) -> Verdict {
        let (Some(low), Some(high)) = (self.low, self.high) else {
            return Verdict::Unclear;
        };
        if low >= -POINTS && high <= POINTS {
            Verdict::Within
        } else if low > POINTS || high < -POINTS {
            Verdict::Outside
        } else {
            Verdict::Unclear
        }
    }
}

/// One group of pairs. An empty name means all of them.
#[derive(Clone, Debug, Serialize)]
pub(super) struct Shift {
    pub encounter: Option<String>,
    pub skill: Option<Skill>,
    pub wins: Change,
    pub verdict: Verdict,
    /// Pairs with a different winner.
    pub flips: u32,
    /// Seeds for each encounter that show a change of 5 points, if as many
    /// flip. Skills on the same seed aren't independent.
    pub needed: u32,
    /// Everything else in [`VALUES`]. Fights where a value is undefined on one
    /// side are left out of it.
    pub means: BTreeMap<&'static str, Change>,
}

/// Old fights against new ones on the same encounter, skill and seed, with a
/// party in the same state.
#[derive(Clone, Debug, Serialize)]
pub(super) struct Comparison {
    pub version: u32,
    pub pairs: u32,
    /// Fights without a partner, left out. Repeats count here as well.
    pub old_only: u32,
    pub new_only: u32,
    /// Pairs that are equal in everything but time. All of them means that the
    /// change did nothing.
    pub equal: u32,
    pub rows: Vec<Shift>,
    pub skills: Vec<Shift>,
    pub all: Option<Shift>,
    /// The worn party for each encounter, then together. Of the above only the
    /// counts include it.
    pub worn: Vec<Shift>,
}

type Pair<'a> = (&'a Fight, &'a Fight);

impl Shift {
    fn new(encounter: Option<&str>, skill: Option<Skill>, pairs: &[Pair]) -> Option<Self> {
        let mut groups: BTreeMap<(&str, u32), Vec<Pair>> = BTreeMap::new();
        for &(a, b) in pairs {
            if encounter.is_none_or(|e| e == a.encounter) && skill.is_none_or(|s| s == a.skill) {
                groups
                    .entry((&a.encounter, a.seed))
                    .or_default()
                    .push((a, b));
            }
        }
        let values = |v: &dyn Fn(&Fight) -> Option<f64>| -> Vec<Vec<(f64, f64)>> {
            let both = |g: &Vec<Pair>| g.iter().filter_map(|p| v(p.0).zip(v(p.1))).collect();
            groups.values().map(both).collect()
        };
        let won = values(&|f| Some(f64::from(u8::from(f.end == End::Won))));
        let wins = Change::wins(&won)?;
        let rooms: BTreeSet<_> = groups.keys().map(|k| k.0).collect();
        let flips = won.iter().flatten().filter(|p| p.0 != p.1).count() as u32;
        Some(Self {
            encounter: encounter.map(Into::into),
            skill,
            verdict: wins.verdict(),
            flips,
            needed: needed_pairs(f64::from(flips) / f64::from(wins.pairs), POINTS)
                .div_ceil(rooms.len() as u32),
            wins,
            means: VALUES
                .iter()
                .filter_map(|(k, v)| Some((*k, Change::new(&values(v))?)))
                .collect(),
        })
    }
}

/// Pairs remove the luck of the dice only as far as both fights run alike, so
/// the gain is large for small changes and vanishes for big ones. The interval
/// takes care of that itself. One in twenty intervals misses the truth: with
/// many rows some will show a change that isn't there.
pub(super) fn compare(old: &[Fight], new: &[Fight]) -> Comparison {
    let key = |f: &Fight| (f.worn, f.encounter.clone(), f.skill, f.seed);
    let find: BTreeMap<_, &Fight> = new.iter().map(|f| (key(f), f)).collect();
    let first: BTreeMap<_, &Fight> = old.iter().map(|f| (key(f), f)).collect();
    let pairs: Vec<Pair> = first
        .iter()
        .filter_map(|(k, a)| Some((*a, *find.get(k)?)))
        .collect();
    let equal = pairs.iter().filter(|(a, b)| a == b).count() as u32;
    let count = pairs.len();
    let (tired, pairs): (Vec<Pair>, Vec<Pair>) = pairs.into_iter().partition(|p| p.0.worn);
    let names = measure::encounters(old);
    let cells = names.iter().flat_map(|&e| SKILLS.map(|k| (e, k)));
    let rooms = names.iter().map(|&e| Some(e)).chain([None]);
    Comparison {
        version: VERSION,
        pairs: count as u32,
        old_only: (old.len() - count) as u32,
        new_only: (new.len() - count) as u32,
        equal,
        rows: cells
            .filter_map(|(e, k)| Shift::new(Some(e), Some(k), &pairs))
            .collect(),
        skills: SKILLS
            .iter()
            .filter_map(|&k| Shift::new(None, Some(k), &pairs))
            .collect(),
        all: Shift::new(None, None, &pairs),
        worn: rooms.filter_map(|e| Shift::new(e, None, &tired)).collect(),
    }
}

const CHANGES: &str = "
Within: the win rate surely moved less than 5 points. Outside: surely more. Unclear:
too few fights to say. The seeds are how many each encounter needs to show 5 points.
One range in twenty misses the truth, so one odd line among many proves nothing.

";

/// The names in [`VALUES`] that don't speak for themselves.
const AVERAGES: &str = "
Averages of one fight, over all pairs with a rested party. Every fight has its own
shares, from 0 to 1.
  wounds_left    health levels the party lacks at the end, older wounds included
  hit_share      enemy attacks that landed
  top_share      attacks on one hero, in fights with 4 or more
  same_share     pairs of attacks on the same hero
  foolish_share  foolish enemy turns
  exposed_share  enemy turns that walked into fire without cover or guard

";

fn wins<'a>(out: &mut String, rows: impl Iterator<Item = &'a Shift>) {
    let _ = writeln!(
        out,
        "{:<16}{:<9}{:>6}{:>7}{:>7}{:>8}  95% range",
        "Wins", "", "pairs", "old", "new", "change"
    );
    for s in rows {
        let w = &s.wins;
        let p = |x: f64| 100. * x;
        let rounds = s.means.get("rounds").map_or_else(String::new, |m| {
            format!("rounds {:.1}, now {:.1}, ", m.old, m.new)
        });
        let _ = writeln!(
            out,
            "{:<16}{:<9}{:>6}{:>6.0}%{:>6.0}%{:>+8.1}  {:+.1} to {:+.1}  {:?}, {rounds}{} seeds would show 5 points",
            s.encounter.as_deref().unwrap_or("all"),
            s.skill.map_or_else(String::new, |k| format!("{k:?}")),
            w.pairs,
            p(w.old),
            p(w.new),
            p(w.change),
            p(w.low.unwrap_or(-1.)),
            p(w.high.unwrap_or(1.)),
            s.verdict,
            s.needed,
        );
    }
}

/// The comparison for the console: wins for each encounter and skill, then
/// every average over all pairs.
pub(super) fn changes(c: &Comparison) -> String {
    let mut out = format!(
        "Old and new fights on the same dice: {} pairs, {} of them equal in everything but time.\n\
         {} old and {} new fights have no partner and are left out.\n",
        c.pairs, c.equal, c.old_only, c.new_only
    );
    if c.equal == c.pairs {
        if c.pairs > 0 {
            out += "Nothing changed in any pair.\n";
        }
        return out;
    }
    out += CHANGES;
    wins(&mut out, c.rows.iter().chain(&c.skills).chain(&c.all));
    if !c.worn.is_empty() {
        out += "\nThe average player with a worn party. Only the counts at the top include these fights:\n\n";
        wins(&mut out, c.worn.iter());
    }
    let Some(all) = &c.all else { return out };
    out += AVERAGES;
    let _ = writeln!(
        out,
        "{:<25}{:>6}{:>9}{:>9}{:>9}  95% range",
        "", "pairs", "old", "new", "change"
    );
    for (k, m) in &all.means {
        let range = match (m.low, m.high) {
            (Some(a), Some(b)) => format!("{a:+.3} to {b:+.3}"),
            _ => "unknown".into(),
        };
        let _ = writeln!(
            out,
            "{k:<25}{:>6}{:>9.3}{:>9.3}{:>+9.3}  {range}",
            m.pairs, m.old, m.new, m.change
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(wins: &[bool]) -> Vec<Fight> {
        let one = |(n, won): (usize, &bool)| Fight {
            rounds: 4,
            wounds: 3,
            party: 2,
            ..Fight::new(
                "chantry",
                Skill::Average,
                n as u32,
                if *won { End::Won } else { End::Lost },
            )
        };
        wins.iter().enumerate().map(one).collect()
    }

    #[test]
    fn every_ending_has_a_column() {
        // A new ending stops here until it has one.
        let n = |a: Act| match a {
            Act::Attack => 0,
            Act::Advance => 1,
            Act::Circle => 2,
            Act::Guard => 3,
            Act::Retreat => 4,
            Act::Rise => 5,
            Act::Cast => 6,
            Act::Earth => 7,
            Act::Reload => 8,
            Act::Struggle => 9,
            Act::Vanish => 10,
            Act::Pinned => 11,
            Act::Swayed => 12,
            Act::Lost => 13,
            Act::Idle => 14,
            Act::Flee => 15,
        };
        assert!(ACTS.into_iter().map(n).eq(0..ACTS.len()));
    }

    #[test]
    fn a_row_has_a_cell_for_every_column() {
        let mut f = set(&[true]);
        f[0].encounter = "a, \"b\"".into();
        f[0].did.insert("Move".into(), 2);
        let text = fights_csv(&f);
        let rows: Vec<&str> = text.lines().collect();
        assert_eq!(rows.len(), 2);
        assert!(rows[0].starts_with("version,encounter,skill,seed,end,rounds,"));
        let start = format!("{VERSION},\"a, \"\"b\"\"\",Average,0,Won,4,");
        assert!(rows[1].starts_with(&start));
        let head: Vec<&str> = rows[0].split(',').collect();
        let cells: Vec<&str> = rows[1].split(',').collect();
        // The quoted name holds a comma.
        assert_eq!(head.len() + 1, cells.len());
        let cell = |k: &str| cells[head.iter().position(|h| *h == k).unwrap() + 1];
        assert_eq!((cell("did_move"), cell("did_cast")), ("2", "0"));
        assert_eq!(cell("worn"), "false");
        // Nothing was written down, so these are unknown and not zero.
        assert_eq!(
            (cell("end_idle"), cell("idle"), cell("mismatch")),
            ("", "", "")
        );
        f[0].worn = true;
        assert!(fights_csv(&f).contains(",false,true,2,false,"));
        f[0].recorded = true;
        assert!(fights_csv(&f).trim_end().ends_with(",0,0,0,0"));
    }

    #[test]
    fn fights_come_back_as_they_were() {
        let dir = std::env::temp_dir().join(format!("vtm-arena-{}", std::process::id()));
        let mut old = set(&[true, false]);
        old[0].end = End::Unfinished;
        old[0].idle = Some(2);
        old[0].even = 2.75;
        old[1].foes.push(measure::Foe {
            key: 4,
            name: "Rat".into(),
            opening: Some("Bite".into()),
            ..Default::default()
        });
        old[1].think.0.push(12);
        let s = Summary::new(&old);
        write(&dir, &old, &s, Level::Ruthless).unwrap();
        let text = fs::read_to_string(dir.join("summary.txt")).unwrap();
        assert_eq!(text, format!("Enemies: Ruthless\n\n{}", table(&s)));
        assert_eq!(head(Level::Standard), "");
        let path = dir.join("fights.json");
        let new = load(&path).unwrap();
        assert_eq!(new, old);
        assert_eq!(new[1].think.0, [12]);
        assert_eq!(
            fights_csv(&new),
            fs::read_to_string(dir.join("fights.csv")).unwrap()
        );
        let text = fs::read_to_string(dir.join("summary.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["version"], VERSION);
        assert_eq!(v["fights"], 2);
        assert_eq!(v["rows"][0]["encounter"], "chantry");
        assert_eq!(v["all"]["wins"]["of"], 2);
        assert!(v["all"]["foolish"].is_object() || v["all"]["foolish"].is_null());
        assert_eq!(s.fights, 2);
        let text = fs::read_to_string(&path).unwrap();
        let now = format!("\"version\":{VERSION}");
        fs::write(&path, text.replacen(&now, "\"version\":0", 1)).unwrap();
        assert!(load(&path).unwrap_err().to_string().contains("version 0"));
        // A report without one of its fields is refused, whichever it is.
        let whole: serde_json::Value = serde_json::from_str(&text).unwrap();
        for at in ["", "/fights/1", "/fights/1/foes/0"] {
            for key in whole.pointer(at).unwrap().as_object().unwrap().keys() {
                // Reports from before the factions have none.
                if key == "faction" {
                    continue;
                }
                let mut cut = whole.clone();
                let part = cut.pointer_mut(at).unwrap().as_object_mut().unwrap();
                part.remove(key);
                fs::write(&path, cut.to_string()).unwrap();
                let e = load(&path).err().unwrap_or_default();
                assert!(
                    e.contains(&format!("missing field `{key}`")),
                    "{at}/{key}: {e}"
                );
            }
        }
        fs::remove_dir_all(dir).unwrap();
        // The folder is gone now, and the message says which one.
        let e = load(&path).unwrap_err();
        assert!(e.starts_with(&path.display().to_string()), "{e}");
    }

    #[test]
    fn a_rate_of_zero_still_shows_how_high_it_may_be() {
        let text = |n, of| percent(&Rate::new(n, of).unwrap());
        assert_eq!(text(0, 270), "0.0% 0.0-1.4");
        assert_eq!(text(0, 20), "0% 0-16");
        assert_eq!(text(10, 20), "50% 30-70");
    }

    #[test]
    fn needed_seeds_are_counted_for_each_encounter() {
        let old = set(&[true; 20]);
        let new = set(&[true, true, true, true, false].repeat(4));
        let both = |set: &[Fight]| -> Vec<Fight> {
            let there = |room: &'static str| {
                let at = move |f: &Fight| Fight {
                    encounter: room.into(),
                    ..f.clone()
                };
                set.iter().map(at)
            };
            there("chantry").chain(there("docks")).collect()
        };
        let c = compare(&both(&old), &both(&new));
        let all = c.all.unwrap();
        assert_eq!(c.rows.len(), 2);
        assert_eq!(all.needed, c.rows[0].needed.div_ceil(2));
    }

    #[test]
    fn the_same_fights_show_no_change() {
        let old = set(&[true; 100]);
        let c = compare(&old, &old);
        assert_eq!((c.pairs, c.equal, c.old_only, c.new_only), (100, 100, 0, 0));
        let all = c.all.unwrap();
        // Half a pair each way: 1.96 / 102.
        let w = all.wins;
        assert_eq!((w.old, w.new, w.change), (1., 1., 0.));
        assert!((w.high.unwrap() - 0.0192).abs() < 1e-4);
        assert_eq!((all.verdict, all.flips), (Verdict::Within, 0));
        // Ten equal pairs don't prove it.
        let few = compare(&old[..10], &old).all.unwrap();
        assert_eq!(few.verdict, Verdict::Unclear);
        // Neither do thirty on ten seeds: 1.96 / 12 each way as before.
        let again = |&skill| {
            let rows = old[..10].iter();
            rows.map(move |f| Fight { skill, ..f.clone() })
        };
        let three: Vec<Fight> = SKILLS.iter().flat_map(again).collect();
        let same = compare(&three, &three).all.unwrap();
        assert_eq!((same.wins.pairs, few.wins.pairs), (30, 10));
        assert_eq!(
            (same.wins.low, same.wins.high),
            (few.wins.low, few.wins.high)
        );
    }

    #[test]
    fn a_change_is_printed_in_its_own_column() {
        let old = set(&[true; 40]);
        let mut new = set(&[vec![true; 10], vec![false; 30]].concat());
        for f in &mut new {
            f.rounds = 6;
        }
        let c = compare(&[&old[..], &old[..2]].concat(), &new);
        assert_eq!((c.old_only, c.new_only), (2, 0));
        let text = changes(&c);
        let row = |k: &str| {
            let line = text.lines().find(|l| l.starts_with(k)).unwrap();
            line.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        let wins = row("chantry");
        assert!(
            wins.starts_with("chantry Average 40 100% 25% -75.0 "),
            "{wins}"
        );
        assert!(wins.contains(" Outside, rounds 4.0, now 6.0, "), "{wins}");
        let rounds = row("rounds ");
        assert!(
            rounds.starts_with("rounds 40 4.000 6.000 +2.000"),
            "{rounds}"
        );
        let v = |low, high| {
            let (low, high) = (Some(low), Some(high));
            Change {
                pairs: 9,
                old: 0.,
                new: 0.,
                change: 0.,
                low,
                high,
            }
            .verdict()
        };
        assert_eq!(v(-0.04, 0.04), Verdict::Within);
        assert_eq!(v(-0.09, -0.06), Verdict::Outside);
        assert_eq!(v(-0.09, 0.), Verdict::Unclear);
    }

    #[test]
    fn every_number_stands_in_the_column_with_its_name() {
        let mut v = serde_json::to_value(&set(&[true])[0]).unwrap();
        let fields = v.as_object_mut().unwrap();
        for (n, x) in fields.values_mut().enumerate() {
            if x.is_number() || x.is_null() {
                *x = (n + 100).into();
            }
        }
        fields["recorded"] = true.into();
        let f: Fight = serde_json::from_value(v.clone()).unwrap();
        let mut seen = 0;
        for (name, of) in COLUMNS {
            if let Some(n) = v[*name].as_f64() {
                assert_eq!(of(&f).parse(), Ok(n), "{name}");
                seen += 1;
            }
        }
        assert_eq!(seen, 35);
    }

    #[test]
    fn each_line_shows_its_own_number() {
        let mut f = set(&[true]);
        f[0] = Fight {
            blood_spent: 7,
            blood_drained: 5,
            attacks: 10,
            connected: 6,
            hurt: 2,
            turns: 20,
            prone: 8,
            exposed: 3,
            ..f[0].clone()
        };
        let s = Summary::new(&f);
        for (line, shows) in [
            ("Blood spent", "7.0 per fight"),
            ("Blood drained", "5.0 per fight"),
            ("Enemy attacks that landed", "(6/10)"),
            ("Enemy attacks that wounded", "(2/10)"),
            ("Enemy turns on the ground", "(8/20)"),
            ("walked into fire", "(3/20)"),
        ] {
            let now = answer(&s, line).0;
            assert!(now.ends_with(shows), "{line}: {now}");
        }
        let all = compare(&f, &f).all.unwrap();
        for (k, v) in [
            ("blood_spent", 7.),
            ("blood_drained", 5.),
            ("hit_share", 0.6),
            ("exposed_share", 0.15),
        ] {
            assert_eq!(all.means[k].old, v, "{k}");
        }
    }

    #[test]
    fn a_change_is_paired_by_seed() {
        // Of 20 pairs, 6 are now lost and 1 is now won.
        let old: Vec<bool> = (0..20).map(|n| n != 10).collect();
        let new: Vec<bool> = (0..20).map(|n| n >= 6).collect();
        let (mut old, mut new) = (set(&old), set(&new));
        for f in &mut new {
            f.wounds += 2;
        }
        new.reverse();
        new.push(Fight::new("mine-1", Skill::New, 0, End::Won));
        old.push(old[0].clone());
        let c = compare(&old, &new);
        assert_eq!((c.pairs, c.old_only, c.new_only, c.equal), (20, 1, 1, 0));
        assert_eq!((c.rows.len(), c.skills.len()), (1, 1));
        let s = &c.rows[0];
        assert_eq!((s.flips, s.wins.pairs), (7, 20));
        assert!((s.wins.change + 0.25).abs() < 1e-9);
        // Agresti and Min give -0.227 +- 0.229, the plain interval -0.25 with
        // 2.093 * sqrt(0.30263 / 20) = 0.2575 on each side. The wider one wins.
        assert!((s.wins.low.unwrap() + 0.5075).abs() < 1e-3, "{:?}", s.wins);
        assert!((s.wins.high.unwrap() - 0.0075).abs() < 1e-3, "{:?}", s.wins);
        assert_eq!(s.verdict, Verdict::Unclear);
        let m = s.means["wounds"];
        assert_eq!((m.old, m.new, m.change), (3., 5., 2.));
        assert_eq!((m.low, m.high), (Some(2.), Some(2.)));
        // Undefined on both sides, so not reported.
        assert!(!s.means.contains_key("hit_share"));
        let text = changes(&c);
        assert!(text.contains("-25.0") && text.contains("rounds 4.0, now 4.0"));
        assert!(compare(&old, &[]).all.is_none());
    }

    #[test]
    fn a_worn_party_is_compared_with_a_worn_party() {
        let rested = set(&[true; 20]);
        let worn = |won: bool| {
            let tired = |f: &Fight| Fight {
                worn: true,
                ..f.clone()
            };
            set(&[won; 20]).iter().map(tired).collect::<Vec<_>>()
        };
        let old = [rested.clone(), worn(true)].concat();
        let new = [rested, worn(false)].concat();
        let c = compare(&old, &new);
        assert_eq!((c.pairs, c.equal, c.old_only, c.new_only), (40, 20, 0, 0));
        let all = c.all.as_ref().unwrap();
        assert_eq!((all.wins.pairs, all.flips, c.rows.len()), (20, 0, 1));
        let names = c.worn.iter().map(|s| s.encounter.as_deref());
        assert!(names.eq([Some("chantry"), None]));
        assert_eq!((c.worn[0].wins.pairs, c.worn[0].flips), (20, 20));
        assert!(changes(&c).contains("worn party"));
        // The same report again says so and nothing else.
        let text = changes(&compare(&old, &old));
        assert!(text.contains("Nothing changed"));
        assert!(!text.contains("95% range"));
        assert!(!changes(&compare(&old, &[])).contains("Nothing changed"));
    }

    #[test]
    fn every_share_is_explained() {
        for (k, _) in VALUES.iter().filter(|v| v.0.ends_with("_share")) {
            assert!(AVERAGES.contains(&format!("\n  {k} ")), "{k}");
        }
    }

    /// [`INTRO`] tells who arrives.
    #[test]
    fn the_party_arrives_as_the_report_says() {
        for e in rooms::ENCOUNTERS {
            let party = company::campaign(e);
            let want = match e.id {
                "teutonic" | "regent" => 2,
                _ if e.room == prague::Room::Mines && e.floor == 1 => 0,
                _ => 1,
            };
            for i in 0..=party.party.others.len() {
                let c = party.sheet(i);
                let name = format!("{} {i}", e.id);
                assert_eq!((c.wounds, c.bashing), (want, 0), "{name}");
                assert!(4 * c.spent_xp() <= 3 * c.xp(), "{name}");
                if let Some(v) = c.vitae() {
                    let half = ["society", "allatius"].contains(&e.id);
                    let part = if half { 2 } else { 3 };
                    assert_eq!(v.pool, v.limits().0 * part / 4, "{name}");
                    assert_eq!(v.aggravated, 0, "{name}");
                    assert!(part == 3 || c.party.others.is_empty());
                }
            }
        }
    }

    /// The value and the target on the line that starts with `what`.
    fn answer(s: &Summary, what: &str) -> (String, &'static str) {
        let rows = questions(s).into_iter();
        let (_, now, goal) = rows.into_iter().find(|q| q.0.trim() == what).unwrap();
        (now, goal)
    }

    #[test]
    fn the_questions_say_what_they_rest_on() {
        // The expert wins, and only the average player may answer.
        let mut f = set(&[false; 4]);
        for n in 4..8 {
            f.push(Fight::new("mine-1", Skill::Expert, n, End::Won));
        }
        f[0].rounds = 9;
        for x in &mut f {
            (x.lost_turns, x.lost_twice) = (3, 1);
            (x.held_turns, x.held_twice) = (5, 2);
        }
        let s = Summary::new(&f);
        assert!(
            answer(&s, "Party wins, average player")
                .0
                .ends_with("(0/4)")
        );
        let (rounds, goal) = answer(&s, "Rounds, normal fights");
        assert!(rounds.ends_with("(3/8)") && goal == "3 to 4", "{rounds}");
        assert_eq!(answer(&s, "Rounds, bosses").0, "none played");
        let (lost, goal) = answer(&s, "Turn lost twice running");
        assert!(lost.starts_with("8 times. In all 24 turns") && goal == "never");
        let held = answer(&s, "lost or held twice running").0;
        assert!(held.starts_with("16 times. In all 40 turns"));
        assert_eq!(answer(&s, "Foolish enemy turns").1, "under 1%");
        for part in ["idle", "wasted powers", "walked into fire"] {
            assert_eq!(answer(&s, part).1, "");
        }
        assert_eq!(answer(&s, "Attacks on one hero").1, "50% or less");
        assert_eq!(
            answer(&Summary::new(&[]), "Party wins, average player").0,
            "unknown"
        );
    }

    #[test]
    fn telling_apart_has_a_target_only_with_every_room() {
        let habits = [("Wolf", "Bite"), ("Archer", "Shot")];
        let foes = habits.map(|(name, move_)| measure::Foe {
            name: name.into(),
            turns: 4,
            moves: [(move_.to_string(), 4)].into(),
            ..Default::default()
        });
        let meet = |rooms: &[Encounter]| -> Summary {
            let one = |e: &Encounter, n| Fight {
                foes: foes.to_vec(),
                ..Fight::new(e.id, Skill::New, n, End::Won)
            };
            let all = rooms.iter().flat_map(|e| (0..5).map(move |n| one(e, n)));
            Summary::new(&all.collect::<Vec<_>>())
        };
        let count = rooms::ENCOUNTERS.len();
        for n in [count - 1, count] {
            let s = meet(&rooms::ENCOUNTERS[..n]);
            let (all, goal) = answer(&s, "Enemies told apart, all");
            assert!(
                all.contains(&format!("from {n} of {n} encounters")),
                "{all}"
            );
            assert_eq!(goal, if n == count { "80% or more" } else { "" });
            assert_eq!(answer(&s, "Enemies told apart, same fight").1, "");
        }
    }

    #[test]
    fn a_share_from_few_fights_is_a_dash() {
        let cells = |fights: usize| -> Vec<String> {
            let mut f = set(&vec![true; fights]);
            for x in &mut f {
                (x.open, x.top, x.turns) = (4, 3, 6);
                x.foes = vec![measure::Foe::default(); 2];
                x.foes[0].turns = 6;
            }
            let text = by_chapter(&Summary::new(&f));
            let row = text.lines().find(|l| l.starts_with("  chantry")).unwrap();
            row.split_whitespace().map(Into::into).collect()
        };
        // Name, won, rounds, turns, no turn, differ, one hero, foolish.
        let want = ["chantry", "100%", "4.0", "6.0", "50%", "-", "75%", "-"];
        assert_eq!(cells(20)[..8], want);
        assert_eq!(cells(19)[6], "-");
    }

    #[test]
    fn the_table_sets_the_worn_party_apart() {
        let rested = set(&[true, true]);
        assert!(!table(&Summary::new(&rested)).contains("Went differently"));
        let mut all = rested.clone();
        all.extend(rested.iter().map(|f| Fight {
            worn: true,
            end: if f.seed == 0 { End::Lost } else { f.end },
            ..f.clone()
        }));
        let text = table(&Summary::new(&all));
        let row = text
            .lines()
            .find(|l| l.starts_with("all of these"))
            .unwrap();
        assert!(row.contains("2/2 ") && row.contains("1/2 ") && row.ends_with("1 of 2"));
    }

    #[test]
    fn the_table_shows_unfinished_fights() {
        let mut f = set(&[true, true, false, true]);
        f[2].end = End::Unfinished;
        let text = table(&Summary::new(&f));
        let row = text.lines().find(|l| l.starts_with("chantry")).unwrap();
        // Wilson for 3 of 4.
        let want = ["chantry", "-", "3/4", "75%", "30-95", "4.0r", "!1", "-"];
        assert_eq!(row.split_whitespace().collect::<Vec<_>>(), want);
        for what in ["Party wins", "Unfinished fights", "Foolish enemy turns"] {
            assert!(text.contains(what));
        }
        assert!(table(&Summary::new(&[])).contains("Nothing was measured"));
    }
}

/// The whole way from a real room to the report.
#[test]
#[ignore = "uses the local game archives"]
fn real_fights_are_told_in_full() {
    let mut stage = rooms::Stage::open(&rooms::ENCOUNTERS[0]);
    let mut play = || -> Vec<Fight> {
        let all = SKILLS.iter().flat_map(|&k| (0..3).map(move |n| (k, n)));
        all.map(|(k, n)| fight(&mut stage, k, n)).collect()
    };
    let (old, new) = (play(), play());
    for f in &old {
        // Every turn has its row, and rows and field tell the same story.
        assert!(!f.recorded || f.rows == f.turns, "{f:?}");
        assert_eq!((f.mismatch, f.unread), (0, 0), "{f:?}");
        assert!(f.hurt <= f.connected && f.connected <= f.attacks, "{f:?}");
    }
    let c = compare(&old, &new);
    assert_eq!((c.pairs, c.equal), (9, 9), "the same seed, another fight");
    let dir = std::env::temp_dir().join(format!("vtm-arena-real-{}", std::process::id()));
    let s = Summary::new(&old);
    write(&dir, &old, &s, Level::Standard).unwrap();
    assert_eq!(load(&dir.join("fights.json")).unwrap(), old);
    fs::remove_dir_all(dir).unwrap();
    println!("{}\n{}", table(&s), changes(&c));
}
