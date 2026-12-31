//! What a spoken line tells about the moment: the mood, how strong it is, where its sentences begin, and where in the
//! line each word is heard. The camera, the gestures and the looks of a scene follow it.
use std::ops::Range;

/// The mood of a sentence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tone {
    #[default]
    Calm,
    Question,
    /// Orders, insults and danger.
    Threat,
    /// Love, loss, guilt and prayers.
    Grief,
    /// A secret comes out, or something cannot be true.
    Wonder,
    /// Someone explains or tells what happened.
    Tale,
}

/// One sentence of a line. `from` and `to` are parts of the time in which the line is heard.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentence {
    pub from: f32,
    pub to: f32,
    pub tone: Tone,
    /// 0 is said in passing, 1 is shouted or a turning point.
    pub force: f32,
    /// Its bytes in the text.
    pub text: Range<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub tone: Tone,
    pub force: f32,
    pub sentences: Vec<Sentence>,
    /// Where each word begins and ends, in bytes, and when it is heard.
    words: Vec<(Range<usize>, f32)>,
}

/// Beginnings of words, or whole words with a full stop at the end. The number is their weight.
const THREAT: &[(&str, f32)] = &[
    ("kill", 1.),
    ("die.", 0.8),
    ("destroy", 1.),
    ("obey", 1.),
    ("silence", 1.),
    ("traitor", 1.),
    ("betray", 0.8),
    ("burn", 0.7),
    ("fool", 0.9),
    ("dare", 1.),
    ("beg.", 0.7),
    ("enem", 0.6),
    ("blade", 0.5),
    ("sword", 0.4),
    ("fight", 0.6),
    ("attack", 0.6),
    ("war.", 0.4),
    ("hell", 0.5),
    ("damn", 0.9),
    ("bastard", 1.2),
    ("fiend", 1.),
    ("monster", 0.7),
    ("demon", 0.7),
    ("wretch", 1.),
    ("punish", 0.9),
    ("suffer", 0.6),
    ("vengeance", 1.),
    ("revenge", 1.),
    ("slay", 0.9),
    ("slaughter", 1.),
    ("crush", 0.8),
    ("doom", 0.8),
    ("curse", 0.5),
    ("fear.", 0.5),
    ("never", 0.3),
    ("enough", 0.6),
    ("stop", 0.6),
    ("begone", 1.2),
    ("leave.", 0.3),
    ("threat", 0.8),
    ("wrath", 0.9),
    ("insolen", 1.2),
    ("dog.", 0.8),
    ("dogs", 0.8),
    ("filth", 1.),
    ("swine", 1.),
    ("coward", 1.),
    ("ass.", 0.8),
    ("hands", 0.2),
    ("weapon", 0.4),
    ("surrender", 1.),
    ("warn", 0.9),
    ("intrud", 0.9),
    ("trespass", 1.),
    ("devil", 0.7),
    ("hate", 0.9),
    ("evil", 0.5),
    ("shut", 0.7),
    ("back.", 0.15),
    ("defy", 1.),
    ("perish", 0.9),
    ("vermin", 1.),
    ("skin you", 0.8),
    ("split thee", 1.),
    ("where is she", 0.6),
    ("let go", 0.6),
];
const GRIEF: &[(&str, f32)] = &[
    ("love.", 0.9),
    ("loved", 1.),
    ("sorrow", 1.2),
    ("heart", 0.7),
    ("lost", 0.7),
    ("lose", 0.4),
    ("forgiv", 1.1),
    ("anezka", 0.7),
    ("hope", 0.6),
    ("despair", 1.2),
    ("farewell", 1.),
    ("goodbye", 0.8),
    ("weep", 1.2),
    ("tears", 1.2),
    ("mourn", 1.2),
    ("grie", 1.2),
    ("pray.", 0.4),
    ("prayer", 0.7),
    ("mercy", 0.8),
    ("soul", 0.6),
    ("alone", 0.7),
    ("dead.", 0.5),
    ("death", 0.4),
    ("died", 0.7),
    ("dying", 0.8),
    ("poor", 0.4),
    ("sorry", 0.8),
    ("regret", 0.9),
    ("shame", 0.8),
    ("guilt", 0.9),
    ("damnation", 0.9),
    ("beloved", 1.1),
    ("dream", 0.4),
    ("remember", 0.4),
    ("miss.", 0.4),
    ("save", 0.3),
    ("god.", 0.3),
    ("lord.", 0.15),
    ("forsaken", 1.1),
    ("weary", 0.8),
    ("please", 0.5),
    ("pity", 0.8),
    ("sin.", 0.6),
    ("sins", 0.6),
    ("cruel", 0.5),
    ("pain", 0.6),
    ("memory", 0.4),
    ("bless", 0.4),
];
const WONDER: &[(&str, f32)] = &[
    ("truth", 0.7),
    ("secret", 0.7),
    ("embrace", 0.7),
    ("alive", 0.6),
    ("impossible", 1.2),
    ("behold", 1.2),
    ("cannot be", 1.2),
    ("miracle", 1.1),
    ("antediluvian", 1.),
    ("vampire", 0.5),
    ("cainite", 0.35),
    ("power", 0.35),
    ("believe", 0.4),
    ("strange", 0.5),
    ("magic", 0.5),
    ("sorcer", 0.5),
    ("ancient", 0.4),
    ("immortal", 0.8),
    ("vukodlak", 0.5),
    ("awaken", 0.7),
    ("rise", 0.4),
    ("reveal", 0.9),
    ("discover", 0.5),
    ("prophec", 1.),
    ("destiny", 1.),
    ("eternal", 0.8),
    ("eternity", 0.9),
    ("transform", 0.8),
    ("century", 0.4),
    ("centuries", 0.5),
    ("years", 0.25),
    ("world", 0.2),
    ("what have", 0.7),
    ("my god", 1.2),
    ("good lord", 1.2),
    ("by the", 0.5),
];
const TALE: &[(&str, f32)] = &[
    ("once", 0.4),
    ("was.", 0.15),
    ("were.", 0.15),
    ("clan", 0.3),
    ("prince", 0.3),
    ("king", 0.25),
    ("many", 0.2),
    ("because", 0.3),
    ("ago.", 0.6),
    ("long.", 0.2),
    ("built", 0.4),
    ("called", 0.2),
    ("known", 0.25),
    ("told", 0.3),
    ("legend", 0.8),
    ("rumor", 0.6),
    ("history", 0.8),
    ("since", 0.3),
    ("between", 0.2),
    ("society", 0.4),
    ("they.", 0.15),
    ("their", 0.15),
    ("his.", 0.1),
    ("tradition", 0.7),
    ("must.", 0.1),
    ("chantry", 0.3),
    ("monastery", 0.4),
    ("castle", 0.3),
    ("beneath", 0.3),
    ("first", 0.2),
];

