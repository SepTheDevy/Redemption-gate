//! Gear that answers a blow: Wind knot, Raven signet, Sentinel band, Yew seal, the
//! spear and the quarterstaff.
use super::*;
use series::{Series, Step};
use tactics::{Follow, Plan};

/// From how far off the Yew seal answers a foe.
const BOWSHOT: f32 = 10. * METRE;
/// Successes that a defense has to win by before it does more than stop a blow.
const MARGIN: u8 = 2;
/// Whoever is no further than this from his old place has not moved.
const STILL: f32 = 1.;
/// The highest step on the way to a foe's back.
const LEDGE: f32 = 0.25 * METRE;
/// The places at a foe's back: how far behind it, and how many degrees aside.
const BEHIND: [f32; 3] = [53., 66., 80.];
const ASIDE: [f32; 7] = [0., 15., -15., 30., -30., 40., -40.];

/// The rules of these six.
pub(super) struct Answers;
impl Part for Answers {
    fn round(&self, g: &mut Gate) {
        let first = g.round == 1;
        for i in 0..g.units.len() {
            let ring = g.relic(i, Item::Sentinel);
            let u = &mut g.units[i];
            let (at, gone) = (u.at, u.condition.last_moved);
            let m = &mut u.condition.relics.answers;
            m.met = Met::No;
            // Steps are counted from zero again in every round.
            m.still = match m.still {
                _ if !ring => None,
                _ if first => Some((0., at)),
                Some((then, from)) => {
                    (gone <= then + STILL && distance(from, at) <= STILL).then_some((0., from))
                }
                None => None,
            };
        }
    }

    fn settled(&self, g: &mut Gate, h: &Handle, b: &Blow) {
        match g.clear_answer(b) {
            Some(Defense::Dodge(_)) if g.relic(b.to, Item::Wind) => g.slip_behind(h, b),
            Some(Defense::Parry(_)) if g.wields(b.to, Item::Staff, Weapon::Staff) => g.unbalance(b),
            _ => {}
        }
    }

    fn turn_over(&self, g: &mut Gate, who: usize, _: Turn) {
        g.units[who].condition.relics.answers.met = Met::No;
    }

    fn words(&self, g: &Gate, p: Plan, _: Option<usize>, out: &mut Vec<String>) {
        let plan = match p {
            Plan::Delay => {
                out.extend(g.ready_weapon(HERO).map(|(item, _)| match item {
                    Item::Yew => "Yew seal: shoots the first foe that comes within 10 m.".into(),
                    _ => "Spear: strikes the first foe that comes within reach.".into(),
                }));
                return;
            }
            Plan::Guard(d) => [Some(Step::Guard(d)), None, None, None],
            Plan::Single(k) => [Some(Step::Attack(k, None)), None, None, None],
            Plan::Pair(d, k) => [
                Some(Step::Guard(d)),
                Some(Step::Attack(k, None)),
                None,
                None,
            ],
            Plan::Series(s) => s.0,
            _ => return,
        };
        let steps: Vec<Step> = g
            .aim_riposte(Series(plan))
            .0
            .into_iter()
            .flatten()
            .collect();
        let count = |f: fn(&Step) -> bool| steps.iter().filter(|s| f(s)).count();
        let parries = count(|s| matches!(s, Step::Guard(Defense::Parry(_))));
        let dodges = count(|s| matches!(s, Step::Guard(Defense::Dodge(_))));
        let guards = count(|s| matches!(s, Step::Guard(_)));
        if parries > 0 && g.unmoved() {
            let line = if guards == steps.len() && !g.goes_on() {
                "Sentinel band: your second and third Parry lose no dice."
            } else if parries > 1 {
                "Sentinel band: each Parry in this plan loses no dice."
            } else {
                "Sentinel band: this Parry loses no dice."
            };
            out.push(line.into());
        }
        let riposte = steps.iter().find_map(|s| match s {
            Step::Attack(Attack::Riposte, to) => Some(*to),
            _ => None,
        });
        if let Some(to) = riposte
            && g.relic(HERO, Item::Raven)
        {
            out.push(match to.filter(|_| to != g.plan_target()) {
                Some(i) => format!(
                    "Raven signet: Riposte goes to {} or any other foe within reach.",
                    g.log_name(i)
                ),
                None => {
                    "Raven signet: Riposte may strike any foe within reach. Being outnumbered does not hinder it."
                        .into()
                }
            });
        }
        if dodges > 0 && g.relic(HERO, Item::Wind) && g.rules.grip.is_none() {
            out.push(
                "Wind knot: dodge a close blow by 2 or more and you stand behind the attacker."
                    .into(),
            );
        }
        if parries > 0 && g.wields(HERO, Item::Staff, Weapon::Staff) {
            out.push("Quarterstaff: parry by 2 or more and the attacker stumbles.".into());
        }
    }
}

