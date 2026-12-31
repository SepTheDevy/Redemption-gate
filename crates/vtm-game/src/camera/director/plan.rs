//! What a film editor would decide: where a line is cut, who is seen, how close, from which height, and how the camera
//! moves. The words of the line, the place of the line in the talk and what was on the screen before give the reasons.
//!
//! * The room first, then the people, then the faces. Close views are saved for what matters.
//! * Cuts sit between sentences. Inside a sentence only a look at the one who listens is allowed.
//! * Now and then the next speaker is seen before the voice is heard, or the last one after it.
//! * Questions and secrets come closer, threats look up, grief is left alone, stories walk around the people.
//! * Where the original game had a view of its own for a line, the line begins with it.
use super::shots::{Angle, Kind, Move};
use super::wish::Wish;
use super::{Beat, Line, Order, Shown, SpeakerPose, ThingId};
use crate::camera::director::film::Take;
use crate::rpg::conversation::reading::Tone;

/// Numbers that look random and are the same on every visit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Dice(pub u32);

impl Dice {
    /// 0 to 1.
    pub fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(0x9e37_79b9).wrapping_add(0x7f4a_7c15);
        let mut x = self.0;
        x ^= x >> 15;
        x = x.wrapping_mul(0x2c1b_3c6d);
        x ^= x >> 13;
        (x & 4095) as f32 / 4095.
    }
    pub fn within(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.roll()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Who {
    Actor,
    Listener,
    Other(ThingId),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Role {
    /// The first picture of a scene.
    Open,
    Speak,
    /// Someone listens.
    React,
    /// Someone is spoken of who stands in the room.
    Mention,
    /// The next speaker, before the voice.
    Lead,
    /// The last picture of a scene.
    End,
    /// The hero thinks about an answer.
    Choose,
    /// Nobody speaks.
    Quiet,
    /// Nobody speaks, and someone does something with their hands.
    Deed,
    Ordered(Order),
}

/// One piece of a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Part {
    pub start: u32,
    pub len: u32,
    pub who: Who,
    pub role: Role,
    pub tone: Tone,
    pub force: f32,
    /// Travel here without a cut, within this time.
    pub flow: Option<u32>,
    /// The view of the original.
    pub wish: Option<Wish>,
}

/// One way to film a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Idea {
    pub kind: Kind,
    pub angle: Angle,
    pub act: Move,
    pub weight: f32,
    /// The size of the move.
    pub power: f32,
}

/// What the editor remembers.
#[derive(Clone)]
pub(super) struct Past {
    pub first: bool,
    /// The running take and how long it has been seen.
    pub now: Option<(Take, f32)>,
    pub last: Option<Shown>,
    pub recent: Vec<(ThingId, Kind)>,
    pub act: Option<Move>,
    pub since_wide: u32,
    /// Matching views of the two in a row.
    pub reverses: u32,
    /// The strongest means are used once per scene.
    pub vertigo: bool,
    pub eyes: bool,
    /// People around who can be seen listening.
    pub others: Vec<ThingId>,
    pub pair: bool,
}

impl Past {
    /// Whether this one has just been on the screen.
    fn seen(&self, who: ThingId) -> bool {
        self.now.is_some_and(|(take, _)| take.subject == who)
            || self.recent.iter().rev().take(2).any(|r| r.0 == who)
    }
}

/// How long a view of someone who speaks like this wants to be, in milliseconds.
fn pace(tone: Tone, force: f32) -> f32 {
    let ms = match tone {
        Tone::Threat => 3300.,
        Tone::Wonder => 4300.,
        Tone::Question => 4300.,
        Tone::Calm => 4900.,
        Tone::Tale => 5600.,
        Tone::Grief => 7000.,
    };
    ms * (1.12 - 0.25 * force)
}

/// Views shorter than this look like a mistake.
const REST: u32 = 1700;

