//! What the newer triggers and gifts remember between two blows. It lies on
//! the fighter, so it follows the person and goes into the save.
use super::*;
use choice::{Ask, Pick, Why};
use instinct::Intent;
use pack::Job;
use scorer::Quarry;

#[cfg(test)]
mod tests;

/// How much more a challenge weighs than anybody else, and how much less a
/// hero who slipped away. The pick drops whatever is this far below the best.
const PULL: f32 = 40.;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Marks {
    /// The round of the next two. Zero means never.
    round: u32,
    /// The heroes who hit this foe in that round.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    hitters: Vec<Person>,
    /// Blows this hero stopped in that round with a defence of his own.
    stopped: u8,
    /// The hero this foe keeps facing until its own turn.
    #[serde(skip_serializing_if = "Option::is_none")]
    gaze: Option<Person>,
    /// The hero who challenged this foe.
    #[serde(skip_serializing_if = "Option::is_none")]
    rival: Option<Person>,
    /// The same while the turn runs in which it takes up the challenge.
    #[serde(skip_serializing_if = "Option::is_none")]
    answers: Option<Person>,
    /// The last round in which an ally called this hero forward.
    forward: u32,
}

impl Marks {
    pub(in crate::gate) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save. Nothing comes from a round still ahead, nobody is named
    /// twice, and neither side holds what only the other can have.
    pub(in crate::gate) fn valid(&self, round: u32, hero: bool) -> bool {
        let named = self.gaze.or(self.rival).or(self.answers).is_some();
        self.round <= round
            && self.forward <= round
            && (self.hitters.iter().enumerate()).all(|(n, p)| !self.hitters[..n].contains(p))
            && if hero {
                self.hitters.is_empty() && !named
            } else {
                self.stopped == 0 && self.forward == 0
            }
    }
    /// The page of this round. A new round starts an empty one.
    fn page(&mut self, round: u32) -> &mut Self {
        if self.round != round {
            self.round = round;
            self.hitters.clear();
            self.stopped = 0;
        }
        self
    }
    fn hit_in(&self, round: u32, by: Person) -> bool {
        round > 0 && self.round == round && self.hitters.contains(&by)
    }
    pub(super) fn stopped_in(&self, round: u32) -> u8 {
        if self.round == round { self.stopped } else { 0 }
    }
}

/// A blow somebody rolled for. A crush, a vial or a flame is none.
pub(super) fn rolled(k: Attack, roll: &Roll) -> bool {
    !matches!(
        k,
        Attack::Water | Attack::Vial | Attack::Hold | Attack::Crush | Attack::Jet
    ) && (!roll.dice.is_empty() || k.strafing())
}

/// Stopped by a defence of one's own. A plain miss is none.
pub(super) fn stopped(s: &Strike) -> bool {
    s.defended_by.is_some() && s.attack.successes > 0 && s.defense.successes >= s.attack.successes
}

