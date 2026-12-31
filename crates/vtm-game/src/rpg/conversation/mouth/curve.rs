//! From sounds with times to the movement of a mouth.
//!
//! Every sound pulls the jaw towards its own opening, some hard (closed lips, hissing teeth), some hardly (a `k` is
//! made far back). A stiff spring line through all pulls gives the co-articulation: a weak sound takes the shape of
//! its neighbours, a round vowel is already on its way during the consonant before it. Closed lips really close, the
//! mouth rests in the pauses and the jaw never moves faster than [`FASTEST`].

use super::align::Span;
use super::hear::{STEP, Voice};
use super::spell::Phone;

/// The fastest change of the opening, per second (1 = from closed to the widest shape).
pub const FASTEST: f32 = 9.0;
/// The mouth is this much ahead of the voice, in seconds: a jaw starts before the sound does.
const LEAD: f32 = 0.025;
/// How stiff the spring line is: it follows pulls up to about this many times a second.
const LIVELY_HZ: f32 = 6.5;
/// Lips stay closed at least this long, in moments, so that the last smoothing cannot open them.
const SHUT: usize = 5;
/// The last smoothing, one half of a symmetric window over moments.
const SOFT: [f32; 3] = [3.0 / 9.0, 2.0 / 9.0, 1.0 / 9.0];
/// Moments at the start of a line that are over before the voice begins ([`LEAD`]).
const AT_ONCE: usize = 4;
/// A pause this short does not close the mouth (seconds).
const SHORT_REST: f32 = 0.11;

/// The mouth at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    /// How far it is open: 0 closed, 1 the widest shape of the model.
    pub open: f32,
    /// How hard the lips are pressed together, 0 to 1.
    pub press: f32,
    /// How far the lips and the jaw are pushed forward (1, `oo`) or drawn in under the teeth (−1, `f`).
    pub round: f32,
    /// Whether the mouth speaks (1) or belongs to the animation (0).
    pub speaks: f32,
    /// Whether it says words (1), for which the jaw obeys the speech alone, or a sound without words (0), a cry of
    /// pain for example, for which the animation may hold the mouth open as well.
    pub words: f32,
}

impl Shape {
    /// This shape on its way to rest: 1 all of it, 0 the mouth of the animation.
    pub fn faded(self, part: f32) -> Shape {
        Shape::mix(self, self, |x, _| x * part)
    }

    /// Two mouths at once, one that starts while the other lets go.
    pub fn with(self, other: Shape) -> Shape {
        let far = |a: f32, b: f32| if a.abs() > b.abs() { a } else { b };
        Shape::mix(self, other, far)
    }

    fn mix(a: Shape, b: Shape, f: impl Fn(f32, f32) -> f32) -> Shape {
        Shape {
            open: f(a.open, b.open),
            press: f(a.press, b.press),
            round: f(a.round, b.round),
            speaks: f(a.speaks, b.speaks),
            words: f(a.words, b.words),
        }
    }
}

/// The opening and the rounding of the letters `a` to `i` of the original lip tracks.
pub const LETTERS: [(f32, f32); 9] = [
    (0.0, 0.0),
    (0.18, 0.0),
    (0.55, 0.0),
    (0.85, 0.0),
    (0.55, 0.8),
    (0.25, 1.0),
    (0.35, 0.0),
    (0.06, -1.0),
    (0.22, 0.0),
];

/// What a sound asks of the mouth.
#[derive(Clone, Copy, Debug)]
struct Pull {
    /// The opening at the start and at the end of the sound (a diphthong moves).
    open: (f32, f32),
    /// How much it insists.
    weight: f32,
    round: (f32, f32),
    round_weight: f32,
}

