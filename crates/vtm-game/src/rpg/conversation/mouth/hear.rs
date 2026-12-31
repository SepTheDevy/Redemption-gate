//! What a voice sounds like over time: its loudness and the rough shape of its spectrum every [`STEP`] seconds. That is
//! all the alignment with the text and the opening of the jaw need.

/// The time between two frames, in seconds.
pub const STEP: f32 = 0.01;
/// The spectrum as this many cosine terms (the overall level, the tilt, …).
pub const TERMS: usize = 9;

/// The quietest level told apart, in dB below the loud parts of the line.
const FLOOR_DB: f32 = -60.0;
/// Below this the voice rests (dB).
const QUIET_DB: f32 = -34.0;
/// The length of one spectrum in samples (about 23 ms at the rates of [`FULL_RATE`]).
const WINDOW: usize = 512;
/// Voices are thinned out to at most this rate.
const FULL_RATE: u32 = 24_000;
/// The edges of the frequency bands in Hz, about even to the ear.
const EDGES: [f32; 14] = [
    80.0, 220.0, 360.0, 520.0, 700.0, 920.0, 1200.0, 1550.0, 2000.0, 2600.0, 3400.0, 4600.0,
    6500.0, 10_000.0,
];
const BANDS: usize = EDGES.len() - 1;

/// [`Voice::opening`]: the mean opening, what each cosine term adds to it and how many moments on both sides count.
const OPEN_MEAN: f32 = 0.31;
const OPENING: [f32; TERMS] = [
    0.0113, 0.0077, -0.0259, -0.0137, -0.0272, 0.0369, 0.0156, 0.0174, -0.002,
];
const AROUND: usize = 2;

/// One moment of a voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// The loudness in dB, 0 for the loud parts of the line.
    pub level: f32,
    /// The cosine terms of the band levels, without the line's own average.
    pub terms: [f32; TERMS],
}

/// A heard voice, one moment every [`STEP`]; moment i is centred on i · STEP.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Voice {
    pub moments: Vec<Moment>,
}

impl Voice {
    /// Whether the voice rests at a moment.
    pub fn rests(&self, i: usize) -> bool {
        self.moments.get(i).is_none_or(|m| m.level < QUIET_DB)
    }

    /// How far a mouth that sounds like this is likely to be open, 0 to 1: a straight fit over many spoken lines.
    pub fn opening(&self, i: usize) -> f32 {
        let from = i.saturating_sub(AROUND);
        let part = &self.moments[from..(i + AROUND + 1).min(self.moments.len()).max(from)];
        let sum: f32 = part
            .iter()
            .map(|m| m.terms.iter().zip(OPENING).map(|(x, w)| x * w).sum::<f32>())
            .sum();
        (OPEN_MEAN + sum / part.len().max(1) as f32).clamp(0.0, 1.0)
    }

    /// The length in seconds.
    pub fn seconds(&self) -> f32 {
        self.moments.len() as f32 * STEP
    }
}