/// The mood of the words at this moment of a line. The whole of them lasts so many milliseconds.
fn mood(line: &Line, whole: u32, at: u32) -> (Tone, f32) {
    line.reading
        .sentence((line.begun + at) as f32 / whole as f32)
        .map_or((line.reading.tone, line.reading.force), |s| {
            (s.tone, s.force)
        })
}
fn part(line: &Line, whole: u32, start: u32, len: u32, who: Who, role: Role) -> Part {
    let (tone, force) = mood(line, whole, start + 250);
    Part {
        start,
        len,
        who,
        role,
        tone,
        force,
        flow: None,
        wish: None,
    }
}

pub(super) fn parts(line: &Line, past: &Past, dice: &mut Dice) -> Vec<Part> {
    let whole = (line.begun + line.ms).max(1);
    if line.orders.is_empty() {
        free(line, whole, false, past, dice)
    } else {
        ordered(line, whole, past, dice)
    }
}

/// Parts that nobody has asked for. The speaker may have been seen just `before`.
fn free(line: &Line, whole: u32, before: bool, past: &Past, dice: &mut Dice) -> Vec<Part> {
    let total = line.ms;
    let mood = |at| mood(line, whole, at);
    let part = |start, len, who, role| part(line, whole, start, len, who, role);
    if line.beat == Beat::Choice {
        let mut p = part(0, 13_000, Who::Actor, Role::Choose);
        (p.tone, p.force) = (Tone::Calm, 0.2);
        p.flow = Some(1700);
        return vec![p];
    }
    if matches!(line.pose, SpeakerPose::Moving) {
        return vec![part(0, total.max(4000), Who::Actor, Role::Speak)];
    }
    if matches!(line.beat, Beat::Silence | Beat::Deed) {
        let (mut parts, mut at, mut who) = (Vec::new(), 0, Who::Actor);
        let (role, away) = match line.beat {
            Beat::Deed => (Role::Deed, 0.25),
            _ => (Role::Quiet, 0.6),
        };
        while at < total {
            let rest = total - at;
            let len = dice.within(3300., 4700.) as u32;
            let len = if rest < len + REST { rest } else { len };
            let role = match who {
                _ if past.first && at == 0 => Role::Open,
                Who::Actor => role,
                _ => Role::Quiet,
            };
            parts.push(part(at, len, who, role));
            at += len;
            who = if who == Who::Actor && past.pair && dice.roll() < away {
                Who::Listener
            } else {
                Who::Actor
            };
        }
        return parts;
    }
    let seams: Vec<u32> = line
        .reading
        .seams(whole)
        .filter_map(|s| s.checked_sub(line.begun))
        .filter(|s| *s >= 1300 && s + 1300 <= total)
        .collect();
    let mut at = 0;
    let (mut who, mut role) = (Who::Actor, Role::Speak);
    if past.first {
        role = Role::Open;
    } else if before && past.pair && total > 3700 {
        (who, role) = (Who::Listener, Role::React);
    }
    if let Some((take, age)) = past.now
        && !past.first
        && !line.cut
    {
        let left = (take.span() - age).max(0.);
        let same = take.subject == line.actor;
        let shared = take.kind.open() && take.kind != Kind::Full;
        if (same || (shared && dice.roll() < 0.4)) && left > 1100. {
            // The running view is good for these words too. Leave it at the next sentence.
            let left = left as u32;
            at = seams
                .iter()
                .copied()
                .filter(|s| *s < left + 900)
                .max()
                .unwrap_or(left);
            if at + REST > total {
                at = total;
            }
        } else if !same && line.listener == Some(take.subject) && total > 3600 && dice.roll() < 0.34
        {
            // The voice first, the speaker a moment later.
            at = dice.within(320., 760.) as u32;
        }
    }
    let mut parts = Vec::new();
    let mut reacted = role == Role::React;
    let mut wish = line.wish.filter(|w| {
        // Whoever is named so is on the screen as long as the speaker is.
        w.who != line.actor || w.special()
    });
    if let Some(w) = wish
        && !past.first
    {
        let on = past.now.map(|(take, age)| (take, take.span() - age));
        if w.who == line.actor || w.shared() {
            let there = on.is_some_and(|(take, _)| {
                Some(take.kind) == w.kind && (take.subject == w.who || w.shared())
            });
            if there {
                wish = None;
            } else {
                at = 0;
            }
        } else if total < 2 * REST && !(line.listener == Some(w.who) && past.seen(line.actor)) {
            // There is no time for both, and the words belong to whoever says them.
            wish = None;
        } else {
            // The original looks at someone who does not speak. The voice follows a moment later.
            wish = None;
            reacted = true;
            let ideal = dice.within(1900., 2900.) as u32;
            let len = if total < 2 * REST {
                total
            } else {
                // Both get the time that a view needs.
                let most = (total - REST).min(3600);
                seams
                    .iter()
                    .copied()
                    .filter(|s| (REST..=most).contains(s))
                    .min_by_key(|s| s.abs_diff(ideal))
                    .unwrap_or(ideal.min(most))
            };
            // The one who is on the screen already stays there.
            let stays =
                on.is_some_and(|(take, left)| take.subject == w.who && left as u32 + 900 > len);
            if !stays {
                let who = if line.listener == Some(w.who) {
                    Who::Listener
                } else {
                    Who::Other(w.who)
                };
                let mut p = part(0, len, who, Role::React);
                p.wish = Some(w);
                parts.push(p);
            }
            at = len;
        }
    }
    // Views of the speaker since the last look at someone else.
    let mut alone = 0;
    let long = if total > 9000 { 1.35 } else { 1. };
    while at + 700 < total || parts.is_empty() && at == 0 {
        let (tone, force) = mood(at + 250);
        let rest = total.saturating_sub(at);
        let goal = match role {
            Role::Open => dice.within(3000., 4100.),
            Role::React => dice.within(1600., 2500.),
            _ => pace(tone, force) * dice.within(0.84, 1.18),
        };
        let mut len = rest;
        let mut inside = false;
        if rest as f32 > goal + REST as f32 {
            let slack = match role {
                Role::React => 650.,
                Role::Open => 1500.,
                _ => goal * 0.5,
            };
            let ideal = at as f32 + goal;
            let seam = seams
                .iter()
                .copied()
                .filter(|&s| s >= at + 1500 && total - s >= 1300)
                .min_by_key(|s| s.abs_diff(ideal as u32))
                .filter(|&s| (s as f32 - ideal).abs() <= slack);
            inside = seam.is_none();
            len = seam.map_or(goal as u32, |s| s - at);
        }
        let mut next = part(at, len, who, role);
        if wish.is_some_and(|w| role == Role::Speak || role == Role::Open && w.shared()) {
            next.wish = wish.take();
        }
        parts.push(next);
        at += len;
        alone = if who == Who::Actor { alone + 1 } else { 0 };
        let enough = total.saturating_sub(at) > 3700;
        let want = if inside {
            1.
        } else if alone >= 2 && tone != Tone::Grief {
            0.8
        } else {
            long * if reacted { 0.55 } else { 1. }
                * match tone {
                    Tone::Threat | Tone::Wonder => 0.42,
                    Tone::Question => 0.5,
                    Tone::Grief => 0.25,
                    _ => 0.36,
                }
        };
        (who, role) = if role != Role::React
            && role != Role::Open
            && past.pair
            && enough
            && dice.roll() < want
        {
            reacted = true;
            let third = dice.roll() < 0.26;
            let other = (dice.roll() * past.others.len() as f32) as usize;
            match past.others.get(other).filter(|_| third) {
                Some(&id) => (Who::Other(id), Role::React),
                None => (Who::Listener, Role::React),
            }
        } else {
            (Who::Actor, Role::Speak)
        };
    }
    mention(line, &mut parts, &part, dice);
    // Closer without a cut, when someone goes on speaking and the words grow.
    for n in 0..parts.len() {
        let (tone, force) = (parts[n].tone, parts[n].force);
        let before = match n {
            0 => past
                .now
                .is_some_and(|(t, _)| t.subject == line.actor && !t.kind.open() && !line.cut),
            _ => parts[n - 1].who == Who::Actor && parts[n - 1].role == Role::Speak,
        };
        if before
            && parts[n].wish.is_none()
            && !(n > 0 && parts[n - 1].flow.is_some())
            && parts[n].who == Who::Actor
            && parts[n].role == Role::Speak
            && dice.roll()
                < 0.22
                    + if tone == Tone::Grief {
                        0.35
                    } else {
                        0.2 * force
                    }
        {
            parts[n].flow = Some(dice.within(1100., 1700.) as u32);
        }
    }
    if line.last && line.orders.is_empty() {
        if let Some(p) = parts
            .last()
            .copied()
            .filter(|p| p.len > 5600 && p.who == Who::Actor)
        {
            let cut = seams
                .iter()
                .copied()
                .filter(|&s| s >= p.start + 2300 && total - s <= 4400)
                .max()
                .unwrap_or(total - 3000);
            let n = parts.len() - 1;
            parts[n].len = cut - p.start;
            parts.push(part(cut, total - cut, Who::Actor, Role::End));
        } else if !past.first
            && let Some(p) = parts.last_mut()
        {
            // Sometimes the last word belongs to the face of the one who heard it.
            p.role = Role::End;
            p.flow = None;
        }
    } else if let Some(next) = line.next.filter(|&n| n != line.actor)
        && let Some(p) = parts.last_mut()
        && p.len > 2900
        && dice.roll() < if p.tone == Tone::Question { 0.6 } else { 0.32 }
    {
        // The next one is on the screen before the voice is.
        let early = dice.within(520., 860.) as u32;
        p.len -= early;
        let who = if line.listener == Some(next) {
            Who::Listener
        } else {
            Who::Other(next)
        };
        let mut lead = part(total - early, 5200, who, Role::Lead);
        lead.force *= 0.6;
        parts.push(lead);
    }
    parts
}

