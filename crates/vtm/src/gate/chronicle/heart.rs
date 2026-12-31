//! Tower of London and the second SET4 scene. A carried heart is a quest
//! item rather than a stack in an individual character's tradeable bag.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Fate {
    Drained,
    Destroyed,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Heart {
    pub intro: bool,
    pub found: bool,
    pub guard: bool,
    pub barter: bool,
    fate: Option<Fate>,
    pub pink: bool,
    pub free: bool,
}
impl Heart {
    pub fn carried(&self) -> bool {
        self.found && !self.barter
    }
    pub fn drained(&self) -> bool {
        self.fate == Some(Fate::Drained)
    }
    pub fn decided(&self) -> bool {
        self.fate.is_some()
    }
    pub fn reward(&self) -> u32 {
        // NQD awards and script bonuses. FindShipping closes only when Lucretia transforms.
        9050 * u32::from(self.found)
            + 8050 * u32::from(self.barter)
            + 300 * u32::from(self.drained())
            + 50 * u32::from(self.free)
    }
}

impl Story {
    pub fn generation(&self, p: Person) -> u8 {
        p.generation() - u8::from(p == Person::Christof && self.heart.drained())
    }
    pub fn tower_loot(&self, n: u8, k: usize) -> bool {
        matches!(n, 80..=82) && visits(n).iter().any(|m| m.0 == k)
    }
    pub fn heart_hidden(&self, r: Room, k: usize) -> bool {
        match r {
            P(83) => self.heart.found,
            P(i) => self.floor(i).opened.contains(&k),
            _ => false,
        }
    }
    pub fn heart_valid(&self, n: u8) -> bool {
        let h = &self.heart;
        let entered =
            |a, b| (a..=b).contains(&n) || self.floors.keys().any(|k| (a..=b).contains(k));
        let cobra = self.floor(89).defeated.contains(&161);
        (self.temple.heart || !entered(80, 83) && *h == Heart::default())
            && (h.intro || !(h.found || entered(81, 83)))
            && (h.found || !h.guard && self.floor(83).defeated.is_empty())
            && (h.guard || !h.barter)
            && (!cobra || h.barter)
            && (!h.decided() || cobra)
            && (!h.pink || h.decided())
            && (!h.free || h.pink)
    }
    pub fn heart_entry(&self, n: u8) -> Option<Cue> {
        let h = &self.heart;
        match n {
            80 if !h.intro => Some(Cue::TowerIntro),
            89 if h.barter && self.floor(89).defeated.contains(&161) && !h.decided() => {
                Some(Cue::HeartChoice)
            }
            89 if h.decided() && !h.pink => Some(Cue::PinkExit),
            79 if h.pink && !h.free => Some(Cue::FreeLily),
            _ => None,
        }
    }
    pub fn heart_goal(&self, n: u8) -> (&'static str, Visit) {
        let h = &self.heart;
        if h.free {
            return ("Board the St. Magdelena.", self.toward(n, 92));
        }
        if h.pink {
            return ("Meet Lily outside.", self.toward(n, 79));
        }
        if !h.found {
            return if n == 83 {
                ("Take Lucretia’s heart.", Event(23))
            } else if (80..=82).contains(&n) {
                ("Descend to the heart.", Door(P(n + 1)))
            } else {
                ("Find the heart in the Tower of London.", self.toward(n, 83))
            };
        }
        match n {
            85 if !h.guard => ("Speak to the temple guard.", Event(102)),
            89 if !h.barter => ("Bring the heart to Lucretia.", Event(164)),
            89 => ("Defeat the serpent.", Event(161)),
            _ => (
                "Return to Lucretia.",
                self.toward(n, if h.guard { 89 } else { 85 }),
            ),
        }
    }
}

impl Campaign {
    // The original HeartChoice has exactly two branches. The scripted exceptional
    // drain grants a single generation (DA20 pp.354–355) and costs three Humanity.
    // It always affects Christof, even if another member leads the party.
    fn decide_heart(&mut self, branch: &[u8]) -> bool {
        if self.journey.story.heart_entry(89) != Some(Cue::HeartChoice) {
            return false;
        }
        let fate = match branch {
            b"ev_1" => Fate::Drained,
            b"ev_2" => Fate::Destroyed,
            _ => return false,
        };
        if fate == Fate::Drained {
            let Some(v) = self.vitae_mut_of(Person::Christof) else {
                return false;
            };
            v.generation -= 1;
            self.mark(Person::Christof, humanity::Cause::Heart, -3);
        }
        self.journey.story.heart.fate = Some(fate);
        true
    }
}

