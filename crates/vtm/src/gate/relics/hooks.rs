//! Where a fight asks the relics. The engine calls the functions of `Gate`
//! here, each of them asks every `Part`, and a part answers with a rule. While
//! nobody has anything with a rule, nothing is asked and nothing changes.
//! Many plain weapons have one, so a part looks for its item first and stays
//! cheap and silent without it.
use super::*;
use series::Moment;
use tactics::Plan;

/// At most this many attack dice from gear that depend on the situation.
const ATTACK_DICE: u8 = 4;
/// At most this many extra damage dice from relics on one blow.
const DAMAGE_DICE: u8 = 2;

/// One attack about to be rolled or shown.
#[derive(Clone, Copy)]
pub(in crate::gate) struct Aimed {
    pub who: usize,
    pub to: usize,
    pub kind: Attack,
    /// What earlier steps of the same plan have changed.
    pub now: Moment,
}

/// What the relics do to the dice of one attack. The limits come afterwards.
#[derive(Default)]
pub(in crate::gate) struct Dice {
    attack: Vec<(&'static str, i8)>,
    damage: Option<(&'static str, u8)>,
    harmless: bool,
    bypass: bool,
    precise: bool,
}
// The rules in ward, tricks and steel call these.
#[allow(dead_code)]
impl Dice {
    /// Attack dice, up or down, with the line the breakdown shows.
    pub(in crate::gate) fn attack(&mut self, why: &'static str, dice: i8) {
        self.attack.push((why, dice));
    }
    /// Extra damage dice. The larger of two answers counts.
    pub(in crate::gate) fn damage(&mut self, why: &'static str, dice: u8) {
        if self.damage.is_none_or(|(_, n)| dice > n) {
            self.damage = Some((why, dice));
        }
    }
    /// The kick or the sweep lands and does no damage.
    pub(in crate::gate) fn harmless(&mut self) {
        self.harmless = true;
    }
    /// Whatever the target wears does not count. The breakdown says so.
    pub(in crate::gate) fn bypass(&mut self) {
        self.bypass = true;
    }
    /// The place a called shot aims at adds no difficulty.
    pub(in crate::gate) fn precise(&mut self) {
        self.precise = true;
    }
}

/// A blow after its wound and its fall. Ties are settled together, so several
/// can arrive at once.
#[derive(Clone)]
#[allow(dead_code)]
pub(in crate::gate) struct Blow {
    pub who: usize,
    pub to: usize,
    pub kind: Attack,
    pub s: Strike,
    /// Struck in a later action of the round.
    pub follow: bool,
    /// The relic that gave this strike, or the stone of the style that did.
    pub by: Option<Item>,
    /// It took the target off its feet.
    pub fell: bool,
    /// It was the blow that killed `victim`.
    pub killed: bool,
    /// The ally for whom it was meant before somebody stepped in.
    pub meant: Option<Person>,
    /// Levels beyond what it took to kill `victim`.
    pub spare: u8,
    /// Metres between the two before anybody was moved.
    pub away: f32,
    /// The wound stays. It closes on somebody who rises again.
    pub stays: bool,
}
impl Blow {
    /// Who takes the wound. A parry can turn the blow back on the attacker.
    pub(in crate::gate) fn victim(&self) -> usize {
        if self.s.counter { self.who } else { self.to }
    }
}

/// How a turn ended. A turn lost to a daze or a hold is not reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Turn {
    /// A place in the line, and something was done with it. Waiting for a
    /// later place is part of it.
    Regular,
    /// A place in the line, and nothing was done.
    Passed,
    /// The late action of Celerity.
    Late,
    /// A second swing at the end of the round, or the second turn of a bargain.
    Extra,
    /// The free action of an ambush.
    Ambush,
}

/// The rules of some relics. Whatever a part leaves out stays as it is. It is
/// asked about everybody, so it looks for the wearer with `Gate::relic`.
pub(in crate::gate) trait Part {
    /// A round begins. Nobody has a place in the line yet.
    fn round(&self, _g: &mut Gate) {}
    /// The line of the round stands. `Gate::go_first` changes it.
    fn order(&self, _g: &mut Gate) {}
    /// Who steps in when this foe is about to strike `to` from close up.
    fn meets(&self, _g: &Gate, _foe: usize, _to: usize) -> Option<(usize, Item)> {
        None
    }
    /// The dice of one attack by a hero, for the roll and for every forecast.
    fn dice(&self, _g: &Gate, _a: &Aimed, _d: &mut Dice) {}
    /// A blow has been rolled. Nobody is wounded yet.
    fn strike(&self, _g: &Gate, _hit: &Impact, _s: &mut Strike) {}
    /// The hero in control rolled this blow. Does the turn go on after it?
    fn keeps(&self, _g: &Gate, _hit: &Impact, _s: &Strike) -> Option<Item> {
        None
    }
    /// A blow has done its work: the wound, the fall and the death are there.
    fn settled(&self, _g: &mut Gate, _h: &Handle, _b: &Blow) {}
    /// Somebody's turn is over, a hero's or a foe's.
    fn turn_over(&self, _g: &mut Gate, _who: usize, _t: Turn) {}
    /// The fight is over. The record is still there and goes next.
    fn over(&self, _g: &mut Gate) {}
    /// Why the hero in control cannot do this now. It must not ask `can_plan`,
    /// `possible` or `can_guard`, they ask here.
    fn refuses(&self, _g: &Gate, _p: Plan, _to: Option<usize>) -> Option<&'static str> {
        None
    }
    /// Lines for the forecast of this command of the hero in control.
    fn words(&self, _g: &Gate, _p: Plan, _to: Option<usize>, _out: &mut Vec<String>) {}

