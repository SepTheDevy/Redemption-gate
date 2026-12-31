//! Weapons, attacks and moves with their dice, difficulty, damage and reach.
use super::*;
use maneuvers::Entry;
use series::{Rolled, Series, Step, counted, nimble};
use tactics::{GUILE, STEALTH, wrestling};
use turns::Maneuver;

/// One attack as it would be rolled now.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Blow {
    pub attack: Attack,
    pub name: &'static str,
    /// The chance is the one before the foe defends.
    pub roll: Figure,
    /// None for attacks that only hold.
    pub harm: Option<Figure>,
    /// What this foe rolls against the damage. None without a foe.
    pub soak: Option<Figure>,
    /// Metres.
    pub reach: f32,
    /// Shots or arrows left, and the most that fit.
    pub shots: Option<(u16, u16)>,
}

/// A weapon from the bag, or bare hands.
#[derive(Clone, Debug)]
pub(in crate::gate) struct Armed {
    pub item: Option<Item>,
    pub name: &'static str,
    pub worn: bool,
    pub blows: Vec<Blow>,
}

/// One entry of the list of moves.
#[derive(Clone, Debug)]
pub(in crate::gate) struct Move {
    pub plan: Plan,
    pub name: &'static str,
    pub hint: &'static str,
    pub icon: Item,
    /// None when it can be done now, else the reason.
    pub why: Option<&'static str>,
    /// Every roll in order. Empty when nothing is rolled.
    pub steps: Vec<Beat>,
}

/// One roll of a move.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Beat {
    pub name: &'static str,
    pub roll: Figure,
    pub harm: Option<Figure>,
    /// The foe it is aimed at.
    pub foe: Option<usize>,
}

/// The figures of one attack from the two fighters it is rolled for. `foe` is
/// false while the player has not chosen anybody.
pub(in crate::gate) fn blow(k: Attack, f: Fighter, v: Fighter, foe: bool, weapon: Text) -> Blow {
    let certain = k.hit_chance(f, v) == 100 && (k == Attack::Crush || v.mods.immobile);
    let roll = if certain {
        Figure::automatic("Attack", "No roll. It always hits.").odds(1.)
    } else {
        let sure = k.sure_successes_in(f, &mut ());
        let roll = Figure::dice("Attack", |l| f.attack_pool_in(k, l))
            .at(|l| k.difficulty_in(f, v, l))
            .sure(sure.max(0) as u8)
            .wielding(weapon.clone())
            .note(match sure {
                ..0 => "A gift of the foe takes one success.",
                0 => "Successes above the defense add to the damage.",
                _ => "The sure successes need no die.",
            });
        if foe {
            roll.odds(f32::from(k.hit_chance(f, v)) / 100.)
        } else {
            roll
        }
    };
    let harm = harm(k, f, v).map(|h| h.wielding(weapon));
    let soak = (foe && harm.is_some() && k != Attack::Disarm).then(|| {
        let kind = k.enchanted_damage(f, v, 1);
        let hard = if k == Attack::Jet {
            FIRE_SOAK
        } else {
            k.soak_difficulty(v)
        };
        Figure::dice("Their soak", |l| k.soak_as_in(f, v, kind, l))
            .fixed(hard)
            .sure(k.sure_soak(v))
            .note("Each success stops one wound.")
    });
    Blow {
        attack: k,
        name: k.label(),
        roll,
        harm,
        soak,
        reach: k.range(f.weapon),
        shots: None,
    }
}

/// The damage of a hit with one success to spare. None for attacks that only
/// hold or bite.
pub(super) fn harm(k: Attack, f: Fighter, v: Fighter) -> Option<Figure> {
    // A foe who cannot move takes every die as a success.
    let net = u8::from(!v.mods.immobile);
    let mut book = Vec::new();
    let (all, sure) = if k == Attack::Jet {
        book.note("Fire", 1.);
        (1, 1)
    } else {
        let all = k.damage_pool_in(f, net, &mut book);
        let sure = if net == 0 {
            all
        } else {
            k.automatic_damage(f, net)
        };
        (all, sure.min(all))
    };
    if all == 0 {
        return None;
    }
    let worth = Worth::Damage {
        dice: all - sure,
        sure,
        kind: k.enchanted_damage(f, v, 1),
    };
    let (name, note) = match k {
        Attack::Disarm => ("Disarm", "Beat their Strength to knock the weapon away."),
        _ if net == 0 => ("Damage", "It cannot move. Every die counts."),
        _ if k.damage_pool(f, 2) > all => ("Damage", "Every further success adds a die."),
        _ => ("Damage", "Further successes add nothing."),
    };
    Some(Figure::new(name, worth, book).note(note))
}