fn pull(p: Phone) -> Pull {
    let (from, to, weight, round, round_weight) = match p {
        Phone::Aa => (1.00, 0.92, 1.0, (0.0, 0.0), 0.5),
        Phone::Ae => (0.92, 0.84, 1.0, (0.0, 0.0), 0.5),
        Phone::Ah => (0.74, 0.68, 0.9, (0.0, 0.0), 0.4),
        Phone::Ao => (0.78, 0.70, 1.0, (0.5, 0.5), 1.0),
        Phone::Aw => (0.98, 0.40, 1.0, (0.0, 0.8), 1.0),
        Phone::Ax => (0.46, 0.46, 0.5, (0.0, 0.0), 0.2),
        Phone::Ay => (0.98, 0.42, 1.0, (0.0, 0.0), 0.5),
        Phone::Eh => (0.76, 0.70, 0.9, (0.0, 0.0), 0.4),
        Phone::Er => (0.48, 0.42, 0.7, (0.3, 0.3), 0.6),
        Phone::Ey => (0.70, 0.40, 0.9, (0.0, 0.0), 0.5),
        Phone::Ih => (0.54, 0.50, 0.8, (0.0, 0.0), 0.3),
        Phone::Iy => (0.44, 0.36, 0.8, (-0.1, -0.1), 0.6),
        Phone::Ow => (0.66, 0.32, 1.0, (0.7, 1.0), 1.2),
        Phone::Oy => (0.70, 0.40, 1.0, (0.8, 0.0), 1.0),
        Phone::Uh => (0.46, 0.42, 0.8, (0.6, 0.6), 1.0),
        Phone::Uw => (0.30, 0.24, 1.0, (1.0, 1.0), 1.5),
        Phone::M | Phone::B | Phone::P => (0.0, 0.0, 40.0, (0.0, 0.0), 0.3),
        Phone::F | Phone::V => (0.07, 0.07, 5.0, (-1.0, -1.0), 4.0),
        Phone::S | Phone::Z => (0.10, 0.10, 2.5, (0.0, 0.0), 0.3),
        Phone::Sh | Phone::Zh | Phone::Ch | Phone::J => (0.12, 0.12, 2.5, (0.6, 0.6), 1.2),
        Phone::T | Phone::D | Phone::N => (0.17, 0.17, 0.7, (0.0, 0.0), 0.1),
        Phone::Th | Phone::Dh => (0.22, 0.22, 1.2, (0.0, 0.0), 0.5),
        Phone::L => (0.32, 0.32, 0.5, (0.0, 0.0), 0.1),
        Phone::R => (0.24, 0.24, 0.8, (0.4, 0.4), 0.8),
        Phone::W => (0.12, 0.14, 2.0, (1.0, 1.0), 2.0),
        Phone::Y => (0.22, 0.24, 0.8, (0.0, 0.0), 0.4),
        Phone::K | Phone::G | Phone::Ng => (0.28, 0.28, 0.25, (0.0, 0.0), 0.0),
        Phone::H => (0.40, 0.40, 0.05, (0.0, 0.0), 0.0),
    };
    Pull {
        open: (from, to),
        weight,
        round,
        round_weight,
    }
}

/// The movement of a mouth over one line: a pure function of the time since the voice started.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    shapes: Vec<Shape>,
}

impl Curve {
    /// The mouth `t` seconds after the start; at rest before and after the line.
    pub fn at(&self, t: f32) -> Shape {
        let x = (t + LEAD) / STEP;
        if !x.is_finite() || x < 0.0 {
            return Shape::default();
        }
        let i = x as usize;
        let f = x - i as f32;
        let at = |i: usize| self.shapes.get(i).copied().unwrap_or_default();
        // The samples are smooth already: straight lines over 10 ms stay below a hundredth of a degree.
        Shape::mix(at(i), at(i + 1), |a, b| a + (b - a) * f)
    }

    pub fn seconds(&self) -> f32 {
        self.shapes.len() as f32 * STEP
    }

