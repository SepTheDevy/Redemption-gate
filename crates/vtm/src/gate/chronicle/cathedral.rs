//! FLS1_Main, FLS2_Libussa and FLS2_MeetVuk. The pit is a scripted fall,
//! never a two-way stair. The only exit from FLS3 goes to entrance 2 of FLS1.
use super::*;
#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Cathedral {
    pub midnight: bool,
    pub libussa: bool, // 500
    pub threshold: bool,
    pub duel: bool, // 501
    pub fell: bool,
    pub help: bool,   // 502
    pub zulo: bool,   // 503
    pub wall: bool,   // 506
    pub memories: u8, // one bit per distinct face. 507 opens the iris.
    pub ending: Option<Ending>,
}

impl Story {
    pub fn iris_open(&self) -> bool {
        self.floor(106).defeated.contains(&116)
    }
    pub fn cathedral_valid(&self, n: u8) -> bool {
        let t = &self.cathedral;
        let allowed = |k| match k {
            106 => t.midnight,
            107 => self.iris_open(),
            108 => t.fell,
            _ => true,
        };
        let dead = self.floor(107).defeated.contains(&96);
        allowed(n)
            && self.floors.keys().copied().all(allowed)
            && (self.factory.answer != 0 || *t == Cathedral::default())
            && (!(t.threshold || t.libussa) || self.iris_open())
            && (!t.duel || t.threshold)
            && (!dead || t.duel)
            && (!t.fell || dead)
            && (!t.wall || t.fell)
            && (t.memories == 0 || t.wall)
            && (!t.help || t.memories == u8::MAX)
            && match t.ending {
                Some(Ending::Redemption) => {
                    t.zulo && self.floor(106).defeated.contains(&117) && n == 106
                }
                Some(Ending::Servitude) => t.threshold && !t.duel && n == 107,
                Some(Ending::Diablerie) => t.threshold && (!t.duel || dead) && n == 107,
                None => true,
            }
            && (!t.zulo || t.help)
            && (!t.duel
                || if t.help {
                    matches!(n, 108 | 106) && (!t.zulo || n == 106)
                } else if t.fell {
                    n == 108
                } else {
                    n == 107
                })
    }
    pub fn cathedral_marker(&self, n: u8, k: usize) -> bool {
        let t = &self.cathedral;
        match (n, k) {
            (106, 129) => t.help && !t.zulo,
            (107, 97) => !t.libussa && !t.duel,
            (107, 95) => !t.duel,
            (108, 21) => !t.wall,
            (108, 33) => t.memories == u8::MAX && !t.help,
            (108, k) if face(k).is_some() => t.wall_key(k),
            _ => true,
        }
    }
    pub fn cathedral_goal(&self, n: u8) -> (&'static str, Visit) {
        match n {
            106 if self.cathedral.help => ("Face Vukodlak.", Event(129)),
            106 if !self.iris_open() => ("Slay the Vozhd to open the iris.", Door(P(107))),
            106 => ("Descend through the open iris.", Door(P(107))),
            107 if self.cathedral.duel => ("Defeat Vukodlak.", Event(95)),
            107 if self.cathedral.threshold => {
                ("Finale saved. Confront Vukodlak when ready.", Event(95))
            }
            107 => ("Reach the chamber for a protected save.", Event(95)),
            108 if self.cathedral.help => {
                ("Return to the Cathedral through the heart.", Door(P(106)))
            }
            108 if !self.cathedral.wall => ("Find the Wall of Memory.", Event(21)),
            108 if self.cathedral.memories != u8::MAX => (
                "Listen to the eight voices.",
                Event(self.cathedral.memory_key().unwrap()),
            ),
            _ => ("Find Libussa.", Event(33)),
        }
    }
}
impl Gate {
    pub(in crate::gate) fn cathedral_target(&self) -> Option<(Action, Pos, &'static str)> {
        let j = &self.campaign.journey;
        let P(n) = j.room else {
            return None;
        };
        let t = &j.story.cathedral;
        let boss = match n {
            106 if t.zulo => Some((117, "Vukodlak")),
            106 if !j.story.iris_open() => Some((116, "Vozhd")),
            107 if t.duel => Some((96, "Vukodlak")),
            _ => None,
        };
        if let Some((key, name)) = boss {
            return self
                .units
                .iter()
                .enumerate()
                .skip(self.team())
                .find(|(_, u)| u.alive() && u.key == key)
                .map(|(i, u)| (Action::Target(i), u.at, name));
        }
        let (_, v) = j.story.cathedral_goal(n);
        self.sites
            .iter()
            .enumerate()
            .find(|(_, s)| s.kind == SiteKind::Prague(v) && !s.used)
            .map(|(i, s)| (Action::Site(i), s.at, s.name))
    }
    pub(in crate::gate) fn cathedral_scene(&self, r: &mut Running) {
        let j = &self.campaign.journey;
        let t = &j.story.cathedral;
        match j.room {
            P(94) if j.story.factory.answer != 0 => {
                r.gone[137] = t.midnight;
                r.gone[149] = t.midnight;
            }
            P(106) => {
                r.gone[117] = !t.help;
                r.gone[118] = true;
                if let Some(i) = r
                    .world
                    .things
                    .iter()
                    .position(|m| m.tmpl == "zulotransform")
                {
                    r.gone[i] = true;
                }
            }
            P(108) => {
                r.gone[33] = false;
                r.gone[34] = t.help;
                for k in HEADS {
                    r.gone[k] = false;
                }
            }
            P(107) => {
                r.gone[93] = false;
                r.gone[96] = false;
                r.gone[97] = t.libussa || t.duel;
            }
            _ => (),
        }
    }
    pub(in crate::gate) fn cathedral_shot(&mut self, h: &Handle, cue: Cue) {
        let place = match cue {
            Cue::OfferVuk | Cue::DrainVuk | Cue::FightVuk => 1,
            Cue::FleshDrop => 2,
            Cue::BrokenLibussa | Cue::LibussaHelp | Cue::LibussaGo | Cue::FinalVuk => 0,
            _ if VOICES.contains(&cue) => {
                let k = self.story.memory;
                let Some(i) = face(k) else {
                    return;
                };
                if let Some(id) = h.run(|r, _| r.guid(k)) {
                    use vtm_game::services::thing::Animation;
                    Animation::play_script_motion(h, id, 140, false, 30.);
                }
                i as i32 + 1
            }
            _ => return,
        };
        self.pose_company(h, Some(place));
    }
    // Write the party and the exact positions before arming the choice. Never
    // accept a missing save as a point of no return. A copied save is portable.
    fn finale_save(&mut self, h: &Handle) -> bool {
        self.stop(h);
        let mut c = self.snapshot();
        c.journey.story.cathedral.threshold = true;
        if let Some(dir) = &self.saves {
            let path = dir.join(resume::FINALE);
            if let Err(err) = c
                .save(&path)
                .and_then(|_| Campaign::read(&path).map(|_| ()))
            {
                self.message(format!("Finale save failed. {err}"));
                return false;
            }
        }
        self.campaign.journey.story.cathedral.threshold = true;
        for site in &mut self.sites {
            if site.kind == SiteKind::Prague(Event(95)) {
                site.name = "Confront Vukodlak";
            }
        }
        self.save(false);
        self.message("Finale saved. Select Vukodlak to commit.");
        true
    }
    pub(in crate::gate) fn cathedral_region(&mut self, h: &Handle) -> bool {
        let j = &self.campaign.journey;
        if !matches!(j.room, P(106..=108)) || !self.office_ready() {
            return false;
        }
        if j.story.cathedral.ending.is_none()
            && (j.room == P(107) && j.story.floor(107).defeated.contains(&96)
                || j.room == P(106) && j.story.floor(106).defeated.contains(&117))
        {
            self.reload = Some(self.snapshot());
            return true;
        }
        let t = &j.story.cathedral;
        match j.room {
            P(106) if t.help && !t.zulo && distance(self.hero().at, [-644., 580., 64.]) < 155. => {
                self.start_talk(h, Cue::FinalVuk);
                true
            }
            P(108) if !t.wall && distance(self.hero().at, [2688., 68., -64.]) < 145. => {
                self.start_talk(h, Cue::WallWhisper);
                true
            }
            P(107) if !t.threshold && distance(self.hero().at, [-556., -2764., -120.]) < 145. => {
                self.finale_save(h)
            }
            _ => false,
        }
    }
    pub(super) fn cathedral_visit(&mut self, h: &Handle, n: u8, v: Visit) -> bool {
        let s = &self.campaign.journey.story;
        let t = &s.cathedral;
        match (n, v) {
            (94, Door(P(106))) if s.factory.answer != 0 && !t.midnight => {
                self.stop(h);
                self.story.cathedral_ms = 1;
                Self::story_path(h, b"UTWNExtCathedral.ncp", Some(2470));
            }
            (107, Event(97)) if !t.libussa && !t.duel => self.start_talk(h, Cue::BrokenLibussa),
            (107, Event(95)) if !t.threshold => {
                self.finale_save(h);
            }
            (107, Event(95)) if !t.duel => {
                if self.finale_save(h) {
                    self.start_talk(h, encounter(self.campaign.final_humanity()));
                }
            }
            (108, Event(21)) if !t.wall => self.start_talk(h, Cue::WallWhisper),
            (108, Event(k)) if t.wall_key(k) => {
                let cue = t.next_memory().unwrap();
                self.story.memory = k;
                if let Some(at) = h.run(|r, _| r.world.things[k].position) {
                    self.opening_sound(
                        ["wetFlesh_01", "wetFlesh_02", "wetFlesh_03", "wetFlesh_04"][k % 4],
                        at,
                        0.12,
                    );
                }
                self.start_talk(h, cue);
            }
            (108, Event(33)) if t.memories == u8::MAX && !t.help => {
                self.start_talk(h, Cue::LibussaHelp)
            }
            (106, Event(129)) if t.help && !t.zulo => {
                self.start_talk(h, Cue::FinalVuk);
            }
            _ => return false,
        }
        true
    }
    pub(super) fn end_cathedral(&mut self, h: &Handle, cue: Cue, result: i32) -> bool {
        let t = &mut self.campaign.journey.story.cathedral;
        match cue {
            Cue::BrokenLibussa => t.libussa = true,
            Cue::OfferVuk | Cue::FightVuk | Cue::DrainVuk => {
                t.ending = outcome(cue, result);
                t.duel = t.ending.is_none();
            }
            Cue::FleshDrop => {
                use vtm_game::services::thing::Animation;
                for key in
                    std::iter::once(74).chain(self.units[..self.team()].iter().map(|u| u.key))
                {
                    if let Some(id) = h.run(|r, _| r.guid(key)) {
                        Animation::play_script_motion(h, id, 165, false, 30.);
                    }
                }
                self.story.cathedral_ms = 1;
                return true;
            }
            Cue::WallWhisper => t.wall = true,
            _ if VOICES.contains(&cue) => {
                if let Some(i) = face(self.story.memory) {
                    t.memories |= 1 << i;
                }
            }
            Cue::LibussaHelp if result == 1 => {
                self.story.queued = Some(Cue::LibussaGo);
                return true;
            }
            Cue::LibussaHelp => {}
            Cue::LibussaGo => t.help = true,
            Cue::FinalVuk => {
                self.story.cathedral_ms = 1;
                return true;
            }
            _ => return false,
        };
        self.pose_company(h, None);
        if self.campaign.journey.room == P(108) {
            // No scene reload between voices. Preserve fallen foes, loot and camera position.
            self.story.memory = 0;
            self.sites
                .retain(|s| !matches!(s.kind, SiteKind::Prague(_)));
            h.run(|r, _| {
                self.cathedral_scene(r);
                self.prague_sites(r);
            });
            self.save(false);
        } else {
            self.reload = Some(self.snapshot());
        }
        true
    }
    pub(in crate::gate) fn cathedral_tick(&mut self, h: &Handle, dt: u32, skip: bool) {
        if self.campaign.journey.room != P(94) {
            self.finale_tick(h, dt, skip);
            return;
        }
        let last = self.story.cathedral_ms;
        let now = if skip { 7400 } else { last.saturating_add(dt) };
        if !skip && last < 2470 && now >= 2470 {
            Self::story_path(h, b"UTWNClock2.ncp", Some(1760));
        }
        if !skip && last < 4230 && now >= 4230 {
            h.run(|r, _| {
                r.gone[149] = true;
                r.gone[137] = false;
                world::place(r, 137, [-2780., -4800., -30.]);
            });
            if let Some(id) = h.run(|r, _| r.guid(137)) {
                use vtm_game::services::thing::Animation;
                Animation::play_script_motion(h, id, 142, false, 56.);
            }
            Self::story_path(h, b"GetUpVuk.ncp", Some(3170));
        }
        if now < 7400 {
            self.story.cathedral_ms = now;
            return;
        }
        self.story.cathedral_ms = 0;
        self.release_shot(h);
        let mut c = self.snapshot().enter(P(106), 0);
        c.journey.story.cathedral.midnight = true;
        self.reload = Some(c);
    }
}
// FLS2_MeetVuk compares the 0..100 engine stat, not the current
// party leader's morality. Dot values convert at the boundary only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::gate) enum Ending {
    Redemption,
    Servitude,
    Diablerie,
}
impl Ending {
    pub fn file(self) -> &'static str {
        match self {
            Self::Redemption => "Finale1",
            Self::Servitude => "Finale2",
            Self::Diablerie => "Finale3",
        }
    }
    pub fn sound(self) -> &'static [u8] {
        match self {
            Self::Redemption => b"Finale1.mp3",
            Self::Servitude => b"Finale2.mp3",
            Self::Diablerie => b"Finale3.mp3",
        }
    }
    pub fn reward(self) -> u32 {
        if self == Self::Redemption { 100 } else { 0 }
    }
}
const HEADS: [usize; 8] = [50, 51, 52, 53, 49, 48, 47, 27];
const VOICES: [Cue; 8] = [
    Cue::Memory1,
    Cue::Memory2,
    Cue::Memory5,
    Cue::Memory6,
    Cue::Memory7,
    Cue::Memory8,
    Cue::Memory10,
    Cue::Memory11,
];
const WALL_PATHS: [&[u8]; 8] = [
    b"wall1.ncp",
    b"wall2.ncp",
    b"wall3.ncp",
    b"wall4.ncp",
    b"wall5.ncp",
    b"wall6.ncp",
    b"wall7.ncp",
    b"wall8.ncp",
];
fn face(k: usize) -> Option<usize> {
    HEADS.iter().position(|&n| n == k)
}
fn encounter(humanity: u8) -> Cue {
    match humanity {
        0..=24 => Cue::DrainVuk,
        25..=49 => Cue::OfferVuk,
        _ => Cue::FightVuk,
    }
}
fn outcome(cue: Cue, result: i32) -> Option<Ending> {
    match (cue, result) {
        (Cue::OfferVuk, 1) => Some(Ending::Servitude),
        (Cue::OfferVuk, 2) => Some(Ending::Diablerie),
        _ => None,
    }
}
impl Campaign {
    pub(in crate::gate) fn ending_valid(&self) -> bool {
        let t = &self.journey.story.cathedral;
        match t.ending {
            Some(Ending::Servitude | Ending::Diablerie) if !t.duel => {
                encounter(self.final_humanity()) == Cue::OfferVuk
            }
            Some(Ending::Diablerie) => self.final_humanity() < 25,
            _ => true,
        }
    }
    pub(in crate::gate) fn final_humanity(&self) -> u8 {
        let v = if self.party.lead == Person::Christof {
            self.vitae()
        } else {
            self.party
                .others
                .iter()
                .find(|p| p.person == Person::Christof)
                .and_then(|p| p.vitality)
        };
        v.map_or(0, |v| v.humanity * 10)
    }
    // Also called after reopening the exact post-combat autosave. The
    // non-combat films never earn the Destroy Vukodlak quest award.
    pub(in crate::gate) fn cathedral_outcome(&mut self) -> Option<Cue> {
        let j = &self.journey;
        if j.story.cathedral.ending.is_some() {
            return None;
        }
        let end = match j.room {
            P(106) if j.story.floor(106).defeated.contains(&117) => Ending::Redemption,
            P(107) if j.story.floor(107).defeated.contains(&96) => {
                if self.final_humanity() >= 25 {
                    return Some(Cue::FleshDrop);
                }
                Ending::Diablerie
            }
            _ => return None,
        };
        self.journey.story.cathedral.ending = Some(end);
        None
    }
}
impl Cathedral {
    pub fn next_memory(&self) -> Option<Cue> {
        VOICES.get(self.memories.count_ones() as usize).copied()
    }
    pub fn memory_key(&self) -> Option<usize> {
        HEADS
            .iter()
            .enumerate()
            .find(|(i, _)| self.memories & (1 << i) == 0)
            .map(|(_, k)| *k)
    }
    pub fn wall_key(&self, k: usize) -> bool {
        face(k).is_some_and(|i| self.wall && self.memories & (1 << i) == 0)
    }
}

