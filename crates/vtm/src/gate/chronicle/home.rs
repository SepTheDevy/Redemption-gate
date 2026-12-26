use super::*;
impl Story {
    pub fn home_valid(&self, i: u8) -> bool {
        (!self.council || self.vienna.home)
            && !matches!(i, 67..=69)
            && (i < 70 || self.council)
            && self
                .floors
                .keys()
                .all(|n| !matches!(n, 67..=69) && (*n < 70 || self.council))
    }
    pub fn home_goal(&self, i: u8) -> (&'static str, Visit) {
        if i >= 78 {
            return self.london_goal(i);
        }
        if i >= 75 {
            return self.escape_goal(i);
        }
        if (70..=74).contains(&i) {
            return self.castle_goal(i);
        }
        let (to, goal) = if self.council {
            (70, "Reach Vyšehrad Mountain.")
        } else {
            (66, "Meet Ecaterina at the university.")
        };
        if i == 66 && !self.council {
            (goal, Event(34))
        } else {
            (goal, self.toward(i, to))
        }
    }
}
impl Gate {
    pub(super) fn home_visit(&mut self, h: &Handle, i: u8, v: Visit) -> bool {
        match (i, v) {
            (64, Door(P(n @ 67..=70)))
                if let Some(msg) = self.campaign.journey.story.sealed(i, n) =>
            {
                self.opening_sound("locked_large_02", self.hero().at, 0.12);
                self.message(msg);
            }
            (66, Event(34)) if !self.campaign.journey.story.council => {
                self.start_talk(h, Cue::Homecoming)
            }
            (66, Event(34)) => self.message(self.campaign.objective()),
            _ => return false,
        }
        true
    }
    pub(super) fn end_home(&mut self, cue: Cue) -> bool {
        if cue != Cue::Homecoming {
            return false;
        }
        let s = &mut self.campaign.journey.story;
        if !s.council && s.vienna.home {
            s.council = true;
            self.log("Ecaterina opened the mountain road.".into());
            self.note = self.campaign.objective().into();
            self.save(false);
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn meeting_only_opens_the_mountain() {
        let mut s = Story::default();
        s.vienna.home = true;
        for after in [false, true] {
            s.council = after;
            for n in 67..=69 {
                assert!(s.sealed(64, n).is_some());
                assert!(!s.home_valid(n));
                assert!(scene(n).1.is_empty());
            }
            assert_eq!(s.sealed(64, 70).is_none(), after);
            assert_eq!(s.home_valid(70), after);
            assert_eq!(s.home_goal(64).1, Door(P(if after { 70 } else { 66 })));
        }
    }
    #[test]
    #[ignore = "uses the local game archives"]
    fn same_ground_different_havens_and_gate() {
        let root = std::env::var_os("VTM_DATA").unwrap();
        let mut install = Install::open(std::path::Path::new(&root)).unwrap();
        for (old, n, check) in [(11, 63, "bonfire"), (17, 65, "sarcophagus_prague")] {
            let (level, src) = scene(n);
            assert_eq!(level, scene(old).0);
            assert_ne!(src, scene(old).1);
            let w = install
                .chronicle_location(level.as_bytes(), Some(src.as_bytes()), 0, b"christof")
                .unwrap();
            assert!(w.things.iter().any(|t| t.tmpl == check));
            let mut s = Story::default();
            s.floors.entry(old).or_default().opened.push(9);
            assert!(s.floor(n).opened.is_empty());
        }
    }
}
