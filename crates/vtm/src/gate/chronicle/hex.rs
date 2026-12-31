//! The three shard pickups and the three inlays have independent flags in HHX1.
//! Only the awakened gargoyle and challenged elder enter the combat roster.
use super::*;

/// The company comes out of a portal.
const PORTAL: i32 = flags::VIENNA + 310;
const ETRIUS: usize = 63;
const WINGS: [(u8, usize, usize, u8); 3] =
    [(60, 156, 159, 1), (62, 296, 315, 2), (61, 311, 339, 4)];
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Hex {
    pub met: bool,
    pub accepted: bool,
    pub arrived: bool,
    pub seal: bool,
    pub found: u8,
    pub inlaid: u8,
    pub virstania: bool,
    pub gargoyles: bool,
    pub labs: bool,
    pub library: bool,
    pub chamber: bool,
    pub erik: Option<Box<party::Partner>>,
    pub reclaimed: bool,
    pub duel: bool,
    pub fled: bool,
    pub journal: bool,
    pub reported: bool,
    pub tome: bool,
}
impl Hex {
    pub fn reward(&self) -> u32 {
        150 * u32::from(self.accepted)
            + 3000 * u32::from(self.journal)
            + 50 * u32::from(self.duel)
            + [self.seal, self.gargoyles, self.labs, self.library]
                .into_iter()
                .filter(|v| *v)
                .count() as u32
                * 25
    }
    pub fn open(&self) -> bool {
        self.inlaid == 7
    }
    pub fn hidden(&self, i: u8, k: usize) -> bool {
        match (i, k) {
            (47, 35) => !self.reported || self.tome,
            (59, 54) => self.chamber,
            (59, 55) => self.erik.is_none() || self.reclaimed,
            (59, 56) => !self.fled || self.journal,
            _ => WINGS
                .iter()
                .any(|&(n, item, _, bit)| n == i && item == k && self.found & bit != 0),
        }
    }
    pub fn title(&self) -> &'static str {
        if self.reported {
            "Return to Prague"
        } else if self.journal {
            "Bring the journal to Orvus"
        } else if self.open() {
            "Etrius’s journal"
        } else if self.accepted {
            "The Arcanulum"
        } else {
            "The Order of Hermes"
        }
    }
}
impl Story {
    pub fn hex_valid(&self, i: u8) -> bool {
        let a = &self.hex;
        let inside = (59..=62).contains(&i);
        if !a.accepted {
            return !inside
                && (i != 47 || self.departure.ready)
                && *a
                    == Hex {
                        met: a.met,
                        ..Hex::default()
                    }
                && !(59..=62).any(|n| self.floors.contains_key(&n));
        }
        let dead = &self.floor(59).defeated;
        a.met
            && self.prison.escaped
            && self.prison.amulet
            && (a.arrived || i == 59 || !inside)
            && (a.arrived
                || *a
                    == Hex {
                        met: true,
                        accepted: true,
                        ..Hex::default()
                    })
            && a.found & !7 == 0
            && a.inlaid & !a.found == 0
            && (!a.chamber || a.open() && self.chantry.erik)
            && (a.erik.is_none() || a.chamber)
            && (!a.reclaimed || a.erik.is_some())
            && (!a.duel || a.erik.is_some() && dead.contains(&53))
            && (!a.fled || a.duel && dead.contains(&63))
            && (!a.journal || a.fled)
            && (!a.reported || a.journal)
            && (!a.tome || a.reported)
    }
    pub fn hex_entry(&self, i: u8) -> Option<Cue> {
        let a = &self.hex;
        let dead = &self.floor(59).defeated;
        match i {
            47 if self.prison.escaped && a.met && !a.accepted => Some(Cue::OrvusAmulet),
            59 if !a.arrived => Some(Cue::HexDoor),
            59 if a.chamber && a.erik.is_none() => Some(Cue::EtriusFirst),
            59 if dead.contains(&53) && !a.duel => Some(Cue::EtriusNext),
            59 if dead.contains(&63) && !a.fled => Some(Cue::EtriusEnd),
            60 if !a.gargoyles && !a.chamber && self.floor(60).defeated.contains(&158) => {
                Some(Cue::Gargoyles)
            }
            _ => None,
        }
    }
    pub fn hex_goal(&self, i: u8) -> (&'static str, Visit) {
        let a = &self.hex;
        if !a.accepted || a.journal && !a.reported {
            return (
                if a.journal {
                    "Show Orvus the journal."
                } else {
                    "Bring the amulet to Orvus."
                },
                if i == 47 {
                    Event(37)
                } else {
                    self.toward(i, 47)
                },
            );
        }
        if a.reported {
            return (
                "Return to Prague.",
                if i == 47 {
                    Door(P(46))
                } else {
                    self.toward(i, 40)
                },
            );
        }
        for (n, item, portal, bit) in WINGS {
            if n == i {
                return if a.found & bit == 0 {
                    ("Find the shard.", Event(item))
                } else {
                    ("Return to the Arcanulum.", Event(portal))
                };
            }
        }
        if i != 59 {
            return ("Reach Haus de Hexe.", self.toward(i, 59));
        }
        if a.fled {
            ("Take Etrius’s journal.", Event(56))
        } else if a.chamber {
            (
                if a.duel {
                    "Confront Etrius."
                } else {
                    "Face the gargoyle."
                },
                Event(54),
            )
        } else if a.open() {
            ("Enter the upper chamber.", Event(54))
        } else if a.found != a.inlaid {
            ("Fit the shards.", Event(58))
        } else if a.found & 1 == 0 {
            ("Find the diamond shard in the gargoyle hall.", Door(P(60)))
        } else if a.found & 2 == 0 {
            ("Find the triangle shard in the library.", Door(P(62)))
        } else {
            ("Find the square shard in the laboratory.", Door(P(61)))
        }
    }
}
impl Campaign {
    fn part_with_erik(&mut self) -> bool {
        if self.journey.story.hex.erik.is_some() || !self.party.has(Person::Erik) {
            return false;
        }
        self.reset_formation();
        let Some(k) = self
            .party
            .others
            .iter()
            .position(|m| m.person == Person::Erik)
        else {
            return false;
        };
        let e = self.party.others.remove(k);
        self.journey.story.hex.erik = Some(Box::new(e));
        true
    }
    fn recover_gear(&mut self) -> bool {
        let a = &mut self.journey.story.hex;
        let Some(e) = a.erik.as_ref().filter(|_| !a.reclaimed) else {
            return false;
        };
        if Item::ALL.iter().any(|&item| {
            self.bag
                .count(item)
                .checked_add(e.bag.count(item))
                .is_none()
        }) {
            return false;
        }
        for &item in Item::ALL {
            self.bag.add(item, e.bag.count(item));
            self.bag
                .pieces
                .copy_from(&e.bag.pieces, item, e.bag.count(item));
        }
        a.reclaimed = true;
        true
    }
}
/// While Erik fights the company as a gargoyle, Etrius looks on from the back of his chamber.
fn etrius_watches(r: &mut Running) {
    let Some(at) = r.sim.things[ETRIUS].track.get(1).map(|f| f.pos) else {
        return;
    };
    world::place(r, ETRIUS, at.map(|v| v as f32));
    r.sim.set_collide_type(ETRIUS, 0);
}

