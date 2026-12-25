//! The atlas: what stands where in every level, for the hand that tunes the light. `vtm atlas <Data> <folder>` writes
//! a text and a map for each level and one file with places for the camera. It needs no window and no graphics card,
//! and the game itself never calls it.
use super::{METRE, Pos, distance, launch, lighting::Spot, places};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
use vtm_game::world::Install;
mod canvas;
mod chart;
mod lens;
mod letters;
mod openings;
mod plan;
mod rooms;
mod spots;
mod text;
mod things;

pub const USAGE: &str = "vtm atlas <Data> <folder> [numbers or levels ...] [--looks <folder>]\n\
                         vtm atlas --numbers <views file> [numbers]";

/// Levels that have a look and lie among the others in the game's data, though no story ever goes there. The numbers
/// follow the stops of the light tour.
const APART: [(u8, &str); 4] = [
    (215, "p1_rabi"),
    (216, "p1_oubl"),
    (217, "n1_slum"),
    (218, "n1_suit"),
];

const VIEWS: &str = "views.txt";
const INDEX: &str = "index.txt";
/// First lines of a new file of views.
const FORMAT: &str = "\
// Places for the camera: <name> <map> <x> <y> <z> <heading> [distance or -] [pitch] [eye <x> <y> <z> <yaw> <pitch>]
// Game units, 55 are a metre. Heading 0 looks along +y, 90 along -x. z is the floor below the hero.
// Without distance and pitch the camera stands as in play, 475 from the hero's chest and looking 57 degrees down.
// With eye the lens stands free in the room. Lines can be changed, added and taken out: vtm atlas adds a level only
// when its map is nowhere in this file.
";

/// One level to describe.
struct Job {
    /// The number in the names of its files.
    number: u8,
    /// All numbers the light tour knows it by. None for a level nobody can visit.
    numbers: Vec<u8>,
    map: String,
}

impl Job {
    fn new(number: u8) -> Option<Self> {
        if let Some((_, map)) = APART.iter().find(|(id, _)| *id == number) {
            return Some(Self {
                number,
                numbers: Vec::new(),
                map: (*map).into(),
            });
        }
        let map = places::map(number)?;
        Some(Self {
            number,
            numbers: places::numbers(&map),
            map,
        })
    }
    fn stem(&self) -> String {
        format!("{:03}-{}", self.number, self.map)
    }
}

/// The levels asked for by number or by name, or every level once. In the order of their numbers.
fn jobs(words: &[&String]) -> Result<Vec<Job>, String> {
    let mut ids = Vec::new();
    if words.is_empty() {
        ids.extend(places::all().map(|(id, _)| id));
        ids.extend(APART.map(|(id, _)| id));
    }
    for word in words.iter().flat_map(|w| w.split(',')) {
        let name = word.to_lowercase();
        let apart = APART
            .iter()
            .find(|(id, map)| *map == name || id.to_string() == name);
        if let Some((id, _)) = apart {
            ids.push(*id);
        } else if name.starts_with(|c: char| c.is_ascii_digit()) {
            ids.extend(places::list(&name)?);
        } else {
            let first = places::numbers(&name).first().copied();
            ids.push(first.ok_or_else(|| format!("No level is called {word}"))?);
        }
    }
    let mut out = Vec::<Job>::new();
    for id in ids {
        if out
            .iter()
            .any(|j| j.number == id || j.numbers.contains(&id))
        {
            continue;
        }
        let usual = Job::new(id).and_then(|j| match j.numbers.first() {
            // Of several numbers of a level the usual one names the files, unless another one was asked for.
            Some(first) if words.is_empty() => Job::new(*first),
            _ => Some(j),
        });
        out.extend(usual);
    }
    out.sort_by_key(|j| j.number);
    Ok(out)
}

/// The points of a hand-made file that lie in one level.
type Known = Vec<(String, String, Spot)>;

