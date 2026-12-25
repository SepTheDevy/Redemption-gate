//! Render the initiative recorded on the turn. Never use a combatant's
//! present equipment or wounds to explain an earlier round.
use super::*;

pub(super) struct RollNote {
    pub name: String,
    pub score: i16,
    pub die: u8,
    rating: u8,
    traits: String,
    penalties: String,
}

impl RollNote {
    pub fn parse(line: &str) -> Option<Self> {
        let clean = legacy::clean(line);
        let (name, line) = clean.split_once(" Initiative ")?;
        let name = name.trim_end_matches(" /").to_owned();
        let (score, line) = line
            .split_once(" = d10 [")
            .or_else(|| line.split_once(" / d10 ["))?;
        let (die, rest) = line.split_once("] + ")?;
        let (rating, traits, minus) = if let Some(rest) = rest.strip_prefix("rating ") {
            let (rating, rest) = rest.split_once(" (")?;
            let (traits, minus) = rest.split_once(')')?;
            (rating.parse::<u8>().ok()?, traits, minus)
        } else {
            // The torch bearer used a separate format in older traces.
            let (dex, wits) = rest.strip_prefix("Dex ")?.split_once(" + Wits ")?;
            (
                dex.parse::<u8>().ok()?.checked_add(wits.parse().ok()?)?,
                rest,
                "",
            )
        };
        let penalties = minus
            .split(" - ")
            .filter(|s| !s.is_empty())
            .map(|s| {
                if s == "1 wounds" {
                    " - 1 wound".into()
                } else if s.starts_with("0 ") {
                    // Gear stands right behind the armour, even if that is 0.
                    s.find(" +").map_or("", |at| &s[at..]).to_owned()
                } else {
                    format!(" - {s}")
                }
            })
            .collect();
        Some(Self {
            name,
            score: score.parse().ok()?,
            die: die.parse().ok()?,
            rating,
            traits: traits.replace("Dex ", "Dexterity "),
            penalties,
        })
    }

    pub fn rating_line(&self) -> String {
        format!("Rating {} = {}", self.rating, self.traits)
    }
    pub fn equation(&self, detail: bool) -> String {
        let rating = if detail {
            format!("rating {}", self.rating)
        } else {
            self.traits.trim_end_matches(" + Celerity 0").into()
        };
        format!(
            "d10 [{}] + {}{} = {}",
            self.die, rating, self.penalties, self.score
        )
    }

    fn key(&self) -> String {
        format!("{} {}", self.name, self.score)
    }
}

// The old text log recorded rolls in unit order and scores in turn order.
pub(super) fn sort_notes(notes: &mut [String], scores: &str) {
    let keys: Vec<_> = scores
        .split("   ")
        .map(|s| {
            s.trim()
                .trim_end_matches(" dazed")
                .trim_end_matches(" tied")
        })
        .collect();
    notes.sort_by_cached_key(|s| {
        RollNote::parse(s)
            .and_then(|r| keys.iter().position(|k| *k == r.key()))
            .unwrap_or(usize::MAX)
    });
}

// A short-lived preview stored just "die + rating - penalty = total" in the
// feed. Recover its detail only if both the round and the roll itself agree.
pub(in crate::gate) fn restore_details(feed: &mut [Entry], history: &[String]) {
    if !feed
        .iter()
        .any(|e| e.is_round() && e.notes.iter().any(|n| !n.contains(" Initiative ")))
    {
        return;
    }
    let rounds = legacy::restore(history);
    let mut previous = rounds.iter().rev().filter(|e| e.is_round());
    for row in feed.iter_mut().rev().filter(|e| e.is_round()) {
        let Some(old) = previous.find(|e| e.round == row.round) else {
            break;
        };
        let mut rolls: Vec<_> = old
            .notes
            .iter()
            .filter_map(|s| Some((s, RollNote::parse(s)?)))
            .collect();
        for note in &mut row.notes {
            let Some((name, calc)) = note.split_once("    ") else {
                continue;
            };
            let Some((terms, score)) = calc.split_once(" = ") else {
                continue;
            };
            let Some((die, rating)) = terms.split_once(" + ") else {
                continue;
            };
            let Some(pos) = rolls.iter().position(|(_, r)| {
                let Some(tail) = name.strip_prefix(&r.name) else {
                    return false;
                };
                let suffix = tail.split(" (").next().unwrap_or("").trim();
                (suffix.is_empty() || suffix.parse::<usize>().is_ok())
                    && score.parse().ok() == Some(r.score)
                    && die.parse().ok() == Some(r.die)
                    && rating
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse().ok())
                        == Some(r.rating)
            }) else {
                continue;
            };
            let (raw, r) = rolls.remove(pos);
            *note = format!("{name}{}", &raw[r.name.len()..]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HERO: &str = "Christof   Initiative 13 = d10 [7] + rating 7 (Dex 4 + Wits 3 + Celerity 0) - 0 wounds - 1 armour";
    const RAT: &str = "Fever Rat   Initiative 4 = d10 [6] + rating 5 (Dex 2 + Wits 2 + Celerity 1) - 5 wounds - 0 armour - 2 reach";
    #[test]
    fn old_round_keeps_attributes_and_actual_penalties() {
        let roll = RollNote::parse(HERO).unwrap();
        assert_eq!(
            roll.equation(false),
            "d10 [7] + Dexterity 4 + Wits 3 - 1 armour = 13"
        );
        let roll = RollNote::parse(RAT).unwrap();
        assert_eq!(
            roll.rating_line(),
            "Rating 5 = Dexterity 2 + Wits 2 + Celerity 1"
        );
        assert_eq!(
            roll.equation(true),
            "d10 [6] + rating 5 - 5 wounds - 2 reach = 4"
        );
        let nun =
            RollNote::parse("Anezka   /   Initiative 9   /   d10 [5] + Dex 2 + Wits 2").unwrap();
        assert_eq!(nun.rating_line(), "Rating 4 = Dexterity 2 + Wits 2");
    }
    #[test]
    fn gear_is_named_even_when_the_armour_costs_nothing() {
        let line = |armour: u8, score: i16| {
            HERO.replace("13 =", &format!("{score} =")).replace(
                "- 1 armour",
                &format!("- {armour} armour +2 gear - 2 reach"),
            )
        };
        let sum = |s: String| RollNote::parse(&s).unwrap().equation(true);
        assert_eq!(
            sum(line(0, 14)),
            "d10 [7] + rating 7 +2 gear - 2 reach = 14"
        );
        assert_eq!(
            sum(line(1, 13)),
            "d10 [7] + rating 7 - 1 armour +2 gear - 2 reach = 13"
        );
    }
    #[test]
    fn recover_only_matching_previews() {
        let raw = [
            "Round 7    Christof 13   Fever Rat 4".to_owned(),
            HERO.to_owned(),
            RAT.to_owned(),
        ];
        let mut rows = legacy::restore(&raw);
        assert!(rows[0].notes[0].starts_with("Christof "));
        rows[0].notes = vec![
            "Christof    7 + 7 - 1 = 13".into(),
            "Fever Rat    5 + 5 - 6 = 4".into(),
        ];
        restore_details(&mut rows, &raw);
        assert_eq!(RollNote::parse(&rows[0].notes[0]).unwrap().score, 13);
        assert!(!rows[0].notes[1].contains("Initiative"));
    }
}
