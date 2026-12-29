use super::*;
use Gift::*;
use inventory::gems::Echo as Stone;

impl Gate {
    fn burden(&self, i: usize) -> u8 {
        let f = self.units[i].f;
        f.wounds.saturating_sub(f.aggravated)
    }
    pub(super) fn allies(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        (0..self.team()).filter(move |&j| j != i && self.units[j].alive())
    }
    /// Whether this unit wears anything that a blow could ignore or break.
    fn armored(&self, i: usize) -> bool {
        let f = self.units[i].f;
        f.armor > 0 || f.helmet
    }
    /// Extra metres for the next move. The larger bonus counts, they never add
    /// up. Says whether anything was gained.
    pub(in crate::gate) fn gift_stride(&mut self, i: usize, m: u8) -> bool {
        let c = &mut self.units[i].condition;
        let change = c.next_stride < m;
        c.next_stride = c.next_stride.max(m);
        change
    }
    /// Get back into balance. Names every setback that was cleared.
    fn steady(&mut self, i: usize) -> Vec<&'static str> {
        let c = &mut self.units[i].condition;
        let mut gone = vec![];
        if std::mem::take(&mut c.stumble) {
            gone.push("stumble");
        }
        // The mark of an earlier round no longer costs anything.
        if c.still_unbalanced(self.round) {
            gone.push("imbalance");
        }
        c.unbalanced = 0;
        c.unbalanced_now = 0;
        gone
    }
    pub(super) fn prime(&mut self, i: usize, g: Gift) -> Option<String> {
        let foe = i >= self.team();
        let u = &mut self.units[i];
        if !u.alive() || !u.condition.imprint.keep(g) {
            return None;
        }
        Some(format!("{} / {}", u.name(), g.held(foe)))
    }
    fn second_swing(&mut self, i: usize, t: usize) -> Option<String> {
        // A relic gave this hero an action in this round. The charge stays.
        if self.units[i].condition.relics.earned == self.round {
            return None;
        }
        let f = self.profile(i);
        let bag = self.kit_bag(i);
        let k = if bag.ranged && !bag.sheathed {
            if let Some(gun) = bag.gun() {
                let k = gun.shot(FireMode::Single);
                if !bag.can_fire(k.fire()?) {
                    return None;
                }
                k
            } else if bag.bow().is_some() && bag.count(Item::Arrow) > 0 {
                Attack::Shot
            } else {
                return None;
            }
        } else {
            Attack::Strike
        };
        if !k.ranged() && (f.weapon.natural() || self.units[i].condition.prone) {
            return None;
        }
        // This is an ordinary, confirmable action at the end of initiative.
        // Never replace a riposte, a series, a reserved guard, or an active follow-up.
        let mut a = f;
        a.mods.step = 2;
        if !self
            .units
            .iter()
            .enumerate()
            .skip(self.team())
            .any(|(j, u)| {
                let a = self.offense_profile(i, k, j, a);
                u.alive()
                    && u.engaged
                    && !u.unseen()
                    && !u.dormant()
                    && self
                        .range_cost(i, k, a.weapon, distance(u.at, self.units[i].at) / METRE)
                        .is_some()
                    && a.attack_pool(k) > 0
                    && k.allowed_in_series(a, self.profile(j))
            })
        {
            return None;
        }
        let r = self.rules_mut(i);
        if r.extra.is_some()
            || !r.queue.is_empty()
            || r.grip.is_some()
            || r.guard_step > 0
            || !r.guards.is_empty()
        {
            return None;
        }
        r.queue.push_back(tactics::Follow {
            attack: k,
            step: 2,
            target: t,
            fixed: false,
            forecast: None,
            relic: None,
        });
        self.note_swing(i);
        Some(
            if k.ranged() {
                "Second shot queued / action 2"
            } else {
                "Second swing queued / action 2"
            }
            .into(),
        )
    }

    pub(super) fn grant(&mut self, i: usize, t: usize, g: Gift) -> Option<String> {
        let next = self.round.saturating_add(1);
        match g {
            Sun => None, // Instant, inside the original hit before soak.
            Face => self.turn_head(i, t),
            Relay => self.call_next(i),
            Taunt => self.dare(i, t),
            Fade => self.slip_away(i),
            Spread => self.spread_mark(t),
            Swap => self.quicken(i),
            Fault if !self.armored(t) => None,
            Mercy if !self.armored(i) => None,
            Again => self.second_swing(i, t),
            Feast => {
                let drain = self.grant(i, t, Scarlet)?;
                let u = &mut self.units[i];
                if u.f.wounds > u.f.aggravated {
                    u.f.heal(1);
                    u.condition.mend(1);
                    Some(format!("{drain} / healed 1 HP"))
                } else {
                    Some(drain)
                }
            }
            Spring => {
                let mut lines: Vec<_> = self.grant(i, t, Set).into_iter().collect();
                if self.gift_stride(i, 4) {
                    lines.push("+4 m next move".into());
                }
                (!lines.is_empty()).then(|| lines.join(" / "))
            }
            Root => {
                let msg = self.mend_one(i)?;
                self.units[i].condition.hobbled = true;
                Some(format!("{msg} / next move halved"))
            }
            Knell => {
                let ready = self.units[..self.team()].iter().any(|u| {
                    u.alive()
                        && u.person
                            .is_some_and(|p| self.campaign.dots(p, training::BONE) >= 3)
                });
                if !ready || (0..self.team()).any(|j| self.units[j].condition.imprint.has(Knell)) {
                    return None;
                }
                self.prime(i, g)
            }
            Duelist => {
                let line = self.second_swing(i, t)?;
                self.units[i].condition.imprint.keep(Toll);
                Some(format!("{line} / -2 initiative"))
            }
            Hammerfall | Mercy => self.prime(i, g),
            Ash => {
                self.prime(i, Brand)?;
                self.units[i].condition.imprint.keep(Toll);
                Some(g.effect().into())
            }
            Borrow => {
                if self.units[t].condition.imprint.has(Toll)
                    || self.units[i].condition.imprint.has(Tempo)
                {
                    return None;
                }
                self.units[i].condition.imprint.keep(Tempo);
                self.units[t].condition.imprint.keep(Toll);
                Some(g.effect().into())
            }
            Vendetta => {
                self.prime(t, Quench)?;
                self.units[t].condition.imprint.keep(Vendetta);
                self.units[i].condition.hobbled = true;
                Some(g.effect().into())
            }
            Lead | Aid | Gifted | Rescue => {
                let j = match g {
                    Lead => self
                        .allies(i)
                        .filter(|&j| !self.units[j].condition.imprint.has(g))
                        .min_by(|&a, &b| {
                            distance(self.units[i].at, self.units[a].at)
                                .total_cmp(&distance(self.units[i].at, self.units[b].at))
                        })?,
                    Aid => self.allies(i).max_by_key(|&j| self.burden(j))?,
                    Rescue => self
                        .allies(i)
                        .filter(|&j| !self.units[j].condition.imprint.has(g))
                        .max_by_key(|&j| self.units[j].f.wounds)?,
                    _ => self.allies(i).min_by_key(|&j| self.resolve_left(j))?,
                };
                match g {
                    Gifted => self.echo_effect(j, t, Stone::Answer),
                    Aid => self.mend_one(j),
                    _ => self.prime(j, g),
                }
            }
            Flare => self.echo_effect(i, t, Stone::Mark),
            Snag => self.echo_effect(i, t, Stone::Bind),
            Check => self.echo_effect(i, t, Stone::Hobble),
            Recoil => self.echo_effect(i, t, Stone::Shock),
            Center => self.echo_effect(i, t, Stone::Answer),
            Stitch => self.mend_one(i),
            Scarlet => (self.units[t].available_blood() > 0 && self.drink(i, t, 1) > 0)
                .then(|| format!("1 blood from {}", self.units[t].name())),
            Set => {
                let c = &mut self.units[i].condition;
                let mut gone = vec![];
                if c.crippled.max(c.arm).max(c.blinded) > 0 {
                    c.mend(u8::MAX);
                    gone.push("limb and eye penalties");
                }
                if std::mem::take(&mut c.hobbled) {
                    gone.push("half speed");
                }
                gone.extend(self.steady(i));
                (!gone.is_empty()).then(|| format!("Cleared {}", gone.join(", ")))
            }
            Courage | Passage | Knit | Hearth => {
                let team = self.team();
                let mut n = 0;
                for j in 0..team {
                    if !self.units[j].alive() {
                        continue;
                    }
                    let changed = match g {
                        Passage => i != j && self.gift_stride(j, 3),
                        Hearth => self.units[j].condition.imprint.keep(g),
                        Knit => {
                            let u = &mut self.units[j];
                            if u.f.wounds <= u.f.aggravated {
                                continue;
                            }
                            u.f.heal(1);
                            u.condition.mend(1);
                            true
                        }
                        _ => !self.steady(j).is_empty(),
                    };
                    n += u8::from(changed);
                }
                (n > 0).then(|| format!("{} / {n} affected", g.effect()))
            }
            Twins => {
                let mut rivals = (self.team()..self.units.len())
                    .filter(|&j| {
                        let u = &self.units[j];
                        u.engaged
                            && u.alive()
                            && !u.unseen()
                            && !u.dormant()
                            && !u.condition.stumble
                    })
                    .collect::<Vec<_>>();
                if rivals.len() < 2 {
                    return None;
                }
                rivals.sort_by(|&a, &b| {
                    distance(self.units[a].at, self.units[i].at)
                        .total_cmp(&distance(self.units[b].at, self.units[i].at))
                });
                let (l, r) = (rivals[0], rivals[1]);
                self.units[l].condition.stumble = true;
                self.units[r].condition.stumble = true;
                Some(format!(
                    "{} and {} / next attack -1d",
                    self.units[l].name(),
                    self.units[r].name()
                ))
            }
            Rally => {
                let c = &mut self.units[i].condition;
                let slow = c.rise_slow == next;
                if slow {
                    c.rise_slow = 0;
                }
                let told = match (slow, self.gift_stride(i, 2)) {
                    (true, true) => "Slow rise cleared / +2 m",
                    (true, false) => "Slow rise cleared",
                    (false, true) => "+2 m next move",
                    (false, false) => return None,
                };
                Some(told.into())
            }
            Rush => self.gift_stride(i, 4).then(|| g.effect().into()),
            Daze => {
                let c = &mut self.units[t].condition;
                if c.still_distracted(self.round) {
                    return None;
                }
                c.distract(self.round);
                Some(format!(
                    "{} / +2 defence difficulty next round",
                    self.units[t].name()
                ))
            }
            Fault | Toll | Jinx | Quench => self.prime(t, g),
            Luck | Brand | Cushion | Brace | Shale | Temper | Glass | Shell | Read | Breath
            | Veil | Edge | Halo | Vow | Hound | Return | Tempo | Step | Echo => self.prime(i, g),
        }
    }
}
