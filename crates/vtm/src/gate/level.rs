//! How well the enemies fight. A choice of the player that never touches the sheets.
use super::{Campaign, Gate};
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Level {
    Story,
    #[default]
    Standard,
    Ruthless,
}
impl Level {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Story => "Story",
            Self::Standard => "Standard",
            Self::Ruthless => "Ruthless",
        }
    }
    /// Playtests name their level on the command line.
    pub fn named(name: &str) -> Option<Self> {
        [Self::Story, Self::Standard, Self::Ruthless]
            .into_iter()
            .find(|l| l.name().eq_ignore_ascii_case(name))
    }
    pub const fn hint(self) -> &'static str {
        match self {
            Self::Story => {
                "Foes make mistakes, pause after a hit, spare the badly hurt and give up early."
            }
            Self::Standard => "Foes pick good moves, work together and know when to run.",
            Self::Ruthless => {
                "Foes focus on one hero, call for help against a large party and may return."
            }
        }
    }
    /// The row in the settings.
    pub fn row(self) -> &'static str {
        match self {
            Self::Story => "Enemies    Story",
            Self::Standard => "Enemies    Standard",
            Self::Ruthless => "Enemies    Ruthless",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Story => Self::Standard,
            Self::Standard => Self::Ruthless,
            Self::Ruthless => Self::Story,
        }
    }
    /// Saves name the level only when it is not the usual one.
    pub fn standard(&self) -> bool {
        *self == Self::Standard
    }
}

/// What the level changes in how enemies think. Nobody gets a trait, a die or
/// a health box for it.
impl Level {
    /// How close to its best move an enemy stays. `usual` is what its kind
    /// does.
    pub fn temper(self, usual: f32) -> f32 {
        match self {
            Self::Story => usual * 0.55,
            Self::Standard => usual,
            Self::Ruthless => 1. - (1. - usual) * 0.25,
        }
    }
    /// How many heroes of a company get an attacker each before the others
    /// need an opening.
    pub fn front(self, heroes: usize) -> usize {
        match self {
            Self::Story => heroes / 4,
            Self::Standard => heroes / 2,
            Self::Ruthless => heroes,
        }
    }
    /// How many press the attack at once. The rest wait for their turn. It is
    /// one fewer against a hero who has nobody to break a hold or to step in.
    pub fn crowd(self, alone: bool) -> usize {
        let most = match self {
            Self::Story => 1,
            Self::Standard => 2,
            Self::Ruthless => 3,
        };
        (most - usize::from(alone)).max(1)
    }
    /// The first round in which they use the powers they usually keep back.
    pub fn patience(self) -> u32 {
        match self {
            Self::Story => 3,
            Self::Standard => 2,
            Self::Ruthless => 1,
        }
    }
    /// What it takes to break an enemy that usually bears this much.
    pub fn resolve(self, limit: u8) -> u8 {
        match self {
            Self::Story => limit.saturating_sub(1).max(2),
            Self::Standard => limit,
            Self::Ruthless => limit + 1,
        }
    }
    /// Beyond rushing in, holding a line and falling back.
    pub fn schemes(self) -> bool {
        self != Self::Story
    }
    /// How much more a hold by one and a blow by the next is worth to them.
    pub fn teamwork(self) -> f32 {
        if self == Self::Ruthless { 1.3 } else { 1. }
    }
    /// They all turn on the same hero, and first of all on one about to fall.
    pub fn hounds(self) -> bool {
        self == Self::Ruthless
    }
    /// Whoever landed a blow or used a power holds back for a round.
    pub fn rests(self) -> bool {
        self == Self::Story
    }
    /// Nobody goes for a badly hurt hero while another one is there.
    fn spares(self) -> bool {
        self == Self::Story
    }
    /// Whoever ran and got its breath back comes for a second round.
    pub fn returns(self) -> bool {
        self == Self::Ruthless
    }
}
impl Gate {
    /// Tactical responses to a large party in this fight. Count only those
    /// the guard can actually contend with. A scout and three companions
    /// waiting down the corridor do not make a charge.
    pub(super) fn under_pressure(&self, who: usize) -> bool {
        if self.team() < 3 || !self.lavish() {
            return false;
        }
        let u = &self.units[who];
        if !u.speaks() || u.condition.nerve.adrift || u.condition.blinded > 0 {
            return false;
        }
        let nearby = (0..self.team())
            .filter(|&i| {
                let v = &self.units[i];
                v.alive()
                    && v.wild().shelter.is_none()
                    && !v.thought().shelter()
                    && super::distance(u.at, v.at) <= 12. * super::METRE
                    && self.lane(who, i).is_none_or(|l| l.foe < 4)
            })
            .count();
        let group = self.duty(who).map_or(0, |d| usize::from(d.strong));
        nearby >= 3 && nearby > group && self.standing().take(nearby).count() < nearby
    }

    /// Does a hero fight here without friends?
    pub(super) fn alone(&self) -> bool {
        self.team() == 1
    }
    /// How many of them may press the attack at once in this fight.
    pub(super) fn crowd(&self) -> usize {
        // The revenant patrol is fought alone, before Christof has either
        // powers or a companion to interrupt a hold. Keep the Ruthless choice
        // of attack, but make the others wait for an opening in this street.
        if self.alone() && self.campaign.journey.room == super::prague::Room::Patrol {
            1
        } else {
            self.level().crowd(self.alone())
        }
    }
    /// Is it time for the powers they usually keep back?
    pub(super) fn settled(&self) -> bool {
        let wait = self.level().patience();
        let least = if self.first_steps() { 2 } else { 1 };
        self.round >= wait.max(least)
    }
    /// Do they pay for speed and hard skin before they are hurt?
    pub(super) fn lavish(&self) -> bool {
        self.level() == Level::Ruthless && !self.first_steps()
    }
    /// How close to its best move this enemy stays, and never less careful
    /// than `least` before the level counts.
    pub(super) fn temper(&self, who: usize, least: f32) -> f32 {
        self.level().temper(self.units[who].temper().max(least))
    }
    /// Is this hero too badly hurt for them to go on?
    pub(super) fn spared(&self, t: usize) -> bool {
        self.level().spares() && self.units[t].f.wound_level() >= 4
    }
    /// How well the enemies of the running campaign fight.
    pub(super) fn level(&self) -> Level {
        self.campaign.level
    }
    /// What the settings show. The front door only chooses for the next new game.
    pub(super) fn shown_level(&self) -> Level {
        if self.startup {
            self.settings.level
        } else {
            self.level()
        }
    }
    pub(super) fn toggle_level(&mut self) {
        self.choose_level(self.shown_level().next());
    }
    pub(super) fn choose_level(&mut self, next: Level) {
        self.settings.level = next;
        if !self.startup {
            self.campaign.level = next;
            // Neither a retry nor leaving in the middle of a fight may bring
            // the old choice back.
            let file = self.saves.as_ref().map(|dir| dir.join("autosave.json"));
            let file = file.filter(|f| Campaign::read(f).is_ok_and(|c| c == self.checkpoint));
            self.checkpoint.level = next;
            if let Some(Err(e)) = file.map(|f| self.checkpoint.save(&f)) {
                self.message(format!("Save failed. {e}"));
            }
        }
        log::info!("Enemy level {}", next.name());
        self.save_interface();
    }
}

#[cfg(test)]
mod tests;
