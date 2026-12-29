//! Numbers that explain themselves. Every number a window shows comes with its
//! reasons in the order a player adds them up. The reasons are written by the
//! rule functions while they compute, so they always match the dice.
//!
//! Plain data without any drawing. A window picks what it needs.
#![allow(dead_code)] // The new windows arrive one after another.
use super::*;
use std::borrow::Cow;
use vtm_game::rpg::dark_ages::{Damage, FIRE_SOAK, Part, WEAPON};

pub(in crate::gate) mod arms;
pub(in crate::gate) mod body;
pub(in crate::gate) mod equipment;
pub(in crate::gate) mod growth;
pub(in crate::gate) mod guard;
pub(in crate::gate) mod known;
pub(in crate::gate) mod powers;
#[cfg(test)]
mod proof;

pub(in crate::gate) type Text = Cow<'static, str>;

/// What kind of number it is, and the number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) enum Worth {
    Count(i32),
    /// `sure` successes count without a roll.
    Dice {
        dice: u8,
        difficulty: u8,
        sure: u8,
    },
    Damage {
        dice: u8,
        sure: u8,
        kind: Damage,
    },
    /// It happens without a roll.
    Automatic,
    Metres(f32),
    Kilos {
        now: f32,
        most: f32,
    },
    Left {
        now: u8,
        most: u8,
    },
}
impl Worth {
    /// What the reasons have to add up to.
    pub fn total(self) -> f32 {
        match self {
            Self::Count(n) => n as f32,
            Self::Dice { dice, .. } => f32::from(dice),
            Self::Damage { dice, sure, .. } => f32::from(dice + sure),
            Self::Automatic => 0.,
            Self::Metres(m) => m,
            Self::Kilos { most, .. } => most,
            Self::Left { now, .. } => f32::from(now),
        }
    }
}

/// One step of a sum.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Reason {
    pub name: Text,
    pub n: f32,
}

/// A number with its name, its reasons and one plain sentence.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Figure {
    pub name: Text,
    pub worth: Worth,
    /// These add up to the number. Empty when there is nothing to explain.
    pub parts: Vec<Reason>,
    /// These add up to the difficulty of a roll.
    pub hard: Vec<Reason>,
    /// Chance to succeed, where the game knows it.
    pub chance: Option<f32>,
    pub note: Text,
}

