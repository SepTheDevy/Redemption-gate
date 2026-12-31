//! Defenses: what each one rolls against each kind of attack, and how often
//! it is enough.
use super::*;
use crate::gate::keys::kinds::Against;
use vtm_game::rpg::dark_ages::Weapon;

/// The kinds of attack a defense has to answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Threat {
    Blade,
    Fist,
    Thrown,
    Arrow,
    Bullet,
}
impl Threat {
    pub const ALL: [Self; 5] = [
        Self::Blade,
        Self::Fist,
        Self::Thrown,
        Self::Arrow,
        Self::Bullet,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Blade => "Blades and clubs",
            Self::Fist => "Bare hands",
            Self::Thrown => "Thrown weapons",
            Self::Arrow => "Arrows",
            Self::Bullet => "Bullets",
        }
    }
    pub fn attack(self) -> Attack {
        match self {
            Self::Blade => Attack::Strike,
            Self::Fist => Attack::Punch,
            Self::Thrown => Attack::Throw,
            Self::Arrow => Attack::Shot,
            Self::Bullet => Gun::Pistol.shot(FireMode::Single),
        }
    }
}

/// One defense against one attack.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Stand {
    pub defense: Defense,
    pub name: &'static str,
    /// The chance is the one for at least one success.
    pub roll: Figure,
    /// How often this foe misses because of it. None without a foe.
    pub stops: Option<f32>,
    /// None when it works, else what is missing.
    pub why: Option<&'static str>,
}

const NAMES: [(Defense, &str); 3] = [
    (Defense::Parry(0), "Parry"),
    (Defense::Dodge(0), "Dodge"),
    (Defense::Block(0), "Block"),
];
fn name(d: Defense) -> &'static str {
    match d {
        Defense::Parry(_) => "Parry",
        Defense::Dodge(_) => "Dodge",
        Defense::Block(_) => "Block",
        Defense::None => "No defense",
    }
}

/// The roll of a defense, from the fighter who makes it.
pub(in crate::gate) fn roll(d: Defense, f: Fighter, incoming: Attack) -> Figure {
    let mut book = Vec::new();
    let dice = f.defense_pool_in(d, &mut book);
    let sure = if dice > 0 {
        u8::from(f.mods.willpower) + f.mods.charm.guard
    } else {
        0
    };
    // Without dice there is no roll, and nothing is added to it.
    let chance = if dice > 0 {
        odds::reaches(odds::Throw::defense(f, d, incoming), 1)
    } else {
        0.
    };
    Figure::dice(name(d), |l| {
        *l = book;
        dice
    })
    .at(|l| f.defense_difficulty_in(d, incoming, l))
    .sure(sure)
    .odds(chance)
    .note("Each success takes one from the attack.")
}

/// Why a defense does not work, in the order the rules check it.
fn refusal(d: Defense, f: Fighter, incoming: Attack, attacker: Fighter) -> Option<&'static str> {
    if f.can_defend(d, incoming, attacker) {
        return None;
    }
    Some(match d {
        _ if incoming == Attack::Crush => "Nothing helps in a clinch.",
        _ if f.mods.immobile => "Cannot move right now.",
        Defense::Parry(_) if incoming.ranged() => "Nothing in flight can be parried.",
        Defense::Parry(_) if !f.can_parry() => "Needs a weapon in hand.",
        _ if f.defense_pool(d) == 0 => "Wounds and earlier actions leave no dice.",
        _ if f.mods.step > 0 && f.defense_difficulty(d, incoming) >= 10 => {
            "Too hard beside your other actions."
        }
        Defense::Block(_) if incoming.fire().is_some() => "Nobody blocks a bullet.",
        Defense::Block(_) => "Bare arms cannot stop this. Wear armour or a shield.",
        _ => "It cannot stop this attack.",
    })
}

/// One kind of attack and every answer to it.
#[derive(Clone, Debug)]
pub(in crate::gate) struct Faced {
    /// The foe of these numbers. None is a plain knight.
    pub by: Option<usize>,
    pub stands: [Stand; 3],
    /// How often it hits through each of them, where they work.
    pub through: [Option<f32>; 3],
    /// How often it hits without a defense.
    pub open: f32,
}
/// A plain knight with the arms of one kind.
fn stand_in(to: Against) -> (Attack, Fighter) {
    let (attack, weapon) = match to {
        Against::Weapons => (Attack::Strike, Weapon::Sword),
        Against::Missiles => (Attack::Shot, Weapon::Longbow),
        Against::Hands => (Attack::Punch, Weapon::Unarmed),
        Against::Teeth => (Attack::Strike, Weapon::Talons),
    };
    (attack, Fighter { weapon, ..KNIGHT })
}