/// Whoever is named is looked at when the name is heard: once in a line, and only out of a view of the speaker.
fn mention(
    line: &Line,
    parts: &mut Vec<Part>,
    part: &dyn Fn(u32, u32, Who, Role) -> Part,
    dice: &mut Dice,
) {
    let Some(end) = parts.last().map(|p| p.start + p.len) else {
        return;
    };
    for &(at, id) in line.mentions {
        let start = at + 160;
        if id == line.actor || start < 1300 || start + 1500 > end || dice.roll() > 0.8 {
            continue;
        }
        let who = match line.listener == Some(id) {
            true => Who::Listener,
            false => Who::Other(id),
        };
        let mut len = dice.within(1700., 2400.) as u32;
        if start + len + 1500 > end {
            len = end - start;
        }
        let after = start + len;
        // What was planned around the name makes room for it.
        let later: Vec<_> = parts
            .iter()
            .filter(|p| p.start >= after + 1500)
            .copied()
            .collect();
        parts.retain(|p| p.start + 1300 <= start);
        if let Some(p) = parts.last_mut() {
            p.len = start - p.start;
        }
        parts.push(part(start, len, who, Role::Mention));
        let next = later.first().map_or(end, |p| p.start);
        if after < next {
            parts.push(part(after, next - after, Who::Actor, Role::Speak));
        }
        parts.extend(later);
        break;
    }
}

