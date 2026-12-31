//! Optional stereo room for the Mines. Only explicitly placed samples enter
//! the room. Keep PCM, streams, menu effects and the stock provider separate.
//! There is no allocation or world query on the audio path.

use crate::law::GAIN_ONE;

/// Position relative to a listener in the play space. Positive azimuth is right.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub metres: f32,
    /// Dot product of source direction with the camera's right vector.
    pub side: f32,
    /// Fraction of blocked paths from listener to source.
    pub blocked: f32,
    /// Relative level for this class of sound, before distance.
    pub gain: f32,
    /// Fade out before the original sample range limit.
    pub range: f32,
}

/// A spoken voice of a scene. It follows the picture, and every word stays clear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speech {
    /// How far away the picture shows the speaker.
    pub metres: f32,
    /// The place in the picture, -1 at the left edge and 1 at the right one.
    pub side: f32,
    /// How much of the place answers, 0 in the open and 1 in a bare hall.
    pub room: f32,
}

#[derive(Clone, Copy)]
struct Filter {
    left: f32,
    right: f32,
    send: f32,
    alpha: f32,
    delay: f32,
}

impl Source {
    fn filter(self, rate: f32) -> Filter {
        let d = self.metres.max(0.);
        let side = self.side.clamp(-1., 1.);
        let wall = self.blocked.clamp(0., 1.);
        // At arm's length the source has width. Past that treat it as a point.
        let pan = side * (d / 1.15).min(1.);
        let limit = self.range.clamp(0.1, 38.);
        let x = ((1. - d / limit) / 0.26).clamp(0., 1.);
        let fade = x * x * (3. - 2. * x);
        let attenuation = (1. + (d / 2.45).powi(2)).powf(-0.60);
        let level = fade * self.gain.clamp(0., 1.);
        let direct = level * attenuation * (1. - 0.76 * wall);
        let cut = (8800. / (1. + 0.09 * d)) * (1. - 0.90 * wall);
        Filter {
            left: direct * (1. - 0.79 * pan).sqrt(),
            right: direct * (1. + 0.79 * pan).sqrt(),
            // The late field falls off more slowly than the direct path.
            send: level * 0.31 * attenuation.powf(0.69) * (1. - 0.48 * wall),
            alpha: 1. - (-std::f32::consts::TAU * cut.max(320.) / rate).exp(),
            // Delay the far ear by at most 630 microseconds.
            delay: (pan * 0.00063 * rate).clamp(-30., 30.),
        }
    }
}

impl Speech {
    /// The quietest a voice gets, however far away the camera stands.
    pub const FLOOR: f32 = 0.80;

    fn filter(self, rate: f32) -> Filter {
        let d = self.metres.max(0.);
        // A voice across the whole picture still belongs to one person in
        // front of the audience. Lines never jump from ear to ear.
        let pan = self.side.clamp(-1., 1.) * 0.46;
        let far = (d - 1.2).max(0.) / 3.2;
        let direct = Self::FLOOR + (1. - Self::FLOOR) / (1. + far * far).sqrt();
        let cut = 15_500. / (1. + 0.085 * d);
        let room = self.room.clamp(0., 1.);
        Filter {
            left: direct * (1. - pan).sqrt(),
            right: direct * (1. + pan).sqrt(),
            // The hall grows around the words while the camera steps back.
            send: room * (0.035 + 0.25 * (1. - (-d / 5.5).exp())),
            alpha: 1. - (-std::f32::consts::TAU * cut.max(6200.) / rate).exp(),
            delay: (pan * 0.00030 * rate).clamp(-30., 30.),
        }
    }
}

pub(crate) struct Emitter {
    current: Filter,
    target: Filter,
    smooth: f32,
    lp: f32,
    samples: [f32; 32],
    head: usize,
}

impl Emitter {
    pub(crate) fn new(source: Source, rate: u32) -> Self {
        Self::with(source.filter(rate as f32), 0.023, rate)
    }
    /// A voice changes its place a little slower than a sound of the world, so
    /// a cut in the middle of a word is felt and not heard.
    pub(crate) fn speech(speech: Speech, rate: u32) -> Self {
        Self::with(speech.filter(rate as f32), 0.070, rate)
    }
    fn with(target: Filter, seconds: f32, rate: u32) -> Self {
        Self {
            current: target,
            target,
            smooth: 1. - (-1. / (seconds * rate as f32)).exp(),
            lp: 0.,
            samples: [0.; 32],
            head: 0,
        }
    }

    pub(crate) fn aim(&mut self, source: Source, rate: u32) {
        self.target = source.filter(rate as f32);
    }

    pub(crate) fn aim_speech(&mut self, speech: Speech, rate: u32) {
        self.target = speech.filter(rate as f32);
    }

    fn delayed(&self, n: f32) -> f32 {
        let k = n as usize;
        let f = n - k as f32;
        let a = (self.head + 32 - k) & 31;
        self.samples[a] * (1. - f) + self.samples[(a + 31) & 31] * f
    }

