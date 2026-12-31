//! Lays the sounds of a text over a heard voice: for every sound, when it starts and ends.
//!
//! The text is a chain of sounds with room to rest between the words. Each kind of sound has a typical spectrum
//! ([`Model`]); the cheapest way through the chain over all moments of the voice (Viterbi) is the alignment.

use std::sync::LazyLock;

use super::hear::{Moment, STEP, TERMS, Voice};
use super::spell::{Phone, Word};
use super::table;

/// A sound of the line and when it is spoken, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub phone: Phone,
    pub from: f32,
    pub to: f32,
    /// It belongs to a small word that is hardly ever stressed.
    pub light: bool,
}

/// How many moments back and forth the change of a term is taken over.
const REACH: usize = 2;
/// The terms whose change over time counts too.
const CHANGES: usize = 5;
pub const VALUES: usize = TERMS + CHANGES;

/// The kinds of sound with a spectrum of their own: rest, the two silent starts of the stops, every phone.
pub const KINDS: usize = 3 + Phone::ALL.len();
pub const REST: usize = 0;
const SOFT_STOP: usize = 1;
const HARD_STOP: usize = 2;

pub fn kind(p: Phone) -> usize {
    3 + p as usize
}

/// The kinds a phone goes through.
pub fn kinds(p: Phone) -> &'static [usize] {
    static OF: LazyLock<Vec<Vec<usize>>> = LazyLock::new(|| {
        let of = |&p: &Phone| match p {
            Phone::B | Phone::D | Phone::G | Phone::J => vec![SOFT_STOP, kind(p)],
            Phone::P | Phone::T | Phone::K | Phone::Ch => vec![HARD_STOP, kind(p)],
            _ => vec![kind(p)],
        };
        Phone::ALL.iter().map(of).collect()
    });
    &OF[p as usize]
}

/// What each kind of sound looks like: the mean of every value, one unit being the usual spread.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub spread: [f32; VALUES],
    pub mean: Vec<[f32; VALUES]>,
    /// The usual length of a kind in moments.
    pub length: Vec<f32>,
    /// The cost of every letter of the original lip track at every kind.
    pub letter: Vec<[f32; 9]>,
}

impl Model {
    /// The model of the voices of the game.
    pub fn speech() -> &'static Model {
        static SPEECH: LazyLock<Model> = LazyLock::new(|| {
            let numbers = |s: &str| -> Vec<f32> {
                s.split_whitespace()
                    .filter_map(|x| x.parse().ok())
                    .collect()
            };
            let spread = numbers(table::SPREAD);
            let mut m = Model {
                spread: std::array::from_fn(|i| spread[i] * 0.01),
                mean: Vec::new(),
                length: Vec::new(),
                letter: Vec::new(),
            };
            for (sound, letters) in table::KINDS.lines().filter_map(|l| l.split_once('|')) {
                let v = numbers(sound);
                m.length.push(v[0]);
                m.mean.push(std::array::from_fn(|i| v[i + 1] * 0.1));
                let v = numbers(letters);
                m.letter.push(std::array::from_fn(|i| v[i] * 0.1));
            }
            m
        });
        &SPEECH
    }
}

/// The values of a moment the kinds are told apart by.
pub fn values(voice: &[Moment], i: usize) -> [f32; VALUES] {
    let at = |i: usize| &voice[i.min(voice.len() - 1)].terms;
    let (back, on) = (at(i.saturating_sub(REACH)), at(i + REACH));
    std::array::from_fn(|k| {
        if k < TERMS {
            voice[i].terms[k]
        } else {
            on[k - TERMS] - back[k - TERMS]
        }
    })
}

struct State {
    kind: usize,
    /// Index of the phone in the text (none: a rest).
    phone: Option<usize>,
    /// The cost of staying and of going on.
    stay: f32,
    go: f32,
    /// The cost of leaving out the rest before this state, if there is one.
    skip: Option<f32>,
}

