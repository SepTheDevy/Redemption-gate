//! The flags of the original's chronicles.
//!
//! Every chronicle of the original counted its flags from the start again. Those of Vienna or
//! London must not be taken for those of Prague, so each keeps numbers of its own. Whatever the
//! Gate's story already knows is read from there, and older saves need no flags at all.
use super::*;

/// Where the numbers of each later chronicle begin. Spent charms end below them, see `spent`.
pub(super) const VIENNA: i32 = 200_000;
const RETURN: i32 = 300_000;
const LONDON: i32 = 400_000;
const NEW_YORK: i32 = 500_000;

impl Campaign {
    /// The number under which a flag of the room's chronicle is kept.
    pub(in crate::gate) fn flag(&self, bit: i32) -> i32 {
        match self.journey.room {
            Room::Place(40..=62) => VIENNA + bit,
            Room::Place(63..=74) => RETURN + bit,
            Room::Place(75..=91) => LONDON + bit,
            Room::Place(92..) => NEW_YORK + bit,
            _ => bit,
        }
    }

    /// What the story knows about a flag of Vienna. None leaves it to the kept marks.
    pub(in crate::gate) fn vienna_told(&self, mark: i32) -> Option<bool> {
        let s = &self.journey.story;
        let (v, hex) = (&s.vienna, &s.hex);
        let sure = match mark - VIENNA {
            // The seal lies on the door of the Haus de Hexe until all shards are in place.
            307 => return Some(hex.open()),
            71 => false,
            72 => hex.accepted,
            80 => v.met,
            81 => v.intros & 2 != 0,
            100 => v.invited,
            101 => v.intros & 1 != 0,
            160 => v.haus_seen,
            300 => hex.found & 1 != 0,
            301 => hex.found & 2 != 0,
            302 => hex.found & 4 != 0,
            303 => hex.inlaid & 1 != 0,
            304 => hex.inlaid & 2 != 0,
            305 => hex.inlaid & 4 != 0,
            306 => hex.open(),
            _ => false,
        };
        sure.then_some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vienna_counts_for_itself() {
        let mut c = Campaign::default();
        c.journey.room = Room::Place(58);
        assert_eq!(c.flag(71), VIENNA + 71);
        c.journey.story.marks.insert(71);
        assert!(!c.told(c.flag(71)));
        c.journey.story.hex.accepted = true;
        assert!(c.told(c.flag(72)));
        // The seal of the upper door is there for everyone who comes back, too.
        c.journey.story.marks.insert(VIENNA + 307);
        assert!(!c.told(VIENNA + 307));
        c.journey.story.hex.found = 7;
        c.journey.story.hex.inlaid = 7;
        assert!(c.told(VIENNA + 307));
    }

    #[test]
    fn no_chronicle_reads_the_flags_of_another() {
        let mut c = Campaign::default();
        let mut seen = std::collections::BTreeSet::new();
        for place in [1, 39, 45, 63, 74, 75, 91, 92, 114] {
            c.journey.room = Room::Place(place);
            seen.insert(c.flag(31));
        }
        assert_eq!(seen.len(), 5);
        // The first flags of Vyšehrad and London mean small talk in Prague.
        c.journey.room = Room::Place(71);
        let marks = [31, 51, 55].map(|bit| c.flag(bit));
        c.journey.story.marks.extend(marks);
        assert_eq!(c.journey.story.small_talk(), 0);
        // Prague knows the Embrace under this number.
        c.journey.vitae = Some(vitae::Vitae::christof(true));
        c.journey.room = Room::Place(90);
        assert!(c.told(20) && !c.told(c.flag(20)));
    }
}
