//! The mouth of a speaker, moved by the words it says.
//!
//! The original lip tracks switch between nine shapes from one thirtieth of a second to the next. Here the line is
//! turned into sounds ([`spell`]), the sounds are laid over the recorded voice ([`hear`], [`align`]) and pull on a
//! jaw that has weight ([`curve`]). That happens once per line. What a frame needs is a pure function of the play
//! time ([`Curve::at`]) and the motion set's own mouth shapes ([`additions`]), so no speaker opens the mouth further
//! than the original did.
//!
//! The models have one jaw bone and no lips. The jaw opens, presses the lips shut, comes forward a little for an `oo`
//! and draws in under the teeth for an `f`.

mod align;
mod curve;
mod hear;
mod spell;
mod table;
#[cfg(test)]
mod tests;
mod words;

use vtm_formats::lipsync::{ROWS_PER_SECOND, Track};
use vtm_formats::nms::{MotionSet, Mouth};

use super::lips::{Addition, SHAPE_FACTOR};
use super::reading::{Reading, Tone};
use crate::anim::pose::BonePose;

pub use curve::{Curve, Shape};
pub use hear::{Voice, hear};

/// The original tracks are this many moments ahead of the voice.
const AHEAD: usize = 4;
/// How far pressed lips go from the closed shape (`a`) towards the tight one (`h`), and an `f` goes.
const PRESS: f32 = 0.35;
const TUCK: f32 = 0.8;
/// How far the jaw comes forward for an `oo`, as a part of the way between the head's bone and its own.
const FORWARD: f32 = 0.12;
/// A mouth that has to stop in the middle of a word closes in this time (ms).
const LET_GO_MS: f32 = 140.0;

/// What is known about a spoken line.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spoken<'a> {
    /// The written line in cp1252; empty when nobody wrote it down.
    pub text: &'a [u8],
    pub voice: Option<&'a Voice>,
    /// The original lip track.
    pub track: Option<&'a Track>,
    /// The length of the voice.
    pub seconds: f32,
}

impl Spoken<'_> {
    /// The movement of the mouth; `None` when there is nothing to go by.
    ///
    /// Best is a text with its voice. A voice alone still tells how far the mouth is open, a track alone which shapes
    /// come when, and a text alone is spread over the length of the line.
    pub fn curve(&self) -> Option<Curve> {
        let voice = self.voice.filter(|v| !v.moments.is_empty());
        let track = self.track.filter(|t| t.rows.iter().any(|r| !r.none));
        let letter = |m: usize| track.and_then(|t| letter(t, m));
        let words = spell::words(self.text);
        let seed = self.text.iter().fold(0x811C_9DC5, |h: u32, &b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        }) ^ (self.seconds.max(0.0) * 1000.0) as u32;
        let effort = self.effort();
        let pulls = if let Some(v) = voice {
            let path = align::path(align::Model::speech(), &words, v, &letter);
            match path.map(|p| align::spans(&words, &p)) {
                Some(s) if !s.is_empty() => {
                    curve::Pulls::of_sounds(&s, Some(v), v.moments.len(), effort, seed)
                }
                _ => curve::Pulls::of_voice(v, letter, effort, seed),
            }
        } else if let Some(t) = track {
            let rows = t.rows.len() as f32 / ROWS_PER_SECOND as f32;
            let seconds = if self.seconds > 0.0 {
                rows.min(self.seconds)
            } else {
                rows
            };
            curve::Pulls::of_track(letter, moments(seconds) + AHEAD, effort, seed)
        } else {
            if words.is_empty() || !(self.seconds > 0.1 && self.seconds < 600.0) {
                return None;
            }
            let spans = align::spread(align::Model::speech(), &words, self.seconds);
            curve::Pulls::of_sounds(&spans, None, moments(self.seconds), effort, seed)
        };
        let curve = pulls.curve();
        Some(if words.is_empty() {
            curve
        } else {
            curve.with_words()
        })
    }

    /// Someone who shouts opens the mouth wider than someone who mourns.
    fn effort(&self) -> f32 {
        if self.text.is_empty() {
            return 1.0;
        }
        let r = Reading::of(&String::from_utf8_lossy(self.text));
        let mood = match r.tone {
            Tone::Threat => 1.0,
            Tone::Wonder | Tone::Question => 0.97,
            Tone::Calm | Tone::Tale => 0.94,
            Tone::Grief => 0.88,
        };
        mood + 0.14 * r.force.clamp(0.0, 1.0)
    }
}

