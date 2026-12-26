//! What the page Defenses says.
use super::*;
use crate::gate::{
    figures::{self, Worth},
    ui::tip::Row,
};

pub fn sign(to: Against) -> Sign {
    match to {
        Against::Weapons => Sign::Blade,
        Against::Missiles => Sign::Bow,
        Against::Hands => Sign::Hand,
        Against::Teeth => Sign::Fangs,
    }
}
pub fn examples(to: Against) -> &'static str {
    match to {
        Against::Weapons => "Sword, spear, axe",
        Against::Missiles => "Arrow, bolt, knife",
        Against::Hands => "Punch, kick, grip",
        Against::Teeth => "Bite, beast, Protean",
    }
}
/// "Dodge", or nothing where no defense waits.
pub fn name(d: Defense) -> Option<&'static str> {
    match d {
        Defense::None => None,
        Defense::Parry(_) => Some("Parry"),
        Defense::Dodge(_) => Some("Dodge"),
        Defense::Block(_) => Some("Block"),
    }
}
/// A reason in the room of a box. The tooltip has all of it.
pub fn brief(d: Defense, why: &str) -> &'static str {
    match d {
        Defense::Block(_) if why.starts_with("Bare arms") => "Needs a shield",
        Defense::Parry(_) if why.starts_with("Needs") => "Needs a weapon",
        _ if why.contains("no dice") => "No dice left",
        _ => "Not possible",
    }
}
pub fn click(k: usize) -> &'static str {
    if k == TAKE {
        "Never defend against this"
    } else {
        "Make it the first choice"
    }
}
fn line(label: &str, value: String) -> Row {
    Row::Compare {
        label: label.into(),
        now: String::new(),
        then: value,
        better: None,
    }
}
fn on(side: &Side) -> String {
    match side.by.as_str() {
        "" => "Against a plain knight.".into(),
        foe => format!("Against {foe}."),
    }
}

pub fn tip(g: &Gate, mine: &State, n: u16, long: bool) -> Option<Tip> {
    if let Some(k) = [WILL, PAIN].iter().position(|&at| at == n) {
        return Some(spend(g, mine, k));
    }
    if let Some((row, tab)) = part(n, TAB, 3) {
        return Some(happens(mine.sides.get(row)?, tab));
    }
    if let Some((row, _)) = part(n, KIND, 1) {
        return Some(kind(mine.sides.get(row)?));
    }
    let (row, k) = part(n, BOX, 4)?;
    let side = mine.sides.get(row)?;
    let mut tip = if k == TAKE {
        taken(side)
    } else {
        defense(mine, side, k, long)
    };
    tip.place = format!("Defense against {}", side.to.label().to_lowercase());
    if side.faced.stands.get(k).is_none_or(|s| s.why.is_none()) {
        tip.rows.push(Row::Key("Click".into(), click(k).into()));
    }
    Some(tip)
}
fn defense(mine: &State, side: &Side, k: usize, long: bool) -> Tip {
    let stand = &side.faced.stands[k];
    let mut rows = Vec::new();
    let roll = &stand.roll;
    let (dice, from) = match roll.worth {
        Worth::Dice {
            dice, difficulty, ..
        } => (dice, difficulty),
        _ => (0, 0),
    };
    if stand.why.is_none() {
        rows.push(Row::Big(dice.to_string(), "dice".into(), String::new()));
    }
    if let Some(hit) = side.faced.through[k] {
        let n = figures::percent(hit)
            .trim_end_matches('%')
            .trim()
            .to_owned();
        rows.push(Row::Big(n, "%".into(), "to be hit".into()));
        rows.push(Row::Text(on(side)));
    }
    if !roll.note.is_empty() {
        rows.push(Row::Text(roll.note.to_string()));
    }
    if mine.twice[k] && stand.why.is_none() {
        rows.push(Row::Text("A ten counts twice.".into()));
    }
    rows.push(Row::Rule);
    for part in &roll.parts {
        let n = part.n.round() as i32;
        let first = roll.parts.first().is_some_and(|p| p.name == part.name);
        let value = if first || n < 0 {
            n.to_string()
        } else {
            format!("+{n}")
        };
        rows.push(line(&part.name, value));
    }
    rows.push(line("Together", format!("{dice} dice")));
    rows.push(line("Each die needs", format!("{from} or higher")));
    if long && roll.hard.len() > 1 {
        rows.push(Row::Text(roll.hard_sum()));
    }
    rows.push(Row::Text(
        "After a lost turn it costs none and holds until yours begins.".into(),
    ));
    rows.extend(stand.why.map(|why| Row::Reason(why.into())));
    Tip {
        icon: Some(mine.icons[k]),
        title: stand.name.into(),
        kind: "Takes your turn this round".into(),
        rows,
        ..Tip::default()
    }
}
fn taken(side: &Side) -> Tip {
    let n = figures::percent(side.faced.open);
    let n = n.trim_end_matches('%').trim().to_owned();
    Tip {
        title: "Take it".into(),
        kind: "Keeps the action of the round".into(),
        rows: vec![
            Row::Big(n, "%".into(), "to be hit".into()),
            Row::Text(on(side)),
        ],
        ..Tip::default()
    }
}
fn kind(side: &Side) -> Tip {
    Tip {
        title: side.to.label().into(),
        kind: examples(side.to).into(),
        rows: vec![Row::Text(on(side).replacen(
            "Against",
            "Chances against",
            1,
        ))],
        ..Tip::default()
    }
}
fn happens(side: &Side, tab: usize) -> Tip {
    let first = side.first.defense().and_then(name).unwrap_or("Dodge");
    let text = match tab {
        0 => "The fight waits and you choose.".to_owned(),
        1 => format!("{first} is made without a question. Where it is not possible, you choose."),
        _ => "The attack is taken. The action of the round is kept.".to_owned(),
    };
    let rows = vec![Row::Text(text)];
    Tip {
        title: TABS[tab].into(),
        kind: format!("Against {}", side.to.label().to_lowercase()),
        rows,
        ..Tip::default()
    }
}
fn spend(g: &Gate, mine: &State, k: usize) -> Tip {
    let (name, off) = &mine.spend[k];
    let text = g.plan_blurb([Plan::Will, Plan::Pain][k]);
    let mut rows: Vec<_> = text.map(|s| Row::Text(s.into())).into_iter().collect();
    rows.push(Row::Cost(vec![crate::gate::ui::tip::Cost::Will(1)]));
    rows.extend(off.map(|why| Row::Reason(why.into())));
    Tip {
        title: name.clone(),
        kind: format!("Willpower {}", mine.will),
        rows,
        ..Tip::default()
    }
}
