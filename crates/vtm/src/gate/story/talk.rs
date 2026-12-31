//! What the window of a talk shows: the line, the lines before it, and the
//! answers with their number, their risk and whether they were given before.
//! The talk itself keeps all of this, so nothing is left over when it ends.
use super::super::{
    humanity::{Cause, Weight},
    prague::dialogue::Cue,
    ui::gesture::Ms,
    *,
};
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
    /// The answers that begin at the first of these nodes. Without a result
    /// each answer has its own number.
    pub fn offer(&mut self, nodes: &[Node], branch: &[u8], result: Option<i32>) {
        self.asked = None;
        let name = |key: &[u8]| String::from_utf8_lossy(key).to_ascii_lowercase();
        self.offers = nodes
            .iter()
            .enumerate()
            .map_while(|(i, n)| match n {
                Node::AnswerGoto {
                    key, target_name, ..
                } => Some(Offer {
                    key: name(key),
                    branch: target_name.to_ascii_lowercase(),
                    result: result.unwrap_or(i as i32),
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

/// What an answer does to somebody who never raised a hand against Christof.
/// The rules weigh it on his road when the talk is over.
pub(in crate::gate) fn sin(cue: Cue, branch: &[u8], result: i32) -> Option<Cause> {
    match cue {
        Cue::Mercurio if branch == b"ev_3" => Some(Cause::Companion),
        Cue::Commission if matches!(branch, b"ev_deny" | b"ev_reject") => Some(Cause::Anezka),
        Cue::GolemCharge if result == 1 => Some(Cause::Convent),
        Cue::MeetLily if result == 0 => Some(Cause::Lily),
        Cue::SistersNY if branch == b"ev_threaten" => Some(Cause::Sisters),
        Cue::HeartChoice if branch == b"ev_1" => Some(Cause::Heart),
        _ => None,
    }
}

/// The dice that decide, with the chance from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Toss {
    pub dice: u8,
    pub difficulty: u8,
    pub chance: f32,
}
/// What an answer stakes.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Risk {
    pub skill: &'static str,
    /// Without a roll the price is certain.
    pub roll: Option<Toss>,
    /// The dots it can cost.
    pub lose: u8,
    pub fail: String,
}
impl Risk {
    /// The words under the answer.
    pub fn told(&self) -> String {
        match self.roll {
            Some(r) => format!(
                "{} dice at {}. If it fails: {}",
                r.dice, r.difficulty, self.fail
            ),
            None => self.fail.clone(),
        }
    }
    /// The number at its end.
    pub fn number(&self) -> String {
        match self.roll {
            Some(r) => figures::percent(r.chance).to_string(),
            None => format!("−{}", self.lose),
        }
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
    fn risk(&self, cue: Cue, o: &Offer) -> Option<Risk> {
        let who = Person::Christof;
        match sin(cue, &o.branch, o.result)?.weight() {
            Weight::Sin(level) => {
                let (_, dice, difficulty) = self.conscience_test(who, level)?;
                let chance = if self.campaign.exploding {
                    odds::exploding_chance(dice, difficulty)
                } else {
                    odds::chance(dice, difficulty)
                };
                Some(Risk {
                    skill: "Conscience",
                    roll: Some(Toss {
                        dice,
                        difficulty,
                        chance,
                    }),
                    lose: 1,
                    fail: "Christof loses 1 Humanity.".into(),
                })
            }
            Weight::Certain(n) => {
                let left = self.campaign.humanity_of(who)?;
                Some(Risk {
                    skill: "Humanity",
                    roll: None,
                    lose: n.min(left),
                    fail: if n < left {
                        format!("Christof loses {n} Humanity.")
                    } else {
                        "Christof loses his last Humanity and is lost to the Beast.".into()
                    },
                })
            }
            Weight::Mercy | Weight::Raise => None,
        }
    }
    /// Everything the window of the talk shows now. Call it for every picture:
    /// the first call with new answers starts their short pause.
    pub(in crate::gate) fn talk_board(&mut self, now: Ms) -> Option<Board> {
        let Some(talk) = self.story.talk.as_mut() else {
            return self.aside();
        };
        if talk.waiting {
            talk.pages.asked.get_or_insert(now);
        } else if talk.silent()
            && let Some(board) = self.aside()
        {
            // Somebody calls out while the conversation itself pauses.
            return Some(board);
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
    /// What is said in a scene without a talk.
    fn aside(&self) -> Option<Board> {
        let (who, text) = self
            .story
            .originals
            .bark()
            .filter(|_| self.cinematic() && self.story.shop.is_none())?;
        Some(Board {
            speaker: who.to_owned(),
            text: spoken(text),
            earlier: vec![],
            answers: vec![],
            open: false,
            can_skip: true,
            group: vec![],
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
