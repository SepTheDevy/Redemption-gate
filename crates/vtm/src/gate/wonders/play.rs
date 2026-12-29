//! Build previews from copies. Spend primed effects only at the actual opposed roll.
use super::*;
use Gift::*;

/// A shot at a named part or past the armour. Every plain gunshot also carries
/// a zone, but that zone is only the body.
fn called(k: Attack) -> bool {
    k.aimed()
        .is_some_and(|(_, zone, bypass)| zone != Location::Body || bypass)
}
fn physical(k: Attack) -> bool {
    !matches!(
        k,
        Attack::Water | Attack::Jet | Attack::Hold | Attack::Feed(_) | Attack::Vial | Attack::Crush
    )
}

/// One-time effects that the earlier steps of a plan will have used up.
/// `impact_one` and `spend_charms` use up the real ones. Keep them in step.
#[derive(Clone, Copy, Default)]
pub(in crate::gate) struct Used {
    own: u64,
    attacked: bool,
    /// Foes attacked so far, whether that attack rolled to hit, and whether
    /// their armour could stop it.
    foes: [Option<(usize, bool, bool)>; 4],
    /// Foes whose attack a guard has answered.
    met: [Option<usize>; 4],
}
impl Used {
    fn mark(&mut self, gifts: &[Gift]) {
        for g in gifts {
            self.own |= g.bit();
        }
    }
    pub(in crate::gate) fn attacked(self) -> bool {
        self.attacked
    }
    /// The first foe an earlier step attacks.
    pub(in crate::gate) fn first(self) -> Option<usize> {
        self.foes[0].map(|(i, ..)| i)
    }
    pub(in crate::gate) fn struck(self, to: usize) -> bool {
        self.foes.iter().flatten().any(|&(i, ..)| i == to)
    }
    pub(in crate::gate) fn met(self, who: usize) -> bool {
        self.met.contains(&Some(who))
    }
    /// Blows have been exchanged, in either direction.
    pub(in crate::gate) fn clashed(self) -> bool {
        self.attacked || self.met[0].is_some()
    }
    fn spent(self, g: Gift) -> bool {
        self.own & g.bit() != 0
    }
    /// The striker as this step finds them. The foe is missing while the plan
    /// has no target yet.
    pub(in crate::gate) fn attack(&mut self, k: Attack, f: Fighter, foe: Option<(usize, Fighter)>) {
        // A target that cannot move is hit without a roll.
        let rolled = physical(k) && foe.is_none_or(|(_, v)| !v.mods.immobile);
        self.attacked = true;
        if let Some((to, v)) = foe
            && let Some(slot) = self.foes.iter_mut().find(|s| s.is_none())
        {
            let soak = |bypass| {
                let mut f = f;
                f.mods.charm.bypass = bypass;
                k.soak_as(f, v, k.inflicted_damage(f, v))
            };
            *slot = Some((to, rolled, physical(k) && soak(true) < soak(false)));
        }
        if !rolled {
            return;
        }
        self.mark(&[Step, Breath, Lead, Jinx]);
        if called(k) {
            self.mark(&[Read]);
        }
        if foe.is_some_and(|(_, v)| v.wounds > 0) {
            self.mark(&[Hound]);
        }
        if k == Attack::Disarm {
            return;
        }
        self.mark(&[Edge]);
        let Some((_, v)) = foe else {
            self.mark(&[Hammerfall, Temper, Brand, Sun]);
            return;
        };
        // The others wait for armour or for a wound that they can change.
        if k.protected(v) {
            self.mark(&[Hammerfall]);
        }
        match k.inflicted_damage(f, v) {
            Damage::Bashing => self.mark(&[Temper]),
            Damage::Lethal if v.vampire || v.ghoul => self.mark(&[Brand, Sun]),
            Damage::Lethal | Damage::Aggravated => {}
        }
    }
    pub(in crate::gate) fn guard(&mut self, d: Defense, who: usize) {
        self.mark(match d {
            Defense::Parry(_) | Defense::Block(_) => &[Echo, Shale],
            Defense::Dodge(_) => &[Echo, Vow],
            Defense::None => return,
        });
        if let Some(slot) = self.met.iter_mut().find(|s| s.is_none()) {
            *slot = Some(who);
        }
    }
    fn own_left(self, mut c: Imprint) -> Imprint {
        c.primed &= !self.own;
        c
    }
    fn foe_left(self, to: usize, mut c: Imprint) -> Imprint {
        for (_, rolled, armour) in self.foes.into_iter().flatten().filter(|f| f.0 == to) {
            if rolled {
                c.take(Veil);
                c.take(Quench);
            }
            if armour {
                c.take(Fault);
            }
        }
        c
    }
}

