//! Dark Ages pp. 322, 333 and 343–348. Declare the order before rolling.
//! Guards interrupt incoming attacks. Other extra actions wait for the roster.
use super::{
    tactics::{self, Follow},
    turns::Maneuver,
    *,
};
use serde::{Deserialize, Serialize};

type Preview = Vec<(u8, u8)>;

/// The reasons for a row that is too hard as it stands.
pub(super) const TOO_HARD: &str = "A combined move cannot reach difficulty 10.";
pub(super) const GUARD_TOO_HARD: &str = "A defense in this series would reach difficulty 10.";

pub(super) fn hail_shot(k: Attack) -> bool {
    matches!(k.aimed(), Some((Delivery::Bow, _, _)))
}

/// The difficulty of standing up or drawing beside another action. It has no
/// limit: above ten nothing succeeds.
pub(super) fn nimble(f: Fighter, l: &mut impl Ledger) -> u8 {
    l.note(STANDARD, 4.);
    4 + f.difficulty_penalty_in(l)
}
/// One step of a plan with the fighter whose traits it is rolled with.
pub(super) enum Rolled {
    /// Nothing to roll.
    Free,
    /// Standing up or drawing in a hurry.
    Test(Fighter, Step),
    /// Against the attack of this foe.
    Guard(Fighter, Defense, usize, Attack),
    Attack(Fighter, Attack, usize),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(super) enum Step {
    Reload,
    Attack(Attack, Option<usize>),
    Guard(Defense),
    Rise,
    Draw,
}

impl Step {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Attack(k, _) => k.label(),
            Self::Guard(Defense::Parry(_)) => "Parry",
            Self::Guard(Defense::Dodge(_)) => "Dodge",
            Self::Guard(Defense::Block(_)) => "Block",
            Self::Guard(Defense::None) => "No defense",
            Self::Reload => "Reload",
            Self::Rise => "Stand",
            Self::Draw => "Draw",
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(super) struct Series(pub [Option<Step>; 4]);

impl Series {
    /// Actor positions belong to the current encounter, never to a hotbar preset.
    pub(super) fn template(self) -> Self {
        Self(self.0.map(|step| match step {
            Some(Step::Attack(a, _)) => Some(Step::Attack(a, None)),
            _ => step,
        }))
    }

    /// One and the same move, twice or more.
    pub(super) fn uniform(self) -> bool {
        self.0[1].is_some() && self.0.iter().flatten().all(|&s| Some(s) == self.0[0])
    }

    pub(super) fn valid_template(self) -> bool {
        self.template() == self && self.structure().is_ok_and(|n| n >= 2)
    }

    pub(super) fn full_defense(self) -> bool {
        self.0.iter().flatten().all(|s| matches!(s, Step::Guard(_)))
    }

    /// Several gunshots share the dice and give up the aim.
    fn shots(self) -> u8 {
        self.0
            .iter()
            .flatten()
            .filter(|s| matches!(s, Step::Attack(k, _) if k.fire().is_some()))
            .count() as u8
    }

    pub(super) fn structure(self) -> Result<usize, &'static str> {
        let n = self.0.iter().flatten().count();
        if n == 0 {
            return Err("Choose a first action.");
        }
        let mut attack = None;
        let mut guarded = false;
        for (i, slot) in self.0.into_iter().take(n).enumerate() {
            match slot.ok_or("Fill empty steps in order.")? {
                Step::Rise | Step::Draw | Step::Reload if i != 0 => {
                    return Err("Stand, draw or reload first.");
                }
                Step::Rise | Step::Draw | Step::Reload => {}
                Step::Guard(Defense::Parry(0) | Defense::Dodge(0) | Defense::Block(0)) => {
                    guarded = true
                }
                Step::Guard(_) => return Err("Choose parry, block or dodge."),
                Step::Attack(k, target) => {
                    if target == Some(HERO) {
                        return Err("Choose a foe as the target.");
                    }
                    if !k.legal_fire() || attack.is_some_and(|a| !compatible(a, k)) {
                        return Err("Choose close attacks, separate shots or a hail of arrows.");
                    }
                    match k {
                        Attack::Bite | Attack::Feed(_) | Attack::Crush => {
                            return Err("This attack cannot join a series.");
                        }
                        Attack::Suppress if n > 1 => {
                            return Err("Suppressive fire takes the entire turn.");
                        }
                        Attack::Riposte if !guarded => {
                            return Err("Riposte requires a successful earlier defense.");
                        }
                        Attack::Clinch if i + 1 < n => {
                            return Err(
                                "End with the clinch. It prevents further physical actions.",
                            );
                        }
                        _ => {}
                    }
                    attack = Some(k);
                }
            }
        }
        if guarded
            && self
                .0
                .iter()
                .flatten()
                .any(|s| matches!(s, Step::Attack(Attack::Great, _)))
        {
            return Err("Great blow forbids all defenses this turn.");
        }
        Ok(n)
    }
}

pub(super) fn compatible(a: Attack, b: Attack) -> bool {
    if hail_shot(a) && hail_shot(b) {
        return true;
    }
    if a.spray() || b.spray() {
        return false;
    }
    // Any number of close blows, with or without gunshots among them.
    [a, b].iter().all(|k| !k.ranged() || k.fire().is_some())
}

const NO_COVER: &str = "No cover is near. This dodge leaves you prone.";

/// What the earlier steps of a plan have changed by the time a step is rolled.
/// The default is an action on its own.
#[derive(Clone, Copy, Default)]
pub(super) struct Moment {
    /// Zero for a single action and for full defense.
    pub step: u8,
    /// Gunshots in the whole plan.
    pub shots: u8,
    pub risen: bool,
    pub drawn: bool,
    pub thrown: bool,
    /// An earlier guard of the same plan has answered an attack.
    pub guarded: bool,
    /// An earlier dodge against a shot has found no cover.
    pub fallen: bool,
    /// An earlier roll has taken the Willpower.
    pub rolled: bool,
    pub used: wonders::Used,
    /// The kind of the last attack before it.
    pub manner: Option<relics::styles::Manner>,
}

pub(super) fn counted(defense: Defense, prior: u8) -> Defense {
    match defense {
        Defense::Parry(_) => Defense::Parry(prior),
        Defense::Dodge(_) => Defense::Dodge(prior),
        Defense::Block(_) => Defense::Block(prior),
        Defense::None => Defense::None,
    }
}

impl Gate {
    /// Walk through the steps that the turn will have played before this one.
    /// Every attack but an opening one waits until all others have had their
    /// turn, so the guards of a plan come before it, wherever they stand. The
    /// caller may inspect a draft that is not legal yet.
    pub(super) fn moment(&self, series: Series, index: usize) -> Moment {
        let split = !series.full_defense() && series.0[1].is_some();
        let mut m = Moment {
            step: if split { index as u8 + 1 } else { 0 },
            shots: series.shots(),
            ..Default::default()
        };
        let waits = |i: usize| i > 0 && matches!(series.0[i], Some(Step::Attack(..)));
        let mut order: Vec<usize> = (0..series.0.len()).collect();
        order.sort_by_key(|&i| waits(i));
        for i in order.into_iter().take_while(|&i| i != index) {
            let Some(step) = series.0[i] else {
                continue;
            };
            match step {
                // Loading needs no roll.
                Step::Reload => {}
                Step::Rise => {
                    m.risen = true;
                    m.rolled = true;
                }
                Step::Draw => {
                    m.drawn = true;
                    m.rolled = true;
                }
                Step::Guard(d) => {
                    m.guarded |= split;
                    m.fallen |= i == 0 && matches!(d, Defense::Dodge(_)) && self.dodge_drops();
                    m.rolled = true;
                    m.used.guard(d, self.guard_threat(i == 0).0);
                }
                Step::Attack(k, to) => {
                    // A thrown weapon is still in hand for its own throw.
                    let striker = self.stance_at(m);
                    m.thrown |= matches!(k.aimed(), Some((Delivery::Throw, _, _)));
                    let foe = to
                        .or(self.plan_target())
                        .filter(|&j| j < self.units.len())
                        .map(|j| (j, self.profile(j)));
                    m.rolled |= foe.is_none_or(|(_, v)| !v.mods.immobile);
                    m.used.attack(k, striker, foe);
                    m.manner = Some(relics::styles::Manner::of(k));
                }
            }
        }
        m
    }