/// The takes that the script of a scene asks for, and others in the time between them.
fn ordered(line: &Line, whole: u32, past: &Past, dice: &mut Dice) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut fill = |parts: &mut Vec<Part>, from: u32, to: u32, before: bool, past: &Past| {
        let between = Line {
            begun: line.begun + from,
            ms: to - from,
            orders: &[],
            mentions: &[],
            wish: None,
            next: None,
            last: false,
            ..*line
        };
        parts.extend(
            free(&between, whole, before, past, dice)
                .into_iter()
                .map(|mut p| {
                    p.start += from;
                    p
                }),
        );
    };
    let later = Past {
        first: false,
        now: None,
        ..past.clone()
    };
    for (n, o) in line.orders.iter().enumerate() {
        let mut start = o.at;
        if n == 0 {
            if start > REST + 300 {
                fill(&mut parts, 0, start, false, past);
            } else {
                start = 0;
            }
        }
        let who = match o.who {
            None => Who::Actor,
            Some(id) if id == line.actor => Who::Actor,
            Some(id) if line.listener == Some(id) => Who::Listener,
            Some(id) => Who::Other(id),
        };
        let end = (line.orders.get(n + 1)).map_or(line.ms.max(o.at + 2500), |o| o.at);
        let len = end.saturating_sub(start).max(REST);
        let mut p = part(line, whole, start, len, who, Role::Ordered(*o));
        p.flow = o.flow;
        // Nothing is looked at for ever.
        let hold = pace(p.tone, p.force) * if who == Who::Actor { 1.35 } else { 0.8 };
        if len as f32 > hold + 3600. {
            p.len = (line.reading.seams(whole))
                .filter_map(|s| s.checked_sub(line.begun + start))
                .filter(|&s| (s as f32 - hold).abs() < hold * 0.4 && s + 2500 < len)
                .min_by_key(|s| s.abs_diff(hold as u32))
                .unwrap_or(hold as u32);
            let from = start + p.len;
            parts.push(p);
            fill(&mut parts, from, end, who == Who::Actor, &later);
        } else {
            parts.push(p);
        }
    }
    parts
}