fn own<'a>(known: &'a Known, job: &Job) -> impl Iterator<Item = spots::View> + use<'a> {
    let (map, mut ids) = (job.map.clone(), job.numbers.clone());
    ids.push(job.number);
    let here = known
        .iter()
        .filter(move |(level, ..)| *level == map || level.parse().is_ok_and(|n| ids.contains(&n)));
    here.map(|(_, name, spot)| {
        // A lens that stands free in the room is what the map shows then.
        let (at, heading) = spot
            .eye
            .map_or((spot.at, spot.heading), |(p, yaw, _)| (p, yaw));
        spots::View {
            name: name.clone(),
            at,
            heading,
            free: spot.eye.is_some(),
        }
    })
}

/// What one level adds to the files about all of them.
struct Entry {
    index: String,
    views: String,
}

fn describe(install: &mut Install, job: Job, known: &Known, out: &Path) -> Result<Entry, String> {
    let stem = job.stem();
    let mut plan = plan::Plan::load(install, job)?;
    let own = own(known, &plan.job).collect::<Vec<_>>();
    let title = format!("{} {}", plan.job.number, plan.job.map);
    let mut views = format!("\n// {title} {}\n", plan.name);
    for v in &plan.views {
        // The tour would stop at a level nobody can visit.
        let start = if plan.job.numbers.is_empty() {
            "// "
        } else {
            ""
        };
        views += &format!("{start}{}\n", v.line(&plan.job.map));
    }
    if !own.is_empty() {
        plan.views = own;
    }
    let write = |name: String, bytes: &[u8]| {
        let path = out.join(name);
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))
    };
    write(format!("{stem}.txt"), text::page(&plan).as_bytes())?;
    for (storey, picture) in chart::charts(&plan)? {
        let which = storey.map_or(String::new(), |s| format!("-{s}"));
        write(format!("{stem}{which}.png"), &picture)?;
    }
    Ok(Entry {
        index: format!("{stem} {}", text::summary(&plan)),
        views,
    })
}

/// Lines of the index by their level, the ones from before and the new ones.
fn index(old: &str, entries: &[Entry]) -> String {
    let lines = old
        .lines()
        .chain(entries.iter().map(|e| e.index.as_str()))
        .filter_map(|line| Some((line.split_whitespace().next()?, line)));
    let lines = lines.collect::<BTreeMap<_, _>>();
    lines
        .into_values()
        .map(|line| format!("{line}\n"))
        .collect()
}

fn atlas(args: &[String]) -> Result<usize, String> {
    let read =
        |file: &Path| std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()));
    if let Some((_, rest)) = args
        .split_first()
        .filter(|(first, _)| *first == "--numbers")
    {
        let (file, only) = rest
            .split_first()
            .ok_or("--numbers needs a file of views")?;
        let only = (!only.is_empty()).then(|| places::list(&only.join(",")));
        let ids = launch::visited(&read(Path::new(file))?, only.transpose()?.as_deref())
            .map_err(|e| format!("{file}, {e}"))?;
        println!(
            "{}",
            ids.iter().map(u8::to_string).collect::<Vec<_>>().join(" ")
        );
        return Ok(0);
    }
    let (mut words, mut rest) = (Vec::new(), args.iter());
    while let Some(arg) = rest.next() {
        // The looks read the name of their folder themselves.
        if arg == "--looks" {
            rest.next().ok_or("--looks needs a folder")?;
        } else if arg.starts_with("--") {
            return Err(format!("Unknown option {arg}"));
        } else {
            words.push(arg);
        }
    }
    let [data, out, levels @ ..] = &words[..] else {
        return Err("name the Data folder of a game and a folder for the atlas".into());
    };
    let (data, out) = (Path::new(data), Path::new(out));
    let start = std::time::Instant::now();
    let jobs = jobs(levels)?;
    let count = jobs.len();
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    // Views that are there already may have been set by hand. They are shown and never changed.
    let file = out.join(VIEWS);
    let before = file.exists().then(|| read(&file)).transpose()?;
    let known = launch::spots(before.as_deref().unwrap_or_default())
        .map_err(|e| format!("{}, {e}", file.display()))?;

    let jobs = Mutex::new(jobs.into_iter().enumerate());
    let done = Mutex::new(BTreeMap::new());
    let failed = AtomicUsize::new(0);
    let next = || jobs.lock().ok()?.next();
    let work = || -> Result<(), String> {
        let mut install = Install::open(data).map_err(|e| format!("{}: {e:?}", data.display()))?;
        while let Some((i, job)) = next() {
            match describe(&mut install, job, &known, out) {
                Ok(entry) => {
                    if let Ok(mut done) = done.lock() {
                        done.insert(i, entry);
                    }
                }
                Err(e) => {
                    eprintln!("{e}");
                    failed.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        Ok(())
    };
    let hands = std::thread::available_parallelism().map_or(4, |n| n.get().div_ceil(2).min(8));
    std::thread::scope(|s| {
        let hands = (0..hands.min(count)).map(|_| s.spawn(work));
        let hands = hands.collect::<Vec<_>>();
        hands.into_iter().try_for_each(|h| {
            h.join()
                .map_err(|_| "a level could not be read".to_owned())?
        })
    })?;

    let entries = done.into_inner().unwrap_or_default().into_values();
    let entries = entries.collect::<Vec<_>>();
    let write = |file: &Path, text: String| {
        std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))
    };
    let list = out.join(INDEX);
    let old = std::fs::read_to_string(&list).unwrap_or_default();
    write(&list, index(&old, &entries))?;
    let mut views = before.unwrap_or_else(|| FORMAT.into());
    let old = views.clone();
    for e in &entries {
        // The second word of the title is the map.
        let map = e.views.split_whitespace().nth(2).unwrap_or_default();
        if !old.split_whitespace().any(|word| word == map) {
            views += &e.views;
        }
    }
    if views != old {
        write(&file, views)?;
    }
    println!(
        "{} levels in {}, {} s",
        entries.len(),
        out.display(),
        start.elapsed().as_secs()
    );
    Ok(failed.into_inner())
}

