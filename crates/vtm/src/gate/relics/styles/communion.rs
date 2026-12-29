//! Bloodstone. The hungrier, the bolder.
use super::*;

#[cfg(test)]
mod tests;

pub(super) const STYLE: Style = Style {
    name: "Communion",
    cue: "Half health or worse",
    results: &[
        "Bite without holding your target first",
        "Wounds take no dice from your attacks",
    ],
    rules: &[
        "At half health or worse a vampire can bite without holding the target first.",
        "At half health or worse wounds take no dice from your attacks.",
    ],
};

pub(in crate::gate::relics) struct Communion;
impl Part for Communion {
    fn rolled(&self, g: &mut Gate, to: usize, kind: Attack, _alone: bool) {
        let Some(stone) = g.stone(HERO, Family::Bloodstone) else {
            return;
        };
        if kind != Attack::Crush && g.bloodstone_numb(HERO) && g.profile(HERO).penalty() > 0 {
            let line = "Wounds take no dice from the attack".into();
            g.relic_log(HERO, stone, Some(to), line);
        }
        if !matches!(kind, Attack::Bite | Attack::Feed(_)) || g.bite_won(to) {
            return;
        }
        g.relic_log(HERO, stone, Some(to), "Bites without a hold".into());
        let lands = |e: &tactics::Effect| {
            (e.who, e.to) == (HERO, to) && e.kind == kind && e.s.connected && !e.s.counter
        };
        if g.rules.effects.last().is_some_and(lands) {
            // The teeth are in. Drinking needs that mark, now or in the next turn.
            let c = &mut g.units[HERO].condition;
            c.bite_foe = Some(to);
            c.bite = g.round + 1;
        }
    }
}

impl Gate {
    fn hungry(&self, i: usize) -> bool {
        let f = &self.units[i].f;
        2 * f.wounds >= f.health()
    }
    /// A vampire with three bloodstones bites without a hold while he is hurt.
    pub(in crate::gate) fn communes(&self, i: usize) -> bool {
        self.units[i].f.vampire && self.hungry(i) && self.stone(i, Family::Bloodstone).is_some()
    }
    /// With five of them wounds take nothing from his attacks.
    fn bloodstone_numb(&self, i: usize) -> bool {
        i < self.team() && self.hungry(i) && self.whole(i, Family::Bloodstone)
    }
    /// For attacks alone. Defence and movement feel the wounds as ever.
    pub(in crate::gate) fn numbed(&self, i: usize, f: &mut Fighter) {
        f.mods.ignore_pain |= self.bloodstone_numb(i);
    }
}