impl Gate {
    pub(in crate::gate) fn heart_scene(&self, r: &mut Running) {
        let j = &self.campaign.journey;
        let s = &j.story;
        match j.room {
            P(i @ 80..=82) => {
                for &k in &s.floor(i).opened {
                    if k == 205 {
                        r.gone[k] = true;
                    } else {
                        r.sim.move_to_frame(k, 1, 1000.);
                    }
                }
            }
            P(83) => {
                r.gone[23] = s.heart.found;
                for i in 0..r.world.things.len() {
                    if r.world.things[i].tmpl == "viper_emerge" {
                        r.gone[i] = !s.heart.found
                    }
                }
            }
            P(85) if s.heart.found => r.gone[102] = s.heart.guard,
            P(89) if s.heart.found => {
                r.gone[164] = s.heart.barter;
                r.gone[161] = false;
            }
            _ => (),
        }
    }
    pub(in crate::gate) fn heart_region(&mut self, h: &Handle) -> bool {
        let j = &self.campaign.journey;
        if !matches!(j.room, P(85 | 89))
            || !j.story.heart.found
            || self.phase != Phase::Explore
            || self.cinematic()
            || self.reload.is_some()
        {
            return false;
        }
        let at = self.hero().at;
        let cue = match j.room {
            P(85) if !j.story.heart.guard && distance(at, [1244., -486., -94.]) < 240. => {
                Cue::SetiteGuard
            }
            P(89) if !j.story.heart.barter && distance(at, [2756., 1408., -604.]) < 310. => {
                Cue::BarterHeart
            }
            _ => return false,
        };
        self.start_talk(h, cue);
        true
    }
    pub(super) fn heart_visit(&mut self, h: &Handle, n: u8, v: Visit) -> bool {
        let s = &self.campaign.journey.story;
        match (n, v) {
            (83, Event(23)) if !s.heart.found => self.start_talk(h, Cue::FindHeart),
            (85, Event(102) | Door(P(86))) if s.heart.found && !s.heart.guard => {
                self.start_talk(h, Cue::SetiteGuard)
            }
            (89, Event(164)) if s.heart.carried() => self.start_talk(h, Cue::BarterHeart),
            (89, Event(161)) if s.heart.barter => {
                if let Some(i) = self.units.iter().position(|u| u.key == 161 && u.alive()) {
                    self.alert(h, Some(i));
                }
            }
            (80..=82, Event(k)) if s.tower_loot(n, k) && !s.floor(n).opened.contains(&k) => {
                if k == 205 {
                    let Some(v) = self.campaign.journey.vitae.as_mut() else {
                        return true;
                    };
                    if v.potence == 0 || v.potence >= 5 {
                        self.message("Choose someone with Potence 1–4.");
                        return true;
                    }
                    v.potence += 1;
                    self.campaign.level_mut().opened.push(k);
                    self.log("The tome in the Tower taught Potence: one more dot.".into());
                    self.hex_take(h, k);
                    self.refresh(h);
                    return true;
                }
                // Local supply tables use a stable campaign seed. Currency and rounds
                // remain ordinary items. They never share the protected heart slot.
                let (item, count) = match (self.campaign.loot_seed.wrapping_add(k as u64)) % 5 {
                    0 => (Item::Flask, 2),
                    1 => (Item::Nine, 8),
                    2 => (Item::Shells, 4),
                    3 => (Item::RifleAmmo, 5),
                    _ => (Item::Silver, 16),
                };
                self.campaign.bag.add(item, count);
                let other = self.campaign.cache_bonus(k);
                if !other.is_empty() {
                    self.log(other.join(" / "));
                }
                self.campaign.level_mut().opened.push(k);
                if let Some(a) = self.sites.iter_mut().find(|a| a.key == k) {
                    a.used = true;
                    salvage::empty_container(h, a.id, false);
                }
                self.log(format!("Found in the Tower: {}.", item.counted(count)));
                self.save(false);
            }
            _ => return false,
        }
        true
    }
    pub(super) fn end_heart(&mut self, h: &Handle, cue: Cue, branch: &[u8]) -> bool {
        let a = &mut self.campaign.journey.story.heart;
        match cue {
            Cue::TowerIntro if !a.intro => a.intro = true,
            Cue::FindHeart if !a.found => {
                a.found = true;
                self.log("Lucretia’s heart".into());
                self.reload = Some(self.snapshot());
                return true;
            }
            Cue::SetiteGuard if !a.guard => {
                a.guard = true;
                h.run(|r, _| r.gone[102] = true);
                if let Some(site) = self.sites.iter_mut().find(|a| a.key == 102) {
                    site.used = true
                }
                // The guard takes the company straight to his mistress.
                let there = self.snapshot().enter(P(89), 0);
                if there.valid() {
                    self.reload = Some(there);
                    return true;
                }
            }
            Cue::BarterHeart if a.carried() && a.guard => {
                a.barter = true;
                self.log("Ship identified".into());
                self.reload = Some(self.snapshot());
                return true;
            }
            Cue::HeartChoice if !a.decided() => {
                if !self.campaign.decide_heart(branch) {
                    self.story.queued = Some(Cue::HeartChoice);
                    return true;
                }
                self.serpent_dies(h, false);
                self.log(
                    if self.campaign.journey.story.heart.drained() {
                        "You drained the heart. Generation 8."
                    } else {
                        "You destroyed the heart. Lily is free."
                    }
                    .into(),
                );
                // At Humanity 0 the chronicle ends here.
                if self.campaign.road.falling() {
                    return true;
                }
                self.story.queued = Some(Cue::PinkExit);
            }
            Cue::PinkExit if a.decided() && !a.pink => a.pink = true,
            Cue::FreeLily if a.pink && !a.free => {
                a.free = true;
                self.log("London docks".into());
            }
            _ => return false,
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_post_cobra_choice_can_change_generation() {
        let mut c = Campaign::default();
        c.journey.vitae = Some(vitae::Vitae::christof(false));
        c.journey.room = P(89);
        let s = &mut c.journey.story;
        s.temple.heart = true;
        s.heart.intro = true;
        assert!(s.sealed(79, 92).is_some());
        assert!(s.quest_object().is_none());
        s.heart.found = true;
        assert_eq!(s.quest_object().unwrap().0, "lucretiasHeartIcon");
        assert_eq!(s.heart_goal(79).1, Door(P(85)));
        s.heart.guard = true;
        s.heart.barter = true;
        assert!(s.quest_object().is_none());
        assert!(s.heart_entry(89).is_none());
        assert_eq!(s.heart.reward(), 17100);
        assert!(!c.decide_heart(b"ev_1"));
        c.journey
            .story
            .floors
            .entry(89)
            .or_default()
            .defeated
            .push(161);
        let mut other = c.clone();
        let v = c.vitae().unwrap();
        assert!(!c.decide_heart(b"ev_0"));
        assert!(c.decide_heart(b"ev_1"));
        assert!(!c.decide_heart(b"ev_2"));
        let v2 = c.vitae().unwrap();
        assert_eq!(
            (v2.generation, v2.limits(), v2.pool, v2.humanity),
            (8, (15, 3), v.pool, v.humanity.saturating_sub(3))
        );
        assert!(other.decide_heart(b"ev_2"));
        assert_eq!(other.vitae(), Some(v));
        assert_eq!(
            c.journey.story.heart.reward() - other.journey.story.heart.reward(),
            300
        );
        for x in [&mut c, &mut other] {
            let s = &mut x.journey.story;
            assert_eq!(s.heart_entry(89), Some(Cue::PinkExit));
            s.heart.pink = true;
            assert_eq!(s.heart_entry(79), Some(Cue::FreeLily));
            s.heart.free = true;
            assert_eq!(s.sealed(79, 92), None);
            assert!(s.heart_valid(79));
            s.floors.get_mut(&89).unwrap().defeated.clear();
            assert!(!s.heart_valid(79));
        }
    }
    #[test]
    fn london_tower_monsters() {
        for r in [Resident::Wraith, Resident::Entombed] {
            assert_eq!(r.blood(), 0);
            assert!(!r.fighter().vampire)
        }
        let v = Resident::Spider.fighter();
        assert!(v.ghoul && v.potence == 1);
        let snake = Resident::Cobra.fighter();
        let setite = Resident::Lucretia.fighter();
        assert_eq!(
            (snake.strength, snake.dex, snake.stamina),
            (setite.strength + 2, setite.dex + 2, setite.stamina + 2)
        );
        assert_eq!(snake.damage, snake.strength + 3);
    }
}