fn shield(c: Imprint, ranged: bool) -> Option<(Gift, u8)> {
    [if ranged { Shell } else { Glass }, Rescue, Brace, Hearth]
        .into_iter()
        .find(|&g| c.has(g))
        .map(|g| (g, if matches!(g, Brace | Hearth) { 1 } else { 2 }))
}

/// The gifts that changed the damage type of this blow, each with the type it
/// made. The striker's gift works first, then that of the one who is hit.
pub(in crate::gate) fn conversions(
    k: Attack,
    a: Fighter,
    v: Fighter,
    s: &Strike,
) -> impl Iterator<Item = (Gift, Damage)> {
    let mut open = v;
    open.mods.charm = Default::default();
    let net = s.attack.successes.abs_diff(s.defense.successes);
    let raw = k.inflicted_damage(a, v);
    let sent = k.enchanted_damage(a, open, net);
    let own = match raw {
        _ if sent == raw => None,
        _ if s.charm.daybreak => Some(Sun),
        Damage::Lethal => Some(Brand),
        _ => Some(Temper),
    };
    let ward = match sent {
        _ if sent == s.damage_type => None,
        Damage::Aggravated => Some(Halo),
        _ => Some(Cushion),
    };
    // Without a damage success there was nothing to change. The soak against a
    // flame jet is the same for every type, so there only a wound counts.
    let felt = if k == Attack::Jet {
        s.lost
    } else {
        s.damage.successes
    };
    [own.map(|g| (g, sent)), ward.map(|g| (g, s.damage_type))]
        .into_iter()
        .flatten()
        .filter(move |_| felt > 0)
}

impl Gate {
    fn daybreak(&self, i: usize) -> Option<(Item, Rule)> {
        if i >= self.team() || !self.units[i].condition.imprint.allows(Sun, self.round) {
            return None;
        }
        let bag = self.kit_bag(i);
        bag.pieces
            .0
            .iter()
            .filter(|p| {
                p.item.slot() == Some(Slot::Main) && p.active(bag, self.units[i].wild().in_form())
            })
            .find_map(|p| {
                p.inscriptions()
                    .find(|r| r.gift == Sun)
                    .map(|r| (p.item, r))
            })
    }

    /// Extra dice on this attack roll, with the gift each comes from.
    pub(in crate::gate) fn gift_dice(&self, who: usize, k: Attack, used: Used) -> [(Gift, u8); 2] {
        let c = used.own_left(self.units[who].condition.imprint);
        let on = physical(k);
        [
            (Lead, 2 * u8::from(on && c.has(Lead))),
            (Read, 2 * u8::from(on && called(k) && c.has(Read))),
        ]
    }

