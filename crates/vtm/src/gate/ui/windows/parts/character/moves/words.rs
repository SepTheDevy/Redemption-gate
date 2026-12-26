//! How the moves are grouped and the few words on their cards.
use crate::gate::{
    Attack, Defense,
    figures::{Figure, Reason, Worth, arms::Beat},
    series::{Series, Step},
    tactics::Plan,
    ui::tip::Row,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Only {
    #[default]
    All,
    Attacks,
    Defenses,
    Ranged,
    Close,
    Support,
    Own,
}
pub const FILTERS: [(Only, &str); 7] = [
    (Only::All, "All"),
    (Only::Attacks, "Attacks"),
    (Only::Defenses, "Defenses"),
    (Only::Ranged, "Ranged"),
    (Only::Close, "Close"),
    (Only::Support, "Support"),
    (Only::Own, "Custom"),
];
/// The groups of the list from top to bottom, with a remark.
pub const GROUPS: [(Only, &str, &str); 6] = [
    (Only::Attacks, "Attacks", "The number is your dice"),
    (Only::Own, "Custom moves", "On the bar under Custom"),
    (Only::Defenses, "Defenses", "Until your next turn"),
    (Only::Ranged, "Ranged", ""),
    (Only::Close, "Close", "Within reach"),
    (Only::Support, "Support", ""),
];

pub fn only(plan: Plan) -> Only {
    use Attack::*;
    match plan {
        Plan::Series(_) => Only::Own,
        Plan::Guard(_) | Plan::Pair(..) => Only::Defenses,
        Plan::Single(Riposte) => Only::Defenses,
        Plan::Aim | Plan::Hail(_) => Only::Ranged,
        Plan::Single(k) if k.ranged() || matches!(k, Shot | Throw | Suppress | Impale | Water) => {
            Only::Ranged
        }
        Plan::Escape | Plan::Release | Plan::Single(Clinch | Hold | Crush) => Only::Close,
        Plan::Single(_) => Only::Attacks,
        _ => Only::Support,
    }
}

/// What is special about a move, in a few words. Empty where the damage says it.
pub fn brief(plan: Plan, vampire: bool) -> &'static str {
    use Attack::*;
    match plan {
        Plan::Single(k) => match k {
            Great => "+2 damage, no defense",
            Limb => "Slows the foe",
            Head => "+1 damage, harder",
            Precise => "+2 damage, harder",
            Sweep => "Trips the foe",
            Tackle => "Both may fall",
            Stake | Impale | Water => "Only for Ahzra",
            Bypass => "Armour does not help",
            Disarm => "Knocks a weapon away",
            Suppress => "Keeps them back",
            Hold => "Keeps the foe in place",
            Riposte => "After a good defense",
            _ => "",
        },
        Plan::Guard(_) => "Against every attack",
        Plan::Pair(_, Riposte) => "Strikes if it holds",
        Plan::Pair(_, Shot) => "Guards, then shoots",
        Plan::Pair(..) => "Guards, then strikes",
        Plan::Hail(2) => "Archery 2",
        Plan::Hail(_) => "Archery 3",
        Plan::Aim => "Dice for the next shot",
        Plan::Prone => "Cover from missiles",
        Plan::Rise(false) => "Takes the whole action",
        Plan::Rise(true) => "Gets up, then strikes",
        Plan::Ready(false) => "Takes the whole action",
        Plan::Ready(true) => "Draws, then strikes",
        Plan::Swap => "Blade or bow",
        Plan::Sheathe => "Armed or not",
        Plan::Dual => "Parry with a dagger",
        Plan::Escape => "Strength and Brawl",
        Plan::Release => "Let the captive go",
        Plan::Feint => "Hinders its defenses",
        Plan::Delay => "Act last this round",
        Plan::Run => "Speed for your action",
        Plan::Will => "One sure success",
        Plan::Pain => "Wounds cost no dice",
        Plan::Salve if vampire => "Heals one level",
        Plan::Salve => "Uses an elixir",
        Plan::Antidote => "Uses an antidote",
        Plan::Torch => "Light or put out",
        Plan::Hide => "For an ambush",
        Plan::Reload(_) => "Fills the magazine",
        Plan::Series(_) => "",
    }
}

/// The kind of a move for its tooltip.
pub fn kind(plan: Plan) -> &'static str {
    match only(plan) {
        Only::Own => "Custom move",
        Only::Defenses => "Defense",
        Only::Ranged => "Ranged",
        Only::Close => "Close",
        Only::Support => "Support",
        _ => "Attack",
    }
}

