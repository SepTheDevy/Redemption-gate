//! A walk through the installed campaign that lists every light, and how far away the nearest lamp is that the game
//! lights today. The two lists show what is missing in which level, and what [`super::table`] still has to learn.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

use render::atmosphere::Lamp;
use vtm_game::world::Install;

use super::{Entry, METRE, Panel, PanelKind, panels, table, things};
use crate::game::Assets;
use crate::scene3d::atmosphere::{Place, geometry};

/// A light with no lamp closer than this, in metres, is missing in the lit picture.
const FAR: f64 = 2.5;

/// The list of what matters most leaves out lights smaller than this, in square metres.
const SMALL: f64 = 0.005;

/// Two colours differ if their shares of red, green and blue differ by more than this in all.
const OTHER_COLOUR: f32 = 0.5;

const KINDS: [PanelKind; 12] = {
    use PanelKind::*;
    [
        Lamp,
        Flame,
        Neon,
        Screen,
        Window,
        StainedGlass,
        Lava,
        Blood,
        Alchemy,
        Sigil,
        Beam,
        Other,
    ]
};

/// One light of the lists.
struct Row {
    /// The template of the thing it belongs to, or `wall`, and how many things it stands for.
    source: String,
    count: usize,
    panel: Panel,
    nearest: Option<(f64, Lamp)>,
}

impl Row {
    fn new(source: String, count: usize, panel: Panel, lamps: &[Lamp]) -> Self {
        let nearest = lamps
            .iter()
            .map(|l| (panel.distance(l.at.map(f64::from)) / METRE, *l))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            source,
            count,
            panel,
            nearest,
        }
    }

    /// A wedge of light is not expected to have a lamp.
    fn missing(&self) -> bool {
        self.panel.kind != PanelKind::Beam && self.nearest.is_none_or(|(far, _)| far > FAR)
    }

    fn distance(&self) -> String {
        self.nearest
            .map_or_else(|| "-".into(), |(far, _)| format!("{far:.2}"))
    }

    /// The lamp next to it, if its colour is clearly another one than that of the light.
    fn other_colour(&self) -> Option<Lamp> {
        let share = |c: [f32; 3]| {
            let sum = c.iter().sum::<f32>().max(f32::MIN_POSITIVE);
            c.map(|v| v / sum)
        };
        let (_, lamp) = self.nearest.filter(|_| !self.missing())?;
        let pairs = share(self.panel.colour).into_iter().zip(share(lamp.colour));
        let apart = pairs.map(|(a, b)| (a - b).abs()).sum::<f32>();
        (self.panel.kind != PanelKind::Beam && apart > OTHER_COLOUR).then_some(lamp)
    }
}

struct Map {
    name: String,
    place: &'static str,
    rows: Vec<Row>,
}

impl Map {
    /// The light that no lamp gives, in square metres of full brightness.
    fn missing(&self) -> f64 {
        let rows = self.rows.iter().filter(|r| r.missing());
        rows.map(|r| r.panel.weight()).sum()
    }
}

/// Writes `glow-survey.tsv` and `glow-survey.md` into the folder that `GLOW_OUT` names.
#[test]
#[ignore = "needs an installed game"]
fn survey() {
    let data = std::env::var_os("VTM_DATA").expect("VTM_DATA is the folder of the game's files");
    let out = std::env::var_os("GLOW_OUT").expect("GLOW_OUT is the folder for the lists");
    let mut install = Install::open(Path::new(&data)).unwrap();
    let files = install.res.list(&install.fs, b"Levels", b"nil");
    let scenes = install.res.list(&install.fs, b"Scenes", b"nsd");
    let mut maps = Vec::new();
    let (mut slowest, mut spent) = ((0.0, String::new()), 0.0);
    for level in &files {
        let file = String::from_utf8_lossy(level).to_ascii_lowercase();
        let name = file.trim_end_matches(".nil").to_owned();
        let stem = name.split_once('_').map_or("", |(_, s)| s);
        let scene = scenes
            .iter()
            .filter(|n| n.starts_with(format!("{stem}_").as_bytes()))
            .min();
        let Ok(world) = install.developer_start(level, scene.map(Vec::as_slice), 0) else {
            continue;
        };
        let place = Place::at(&world);
        let (room, _) = geometry(&world, place, &[], &[]);
        if matches!(place, Place::Outdoors | Place::Moonlit | Place::Interior) {
            continue;
        }
        let start = Instant::now();
        let walls = panels(&install, &world);
        let things = things(&install, &mut Assets::default(), &world);
        let took = start.elapsed().as_secs_f64();
        spent += took;
        if took > slowest.0 {
            slowest = (took, name.clone());
        }
        let lamps = &room.lamps;
        let mut rows: Vec<Row> = walls
            .into_iter()
            .map(|p| Row::new("wall".into(), 1, p, lamps))
            .chain(
                things
                    .into_iter()
                    .map(|g| Row::new(g.template, g.count, g.panel, lamps)),
            )
            .collect();
        rows.sort_by(|a, b| super::foremost(&a.panel, &b.panel));
        maps.push(Map {
            name,
            place: place.name(),
            rows,
        });
    }
    assert!(!maps.is_empty(), "no campaign level found");
    let out = Path::new(&out);
    std::fs::write(out.join("glow-survey.tsv"), lines(&maps)).unwrap();
    std::fs::write(out.join("glow-survey.md"), summary(&maps)).unwrap();
    println!(
        "{} levels, {} lights, {:.3} s for a level, {:.3} s for the slowest, {}",
        maps.len(),
        maps.iter().map(|m| m.rows.len()).sum::<usize>(),
        spent / maps.len() as f64,
        slowest.0,
        slowest.1
    );
}

