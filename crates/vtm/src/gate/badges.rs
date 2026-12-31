//! Derive HUD effects from the owner’s current turn and character sheet.
//! No second timer or list survives an end of turn, a handoff, or a load.
use super::{canvas::*, vitae::Power, *};
mod lasts;
mod list;
#[cfg(test)]
pub(super) mod tests;
mod worn;
pub(super) use lasts::Lasts;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    Active,
    Passive,
    Ready,
}

/// This badge prints its number inside the sentence, see `explain`.
const STRIDE: &str = "Long stride";
/// These two have their words from the rules of frenzy, see `badge_words`.
const HUNGRY: &str = "Hungry";
const RAGE: &str = "bloodRageIcon";

#[derive(Clone, Copy)]
pub(super) struct Badge {
    pub(super) icon: &'static str,
    pub(super) title: &'static str,
    detail: &'static str,
    /// Whom the detail is about. The name takes the place of `{}` in it.
    whom: Option<usize>,
    pub(super) rank: u8,
    state: State,
    pub(super) lasts: Lasts,
}

impl Badge {
    /// Something that is at work now.
    fn new(icon: &'static str, title: &'static str, detail: &'static str) -> Self {
        Self {
            icon,
            title,
            detail,
            whom: None,
            rank: 0,
            state: State::Active,
            lasts: Lasts::Unsaid,
        }
    }
    /// How strong it is, or how many are left.
    fn number(self, rank: u8) -> Self {
        Self { rank, ..self }
    }
    fn until(self, lasts: Lasts) -> Self {
        Self { lasts, ..self }
    }
    fn about(self, who: usize) -> Self {
        Self {
            whom: Some(who),
            ..self
        }
    }
    /// A trait of its owner that is always there.
    fn passive(self) -> Self {
        Self {
            state: State::Passive,
            ..self
        }
    }
    /// Paid for, but something stands in its way.
    fn waiting(self) -> Self {
        Self {
            state: State::Ready,
            ..self
        }
    }
    pub(super) fn active(self) -> bool {
        self.state == State::Active
    }
    pub(super) fn label(self) -> String {
        if self.rank > 0 {
            format!("{}  {}", self.title, self.rank)
        } else {
            self.title.into()
        }
    }
    pub(super) fn explain(self, u: &Unit) -> String {
        use discipline::Art::*;
        if self.title == STRIDE {
            return format!("+{} m on the next move", self.rank);
        }
        let m = &u.condition.powers.magic;
        if let Some((source, _)) = m.awe
            && self.title == Awe.label()
        {
            return format!("-2 attack dice vs {}", source.name());
        }
        if let Some(v) = m.influence
            && self.title == v.art.label()
        {
            return match v.art {
                Summon => format!("Drawn toward {}", v.source.name()),
                Charm => "Stands down until hurt or released".into(),
                _ if v.strength >= 3 => "Cowers on the next action".into(),
                _ if v.strength == 1 => "-1 attack die".into(),
                _ => format!("-{} attack dice", v.strength),
            };
        }
        self.detail.into()
    }

    pub(super) fn state_text(self) -> &'static str {
        match self.state {
            State::Active => "Active",
            State::Passive => "Passive",
            State::Ready => "Inactive",
        }
    }
}

/// One lasting effect in finished words, for the new screen.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Effect {
    pub icon: &'static str,
    pub label: String,
    pub text: String,
    pub state: &'static str,
    pub rank: u8,
    pub active: bool,
    pub lasts: Lasts,
}

impl Gate {
    /// Everything that lasts on one fighter, active things first.
    pub(super) fn effects(&self, i: usize) -> Vec<Effect> {
        let told = |b: Badge| Effect {
            icon: b.icon,
            label: b.label(),
            text: self.badge_words(i, b),
            state: b.state_text(),
            rank: b.rank,
            active: b.state == State::Active,
            lasts: b.lasts,
        };
        self.buffs(i).into_iter().map(told).collect()
    }
    /// What a badge says about its owner. The struggle with the Beast has a
    /// story that changes with every turn.
    pub(super) fn badge_words(&self, i: usize, b: Badge) -> String {
        let story = || self.beast_mark(i).filter(|m| m.0 == b.title);
        let told = if b.title == HUNGRY {
            self.hunger_words(i)
        } else if b.icon == RAGE {
            story().map(|m| m.1)
        } else {
            None
        };
        let text = told.unwrap_or_else(|| b.explain(&self.units[i]));
        match b.whom {
            Some(n) => text.replace("{}", &self.log_name(n)),
            None => text,
        }
    }
    /// The same words and how long it lasts, for places with a single line.
    pub(super) fn badge_line(&self, i: usize, b: Badge) -> String {
        b.lasts.after(&self.badge_words(i, b))
    }
    // Use the same live list for the initiative rail, target tooltip and plate.
    // The effect just applied by the party takes precedence over an enemy stance.
    pub(super) fn foe_effects(&self, i: usize) -> Vec<Badge> {
        if i < self.team() {
            return Vec::new();
        }
        let mut list = self.buffs(i);
        list.retain(|b| b.state == State::Active);
        list
    }

    /// The count tile owns the overflow, so narrow UI cannot lose an
    /// active effect. Badges are information only, never action bindings.
    pub(super) fn buff_row(
        &self,
        c: &mut Canvas,
        who: usize,
        [left, top, cols, rows]: Box2,
        side: i32,
    ) {
        let buffs = self.buffs(who);
        let capacity = (cols * rows) as usize;
        for (k, b) in buffs.iter().enumerate().take(capacity) {
            let x = left + (k as i32 % cols) * side;
            let y = top + (k as i32 / cols) * side;
            let r = [x, y, side, side];
            let hot = c.zone(r, Action::Block);
            let tint = match b.state {
                State::Active => MINT,
                State::Passive => SILVER,
                State::Ready => DIM,
            };
            let border = if hot {
                IVORY
            } else if b.state == State::Active {
                MINT
            } else {
                RIM
            };
            let inner = [x + 1, y + 1, side - 2, side - 2];
            c.rect(inner, if hot { 0xff382736 } else { 0xef0c0b10 });
            c.border(inner, border);
            if k + 1 == capacity && buffs.len() > capacity {
                c.center(
                    x + side / 2,
                    y + side / 2 + 4,
                    &format!("+{}", buffs.len() - k),
                    IVORY,
                    SMALL,
                );
                if hot {
                    c.tooltip(
                        r,
                        self.units[who].name(),
                        buffs[k..]
                            .iter()
                            .map(|b| format!("{}  /  {}", b.label(), b.state_text()))
                            .collect(),
                    );
                }
            } else {
                let value = if b.state == State::Ready { 0.52 } else { 1.3 };
                c.emblem(b.icon, [x + 2, y + 2, side - 4, side - 4], value, tint);
                if b.state == State::Active {
                    c.diamond(x + side - 4, y + side - 4, 4, INK);
                    c.diamond(x + side - 4, y + side - 4, 3, MINT);
                }
                if hot {
                    c.tooltip(
                        r,
                        b.label(),
                        vec![
                            format!("{}  /  {}", self.units[who].name(), b.state_text()),
                            self.badge_line(who, *b),
                        ],
                    );
                }
            }
        }
    }
}
