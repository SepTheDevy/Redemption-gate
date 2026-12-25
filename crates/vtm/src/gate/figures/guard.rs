//! Defenses: what each one rolls against each kind of attack, and how often
//! it is enough.
use super::*;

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
    let hard = f.defense_difficulty(d, incoming);
    let sure = if dice > 0 {
        u8::from(f.mods.willpower) + f.mods.charm.guard
    } else {
        0
    };
    let chance = if sure > 0 {
        1.
    } else {
        odds::chance(dice, hard)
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
        NAMES.map(|(d, name)| {
            let f = self.defending(foe.unwrap_or(i), i, d);
            let roll = roll(d, f, incoming);
            let why = refusal(d, f, incoming, attacker);
            let stops = foe.filter(|_| why.is_none()).map(|_| {
                let dice = (f.defense_pool(d), f.defense_difficulty(d, incoming));
                1. - odds::blow(attacker, self.profile(i), incoming, Some(dice)).hit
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
