//! Dark Ages pp. 184, 188. New Disciplines cost ten tabletop points.
//! The price of later dots depends on the student, never the teacher.
//! A mentor is needed at purchase, not forever after leaving a city.
use super::*;

pub(super) fn discipline(i: usize) -> bool {
    i >= POWER && i != VIRTUE
}

impl Study<'_> {
    pub(super) fn affinity(self, i: usize) -> bool {
        use Person::*;
        match self.who {
            Christof | Wilhem | Pink => matches!(i, POWER | SPEED | PRESENCE),
            Serena => matches!(i, FORTITUDE | AUSPEX | BONE),
            Erik => matches!(i, ANIMALISM | PROTEAN | FORTITUDE),
            Lily => matches!(i, AUSPEX | SPEED | PRESENCE),
            Samuel => matches!(i, ANIMALISM | OBFUSCATE | POWER),
        }
    }
    fn independent(self, i: usize) -> bool {
        !discipline(i)
            || self.learned_by_scroll(i)
            || matches!(i, POWER | SPEED | FORTITUDE | BONE | FLAMES | RUIN)
            || self.affinity(i)
    }
    pub(super) fn starting(self, i: usize) -> u8 {
        match (i, self.who) {
            (VIRTUE, _) => 3,
            (POWER | SPEED | PRESENCE, Person::Pink) => 2,
            (POWER, Person::Wilhem | Person::Christof)
            | (SPEED, Person::Christof | Person::Lily)
            | (PRESENCE, Person::Christof) => 1,
            _ => 0,
        }
    }
    pub(super) fn granted(self, c: &Campaign, i: usize) -> bool {
        if self.learned_by_scroll(i) {
            return true;
        }
        let story = &c.journey.story;
        match i {
            BONE => {
                self.who == Person::Serena
                    || (self.who == Person::Christof && story.warehouse.exposed)
            }
            FLAMES => self.who == Person::Christof && story.hex.tome,
            RUIN => self.who == Person::Christof && story.castle.tome,
            OBFUSCATE if self.who == Person::Lily => story.warehouse.exposed,
            _ => true,
        }
    }
    pub(in crate::gate) fn levels(i: usize) -> &'static [&'static str] {
        match i {
            BONE => &[
                "Seal of Abamixtra",
                "Homuncular Servant",
                "Shambling Hordes",
                "Baleful Exorcism",
                "Daemonic Possession",
            ],
            FLAMES => &["Candle", "Palm of Flame", "Campfire", "Bonfire", "Inferno"],
            RUIN => &[
                "Decay",
                "Gnarl Wood",
                "Acidic Touch",
                "Atrophy",
                "Turn to Dust",
            ],
            PRESENCE => &["Awe", "Dread Gaze", "Entrancement", "Summon", "Majesty"],
            OBFUSCATE => &[
                "Silence of Death",
                "Unseen Presence",
                "Mask of a Thousand Faces",
                "Vanish",
                "Cloak the Gathering",
            ],
            AUSPEX => &[
                "Heightened Senses",
                "Read the Soul",
                "The Spirit’s Touch",
                "Invade the Mind",
                "Soul’s Flight",
            ],
            ANIMALISM => &[
                "Whispers to the Wild",
                "Call the Wild",
                "Song of Serenity",
                "Subsume the Spirit",
                "Unleash the Beast",
            ],
            PROTEAN => &[
                "Eyes of the Beast",
                "Feral Weapons",
                "Earth Meld",
                "Wolf Form",
                "Mist Form",
            ],
            _ => &[],
        }
    }
    pub(super) fn dot_name(i: usize, dot: u8) -> Option<&'static str> {
        Self::levels(i)
            .get(usize::from(dot.checked_sub(1)?))
            .copied()
    }
    pub(super) fn reward(i: usize, dot: u8) -> Option<String> {
        let detail = match (i, dot) {
            (FLAMES, 1..=5) => {
                let (damage, diff) = Gate::flame_scale(dot);
                return Some(format!(
                    "{damage} aggravated fire   /   Fortitude soak at {diff}."
                ));
            }
            (OBFUSCATE, 1) => "Quiet within 7 m. You remain visible.",
            (OBFUSCATE, 2) => "Stay unseen until you attack or interact.",
            (PROTEAN, 2) => "Sheathe weapons to strike with aggravated claws.",
            (AUSPEX, 1) => "Double sight range and search for hidden foes.",
            (AUSPEX, 2) => "Read a foe to help the party’s next attack.",
            (BONE, 3) => "Raise a nearby corpse to fight for you.",
            _ => discipline::Art::ALL
                .iter()
                .find(|a| a.discipline() == (i, dot))?
                .hint(),
        };
        Some(detail.into())
    }
    pub(super) fn mentor(self, c: &Campaign, i: usize) -> Option<Person> {
        if self.independent(i) {
            return None;
        }
        c.party
            .others
            .iter()
            .find(|m| {
                m.person != self.who && m.vitality.is_some() && c.dots(m.person, i) > self.rank(i)
            })
            .map(|m| m.person)
    }
    pub(super) fn learnable(self, c: &Campaign, i: usize) -> bool {
        if !self.shown(i, chapter(c.journey.room)) || !self.granted(c, i) {
            return false;
        }
        if !discipline(i) {
            return true;
        }
        if self.rank(i) == 0 && !self.vitae.is_some_and(|v| v.instructed) {
            return false;
        }

        self.independent(i) || self.mentor(c, i).is_some()
    }
}
impl Campaign {
    /// DA20 p.185 and V20 p.123. Samuel joins in the last city. The city
    /// contains several complete stories with a return to the same haven.
    /// Key Discipline training there to permanent quest outcomes. Changing
    /// maps, reloading or switching to a companion cannot refresh a lesson.
    pub(super) fn lesson_story(&self, i: usize, era: usize) -> u8 {
        if era != 5 || !discipline(i) {
            return 0;
        }
        let s = &self.journey.story;
        [
            s.sewer.codes,
            s.warehouse.exposed,
            s.factory.safe && s.factory.easel,
            s.factory.tossed,
        ]
        .into_iter()
        .take_while(|completed| *completed)
        .count() as u8
    }
    pub(in crate::gate) fn training_arc(&self) -> &'static str {
        [
            "New York docks",
            "Giovanni warehouse",
            "Alexandra",
            "Orsi’s factory",
            "Cathedral of Flesh",
        ][self.lesson_story(POWER, 5) as usize]
    }
    pub(super) fn next_training_arc(&self) -> &'static str {
        [
            "Next lesson after the sewer codes.",
            "Next lesson after the warehouse.",
            "Next lesson after helping Alexandra.",
            "Next lesson after facing Orsi.",
            "Already raised in the final story.",
        ][self.lesson_story(POWER, 5) as usize]
    }
    pub(in crate::gate) fn dots(&self, person: Person, i: usize) -> u8 {
        let s = if self.party.lead == person {
            self.studies()
        } else if let Some(m) = self.party.others.iter().find(|m| m.person == person) {
            Study::new(m.person, m.training, m.trained_gun, m.vitality, &m.study)
        } else {
            return 0;
        };
        if s.vitae.is_none() || !s.granted(self, i) {
            0
        } else {
            s.rank(i)
        }
    }
    /// Whether the story allows this member the path at all.
    pub(in crate::gate) fn opens(&self, i: usize) -> bool {
        self.studies().granted(self, i)
    }
    /// What the sheet still lacks for this dot, or None once it is there.
    pub(in crate::gate) fn power_need(&self, i: usize, dot: u8) -> Option<String> {
        let have = self.has_dots(i);
        if have >= dot {
            return None;
        }
        let s = self.studies();
        let name = lesson_name(i);
        let closed = if s.vitae.is_none() {
            "Only Cainites can learn this."
        } else if !s.granted(self, i) {
            match i {
                FLAMES | RUIN => "Needs a tome that opens this path.",
                BONE => "Needs a teacher of the Bone Path.",
                _ => "Closed for now.",
            }
        } else if !s.shown(i, chapter(self.journey.room)) {
            "Opens in a later chapter."
        } else if !s.learnable(self, i) {
            "Needs a teacher in the party."
        } else {
            let xp: u32 = (have..dot).map(|n| s.price(i, n)).sum();
            return Some(format!("{name} {dot}   /   {xp} XP"));
        };
        Some(format!("{name} {dot}   /   {closed}"))
    }
    pub(in crate::gate) fn has_dots(&self, i: usize) -> u8 {
        self.dots(self.party.lead, i)
    }
    pub(in crate::gate) fn insight(&self, p: Person) -> u8 {
        self.dots(p, AUSPEX)
    }
    pub(in crate::gate) fn secrecy(&self) -> u8 {
        self.has_dots(OBFUSCATE)
    }
    pub(in crate::gate) fn discipline_list(&self) -> Vec<(usize, &'static str, &'static str, u8)> {
        LESSONS
            .iter()
            .enumerate()
            .filter(|(i, _)| discipline(*i))
            .filter_map(|(i, &(name, icon))| {
                let n = self.has_dots(i);
                (n > 0).then_some((i, name, icon, n))
            })
            .collect()
    }
}

pub(in crate::gate) fn known(i: usize, dots: u8) -> Vec<String> {
    match i {
        POWER => vec![format!(
            "+{dots} Strength dice. Spend 1 blood for automatic successes instead."
        )],
        SPEED => vec![format!(
            "+{dots} Dexterity dice. Buy up to {dots} late actions."
        )],
        FORTITUDE => vec![format!(
            "+{dots} soak dice. Spend 1 blood to guarantee them against a hit."
        )],
        _ => Study::levels(i)
            .iter()
            .take(dots.into())
            .enumerate()
            .map(|(k, label)| format!("{}   {label}", k + 1))
            .collect(),
    }
}