    pub(in crate::gate) fn charm_attack(
        &self,
        who: usize,
        to: Option<usize>,
        k: Attack,
        used: Used,
        f: &mut Fighter,
    ) {
        if !physical(k) {
            return;
        }
        let c = used.own_left(self.units[who].condition.imprint);
        let v = to.map_or_else(Imprint::default, |t| {
            used.foe_left(t, self.units[t].condition.imprint)
        });
        let pain = f.penalty() > 0;
        let m = &mut f.mods;
        if c.has(Step) && m.step > 0 {
            m.charm.swift = true;
        }
        if c.has(Breath) && pain {
            m.ignore_pain = true;
        }
        for (gift, n) in self.gift_dice(who, k, used) {
            let cause = if gift == Lead {
                Cause::Leading
            } else {
                Cause::Reading
            };
            m.add(cause, n);
        }
        m.add(Cause::Veiled, 2 * u8::from(v.has(Veil)));
        m.charm.attack = i8::from(c.has(Hound) && to.is_some_and(|t| self.units[t].f.wounds > 0))
            - i8::from(c.has(Jinx));
        m.charm.dispel = v.has(Quench);
        if k != Attack::Disarm {
            self.charm_hit(who, to, k, used, f);
        }
    }

    /// What waits for the next hit, no matter how that blow comes about.
    fn charm_hit(&self, who: usize, to: Option<usize>, k: Attack, used: Used, f: &mut Fighter) {
        let c = used.own_left(self.units[who].condition.imprint);
        // Everybody else soaks a lethal wound no better than an aggravated
        // one. Neither gift would change anything, so both stay ready.
        let burns = to.is_none_or(|t| self.units[t].f.vampire || self.units[t].f.ghoul);
        let m = &mut f.mods.charm;
        m.damage = 2 * u8::from(c.has(Edge));
        m.brittle = c.has(Hammerfall);
        m.bypass = to.is_some_and(|t| used.foe_left(t, self.units[t].condition.imprint).has(Fault));
        m.ignite = burns && c.has(Brand);
        m.harden = c.has(Temper);
        m.daybreak = burns
            && !k.ranged()
            && !k.unarmed(f.weapon)
            && !matches!(k, Attack::Stake)
            && !used.spent(Sun)
            && self.daybreak(who).is_some();
    }

    pub(in crate::gate) fn charm_guard(
        &self,
        who: usize,
        to: usize,
        d: Defense,
        used: Used,
        f: &mut Fighter,
    ) {
        let c = used.own_left(self.units[to].condition.imprint);
        if matches!(d, Defense::Parry(_)) {
            // A parry that beats bare hands strikes back in the same moment.
            self.charm_hit(to, Some(who), Attack::Strike, used, f);
            // The off-hand dagger strikes that blow, not the enchanted weapon.
            f.mods.charm.daybreak &= !f.mods.parrying_dagger;
        }
        f.mods.charm.guard = u8::from(c.has(Echo));
        if matches!(d, Defense::Parry(_) | Defense::Block(_)) && c.has(Shale)
            || matches!(d, Defense::Dodge(_)) && c.has(Vow)
        {
            f.mods.charm.guard_dice = 3;
        }
    }

    pub(in crate::gate) fn charm_protection(&self, to: usize, ranged: bool, f: &mut Fighter) {
        let c = self.units[to].condition.imprint;
        f.mods.charm.halo = c.has(Halo);
        f.mods.charm.soften = c.has(Cushion);
        f.mods.charm.ward = shield(c, ranged).map_or(0, |(_, n)| n);
        f.mods.charm.reprieve = c.has(Luck);
        f.mods.charm.preserve = c.has(Mercy);
    }

    /// Tied blows are rolled one by one, but their wounds land together. One
    /// use of False Death answers all of them, even if only their sum kills.
    pub(in crate::gate) fn stay_death(&mut self, e: &mut Effect, spared: &mut Vec<usize>) {
        let i = e.victim();
        if !e.s.fells(self.units[i].f) {
            return;
        }
        if !spared.contains(&i) {
            if !self.units[i].condition.imprint.has(Luck) {
                return;
            }
            self.use_gift(i, Luck);
            spared.push(i);
        }
        e.s.reprieve(self.units[i].f);
        self.log(format!(
            "{} / {} survives the simultaneous blows",
            Luck.name(),
            self.units[i].name()
        ));
    }