/// Writes the atlas. Returns 0 when every level is in it, 1 when one is missing and 2 for a wrong call.
pub fn atlas_command(args: &[String]) -> i32 {
    match atlas(args) {
        Ok(failed) => i32::from(failed > 0),
        Err(e) => {
            eprintln!("vtm atlas: {e}\n{USAGE}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(words: &[&str]) -> Result<Vec<u8>, String> {
        let words = words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let words = words.iter().collect::<Vec<_>>();
        Ok(jobs(&words)?.iter().map(|j| j.number).collect())
    }

    #[test]
    fn every_level_of_the_game_is_described_once() {
        let all = jobs(&[]).unwrap();
        assert_eq!(all.len(), 112);
        assert!(all.iter().all(|j| j.numbers.is_empty() == (j.number > 214)));
        let night = all.iter().find(|j| j.map == "p1_cnvt").unwrap();
        assert_eq!((night.number, night.stem().as_str()), (201, "201-p1_cnvt"));
    }

    #[test]
    fn levels_go_by_number_and_by_name() {
        assert_eq!(numbers(&["14,P1_IN4D", "12"]).unwrap(), [12, 14, 205]);
        assert_eq!(numbers(&["n1_slum", "66"]).unwrap(), [66, 217]);
        assert!(numbers(&["nowhere"]).is_err() && numbers(&["19"]).is_err());
    }

    #[test]
    fn the_index_keeps_the_other_levels() {
        let entry = |line: &str| Entry {
            index: line.into(),
            views: String::new(),
        };
        let new = [entry("014-p1_inn4 new"), entry("012-p1_oldt first")];
        let text = index("013-p1_smyn old\n014-p1_inn4 old\n", &new);
        assert_eq!(
            text,
            "012-p1_oldt first\n013-p1_smyn old\n014-p1_inn4 new\n"
        );
    }

    #[test]
    fn a_free_lens_is_what_the_map_shows() {
        let known =
            launch::spots("a p1_in4d 1 2 3 40\nb 14 0 0 0 0\nc 205 0 0 0 0 eye 7 8 9 50 10");
        let known = known.unwrap();
        let views = own(&known, &Job::new(205).unwrap()).collect::<Vec<_>>();
        assert_eq!(views.len(), 2);
        assert_eq!((views[0].at, views[0].heading), ([1., 2., 3.], 40.));
        assert_eq!((views[1].at, views[1].heading), ([7., 8., 9.], 50.));
        assert!(!views[0].free && views[1].free);
    }
}