use Angle::{Dutch, High, Level, Low};
use Kind::{Above, Along, Close, Eyes, Face, Full, Medium, Over, Profile, Two, Vista, Wide};

/// How well the views suit someone who speaks in this mood.
fn table(tone: Tone, force: f32) -> Vec<(Kind, Angle, f32)> {
    let f = force;
    match tone {
        Tone::Calm => vec![
            (Over, Level, 1.),
            (Medium, Level, 0.9),
            (Two, Level, 0.5),
            (Full, Level, 0.28),
            (Profile, Level, 0.26),
            (Close, Level, 0.38),
            (Wide, Level, 0.24),
            (Medium, Low, 0.22),
        ],
        Tone::Question => vec![
            (Over, Level, 1.),
            (Medium, Level, 0.8),
            (Close, Level, 0.62),
            (Profile, Level, 0.28),
            (Two, Level, 0.3),
            (Face, Level, 0.3 * f),
        ],
        Tone::Threat => vec![
            (Medium, Low, 1.),
            (Close, Level, 0.85),
            (Close, Low, 0.6),
            (Face, Level, 0.7 * f),
            (Profile, Level, 0.5),
            (Over, Level, 0.5),
            (Over, Low, 0.45),
            (Close, Dutch, if f > 0.6 { 0.55 } else { 0. }),
            (Full, Low, 0.35),
            (Medium, Dutch, if f > 0.7 { 0.4 } else { 0. }),
            (Eyes, Level, if f > 0.8 { 0.4 } else { 0. }),
        ],
        Tone::Grief => vec![
            (Close, Level, 1.1),
            (Face, Level, 0.7),
            (Medium, Level, 0.5),
            (Profile, Level, 0.45),
            (Over, Level, 0.36),
            (Medium, High, 0.42),
            (Wide, High, 0.32),
            (Close, High, 0.3),
            (Eyes, Level, if f > 0.75 { 0.35 } else { 0. }),
        ],
        Tone::Wonder => vec![
            (Close, Level, 1.),
            (Medium, Low, 0.5),
            (Medium, Level, 0.6),
            (Face, Level, 0.5),
            (Over, Level, 0.5),
            (Close, Low, 0.35),
            (Full, Low, 0.28),
            (Two, Level, 0.25),
        ],
        Tone::Tale => vec![
            (Two, Level, 0.7),
            (Over, Level, 0.85),
            (Medium, Level, 0.85),
            (Full, Level, 0.5),
            (Wide, Level, 0.5),
            (Close, Level, 0.42),
            (Profile, Level, 0.42),
            (Medium, Low, 0.3),
            (Wide, High, 0.24),
        ],
    }
}