impl Gate {
    pub(in crate::gate) fn cathedral_camera(&self, h: &Handle, cue: Cue, line: usize) -> bool {
        if VOICES.contains(&cue)
            && let Some(i) = face(self.story.memory)
        {
            if line == 1 {
                Self::story_path(h, WALL_PATHS[i], None);
            }
            return true;
        }
        if matches!(cue, Cue::DrainVuk | Cue::FightVuk | Cue::OfferVuk) && line == 1 {
            Self::story_path(h, b"MeetVuk.ncp", None);
            return true;
        }
        false
    }
    fn finale_tick(&mut self, h: &Handle, dt: u32, skip: bool) {
        let last = self.story.cathedral_ms;
        let now = last.saturating_add(dt.max(1));
        let room = self.campaign.journey.room;
        let duration = match room {
            P(107) => 2_000,
            P(108) => 3_000,
            _ => 21_300,
        };
        if !skip {
            match room {
                P(106) => self.transform_tick(h, last, now),
                P(108) if last == 1 => Self::story_path(h, b"FLS3Fall.ncp", Some(duration)),
                _ => (),
            }
            if now < duration {
                self.story.cathedral_ms = now;
                return;
            }
        }
        self.story.cathedral_ms = 0;
        self.story.silence(h);
        self.release_shot(h);
        self.pose_company(h, None);
        if room == P(108) {
            return;
        }
        let mut next = self.snapshot();
        if room == P(107) {
            next = next.enter(P(108), 0);
            next.journey.story.cathedral.fell = true;
        } else {
            next.journey.story.cathedral.zulo = true;
        }
        self.reload = Some(next);
    }
    // Original FLS1_Main timers in milliseconds. Use a single clock so a slow
    // frame cannot repeat a roar, omit a morph or leave the party in a cutscene.
    fn transform_tick(&mut self, h: &Handle, last: u32, now: u32) {
        use vtm_game::services::thing::Animation;
        let crossed = |t| last < t && now >= t;
        let at = [-192., -384., 56.];
        self.story.bounce = Some([-234., -308., 201.]);
        if last == 1 {
            if let Some(id) = h.run(|r, _| {
                r.gone[117] = true;
                r.gone[118] = false;
                world::place(r, 118, at);
                r.guid(118)
            }) {
                Animation::play_script_motion(h, id, 143, false, 30.);
            }
            Self::story_path(h, b"VukFullShot.ncp", Some(12_000));
        }
        if crossed(6000) || crossed(12000) {
            self.opening_sound("vukodlakTransform_01", at, 0.42);
        }
        if crossed(12000) {
            Self::story_path(h, b"VukHeadShot.ncp", Some(4000));
        }
        if crossed(14500) {
            self.opening_sound("zulo_roar_01", at, 0.36);
        }
        if crossed(16000) {
            Self::story_path(h, b"FleshPartyReaction.ncp", None);
            if let Some(u) = self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Christof))
            {
                Animation::play_script_motion(h, u.id, 164, false, 30.);
                self.story.play(
                    h,
                    format!("{}.mp3", Cue::LastCry.file()).as_bytes(),
                    Some(u.id),
                    false,
                );
            }
        }
        if crossed(16300) {
            if let Some(Some(id)) = h.run(|r, _| {
                let i = r
                    .world
                    .things
                    .iter()
                    .position(|m| m.tmpl == "zulotransform")?;
                r.gone[118] = true;
                r.gone[i] = false;
                world::place(r, i, at);
                Some(r.guid(i))
            }) {
                Animation::play_script_motion(h, id, 143, false, 30.);
            }
            self.opening_sound("vukodlakTransform_01", at, 0.41);
            Self::story_path(h, b"ZuloFullShot.ncp", Some(5000));
        }
        if crossed(17300) {
            self.opening_sound("zulo_roar_02", at, 0.38);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_final_choice_stays_with_christof_even_if_samuel_leads() {
        let mut c = Campaign::default();
        c.journey.vitae = Some(vitae::Vitae::christof(true));
        c.journey.room = P(107);
        c.journey.story.ny.ambush = true;
        c.journey.story.floors.entry(93).or_default().defeated = vec![126, 130, 131];
        c.recruit_samuel();
        c.swap_sheet(c.party.index(Person::Samuel).unwrap());
        let sam = c.vitae().unwrap().humanity;
        c.christof_morality(-4);
        assert_eq!(c.final_humanity(), 30);
        assert_eq!(encounter(c.final_humanity()), Cue::OfferVuk);
        c.journey.story.cathedral.threshold = true;
        c.journey.story.cathedral.duel = true;
        c.level_mut().defeated.push(96);
        assert_eq!(c.cathedral_outcome(), Some(Cue::FleshDrop));
        c.christof_morality(-1);
        assert_eq!(c.vitae().unwrap().humanity, sam);
        assert_eq!(encounter(c.final_humanity()), Cue::DrainVuk);
        assert_eq!(c.cathedral_outcome(), None);
        assert_eq!(c.journey.story.cathedral.ending, Some(Ending::Diablerie));
    }
    #[test]
    fn original_humanity_breakpoints_and_responses() {
        for (h, cue) in [
            (0, Cue::DrainVuk),
            (24, Cue::DrainVuk),
            (25, Cue::OfferVuk),
            (26, Cue::OfferVuk),
            (49, Cue::OfferVuk),
            (50, Cue::FightVuk),
            (51, Cue::FightVuk),
            (100, Cue::FightVuk),
        ] {
            assert_eq!(encounter(h), cue);
            let offer = cue == Cue::OfferVuk;
            assert_eq!(outcome(cue, 1), offer.then_some(Ending::Servitude));
            assert_eq!(outcome(cue, 2), offer.then_some(Ending::Diablerie));
            assert_eq!(outcome(cue, 3), None);
        }
        assert_eq!(Ending::Servitude.reward() + Ending::Diablerie.reward(), 0);
        assert_eq!(Ending::Redemption.reward(), 100);
    }
    #[test]
    fn memory_order_is_by_voice_not_head() {
        let mut t = Cathedral {
            wall: true,
            ..Default::default()
        };
        for (i, &k) in HEADS.iter().rev().enumerate() {
            assert_eq!(t.next_memory(), Some(VOICES[i]));
            assert!(t.wall_key(k));
            t.memories |= 1 << face(k).unwrap();
            assert!(!t.wall_key(k));
        }
        assert!(t.memory_key().is_none() && t.next_memory().is_none());
    }
    #[test]
    fn the_iris_and_the_pit_are_not_shortcuts() {
        let mut s = Story::default();
        s.factory.answer = 1;
        assert!(!s.cathedral_valid(106));
        s.cathedral.midnight = true;
        assert!(s.cathedral_valid(106) && s.sealed(106, 107).is_some());
        assert!(!s.cathedral_valid(107));
        s.floors.entry(106).or_default().defeated.push(116);
        assert!(s.cathedral_valid(107) && s.sealed(106, 107).is_none());
        assert!(s.resident(106, 117).is_none() && s.resident(107, 96).is_none());
        assert!(P(107).exits().all(|(_, dest, _)| dest != P(108)));
        s.cathedral.threshold = true;
        assert!(s.sealed(107, 106).is_none() && s.cathedral_valid(107));
        s.cathedral.duel = true;
        assert!(s.sealed(107, 106).is_some() && s.resident(107, 96).is_some());
        assert!(!s.cathedral_valid(108));
    }
    #[test]
    fn hound_bite_and_zulo_follow_the_dark_ages_profiles() {
        // DA20 p.399 (wolf), pp.268–269 (Horrid Form), and Ghouls &
        // Revenants p.175 for the hound. Treat the two
        // living hound variants as fleshcrafted animals, not spirits.
        let h = Resident::Hellhound.fighter();
        assert!(h.ghoul && !h.vampire && h.damage == 5 && h.brawl == 4 && h.athletics == 3);
        let f = Resident::Vukodlak.fighter();
        let z = Resident::Zulo.fighter();
        assert_eq!(
            (z.strength, z.dex, z.stamina, z.damage),
            (f.strength + 3, f.dex + 3, f.stamina + 3, f.damage + 4)
        );
        assert_eq!(Resident::Zulo.blood() + 2, Resident::Vukodlak.blood());
        assert!(f.vampire && z.vampire);
    }
}