    // For the rules in blows.
    /// Somebody's own turn begins, a hero's or a foe's.
    fn begins(&self, _g: &mut Gate, _who: usize) {}
    /// Somebody has walked so many metres and stands again. Whatever the walk
    /// was for comes next. True if this ended the turn.
    fn walked(&self, _g: &mut Gate, _h: &Handle, _who: usize, _metres: f32) -> bool {
        false
    }
    // styles/tide.rs, vigil.rs and communion.rs
    /// The hero in control has rolled a whole attack, every body of a spray or
    /// blast included. Its wounds may still wait. `alone` says that it was
    /// neither part of a series nor a second swing.
    fn rolled(&self, _g: &mut Gate, _to: usize, _kind: Attack, _alone: bool) {}
    // styles/vigil.rs
    /// The hero in control spends the action on the guard that now stands.
    fn guards(&self, _g: &mut Gate) {}
}

/// The relics come first, then what has woken, then the styles of the gems.
pub(super) const PARTS: &[&dyn Part] = &[
    &ward::Ward,
    &tricks::Tricks,
    &steel::Steel,
    &holds::Holds,
    &answers::Answers,
    &blows::Blows,
    &bargains::Bargains,
    &heirs::Knot,
    &heirs::Conrad,
    &heirs::Finger,
    &heirs::Pelt,
    &heirs::Jacket,
    &heirs::Bracelet,
    &heirs::Hood,
    &styles::Hedge,
    &styles::Beats,
    &styles::Tide,
    &styles::Vigil,
    &styles::Communion,
    &styles::Rosary,
    #[cfg(test)]
    &tests::Probe,
];

impl Gate {
    /// A hero has something with a rule of its own or enough stones for a style,
    /// or somebody still remembers what one did.
    pub(in crate::gate) fn relics_about(&self) -> bool {
        self.units.iter().any(|u| !u.condition.relics.empty())
            || (0..self.team().min(self.units.len()))
                .map(|i| self.kit_bag(i))
                .any(|bag| {
                    bag.ruled().next().is_some()
                        || bag.bargains().next().is_some()
                        || bag.colours().any()
                })
    }
    /// A round begins. Whatever a hero wears now has its price from here on.
    pub(in crate::gate) fn relic_round(&mut self) {
        for u in &mut self.units {
            let r = &mut u.condition.relics;
            r.passed = None;
            r.kept = 0;
        }
        for i in 0..self.team() {
            self.owe(i);
        }
        if self.relics_about() {
            for p in PARTS {
                p.round(self);
            }
        }
    }
    /// The line of the round stands. An ambusher still comes before everybody.
    pub(in crate::gate) fn relic_order(&mut self) {
        if self.relics_about() {
            for p in PARTS {
                p.order(self);
            }
        }
    }
    /// Somebody's own turn begins.
    pub(in crate::gate) fn relic_begins(&mut self, who: usize) {
        if self.relics_about() {
            for p in PARTS {
                p.begins(self, who);
            }
        }
    }
    /// A walk of this body is over, the way so far counted in `begun`. True if
    /// its turn ended with it.
    pub(in crate::gate) fn relic_walked(&mut self, h: &Handle, who: usize, begun: f32) -> bool {
        if self.round == 0 || !self.relics_about() {
            return false;
        }
        let metres = (self.units[who].condition.moved - begun) / METRE;
        PARTS.iter().any(|p| p.walked(self, h, who, metres))
    }
    /// Puts a hero at the head of the line. Only for `Part::order`. Nobody has
    /// a tie with him in this round.
    pub(in crate::gate) fn go_first(&mut self, i: usize) -> bool {
        let place = self.order.iter().position(|&n| n == i);
        let Some(n) = place.filter(|_| i < self.team() && !self.units[i].acted) else {
            return false;
        };
        self.order.remove(n);
        self.order.insert(0, i);
        self.units[i].condition.relics.early = self.round;
        true
    }
    /// Puts somebody at the end of the line, hero or foe. Only for
    /// `Part::order`. Several stay in the order in which they are put there,
    /// and nobody has a tie with them in this round.
    pub(in crate::gate) fn go_last(&mut self, i: usize) -> bool {
        let place = self.order.iter().position(|&n| n == i);
        let Some(n) = place.filter(|_| !self.units[i].acted) else {
            return false;
        };
        self.order.remove(n);
        self.order.push(i);
        self.units[i].condition.relics.late = self.round;
        true
    }
    /// A blow put this body at the end of the line of this round.
    pub(in crate::gate) fn went_last(&self, i: usize) -> bool {
        self.round > 0
            && self
                .units
                .get(i)
                .is_some_and(|u| u.condition.relics.late == self.round)
    }
    /// A relic put this hero at the head of the line of this round.
    pub(in crate::gate) fn went_first(&self, i: usize) -> bool {
        self.round > 0
            && i < self.team()
            && self
                .units
                .get(i)
                .is_some_and(|u| u.condition.relics.early == self.round)
    }