/// How the camera moves in such a view.
fn movement(kind: Kind, angle: Angle, tone: Tone, last: Option<Move>, dice: &mut Dice) -> Move {
    use Move::{Arc, Crane, Follow, Pull, Push, Reveal, Rise, Slide};
    let mut list: Vec<(Move, f32)> = match kind {
        Vista => vec![(Crane, 1.), (Slide, 0.6), (Push, 0.5), (Arc, 0.3)],
        Wide => vec![(Slide, 0.9), (Crane, 0.7), (Arc, 0.7), (Push, 0.6)],
        Full => vec![(Arc, 0.8), (Push, 0.8), (Rise, 0.7), (Slide, 0.5)],
        Two => vec![(Slide, 0.9), (Arc, 0.9), (Push, 0.7)],
        Profile => vec![(Push, 0.8), (Slide, 0.8), (Arc, 0.4)],
        Over => vec![(Push, 1.), (Slide, 0.7), (Arc, 0.6), (Reveal, 0.3)],
        Medium => vec![(Push, 0.9), (Arc, 1.), (Slide, 0.7), (Rise, 0.35)],
        Close => vec![(Push, 1.), (Arc, 0.95), (Slide, 0.5)],
        Face | Eyes => vec![(Push, 1.), (Arc, 0.7)],
        Above => vec![(Arc, 1.), (Push, 0.8)],
        Along => vec![(Follow, 1.)],
    };
    for (act, w) in &mut list {
        *w *= match (tone, *act) {
            (Tone::Threat, Push | Rise) => 1.5,
            (Tone::Grief, Pull) | (Tone::Wonder | Tone::Question, Push) => 1.4,
            (Tone::Grief, Slide) => 0.5,
            (Tone::Tale, Arc | Slide) => 1.4,
            _ => 1.,
        };
        if angle == Low && *act == Rise {
            *w *= 1.7;
        }
        if last == Some(*act) {
            *w *= 0.4;
        }
        *w *= dice.within(0.5, 1.5);
    }
    if tone == Tone::Grief && !matches!(kind, Along | Above | Eyes) {
        list.push((Pull, 0.8 * dice.within(0.5, 1.5)));
    }
    list.into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(Push, |m| m.0)
}