/// What these remember, see `State`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    /// The round of the last waiting strike, zero for never.
    #[serde(skip_serializing_if = "never")]
    pub struck: u32,
    /// How far the wearer of a Sentinel band had walked in this round, and
    /// where he stood, when his last turn began. `None` once he has moved in
    /// an earlier round.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub still: Option<(f32, Pos)>,
    /// Of a foe, within its own turn only.
    #[serde(skip)]
    pub met: Met,
}
impl Memory {
    pub(super) fn empty(&self) -> bool {
        self.struck == 0 && self.still.is_none()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, round: u32, hero: bool) -> bool {
        self.struck <= round
            && (hero || self.empty())
            && self.still.is_none_or(|(gone, at)| {
                (0. ..=100_000.).contains(&gone) && at.iter().all(|x| x.is_finite())
            })
    }
}

/// How far a foe has come with its blow when somebody was waiting for it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::gate) enum Met {
    #[default]
    No,
    /// The waiting strike is on its way. The blow was meant for this person.
    Struck(Option<Person>),
    /// It has been answered. Nobody else strikes at it in this turn.
    Back,
}

impl Gate {
    // The waiting strike of the spear and the Yew seal.

    /// The weapon that would strike first for this person, if he delays now.
    fn ready_weapon(&self, i: usize) -> Option<(Item, Attack)> {
        let struck = self.units[i].condition.relics.answers.struck;
        if self.round > 0 && struck == self.round {
            return None;
        }
        let bag = self.kit_bag(i);
        if self.wields(i, Item::Spear, Weapon::Spear) {
            Some((Item::Spear, Attack::Strike))
        } else if self.relic(i, Item::Yew)
            && bag.ranged
            && !bag.sheathed
            && bag.bow().is_some()
            && bag.count(Item::Arrow) > 0
        {
            Some((Item::Yew, Attack::Shot))
        } else {
            None
        }
    }
    /// The same for somebody who has put his turn off and still has it.
    fn waits_with(&self, i: usize) -> Option<(Item, Attack)> {
        let waits = i < self.team()
            && self.units[i].alive()
            && !self.units[i].acted
            && self.was_delayed(i)
            && self.rules_of(i).grip.is_none();
        waits.then(|| self.ready_weapon(i)).flatten()
    }
    /// A foe is about to strike from close by. The first in line who waits for
    /// that with a ready weapon takes control and strikes before it, with this
    /// attack. That is his delayed action. `resume_blow` goes on afterwards.
    pub(in crate::gate) fn waiting_strike(
        &mut self,
        h: &Handle,
        foe: usize,
        kind: Attack,
    ) -> Option<Attack> {
        // Nothing of it outlives this call, unless somebody strikes.
        let met = std::mem::take(&mut self.units[foe].condition.relics.answers.met);
        if met != Met::No || kind.ranged() || !self.relics_about() {
            return None;
        }
        let meant = self.units[HERO].person;
        for n in self.turn + 1..self.order.len() {
            let i = self.order[n];
            let Some((item, k)) = self.waits_with(i) else {
                continue;
            };
            let far = distance(self.units[i].at, self.units[foe].at) > BOWSHOT;
            if k.ranged() && far || !self.can_hit(h, i, foe, k) {
                continue;
            }
            self.take_control(i);
            let phase = std::mem::replace(&mut self.phase, Phase::Player);
            let able = self.possible(k, foe);
            self.phase = phase;
            if !able {
                self.take_control(i);
                continue;
            }
            if k.bow() {
                self.campaign.bag.take(Item::Arrow);
                h.on(self.hero().id, |r, p, _| {
                    r.world.things[p].wielded = Some("shortbow".into());
                });
            }
            self.armed = None;
            self.target = Some(foe);
            self.units[HERO].acted = true;
            self.units[HERO].condition.relics.answers.struck = self.round;
            self.units[foe].condition.relics.answers.met = Met::Struck(meant);
            let line = if k.bow() {
                "shoots first"
            } else {
                "strikes first"
            };
            self.relic_log(HERO, item, Some(foe), line.into());
            return Some(k);
        }
        None
    }
    /// This foe's blow is held up by a waiting strike.
    pub(in crate::gate) fn was_met(&self, foe: usize) -> bool {
        matches!(self.units[foe].condition.relics.answers.met, Met::Struck(_))
    }
    /// The waiting strike is over and the foe can still act. It goes on where
    /// it was, against the same person. False if nobody has struck at it.
    pub(in crate::gate) fn resume_blow(&mut self, h: &Handle) -> bool {
        let foe = self.current();
        let Met::Struck(meant) = self.units[foe].condition.relics.answers.met else {
            return false;
        };
        self.units[foe].condition.relics.answers.met = Met::Back;
        let victim = (0..self.team()).find(|&i| self.units[i].person == meant);
        self.take_control(victim.unwrap_or(HERO));
        if self.units[foe].condition.prone && !self.bound(foe) {
            // A fall is its turn, unless it has lost one only just now.
            if !self.may_rob(foe) {
                self.units[foe].condition.prone = false;
                let name = self.units[foe].name();
                self.log(format!("{name} goes down, but is up again at once."));
            } else if self.rise(h, foe) {
                self.units[foe].condition.denied = self.round;
                return true;
            } else {
                self.settle_attack(h, foe, false);
            }
        }
        let kind = self.maneuver();
        if self.trudge(h, foe, kind) {
            return true;
        }
        if self.units[foe].condition.prone
            || kind == Attack::Crush
            || self.can_hit(h, foe, HERO, kind)
            || self.offense(foe, kind, HERO).attack_pool(kind) == 0
            || !self.walk_to(h, foe, self.hero().at, Goal::Strike(HERO, kind))
        {
            self.enemy_attack(h);
        }
        true
    }