/// What the triggers ask.
impl Gate {
    pub(in crate::gate) fn off_balance(&self, i: usize) -> bool {
        let c = &self.units[i].condition;
        c.stumble || c.still_unbalanced(self.round)
    }
    pub(super) fn friend_holds(&self, i: usize, f: usize) -> bool {
        self.allies(i).any(|j| {
            (self.rules_of(j).grip).is_some_and(|g| g.foe == f && (g.clinch || g.holder != f))
        })
    }
    pub(super) fn friend_hit(&self, i: usize, f: usize) -> bool {
        let marks = &self.units[f].condition.marks;
        self.allies(i)
            .any(|j| marks.hit_in(self.round, self.called(j)))
    }
    /// Whether a badge on this hero shows a Discipline of his own at work.
    /// What a friend or a foe laid on him is not his.
    pub(in crate::gate) fn discipline_runs(&self, i: usize) -> bool {
        let (u, me) = (&self.units[i], self.called(i));
        let p = &u.condition.powers;
        let (w, t, z) = (u.wild(), u.thought(), u.rites());
        let vitae = match i {
            HERO => self.campaign.vitae(),
            _ => self.campaign.party.others[i - 1].vitality,
        };
        let blood = vitae.is_some_and(|v| {
            v.eyes
                || v.feral && u.f.weapon == Weapon::Feral
                || self.heightened(me)
                || self.servants(me) > 0
                || self.rules_of(i).fortified && u.f.fortitude > 0
        });
        blood
            || p.potence
            || p.speed > 0
            || p.magic.majesty > 0
            || w.wolf
            || w.shelter.is_some()
            || t.mask > 0
            || t.hidden == Some(me)
            || t.fade > 0 && t.faded_by == Some(me)
            || t.sight > 0 && t.astral
            || z.acid
            || z.ward > 0
            || z.familiar
            || z.possessed
    }
    /// Whether this hero wears gear that asks for it, or could still draw some
    /// in this round.
    fn asks(&self, i: usize, cue: Cue) -> bool {
        let bag = &self.kit_bag(i).pieces.0;
        self.equipped_rules(i).any(|(_, r, _)| r.cue == cue)
            || bag.iter().any(|p| p.rules().any(|(_, r)| r.cue == cue))
    }
    /// Who hit whom and what was stopped, as long as somebody's gear asks for
    /// it. Comes after the triggers of the blow, so nobody follows up on himself.
    pub(in crate::gate) fn note_blow(&mut self, e: &Effect) {
        let s = &e.s;
        let (by, at, kind, roll) = if s.counter {
            (e.to, e.who, Attack::Riposte, &s.defense)
        } else {
            (e.who, e.to, e.kind, &s.attack)
        };
        let (team, round) = (self.team(), self.round);
        if s.connected
            && by < team
            && at >= team
            && rolled(kind, roll)
            && (0..team).any(|i| i != by && self.asks(i, Cue::Joined))
        {
            let who = self.called(by);
            let page = self.units[at].condition.marks.page(round);
            if !page.hitters.contains(&who) {
                page.hitters.push(who);
            }
        }
        if e.to < team && e.who >= team && stopped(s) && self.asks(e.to, Cue::Twice) {
            let page = self.units[e.to].condition.marks.page(round);
            page.stopped = page.stopped.saturating_add(1);
        }
    }
    /// The foes in this fight that somebody could still go for.
    fn foes_about(&self) -> impl Iterator<Item = usize> + '_ {
        self.standing()
            .filter(move |&t| !self.units[t].unseen() && !self.units[t].dormant())
    }
    pub(in crate::gate) fn nearest_foe(&self, i: usize) -> Option<usize> {
        let at = self.units[i].at;
        self.foes_about().min_by(|&a, &b| {
            distance(self.units[a].at, at).total_cmp(&distance(self.units[b].at, at))
        })
    }
    fn slot_of(&self, who: Person) -> Option<usize> {
        (0..self.team()).find(|&i| self.units[i].alive() && self.called(i) == who)
    }
    /// Its own turn is running. A hero who waits hands over before the next
    /// one starts.
    fn up_now(&self, t: usize) -> bool {
        self.phase != Phase::Player && self.order.get(self.turn) == Some(&t)
    }
}