    /// The hero's own side at that moment. The real bag, actor, RNG,
    /// ammunition and Willpower stay untouched.
    pub(super) fn stance_at(&self, now: Moment) -> Fighter {
        let u = self.hero();
        let mut f = u.f;
        if (now.drawn || now.thrown) && !u.wolf_form() {
            let mut bag = self.campaign.bag.clone();
            if now.drawn {
                bag.ranged = false;
                bag.sheathed = false;
            }
            if now.thrown && !bag.keeps_thrown() {
                bag.move_worn(Slot::Main, &mut Default::default());
            }
            let gear = Self::fighter_with_gear(&self.campaign, &bag, f.wounds);
            f.mods.kit = gear.mods.kit;
            f.mods.overburdened = gear.mods.overburdened;
            f.mods.parrying_dagger = gear.mods.parrying_dagger;
            f.weapon = gear.weapon;
            f.damage = gear.damage;
            f.shield = gear.shield;
        }
        let mut f = self.profile_from(HERO, f);
        f.mods.step = now.step.max(self.kept_step());
        f.mods.willpower &= !now.rolled;
        if now.risen {
            f.mods.cover = u.condition.cover;
        }
        // A stumble costs one attack only.
        if now.used.attacked() && u.condition.stumble {
            f.mods.undo(Cause::Stumble, 1);
        }
        // The first clash breaks a trance.
        if now.used.clashed()
            && u.hostile()
                .spell
                .is_some_and(|s| s.art == discipline::Gift::Wisp)
        {
            f.mods.undo(Cause::Lights, 1);
        }
        f
    }

    /// The attacker of a planned step. Without a target only his own side counts.
    pub(super) fn planned(&self, k: Attack, to: Option<usize>, now: Moment) -> Fighter {
        let mut f = self.stance_at(now);
        if let Some(i) = to {
            return self.offense_at(HERO, k, i, f, now);
        }
        if !self.unhindered(k) {
            f.outnumbered = self.outnumbered(None);
        }
        self.numbed(HERO, &mut f);
        self.charm_attack(HERO, None, k, now.used, &mut f);
        f
    }

    pub(super) fn series_profile(&self, drawn: bool) -> Fighter {
        self.stance_at(Moment {
            drawn,
            ..Default::default()
        })
    }

    #[cfg(test)]
    pub(super) fn series_attack(&self, kind: Attack, to: usize, step: u8, drawn: bool) -> Fighter {
        let now = Moment {
            step,
            drawn,
            shots: self.rules.shots,
            ..Default::default()
        };
        self.planned(kind, Some(to), now)
    }

