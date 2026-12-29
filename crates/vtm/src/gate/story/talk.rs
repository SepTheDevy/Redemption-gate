//! What the window of a talk shows: the line, the lines before it, and the
//! answers with their number, their risk and whether they were given before.
//! The talk itself keeps all of this, so nothing is left over when it ends.
use super::super::{prague::dialogue::Cue, ui::gesture::Ms, *};
use vtm_formats::conv::Node;

/// New answers take no press for this long: the click that ended the line
/// before must not choose one of them. As long as a double click may take.
const CALM: Ms = 400;
/// Earlier lines kept for reading back.
const LINES: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Said {
    pub who: String,
    pub text: String,
}
#[derive(Clone, Debug)]
struct Offer {
    key: String,
    /// Where the talk goes with this answer, as the rules read it at its end.
    branch: Vec<u8>,
    result: i32,
}
/// What a talk remembers for its window.
#[derive(Clone, Debug, Default)]
pub(in crate::gate) struct Pages {
    lines: Vec<Said>,
    offers: Vec<Offer>,
    /// When a window first showed the present answers.
    asked: Option<Ms>,
}
impl Pages {
    pub fn line(&mut self, who: &str, text: &str) {
        self.offers.clear();
        self.asked = None;
        if self.lines.len() >= LINES {
            self.lines.remove(0);
        }
        self.lines.push(Said {
            who: who.to_owned(),
            text: text.to_owned(),
        });
    }
    /// The answers that begin at the first of these nodes.
    pub fn offer(&mut self, nodes: &[Node], branch: &[u8], result: i32) {
        self.asked = None;
        let name = |key: &[u8]| String::from_utf8_lossy(key).to_ascii_lowercase();
        self.offers = nodes
            .iter()
            .map_while(|n| match n {
                Node::AnswerGoto {
                    key, target_name, ..
                } => Some(Offer {
                    key: name(key),
                    branch: target_name.to_ascii_lowercase(),
                    result,
                }),
                Node::AnswerReturn { key, result, .. } => Some(Offer {
                    key: name(key),
                    branch: branch.to_vec(),
                    result: *result,
                }),
                _ => None,
            })
            .collect();
    }
    /// The name under which an answer is remembered.
    pub fn key(&self, i: usize) -> Option<&str> {
        self.offers.get(i).map(|o| o.key.as_str())
    }
    pub(in crate::gate) fn open(&self, now: Ms) -> bool {
        self.asked.is_some_and(|t| now.saturating_sub(t) >= CALM)
    }
}

/// How heavy an answer weighs on Christof's road: the level of the deed. The
/// rules test his Conscience with it when the talk is over.
pub(in crate::gate) fn sin(cue: Cue, branch: &[u8], result: i32) -> Option<u8> {
    match cue {
        // Sell a companion to Mercurio.
        Cue::Mercurio if branch == b"ev_3" => Some(3),
        // Leave Anezka in danger.
        Cue::Commission if matches!(branch, b"ev_deny" | b"ev_reject") => Some(7),
        // Let the convent wait.
        Cue::GolemCharge if result == 1 => Some(7),
        _ => None,
    }
}

