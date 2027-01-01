//! What kind of thing something is, as a word and as a small sign, and the
//! words for what workmanship adds.
use super::*;
use crate::gate::ui::look::sign::Sign;
use vtm_game::rpg::dark_ages::Edge;

/// "Armour", "melee weapon": the words after the quality.
pub fn word(i: Item) -> &'static str {
    match i.slot() {
        Some(Slot::Main) if i.two_hands() => "two-handed weapon",
        Some(Slot::Main) => "melee weapon",
        Some(Slot::Ranged) if i.gun().is_some() => "firearm",
        Some(Slot::Ranged) => "bow",
        Some(Slot::Off) => "shield",
        Some(Slot::Body) => "armour",
        Some(Slot::Head) => "helmet",
        Some(Slot::Hands) => "for the hands",
        Some(Slot::Neck) => "for the neck",
        Some(Slot::Ring) => "ring",
        Some(Slot::Feet) => "boots",
        None if i.is_stone() => "gem",
        None if i.is_scroll() => "scroll",
        None if i.rounds() || i == Item::Arrow => "ammunition",
        None => match i {
            Item::Silver | Item::Gold => "coins",
            _ => "supplies",
        },
    }
}
/// The sign in the corner of a cell.
pub fn sign(i: Item) -> Option<Sign> {
    Some(match i.slot() {
        Some(Slot::Main) => Sign::Blade,
        Some(Slot::Ranged) => Sign::Bow,
        Some(Slot::Off) => Sign::Shield,
        Some(Slot::Body) => Sign::Coat,
        Some(Slot::Head) => Sign::Helm,
        Some(Slot::Hands) => Sign::Glove,
        Some(Slot::Neck) => Sign::Neck,
        Some(Slot::Ring) => Sign::Ring,
        Some(Slot::Feet) => Sign::Boot,
        None if i.is_stone() => Sign::Gem,
        None if i.is_scroll() => Sign::Scroll,
        None if i.rounds() || i == Item::Arrow => Sign::Arrow,
        None => match i {
            Item::Silver | Item::Gold => Sign::Coin,
            Item::Stake | Item::Torch => return None,
            _ => Sign::Flask,
        },
    })
}
/// The sign of an empty worn place.
pub fn place(s: Slot) -> Sign {
    match s {
        Slot::Main => Sign::Blade,
        Slot::Ranged => Sign::Bow,
        Slot::Off => Sign::Shield,
        Slot::Body => Sign::Coat,
        Slot::Head => Sign::Helm,
        Slot::Hands => Sign::Glove,
        Slot::Neck => Sign::Neck,
        Slot::Ring => Sign::Ring,
        Slot::Feet => Sign::Boot,
    }
}
/// What a filter shows, as a sign. The first is a word.
pub fn filter(f: Filter) -> Option<Sign> {
    Some(match f {
        Filter::All => return None,
        Filter::Weapons => Sign::Blade,
        Filter::Armour => Sign::Shield,
        Filter::Supplies => Sign::Flask,
        Filter::Writings => Sign::Scroll,
        Filter::Other => Sign::Gem,
    })
}

/// The short words of the rules as they are spoken: "+2d" is "+2 dice", "HP"
/// is health.
pub fn plain(text: &str) -> String {
    let word = |w: &str| {
        let body = w.trim_end_matches(['.', ',']);
        let end = &w[body.len()..];
        let dice = body.strip_suffix('d').filter(|n| {
            let n = n.trim_start_matches(['+', '-']);
            !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())
        });
        match (body, dice) {
            (_, Some(n)) if n.trim_start_matches(['+', '-']) == "1" => format!("{n} die{end}"),
            (_, Some(n)) => format!("{n} dice{end}"),
            ("HP", _) => format!("health{end}"),
            ("WP", _) => format!("Willpower{end}"),
            ("vs", _) => format!("against{end}"),
            _ => w.to_owned(),
        }
    };
    let words: Vec<String> = text.split(' ').map(word).collect();
    words.join(" ").replace(" / ", ", ")
}

/// "+1 die", "-2 m": what a property is worth when it counts.
pub fn gain(stat: Edge, n: i8) -> String {
    use Edge::*;
    match stat {
        Stride => format!("{n:+} m"),
        Quick | Shear => format!("{n:+}"),
        _ if n.abs() == 1 => format!("{n:+} die"),
        _ => format!("{n:+} dice"),
    }
}
/// The name of a property without its unit.
pub fn name(stat: Edge) -> &'static str {
    match stat {
        Edge::Stride => "Movement",
        Edge::Limb => "Aim at arm or hand",
        Edge::Quarry => "Against wounded foes",
        Edge::Fresh => "Against unhurt foes",
        Edge::Opening => "Round 1 attacks",
        Edge::FirstGuard => "Round 1 defenses",
        _ => stat.label(),
    }
}
/// How often a property of this rank counts.
pub fn often(rank: u8) -> &'static str {
    match rank {
        0 => "Never",
        1 => "1 of 5 rounds",
        2 => "2 of 5 rounds",
        3 => "3 of 5 rounds",
        4 => "4 of 5 rounds",
        _ => "Whenever it applies",
    }
}
/// Workmanship, socket benefits and curses resolve on the same ledger.
pub(in crate::gate) const LIMITS: &str =
    "Gear adds up to 2 dice to an attack or defense, 1 to damage or soak. Costs still apply.";

/// A specific roll, with bonuses pooled from the entire outfit. Keep costs
/// separate from the overflow so a curse never looks like a free bonus.
pub(super) fn attack_note(f: Fighter, attack: Attack, round: u32, target: &str) -> String {
    let mut parts = Vec::new();
    let total = f.attack_gear_in(attack, &mut parts);
    let lost = parts
        .iter()
        .filter(|p| p.name == "Gear limit" && p.n < 0.)
        .map(|p| -p.n as i32)
        .sum::<i32>();
    let name = if attack.bow() {
        "Bow"
    } else if attack.fire().is_some() {
        "Shot"
    } else {
        "Strike"
    };
    let when = if round == 0 {
        "Next fight, round 1".to_owned()
    } else {
        format!("Round {round}")
    };
    let mut text = format!("{when} · {name} against {target}. Gear {total:+} to hit");
    if lost > 0 {
        text.push_str(&format!(" ({lost} over the limit)"));
    } else if total == 2 {
        text.push_str(" (at the limit)");
    }
    text.push('.');
    text
}
/// A figure without needless zeros.
pub fn figure(v: f32) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}