/// Whether the text has the word at a word boundary, and how often.
fn count(text: &str, word: &str) -> usize {
    let (word, whole) = word.strip_suffix('.').map_or((word, false), |w| (w, true));
    text.match_indices(word)
        .filter(|&(i, _)| {
            let before = text[..i].chars().next_back();
            let after = text[i + word.len()..].chars().next();
            before.is_none_or(|c| !c.is_alphanumeric())
                && (!whole || after.is_none_or(|c| !c.is_alphanumeric()))
        })
        .count()
}
fn weigh(text: &str, words: &[(&str, f32)]) -> f32 {
    words
        .iter()
        .map(|&(w, k)| k * count(text, w).min(2) as f32)
        .sum()
}

/// How long a character is heard, compared with a letter. The voice rests at the marks.
fn beat(c: char, next: Option<char>) -> f32 {
    let ends = next.is_none_or(|n| n.is_whitespace() || n == '"');
    match c {
        '.' | '!' | '?' if ends => 7.5,
        '.' => 3.5,
        ',' | ';' | ':' => 4.5,
        '-' if ends => 4.5,
        _ => 1.,
    }
}

/// The mood of one sentence.
fn mood(text: &str) -> (Tone, f32) {
    let low = text.to_lowercase();
    let loud = text.matches('!').count() as f32;
    let words = text.split_whitespace().count() as f32;
    let threat = weigh(&low, THREAT) + 0.35 * loud.min(2.);
    let grief = weigh(&low, GRIEF);
    let wonder = weigh(&low, WONDER) + if loud > 0. { 0.15 } else { 0. };
    let tale = weigh(&low, TALE) + (words - 14.).max(0.) * 0.05;
    let asked = text.contains('?');
    let (tone, best) = [
        (Tone::Threat, threat),
        (Tone::Grief, grief),
        (Tone::Wonder, wonder),
        (Tone::Tale, tale * 0.8),
    ]
    .into_iter()
    .fold((Tone::Calm, 0.), |a, b| if b.1 > a.1 { b } else { a });
    let force = |x: f32| 1. - (-x * 0.75).exp();
    if best >= if asked { 0.85 } else { 0.55 } {
        return (tone, force(best + 0.4 * loud.min(2.)));
    }
    if asked {
        return (Tone::Question, 0.3 + force(best) * 0.5);
    }
    (Tone::Calm, force(best * 0.6 + 0.4 * loud))
}

