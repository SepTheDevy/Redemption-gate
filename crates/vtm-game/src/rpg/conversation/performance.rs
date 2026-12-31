//! How people behave while a line is heard. The words decide it: whoever is called gets a look, whoever is named a
//! glance, a question waits with a tilted head, and the others listen like people who are there.
//!
//! The plan is made once for each line, from the text alone. It knows nothing of bones and rooms.
use super::reading::{Reading, Sentence, Tone};
use crate::anim::gaze::HeadMove;
use crate::camera::director::Dice;

pub mod gestures;
#[cfg(test)]
mod tests;

pub use gestures::{Clip, Repertoire};

/// What somebody looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Person(u32),
    Up,
    Down,
    /// The place around.
    Around,
    /// Past the others, as people do who think.
    Away,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Looks there until the next look. The pace is 1 for an ordinary turn of the head.
    Look(Look, f32),
    /// Turns to a person with the whole body.
    Turn(u32),
    Head(HeadMove, f32),
    Gesture(Clip),
    /// Ends the own gesture.
    Rest,
    /// Walks up to a person.
    Approach(u32),
}

/// One thing that `who` does `at` milliseconds after the line began.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deed {
    pub at: u32,
    pub who: u32,
    pub act: Act,
}

/// A line and the people who are there.
pub struct Scene<'a> {
    pub text: &'a str,
    pub reading: &'a Reading,
    pub ms: u32,
    pub speaker: u32,
    /// The one it is said to, unless the words name somebody else.
    pub listener: Option<u32>,
    /// Everyone else who listens.
    pub others: &'a [u32],
    /// Lower-case names of people in sight. A name may have two words.
    pub names: &'a [(String, u32)],
    /// Who belongs to the speaker.
    pub friends: &'a [u32],
    /// Who speaks after this line.
    pub next: Option<u32>,
    pub gestures: &'a Repertoire,
    /// The last gestures of the speaker, which will not come again yet.
    pub recent: &'a [&'static str],
    pub seed: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// In the order of their time.
    pub deeds: Vec<Deed>,
    /// When a word means somebody who is there, and who that is. The camera may show them.
    pub named: Vec<(u32, u32)>,
}

/// Words that send the eyes somewhere.
const PLACES: &[(&str, Look)] = &[
    ("heaven", Look::Up),
    ("heavens", Look::Up),
    ("sky", Look::Up),
    ("skies", Look::Up),
    ("sun", Look::Up),
    ("stars", Look::Up),
    ("moon", Look::Up),
    ("above", Look::Up),
    ("dawn", Look::Up),
    ("god", Look::Up),
    ("tower", Look::Up),
    ("below", Look::Down),
    ("beneath", Look::Down),
    ("hell", Look::Down),
    ("grave", Look::Down),
    ("tomb", Look::Down),
    ("ashes", Look::Down),
    ("ground", Look::Down),
    ("earth", Look::Down),
    ("ashamed", Look::Down),
    ("forgive", Look::Down),
    ("walls", Look::Around),
    ("place", Look::Around),
    ("city", Look::Around),
    ("streets", Look::Around),
    ("everywhere", Look::Around),
    ("somewhere", Look::Around),
    ("room", Look::Around),
    ("house", Look::Around),
];
const YES: &[&str] = &[
    "yes",
    "aye",
    "indeed",
    "very well",
    "of course",
    "agreed",
    "so be it",
    "as you wish",
    "certainly",
    "yeah",
    "right",
    "true",
    "exactly",
    "precisely",
    "sure",
    "okay",
    "ok",
    "verily",
];
const NO: &[&str] = &["no", "nay", "never", "nope", "not", "hardly"];
const DENIED: &[&str] = &[
    "nothing",
    "cannot",
    "never",
    "nobody",
    "none",
    "can't",
    "won't",
    "impossible",
    "nor",
];
const FEALTY: &[&str] = &[
    "i swear",
    "i pledge",
    "my sword is yours",
    "at your service",
    "at thy service",
    "as you command",
    "as thou commandest",
    "your servant",
    "thy servant",
    "i kneel",
];
/// Words before a name that belong to the call.
const CALLS: &[&str] = &[
    "hey", "ah", "oh", "o", "dear", "my", "brother", "sister", "father", "sir", "lady", "lord",
    "good", "friend", "count", "prince", "master", "young", "old", "well", "come", "yo",
];
/// How long before the word the eyes are there.
const LEAD: u32 = 260;