    // Clean defenses: the Wind knot and the quarterstaff.

    /// The defense that has stopped a foe's close blow with successes to spare.
    fn clear_answer(&self, b: &Blow) -> Option<Defense> {
        let s = &b.s;
        let foe = b.who >= self.team() && self.units[b.who].alive() && self.units[b.who].engaged;
        let close = !b.kind.ranged() && b.kind != Attack::Crush;
        let stopped = !s.connected || s.counter;
        let clear = s.defense.successes >= s.attack.successes.saturating_add(MARGIN);
        if foe && b.to < self.team() && close && stopped && clear {
            s.defended_by
        } else {
            None
        }
    }
    /// The attacker's next attack loses a die, as after a botch.
    fn unbalance(&mut self, b: &Blow) {
        let foe = &mut self.units[b.who];
        if !std::mem::replace(&mut foe.condition.stumble, true) {
            let line = format!(
                "{} stumbles. One fewer die on their next attack.",
                self.log_name(b.who)
            );
            self.relic_log(b.to, Item::Staff, Some(b.who), line);
        }
    }
    /// He is behind the attacker before it looks round. That is no walking, it
    /// costs neither movement nor dice.
    fn slip_behind(&mut self, h: &Handle, b: &Blow) {
        let who = b.to;
        let Some((cell, at)) = self.back_of(h, who, b.who) else {
            return;
        };
        if who == HERO && !self.map.triggers.is_empty() {
            self.cross_gate_trigger(h, self.units[who].at, at);
        }
        let foe = self.units[b.who].at;
        let u = &mut self.units[who];
        (u.cell, u.at) = (cell, at);
        u.condition.face(at, foe);
        let (id, key) = (u.id, u.key);
        h.run(|r, _| world::place(r, key, at));
        CombatWorld::face(h, id, foe);
        self.sample_cover(h);
        let line = format!("stands behind {}", self.units[b.who].name());
        self.relic_log(who, Item::Wind, Some(b.who), line);
    }
    /// The free place nearest to this foe's back that he can still get to.
    fn back_of(&self, h: &Handle, who: usize, foe: usize) -> Option<(usize, Pos)> {
        let (u, centre) = (&self.units[who], self.units[foe].at);
        let ahead = &self.units[foe].condition;
        let held = self.grips().any(|g| g.foe == who || g.holder == who)
            || self.rules_of(who).grip.is_some()
            || u.hostile().bound();
        if held || u.condition.prone || ahead.facing == [0.; 2] {
            return None;
        }
        let mut c = u.condition.clone();
        let left = c.travel_budget(self.walk_metres(who), false) - c.moved;
        let left = left.max(0.) + 2. * METRE;
        let [x, y] = ahead.facing;
        let place = |far: f32, aside: f32| {
            let (sin, cos) = aside.to_radians().sin_cos();
            [
                centre[0] - far * (x * cos - y * sin),
                centre[1] - far * (x * sin + y * cos),
                centre[2],
            ]
        };
        let back = place(BEHIND[0], 0.);
        let mut spots: Vec<Pos> = BEHIND
            .iter()
            .flat_map(|&far| ASIDE.iter().map(move |&aside| (far, aside)))
            .map(|(far, aside)| place(far, aside))
            .collect();
        spots.sort_by(|a, b| distance(*a, back).total_cmp(&distance(*b, back)));
        let tree = self.map.tree(u.at);
        spots.into_iter().find_map(|spot| {
            let (cell, at) = self.map.locate(spot);
            let floor = (at[0] - spot[0]).hypot(at[1] - spot[1]) <= STILL
                && (at[2] - centre[2]).abs() <= LEDGE;
            let free = floor
                && !self.taken(who, at, footing::ROOM)
                && ahead.flank(at, centre) == 2
                && self.map.sight(h, u.at, at)
                && self.map.sight(h, centre, at);
            let near = free
                && self.map.route(&tree, u.at, at).is_some_and(|way| {
                    nav::length(u.at, &way) <= left
                        && self.barred(u.at, &way, Goal::Ground).is_none()
                });
            near.then_some((cell, at))
        })
    }

