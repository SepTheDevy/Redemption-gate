//! DA20 pp.191–192, 240–242. Animals already on the board obey a
//! command. Elsewhere use a small local animal for a tactical distraction.
//! A form is temporary and never mutates a saved weapon or its ammunition.
use super::{arts::Pool, *};
use Art::*;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Wild {
    pub whispered: bool,
    pub swarm: u8,
    pub obey: bool,
    pub tried: bool,
    pub pacified: u8,
    pub calm: u8,
    pub immune: bool,
    pub scouting: bool,
    pub rage: u8,
    pub provoked: bool,
    pub wolf: bool,
    pub shelter: Option<Art>,
    pub buried: bool,
    pub misted: bool,
}

impl Wild {
    pub fn valid(&self) -> bool {
        self.swarm <= 2
            && self.calm <= 8
            && self.pacified <= 3
            && self.rage <= 3
            && self.shelter.is_none_or(|a| matches!(a, Meld | Mist))
    }
    pub fn next_round(&mut self) {
        self.whispered = false;
        self.swarm = self.swarm.saturating_sub(1);
        self.pacified = self.pacified.saturating_sub(1);
        self.rage = self.rage.saturating_sub(1);
    }
    pub fn in_form(&self) -> bool {
        self.wolf && self.shelter.is_none()
    }
    pub fn ignores(&self, kind: Attack, f: Fighter) -> bool {
        match self.shelter {
            Some(Meld) => true,
            Some(Mist) => {
                kind.damage_type(f) != vtm_game::rpg::dark_ages::Damage::Aggravated
                    && !matches!(kind, Attack::Jet | Attack::Water)
            }
            _ => false,
        }
    }
}

impl Unit {
    pub(in crate::gate) fn wild(&self) -> &Wild {
        &self.condition.powers.magic.wild
    }
    pub(in crate::gate) fn wild_mut(&mut self) -> &mut Wild {
        &mut self.condition.powers.magic.wild
    }
    pub(in crate::gate) fn wolf_form(&self) -> bool {
        self.wild().in_form() || self.hostile().raised(super::Gift::Shape)
    }

    /// The equipped weapon stays in the inventory, even across a mid-turn save.
    pub(in crate::gate) fn attack_weapon(&self) -> Weapon {
        if self.wolf_form() || self.hostile().active(super::Gift::Maw) {
            Weapon::Feral
        } else if self.condition.disarmed {
            Weapon::Unarmed
        } else {
            self.f.weapon
        }
    }

    /// Serpentis in full animal form doubles movement (DA20 p.253).
    pub(in crate::gate) fn rush(&self) -> f32 {
        if self.wolf_form() || self.kind == Kind::Resident(Resident::Cobra) {
            2.
        } else {
            1.
        }
    }
}
impl Gate {
    pub(in crate::gate) fn wild_pool(&self, by: Caster, a: Art, to: Option<usize>) -> Option<Pool> {
        use Person::*;
        let who = by.who;
        let ken = if who == Erik { 3 } else { 2 };
        let manip = if matches!(who, Lily | Samuel) { 4 } else { 3 };
        let control = by.control?;
        Some(match a {
            Whisper => {
                let u = self.units.get(to?)?;
                let diff = if u.kind == Kind::Resident(Resident::Wolf) {
                    5
                } else if u.beast() {
                    6
                } else {
                    7
                };
                Pool("Manipulation", manip, "Animal Ken", ken, diff)
            }
            Call => Pool(
                "Charisma",
                if who == Erik { 2 } else { 3 },
                "Survival",
                if who == Erik { 4 } else { 2 },
                6,
            ),
            Song => Pool(
                "Manipulation",
                manip,
                "Empathy",
                if matches!(who, Serena | Lily | Erik) {
                    3
                } else {
                    2
                },
                7,
            ),
            Subsume => Pool("Manipulation", manip, "Animal Ken", ken, 8),
            Unleash => Pool("Manipulation", manip, "Self-Control", control, 8),
            _ => return None,
        })
    }

