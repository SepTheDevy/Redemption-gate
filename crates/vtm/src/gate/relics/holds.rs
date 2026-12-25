//! Gear for grapples and crowds: Gallows grip, Wrestler's knot, Wolf tooth, Warden's
//! fists, Bell keeper and the plain dagger. The walk with a held foe is in `tow`, the
//! foe that is stopped on its way to a friend in `guard`.
use super::*;

mod guard;
#[cfg(test)]
mod tests;
mod tow;

pub(in crate::gate) use tow::Tow;

/// How far a sweep of the Bell keeper reaches around the wearer, and how many
/// foes it takes along.
const RING: f32 = 2. * METRE;
const MORE: usize = 2;

/// A close attack that can wound. Only these get the dice of a hold.
fn wounds(kind: Attack) -> bool {
    use Attack::*;
    !kind.ranged() && !matches!(kind, Hold | Feed(_) | Disarm | Crush)
}
/// One blow, one missile or one bullet. The knot turns nothing else aside.
fn single(kind: Attack) -> bool {
    use Attack::*;
    let grabs = matches!(
        kind,
        Hold | Clinch | Tackle | Sweep | Crush | Bite | Feed(_) | Disarm
    );
    let spreads = matches!(kind, Grenade | Vial | Jet | Water | Suppress);
    let shot = kind.fire();
    !grabs && !spreads && !kind.spray() && shot.is_none_or(|s| s.mode == FireMode::Single)
}

/// The rules of these six.
pub(super) struct Holds;
impl Part for Holds {
    fn dice(&self, g: &Gate, a: &Aimed, d: &mut Dice) {
        if a.to < g.team() || !wounds(a.kind) {
            return;
        }
        if g.stabs(a) && (0..g.team()).any(|i| g.holding(i) == Some(a.to)) {
            d.bypass();
            d.damage("Dagger in the hold", 1);
        }
        if g.offered(a.who, a.to) {
            d.damage("Gallows grip", 2);
        }
    }
    fn strike(&self, g: &Gate, hit: &Impact, s: &mut Strike) {
        // A foe loses its turn to the knot only within the limit, see `stagger`.
        if g.strays(hit.who, hit.to, hit.kind) {
            s.dazed = false;
        }
    }
    fn settled(&self, g: &mut Gate, _h: &Handle, b: &Blow) {
        if g.strays(b.who, b.to, b.kind) {
            g.stagger(b);
        }
        if b.who >= g.team() || b.to < g.team() {
            return;
        }
        if wounds(b.kind) && g.offered(b.who, b.to) {
            g.take_offer(b.who, b.to);
        }
        if b.kind == Attack::Sweep && g.relic(b.who, Item::Bell) {
            for foe in g.chimes(Some(b.to), g.units[b.who].at) {
                g.sweep_along(b, foe);
            }
        }
    }
    fn words(&self, g: &Gate, p: Plan, to: Option<usize>, out: &mut Vec<String>) {
        // The kind, the target, and whether he can still walk up for it.
        let (kind, to, first) = match p {
            Plan::Guard(_) => {
                if g.round > 0 && g.team() > 1 && g.relic(HERO, Item::Warden) {
                    let line = "Warden's fists: foes that pass within 2 m strike you instead.";
                    out.push(line.into());
                }
                return;
            }
            Plan::Single(k) | Plan::Pair(_, k) => (k, to, true),
            Plan::Series(s) => {
                let mut steps = s.0.iter().flatten().enumerate();
                let close = steps.find_map(|(n, step)| match *step {
                    Step::Attack(k, t) if !k.ranged() => Some((k, t.or(to), n == 0)),
                    _ => None,
                });
                let Some(found) = close else { return };
                found
            }
            _ => return,
        };
        let foes = g.team()..g.units.len();
        let Some(to) = to.filter(|t| foes.contains(t)) else {
            return;
        };
        match kind {
            Attack::Hold | Attack::Clinch => {
                if g.relic(HERO, Item::Gallows) {
                    out.push("Gallows grip: drag it 3 m, allies get +2 damage dice.".into());
                }
                if g.relic(HERO, Item::Wrestler) {
                    out.push("Wrestler's knot: the first blow at you each round hits it.".into());
                }
            }
            Attack::Sweep if g.relic(HERO, Item::Bell) => {
                let reach = kind.range(g.profile(HERO).weapon) * METRE;
                let at = if first {
                    g.arrival(to, reach)
                } else {
                    g.hero().at
                };
                let also = g.chimes(Some(to), at);
                let names = also.iter().map(|&i| g.log_name(i)).collect::<Vec<_>>();
                if !names.is_empty() {
                    out.push(format!("Bell keeper: also sweeps {}.", names.join(" and ")));
                }
            }
            Attack::Bite | Attack::Feed(_) if g.borrows(to) => {
                out.push("Wolf tooth: your ally keeps the hold.".into());
            }
            _ => {}
        }
    }
}

