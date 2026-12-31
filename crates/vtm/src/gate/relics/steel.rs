//! The Long Count, the Evil Axe and the Sister Blades.
use super::*;
use series::Step;
use tactics::Plan;

#[cfg(test)]
mod tests;

/// How far the axe looks for its next body.
const SWING: f32 = 2. * METRE;
/// Damage dice for whoever pulls a blade out.
const PULLED: u8 = 2;
const LAST_ALREADY: &str = "You act last already. Act now and you act first in the next round.";
const BLADE_OUT: &str = "One blade is out. It is back in your hand next round.";

/// The rules of these three.
pub(super) struct Steel;
impl Part for Steel {
    /// A thrown blade is back in its hand.
    fn round(&self, g: &mut Gate) {
        for u in &mut g.units {
            u.condition.relics.steel.blade = None;
        }
    }
    fn order(&self, g: &mut Gate) {
        let before = g.round.saturating_sub(1);
        for i in 0..g.team().min(g.units.len()) {
            let r = &g.units[i].condition.relics;
            let due = before > 0 && r.steel.lasted == before && r.early != before;
            if due && g.relic(i, Item::LongCount) && g.go_first(i) {
                g.relic_log(i, Item::LongCount, None, "Acts first in this round".into());
            }
        }
    }
    fn dice(&self, g: &Gate, a: &Aimed, d: &mut Dice) {
        if draws(a.kind) && g.may_pull(a.who, a.to) {
            d.damage("Blade in the wound", PULLED);
        }
    }
    fn settled(&self, g: &mut Gate, _h: &Handle, b: &Blow) {
        g.drive_axe(b);
        g.move_blade(b);
    }
    /// Whoever acts after the wearer takes the last place from him.
    fn turn_over(&self, g: &mut Gate, who: usize, t: Turn) {
        if t != Turn::Regular {
            return;
        }
        let (round, team) = (g.round, g.team());
        for u in g.units.iter_mut().take(team) {
            let m = &mut u.condition.relics.steel;
            if m.lasted == round {
                m.lasted = 0;
            }
        }
        if g.relic(who, Item::LongCount) {
            g.units[who].condition.relics.steel.lasted = round;
        }
    }
    fn refuses(&self, g: &Gate, p: Plan, _to: Option<usize>) -> Option<&'static str> {
        if p == Plan::Delay {
            return g.last_already().then_some(LAST_ALREADY);
        }
        if g.round == 0 || g.hero().condition.relics.steel.threw != g.round {
            return None;
        }
        let all = steps(p);
        let throw = all
            .iter()
            .any(|s| matches!(s, Step::Attack(k, _) if throws(*k)));
        (throw && g.in_hand(Item::SisterBlades, all.contains(&Step::Draw))).then_some(BLADE_OUT)
    }
    fn words(&self, g: &Gate, p: Plan, to: Option<usize>, out: &mut Vec<String>) {
        if p == Plan::Delay {
            out.extend(g.count_words().map(String::from));
            return;
        }
        out.extend(g.axe_words(p, to));
        g.blade_words(p, to, out);
    }
}

/// A plan step by step, in the order in which it was put together.
fn steps(p: Plan) -> Vec<Step> {
    let strike = Step::Attack(Attack::Strike, None);
    match p {
        Plan::Single(k) => vec![Step::Attack(k, None)],
        Plan::Guard(d) => vec![Step::Guard(d)],
        Plan::Pair(d, k) => vec![Step::Guard(d), Step::Attack(k, None)],
        Plan::Rise(true) => vec![Step::Rise, strike],
        Plan::Ready(true) => vec![Step::Draw, strike],
        Plan::Series(s) => s.0.into_iter().flatten().collect(),
        _ => Vec::new(),
    }
}
fn throws(k: Attack) -> bool {
    matches!(k.aimed(), Some((Delivery::Throw, _, _)))
}
/// A hold, a drink and a blow at the weapon do not wound.
fn wounds(k: Attack) -> bool {
    !matches!(k, Attack::Hold | Attack::Feed(_) | Attack::Disarm)
}
/// Only a blow from close up that wounds pulls a blade out.
fn draws(k: Attack) -> bool {
    !k.ranged() && wounds(k)
}

impl inventory::Bag {
    /// One blade is thrown and its sister stays in the hand.
    pub(in crate::gate) fn keeps_thrown(&self) -> bool {
        self.get(Slot::Main) == Some(Item::SisterBlades)
    }
}

