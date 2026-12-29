//! Pink's Jacket, his heirloom. It shoots past a friend, and once he is gone it
//! takes a blow for one.
use super::*;

pub(super) const STORY: Story = Story {
    called: "Pink's Jacket",
    steps: [
        Card {
            cue: "When you shoot past an ally",
            result: "2 more dice, and that ally defends with 1 die fewer",
            rule: "Shoot past an ally who stands within 2 m of you and nearer to the foe: 2 more dice.",
            price: "That ally defends with 1 die fewer until your next turn.",
        },
        Card {
            cue: "When you shoot past an ally",
            result: "2 more dice. An ally takes the first blow meant for you",
            rule: "Shoot past an ally who stands within 2 m of you and nearer to the foe: 2 more dice. \
            Once a fight the nearest ally within 2 m takes the first blow meant for you.",
            price: "That ally defends with 1 die fewer until your next turn.",
        },
    ],
    deed: "win a fight in which an ally was wounded and Pink was not",
    needs: 3,
    grown: "Once a fight the nearest ally now takes the first blow meant for you.",
};
/// For whoever wears it once Pink is gone. It gives instead of taking, and there
/// is nothing left to learn and nothing to pay.
pub(super) const SECOND_FACE: Card = Card {
    cue: "When a foe strikes at an ally",
    result: "Once a fight you take that blow",
    rule: "Once a fight you take a blow meant for an ally within 2 m.",
    price: "",
};

pub(in crate::gate::relics) struct Jacket;
impl Part for Jacket {
    fn dice(&self, g: &Gate, a: &Aimed, d: &mut Dice) {
        if g.shoot_past(a.who, a.to, a.kind).is_some() {
            d.attack(STORY.called, 2);
        }
    }

    fn rolled(&self, g: &mut Gate, to: usize, k: Attack, _: bool) {
        if let Some(i) = g.shoot_past(HERO, to, k) {
            g.units[i].condition.relics.heirs.jacket.exposed = Some(g.called(HERO));
            g.log(format!(
                "Pink's Jacket. {} defends with one die fewer until Pink acts.",
                g.log_name(i)
            ));
        }
    }

    fn begins(&self, g: &mut Gate, i: usize) {
        if i >= g.team() {
            return;
        }
        let p = g.called(i);
        let team = g.team();
        for u in &mut g.units[..team] {
            let m = &mut u.condition.relics.heirs.jacket;
            if m.exposed == Some(p) {
                m.exposed = None;
            }
        }
    }

    fn settled(&self, g: &mut Gate, _: &Handle, b: &Blow) {
        if b.victim() < g.team()
            && b.s.lost > 0
            && b.stays
            && (0..g.team()).any(|i| g.relic(i, Item::Jacket))
        {
            g.units[b.victim()].condition.relics.heirs.jacket.wounded = true;
        }
    }

    fn over(&self, g: &mut Gate) {
        for i in 0..g.team() {
            if g.relic(i, Item::Jacket)
                && !g.units[i].condition.relics.heirs.jacket.wounded
                && g.units[..g.team()]
                    .iter()
                    .any(|u| u.condition.relics.heirs.jacket.wounded)
            {
                g.deed_done(i, Item::Jacket);
            }
        }
    }

    fn meets(&self, g: &Gate, foe: usize, to: usize) -> Option<(usize, Item)> {
        Some((g.jacket_guard(foe, to)?, Item::Jacket))
    }

    fn words(&self, g: &Gate, p: tactics::Plan, to: Option<usize>, out: &mut Vec<String>) {
        if let (tactics::Plan::Single(k), Some(t)) = (p, to)
            && let Some(i) = g.shoot_past(HERO, t, k)
        {
            let name = g.log_name(i);
            out.push(format!(
                "Past {name}. +2 dice. {name} defends with one die fewer."
            ));
        }
    }
}

impl Gate {
    fn shoot_past(&self, i: usize, to: usize, k: Attack) -> Option<usize> {
        if !self.relic(i, Item::Jacket)
            || self.campaign.turned(Item::Jacket)
            || k.strafing()
            || !(k.bow() || k.fire().is_some() || k == Attack::Throw)
            || k == Attack::Suppress
        {
            return None;
        }
        let from = self.units[i].at;
        let at = self.units[to].at;
        (0..self.team())
            .filter(|&j| {
                j != i
                    && self.units[j].alive()
                    && distance(from, self.units[j].at) <= 2. * METRE
                    && distance(at, self.units[j].at) < distance(at, from)
            })
            .min_by(|&a, &b| {
                distance(from, self.units[a].at).total_cmp(&distance(from, self.units[b].at))
            })
    }
    pub(in crate::gate) fn jacket_guard(&self, foe: usize, to: usize) -> Option<usize> {
        if self.units[foe].condition.boss.portent.is_some() || to >= self.team() {
            return None;
        }
        let lends = self.campaign.turned(Item::Jacket);
        let ready = |i: usize| {
            self.relic(i, Item::Jacket) && !self.units[i].condition.relics.heirs.jacket.met
        };
        if !lends && (!self.grown(Item::Jacket) || !ready(to)) {
            return None;
        }
        let at = self.units[to].at;
        (0..self.team())
            .filter(|&i| {
                let u = &self.units[i];
                i != to
                    && (!lends || ready(i))
                    && u.alive()
                    && u.f.health().saturating_sub(u.f.wounds) > 2
                    && !u.condition.prone
                    && !u.condition.grounded(self.round)
                    && self.rules_of(i).grip.is_none()
                    && distance(u.at, at) <= 2. * METRE
            })
            .min_by(|&a, &b| {
                distance(at, self.units[a].at).total_cmp(&distance(at, self.units[b].at))
            })
    }
    pub(in crate::gate) fn lent_jacket(&mut self, original: usize) {
        let i = if self.campaign.turned(Item::Jacket) {
            HERO
        } else {
            original
        };
        self.units[i].condition.relics.heirs.jacket.met = true;
    }
    pub(in crate::gate) fn jacket_penalty(&self, i: usize) -> bool {
        self.units[i]
            .condition
            .relics
            .heirs
            .jacket
            .exposed
            .is_some()
    }
}

/// What it remembers about one fighter until the fight ends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    exposed: Option<Person>,
    wounded: bool,
    met: bool,
}

impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, _round: u32, hero: bool) -> bool {
        self.empty() || hero && self.exposed.is_none_or(|p| p == Person::Pink)
    }
}