/// Finds the cheapest way through a voice: the index of the sound at every moment, `None` in the rests. No way at all
/// when the voice is too short for the text.
pub fn path(
    model: &Model,
    words: &[Word],
    voice: &Voice,
    track: &dyn Fn(usize) -> Option<u8>,
) -> Option<Vec<Option<usize>>> {
    let mut states: Vec<State> = Vec::new();
    let rest = |states: &mut Vec<State>| {
        states.push(State {
            kind: REST,
            phone: None,
            stay: 0.02,
            go: 0.5,
            skip: None,
        });
    };
    rest(&mut states);
    let mut index = 0;
    let mut before = 1.0;
    for w in words {
        for (i, &p) in w.phones.iter().enumerate() {
            for (k, &kind) in kinds(p).iter().enumerate() {
                let more = (model.length[kind] - 2.0).max(0.4);
                let end = 1.0 / (more + 1.0);
                for part in 0..2 {
                    let first = i == 0 && k == 0 && part == 0;
                    states.push(State {
                        kind,
                        phone: Some(index),
                        stay: if part == 0 {
                            f32::INFINITY
                        } else {
                            -(1.0 - end).ln()
                        },
                        go: if part == 0 { 0.0 } else { -end.ln() },
                        skip: first.then_some(before),
                    });
                }
            }
            index += 1;
        }
        // Leaving out a rest costs more the longer the text wants one.
        before = if w.rest > 0.25 {
            6.0
        } else if w.rest > 0.0 {
            3.0
        } else {
            0.0
        };
        let to_rest = if w.rest > 0.0 { 0.0 } else { 4.0 };
        if let Some(s) = states.last_mut() {
            s.go += to_rest;
            before -= to_rest;
        }
        rest(&mut states);
    }
    let (n, m) = (voice.moments.len(), states.len());
    if n < m.min(index * 2) || n == 0 || index == 0 {
        return None;
    }

    let mut cost = vec![f32::INFINITY; m];
    let mut back = vec![0u8; n * m];
    let mut seen = [0.0; KINDS];
    for i in 0..n {
        let v = values(&voice.moments, i);
        let v: [f32; VALUES] = std::array::from_fn(|k| v[k] / model.spread[k]);
        for (s, mean) in seen.iter_mut().zip(&model.mean) {
            let d: f32 = v.iter().zip(mean).map(|(a, b)| (a - b) * (a - b)).sum();
            // An odd moment must not force the whole line apart.
            *s = (0.5 * d).min(24.0);
        }
        if let Some(l) = track(i) {
            for (s, cost) in seen.iter_mut().zip(&model.letter) {
                *s += cost[usize::from(l)];
            }
        }
        for s in (0..m).rev() {
            let st = &states[s];
            let (mut best, mut how) = (cost[s] + st.stay, 0);
            if s > 0 && cost[s - 1] + states[s - 1].go < best {
                (best, how) = (cost[s - 1] + states[s - 1].go, 1);
            }
            if let (Some(skip), true) = (st.skip, s > 1)
                && cost[s - 2] + states[s - 2].go + skip < best
            {
                (best, how) = (cost[s - 2] + states[s - 2].go + skip, 2);
            }
            if i == 0 {
                best = match s {
                    0 => 0.0,
                    1 => 1.0,
                    _ => f32::INFINITY,
                };
            }
            cost[s] = best + seen[st.kind];
            back[i * m + s] = how;
        }
    }
    let mut s = if cost[m - 2] < cost[m - 1] {
        m - 2
    } else {
        m - 1
    };
    if !cost[s].is_finite() {
        return None;
    }
    let mut out = vec![None; n];
    for i in (0..n).rev() {
        out[i] = states[s].phone;
        s -= usize::from(back[i * m + s]).min(s);
    }
    Some(out)
}

/// The spans of a [`path`].
pub fn spans(words: &[Word], path: &[Option<usize>]) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut now = None;
    let all: Vec<(Phone, bool)> = words
        .iter()
        .flat_map(|w| w.phones.iter().map(|&p| (p, w.light)))
        .collect();
    for (i, &p) in path.iter().enumerate() {
        let at = i as f32 * STEP;
        if p != now {
            if let Some(p) = p {
                let (phone, light) = all[p];
                out.push(Span {
                    phone,
                    from: at,
                    to: at,
                    light,
                });
            }
            now = p;
        }
        if let (Some(_), Some(s)) = (p, out.last_mut()) {
            s.to = at + STEP;
        }
    }
    out
}

/// The sounds of a text at their usual lengths, spread over a line of `seconds`.
pub fn spread(model: &Model, words: &[Word], seconds: f32) -> Vec<Span> {
    let long = |p: Phone| kinds(p).iter().map(|&k| model.length[k]).sum::<f32>() * STEP;
    let last = words.len().saturating_sub(1);
    let rest = |i: usize| if i < last { words[i].rest } else { 0.0 };
    let spoken = |w: &Word| w.phones.iter().map(|&p| long(p)).sum::<f32>();
    let whole: f32 = words
        .iter()
        .enumerate()
        .map(|(i, w)| spoken(w) + rest(i))
        .sum();
    // Recordings begin and end with a breath of silence.
    let edge = (seconds * 0.05).min(0.12);
    let scale = (seconds - 2.0 * edge).max(0.0) / whole.max(STEP);
    let mut at = edge;
    let mut out = Vec::new();
    for (i, w) in words.iter().enumerate() {
        for &phone in &w.phones {
            let to = at + long(phone) * scale;
            out.push(Span {
                phone,
                from: at,
                to,
                light: w.light,
            });
            at = to;
        }
        at += rest(i) * scale;
    }
    out
}
