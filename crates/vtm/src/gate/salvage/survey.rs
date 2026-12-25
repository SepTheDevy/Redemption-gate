//! Apply full reward generation to each accessible map identity once per
//! expedition. No damage RNG, copies of game files, or run-specific fixtures.
use super::*;
use digest::Sum;
use inventory::{District, rewards::preview};
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Supply {
    gear: u32,
    sockets: u32,
    cursed: u32,
    gems: u32,
    bad_gems: u32,
    scrolls: u32,
    grades: [u32; 5],
}

#[derive(Default)]
pub(super) struct Survey {
    regions: [Supply; 6],
    cuts: std::collections::HashSet<Item>,
    repeats: std::collections::BTreeMap<u64, std::collections::HashMap<Item, u32>>,
    schools: std::collections::HashSet<Item>,
}

const RUNS: u32 = 128;
const REGIONS: [District; 6] = [
    District::Mines,
    District::Prague,
    District::Vienna,
    District::Castle,
    District::London,
    District::NewYork,
];

impl Survey {
    pub(super) fn visit(&mut self, t: &Thing, id: &str, level: &str) {
        let source = inventory::rewards::placed(level, id);
        let area = District::from_scene(&source);
        let bucket = &mut self.regions[REGIONS.iter().position(|&x| x == area).unwrap()];
        for seed in 1..=u64::from(RUNS) {
            let h = contents(t, id, level, seed, deal::find(id, seed)).unwrap();
            let mut types = std::collections::HashSet::new();
            for &(i, n) in &h.loot {
                assert!(types.insert(i), "{id} {i:?} counted twice");
                assert!(n > 0);
                // The fever died with the Middle Ages.
                assert!(
                    !(area.modern() && i == Item::Remedy),
                    "{level} {id} {}",
                    t.tmpl
                );
                if let Some(p) = preview(seed, &source, i) {
                    bucket.gear += 1;
                    bucket.grades[p.quality as usize] += 1;
                    bucket.sockets += u32::from(p.slots > 0);
                    bucket.cursed += u32::from(p.curse.is_some());
                }
                if let Some(cut) = i.cut() {
                    self.cuts.insert(i);
                    *self.repeats.entry(seed).or_default().entry(i).or_default() += 1;
                    assert!(cut.tier <= area.tier());
                    bucket.gems += 1;
                    bucket.bad_gems += u32::from(cut.cursed());
                } else if i.is_scroll() {
                    bucket.scrolls += 1;
                    self.schools.insert(i);
                }
            }
        }
    }

    pub(super) fn report(&self) {
        let avg = |n: u32| f64::from(n) / f64::from(RUNS);
        println!(
            "Campaign supply {RUNS} seeds, excluding kills, trade and mine caches. {} cuts and {} schools",
            self.cuts.len(),
            self.schools.len()
        );
        for (area, s) in REGIONS.into_iter().zip(&self.regions) {
            if s.gear == 0 && s.gems == 0 {
                continue;
            }
            println!(
                "Supply {area:?} gear {:.1}, socketed {:.1}, cursed {:.1}, gems {:.1}, cursed cuts {:.1}, scrolls {:.1} grades {:?}",
                avg(s.gear),
                avg(s.sockets),
                avg(s.cursed),
                avg(s.gems),
                avg(s.bad_gems),
                avg(s.scrolls),
                s.grades
            );
        }
        let uniques = self
            .repeats
            .values()
            .map(|m| m.len() as u32)
            .collect::<Vec<_>>();
        let spare = self
            .repeats
            .values()
            .flat_map(|m| m.values().map(|n| n.saturating_sub(4)))
            .sum();
        println!(
            "Supply per seed {:.1} distinct, min {}, max {}, {:.1} copies beyond four",
            avg(uniques.iter().sum()),
            uniques.iter().min().unwrap(),
            uniques.iter().max().unwrap(),
            avg(spare)
        );
        assert_eq!(self.cuts.len(), 70);
        assert_eq!(self.schools.len(), 5);
    }
}

/// Every find in the scenes of the campaign: what the third run gets there
/// and a checksum of what many runs get.
pub(in crate::gate) fn ledger(game: &mut Install, runs: u64) -> Vec<String> {
    let mut lines = Vec::new();
    for (room, level, scene) in prague::campaign_scenes() {
        let world = game
            .chronicle_location(level.as_bytes(), Some(scene.as_bytes()), 0, b"christof")
            .unwrap();
        for (key, t) in world.things.iter().enumerate() {
            if !matches!(t.thing_type, 1 | 5 | 6 | 8) {
                continue;
            }
            let Some(id) = identity(t) else { continue };
            let Some(first) = contents(t, &id, &level, 3, deal::find(&id, 3)) else {
                continue;
            };
            let source = inventory::rewards::placed(&level, &id);
            let mut sum = Sum(0);
            write!(sum, "{:?}", document(t)).unwrap();
            for seed in 1..=runs {
                let h = contents(t, &id, &level, seed, deal::find(&id, seed)).unwrap();
                sum.say((h.label, h.original));
                for &(i, n) in &h.loot {
                    sum.say((i, n, preview(seed, &source, i).map(digest::bare)));
                }
            }
            lines.push(format!(
                "scene {room:?} {key} {id} {} {} {:?} {:016x}",
                t.tmpl, first.label, first.loot, sum.0
            ));
        }
    }
    lines
}