impl<'a> Scene<'a> {
    fn at(&self, part: f32) -> u32 {
        (part * self.ms as f32) as u32
    }
    /// The words of the line from `n` on are this phrase.
    fn says(&self, n: usize, phrase: &str) -> bool {
        let words = self.reading.words();
        for (i, want) in (n..).zip(phrase.split(' ')) {
            let Some((range, _)) = words.get(i) else {
                return false;
            };
            let word = &self.text[range.clone()];
            let same = word.eq_ignore_ascii_case(want)
                || word
                    .strip_suffix("'s")
                    .is_some_and(|w| w.eq_ignore_ascii_case(want));
            if !same {
                return false;
            }
        }
        true
    }
    /// Which of the phrases begins at word `n`.
    fn says_one(&self, n: usize, phrases: &[&str]) -> bool {
        phrases.iter().any(|p| self.says(n, p))
    }
    /// The person whose name begins at word `n`, and its number of words.
    fn person(&self, n: usize) -> Option<(u32, usize)> {
        self.names
            .iter()
            .filter(|(name, _)| self.says(n, name))
            .map(|(name, who)| (*who, name.split(' ').count()))
            .max_by_key(|p| p.1)
    }
    /// The name at word `n` calls its owner. Whoever is only talked about has other words around the name.
    fn called(&self, n: usize, long: usize) -> bool {
        const MARKS: &str = ",.!?;:-\"";
        let words = self.reading.words();
        let mark = |c: Option<char>| c.is_none_or(|c| MARKS.contains(c));
        let after = self.text[words[n + long - 1].0.end..].trim_start();
        if !mark(after.chars().next()) {
            return false;
        }
        // "Pink, Lily and Samuel" is a list.
        if after.starts_with(',')
            && words
                .get(n + long)
                .is_some_and(|(r, _)| self.text[r.clone()].eq_ignore_ascii_case("and"))
            || after.starts_with(',') && self.person(n + long).is_some()
        {
            return false;
        }
        let mut first = n;
        while first > 0
            && !mark(
                self.text[..words[first].0.start]
                    .trim_end()
                    .chars()
                    .next_back(),
            )
            && CALLS
                .iter()
                .any(|c| self.text[words[first - 1].0.clone()].eq_ignore_ascii_case(c))
        {
            first -= 1;
        }
        mark(
            self.text[..words[first].0.start]
                .trim_end()
                .chars()
                .next_back(),
        )
    }
}

/// To whom a part of the line is said.
#[derive(Clone, Copy, Debug)]
struct Address {
    from: u32,
    to: Option<u32>,
    /// When their name is heard.
    called: u32,
}

/// A look away from the one who is spoken to.
#[derive(Clone, Copy, Debug)]
struct Glance {
    from: u32,
    to: u32,
    look: Look,
}

/// The looks of one person, which never fight for the same moment.
#[derive(Default)]
struct Glances(Vec<Glance>);

impl Glances {
    fn add(&mut self, from: u32, long: u32, look: Look, gap: u32, end: u32) -> bool {
        let to = from + long;
        let free = to <= end
            && self
                .0
                .iter()
                .all(|g| from >= g.to + gap || to + gap <= g.from);
        if free {
            self.0.push(Glance { from, to, look });
        }
        free
    }
}

/// Plans a line.
pub fn plan(scene: &Scene) -> Plan {
    let mut plan = Plan::default();
    if scene.ms < 400 {
        return plan;
    }
    let mut dice = Dice(scene.seed ^ scene.speaker.wrapping_mul(0x0100_0193));
    let (address, named) = addressed(scene);
    plan.named = named;
    speak(scene, &address, &mut plan, &mut dice);
    gesture(scene, &mut plan, &mut dice);
    listen(scene, &address, &mut plan, &mut dice);
    plan.deeds.sort_by_key(|d| d.at);
    plan
}