/// What these remember, see `State`. All numbers are rounds, zero means never.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    /// On a hero: his knot turned a blow aside.
    #[serde(skip_serializing_if = "never")]
    knot: u32,
    /// On a foe: the fists drew it to their wearer.
    #[serde(skip_serializing_if = "never")]
    drawn: u32,
    /// On a foe: a grip dragged it along.
    #[serde(skip_serializing_if = "never")]
    towed: u32,
    /// On a foe: the last round in which somebody struck it with the dice of a
    /// grip, and who did.
    #[serde(skip_serializing_if = "never")]
    struck: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    by: Vec<Person>,
}
impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, round: u32, hero: bool) -> bool {
        let foe = [self.drawn, self.towed, self.struck];
        let twice = |n: usize| self.by[..n].contains(&self.by[n]);
        self.knot <= round
            && foe.iter().all(|&n| n <= round && (!hero || n == 0))
            && (hero || self.knot == 0)
            && self.by.is_empty() == (self.struck == 0)
            && self.by.len() <= 4
            && !(0..self.by.len()).any(twice)
    }
}

impl Gate {
    /// The foe in a hold or a clinch of this hero's own.
    pub(in crate::gate) fn holding(&self, i: usize) -> Option<usize> {
        if i >= self.team() || !self.units.get(i)?.alive() {
            return None;
        }
        // In a hero's own rules `HERO` is that hero, whoever is in control.
        let grip = self.rules_of(i).grip.filter(|g| g.holder == HERO)?;
        let foe = self.units.get(grip.foe)?;
        (foe.engaged && foe.alive()).then_some(grip.foe)
    }

    /// His first blow of the round against a foe in the Gallows grip of another.
    fn offered(&self, who: usize, foe: usize) -> bool {
        let m = &self.units[foe].condition.relics.holds;
        let fresh = m.struck != self.round || !m.by.contains(&self.called(who));
        fresh
            && (0..self.team())
                .any(|i| i != who && self.holding(i) == Some(foe) && self.relic(i, Item::Gallows))
    }
    fn take_offer(&mut self, who: usize, foe: usize) {
        let (round, who) = (self.round, self.called(who));
        let m = &mut self.units[foe].condition.relics.holds;
        if m.struck != round {
            m.struck = round;
            m.by.clear();
        }
        m.by.push(who);
    }

    /// A thrust with a dagger that is in hand, or drawn by then in this plan.
    fn stabs(&self, a: &Aimed) -> bool {
        let point = !a.kind.unarmed(Weapon::Dagger) && a.kind != Attack::Stake;
        if !point || a.now.thrown {
            return false;
        }
        let dagger = |i: Item| matches!(i, Item::Dagger | Item::SisterBlades);
        let u = &self.units[a.who];
        if a.now.drawn {
            let main = self.kit_bag(a.who).get(Slot::Main);
            return !u.wolf_form() && main.is_some_and(dagger);
        }
        u.attack_weapon() == Weapon::Dagger && self.relics_on(a.who).any(dagger)
    }