    // The Sentinel band.

    /// His turn begins. From here on he has to keep his place.
    pub(in crate::gate) fn note_stand(&mut self, i: usize) {
        let ring = self.relic(i, Item::Sentinel);
        let u = &mut self.units[i];
        // Getting up is no standing still.
        let stands = ring && !u.condition.prone;
        u.condition.relics.answers.still = stands.then_some((u.condition.moved, u.at));
    }
    /// The hero in control has not moved since his last turn began, so the
    /// Sentinel band steadies his parries.
    pub(in crate::gate) fn unmoved(&self) -> bool {
        let u = self.hero();
        let still = u.condition.relics.answers.still;
        self.round > 0
            && self.relic(HERO, Item::Sentinel)
            && still.is_some_and(|(gone, from)| {
                u.condition.moved <= gone + STILL && distance(from, u.at) <= STILL
            })
    }
    /// The same for the texts of a full defense.
    pub(in crate::gate) fn firm(&self, d: Defense) -> bool {
        matches!(d, Defense::Parry(_)) && self.unmoved()
    }

    // The Raven signet.

    /// This Riposte is not bound to the foe that has opened itself.
    pub(in crate::gate) fn loose(&self, a: Follow) -> bool {
        a.attack == Attack::Riposte && a.relic.is_none() && self.relic(HERO, Item::Raven)
    }

    /// Nor do the others who stand around him make it any harder. A second
    /// action would be out of the question as soon as there are two of them.
    pub(in crate::gate) fn unhindered(&self, k: Attack) -> bool {
        k == Attack::Riposte && self.relic(HERO, Item::Raven)
    }
    /// A quick plan names no foe for its Riposte, so it is meant for the one
    /// who attacks. If that one cannot be struck it goes to another.
    pub(in crate::gate) fn aim_riposte(&self, mut s: Series) -> Series {
        if !self.relic(HERO, Item::Raven) {
            return s;
        }
        let first = self.plan_target().filter(|&i| i >= self.team());
        for n in 1..s.0.len() {
            if s.0[n] != Some(Step::Attack(Attack::Riposte, None)) {
                continue;
            }
            let now = self.moment(s, n);
            let fits = first
                .into_iter()
                .chain(self.team()..self.units.len())
                .find(|&i| {
                    let u = &self.units[i];
                    let f = self.planned(Attack::Riposte, Some(i), now);
                    u.alive()
                        && u.engaged
                        && !u.dormant()
                        && !u.unseen()
                        && !self.oath_blocks(i)
                        && self.in_reach(f, i)
                        && Attack::Riposte.allowed_in_series(f, self.profile(i))
                });
            if fits != first {
                s.0[n] = Some(Step::Attack(Attack::Riposte, fits));
            }
        }
        s
    }
    fn in_reach(&self, f: Fighter, to: usize) -> bool {
        let far = self.range(to) / METRE;
        Attack::Riposte.range_penalty(f.weapon, far).is_some()
    }
    /// Why the Riposte at hand cannot go to this foe.
    pub(in crate::gate) fn riposte_lacks(&self, to: usize) -> &'static str {
        let f = self.attack_profile(Attack::Riposte, to);
        if self.in_reach(f, to) && Attack::Riposte.difficulty(f, self.profile(to)) >= 10 {
            "The attack would reach difficulty 10."
        } else {
            "Riposte needs a foe within reach."
        }
    }

    /// Say so in the log when it is his turn to choose one.
    pub(in crate::gate) fn note_choice(&mut self, a: Follow, to: usize) {
        let other = |i| i != to && self.possible(a.attack, i);
        let choice = to != a.target || (self.team()..self.units.len()).any(other);
        if self.loose(a) && choice {
            let line = "Riposte may strike any foe within reach".into();
            self.relic_log(HERO, Item::Raven, Some(to), line);
        }
    }

    /// What the planner says about a whole plan that this gear changes.
    pub(in crate::gate) fn series_note(&self, s: Series) -> Option<&'static str> {
        let steps = || s.0.into_iter().flatten();
        if s.count() == 0 || s.count() > 1 && !s.template().valid_template() {
            None
        } else if steps().all(|k| matches!(k, Step::Guard(d) if self.firm(d))) {
            Some("Full defense. From the fourth on each loses one more die.")
        } else if s.count() > 1
            && self.relic(HERO, Item::Raven)
            && steps().any(|k| matches!(k, Step::Attack(Attack::Riposte, _)))
        {
            Some("Riposte needs a clean defense. It may strike any foe within reach.")
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests;
