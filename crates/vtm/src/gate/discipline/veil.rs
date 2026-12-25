//! Dark Ages pp. 195, 225–227. A mind can overlook the moving vampire.
//! This is distinct from the buried pose and never changes the map or
//! the original actor's flags. Visibility cannot spend dice on a render.
use super::*;

pub(super) fn contest(sight: u8, shroud: u8) -> Option<u8> {
    (sight > 0 && shroud > 0 && sight >= shroud).then(|| 8u8.saturating_sub(sight - shroud).max(3))
}
impl Unit {
    pub(in crate::gate) fn shroud(&self) -> u8 {
        use Resident::*;
        match self.kind {
            Kind::Resident(Whisper | Ravager | Hewer) => 1,
            Kind::Resident(Stalker | Cutpurse | Stowaway | SewerGun) => 2,
            Kind::Resident(Warden | SewerLauncher) => 3,
            Kind::Resident(Vaclav | Underprince | StowawayElder) => 4,
            _ => 0,
        }
    }
    // A scout can arrive under Unseen Presence. A conspicuous guard,
    // a story speaker or a heavy weapon must actually use Vanish.
    pub(in crate::gate) fn unseen(&self) -> bool {
        let p = &self.condition.powers;
        p.veil || !self.engaged && !p.pierced && self.shroud() == 2 && !self.dormant()
    }
    pub(in crate::gate) fn second_sight(&self) -> u8 {
        use Resident::*;
        match self.kind {
            Kind::Resident(TzimNeonate) => 1,
            Kind::Resident(Archivist | Curator | Cantor | Magus | Adept | TzimElder) => 2,
            Kind::Resident(Mercurio | Sorcerer | Virstania | Ardan) => 3,
            Kind::Resident(Etrius | Vukodlak) => 4,
            _ => 0,
        }
    }
}

impl Gate {
    pub(in crate::gate) fn shadow_reason(&self, p: Power) -> Option<&'static str> {
        let rank = self.campaign.secrecy();
        if self.phase != Phase::Explore || !self.action_free() {
            return Some("Use before combat.");
        }
        if rank == 0 || p == Power::Unseen && rank < 2 {
            return Some("Requires Obfuscate.");
        }
        None
    }
    pub(in crate::gate) fn in_shadow(&self) -> bool {
        self.rules.sneaking && self.hero().condition.powers.hidden && self.campaign.secrecy() >= 2
    }
    pub(in crate::gate) fn shadow_power(&mut self, p: Power) {
        let up = p == Power::Unseen;
        let end = self.rules.sneaking && self.in_shadow() == up;
        self.rules.sneaking = !end;
        self.units[HERO].condition.powers.hidden = up && !end;
        if !end {
            self.power_cue(p, None, true);
        }
        self.message(if end {
            "Obfuscate ends."
        } else if up {
            "Unseen Presence   /   Attack or interact to reveal yourself."
        } else {
            "Silence of Death   /   Quiet within 7 m. You remain visible."
        });
    }

    pub(in crate::gate) fn lift_veil(&mut self, i: usize, why: &str) {
        let u = &mut self.units[i];
        if !u.unseen() {
            return;
        }
        let p = &mut u.condition.powers;
        p.veil = false;
        p.pierced = true;
        let name = u.name();
        if u.engaged && self.target.is_none() {
            self.target = Some(i);
        }
        self.spell_cue(i, None, spells::Sign::Reveal, true, false);
        self.log(format!("{name}   /   Obfuscate ends   /   {why}"));
    }

    // One meaningful check per observer per casting. Switching leaders,
    // panning, a quickload and toggling Senses do not repeat it.
    pub(in crate::gate) fn search_shadows(&mut self, h: &Handle) {
        for i in 0..self.team() {
            let Some(person) = self.units[i].person else {
                continue;
            };
            if (!self.heightened(person) && self.units[i].thought().sight == 0)
                || !self.units[i].alive()
            {
                continue;
            }
            let rank = self.campaign.insight(person);
            let slot = person as usize;
            let at = self.units[i].at;
            for k in self.team()..self.units.len() {
                let u = &self.units[k];
                if !u.alive()
                    || !u.unseen()
                    || u.condition.powers.checks[slot] >= rank
                    || distance(at, u.at) > 14. * METRE
                    || !self.map.sight(h, at, u.at)
                {
                    continue;
                }
                let mask = u.shroud();
                self.units[k].condition.powers.checks[slot] = rank;
                let Some(diff) = contest(rank, mask) else {
                    // A weaker observer gets no early warning. Tell the
                    // player about the rank mismatch when the foe acts.
                    continue;
                };
                let n = self.profile(i).pool_for(5, false);
                let r = self.action_roll(i, n, diff);
                let success = r.successes > 0;
                let result = if success {
                    "Obfuscate pierced"
                } else {
                    "No clear trace"
                };
                self.record_test(
                    i,
                    "See the Unseen",
                    &r,
                    diff,
                    format!(
                        "{}   /   Auspex {rank} vs Obfuscate {mask}",
                        dice::pool(self.profile(i), "Perception 3 + Awareness 2".into(), false)
                    ),
                    result,
                );
                self.trace(format!(
                    "See the Unseen   /   {result}   /   {}",
                    dice::action(&r, diff)
                ));
                if success {
                    self.lift_veil(k, "Seen with Auspex");
                }
            }
        }
    }
    pub(in crate::gate) fn senses_scout(&mut self, who: usize) -> bool {
        let rank = self.campaign.secrecy();
        let observer = self.units[who].second_sight();
        let Some(diff) = contest(observer, rank) else {
            return false;
        };
        let prev = self.units[who].condition.powers.scout;
        if prev > 0 {
            return prev == 2;
        }
        let (per, aware) = self.units[who].role.ambush_traits();
        let n = self.profile(who).pool_for(per + aware, false);
        let r = self.action_roll(who, n, diff);
        let found = r.successes > 0;
        self.units[who].condition.powers.scout = if found { 2 } else { 1 };
        if found {
            self.record_test(
                who,
                "Auspex",
                &r,
                diff,
                dice::pool(
                    self.profile(who),
                    format!("Perception {per} + Awareness {aware}"),
                    false,
                ),
                "Unseen Presence pierced",
            );
            self.log(format!(
                "{}   /   Auspex spots {}",
                self.units[who].name(),
                self.hero().name()
            ));
        }
        found
    }
    pub(in crate::gate) fn show_attacker(&mut self, who: usize) {
        let u = &self.units[who];
        if !u.unseen() {
            return;
        }
        let rank = u.shroud();
        let checks = u.condition.powers.checks;
        // The sharpest observer need not be the hero in control.
        let best = self.units[..self.team()]
            .iter()
            .rev()
            .filter_map(|m| m.person)
            .max_by_key(|&p| checks[p as usize]);
        let why = match best {
            Some(p) if (1..rank).contains(&checks[p as usize]) => {
                format!("{}’s Auspex was below rank {rank}", p.name())
            }
            _ => "Revealed on approach".into(),
        };
        self.lift_veil(who, &why);
    }
}

