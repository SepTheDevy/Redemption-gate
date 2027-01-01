use super::*;
use choice::{Ask, Pick, Why};

impl Gate {
    fn hostile_actor(&self, i: usize) -> bool {
        let u = &self.units[i];
        // Never retrofit the convent or the mortal expedition.
        i >= self.team()
            && self.hero().f.vampire
            && matches!(u.kind, Kind::Resident(_))
            && u.alive()
            && u.engaged
            && !u.dormant()
            && !u.unseen()
            && !u.condition.powers.late
            && !u.condition.prone
            && u.wild().pacified == 0
            && u.wild().rage == 0
            && self.rules.enemy_ambush.is_none()
            && self.rules.surprise.is_none()
    }
    /// What keeps a gift from being used right now, if anything does.
    fn refusal(&self, who: usize, g: Gift) -> Option<Why> {
        let u = &self.units[who];
        let h = self.hero();
        let p = u.hostile();
        if self.used_up(who, g) {
            return Some(Why::Used);
        }
        if g == Shadow && self.torchlit(u.at) {
            return Some(Why::Torch);
        }
        if u.blood < g.cost() {
            return Some(Why::NoBlood);
        }
        if p.paid || p.cast || !self.hostile_actor(who) {
            return Some(Why::Unable);
        }
        if self.rules.grip.is_some_and(|x| x.foe == who) {
            return Some(Why::Held);
        }
        if !g.quick()
            && self
                .units
                .iter()
                .skip(self.team())
                .any(|x| x.engaged && x.hostile().cast)
        {
            return Some(Why::Taken);
        }
        // Whoever has a job in the plan keeps to it.
        if !g.quick() && self.on_duty(who) {
            return Some(Why::Stance);
        }
        if g.control() {
            if self.just_denied(HERO) {
                return Some(Why::Reeling);
            }
            if h.hostile().spell.is_some() {
                return Some(Why::Spelled);
            }
            if h.hostile().protection > 0 || self.rules.spent {
                return Some(Why::Braced);
            }
        }
        let d = self.range(who) / METRE;
        let close = self.range(who) <= self.reach(who);
        let eye_contact = h.condition.blinded == 0
            && u.condition.blinded == 0
            && h.condition.flank(u.at, h.at) == 0;
        let support = u.condition.intent != Intent::Press;
        let later = self.settled();
        let wounds = u.f.wound_level();
        // The first check that fails is the reason.
        let checks = |list: &[(bool, Why)]| list.iter().find(|c| !c.0).map(|c| c.1);
        match g {
            // A second combatant can read the field while a bruiser presses.
            Read => checks(&[
                (d <= 12., Why::TooFar),
                (!close || support, Why::TooClose),
                (wounds < 2, Why::Hurt),
            ]),
            Cold => checks(&[(u.f.penalty() > 0, Why::Unhurt), (!support, Why::Support)]),
            // Archers can weave darkness while taking up a firing
            // position. Swordsmen save their one point for Potence
            // unless under ranged threat.
            Shadow => checks(&[
                (!close, Why::TooClose),
                (d <= 18., Why::TooFar),
                (
                    self.campaign.bag.ranged || u.attack_weapon() == Weapon::Crossbow,
                    Why::NoShots,
                ),
            ]),
            Wisp => checks(&[
                (!close, Why::TooClose),
                (d <= 15., Why::TooFar),
                (later || support, Why::Early),
                (h.condition.blinded == 0, Why::Unseeing),
            ]),
            Rigor => checks(&[
                (d <= 25., Why::TooFar),
                (!close || support || later || u.unyielding(), Why::Early),
                (u.condition.blinded == 0, Why::Blind),
            ]),
            Call => checks(&[
                (d <= 10., Why::TooFar),
                (support || !close, Why::TooClose),
                (support || u.unyielding() || later, Why::Early),
            ]),
            Rage => checks(&[
                (wounds >= 2, Why::Unhurt),
                (d <= 8., Why::TooFar),
                (later, Why::Early),
            ]),
            Command => checks(&[
                (eye_contact, Why::NoEyes),
                (d <= 9., Why::TooFar),
                (self.campaign.willpower < 9, Why::Willful),
                (
                    self.campaign
                        .vitae()
                        .is_some_and(|v| v.generation >= u.sorcerer_generation()),
                    Why::Elder,
                ),
                (support || !close || later, Why::Early),
            ]),
            // Halt an approach only when a ranged ally or a second
            // attacker can exploit it. One gaze for an encounter.
            Gaze => checks(&[
                (eye_contact, Why::NoEyes),
                (d <= 8., Why::TooFar),
                (!close, Why::TooClose),
                (
                    support || u.unyielding() || self.ammo(who).is_some(),
                    Why::NoHelp,
                ),
                (
                    !self
                        .units
                        .iter()
                        .take(self.team())
                        .any(|x| x.hostile().gaze_faced),
                    Why::Faced,
                ),
            ]),
            Fear | Awe => checks(&[
                (d <= 10., Why::TooFar),
                (!close || support || later, Why::Early),
            ]),
            // The Setites open with steel and bring out the tongue on
            // the next exchange. A wounded or disarmed guard, a prone
            // victim or a boss can bring it forward.
            Maw => checks(&[
                (close, Why::TooFar),
                (!support, Why::Support),
                (u.blood >= 2, Why::NoBlood),
                (
                    later
                        || u.unyielding()
                        || wounds >= 2
                        || u.attack_weapon().natural()
                        || h.condition.prone,
                    Why::Early,
                ),
            ]),
            Skin => checks(&[(wounds > 0, Why::Unhurt), (u.blood >= 2, Why::NoBlood)]),
            Shape => checks(&[(wounds >= 2, Why::Unhurt), (u.blood >= 2, Why::NoBlood)]),
            Bone => checks(&[
                (u.blood >= 2, Why::NoBlood),
                (!close || support, Why::TooClose),
            ]),
            Flame => checks(&[
                (d <= 14., Why::TooFar),
                (!close || later || support, Why::Early),
            ]),
            Theft => checks(&[
                (d <= 15., Why::TooFar),
                (later, Why::Early),
                (
                    self.campaign.vitae().is_some_and(|v| v.pool >= 3),
                    Why::Drained,
                ),
                (u.blood < u.role.reserve(), Why::Full),
            ]),
            _ => Some(Why::Unable),
        }
    }

