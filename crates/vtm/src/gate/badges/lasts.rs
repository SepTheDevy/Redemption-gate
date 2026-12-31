//! How long an effect stays.
//!
//! The marks beside the portraits, the sheet, the tips and the window of a foe
//! all ask here, so a number of rounds means the same everywhere: the running
//! round counts too.

/// What ends an effect.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in crate::gate) enum Lasts {
    /// Its own words say it, or nobody can tell.
    #[default]
    Unsaid,
    /// The turn of its owner.
    Turn,
    /// So many rounds, the running one included.
    Rounds(u8),
    /// Comes with the next round and goes with it.
    Next,
    /// A limb or an eye that has to heal.
    Healed,
    Fight,
    /// The party leaves the area.
    Scene,
    /// Its owner.
    Will,
}

impl Lasts {
    /// Squares have room for so many points.
    pub const POINTS: u8 = 4;

    /// For a state that covers this round, the next one or both.
    pub fn span(now: bool, next: bool) -> Option<Self> {
        match (now, next) {
            (true, true) => Some(Self::Rounds(2)),
            (true, false) => Some(Self::Rounds(1)),
            (false, true) => Some(Self::Next),
            (false, false) => None,
        }
    }
    /// A sentence for a tip.
    pub fn words(self) -> Option<String> {
        Some(match self {
            Self::Unsaid => return None,
            Self::Turn => "Ends with this turn.".into(),
            Self::Rounds(0 | 1) => "Ends with this round.".into(),
            Self::Rounds(2) => "Lasts this round and the next.".into(),
            Self::Rounds(n) => format!("Lasts this round and {} more.", n - 1),
            Self::Next => "Lasts for the next round.".into(),
            Self::Healed => "Lasts until it is healed.".into(),
            Self::Fight => "Lasts until the fight ends.".into(),
            Self::Scene => "Lasts until you leave this area.".into(),
            Self::Will => "Lasts until you end it.".into(),
        })
    }
    /// The words of an effect and how long it stays, for places with one line.
    pub fn after(self, text: &str) -> String {
        match self.words() {
            Some(time) => format!("{}. {time}", text.trim_end_matches('.')),
            None => text.to_owned(),
        }
    }
    /// The note at the end of a row. Empty when nothing can be said.
    pub fn short(self) -> String {
        match self {
            Self::Unsaid => String::new(),
            Self::Turn => "this turn".into(),
            Self::Rounds(0 | 1) => "1 round".into(),
            Self::Rounds(n) => format!("{n} rounds"),
            Self::Next => "next round".into(),
            Self::Healed => "until healed".into(),
            Self::Fight => "this fight".into(),
            Self::Scene => "this area".into(),
            Self::Will => "until ended".into(),
        }
    }
    /// One point for every round on a small square.
    pub fn points(self) -> u8 {
        match self {
            Self::Rounds(n) => n.clamp(1, Self::POINTS),
            Self::Turn | Self::Next => 1,
            _ => 0,
        }
    }
    /// The running round is the last one.
    pub fn ending(self) -> bool {
        matches!(self, Self::Turn | Self::Rounds(0 | 1))
    }
}

#[cfg(test)]
mod tests {
    use super::Lasts::{self, *};
    const ALL: [Lasts; 11] = [
        Unsaid,
        Turn,
        Rounds(1),
        Rounds(2),
        Rounds(3),
        Rounds(9),
        Next,
        Healed,
        Fight,
        Scene,
        Will,
    ];

    #[test]
    fn a_number_of_rounds_counts_the_running_one() {
        assert_eq!(Lasts::span(false, false), None);
        let told = |now, next| Lasts::span(now, next).and_then(Lasts::words);
        assert_eq!(told(true, false).unwrap(), "Ends with this round.");
        assert_eq!(told(true, true).unwrap(), "Lasts this round and the next.");
        assert_eq!(told(false, true).unwrap(), "Lasts for the next round.");
        assert_eq!(Rounds(3).words().unwrap(), "Lasts this round and 2 more.");
        assert_eq!(Rounds(3).short(), "3 rounds");
        assert_eq!(Rounds(1).short(), "1 round");
    }

    #[test]
    fn the_time_follows_the_words_with_one_full_stop() {
        for l in ALL {
            for text in ["Fewer dice", "Fewer dice."] {
                let all = l.after(text);
                assert!(!all.contains(".."), "{all}");
                assert_eq!(l.words().is_none(), all == text, "{all}");
                assert!(all.starts_with("Fewer dice"), "{all}");
            }
            assert_eq!(l.words().is_none(), l.short().is_empty(), "{l:?}");
        }
    }

    #[test]
    fn a_square_has_a_point_for_every_round_it_can_hold() {
        let points = ALL.map(Lasts::points);
        assert_eq!(points, [0, 1, 1, 2, 3, 4, 1, 0, 0, 0, 0]);
        // A counter that ran out in this very moment still shows its last point.
        assert_eq!(Rounds(0).points(), 1);
        let ending: Vec<_> = ALL.into_iter().filter(|l| l.ending()).collect();
        assert_eq!(ending, [Turn, Rounds(1)]);
    }
}
