//! Read v1.0 text-only saves without rerolling anything. Never infer a missing
//! target, cost, bonus or check from the current state of a character.
use super::*;

pub(super) fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn diagnostic(line: &str) -> bool {
    matches!(line, "Quicksave written." | "Saved turn restored.")
}

fn faces(s: &str) -> Option<Vec<u8>> {
    s.bytes()
        .map(|d| match d {
            b'1'..=b'9' => Some(d - b'0'),
            b'X' => Some(10),
            _ => None,
        })
        .collect()
}

fn parse(line: &str) -> Option<(&str, Check)> {
    let (before, tail) = line.split_once("d10 [")?;
    let (title, n) = before.rsplit_once(' ')?;
    let (base, tail) = tail.split_once(']')?;
    if base.len() != n.parse::<usize>().ok()? {
        return None;
    }
    let mut dice = faces(base)?;
    let (extra, tail) = if let Some((_, tail)) = tail.split_once(" extra [") {
        let (more, rest) = tail.split_once(']')?;
        dice.extend(faces(more)?);
        (u8::try_from(more.len()).ok()?, rest)
    } else {
        (0, tail)
    };
    let (modifiers, result) = tail.split_once(" = ")?;
    let difficulty = modifiers
        .split_once("vs ")?
        .1
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let score = result.split_whitespace().next()?.parse().ok()?;
    let qualifies = dice.iter().filter(|&&d| d >= difficulty).count();
    let bonus = if modifiers.contains("tens x2") {
        dice.iter().filter(|&&d| d == 10).count()
    } else {
        0
    };
    let ones = dice.iter().filter(|&&d| d == 1).count();
    let title = title.trim_end().trim_end_matches('/').trim_end();
    let (stage, label) = match title.rsplit(" / ").next()?.trim() {
        "Parry" | "Block" | "Dodge" => (Stage::Defense, title.rsplit('/').next()?.trim()),
        "Damage" | "Counter damage" => (Stage::Damage, title),
        "Soak" | "Fortitude" => (Stage::Soak, "Soak"),
        _ => (Stage::Attack, "Attack"),
    };
    Some((
        title,
        Check {
            stage,
            label: label.into(),
            difficulty,
            roll: Roll {
                dice,
                extra_dice: extra,
                potence: 0,
                willpower: modifiers.contains("Willpower"),
                successes: score,
                cancelled: u8::try_from(ones.min(qualifies + bonus)).ok()?,
                botch: result.starts_with("0 botch"),
            },
            source: result
                .split_once('/')
                .map_or(String::new(), |(_, s)| clean(s)),
            automatic: 0,
        },
    ))
}

impl Entry {
    pub(super) fn notice(line: &str) -> Self {
        let text = clean(line);
        let mut row = Entry::default();
        if let Some((name, mut check)) = parse(line) {
            row.action = clean(name);
            check.label = "Roll".into();
            row.finish(
                if check.roll.botch {
                    Tone::Danger
                } else {
                    Tone::Note
                },
                check.result(),
            );
            row.checks.push(check);
            return row;
        }
        let title = if let Some((actor, rest)) = text.split_once(" +")
            && let Some((amount, _)) = rest.split_once(" XP")
            && amount.parse::<u32>().is_ok()
        {
            row.finish(Tone::Reward, format!("+{amount} XP"));
            // "The convent is safe / +30 XP" ends with a stroke here.
            actor.trim_end_matches(" /").to_string()
        } else if let Some(n) = text
            .strip_prefix("The fight begins. ")
            .or_else(|| text.strip_prefix("Combat begins. "))
            .and_then(|s| s.split_once(' '))
            .and_then(|(first, _)| first.parse::<usize>().ok())
        {
            row.finish(
                Tone::Danger,
                format!("{n} {}", if n == 1 { "foe" } else { "foes" }),
            );
            "The fight begins".into()
        } else if let Some(loot) = text
            .strip_prefix("Cleared. ")
            .and_then(|s| s.split_once(" / "))
            .map(|(loot, _)| loot)
        {
            row.finish(Tone::Reward, loot);
            "Area cleared".into()
        } else if let Some(name) = text.strip_suffix(" defeated.") {
            row.finish(Tone::Reward, "Defeated");
            name.to_string()
        } else if let Some(name) = text.strip_suffix(" is dazed and will lose the next turn.") {
            row.finish(Tone::Danger, "Dazed");
            name.to_string()
        } else if let Some(name) =
            text.strip_suffix(" stumbles. One fewer die on their next attack.")
        {
            row.finish(Tone::Danger, "Stumbled");
            name.to_string()
        } else if let Some(plan) = text.strip_prefix("Declared ") {
            // As older saves have it.
            let moves = plan.trim_end_matches('.').replace(" / ", ", then ");
            row.finish(Tone::Guard, "");
            format!("Plans {moves}")
        } else if let Some((guard, _)) = text.split_once(" / full defense") {
            row.finish(Tone::Guard, "Full defense");
            guard
                .strip_prefix("In advance ")
                .or_else(|| guard.strip_prefix("In response "))
                .unwrap_or(guard)
                .to_string()
        } else if let Some((guard, _)) = text.split_once(". Full defense.") {
            row.finish(Tone::Guard, "Full defense");
            guard.to_string()
        } else if let Some((action, detail)) = text.split_once(" / ") {
            let detail = detail.split(" / ").next().unwrap_or_default();
            row.finish(Tone::Note, detail.trim_end_matches('.'));
            action.to_string()
        } else {
            text.trim_end_matches('.').to_string()
        };
        row.action = title;
        row.notes.push(crate::gate::ui::view::line::plain(&text));
        row
    }
}

