//! What an entry says to a reader outside of this module: its words, its
//! kind, and every roll behind it. Nothing here is worked out a second time.
#![allow(dead_code)]
use super::{initiative::RollNote, *};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::gate) enum Kind {
    Round,
    Fight,
    Roll,
    Reward,
    Note,
}
/// How the group should feel about a line. The word of the outcome says the
/// same, so a colour is never the only sign.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::gate) enum Mood {
    Plain,
    Good,
    Guard,
    Bad,
    Miss,
    Reward,
}
/// One roll with all its dice.
#[derive(Clone, PartialEq, Debug)]
pub(in crate::gate) struct Rolled {
    pub who: String,
    pub name: String,
    /// The traits that made the pool, then what changed the difficulty.
    pub pool: String,
    pub details: String,
    pub dice: Vec<u8>,
    /// Dice before any extra ones that tens brought.
    pub base: usize,
    /// None when nothing was rolled against a difficulty.
    pub difficulty: Option<u8>,
    pub successes: u8,
    pub botch: bool,
    pub outcome: String,
    /// Extra dice, cancelled successes, Willpower and the like, in words.
    pub reasons: Vec<String>,
}
/// Everything behind one line of the log.
#[derive(Clone, PartialEq, Debug)]
pub(in crate::gate) struct Told {
    pub title: String,
    pub rolls: Vec<Rolled>,
    /// What it meant.
    pub outcome: String,
    pub notes: Vec<String>,
}

impl Check {
    fn rolled(&self, who: &str) -> Rolled {
        let (pool, details) = self.pool_description();
        Rolled {
            who: who.to_owned(),
            name: self.label.clone(),
            pool: pool.trim().to_owned(),
            details: details.trim().to_owned(),
            dice: self.roll.dice.clone(),
            base: self.base_pool(),
            difficulty: (self.difficulty > 0 && !self.roll.dice.is_empty())
                .then_some(self.difficulty),
            successes: self.total(),
            botch: self.roll.botch,
            outcome: self.outcome(),
            reasons: self.explanations(),
        }
    }
}
impl RollNote {
    /// The order of a round comes from one die and a rating. The sum is the
    /// outcome, and nothing is rolled against a difficulty.
    fn rolled(&self) -> Rolled {
        Rolled {
            who: self.name.clone(),
            name: "Initiative".into(),
            pool: self.rating_line(),
            details: String::new(),
            dice: vec![self.die],
            base: 1,
            difficulty: None,
            successes: 0,
            botch: false,
            outcome: self.score.to_string(),
            reasons: vec![self.equation(true)],
        }
    }
}
impl Entry {
    pub(in crate::gate) fn kind(&self) -> Kind {
        match self.tone {
            Tone::Round => Kind::Round,
            Tone::Reward => Kind::Reward,
            _ if self.checks.is_empty() && self.target.is_empty() => Kind::Note,
            // A test of its own is a single check that hurts nobody.
            _ if self.target.is_empty() && self.checks.iter().all(|c| c.stage == Stage::Attack) => {
                Kind::Roll
            }
            _ => Kind::Fight,
        }
    }
    pub(in crate::gate) fn mood(&self) -> Mood {
        match self.tone {
            Tone::Note | Tone::Round => Mood::Plain,
            Tone::Outgoing => Mood::Good,
            Tone::Guard => Mood::Guard,
            Tone::Incoming | Tone::Danger => Mood::Bad,
            Tone::Miss => Mood::Miss,
            Tone::Reward => Mood::Reward,
        }
    }
    pub(in crate::gate) fn friendly(&self) -> bool {
        self.friendly
    }
    /// Who acts and on whom. Either may be empty.
    pub(in crate::gate) fn people(&self) -> [&str; 2] {
        [&self.actor, &self.target]
    }
    pub(in crate::gate) fn action_name(&self) -> &str {
        &self.action
    }
    pub(in crate::gate) fn outcome_text(&self) -> &str {
        &self.outcome
    }
    pub(in crate::gate) fn has_more(&self) -> bool {
        !self.checks.is_empty() || self.notes.iter().any(|n| !self.repeats(n))
    }
    /// The note only says the line again.
    fn repeats(&self, note: &str) -> bool {
        let same = |a: &str, b: &str| {
            let letters =
                |s: &str| -> String { s.chars().filter(|c| c.is_alphanumeric()).collect() };
            letters(a).eq_ignore_ascii_case(&letters(b))
        };
        same(note, &self.action) || same(note, &format!("{} {}", self.action, self.outcome))
    }
    pub(in crate::gate) fn whole(&self) -> Told {
        let mut rolls: Vec<_> = self
            .checks
            .iter()
            .map(|c| {
                let mut r = c.rolled(self.roller(c.stage));
                r.reasons.extend(self.net(c));
                r
            })
            .collect();
        let mut notes = vec![];
        for note in &self.notes {
            match RollNote::parse(note).filter(|_| self.is_round()) {
                Some(r) => rolls.push(r.rolled()),
                None if self.repeats(note) => {}
                None => notes.push(note.clone()),
            }
        }
        Told {
            title: self.action.clone(),
            rolls,
            outcome: self.outcome.clone(),
            notes,
        }
    }
    /// What the attack had left after the defence, when it did damage.
    pub(super) fn net(&self, check: &Check) -> Option<String> {
        let attack = self.checks.first().filter(|a| a.stage == Stage::Attack)?;
        let hurt = |r: &Check| r.stage == Stage::Damage && r.label != "Fire";
        if check.stage != Stage::Defense || !self.checks.iter().any(hurt) {
            return None;
        }
        let (a, d) = (attack.total(), check.total());
        let guard = check.label.to_ascii_lowercase();
        Some(if d > a {
            format!("{d} {guard} - {a} attack = {} net", d - a)
        } else {
            format!("{a} attack - {d} {guard} = {} net", a - d)
        })
    }
    /// Every word a search may look for, in small letters.
    pub(in crate::gate) fn search_text(&self) -> String {
        let mut text = [&self.actor, &self.target, &self.action, &self.outcome]
            .map(|s| s.to_lowercase())
            .join(" ");
        for s in self
            .notes
            .iter()
            .chain(self.checks.iter().map(|c| &c.label))
        {
            text.push(' ');
            text.push_str(&s.to_lowercase());
        }
        text
    }
    /// The same way of writing a kill and its reward into one line.
    pub(in crate::gate) fn put(self, feed: &mut Vec<Self>) -> bool {
        self.append(feed)
    }
    #[cfg(test)]
    pub(in crate::gate) fn plain(round: u32, actor: &str, action: &str, roll: &Roll) -> Self {
        let mut row = Self::action(actor.into(), true, action, String::new());
        row.round = round;
        let check = Check::new(Stage::Attack, "Roll", roll, 6, "Wits 3");
        row.finish(Tone::Note, check.result());
        row.checks.push(check);
        row
    }
}