    /// The curve of a line with words, see [`Shape::words`].
    pub fn with_words(mut self) -> Curve {
        for s in &mut self.shapes {
            s.words = s.speaks;
        }
        self
    }
}

/// The pulls on every moment of a line.
pub struct Pulls {
    open: Vec<(f32, f32)>,
    round: Vec<(f32, f32)>,
    /// Moments in which the lips have to be closed (pressed) or the mouth has to rest.
    shut: Vec<bool>,
    rest: Vec<bool>,
}

impl Pulls {
    fn none(n: usize) -> Pulls {
        Pulls {
            open: vec![(0.0, 0.0); n],
            round: vec![(0.0, 0.05); n],
            shut: vec![false; n],
            rest: vec![false; n],
        }
    }

    /// The pulls of sounds with times. `effort` opens or closes the whole line a little, `seed` makes no two lines
    /// quite alike.
    pub fn of_sounds(
        spans: &[Span],
        voice: Option<&Voice>,
        n: usize,
        effort: f32,
        seed: u32,
    ) -> Pulls {
        let mut out = Pulls::none(n);
        let mut spoken = vec![false; n];
        for (i, s) in spans.iter().enumerate() {
            let p = pull(s.phone);
            let from = (s.from / STEP).round() as usize;
            let to = ((s.to / STEP).round() as usize).clamp(from + 1, n.max(from + 1));
            let to = to.min(n);
            if from >= to {
                continue;
            }
            spoken[from..to].fill(true);
            let level = |m: usize| {
                voice
                    .and_then(|v| v.moments.get(m))
                    .map_or(0.0, |v| v.level.max(-30.0))
            };
            let vowel = s.phone.vowel();
            let loudest = (from..to).map(level).fold(-30.0, f32::max);
            // Small words are mumbled, a drawn-out vowel opens fully.
            let long = ((to - from) as f32 * STEP / 0.12).clamp(0.85, 1.12);
            let size = if s.light { 0.85 } else { 1.0 }
                * long
                * effort
                * (1.0 + 0.09 * chance(seed, i as u32));
            let len = (to - from) as f32;
            for m in from..to {
                let x = (m - from) as f32 + 0.5;
                let along = (x / len).clamp(0.0, 1.0);
                // Full weight in the middle, little at the edges, where the neighbour takes over.
                let hold = (2.0 * x.min(len - x) / len.min(8.0)).min(1.0);
                let mix = |(a, b): (f32, f32)| a + (b - a) * ease(along);
                let mut open = mix(p.open);
                if vowel {
                    // Quieter vowels are smaller, and a held one closes as it fades.
                    let loud = 1.08 + 0.013 * (loudest + level(m));
                    open = most(open * size * loud.max(0.3));
                }
                out.open[m] = (open, p.weight * hold);
                out.round[m] = (mix(p.round), p.round_weight * hold + 0.02);
            }
            if s.phone.lips_shut() {
                let to = to.max(from + SHUT).min(n);
                let from = from.min(to.saturating_sub(SHUT));
                out.shut[from..to].fill(true);
            }
        }
        out.rests(|m| !spoken[m] || voice.is_some_and(|v| v.rests(m)));
        out
    }

    /// The pulls of a voice without a text: the sound of it says how far the mouth is open. `hint` is the letter of
    /// the original lip track at a moment, where there is one.
    pub fn of_voice(
        voice: &Voice,
        hint: impl Fn(usize) -> Option<u8>,
        effort: f32,
        seed: u32,
    ) -> Pulls {
        let n = voice.moments.len();
        let mut out = Pulls::none(n);
        for i in 0..n {
            let heard = voice.opening(i);
            let seen = hint(i).map(|l| LETTERS[usize::from(l.min(8))]);
            let open = seen.map_or(heard, |s| 0.5 * (heard + s.0));
            let size = effort * (1.0 + 0.09 * chance(seed, i as u32 / 16));
            out.open[i] = (most(open * size), 0.8);
            if let Some((_, round)) = seen {
                out.round[i] = (round, 0.8);
            }
            out.shut[i] = hint(i) == Some(0) && !voice.rests(i);
        }
        out.rests(|m| voice.rests(m));
        out
    }