impl Gate {
    /// The three defenses of anybody against one attack of a foe. Without a
    /// foe the attacker is a plain swordsman.
    pub(in crate::gate) fn stands(
        &self,
        i: usize,
        foe: Option<usize>,
        incoming: Attack,
    ) -> [Stand; 3] {
        let foe = foe.filter(|&w| w != i && w < self.units.len());
        let attacker = foe.map_or(KNIGHT, |w| self.offense(w, incoming, i));
        self.stands_to(i, foe, attacker, incoming)
    }
    /// Both sides of an attack on somebody. A foe in the fight has the cover
    /// between the two to pass, a plain knight has none.
    fn braced(
        &self,
        i: usize,
        foe: Option<usize>,
        attacker: Fighter,
        incoming: Attack,
    ) -> (Fighter, Fighter) {
        match foe {
            Some(w) => self.forecast_pair(w, incoming, i, attacker),
            None => (attacker, self.profile(i)),
        }
    }
    fn stands_to(
        &self,
        i: usize,
        foe: Option<usize>,
        attacker: Fighter,
        incoming: Attack,
    ) -> [Stand; 3] {
        let (attacker, victim) = self.braced(i, foe, attacker, incoming);
        NAMES.map(|(d, name)| {
            let f = self.defending(foe.unwrap_or(i), i, d);
            let roll = roll(d, f, incoming);
            let why = if i >= self.team() && self.units[i].rites().bars(d) {
                Some("Its gear is warped. Only a dodge works.")
            } else {
                refusal(d, f, incoming, attacker)
            };
            let stops = foe.filter(|_| why.is_none()).map(|_| {
                let guard = odds::Throw::guard(f, d, incoming, attacker);
                1. - odds::hit(attacker, victim, incoming, guard)
            });
            Stand {
                defense: d,
                name,
                roll,
                stops,
                why,
            }
        })
    }
    /// What an attack of this foe counts as for the answers of the player.
    pub(in crate::gate) fn against_kind(&self, who: usize, kind: Attack) -> Against {
        Against::of(kind, self.offense(who, kind, HERO).weapon)
    }
    /// The attack somebody makes of one kind, if he can.
    fn attack_of(&self, foe: usize, i: usize, to: Against) -> Option<(Attack, Fighter)> {
        let gun = self.ammo(foe).and_then(|a| a.next(self.round));
        let usual = self.plain_attack(foe).0;
        let all = match to {
            Against::Weapons => [usual, Attack::Strike],
            Against::Missiles => [gun.unwrap_or(usual), Attack::Throw],
            Against::Hands => [usual, Attack::Punch],
            Against::Teeth => [usual, Attack::Bite],
        };
        let mut all = all.into_iter().map(|k| (k, self.offense(foe, k, i)));
        all.find(|&(k, f)| Against::of(k, f.weapon) == to && f.attack_pool(k) > 0)
    }
    /// The defenses against one kind of attack and how often it hits. Where the
    /// foe does not fight like that, and without one, a plain knight does.
    pub(in crate::gate) fn faced(&self, i: usize, foe: Option<usize>, to: Against) -> Faced {
        let foe = foe.filter(|&w| w != i && w < self.units.len());
        let own = foe.and_then(|w| Some((w, self.attack_of(w, i, to)?)));
        let by = own.map(|o| o.0);
        let (attack, attacker) = own.map_or_else(|| stand_in(to), |o| o.1);
        let stands = self.stands_to(i, by, attacker, attack);
        let (attacker, victim) = self.braced(i, by, attacker, attack);
        let hit = |guard| odds::hit(attacker, victim, attack, guard);
        let through = [0, 1, 2].map(|n| {
            let s = &stands[n];
            let f = self.defending(by.unwrap_or(i), i, s.defense);
            let guard = || odds::Throw::guard(f, s.defense, attack, attacker);
            s.why.is_none().then(|| hit(guard()))
        });
        Faced {
            by,
            open: hit(None),
            through,
            stands,
        }
    }
    /// Every defense against every kind of attack, for the character sheet.
    pub(in crate::gate) fn guard_table(&self, i: usize) -> Vec<(Threat, [Stand; 3])> {
        Threat::ALL
            .into_iter()
            .map(|t| (t, self.stands(i, None, t.attack())))
            .collect()
    }
    /// The defenses against the attack that waits for an answer right now.
    pub(in crate::gate) fn answers(&self) -> Option<[Stand; 3]> {
        (self.phase == Phase::React).then(|| {
            let (who, incoming) = self.guard_threat(true);
            let mut all = self.stands(HERO, Some(who), incoming);
            for s in &mut all {
                if s.why.is_none() && !self.can_guard(s.defense, 0) {
                    s.why = Some("Not possible right now.");
                }
            }
            all
        })
    }
}