    /// The gift about to be used, those passed over for it, then those it
    /// beat only by coming first.
    fn rivals(&self, who: usize, won: Gift) -> Vec<(Gift, Why)> {
        let gifts = self.units[who].gifts();
        let place = gifts.iter().position(|&g| g == won).unwrap_or(0);
        let failed = |&g: &Gift| {
            let why = match self.refusal(who, g) {
                Some(why) => why,
                None if self.prepare_gift(who, g).is_some() => Why::Second,
                None => Why::DryPool,
            };
            (g, why)
        };
        let ready =
            |&&g: &&Gift| self.refusal(who, g).is_none() && self.prepare_gift(who, g).is_some();
        std::iter::once((won, Why::Ready))
            .chain(gifts[..place].iter().map(failed))
            .chain(
                gifts[place + 1..]
                    .iter()
                    .filter(ready)
                    .map(|&g| (g, Why::Second)),
            )
            .collect()
    }

    /// It would spend this turn on a spell against the hero in control.
    pub(in crate::gate) fn will_cast(&self, who: usize) -> bool {
        self.planned_gift(who).is_some_and(|(g, _)| !g.quick())
    }

    // The same checks feed the initiative marker. Range, line of sight,
    // a change of target or a defense can still interrupt the cast.
    fn planned_gift(&self, who: usize) -> Option<(Gift, cast::Casting)> {
        let foe = &self.units[who];
        if !self.hostile_actor(who)
            || foe.hostile().paid
            || foe.hostile().cast
            || self.hero().wild().shelter.is_some()
            || self.hero().thought().shelter()
            || foe.acted
            || foe.condition.intent == Intent::Mend
            || foe.condition.intent == Intent::Earth && !foe.condition.invoked && foe.blood > 0
        {
            return None;
        }
        let mut ready: Vec<_> = foe
            .gifts()
            .iter()
            .copied()
            .filter(|&g| self.refusal(who, g).is_none())
            .filter_map(|g| self.prepare_gift(who, g).map(|cast| (g, cast)))
            .collect();
        let taste = |g| foe.faction().map_or(1., |f| f.gift(g));
        let mut worth: Vec<f32> = ready
            .iter()
            .map(|x| self.gift_worth(x.0) * taste(x.0))
            .collect();
        // The other option is to spend the turn on a plain attack instead.
        let press = foe.condition.intent == Intent::Press;
        let gap = self.range(who) - self.reach(who);
        worth.push(if !press || ready.iter().all(|x| x.0.quick()) {
            0.
        } else if gap <= 0. {
            0.3
        } else if gap <= self.walk_metres(who) * METRE {
            0.2
        } else {
            0.
        });
        let temper = self.temper(who, 0.);
        let n = scorer::by_whim(foe.condition.whim, &scorer::weights(&worth, temper))?;
        (n < ready.len()).then(|| ready.swap_remove(n))
    }

