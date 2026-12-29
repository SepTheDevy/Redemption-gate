//! Diamond. Patience is stored.
use super::*;
use tactics::Plan;

#[cfg(test)]
mod tests;

pub(super) const STYLE: Style = Style {
    name: "Vigil",
    cue: "Turn spent on guard",
    results: &[
        "+1 die on your next attack, up to 2",
        "With 2 stored, called shots cost no difficulty",
    ],
    rules: &[
        "A turn spent on guard stores a die for your next attack, up to two. A fall or a hold loses them.",
        "With two dice stored a called shot costs no extra difficulty.",
    ],
};

/// At most this many dice wait for the next attack.
pub(super) const STORE: u8 = 2;

pub(in crate::gate::relics) struct Vigil;
impl Part for Vigil {
    fn dice(&self, g: &Gate, a: &Aimed, d: &mut Dice) {
        let n = g.units[a.who].condition.relics.styles.dice;
        // Only the first attack of a plan has them.
        if n == 0
            || a.kind == Attack::Crush
            || a.now.used.attacked()
            || g.stone(a.who, Family::Diamond).is_none()
        {
            return;
        }
        d.attack(STYLE.name, n as i8);
        if n == STORE && g.whole(a.who, Family::Diamond) {
            d.precise();
        }
    }
    /// Hit or miss, the dice are gone.
    fn rolled(&self, g: &mut Gate, to: usize, kind: Attack, _alone: bool) {
        if kind == Attack::Crush {
            return;
        }
        let n = std::mem::take(&mut g.units[HERO].condition.relics.styles.dice);
        if n > 0
            && let Some(stone) = g.stone(HERO, Family::Diamond)
        {
            let line = match n {
                1 => "The stored die goes into the attack".into(),
                n => format!("The {n} stored dice go into the attack"),
            };
            g.relic_log(HERO, stone, Some(to), line);
        }
    }
    fn guards(&self, g: &mut Gate) {
        let Some(stone) = g.whole_guard() else {
            return;
        };
        let n = &mut g.units[HERO].condition.relics.styles.dice;
        if g.rules.guard_step == 0 && *n < STORE {
            *n += 1;
            let line = match *n {
                1 => "1 die stored for the next attack".into(),
                n => format!("{n} dice stored for the next attack"),
            };
            g.relic_log(HERO, stone, None, line);
        }
    }
    fn words(&self, g: &Gate, p: Plan, _to: Option<usize>, out: &mut Vec<String>) {
        let full = match p {
            Plan::Guard(_) => true,
            Plan::Series(s) => s.full_defense(),
            _ => false,
        };
        if full && g.whole_guard().is_some() {
            out.push(
                match g.hero().condition.relics.styles.dice {
                    0 => "Stores a die for your next attack.",
                    1 => "Stores a second die for your next attack.",
                    _ => "2 dice already wait for your next attack.",
                }
                .into(),
            );
        }
    }
}

impl Gate {
    /// A guard taken now is the whole turn of the hero in control, and his
    /// stones remember it. The late action of Celerity and a turn that was
    /// given back do not count.
    fn whole_guard(&self) -> Option<Item> {
        let c = &self.hero().condition;
        if self.round == 0
            || c.powers.late
            || c.relics.kept == self.round
            || self.rules.extra.is_some()
        {
            return None;
        }
        self.stone(HERO, Family::Diamond)
    }
    /// A fall or a hold takes the stored dice away.
    pub(in crate::gate) fn unsettle(&mut self, i: usize, why: &str) {
        if i < self.team() && std::mem::take(&mut self.units[i].condition.relics.styles.dice) > 0 {
            let stone = self.stone(i, Family::Diamond).unwrap_or(Item::Sextant);
            self.relic_log(i, stone, None, why.into());
        }
    }
}