fn moments(seconds: f32) -> usize {
    (seconds / hear::STEP).ceil() as usize
}

/// The letter of a track that belongs to a moment of the voice.
fn letter(t: &Track, moment: usize) -> Option<u8> {
    let at = moment.saturating_sub(AHEAD) as f32 * hear::STEP * ROWS_PER_SECOND as f32;
    t.rows
        .get(at.round() as usize)
        .filter(|r| !r.none)
        .map(|r| r.shape)
}

/// What the mouth of a motion set does for a shape, as an addition to the pose of its jaw bone. `rest` gives the place
/// of a bone in its parent, for the way forward; without it the jaw only turns. `None` for a model without a mouth.
///
/// A turn is a mix of the set's own shapes: `a` closed, the widest of all, and `h` with the teeth on the lip.
pub fn additions(
    set: &MotionSet,
    shape: Shape,
    rest: impl Fn(usize) -> Option<[f32; 3]>,
) -> Option<Addition> {
    let (closed, wide, tight) = extremes(set)?;
    let press = shape.press.clamp(0.0, 1.0) * PRESS;
    let tuck = (-shape.round).clamp(0.0, 1.0) * TUCK;
    let open = shape.open.clamp(0.0, 1.0);
    let shut = press.max(tuck) * (1.0 - open);
    let speaks = shape.speaks.clamp(0.0, 1.0);
    let bone = usize::from(wide.value);
    let turn = |c: usize| {
        let a = closed[c];
        SHAPE_FACTOR * speaks * (a + open * (wide.vector[c] - a) + shut * (tight[c] - a))
    };
    let mut add = BonePose {
        rotation: std::array::from_fn(turn),
        offset: [0.0; 3],
    };
    if let Some(r) = rest(bone) {
        let size = r.iter().map(|x| x * x).sum::<f32>().sqrt().min(40.0);
        // Forward is y. The way back is short: the lip only slips under the teeth.
        let way = shape.round.clamp(-0.3, 1.0) * (1.0 - 0.4 * open);
        add.offset[1] = FORWARD * size * way * speaks;
    }
    let sound = |v: [f32; 3]| v.iter().all(|x| x.is_finite());
    (sound(add.rotation) && sound(add.offset)).then_some(Addition {
        bone,
        add,
        widest: wide.vector.map(|c| SHAPE_FACTOR * c),
        words: shape.words.clamp(0.0, 1.0),
    })
}

/// The closed, the widest and the tightest shape of a set. `None` for a model without a mouth.
fn extremes(set: &MotionSet) -> Option<([f32; 3], Mouth, [f32; 3])> {
    let shape = |i: usize| {
        set.mouths
            .get(i)
            .copied()
            .flatten()
            .filter(|m| m.vector_stored)
    };
    let closed = shape(0).map_or([0.0; 3], |m| m.vector);
    let size = |v: [f32; 3]| {
        v.iter()
            .zip(closed)
            .map(|(x, a)| (x - a) * (x - a))
            .sum::<f32>()
    };
    // `h` turns the other way and is never the widest.
    let wide = (1..9)
        .filter(|&i| i != 7)
        .filter_map(shape)
        .max_by(|a, b| size(a.vector).total_cmp(&size(b.vector)))
        .filter(|m| size(m.vector) > 0.01)?;
    let tight = shape(7)
        .filter(|m| m.value == wide.value)
        .map_or(closed, |m| m.vector);
    Some((closed, wide, tight))
}

/// The last shape of a mouth that was stopped `ms` ago, on its way to rest; `None` when it is there.
pub fn let_go(last: Shape, ms: u64) -> Option<Shape> {
    let x = ms as f32 / LET_GO_MS;
    (x < 1.0).then(|| last.faded(1.0 - x * x * (3.0 - 2.0 * x)))
}