    /// What a gift is worth against the hero in front, next to 0.3 for a
    /// blow within reach. The marker asks every frame, so no dice here.
    fn gift_worth(&self, g: Gift) -> f32 {
        match g {
            _ if g.quick() => 0.6,
            Flame => 0.45,
            Theft | Shape => 0.4,
            Rage | Bone | Read => 0.3,
            // Worth more with friends ready to use it. Never on somebody
            // who has only just got a turn back.
            _ => {
                let ready = self.units[self.team()..]
                    .iter()
                    .filter(|u| {
                        u.alive() && u.engaged && !u.acted && u.condition.intent == Intent::Press
                    })
                    .count();
                let calm = if self.reeling(HERO) { 0.3 } else { 1. };
                (0.25 + 0.1 * ready.min(3) as f32) * calm
            }
        }
    }
    pub(in crate::gate) fn ready_gift(&self, who: usize) -> Option<Gift> {
        let u = &self.units[who];
        if u.gifts().is_empty()
            || u.condition.powers.magic.influence.is_some()
            || self.hud.views.visible.get(who) != Some(&true)
            || self.phase == Phase::React && self.current() == who
            || self.walk.is_some() && self.order.get(self.turn) == Some(&who)
        {
            return None;
        }
        self.planned_gift(who).map(|x| x.0)
    }
    pub(in crate::gate) fn enemy_disciplines(&mut self, h: &Handle, who: usize) -> bool {
        let Some((g, cast)) = self.planned_gift(who) else {
            return false;
        };
        if g == Flame && self.cramped(who) || !self.map.sight(h, self.units[who].at, self.hero().at)
        {
            return false;
        }
        let options = self.rivals(who, g);
        if !self.commit_gift(who, g) {
            return false;
        }
        self.chose(who, Ask::Power, choice::options(Pick::Power, options));
        if g.quick() {
            return false;
        }
        self.hostile_cast(who, g, cast);
        self.pass_enemy();
        self.timer = if matches!(g, Flame | Theft) {
            pace::GREAT_POWER
        } else {
            pace::POWER
        };
        true
    }

    /// Fire needs room, so its caster first steps out of reach. In a corner
    /// or in somebody's grip it cannot.
    pub(in crate::gate) fn makes_room(&mut self, h: &Handle, who: usize) -> bool {
        if !self.cramped(who)
            || self.bound(who)
            || self.stepped(who)
            || !matches!(self.planned_gift(who), Some((Flame, _)))
        {
            return false;
        }
        let Some(to) = self.retreat_point(h, who) else {
            return false;
        };
        if !self.walk_to(h, who, to, Goal::Cast) {
            return false;
        }
        self.message(format!("{} steps back to cast.", self.units[who].name()));
        true
    }

    pub(in crate::gate) fn finish_cast(&mut self, h: &Handle, who: usize) {
        if self.enemy_disciplines(h, who) {
            self.lands(who);
            self.turned(who, choice::Act::Cast, Why::Ready);
        } else if self.can_hit(h, who, HERO, Attack::Strike) {
            self.enemy_attack(h);
        } else {
            self.take_guard(h, Why::Space);
        }
    }

