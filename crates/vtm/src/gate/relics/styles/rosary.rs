//! One stone of each colour. No two prayers alike.
use super::*;

pub(in crate::gate) const STYLE: Style = Style {
    name: "Rosary",
    cue: "Another kind than last time",
    results: &["+2 dice"],
    rules: &[
        "One gem of each colour and no three alike: an attack of another kind than your last action rolls 2 more dice. The kinds are blows, shots, grips, tricks and full defense.",
    ],
};

/// What a change of kind is worth.
const DICE: i8 = 2;

/// The kinds of action the Rosary tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::gate) enum Manner {
    /// A strike of any weight, whatever part of the body it aims at.
    Blow,
    /// Everything fired or thrown.
    Shot,
    /// Holds, bites and what follows from them.
    Grip,
    /// Kicks, sweeps, feints and whatever else unbalances.
    Trick,
    /// A turn spent on guard.
    Guard,
}
impl Manner {
    pub(in crate::gate) fn of(kind: Attack) -> Self {
        use Attack::*;
        match kind {
            k if k.ranged() => Self::Shot,
            Hold | Clinch | Tackle | Crush | Bite | Feed(_) => Self::Grip,
            Kick | Sweep | Disarm => Self::Trick,
            _ => Self::Blow,
        }
    }
}

pub(in crate::gate::relics) struct Rosary;
impl Part for Rosary {
    fn dice(&self, g: &Gate, a: &Aimed, d: &mut Dice) {
        // A crush rolls nothing, and a volley waits for the foe's own turn.
        if matches!(a.kind, Attack::Crush | Attack::Suppress)
            || !g.colours(a.who).rosary()
            || !g.own_action(a.who)
        {
            return;
        }
        let last = g.units[a.who].condition.relics.styles.last;
        let before = a.now.manner.or(last);
        if before.is_some_and(|m| m != Manner::of(a.kind)) {
            d.attack(STYLE.name, DICE);
        }
    }
}

impl Gate {
    /// A turn of his own or a step of his plan, no strike that something gave.
    fn own_action(&self, i: usize) -> bool {
        let extra = self.rules_of(i).extra;
        extra.is_none_or(|a| a.forecast.is_some())
    }
    /// The hero in control has acted. His next attack looks back at it.
    pub(in crate::gate) fn note_manner(&mut self, m: Manner) {
        if self.round > 0 && self.own_action(HERO) && self.colours(HERO).rosary() {
            self.units[HERO].condition.relics.styles.last = Some(m);
        }
    }
}

#[cfg(test)]
mod tests;