impl Gate {
    /// A preview has no world handle. Use the rays the aim just measured or
    /// the pair of sight lines sampled at the decision point. A companion
    /// may have a clear lane while the leader stands behind a crate.
    pub(in crate::gate) fn forecast_pair(
        &self,
        who: usize,
        k: Attack,
        to: usize,
        mut f: Fighter,
    ) -> (Fighter, Fighter) {
        let mut v = self.defending(who, to, Defense::None);
        if k.ranged() {
            let measured = (who == HERO)
                .then(|| self.weighed(to))
                .flatten()
                .filter(|aim| aim.toward == Some(k))
                .and_then(|aim| aim.cover);
            let lane = match (who < self.team(), to < self.team()) {
                (true, false) => self.lane(to, who).map(|l| (l.foe, l.own)),
                (false, true) => self.lane(who, to).map(|l| (l.own, l.foe)),
                _ => None,
            };
            if let Some((a, b)) = measured.or(lane) {
                f.mods.cover = f.mods.cover.max(a.min(3));
                v.mods.cover = v.mods.cover.max(b.min(3));
            }
        }
        self.charm_protection(to, k.ranged(), &mut v);
        self.charm_protection(who, false, &mut f);
        (f, v)
    }

    /// Both sides of the blow that waits for an answer, with everything that
    /// stands between them.
    pub(in crate::gate) fn oncoming(&self) -> (Fighter, Fighter) {
        let (who, k) = (self.current(), self.maneuver());
        self.forecast_pair(who, k, HERO, self.offense(who, k, HERO))
    }

    /// The name of what is in the hand for this attack.
    fn blade(&self, i: usize, k: Attack) -> Text {
        if i >= self.team() || k.unarmed(self.units[i].f.weapon) {
            return WEAPON.into();
        }
        let bag = self.kit_bag(i);
        let item = k.fire().map(|s| s.gun.item()).or_else(|| {
            let slot = if k.ranged() { Slot::Ranged } else { Slot::Main };
            bag.get(slot)
        });
        item.map_or(WEAPON.into(), |i| i.name().into())
    }
    /// One attack of anybody in the fight, against a chosen foe or nobody.
    pub(in crate::gate) fn blow(&self, i: usize, k: Attack, to: Option<usize>) -> Blow {
        let to = to.filter(|&t| t != i && t < self.units.len());
        let (f, v) = match to {
            Some(t) => self.forecast_pair(i, k, t, self.offense(i, k, t)),
            None => (Self::untargeted(self.profile(i), k), RAT),
        };
        let mut b = blow(k, f, v, to.is_some(), self.blade(i, k));
        b.reach = self.attack_range(i, k, f.weapon);
        if i < self.team() {
            b.shots = self.shots_left(self.kit_bag(i), k);
        }
        b
    }
    fn shots_left(&self, bag: &inventory::Bag, k: Attack) -> Option<(u16, u16)> {
        if let Some(s) = k.fire() {
            let most = s.gun.profile().capacity;
            return Some((bag.load(s.gun).total().into(), most.into()));
        }
        let n = bag.count(Item::Arrow);
        k.bow().then_some((n, n))
    }
    /// The plain attack with every weapon a member carries, and with bare
    /// hands, as if it were drawn. Nothing in the bag changes.
    pub(in crate::gate) fn arsenal(&self, i: usize) -> Vec<Armed> {
        self.arsenal_on(&self.sheet_of(i), i)
    }
    /// The same with a sheet the caller has changed.
    pub(super) fn arsenal_on(&self, c: &Campaign, i: usize) -> Vec<Armed> {
        let wounds = self.units[i].f.wounds;
        let show = |bag: &inventory::Bag, item: Option<Item>, worn: bool| {
            let f = self.profile_from(i, Self::fighter_with_gear(c, bag, wounds));
            let kinds: Vec<Attack> = match item {
                None => vec![Attack::Punch, Attack::Kick],
                Some(_) if bag.ranged => match bag.gun() {
                    Some(g) => vec![g.shot(FireMode::Single)],
                    None => vec![Attack::Shot],
                },
                Some(Item::Dagger | Item::Spear) => vec![Attack::Strike, Attack::Throw],
                Some(_) => vec![Attack::Strike],
            };
            let name = item.map_or("Bare hands", Item::name);
            Armed {
                item,
                name,
                worn,
                blows: kinds
                    .into_iter()
                    .map(|k| {
                        let f = Self::untargeted(f, k);
                        let mut b = blow(k, f, RAT, false, name.into());
                        b.reach = self.attack_range(i, k, f.weapon);
                        b.shots = self.shots_left(bag, k);
                        b
                    })
                    .collect(),
            }
        };
        let mut all = Vec::new();
        for &item in Item::ALL {
            if c.bag.count(item) == 0 || !matches!(item.slot(), Some(Slot::Main | Slot::Ranged)) {
                continue;
            }
            let worn = c.bag.worn(item);
            let mut bag = c.bag.clone();
            if !worn && !bag.equip(item) {
                continue;
            }
            bag.sheathed = false;
            bag.ranged = item.slot() == Some(Slot::Ranged);
            all.push(show(&bag, Some(item), worn));
        }
        let mut bare = c.bag.clone();
        bare.sheathed = true;
        bare.ranged = false;
        all.push(show(&bare, None, c.bag.sheathed && !c.bag.ranged));
        all
    }

