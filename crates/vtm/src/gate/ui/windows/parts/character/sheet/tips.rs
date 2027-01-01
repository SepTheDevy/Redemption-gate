//! What every line of the sheet says when the pointer rests on it, and what
//! its menu offers.
use super::{book::*, *};
use crate::gate::{
    figures::{Figure, growth::Standing},
    ui::tip::Row,
};

/// How many changed numbers a price lists before it only counts them.
const SHIFTS: usize = 3;

fn text(s: impl Into<String>) -> Row {
    Row::Text(s.into())
}

/// The note of a number, then what it is made of.
fn explain(f: &Figure, rows: &mut Vec<Row>) {
    if !f.note.is_empty() {
        rows.push(text(f.note.as_ref()));
    }
    for sum in [f.sum(), f.hard_sum()] {
        if !sum.is_empty() {
            rows.push(text(sum));
        }
    }
}

fn tip(title: impl Into<String>, kind: &str, rows: Vec<Row>) -> Tip {
    Tip {
        title: title.into(),
        kind: kind.into(),
        rows,
        ..Tip::default()
    }
}

fn entry_tip(v: &View, e: &Entry) -> Tip {
    let mut rows = Vec::new();
    explain(&e.figure, &mut rows);
    let title = format!("{} {}", e.name, e.figure.value());
    if let Some(l) = v.lesson(e.key) {
        rows.push(Row::Rule);
        let dot = ordinal(l.from + 1);
        match l.standing {
            Standing::Open => rows.push(text(format!("{dot} dot costs {} XP.", l.price))),
            Standing::Planned => {
                rows.push(text(format!("{dot} dot marked for {} XP.", l.price)));
            }
            Standing::Closed(why) => rows.push(Row::Reason(why.into())),
        }
        if let Some((name, what)) = &l.opens {
            rows.push(text(format!("Opens {name}. {what}")));
        }
        if !matches!(l.standing, Standing::Closed(_)) {
            // Sentences rather than columns: weapon names and dice are both long.
            for shift in l.shifts.iter().take(SHIFTS) {
                let (now, then) = (shift.before.value(), shift.after.value());
                rows.push(text(format!("{}: {now}, then {then}.", shift.name)));
            }
            if let Some(more) = l.shifts.len().checked_sub(SHIFTS).filter(|&n| n > 0) {
                rows.push(text(format!("And {more} more numbers.")));
            }
        }
    }
    tip(title, e.kind, rows)
}

fn value_tip(value: &Value) -> Tip {
    let mut rows = Vec::new();
    explain(&value.figure, &mut rows);
    let title = format!("{} {}", value.name, value.text);
    tip(title, "In a fight", rows)
}

fn health_tip(v: &View) -> Option<Tip> {
    let f = v.health_figure.as_ref()?;
    let mut rows = Vec::new();
    explain(f, &mut rows);
    rows.push(text(if v.halves {
        "A cross is a whole level lost, a stroke half of one."
    } else {
        "A cross is one wound level lost."
    }));
    Some(tip(format!("Health {}", f.value()), "", rows))
}

fn blood_tip(v: &View) -> Option<Tip> {
    let [pool, turn, ..] = &v.blood[..] else {
        return None;
    };
    let mut rows = Vec::new();
    explain(pool, &mut rows);
    rows.push(text(match turn.value().as_str() {
        "0" => "Nothing more may be spent this turn.".to_owned(),
        left => format!("White lines mark the {left} you may still spend this turn."),
    }));
    // The limit alone would only say its own number again.
    if turn.parts.len() > 1 {
        rows.push(text(turn.sum()));
    }
    rows.push(text(turn.note.as_ref()));
    Some(tip(format!("Blood {}", pool.value()), "", rows))
}

fn about_tip(v: &View) -> Tip {
    let mut rows: Vec<Row> = v
        .about
        .iter()
        .map(|(name, value)| text(format!("{name}: {value}")))
        .collect();
    if let Some(generation) = v.blood.get(2) {
        explain(generation, &mut rows);
    }
    tip("Clan and nature", "Sheet", rows)
}

fn row_tip(v: &View, key: u32) -> Option<Tip> {
    match key {
        HEALTH => health_tip(v),
        BLOOD => blood_tip(v),
        WILL => v.will.as_ref().map(|f| {
            let mut rows = Vec::new();
            explain(f, &mut rows);
            tip(format!("Willpower {}", f.value()), "", rows)
        }),
        ABOUT => Some(about_tip(v)),
        EXPERIENCE => {
            // The marks and what is left stand in the window already.
            let rows = v.story.iter().map(|line| text(line.clone())).collect();
            Some(tip(format!("Experience {} XP", v.xp), "", rows))
        }
        k if k >= FIGHT => v.fight.get((k - FIGHT) as usize).map(value_tip),
        k if (STATES..FIGHT).contains(&k) => {
            let state = v.states.get((k - STATES) as usize)?;
            let mut rows = vec![text(state.text.clone())];
            rows.extend(state.lasts.words().map(text));
            Some(tip(state.name, "Condition", rows))
        }
        k => v.entry(k).map(|e| entry_tip(v, e)),
    }
}

fn button_tip(v: &View, n: u16) -> Option<Tip> {
    if let Some(slot) = n.checked_sub(PRICE).filter(|&s| s < 100) {
        return v.entry(u32::from(slot)).map(|e| entry_tip(v, e));
    }
    if (RECOVER + 1..RECOVER + 10).contains(&n) {
        let rows = vec![
            text("One day of sleep in the sarcophagus."),
            text("Each level takes 5 blood, waking takes 1. 1 willpower comes back as well."),
        ];
        return Some(tip("Heal", "Haven", rows));
    }
    let (title, say) = match n {
        UNDO => ("Undo", "Takes the last mark back. Esc takes all back."),
        LEARN => (
            "Learn",
            "Pays for all marked dots at once. It cannot be taken back.",
        ),
        CONTINUE => (
            "Continue the chronicle",
            "Leaves the haven for the next chapter.",
        ),
        _ => return None,
    };
    let mut rows = vec![text(say)];
    if n == LEARN
        && let Some(why) = v.why
    {
        rows.push(Row::Reason(why.into()));
    }
    Some(tip(title, "Sheet", rows))
}

pub(super) fn of(v: &View, id: Id) -> Option<Tip> {
    match id {
        Id::Row(List::Traits, key) => row_tip(v, key),
        Id::Button(Button::Other(n)) => button_tip(v, n),
        _ => None,
    }
}

/// The right click of a line that can be raised.
pub(super) fn menu(v: &View, id: Id) -> Option<(String, Vec<Line>)> {
    let key = match id {
        Id::Row(List::Traits, key) => key,
        Id::Button(Button::Other(n)) => u32::from(n.checked_sub(PRICE).filter(|&s| s < 100)?),
        _ => return None,
    };
    let e = v.entry(key)?;
    let l = v.lesson(key)?;
    let toggle = Does::Order(Order::Deed(super::deed(super::Deed::Toggle(l.slot as u8))));
    let dot = ordinal(l.from + 1);
    let mut line = match l.standing {
        Standing::Planned => Line::new("Take the mark back", toggle),
        _ => Line::new(&format!("Mark the {dot} dot, {} XP", l.price), toggle),
    };
    if let Standing::Closed(why) = l.standing {
        line = line.off(why);
    }
    Some((e.name.clone(), vec![line.main()]))
}
