//! The same history in whole sentences, for the small log on the main screen.
//! Nothing is worked out again here: every number is one the entry carries.
use super::*;
use crate::gate::ui::tip::{Row, Tip, Tone as Accent};

/// What a piece of a sentence is, so that the drawing can pick its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Ink {
    Plain,
    /// A number or a word that matters.
    Strong,
    Friend,
    Foe,
    Good,
    Bad,
    Gold,
    Dim,
}
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Part {
    pub text: String,
    pub ink: Ink,
    /// It names this fighter.
    pub who: Option<usize>,
}

/// Health that somebody lost, as the entry tells it.
struct Loss<'a> {
    lost: u8,
    kind: &'a str,
    /// The attacker lost it.
    back: bool,
}

struct Words<'a> {
    g: &'a Gate,
    parts: Vec<Part>,
}
impl Words<'_> {
    fn put(&mut self, ink: Ink, text: impl Into<String>) {
        let text = text.into();
        match self.parts.last_mut() {
            Some(p) if p.ink == ink && p.who.is_none() => p.text.push_str(&text),
            _ => self.parts.push(Part {
                text,
                ink,
                who: None,
            }),
        }
    }
    fn name(&mut self, name: &str, friend: bool) {
        self.parts.push(Part {
            text: name.into(),
            ink: if friend { Ink::Friend } else { Ink::Foe },
            who: self.g.person_called(name),
        });
    }
}
/// A sentence ends with one full stop.
fn stop(text: &str) -> String {
    let text = text.trim().trim_end_matches('.');
    if text.is_empty() {
        String::new()
    } else {
        format!("{text}. ")
    }
}
fn dice(n: usize) -> String {
    format!("{n} {}", if n == 1 { "die" } else { "dice" })
}

impl Gate {
    /// The fighter this name in the log belongs to.
    pub(in crate::gate) fn person_called(&self, name: &str) -> Option<usize> {
        (0..self.units.len()).find(|&i| {
            let u = &self.units[i];
            let Some(rest) = name.strip_prefix(u.name()) else {
                return false;
            };
            // The number counts only those of the same name in this fight.
            !u.unseen()
                && match self.same_name(i) {
                    Some(n) => rest.strip_prefix(' ').is_some_and(|r| r.parse() == Ok(n)),
                    None => rest.is_empty(),
                }
        })
    }
}

impl Tone {
    fn ink(self) -> Ink {
        match self {
            Self::Round | Self::Reward => Ink::Gold,
            Self::Incoming | Self::Danger => Ink::Bad,
            Self::Outgoing => Ink::Good,
            Self::Miss => Ink::Dim,
            Self::Guard | Self::Note => Ink::Strong,
        }
    }
}

