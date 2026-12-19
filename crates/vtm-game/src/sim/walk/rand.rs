//! The engine's C-library random generator (scenario_format §3 `rand_seed`: the Microsoft C runtime `rand()`
//! sequence, default state 1, never reseeded by the game).
//!
//! Movement draws one value per detour candidate (movement §4.3). The generator is shared by every system of the
//! engine that draws from it; [`RandSource`] lets the engine hand its one generator to the movement simulation.

/// A source of values 0..=32767.
pub trait RandSource {
    fn next_value(&mut self) -> u32;
}

/// The Microsoft C runtime `rand()` linear congruential generator (state × 214013 + 2531011, output bits 16..30).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CRand {
    pub state: u32,
}

impl CRand {
    pub fn new(seed: u32) -> CRand {
        CRand { state: seed }
    }
}

impl Default for CRand {
    fn default() -> CRand {
        CRand::new(1)
    }
}

impl RandSource for CRand {
    fn next_value(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.state >> 16) & 0x7fff
    }
}

/// A fixed list of values (tests, replays).
#[derive(Clone, Debug, Default)]
pub struct Scripted {
    pub values: Vec<u32>,
    pub at: usize,
}

impl RandSource for Scripted {
    fn next_value(&mut self) -> u32 {
        let v = self.values.get(self.at).copied().unwrap_or(0);
        self.at += 1;
        v
    }
}