    /// The foe that takes this attack in place of the hero who holds it.
    pub(in crate::gate) fn tangled(&self, i: usize, who: usize, kind: Attack) -> Option<usize> {
        let held = self.holding(i).filter(|&foe| foe != who)?;
        let fresh = self.round > 0 && self.units[i].condition.relics.holds.knot != self.round;
        (fresh && who >= self.team() && single(kind) && self.relic(i, Item::Wrestler))
            .then_some(held)
    }
    /// A foe is about to strike the hero in control. True if the knot turned the
    /// blow on the foe in his hold. Nobody gets to guard against it.
    pub(in crate::gate) fn knot(&mut self, h: &Handle, who: usize, kind: Attack) -> bool {
        let Some(held) = self.tangled(HERO, who, kind) else {
            return false;
        };
        if self.offense(who, kind, held).attack_pool(kind) == 0 {
            return false;
        }
        self.units[who].condition.relics.passed = None;
        self.choices.attack = None;
        self.enemy_swing_at(h, held);
        // An empty gun strikes nobody and leaves the knot as it was.
        if self.pending.is_some() {
            self.units[HERO].condition.relics.holds.knot = self.round;
            let line = format!(
                "{} strikes {} instead",
                self.log_name(who),
                self.log_name(held)
            );
            self.relic_log(HERO, Item::Wrestler, Some(who), line);
        }
        true
    }
    /// A foe struck its friend because of the knot.
    fn strays(&self, who: usize, to: usize, kind: Attack) -> bool {
        let turned = |i: usize| {
            let grip = self.rules_of(i).grip;
            self.units[i].condition.relics.holds.knot == self.round
                && grip.is_some_and(|g| g.foe == to && g.holder == HERO)
        };
        self.round > 0
            && who >= self.team()
            && to >= self.team()
            && single(kind)
            && (0..self.team()).any(turned)
    }
    /// Such a blow can stun like any other. It costs a turn only within the limit.
    fn stagger(&mut self, b: &Blow) {
        let u = &self.units[b.to];
        let stunned = u.alive()
            && b.s.connected
            && !b.s.counter
            && !u.risen(self.round)
            && b.s.dazes(self.profile(b.to));
        if stunned {
            self.rob(b.to, "is dazed by the blow");
        }
    }

    /// Wolf tooth: this hero may bite what another one is holding.
    pub(in crate::gate) fn shares(&self, who: usize, to: usize) -> bool {
        to >= self.team()
            && self.relic(who, Item::Fang)
            && self.units[who].f.vampire
            && (0..self.team()).any(|i| i != who && self.holding(i) == Some(to))
    }
    /// The same for the hero in control and a foe that he does not hold himself.
    pub(in crate::gate) fn borrows(&self, to: usize) -> bool {
        self.hero().condition.bite_foe != Some(to) && self.shares(HERO, to)
    }
    /// The foe a bite is for: his own catch, then his target, then the nearest.
    pub(in crate::gate) fn prey(&self) -> Option<usize> {
        let ready = |&i: &usize| self.bite_ready(i);
        let own = self.hero().condition.bite_foe.filter(ready);
        own.or_else(|| self.target.filter(ready)).or_else(|| {
            (self.team()..self.units.len())
                .filter(ready)
                .min_by(|&a, &b| self.range(a).total_cmp(&self.range(b)))
        })
    }

