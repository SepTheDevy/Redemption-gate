//! Original payouts stay auditable. Only the exchange rate changes.
//! A recruit catches up to the party's earned total. Each character
//! spends their own share, retained on their sheet during separations.
use super::*;

pub(in crate::gate) const BOOKS: [&str; 6] = [
    "Mortal Prague",
    "Prague",
    "Vienna",
    "Prague revisited",
    "London",
    "New York",
];
// Original points per displayed XP, chosen from both recorded routes.
// Keep Silver Mines unchanged. Use a common unit to carry fractions through
// chapter boundaries, including 25-point conversations and small enemies.
pub(in crate::gate) const RATES: [u32; 6] = [10, 60, 80, 80, 200, 300];
const SCALE: u32 = 1200;
pub(in crate::gate) fn chapter(room: prague::Room) -> usize {
    match room {
        prague::Room::Place(n) => match n {
            0..=39 => 1,
            40..=62 => 2,
            63..=74 => 3,
            75..=92 => 4,
            _ => 5,
        },
        _ => 0,
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::gate) struct Awards {
    pub kills: u32,
    pub quests: u32,
    pub events: u32,
}
impl Awards {
    pub fn raw(self) -> u32 {
        self.kills + self.quests + self.events
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::gate) struct Ledger(pub [Awards; 6]);
impl Ledger {
    pub fn earned(&self) -> u32 {
        self.0
            .iter()
            .zip(RATES)
            .map(|(a, rate)| a.raw() * (SCALE / rate))
            .sum::<u32>()
            / SCALE
    }
    pub fn original(&self) -> u32 {
        self.0.iter().map(|r| r.raw()).sum()
    }
    pub fn split(&self) -> [u32; 3] {
        let mut t = [0; 3];
        for (r, d) in self.0.iter().zip(RATES) {
            let f = SCALE / d;
            t[0] += r.kills * f;
            t[1] += r.quests * f;
            t[2] += r.events * f;
        }
        // Split whole points by largest remainder for display only.
        let mut shown = t.map(|n| n / SCALE);
        let mut order = [0, 1, 2];
        order.sort_by_key(|&k| std::cmp::Reverse(t[k] % SCALE));
        for &k in order
            .iter()
            .take((self.earned() - shown.iter().sum::<u32>()) as usize)
        {
            shown[k] += 1;
        }
        shown
    }
}
impl Campaign {
    pub(in crate::gate) fn ledger(&self) -> Ledger {
        use chronicle::{Commission, Ending, Shem};
        let j = &self.journey;
        let s = &j.story;
        let mut ledger = Ledger::default();
        let w = &j.watch;
        let mut kills = 20 * j.night.defeated.len() as u32 + w.foes();
        for (n, f) in (1..).zip(&self.floors) {
            for (i, &key) in f.defeated.iter().enumerate() {
                if !f.defeated[..i].contains(&key) {
                    kills += enemy_xp(n, key) * ORIGINAL_PER_XP;
                }
            }
        }
        let mortal = &mut ledger.0[0];
        mortal.kills = kills;
        mortal.quests = 1200 * u32::from(self.done())
            + 100 * (u32::from(j.reported) + u32::from(w.reunion))
            + 300 * u32::from(w.rescued());
        mortal.events = 50
            * (u32::from(j.oath.is_some()) + u32::from(w.reunion) + u32::from(w.locket))
            + s.small_talk();
        // NQD completions are the paid part of each script's non-combat total.
        // Removed reminders (the haven and the return to Prague) pay nothing.
        // FindShipping and ReturnHeart close together. This split never adds XP.
        let quests = [
            400 * u32::from(s.warned())
                + 250 * u32::from(s.north.shem != Shem::Golem)
                + 100 * u32::from(s.north.blessing)
                + 250 * u32::from(s.serena())
                + 100 * u32::from(s.court.progress == Commission::Delivered)
                + 1000 * u32::from(s.tunnels.reported)
                + 1500 * u32::from(s.chantry.done),
            1000 * (u32::from(s.tower.sunrise) + u32::from(s.tower.glass))
                + 2000 * u32::from(s.prison.escaped)
                + 100 * u32::from(s.hex.accepted)
                + 3000 * u32::from(s.hex.journal),
            100 * u32::from(s.council) + 3500 * u32::from(s.castle.fallen),
            4000 * u32::from(s.escaped())
                + 5000 * u32::from(s.temple.met)
                + 9000 * u32::from(s.heart.found)
                + 8000 * u32::from(s.heart.barter)
                + 100 * u32::from(s.voyage.boarded),
            100 * u32::from(s.sewer.codes)
                + 10000 * u32::from(s.sewer.attached)
                + 20000 * u32::from(s.warehouse.exposed)
                + 100
                    * (u32::from(s.factory.inside)
                        + u32::from(s.factory.met)
                        + u32::from(s.factory.palette))
                + 25000 * u32::from(s.factory.office)
                + s.cathedral.ending.map_or(0, Ending::reward),
        ];
        for ((row, events), quests) in ledger.0[1..].iter_mut().zip(s.payouts()).zip(quests) {
            row.quests = quests.min(events);
            row.events = events - row.quests;
        }
        for (&n, f) in &s.floors {
            let row = &mut ledger.0[chapter(prague::Room::Place(n))];
            row.kills += f
                .defeated
                .iter()
                .map(|&id| chronicle::reward(n, id))
                .sum::<u32>();
        }
        ledger
    }
    pub(in crate::gate) fn xp(&self) -> u32 {
        self.ledger().earned()
    }
    // Existing chapter checks still compare the original script awards exactly.
    pub(in crate::gate) fn source_xp(&self) -> u32 {
        self.ledger().original() / ORIGINAL_PER_XP
    }
}