    pub(in crate::gate) fn use_gift(&mut self, i: usize, g: Gift) {
        let name = self.units[i].condition.imprint.name(g);
        if self.units[i].condition.imprint.take(g) {
            self.trace(format!("{} / {name} used", self.units[i].name()));
        }
    }

    /// An attack that lost its last dice to Blind Spot is never rolled. The
    /// gift has stopped it all the same, so it is used up here.
    pub(in crate::gate) fn spend_veil(&mut self, h: &Handle) {
        let (who, ready) = (self.current(), self.hero().condition.imprint);
        if !self.units[HERO].condition.imprint.take(Veil) {
            return;
        }
        // Without the gift the foe may have picked another attack, such as a shot.
        let k = self.maneuver();
        if self.offense(who, k, HERO).attack_pool(k) > 0 && self.can_hit(h, who, HERO, k) {
            self.log(format!(
                "{}'s {} stopped the attack and is used up.",
                self.hero().name(),
                Veil.name()
            ));
        } else {
            self.units[HERO].condition.imprint = ready;
        }
    }

    /// Fire leaves aggravated wounds on the undead and lethal ones on the living.
    pub(in crate::gate) fn burn_type(f: Fighter) -> Damage {
        if f.vampire {
            Damage::Aggravated
        } else {
            Damage::Lethal
        }
    }

    /// Fortitude is rolled when a flame is thrown. What the victim holds ready
    /// meets it when it burns. One False Death answers everything that lands in
    /// the same moment.
    pub(in crate::gate) fn guard_flame(
        &mut self,
        i: usize,
        n: u8,
        spared: &mut Vec<usize>,
    ) -> (Damage, u8) {
        let kind = Self::burn_type(self.units[i].f);
        self.guard_harm(i, "fire", (kind, n), true, spared)
    }

    /// White Halo and Still Air change harm before it is soaked, as they do
    /// with a blow. Harm that hit nobody uses up neither.
    pub(in crate::gate) fn soften_harm(
        &mut self,
        i: usize,
        what: &str,
        sent: Damage,
        hit: bool,
    ) -> Damage {
        let (gift, made) = match sent {
            Damage::Aggravated => (Halo, Damage::Lethal),
            Damage::Lethal => (Cushion, Damage::Bashing),
            Damage::Bashing => return sent,
        };
        if !hit || !self.units[i].condition.imprint.has(gift) {
            return sent;
        }
        self.use_gift(i, gift);
        let halved = if made == Damage::Bashing && self.units[i].f.vampire {
            ", halved after soak"
        } else {
            ""
        };
        self.message(format!(
            "{}   /   {} turned the {what} into {} damage{halved}",
            self.units[i].name(),
            gift.name(),
            made.label()
        ));
        made
    }

    /// What somebody holds ready meets harm that no blow deals. Only a gift
    /// that helped is used up.
    pub(in crate::gate) fn guard_harm(
        &mut self,
        i: usize,
        what: &str,
        (damage_type, lost): (Damage, u8),
        ranged: bool,
        spared: &mut Vec<usize>,
    ) -> (Damage, u8) {
        let ready = self.units[i].condition.imprint;
        let mut v = self.units[i].f;
        self.charm_protection(i, ranged, &mut v);
        v.mods.charm.reprieve |= spared.contains(&i);
        let mut s = Strike {
            damage_type,
            lost,
            ..Default::default()
        };
        s.reduce_harm(v, false);
        let mut told = Vec::new();
        if s.charm.stopped > 0
            && let Some((g, _)) = shield(ready, ranged)
        {
            self.use_gift(i, g);
            told.push(format!(
                "{} stopped {} damage from the {what}",
                g.name(),
                s.charm.stopped
            ));
        }
        if s.lost > 0 && v.mods.charm.halo && s.damage_type == Damage::Aggravated {
            s.damage_type = Damage::Lethal;
            self.use_gift(i, Halo);
            told.push(format!(
                "{} turned the {what} into lethal damage",
                Halo.name()
            ));
        }
        if s.charm.rescued {
            if !spared.contains(&i) {
                self.use_gift(i, Luck);
                spared.push(i);
            }
            told.push(format!("{} left 1 HP", Luck.name()));
        }
        if !told.is_empty() {
            self.message(format!(
                "{}   /   {}",
                self.units[i].name(),
                told.join("   /   ")
            ));
        }
        (s.damage_type, s.lost)
    }

