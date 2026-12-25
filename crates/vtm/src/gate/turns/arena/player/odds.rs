//! What the automatic player makes of the blows it could deal or take.
use super::*;
pub(super) use crate::gate::odds::blow;

/// A foe who can still act this round, and the blow to expect from it.
#[derive(Clone, Copy)]
pub(super) struct Threat {
    pub who: usize,
    pub kind: Attack,
    /// How likely this foe picks this hero.
    pub odds: f32,
}

impl Mind<'_> {
    /// The attack a foe seems ready to make, by the weapon in its hands.
    pub(super) fn habit_of(&self, i: usize) -> Attack {
        let g = self.g;
        let u = &g.units[i];
        if g.phase == Phase::React && g.current() == i {
            return g.maneuver();
        }
        if let Some(k) = g.ammo(i).and_then(|a| a.next(g.round)) {
            return k;
        }
        match u.attack_weapon() {
            Weapon::Longbow | Weapon::Crossbow if g.range(i) > 2. * METRE => Attack::Shot,
            _ => Attack::Strike,
        }
    }

    /// Foes who can still act and get to this hero, except `skip`, once the
    /// hero stands at `at`.
    pub(super) fn threats(&self, at: Pos, skip: Option<usize>) -> Vec<Threat> {
        let g = self.g;
        self.foes()
            .into_iter()
            .filter(|&i| Some(i) != skip && !g.units[i].acted)
            .filter(|&i| g.units[i].condition.dazed != g.round)
            .filter_map(|who| {
                let u = &g.units[who];
                let kind = self.habit_of(who);
                let reach = if kind.ranged() {
                    kind.range(u.attack_weapon()) * METRE
                } else if u.trudges() {
                    g.reach(who)
                } else {
                    g.reach(who) + u.f.movement() * METRE
                };
                let others = g.units[1..g.team()]
                    .iter()
                    .filter(|v| v.alive() && distance(v.at, u.at) <= reach)
                    .count();
                (distance(at, u.at) <= reach).then(|| Threat {
                    who,
                    kind,
                    odds: 1. / (1 + others) as f32,
                })
            })
            .collect()
    }

    /// Harm to expect from all these foes behind the same defence.
    pub(super) fn exposure(&self, threats: &[Threat], guard: Option<(Defense, u8)>) -> f32 {
        threats.iter().map(|&t| t.odds * self.harm(t, guard)).sum()
    }

    /// Expected harm from a foe's blow. A daze loses a whole turn, so it
    /// counts for two more boxes. `guard` is a defence and its place in a
    /// multiple action, zero for a full defence.
    pub(super) fn harm(&self, t: Threat, guard: Option<(Defense, u8)>) -> f32 {
        let g = self.g;
        let dice = guard.and_then(|(d, step)| self.defence(t.who, t.kind, d, step));
        let b = blow(
            g.offense(t.who, t.kind, HERO),
            g.profile(HERO),
            t.kind,
            dice,
        );
        b.harm + 2. * b.daze
    }

    /// The dice and difficulty of a legal defence.
    pub(super) fn defence(
        &self,
        who: usize,
        kind: Attack,
        d: Defense,
        step: u8,
    ) -> Option<(u8, u8)> {
        let g = self.g;
        let mut f = g.defense_profile(who, HERO, d, g.profile(HERO));
        f.mods.step = step;
        f.can_defend(d, kind, g.profile(who))
            .then(|| (f.defense_pool(d), f.defense_difficulty(d, kind)))
    }

    /// What losing this much health is worth, in foes. The last boxes cost
    /// most: one hero down ends the fight.
    pub(super) fn cost(&self, harm: f32) -> f32 {
        let f = self.g.hero().f;
        let r = harm / f32::from(f.health().saturating_sub(f.wounds).max(1));
        0.6 * r + 1.5 * r * r
    }

    /// What a full defence is worth. A long fight will not win itself, so
    /// waiting loses its charm.
    pub(super) fn shut(&self, harm: f32) -> f32 {
        -self.cost(harm) - 0.1 * (self.g.round as f32 - 10.).max(0.)
    }

    /// How dangerous a foe is to the party, about 1 for an ordinary one.
    pub(super) fn worth(&self, i: usize) -> f32 {
        let g = self.g;
        let u = &g.units[i];
        let harm = blow(
            g.offense(i, self.habit_of(i), HERO),
            g.profile(HERO),
            Attack::Strike,
            None,
        )
        .harm;
        let mut w = (0.6 + harm / 3.).min(1.8);
        if self.me.shared == Some(i) {
            w += 0.25;
        }
        if let Some(weak) = self.weakest()
            && distance(u.at, g.units[weak].at) <= g.reach(i) + 20.
        {
            w += 0.25;
        }
        w + self.bound_dead(i)
    }

    /// The hero closest to falling, when one is badly hurt.
    pub(super) fn weakest(&self) -> Option<usize> {
        let g = self.g;
        (0..g.team())
            .filter(|&i| g.units[i].alive() && g.units[i].f.wound_level() >= 3)
            .max_by_key(|&i| g.units[i].f.wound_level())
    }

    /// What the card of this blow foretells.
    pub(super) fn forecast(&self, to: usize, k: Attack, step: u8) -> crate::gate::odds::Blow {
        let g = self.g;
        let f = g.series_attack(k, to, step, false);
        blow(f, g.profile(to), k, self.raised(to, k))
    }

    /// How much this blow brings the end closer, in foes.
    pub(super) fn gain(&self, to: usize, k: Attack, step: u8) -> f32 {
        let g = self.g;
        let v = g.profile(to);
        let b = self.forecast(to, k, step);
        let left = v.health().saturating_sub(v.wounds).max(1);
        let share = if self.useless(to) {
            0.
        } else {
            g.past_guard(HERO, to, k).max(0.5)
        };
        // An elder who rose in this round only loses a little blood.
        if g.units[to].risen(g.round) {
            return 0.2 * self.worth(to) * share * b.harm.min(1.);
        }
        self.worth(to) * share * (b.harm / f32::from(left) + 0.5 * b.kill + 0.4 * b.daze)
    }

    /// A full defence is marked on the foe, with its dice in the forecast.
    fn raised(&self, to: usize, k: Attack) -> Option<(u8, u8)> {
        let g = self.g;
        let d = g.units[to].condition.full_guard?;
        let f = g.defending(HERO, to, d);
        (g.stance(to) == Some(marks::Stance::Guard) && f.can_defend(d, k, g.profile(HERO)))
            .then(|| (f.defense_pool(d), f.defense_difficulty(d, k)))
    }
}
