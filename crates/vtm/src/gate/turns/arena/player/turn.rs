//! The hero's own turn.
use super::*;

/// How many separate walks fit in one turn before a person settles.
pub(super) const WALKS: u8 = 3;

/// An attack with its worth, less the danger it brings.
struct Offer {
    gain: f32,
    value: f32,
    walk: bool,
    input: Input,
}

impl Mind<'_> {
    pub(super) fn turn(&self) -> Input {
        let g = self.g;
        if !g.ready() {
            return Input::Wait;
        }
        if g.rules.extra.is_some() {
            return self.follow_up();
        }
        if self.hurt() && self.can_heal() {
            return Input::Act(Action::Heal);
        }
        if g.hero().acted || self.chance(Ask::Lapse, self.t.lapse) {
            return Input::End;
        }
        self.held()
            .or_else(|| self.heed())
            .or_else(|| self.rescue())
            .or_else(|| self.await_foe())
            .or_else(|| self.hold())
            .or_else(|| self.power())
            .or_else(|| self.supply())
            .or_else(|| self.floored())
            .or_else(|| self.shelter())
            .or_else(|| self.water())
            .or_else(|| self.effort())
            .or_else(|| self.lean_in())
            .or_else(|| self.grab())
            .unwrap_or_else(|| self.fight())
    }

    /// Foes on the screen, whether or not they can be reached.
    pub(super) fn foes(&self) -> Vec<usize> {
        let g = self.g;
        (g.team()..g.units.len())
            .filter(|&i| {
                let u = &g.units[i];
                u.engaged
                    && u.alive()
                    && !u.dormant()
                    && !u.unseen()
                    && g.hud.views.visible[i]
                    && !g.oath_blocks(i)
            })
            .collect()
    }

    /// Whether to drink now. The test player never tries it while held, though
    /// a hold short of a clinch allows it.
    pub(super) fn can_heal(&self) -> bool {
        let g = self.g;
        g.usable(Action::Heal) && (g.rules.grip.is_none() || g.campaign.vitae().is_some())
    }
    pub(super) fn hurt(&self) -> bool {
        self.g.hero().f.wound_level() >= self.t.mend
    }
    pub(super) fn badly_hurt(&self) -> bool {
        self.g.hero().f.wound_level() >= self.t.mend.max(4)
    }
    pub(super) fn blood(&self) -> u8 {
        self.g.campaign.vitae().map_or(0, |v| v.pool)
    }
    pub(super) fn in_reach(&self, i: usize, k: Attack) -> bool {
        self.g.can_hit(self.h, HERO, i, k)
    }

    /// The walk to a foe, or none without a path.
    pub(super) fn path(&self, i: usize) -> Option<f32> {
        let g = self.g;
        let at = g.hero().at;
        let tree = self.paths.get_or_init(|| g.map.tree(at));
        let route = g.map.route(tree, at, g.units[i].at)?;
        let shut = g.barred(at, &route, Goal::Enemy(i)).is_some();
        (!shut).then(|| nav::length(at, &route))
    }

    /// Foes worth going for. Behind a held doorway only the guard is.
    fn within(&self) -> Vec<usize> {
        let (g, mut foes) = (self.g, self.foes());
        if foes.iter().any(|&i| g.holds_door(i)) {
            let k = g.primary();
            let open = |i: &usize| self.in_reach(*i, k) || self.path(*i).is_some();
            if foes.iter().any(open) {
                foes.retain(open);
            }
        }
        foes
    }

    /// This turn's target, kept until it falls or leaves the screen.
    pub(super) fn mark(&self) -> Option<usize> {
        let g = self.g;
        let foes = self.within();
        if let Some(i) = self.me.mark.filter(|i| foes.contains(i)) {
            return Some(i);
        }
        let k = g.primary();
        let near = |i: usize| g.range(i) as i32;
        let slip = self.chance(Ask::Slip, self.t.slip);
        foes.into_iter().min_by_key(|&i| {
            let handy = self.in_reach(i, k)
                || !k.ranged()
                    && self
                        .path(i)
                        .is_some_and(|d| d - g.reach(HERO) <= g.remaining);
            let f = g.units[i].f;
            let left = i32::from(f.health()) - i32::from(f.wounds);
            let plain = !(handy && self.prey(i));
            match self.t.focus {
                Shared if !slip => (plain, !handy, left, near(i)),
                // Finish what somebody started, or take whoever is close.
                Hurt if !slip && f.wounds > 0 => (plain, !handy, left, near(i)),
                Hurt if !slip => (plain, !handy, 99, near(i)),
                _ => (plain, false, 0, near(i)),
            }
        })
    }

    /// Every attack this player would think of with these weapons.
    pub(super) fn kinds(&self) -> Vec<Attack> {
        let g = self.g;
        let k = g.primary();
        let mut kinds = vec![k];
        if self.t.weighs {
            if let Some(gun) = g.campaign.bag.gun().filter(|_| k.ranged()) {
                kinds.extend([FireMode::Burst, FireMode::Auto].map(|m| gun.shot(m)));
            }
            if !k.ranged() {
                kinds.extend([Attack::Head, Attack::Great]);
            }
        }
        if !k.ranged() && self.t.focus != Nearest {
            kinds.extend([Attack::Shot, Attack::Throw]);
        }
        kinds
    }

    fn follow_up(&self) -> Input {
        let g = self.g;
        let k = g.primary();
        let ready = |i: &usize| g.possible(k, *i) && self.in_reach(*i, k);
        if g.hero().acted || !self.chance(Ask::Follow, self.t.follow) {
            return Input::End;
        }
        let near = g.target.filter(ready);
        if self.t.weighs {
            let best = self
                .foes()
                .into_iter()
                .filter(ready)
                .max_by(|&a, &b| self.gain(a, k, 0).total_cmp(&self.gain(b, k, 0)));
            return best.map_or(Input::End, |i| Input::Attack(i, k));
        }
        near.or_else(|| self.foes().into_iter().find(ready))
            .map_or(Input::End, |i| Input::Attack(i, k))
    }

    /// Spells, oaths and grapples come before everything else.
    fn held(&self) -> Option<Input> {
        let g = self.g;
        let state = g.hero().hostile();
        let willing = self.chance(Ask::Will, self.t.will);
        if g.can_resist_bond() {
            return Some(Input::Act(Action::ResistBond));
        }
        if (state.bound() || state.locked()) && willing && g.can_plan(Plan::Will) {
            return Some(Input::Declare(None, Plan::Will));
        }
        let grip = g.rules.grip?;
        let bite = Attack::Bite;
        if self.t.weighs && g.possible(bite, grip.foe) && self.gain(grip.foe, bite, 0) > 0.4 {
            return Some(Input::Attack(grip.foe, bite));
        }
        if let Some(i) = self.strike_held(grip) {
            return Some(i);
        }
        let crush = g.possible(Attack::Crush, grip.foe);
        let press = match self.t.focus {
            // The attack button still works, so it gets pressed.
            Nearest => self.chance(Ask::Other, 50),
            Hurt => false,
            Shared => self.gain(grip.foe, Attack::Crush, 0) > 0.6,
        };
        if crush && press {
            return Some(Input::Attack(grip.foe, Attack::Crush));
        }
        if g.can_plan(Plan::Escape) {
            // A guaranteed success goes first.
            let p = if willing && g.can_plan(Plan::Will) {
                Plan::Will
            } else {
                Plan::Escape
            };
            return Some(Input::Declare(None, p));
        }
        if willing && g.can_plan(Plan::Pain) {
            return Some(Input::Declare(None, Plan::Pain));
        }
        Some(if crush {
            Input::Attack(grip.foe, Attack::Crush)
        } else {
            Input::End
        })
    }

    /// Reload, draw a weapon that can still be used, drink a flask.
    fn supply(&self) -> Option<Input> {
        let g = self.g;
        let b = &g.campaign.bag;
        let plan = |p: Plan| g.can_plan(p).then_some(Input::Declare(None, p));
        if let Some(gun) = b.gun().filter(|_| b.ranged)
            && let Some(shot) = gun.shot(FireMode::Single).fire()
            && !b.can_fire(shot)
        {
            return plan(Plan::Reload(false)).or_else(|| plan(Plan::Swap));
        }
        let near = self.foes().iter().any(|&i| g.range(i) <= g.reach(i) + 1.);
        let flask = Action::Item(Item::Flask);
        let dry = self.blood() <= u8::from(!near) && g.hero().f.wounds > 0;
        (dry && self.t.mend < 5 && g.usable(flask)).then_some(Input::Act(flask))
    }

    fn floored(&self) -> Option<Input> {
        let g = self.g;
        if !g.hero().condition.prone {
            return None;
        }
        let k = g.primary();
        if k.ranged()
            && let Some(i) = self.mark()
            && g.possible(k, i)
            && self.in_reach(i, k)
        {
            return Some(Input::Attack(i, k));
        }
        [Plan::Rise(self.t.focus != Nearest), Plan::Rise(false)]
            .into_iter()
            .find(|&p| g.can_plan(p))
            .map(|p| Input::Declare(None, p))
    }

    /// Shoot from behind something, or away from the blades.
    fn shelter(&self) -> Option<Input> {
        let g = self.g;
        let at = g.hero().at;
        if !self.t.weighs || !g.primary().ranged() || !g.movable() || self.me.walks > 0 {
            return None;
        }
        let to = g.units[self.mark()?].at;
        let tall = g.hero().kind.height();
        let open = |p: Pos| -> f32 {
            let danger = |i| {
                let u = &g.units[i];
                if !self.habit_of(i).ranged() {
                    let reach = g.reach(i) + u.f.movement() * METRE;
                    return f32::from(u8::from(distance(p, u.at) <= reach));
                }
                let hidden = g.obstructions(self.h, u.at, u.kind.height(), p, tall);
                1. - f32::from(hidden) / 4.
            };
            self.foes().into_iter().map(danger).sum()
        };
        let tree = self.paths.get_or_init(|| g.map.tree(at));
        (0..16u8)
            .filter_map(|n| {
                let turn = f32::from(n % 8) * std::f32::consts::FRAC_PI_4;
                let far = f32::from(n / 8 + 1) * 3. * METRE;
                let p = [at[0] + far * turn.cos(), at[1] + far * turn.sin(), at[2]];
                let p = g.map.locate(p).1;
                let walk = nav::length(at, &g.map.route(tree, at, p)?);
                let clear = g.obstructions(self.h, p, tall, to, tall) <= 1;
                (walk > METRE && walk <= g.remaining && clear).then(|| (open(p), p))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|best| best.0 < open(at) - 0.4)
            .map(|best| Input::Walk(best.1))
    }

    /// The flask has no other target.
    fn water(&self) -> Option<Input> {
        let k = Attack::Water;
        let ready = |i: &usize| self.g.possible(k, *i) && self.in_reach(*i, k);
        let i = self.foes().into_iter().find(ready)?;
        self.chance(Ask::Water, self.t.water)
            .then_some(Input::Attack(i, k))
    }

    /// Willpower makes the next roll surer. The last four points stay for
    /// spells, holds and pain.
    fn effort(&self) -> Option<Input> {
        let g = self.g;
        let k = g.primary();
        let ready = |i: usize| g.possible(k, i) && self.in_reach(i, k);
        (g.campaign.willpower > 4
            && g.can_plan(Plan::Will)
            && self.foes().into_iter().any(ready)
            && self.chance(Ask::Effort, self.t.effort))
        .then_some(Input::Declare(None, Plan::Will))
    }

    fn fight(&self) -> Input {
        if self.t.weighs
            && !self.chance(Ask::Slip, self.t.slip)
            && let Some(i) = self.weigh_attack()
        {
            return i;
        }
        let g = self.g;
        let k = g.primary();
        let mark = self.mark();
        if let Some(i) = mark {
            if self.useless(i) && !self.t.weighs {
                return self.idle();
            }
            if let Some(k) = self.favourite(i) {
                return Input::Attack(i, k);
            }
            let k = self.plain(i);
            if g.possible(k, i) && self.in_reach(i, k) {
                return Input::Attack(i, k);
            }
            // A thrown knife or an arrow when the foe is out of reach.
            let far = |i: usize| self.path(i).is_none_or(|d| d - g.reach(HERO) > g.remaining);
            if far(i)
                && let Some(&k) = self.kinds()[1..]
                    .iter()
                    .find(|&&k| k.ranged() && g.possible(k, i) && self.in_reach(i, k))
            {
                return Input::Attack(i, k);
            }
        }
        if let Some(i) = self.advance_on(mark) {
            return i;
        }
        if let Some(i) = self
            .foes()
            .into_iter()
            .find(|&i| g.possible(k, i) && self.in_reach(i, k))
        {
            return Input::Attack(i, k);
        }
        self.idle()
    }

    /// Walk to the target, or to where a foe was last seen.
    fn advance_on(&self, mark: Option<usize>) -> Option<Input> {
        let g = self.g;
        if !g.movable() || g.remaining <= 0.5 || self.me.walks >= WALKS {
            return None;
        }
        if let Some(i) = mark {
            // One step away behind a corner is still a walk.
            let near = self.in_reach(i, g.primary()) || self.marked(self.stand(i));
            let advance = !near
                && !g.stays_put(HERO)
                && self.path(i).is_some_and(|d| d > 1.)
                && g.way(self.h, HERO, g.units[i].at, Goal::Enemy(i))
                    .and_then(|w| w.route.last().copied())
                    .is_some_and(|to| distance(g.hero().at, to) >= 0.25);
            return advance.then_some(Input::Close(i));
        }
        let alive = |i: usize| g.units[i].alive() && g.units[i].engaged;
        let last = self
            .me
            .seen
            .iter()
            .filter(|s| alive(s.0))
            .min_by(|a, b| distance(a.1, g.hero().at).total_cmp(&distance(b.1, g.hero().at)))?;
        let at = g.hero().at;
        if distance(last.1, at) > METRE {
            return Some(Input::Walk(last.1));
        }
        // The last place seen can be just short of a corner. Check the
        // adjacent floor instead of defending on that spot indefinitely.
        // Use the terrain and the remembered position only.
        if g.stays_put(HERO) || self.me.walks != 0 || g.round <= self.me.sighted + 3 {
            return None;
        }
        let tree = self.paths.get_or_init(|| g.map.tree(at));
        let mut around: Vec<_> = g
            .map
            .faces
            .iter()
            .enumerate()
            .filter(|(i, f)| {
                tree.cost[*i] < 8 * METRE as u32
                    && distance(at, f.centre) > METRE * 0.6
                    && distance(last.1, f.centre) < METRE * 5.
            })
            .map(|(_, f)| f.centre)
            .collect();
        around.sort_by_key(|&p| (g.map.sight(self.h, at, p), distance(p, last.1) as u32));
        if around.is_empty() {
            return None;
        }
        let offset = (g.round - self.me.sighted) as usize % around.len().min(6);
        around.rotate_left(offset);
        around
            .into_iter()
            .find(|&p| {
                g.way(self.h, HERO, p, Goal::Ground).is_some_and(|w| {
                    w.held.is_none() && w.route.last().is_some_and(|&q| distance(at, q) > 1.)
                })
            })
            .map(Input::Walk)
    }

    /// Where this hero would stop to strike a foe.
    pub(super) fn stand(&self, i: usize) -> Pos {
        let g = self.g;
        let (at, foe) = (g.hero().at, g.units[i].at);
        nav::mix(foe, at, (g.reach(HERO) / distance(at, foe).max(1.)).min(1.))
    }

    /// Nothing left to attack: defend for free, or pass.
    fn idle(&self) -> Input {
        match self.legal_guard() {
            Some(d) if self.chance(Ask::Spare, self.t.spare) => Input::Act(Action::Defend(d)),
            _ => Input::End,
        }
    }

    fn legal_guard(&self) -> Option<Defense> {
        [Defense::Parry(0), Defense::Dodge(0), Defense::Block(0)]
            .into_iter()
            .find(|&d| self.g.can_guard(d, 0))
    }

    /// Let the foes come, so that the party strikes them together. Alone, or
    /// when one blow nearly fells a foe, it is better to strike first. Only a
    /// turn without steps or powers can wait.
    fn hold(&self) -> Option<Input> {
        let g = self.g;
        // Two heroes waiting for each other would never move.
        let foe = |&i: &usize| i >= g.team() && g.units[i].alive() && !g.units[i].acted;
        let foes = g.order.iter().skip(g.turn + 1).any(foe);
        let party = self.t.weighs && g.round == 1 && g.team() > 1;
        if !party || !foes || !g.usable(Action::Delay) || self.chance(Ask::Slip, self.t.slip) {
            return None;
        }
        let best = self.weigh()?;
        (best.walk && best.gain < 0.5).then_some(Input::Act(Action::Delay))
    }

    /// The best attack, or a defence when standing open costs too much.
    fn weigh_attack(&self) -> Option<Input> {
        let best = self.weigh()?;
        let threats = self.threats(self.g.hero().at, None);
        let shut = self
            .legal_guard()
            .map(|d| (self.shut(self.exposure(&threats, Some((d, 0)))), d));
        Some(match shut {
            Some((value, d)) if value > best.value => Input::Act(Action::Defend(d)),
            _ => best.input,
        })
    }

    /// This blow can follow a walk of this turn. Nobody walks up to bite.
    pub(super) fn stride(&self, i: usize, k: Attack) -> bool {
        let g = self.g;
        let reach = k.range(g.hero().attack_weapon()) * METRE;
        !k.ranged()
            && k != Attack::Bite
            && g.movable()
            && self.me.walks < WALKS
            && self.path(i).is_some_and(|d| d - reach <= g.remaining - 5.)
    }

    /// Compare every attack with the price of standing open afterwards.
    fn weigh(&self) -> Option<Offer> {
        let g = self.g;
        let at = g.hero().at;
        let mut best: Option<Offer> = None;
        for i in self.foes() {
            for k in self.kinds().into_iter().chain(self.tricks()) {
                if !g.possible(k, i) {
                    continue;
                }
                let here = self.in_reach(i, k);
                let walk = !here && self.stride(i, k);
                if !here && !walk {
                    continue;
                }
                let stand = if walk { self.stand(i) } else { at };
                if walk && self.marked(stand) {
                    continue;
                }
                let open = self.exposure(&self.threats(stand, None), None);
                let gain = self.gain(i, k, 0) + self.extra(i, k, walk);
                let value = gain - self.cost(open);
                if best.as_ref().is_none_or(|b| value > b.value) {
                    let input = Input::Attack(i, k);
                    best = Some(Offer {
                        gain,
                        value,
                        walk,
                        input,
                    });
                }
            }
        }
        best
    }
}
