//! What a player makes of the rules of old finds and plain weapons. Only
//! `VTM_AI_FINDS` turns these habits on, so an ordinary report stays as it is.
//!
//! Much of that gear needs none. Its dice are in every forecast, and a better
//! defence, a longer reach or a push happen by themselves.
use super::*;

mod tests;

/// The run of the Boar signet, the watch of the Yew seal and the ring of foes
/// around a Bell keeper.
const RUN: f32 = 4. * METRE;
const WATCH: f32 = 10. * METRE;
const RING: f32 = 2. * METRE;

/// The blow each piece was made for.
const MOVES: [(Item, Attack); 7] = [
    (Item::Fang, Attack::Bite),
    (Item::Bell, Attack::Sweep),
    (Item::Scythe, Attack::Limb),
    (Item::Hammer, Attack::Great),
    (Item::Claymore, Attack::Great),
    (Item::FineCut, Attack::Bypass),
    (Item::FineCut, Attack::Head),
];

impl Mind<'_> {
    fn thinks(&self) -> bool {
        self.me.finds && self.chance(Ask::Find, self.t.heeds)
    }
    /// This hero has the piece in use and remembers its rule this turn.
    fn reads(&self, item: Item) -> bool {
        self.g.relic(HERO, item) && self.thinks()
    }
    fn mobile(&self) -> bool {
        self.g.movable() && !self.g.hero().condition.prone && self.me.walks < turn::WALKS
    }

    /// This blow can land in this turn, if need be after a walk.
    fn lands(&self, i: usize, k: Attack) -> bool {
        self.g.possible(k, i)
            && (self.in_reach(i, k) || self.stride(i, k) && !self.marked(self.stand(i)))
    }

    /// The nearest free spot this close to somebody, with the walk there.
    fn beside(&self, i: usize, near: f32, least: f32) -> Option<(f32, Pos)> {
        let (g, to) = (self.g, self.g.units[i].at);
        (0..8u8)
            .filter_map(|n| {
                let turn = f32::from(n) * std::f32::consts::FRAC_PI_4;
                let p = [to[0] + near * turn.cos(), to[1] + near * turn.sin(), to[2]];
                let p = g.map.locate(p).1;
                let open = distance(p, to) <= near + 5. && !g.taken(HERO, p, footing::BODY);
                let walk = self.walk_length(p)?;
                let fits = open && walk >= least && walk <= g.remaining;
                (fits && !self.marked(p)).then_some((walk, p))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// Pilgrim's cord: end a walk beside a friend who is held or on the ground.
    /// It works once for each friend.
    pub(super) fn rescue(&self) -> Option<Input> {
        let g = self.g;
        if !self.mobile() || !self.reads(Item::Mercy) {
            return None;
        }
        let stuck = |a: &usize| {
            let u = &g.units[*a];
            let held = g.rules_of(*a).grip.is_some_and(|p| p.holder != HERO);
            let new = !self.me.freed.contains(&[g.hero().person, u.person]);
            u.alive() && new && (held || u.condition.prone)
        };
        (1..g.team())
            .filter(stuck)
            .filter_map(|a| Some((a, self.beside(a, METRE, 1.1 * METRE)?)))
            .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
            .map(|(a, (_, p))| Input::Beside(a, p))
    }

    /// Spear and Yew seal: let the next foe come. Whoever is near enough
    /// already is attacked at once.
    pub(super) fn await_foe(&self) -> Option<Input> {
        let g = self.g;
        let (k, at) = (g.primary(), g.hero().at);
        let (item, watch) = if k.bow() {
            (Item::Yew, WATCH)
        } else {
            (Item::Spear, g.reach(HERO))
        };
        if g.rules.delayed || !g.usable(Action::Delay) || !self.reads(item) {
            return None;
        }
        let near = |i: usize| g.range(i) <= watch && g.possible(k, i) && self.in_reach(i, k);
        if self.foes().into_iter().any(near) || self.mark().is_some_and(|i| self.run_up(i)) {
            return None;
        }
        let comes = |v: &Unit| {
            v.alive()
                && distance(v.at, at) <= watch
                && self.threats(v.at, None).iter().any(|t| !t.kind.ranged())
        };
        let any = g.units[..g.team()].iter().any(comes);
        any.then_some(Input::Act(Action::Delay))
    }

    /// Far enough away for a charge with the Boar signet.
    fn run_up(&self, i: usize) -> bool {
        let g = self.g;
        self.me.walks == 0
            && !g.primary().ranged()
            && g.range(i) >= RUN
            && !g.units[i].condition.prone
            && self.reads(Item::Boar)
    }

    /// A foe that this gear makes the best target: one that a friend with the
    /// Gallows grip holds for the others, a held one for the dagger and the
    /// Wolf tooth, or one to charge at while nobody is in reach.
    pub(super) fn prey(&self, i: usize) -> bool {
        let g = self.g;
        let k = g.primary();
        if k.ranged() || !self.thinks() {
            return false;
        }
        let friend = |a: usize| {
            let own = |p: tactics::Grip| p.foe == i && p.holder == HERO;
            g.relic(a, Item::Gallows) && g.rules_of(a).grip.is_some_and(own)
        };
        let near = |i: usize| g.possible(k, i) && self.in_reach(i, k);
        (1..g.team()).any(friend)
            || g.held(i) && [Item::Dagger, Item::Fang].iter().any(|&p| g.relic(HERO, p))
            || self.run_up(i) && !self.foes().into_iter().any(near)
    }

    /// Wolf tooth: step up to a foe that a friend holds, near enough to bite.
    pub(super) fn lean_in(&self) -> Option<Input> {
        let g = self.g;
        if !g.hero().f.vampire || !self.mobile() || !self.reads(Item::Fang) {
            return None;
        }
        self.foes()
            .into_iter()
            .filter(|&i| g.held(i) && g.range(i) > METRE && !self.useless(i))
            .filter_map(|i| self.beside(i, 0.9 * METRE, 1.))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, p)| Input::Walk(p))
    }

    /// Gallows grip and Wrestler's knot: hold a strong foe, so that a friend
    /// strikes it or it takes the blows of the others.
    pub(super) fn grab(&self) -> Option<Input> {
        let g = self.g;
        let k = Attack::Hold;
        let [gallows, knot] = [Item::Gallows, Item::Wrestler].map(|p| self.reads(p));
        if g.rules.grip.is_some() || g.primary().ranged() || !(gallows || knot) {
            return None;
        }
        let threats = self.threats(g.hero().at, None);
        let fits = |&i: &usize| {
            let foe = &g.units[i];
            let helps = |a: usize| {
                let u = &g.units[a];
                let far = g.reach(a) + u.f.movement() * METRE;
                u.alive()
                    && !u.condition.prone
                    && !g.kit_bag(a).ranged
                    && distance(u.at, foe.at) <= far
            };
            self.lands(i, k)
                && !g.held(i)
                && !foe.unyielding()
                && !self.useless(i)
                && self.boxes(i) >= 4
                && (gallows && (1..g.team()).any(helps)
                    || knot && threats.iter().any(|t| t.who != i))
                && self.forecast(i, k, 0).hit >= 0.5
        };
        self.foes()
            .into_iter()
            .filter(fits)
            .max_by(|&a, &b| self.worth(a).total_cmp(&self.worth(b)))
            .map(|i| Input::Attack(i, k))
    }

    /// Whoever holds a foe has an arm free to strike it. A hold that allows no
    /// blow is let go.
    pub(super) fn strike_held(&self, grip: tactics::Grip) -> Option<Input> {
        let g = self.g;
        if !self.me.finds || grip.clinch || grip.holder != HERO {
            return None;
        }
        let i = grip.foe;
        let k = self.plain(i);
        if g.possible(k, i) && self.in_reach(i, k) && !self.useless(i) {
            return Some(Input::Attack(i, k));
        }
        let free = Plan::Release;
        g.can_plan(free).then_some(Input::Declare(None, free))
    }

    /// Foes on their feet around the place of a blow against this one.
    fn crowd(&self, i: usize) -> Vec<usize> {
        let g = self.g;
        let near = self.in_reach(i, Attack::Sweep);
        let at = if near { g.hero().at } else { self.stand(i) };
        let mut all = self.foes();
        all.retain(|&f| !g.units[f].condition.prone && distance(g.units[f].at, at) <= RING);
        all
    }

    /// The blows of the gear in use, with the piece they belong to.
    fn moves(&self) -> impl Iterator<Item = (Item, Attack)> + '_ {
        let blade = !self.g.primary().ranged();
        let mine = move |m: &(Item, Attack)| blade && self.reads(m.0);
        MOVES.into_iter().filter(mine)
    }
    pub(super) fn tricks(&self) -> impl Iterator<Item = Attack> + '_ {
        self.moves().map(|m| m.1)
    }

    /// The blow that a piece of this hero was made for, when it fits this foe.
    pub(super) fn favourite(&self, i: usize) -> Option<Attack> {
        let stands = !self.g.units[i].condition.prone;
        let fits = |&(item, k): &(Item, Attack)| {
            let suits = match item {
                Item::Bell => stands && self.crowd(i).len() > 1,
                Item::Scythe => stands,
                Item::Hammer => !self.hurt(),
                Item::Claymore => !self.hurt() && self.crowd(i).len() > 1,
                _ => true,
            };
            suits && self.lands(i, k)
        };
        self.moves().find(fits).map(|m| m.1)
    }

    /// What the rule of a piece adds to a blow, in foes. A fall costs a foe
    /// less than a lost turn, and little once it has acted.
    pub(super) fn extra(&self, i: usize, k: Attack, walk: bool) -> f32 {
        if !self.me.finds {
            return 0.;
        }
        let g = self.g;
        let fall = |f: usize| -> f32 {
            match &g.units[f] {
                u if u.condition.prone => 0.,
                u if u.acted => 0.15,
                _ => 0.3,
            }
        };
        let b = self.forecast(i, k, 0);
        let wound = b.hit.min(b.harm);
        let charge = f32::from(u8::from(walk && self.run_up(i)));
        let rules = self
            .moves()
            .filter(|m| m.1 == k)
            .map(|(item, _)| match item {
                Item::Bell => {
                    let mut falls = self.crowd(i).into_iter().map(fall).collect::<Vec<_>>();
                    falls.sort_by(|a, b| b.total_cmp(a));
                    b.hit * falls.iter().take(3).sum::<f32>()
                }
                Item::Scythe => wound * fall(i),
                Item::Hammer => 0.1 * wound,
                Item::Claymore if self.crowd(i).len() > 1 => 0.3 * b.kill,
                Item::FineCut => 0.5 * wound / f32::from(self.boxes(i).max(1)),
                _ => 0.,
            });
        self.worth(i) * (charge * wound * fall(i) + rules.sum::<f32>())
    }
}
