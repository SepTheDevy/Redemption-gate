//! The shared treasure generator: one 32-bit state, the linear congruential step
//! x ← 1664525 · x + 1013904223 (mod 2^32), a uniform number u = (x mod 2^23) / 2^23 per draw, seeded from the local
//! time within the hour in milliseconds.

/// The game's one shared generator for treasure rolls and shop stock.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreasureRng {
    x: u32,
    draws: u64,
}

/// The seed of §8.1: minute · 60,000 + second · 1,000 + millisecond of the local wall-clock time.
pub fn seed_of_time(minute: u32, second: u32, millisecond: u32) -> u32 {
    minute * 60_000 + second * 1_000 + millisecond
}

impl TreasureRng {
    pub fn new(seed: u32) -> TreasureRng {
        TreasureRng { x: seed, draws: 0 }
    }

    /// Set the state (the start-up reading of the treasure file, a new shop, §8.1); the draw count restarts.
    pub fn seed(&mut self, seed: u32) {
        self.x = seed;
        self.draws = 0;
    }

    /// The current state.
    pub fn state(&self) -> u32 {
        self.x
    }

    /// Draws made since the last seeding.
    pub fn draws(&self) -> u64 {
        self.draws
    }

    /// One draw that gives the new state x itself (the particle systems' S draws, `particles` §1).
    pub fn step(&mut self) -> u32 {
        self.x = self.x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.draws += 1;
        self.x
    }

    /// Moves the state by another recurrence `f` of a user sharing the generator (the second recurrence of a
    /// `liquid` emitter, `particles` §9.2) and gives the new state; it counts as a draw.
    pub fn advance(&mut self, f: impl FnOnce(u32) -> u32) -> u32 {
        self.x = f(self.x);
        self.draws += 1;
        self.x
    }

    /// One draw: u in [0, 1), a multiple of 2^−23.
    pub fn uniform(&mut self) -> f32 {
        self.x = self.x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.draws += 1;
        (self.x & 0x7f_ffff) as f32 / 8_388_608.0
    }

    /// One draw: an integer in [lo, hi], lo + ⌊u · (hi − lo + 1)⌋ (the product in double precision, I).
    pub fn int(&mut self, lo: i32, hi: i32) -> i32 {
        let u = f64::from(self.uniform());
        let n = f64::from(hi) - f64::from(lo) + 1.0;
        (f64::from(lo) + (u * n).floor()) as i32
    }

    /// One draw: a real in [lo, hi + 1), lo + u · (hi + 1 − lo).
    pub fn real(&mut self, lo: f32, hi: f32) -> f32 {
        let u = self.uniform();
        lo + u * (hi + 1.0 - lo)
    }
}
