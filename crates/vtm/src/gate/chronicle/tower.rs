//! Stephansdom. The room scripts make Luther a conversation and skylight puzzle.
//! Do not put Orsi, his escort or Luther in the hostile roster.
use super::*;
use vtm_game::rpg::dark_ages::Damage;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Tower {
    pub climb: u8,
    pub sunrise: bool,
    pub brake: bool,
    pub levers: u8,
    pub stones: u8,
    pub portraits: bool,
    pub shadows: bool,
    pub hunter: bool,
    pub met: bool,
    pub bound: bool,
    pub unlocked: bool,
    pub shutter: u8,
    pub remaining_ms: u32,
    pub glass: bool,
    pub dead: bool,
    pub captured: bool,
}

impl Tower {
    pub fn first_open(&self) -> bool {
        self.levers == 3
    }
    pub fn second_open(&self) -> bool {
        self.stones == 3
    }
    pub fn reward(&self) -> u32 {
        1000 * u32::from(self.sunrise) + 50 * u32::from(self.bound) + 1000 * u32::from(self.glass)
    }
    pub fn title(&self) -> &'static str {
        if self.dead {
            "The betrayal"
        } else if self.sunrise {
            "Luther Black"
        } else {
            "The clock tower"
        }
    }
    fn ascend(&mut self, successes: u8, botch: bool) -> bool {
        // Eleven metres between the two markers, three metres per success (DA 333).
        if botch {
            self.climb = self.climb.saturating_sub(1);
        }
        self.climb = self.climb.saturating_add(successes).min(4);
        self.climb == 4
    }
    fn toggle(&mut self, room: u8, k: usize) {
        // Params are script indices, not left-to-right screen order.
        match (room, k) {
            (43, 111..=113) if !self.first_open() => {
                self.levers = match k {
                    112 => 0,
                    113 => self.levers ^ 1,
                    _ => self.levers ^ 2,
                }
            }
            (44, 102..=106) if !self.second_open() => {
                self.stones = match k {
                    103 => self.stones ^ 1,
                    106 => self.stones ^ 2,
                    102 => self.stones ^ 4,
                    104 => self.stones ^ 8,
                    _ => 0,
                }
            }
            (45, 113 | 114) if self.unlocked && !self.glass => {
                self.shutter ^= if k == 113 { 1 } else { 2 };
                if self.shutter == 3 {
                    self.open_glass();
                } else {
                    self.remaining_ms = if self.shutter == 0 { 0 } else { 5000 };
                }
            }
            _ => (),
        }
    }
    fn open_glass(&mut self) {
        self.glass = true;
        self.shutter = 0;
        self.remaining_ms = 0;
    }
    fn tick(&mut self, dt: u32) -> bool {
        if self.remaining_ms == 0 {
            return false;
        }
        self.remaining_ms = self.remaining_ms.saturating_sub(dt);
        if self.remaining_ms == 0 {
            self.shutter = 0;
            true
        } else {
            false
        }
    }
    fn valid(&self) -> bool {
        self.climb <= 4
            && self.levers <= 3
            && self.stones < 16
            && self.shutter <= 2
            && self.remaining_ms <= 5000
            && (self.shutter == 0) == (self.remaining_ms == 0)
            && (!self.sunrise || self.climb == 4)
            && (self.sunrise || !self.brake && self.levers == 0)
            && (self.first_open() || self.stones == 0)
            && (self.second_open() || !self.met && !self.hunter && !self.shadows && !self.portraits)
            && (!self.bound || self.met)
            && (!self.unlocked || self.bound)
            && (self.shutter == 0 || self.unlocked && !self.glass)
            && (!self.glass || self.met && (!self.bound || self.unlocked))
            && (!self.met || self.bound || self.glass)
            && (!self.dead || self.glass)
            && (!self.captured || self.dead)
    }
}
impl Story {
    pub fn tower_valid(&self, i: u8) -> bool {
        let t = &self.tower;
        t.valid()
            && (self.vienna.mission || *t == Tower::default() && !matches!(i, 43..=45 | 57))
            && (!matches!(i, 43..=45) || t.climb == 4)
            && (i != 44 || t.first_open())
            && (i != 45 || t.second_open())
    }
    pub fn tower_goal(&self, i: u8) -> (&'static str, Visit) {
        let t = &self.tower;
        match i {
            41 => ("Enter the house below the roofs.", Door(P(57))),
            57 => ("Climb through the attic to the roof.", Passage(5)),
            43 if !t.brake => ("Stop the pendulum.", Event(110)),
            43 if !t.first_open() => (
                "Release both outside levers.",
                Event(if t.levers & 2 == 0 { 111 } else { 113 }),
            ),
            43 => ("Descend into Stephansdom.", Door(P(44))),
            44 if t.stones & 12 != 0 => ("Reset the stones with the fourth switch.", Event(105)),
            44 if !t.second_open() => (
                "Press stones II and V.",
                Event(if t.stones & 1 == 0 { 103 } else { 106 }),
            ),
            44 => ("Reach the nave.", Door(P(45))),
            45 if !t.met => ("Speak with Luther Black.", Event(116)),
            45 if t.dead => ("Return to the nave to confront Orsi.", Event(111)),
            45 if !t.unlocked => ("Use Luther’s key on the skylight door.", Event(107)),
            45 if t.shutter == 0 => ("Open both shutters within five seconds.", Event(113)),
            45 => (
                "Reach the other shutter.",
                Event(if t.shutter == 1 { 114 } else { 113 }),
            ),
            _ => (
                "Find the roof route in the Inner Stadt.",
                self.toward(i, 41),
            ),
        }
    }
}