fn triple(v: [f64; 3], digits: usize) -> String {
    v.map(|c| format!("{c:.digits$}")).join(" ")
}

/// A linear colour as it is stored in pictures, with its brightest channel at the top.
fn hex(colour: [f32; 3]) -> String {
    let top = colour.into_iter().fold(f32::MIN_POSITIVE, f32::max);
    colour
        .iter()
        .map(|c| format!("{:02x}", ((c / top).max(0.0).sqrt() * 255.0).round() as u8))
        .collect()
}

/// One line for each light.
fn lines(maps: &[Map]) -> String {
    let mut out = String::from(
        "map\tplace\tkind\tmaterial\tcolour\tpower\tarea_m2\tcentre\tlamp_m\tsource\tcount\tstyle\tround\tnormal\t\
         half_m\tdrawn\treach_m\tlamp_colour\tfloor_m\tweight_m2\taxis\n",
    );
    for m in maps {
        for r in &m.rows {
            let p = &r.panel;
            let lamp = r.nearest.map_or_else(|| "-".into(), |(_, l)| hex(l.colour));
            writeln!(
                out,
                "{}\t{}\t{:?}\t{}\t{}\t{:.2}\t{:.3}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.2} {:.2}\t{:.2}\t{:.1}\t{lamp}\t\
                 {:.1}\t{:.3}\t{}",
                m.name,
                m.place,
                p.kind,
                p.material,
                hex(p.colour),
                p.power,
                p.area,
                triple(p.centre, 0),
                r.distance(),
                r.source,
                r.count,
                p.style.map_or_else(|| "-".into(), |s| s.to_string()),
                u8::from(p.round),
                triple(p.normal, 2),
                p.half[0] / METRE,
                p.half[1] / METRE,
                p.drawn,
                p.reach / METRE,
                p.floor / METRE,
                p.weight(),
                triple(p.axis, 2),
            )
            .unwrap();
        }
    }
    out
}

/// A light in a few words.
fn words(r: &Row) -> String {
    let p = &r.panel;
    let many = if r.count > 1 {
        format!("{} × ", r.count)
    } else {
        String::new()
    };
    let what = if r.source == "wall" {
        p.material.clone()
    } else {
        format!("{} ({})", r.source, p.material)
    };
    format!(
        "{many}{:?} {what} #{} {:.2} m² at {}",
        p.kind,
        hex(p.colour),
        p.weight(),
        triple(p.centre, 0)
    )
}

fn summary(maps: &[Map]) -> String {
    let rows = || maps.iter().flat_map(|m| &m.rows);
    format!(
        "# Lights in the campaign\n\n\
         {} levels with {} lights, {} of them things. {} are farther than {FAR} m from every lamp that the game lights \
         today, beams not counted. The size of a light is its shining area times its brightness as the game draws it, \
         in square metres, and less the farther it is from a floor. All of them are in `glow-survey.tsv`.\n\n\
         {}\n{}\n{}\n{}\n{}",
        maps.len(),
        rows().count(),
        rows().filter(|r| r.source != "wall").count(),
        rows().filter(|r| r.missing()).count(),
        levels(maps),
        worst(maps),
        recoloured(maps),
        common(maps),
        unlisted(maps),
    )
}