pub fn dice(f: &Figure) -> Option<(u8, u8)> {
    match f.worth {
        Worth::Dice {
            dice, difficulty, ..
        } => Some((dice, difficulty)),
        _ => None,
    }
}
/// "8 damage" without the sort of it.
pub fn harm(f: &Figure) -> Option<String> {
    match f.worth {
        Worth::Damage { dice, sure, .. } => Some(format!("{} damage", dice + sure)),
        _ => None,
    }
}
/// "7" or "6, 4": the dice of every step that has some.
pub fn all_dice(beats: &[Beat]) -> String {
    let all = beats.iter().filter_map(|b| dice(&b.roll));
    all.map(|(n, _)| n.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}
/// "Parry, parry, strike" for a card of an own move.
pub fn steps(s: Series) -> String {
    let mut all = String::new();
    for step in s.0.iter().flatten() {
        if all.is_empty() {
            all.push_str(step.label());
        } else {
            all.push_str(", ");
            all.push_str(&step.label().to_lowercase());
        }
    }
    all
}
pub fn guards(step: Step) -> bool {
    matches!(step, Step::Guard(d) if d != Defense::None)
}

/// "1. Strike, 8 dice at 7" and "86%": one line for every step. The chance has
/// its own column, so that it is never cut.
pub fn each(beats: &[Beat]) -> Vec<Row> {
    let line = |(n, beat): (usize, &Beat)| {
        let roll = dice(&beat.roll).map_or("no roll".into(), |(n, up)| match up {
            0 => format!("{n} dice"),
            up => format!("{n} dice at {up}"),
        });
        Row::Compare {
            label: format!("{}. {}, {roll}", n + 1, beat.name),
            now: String::new(),
            then: beat.roll.percent().unwrap_or_default(),
            better: None,
        }
    };
    beats.iter().enumerate().map(line).collect()
}

/// What being one of several costs a step: dice, and how much harder it is.
const SHARED: &str = "Several actions this turn";
pub fn loss(f: &Figure) -> (i32, i32) {
    let of = |parts: &[Reason]| {
        let all = parts.iter().filter(|p| p.name == SHARED);
        all.map(|p| p.n).sum::<f32>().round() as i32
    };
    (-of(&f.parts), of(&f.hard))
}
pub fn lost(f: &Figure) -> String {
    match loss(f) {
        (0, 0) => String::new(),
        (1, 0) => "1 die less".into(),
        (n, 0) => format!("{n} dice less"),
        (0, m) => format!("difficulty +{m}"),
        (1, m) => format!("1 die less, difficulty +{m}"),
        (n, m) => format!("{n} dice less, difficulty +{m}"),
    }
}

/// The same for a card, which shows the difficulty itself.
pub fn lost_short(f: &Figure) -> String {
    let harder = |s: String, m| if m > 0 { s + ", harder" } else { s };
    match loss(f) {
        (0, 0) => String::new(),
        (0, _) => "Harder".into(),
        (1, m) => harder("1 die less".into(), m),
        (n, m) => harder(format!("{n} dice less"), m),
    }
}

/// The dice of a step with everything they are made of.
pub fn told(beat: &Beat, foe: &str, long: bool) -> Vec<Row> {
    let mut rows = Vec::new();
    let f = &beat.roll;
    if let Some((n, from)) = dice(f) {
        let from = match from {
            0 => String::new(),
            n => format!("at difficulty {n}"),
        };
        rows.push(Row::Big(n.to_string(), "dice".into(), from));
        if let Some(chance) = f.percent() {
            let n = chance.trim_end_matches('%').to_owned();
            rows.push(Row::Big(n, "%".into(), "chance".into()));
            // A row of its own, for a long name takes two lines there.
            if !foe.is_empty() {
                rows.push(Row::Text(format!("Against {foe}.")));
            }
        }
        let sum = |name: &str, s: String| Row::Text(format!("{name}: {s}"));
        if !f.sum().is_empty() {
            rows.push(sum("Dice", f.sum()));
        }
        if long || f.hard.len() > 1 {
            rows.push(sum("Needed on a die", f.hard_sum()));
        }
    } else if matches!(f.worth, Worth::Automatic) {
        rows.push(Row::Text("No roll. It always works.".into()));
    }
    if let Some(h) = &beat.harm {
        rows.push(Row::Text(format!("Damage {}", h.value())));
        if long && !h.sum().is_empty() {
            rows.push(Row::Text(format!("From {}", h.sum())));
        }
    }
    if !f.note.is_empty() {
        rows.push(Row::Text(f.note.to_string()));
    }
    rows
}
