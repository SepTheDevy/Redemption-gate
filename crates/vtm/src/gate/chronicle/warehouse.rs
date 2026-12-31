//! WAR1_Main and WAR1_Thorne 520,521,523,525. WAR3_Main 522 completes
//! N1_UseAccessCodes after PinkExposed. WAR3_AlLedger 524 is separate.
use super::*;

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Warehouse {
    pub entered: bool,
    pub smack: bool,
    pub thorne: bool,
    pub gone: bool,
    pub answer: u8,
    pub exposed: bool,
    pub ledger: bool,
}
impl Warehouse {
    pub fn reward(&self) -> u32 {
        25 * (u32::from(self.smack) + u32::from(self.gone))
            + 50 * u32::from(self.thorne)
            + if self.exposed {
                20050 + 100 * u32::from(self.answer == 1)
            } else {
                0
            }
    }
    pub fn entry(&self, n: u8) -> Option<Cue> {
        if n == 103 && !self.entered {
            Some(Cue::WarehouseEntry)
        } else if n == 105 && !self.exposed && self.answer != 0 {
            Some(if self.answer == 1 {
                Cue::AlSneak
            } else {
                Cue::AlSquat
            })
        } else {
            None
        }
    }
    pub fn cache(n: u8, k: usize) -> Option<&'static [(Item, u16)]> {
        use Item::*;
        Some(match (n, k) {
            (106, 90) | (107, 72) | (108, 23) => &[(Nine, 15), (Shells, 5)],
            (106, 91) | (107, 71 | 119) | (108, 26 | 55) => &[(Flask, 4)],
            (106, 92) | (107, 120) | (108, 22) => &[(RifleAmmo, 24), (Silver, 10)],
            (108, 24 | 25) => &[(Cartridges, 12), (Flask, 2)],
            (95, 86) | (96, 154) | (97, 114) => &[(Nine, 15), (Shells, 4)],
            (95, 113) | (96, 151) | (97, 108) => &[(Flask, 4)],
            (95, 120) | (96, 158) | (97, 129) => &[(RifleAmmo, 24), (Silver, 12)],
            (95, 124) | (96, 163) | (97, 123) => &[(Flask, 3), (Cartridges, 12)],
            (103, 238) => &[(Flask, 3), (Nine, 12)],
            (103, 232) => &[(Nine, 15)],
            (103, 233) => &[(Flask, 3), (Cartridges, 12)],
            (103, 234) => &[(RifleAmmo, 24), (Shells, 5)],
            (103, 230) | (104, 311) | (105, 76) => &[(Flask, 4)],
            (103, 236) | (104, 307) | (104, 366) => &[(Silver, 10)],
            (104, 308) => &[(RifleAmmo, 16), (Flask, 3)],
            (104, 309) => &[],
            (104, 315) => &[(Nine, 16)],
            (104, 316) => &[(Smg, 1)],
            _ => return None,
        })
    }
}
impl Story {
    pub fn warehouse_valid(&self, n: u8) -> bool {
        let w = &self.warehouse;
        let allowed = |k| match k {
            103 => self.sewer.codes,
            104 | 105 => w.entered,
            _ => true,
        };
        allowed(n)
            && self.floors.keys().copied().all(allowed)
            && (self.sewer.codes || *w == Warehouse::default())
            && (w.entered || *w == Warehouse::default())
            && (w.answer <= 2 && (w.answer == 0 || w.exposed || n == 105))
            && (!w.exposed || w.answer != 0)
            && (w.exposed || !(w.gone || w.ledger))
    }
    pub fn warehouse_goal(&self, n: u8) -> (&'static str, Visit) {
        let w = &self.warehouse;
        let (goal, room, v) = if !w.exposed {
            if n == 103 && !w.entered {
                return ("Enter the loading bay.", Event(248));
            }
            ("Find Allesandro in the warehouse.", 105, Event(77))
        } else if !w.ledger {
            ("Read Allesandro’s ledger.", 105, Event(85))
        } else {
            return self.factory_goal(n);
        };
        (goal, if room == n { v } else { self.toward(n, room) })
    }
}
impl Campaign {
    /// Move the returning character's sheet out of the medieval snapshot.
    /// The whole modern loadout transfers as one bag, even with no room
    /// on the leader. A full vault must never silently clip a stack.
    pub(in crate::gate) fn reunite(&self) -> Option<Self> {
        let mut next = self.clone();
        if self.journey.room != P(105)
            || self.journey.story.warehouse.exposed
            || !matches!(self.journey.story.warehouse.answer, 1 | 2)
        {
            return None;
        }
        next.swap_sheet(next.party.index(Person::Christof)?);
        let index = next.party.index(Person::Pink)?.checked_sub(1)?;
        let legacy = next.journey.story.legacy.as_mut()?;
        let i = legacy
            .companions
            .iter()
            .position(|m| m.person == Person::Wilhem)?;
        let mut wilhem = legacy.companions.remove(i);
        for &item in Item::ALL {
            let count = wilhem.bag.count(item);
            let dst = &mut next.stash[item as usize];
            let give = count.min(u16::MAX - *dst);
            *dst += give;
            wilhem.bag.pieces.transfer(&mut next.stored, item, give);
            if give < count {
                let left = count - give;
                legacy.pack.count(item).checked_add(left)?;
                legacy.pack.add(item, left);
                wilhem
                    .bag
                    .pieces
                    .transfer(&mut legacy.pack.pieces, item, left);
            }
        }
        let pink = &mut next.party.others[index];
        wilhem.bag = std::mem::replace(&mut pink.bag, inventory::Bag::empty());
        wilhem.belt = pink.belt;
        wilhem.at = pink.at;
        *pink = wilhem;
        next.journey.story.warehouse.exposed = true;
        next.bring_heirlooms();
        next.valid().then_some(next)
    }
}
impl Gate {
    pub(in crate::gate) fn warehouse_scene(&self, r: &mut Running) {
        let j = &self.campaign.journey;
        let w = &j.story.warehouse;
        match j.room {
            P(103) => r.gone[252] = w.exposed,
            P(105) => {
                r.gone[90] = true;
                r.gone[91] = w.exposed;
                r.gone[85] = w.ledger;
            }
            _ => (),
        }
    }
    pub(in crate::gate) fn office_ready(&self) -> bool {
        self.phase == Phase::Explore
            && self.pending.is_none()
            && self.order.is_empty()
            && !self.cinematic()
            && self.reload.is_none()
    }
    pub(in crate::gate) fn warehouse_region(&mut self, h: &Handle) -> bool {
        let j = &self.campaign.journey;
        if !matches!(j.room, P(103 | 105)) || !self.office_ready() {
            return false;
        }
        let w = &j.story.warehouse;
        let at = self.hero().at;
        let cue = match j.room {
            P(103) if !w.smack && !w.exposed && distance(at, [-191., 680., 128.]) < 192. => {
                Cue::Smack
            }
            P(103) if !w.thorne && !w.exposed && distance(at, [1029., 1731., 128.]) < 213. => {
                Cue::Thorne
            }
            P(103) if w.exposed && !w.gone && distance(at, [820., 1747., 128.]) < 216. => {
                Cue::ThorneGone
            }
            P(105) if !w.exposed && distance(at, [-960., 483., -360.]) < 204. => Cue::BigAl,
            _ => return false,
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    pub(in crate::gate) fn warehouse_shot(&mut self, h: &Handle, cue: Cue) {
        match cue {
            Cue::WarehouseEntry => {
                h.run(|r, _| {
                    // WAR1 lacks group zero conversation marks. Separate the party
                    // using the four actual loading bay entrances for this shot only.
                    for u in &self.units[..self.team()] {
                        let at = match u.person {
                            Some(Person::Christof) => [-167., -840., 128.],
                            Some(Person::Lily) => [-103., -952., 128.],
                            Some(Person::Pink) => [-127., -1032., 128.],
                            _ => [-63., -880., 128.],
                        };
                        world::place(r, u.key, at);
                    }
                });
            }
            Cue::Smack => self.pose_company(h, Some(1)),
            Cue::Thorne => self.pose_company(h, Some(2)),
            Cue::ThorneGone => self.pose_company(h, Some(3)),
            Cue::BigAl | Cue::AlSneak | Cue::AlSquat => {
                self.pose_company(h, Some(0));
                self.bare_hands(h);
                if let Some(id) = h.run(|r, _| r.guid(91)) {
                    vtm_game::services::thing::Animation::play_script_motion(
                        h, id, 140, false, 30.,
                    );
                }
            }
            Cue::AfterAlAttack | Cue::PinkExposed => {
                self.pose_company(h, Some(0));
                h.run(|r, _| {
                    r.gone[91] = true;
                    if cue == Cue::PinkExposed {
                        r.gone[90] = false;
                        world::place(r, 90, [-686., 684., -360.]);
                    }
                });
            }
            _ => (),
        }
    }
    /// Nobody holds a weapon in the office of Al. The room is loaded anew when the talks are
    /// over, and with it everybody has their own again.
    fn bare_hands(&self, h: &Handle) {
        use vtm_script::natives::actor::ActorPort;
        let actors = vtm_game::services::actor::ServicesPort(std::rc::Rc::new(h.clone()));
        for u in &self.units[..self.team()] {
            actors.override_weapon(u.id, "Punch", false, false);
        }
    }
    pub(super) fn warehouse_visit(&mut self, h: &Handle, n: u8, v: Visit) -> bool {
        let w = &self.campaign.journey.story.warehouse;
        match (n, v) {
            (103, Event(248)) if !w.smack && !w.exposed => self.start_talk(h, Cue::Smack),
            (103, Event(250 | 252 | 246)) if !w.exposed && !w.thorne => {
                self.stop(h);
                // Thorne has a fight of their own to finish first.
                self.story.queued = Some(Cue::Thorne);
            }
            (103, Event(250 | 252 | 246)) if !w.exposed => self.start_talk(h, Cue::ThorneReturn),
            (103, Event(246 | 250 | 252)) if !w.gone => self.start_talk(h, Cue::ThorneGone),
            (103, Event(248 | 246 | 250 | 252)) => self.message("The loading bay is quiet."),
            (105, Event(77 | 85)) if !w.exposed => {
                if self.office_ready() {
                    self.start_talk(h, Cue::BigAl)
                } else {
                    self.message("Finish the fight first.");
                }
            }
            (105, Event(77 | 85)) => {
                self.campaign.journey.story.warehouse.ledger = true;
                h.run(|r, _| r.gone[85] = true);
                self.message("The ledger leads to Orsi at Barclay South, in Uptown.");
            }
            (95..=97 | 103..=108, Event(k)) => {
                let Some(items) = Warehouse::cache(n, k) else {
                    return false;
                };
                if self.campaign.level().opened.contains(&k) {
                    self.message("Empty.");
                    return true;
                }
                if items
                    .iter()
                    .any(|&(i, n)| self.campaign.bag.count(i).checked_add(n).is_none())
                {
                    self.message("Make space in your pack.");
                    return true;
                }
                self.campaign.level_mut().opened.push(k);
                let mut loot = Vec::new();
                for &(item, qty) in items {
                    self.campaign
                        .receive(&self.campaign.loot_site("warehouse", k), item, qty);
                    loot.push(format!("{} ×{qty}", item.name()));
                }
                loot.extend(self.campaign.cache_bonus(k).into_iter().map(str::to_string));
                if let Some(site) = self
                    .sites
                    .iter_mut()
                    .find(|t| t.kind == SiteKind::Prague(Event(k)))
                {
                    site.used = true;
                    salvage::empty_container(h, site.id, false);
                }
                if items.is_empty() {
                    self.message("Mortis: +1 Occult for Shambling Hordes. It needs a body.");
                    if !loot.is_empty() {
                        self.log(format!("Recovered / {}", loot.join(", ")));
                    }
                } else {
                    self.message(loot.join("   /   "));
                }
                if matches!(
                    (n, k),
                    (103, 232 | 236) | (104, 307 | 309 | 315 | 316 | 366)
                ) {
                    h.run(|r, _| r.gone[k] = true);
                }
                self.save(false);
            }
            _ => return false,
        }
        true
    }
    pub(super) fn end_warehouse(&mut self, h: &Handle, cue: Cue, result: i32) -> bool {
        if matches!(
            cue,
            Cue::WarehouseEntry | Cue::Smack | Cue::Thorne | Cue::ThorneGone | Cue::ThorneReturn
        ) {
            self.pose_company(h, None);
        }
        let w = &mut self.campaign.journey.story.warehouse;
        match cue {
            Cue::WarehouseEntry => w.entered = true,
            Cue::Thorne => w.thorne = true,
            Cue::ThorneGone => w.gone = true,
            Cue::ThorneReturn => (),
            Cue::Smack => w.smack = true,
            Cue::BigAl if !w.exposed => {
                w.answer = if result == 1 { 1 } else { 2 };
                self.story.queued = w.entry(105);
            }
            Cue::AlSneak | Cue::AlSquat => {
                // The original script lets Pink strike. Without it a blow must do.
                if !self.story.originals.staged
                    && let Some(u) = self.units.iter().find(|u| u.person == Some(Person::Pink))
                {
                    Self::cast_motion(h, u.id, "punch", false);
                }
                self.story.queued = Some(Cue::AfterAlAttack);
            }
            Cue::AfterAlAttack => self.story.queued = Some(Cue::PinkExposed),
            Cue::PinkExposed => {
                self.pose_company(h, None);
                self.reload = self.snapshot().reunite();
                if self.reload.is_none() {
                    self.message("Handoff failed. Reload the office checkpoint.");
                }
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lift_and_ledger_follow_the_interrogation_not_the_kill_count() {
        let mut s = Story::default();
        assert!(!s.warehouse_valid(103));
        s.sewer.codes = true;
        assert!(s.warehouse_valid(103) && !s.warehouse_valid(104));
        assert_eq!(s.warehouse.entry(103), Some(Cue::WarehouseEntry));
        s.warehouse.entered = true;
        assert!(s.warehouse_valid(105) && s.sealed(103, 105).is_some());
        assert_eq!(s.toward(103, 105), Door(P(104)));
        s.warehouse.ledger = true;
        assert!(!s.warehouse_valid(105));
        s.warehouse.ledger = false;
        for (reply, expected, cue) in [(1, 20150, Cue::AlSneak), (2, 20050, Cue::AlSquat)] {
            s.warehouse.answer = reply;
            assert_eq!(s.warehouse.entry(105), Some(cue));
            assert_eq!(s.warehouse.reward(), 0);
            s.warehouse.exposed = true;
            assert!(s.warehouse_valid(105) && s.sealed(105, 103).is_none());
            assert_eq!(s.warehouse.reward(), expected);
            assert_eq!(s.warehouse_goal(105).1, Event(85));
            s.warehouse.ledger = true;
            assert_eq!(s.quest_object().unwrap().1, "Allesandro’s ledger");
            assert_eq!(s.warehouse.reward(), expected);
            s.warehouse.ledger = false;
            s.warehouse.exposed = false;
        }
    }
    #[test]
    fn committed_warehouse_powers_need_the_correct_actor() {
        let mut c = Campaign::default();
        assert!(!c.necromancer());
        c.party.lead = Person::Lily;
        assert!(!c.obfuscate());
        c.journey.vitae = Some(vitae::Vitae::christof(true));
        assert!(!c.obfuscate());
        c.party.lead = Person::Christof;
        assert!(!c.necromancer());
        c.journey.story.warehouse.exposed = true;
        assert!(c.necromancer());
        assert_eq!(c.has_dots(training::BONE), 3);
        c.party.lead = Person::Lily;
        assert!(!c.necromancer() && c.obfuscate());
        c.party.lead = Person::Wilhem;
        assert!(!c.necromancer() && !c.obfuscate());
        c.party.lead = Person::Samuel;
        assert!(c.obfuscate());
        c.journey.vitae = None;
        assert!(!c.obfuscate());
        for r in [Resident::Wraith, Resident::OldWraith] {
            assert_eq!(r.blood(), 0);
            assert!(r.fighter().mods.ignore_pain);
            assert!(!mortis::body(Kind::Resident(r)));
        }
    }

    #[test]
    fn the_mortis_tome_names_the_loot_that_comes_with_it() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut gained = 0;
        for seed in 1..=64 {
            let mut c = Campaign::default();
            c.loot_seed = seed;
            c.journey.room = P(104);
            let mut g = Gate::new(seed, c, None);
            g.units.push(Unit::new(1, 1, Kind::Christof, [0.; 3], 0));
            g.phase = Phase::Explore;
            let before = g.campaign.bag.clone();
            assert!(g.warehouse_visit(&h, 104, Event(309)));
            assert!(g.note.contains("Mortis"));
            let told = serde_json::to_string(&g.feed).unwrap();
            let new: Vec<_> = Item::ALL
                .iter()
                .filter(|&&i| g.campaign.bag.count(i) > before.count(i))
                .collect();
            for i in &new {
                assert!(told.contains(i.name()), "{} was added silently", i.name());
            }
            assert_eq!(told.contains("Recovered"), !new.is_empty());
            gained += new.len();
        }
        assert!(gained > 0);
    }
}