/// Reads who is spoken to, and who else is named.
fn addressed(scene: &Scene) -> (Vec<Address>, Vec<(u32, u32)>) {
    let words = scene.reading.words();
    let sentences = &scene.reading.sentences;
    let mut address = vec![Address {
        from: 0,
        to: scene.listener,
        called: 0,
    }];
    let mut named: Vec<(u32, u32)> = Vec::new();
    let mut n = 0;
    while n < words.len() {
        let (range, part) = &words[n];
        let lord = ["milord", "milady", "my lord", "my lady", "my prince"];
        // These titles always mean the one they came to see.
        let titled = scene.listener.filter(|_| scene.says_one(n, &lord));
        let found = scene
            .person(n)
            .map(|(who, long)| (who, long, scene.called(n, long)));
        let Some((who, long, call)) = found.or(titled.map(|l| (l, 1, true))) else {
            n += 1;
            continue;
        };
        n += long;
        if who == scene.speaker {
            continue;
        }
        let at = scene.at(*part);
        let current = address.last().and_then(|a| a.to);
        if !call {
            named.push((at, who));
            continue;
        }
        if current == Some(who) {
            continue;
        }
        // The whole sentence belongs to the one who is called, and a short "Hey!" before it.
        let mut s = sentences
            .iter()
            .rposition(|s| s.text.start <= range.start)
            .unwrap_or(0);
        while s > 0
            && scene.text[sentences[s - 1].text.clone()]
                .split_whitespace()
                .count()
                <= 1
        {
            s -= 1;
        }
        let from = scene.at(sentences[s].from).saturating_sub(LEAD);
        let last = address.last().map_or(0, |a| a.from);
        // Two calls in one breath: the second begins at its own name.
        let from = if from > last || address.len() == 1 {
            from
        } else {
            at.saturating_sub(LEAD)
        };
        if from == 0 {
            address.clear();
        }
        address.push(Address {
            from,
            to: Some(who),
            called: at,
        });
        if Some(who) != scene.listener {
            named.push((at, who));
        }
    }
    (address, named)
}

fn spoken_to(address: &[Address], at: u32) -> Option<u32> {
    address
        .iter()
        .rev()
        .find(|a| a.from <= at)
        .or(address.first())
        .and_then(|a| a.to)
}

/// The speed of a look in a mood.
fn pace(s: Option<&Sentence>) -> f32 {
    match s {
        Some(s) if s.tone == Tone::Grief => 0.72,
        Some(s) if s.tone == Tone::Threat => 1.0 + 0.4 * s.force,
        Some(s) => 0.9 + 0.25 * s.force,
        None => 0.9,
    }
}

/// The looks and head movements of the speaker.
fn speak(scene: &Scene, address: &[Address], plan: &mut Plan, dice: &mut Dice) {
    let me = scene.speaker;
    let words = scene.reading.words();
    let sentences = &scene.reading.sentences;
    let end = scene.ms.saturating_sub(350);
    let mut glances = Glances::default();
    // Those who are named.
    for &(at, who) in &plan.named {
        let from = at.saturating_sub(120);
        if spoken_to(address, at) == Some(who) || dice.roll() > 0.78 {
            continue;
        }
        let long = dice.within(750., 1700.) as u32;
        glances.add(from, long, Look::Person(who), 900, end);
    }
    for (n, (_, part)) in words.iter().enumerate() {
        let at = scene.at(*part);
        let to = spoken_to(address, at);
        // "Get this man a drink": it is said to one, and about the other.
        if to != scene.listener
            && let Some(guest) = scene.listener
            && scene.says_one(n, &["this", "him", "her", "these", "them", "our friend"])
        {
            let long = dice.within(800., 1300.) as u32;
            let from = at.saturating_sub(100);
            glances.add(from, long, Look::Person(guest), 700, end);
            continue;
        }
        let all = [
            "all of you",
            "you all",
            "both of you",
            "you two",
            "my friends",
        ];
        if scene.says_one(n, &all) {
            let mut from = at.saturating_sub(100);
            for &o in scene.others.iter().take(2) {
                let long = dice.within(550., 900.) as u32;
                glances.add(from, long, Look::Person(o), 0, end);
                from += long;
            }
            continue;
        }
        if scene.says_one(n, &["we", "us", "our"])
            && let Some(&friend) = scene.friends.first()
            && dice.roll() < 0.3
        {
            let long = dice.within(600., 1100.) as u32;
            glances.add(at, long, Look::Person(friend), 1800, end);
            continue;
        }
        if let Some(&(_, look)) = PLACES.iter().find(|(w, _)| scene.says(n, w))
            && dice.roll() < 0.62
        {
            let long = dice.within(700., 1250.) as u32;
            glances.add(at.saturating_sub(150), long, look, 1300, end);
        }
    }
    // Eyes leave the other one while a thought begins, and come back with the point of it.
    for s in sentences {
        let (from, to) = (scene.at(s.from), scene.at(s.to));
        let long = to - from.min(to);
        let (look, chance) = match s.tone {
            Tone::Grief => (Look::Down, 0.6),
            Tone::Wonder => (Look::Up, 0.25),
            Tone::Tale => (Look::Away, 0.6),
            Tone::Calm => (Look::Away, 0.38),
            Tone::Question | Tone::Threat => (Look::Away, 0.),
        };
        if long < 2300 || dice.roll() > chance {
            continue;
        }
        let part = dice.within(0.2, 0.36);
        let stay = (long as f32 * part).clamp(650., 1500.) as u32;
        glances.add(from + 60, stay, look, 1500, end);
    }
    // Base looks and glances become one row of turns.
    let sentence = |at: u32| scene.reading.sentence(at as f32 / scene.ms as f32);
    let mut looks: Vec<(u32, Option<Look>)> = Vec::new();
    for a in address {
        if !glances.0.iter().any(|g| (g.from..g.to).contains(&a.from)) {
            looks.push((a.from, a.to.map(Look::Person)));
        }
        if a.from > 0
            && let Some(to) = a.to
        {
            plan.deeds.push(Deed {
                at: a.from,
                who: me,
                act: Act::Turn(to),
            });
        }
    }
    if let Some(to) = address.first().filter(|a| a.from == 0).and_then(|a| a.to)
        && Some(to) != scene.listener
    {
        plan.deeds.push(Deed {
            at: 0,
            who: me,
            act: Act::Turn(to),
        });
    }
    for g in &glances.0 {
        looks.push((g.from, Some(g.look)));
        looks.push((g.to, spoken_to(address, g.to).map(Look::Person)));
    }
    looks.sort_by_key(|l| l.0);
    for (at, look) in looks {
        plan.deeds.push(Deed {
            at,
            who: me,
            act: Act::Look(look.unwrap_or(Look::Away), pace(sentence(at))),
        });
    }
    heads(scene, plan, dice);
    approach(scene, address, plan);
}