    /// Check again at contact so a blocked route never spends an attack buff.
    pub(in crate::gate) fn enemy_physical(&mut self, h: &Handle, i: usize, kind: Attack) {
        if !self.hostile_actor(i)
            || self.units[i].hostile().paid
            || self.units[i].hostile().cast
            || self.units[i].blood == 0
            || kind.ranged()
            || kind == Attack::Crush
            || matches!(kind, Attack::Feed(_))
            || self.hero().thought().shelter()
            || self.hero().wild().shelter.is_some()
            || !self.can_hit(h, i, HERO, kind)
            || self.offense(i, kind, HERO).attack_pool(kind) == 0
        {
            return;
        }
        let u = &self.units[i];
        let hurt = u.f.wound_level() > 0;
        let (lavish, settled) = (self.lavish(), self.settled());
        // Convert existing dots. Vozhd has six, which would otherwise
        // guarantee a crushing blow on characters with the short track.
        let might = (1..=3).contains(&u.f.potence)
            && !u.hostile().raised(Might)
            && (hurt || settled || u.unyielding())
            && (kind.uses_strength()
                || kind.automatic_damage(
                    Fighter {
                        mods: vtm_game::rpg::dark_ages::Modifiers {
                            active_potence: true,
                            ..u.f.mods
                        },
                        ..u.f
                    },
                    1,
                ) > 0);
        let slow = if u.f.celerity == 0 {
            None
        } else if u.hostile().raised(Speed) {
            Some(Why::Used)
        } else if !hurt && !lavish {
            Some(Why::Unhurt)
        } else {
            self.rules.grip.is_some().then_some(Why::Held)
        };
        let early = if lavish { Why::Lavish } else { Why::Boss };
        let options = if u.f.celerity > 0 && slow.is_none() {
            let second = might.then_some((Might, Why::Second));
            let why = if hurt { Why::Hurt } else { Why::Lavish };
            std::iter::once((Speed, why)).chain(second).collect()
        } else if might {
            let why = if hurt {
                Why::Hurt
            } else if settled && self.round >= 2 {
                Why::Settled
            } else {
                early
            };
            let slow = slow.map(|why| (Speed, why));
            std::iter::once((Might, why)).chain(slow).collect()
        } else {
            return;
        };
        self.commit_reflex(i, options);
    }

    /// The foe as a blow will find it. It pays for Endurance only once, so an
    /// earlier step of a plan has used that up.
    pub(in crate::gate) fn struck(&self, i: usize, k: Attack, used: wonders::Used) -> Fighter {
        let mut f = self.profile(i);
        f.mods.active_fortitude |= !used.struck(i) && self.will_endure(i, k);
        f
    }

    /// Will this foe pay for Endurance as soon as such an attack comes?
    fn will_endure(&self, i: usize, kind: Attack) -> bool {
        if !self.hostile_actor(i)
            || matches!(
                kind,
                Attack::Water
                    | Attack::Jet
                    | Attack::Hold
                    | Attack::Disarm
                    | Attack::Clinch
                    | Attack::Feed(_)
            )
        {
            return false;
        }
        let u = &self.units[i];
        (1..=3).contains(&u.f.fortitude)
            && u.blood > 0
            && !u.hostile().paid
            && !u.hostile().cast
            && !u.hostile().active(Skin)
            && !u.hostile().raised(Endurance)
            && (u.f.wound_level() > 0 || self.lavish())
            && !u.condition.powers.fortitude_used
            && !self.used_up(i, Endurance)
    }

    pub(in crate::gate) fn enemy_soak(&mut self, i: usize, kind: Attack) {
        if !self.will_endure(i, kind) {
            return;
        }
        let hurt = self.units[i].f.wound_level() > 0;
        let why = if hurt { Why::Hurt } else { Why::Lavish };
        self.commit_reflex(i, vec![(Endurance, why)]);
    }

    fn commit_reflex(&mut self, who: usize, options: Vec<(Gift, Why)>) {
        if self.commit_gift(who, options[0].0) {
            self.chose(who, Ask::Power, choice::options(Pick::Power, options));
        }
    }

    pub(in crate::gate) fn open_shadow(&mut self, who: usize) -> bool {
        self.units[who].gifts().contains(&Shadow)
            && self.refusal(who, Shadow).is_none()
            && self.commit_gift(who, Shadow)
    }

