//! Warden's fists stop a foe on its way to a friend. Also what a foe makes of
//! them and of the Wrestler's knot when it looks for a target.
use super::*;
use choice::Why;
use scorer::Quarry;

const NEAR: f32 = 2. * METRE;
/// How finely the way of a foe is looked at.
const FEEL: f32 = 0.25 * METRE;

impl Gate {
    /// This hero stands free and wears the fists.
    fn watches(&self, i: usize) -> bool {
        let (u, round) = (&self.units[i], self.round);
        let c = &u.condition;
        self.relic(i, Item::Warden)
            && self.rules_of(i).grip.is_none()
            && !u.hostile().bound()
            && !c.grounded(round)
            && c.dazed < round
            && c.blinded == 0
            && !u.thought().shelter()
    }
    /// A foe that will walk up to somebody and strike.
    fn on_foot(&self, n: usize) -> bool {
        let (u, round) = (&self.units[n], self.round);
        let c = &u.condition;
        u.alive()
            && u.engaged
            && !u.dormant()
            && !u.unseen()
            && !c.prone
            && c.dazed != round
            && c.relics.holds.drawn != round
            && !self.bound(n)
            && !self.commanded(n)
            && self.giving_way(n).is_none()
            && self.omens().all(|(i, _)| i != n)
            && !self.likely_attack(n).ranged()
            && !matches!(self.signature(n), Some((k, Ok(_))) if k.ranged())
    }

    /// The hero with Warden's fists whom this foe would pass on its way to
    /// `to`: the first one on that way, then the nearest.
    pub(in crate::gate) fn bodyguard(&self, n: usize, to: usize) -> Option<usize> {
        if self.round == 0 || to >= self.team() || n >= self.units.len() {
            return None;
        }
        let u = &self.units[n];
        let mut watch = (0..self.team())
            .filter(|&i| i != to && self.watches(i))
            .peekable();
        watch.peek()?;
        let stride = self.walk_metres(n) * METRE;
        let mut watch = watch
            .filter(|&i| distance(u.at, self.units[i].at) <= stride + NEAR)
            .peekable();
        watch.peek()?;
        if !self.on_foot(n) {
            return None;
        }
        let reach = self.likely_attack(n).range(u.attack_weapon()) * METRE;
        let tree = (!self.map.faces.is_empty()).then(|| self.map.tree(u.at));
        let way = |goal: Pos| match &tree {
            Some(t) => self.map.route(t, u.at, goal),
            None => Some(vec![goal]),
        };
        let route = way(self.units[to].at)?;
        let gap = nav::length(u.at, &route) - reach;
        // Whoever is in reach already is struck from where the foe stands.
        if gap <= 0. {
            return None;
        }
        let far = gap.min(stride);
        let passes = |i: usize| {
            let at = self.units[i].at;
            let own = nav::length(u.at, &way(at)?);
            if own - reach > stride {
                return None;
            }
            (0..=(far / FEEL).ceil() as usize).find_map(|k| {
                let gone = (k as f32 * FEEL).min(far);
                let d = distance(nav::along(u.at, &route, gone), at);
                // With a wall between them it passes nobody.
                (d <= NEAR && own <= gone + 1.15 * d + 1.).then_some((gone, d, i))
            })
        };
        watch
            .filter_map(passes)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))
            .map(|x| x.2)
    }
    /// The foe has settled on the hero in control. Whoever it would pass takes
    /// his place. Before it walks, so its plan and the log say the same.
    pub(in crate::gate) fn stand_in_way(&mut self, n: usize) {
        let Some(i) = self.bodyguard(n, HERO) else {
            return;
        };
        if self.will_cast(n) {
            return;
        }
        let (foe, friend) = (self.log_name(n), self.log_name(HERO));
        let line = format!("stops {foe} on the way to {friend}");
        self.take_control(i);
        let (round, hero) = (self.round, self.called(HERO));
        let c = &mut self.units[n].condition;
        c.relics.holds.drawn = round;
        c.quarry = Some((round, hero));
        self.relic_log(HERO, Item::Warden, Some(n), line);
    }
    /// Whom a foe with this target will really strike. For its plan.
    pub(in crate::gate) fn heads_for(&self, n: usize, hero: Person) -> Person {
        let c = &self.units[n].condition;
        if c.relics.holds.drawn == self.round
            && let Some((_, p)) = c.quarry
        {
            return p;
        }
        (0..self.team())
            .find(|&i| self.called(i) == hero)
            .and_then(|i| self.bodyguard(n, i))
            .map_or(hero, |i| self.called(i))
    }

    /// Whoever stands behind the fists is worth what their wearer is worth.
    pub(in crate::gate) fn behind(&self, n: usize, rated: &mut [Quarry]) {
        let worth = rated.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>();
        for r in rated {
            let Some(i) = self.bodyguard(n, r.0) else {
                continue;
            };
            if let Some(&(_, w)) = worth.iter().find(|x| x.0 == i) {
                (r.1, r.3, r.4) = (w, Why::Guarded, false);
            }
        }
    }
    /// What a blow is worth that will land on the foe's own friend.
    pub(in crate::gate) fn stray_worth(&self, n: usize, held: usize, kind: Attack) -> f32 {
        let guard = self.defending(n, held, Defense::None);
        let harm = odds::blow(self.offense(n, kind, held), guard, kind, None).harm;
        let left = self.units[held].f.health().max(1);
        (0.25 - harm / f32::from(left)).max(0.02)
    }
}
