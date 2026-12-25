//! The look of every level, read from the text files beside this one.
//! `--looks <folder>` reads them from disk instead, so that a place can be tuned without a build.
use render::style::{self, Style};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

/// In reading order. The era files build on the moods of the first one.
const FILES: [(&str, &str); 6] = [
    ("base.look", include_str!("looks/base.look")),
    ("prague.look", include_str!("looks/prague.look")),
    ("vienna.look", include_str!("looks/vienna.look")),
    ("returns.look", include_str!("looks/returns.look")),
    ("london.look", include_str!("looks/london.look")),
    ("newyork.look", include_str!("looks/newyork.look")),
];

/// The files as this run reads them.
static TEXTS: LazyLock<[(&str, String); 6]> = LazyLock::new(|| {
    let folder = std::env::args()
        .skip_while(|a| a != "--looks")
        .nth(1)
        .map(PathBuf::from);
    FILES.map(|(name, own)| {
        let text = folder
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f.join(name)).ok())
            .unwrap_or_else(|| own.into());
        (name, text)
    })
});

static LOOKS: LazyLock<BTreeMap<String, Arc<Style>>> = LazyLock::new(|| {
    let mut all = BTreeMap::new();
    for (name, text) in TEXTS.iter() {
        if let Err(e) = style::read(text, &mut all) {
            log::error!("{name}: {e}");
            eprintln!("{name}: {e}");
        }
    }
    all.into_iter().map(|(k, v)| (k, Arc::new(v))).collect()
});

/// The look of a level by the stem of its file. A level without one keeps the plain picture.
pub(super) fn find(level: &str) -> Arc<Style> {
    LOOKS.get(level).cloned().unwrap_or_default()
}

/// Where the look of a level is written: the file, and the look it builds on if it has one.
pub(crate) fn origin(level: &str) -> Option<(&'static str, Option<&'static str>)> {
    TEXTS.iter().find_map(|(name, text)| {
        text.lines().find_map(|line| {
            let line = line.split("//").next()?;
            let mut words = line.split_whitespace();
            let own = words.next()? == "look" && words.next()? == level;
            own.then(|| (*name, words.nth(1)))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Painted, Place, districts, geometry};
    use super::*;
    use render::air::{Confines, opening};
    use vtm_game::world::Install;

    fn read() -> BTreeMap<String, Style> {
        let mut all = BTreeMap::new();
        for (name, text) in FILES {
            style::read(text, &mut all).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        all
    }

    #[test]
    fn every_level_has_a_look_and_every_look_a_level() {
        let all = read();
        for d in districts::PLACES {
            assert!(all.contains_key(d.map), "{} has no look", d.map);
        }
        let maps: Vec<_> = all.keys().filter(|k| k.contains('_')).collect();
        for map in &maps {
            assert!(Place::named_level(map).is_some(), "{map} is no level");
        }
        assert_eq!(maps.len(), 112);
    }

    /// Prints for every shaft how much of it is inside the rooms and on what heights it ends, and for every cloud
    /// what the walls leave of it: VTM_DATA=<Data>, VTM_LOOKS=<folder> for looks from disk, VTM_MAPS=<part of a name>.
    #[test]
    #[ignore = "needs an installed game"]
    fn shafts_and_clouds_of_every_look_fit_their_rooms() {
        let data = std::env::var_os("VTM_DATA").unwrap();
        let mut install = Install::open(std::path::Path::new(&data)).unwrap();
        let mut all = BTreeMap::new();
        let folder = std::env::var_os("VTM_LOOKS").map(PathBuf::from);
        for (name, own) in FILES {
            let text = folder.as_ref().map_or_else(
                || own.into(),
                |f| std::fs::read_to_string(f.join(name)).unwrap(),
            );
            style::read(&text, &mut all).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let part = std::env::var("VTM_MAPS").unwrap_or_default();
        for (map, look) in all
            .iter()
            .filter(|(k, _)| k.contains('_') && k.contains(&part))
        {
            if look.shafts.is_empty() && look.zones.is_empty() && look.beams.is_empty() {
                continue;
            }
            let Ok(w) = install.developer_start(map.as_bytes(), None, 0) else {
                println!("{map} does not load");
                continue;
            };
            let (room, _) = geometry(&w, Place::at(&w), &[], &[]);
            let walls = Painted::new(&w).walls;
            let start = std::time::Instant::now();
            let confines = Confines::new(look, &room.plumes, &walls);
            let took = start.elapsed().as_secs_f64() * 1000.;
            println!(
                "{map}: {} shafts, {} beams, {} clouds, {took:.1} ms",
                look.shafts.len(),
                look.beams.len(),
                confines.clouds.len()
            );
            for (i, s) in look.shafts.iter().enumerate() {
                let [right, up] = opening(s);
                let mut seen: Vec<_> = (0..49)
                    .map(|k| {
                        let (x, y) = ((k % 7 - 3) as f32 / 7., (k / 7 - 3) as f32 / 7.);
                        let from: [f32; 3] = std::array::from_fn(|k| {
                            s.at[k] + right[k] * x * s.size[0] + up[k] * y * s.size[1]
                        });
                        let (mut gone, mut enters) = (0., 0.);
                        while let Some(hit) = walls.hit(
                            std::array::from_fn(|k| from[k] + s.toward[k] * gone),
                            s.toward,
                            s.length - gone,
                        ) {
                            gone += hit.distance + 0.5;
                            if hit.front && gone > 24. {
                                return ((gone - enters) / 55., from[2] + s.toward[2] * gone);
                            }
                            enters = gone;
                        }
                        ((s.length - enters) / 55., f32::NAN)
                    })
                    .collect();
                let lost = seen.iter().filter(|(_, z)| z.is_nan()).count();
                seen.sort_by(|a, b| a.0.total_cmp(&b.0));
                let short = seen.iter().filter(|(long, _)| *long < 1.5).count();
                let mut ends: Vec<_> = seen
                    .iter()
                    .map(|(_, z)| *z)
                    .filter(|z| !z.is_nan())
                    .collect();
                ends.sort_by(f32::total_cmp);
                let at = |share: f32| ends.get((ends.len() as f32 * share) as usize).copied();
                println!(
                    "  shaft {i} at {:?} {:.1} m long: inside {:.1} m, {short} of 49 blocked, {lost} meet nothing, ends z {:?} {:?} {:?}",
                    s.at.map(|c| c.round()),
                    s.length / 55.,
                    seen[24].0,
                    at(0.1).map(f32::round),
                    at(0.5).map(f32::round),
                    at(0.9).map(f32::round),
                );
            }
            for (zone, whole) in confines.clouds.iter().zip(&look.zones) {
                let volume =
                    |z: &style::Zone| (0..3).map(|k| (z.hi[k] - z.lo[k]) / 55.).product::<f32>();
                if volume(zone) < 0.7 * volume(whole) {
                    println!(
                        "  cloud {:?} to {:?}: {:.0} of {:.0} cubic metres are left",
                        whole.lo.map(f32::round),
                        whole.hi.map(f32::round),
                        volume(zone),
                        volume(whole)
                    );
                }
            }
        }
    }

    #[test]
    fn unknown_levels_keep_the_plain_picture() {
        assert_eq!(*find("somebody_elses_map"), Style::default());
        assert_ne!(*find("p1_oldt"), Style::default());
    }

    #[test]
    fn a_look_knows_its_file_and_its_family() {
        assert_eq!(
            origin("l1_ten1"),
            Some(("london.look", Some("london-club")))
        );
        assert_eq!(origin("prague-night"), Some(("base.look", None)));
        assert_eq!(origin("somebody_elses_map"), None);
    }
}