impl Figure {
    pub fn new(name: impl Into<Text>, worth: Worth, parts: Vec<Part>) -> Self {
        Self {
            name: name.into(),
            worth,
            parts: reasons(parts),
            hard: Vec::new(),
            chance: None,
            note: "".into(),
        }
    }
    /// Runs a rule function with an open book and keeps what it wrote.
    pub fn count(name: impl Into<Text>, rule: impl FnOnce(&mut Vec<Part>) -> i32) -> Self {
        let mut book = Vec::new();
        let n = rule(&mut book);
        Self::new(name, Worth::Count(n), book)
    }
    pub fn dice(name: impl Into<Text>, rule: impl FnOnce(&mut Vec<Part>) -> u8) -> Self {
        let mut book = Vec::new();
        let dice = rule(&mut book);
        let worth = Worth::Dice {
            dice,
            difficulty: 6,
            sure: 0,
        };
        Self::new(name, worth, book)
    }
    pub fn metres(name: impl Into<Text>, rule: impl FnOnce(&mut Vec<Part>) -> f32) -> Self {
        let mut book = Vec::new();
        let n = rule(&mut book);
        Self::new(name, Worth::Metres(n), book)
    }
    /// The difficulty of a roll and what makes it so.
    pub fn at(mut self, rule: impl FnOnce(&mut Vec<Part>) -> u8) -> Self {
        let mut book = Vec::new();
        let n = rule(&mut book);
        self.hard = reasons(book);
        if let Worth::Dice { difficulty, .. } = &mut self.worth {
            *difficulty = n;
        }
        self
    }
    pub fn fixed(self, n: u8) -> Self {
        self.at(|l| {
            l.note("Fixed by the rules", n.into());
            n
        })
    }
    /// A roll whose difficulty is not settled yet.
    pub fn open(mut self, note: impl Into<Text>) -> Self {
        if let Worth::Dice { difficulty, .. } = &mut self.worth {
            *difficulty = 0;
        }
        self.hard.clear();
        self.note(note)
    }
    pub fn automatic(name: impl Into<Text>, note: impl Into<Text>) -> Self {
        Self::new(name, Worth::Automatic, Vec::new()).note(note)
    }
    /// The chance to succeed, from 0 to 1.
    pub fn odds(mut self, chance: f32) -> Self {
        self.chance = Some(chance);
        self
    }
    /// Successes on top of the roll.
    pub fn sure(mut self, n: u8) -> Self {
        if let Worth::Dice { sure, .. } = &mut self.worth {
            *sure = n;
        }
        self
    }
    pub fn note(mut self, note: impl Into<Text>) -> Self {
        self.note = note.into();
        self
    }
    /// The rules only know a weapon. The player knows which one.
    pub fn wielding(mut self, weapon: impl Into<Text>) -> Self {
        let weapon = weapon.into();
        for p in &mut self.parts {
            if p.name == WEAPON {
                p.name = weapon.clone();
            }
        }
        self
    }
    /// The number alone, such as "6 dice at 7" or "4 lethal dice".
    pub fn value(&self) -> String {
        let extra = |sure: u8| match sure {
            0 => String::new(),
            1 => " + 1 sure success".into(),
            n => format!(" + {n} sure successes"),
        };
        match self.worth {
            Worth::Count(n) => n.to_string(),
            Worth::Dice {
                dice,
                difficulty,
                sure,
            } => {
                let at = match difficulty {
                    0 => String::new(),
                    n => format!(" at {n}"),
                };
                format!("{}{at}{}", dice_word(dice, ""), extra(sure))
            }
            Worth::Damage { dice, sure, kind } => {
                format!("{}{}", dice_word(dice, kind.label()), extra(sure))
            }
            Worth::Automatic => "Automatic".into(),
            Worth::Metres(m) => format!("{} m", short(m)),
            Worth::Kilos { now, most } => format!("{} / {} kg", short(now), short(most)),
            Worth::Left { now, most } => format!("{now} / {most}"),
        }
    }
    /// "Dexterity 3 + Melee 4 - Wounds 1 = 6". Empty without reasons.
    pub fn sum(&self) -> String {
        line(&self.parts, self.worth.total())
    }
    /// The same for the difficulty.
    pub fn hard_sum(&self) -> String {
        match self.worth {
            Worth::Dice { difficulty, .. } => line(&self.hard, difficulty.into()),
            _ => String::new(),
        }
    }
    /// A chance in whole percent. It never claims a sure thing by rounding.
    pub fn percent(&self) -> Option<String> {
        self.chance.map(percent)
    }
    /// Whether every sum is right. The proof asks this of every figure.
    pub fn adds_up(&self) -> bool {
        let right = |parts: &[Reason], total: f32| {
            parts.is_empty() || (parts.iter().map(|p| p.n).sum::<f32>() - total).abs() < 0.01
        };
        let hard = match self.worth {
            Worth::Dice { difficulty, .. } => right(&self.hard, difficulty.into()),
            _ => true,
        };
        right(&self.parts, self.worth.total()) && hard
    }
}

fn reasons(book: Vec<Part>) -> Vec<Reason> {
    book.into_iter()
        .map(|p| Reason {
            name: p.name.into(),
            n: p.n,
        })
        .collect()
}
fn dice_word(n: u8, kind: &str) -> String {
    let word = if n == 1 { "die" } else { "dice" };
    if kind.is_empty() {
        format!("{n} {word}")
    } else {
        format!("{n} {kind} {word}")
    }
}
/// Whole numbers stay whole, the rest shows one digit.
pub(in crate::gate) fn short(n: f32) -> String {
    if (n - n.round()).abs() < 0.05 {
        format!("{}", n.round() as i32)
    } else {
        format!("{n:.1}")
    }
}
/// A chance as every part of the interface shows it: never 100 while it can
/// fail and never 0 while it can work. A sum of many small chances may miss a
/// whole one by a hair.
pub(in crate::gate) fn hundredths(p: f32) -> u8 {
    const HAIR: f32 = 0.00001;
    let n = (p * 100.).round().clamp(0., 100.) as u8;
    match p {
        p if p < HAIR => 0,
        p if p > 1. - HAIR => 100,
        _ => n.clamp(1, 99),
    }
}
pub(in crate::gate) fn percent(p: f32) -> String {
    format!("{}%", hundredths(p))
}
fn line(parts: &[Reason], total: f32) -> String {
    let mut s = String::new();
    for p in parts {
        let sign = match (s.is_empty(), p.n < 0.) {
            (true, false) => "",
            (true, true) => "-",
            (false, false) => " + ",
            (false, true) => " - ",
        };
        s.push_str(sign);
        s.push_str(&format!("{} {}", p.name, short(p.n.abs())));
    }
    if !s.is_empty() {
        s.push_str(&format!(" = {}", short(total)));
    }
    s
}

/// A number before and after a change.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Change {
    pub before: Figure,
    pub after: Figure,
}
impl Change {
    pub fn differs(&self) -> bool {
        self.before.worth != self.after.worth
    }
    pub fn value(&self) -> String {
        format!("{} to {}", self.before.value(), self.after.value())
    }
}