impl Gate {
    pub(in crate::gate) fn focus_foe(&self) -> Option<usize> {
        self.hud.world.eye.get().or(self.target).filter(|&k| {
            k >= self.team()
                && self
                    .units
                    .get(k)
                    .is_some_and(|u| u.engaged && u.alive() && !u.dormant() && !u.unseen())
                && self.hud.views.visible.get(k) == Some(&true)
        })
    }

    pub(in crate::gate) fn focus_reason(&self) -> Option<&'static str> {
        if let Some(why) = self.kept_reason() {
            return Some(why);
        }
        if self.phase != Phase::Player
            || !self.action_free()
            || self.late_action()
            || self.rules.surprise.is_some()
        {
            return Some("Use before your regular action.");
        }
        if self.focus_foe().is_none() {
            return Some("Select a visible enemy.");
        }
        None
    }

    // DA20 p.196. Turn a reading of the target's intent into a brief
    // opening for the coterie. One attempt per foe, no extra action.
    pub(in crate::gate) fn soul_reason(&self) -> Option<&'static str> {
        if self.campaign.insight(self.campaign.party.lead) < 2 {
            return Some("Requires Auspex 2.");
        }
        if let Some(reason) = self.focus_reason() {
            return Some(reason);
        }
        if self.hero().condition.powers.scanned {
            return Some("One reading per round.");
        }
        if self
            .focus_foe()
            .is_some_and(|k| self.units[k].condition.powers.read)
        {
            return Some("Already studied this soul.");
        }
        None
    }
    fn soul_traits(who: Person) -> [(&'static str, u8); 2] {
        let empathy = if who == Person::Serena { 3 } else { 2 };
        [("Perception", 3), ("Empathy", empathy)]
    }
    pub(in crate::gate) fn soul_in(f: Fighter, who: Person, l: &mut impl Ledger) -> u8 {
        f.geared_in(&Self::soul_traits(who), focus(f, training::AUSPEX), l)
    }
    pub(in crate::gate) fn read_soul(&mut self, h: &Handle) {
        let Some(k) = self.focus_foe() else { return };
        if let Some(why) = self.spot_reason(h, Power::Soul) {
            self.note = why.into();
            return;
        }
        self.units[HERO].condition.powers.scanned = true;
        self.units[k].condition.powers.read = true;
        let f = self.profile(HERO);
        let empathy = Self::soul_traits(self.campaign.party.lead)[1].1;
        let gear = focus(f, training::AUSPEX);
        let r = self.action_roll(HERO, Self::soul_in(f, self.campaign.party.lead, &mut ()), 8);
        let bonus = match r.successes {
            0 => 0,
            1 | 2 => 1,
            _ => 2,
        };
        // A mark or a lantern may already have left a larger opening.
        let opening = &mut self.units[k].condition.powers.opening;
        *opening = (*opening).max(bonus);
        let dice = *opening;
        self.power_cue(Power::Soul, Some(k), bonus > 0);
        let u = &self.units[k];
        let nature = if u.f.vampire {
            "Pale, Cainite"
        } else if u.f.ghoul {
            "Blood bound"
        } else {
            "Faint aura"
        };
        let detail = if bonus > 0 {
            format!("{nature}   /   +{dice} dice on the party’s next attack")
        } else if r.botch {
            "Misread   /   No new opening".into()
        } else {
            "No reading".into()
        };
        self.note = format!("{}   /   {detail}", u.name());
        self.record_test(
            HERO,
            "Read the Soul",
            &r,
            8,
            dice::pool(
                f,
                with_focus(format!("Perception 3 + Empathy {empathy}"), gear),
                false,
            ),
            &self.note.clone(),
        );
        self.trace(format!(
            "Read the Soul   /   {}   /   {}",
            dice::action(&r, 8),
            self.note
        ));
    }

    /// Out of sight, and out of every hero's mark.
    pub(in crate::gate) fn veil(&mut self, who: usize) {
        let p = &mut self.units[who].condition.powers;
        p.veil = true;
        p.checks = [0; 7];
        if self.target == Some(who) {
            self.target = None;
        }
        for t in &mut self.turns {
            if t.target == Some(who) {
                t.target = None;
            }
        }
    }

    // A boss may retreat from view once. Giving up its whole ordinary
    // action means a success cannot also buy an undefended free blow.
    pub(in crate::gate) fn try_vanish(&mut self, who: usize) -> bool {
        let u = &self.units[who];
        if u.shroud() < 4
            || u.condition.powers.vanished_once
            || u.f.wound_level() < 2
            || u.condition.prone
            || self.rules.grip.is_some_and(|g| g.foe == who)
            || u.condition.powers.late
            || self.torchlit(u.at)
        {
            return false;
        }
        let at = u.at;
        let Some(best) = (0..self.team())
            .filter(|&i| self.units[i].alive() && distance(self.units[i].at, at) <= 14. * METRE)
            .max_by_key(|&i| self.profile(i).pool_for(self.units[i].f.wits + 2, false))
        else {
            return false;
        };
        let w = self.units[best].f.wits;
        let (f, v) = (self.profile(who), self.profile(best));
        let a = self.action_roll(who, f.pool_for(7, false), 6);
        let d = self.action_roll(best, v.pool_for(w + 2, false), 6);
        let net = a.successes.saturating_sub(d.successes);
        self.units[who].condition.powers.vanished_once = true;
        self.spell_cue(who, None, spells::Sign::Vanish, net > 0, true);
        let (result, effect) = match net {
            0 => ("Resisted", "The coterie keeps sight of its foe."),
            1..=3 => ("Fading", "Track with Perception + Alertness."),
            _ => (
                "Vanished",
                "Hidden until the next attack. Auspex can reveal the target.",
            ),
        };
        self.opposed(
            "Vanish",
            (
                who,
                &a,
                6,
                dice::pool(f, "Intelligence 4 + Stealth 3".into(), false),
            ),
            (
                best,
                &d,
                6,
                dice::pool(v, format!("Wits {w} + Alertness 2"), false),
            ),
            result,
            effect,
        );
        if net >= 4 {
            self.veil(who);
        } else if net > 0 {
            let roll = self.action_roll(best, self.profile(best).pool_for(5, false), 8);
            self.units[who].condition.powers.faded = roll.successes == 0;
            self.record_test(
                best,
                "Track",
                &roll,
                8,
                dice::pool(v, "Perception 3 + Alertness 2".into(), false),
                if roll.successes > 0 {
                    "In sight"
                } else {
                    "Party loses 2 dice to attack the fading target."
                },
            );
        }
        self.message(format!(
            "{}   /   Vanish   /   {result}",
            self.units[who].name()
        ));
        self.pass_enemy();
        true
    }
}
