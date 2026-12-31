//! DA20 Bone Path pp.279–280, Creatio Ignis p.297, V20 pp.217–218.
//! The campaign's two recovered tomes serve as teachers. Conjuration,
//! an aimed throw and Fortitude are independent tests.
use super::{
    arts::{Influence, Pool},
    *,
};
use Art::*;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Sorcery {
    pub ward: u8,
    pub familiar: bool,
    pub possessed: bool,
    pub acid: bool,
    pub decay: bool,
    pub bent: u8,
    pub wither: u8,
    pub burn: u8,
    /// The foe whose flame it is. Zero for a flame of one's own.
    pub burner: usize,
}
impl Sorcery {
    pub fn valid(&self) -> bool {
        self.ward <= 3 && self.bent <= 3 && self.wither <= 3 && self.burn <= 21
    }
    pub fn next_round(&mut self) {
        self.acid = false;
        self.bent = self.bent.saturating_sub(1);
        self.wither = self.wither.saturating_sub(1);
    }
    /// Warped wood stops neither a blade nor a fist.
    pub fn bars(&self, d: Defense) -> bool {
        self.bent > 0 && !matches!(d, Defense::Dodge(_))
    }
    pub fn apply(&self, f: &mut Fighter) {
        f.mods.add(Cause::Bent, self.bent.min(1));
        f.mods.add(Cause::Withered, (self.wither > 0).into());
        if self.decay {
            if f.armor > 0 {
                f.armor = f.armor.saturating_sub(2);
            } else {
                f.shift(Cause::Decay, -1);
            }
        }
        if self.acid && f.weapon == Weapon::Unarmed {
            f.weapon = Weapon::Feral;
            f.damage = f.strength;
        }
    }
}

/// How far a flame flies for each success, in metres.
pub(in crate::gate) const YARDS: f32 = 9.144;
/// The dice of a rite that only the will carries. A permanent rating of six is
/// shared by the party. Points spent earlier in the night and wounds do not
/// reduce it.
pub(in crate::gate) fn will_in(f: Fighter, a: Art, l: &mut impl Ledger) -> u8 {
    Tally::new(l)
        .add("Willpower", 6)
        .add(GEAR, focus(f, a.discipline().0))
        .floor()
        .total()
}
/// Greater feats of blood sorcery are harder.
pub(in crate::gate) fn casting_in(level: u8, l: &mut impl Ledger) -> u8 {
    Tally::new(l)
        .add(STANDARD, 3)
        .add("Power level", level)
        .total()
}

impl Unit {
    pub(in crate::gate) fn rites(&self) -> &Sorcery {
        &self.condition.powers.magic.rites
    }
    pub(in crate::gate) fn rites_mut(&mut self) -> &mut Sorcery {
        &mut self.condition.powers.magic.rites
    }
}