/// Turn Its Head and Call the Next.
impl Gate {
    /// Whether another hero still acts before the next turn of this foe.
    fn friend_first(&self, i: usize, t: usize) -> bool {
        if self.units[t].acted || self.up_now(t) {
            return self.allies(i).next().is_some();
        }
        self.order
            .iter()
            .skip(self.turn)
            .take_while(|&&n| n != t)
            .any(|&n| n != i && n < self.team() && self.units[n].alive() && !self.units[n].acted)
    }
    pub(super) fn turn_head(&mut self, i: usize, t: usize) -> Option<String> {
        let who = self.called(i);
        // Two knights side by side leave no open back.
        if self.bound(t)
            || self.shielded(t)
            || self.units[t].condition.marks.gaze == Some(who)
            || !self.friend_first(i, t)
        {
            return None;
        }
        let at = self.units[i].at;
        let u = &mut self.units[t];
        u.condition.face(u.at, at);
        u.condition.marks.gaze = Some(who);
        u.condition.imprint.keep(Gift::Face);
        Some(format!(
            "{} faces {} until its next turn",
            u.name(),
            who.name()
        ))
    }
    fn look_away(&mut self, t: usize) {
        let c = &mut self.units[t].condition;
        c.marks.gaze = None;
        c.imprint.take(Gift::Face);
    }
    /// It keeps the hero in view wherever he walks.
    pub(in crate::gate) fn hold_gazes(&mut self, h: &Handle) {
        for t in self.team()..self.units.len() {
            if !self.units[t].alive() {
                self.look_away(t);
                self.drop_rival(t);
                continue;
            }
            let Some(who) = self.units[t].condition.marks.gaze else {
                continue;
            };
            let Some(i) = self.slot_of(who).filter(|_| !self.bound(t)) else {
                self.look_away(t);
                continue;
            };
            let at = self.units[i].at;
            let u = &mut self.units[t];
            u.condition.face(u.at, at);
            CombatWorld::face(h, u.id, at);
        }
    }
    /// An ally called this hero forward in this round.
    pub(in crate::gate) fn called_up(&self, i: usize) -> bool {
        self.round > 0
            && (self.units.get(i)).is_some_and(|u| u.condition.marks.forward == self.round)
    }
    pub(super) fn call_next(&mut self, i: usize) -> Option<String> {
        if self.order.get(self.turn) != Some(&i) && !self.tied_to_current(i) {
            return None;
        }
        // Everybody who acts in the same moment comes first.
        let mut last = self.turn;
        while self.tied(last, last + 1) {
            last += 1;
        }
        let later = last + 1;
        let waits = |n: usize| self.units[n].alive() && !self.units[n].acted;
        let at = self.units[i].at;
        let ally = self
            .allies(i)
            .filter(|&j| {
                waits(j)
                    && !self.units[j].condition.powers.late
                    && self.order.get(later..).is_some_and(|o| o.contains(&j))
            })
            .min_by(|&a, &b| {
                distance(self.units[a].at, at).total_cmp(&distance(self.units[b].at, at))
            })?;
        let rest = &self.order[later..];
        // It is that hero's turn anyway.
        if rest.iter().copied().find(|&n| waits(n)) == Some(ally) {
            return None;
        }
        let slot = later + rest.iter().position(|&n| n == ally)?;
        self.order.remove(slot);
        self.order.insert(later, ally);
        self.units[ally].condition.marks.forward = self.round;
        Some(format!("{} acts next", self.units[ally].name()))
    }
}