    /// The pulls of an original lip track without a voice or a text to go with it.
    pub fn of_track(
        letter: impl Fn(usize) -> Option<u8>,
        n: usize,
        effort: f32,
        seed: u32,
    ) -> Pulls {
        let mut out = Pulls::none(n);
        for i in 0..n {
            let Some(l) = letter(i) else { continue };
            let size = effort * (1.0 + 0.09 * chance(seed, i as u32 / 16));
            out.open[i] = (most(LETTERS[usize::from(l.min(8))].0 * size), 1.0);
            out.round[i] = (LETTERS[usize::from(l.min(8))].1, 0.8);
            out.shut[i] = l == 0;
        }
        out.rests(|m| letter(m).is_none());
        out
    }

    /// Marks the pauses. The mouth takes a moment to close and starts to open before the voice does.
    fn rests(&mut self, quiet: impl Fn(usize) -> bool) {
        let n = self.open.len();
        let mut from = 0;
        while from < n {
            if !quiet(from) {
                from += 1;
                continue;
            }
            let to = (from..n).find(|&m| !quiet(m)).unwrap_or(n);
            let long = (to - from) as f32 * STEP > SHORT_REST || from == 0 || to == n;
            for m in from..to {
                if long {
                    self.open[m] = (0.0, 0.6);
                } else if !self.shut[m] {
                    self.open[m].1 = self.open[m].1.min(0.2);
                }
            }
            if long {
                let a = if from == 0 { 0 } else { from + 7 };
                let b = if to == n { n } else { to.saturating_sub(5) };
                if a < b {
                    self.rest[a..b].fill(true);
                }
            }
            from = to;
        }
    }

    /// The movement that follows the pulls.
    pub fn curve(mut self) -> Curve {
        let n = self.open.len();
        // A little room at the end for the mouth to close.
        for v in [&mut self.open, &mut self.round] {
            v.extend([(0.0, 0.6); 14]);
        }
        self.shut.resize(n + 14, false);
        self.rest.resize(n + 6, false);
        self.rest.resize(n + 14, true);
        // The voice may start at once, the mouth starts shut all the same.
        self.rest[..AT_ONCE.min(n)].fill(true);
        for m in (0..n + 14).filter(|&m| self.shut[m] || self.rest[m]) {
            self.open[m] = (0.0, 40.0);
        }
        let mut open = spring(&self.open);
        for (m, x) in open.iter_mut().enumerate() {
            *x = if self.shut[m] || self.rest[m] {
                0.0
            } else {
                x.clamp(0.0, 1.0)
            };
        }
        slow_down(&mut open, FASTEST * STEP);
        let mark = |on: &[bool]| {
            on.iter()
                .map(|&b| f32::from(u8::from(b)))
                .collect::<Vec<_>>()
        };
        let press = soften(&soften(&mark(&self.shut)));
        // Before the first and after the last sound the mouth belongs to the animation; in between it is just shut.
        let first = self.rest.iter().position(|&r| !r).unwrap_or(n);
        let last = self.rest.iter().rposition(|&r| !r).unwrap_or(0);
        let mut away: Vec<f32> = (0..n + 14)
            .map(|m| if m < first || m > last { 1.0 } else { 0.0 })
            .collect();
        for _ in 0..6 {
            away = soften(&away);
        }
        let open = soften(&open);
        for (r, &rest) in self.round.iter_mut().zip(&self.rest) {
            if rest {
                *r = (0.0, 1.0);
            }
        }
        let round = spring(&self.round);
        let shapes = open
            .iter()
            .zip(&press)
            .zip(round.iter().zip(&away))
            .map(|((&open, &press), (&round, &away))| Shape {
                open,
                press: press.clamp(0.0, 1.0),
                round: round.clamp(-1.0, 1.0),
                speaks: (1.0 - away).clamp(0.0, 1.0),
                words: 0.0,
            })
            .collect();
        Curve { shapes }
    }
}