fn levels(maps: &[Map]) -> String {
    let mut out = String::from(
        "## Levels\n\nThe number of lights of each kind, and the five that matter most without a lamp nearby.\n\n\
         | level | lights | without a lamp |\n|---|---|---|\n",
    );
    for m in maps {
        let kinds = KINDS.iter().filter_map(|k| {
            let n = m.rows.iter().filter(|r| r.panel.kind == *k).count();
            (n > 0).then(|| format!("{n} {k:?}"))
        });
        let missing = m
            .rows
            .iter()
            .filter(|r| r.missing() && r.panel.weight() >= SMALL)
            .take(5)
            .map(words);
        writeln!(
            out,
            "| {} ({}) | {} | {} |",
            m.place,
            m.name,
            kinds.collect::<Vec<_>>().join(", "),
            missing.collect::<Vec<_>>().join("<br>")
        )
        .unwrap();
    }
    out
}

fn worst(maps: &[Map]) -> String {
    let mut out = String::from("## Where most light is missing\n\n");
    let mut worst: Vec<&Map> = maps.iter().collect();
    worst.sort_by(|a, b| b.missing().total_cmp(&a.missing()));
    for (i, m) in worst.iter().take(10).enumerate() {
        writeln!(
            out,
            "{}. {} ({}): {:.1} m² in {} lights",
            i + 1,
            m.place,
            m.name,
            m.missing(),
            m.rows.iter().filter(|r| r.missing()).count()
        )
        .unwrap();
    }
    out
}

/// Lights whose lamp shines in another colour: the lamp has to change, or it belongs to something else nearby.
fn recoloured(maps: &[Map]) -> String {
    let mut out = String::from(
        "## Lights next to a lamp of another colour\n\n\
         | material | lights | colour | lamp | levels |\n|---|--:|---|---|---|\n",
    );
    let mut found: BTreeMap<&str, (usize, &Row, Lamp, BTreeSet<&str>)> = BTreeMap::new();
    for m in maps {
        for r in &m.rows {
            if let Some(lamp) = r.other_colour() {
                let sum = found
                    .entry(&r.panel.material)
                    .or_insert_with(|| (0, r, lamp, BTreeSet::new()));
                sum.0 += 1;
                sum.3.insert(&m.name);
            }
        }
    }
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(b.0)));
    for (material, (lights, first, lamp, levels)) in found.iter().take(30) {
        writeln!(
            out,
            "| {material} | {lights} | #{} | #{} | {} |",
            hex(first.panel.colour),
            hex(lamp.colour),
            levels.iter().copied().collect::<Vec<_>>().join(", ")
        )
        .unwrap();
    }
    out
}

/// The kinds and names of all lights of the campaign with the number, the light and the levels of each.
type Materials<'a> = BTreeMap<(&'a str, PanelKind), (usize, f64, BTreeSet<&'a str>)>;

fn materials(maps: &[Map]) -> Materials<'_> {
    let mut found = Materials::new();
    for m in maps {
        for r in &m.rows {
            let sum = found.entry((&r.panel.material, r.panel.kind)).or_default();
            sum.0 += r.count;
            sum.1 += r.panel.strength();
            sum.2.insert(&m.name);
        }
    }
    found
}

fn common(maps: &[Map]) -> String {
    let mut out = String::from(
        "## The most common materials\n\nWith their whole light, however the game draws it.\n\n\
         | material | kind | lights | m² | levels |\n|---|---|--:|--:|--:|\n",
    );
    let all = materials(maps);
    let mut common: Vec<_> = all.iter().collect();
    common.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(b.0)));
    for ((material, kind), (lights, area, levels)) in common.iter().take(30) {
        writeln!(
            out,
            "| {material} | {kind:?} | {lights} | {area:.1} | {} |",
            levels.len()
        )
        .unwrap();
    }
    out
}

/// Lights that were only found by the marks in their material. The lists should name them.
fn unlisted(maps: &[Map]) -> String {
    let mut out = String::from("## Lights that no list names\n\n");
    let all = materials(maps);
    let mut names = all
        .keys()
        .filter(|(material, _)| {
            table::entry(material) == Entry::Unlisted && table::emitter(material).is_none()
        })
        .peekable();
    if names.peek().is_none() {
        out += "None.\n";
    }
    for (material, kind) in names {
        writeln!(out, "- {material} ({kind:?})").unwrap();
    }
    out
}