    /// The dice of the relics for one attack, within the shared limits. Both
    /// the roll and every forecast come through here.
    pub(in crate::gate) fn relic_dice(&self, a: Aimed, f: &mut Fighter) {
        // A weapon that is still to be drawn can have a rule as well.
        if a.who >= self.team() || !(self.relics_about() || a.now.drawn) {
            return;
        }
        let mut d = Dice::default();
        for p in PARTS {
            p.dice(self, &a, &mut d);
        }
        let gifts = self.gift_dice(a.who, a.kind, a.now.used);
        let mut free = ATTACK_DICE.saturating_sub(gifts.iter().map(|&(_, n)| n).sum());
        let mut rows = Vec::new();
        for (why, n) in d.attack {
            let n = n.min(free as i8);
            free -= n.max(0) as u8;
            if n != 0 {
                rows.push((why, n));
            }
        }
        // Three lines is what the breakdown holds, and only those count. A price
        // is never the one that goes.
        while rows.len() > f.mods.relic.attack.len()
            && let Some(last) = rows.iter().rposition(|&(_, n)| n > 0)
        {
            rows.remove(last);
        }
        for (row, (why, n)) in f.mods.relic.attack.iter_mut().zip(rows) {
            *row = Some((why, n));
            if n > 0 {
                f.mods.attack_bonus += n as u8;
            } else {
                f.mods.attack_penalty += n.unsigned_abs();
            }
        }
        f.mods.relic.damage = d
            .damage
            .map(|(why, n)| (why, n.min(DAMAGE_DICE)))
            .filter(|&(_, n)| n > 0);
        f.mods.relic.harmless = d.harmless;
        f.mods.relic.bypass = d.bypass;
        f.mods.relic.precise = d.precise;
    }

    /// A foe is about to strike the hero in control. Somebody may step in, and
    /// from then on everything is about that person: the guard, the dice and
    /// the wound. A blow is passed on once.
    pub(in crate::gate) fn pass_blow(&mut self, h: &Handle, who: usize, kind: Attack) {
        if !self.relics_about() {
            return;
        }
        self.units[who].condition.relics.passed = None;
        let ambush = self.rules.enemy_ambush.is_some_and(|(foe, _)| foe == who);
        let gripped = self.grips().any(|g| g.foe == who);
        if kind.ranged() || kind == Attack::Crush || ambush || gripped {
            return;
        }
        let found = PARTS
            .iter()
            .filter_map(|p| p.meets(self, who, HERO))
            .find(|&(to, _)| self.may_meet(h, who, to, kind));
        let Some((to, item)) = found else {
            return;
        };
        // A stone offers no more than the guard its wearer already holds.
        let stone = item.cut().is_some();
        let settled = self.units[who].condition.settled;
        let meant = self.units[HERO].person;
        self.take_control(to);
        if self.maneuver() != kind {
            self.units[who].condition.settled = Some((self.round, kind));
        }
        if self.maneuver() != kind
            || !self.can_hit(h, who, HERO, kind)
            || self.offense(who, kind, HERO).attack_pool(kind) == 0
            || stone && self.guard_holds(who, kind).is_none()
        {
            self.units[who].condition.settled = settled;
            self.take_control(to);
            return;
        }
        self.units[who].condition.relics.passed = meant;
        if item == Item::Jacket {
            self.lent_jacket(to);
        }
        let name = self.units[to].name();
        let line = if stone {
            self.note_met(HERO);
            format!("Takes the blow meant for {name}")
        } else {
            format!("steps in front of {name}")
        };
        self.relic_log(HERO, item, Some(who), line);
    }
    /// This companion can stand in for the hero in control against this blow.
    fn may_meet(&self, h: &Handle, who: usize, to: usize, kind: Attack) -> bool {
        (1..self.team()).contains(&to)
            && self.units[to].alive()
            && !self.units[to].condition.prone
            && !self.units[to].thought().shelter()
            && !self.units[to].wild().ignores(kind, self.profile(who))
            && self.rules_of(to).grip.is_none()
            && self.can_hit(h, who, to, kind)
    }