impl Entry {
    pub(in crate::gate) fn loot(&self) -> bool {
        self.tone == Tone::Reward
    }
    pub(in crate::gate) fn fight(&self) -> bool {
        !self.checks.is_empty() || !matches!(self.tone, Tone::Reward | Tone::Note)
    }
    fn loss(&self) -> Option<Loss<'_>> {
        let (back, rest) = match self.outcome.strip_prefix("Counter  ") {
            Some(rest) => (true, rest),
            None => (false, self.outcome.as_str()),
        };
        let (n, kind) = rest.split_once(' ')?;
        let lost = n.parse().ok()?;
        ["bashing", "lethal", "aggravated"]
            .contains(&kind)
            .then_some(Loss { lost, kind, back })
    }
    fn check(&self, stage: Stage) -> Option<&Check> {
        self.checks.iter().find(|c| c.stage == stage)
    }

    /// The line of the log. Names can be clicked.
    pub(in crate::gate) fn sentence(&self, g: &Gate) -> Vec<Part> {
        let mut w = Words {
            g,
            parts: Vec::new(),
        };
        let ink = self.tone.ink();
        if self.tone == Tone::Round {
            w.put(Ink::Gold, stop(&self.action));
            self.first(&mut w);
        } else if self.actor.is_empty() {
            w.put(Ink::Plain, stop(&self.action));
            w.put(ink, stop(&self.outcome));
        } else if self.target.is_empty() {
            w.name(&self.actor, self.friendly);
            w.put(Ink::Plain, format!(": {}", stop(&self.action)));
            w.put(ink, stop(&self.outcome));
        } else {
            w.name(&self.actor, self.friendly);
            w.put(Ink::Plain, " against ");
            w.name(&self.target, !self.friendly && g.is_member(&self.target));
            w.put(Ink::Plain, format!(": {}", stop(&self.action)));
            self.rolls(&mut w);
            self.end(&mut w);
        }
        // No space hangs behind the last word.
        if let Some(p) = w.parts.last_mut() {
            p.text.truncate(p.text.trim_end().len());
        }
        w.parts.retain(|p| !p.text.is_empty());
        w.parts
    }
    /// Who begins the round.
    fn first(&self, w: &mut Words<'_>) {
        let Some(first) = self.outcome.split('/').next().map(str::trim) else {
            return;
        };
        let (name, says) = match first.strip_suffix(" ambush") {
            Some(name) => (name, " strikes from ambush. "),
            None => (
                first.rsplit_once(' ').map_or(first, |(name, _)| name),
                " acts first. ",
            ),
        };
        if !name.is_empty() {
            w.name(name, w.g.is_member(name));
            w.put(Ink::Plain, says);
        }
    }
    fn rolls(&self, w: &mut Words<'_>) {
        if let Some(c) = self.check(Stage::Attack) {
            let pool = c.roll.dice.len() - usize::from(c.roll.extra_dice).min(c.roll.dice.len());
            if pool > 0 && c.difficulty > 0 {
                w.put(
                    Ink::Plain,
                    format!("{} against {}: ", dice(pool), c.difficulty),
                );
            }
            w.put(
                if c.roll.botch { Ink::Bad } else { Ink::Strong },
                stop(&c.outcome()),
            );
        }
        if let Some(c) = self.check(Stage::Defense) {
            w.put(Ink::Plain, format!("{}: ", c.label));
            w.put(Ink::Strong, stop(&c.total().to_string()));
        }
    }
    fn end(&self, w: &mut Words<'_>) {
        let Some(Loss { lost, kind, back }) = self.loss() else {
            // The roll has already said it.
            let said = self
                .checks
                .last()
                .is_some_and(|c| c.outcome() == self.outcome);
            if !said {
                w.put(self.tone.ink(), stop(&self.outcome));
            }
            return;
        };
        let victim = if back { &self.actor } else { &self.target };
        let friend = w.g.is_member(victim);
        w.name(victim, friend);
        if let Some(c) = self.check(Stage::Soak) {
            w.put(Ink::Plain, format!(" soaks {} and", c.total()));
        }
        w.put(Ink::Plain, " loses ");
        let ink = if friend { Ink::Bad } else { Ink::Good };
        w.put(ink, format!("{lost} health"));
        w.put(Ink::Plain, format!(", {kind}."));
    }

    /// Every roll with its numbers, for the pointer on the line.
    pub(in crate::gate) fn explain(&self) -> Tip {
        let mut rows = Vec::new();
        if !self.target.is_empty() {
            rows.push(Row::Text(format!("{} against {}", self.actor, self.target)));
        }
        if self.tone == Tone::Round {
            rows.push(Row::Text("Initiative: one die + rating - penalties".into()));
        } else if !self.outcome.is_empty() {
            rows.push(Row::Text(self.outcome.replace("  ", ": ")));
        }
        for c in &self.checks {
            rows.push(Row::Rule);
            self.roll(c, &mut rows);
        }
        if !self.notes.is_empty() {
            rows.push(Row::Rule);
        }
        for note in &self.notes {
            if self.tone == Tone::Round
                && let Some(r) = initiative::RollNote::parse(note)
            {
                rows.push(Row::Key(r.score.to_string(), r.name.clone()));
                rows.push(Row::Text(r.equation(false)));
            } else if note.trim_end_matches('.') != self.action {
                rows.push(Row::Text(note.clone()));
            }
        }
        Tip {
            title: if self.actor.is_empty() || !self.target.is_empty() {
                self.action.clone()
            } else {
                format!("{}: {}", self.actor, self.action)
            },
            tone: match self.tone {
                Tone::Incoming | Tone::Danger => Accent::Foe,
                Tone::Outgoing => Accent::Friend,
                _ => Accent::Plain,
            },
            kind: match self.round {
                0 => String::new(),
                n if self.tone != Tone::Round => format!("Round {n}"),
                _ => String::new(),
            },
            rows,
            ..Tip::default()
        }
    }
    fn roll(&self, c: &Check, rows: &mut Vec<Row>) {
        let who = self.roller(c.stage);
        let label = if who.is_empty() {
            c.label.clone()
        } else {
            format!("{}, {who}", c.label)
        };
        let result = c.outcome();
        let (n, word) = result.split_once(' ').unwrap_or((&result, ""));
        rows.push(Row::Big(n.into(), word.into(), label));
        let (traits, details) = c.pool_description();
        let pool = c.base_pool();
        let against = |s: String| match c.difficulty {
            0 => s,
            10 => format!("{s}. Only a 10 scores."),
            n => format!("{s}. Each {n} or higher scores."),
        };
        match (traits.is_empty(), pool) {
            (true, 0) => {}
            (false, 0) => rows.push(Row::Text(traits.into())),
            (true, n) => rows.push(Row::Text(against(dice(n)))),
            (false, n) => rows.push(Row::Text(against(format!("{traits} = {}", dice(n))))),
        }
        if !c.roll.dice.is_empty() {
            let all: Vec<_> = c.roll.dice.iter().map(u8::to_string).collect();
            rows.push(Row::Text(format!("Rolled {}", all.join("  "))));
        }
        rows.extend(c.explanations().into_iter().map(Row::Text));
        if !details.is_empty() {
            rows.push(Row::Text(details.into()));
        }
    }
}
impl Gate {
    fn is_member(&self, name: &str) -> bool {
        self.person_called(name).is_some_and(|i| i < self.team())
    }
}