    pub(in crate::gate) fn spend_charms(
        &mut self,
        hit: &Impact,
        f: Fighter,
        v: Fighter,
        s: &Strike,
    ) {
        let Impact {
            who: i,
            to: t,
            kind: k,
            defense: d,
        } = *hit;
        if physical(k) && !s.attack.dice.is_empty() {
            if called(k) {
                self.use_gift(i, Read);
            }
            let second = self.rules.first > 0 || self.rules.extra.is_some() || self.goes_on();
            if i == HERO && second {
                self.use_gift(i, Step);
            }
            // The plain profile still shows whether wounds would have cost dice.
            if self.profile(i).penalty() > 0 {
                self.use_gift(i, Breath);
            }
            self.use_gift(i, Lead);
            self.use_gift(i, Jinx);
            if v.wounds > 0 {
                self.use_gift(i, Hound);
            }
            self.use_gift(t, Veil);
        }
        if s.charm.dispelled {
            self.use_gift(t, Quench);
        }
        if !s.defense.dice.is_empty() {
            self.use_gift(t, Echo);
            match d {
                Defense::Block(_) | Defense::Parry(_) => self.use_gift(t, Shale),
                Defense::Dodge(_) => self.use_gift(t, Vow),
                _ => {}
            }
        }
        if !s.connected {
            return;
        }
        let (source, recipient, attacker, defender, action) = if s.counter {
            (t, i, v.parry_weapon(), f, Attack::Strike)
        } else {
            (i, t, f, v, k)
        };
        if attacker.mods.charm.damage > 0 && !s.damage.dice.is_empty() {
            self.use_gift(source, Edge);
        }
        if s.charm.saved_armor {
            self.use_gift(recipient, Mercy);
        }
        if attacker.mods.charm.brittle && s.damage.successes > 0 && action.protected(defender) {
            self.use_gift(source, Hammerfall);
        }
        if s.charm.bypass {
            self.use_gift(recipient, Fault);
        }
        for (g, made) in conversions(action, attacker, defender, s) {
            match g {
                Sun => {
                    if let Some((item, r)) = self.daybreak(source) {
                        self.units[source].condition.imprint.spend(Sun, self.round);
                        let line = format!("{} before soak", made.label());
                        self.gear_log(source, item, r, line);
                    }
                }
                Halo | Cushion => self.use_gift(recipient, g),
                _ => self.use_gift(source, g),
            }
        }
        if s.charm.stopped > 0
            && let Some((g, _)) = shield(self.units[recipient].condition.imprint, action.ranged())
        {
            self.use_gift(recipient, g);
        }
        if s.charm.rescued {
            self.use_gift(recipient, Luck);
        }
        if s.lost > 0 {
            self.backlash(source, recipient);
        }
    }

    /// The gift that waits for a wound, by a blow or by a flame. It stays
    /// ready while the attacker already defends worse next round.
    pub(in crate::gate) fn backlash(&mut self, source: usize, recipient: usize) {
        if !self.units[source].condition.still_distracted(self.round)
            && self.units[recipient].condition.imprint.take(Return)
        {
            self.units[source].condition.distract(self.round);
            self.log(format!(
                "Backlash / {} defends at +2 difficulty next round",
                self.units[source].name()
            ));
        }
    }
}