    fn commit_gift(&mut self, who: usize, g: Gift) -> bool {
        let (round, used) = (self.round, self.used_up(who, g));
        let u = &mut self.units[who];
        if u.blood < g.cost() || u.hostile().paid || used {
            return false;
        }
        u.blood -= g.cost();
        let m = u.hostile_mut();
        m.paid = g.cost() > 0;
        if !m.used.contains(&g) {
            m.used.push(g);
        }
        if g == Flame {
            m.burnt = round;
        }
        m.cast = !g.quick();
        let p = &mut u.condition.powers;
        match g {
            Might => p.potence = true,
            Speed => p.buy_speed(),
            Skin => p.hostile.scales = 2,
            Maw => p.hostile.fangs = true,
            Cold => p.hostile.cold = 2,
            Endurance => {
                p.fortitude_used = true;
                p.hostile.iron = true;
            }
            _ => (),
        }
        if g.quick() {
            self.gift_cue(who, g, true, true);
            let why = match g {
                Might => "Automatic Strength successes",
                Speed => "Extra action after regular turns",
                Endurance => "Automatic soak on this hit",
                Maw => "One aggravated tongue lash",
                Cold => "Ignore wounds for two rounds",
                Skin => "Scales for two rounds",
                Shadow => "Ranged attacks against this ghoul at +1 difficulty",
                _ => "",
            };
            self.log(format!(
                "{}   /   {}   /   {}   /   {why}",
                self.units[who].name(),
                g.label(),
                if g == Cold { "1 Willpower" } else { "1 blood" }
            ));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::discipline::tests::battle;

    /// An enemy four metres away in the second round, with five blood.
    fn foe(r: Resident) -> Gate {
        let mut g = battle(r).0;
        g.turn = 1;
        g.phase = Phase::Enemy;
        g.units[1].condition.intent = Intent::Press;
        g.units[1].at[0] = 4. * METRE;
        g.units[1].blood = 5;
        g
    }

    #[test]
    fn every_refusal_names_its_own_cause() {
        use Resident::*;
        type Set = fn(&mut Gate);
        let cases: [(Resident, Gift, Set, Option<Why>); 16] = [
            (Cantor, Rigor, |_| (), None),
            (
                Cantor,
                Rigor,
                |g| {
                    let mut ally = foe(Cantor).units.pop().unwrap();
                    ally.hostile_mut().cast = true;
                    g.units.push(ally);
                },
                Some(Why::Taken),
            ),
            (
                Cantor,
                Rigor,
                |g| {
                    let spell = Spell {
                        art: Call,
                        dice: 1,
                        left: 1,
                    };
                    g.units[0].hostile_mut().spell = Some(spell);
                },
                Some(Why::Spelled),
            ),
            (
                Cantor,
                Rigor,
                |g| g.units[0].hostile_mut().protection = 1,
                Some(Why::Braced),
            ),
            (Cantor, Rigor, |g| g.rules.spent = true, Some(Why::Braced)),
            (
                Cantor,
                Rigor,
                |g| g.units[1].condition.blinded = 1,
                Some(Why::Blind),
            ),
            (
                GioRifle,
                Wisp,
                |g| g.units[0].condition.blinded = 1,
                Some(Why::Unseeing),
            ),
            (
                GioFist,
                Command,
                |g| g.campaign.willpower = 9,
                Some(Why::Willful),
            ),
            (
                GioFist,
                Command,
                |g| g.campaign.journey.vitae.as_mut().unwrap().generation = 7,
                Some(Why::Elder),
            ),
            (Cultist, Gaze, |_| (), Some(Why::NoHelp)),
            (
                Cultist,
                Gaze,
                |g| {
                    g.units[1].condition.intent = Intent::Guard;
                    g.units[0].hostile_mut().gaze_faced = true;
                },
                Some(Why::Faced),
            ),
            (
                Vukodlak,
                Theft,
                |g| g.campaign.journey.vitae.as_mut().unwrap().pool = 2,
                Some(Why::Drained),
            ),
            (Vukodlak, Theft, |g| g.units[1].blood = 99, Some(Why::Full)),
            (
                Vukodlak,
                Theft,
                |g| g.campaign.journey.vitae.as_mut().unwrap().pool = 3,
                None,
            ),
            (Sorcerer, Flame, |g| g.units[1].at[0] = 13. * METRE, None),
            (
                Sorcerer,
                Flame,
                |g| g.units[1].at[0] = 15. * METRE,
                Some(Why::TooFar),
            ),
        ];
        for (n, (r, gift, set, why)) in cases.into_iter().enumerate() {
            let mut g = foe(r);
            set(&mut g);
            assert_eq!(g.refusal(1, gift), why, "case {n}");
        }
    }

    #[test]
    fn a_gift_without_dice_is_passed_over_and_never_second() {
        use Resident::*;
        // An unhurt foe needs no Skin, so it does not stand behind Gaze.
        let mut g = foe(Lucretia);
        g.units[1].condition.intent = Intent::Guard;
        let rows = g.rivals(1, Gaze);
        assert_eq!(rows, [(Gaze, Why::Ready)]);
        // Too hurt to aim the Flame that would come first.
        let mut g = foe(Ardan);
        g.units[1].f.wounds = g.units[1].f.boxes(6);
        assert_eq!(g.refusal(1, Flame), None);
        assert!(g.prepare_gift(1, Flame).is_none());
        let rows = g.rivals(1, Command);
        assert_eq!(rows[1], (Flame, Why::DryPool));
    }
}