/// Nods, shakes and the small beats of someone who stresses words.
fn heads(scene: &Scene, plan: &mut Plan, dice: &mut Dice) {
    let me = scene.speaker;
    let words = scene.reading.words();
    let mut free = 0;
    let mut add = |at: u32, step: HeadMove, strength: f32| {
        if at >= free && at + 300 < scene.ms {
            free = at + (step.seconds() * 1000.) as u32;
            plan.deeds.push(Deed {
                at,
                who: me,
                act: Act::Head(step, strength),
            });
        }
    };
    let mut beat = dice.within(500., 1100.) as u32;
    for (n, (range, part)) in words.iter().enumerate() {
        let at = scene.at(*part);
        let s = scene
            .reading
            .sentences
            .iter()
            .find(|s| s.text.contains(&range.start));
        let Some(s) = s else { continue };
        let opens = scene.text[s.text.start..range.start]
            .chars()
            .all(|c| !c.is_alphanumeric());
        let last = words
            .get(n + 1)
            .is_none_or(|(next, _)| !s.text.contains(&next.start));
        if opens && scene.says_one(n, YES) {
            add(at, HeadMove::Nod, 0.9);
        } else if opens && scene.says_one(n, NO) {
            add(at.saturating_sub(80), HeadMove::Shake, 0.9);
        } else if opens && s.tone == Tone::Grief && dice.roll() < 0.5 {
            add(at, HeadMove::Drop, 0.6 + 0.4 * s.force);
        } else if opens && s.tone == Tone::Threat && s.force > 0.45 && dice.roll() < 0.45 {
            // The chin goes down and the eyes stay up.
            add(at, HeadMove::Drop, 0.45);
        } else if scene.says_one(n, DENIED) && dice.roll() < 0.6 {
            add(at, HeadMove::Shake, 0.45);
        } else if last && s.tone == Tone::Question {
            add(at, HeadMove::Tilt, 0.75);
        } else if at >= beat && range.len() > 3 {
            add(at, HeadMove::Beat, 0.5 + 0.8 * s.force);
            beat = at + dice.within(950., 2100. - 700. * s.force) as u32;
        }
    }
}