/// The ways to film a part, the most fitting first.
pub(super) fn ideas(
    part: &Part,
    line: &Line,
    past: &Past,
    (who, pose): (ThingId, SpeakerPose),
    dice: &mut Dice,
) -> Vec<Idea> {
    let idea = |kind, angle, act, weight| Idea {
        kind,
        angle,
        act,
        weight,
        power: 1.,
    };
    let (tone, force) = (part.tone, part.force);
    let strong = matches!(tone, Tone::Threat | Tone::Grief) && force > 0.5;
    // How many near views of the same face came last.
    let near = past
        .recent
        .iter()
        .rev()
        .take_while(|r| r.0 == who && !r.1.open())
        .count();
    let mut list: Vec<Idea> = match part.role {
        Role::Ordered(o) => {
            let kind = o.kind.unwrap_or(Medium);
            let angle = o.angle.unwrap_or_default();
            let act = o
                .act
                .unwrap_or_else(|| movement(kind, angle, tone, None, dice));
            let mut first = idea(kind, angle, act, 9.);
            first.power = o.power;
            let mut plan_b = idea(kind, Level, Move::Push, 1.);
            plan_b.power = o.power;
            return vec![
                first,
                plan_b,
                idea(Medium, Level, Move::Push, 0.8),
                idea(Two, Level, Move::Push, 0.5),
            ];
        }
        _ if pose == SpeakerPose::Reclining => {
            let late = if line.progress > 0.5 { 1.3 } else { 0.7 };
            [
                (Above, Level, 1.),
                (Close, High, 0.9),
                (Medium, High, 0.75),
                (Close, Level, 0.7),
                (Over, High, 0.55),
                (Two, Level, 0.4),
                (Face, High, 0.3 * late),
                (Face, Level, 0.25 * late),
            ]
            .into_iter()
            .map(|(k, a, w)| idea(k, a, movement(k, a, tone, past.act, dice), w))
            .collect()
        }
        _ if pose == SpeakerPose::Moving => {
            vec![idea(Along, Level, Move::Follow, 1.)]
        }
        Role::Open if strong && dice.roll() < 0.4 => vec![
            idea(Close, Level, Move::Arc, 1.),
            idea(Face, Level, Move::Push, 0.8),
            idea(Over, Level, Move::Reveal, 0.7),
            idea(Medium, Low, Move::Rise, 0.5),
        ],
        Role::Open => vec![
            idea(Vista, Level, Move::Crane, 1.),
            idea(Vista, High, Move::Crane, 0.75),
            idea(Wide, Level, Move::Crane, 0.9),
            idea(Wide, Level, Move::Slide, 0.75),
            idea(Vista, Level, Move::Push, 0.6),
            idea(Wide, Low, Move::Slide, 0.45),
            idea(Over, Level, Move::Reveal, 0.7),
            idea(Two, Level, Move::Slide, 0.4),
        ],
        Role::End => {
            let mut v = vec![
                idea(Wide, Level, Move::Pull, 0.95),
                idea(Two, Level, Move::Pull, 0.9),
                idea(Vista, High, Move::Pull, 0.7),
                idea(Medium, Level, Move::Pull, 0.6),
                idea(Full, Level, Move::Pull, 0.45),
            ];
            if strong {
                v.push(idea(Close, Level, Move::Push, 1.));
                v.push(idea(Wide, High, Move::Pull, 1.));
            }
            v
        }
        Role::Choose => vec![
            idea(Medium, Level, Move::Push, 1.),
            idea(Close, Level, Move::Arc, 0.9),
            idea(Medium, Level, Move::Arc, 0.8),
            idea(Over, Level, Move::Push, 0.4),
        ],
        Role::React => {
            let mut v = vec![
                (Close, Level, 1.),
                (Medium, Level, 0.7),
                (Over, Level, 0.45),
                (Face, Level, 0.7 * force),
            ];
            match tone {
                Tone::Threat => v.extend([(Close, High, 0.5), (Medium, High, 0.45)]),
                Tone::Wonder => v.push((Face, Level, 0.4)),
                Tone::Tale | Tone::Calm => v.extend([(Two, Level, 0.3), (Profile, Level, 0.3)]),
                _ => {}
            }
            v.into_iter()
                .map(|(k, a, w)| idea(k, a, movement(k, a, tone, past.act, dice), w))
                .collect()
        }
        // The place and the bodies tell what happens. A face tells what it means.
        Role::Quiet => [
            (Full, Level, 0.9),
            (Wide, Level, 0.9),
            (Two, Level, 0.8),
            (Medium, Level, 0.7),
            (Close, Level, 0.5),
            (Vista, High, 0.4),
            (Profile, Level, 0.35),
        ]
        .into_iter()
        .map(|(k, a, w)| {
            let again = past.since_wide < 2 && k.open() && k != Full;
            let w = if again { w * 0.3 } else { w };
            idea(k, a, movement(k, a, tone, past.act, dice), w)
        })
        .collect(),
        // Near enough for the face, and the hands are in the picture too.
        Role::Deed => [
            (Medium, Level, 1.),
            (Profile, Level, 0.75),
            (Full, Level, 0.7),
            (Two, Level, 0.7),
            (Medium, Low, 0.6),
            (Full, Low, 0.4),
        ]
        .into_iter()
        .map(|(k, a, w)| idea(k, a, movement(k, a, tone, past.act, dice), w))
        .collect(),
        // Over the shoulder of the one who speaks about them, or a face that hears its name.
        Role::Mention => [(Over, 1.), (Medium, 0.9), (Full, 0.55), (Close, 0.6)]
            .into_iter()
            .map(|(k, w)| idea(k, Level, movement(k, Level, tone, past.act, dice), w))
            .collect(),
        Role::Lead => vec![
            idea(Over, Level, movement(Over, Level, tone, past.act, dice), 1.),
            idea(
                Medium,
                Level,
                movement(Medium, Level, tone, past.act, dice),
                0.9,
            ),
            idea(
                Close,
                Level,
                movement(Close, Level, tone, past.act, dice),
                0.5,
            ),
        ],
        Role::Speak => {
            let mut v: Vec<Idea> = table(tone, force)
                .into_iter()
                .map(|(k, a, w)| idea(k, a, movement(k, a, tone, past.act, dice), w))
                .collect();
            if !past.vertigo && tone == Tone::Wonder && force > 0.6 && part.len > 3000 {
                v.push(idea(Close, Level, Move::Vertigo, 0.8));
            }
            v
        }
    };
    let early = line.progress < 0.25;
    let late = line.progress > 0.68;
    let wish = part.wish.filter(|_| pose == SpeakerPose::Standing);
    if let Some(Wish {
        kind: Some(k),
        angle,
        ..
    }) = wish
        && !list
            .iter()
            .any(|i| i.kind == k && angle.is_none_or(|a| i.angle == a))
    {
        let a = angle.unwrap_or_default();
        list.push(idea(k, a, movement(k, a, tone, past.act, dice), 0.9));
    }
    for i in &mut list {
        let k = i.kind;
        let w = &mut i.weight;
        let wished = wish.is_some_and(|w| w.kind == Some(k));
        if let Some(wish) = &wish {
            if wished && wish.angle.is_none_or(|a| a == i.angle) {
                *w = w.max(0.9);
            }
            *w *= wish.favour(k, i.angle);
        }
        if part.role == Role::Speak && !wished {
            if early {
                *w *= match k {
                    Wide | Vista | Full | Two => 1.5,
                    Close => 0.6,
                    Face | Eyes => 0.15,
                    _ => 1.,
                };
            }
            if late {
                *w *= match k {
                    Close => 1.35,
                    Face | Eyes => 1.5,
                    Wide | Full => 0.7,
                    _ => 1.,
                };
            }
            if k.open() && k != Full {
                *w *= match past.since_wide {
                    0 | 1 => 0.2,
                    2 => 0.6,
                    n => 1. + 0.25 * n.min(8) as f32,
                };
            }
            // After one close view after the other the eye wants to breathe.
            if near >= 2 {
                *w *= match k {
                    _ if k.open() => 1.3 + 0.35 * near.min(4) as f32,
                    Over => 1.3,
                    Profile => 1.5,
                    _ => 1.,
                };
            }
            // An answering view of the same size keeps two faces equal.
            if past.reverses < 2
                && past.last.is_some_and(|l| {
                    l.who != who && l.kind == k && matches!(k, Over | Close | Medium | Face)
                })
            {
                *w *= 1.45;
            }
        }
        if past.last.is_some_and(|l| l.who == who && l.kind == k) && part.flow.is_none() {
            *w *= 0.15;
        }
        // Without a cut the lens comes closer or goes away. It does not wander to the same size.
        if part.flow.is_some()
            && part.role != Role::Choose
            && let Some(l) = past.last
        {
            *w *= if k.half() < l.half * 0.82 {
                1.6
            } else if k.half() > l.half * 1.3 {
                0.8
            } else {
                0.1
            };
            if i.act == Move::Reveal || i.act == Move::Crane {
                i.act = Move::Push;
            }
        }
        for &(id, seen) in &past.recent {
            if seen == k && (id == who || k.shared()) {
                *w *= 0.62;
            }
        }
        if k == Eyes && past.eyes {
            *w = 0.;
        }
        if !past.pair && matches!(k, Two | Profile | Over) {
            *w = 0.;
        }
        if pose == SpeakerPose::Seated && (k == Full || i.angle == Low) {
            *w = 0.;
        }
        *w *= dice.within(0.6, 1.4);
    }
    list.retain(|i| i.weight > 0.02);
    list.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    // The same view with another move does not find a better place.
    let mut seen: Vec<(Kind, Angle)> = Vec::new();
    list.retain(|i| {
        let new = !seen.contains(&(i.kind, i.angle));
        seen.push((i.kind, i.angle));
        new
    });
    list.truncate(5);
    list
}
