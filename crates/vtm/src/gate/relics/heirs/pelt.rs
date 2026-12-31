//! The Grey Pelt, the heirloom of Erik. Wound and be gone.
use super::*;

pub(super) const STORY: Story = Story {
    called: "The Grey Pelt",
    steps: [
        Card {
            cue: "When you wound a foe unarmed",
            result: "Walk up to 4 m at once",
            rule: "Wound a foe with claws, teeth or bare hands and you may walk up to 4 m at once.",
            price: "",
        },
        Card {
            cue: "When you wound a foe unarmed",
            result: "Walk up to 4 m, then attack it with 2 more dice",
            rule: "Wound a foe with claws, teeth or bare hands and you may walk up to 4 m at once. The \
            next time you attack a foe you walked away from you roll 2 more dice.",
            price: "",
        },
    ],
    deed: "end your turn 3 m away from the foe you wounded in it",
    needs: 3,
    grown: "You now roll 2 more dice against a foe you walked away from.",
};

pub(in crate::gate::relics) struct Pelt;
impl Part for Pelt {
    fn dice(&self, g: &Gate, a: &Aimed, d: &mut Dice) {
        if g.relic(a.who, Item::Pelt) && g.pelt_returns(a.who, a.to) {
            d.attack(STORY.called, 2);
        }
    }

    fn rolled(&self, g: &mut Gate, to: usize, k: Attack, alone: bool) {
        if !g.relic(HERO, Item::Pelt) {
            return;
        }
        let key = g.units[to].key;
        let single = alone
            && !g.rules.interrupt
            && g.rules.guard_step == 0
            && g.guard == Defense::None
            && g.rules.ambusher() != Some((HERO, true))
            && !g.hero().condition.powers.late
            && g.order.get(g.turn) == Some(&HERO)
            && !k.ranged()
            && (g.hero().attack_weapon().natural() || matches!(k, Attack::Bite | Attack::Feed(_)));
        let m = &mut g.units[HERO].condition.relics.heirs.pelt;
        m.left.retain(|&t| t != key);
        m.single = single.then_some(key);
    }

    fn settled(&self, g: &mut Gate, _: &Handle, b: &Blow) {
        if b.who != HERO || b.s.counter || !b.stays || b.s.lost == 0 || !g.relic(HERO, Item::Pelt) {
            return;
        }
        let key = g.units[b.to].key;
        let r = &mut g.units[HERO].condition.relics;
        if r.heirs.pelt.single.take() == Some(key) {
            r.heirs.pelt.wound = Some(key);
            r.styles.walk = g.round;
            g.remaining = g.remaining.max(4. * METRE);
        }
    }

    fn turn_over(&self, g: &mut Gate, i: usize, _: Turn) {
        if i >= g.team() {
            return;
        }
        let m = &mut g.units[i].condition.relics.heirs.pelt;
        m.single = None;
        let Some(key) = m.wound.take() else { return };
        let Some(foe) = g.units[g.team()..].iter().find(|u| u.key == key) else {
            return;
        };
        if distance(g.units[i].at, foe.at) >= 3. * METRE && g.relic(i, Item::Pelt) {
            if g.grown(Item::Pelt) && foe.alive() {
                let left = &mut g.units[i].condition.relics.heirs.pelt.left;
                if !left.contains(&key) {
                    left.push(key);
                }
            }
            g.deed_done(i, Item::Pelt);
        }
    }

    fn words(&self, g: &Gate, p: tactics::Plan, to: Option<usize>, out: &mut Vec<String>) {
        if matches!(p, tactics::Plan::Single(_))
            && g.relic(HERO, Item::Pelt)
            && to.is_some_and(|t| g.pelt_returns(HERO, t))
        {
            out.push("The Grey Pelt. Two extra dice against this foe.".into());
        }
    }
}

impl Gate {
    /// This hero has wounded that foe, walked away and not come back yet.
    pub(in crate::gate) fn pelt_returns(&self, i: usize, to: usize) -> bool {
        self.units[i]
            .condition
            .relics
            .heirs
            .pelt
            .left
            .contains(&self.units[to].key)
    }
    pub(in crate::gate) fn pelt_walk(&self) -> bool {
        self.hero().condition.relics.heirs.pelt.wound.is_some()
    }
}

/// What it remembers about one fighter until the fight ends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    single: Option<usize>,
    wound: Option<usize>,
    left: Vec<usize>,
}

impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, _round: u32, hero: bool) -> bool {
        self.empty()
            || hero
                && self.left.len() <= 256
                && self
                    .left
                    .iter()
                    .enumerate()
                    .all(|(i, k)| !self.left[..i].contains(k))
    }
}
