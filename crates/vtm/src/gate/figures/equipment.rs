//! A trial outfit and a worn one use the same rules as the character sheet.
//! Keep the compact columns of the paper doll and the round forecast first.
use super::*;

pub(in crate::gate) const FIGURES: [&str; 19] = [
    "Attack dice",
    "Damage",
    "Parry",
    "Block",
    "Dodge",
    "Soak",
    "Soak, bashing",
    "Initiative",
    "Movement",
    "Soak, aggravated",
    "Sure damage",
    "Sure soak",
    "Hit difficulty",
    "Soak difficulty",
    "Strength",
    "Dexterity",
    "Stamina",
    "Armour",
    "Weight",
];
pub(in crate::gate) type Figures = [f32; FIGURES.len()];

pub(in crate::gate) fn improves(label: &str, now: f32, then: f32) -> Option<bool> {
    let less = matches!(label, "Hit difficulty" | "Soak difficulty" | "Weight");
    ((now - then).abs() > 0.01).then_some((then < now) == less)
}

impl Gate {
    /// Assume melee range for an untargeted blow. A shot may be near or far
    /// so neither range bonus applies.
    pub(in crate::gate) fn untargeted(mut f: Fighter, attack: Attack) -> Fighter {
        f.mods.kit.near = !attack.ranged();
        f
    }
}

/// A normal body hit, with one success left after the defense. As on the
/// character sheet, fixed damage counts once and wounds reduce the pool.
/// The separate sure-damage line explains how much needs no roll.
pub(in crate::gate) fn numbers(f: Fighter, a: Attack) -> [f32; FIGURES.len() - 1] {
    let f = Gate::untargeted(f, a);
    let strike = arms::blow(a, f, RAT, false, "".into());
    let damage = strike.harm.as_ref().map(|h| h.worth);
    let sure = match damage {
        Some(Worth::Damage { sure, .. }) => sure,
        _ => 0,
    };
    let soak = |kind| body::soak(f, kind).worth.total();
    [
        strike.roll.worth.total(),
        damage.map_or(0., Worth::total),
        f.defense_pool(Defense::Parry(0)) as f32,
        f.defense_pool(Defense::Block(0)) as f32,
        f.defense_pool(Defense::Dodge(0)) as f32,
        soak(Damage::Lethal),
        soak(Damage::Bashing),
        f.initiative(0).0 as f32,
        f.movement(),
        soak(Damage::Aggravated),
        sure.into(),
        Attack::Strike.sure_soak(f).into(),
        a.difficulty(f, RAT).into(),
        Attack::Strike.soak_difficulty(f).into(),
        f.strength.into(),
        f.dex.into(),
        f.stamina.into(),
        f.armor.into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_wounded_wearer_sees_the_actual_damage_pool() {
        let mut f = vtm_game::rpg::dark_ages::KNIGHT;
        f.wounds = 4;
        let k = Attack::Strike;
        let values = numbers(f, k);
        assert_eq!(values[1], k.damage_pool(f, 1) as f32);
        assert_eq!(values[9], f.soak(Damage::Aggravated, 0, false) as f32);
        assert_eq!(improves("Hit difficulty", 7., 6.), Some(true));
        assert_eq!(improves("Soak difficulty", 6., 7.), Some(false));
        assert_eq!(improves("Movement", 5., 6.), Some(true));
        assert_eq!(improves("Weight", 5., 6.), Some(false));
    }
}