impl Gate {
    pub(in crate::gate) fn hex_scene(&self, r: &mut Running) {
        let s = &self.campaign.journey.story;
        let a = &s.hex;
        match self.campaign.journey.room {
            P(47) => r.gone[35] = a.hidden(47, 35),
            P(59) => {
                // The upper door melts away before it is gone.
                r.gone[52] = a.open() && !self.story.originals.shows();
                r.gone[56] = !a.fled || a.journal;
                r.gone[63] = !a.chamber || a.fled;
                for (j, (_, _, _, bit)) in WINGS.iter().enumerate() {
                    r.gone[59 + j] = a.inlaid & bit == 0;
                }
                if self.etrius_waits() {
                    etrius_watches(r);
                }
            }
            P(i @ 60..=62) => {
                for (n, k, _, _) in WINGS {
                    if i == n {
                        r.gone[k] = a.hidden(i, k);
                    }
                }
            }
            _ => (),
        }
    }
    fn etrius_waits(&self) -> bool {
        let a = &self.campaign.journey.story.hex;
        let dead = &self.campaign.journey.story.floor(59).defeated;
        self.campaign.journey.room == P(59) && a.erik.is_some() && !a.duel && !dead.contains(&53)
    }
    /// Half of Etrius is not there while Erik fights for him.
    pub(in crate::gate) fn etrius_fades(&self, h: &Handle) {
        if self.etrius_waits()
            && let Some(id) = h.run(|r, _| r.guid(ETRIUS))
        {
            vtm_game::services::thing::RenderModel::set_alpha(h, id, 0.6, 0.);
        }
    }
    pub(in crate::gate) fn finish_change(&mut self) {
        let mut next = self.snapshot();
        if next.part_with_erik() {
            self.reload = Some(next.enter(P(59), 11));
        }
    }
    fn enter_chamber(&mut self, h: &Handle) {
        if !self.campaign.journey.story.hex.open() || self.campaign.journey.story.hex.chamber {
            return;
        }
        self.stop(h);
        let mut next = self.snapshot();
        next.journey.story.hex.chamber = true;
        self.reload = Some(next.enter(P(59), 11));
    }
    pub(in crate::gate) fn hex_region(&mut self, h: &Handle) -> bool {
        if self.phase != Phase::Explore || self.cinematic() || self.reload.is_some() {
            return false;
        }
        self.leave_portal();
        let a = &self.campaign.journey.story.hex;
        let near = |p| distance(self.hero().at, p) < 200.;
        let cue = match self.campaign.journey.room {
            P(59) if !a.seal && !a.open() && near([-96., -592., 512.]) => Cue::Arcanulum,
            P(59)
                if a.open()
                    && !a.chamber
                    && (near([-96., -592., 512.]) || near([-96., -280., 512.])) =>
            {
                self.enter_chamber(h);
                return true;
            }
            P(60) if !a.virstania && near([-3216., 28., -412.]) => Cue::Virstania,
            P(61) if !a.labs && near([160., 328., -352.]) => Cue::HexLabs,
            P(62) if !a.library && near([-988., 1256., 24.]) => Cue::HexLibrary,
            _ => return false,
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    /// The shards go into the floor. With the last of them the upper door melts away.
    fn inlay(&mut self, h: &Handle) {
        let shown = self.room_answers(h, "HHX1_23_1", CLICKED, 58);
        let a = &mut self.campaign.journey.story.hex;
        a.inlaid = a.found;
        let open = a.open();
        self.map.faces[224].locked = !open;
        h.run(|r, _| self.hex_scene(r));
        if shown {
            self.story.originals.then = Some(Then::Hex);
        }
        self.opening_sound("teleport_03", self.hero().at, 0.22);
        self.story.seal_ms = 0;
        self.note = self.campaign.objective().into();
        self.save(false);
    }
    /// The portal of a wing hums for a moment before it takes the company back.
    fn take_portal(&mut self, h: &Handle, i: u8, key: usize) {
        self.campaign.journey.story.marks.insert(PORTAL);
        let class = format!("HHX{}_23_1", i - 58);
        let back = Then::Enter(P(59), 10);
        if self.room_answers(h, &class, ("entered", "(III)V"), key) {
            self.story.originals.then = Some(back);
        } else {
            self.opening_sound("teleport_02", self.hero().at, 0.22);
            self.reload = Some(self.snapshot().enter(P(59), 10));
        }
    }
    /// The portal is heard once more where the company comes out.
    fn leave_portal(&mut self) {
        let story = &mut self.campaign.journey.story;
        if self.campaign.journey.room == P(59) && story.marks.remove(&PORTAL) {
            self.opening_sound("teleport_04", self.hero().at, 0.22);
        }
    }
    fn fail_seal(&mut self) {
        self.story.seal_ms = 880;
        self.opening_sound("locked_large_02", self.hero().at, 0.15);
        self.message("Sealed");
    }
    pub(super) fn hex_take(&mut self, h: &Handle, key: usize) {
        if let Some(t) = self.sites.iter_mut().find(|t| t.key == key) {
            t.used = true;
        }
        h.run(|r, _| {
            r.gone[key] = true;
        });
        self.note = self.campaign.objective().into();
        self.save(false);
    }
    pub(super) fn hex_visit(&mut self, h: &Handle, i: u8, v: Visit) -> bool {
        let s = &self.campaign.journey.story;
        let a = &s.hex;
        match (i, v) {
            (47, Event(37)) if !a.met => self.start_talk(h, Cue::OrvusFirst),
            (47, Event(37)) if !a.accepted && s.prison.escaped && s.prison.amulet => {
                self.start_talk(h, Cue::OrvusAmulet)
            }
            (47, Event(37)) if a.journal && !a.reported => self.start_talk(h, Cue::ReturnJournal),
            (47, Event(37)) => self.story.shop = Some(Unorna),
            (47, Event(35)) if !a.hidden(47, 35) => {
                self.campaign.journey.story.hex.tome = true;
                self.blood_bar();
                self.log("Christof learned Candle from Lure of Flames.".into());
                self.hex_take(h, 35);
            }
            (58, Door(P(59))) if !a.accepted => self.fail_seal(),
            (58, Door(P(59))) => return self.haus_gate_opens(h),
            (59, Event(54)) if !a.open() && !a.seal => self.start_talk(h, Cue::Arcanulum),
            (59, Event(54)) if !a.open() => self.fail_seal(),
            (59, Event(54)) => self.enter_chamber(h),
            (59, Event(58)) if a.found == a.inlaid => {
                if a.open() {
                    self.message("Upper seal open")
                } else {
                    self.fail_seal()
                }
            }
            (59, Event(58)) => self.inlay(h),
            (59, Event(55)) if a.erik.is_some() && !a.reclaimed => {
                let found: Vec<_> = a
                    .erik
                    .iter()
                    .flat_map(|e| Item::ALL.iter().map(move |&i| (i, e.bag.count(i))))
                    .filter(|&(_, n)| n > 0)
                    .map(|(i, n)| i.counted(n))
                    .collect();
                if self.campaign.recover_gear() {
                    let mut line = "Recovered / Erik’s things".to_owned();
                    if !found.is_empty() {
                        line = format!("{line} / {}", found.join(", "));
                    }
                    self.log(line);
                    self.hex_take(h, 55);
                } else {
                    self.message("The bag is full");
                }
            }
            (59, Event(56)) if a.fled && !a.journal => {
                self.campaign.journey.story.hex.journal = true;
                self.hex_take(h, 56);
                self.log("Etrius’s journal".into());
            }
            (60..=62, Event(k)) => {
                let Some((_, item, _, bit)) = WINGS
                    .into_iter()
                    .find(|&(n, item, portal, _)| i == n && [item, portal].contains(&k))
                else {
                    return false;
                };
                if k == item {
                    if a.found & bit == 0 {
                        self.campaign.journey.story.hex.found |= bit;
                        self.opening_sound("teleport_03", self.hero().at, 0.23);
                        self.hex_take(h, item);
                    }
                } else {
                    self.take_portal(h, i, k);
                }
            }
            _ => return false,
        }
        true
    }
    pub(super) fn end_hex(&mut self, h: &Handle, cue: Cue) -> bool {
        let s = &mut self.campaign.journey.story;
        let a = &mut s.hex;
        match cue {
            Cue::OrvusFirst => {
                a.met = true;
                if s.prison.escaped && s.prison.amulet {
                    self.story.queued = Some(Cue::OrvusAmulet);
                }
            }
            Cue::OrvusAmulet if s.prison.escaped && s.prison.amulet => a.accepted = true,
            Cue::ReturnJournal if a.journal => {
                a.reported = true;
                self.reload = Some(self.snapshot());
                return true;
            }
            Cue::HexDoor => a.arrived = true,
            Cue::Arcanulum => a.seal = true,
            Cue::HexLabs => a.labs = true,
            Cue::HexLibrary => a.library = true,
            Cue::Gargoyles => a.gargoyles = true,
            Cue::Virstania => a.virstania = true,
            Cue::EtriusFirst if a.chamber => {
                if self.story.originals.staged {
                    self.finish_change();
                } else {
                    self.story.change_ms = 1;
                }
                return true;
            }
            Cue::EtriusNext if a.erik.is_some() => {
                a.duel = true;
                self.reload = Some(self.snapshot().enter(P(59), 11));
                return true;
            }
            Cue::EtriusEnd if a.duel => {
                a.fled = true;
                self.reload = Some(self.snapshot());
                return true;
            }
            _ => return false,
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        if self.story.queued.is_none()
            && matches!(
                cue,
                Cue::HexDoor | Cue::Virstania | Cue::HexLabs | Cue::HexLibrary | Cue::Gargoyles
            )
        {
            if let Some((target, kind)) = self.story.opener.take() {
                self.open_attack(h, target, kind);
            } else {
                self.detect(h);
            }
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inlays_and_journal_need_independent_proof() {
        let mut s = Story::default();
        assert!(s.sealed(58, 59).is_some());
        s.hex.met = true;
        s.hex.accepted = true;
        s.prison.escaped = true;
        assert!(!s.hex_valid(59));
        s.prison.amulet = true;
        assert!(s.hex_valid(59) && s.sealed(58, 59).is_none());
        s.hex.arrived = true;
        for found in 0..8 {
            for inlaid in 0..8 {
                s.hex.found = found;
                s.hex.inlaid = inlaid;
                assert_eq!(s.hex_valid(59), inlaid & !found == 0);
                assert_eq!(s.hex.open(), inlaid == 7);
            }
        }
        assert!(s.resident(59, 63).is_none() && s.resident(59, 53).is_none());
        s.hex.journal = true;
        assert!(!s.hex_valid(59));
        s.hex.fled = true;
        assert!(!s.hex_valid(59));
        s.hex.duel = true;
        assert!(!s.hex_valid(59));
    }
    #[test]
    fn transformation_preserves_owners_and_recovery_only_issues_one_pack() {
        let mut c = Campaign::default();
        c.journey.story.chantry.erik = true;
        c.journey.vitae = Some(vitae::Vitae {
            instructed: true,
            ..vitae::Vitae::christof(true)
        });
        c.recruit_wilhem();
        c.recruit_erik();
        let before = c.bag.clone();
        let mut c = c.sheet(c.party.index(Person::Erik).unwrap());
        c.bag.add(Item::Ainkurn, 1);
        c.willpower = 1;
        c.wounds = 2;
        assert!(c.part_with_erik());
        assert_eq!(c.party.lead, Person::Christof);
        assert!(c.party.valid(&c));
        assert_eq!(c.bag, before);
        let gear = c.journey.story.hex.erik.clone().unwrap();
        assert_eq!((gear.wounds, gear.willpower), (2, 1));
        c.recruit_erik();
        assert!(!c.party.has(Person::Erik) && !c.part_with_erik());
        assert!(c.recover_gear());
        assert!(!c.recover_gear());
        for &k in Item::ALL {
            assert_eq!(c.bag.count(k), before.count(k) + gear.bag.count(k));
        }
        assert_eq!(c.journey.story.hex.erik, Some(gear));
    }
    #[test]
    fn eriks_things_are_named_when_you_take_them() {
        for empty in [false, true] {
            let h = Handle(crate::live::Live::new(Default::default()));
            let mut c = Campaign::default();
            c.journey.story.chantry.erik = true;
            c.journey.vitae = Some(vitae::Vitae {
                instructed: true,
                ..vitae::Vitae::christof(true)
            });
            c.recruit_wilhem();
            c.recruit_erik();
            assert!(c.part_with_erik());
            let bag = &mut c.journey.story.hex.erik.as_mut().unwrap().bag;
            if empty {
                *bag = inventory::Bag::empty();
            } else {
                bag.add(Item::Major, 3);
            }
            c.journey.room = P(59);
            let mut g = Gate::new(1, c, None);
            g.units.push(Unit::new(1, 1, Kind::Christof, [0.; 3], 0));
            g.phase = Phase::Explore;
            let before = g.campaign.bag.clone();
            assert!(g.hex_visit(&h, 59, Event(55)));
            assert!(g.campaign.journey.story.hex.reclaimed);
            let told = g.history.iter().find(|l| l.contains("Erik"));
            let told = told.expect("nothing was said");
            let gained: Vec<_> = Item::ALL
                .iter()
                .map(|&i| (i, g.campaign.bag.count(i) - before.count(i)))
                .filter(|&(_, n)| n > 0)
                .collect();
            if empty {
                assert!(gained.is_empty());
                assert_eq!(told, "Recovered / Erik’s things");
            } else {
                assert!(gained.len() > 1 && gained.contains(&(Item::Major, 3)));
                assert!(told.starts_with("Recovered / Erik’s things / "));
                for (i, n) in gained {
                    assert!(told.contains(&i.counted(n)), "{} was not named", i.name());
                }
            }
        }
    }
    #[test]
    fn no_partial_transfer_on_stack_overflow() {
        let mut c = Campaign::default();
        c.journey.story.chantry.erik = true;
        c.recruit_erik();
        c.bag.add(Item::Hammer, u16::MAX);
        assert!(c.part_with_erik());
        let unchanged = c.clone();
        assert!(!c.recover_gear());
        assert_eq!(c, unchanged);
    }
}