/// Challenge and Slip Away.
impl Gate {
    /// Free to choose whom it goes for.
    fn biddable(&self, t: usize) -> bool {
        let c = &self.units[t].condition;
        let m = &c.powers.magic;
        self.units[t].alive()
            && !self.bound(t)
            && c.boss.portent.is_none()
            && m.wild.rage == 0
            && m.wild.pacified == 0
            && !m.wild.obey
            && m.influence.is_none()
            && m.awe.is_none()
            && !c.nerve.adrift
            && self.giving_way(t).is_none()
    }
    /// Its next turn goes into standing up or loading, or covering fire meets it.
    fn kept_busy(&self, t: usize) -> bool {
        let c = &self.units[t].condition;
        let empty = !c.disarmed
            && self
                .ammo(t)
                .is_some_and(|a| a.loaded.total() == 0 && a.spare > 0);
        c.prone && !self.can_shoot(t)
            || empty
            || (0..self.team()).any(|j| self.rules_of(j).suppression == Some(t))
    }
    /// Whether it would take up a challenge of this hero with walk and weapon.
    /// Mercy on Story comes first.
    fn takes_up(&self, t: usize, i: usize) -> bool {
        let near = || distance(self.units[t].at, self.units[i].at) <= self.reach(t);
        !self.spared(i)
            && self.rate_heroes(t).iter().any(|r| r.0 == i && r.4)
            && (!self.units[t].trudges() || near())
    }
    fn drop_rival(&mut self, t: usize) {
        let c = &mut self.units[t].condition;
        c.marks.rival = None;
        c.imprint.take(Gift::Taunt);
    }
    pub(super) fn dare(&mut self, i: usize, t: usize) -> Option<String> {
        if self.allies(i).next().is_none()
            || self.units[t].condition.marks.rival.is_some()
            || !self.biddable(t)
            || !self.takes_up(t, i)
        {
            return None;
        }
        let who = self.called(i);
        let c = &mut self.units[t].condition;
        c.marks.rival = Some(who);
        c.imprint.keep(Gift::Taunt);
        if !self.units[t].acted && !self.up_now(t) && !self.kept_busy(t) {
            self.heed(t, who);
        }
        Some(format!(
            "{} goes for {} on its next turn",
            self.units[t].name(),
            who.name()
        ))
    }
    /// The plan of this round now names the challenger.
    fn heed(&mut self, t: usize, who: Person) {
        let round = self.round;
        let c = &mut self.units[t].condition;
        let old = std::mem::replace(&mut c.intent, Intent::Press);
        c.post = None;
        c.quarry = Some((round, who));
        if let Some(d) = c.duty.as_mut().filter(|d| d.round == round) {
            d.job = Job::Strike;
            d.planned = false;
            d.hero = Some(who);
            d.ward = None;
        }
        if old != Intent::Press {
            self.chose(
                t,
                Ask::Stance,
                vec![
                    Pick::Stance(Intent::Press).why(Why::Answers),
                    Pick::Stance(old).why(Why::Second),
                ],
            );
        }
    }
    /// Whoever was challenged starts a new round with that in mind.
    pub(in crate::gate) fn heed_rivals(&mut self, pack: &[usize]) {
        for &t in pack {
            let Some(who) = self.units[t].condition.marks.rival else {
                continue;
            };
            let meets = self.slot_of(who).is_some_and(|i| self.takes_up(t, i));
            if meets && self.biddable(t) && !self.kept_busy(t) {
                self.heed(t, who);
            }
        }
    }
    pub(in crate::gate) fn forget_answers(&mut self) {
        for u in &mut self.units {
            u.condition.marks.answers = None;
        }
    }
    pub(in crate::gate) fn answering(&self, t: usize) -> bool {
        self.units[t].condition.marks.answers.is_some()
    }
    /// The turn of whoever is up starts here.
    pub(in crate::gate) fn turn_begins(&mut self) {
        self.forget_answers();
        let n = self.current();
        if n < self.team() {
            // A bought second action is no new turn.
            if !self.units[n].condition.powers.late {
                self.units[n].condition.imprint.take(Gift::Fade);
            }
            return;
        }
        self.look_away(n);
        let Some(who) = self.units[n].condition.marks.rival else {
            return;
        };
        let Some(i) = self.slot_of(who) else {
            self.drop_rival(n);
            return;
        };
        // What binds it now comes first. The challenge waits for a free turn.
        if !self.biddable(n) || self.kept_busy(n) {
            return;
        }
        self.drop_rival(n);
        if self.takes_up(n, i) {
            self.units[n].condition.marks.answers = Some(who);
            self.heed(n, who);
        } else {
            self.log(format!(
                "{} cannot reach {}. The challenge is over.",
                self.units[n].name(),
                who.name()
            ));
        }
    }
    fn slipped_away(&self, i: usize) -> bool {
        self.units[i].condition.imprint.has(Gift::Fade)
    }
    /// A challenge draws this foe. It looks past whoever slipped away while it
    /// can get at somebody else.
    pub(in crate::gate) fn lure(&self, n: usize, rated: &mut [Quarry]) {
        let m = &self.units[n].condition.marks;
        let dared = self
            .sworn_to(n)
            .filter(|_| self.biddable(n))
            .or(m.answers)
            .or(m.rival.filter(|_| self.biddable(n)));
        let best = rated.iter().map(|r| r.1).fold(0., f32::max);
        if let Some(row) = rated
            .iter_mut()
            .find(|r| r.4 && dared == Some(self.called(r.0)) && !self.spared(r.0))
        {
            row.1 = (best * PULL).max(1.);
            row.2 = Why::Dared;
            return;
        }
        let other = rated
            .iter()
            .filter(|r| r.4 && !self.slipped_away(r.0) && !self.spared(r.0))
            .map(|r| r.1)
            .fold(0., f32::max);
        if other > 0. {
            for row in rated.iter_mut().filter(|r| self.slipped_away(r.0)) {
                row.1 = row.1.min(other / PULL);
                row.3 = Why::Slipped;
            }
        }
    }
    /// This foe gets at somebody else, so it leaves the hero alone who slipped away.
    pub(in crate::gate) fn passes_over(&self, n: usize, i: usize) -> bool {
        self.slipped_away(i)
            && self
                .rate_heroes(n)
                .iter()
                .any(|r| r.4 && !self.slipped_away(r.0) && !self.spared(r.0))
    }
    /// Whether a foe still has a turn before the next one of this hero.
    fn foe_first(&self, i: usize) -> bool {
        // After a free strike from hiding his own turn follows at once.
        if self.rules.ambusher() == Some((i, true)) {
            return false;
        }
        self.order.get(self.turn) == Some(&i)
            || self.units[i].acted
            || (self.order.iter().skip(self.turn))
                .take_while(|&&n| n != i)
                .any(|&n| {
                    let u = &self.units[n];
                    n >= self.team() && u.alive() && !u.acted && !self.up_now(n)
                })
    }
    pub(super) fn slip_away(&mut self, i: usize) -> Option<String> {
        if self.allies(i).next().is_none() || !self.foe_first(i) {
            return None;
        }
        let line = self.prime(i, Gift::Fade)?;
        let (me, round) = (self.called(i), self.round);
        let after: Vec<usize> = self
            .standing()
            .filter(|&t| {
                let c = &self.units[t].condition;
                !self.units[t].acted
                    && !self.up_now(t)
                    && !self.bound(t)
                    && c.marks.rival != Some(me)
                    && self.duty(t).is_some_and(|d| {
                        d.hero == Some(me) && matches!(d.job, Job::Strike | Job::Cover | Job::Pin)
                    })
            })
            .collect();
        for t in after {
            let rated = self.rate_heroes(t);
            let best = rated.iter().max_by(|a, b| a.1.total_cmp(&b.1));
            let Some(who) = best.map(|r| self.called(r.0)).filter(|&w| w != me) else {
                continue;
            };
            let c = &mut self.units[t].condition;
            c.quarry = Some((round, who));
            if let Some(d) = &mut c.duty {
                d.hero = Some(who);
                if d.job == Job::Pin {
                    d.job = Job::Strike;
                }
            }
        }
        Some(line)
    }
}

