//! Disciplines. Each hero knows only a few of these, so the first ones left
//! are that hero's favourites.
use super::*;
use discipline::Art::{self, *};

const FAVOURITES: [Power; 19] = [
    Power::Potence,
    Power::Celerity,
    Power::Hordes,
    Power::Art(Whisper),
    Power::Art(Awe),
    Power::Art(Flame),
    Power::Soul,
    Power::Art(Touch),
    Power::Art(Gaze),
    Power::Art(Charm),
    Power::Art(Call),
    Power::Art(Majesty),
    Power::Art(Seal),
    Power::Art(Decay),
    Power::Art(Mask),
    Power::Art(Meld),
    Power::Art(Vanish),
    Power::Feral,
    Power::Strength,
];

/// Whom a power is for.
enum Use {
    Never,
    Now,
    On(usize),
}

impl Mind<'_> {
    pub(super) fn fresh(&self, p: Power) -> bool {
        !self.me.tried.contains(&p)
    }

    fn learned(&self, p: Power) -> bool {
        let c = &self.g.campaign;
        match p {
            Power::Potence => self.g.hero().f.potence > 0,
            Power::Celerity => self.g.hero().f.celerity > 0,
            Power::Hordes => c.necromancer(),
            Power::Soul => c.insight(c.party.lead) >= 2,
            Power::Feral => c.has_dots(training::PROTEAN) >= 2,
            Power::Art(a) => a.learned(c),
            _ => c.vitae().is_some(),
        }
    }

    pub(super) fn power(&self) -> Option<Input> {
        let g = self.g;
        if !self.chance(Ask::Power, self.t.power) || g.rules.grip.is_some() {
            return None;
        }
        let spare = self.blood() > self.t.reserve;
        FAVOURITES
            .into_iter()
            .filter(|&p| self.learned(p))
            .take(self.t.known)
            .filter(|&p| self.fresh(p) && (spare || !p.costs_blood()))
            .find_map(|p| {
                let to = match self.fits(p) {
                    Use::Never => return None,
                    Use::Now => None,
                    Use::On(i) => Some(i),
                };
                // Another target has to be selected before the card is lit.
                let other = to.is_some() && to != g.target;
                (other || g.usable(Action::Blood(p))).then_some(Input::Blood(to, p))
            })
    }

    /// Whether this is the moment for a power.
    fn fits(&self, p: Power) -> Use {
        let g = self.g;
        let foes = self.foes();
        let crowd = |m| g.visible_foes(self.h, m);
        let minds = |m| {
            crowd(m)
                .into_iter()
                .filter(|&i| g.units[i].has_mind())
                .count()
        };
        let Some(mark) = self.mark() else {
            return Use::Never;
        };
        let clear = |i: usize| g.map.sight(self.h, g.hero().at, g.units[i].at);
        let k = g.primary();
        let fight = self.in_reach(mark, k) || !k.ranged() && self.near_enough(mark, k);
        let hard = foes.len() > g.team() || foes.iter().any(|&i| g.units[i].unyielding());
        let when = |b: bool| if b { Use::Now } else { Use::Never };
        let on = |i: usize, b: bool| {
            if b && clear(i) {
                Use::On(i)
            } else {
                Use::Never
            }
        };
        match p {
            Power::Potence => when(fight && !k.ranged() && self.boxes(mark) >= 3),
            Power::Celerity => when(fight && (hard || foes.len() > 1 || self.boxes(mark) >= 5)),
            Power::Strength => when(fight && hard && g.round <= 2 && !k.ranged()),
            Power::Feral => when(fight && g.hero().attack_weapon() == Weapon::Unarmed),
            Power::Hordes => when(g.visible_remains(self.h)),
            // The currently selected foe may be different. Check the intended
            // target before committing the click to switch and cast.
            Power::Soul => on(
                mark,
                fight && !g.units[mark].condition.powers.read && !g.hero().condition.powers.scanned,
            ),
            Power::Art(Whisper) => on(
                mark,
                fight && !g.units[mark].already_commanded(g.round) && !g.hero().wild().whispered,
            ),
            Power::Art(Touch) => on(
                mark,
                fight && !g.hero().thought().read && g.units[mark].thought().memory == 0,
            ),
            Power::Art(Awe) => when(minds(10.) >= 2),
            Power::Art(Majesty) => when(minds(10.) >= 3),
            Power::Art(Flame) => on(mark, !fight),
            Power::Art(a @ (Gaze | Charm)) => match self.dangerous(a) {
                Some(i) => on(i, true),
                None => Use::Never,
            },
            Power::Art(Call) => when(crowd(10.).len() >= 3),
            Power::Art(Decay) => on(mark, fight && g.range(mark) <= 2. * METRE),
            Power::Art(a @ (Mask | Seal)) => when(
                !self.threats(g.hero().at, None).is_empty()
                    && (a == Mask || g.visible_remains(self.h)),
            ),
            Power::Art(Meld | Vanish) => when(self.badly_hurt() && !crowd(10.).is_empty()),
            _ => Use::Never,
        }
    }

    /// Health boxes left, as the bar over a foe shows them.
    pub(super) fn boxes(&self, i: usize) -> u8 {
        let f = self.g.units[i].f;
        f.health().saturating_sub(f.wounds)
    }

    /// A strong foe to hold off while the party deals with the others.
    fn dangerous(&self, a: Art) -> Option<usize> {
        let g = self.g;
        let foes = self.foes();
        if foes.len() < 2 {
            return None;
        }
        foes.into_iter()
            .filter(|&i| {
                let u = &g.units[i];
                u.has_mind()
                    && !u.unyielding()
                    && u.condition.powers.magic.influence.is_none()
                    && (a != Charm || !u.condition.powers.magic.defiant)
                    && self.boxes(i) >= 5
                    && g.range(i) <= 10. * METRE
                    && Some(i) != self.me.shared
            })
            // Only the best players know the dice. The rest go by size.
            .max_by_key(|&i| {
                let f = g.units[i].f;
                if self.t.weighs {
                    f.attack_pool(Attack::Strike)
                } else {
                    f.health()
                }
            })
    }
}