impl Gate {
    pub(in crate::gate) fn tower_scene(&self, r: &mut Running) {
        let t = &self.campaign.journey.story.tower;
        match self.campaign.journey.room {
            P(43) => {
                if t.brake {
                    r.sim.move_to_frame(110, 1, 1000.);
                }
                for (key, mask) in [(113, 1), (111, 2)] {
                    if t.levers & mask != 0 {
                        r.sim.move_to_frame(key, 1, 1000.);
                    }
                }
            }
            P(44) => {
                for (k, bit) in [(103, 1), (106, 2), (102, 4), (104, 8)] {
                    if t.stones & bit != 0 {
                        r.sim.move_to_frame(k, 1, 1000.);
                    }
                }
            }
            P(45) => {
                for k in [109, 110, 117] {
                    r.gone[k] = !t.glass;
                }

                if t.glass {
                    for k in [115, 118] {
                        r.sim.move_to_frame(k, 1, 1000.);
                    }
                }
                if t.dead {
                    r.gone[116] = true;
                }
            }
            _ => (),
        }
    }
    pub(in crate::gate) fn start_clock(&mut self) {
        self.story.gear_ms = 1;
        self.opening_sound("churchbell_prague", [-543., 356., -141.], 0.13);
    }
    /// Turn the gear through its six steps. It also turns while it is shown.
    pub(in crate::gate) fn turn_gear(&mut self, h: &Handle, dt: u32) {
        if self.story.gear_ms == 0 {
            return;
        }
        let last = gear_turns(self.story.gear_ms);
        self.story.gear_ms = self.story.gear_ms.saturating_add(dt);
        let now = gear_turns(self.story.gear_ms);
        if now != last {
            self.move_gear(h, now);
        }
        if now >= 6 {
            self.story.gear_ms = 0;
        }
    }
    fn move_gear(&self, h: &Handle, step: u32) {
        h.run(|r, _| {
            let p = r.sim.things[114].pos;
            r.sim.rotate_about(114, step as i32, p, [0., 0., 60.], 1.5);
        });
    }
    pub(in crate::gate) fn tower_tick(&mut self, h: &Handle, dt: u32) {
        if self.phase != Phase::Explore || !self.world_runs() || self.cinematic() {
            return;
        }
        match self.campaign.journey.room {
            P(43) => self.turn_gear(h, dt),
            P(45)
                if self.campaign.journey.story.tower.captured
                    && self.story.threshold_ms == 0
                    && self.reload.is_none() =>
            {
                self.reload = Some(self.snapshot().enter(P(52), 1));
            }
            P(45) if self.campaign.journey.story.tower.tick(dt) => {
                h.run(|r, _| {
                    for k in [113, 114] {
                        r.sim.move_to_frame(k, 0, 50.);
                    }
                });
                let mut line = "Five seconds elapsed. Both shutters closed.".to_owned();
                // At half speed the way between them takes longer than that.
                if self.hero().f.mods.speed_divisor != 1 {
                    let who = self.hero().name();
                    line += &format!("   /   {who} carries too much to cross in time.");
                }
                self.message(line);
                self.save(false);
            }
            _ => (),
        }
    }
    fn climb_attic(&mut self, h: &Handle) {
        let f = self.profile(HERO);
        let diff = (6 + f.difficulty_penalty()).min(10);
        let roll = self.wp_roll(f.active(f.athletics), diff);
        let t = &mut self.campaign.journey.story.tower;
        let done = t.climb == 4 || t.ascend(roll.successes, roll.botch);
        let p = t.climb;
        self.record_test(
            HERO,
            "Climb",
            &roll,
            diff,
            dice::athletic(f),
            if done {
                "Reached the attic."
            } else {
                "Still climbing."
            },
        );
        if done {
            self.reload = Some(self.snapshot().enter(P(41), 5));
        } else {
            self.stop(h);
            self.trace_message(format!(
                "{}   /   Climb {} of 11 m   /   Try again",
                if roll.botch {
                    "Slipped"
                } else if roll.successes == 0 {
                    "No progress"
                } else {
                    "Dexterity + Athletics"
                },
                p * 3
            ));
            self.save(false);
        }
    }
    /// The roof opens above Luther, and he burns. True when the original's script shows it.
    pub(in crate::gate) fn dawn_breaks(&mut self, h: &Handle) -> bool {
        let shown = self.room_answers(h, "STE3_LutherGlass", ("triggered", "(IIIFFFFI)V"), 115);
        h.run(|r, _| {
            for k in [109, 110, 117] {
                r.gone[k] = false;
            }
            if !shown {
                for k in [115, 118] {
                    r.sim.move_to_frame(k, 1, 50.);
                }
            }
        });
        if shown {
            self.story.originals.then = Some(Then::Dawn);
        }
        shown
    }
    /// What remains when the light has done its work.
    pub(in crate::gate) fn luther_burns(&mut self, h: &Handle) {
        self.end_tower(h, Cue::LutherDawn, b"");
    }
    pub(super) fn tower_visit(&mut self, h: &Handle, n: u8, v: Visit) -> bool {
        let t = &mut self.campaign.journey.story.tower;
        match (n, v) {
            (41, Event(9)) => self.message("Barred   /   Use the house to reach the clock."),
            (57, Passage(5)) => self.climb_attic(h),
            (43, Event(110)) => {
                t.brake = true;
                h.run(|r, _| {
                    r.sim.move_to_frame(110, 1, 50.);
                });
                // The pendulum ends its swing and does not turn back again.
                self.set_switches();
                self.message("Pendulum stopped.");
                self.save(false);
            }
            (43, Event(k @ 111..=113))
            | (44, Event(k @ 102..=106))
            | (45, Event(k @ 113..=114)) => {
                if n == 45 && !t.unlocked {
                    self.message("Locked   /   Luther has the key.");
                    return true;
                }
                t.toggle(n, k);
                let (mask, keys): (u8, &[usize]) = match n {
                    43 => (t.levers, &[113, 111]),
                    44 => (t.stones, &[103, 106, 102, 104]),
                    _ => (t.shutter, &[113, 114]),
                };
                let open = match n {
                    43 => t.first_open(),
                    44 => t.second_open(),
                    _ => t.glass,
                };
                h.run(|r, _| {
                    for (idx, id) in keys.iter().enumerate() {
                        r.sim
                            .move_to_frame(*id, i32::from(mask & (1 << idx) != 0), 50.);
                    }
                });
                if open && n == 45 {
                    self.story.queued = Some(Cue::LutherDawn);
                }
                self.message(if open {
                    "Open"
                } else if mask == 0 {
                    "Reset"
                } else if n == 45 {
                    "Hurry   /   Five seconds"
                } else {
                    "Switch engaged"
                });
                self.save(false);
            }
            (45, Event(116)) if !t.dead => self.start_talk(
                h,
                if self.campaign.journey.story.tower.met {
                    Cue::LutherReturn
                } else {
                    Cue::MeetLuther
                },
            ),
            (45, Event(107)) if t.bound => {
                t.unlocked = true;
                self.open_handle(h, 107);
                self.message("Skylight door opened.");
                self.save(false);
            }
            (45, Event(107)) => {
                self.opening_sound("locked_large_02", self.hero().at, 0.3);
                self.message("Locked   /   Speak with Luther.");
            }
            (45, Event(111)) if t.dead => self.start_talk(h, Cue::Captured),
            (45, Event(111)) => self.message("Luther is above the nave."),
            _ => return false,
        }
        true
    }
    pub(in crate::gate) fn tower_region(&mut self, h: &Handle) -> bool {
        let P(n @ 43..=45) = self.campaign.journey.room else {
            return false;
        };
        if self.phase != Phase::Explore || self.cinematic() {
            return false;
        }
        let at = self.hero().at;
        let t = &self.campaign.journey.story.tower;
        let near = |p| distance(at, p) < 158.;
        if n == 45 {
            let cue = if !t.hunter && near([-1392., -688., -352.]) {
                Cue::DarkHunter
            } else if !t.portraits && near([-608., -160., 0.]) {
                Cue::Portraits
            } else if !t.met && near([480., -396., 512.]) {
                Cue::MeetLuther
            } else if t.dead && !t.captured && near([-216., 464., 0.]) {
                Cue::Captured
            } else {
                return false;
            };
            self.stop(h);
            self.story.queued = Some(cue);
            return true;
        }
        let lights: &[(usize, Pos)] = match n {
            43 => &[
                (60, [1767., 1608., -544.]),
                (61, [1992., 2016., -544.]),
                (62, [420., 1824., -544.]),
                (63, [32., 2032., -544.]),
                (64, [32., 1664., -600.]),
                (65, [816., 1568., -544.]),
                (66, [832., 1888., -544.]),
                (67, [48., 2304., -800.]),
                (68, [1120., 996., -480.]),
                (69, [1648., 2232., -544.]),
                (70, [2344., 2232., -544.]),
                (71, [-420., 1724., -800.]),
                (72, [-196., 1724., -800.]),
                (73, [-964., 1936., -800.]),
                (74, [-1244., 2048., -800.]),
                (75, [1592., 2732., -992.]),
            ],
            44 => &[
                (40, [188., -1812., -580.]),
                (41, [-296., -1808., -484.]),
                (42, [-296., -2016., -444.]),
                (43, [-276., -2600., -360.]),
                (49, [1320., -2472., -872.]),
                (72, [1912., -2472., -872.]),
            ],
            _ => &[],
        };
        let pendulum = n == 43 && !t.brake && near([-368., 696., -832.]);
        let zone = if pendulum {
            Some(123)
        } else {
            lights
                .iter()
                .find(|(_, p)| distance(*p, at) < 77.)
                .map(|e| e.0)
        };
        if zone == self.story.hazard {
            return false;
        }
        self.story.hazard = zone;
        if zone.is_none() {
            return false;
        }
        let f = self.profile(HERO);
        if !f.vampire && !pendulum {
            return false;
        }
        // A passing slice of window light exposes one small area, DA p. 360.
        let (label, dice, difficulty, kind) = if pendulum {
            (
                "Pendulum",
                f.soak(Damage::Lethal, 0, false),
                6,
                Damage::Lethal,
            )
        } else {
            ("Window light", f.fortitude, 7, Damage::Aggravated)
        };
        let roll = Roll::test(dice, difficulty, false, false, false, &mut || self.die());
        if roll.successes == 0 {
            self.units[0].f.injure(kind, f.boxes(1));
        }
        self.hazard(
            label,
            kind,
            None,
            (&roll, difficulty),
            f,
            if roll.successes > 0 { 0 } else { f.boxes(1) },
        );
        self.trace_message(format!(
            "{label}   /   Soak {dice}d vs {difficulty}   /   {}",
            if roll.successes > 0 {
                "Safe"
            } else if pendulum {
                "1 lethal"
            } else {
                "1 aggravated"
            }
        ));
        self.refresh(h);
        self.felled(h)
    }
    pub(super) fn end_tower(&mut self, h: &Handle, cue: Cue, branch: &[u8]) -> bool {
        let t = &mut self.campaign.journey.story.tower;
        match cue {
            Cue::DarkHunter => t.hunter = true,
            Cue::Shadows => t.shadows = true,
            Cue::Portraits => t.portraits = true,
            Cue::LutherReturn => (),
            Cue::MeetLuther if !t.met => {
                t.met = true;
                t.bound = branch == b"ev_bind";
                if t.bound {
                    self.log("Skylight key".into());
                } else {
                    t.open_glass();
                    self.weigh(Person::Christof, humanity::Cause::Luther);
                    self.story.queued = Some(Cue::LutherDawn);
                }
            }
            Cue::LutherDawn if t.glass && !t.dead => {
                t.dead = true;
                if let Some(site) = self.sites.iter_mut().find(|s| s.key == 116) {
                    site.used = true;
                }
                h.run(|r, _| {
                    r.discard_thing(116);
                });
                self.log("Luther met the dawn".into());
            }
            Cue::Captured if t.dead && !t.captured => {
                t.captured = true;
                self.log("Betrayed by Orsi".into());
            }
            _ => return false,
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        true
    }
}
/// How often the great gear has begun to turn. A turn takes a second and a half, and the next one
/// begins two seconds after it.
fn gear_turns(ms: u32) -> u32 {
    ms.checked_sub(2_000)
        .map_or(0, |ms| (ms / 3_500 + 1).min(6))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_gear_turns_six_times_while_the_picture_stands() {
        let turns = [0, 1_999, 2_000, 5_499, 5_500, 19_499, 19_500, 90_000].map(gear_turns);
        assert_eq!(turns, [0, 0, 1, 1, 2, 5, 6, 6]);
    }
    #[test]
    fn tower_devices_use_scene_order_and_reset_on_time() {
        let mut t = Tower::default();
        assert!(!t.ascend(0, false));
        assert!(!t.ascend(2, false));
        assert!(!t.ascend(0, true));
        assert_eq!(t.climb, 1);
        assert!(t.ascend(3, false));
        t.sunrise = true;
        t.toggle(43, 111);
        t.toggle(43, 112);
        t.toggle(43, 113);
        assert!(!t.first_open());
        t.toggle(43, 111);
        assert!(t.first_open());
        t.toggle(44, 102);
        t.toggle(44, 106);
        t.toggle(44, 103);
        assert!(!t.second_open());
        t.toggle(44, 105);
        assert_eq!(t.stones, 0);
        t.toggle(44, 106);
        t.toggle(44, 103);
        assert!(t.second_open());
        t.toggle(45, 113);
        assert_eq!(t.shutter, 0);
        t.met = true;
        t.bound = true;
        t.unlocked = true;
        t.toggle(45, 113);
        assert!(!t.tick(4999));
        assert!(t.tick(1));
        t.toggle(45, 114);
        assert!(!t.glass);
        t.toggle(45, 113);
        assert!(t.glass && t.valid());
        assert_eq!(t.reward(), 2050);
        t.bound = false;
        assert!(!t.valid());
    }
    #[test]
    fn the_pendulum_is_soaked_with_the_dice_the_sheet_shows() {
        use vtm_game::rpg::dark_ages::Edge;
        let mut seen = [false; 2];
        for rounds in 0..5 {
            let h = Handle(crate::live::Live::new(Default::default()));
            let mut c = Campaign::default();
            c.journey.room = P(43);
            c.rounds = rounds;
            let mut g = Gate::new(47, c, None);
            let mut hero = Unit::new(1, 1, Kind::Christof, [-368., 696., -832.], 0);
            hero.f = Gate::equipped_fighter(&g.campaign, 0);
            hero.f.armor = 2;
            g.units = vec![hero];
            let soak = |g: &Gate| g.profile(HERO).soak(Damage::Lethal, 0, false);
            let plain = soak(&g);
            g.units[HERO].f.mods.kit.add(Edge::Heavy, 2);
            let shown = soak(&g);
            g.tower_region(&h);
            assert!(
                g.note.contains(&format!("Soak {shown}d")),
                "After round {rounds}: {shown} dice shown, {}",
                g.note
            );
            seen[usize::from(shown > plain)] = true;
        }
        assert_eq!(seen, [true; 2]);
    }
    #[test]
    fn tower_guards_are_ghouls_and_shadows_are_not_blood_sources() {
        for g in [
            Resident::SwordGhoul,
            Resident::GreatGhoul,
            Resident::AxeGhoul,
            Resident::BowGhoul,
        ] {
            let f = g.fighter();
            assert!(f.ghoul && !f.vampire);
            assert_eq!(g.blood(), 1);
            assert_eq!(f.potence, 1);
            assert_eq!(f.soak(Damage::Lethal, 0, false), f.stamina);
        }
        assert_eq!(Resident::DarkHunter.blood(), 0);
        assert!(!mortis::body(Kind::Resident(Resident::DarkHunter)));
        assert_eq!(
            [population(43), population(44), population(45)],
            [19, 31, 20]
        );
    }
}

#[test]
fn an_overloaded_leader_learns_why_the_shutters_closed() {
    let mut seen = [false; 2];
    for mails in 0..=8 {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut c = Campaign::default();
        c.journey.room = P(45);
        c.bag.add(Item::Mail, mails);
        let t = &mut c.journey.story.tower;
        (t.met, t.bound, t.unlocked) = (true, true, true);
        t.toggle(45, 113);
        // Ten kilos over the limit halve the pace.
        let slow = c.bag.weight_tenths() >= c.capacity() + 100;
        let mut g = Gate::new(47, c, None);
        let mut hero = Unit::new(1, 1, Kind::Christof, [0.; 3], 0);
        hero.f = Gate::equipped_fighter(&g.campaign, 0);
        g.units = vec![hero];
        (g.phase, g.panel) = (Phase::Explore, Panel::World);
        g.tower_tick(&h, 4999);
        assert_eq!(g.campaign.journey.story.tower.shutter, 1);
        g.tower_tick(&h, 1);
        assert_eq!(g.campaign.journey.story.tower.shutter, 0);
        assert!(
            g.note
                .starts_with("Five seconds elapsed. Both shutters closed.")
        );
        let told = g
            .note
            .ends_with("Christof carries too much to cross in time.");
        assert_eq!(told, slow, "{mails} coats of mail: {}", g.note);
        seen[usize::from(slow)] = true;
    }
    assert_eq!(seen, [true; 2]);
}