pub(in crate::gate) fn restore(lines: &[String]) -> Vec<Entry> {
    let mut rows: Vec<Entry> = Vec::new();
    let mut round = 0;
    let mut order = Vec::new();
    for raw in lines.iter().rev() {
        if diagnostic(raw) {
            continue;
        }
        let text = clean(raw);
        if raw.contains("   Initiative ") || raw.contains("/   Initiative ") {
            order.push(text);
            continue;
        }
        if let Some((n, scores)) = raw.strip_prefix("Round ").and_then(|s| s.split_once("   "))
            && let Ok(n) = n.parse::<u32>()
        {
            round = n;
            initiative::sort_notes(&mut order, scores);
            rows.push(Entry {
                round,
                action: format!("Round {n}"),
                tone: Tone::Round,
                outcome: scores
                    .split("   ")
                    .map(clean)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("  /  "),
                notes: std::mem::take(&mut order),
                ..Default::default()
            });
            continue;
        }
        if text.contains(" / Full defense / ") || text.contains("before the attack.") {
            continue;
        }
        if let Some((title, check)) = parse(raw) {
            if check.stage != Stage::Attack
                && let Some(row) = rows.last_mut()
                && !row.actor.is_empty()
                && row.checks.len() < 4
            {
                row.checks.push(check);
                continue;
            }
            if check.stage == Stage::Attack
                && let Some((actor, action)) = title.split_once("   ")
            {
                let action = action.trim_start_matches('/').trim();
                let (action, target) = action.split_once(" vs ").unwrap_or((action, ""));
                let mut row = Entry::action(
                    actor.to_owned(),
                    actor == "Christof" || actor == "Anezka",
                    action,
                    target.into(),
                );
                row.round = round;
                row.outcome = check.result();
                row.checks.push(check);
                rows.push(row);
                continue;
            }
        }
        if let Some(row) = rows.last_mut()
            && !row.actor.is_empty()
        {
            if text.starts_with("Difficulty ")
                || text.starts_with("No soak")
                || text.starts_with("Automatic soak")
                || text.contains(" damage successes before soak")
            {
                row.notes.push(text);
                continue;
            }
            if let Some((prefix, amount)) = text.split_once(" suffers ") {
                let (result, target) = prefix.split_once(" / ").unwrap_or(("", prefix));
                if result != "Counter" {
                    row.target = target.to_owned();
                }
                row.finish(
                    if target == "Christof" {
                        Tone::Incoming
                    } else {
                        Tone::Outgoing
                    },
                    if result == "Counter" {
                        format!("Counter  {amount}")
                    } else {
                        amount.to_string()
                    },
                );
                if result == "Counter" {
                    row.notes
                        .push(format!("{} took {amount} from the counter.", target));
                }
                continue;
            }
            if matches!(
                text.as_str(),
                "Miss"
                    | "Botch"
                    | "Blocked"
                    | "Dodged"
                    | "Parried"
                    | "Soaked"
                    | "Grappled"
                    | "Staked"
                    | "Counter"
                    | "Anezka / Miss"
            ) {
                if text == "Soaked"
                    && row
                        .checks
                        .iter()
                        .any(|c| c.stage == Stage::Damage && c.roll.successes == 0)
                {
                    row.finish(Tone::Guard, "No damage");
                    continue;
                }
                row.finish(
                    if text == "Botch" {
                        Tone::Danger
                    } else if text.ends_with("Miss") {
                        Tone::Miss
                    } else {
                        Tone::Guard
                    },
                    text.trim_start_matches("Anezka / "),
                );
                continue;
            }
            if let Some(fire) = text
                .strip_prefix("Anezka / ")
                .and_then(|s| s.strip_suffix(" from fire"))
                && let Some((name, lost)) = fire.split_once(" / ")
            {
                row.target = name.into();
                row.finish(Tone::Outgoing, lost);
                continue;
            }
        }
        // A capped text trace can start halfway through an attack.
        if rows.is_empty()
            && (text.starts_with("Difficulty ")
                || matches!(
                    text.as_str(),
                    "Miss" | "Botch" | "Soaked" | "Dodged" | "Blocked" | "Parried"
                ))
        {
            continue;
        }
        let mut row = Entry::notice(raw);
        row.round = round;
        row.append(&mut rows);
    }
    rows
}
