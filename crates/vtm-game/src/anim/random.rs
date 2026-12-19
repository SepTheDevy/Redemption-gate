//! The engine's C-library random generator as the animation rules draw from it.
//!
//! The scenario format pins it to the Microsoft C runtime `rand()`
//! sequence, seed 1 by default. The engine shares one generator among its users; the animation code only draws from a
//! [`RandomSource`]. Revision 2 of `animation` cites the observation of the generator from seed 1 and the draw scale
//! K (`m6/combat_rolls`); foley entry choices and AI and combat draws come from the same generator.

/// A source of C-library random values 0..=32767.
pub trait RandomSource {
    fn next_rand(&mut self) -> u32;
}

/// The Microsoft C runtime `rand()` sequence (a public linear congruential generator).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CRand {
    state: u32,
}

impl CRand {
    /// A generator in state `seed` (1 is the C runtime's default state).
    pub fn new(seed: u32) -> CRand {
        CRand { state: seed }
    }
}

impl Default for CRand {
    fn default() -> CRand {
        CRand::new(1)
    }
}

impl RandomSource for CRand {
    fn next_rand(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.state >> 16) & 0x7fff
    }
}

/// A fixed list of values, for tests and replays; 0 after the end.
#[derive(Clone, Debug, Default)]
pub struct Scripted {
    pub values: Vec<u32>,
    pub pos: usize,
}

impl Scripted {
    pub fn new(values: &[u32]) -> Scripted {
        Scripted {
            values: values.to_vec(),
            pos: 0,
        }
    }

    /// How many values were drawn.
    pub fn drawn(&self) -> usize {
        self.pos
    }
}

impl RandomSource for Scripted {
    fn next_rand(&mut self) -> u32 {
        let v = self.values.get(self.pos).copied().unwrap_or(0);
        self.pos += 1;
        v
    }
}
