//! First-dot only. The receipt belongs to the student, so changing the
//! active character or leaving a mentor behind can't revoke the lesson.
use super::*;

pub(in crate::gate) fn first_lesson(i: usize) -> &'static str {
    match i {
        POWER => "+1 Strength die. Spend blood to make it an automatic success.",
        SPEED => "+1 Dexterity die. Spend blood for a late action instead.",
        FORTITUDE => "+1 soak die. Spend blood to guarantee a success.",
        PRESENCE => "Awe weakens nearby foes for two rounds. Attacking them breaks it.",
        OBFUSCATE => "Silence within 7 m. You can still be seen.",
        AUSPEX => "Double your sight range at no blood cost.",
        ANIMALISM => "Stop an animal or send vermin to distract a foe.",
        PROTEAN => "See in darkness up to 21 m away.",
        BONE => "Raise a corpse to block up to three dice on an incoming attack.",
        FLAMES => "Hurl aggravated fire. Each casting success adds 9 m of reach.",
        RUIN => "Decay strips two armour dice or one weapon damage die.",
        _ => "First dot",
    }
}

impl Item {
    pub(in crate::gate) fn schools(self) -> &'static [usize] {
        match self {
            Self::ScrollVigor => &[POWER, SPEED],
            Self::ScrollWild => &[ANIMALISM, PROTEAN],
            Self::ScrollCourt => &[FORTITUDE, PRESENCE],
            Self::ScrollVeil => &[AUSPEX, OBFUSCATE],
            Self::ScrollRite => &[BONE, FLAMES, RUIN],
            _ => &[],
        }
    }
}
impl Study<'_> {
    pub(super) fn learned_by_scroll(self, i: usize) -> bool {
        self.records(i).next().is_some_and(|e| e.scroll.is_some())
    }
    fn reserved(self, i: usize) -> bool {
        matches!(
            (self.who, i),
            (Person::Christof, BONE | RUIN | FLAMES) | (Person::Lily, OBFUSCATE)
        )
    }
    pub(super) fn valid_scroll(self, idx: usize, e: Advance) -> bool {
        let Some(item) = e.scroll else {
            return true;
        };
        let i = usize::from(e.slot);
        item.schools().contains(&i)
            && e.from == 0
            && e.chapter > 0
            && self.vitae.is_some_and(|v| v.instructed)
            && !self.reserved(i)
            && !self.log[..idx]
                .iter()
                .any(|r| r.slot == e.slot || r.chapter == e.chapter && r.scroll.is_some())
    }
}
impl Campaign {
    pub(in crate::gate) fn check_scroll(&self, item: Item, i: usize) -> Result<(), &'static str> {
        if !item.schools().contains(&i) || self.bag.count(item) == 0 {
            return Err("Find this scroll first.");
        }
        let Some(v) = self.vitae() else {
            return Err("Requires the Embrace.");
        };
        if !v.instructed {
            return Err("Finish blood training first.");
        }
        let era = chapter(self.journey.room);
        let student = self.studies();
        if self.has_dots(i) > 0 {
            return Err("Already known. Train with XP.");
        }
        if student.reserved(i) {
            return Err("Learned through the story. Keep for a companion.");
        }
        if era == 0 {
            return Err("Reach Prague by night.");
        }
        if self
            .study
            .iter()
            .any(|e| e.scroll.is_some() && e.chapter as usize == era)
        {
            return Err("One scroll per character this chapter.");
        }
        if v.pool == 0 {
            return Err("Need 1 blood.");
        }
        if v.allowance() == 0 {
            return Err("Wait for the next blood spend.");
        }
        Ok(())
    }
    pub(in crate::gate) fn learn_scroll(
        &mut self,
        item: Item,
        i: usize,
    ) -> Result<(), &'static str> {
        self.check_scroll(item, i)?;
        let era = chapter(self.journey.room);
        let story = self.lesson_story(i, era);
        let mut v = self.vitae().ok_or("Requires the Embrace.")?;
        if !v.pay(1) || !self.bag.take(item) {
            return Err("Missing scroll or blood.");
        }
        match i {
            POWER => v.potence = 1,
            SPEED => v.celerity = 1,
            PRESENCE => v.presence = 1,
            _ => (),
        }
        self.journey.vitae = Some(v);
        self.study.push(Advance {
            slot: i as u8,
            from: 0,
            chapter: era as u8,
            story,
            scroll: Some(item),
        });
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn school() -> Campaign {
        let mut c = Campaign::default().with_finds(999);
        for (n, floor) in (1..).zip(&mut c.floors) {
            floor.defeated = (0..256).filter(|&key| enemy_xp(n, key) > 0).collect();
        }
        c.journey.room = prague::Room::Place(17);
        let mut v = vitae::Vitae::christof(true);
        v.instructed = true;
        c.journey.vitae = Some(v);
        c.recruit_wilhem();
        c.journey.story.north.shem = chronicle::Shem::Garinol;
        c.recruit_serena();
        c
    }
    #[test]
    fn armoury_scroll_can_unlock_every_school_on_a_new_character() {
        let mut paths = std::collections::HashSet::new();
        for scroll in Item::SCROLLS {
            for &i in scroll.schools() {
                let mut c = school();
                if i == POWER {
                    c.swap_sheet(2);
                } else if matches!(i, SPEED | PRESENCE | BONE | FLAMES | RUIN) {
                    c.swap_sheet(1);
                }
                c.bag.add(scroll, 2);
                let before = c.vitae().unwrap();
                let xp = c.available_xp();
                assert_eq!(c.has_dots(i), 0, "{} on {:?}", lesson_name(i), c.party.lead);
                c.learn_scroll(scroll, i).unwrap();
                assert_eq!(c.available_xp(), xp);
                assert_eq!(c.has_dots(i), 1);
                assert_eq!(c.bag.count(scroll), 1);
                assert_eq!(c.vitae().unwrap().pool, before.pool - 1);
                assert!(c.purchase(i).is_err());
                assert!(c.valid_training(), "{} {:?}", lesson_name(i), c.party.lead);
                let snapshot = c.clone();
                assert!(c.learn_scroll(scroll, i).is_err());
                assert_eq!(c, snapshot);
                let owner = c.party.lead;
                c.swap_sheet(1);
                assert_eq!(c.dots(owner, i), 1);
                c.swap_sheet(1);
                let mut c: Campaign =
                    serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
                assert_eq!(c, snapshot);
                c.journey.room = prague::Room::Place(40);
                c.purchase(i).unwrap();
                assert_eq!(c.has_dots(i), 2);
                assert!(c.available_xp() < xp);
                assert!(c.valid_training());
                paths.insert(i);
            }
        }
        assert_eq!(paths.len(), 11);
    }
    #[test]
    fn armoury_scroll_refusals_do_not_consume_or_bypass_quests() {
        let mut c = Campaign::default();
        c.bag.add(Item::ScrollCourt, 1);
        assert!(c.learn_scroll(Item::ScrollCourt, FORTITUDE).is_err());
        assert_eq!(c.bag.count(Item::ScrollCourt), 1);
        let mut c = school();
        c.bag.add(Item::ScrollRite, 1);
        c.bag.add(Item::ScrollVeil, 1);
        c.bag.add(Item::ScrollWild, 1);
        for i in [BONE, RUIN, FLAMES] {
            assert!(c.learn_scroll(Item::ScrollRite, i).is_err());
        }
        assert!(c.learn_scroll(Item::ScrollVeil, BONE).is_err());
        c.journey.vitae.as_mut().unwrap().pool = 0;
        assert!(c.learn_scroll(Item::ScrollVeil, OBFUSCATE).is_err());
        c.journey.vitae.as_mut().unwrap().pool = 2;
        c.learn_scroll(Item::ScrollVeil, OBFUSCATE).unwrap();
        assert_eq!(c.secrecy(), 1);
        assert!(c.learn_scroll(Item::ScrollWild, ANIMALISM).is_err());
        assert_eq!(c.bag.count(Item::ScrollWild), 1);
        let mut broken = c.clone();
        broken.study[0].scroll = Some(Item::ScrollCourt);
        assert!(!broken.valid_training());
        c.swap_sheet(1);
        c.bag.add(Item::ScrollRite, 1);
        c.learn_scroll(Item::ScrollRite, BONE).unwrap();
        assert!(c.valid_training());
        assert_eq!(c.has_dots(BONE), 1);
        assert!(!c.necromancer());
    }
}