/// Listens to interleaved samples. An empty or silent recording has no moments.
pub fn hear(samples: &[i16], channels: usize, rate: u32) -> Voice {
    let channels = channels.max(1);
    if rate < 4000 || samples.len() < channels {
        return Voice::default();
    }
    let thin = (rate.div_ceil(FULL_RATE)) as usize;
    let block = thin * channels;
    let mono: Vec<f32> = samples
        .chunks_exact(block)
        .map(|c| c.iter().map(|&s| f32::from(s)).sum::<f32>() / (block as f32 * 32768.0))
        .collect();
    let rate = rate as f32 / thin as f32;
    let count = (mono.len() as f32 / (rate * STEP)).ceil() as usize;
    let centre = |i: usize| (i as f32 * STEP * rate) as usize;

    let half = (0.0125 * rate) as usize;
    let mut level: Vec<f32> = (0..count)
        .map(|i| {
            let part = &mono[centre(i).saturating_sub(half)..(centre(i) + half).min(mono.len())];
            part.iter().map(|x| x * x).sum::<f32>() / part.len().max(1) as f32
        })
        .collect();
    let loud = high(&level, 0.92);
    if loud < 1e-8 {
        return Voice::default();
    }
    for l in &mut level {
        *l = (10.0 * (*l / loud + 1e-9).log10()).max(FLOOR_DB);
    }

    let fft = Fft::new();
    let hann: Vec<f32> = (0..WINDOW)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WINDOW as f32).cos())
        .collect();
    let hz = rate / WINDOW as f32;
    let mut bands: Vec<[f32; BANDS]> = Vec::with_capacity(count);
    let mut re = [0.0; WINDOW];
    let mut im = [0.0; WINDOW];
    for i in 0..count {
        for (k, (r, w)) in re.iter_mut().zip(&hann).enumerate() {
            let at = (centre(i) + k).checked_sub(WINDOW / 2);
            *r = w * at.and_then(|a| mono.get(a)).copied().unwrap_or(0.0);
        }
        im.fill(0.0);
        fft.run(&mut re, &mut im);
        let mut b = [0.0; BANDS];
        for (b, e) in b.iter_mut().zip(EDGES.windows(2)) {
            // A recording with a low rate ends below the last bands.
            let from = ((e[0] / hz).round() as usize).min(WINDOW / 2 - 1);
            let to = ((e[1] / hz).round() as usize).clamp(from + 1, WINDOW / 2);
            let sum: f32 = (from..to).map(|k| re[k] * re[k] + im[k] * im[k]).sum();
            *b = sum / (to - from.min(to - 1)) as f32;
        }
        bands.push(b);
    }
    let peak = high(
        &bands
            .iter()
            .map(|b| b.iter().sum::<f32>())
            .collect::<Vec<_>>(),
        0.92,
    );
    let mut moments: Vec<Moment> = level
        .iter()
        .zip(&bands)
        .map(|(&level, b)| {
            let b = b.map(|e| (10.0 * (e / peak + 1e-9).log10()).max(FLOOR_DB - 10.0));
            Moment {
                level,
                terms: std::array::from_fn(|t| {
                    let wave = |k: usize| {
                        (std::f32::consts::PI * t as f32 * (k as f32 + 0.5) / BANDS as f32).cos()
                    };
                    b.iter().enumerate().map(|(k, e)| e * wave(k)).sum::<f32>() / BANDS as f32
                }),
            }
        })
        .collect();

    // The average of the spoken parts goes: it is the person and the microphone.
    let spoken = |m: &&Moment| m.level > QUIET_DB + 6.0;
    let n = moments.iter().filter(spoken).count().max(1) as f32;
    let mean: [f32; TERMS] = std::array::from_fn(|t| {
        moments
            .iter()
            .filter(spoken)
            .map(|m| m.terms[t])
            .sum::<f32>()
            / n
    });
    for m in &mut moments {
        for (x, a) in m.terms.iter_mut().zip(mean) {
            *x -= a;
        }
    }
    Voice { moments }
}

/// The value that a share of all values stays below.
fn high(values: &[f32], share: f32) -> f32 {
    let mut v = values.to_vec();
    let at = ((v.len() as f32 * share) as usize).min(v.len().saturating_sub(1));
    if v.is_empty() {
        return 0.0;
    }
    *v.select_nth_unstable_by(at, f32::total_cmp).1
}

/// A Fourier transform of [`WINDOW`] samples.
struct Fft {
    cos: Vec<f32>,
    sin: Vec<f32>,
}

impl Fft {
    fn new() -> Fft {
        let turn = |i: usize| -std::f32::consts::TAU * i as f32 / WINDOW as f32;
        Fft {
            cos: (0..WINDOW / 2).map(|i| turn(i).cos()).collect(),
            sin: (0..WINDOW / 2).map(|i| turn(i).sin()).collect(),
        }
    }

    fn run(&self, re: &mut [f32; WINDOW], im: &mut [f32; WINDOW]) {
        let bits = WINDOW.trailing_zeros();
        for i in 0..WINDOW {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut half = 1;
        while half < WINDOW {
            let stride = WINDOW / (2 * half);
            for start in (0..WINDOW).step_by(2 * half) {
                for k in 0..half {
                    let (c, s) = (self.cos[k * stride], self.sin[k * stride]);
                    let (a, b) = (start + k, start + k + half);
                    let (r, i) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    (re[b], im[b]) = (re[a] - r, im[a] - i);
                    (re[a], im[a]) = (re[a] + r, im[a] + i);
                }
            }
            half *= 2;
        }
    }
}