    /// The foes that a sweep from here takes along, nearest first.
    fn chimes(&self, main: Option<usize>, at: Pos) -> Vec<usize> {
        let mut near = (self.team()..self.units.len())
            .filter(|&i| {
                let u = &self.units[i];
                Some(i) != main
                    && u.engaged
                    && u.alive()
                    && !u.dormant()
                    && !u.unseen()
                    && !u.condition.grounded(self.round)
                    && !self.oath_blocks(i)
            })
            .map(|i| (i, distance(at, self.units[i].at)))
            .filter(|&(_, d)| d <= RING)
            .collect::<Vec<_>>();
        if near.is_empty() {
            return Vec::new();
        }
        if !self.map.faces.is_empty() {
            // Nobody is swept through a wall.
            let tree = self.map.tree(at);
            near.retain(|&(i, d)| {
                let way = self.map.route(&tree, at, self.units[i].at);
                way.is_some_and(|w| nav::length(at, &w) <= d * 1.15 + 1.)
            });
        }
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        near.into_iter().take(MORE).map(|(i, _)| i).collect()
    }
    /// The same sweep catches one more. It can take that foe off its feet, no more.
    fn sweep_along(&mut self, b: &Blow, foe: usize) {
        let (who, kind) = (b.who, Attack::Sweep);
        self.break_truce(who, foe);
        let mut guard = self.enemy_defense(foe, kind);
        let mut attacker = self.sweeper(b, foe);
        let mut defender = self.defending(who, foe, guard);
        // A guard is chosen against the hero in control. After a tie that can be
        // somebody else, and then it may not hold.
        if guard != Defense::None && !defender.can_defend(guard, kind, attacker) {
            guard = Defense::None;
        }
        self.charm_protection(foe, false, &mut defender);
        self.charm_protection(who, false, &mut attacker);
        let u = &mut self.units[foe];
        u.rites_mut().ward = 0;
        u.condition.powers.opening = 0;
        u.thought_mut().mask = 0;
        u.thought_mut().exposed = false;
        let before = (attacker, defender);
        let mut s = strike(&mut attacker, &mut defender, guard, kind, || self.die());
        if s.counter {
            // Parried, no more. Nobody runs into a blade in passing.
            (s.counter, s.connected, s.dazed) = (false, false, false);
            (s.broken, s.lost) = (false, 0);
            (s.damage, s.soak) = Default::default();
        }
        let hit = Impact {
            who,
            to: foe,
            kind,
            defense: guard,
        };
        self.spend_charms(&hit, before.0, before.1, &s);
        let name = self.units[who].name();
        for line in dice::strike_log(name, kind, guard, before.0, before.1, &s) {
            self.trace(line);
        }
        self.strike_entry(&hit, before, &s, None);
        if s.connected {
            self.topple(foe, "is swept off its feet");
        }
    }
    /// The dice of the sweep against one more foe. He does not walk for it, and
    /// nobody around makes it harder.
    fn sweeper(&mut self, b: &Blow, foe: usize) -> Fighter {
        let rules = self.rules_of(b.who);
        let waiting = rules.queue.iter().any(|a| a.forecast.is_some())
            || rules.guards.iter().any(|g| g.1 > 1);
        let step = match rules.extra {
            _ if !b.follow => u8::from(waiting),
            Some(a) => a.step,
            None => 2,
        };
        let mut f = self.profile(b.who);
        f.mods.step = step;
        let left = std::mem::take(&mut self.remaining);
        f = self.offense_profile(b.who, b.kind, foe, f);
        self.remaining = left;
        f.outnumbered = 0;
        f.mods.relic.harmless = true;
        f
    }

    /// Takes a foe off its feet. It loses the turn it has not had yet, but only
    /// within the limit, else it stays up. After its turn it just lies there.
    pub(in crate::gate) fn topple(&mut self, foe: usize, why: &str) {
        let round = self.round;
        if self.units[foe].condition.grounded(round) {
            return;
        }
        let name = self.units[foe].name();
        let begun = self.has_begun(foe);
        if !begun && !self.rob(foe, why) {
            self.log(format!("{name} keeps its feet."));
            return;
        }
        self.units[foe].condition.floored = round;
        if begun {
            self.units[foe].condition.rise_slow = round + 1;
            self.log(format!("{name} {why}."));
        }
    }
}
