//! Original London flags 60, 70, 80–82. Lucretia's defeat and release
//! of the blood bond are two different things (DA20 pp. 342–343).
use super::*;
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Temple {
    pub proposition: bool,
    pub meeting: Option<u8>,
    pub lily: bool,
    pub passage: bool,
    pub worship: bool,
    pub warning: bool,
    pub met: bool,
    pub peace: bool,
    pub heart: bool,
    pub senses: bool,
    pub switches: Vec<(u8, usize)>,
}
const SWITCHES: &[(u8, usize, usize)] = &[
    (85, 19, 18),
    (86, 6, 5),
    (86, 11, 10),
    (86, 14, 13),
    (87, 297, 298),
    (87, 311, 312),
    (87, 315, 314),
    (87, 362, 313),
    (88, 6, 5),
];
impl Temple {
    pub fn reward(&self) -> u32 {
        50 * u32::from(self.meeting.is_some())
            + 5000 * u32::from(self.met)
            + 100 * u32::from(self.peace)
    }
}
impl Story {
    pub fn temple_valid(&self, n: u8) -> bool {
        let t = &self.temple;
        let entered = (85..=89).contains(&n) || self.floors.keys().any(|k| (85..=89).contains(k));
        (self.london.pink && self.london.front || !entered && t == &Temple::default())
            && (t.meeting.is_none_or(|a| a < 3) && (!t.lily || t.meeting.is_some()))
            && (t.lily || !(t.senses || t.worship || t.warning || t.met || t.passage))
            && t.passage == t.switches.contains(&(85, 19))
            && t.switches.iter().enumerate().all(|(i, &(room, k))| {
                SWITCHES.iter().any(|&(r, j, _)| (room, k) == (r, j))
                    && !t.switches[..i].contains(&(room, k))
            })
            && (t.passage
                || !(86..=89).contains(&n) && self.floors.keys().all(|k| !(86..=89).contains(k)))
            && (t.met || !t.peace && !self.floor(89).defeated.contains(&176))
            && (t.warning
                || self
                    .floor(87)
                    .defeated
                    .iter()
                    .all(|k| !matches!(k, 290 | 365)))
            && (!t.heart || self.floor(89).defeated.contains(&176))
    }
    pub fn temple_entry(&self, n: u8) -> Option<Cue> {
        match n {
            85 if self.temple.meeting.is_some() && !self.temple.lily => Some(Cue::LilyClue),
            89 if self.floor(89).defeated.contains(&176) && !self.temple.heart => {
                Some(Cue::NotDead)
            }
            _ => None,
        }
    }
    pub fn temple_goal(&self, n: u8) -> (&'static str, Visit) {
        let t = &self.temple;
        if t.heart {
            return ("Return to East London for the Tower.", self.toward(n, 79));
        }
        match n {
            85 if !t.lily => ("Find Lily.", Event(108)),
            85 if !t.passage => ("Open the passage by the lower door.", Event(19)),
            85 => ("Enter the hidden temple.", Door(P(86))),
            86..=88 => ("Descend to Lucretia.", Door(P(n + 1))),
            89 if !t.met => ("Approach Lucretia.", Event(174)),
            89 => ("Defeat Lucretia.", Event(176)),
            _ => ("Return to Lily’s passage.", self.toward(n, 85)),
        }
    }
}
impl Campaign {
    pub(in crate::gate) fn christof_morality(&mut self, change: i8) {
        let v = if self.party.lead == Person::Christof {
            self.journey.vitae.as_mut()
        } else {
            self.party
                .others
                .iter_mut()
                .find(|p| p.person == Person::Christof)
                .and_then(|p| p.vitality.as_mut())
        };
        if let Some(v) = v {
            v.humanity = v.humanity.saturating_add_signed(change).min(10);
        }
    }
}
impl Gate {
    pub(in crate::gate) fn temple_scene(&self, r: &mut Running) {
        let j = &self.campaign.journey;
        let P(n @ 85..=89) = j.room else { return };
        let t = &j.story.temple;
        if n == 85 && !j.story.heart.found {
            r.gone[108] = t.lily;
        }
    }
    pub(in crate::gate) fn temple_alarm(&mut self, h: &Handle, ids: &[usize]) -> bool {
        let j = &self.campaign.journey;
        if !matches!(j.room, P(87 | 89)) || !ids.iter().any(|&i| j.scene_waiting(self.units[i].key))
        {
            return false;
        }
        let cue = if j.room == P(87) {
            Cue::Setites
        } else {
            Cue::Lucretia
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    pub(in crate::gate) fn temple_region(&mut self, h: &Handle) -> bool {
        let j = &self.campaign.journey;
        if !matches!(j.room, P(85..=89))
            || self.phase != Phase::Explore
            || self.cinematic()
            || self.reload.is_some()
        {
            return false;
        }
        let p = self.hero().at;
        let t = &j.story.temple;
        let cue = match j.room {
            P(85) if !t.proposition && distance(p, [932., 680., 44.]) < 192. => Cue::Proposition,
            P(85) if !t.lily && distance(p, [570., 642., 57.]) < 157. => Cue::MeetLily,
            P(86) if !t.worship && distance(p, [-548., -1056., 72.]) < 213. => Cue::Worship,
            P(87) if !t.warning && distance(p, [276., 2428., -584.]) < 302. => Cue::Setites,
            P(89) if !t.met && distance(p, [2747., 1372., -600.]) < 290. => Cue::Lucretia,
            _ => return false,
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    pub(super) fn temple_visit(&mut self, h: &Handle, n: u8, v: Visit) -> bool {
        let s = &self.campaign.journey.story;
        if let Door(P(to)) = v {
            if let Some(msg) = s.sealed(n, to) {
                self.message(msg);
                return true;
            }
            return false;
        }
        let Event(k) = v else { return false };
        if SWITCHES.iter().any(|&(r, j, _)| r == n && j == k) {
            if n == 85 && !s.temple.lily {
                self.message("Lily knows the way in.");
                return true;
            }
            let t = &mut self.campaign.journey.story.temple;
            if !t.switches.contains(&(n, k)) {
                t.switches.push((n, k));
                t.passage |= n == 85;
                self.open_handle(h, k);
                self.message("Passage open.");
                self.save(false)
            } else {
                self.message("Already open.")
            }
            return true;
        }
        match (n, k) {
            (85, 97) if !s.temple.proposition => self.start_talk(h, Cue::Proposition),
            (85, 108) if !s.temple.lily => self.start_talk(h, Cue::MeetLily),
            (89, 174) if !s.temple.met => self.start_talk(h, Cue::Lucretia),
            (89, 176) if s.temple.met => {
                if let Some(i) = self.units.iter().position(|u| u.key == 176 && u.alive()) {
                    self.alert(h, Some(i));
                }
            }
            (86, 234 | 236 | 238 | 278 | 281) | (88, 215) if !s.floor(n).opened.contains(&k) => {
                self.campaign.level_mut().opened.push(k);
                self.campaign.bag.add(Item::Flask, 1);
                self.hex_take(h, k)
            }
            _ => return false,
        }
        true
    }
    pub(super) fn end_temple(&mut self, h: &Handle, cue: Cue, branch: &[u8], result: i32) -> bool {
        let t = &mut self.campaign.journey.story.temple;
        match cue {
            Cue::Proposition => {
                t.proposition = true;
                if let Some(a) = self.sites.iter_mut().find(|a| a.key == 97) {
                    a.used = true;
                }
            }
            Cue::MeetLily if t.meeting.is_none() => {
                t.meeting = Some(result.clamp(0, 2) as u8);
                self.story.queued = Some(Cue::LilyClue);
            }
            Cue::LilyClue if !t.lily => {
                let delta = match t.meeting {
                    Some(0) => -1,
                    Some(2) => 1,
                    _ => 0,
                };
                let mut c = self.snapshot();
                c.christof_morality(delta);
                c.recruit_lily();
                self.reload = Some(c);
                return true;
            }
            Cue::Worship => t.worship = true,
            Cue::Setites => t.warning = true,
            Cue::Lucretia if !t.met => {
                t.met = true;
                t.peace = branch == b"ev_1";
                if t.peace {
                    self.campaign.christof_morality(1);
                }
                self.log("Temple found".into());
            }
            Cue::NotDead if !t.heart => {
                t.heart = true;
                self.log("The bond remains / Find the heart in the Tower.".into());
            }
            _ => return false,
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        if matches!(cue, Cue::Setites | Cue::Lucretia) && !self.resume_opening(h) {
            let key = if cue == Cue::Setites { 290 } else { 176 };
            if let Some(i) = self.units.iter().position(|u| u.key == key && u.alive()) {
                self.alert(h, Some(i));
            }
        }
        true
    }
    // Blood oath, DA20 p.342. The script says Lily is still bound. Resistance
    // to physically attacking her sire lasts one turn. Other targets and
    // defenses stay under the player's control. No bonus from spending WP on itself.
    fn oath_target(&self, i: usize) -> bool {
        self.campaign.journey.room == P(89)
            && self.campaign.party.lead == Person::Lily
            && self.units.get(i).is_some_and(|u| {
                matches!(u.kind, Kind::Resident(Resident::Lucretia | Resident::Cobra)) && u.alive()
            })
    }
    pub(in crate::gate) fn oath_blocks(&self, i: usize) -> bool {
        self.oath_target(i) && self.hero().condition.oath != Some((self.round, true))
    }
    fn oath_live(&self) -> bool {
        self.phase == Phase::Player
            && !self.hero().acted
            && self
                .units
                .iter()
                .enumerate()
                .any(|(i, u)| u.engaged && self.oath_target(i))
    }
    pub(in crate::gate) fn can_resist_bond(&self) -> bool {
        self.oath_live()
            && self.ready()
            && !self.rules.spent
            && self.campaign.willpower > 0
            && self
                .hero()
                .condition
                .oath
                .is_none_or(|(round, _)| round != self.round)
    }
    pub(in crate::gate) fn bond_label(&self) -> Option<&'static str> {
        if !self.oath_live() {
            return None;
        }
        Some(match self.hero().condition.oath {
            Some((r, true)) if r == self.round => "Lily / Free to strike this turn",
            Some((r, false)) if r == self.round => "Bond held / Choose another target",
            _ if !self.can_resist_bond() => "Bound to Lucretia / No Willpower available",
            _ => "Resist Lucretia / 5 dice vs 8 / 1 WP on success",
        })
    }
    pub(in crate::gate) fn resist_bond(&mut self) {
        if !self.can_resist_bond() {
            return;
        }
        // Five permanent dots. No net scene modifier to the base difficulty.
        let roll = self.action_roll(HERO, 5, 8);
        let free = roll.successes > 0;
        if free {
            self.campaign.willpower -= 1;
            self.rules.spent = true;
        }
        self.units[HERO].condition.oath = Some((self.round, free));
        self.record_test(
            HERO,
            "Blood oath",
            &roll,
            8,
            "Willpower 5".into(),
            if free {
                "Free this turn. Spent 1 Willpower."
            } else {
                "Bond held."
            },
        );
        self.trace(format!(
            "Lily vs Lucretia / Blood oath / {} / {}",
            dice::action(&roll, 8),
            if free {
                "Free this turn, -1 WP"
            } else {
                "Bond held"
            }
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stakes_shells_and_vipers_use_different_tracks() {
        use vtm_game::rpg::dark_ages::{Damage, strike};
        let mut gun = Resident::Harpoon.fighter();
        let mut victim = Fighter {
            stamina: 0,
            armor: 0,
            fortitude: 0,
            vampire: true,
            ..KNIGHT
        };
        let mut other = victim;
        let s = strike(
            &mut gun,
            &mut victim,
            Defense::None,
            Attack::StakeBolt,
            || 9,
        );
        assert!(s.staked && s.lost >= 3);
        let mut launcher = Resident::Grenadier.fighter();
        let s = strike(
            &mut launcher,
            &mut other,
            Defense::None,
            Attack::Grenade,
            || 9,
        );
        assert_eq!(
            (s.damage.dice.len(), s.damage_type, s.staked),
            (5, Damage::Lethal, false)
        );
        let snake = Resident::Viper.fighter();
        assert!(!snake.vampire);
        assert_eq!(snake.health(), 5);
    }
    #[test]
    fn temple_rejects_repeated_switches_and_early_tower_leads() {
        let mut s = Story::default();
        s.london.pink = true;
        s.london.front = true;
        s.temple.meeting = Some(2);
        s.temple.lily = true;
        assert!(s.temple_valid(85) && !s.temple_valid(86));
        s.temple.passage = true;
        s.temple.switches.push((85, 19));
        assert!(s.temple_valid(86));
        s.temple.switches.push((85, 19));
        assert!(!s.temple_valid(86));
        s.temple.switches.pop();
        s.temple.met = true;
        s.temple.heart = true;
        assert!(!s.temple_valid(89));
        s.floors.entry(89).or_default().defeated.push(176);
        assert!(s.temple_valid(89));
    }
}