/// Contagion and Quick Hands.
impl Gate {
    /// What the first foe suffers from and the other one does not yet.
    fn catching(&self, from: usize, to: usize) -> [bool; 3] {
        let (a, b) = (&self.units[from].condition, &self.units[to].condition);
        [
            a.stumble && !b.stumble,
            a.hobbled && !b.hobbled,
            // Ravens stay with their prey.
            a.distracted > 0 && a.distracted >= self.round && !b.still_distracted(self.round),
        ]
    }
    pub(super) fn spread_mark(&mut self, t: usize) -> Option<String> {
        let at = self.units[t].at;
        let near = |n: usize| distance(self.units[n].at, at);
        let n = self
            .foes_about()
            .filter(|&n| n != t && near(n) <= 3. * METRE && self.catching(t, n).contains(&true))
            .min_by(|&a, &b| near(a).total_cmp(&near(b)))?;
        let new = self.catching(t, n);
        let (until, now) = {
            let c = &self.units[t].condition;
            (c.distracted, c.distracted_now)
        };
        let u = &mut self.units[n];
        let c = &mut u.condition;
        c.stumble |= new[0];
        c.hobbled |= new[1];
        if new[2] {
            (c.distracted, c.distracted_now) = (until, now);
        }
        let took: Vec<_> = ["stumble", "half speed", "distraction"]
            .into_iter()
            .zip(new)
            .filter_map(|(name, on)| on.then_some(name))
            .collect();
        Some(format!("{} also takes {}", u.name(), took.join(", ")))
    }
    /// Waits for the next change of weapon. Bare hands have none to change.
    pub(super) fn quicken(&mut self, i: usize) -> Option<String> {
        let bag = self.kit_bag(i);
        if bag.get(Slot::Main).is_none() && bag.get(Slot::Ranged).is_none() {
            return None;
        }
        self.prime(i, Gift::Swap)
    }
    /// Quick Hands pays for this change of weapon.
    pub(in crate::gate) fn free_swap(&self, p: Plan) -> bool {
        matches!(p, Plan::Swap | Plan::Sheathe | Plan::Dual)
            && self.phase == Phase::Player
            && self.hero().condition.imprint.has(Gift::Swap)
    }
    /// Nothing of this outlasts the fight.
    pub(in crate::gate) fn marks_over(&mut self) {
        for u in &mut self.units {
            let c = &mut u.condition;
            c.marks = Marks::default();
            for g in [Gift::Face, Gift::Taunt, Gift::Fade, Gift::Swap] {
                c.imprint.take(g);
            }
        }
    }
}