impl Gate {
    pub(in crate::gate) fn rite_reason(&self, a: Art) -> Option<&'static str> {
        let hero = self.hero().rites();
        let k = self.focus_foe();
        let t = k.map(|i| &self.units[i]);
        let close = matches!(a, Decay | Atrophy | Dust);
        match a {
            Seal if hero.ward > 0 => Some("Already behind a corpse."),
            Familiar if hero.familiar => Some("Your servant is already scouting."),
            Possess if hero.possessed => Some("Possession is active."),
            Seal | Familiar if !self.nearby_remains() => Some("Requires remains within 6 m."),
            Possess if self.servants(self.campaign.party.lead) == 0 => {
                Some("Raise a corpse first.")
            }
            Exorcise if t.is_some_and(|u| u.f.vampire || !u.has_mind() || u.unyielding()) => {
                Some("Only mortals and ghouls.")
            }
            Exorcise
                if t.is_some_and(|u| {
                    u.condition.powers.magic.defiant || u.condition.powers.magic.influence.is_some()
                }) =>
            {
                Some("Already under control or immune.")
            }
            _ if close && k.is_some_and(|i| self.range(i) > TOUCH * METRE) => {
                Some("Requires touch   /   Within 2 m.")
            }
            Decay if t.is_some_and(|u| u.rites().decay) => Some("Gear already weakened."),
            Decay if t.is_some_and(|u| u.f.armor == 0 && u.attack_weapon().natural()) => {
                Some("No equipment to decay.")
            }
            Gnarl
                if t.is_some_and(|u| {
                    !u.f.shield
                        && !matches!(
                            u.attack_weapon(),
                            Weapon::Staff
                                | Weapon::Spear
                                | Weapon::Halberd
                                | Weapon::Longbow
                                | Weapon::Crossbow
                                | Weapon::Hammer
                                | Weapon::Battleaxe
                                | Weapon::Scythe
                        )
                        && (u.condition.disarmed
                            || !matches!(
                                u.kind,
                                Kind::Resident(
                                    Resident::GioBat
                                        | Resident::VenBat
                                        | Resident::GioStake
                                        | Resident::StakeHunter
                                        | Resident::StakeAide
                                )
                            ))
                }) =>
            {
                Some("Requires a wooden haft, bow, stake or shield.")
            }
            Acid if hero.acid
                || self.hero().wild().in_form()
                || self.campaign.vitae().is_some_and(|v| v.feral) =>
            {
                Some("Already using aggravated claws or acid.")
            }
            Atrophy if t.is_some_and(|u| !u.has_mind()) => {
                Some("Requires a living or Cainite limb.")
            }
            Dust if t.is_some_and(|u| u.f.vampire || !u.has_mind() || u.unyielding()) => {
                Some("Only mortals and ghouls.")
            }
            _ => None,
        }
    }

    pub(in crate::gate) fn rite_pool(&self, by: Caster, a: Art) -> Option<Pool> {
        let occult = if by.who == Person::Serena { 3 } else { 2 };
        Some(match a {
            Seal => Pool("Wits", by.wits, "Occult", occult, 7),
            Familiar => Pool("Intelligence", 3, "Occult", occult, 7),
            _ => return None,
        })
    }

    pub(in crate::gate) fn cast_bone(&mut self, a: Art, k: Option<usize>) {
        if a == Possess {
            self.units[HERO].rites_mut().possessed = true;
            self.power_cue(Power::Art(a), None, true);
            self.message("Possession   /   The dead gain 2 Brawl dice and 1 Strength");
            return;
        }
        if a == Exorcise {
            let i = k.unwrap();
            let courage = self.units[i].resolve_dots();
            let bonus = focus(self.profile(HERO), a.discipline().0);
            let r = self.wp_roll(will_in(self.profile(HERO), a, &mut ()), 6);
            let d = self.action_roll(i, courage, 6);
            let won = r.successes > d.successes;
            self.power_cue(Power::Art(a), Some(i), won);
            if won {
                let extra = u8::from(self.units[i].acted);
                self.units[i].condition.powers.magic.influence = Some(Influence {
                    source: self.campaign.party.lead,
                    art: Charm,
                    strength: 1,
                    rounds: 1 + extra,
                });
            }
            self.opposed(
                a.label(),
                (HERO, &r, 6, with_focus("Willpower 6".into(), bonus)),
                (i, &d, 6, format!("Willpower {courage}")),
                if won { "Soul banished" } else { "Resisted" },
                if won {
                    "Loses next action unless attacked first"
                } else {
                    "No effect"
                },
            );
            self.note = if won {
                "Baleful Exorcism   /   Soul banished"
            } else {
                "Baleful Exorcism   /   Resisted"
            }
            .into();
            return;
        }
        let pool = self.rite_pool(self.caster(), a).unwrap();
        let f = self.profile(HERO);
        let r = self.wp_roll(pool.dice(f, a), pool.4);
        let n = r.successes.min(3);
        let effect = if n == 0 {
            "Remains still".to_owned()
        } else if a == Seal {
            self.units[HERO].rites_mut().ward = n;
            format!("A corpse blocks {n} attack dice on the next strike")
        } else {
            self.units[HERO].rites_mut().familiar = true;
            "The familiar distracts attackers   /   +1 die on defenses".into()
        };
        self.art_result(a, &pool, &r, &effect);
    }

    pub(in crate::gate) fn casting_level(&self, a: Art) -> u8 {
        if a == Flame {
            let cap = self.campaign.has_dots(training::FLAMES).clamp(1, 5);
            match self.hud.flame_level {
                0 => cap,
                chosen => chosen.min(cap),
            }
        } else {
            a.discipline().1
        }
    }
    /// What a body rolls against its withering, at difficulty 8.
    pub(in crate::gate) fn withstand(&self, i: usize, a: Art) -> [(&'static str, u8); 2] {
        let f = self.profile(i);
        let skill = if a == Atrophy {
            ("Athletics", f.athletics)
        } else {
            ("Courage", self.units[i].courage())
        };
        [("Stamina", f.stamina), skill]
    }
    pub(in crate::gate) fn flame_scale(n: u8) -> (u8, u8) {
        [(1, 3), (1, 4), (2, 5), (2, 7), (3, 9)][usize::from(n.clamp(1, 5) - 1)]
    }
    pub(in crate::gate) fn cast_tome(&mut self, h: &Handle, a: Art, to: Option<usize>) {
        let level = self.casting_level(a);
        let diff = casting_in(level, &mut ());
        let bonus = focus(self.profile(HERO), a.discipline().0);
        let r = self.wp_roll(will_in(self.profile(HERO), a, &mut ()), diff);
        let n = r.successes;
        if n == 0 {
            let backfire = a == Flame && r.botch;
            self.power_cue(Power::Art(a), to, false);
            self.record_test(
                HERO,
                a.label(),
                &r,
                diff,
                with_focus("Willpower 6".into(), bonus),
                if backfire {
                    "Backfire   /   1 aggravated"
                } else {
                    "No effect"
                },
            );
            self.note = format!(
                "{}   /   {}",
                a.label(),
                if backfire { "Backfire" } else { "Failed" }
            );
            if backfire {
                self.queue_burn(HERO, HERO, 1);
            }
            return;
        }
        if a == Acid {
            self.power_cue(Power::Art(a), None, true);
            self.units[HERO].rites_mut().acid = true;
            self.campaign.bag.sheathed = true;
            self.campaign.bag.ranged = false;
            self.refresh(h);
            self.record_test(
                HERO,
                a.label(),
                &r,
                diff,
                with_focus("Willpower 6".into(), bonus),
                "Unarmed strikes deal aggravated damage this round",
            );
            self.note = "Acidic Touch   /   Aggravated strikes".into();
            return;
        }
        let i = to.unwrap();
        self.break_truce(HERO, i);
        let name = self.units[i].name().to_owned();
        if a == Flame {
            let range = f32::from(n) * YARDS * METRE;
            let short = self.range(i) > range;
            self.record_test(
                HERO,
                a.label(),
                &r,
                diff,
                with_focus("Willpower 6".into(), bonus),
                &format!("Rank {level}   /   {:.1} m reach", range / METRE),
            );
            if short {
                self.power_cue(Power::Art(a), Some(i), false);
                self.message("Flame falls short");
                return;
            }
            self.throw_flame(HERO, i, level);
            return;
        }
        let f = self.profile(i);
        let turns = 2 + u8::from(self.units[i].acted);
        let why = match a {
            Decay => {
                self.units[i].rites_mut().decay = true;
                if f.armor > 0 {
                    "Armour weakened   /   −2 soak dice"
                } else {
                    "Weapon decays   /   −1 damage die"
                }
            }
            Gnarl => {
                self.units[i].rites_mut().bent = turns;
                "Wood twists   /   −1 attack die, no parry or block for 2 turns"
            }
            Atrophy | Dust => {
                let [(_, stamina), (skill, value)] = self.withstand(i, a);
                let d = self.action_roll(i, stamina + value, 8);
                let won = if a == Atrophy {
                    d.successes < 3
                } else {
                    d.successes < n
                };
                self.power_cue(Power::Art(a), Some(i), won);
                let why = if !won {
                    "Resisted"
                } else {
                    self.units[i].rites_mut().wither = turns;
                    // A called hit may already have hurt the limb worse.
                    let c = &mut self.units[i].condition;
                    if a == Atrophy {
                        c.arm = c.arm.max(3 - d.successes);
                        "Arm withers   /   Weaker attacks and defense"
                    } else {
                        c.crippled = c.crippled.max((n - d.successes).min(3));
                        "Aged   /   Slower movement and weaker attacks"
                    }
                };
                self.opposed(
                    a.label(),
                    (HERO, &r, diff, with_focus("Willpower 6".into(), bonus)),
                    (i, &d, 8, format!("Stamina {} + {skill} {value}", f.stamina)),
                    if won { "Withered" } else { "Resisted" },
                    why,
                );
                self.note = format!("{name}   /   {why}");
                return;
            }
            _ => unreachable!(),
        };
        self.power_cue(Power::Art(a), Some(i), true);
        self.note = format!("{name}   /   {why}");
        self.record_test(
            HERO,
            a.label(),
            &r,
            diff,
            with_focus("Willpower 6".into(), bonus),
            &self.note.clone(),
        );
    }

    pub(in crate::gate) fn throw_flame(&mut self, who: usize, to: usize, level: u8) {
        let f = self.profile(who);
        let (perception, alertness) = if who == HERO {
            (3, 2)
        } else {
            self.units[who].role.ambush_traits()
        };
        let dice = f.pool_for(perception + alertness, false);
        let hit = self.action_roll(who, dice, 6);
        self.spell_cue(who, Some(to), spells::Sign::Flame, hit.successes > 0, true);
        let source = dice::pool(
            f,
            format!("Perception {perception} + Alertness {alertness}"),
            false,
        );
        if hit.successes == 0 {
            self.record_test(who, "Hurl flame", &hit, 6, source, "Missed");
            self.note = "Hurl flame   /   Missed".into();
            return;
        }
        let (base, diff) = Self::flame_scale(level);
        let defender = self.profile(to);
        // Fire and sunlight ignore the active Fortitude conversion. The
        // underlying Fortitude still supplies an ordinary soak roll.
        let soak = defender.fortitude;
        let saved = Roll::make(soak, diff, false, &mut || self.die());
        let lost = base.saturating_sub(saved.successes);
        let label = if lost > 0 {
            format!("{lost} {}", Self::burn_type(defender).label())
        } else {
            "Soaked".into()
        };
        self.opposed(
            "Hurl flame",
            (who, &hit, 6, source),
            (to, &saved, diff, format!("Fortitude {soak}")),
            &label,
            "Fire bypasses worn armour",
        );
        self.note = format!("{}   /   {label}", self.units[to].name());
        if lost > 0 {
            self.queue_burn(who, to, lost);
        }
    }
    pub(in crate::gate) fn queue_burn(&mut self, from: usize, to: usize, lost: u8) {
        // Resolve alongside queued weapon hits so exact initiative ties
        // still give both actors their action, even on a killing blow.
        let r = self.units[to].rites_mut();
        r.burn = r.burn.saturating_add(lost).min(21);
        if from != to {
            r.burner = from;
        }
        self.phase = Phase::Resolve;
        self.timer = pace::power(from < self.team());
    }
    pub(in crate::gate) fn pending_wounds(&self) -> bool {
        !self.rules.effects.is_empty() || self.units.iter().any(|u| u.rites().burn > 0)
    }
    pub(in crate::gate) fn resolve_burns(
        &mut self,
        h: &Handle,
        spared: &mut Vec<usize>,
        wonders: &mut Vec<crate::gate::wonders::Pulse>,
    ) -> bool {
        let mut killed = false;
        for i in 0..self.units.len() {
            let r = self.units[i].rites_mut();
            let (n, from) = (std::mem::take(&mut r.burn), std::mem::take(&mut r.burner));
            if n == 0 || !self.units[i].alive() {
                continue;
            }
            let (damage_type, lost) = self.guard_flame(i, n, spared);
            if lost == 0 {
                continue;
            }
            // What answers a wound looks at the health before it.
            if (self.team()..self.units.len()).contains(&from) {
                let flame = Effect {
                    reeled: false,
                    follow: false,
                    who: from,
                    to: i,
                    kind: Attack::Jet,
                    s: Strike {
                        connected: true,
                        damage_type,
                        lost,
                        ..Default::default()
                    },
                };
                self.collect_wonders(&flame, wonders);
                self.backlash(from, i);
            }
            let round = self.round;
            let u = &mut self.units[i];
            let toll = u.suffer(damage_type, lost, round);
            killed |= !u.alive();
            self.pop = Some(Self::wound_cue(
                h,
                u,
                PopKind::Wound,
                &mut self.sound.voices,
            ));
            if u.alive() {
                self.sound.voices.ask(u, acoustics::Line::Burnt);
            }
            self.tell_toll(i, toll);
            self.set_off(i, lost);
        }
        killed
    }
}