    pub(in crate::gate) fn wild_reason(&self, a: Art) -> Option<&'static str> {
        let u = self.hero();
        let w = u.wild();
        let to = self.focus_foe().map(|k| &self.units[k]);
        match a {
            Whisper if w.whispered => Some("One command per round."),
            Whisper
                if to.is_some_and(|t| {
                    // An animal can still be told to wait.
                    let obeys = t.beast() && !t.condition.powers.magic.defiant;
                    t.wild().swarm > 0
                        || t.wild().obey
                        || !obeys && t.condition.distracted_in(self.round)
                }) =>
            {
                Some("Already distracted.")
            }
            Call if w.tried => Some("Once per encounter."),
            Song | Unleash if to.is_some_and(|v| !v.has_mind()) => Some("No Beast to sway."),
            Song if to.is_some_and(|v| v.wild().immune || v.wild().pacified > 0) => {
                Some("Already calmed or immune.")
            }
            Subsume if w.scouting => Some("Already scouted this fight."),
            Unleash if w.provoked => Some("Once per encounter."),
            Unleash if u.f.wounds == 0 && self.campaign.vitae().is_some_and(|v| v.pool >= 4) => {
                Some("Requires wounds or hunger.")
            }
            Meld | WolfForm | Mist if self.rules.grip.is_some() && a != Mist => {
                Some("Break free first.")
            }
            Meld | Mist if w.shelter.is_some() || u.condition.prone => Some("Stand first."),
            Meld if w.buried => Some("Once per encounter."),
            Mist if w.misted => Some("Once per encounter."),
            _ => None,
        }
    }

    pub(in crate::gate) fn cast_wild(&mut self, a: Art, to: Option<usize>, near: &[usize]) {
        let Some(pool) = self.wild_pool(self.caster(), a, to) else {
            return;
        };
        let f = self.profile(HERO);
        let r = self.wp_roll(pool.dice(f, a), pool.4);
        let s = r.successes;
        let effect = match a {
            Whisper => {
                self.units[HERO].wild_mut().whispered = true;
                let u = &mut self.units[to.unwrap()];
                if s == 0 {
                    "Unheeded".into()
                } else if u.beast() && !u.condition.powers.magic.defiant {
                    u.wild_mut().obey = true;
                    format!("{} waits for one turn", u.name())
                } else {
                    u.wild_mut().swarm = 1;
                    format!("{}   /   +2 defense difficulty this round", u.name())
                }
            }
            Call => {
                self.units[HERO].wild_mut().tried = true;
                let n = near
                    .len()
                    .min([0, 1, 2, 4, 6, usize::MAX][usize::from(s.min(5))]);
                for &k in near.iter().take(n) {
                    self.units[k].wild_mut().swarm = 2;
                    self.mark_recipient(k, a);
                }
                if n == 0 {
                    "No answer".into()
                } else {
                    format!("{n} distracted   /   +2 defense difficulty for 2 rounds")
                }
            }
            Song => {
                let u = &mut self.units[to.unwrap()];
                let goal = u.resolve_dots();
                let name = u.name().to_owned();
                let turns = 2 + u8::from(u.acted);
                let w = u.wild_mut();
                w.calm = if s == 0 {
                    0
                } else {
                    w.calm.saturating_add(s).min(goal)
                };
                if r.botch {
                    w.immune = true;
                    format!("{name} rejects the song")
                } else if w.calm == goal {
                    w.pacified = turns;
                    w.calm = 0;
                    w.rage = 0;
                    format!("{name}   /   Powers silenced for 2 turns")
                } else {
                    format!("{name}   /   Calm {} of {goal}", w.calm)
                }
            }
            Subsume => {
                self.units[HERO].wild_mut().scouting = true;
                if s > 0 {
                    for &i in near {
                        self.units[i].condition.powers.opening = 2;
                        self.units[i].condition.powers.faded = false;
                    }
                    format!(
                        "{} marked   /   +2 dice on the party’s next attack on each",
                        near.len()
                    )
                } else {
                    "Spirit slips away".into()
                }
            }
            Unleash => {
                self.units[HERO].wild_mut().provoked = true;
                if s > 0 {
                    let u = &mut self.units[to.unwrap()];
                    u.wild_mut().rage = 2 + u8::from(u.acted);
                    format!("{} frenzies   /   +2 attack dice, no guard", u.name())
                } else {
                    "The Beast stays within".into()
                }
            }
            _ => unreachable!(),
        };
        self.art_result(a, &pool, &r, &effect);
    }
    pub(in crate::gate) fn cast_shape(&mut self, a: Art) {
        if a != Eyes || self.campaign.vitae().is_some_and(|v| !v.eyes) {
            self.power_cue(Power::Art(a), None, true);
        }
        match a {
            Eyes => {
                let v = self.campaign.journey.vitae.as_mut().unwrap();
                v.eyes = !v.eyes;
                let label = if v.eyes { "Night sight" } else { "Off" };
                self.message(format!("Eyes of the Beast   /   {label}"));
            }
            WolfForm => {
                let on = !self.hero().wild().wolf;
                self.units[HERO].wild_mut().wolf = on;
                self.aim = None;
                self.message(if on {
                    "Wolf Form   /   Double speed and aggravated claws"
                } else {
                    "Wolf Form   /   Human shape"
                });
                self.owe(HERO);
            }
            Meld | Mist => {
                self.units[HERO].wild_mut().shelter = Some(a);
                self.units[HERO].wild_mut().wolf = false;
                self.aim = None;
                self.rules.opening = None;
                if a == Mist {
                    self.units[HERO].wild_mut().misted = true;
                    self.rules.grip = None;
                    self.units[HERO].condition.bite_foe = None;
                    self.sprint = true;
                    self.remaining = 2. * self.hero().f.movement() * METRE;
                    self.message("Mist Form   /   Choose a destination");
                } else {
                    self.units[HERO].wild_mut().buried = true;
                    self.message("Earth Meld   /   Sheltered until your next action");
                    if self.phase == Phase::React {
                        self.pass_enemy();
                    }
                }
            }
            _ => unreachable!(),
        }
    }
}
