//! The rain over London follows the story, as the original scripts of West and East London set it.
use super::*;

impl Story {
    /// How hard it rains on the open streets of London. None where there is no such street.
    fn london_rain(&self, room: Room) -> Option<f32> {
        if !matches!(room, P(78 | 79)) {
            return None;
        }
        Some(if self.heart.pink {
            0.30
        } else if self.temple.heart {
            0.75
        } else if self.london.pink {
            0.30
        } else {
            0.15
        })
    }
}

impl Gate {
    /// Brings the rain of the story to a room whose look has just been made.
    pub(in crate::gate) fn let_it_rain(&mut self) {
        let j = &self.campaign.journey;
        if let Some(amount) = j.story.london_rain(j.room) {
            self.lab.rain(amount);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn london_gets_wetter_until_lily_can_be_freed() {
        let mut s = Story::default();
        assert_eq!(s.london_rain(P(91)), None);
        assert_eq!(s.london_rain(P(79)), Some(0.15));
        s.london.pink = true;
        assert_eq!(s.london_rain(P(78)), Some(0.30));
        s.temple.heart = true;
        assert_eq!(s.london_rain(P(78)), Some(0.75));
        s.heart.pink = true;
        assert_eq!(s.london_rain(P(79)), Some(0.30));
    }
}
