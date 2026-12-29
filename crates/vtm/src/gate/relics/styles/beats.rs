//! Ruby. The answer to a blow has a second beat.
use super::*;
use series::Step;
use tactics::Plan;

pub(super) const STYLE: Style = Style {
    name: "Two Beats",
    cue: "Your riposte wounds",
    results: &["One more strike at that foe", "The strike costs its turn"],
    rules: &[
        "A Riposte that wounds earns a strike at that foe when the round ends. It counts as a second action.",
        "If that strike wounds too, the foe loses its next turn. A named foe loses only one turn in a fight.",
    ],
};

pub(in crate::gate::relics) struct Beats;
impl Part for Beats {
    fn settled(&self, g: &mut Gate, _h: &Handle, b: &Blow) {
        if b.who >= g.team() || b.to < g.team() || b.s.counter || b.s.lost == 0 {
            return;
        }
        let foe = &g.units[b.to];
        let stands = foe.alive() && foe.engaged;
        let Some(stone) = g.stone(b.who, Family::Ruby).filter(|_| stands) else {
            return;
        };
        if b.by.is_some_and(ruby) {
            if g.costs_a_turn(b.who, b.to) {
                g.rob(b.to, "is struck twice");
            }
        } else if b.kind == Attack::Riposte && g.earn(b.who, stone, b.to, true) {
            let line = "One more strike when the round ends".into();
            g.relic_log(b.who, stone, Some(b.to), line);
        }
    }
    fn words(&self, g: &Gate, p: Plan, to: Option<usize>, out: &mut Vec<String>) {
        if g.stone(HERO, Family::Ruby).is_none() {
            return;
        }
        let due = g.rules.extra.and_then(|a| a.relic).is_some_and(ruby);
        if due {
            let strikes = p == Plan::Single(Attack::Strike);
            if strikes && to.is_some_and(|foe| g.costs_a_turn(HERO, foe)) {
                out.push(format!(
                    "{}: a wound costs this foe its next turn.",
                    STYLE.name
                ));
            }
        } else if ripostes(p) && g.may_earn(HERO) {
            out.push(format!(
                "{}: if the riposte wounds, you strike that foe once more when the round ends.",
                STYLE.name
            ));
        }
    }
}

fn ruby(stone: Item) -> bool {
    stone.cut().is_some_and(|c| c.family == Family::Ruby)
}
/// The plan has a riposte in it.
fn ripostes(p: Plan) -> bool {
    match p {
        Plan::Single(k) | Plan::Pair(_, k) => k == Attack::Riposte,
        Plan::Series(s) => {
            let riposte = |s: &Step| matches!(s, Step::Attack(Attack::Riposte, _));
            s.0.iter().flatten().any(riposte)
        }
        _ => false,
    }
}

impl Gate {
    /// A second wound takes this foe's next turn. Nobody loses one for a wound
    /// that a foe who has just stood up again pays with his blood.
    fn costs_a_turn(&self, i: usize, foe: usize) -> bool {
        self.whole(i, Family::Ruby) && self.may_rob(foe) && !self.units[foe].up_again(self.round)
    }
}

#[cfg(test)]
mod tests;
