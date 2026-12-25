//! Light style curves: the current value V (a single in 0 … 1) and level
//! v = ⌊255·V⌋ of each of the 32 light styles, advanced once per frame in which the world view is drawn by the frame's
//! game time step.
//!
//! - styles 0 and 16–23 are constant (V = 1);
//! - 1, 2, 3 (torch): a random-walk phase and a sine, one draw of the shared C generator per update;
//! - 4, 5, 6 (pulse): rising and falling between a lower limit and 1, no draw;
//! - 7, 8, 9 (fluorescent): on / off with random change times, one draw per switch;
//! - 10–15 and 24–31 have no curve (V = 0).
//!
//! The state lives for the whole process (not reset by a location change, a new game or a load; not saved).

/// The number of light styles.
pub const STYLES: usize = 32;

/// The draw scale K of a C-library draw: 1/32767 rounded to the nearest single.
pub const C_DRAW_SCALE: f32 = 32769.0 / 1_073_741_824.0;

/// A source of the shared C-library generator's values (0 … 32767, `combat` §1.1).
pub trait CDraws {
    fn next_c(&mut self) -> u32;

    /// One draw u = r · K in [0, 1), rounded to a single.
    fn draw(&mut self) -> f32 {
        self.next_c() as f32 * C_DRAW_SCALE
    }

    /// One draw u = r · K with the product kept in double precision (the torch phase and the fluorescent change
    /// time of §14.1).
    fn draw_f64(&mut self) -> f64 {
        f64::from(self.next_c()) * f64::from(C_DRAW_SCALE)
    }
}

impl<F: FnMut() -> u32> CDraws for F {
    fn next_c(&mut self) -> u32 {
        self()
    }
}

/// Torch styles 1, 2, 3: speed σ per millisecond and minimum m.
const TORCH: [(f32, f32); 3] = [(0.05, 0.95), (0.025, 0.8), (0.1, 0.7)];
/// Pulse styles 4, 5, 6: rate r per millisecond and lower limit b.
const PULSE: [(f32, f32); 3] = [(0.001, 0.0), (0.002, 0.2), (0.002, 0.5)];
/// Fluorescent styles 7, 8, 9: longest on time T, first change time (ms) and the state at process start.
const FLUORESCENT: [(f32, f32, bool); 3] = [
    (2000.0, 1000.0, false),
    (1000.0, 500.0, true),
    (600.0, 300.0, false),
];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pulse {
    value: f32,
    rising: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Fluorescent {
    on: bool,
    clock: f32,
    change: f32,
}

/// The state of the animated light styles 1–9.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleCurves {
    phase: [f32; 3],
    torch: [f32; 3],
    pulse: [Pulse; 3],
    fluorescent: [Fluorescent; 3],
    /// What to show of the fluorescent styles instead of on and off.
    softened: Option<[f32; 3]>,
}

impl Default for StyleCurves {
    fn default() -> Self {
        StyleCurves {
            phase: [0.0; 3],
            torch: [1.0; 3],
            pulse: [Pulse {
                value: 0.0,
                rising: true,
            }; 3],
            fluorescent: FLUORESCENT.map(|(_, first, on)| Fluorescent {
                on,
                clock: 0.0,
                change: first,
            }),
            softened: None,
        }
    }
}

/// x minus x truncated toward zero.
fn frac(x: f64) -> f64 {
    x - x.trunc()
}

