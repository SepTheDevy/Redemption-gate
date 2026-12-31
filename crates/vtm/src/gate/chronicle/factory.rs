//! The invitation is a painting, not the warehouse ledger. LOBY_37_4,
//! ORSI_37_4, STOR_38_1 and UTWN_38_1 precede the FAC4 office sequence.
use super::*;
/// The lift goes down 1008 units at 90 a second.
const RIDE: u32 = 11_200;

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Factory {
    pub fred: bool,
    pub penthouse: bool,
    pub palette: bool,
    pub met: bool,
    pub safe: bool,
    pub easel: bool,
    pub wondering: bool,
    pub permit: bool,
    pub inside: bool,
    pub office: bool,
    pub tossed: bool,
    pub answer: u8,
}
impl Factory {
    pub fn reward(&self) -> u32 {
        100 * u32::from(self.palette)
            + 150 * u32::from(self.met)
            + 100 * u32::from(self.inside)
            + 25050 * u32::from(self.office)
            + 50 * u32::from(self.answer != 0)
    }
}
impl Story {
    pub fn factory_valid(&self, n: u8) -> bool {
        let f = &self.factory;
        let allowed = |k| match k {
            110 => f.penthouse,
            114 => f.palette,
            95..=98 => f.inside,
            _ => true,
        };
        let guards = &self.floor(114).defeated;
        let dead = self.floor(98).defeated.contains(&106);
        allowed(n)
            && self.floors.keys().copied().all(allowed)
            && (self.warehouse.exposed || *f == Factory::default())
            && (!f.penthouse || f.fred)
            && (!f.palette || f.penthouse)
            && (!f.met || f.palette)
            && (f.met || guards.is_empty())
            && (!f.safe || [14, 15].iter().all(|id| guards.contains(id)))
            && (!f.easel || f.safe)
            && (!f.permit || f.easel)
            && (!f.inside || f.permit)
            && (!f.office || f.inside)
            && (!dead || f.office)
            && (!f.tossed || dead)
            && (f.answer == 0 || f.tossed && f.answer <= 2)
    }
    pub fn factory_entry(&self, n: u8) -> Option<Cue> {
        let f = &self.factory;
        match n {
            114 if f.met && !f.safe && self.floor(114).defeated.len() == 2 => Some(Cue::AfterGoons),
            98 if f.office && !f.tossed && self.floor(98).defeated.contains(&106) => {
                Some(Cue::OrsiToss)
            }
            _ => None,
        }
    }
    pub fn factory_marker(&self, room: Room, k: usize) -> bool {
        let f = &self.factory;
        match room {
            P(113) => self.warehouse.exposed && !f.penthouse,
            P(110) => !f.palette,
            P(114) => match k {
                11 => !f.met,
                12 => f.safe,
                9 => f.safe && !f.easel,
                _ => false,
            },
            P(94) => {
                self.warehouse.exposed
                    && f.answer == 0
                    && match k {
                        137 => !f.wondering && !f.easel,
                        147 => !f.permit,
                        _ => false,
                    }
            }
            P(98) => match k {
                106 => !f.office,
                104 => f.tossed,
                _ => false,
            },
            _ => false,
        }
    }
    pub fn factory_goal(&self, n: u8) -> (&'static str, Visit) {
        let f = &self.factory;
        if f.answer != 0 && (106..=108).contains(&n) {
            return self.cathedral_goal(n);
        }
        let (msg, dest, site) = if !f.fred {
            ("Ask Fred in the Barclay lobby.", 113, Event(43))
        } else if !f.palette {
            ("Find the palette in Orsi’s penthouse.", 110, Event(15))
        } else if !f.met {
            ("Find Alexandra in Barclay storage.", 114, Event(11))
        } else if !f.safe {
            ("Protect Alexandra.", 114, Event(11))
        } else if !f.easel {
            ("Take the painting from the easel.", 114, Event(9))
        } else if !f.permit {
            ("Show the painting to the factory guards.", 94, Event(147))
        } else if (95..=97).contains(&n) {
            return if f.tossed {
                ("Return to the lower landing.", Passage(0))
            } else {
                ("Find the upper landing.", Passage(1))
            };
        } else if !f.tossed {
            ("Climb to Orsi’s office.", 98, Event(106))
        } else if f.answer == 0 {
            ("Speak to the sisters on the ground floor.", 98, Event(104))
        } else {
            ("Find the Cathedral in Uptown.", 94, Door(P(106)))
        };
        (
            msg,
            if dest == n {
                site
            } else {
                self.toward(n, dest)
            },
        )
    }
    // Each pair of entrances denotes a distinct floor. Doors share the
    // same destination but use opposite ends of that destination's map.
    pub fn factory_landing(&self, entry: i32) -> Visit {
        if self.factory.tossed {
            return match entry {
                0 | 1 if self.factory.answer == 0 => Event(104),
                0 | 1 => Door(P(94)),
                2 | 3 => Passage(2),
                4 | 5 => Passage(4),
                _ => Passage(6),
            };
        }
        match entry {
            0 | 1 => Passage(1),
            2 | 3 => Passage(3),
            4 | 5 => Passage(5),
            _ => Event(106),
        }
    }
}
impl Campaign {
    fn office_lift(&mut self) {
        let v = if self.party.lead == Person::Samuel {
            self.journey.vitae.as_mut()
        } else {
            self.party
                .others
                .iter_mut()
                .find(|p| p.person == Person::Samuel)
                .and_then(|p| p.vitality.as_mut())
        };
        if let Some(v) = v {
            v.celerity = v.celerity.max(1);
        }
        self.journey.story.factory.tossed = true;
    }
    fn sisters(&mut self, branch: &[u8]) -> bool {
        if !self.journey.story.factory.tossed || self.journey.story.factory.answer != 0 {
            return false;
        }
        let answer = match branch {
            b"ev_threaten" => 1,
            b"ev_pity" => 2,
            _ => return false,
        };
        self.journey.story.factory.answer = answer;
        true
    }
}
impl Gate {
    pub(in crate::gate) fn factory_scene(&self, r: &mut Running) {
        let j = &self.campaign.journey;
        match j.room {
            P(110) => r.gone[15] = j.story.factory.palette,
            P(114) => r.gone[9] = false,
            P(98) if !j.story.factory.tossed => Self::whole_window(r),
            P(98) => {
                Self::broken_window(r);
                r.gone[106] = true;
                for k in 107..=109 {
                    r.gone[k] = false;
                    let at = r.world.things[k].position;
                    world::place(r, k, at);
                }
                world::place(r, 103, [-256., 912., 508.]);
            }
            _ => (),
        }
    }
    // STOR's goons and Orsi turn hostile while the party is stationary.
    // Start normal declaration on a visible target even just after a reload.
    pub(in crate::gate) fn factory_alarm(&mut self, h: &Handle, dt: u32) {
        if self.startup || !self.world_runs() || !self.office_ready() || !self.ready() {
            return;
        }
        let f = &self.campaign.journey.story.factory;
        match self.campaign.journey.room {
            P(114) if f.met && !f.safe => (),
            P(98) if f.office && !f.tossed => (),
            _ => return,
        }
        // Give the party half a second to see the ambush after the room loads.
        self.story.alarm_ms = self.story.alarm_ms.saturating_add(dt);
        if self.story.alarm_ms < 500 {
            return;
        }
        if self.factory_region(h) {
            return;
        }
        if let Some(i) = (self.team()..self.units.len()).find(|&i| {
            self.units[i].alive()
                && self.range(i) < 380.
                && self.map.sight(h, self.hero().at, self.units[i].at)
        }) {
            self.alert(h, Some(i));
        }
    }
    pub(in crate::gate) fn factory_region(&mut self, h: &Handle) -> bool {
        let j = &self.campaign.journey;
        let P(n @ (94 | 98 | 114)) = j.room else {
            return false;
        };
        if !self.office_ready() {
            return false;
        }
        let f = &j.story.factory;
        let at = self.hero().at;
        let cue = if let Some(c) = j.story.factory_entry(n) {
            c
        } else {
            match n {
                114 if !f.met && distance(at, [-656., -48., 64.]) < 164. => Cue::Alexandra,
                94 if j.story.factory_marker(P(94), 137)
                    && distance(at, [-783., -2112., 16.]) < 155. =>
                {
                    Cue::WherePainting
                }
                98 if f.tossed && f.answer == 0 && distance(at, [-576., 1088., 24.]) < 183. => {
                    Cue::SistersNY
                }
                98 if !f.office && distance(at, [0., 488., 1536.]) < 193. => Cue::OrsiOffice,
                _ => return false,
            }
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    pub(in crate::gate) fn factory_shot(&mut self, h: &Handle, cue: Cue) {
        match cue {
            Cue::Fred
            | Cue::FredBack
            | Cue::Alexandra
            | Cue::AlexandraBack
            | Cue::AfterGoons
            | Cue::OrsiOffice
            | Cue::OrsiToss => self.pose_company(h, Some(0)),
            Cue::Palette => {
                // Keep the artist's clue between the two speakers. A change of party
                // leader must not put a bystander in Lily's close-up.
                h.run(|r, _| {
                    for u in &self.units[..self.team()] {
                        let p = match u.person {
                            Some(Person::Lily) => [1249., 304., 0.],
                            Some(Person::Christof) => [1390., 354., 0.],
                            Some(Person::Wilhem) => [1230., 470., 0.],
                            _ => [1400., 522., 0.],
                        };
                        world::place(r, u.key, p);
                    }
                });
            }
            Cue::SistersNY | Cue::TripletsBack => self.pose_company(h, Some(1)),
            _ => {}
        }
    }
    /// STOR_38_1: the easel is empty at once, and Alexandra looks up.
    fn takes_painting(&mut self, h: &Handle) {
        use vtm_game::services::thing::{Animation, RenderModel};
        self.stop(h);
        self.campaign.journey.story.factory.easel = true;
        if let Some((easel, alexandra)) = h.run(|r, _| (r.guid(9), r.guid(12))) {
            RenderModel::set_model(h, easel, "easelEmpty.nod");
            Animation::play_script_motion(h, alexandra, 140, false, 30.);
        }
        self.sites
            .retain(|s| !matches!(s.kind, SiteKind::Prague(_)));
        h.run(|r, _| self.prague_sites(r));
        self.save(false);
    }
    pub(super) fn factory_visit(&mut self, h: &Handle, n: u8, v: Visit) -> bool {
        let s = &self.campaign.journey.story;
        let f = &s.factory;
        match (n, v) {
            (113, Event(43)) if s.warehouse.exposed => {
                self.start_talk(h, if f.fred { Cue::FredBack } else { Cue::Fred })
            }
            (110, Event(15)) if !f.palette => self.start_talk(h, Cue::Palette),
            (114, Event(11 | 12)) if !f.met => self.start_talk(h, Cue::Alexandra),
            (114, Event(12)) if f.safe => self.start_talk(h, Cue::AlexandraBack),
            (114, Event(9)) if f.safe && !f.easel => self.takes_painting(h),
            (94, Event(137)) if !f.wondering => self.start_talk(h, Cue::WherePainting),
            (94, Door(P(98)) | Event(147)) if s.warehouse.exposed && !f.permit => self.start_talk(
                h,
                if f.easel {
                    Cue::EnterFactory
                } else {
                    Cue::NoInvite
                },
            ),
            (95..=98, Passage(slot)) => {
                let Some((_, dest, arrival)) = P(n).exits().find(|&(key, ..)| key == slot) else {
                    return false;
                };
                self.reload = Some(self.snapshot().enter(dest, arrival));
            }
            (98, Event(106)) if !f.office => self.start_talk(h, Cue::OrsiOffice),
            (98, Event(104)) if f.tossed => self.start_talk(
                h,
                if f.answer == 0 {
                    Cue::SistersNY
                } else {
                    Cue::TripletsBack
                },
            ),
            _ => return false,
        }
        true
    }
    pub(in crate::gate) fn office_lift_tick(&mut self, h: &Handle, dt: u32, skip: bool) {
        let elapsed = if skip {
            RIDE
        } else {
            (self.story.lift_ms + dt).min(RIDE)
        };
        let x = elapsed as f32 / RIDE as f32;
        self.look_at_pool(h);
        h.run(|r, _| {
            let Some(track) = r.world.scenes.iter().flatten().next_back().and_then(|s| {
                s.things
                    .iter()
                    .find(|t| t.frames.len() == 2 && t.frames[0].position == [-256., 912., 1516.])
            }) else {
                return;
            };
            let at = nav::mix(track.frames[0].position, track.frames[1].position, x);
            world::place(r, 103, at);
            for u in &self.units[..self.team()] {
                let (dx, dy) = match u.person {
                    Some(Person::Christof) => (64., 64.),
                    Some(Person::Lily) => (-64., 64.),
                    Some(Person::Wilhem) => (64., -64.),
                    _ => (-64., -64.),
                };
                world::place(r, u.key, [at[0] + dx, at[1] + dy, at[2] + 28.]);
            }
        });
        self.story.lift_ms = elapsed;
        if elapsed < RIDE {
            return;
        }
        self.story.lift_ms = 0;
        self.release_shot(h);
        let mut c = self.snapshot().enter(P(98), 1);
        c.office_lift();
        h.run(|r, _| {
            for p in r.world.conversation_places().iter().filter(|p| p.key == 2) {
                let at = Some(self.map.locate(p.position).1);
                if p.order == 0 {
                    c.at = at;
                } else if let Some(actor) = c.party.others.get_mut(p.order as usize - 1) {
                    actor.at = at;
                }
            }
        });
        self.reload = Some(c);
    }
    pub(super) fn end_factory(&mut self, h: &Handle, cue: Cue, branch: &[u8]) -> bool {
        let f = &mut self.campaign.journey.story.factory;
        match cue {
            Cue::Fred => f.fred = true,
            Cue::WherePainting => f.wondering = true,
            Cue::Palette => f.palette = true,
            Cue::Alexandra => f.met = true,
            Cue::AfterGoons => f.safe = true,
            Cue::EnterFactory => f.permit = true,
            Cue::OrsiOffice => f.office = true,
            Cue::OrsiToss => {
                self.toss_ends(h);
                self.pose_company(h, None);
                if self.story.originals.staged {
                    // The script has taken the company down already.
                    self.office_lift_tick(h, 0, true);
                    return true;
                }
                self.story.lift_ms = 1;
                Self::story_path(h, b"OrsiElevator.ncp", Some(RIDE));
                for u in &self.units[..self.team()] {
                    Self::cast_motion(h, u.id, "stand", true);
                }
                return true;
            }
            Cue::SistersNY => {
                let sin = story::talk::sin(cue, branch, 0);
                if self.campaign.sisters(branch)
                    && let Some(sin) = sin
                {
                    self.weigh(Person::Christof, sin);
                }
            }
            Cue::FredBack | Cue::AlexandraBack | Cue::TripletsBack | Cue::NoInvite => {
                self.pose_company(h, None);
                return true;
            }
            _ => return false,
        }
        self.pose_company(h, None);
        self.reload = Some(self.snapshot());
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_palette_does_not_open_the_factory() {
        let mut s = Story::default();
        let sealed = |s: &Story, a, b| s.sealed(a, b).is_some();
        assert!(
            sealed(&s, 94, 98)
                && sealed(&s, 94, 114)
                && sealed(&s, 113, 110)
                && sealed(&s, 94, 106)
        );
        assert!(s.scene_for(113).is_none());
        s.warehouse.exposed = true;
        s.warehouse.ledger = true;
        assert_eq!(s.scene_for(113), Some("LOBY_37_4.nsd"));
        assert_eq!(s.factory_goal(94).1, Door(P(113)));
        s.factory.fred = true;
        assert!(!sealed(&s, 113, 110));
        s.factory.palette = true;
        assert!(!s.factory_valid(110));
        s.factory.penthouse = true;
        assert_eq!(s.scene_for(113), Some("LOBY_38_1.nsd"));
        assert!(s.factory_valid(114) && !sealed(&s, 94, 114) && sealed(&s, 94, 98));
        assert_eq!(s.factory.reward(), 100);
        s.factory.met = true;
        s.factory.safe = true;
        s.floors.entry(114).or_default().defeated.push(14);
        assert!(!s.factory_valid(114));
        s.floors.get_mut(&114).unwrap().defeated.push(15);
        assert!(s.factory_valid(114));
        s.factory.permit = true;
        assert!(!s.factory_valid(94));
        s.factory.easel = true;
        assert!(s.factory_valid(94) && !s.factory_valid(98));
        s.factory.inside = true;
        assert!(s.factory_valid(98) && sealed(&s, 94, 106));
        assert_eq!(s.factory.reward(), 350);
        s.factory.tossed = true;
        assert!(!s.factory_valid(98));
        s.factory.office = true;
        s.floors.entry(98).or_default().defeated.push(106);
        assert!(s.factory_valid(98) && sealed(&s, 94, 106));
        s.factory.answer = 3;
        assert!(!s.factory_valid(94));
        s.factory.answer = 2;
        assert!(s.factory_valid(94) && !sealed(&s, 94, 106));
        assert_eq!(s.factory.reward(), 25450);
    }
    #[test]
    fn only_the_first_threat_is_a_sin_of_christof_even_when_samuel_leads() {
        use crate::gate::{humanity::Cause, story::talk::sin};
        let mut c = Campaign::default();
        c.journey.vitae = Some(vitae::Vitae::christof(true));
        c.journey.room = P(98);
        let start = c.vitae().unwrap().humanity;
        c.journey.story.ny.ambush = true;
        c.journey.story.floors.entry(93).or_default().defeated = vec![126, 130, 131];
        c.recruit_samuel();
        c.swap_sheet(c.party.index(Person::Samuel).unwrap());
        let sam = c.vitae().unwrap().humanity;
        assert!(!c.sisters(b"ev_threaten"));
        c.office_lift();
        assert_eq!(c.vitae().unwrap().celerity, 1);
        for (choice, cause) in [
            (b"ev_threaten".as_slice(), Some(Cause::Sisters)),
            (b"ev_pity".as_slice(), None),
        ] {
            assert_eq!(sin(Cue::SistersNY, choice, 0), cause);
            let mut copy = c.clone();
            assert!(!copy.sisters(b"ev_0"));
            assert!(copy.sisters(choice));
            assert!(!copy.sisters(b"ev_threaten"));
            // The answer alone moves nobody. Conscience decides.
            assert_eq!(copy.vitae().unwrap().humanity, sam);
            assert_eq!(copy.humanity_of(Person::Christof), Some(start));
        }
    }
    #[test]
    fn stairs_do_not_shortcut_through_the_shared_factory_map() {
        let mut s = Story::default();
        let mut room = P(98);
        let mut entry = 0;
        for (i, expect) in [(95, 0), (98, 2), (96, 0), (98, 4), (97, 0), (98, 6)] {
            let Passage(k) = (if room == P(98) {
                s.factory_landing(entry)
            } else {
                Passage(1)
            }) else {
                panic!()
            };
            let (_, dest, end) = room.exits().find(|&(key, ..)| key == k).unwrap();
            assert_eq!((dest, end), (P(i), expect));
            room = dest;
            entry = end;
        }
        assert_eq!(s.factory_landing(entry), Event(106));
        s.factory.tossed = true;
        assert_eq!(s.factory_landing(1), Event(104));
        s.factory.answer = 1;
        assert_eq!(s.factory_landing(1), Door(P(94)));
        assert_eq!(s.factory_landing(3), Passage(2));
    }
    #[test]
    fn spent_fuel_ghoul_bodies_and_pistol_owners_are_distinct() {
        for who in [Resident::WarBeast, Resident::Sculpted] {
            let f = who.fighter();
            assert!(f.ghoul && !f.vampire && f.potence > 0 && mortis::body(Kind::Resident(who)));
        }
        assert_eq!(Resident::ModernOrsi.gunner(), Some((Gun::Pistol, 3)));
        assert!(Resident::VenFire.gunner().is_none());
        for who in [
            Resident::ModernOrsi,
            Resident::GioFist,
            Resident::OldWraith,
            Resident::VenBat,
            Resident::Sculpted,
        ] {
            assert_eq!(who.fighter().innate_soak, 0);
        }
        for n in 95..=97 {
            let s = Story::default();
            assert_eq!(
                (0..400).filter(|&key| s.resident(n, key).is_some()).count(),
                population(n)
            );
        }
    }
}