/// Someone who calls a person or loses their temper goes closer.
fn approach(scene: &Scene, address: &[Address], plan: &mut Plan) {
    let me = scene.speaker;
    let call = address
        .iter()
        .find(|a| a.to.is_some() && a.to != scene.listener);
    let step = match call {
        Some(a) => a.to.map(|to| (a.from, to)),
        None => scene.reading.sentences.iter().find_map(|s| {
            let hot = s.tone == Tone::Threat && s.force > 0.6
                || matches!(s.tone, Tone::Grief | Tone::Wonder) && s.force > 0.72;
            hot.then_some(scene.listener)
                .flatten()
                .map(|to| (scene.at(s.from), to))
        }),
    };
    if let Some((at, to)) = step
        && at + 1200 < scene.ms
    {
        plan.deeds.push(Deed {
            at,
            who: me,
            act: Act::Approach(to),
        });
    }
}

/// The hands of the speaker.
fn gesture(scene: &Scene, plan: &mut Plan, dice: &mut Dice) {
    let me = scene.speaker;
    let words = scene.reading.words();
    let r = scene.gestures;
    let last_word = scene.ms.saturating_sub(200);
    let mut push = |from: u32, clip: Clip, long: u32| -> u32 {
        let end = (from + long.min(clip.ms())).min(last_word);
        plan.deeds.push(Deed {
            at: from,
            who: me,
            act: Act::Gesture(clip),
        });
        plan.deeds.push(Deed {
            at: end,
            who: me,
            act: Act::Rest,
        });
        end
    };
    // Sentences that are too short for a gesture share one.
    let mut groups: Vec<(u32, u32, Tone, f32, usize)> = Vec::new();
    for s in &scene.reading.sentences {
        let (from, to) = (scene.at(s.from), scene.at(s.to));
        match groups.last_mut() {
            Some(g) if g.1 - g.0 < 2600 && (g.2 == s.tone || g.1 - g.0 < 1300) => {
                g.1 = to;
                if s.force > g.3 {
                    (g.2, g.3) = (s.tone, s.force);
                }
            }
            _ => groups.push((from, to, s.tone, s.force, s.text.start)),
        }
    }
    let mut used: Vec<&'static str> = scene.recent.to_vec();
    let mut free = 0;
    let whole = groups.len();
    for (i, &(from, to, tone, force, byte)) in groups.iter().enumerate() {
        let start = from.saturating_sub(if i == 0 { 0 } else { 180 }).max(free);
        if start + 1500 > to {
            continue;
        }
        let n = words.partition_point(|(w, _)| w.start < byte);
        let until = groups.get(i + 1).map_or(scene.text.len(), |g| g.4);
        let inside = |phrases: &[&str]| {
            (n..words.len())
                .take_while(|&k| words[k].0.start < until)
                .any(|k| scene.says_one(k, phrases))
        };
        if let Some(bow) = r.fealty.filter(|_| inside(FEALTY)) {
            free = push(start, bow, u32::MAX);
            continue;
        }
        if let Some(no) = r.refuse.filter(|_| scene.says_one(n, NO)) {
            free = push(start, no, u32::MAX);
            continue;
        }
        // The first words come with quiet hands more often.
        let chance = if i == 0 && whole > 1 { 0.6 } else { 0.8 };
        if dice.roll() > chance {
            continue;
        }
        let choice: Vec<_> = r
            .talk
            .iter()
            .filter(|g| g.tones.contains(&tone) && g.force <= force)
            .filter(|g| !used.iter().rev().take(3).any(|u| *u == g.clip.name))
            .collect();
        // The first moods of a gesture suit it best, and strong words take the strong ones.
        let best = choice.iter().fold(0f32, |a, g| a.max(g.force));
        let choice: Vec<_> = choice
            .into_iter()
            .filter(|g| best < 0.3 || g.force >= best - 0.35)
            .collect();
        if choice.is_empty() {
            continue;
        }
        let pick = ((dice.roll() * choice.len() as f32) as usize).min(choice.len() - 1);
        let clip = choice[pick].clip;
        used.push(clip.name);
        free = push(start, clip, to - start + 350);
    }
}