impl StyleCurves {
    /// Advances the curves by one world frame of game time step `dt_ms` (0 in a paused frame), in style order: three
    /// draws (styles 1, 2, 3), then one per fluorescent switch.
    pub fn advance(&mut self, dt_ms: u32, rand: &mut dyn CDraws) {
        let dt = dt_ms as f32;
        for (k, &(sigma, m)) in TORCH.iter().enumerate() {
            let u = vtm_platform::draws::tagged(vtm_platform::draws::fam::TORCH_TRIPLE, || {
                rand.draw_f64()
            });
            // The single constants are widened; the phase, sine and value are formed in double precision and
            // rounded to singles when stored.
            let (sigma, m) = (f64::from(sigma), f64::from(m));
            let phase = f64::from(self.phase[k]) + u * sigma * f64::from(dt);
            self.torch[k] = (m + (1.0 - m) * ((phase.sin() + 1.0) / 2.0)) as f32;
            self.phase[k] = phase as f32;
        }
        for (p, &(r, b)) in self.pulse.iter_mut().zip(&PULSE) {
            let (r, b) = (f64::from(r), f64::from(b));
            let step = r * f64::from(dt);
            if p.rising {
                let v = f64::from(p.value) + step;
                if v > 1.0 {
                    p.value = (1.0 - frac(v)) as f32;
                    p.rising = false;
                } else {
                    p.value = v as f32;
                }
            } else {
                let v = f64::from(p.value) - step;
                if v < b {
                    p.value = (b + frac(v).abs()) as f32;
                    p.rising = true;
                } else {
                    p.value = v as f32;
                }
            }
        }
        // Rev 24 (O-c, `m6/feed_kill` t 2698): the clock and the change time are singles; the sum clock + Δ is kept
        // in double precision (exact for two singles) and compared strictly; the excess, the rounded sum and the new
        // change times are rounded to singles. The product u·T is unrounded (u = r·K kept in double precision, as the
        // torch phase's draw), after a switch off that product times 0.125 (`m6/feed_kill`: with u rounded to a single
        // first the engine switches at t 2698, with u unrounded every switch falls in the golden's frame).
        for (f, &(t, _, _)) in self.fluorescent.iter_mut().zip(&FLUORESCENT) {
            let sum = f64::from(f.clock) + f64::from(dt);
            if sum > f64::from(f.change) {
                f.on = !f.on;
                f.clock = (sum - f64::from(f.change)) as f32;
                let u = vtm_platform::draws::tagged(
                    vtm_platform::draws::fam::FLUORESCENT_SWITCH,
                    || rand.draw_f64(),
                );
                let ut = u * f64::from(t);
                f.change = if f.on { ut as f32 } else { (ut * 0.125) as f32 };
            } else {
                f.clock = sum as f32;
            }
        }
    }

    /// Sets the stored phase of torch style 1, 2 or 3 (a state fitted to an observation, `light_styles_observed.tsv`).
    pub fn set_torch_phase(&mut self, style: usize, phase: f32) {
        self.phase[style - 1] = phase;
    }

    /// The stored phase of torch style 1, 2 or 3.
    pub fn torch_phase(&self, style: usize) -> f32 {
        self.phase[style - 1]
    }

    /// Sets the value and direction of pulse style 4, 5 or 6.
    pub fn set_pulse(&mut self, style: usize, value: f32, rising: bool) {
        self.pulse[style - 4] = Pulse { value, rising };
    }

    /// Sets the state, clock and current change time of fluorescent style 7, 8 or 9.
    pub fn set_fluorescent(&mut self, style: usize, on: bool, clock: f32, change: f32) {
        self.fluorescent[style - 7] = Fluorescent { on, clock, change };
    }

    /// These curves with their failing lamps as `by` shows them.
    pub fn softened(mut self, by: &super::gentle::Gentle) -> Self {
        self.softened = Some(by.shown());
        self
    }

    /// The current value V of a style (`None` beyond the style numbers).
    pub fn value(&self, style: usize) -> Option<f32> {
        Some(match style {
            0 | 16..=23 => 1.0,
            1..=3 => self.torch[style - 1],
            4..=6 => self.pulse[style - 4].value,
            7..=9 => match self.softened {
                Some(shown) => shown[style - 7],
                None => f32::from(u8::from(self.fluorescent[style - 7].on)),
            },
            10..=15 | 24..=31 => 0.0,
            _ => return None,
        })
    }

    /// The current level v = ⌊255·V⌋ of a style.
    pub fn level(&self, style: usize) -> Option<u8> {
        self.value(style).map(level_of)
    }
}

/// The level v = ⌊255·V⌋ of a value.
pub fn level_of(v: f32) -> u8 {
    (255.0 * v).floor().clamp(0.0, 255.0) as u8
}