    /// Every step of a combined move with its split dice, or the reason why it
    /// cannot be done. The rolls come from the check that the order goes through.
    pub(in crate::gate) fn combined_figures(&self, plan: Plan) -> Result<Vec<Beat>, &'static str> {
        let series = self.aim_riposte(Self::as_series(plan)?);
        let mut rolled = Vec::new();
        self.series_steps(series, &mut |r| rolled.push(r))?;
        Ok(series
            .0
            .into_iter()
            .flatten()
            .zip(rolled)
            .map(|(step, r)| self.one_beat(step.label(), r))
            .collect())
    }
    /// The steps of a row the player still builds, with the dice each would have
    /// at its place. A row the rules accept gets the very rolls of the order.
    pub(in crate::gate) fn drafted_figures(&self, series: Series) -> Vec<Beat> {
        let series = self.aim_riposte(series);
        let mut rolled = Vec::new();
        if self.series_steps(series, &mut |r| rolled.push(r)).is_err() {
            let steps = series.0.into_iter().flatten().enumerate();
            return steps.map(|(i, s)| self.drafted(series, i, s)).collect();
        }
        let steps = series.0.into_iter().flatten().zip(rolled);
        steps.map(|(s, r)| self.one_beat(s.label(), r)).collect()
    }
    /// One step of a row that cannot be done as it is.
    fn drafted(&self, series: Series, i: usize, step: Step) -> Beat {
        let now = self.moment(series, i);
        let rolled = match step {
            Step::Reload => Rolled::Free,
            Step::Rise | Step::Draw if now.step == 0 => Rolled::Free,
            Step::Rise | Step::Draw => {
                let mut f = self.profile(HERO);
                f.outnumbered = self.outnumbered(self.plan_target());
                f.mods.step = now.step;
                Rolled::Test(f, step)
            }
            Step::Guard(d) => {
                let (who, incoming) = self.guard_threat(i == 0);
                let d = if series.full_defense() {
                    counted(d, i as u8)
                } else {
                    d
                };
                let f = self.defense_at(who, HERO, d, self.stance_at(now), now);
                Rolled::Guard(f, d, who, incoming)
            }
            Step::Attack(k, to) => {
                let there = |&j: &usize| {
                    j != HERO && self.units.get(j).is_some_and(|u| u.engaged && u.alive())
                };
                let to = to.or(self.plan_target()).filter(there);
                let f = self.planned(k, to, now);
                if let Some(to) = to {
                    Rolled::Attack(f, k, to)
                } else {
                    let b = blow(k, Self::untargeted(f, k), RAT, false, self.blade(HERO, k));
                    return Beat {
                        name: step.label(),
                        roll: b.roll,
                        harm: b.harm,
                        foe: None,
                    };
                }
            }
        };
        self.one_beat(step.label(), rolled)
    }
    fn one_beat(&self, name: &'static str, r: Rolled) -> Beat {
        let plain = |roll| Beat {
            name,
            roll,
            harm: None,
            foe: None,
        };
        match r {
            Rolled::Free => plain(Figure::automatic("No roll", "It always works.")),
            Rolled::Test(f, step) => {
                let (name, ability, dots) = match step {
                    Step::Rise => ("Stand up", "Athletics", f.athletics),
                    _ => ("Draw", "Melee", f.skill),
                };
                let roll = Figure::dice(name, |l| f.active_in(ability, dots, l));
                plain(roll.at(|l| nimble(f, l)))
            }
            Rolled::Guard(f, d, who, incoming) => Beat {
                foe: Some(who),
                ..plain(guard::roll(d, f, incoming))
            },
            Rolled::Attack(f, k, to) => {
                let (f, v) = self.forecast_pair(HERO, k, to, f);
                let b = blow(k, f, v, true, self.blade(HERO, k));
                Beat {
                    foe: Some(to),
                    harm: b.harm,
                    ..plain(b.roll)
                }
            }
        }
    }

    /// One move of the active member with all its rolls.
    pub(in crate::gate) fn move_figures(&self, plan: Plan) -> Vec<Beat> {
        let to = self.plan_target();
        let plain = |name, roll| {
            vec![Beat {
                name,
                roll,
                harm: None,
                foe: to,
            }]
        };
        match plan {
            Plan::Single(k) => {
                let f = match to {
                    Some(t) => self.attack_profile(k, t),
                    None => Self::untargeted(self.planned(k, None, series::Moment::default()), k),
                };
                let (f, v) = to.map_or((f, RAT), |t| self.forecast_pair(HERO, k, t, f));
                let b = blow(k, f, v, to.is_some(), self.blade(HERO, k));
                vec![Beat {
                    name: b.name,
                    roll: b.roll,
                    harm: b.harm,
                    foe: to,
                }]
            }
            Plan::Guard(d) => {
                let (who, incoming) = self.guard_threat(true);
                let f = self.defending(who, HERO, d);
                plain("Defense", guard::roll(d, f, incoming))
            }
            Plan::Pair(..) | Plan::Hail(_) | Plan::Series(_) | Plan::Ready(_) | Plan::Rise(_) => {
                self.combined_figures(plan).unwrap_or_default()
            }
            Plan::Escape => {
                let foe = self.rules.grip.map(|g| g.foe);
                let f = self.facing(HERO, foe.or(to).unwrap_or(HERO));
                let roll = Figure::dice("Break free", |l| f.pool_for_in(&wrestling(f), false, l))
                    .at(|l| f.trial_in(6, l))
                    .sure(f.automatic_strength())
                    .note("Beat the same roll of whoever holds you.");
                plain("Break free", roll)
            }
            Plan::Feint => {
                let f = self.facing(HERO, to.unwrap_or(HERO));
                let roll = Figure::dice("Diversion", |l| f.pool_for_in(&GUILE, false, l))
                    .at(|l| f.trial_in(6, l))
                    .note("Beat the Wits of the foe to hinder its defenses.");
                plain("Diversion", roll)
            }
            Plan::Hide if !self.campaign.obfuscate() => {
                let f = self.hero().f;
                let roll = Figure::dice("Stealth", |l| f.active_in("Stealth", STEALTH, l))
                    .at(|l| f.trial_in(6, l))
                    .note("Rolled against the senses of the first foe you surprise.");
                plain("Stealth", roll)
            }
            _ => Vec::new(),
        }
    }

    /// The whole list of moves of the active member.
    pub(in crate::gate) fn moves(&self) -> Vec<Move> {
        maneuvers::catalog()
            .iter()
            .map(|&(plan, name, hint, icon): &Entry| Move {
                plan,
                name,
                hint,
                icon,
                why: (!self.can_plan(plan)).then(|| self.plan_reason(plan)),
                steps: self.move_figures(plan),
            })
            .collect()
    }
}