impl Gate {
    /// The hero in control has this weapon in hand, or draws it first.
    fn in_hand(&self, item: Item, drawn: bool) -> bool {
        self.relic(HERO, item)
            || drawn && !self.hero().wolf_form() && self.campaign.bag.get(Slot::Main) == Some(item)
    }

    /// The hero in control wears the ring and nobody acts after him.
    fn last_already(&self) -> bool {
        self.round > 0
            && self.phase == Phase::Player
            && self.current() == HERO
            && !self.hero().acted
            && !self.late_action()
            && self.rules.extra.is_none()
            && self.rules.surprise.is_none()
            && !self.went_first(HERO)
            && self.relic(HERO, Item::LongCount)
            && self
                .order
                .iter()
                .skip(self.turn + 1)
                .all(|&i| !self.units[i].alive() || self.units[i].acted)
    }
    fn count_words(&self) -> Option<&'static str> {
        if self.round == 0 || !self.relic(HERO, Item::LongCount) || self.last_already() {
            return None;
        }
        Some(if self.went_first(HERO) {
            "The ring put you first this round. It rests in the next one."
        } else {
            "Act last and you act first in the next round."
        })
    }

    /// Whom the axe strikes after a kill from this place: the nearest body
    /// that a swing can reach, friend or foe. Nobody when he has no dice left
    /// for a second action.
    fn next_body(&self, who: usize, at: Pos, dead: usize) -> Option<usize> {
        let far = |i: usize| distance(at, self.units[i].at);
        let next = (0..self.units.len())
            .filter(|&i| {
                let u = &self.units[i];
                let open = if i < self.team() {
                    !u.thought().shelter() && !u.wild().ignores(Attack::Strike, self.profile(who))
                } else {
                    let sworn = who == HERO && self.oath_blocks(i);
                    u.engaged && !u.dormant() && !u.unseen() && !sworn
                };
                i != who && i != dead && u.alive() && open && far(i) <= SWING
            })
            .min_by(|&a, &b| far(a).total_cmp(&far(b)))?;
        let mut f = self.profile(who);
        f.mods.step = 2;
        let f = self.offense_profile(who, Attack::Strike, next, f);
        (f.attack_pool(Attack::Strike) > 0).then_some(next)
    }
    /// The first kill of the fight forces the axe on. With nobody near it
    /// waits for the next one.
    fn drive_axe(&mut self, b: &Blow) {
        let killer = if b.s.counter { b.to } else { b.who };
        let first = b.killed
            && killer < self.team()
            && b.victim() >= self.team()
            && self.units[killer].condition.relics.steel.axe == 0
            && self.relic(killer, Item::EvilAxe);
        if !first {
            return;
        }
        let Some(next) = self.next_body(killer, self.units[killer].at, b.victim()) else {
            return;
        };
        if self.earn(killer, Item::EvilAxe, next, true) {
            self.units[killer].condition.relics.steel.axe = self.round;
            let line = format!(
                "The kill drives it on. When the round ends it strikes {}",
                self.log_name(next)
            );
            self.relic_log(killer, Item::EvilAxe, Some(next), line);
        }
    }
    /// Where the hero in control stands when this blow falls, see `approach`.
    /// Nobody can tell when others crowd that place or the way has a bend.
    fn struck_from(&self, k: Attack, to: usize) -> Option<Pos> {
        let (me, foe) = (self.hero().at, self.units[to].at);
        let f = self.attack_profile(k, to);
        let (gap, reach) = (self.range(to), k.range(f.weapon) * METRE);
        if k.ranged() || f.mods.step > 1 || gap <= reach {
            return Some(me);
        }
        let near = |p: Pos, far: f32| {
            let mut all = self.units.iter().enumerate();
            all.any(|(i, u)| i != HERO && i != to && u.alive() && distance(u.at, p) < far)
        };
        let edge = nav::mix(foe, me, (reach - 3.) / gap);
        if near(edge, 51.) {
            return None;
        }
        let way = self.map.route(&self.map.tree(me), me, foe)?;
        let at = if near(foe, reach + 51.) {
            edge
        } else {
            self.arrival(to, reach)
        };
        (nav::length(me, &way) <= gap + 1.).then_some(at)
    }
    /// This foe may come with bare hands, so a parry can strike back at it.
    /// The attack at hand is known, later ones are not.
    fn comes_bare(&self, foe: usize) -> bool {
        let weapon = self.profile(foe).weapon;
        if self.phase == Phase::React && foe == self.current() {
            return self.maneuver().unarmed(weapon);
        }
        let special = self.signature(foe).map(|s| s.0);
        let u = &self.units[foe];
        u.engaged
            && u.alive()
            && (self.plain_attack(foe).0.unarmed(weapon)
                || special.is_some_and(|k| k.unarmed(weapon)))
    }
    /// This step of a plan can kill. A guard waits for everybody.
    fn may_kill(&self, s: Step, to: Option<usize>) -> bool {
        match s {
            Step::Attack(k, own) => {
                let foe = own.or(to).filter(|&i| i >= self.team());
                wounds(k) && foe.is_none_or(|i| k.damage_pool(self.attack_profile(k, i), 1) > 0)
            }
            Step::Guard(Defense::Parry(_)) => {
                (self.team()..self.units.len()).any(|i| self.comes_bare(i))
            }
            _ => false,
        }
    }
    fn axe_words(&self, p: Plan, to: Option<usize>) -> Option<String> {
        if self.hero().condition.relics.steel.axe != 0 {
            return None;
        }
        let all = steps(p);
        if !self.in_hand(Item::EvilAxe, all.contains(&Step::Draw))
            || !all.iter().any(|&s| self.may_kill(s, to))
        {
            return None;
        }
        let some = "First kill: then strikes the nearest body within 2 m.";
        if self.round == 0 {
            return Some(some.into());
        }
        let foes = self.units[self.team()..].iter();
        if foes.filter(|u| u.engaged && u.alive()).count() < 2 || !self.may_earn(HERO) {
            return None;
        }
        // Only a blow that falls now has its place already.
        let (at, dead) = match (p, to) {
            (Plan::Single(k), Some(to)) if to >= self.team() => (self.struck_from(k, to), to),
            (Plan::Guard(_), _)
                if self.phase == Phase::React && self.comes_bare(self.current()) =>
            {
                (Some(self.hero().at), self.current())
            }
            _ => (None, HERO),
        };
        let Some(at) = at else {
            return Some(some.into());
        };
        match self.next_body(HERO, at, dead) {
            Some(next) => Some(format!("Kill: then strikes {}.", self.log_name(next))),
            // A guard stands on, and by then somebody may be near.
            None => matches!(p, Plan::Guard(_)).then(|| some.into()),
        }
    }

    /// What a foe remembers after this blow. A blade sticks once in a fight,
    /// and the first close blow of an ally pulls it out.
    fn blade_after(&self, mut m: Memory, who: usize, kind: Attack, s: &Strike) -> Memory {
        if who >= self.team() || !s.connected || s.counter {
            return m;
        }
        let me = self.units[who].person;
        let rolled = !s.damage.dice.is_empty() || s.damage.successes > 0;
        if throws(kind) {
            if m.bled == 0 && self.relic(who, Item::SisterBlades) {
                m.blade = me;
            }
        } else if draws(kind) && rolled && m.blade.is_some() && m.blade != me {
            m.blade = None;
            m.bled = self.round;
        }
        m
    }
    /// Whose blade is stuck in this foe, with the blows that still wait for
    /// the end of a tie.
    pub(in crate::gate) fn blade_in(&self, foe: usize) -> Option<Person> {
        let m = self.units[foe].condition.relics.steel.clone();
        self.rules
            .effects
            .iter()
            .filter(|e| e.to == foe)
            .fold(m, |m, e| self.blade_after(m, e.who, e.kind, &e.s))
            .blade
    }
    /// A close blow of this hero pulls somebody else's blade out of this foe.
    fn may_pull(&self, who: usize, foe: usize) -> bool {
        who < self.team()
            && (self.team()..self.units.len()).contains(&foe)
            && self
                .blade_in(foe)
                .is_some_and(|p| self.units[who].person != Some(p))
    }
    fn move_blade(&mut self, b: &Blow) {
        let team = self.team();
        if self.round == 0 || b.who >= team || b.to < team {
            return;
        }
        let old = self.units[b.to].condition.relics.steel.clone();
        let mut new = self.blade_after(old.clone(), b.who, b.kind, &b.s);
        if !self.units[b.to].alive() {
            new.blade = None;
        }
        let name = self.log_name(b.to);
        let line = if throws(b.kind) && self.relic(b.who, Item::SisterBlades) {
            self.units[b.who].condition.relics.steel.threw = self.round;
            if new.blade.is_some() {
                format!("The blade stays in {name} until the round ends")
            } else {
                "The blade is back in the hand next round".into()
            }
        } else if new.bled != old.bled {
            format!("Pulls the blade out of {name} for {PULLED} more damage dice")
        } else {
            return;
        };
        self.units[b.to].condition.relics.steel = new;
        self.relic_log(b.who, Item::SisterBlades, Some(b.to), line);
    }
    /// Somebody else of the party still has a blow to come in this round.
    fn ally_to_come(&self) -> bool {
        (0..self.team()).filter(|&i| i != HERO).any(|i| {
            let u = &self.units[i];
            u.alive()
                && (self.round == 0
                    || !u.acted
                    || u.condition.powers.pending > 0
                    || !self.rules_of(i).queue.is_empty())
        })
    }
    fn blade_words(&self, p: Plan, to: Option<usize>, out: &mut Vec<String>) {
        let all = steps(p);
        for (n, s) in all.iter().enumerate() {
            let &Step::Attack(k, own) = s else { continue };
            let foe = own
                .or(to)
                .filter(|i| (self.team()..self.units.len()).contains(i));
            if throws(k) && self.in_hand(Item::SisterBlades, all.contains(&Step::Draw)) {
                // A later throw falls when the round is as good as over.
                let fresh = foe.is_none_or(|i| self.units[i].condition.relics.steel.bled == 0);
                if n == 0 && fresh && self.team() > 1 {
                    out.push(if self.ally_to_come() {
                        format!("Hit: the next ally up close this round deals {PULLED} more dice.")
                    } else {
                        "No ally acts after you this round to pull it out.".into()
                    });
                }
                out.push("The blade is back in your hand next round.".into());
            } else if draws(k)
                && foe.is_some_and(|i| {
                    self.may_pull(HERO, i) && k.damage_pool(self.attack_profile(k, i), 1) > 0
                })
            {
                out.push(format!("Pulls the blade out: {PULLED} more damage dice."));
            }
        }
    }
}