    /// The original engine gain and effects volume have already been applied.
    /// Accumulate the two direct channels and one mono room send.
    pub(crate) fn place(&mut self, sample: [i64; 2], out: &mut [f32; 3]) {
        let k = self.smooth;
        let p = &mut self.current;
        let dest = self.target;
        p.left += k * (dest.left - p.left);
        p.right += k * (dest.right - p.right);
        p.send += k * (dest.send - p.send);
        p.alpha += k * (dest.alpha - p.alpha);
        p.delay += k * (dest.delay - p.delay);
        let p = *p;
        let mono = (sample[0] + sample[1]) as f32 * (0.5 / GAIN_ONE as f32);
        self.lp += p.alpha * (mono - self.lp);
        if self.lp.abs() < 1e-8 {
            self.lp = 0.;
        }
        self.samples[self.head] = self.lp;
        out[0] += self.delayed(p.delay.max(0.)) * p.left;
        out[1] += self.delayed((-p.delay).max(0.)) * p.right;
        out[2] += self.lp * p.send;
        self.head = (self.head + 1) & 31;
    }
}

struct Line {
    buf: Box<[f32]>,
    head: usize,
    damped: f32,
    decay: f32,
}

impl Line {
    fn new(rate: u32, millis: f32) -> Self {
        let len = (rate as f32 * millis * 0.001).round().max(1.) as usize;
        Self {
            buf: vec![0.; len].into_boxed_slice(),
            head: 0,
            damped: 0.,
            // A 60 dB decay in 1.28 s for the low band.
            decay: 0.001_f32.powf(millis / 1280.),
        }
    }

    fn read(&self) -> f32 {
        self.buf[self.head]
    }

    fn push(&mut self, v: f32) {
        self.buf[self.head] = if v.abs() < 1e-7 { 0. } else { v };
        self.head += 1;
        if self.head == self.buf.len() {
            self.head = 0;
        }
    }
}

#[cfg(test)]
mod tests;

/// Four asymmetric early reflections followed by a damped, orthogonal
/// feedback delay network. One shared late field for all the actors.
pub(crate) struct Room {
    early: [Line; 4],
    diffuse: [Line; 4],
    damp: f32,
    remaining: u32,
    tail: u32,
}
impl Room {
    pub(crate) fn new(rate: u32) -> Self {
        Self {
            early: [18.4, 29.3, 46.6, 68.3].map(|ms| Line::new(rate, ms)),
            diffuse: [31.9, 37.7, 43.9, 53.1].map(|ms| Line::new(rate, ms)),
            damp: 1. - (-std::f32::consts::TAU * 3370. / rate as f32).exp(),
            remaining: 0,
            tail: rate.saturating_mul(3),
        }
    }

    /// Change the late field without clearing the delay lines. Keep the
    /// cave at its authored decay when the listener is in a wide hall.
    pub(crate) fn set_decay(&mut self, millis: f32) {
        let rt60 = millis.clamp(250., 1800.);
        for (line, ms) in self.diffuse.iter_mut().zip([31.9, 37.7, 43.9, 53.1]) {
            line.decay = 0.001_f32.powf(ms / rt60);
        }
    }
    fn reflect(&mut self, send: f32) -> [f32; 2] {
        if send != 0. {
            self.remaining = self.tail;
        }
        if self.remaining == 0 {
            return [0.; 2];
        }
        self.remaining -= 1;
        let early = self.early.each_mut().map(|l| {
            let v = l.read();
            l.push(send);
            v
        });
        let [a, b, c, d] = self.diffuse.each_mut().map(|l| {
            l.damped += self.damp * (l.read() - l.damped);
            if l.damped.abs() < 1e-7 {
                l.damped = 0.;
            }
            l.damped
        });
        let hadamard = [a + b + c + d, a - b + c - d, a + b - c - d, a - b - c + d];
        for ((line, y), x) in self.diffuse.iter_mut().zip(hadamard).zip(early) {
            line.push(0.5 * (x + y * line.decay));
        }
        let [u, v, w, x] = early;
        [
            u * 0.52 + v * 0.19 - w * 0.28 + x * 0.14 + (a - b + c) * 0.25,
            v * 0.49 + u * 0.16 + w * 0.09 - x * 0.3 + (d + b - c) * 0.25,
        ]
    }

    pub(crate) fn add(&mut self, bus: &mut [i64; 2], [l, r, send]: [f32; 3]) {
        let [a, b] = self.reflect(send);
        for (sum, room) in bus.iter_mut().zip([l + a, r + b]) {
            if room == 0. {
                continue;
            }
            let y = *sum as f32 / GAIN_ONE as f32 + room;
            // Keep quiet detail linear. Round off simultaneous impacts before
            // the integer bus saturates, leaving 0.25 dB at either rail.
            let over = (y.abs() - 26300.).max(0.);
            let y = if over > 0. {
                y.signum() * (26300. + 5500. * over / (5500. + over))
            } else {
                y
            };
            *sum = (y * GAIN_ONE as f32).round() as i64;
        }
    }
}