    pub(super) fn series_preview(&self, series: Series) -> Result<Vec<(u8, u8)>, &'static str> {
        self.series_steps(series, &mut |_| ())
    }
    /// The same check. `see` gets every step with the fighter it is rolled for.
    pub(super) fn series_steps(
        &self,
        series: Series,
        see: &mut dyn FnMut(Rolled),
    ) -> Result<Vec<(u8, u8)>, &'static str> {
        // Getting up is one whole action, not a split one.
        let rises = series.0 == [Some(Step::Rise), None, None, None];
        if self.late_action() && !rises {
            return Err("Celerity actions cannot be split.");
        }
        if let Some(why) = self.relic_refusal(Plan::Series(series), self.plan_target()) {
            return Err(why);
        }
        let n = series.structure()?;
        if !self.ready()
            || self.hero().acted
            || self.rules.extra.is_some()
            || self.rules.surprise.is_some()
            || self
                .rules
                .grip
                .is_some_and(|g| g.clinch || g.holder != HERO)
        {
            return Err("Combine moves before you act, not in an ambush or while held.");
        }
        match self.phase {
            Phase::React if !matches!(series.0[0], Some(Step::Guard(_))) => {
                return Err("Answer the incoming attack with a defense first.");
            }
            Phase::React => {}
            Phase::Player if self.action_free() => {}
            _ => return Err("Use on your turn or when attacked."),
        }
        let b = &self.campaign.bag;
        let mut prone = self.hero().condition.prone;
        let mut shots = 0;
        let mut projected = b.clone();
        let mut fired = vec![];
        let mut costs = Vec::with_capacity(n);
        let full = series.full_defense();
        let target = self.plan_target();
        for (i, action) in series.0.into_iter().flatten().enumerate() {
            let now = self.moment(series, i);
            let step = now.step;
            if self.hero().wolf_form()
                && (matches!(action, Step::Draw | Step::Reload)
                    || matches!(action, Step::Attack(k, _) if k.ranged()))
            {
                return Err("Leave Wolf Form to use weapons.");
            }
            let (dice, difficulty) = match action {
                Step::Reload => {
                    let gun = b.gun().ok_or("Equip a firearm.")?;
                    if projected.reload(gun) == 0 {
                        return Err("Full magazine or no spare rounds.");
                    }
                    see(Rolled::Free);
                    costs.push((0, 0));
                    continue;
                }
                Step::Rise | Step::Draw => {
                    let rise = action == Step::Rise;
                    if rise && !prone {
                        return Err("You must be prone to stand.");
                    }
                    if !rise && (prone || !b.sheathed && !b.ranged || b.get(Slot::Main).is_none()) {
                        return Err("Stand upright with a sheathed melee weapon or your bow out.");
                    }
                    prone = false;
                    if step == 0 {
                        see(Rolled::Free);
                        costs.push((0, 0));
                        continue;
                    }
                    let mut f = self.profile(HERO);
                    f.outnumbered = self.outnumbered(target);
                    f.mods.step = step;
                    see(Rolled::Test(f, action));
                    (
                        f.active(if rise { f.athletics } else { f.skill }),
                        nimble(f, &mut ()),
                    )
                }
                Step::Guard(d) => {
                    if now.fallen {
                        return Err(NO_COVER);
                    }
                    if prone {
                        return Err("Stand before defending.");
                    }
                    let (who, incoming) = self.guard_threat(i == 0);
                    let d = if full { counted(d, i as u8) } else { d };
                    let f = self.defense_at(who, HERO, d, self.stance_at(now), now);
                    if !f.can_defend(d, incoming, self.profile(who)) {
                        return Err(if f.defense_pool(d) == 0 {
                            "No defense dice. Check your weapon, wounds and action order."
                        } else if step != 0 && f.defense_difficulty(d, incoming) >= 10 {
                            GUARD_TOO_HARD
                        } else {
                            "That defense cannot stop this attack with your current equipment."
                        });
                    }
                    see(Rolled::Guard(f, d, who, incoming));
                    (f.defense_pool(d), f.defense_difficulty(d, incoming))
                }
                Step::Attack(k, chosen) => {
                    let to = chosen
                        .or(target)
                        .filter(|&j| {
                            j != HERO && self.units.get(j).is_some_and(|u| u.engaged && u.alive())
                        })
                        .ok_or("Choose a living foe in this fight.")?;
                    if now.fallen && !k.ranged() {
                        return Err(NO_COVER);
                    }
                    if prone && !k.ranged() {
                        return Err("Stand before making a close attack.");
                    }
                    let f = self.planned(k, Some(to), now);
                    if let Some(s) = k.fire() {
                        if !k.legal_fire()
                            || !projected.fire(s)
                            || k.bypass() && !k.protected(self.profile(to))
                        {
                            return Err("Check weapon, ammunition and target.");
                        }
                        if fired.iter().any(|&(_, t)| t == to) {
                            return Err("Choose a different target for each shot.");
                        }
                        if s.off && !fired.iter().any(|&(g, _)| Some(g) == b.gun()) {
                            return Err("Fire the main gun before the off-hand gun.");
                        }
                        if fired.iter().filter(|&&(g, _)| g == s.gun).count()
                            >= s.gun.profile().rate as usize
                        {
                            return Err("Rate of fire reached.");
                        }
                        fired.push((s.gun, to));
                    } else if !self.equipped_for(k, to, f) {
                        return Err(self.lacks(k, Some(to), f).unwrap_or(tactics::UNAVAILABLE));
                    }
                    if (k.ranged() || i == 0 && n > 1)
                        && self
                            .range_cost(HERO, k, f.weapon, self.range(to) / METRE)
                            .is_none()
                        && self.walk_first(k, to) == 0.
                    {
                        return Err("Move within reach before declaring this attack.");
                    }
                    if hail_shot(k) {
                        shots += 1;
                        if shots > f.archery || u16::from(shots) > b.count(Item::Arrow) {
                            return Err("Hail needs one Archery dot and one arrow for every shot.");
                        }
                    }
                    see(Rolled::Attack(f, k, to));
                    (f.attack_pool(k), k.difficulty(f, self.profile(to)))
                }
            };
            if dice == 0 {
                return Err("An action has no dice left. Check wounds and action order.");
            }
            if step > 0 && difficulty >= 10 {
                return Err(TOO_HARD);
            }
            costs.push((dice, difficulty));
        }
        Ok(costs)
    }

    pub(super) fn checked_series(&self, plan: Plan) -> Result<(Series, Preview), &'static str> {
        let series = self.aim_riposte(Self::as_series(plan)?);
        Ok((series, self.series_preview(series)?))
    }
    /// Every combined move is a list of steps.
    pub(super) fn as_series(plan: Plan) -> Result<Series, &'static str> {
        let strike = Some(Step::Attack(Attack::Strike, None));
        Ok(match plan {
            Plan::Pair(d, k) => Series([
                Some(Step::Guard(d)),
                Some(Step::Attack(k, None)),
                None,
                None,
            ]),
            Plan::Hail(n @ 2..=4) => {
                let mut s = Series::default();
                s.0[..n as usize].fill(Some(Step::Attack(Attack::Shot, None)));
                s
            }
            Plan::Rise(multi) | Plan::Ready(multi) => {
                let action = if matches!(plan, Plan::Rise(_)) {
                    Step::Rise
                } else {
                    Step::Draw
                };
                Series([Some(action), if multi { strike } else { None }, None, None])
            }
            Plan::Series(s) if s.0[1].is_some() => s,
            _ => return Err("Choose two to four actions in order."),
        })
    }

    /// Like a single strike, a combined move may begin with the way to its foe.
    pub(super) fn walks_up(&self, k: Attack) -> bool {
        self.new_screen()
            && self.phase == Phase::Player
            && !k.ranged()
            && !matches!(k, Attack::Bite | Attack::Feed(_) | Attack::Crush)
            && self.movable()
    }
    /// The length of that way. Zero in reach, and where it cannot be walked.
    pub(super) fn walk_first(&self, k: Attack, to: usize) -> f32 {
        if !self.walks_up(k) {
            return 0.;
        }
        let reach = self.attack_range(HERO, k, self.hero().attack_weapon());
        self.walk_ahead(to, reach * METRE)
    }
    /// The metres a row of moves walks before its first strike.
    pub(super) fn row_walk(&self, row: Series) -> f32 {
        match row.0[0] {
            Some(Step::Attack(k, to)) => (to.or(self.plan_target()))
                .filter(|&i| i != HERO && i < self.units.len())
                .map_or(0., |i| self.walk_first(k, i) / METRE),
            _ => 0.,
        }
    }
    /// The moves are declared where the way ends, with the dice left there.
    fn walk_then(&mut self, h: &Handle, mut series: Series, k: Attack, to: usize) {
        let target = self.plan_target();
        for step in series.0.iter_mut().flatten() {
            if let Step::Attack(_, at @ None) = step
                && target != Some(to)
            {
                *at = target;
            }
        }
        self.target = Some(to);
        if self.walk_to(h, HERO, self.units[to].at, Goal::Strike(to, k)) {
            if let Some(w) = &mut self.walk {
                w.then = Some(Plan::Series(series));
            }
            self.note = "Moving in. Right-click to stop.".into();
        } else {
            self.note = "No way to that foe from here.".into();
        }
    }

    pub(super) fn declare_series(&mut self, h: &Handle, plan: Plan) {
        let Ok((series, costs)) = self.checked_series(plan) else {
            return;
        };
        let first = series.0[0].unwrap();
        let target = self.plan_target();
        if let Step::Attack(k, to) = first
            && !self.can_hit(h, HERO, to.or(target).unwrap(), k)
        {
            if self.walks_up(k) {
                self.walk_then(h, series, k, to.or(target).unwrap());
                return;
            }
            self.note = "Go where the first move reaches the foe and sees him.".into();
            return;
        }
        let moves: Vec<_> = series.0.into_iter().flatten().map(Step::label).collect();
        self.log(format!(
            "{} plans {}.",
            self.hero().name(),
            moves.join(", then ")
        ));
        // A failed preparatory roll spends the turn without granting any
        // attacks or reserving a defense with equipment never drawn.
        if matches!(first, Step::Rise | Step::Draw) {
            self.aim = None;
            let (n, d) = costs[0];
            if n > 0 {
                let r = self.wp_roll(n, d);
                let mut f = self.profile(HERO);
                f.mods.step = 1;
                let traits = if first == Step::Rise {
                    dice::athletic(f)
                } else {
                    dice::pool(f, format!("Dexterity {} + Melee {}", f.dex, f.skill), true)
                };
                self.record_test(HERO, first.label(), &r, d, traits, "");
                self.trace(format!("{}   {}", first.label(), dice::action(&r, d)));
                if r.successes == 0 {
                    self.log("Preparation failed. Remaining actions lost.".into());
                    self.close_turn();
                    return;
                }
            }
            if first == Step::Rise {
                self.units[HERO].condition.prone = false;
            } else {
                self.campaign.bag.sheathed = false;
                self.campaign.bag.ranged = false;
                self.refresh(h);
            }
        }
        let full = series.full_defense();
        self.rules.shots = series.shots();
        for (i, action) in series.0.into_iter().flatten().enumerate() {
            let step = i as u8 + 1;
            match action {
                Step::Guard(d) => {
                    self.rules.guards.push_back(if full {
                        (counted(d, i as u8), 0)
                    } else {
                        (d, step)
                    });
                }
                Step::Attack(attack, to) if i > 0 => {
                    if attack == Attack::Riposte {
                        self.rules.riposte_target = to;
                    }
                    self.rules.queue.push_back(Follow {
                        attack,
                        target: to.or(target).unwrap(),
                        step,
                        fixed: to.is_some() || attack.fire().is_some(),
                        forecast: Some(costs[i]),
                        relic: None,
                    });
                }
                _ => {}
            }
        }
        self.rules.guarded = false;
        self.raise_guard();
        match first {
            Step::Guard(d) => self.defend(h, d),
            Step::Attack(k, to) => {
                self.rules.first = 1;
                self.target = to.or(target);
                self.attack(h, k);
            }
            Step::Rise | Step::Draw => self.close_turn(),
            Step::Reload => self.begin_reload(false),
        }
    }

    /// The guard has answered an attack. A later one is a repeated defense.
    pub(super) fn next_guard(&mut self) {
        self.rules.guarded = true;
        self.raise_guard();
    }

    fn raise_guard(&mut self) {
        (self.guard, self.rules.guard_step) = self.rules.guards.pop_front().unwrap_or_else(|| {
            if self.rules.guard_step == 0 {
                (self.guard.next(), 0)
            } else {
                (Defense::None, 0)
            }
        });
    }

    /// An unusable reservation may still have a different defense after it.
    /// Full defense loses dice for actual rolls only.
    pub(super) fn skip_guard(&mut self) {
        if self.rules.guard_step == 0 {
            if self.rules.guards.is_empty() {
                return;
            }
            for (d, _) in &mut self.rules.guards {
                if let Defense::Dodge(n) | Defense::Parry(n) | Defense::Block(n) = d {
                    *n = n.saturating_sub(1);
                }
            }
        }
        self.raise_guard();
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    const PARRY: Step = Step::Guard(Defense::Parry(0));
    const DODGE: Step = Step::Guard(Defense::Dodge(0));
    const STRIKE: Step = Step::Attack(Attack::Strike, None);

    fn plan(steps: &[Step]) -> Series {
        let mut s = Series::default();
        for (slot, &step) in s.0.iter_mut().zip(steps) {
            *slot = Some(step);
        }
        s
    }

    fn duel() -> (Gate, Handle) {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut g = Gate::new(1, Campaign::default(), None);
        for (i, kind) in [Kind::Christof, Kind::Szlachta].into_iter().enumerate() {
            let mut u = Unit::new(i as i32 + 1, i, kind, [40. * i as f32, 0., 0.], 0);
            u.engaged = true;
            u.score = 12 - i as i16;
            g.units.push(u);
        }
        g.target = Some(1);
        g.order = vec![0, 1];
        g.round = 1;
        g.phase = Phase::Player;
        (g, h)
    }

    #[test]
    fn shortcut_pins_and_slot_keys_drop_actor_ids_and_keep_called_delivery() {
        let (mut g, h) = duel();
        let bow = Attack::called(Delivery::Bow, Location::Arm, false);
        let s = plan(&[DODGE, Step::Attack(bow, Some(1))]);
        let p = Plan::Series(s.template());
        assert!(bar::can_pin(p));
        assert!(!bar::can_pin(Plan::Series(s)));
        assert!(bar::can_pin(Plan::Single(bow)));
        g.start_draft();
        g.panel = Panel::Planner;
        g.edit_draft(&h, planner::Edit::Add(DODGE));
        g.edit_draft(&h, planner::Edit::Add(Step::Attack(bow, Some(1))));
        g.edit_draft(&h, planner::Edit::Pin);
        g.edit_draft(&h, planner::Edit::Bind(6));
        assert_eq!(g.shortcut(p), Some(Bind::Slot7));
        let bytes = serde_json::to_vec(&g.settings).unwrap();
        let mut settings: Settings = serde_json::from_slice(&bytes).unwrap();
        settings.validate_bar();
        assert!(settings.favourites().contains(&bar::Tile::Skill(p)));
        assert!(
            !settings
                .favourites()
                .contains(&bar::Tile::Skill(Plan::Series(s)))
        );
        g.edit_draft(&h, planner::Edit::Bind(6));
        assert_eq!(g.keys.override_plan(Bind::Slot7), None);
    }

    #[test]
    fn malformed_or_impossible_orders_do_not_spend_a_turn() {
        let (mut g, h) = duel();
        let before = g.turn_snapshot().unwrap();
        let strike = |k| Step::Attack(k, None);
        for s in [
            Series([None, Some(DODGE), Some(STRIKE), None]),
            plan(&[STRIKE]),
            plan(&[STRIKE, strike(Attack::Shot)]),
            plan(&[strike(Attack::Great), DODGE]),
            plan(&[PARRY, strike(Attack::Great)]),
            plan(&[DODGE, strike(Attack::Suppress)]),
            plan(&[strike(Attack::Riposte), PARRY]),
            plan(&[PARRY, Step::Draw]),
            plan(&[PARRY, Step::Attack(Attack::Strike, Some(99))]),
            plan(&[Step::Guard(Defense::Dodge(1)), STRIKE]),
            plan(&[PARRY, strike(Attack::Head)]),
        ] {
            assert!(!g.can_plan(Plan::Series(s)), "{s:?}");
            g.declare(&h, Plan::Series(s));
            assert_eq!(g.turn_snapshot().unwrap(), before);
        }
        assert!(!g.can_plan(Plan::Hail(255)));
        assert!(!g.can_plan(Plan::Pair(Defense::Dodge(0), Attack::Throw)));
        g.units[HERO].f.wounds = 6;
        g.rules.willpower = true;
        assert!(!g.can_plan(Plan::Series(plan(&[PARRY, STRIKE]))));
    }

    #[test]
    fn attack_first_reserves_only_the_declared_defenses() {
        let (mut g, h) = duel();
        let s = plan(&[STRIKE, DODGE, PARRY]);
        assert_eq!(g.series_preview(s).unwrap(), [(5, 7), (4, 8), (3, 9)]);
        g.declare(&h, Plan::Series(s));
        assert_eq!(g.pending.as_ref().unwrap().kind, Attack::Strike);
        assert_eq!(g.attack_profile(Attack::Strike, 1).mods.step, 1);
        assert_eq!((g.guard, g.rules.guard_step), (Defense::Dodge(0), 2));
        g.next_guard();
        assert_eq!((g.guard, g.rules.guard_step), (Defense::Parry(0), 3));
        g.next_guard();
        assert_eq!((g.guard, g.rules.guard_step), (Defense::None, 0));
    }

    #[test]
    fn several_close_blows_share_a_turn_and_each_costs_one_die_more() {
        let (mut g, h) = duel();
        let s = plan(&[STRIKE, STRIKE, STRIKE]);
        let costs = g.series_preview(s).unwrap();
        assert_eq!(costs[1].0 + 1, costs[0].0);
        assert_eq!(costs[2].0 + 1, costs[1].0);
        g.declare(&h, Plan::Series(s));
        assert_eq!(g.pending.as_ref().unwrap().kind, Attack::Strike);
        let later = |g: &Gate| g.rules.queue.iter().map(|f| f.step).collect::<Vec<_>>();
        assert_eq!(later(&g), [2, 3]);
        // The turn ends, the enemy acts and then each later blow is offered.
        let until = |g: &mut Gate, step: u8| {
            for _ in 0..40 {
                if g.rules.extra.is_some_and(|f| f.step == step) && g.pending.is_none() {
                    break;
                }
                if g.phase == Phase::Player && g.current() == HERO && g.hero().acted {
                    g.close_turn();
                } else {
                    g.advance(&h, 2_000);
                }
            }
            g.rules.extra.map(|f| (f.attack, f.step))
        };
        assert_eq!(until(&mut g, 2), Some((Attack::Strike, 2)));
        assert_eq!(later(&g), [3]);
        g.attack(&h, Attack::Strike);
        assert_eq!(g.pending.as_ref().map(|p| p.kind), Some(Attack::Strike));
        assert_eq!(until(&mut g, 3), Some((Attack::Strike, 3)));
        g.attack(&h, Attack::Strike);
        assert_eq!(g.pending.as_ref().map(|p| p.kind), Some(Attack::Strike));
    }

    #[test]
    fn a_great_blow_anywhere_in_a_series_still_forbids_defense() {
        let great = Step::Attack(Attack::Great, None);
        assert!(plan(&[PARRY, great, STRIKE]).structure().is_err());
        assert!(plan(&[great, STRIKE]).structure().is_ok());
    }

    #[test]
    fn defensive_orders_use_full_defense_instead_of_multiple_action_penalties() {
        let (mut g, h) = duel();
        let s = plan(&[PARRY, DODGE, Step::Guard(Defense::Block(0))]);
        assert_eq!(g.series_preview(s).unwrap(), [(6, 6), (5, 6), (3, 6)]);
        g.declare(&h, Plan::Series(s));
        assert!(g.hero().acted);
        assert_eq!(g.guard, Defense::Parry(0));
        for d in [Defense::Dodge(1), Defense::Block(2), Defense::Block(3)] {
            g.next_guard();
            assert_eq!((g.guard, g.rules.guard_step), (d, 0));
        }
        let (mut g, h) = duel();
        g.declare(&h, Plan::Series(s));
        g.skip_guard();
        assert_eq!(g.guard, Defense::Dodge(0));
        g.next_guard();
        assert_eq!(g.guard, Defense::Block(1));
    }

    #[test]
    fn reactive_guard_is_committed_before_the_roll_and_follow_up_waits() {
        let (mut g, h) = duel();
        g.phase = Phase::React;
        g.order = vec![1, HERO];
        assert!(!g.can_plan(Plan::Series(plan(&[STRIKE, DODGE]))));
        let s = plan(&[DODGE, PARRY, STRIKE]);
        let seed = g.rng;
        g.declare(&h, Plan::Series(s));
        assert_eq!(g.rng, seed);
        assert_eq!(g.pending.as_ref().unwrap().defense, Defense::Dodge(0));
        assert_eq!(g.defending(1, HERO, g.guard).mods.step, 1);
        assert_eq!(g.rules.queue[0].step, 3);
        assert!(g.rules.extra.is_none());
        g.advance(&h, 2_000);
        assert_eq!((g.guard, g.rules.guard_step), (Defense::Parry(0), 2));
        g.advance(&h, 2_000);
        assert_eq!(g.rules.extra.unwrap().step, 3);
        assert_eq!(g.guard, Defense::None);
        assert!(!g.action_free());
        assert!(!g.can_plan(Plan::Guard(Defense::Dodge(0))));
    }

    #[test]
    fn a_blind_and_hindered_hero_cannot_rise_beside_an_attack() {
        let (mut g, _) = duel();
        g.units[HERO].condition.prone = true;
        g.units[HERO].condition.blinded = 2;
        g.units[HERO].f.mods.difficulty = 4;
        let s = plan(&[Step::Rise, STRIKE]);
        let why = "A combined move cannot reach difficulty 10.";
        assert_eq!(g.series_preview(s), Err(why));
        assert_eq!(g.combined_figures(Plan::Series(s)).err(), Some(why));
    }

    #[test]
    fn stand_and_draw_project_gear_and_cancel_dependents_on_failure() {
        let (mut g, h) = duel();
        g.units[HERO].condition.prone = true;
        g.units[HERO].f.dex = 3;
        g.units[HERO].f.athletics = 0;
        let s = plan(&[Step::Rise, PARRY, STRIKE]);
        assert_eq!(g.series_preview(plan(&[Step::Rise])).unwrap(), [(0, 0)]);
        assert_eq!(g.series_preview(s).unwrap()[0], (1, 5));
        // Seed 1 rolls a 2 for the only die.
        g.declare(&h, Plan::Series(s));
        assert!(g.hero().condition.prone && g.hero().acted);
        assert!(g.rules.queue.is_empty() && g.rules.guards.is_empty());
        assert_eq!(g.guard, Defense::None);

        let (mut g, h) = duel();
        g.campaign.bag.sheathed = true;
        g.refresh(&h);
        let draw = plan(&[Step::Draw, PARRY, STRIKE]);
        assert!(!g.can_guard(Defense::Parry(0), 0));
        assert_eq!(g.series_preview(draw).unwrap(), [(5, 5), (4, 8), (3, 9)]);
        assert!(g.campaign.bag.sheathed);
        g.declare(&h, Plan::Will);
        g.declare(&h, Plan::Series(draw));
        assert!(!g.campaign.bag.sheathed);
        assert!(!g.rules.willpower);
        assert_eq!(g.rules.guard_step, 2);
        assert_eq!(g.rules.queue[0].step, 3);
    }

    #[test]
    fn fourth_step_requires_a_low_enough_base_difficulty() {
        let (mut g, h) = duel();
        let s = plan(&[DODGE, DODGE, STRIKE, PARRY]);
        assert!(g.series_preview(s).is_err());
        g.campaign.bag.equip(Item::Dagger);
        g.refresh(&h);
        assert_eq!(g.series_preview(s).unwrap()[3], (2, 9));
        assert!(g.can_plan(Plan::Series(s)));
    }

    #[test]
    fn called_hail_aims_only_the_first_shot_and_preserves_a_second_target() {
        let (mut g, h) = duel();
        let mut other = Unit::new(3, 2, Kind::Rat, [160., 0., 0.], 0);
        other.engaged = true;
        g.units.push(other);
        g.order.push(2);
        let arm = Attack::called(Delivery::Bow, Location::Arm, false);
        let s = plan(&[
            Step::Attack(arm, Some(1)),
            Step::Attack(Attack::Shot, Some(2)),
        ]);
        assert!(s.template().valid_template());
        assert!(!s.valid_template());
        assert_eq!(s.template().0[1], Some(Step::Attack(Attack::Shot, None)));
        g.aim = Some((1, 3));
        let before = g.campaign.bag.count(Item::Arrow);
        let costs = g.series_preview(s).unwrap();
        assert_eq!(costs[0], (7, 8));
        assert_eq!(costs[1].0, 3);
        assert_eq!(g.campaign.bag.count(Item::Arrow), before);
        g.declare(&h, Plan::Series(s));
        assert_eq!(g.campaign.bag.count(Item::Arrow), before - 1);
        assert_eq!(g.pending.as_ref().unwrap().kind, arm);
        assert_eq!(g.rules.queue[0].target, 2);
        assert!(g.rules.queue[0].fixed);
        assert!(g.rules.queue[0].forecast.is_some());
    }

    #[test]
    fn a_mark_is_forecast_for_one_attack_only() {
        let (mut g, _) = duel();
        // Two arrows.
        let shot = Step::Attack(Attack::Shot, None);
        let hail = plan(&[shot, shot]);
        let plain = g.series_preview(hail).unwrap();
        g.units[1].condition.powers.opening = 2;
        let marked = g.series_preview(hail).unwrap();
        assert_eq!(marked[0].0, plain[0].0 + 2);
        assert_eq!(marked[1], plain[1]);
    }

    #[test]
    fn a_planned_second_arrow_is_rolled_with_the_dice_it_was_promised() {
        let (mut g, h) = duel();
        let shot = Step::Attack(Attack::Shot, Some(1));
        let hail = plan(&[shot, shot]);
        let plain = g.series_preview(hail).unwrap();
        g.units[1].condition.powers.opening = 2;
        g.units[1].acted = true;
        let costs = g.series_preview(hail).unwrap();
        assert_eq!(costs[0].0, plain[0].0 + 2);
        assert_eq!(costs[1], plain[1]);
        g.declare(&h, Plan::Series(hail));
        // The first arrow lands and its wound counts. Then the turn ends.
        g.advance(&h, 2_000);
        g.advance(&h, 2_000);
        g.end_turn();
        assert_eq!(g.units[1].condition.powers.opening, 0);
        let a = g.rules.extra.expect("the second arrow");
        let f = g.attack_profile(a.attack, 1);
        assert_eq!(a.forecast, Some(costs[1]));
        assert_eq!(
            (
                f.attack_pool(a.attack),
                a.attack.difficulty(f, g.profile(1))
            ),
            costs[1]
        );
    }

    #[test]
    fn reading_a_foe_in_advance_helps_one_planned_guard_only() {
        let (mut g, _) = duel();
        let s = plan(&[DODGE, DODGE]);
        let plain = g.series_preview(s).unwrap();
        g.units[1].thought_mut().memory = 2;
        let read = g.series_preview(s).unwrap();
        assert_eq!(read[0].0, plain[0].0 + 2);
        assert_eq!(read[1], plain[1]);
    }

    #[test]
    fn a_trance_burdens_only_the_first_clash_of_a_plan() {
        let (mut g, _) = duel();
        let s = plan(&[DODGE, STRIKE]);
        let plain = g.series_preview(s).unwrap();
        g.units[HERO].hostile_mut().spell =
            serde_json::from_value(serde_json::json!({"art": "Wisp", "dice": 1, "left": 2}))
                .unwrap();
        let bound = g.series_preview(s).unwrap();
        assert_eq!(bound[0], (plain[0].0, plain[0].1 + 1));
        assert_eq!(bound[1], plain[1]);
        for i in 0..2 {
            let text = g.step_hint(s, i, true).join(" ");
            assert_eq!(text.contains("+1 Summon Wisp"), i == 0, "{text}");
            assert!(!text.contains("unbalanced"), "{text}");
        }
        g.units[HERO].condition.unbalanced = g.round;
        let text = g.step_hint(s, 0, true).join(" ");
        assert!(text.contains("+1 unbalanced +1 Summon Wisp"), "{text}");
    }

    #[test]
    fn a_stumble_costs_one_die_on_the_first_planned_attack_only() {
        let (mut g, _) = duel();
        let shot = Step::Attack(Attack::Shot, None);
        let hail = plan(&[shot, shot]);
        let plain = g.series_preview(hail).unwrap();
        g.units[HERO].condition.stumble = true;
        let hurt = g.series_preview(hail).unwrap();
        assert_eq!(hurt[0].0, plain[0].0 - 1);
        assert_eq!(hurt[1], plain[1]);
        assert!(g.step_hint(hail, 0, true).join(" ").contains("-1 stumble"));
        assert!(!g.step_hint(hail, 1, true).join(" ").contains("stumble"));
    }

    #[test]
    fn a_later_guard_of_a_split_really_rolls_as_a_repeated_defence() {
        use vtm_game::rpg::dark_ages::Edge;
        let s = plan(&[STRIKE, DODGE, PARRY]);
        let real = |g: &Gate| {
            let f = g.defending(1, HERO, g.guard);
            (
                f.defense_pool(g.guard),
                f.defense_difficulty(g.guard, Attack::Strike),
            )
        };
        let (mut g, h) = duel();
        g.units[HERO].f.mods.kit.add(Edge::Brace, 5);
        let costs = g.series_preview(s).unwrap();
        g.declare(&h, Plan::Series(s));
        assert_eq!(real(&g), costs[1]);
        g.next_guard();
        assert_eq!(real(&g), costs[2]);
        // A guard that never met an attack does not make the next one a repeat.
        let (mut g, h) = duel();
        g.units[HERO].f.mods.kit.add(Edge::Brace, 5);
        g.declare(&h, Plan::Series(s));
        g.skip_guard();
        assert_eq!(real(&g).0, costs[2].0 - 1);
    }

    #[test]
    fn willpower_is_forecast_for_the_first_roll_of_a_plan_only() {
        let (mut g, h) = duel();
        g.rules.willpower = true;
        let told = |g: &Gate, s, i| g.step_hint(s, i, true).join(" ").contains("Willpower");
        let s = plan(&[DODGE, STRIKE]);
        assert!(told(&g, s, 0) && !told(&g, s, 1));
        // Loading needs no roll, so a shot right after it gets the success.
        let b = &mut g.campaign.bag;
        b.clear_slot(Slot::Ranged);
        b.add(Item::Pistol, 1);
        b.add(Item::Nine, 15);
        assert!(b.equip(Item::Pistol));
        g.units[HERO].f.mods.firearms = 3;
        let shot = Step::Attack(Gun::Pistol.shot(FireMode::Single), Some(1));
        let s = plan(&[Step::Reload, shot]);
        assert!(g.series_preview(s).is_ok());
        assert!(told(&g, s, 1));
        // The shot waits until the others have acted. A dodge answers them
        // first, wherever it stands in the plan.
        let s = plan(&[Step::Reload, shot, DODGE]);
        assert!(g.series_preview(s).is_ok());
        assert!(!told(&g, s, 1) && told(&g, s, 2));
        g.declare(&h, Plan::Series(s));
        for _ in 0..100 {
            if !g.rules.willpower {
                break;
            }
            if g.ready() && g.hero().acted {
                g.end_turn();
            }
            g.advance(&h, 100);
        }
        assert!(!g.rules.willpower);
        assert_eq!(g.rules.queue.len(), 1, "the dodge had the success");
    }

    #[test]
    fn standing_up_first_gives_up_the_cover_of_the_ground() {
        use vtm_game::rpg::dark_ages::Edge;
        let (mut g, _) = duel();
        g.units[HERO].condition.prone = true;
        let shot = Step::Attack(Attack::Shot, None);
        let standing = plan(&[Step::Rise, shot]);
        let lying = plan(&[shot, shot]);
        let plain = [standing, lying].map(|s| g.series_preview(s).unwrap());
        g.units[HERO].f.mods.kit.add(Edge::Covered, 5);
        let geared = [standing, lying].map(|s| g.series_preview(s).unwrap());
        assert_eq!(geared[0], plain[0]);
        assert_eq!(geared[1][1].0, plain[1][1].0 + 1);
    }

    #[test]
    fn a_saved_turn_without_the_guard_mark_still_loads() {
        let mut rules = serde_json::to_value(Rules {
            guarded: true,
            ..Default::default()
        })
        .unwrap();
        assert!(rules.as_object_mut().unwrap().remove("guarded").is_some());
        let old: Rules = serde_json::from_value(rules).unwrap();
        assert!(!old.guarded);
    }

    #[test]
    fn a_drawn_weapon_keeps_first_round_gear_in_the_forecast() {
        let (mut g, h) = duel();
        g.campaign.bag.sheathed = true;
        g.refresh(&h);
        assert!(g.profile(HERO).mods.kit.first);
        assert!(g.series_profile(true).mods.kit.first);
    }

    #[test]
    fn a_second_guard_in_a_split_counts_as_a_repeated_defence() {
        use vtm_game::rpg::dark_ages::Edge;
        let (mut g, _) = duel();
        let s = plan(&[STRIKE, DODGE, PARRY]);
        let plain = g.series_preview(s).unwrap();
        g.units[HERO].f.mods.kit.add(Edge::Brace, 5);
        let braced = g.series_preview(s).unwrap();
        assert_eq!(braced[1], plain[1]);
        assert_eq!(braced[2].0, plain[2].0 + 1);
    }

    /// Celerity gives one more action, and getting up takes exactly one.
    #[test]
    fn a_fallen_hero_can_stand_up_with_a_celerity_action() {
        let (mut g, h) = duel();
        let c = &mut g.units[HERO].condition;
        (c.prone, c.powers.late) = (true, true);
        assert!(g.late_action());
        assert!(g.series_preview(plan(&[Step::Rise])).is_ok());
        let why = g.series_preview(plan(&[Step::Rise, STRIKE])).unwrap_err();
        assert_eq!(why, "Celerity actions cannot be split.");
        assert!(g.can_plan(Plan::Rise(false)) && !g.can_plan(Plan::Rise(true)));
        g.act(&h, Action::Plan(Plan::Rise(false)));
        assert!(!g.units[HERO].condition.prone, "{}", g.note);
    }

    /// Nobody walks before a later step of a plan. The foe comes to the hero,
    /// so neither the way nor the foes around the target count there.
    #[test]
    fn a_planned_blow_after_a_guard_counts_no_walk_and_no_other_place() {
        let plans = [
            &[STRIKE, PARRY][..],
            &[PARRY, STRIKE],
            &[PARRY, DODGE, STRIKE],
        ];
        for (wounds, crowd) in [(0, false), (4, false), (0, true), (4, true)] {
            for (at, steps) in plans.into_iter().enumerate() {
                for far in [0.9, 2., 3., 4., 6.] {
                    // A plan never opens with a blow that has to walk, and a
                    // third step in a crowd is out of the question.
                    if at == 0 && far > 1. || at == 2 && crowd {
                        continue;
                    }
                    let (mut g, h) = duel();
                    // Beside the hero, out of reach of the far target.
                    if crowd {
                        let mut u = Unit::new(3, 2, Kind::Szlachta, [-40., 0., 0.], 0);
                        u.engaged = true;
                        g.units.push(u);
                        g.order.push(2);
                    }
                    g.units[HERO].f.wounds = wounds;
                    g.refresh(&h);
                    g.units[1].at[0] = far * METRE;
                    g.remaining = g.hero().f.movement() * METRE;
                    let case = format!("{wounds} wounds, {far} m, crowd {crowd}, {steps:?}");
                    let s = plan(steps);
                    let shown = g
                        .series_preview(s)
                        .unwrap_or_else(|e| panic!("{case}: {e}"));
                    g.declare(&h, Plan::Series(s));
                    if at > 0 {
                        for u in &mut g.units {
                            u.acted = true;
                        }
                        g.units[1].at[0] = 0.9 * METRE;
                        g.end_turn();
                        assert!(g.rules.extra.is_some(), "{case}: {:?}", g.history);
                    }
                    let f = g.attack_profile(Attack::Strike, 1);
                    let rolled = (
                        f.attack_pool(Attack::Strike),
                        Attack::Strike.difficulty(f, g.profile(1)),
                    );
                    assert_eq!(shown[at], rolled, "{case}");
                }
            }
        }
    }

    /// The second gun lends nothing. The plan has to say whose bonuses count.
    #[test]
    fn a_shot_from_the_second_gun_names_the_gun_that_helps() {
        let (mut g, _) = duel();
        let b = &mut g.campaign.bag;
        for i in [Item::Pistol, Item::Compact] {
            b.add(i, 1);
        }
        b.add(Item::Nine, 40);
        b.equip(Item::Compact);
        for gun in [Gun::Compact, Gun::Pistol] {
            b.reload(gun);
        }
        let shot = Fire {
            gun: Gun::Pistol,
            mode: FireMode::Single,
            off: true,
        };
        let off = Attack::called(Delivery::Bullet(shot), Location::Body, false);
        let first = Gun::Compact.shot(FireMode::Single);
        let shots = plan(&[Step::Attack(first, Some(1)), Step::Attack(off, Some(1))]);
        let told = |k| {
            let lines = g.step_hint(shots, k, false).join(" ");
            lines.contains("Bonuses come from the worn gun")
        };
        assert!(!told(0) && told(1));
    }
}