/// Slows an opening down that comes near the widest shape instead of cutting it off.
fn most(x: f32) -> f32 {
    if x < 0.75 {
        x.max(0.0)
    } else {
        0.75 + 0.25 * ((x - 0.75) / 0.25).tanh()
    }
}

fn ease(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

/// A number from −1 to 1 that is always the same for the same line and place.
pub fn chance(seed: u32, at: u32) -> f32 {
    let mut x = seed ^ at.wrapping_mul(0x9E37_79B9);
    x = (x ^ (x >> 16)).wrapping_mul(0x45D9_F3B5);
    x = (x ^ (x >> 16)).wrapping_mul(0x45D9_F3B5);
    x ^= x >> 16;
    (x & 0xFFFF) as f32 / 32767.5 - 1.0
}

/// The line that stays close to the weighted targets and bends as little as possible: a spring line through the pulls
/// (weighted least squares over the second differences, solved with a banded Cholesky factorisation).
fn spring(pulls: &[(f32, f32)]) -> Vec<f32> {
    let n = pulls.len();
    let stiff = f64::from(1.0 / (std::f32::consts::TAU * LIVELY_HZ * STEP)).powi(4);
    let mut main: Vec<f64> = pulls.iter().map(|p| f64::from(p.1.max(1e-4))).collect();
    let (mut next, mut far) = (vec![0.0; n], vec![0.0; n]);
    let mut x: Vec<f64> = pulls
        .iter()
        .map(|p| f64::from(p.0) * f64::from(p.1.max(1e-4)))
        .collect();
    for i in 1..n.saturating_sub(1) {
        for (a, wa) in [(i - 1, 1.0), (i, -2.0), (i + 1, 1.0)] {
            main[a] += stiff * wa * wa;
        }
        next[i - 1] -= 2.0 * stiff;
        next[i] -= 2.0 * stiff;
        far[i - 1] += stiff;
    }
    // LDL: `next` and `far` become the factors below the diagonal.
    for i in 0..n {
        if i >= 1 {
            let l = next[i - 1];
            x[i] -= l * x[i - 1];
        }
        if i >= 2 {
            x[i] -= far[i - 2] * x[i - 2];
        }
        let (a, b) = (next[i], far[i]);
        let d = main[i];
        if i + 1 < n {
            main[i + 1] -= a * a / d;
            next[i + 1] -= a * b / d;
        }
        if i + 2 < n {
            main[i + 2] -= b * b / d;
        }
        (next[i], far[i]) = (a / d, b / d);
    }
    for i in (0..n).rev() {
        x[i] /= main[i];
        if i + 1 < n {
            x[i] -= next[i] * x[i + 1];
        }
        if i + 2 < n {
            x[i] -= far[i] * x[i + 2];
        }
    }
    x.into_iter().map(|x| x as f32).collect()
}

/// Lowers a line until no step is larger than `step`; what is closed stays closed.
fn slow_down(line: &mut [f32], step: f32) {
    for i in 1..line.len() {
        line[i] = line[i].min(line[i - 1] + step);
    }
    for i in (1..line.len()).rev() {
        line[i - 1] = line[i - 1].min(line[i] + step);
    }
}

fn soften(line: &[f32]) -> Vec<f32> {
    let at = |i: usize, d: isize| {
        let i = i.saturating_add_signed(d).min(line.len() - 1);
        line[i]
    };
    (0..line.len())
        .map(|i| {
            SOFT[0] * at(i, 0) + SOFT[1] * (at(i, -1) + at(i, 1)) + SOFT[2] * (at(i, -2) + at(i, 2))
        })
        .collect()
}
