//! Emerald. Whoever stands beside a friend leaves no open side.
use super::*;
use series::Step;
use tactics::Plan;

pub(super) const STYLE: Style = Style {
    name: "Hedge",
    cue: "Ally within 3 m",
    results: &[
        "No dice for your open sides",
        "Your guard takes a blow for them",
    ],
    rules: &[
        "While an ally is within 3 m, nobody gains dice for your open side or theirs.",
        "While you hold a guard, one close blow a round aimed at an ally within 3 m meets it instead, if the foe can reach you.",
    ],
};

/// How close the friend has to stand.
const NEAR: f32 = 3. * METRE;

pub(in crate::gate::relics) struct Hedge;
impl Part for Hedge {
    fn meets(&self, g: &Gate, foe: usize, to: usize) -> Option<(usize, Item)> {
        let gap = |i: usize| distance(g.units[i].at, g.units[foe].at);
        (0..g.team())
            .filter(|&i| g.covers(i, to))
            .min_by(|&a, &b| gap(a).total_cmp(&gap(b)))
            .and_then(|i| Some((i, g.stone(i, Family::Emerald)?)))
    }
    fn words(&self, g: &Gate, p: Plan, _to: Option<usize>, out: &mut Vec<String>) {
        let guards = match p {
            Plan::Guard(_) | Plan::Pair(..) => true,
            Plan::Series(s) => s.0.iter().flatten().any(|s| matches!(s, Step::Guard(_))),
            _ => false,
        };
        if !guards || g.round == 0 || !g.whole(HERO, Family::Emerald) || g.has_met(HERO) {
            return;
        }
        let friends = (0..g.team())
            .filter(|&i| g.near(i, HERO))
            .map(|i| g.units[i].name())
            .collect::<Vec<_>>();
        if !friends.is_empty() {
            out.push(format!(
                "{}: this guard also takes one close blow a round for {}.",
                STYLE.name,
                friends.join(" or ")
            ));
        }
    }
}

impl Gate {
    /// This friend stands close enough. Mist and earth do not count.
    fn near(&self, i: usize, to: usize) -> bool {
        let (friend, u) = (&self.units[i], &self.units[to]);
        i != to
            && friend.alive()
            && friend.wild().shelter.is_none()
            && distance(friend.at, u.at) <= NEAR
    }
    /// Whose emeralds leave this hero no open side against `who`.
    pub(in crate::gate) fn hedged(&self, who: usize, to: usize) -> Option<usize> {
        if to >= self.team() {
            return None;
        }
        let friends = || (0..self.team()).filter(|&i| i != who && self.near(i, to));
        let wears = |i: usize| self.stone(i, Family::Emerald).is_some();
        if wears(to) {
            friends().next().map(|_| to)
        } else {
            friends().find(|&i| wears(i))
        }
    }
    /// One line a round when a blow loses its dice. It has to come before the
    /// roll, because the blow turns the hero round.
    pub(in crate::gate) fn tell_hedge(&mut self, who: usize, to: usize) {
        let u = &self.units[to];
        let dice = u.condition.flank(self.units[who].at, u.at);
        if dice == 0 || self.round == 0 {
            return;
        }
        let Some((i, stone)) = self
            .hedged(who, to)
            .filter(|&i| self.units[i].condition.relics.styles.told != self.round)
            .and_then(|i| Some((i, self.stone(i, Family::Emerald)?)))
        else {
            return;
        };
        let (side, lost) = if dice == 2 {
            ("back", "2 dice")
        } else {
            ("side", "1 die")
        };
        let cover = if i == to {
            format!("No open {side}")
        } else {
            format!("Covers the {side} of {}", self.units[to].name())
        };
        self.units[i].condition.relics.styles.told = self.round;
        let line = format!("{cover}. This blow gets {lost} fewer.");
        self.relic_log(i, stone, Some(who), line);
    }

    /// His guard has met a blow for somebody in this round.
    fn has_met(&self, i: usize) -> bool {
        self.units[i].condition.relics.styles.met == self.round
    }
    /// This companion holds a guard that may answer for his neighbour. Whether
    /// it can answer this very blow is asked when he is in control.
    fn covers(&self, i: usize, to: usize) -> bool {
        self.whole(i, Family::Emerald)
            && self.near(i, to)
            && !self.has_met(i)
            && i.checked_sub(1)
                .and_then(|n| self.turns.get(n))
                .is_some_and(|t| t.guard != Defense::None)
            && self.units[i].condition.dazed < self.round
    }
    /// He has met it. That was his one blow for a neighbour in this round.
    pub(in crate::gate::relics) fn note_met(&mut self, i: usize) {
        self.units[i].condition.relics.styles.met = self.round;
    }
}

#[cfg(test)]
mod tests;