impl Reading {
    pub fn of(text: &str) -> Self {
        let mut ends = Vec::new();
        let mut times = Vec::with_capacity(text.len());
        let mut now = 0.;
        let mut chars = text.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            let next = chars.peek().map(|n| n.1);
            times.push((i, now));
            now += beat(c, next);
            // "Mr." and initials do not end a sentence.
            let word = text[..i].rsplit(char::is_whitespace).next().unwrap_or("");
            let short = c == '.' && matches!(word, "Mr" | "Mrs" | "Ms" | "Dr" | "St" | "J");
            if matches!(c, '.' | '!' | '?')
                && !short
                && next.is_none_or(|n| n.is_whitespace() || n == '"')
            {
                // A quotation closes after its full stop.
                ends.push(i + c.len_utf8() + usize::from(next == Some('"')));
            }
        }
        // The last rest is not part of the recording.
        let total = match text.trim_end().chars().next_back() {
            Some('.' | '!' | '?') => (now - 6.).max(1.),
            _ => now.max(1.),
        };
        let when = |byte: usize| {
            let n = times.partition_point(|t| t.0 < byte);
            (times.get(n).map_or(now, |t| t.1) / total).clamp(0., 1.)
        };
        if ends.last().is_none_or(|&e| !text[e..].trim().is_empty()) {
            ends.push(text.len());
        }
        let mut sentences = Vec::new();
        let mut from = 0;
        for end in ends {
            let part = &text[from..end];
            let start = from + part.len() - part.trim_start().len();
            if start >= end {
                continue;
            }
            let (tone, force) = mood(&text[start..end]);
            sentences.push(Sentence {
                from: when(start),
                to: when(end),
                tone,
                force,
                text: start..end,
            });
            from = end;
        }
        let mut words = Vec::new();
        let mut start = None;
        for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
            match (c.is_alphanumeric() || c == '\'', start) {
                (true, None) => start = Some(i),
                (false, Some(s)) => {
                    words.push((s..i, when(s)));
                    start = None;
                }
                _ => {}
            }
        }
        // The strongest sentence gives the line its mood. Long ones count more than a "Yes."
        let mut tone = Tone::Calm;
        let (mut force, mut best) = (0., 0.);
        for s in &sentences {
            let value = s.force * (0.35 + (s.to - s.from).sqrt());
            if value > best {
                (tone, force, best) = (s.tone, s.force, value);
            }
        }
        if tone == Tone::Calm && text.split_whitespace().count() > 34 {
            tone = Tone::Tale;
        }
        Self {
            tone,
            force,
            sentences,
            words,
        }
    }

    /// When the sentences after the first begin, in milliseconds of a line this long.
    pub fn seams(&self, ms: u32) -> impl Iterator<Item = u32> + '_ {
        self.sentences
            .iter()
            .skip(1)
            .map(move |s| (s.from * ms as f32) as u32)
    }
    /// The sentence that is heard at a part of the line.
    pub fn sentence(&self, part: f32) -> Option<&Sentence> {
        self.sentences
            .iter()
            .rev()
            .find(|s| s.from <= part)
            .or(self.sentences.first())
    }
    /// The words in the order they are heard: their bytes, and when, as a part of the line.
    pub fn words(&self) -> &[(Range<usize>, f32)] {
        &self.words
    }
    /// When the word at this byte of the text is heard, or the next one after it, as a part of the line.
    pub fn at(&self, byte: usize) -> f32 {
        let after = self.words.partition_point(|(r, _)| r.end <= byte);
        self.words.get(after).map_or(1., |w| w.1)
    }
    /// When a name or phrase is heard first, as a part of the line. Its case does not matter.
    pub fn heard(&self, text: &str, phrase: &str) -> Option<f32> {
        let want: Vec<_> = phrase
            .split(|c: char| !(c.is_alphanumeric() || c == '\''))
            .filter(|w| !w.is_empty())
            .collect();
        self.words
            .windows(want.len().max(1))
            .find(|run| {
                run.iter().zip(&want).all(|((r, _), w)| {
                    let word = &text[r.clone()];
                    word.eq_ignore_ascii_case(w)
                        || word
                            .strip_suffix("'s")
                            .is_some_and(|v| v.eq_ignore_ascii_case(w))
                })
            })
            .map(|run| run[0].1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mood_comes_from_the_words() {
        for (text, tone) in [
            ("Good evening, my friend.", Tone::Calm),
            ("Where did you find it?", Tone::Question),
            ("Silence, fool! You dare to speak to me?", Tone::Threat),
            ("Forgive me, Anezka. I have lost all hope.", Tone::Grief),
            ("It cannot be. You are alive!", Tone::Wonder),
            (
                "Long ago the clan built this chantry beneath the castle, and since then their prince was never told of it.",
                Tone::Tale,
            ),
        ] {
            let r = Reading::of(text);
            assert_eq!(r.tone, tone, "{text}: {:?}", r.sentences);
            assert!((0. ..=1.).contains(&r.force));
        }
        assert!(Reading::of("Kill them! Kill them all!").force > Reading::of("Go home.").force);
        // Whole words only: nobody is threatened by a diet or a warden.
        assert_eq!(Reading::of("The diet of a warden.").tone, Tone::Calm);
    }

    #[test]
    fn sentences_follow_each_other_without_a_gap() {
        let text = "Dr. Grimm is here... Well? He waits, as always. No";
        let r = Reading::of(text);
        let parts: Vec<_> = r.sentences.iter().map(|s| &text[s.text.clone()]).collect();
        assert_eq!(
            parts,
            [
                "Dr. Grimm is here...",
                "Well?",
                "He waits, as always.",
                "No"
            ]
        );
        assert_eq!(r.sentences[0].from, 0.);
        assert!(
            r.sentences
                .windows(2)
                .all(|w| w[0].to <= w[1].from + 0.02 && w[0].from < w[1].from)
        );
        assert!(r.sentences.iter().all(|s| s.to <= 1.));
        let seams: Vec<_> = r.seams(10_000).collect();
        assert_eq!(seams.len(), 3);
        assert!(seams.is_sorted() && seams[2] < 10_000);
    }

    #[test]
    fn a_word_is_found_when_it_is_heard() {
        let text = "Barkeep! Give this man a drink, in Wilhem's name.";
        let r = Reading::of(text);
        assert_eq!(r.heard(text, "barkeep"), Some(0.));
        assert_eq!(r.at(0), 0.);
        assert_eq!(r.at(8), r.heard(text, "give").unwrap());
        assert_eq!(r.at(text.len()), 1.);
        let man = r.heard(text, "this man").unwrap();
        let name = r.heard(text, "wilhem").unwrap();
        assert!(man > 0.2 && name > man && name < 1.);
        assert_eq!(r.heard(text, "bar"), None);
        assert_eq!(r.sentence(0.99).unwrap().text.end, text.len());
    }

    #[test]
    fn an_empty_line_and_a_sound_are_no_problem() {
        for text in ["", "   ", "...", "[Grunts]", "\u{e9}t\u{e9}!"] {
            let r = Reading::of(text);
            assert!(
                r.sentences
                    .iter()
                    .all(|s| s.from.is_finite() && s.to.is_finite())
            );
            assert_eq!(r.heard(text, "bar"), None);
        }
        assert!(Reading::of("").sentence(0.5).is_none());
    }
}