    /// A blow has been rolled and nobody is wounded yet.
    pub(in crate::gate) fn relic_strike(&self, hit: &Impact, s: &mut Strike) {
        if self.relics_about() {
            for p in PARTS {
                p.strike(self, hit, s);
            }
            self.spare_friend(hit.who, hit.to, s);
        }
    }
    /// The hero in control has rolled a whole attack.
    pub(in crate::gate) fn relic_rolled(&mut self, to: usize, kind: Attack, alone: bool) {
        if self.relics_about() {
            for p in PARTS {
                p.rolled(self, to, kind, alone);
            }
        }
    }
    /// The hero in control spends the action on a defence.
    pub(in crate::gate) fn relic_guards(&mut self) {
        if self.relics_about() {
            for p in PARTS {
                p.guards(self);
            }
        }
    }
    /// Blows have done their work, in the order in which they were struck.
    pub(in crate::gate) fn relics_settled(&mut self, h: &Handle, blows: &[Blow]) {
        for b in blows {
            for p in PARTS {
                p.settled(self, h, b);
            }
        }
    }
    /// Somebody's turn is over.
    pub(in crate::gate) fn relic_turn_over(&mut self, who: usize, t: Turn) {
        if self.relics_about() {
            for p in PARTS {
                p.turn_over(self, who, t);
            }
            self.units[who].condition.relics.kept = 0;
        }
    }
    /// The player ends a turn without having done anything with it.
    pub(in crate::gate) fn relic_pass(&mut self) {
        if !self.hero().acted
            && self.rules.extra.is_none()
            && !self.goes_on()
            && !self.hero().condition.powers.late
            && !self.second_turn(HERO)
        {
            self.rules.over = Some(Turn::Passed);
        }
    }

    /// Why a relic does not let the hero in control do this. The command, its
    /// reason and its forecast all ask here.
    pub(in crate::gate) fn relic_refusal(
        &self,
        p: Plan,
        to: Option<usize>,
    ) -> Option<&'static str> {
        if !self.relics_about() {
            return None;
        }
        let banned = |b| {
            Item::RELICS
                .iter()
                .filter(|&&r| self.burdened(HERO, r))
                .find_map(|r| r.bans(b))
        };
        let guard = |d| match d {
            Defense::Parry(_) => banned(Ban::Parry),
            Defense::Dodge(_) => banned(Ban::Dodge),
            _ => None,
        };
        let ban = match p {
            Plan::Guard(d) | Plan::Pair(d, _) => guard(d),
            Plan::Series(s) => s.0.iter().flatten().find_map(|s| match s {
                series::Step::Guard(d) => guard(*d),
                _ => None,
            }),
            // Running has a price only while somebody is after him.
            Plan::Run if self.round > 0 => banned(Ban::Run),
            _ => None,
        };
        ban.or_else(|| self.kept_refusal(p))
            .or_else(|| PARTS.iter().find_map(|part| part.refuses(self, p, to)))
    }
    /// What the relics add to the forecast of a command.
    pub(in crate::gate) fn relic_words(&self, p: Plan, to: Option<usize>) -> Vec<String> {
        let mut out = Vec::new();
        if self.relics_about() {
            for part in PARTS {
                part.words(self, p, to, &mut out);
            }
        }
        out
    }

    /// The fight is over. Nobody remembers anything of it, the fallen least.
    pub(in crate::gate) fn relics_over(&mut self) {
        if self.relics_about() {
            for p in PARTS {
                p.over(self);
            }
        }
        self.marks_over();
        let team = self.team();
        for (i, u) in self.units.iter_mut().enumerate() {
            u.condition.relics = State::default();
            if i >= team {
                u.condition.denied = 0;
            }
        }
    }
}