/// The roll that follows an answer.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Risk {
    pub skill: &'static str,
    pub dice: u8,
    pub difficulty: u8,
    /// From 0 to 1.
    pub chance: f32,
    pub fail: &'static str,
}
impl Risk {
    /// The same words for every window.
    pub fn told(&self) -> String {
        format!(
            "{}: {} dice, difficulty {}, {:.0}%. If it fails: {}",
            self.skill,
            self.dice,
            self.difficulty,
            100. * self.chance,
            self.fail
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Reply {
    /// The key that gives it, from 1.
    pub number: usize,
    pub text: String,
    /// Christof has given this answer before.
    pub said: bool,
    pub risk: Option<Risk>,
}
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Speaker {
    pub name: String,
    pub answers: bool,
    pub why: &'static str,
}
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Board {
    pub speaker: String,
    pub text: String,
    /// Oldest first, without the present line.
    pub earlier: Vec<Said>,
    /// Empty while somebody speaks.
    pub answers: Vec<Reply>,
    /// False for a moment after new answers came.
    pub open: bool,
    /// Escape runs to the next answers or to the end. With answers on the
    /// table it does nothing: one of them has to be given.
    pub can_skip: bool,
    pub group: Vec<Speaker>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Press {
    /// The keys 1 to 9.
    Digit(u8),
    /// Space, Return, or a click beside the answers.
    Next,
    Escape,
    /// A click on an answer, counted from 0.
    Reply(usize),
}

/// The words without the notes for the actor. "Oh. (relaxes) Come in."
fn spoken(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('(') {
        let Some(end) = rest[at..].find(')') else {
            break;
        };
        out.push_str(rest[..at].trim_end());
        rest = rest[at + end + 1..].trim_start();
        // "(smiles): Welcome" and "nothing to hide (looks around)."
        rest = rest.strip_prefix(':').unwrap_or(rest).trim_start();
        if !out.is_empty() && !rest.starts_with(['.', ',', '!', '?']) {
            out.push(' ');
        }
    }
    out.push_str(rest);
    let out = out.trim();
    // Somebody who only sighs still has a line.
    if out.is_empty() { text } else { out }.to_owned()
}

impl Gate {
    /// Whose Conscience a deed of this level puts to the test, with the dice
    /// and the difficulty. None when the deed is no stain on his road.
    pub(in crate::gate) fn conscience_test(&self, sin: u8) -> Option<(usize, u8, u8)> {
        let i = self
            .units
            .iter()
            .position(|u| u.person == Some(Person::Christof))?;
        let v = self.campaign.sheet(i).vitae()?;
        (v.humanity >= sin).then(|| (i, v.conscience, (6 + v.humanity - sin).min(10)))
    }
    fn risk(&self, cue: Cue, o: &Offer) -> Option<Risk> {
        let (_, dice, difficulty) = self.conscience_test(sin(cue, &o.branch, o.result)?)?;
        Some(Risk {
            skill: "Conscience",
            dice,
            difficulty,
            chance: if self.campaign.exploding {
                odds::exploding_chance(dice, difficulty)
            } else {
                odds::chance(dice, difficulty)
            },
            fail: "Christof loses 1 Humanity.",
        })
    }
    /// Everything the window of the talk shows now. Call it for every picture:
    /// the first call with new answers starts their short pause.
    pub(in crate::gate) fn talk_board(&mut self, now: Ms) -> Option<Board> {
        let talk = self.story.talk.as_mut()?;
        if talk.waiting {
            talk.pages.asked.get_or_insert(now);
        }
        let talk = self.story.talk.as_ref()?;
        let pages = &talk.pages;
        let answers = talk.choices.iter().enumerate();
        let last = pages.lines.len().saturating_sub(1);
        Some(Board {
            speaker: talk.speaker.clone(),
            text: spoken(&talk.text),
            earlier: (pages.lines[..last].iter())
                .map(|l| Said {
                    text: spoken(&l.text),
                    ..l.clone()
                })
                .collect(),
            answers: answers
                .map(|(i, text)| (i, text, pages.offers.get(i)))
                .map(|(i, text, o)| Reply {
                    number: i + 1,
                    text: text.clone(),
                    said: o.is_some_and(|o| self.campaign.notes.has_said(&o.key)),
                    risk: o.and_then(|o| self.risk(talk.cue, o)),
                })
                .collect(),
            open: talk.waiting && pages.open(now),
            can_skip: !talk.waiting,
            group: self.speakers(),
        })
    }
    /// The original talks are written for Christof alone, so nobody else can
    /// answer and no answer depends on another member of the group.
    fn speakers(&self) -> Vec<Speaker> {
        let group = self.units.iter().take(self.team());
        group
            .map(|u| {
                let answers = u.person == Some(Person::Christof);
                Speaker {
                    name: u.name().to_owned(),
                    answers,
                    why: if answers {
                        "Answers for the group. His Conscience is tested."
                    } else {
                        "Listens. Only Christof can answer."
                    },
                }
            })
            .collect()
    }
    /// What a key or a click does in a talk, as the command for the scene.
    /// None when it does nothing now.
    pub(in crate::gate) fn talk_press(&self, press: Press, now: Ms) -> Option<Action> {
        let talk = self.story.talk.as_ref()?;
        if !talk.waiting {
            return match press {
                Press::Next => Some(Action::Advance),
                Press::Escape => Some(Action::Skip),
                Press::Digit(_) | Press::Reply(_) => None,
            };
        }
        let i = match press {
            Press::Digit(n) => usize::from(n).checked_sub(1)?,
            Press::Reply(i) => i,
            // One answer is no choice.
            Press::Next if talk.choices.len() == 1 => 0,
            Press::Next | Press::Escape => return None,
        };
        (i < talk.choices.len() && talk.pages.open(now)).then_some(Action::Answer(i))
    }
}

#[cfg(test)]
#[path = "talk_tests.rs"]
pub(in crate::gate) mod tests;