/// Everybody who does not speak.
fn listen(scene: &Scene, address: &[Address], plan: &mut Plan, dice: &mut Dice) {
    let me = scene.speaker;
    let sentences = &scene.reading.sentences;
    let mut people: Vec<u32> = scene.listener.into_iter().collect();
    people.extend(scene.others.iter().filter(|&&o| Some(o) != scene.listener));
    people.extend(address.iter().filter_map(|a| a.to));
    let mut done: Vec<u32> = vec![me];
    let handover = scene.ms.saturating_sub(320);
    for who in people {
        if done.contains(&who) {
            continue;
        }
        done.push(who);
        let main = Some(who) == scene.listener;
        // Nobody reacts at the same time as somebody else.
        let late = dice.within(0., 1.);
        let first = if main { 90. } else { 220. };
        let mut looks = vec![(
            (first + late * if main { 160. } else { 620. }) as u32,
            Look::Person(me),
            0.9 + 0.2 * late,
        )];
        let mut glances = Glances::default();
        for a in address {
            if a.to == Some(who) && !main {
                let at = a.called + (260. + late * 220.) as u32;
                looks.push((at, Look::Person(me), 1.25));
                plan.deeds.push(Deed {
                    at,
                    who,
                    act: Act::Turn(me),
                });
                plan.deeds.push(Deed {
                    at: at + dice.within(900., 2200.) as u32,
                    who,
                    act: Act::Head(HeadMove::Nod, 0.7),
                });
            }
        }
        for &(at, named) in &plan.named {
            if named != who && dice.roll() < if main { 0.62 } else { 0.5 } {
                let from = at + (330. + 320. * dice.roll()) as u32;
                let long = dice.within(800., 1600.) as u32;
                glances.add(from, long, Look::Person(named), 700, handover);
            }
        }
        let mut nod = 0;
        for s in sentences {
            let (from, to) = (scene.at(s.from), scene.at(s.to));
            let long = to - from.min(to);
            let mut head = |at: u32, step: HeadMove, strength: f32| {
                if at >= nod && at < handover {
                    nod = at + 2600;
                    plan.deeds.push(Deed {
                        at,
                        who,
                        act: Act::Head(step, strength),
                    });
                }
            };
            let chance = dice.roll() * if main { 1. } else { 2.6 };
            let at = to.saturating_sub(dice.within(120., 500.) as u32);
            match s.tone {
                Tone::Tale | Tone::Calm if chance < 0.36 => {
                    head(at, HeadMove::Nod, 0.4 + 0.3 * dice.roll())
                }
                Tone::Question if main && chance < 0.4 => head(at, HeadMove::Tilt, 0.55),
                Tone::Grief if chance < 0.45 => {
                    head(from + 500, HeadMove::Drop, 0.45 + 0.3 * s.force)
                }
                Tone::Threat if main && s.force > 0.5 && chance < 0.3 => {
                    head(from + 700, HeadMove::Shake, 0.35)
                }
                _ => {}
            }
            // The company watches how the other one takes it.
            if !main
                && let Some(l) = scene.listener
                && long > 1500
                && dice.roll() < 0.36
            {
                let from = from + (long as f32 * dice.within(0.15, 0.6)) as u32;
                let stay = dice.within(900., 1900.) as u32;
                glances.add(from, stay, Look::Person(l), 1100, handover);
            } else if long > 3800 && dice.roll() < 0.22 {
                let look = if dice.roll() < 0.6 {
                    Look::Down
                } else {
                    Look::Away
                };
                let from = from + (long as f32 * dice.within(0.3, 0.6)) as u32;
                glances.add(from, dice.within(700., 1200.) as u32, look, 1600, handover);
            }
        }
        for g in &glances.0 {
            looks.push((g.from, g.look, 0.9));
            looks.push((g.to, Look::Person(me), 0.9));
        }
        // Heads turn to the next speaker a moment before the first word.
        if let Some(next) = scene.next.filter(|&n| n != who && n != me)
            && dice.roll() < 0.75
        {
            let at = handover + (late * 240.) as u32;
            looks.push((at, Look::Person(next), 1.0));
        }
        looks.sort_by_key(|l| l.0);
        plan.deeds
            .extend(looks.into_iter().map(|(at, look, pace)| Deed {
                at,
                who,
                act: Act::Look(look, pace),
            }));
    }
    if let Some(next) = scene.next.filter(|&n| n != me) {
        plan.deeds.push(Deed {
            at: scene.ms.saturating_sub(120),
            who: me,
            act: Act::Look(Look::Person(next), 0.9),
        });
    }
    // A hard blow takes the breath of the one it is meant for.
    if let Some(l) = scene.listener
        && let Some(s) = sentences
            .iter()
            .find(|s| s.tone == Tone::Wonder && s.force > 0.7)
        && scene.at(s.to) + 2500 < scene.ms
    {
        plan.deeds.push(Deed {
            at: scene.at(s.to) + 150,
            who: l,
            act: Act::Head(HeadMove::Drop, 0.4),
        });
    }
}