pub(super) fn bans(_item: Item, _b: Ban) -> Option<&'static str> {
    None
}

/// What these three remember, see `State`. All numbers are rounds, zero means never.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    /// On a hero: the last round in which he was the last to act.
    #[serde(skip_serializing_if = "never")]
    pub lasted: u32,
    /// On a hero: the round of the kill that forced the axe on.
    #[serde(skip_serializing_if = "never")]
    pub axe: u32,
    /// On a hero: the last round in which he threw one of the blades.
    #[serde(skip_serializing_if = "never")]
    pub threw: u32,
    /// On a foe: the round in which an ally pulled a blade out of it.
    #[serde(skip_serializing_if = "never")]
    pub bled: u32,
    /// On a foe: whose blade is stuck in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blade: Option<Person>,
}
impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, round: u32, hero: bool) -> bool {
        let own = [self.lasted, self.axe, self.threw];
        self.bled <= round
            && own.iter().all(|&n| n <= round && (hero || n == 0))
            && (!hero || self.bled == 0 && self.blade.is_none())
    }
}

pub(super) const LONG_COUNT: Card = Card {
    cue: "Act last in a round",
    result: "Act first in the next",
    rule: "Last to act in a round, first to act in the next. A turn you put off counts, a turn you \
        end unused does not.",
    price: "Never two rounds running.",
};
pub(super) const EVIL_AXE: Card = Card {
    cue: "First kill of a fight",
    result: "Strike the nearest body within 2 m, friend or foe",
    rule: "Your first kill each fight forces one more swing at the end of the round, at the \
        nearest body within 2 m, friend or foe, at the usual cost of a second action. With nobody \
        near it waits for the next kill.",
    price: "It strikes a companion too, but never takes the last health level.",
};
pub(super) const SISTER_BLADES: Card = Card {
    cue: "Throw a blade that hits",
    result: "Next ally to hit that foe up close deals 2 more dice",
    rule: "A blade you throw stays in the foe until the round ends. The next ally to hit it up \
        close pulls it out and rolls 2 more damage dice, once on each foe. Then the blade is back \
        in your hand.",
    price: "One throw each round. The other blade stays in your hand.",
};
