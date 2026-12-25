use super::*;

// Custody belongs to the quest. It survives swaps, death/retry and a full pack.
#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
pub(in crate::gate) enum Fragment {
    #[default]
    Mercurio,
    Ground(Pos),
    Carried,
    Delivered,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Abbey {
    pub hill: bool,
    pub mission: bool,
    pub catacombs: bool,
    pub study: bool,
    pub key: bool,
    pub open: bool,
    pub skull: bool,
    pub unlocked: bool,
    pub challenged: bool,
    pub betrayed: bool,
    pub apology: bool,
    pub fragment: Fragment,
    pub read: bool,
    pub returned: bool,
    pub heard: u16,
}
impl Abbey {
    pub(super) fn pickup(&mut self) -> bool {
        if !matches!(self.fragment, Fragment::Ground(_)) {
            return false;
        }
        self.fragment = Fragment::Carried;
        true
    }
    pub fn has_fragment(&self) -> bool {
        matches!(self.fragment, Fragment::Carried | Fragment::Delivered)
    }
    pub fn valid(&self, s: &Story) -> bool {
        let dead = s.floor(31).defeated.contains(&230);
        (!self.mission || self.hill)
            && (!self.catacombs || self.mission)
            && (!self.key || self.catacombs)
            && (!self.open || self.key)
            && (!self.skull || self.open)
            && (!self.unlocked || self.skull)
            && (!self.challenged || self.unlocked)
            && (!self.betrayed || self.challenged)
            && (!self.apology || dead && self.betrayed)
            && (!dead || self.challenged)
            && (dead == (self.fragment != Fragment::Mercurio))
            && !matches!(self.fragment,Fragment::Ground(pos) if !pos.iter().all(|v|v.abs()<10000.))
            && (!self.read || self.has_fragment())
            && (!self.returned || self.read)
    }
    pub fn entry(&self, n: u8) -> Option<Cue> {
        match n {
            18 if !self.hill => Some(Cue::Petrin),
            18 if self.read && !self.returned => Some(Cue::Retreat),
            29 if !self.mission => Some(Cue::Reliquary),
            30 if !self.catacombs => Some(Cue::Catacombs),
            31 if self.betrayed && self.fragment != Fragment::Mercurio && !self.apology => {
                Some(Cue::Confession)
            }
            31 if self.has_fragment() && !self.read => Some(Cue::Fragment),
            _ => None,
        }
    }
    pub fn goal(&self, n: u8) -> (&'static str, Visit) {
        let out = self.has_fragment();
        match n {
            18 if !out => ("Enter the monastery.", Door(P(29))),
            18 => ("Return to Judith Bridge.", Door(P(15))),
            29 if !out => ("Descend into the catacombs.", Door(P(30))),
            29 => ("Return to Petrin Hill.", Door(P(18))),
            30 if !out => ("Reach the third floor.", Door(P(31))),
            30 => ("Take the fragment upstairs.", Door(P(29))),
            31 if !self.key => ("Find Garinol’s bone key.", Event(206)),
            31 if !self.open => ("Unlock Garinol’s study.", Event(233)),
            31 if !self.skull => ("Find the skull of Lamia.", Event(205)),
            31 if !self.unlocked => ("Open Mercurio’s chamber.", Event(174)),
            31 if self.fragment == Fragment::Mercurio => ("Confront Mercurio.", Event(230)),
            31 if !out => ("Recover the fragment of Nod.", Event(230)),
            _ => ("Return with the fragment of Nod.", Door(P(30))),
        }
    }
    pub fn reward(&self) -> u32 {
        50 * (u32::from(self.hill) + u32::from(self.mission) + u32::from(self.challenged))
    }
    pub fn used(&self, k: usize) -> bool {
        match k {
            206 => self.key,
            233 => self.open,
            205 => self.skull,
            174 => self.unlocked,
            230 => self.has_fragment(),
            _ => false,
        }
    }
    pub fn lock(&self, map: &mut nav::Map) {
        // The two swinging doors are world objects, absent from the static navmesh.
        // Seal the passage polygons, leaving their outside handles reachable.
        map.faces[809].locked = !self.open;
        for i in [728, 729, 730, 875] {
            map.faces[i].locked = !self.unlocked;
        }
    }
}
impl Gate {
    pub(in crate::gate) fn abbey_region(&mut self, h: &Handle) -> bool {
        if self.phase != Phase::Explore || self.cinematic() {
            return false;
        }
        let a = &self.campaign.journey.story.abbey;
        let at = self.hero().at;
        let close = |p: Pos| distance(p, at) < 174.;
        let cue = match self.campaign.journey.room {
            P(53)
                if self.campaign.journey.story.vienna.invited
                    && !self.campaign.journey.story.vienna.arrived
                    && close([912., 124., 23.]) =>
            {
                Cue::EnterParty
            }
            P(54) if !self.campaign.journey.story.vienna.met && close([-1676., 414., 264.]) => {
                Cue::MeetOrsi
            }
            P(58)
                if !self.campaign.journey.story.vienna.haus_seen
                    && close([-352., -2292., -251.]) =>
            {
                Cue::HausLook
            }
            P(32)
                if self.campaign.journey.story.chantry.tree & 1 == 0
                    && close([-992., 1216., 640.]) =>
            {
                Cue::LivingTree
            }
            P(32)
                if self.campaign.journey.story.chantry.tree & 2 == 0
                    && close([-896., 1984., 336.]) =>
            {
                Cue::TreeSecond
            }
            P(32)
                if self.campaign.journey.story.chantry.tree & 4 == 0
                    && close([-512., 2912., 0.]) =>
            {
                Cue::Laboratory
            }
            P(29) if a.heard & 4 == 0 && close([2088., 344., -246.]) => Cue::Mural,
            P(29) if a.heard & 8 == 0 && close([-1352., -620., -252.]) => Cue::Clan,
            P(29) if a.heard & 1 == 0 && close([1702., 104., -345.]) => Cue::MercuryFight,
            P(30) if a.heard & 16 == 0 && close([-1160., 726., 128.]) => Cue::Earth,
            P(31) if !a.study && !a.open && close([-3383., 1532., -16.]) => Cue::Study,
            _ => return false,
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    pub(in crate::gate) fn chronicle_death(&mut self, key: usize, at: Pos) {
        let j = &mut self.campaign.journey;
        let name = match (j.room, key) {
            (P(31), 230) => {
                j.story.abbey.fragment = Fragment::Ground(at);
                "Fragment of Nod"
            }
            (P(21), 132) => {
                j.story.north.shem = Shem::Ground(at);
                "Shem"
            }
            _ => return,
        };
        if let Some(s) = self
            .sites
            .iter_mut()
            .find(|s| s.key == key && s.kind == SiteKind::Prague(Event(key)))
        {
            s.at = at;
            s.cell = self.map.locate(at).0;
            s.name = name;
            s.id = 0;
        }
    }
    pub(in crate::gate) fn abbey_alarm(&mut self, h: &Handle, group: &[usize]) -> bool {
        let j = &self.campaign.journey;
        let a = &j.story.abbey;
        let cue = match j.room {
            P(71)
                if !j.story.castle.guards
                    && group
                        .iter()
                        .any(|&i| matches!(self.units[i].key, 201 | 222..=224)) =>
            {
                Cue::Revenants
            }
            P(60) if !j.story.hex.virstania && group.iter().any(|&i| self.units[i].key == 162) => {
                Cue::Virstania
            }
            P(62)
                if !j.story.hex.library
                    && group
                        .iter()
                        .any(|&i| matches!(self.units[i].key, 314 | 317)) =>
            {
                Cue::HexLibrary
            }
            P(35)
                if !j.story.chantry.challenged
                    && group.iter().any(|&i| self.units[i].key == 30) =>
            {
                Cue::Ardan
            }
            P(38) if !j.story.tunnels.met && group.iter().any(|&i| self.units[i].key == 211) => {
                Cue::Vaclav
            }
            P(31)
                if !a.challenged
                    && a.unlocked
                    && group.iter().any(|&i| self.units[i].key == 230) =>
            {
                Cue::Mercurio
            }
            P(29)
                if a.heard & 2 == 0
                    && group
                        .iter()
                        .any(|&i| matches!(self.units[i].key, 347 | 348)) =>
            {
                Cue::FirstCapp
            }
            _ => return false,
        };
        self.stop(h);
        self.story.queued = Some(cue);
        true
    }
    pub(in crate::gate) fn abbey_event(&mut self, h: &Handle, i: usize, k: usize) {
        let a = &mut self.campaign.journey.story.abbey;
        let cue = match k {
            206 if !a.key => {
                a.key = true;
                Some(if self.campaign.party.lead == Person::Christof {
                    Cue::Bone
                } else {
                    Cue::BoneAgain
                })
            }
            233 if !a.key => {
                self.start_talk(h, Cue::Study);
                return;
            }
            233 if !a.open => {
                a.open = true;
                None
            }
            204 if a.open => {
                self.start_talk(h, Cue::GarinolBook);
                return;
            }
            205 if a.open && !a.skull => {
                a.skull = true;
                Some(Cue::Skull)
            }
            174 if !a.skull => {
                self.message("Sealed   /   Find Lamia’s skull.");
                return;
            }
            174 if !a.unlocked => {
                a.unlocked = true;
                None
            }
            203 if a.unlocked => {
                self.start_talk(h, Cue::MercurioBook);
                return;
            }
            230 if a.unlocked && !a.challenged => {
                self.start_talk(h, Cue::Mercurio);
                return;
            }
            230 if a.pickup() => Some(Cue::Fragment),
            _ => {
                self.message(self.campaign.objective());
                return;
            }
        };
        a.lock(&mut self.map);
        if matches!(k, 233 | 174) {
            self.opening_sound("unlockHeavy", self.sites[i].at, 0.65);
        }
        self.sites[i].used = true;
        if !matches!(k, 230 | 233 | 174) {
            CombatWorld::remove(h, self.sites[i].id);
        }
        self.note = self.campaign.objective().into();
        if let Some(cue) = cue {
            self.start_talk(h, cue)
        } else {
            self.save(false);
        }
    }
    // DA20 pp. 115, 123. Choosing to conspire against a companion is
    // adjudicated here as a planned violation, at level three.
    pub(in crate::gate) fn conscience(&mut self, sin: u8) {
        let Some((i, dice, difficulty)) = self.conscience_test(sin) else {
            return;
        };
        let Some(v) = self.campaign.sheet(i).vitae() else {
            return;
        };
        let roll = vtm_game::rpg::dark_ages::Roll::action(
            dice,
            difficulty,
            false,
            false,
            self.campaign.exploding,
            &mut || self.die(),
        );
        let lost = roll.successes == 0;
        if lost {
            self.campaign.swap_sheet(i);
            self.campaign.journey.vitae.as_mut().unwrap().humanity = v.humanity.saturating_sub(1);
            self.campaign.swap_sheet(i);
        }
        self.record_test(
            i,
            "Conscience",
            &roll,
            difficulty,
            format!("Conscience {}", v.conscience),
            if lost {
                "Lost 1 Humanity."
            } else {
                "Humanity held."
            },
        );
        self.trace(format!(
            "Conscience   {}d vs {}   {:?}   /   {}",
            v.conscience,
            difficulty,
            roll.dice,
            if lost {
                "Humanity −1"
            } else {
                "Humanity held"
            }
        ));
    }
    pub(super) fn end_abbey(&mut self, h: &Handle, cue: Cue, branch: &[u8]) -> bool {
        let a = &mut self.campaign.journey.story.abbey;
        match cue {
            Cue::Petrin => a.hill = true,
            Cue::Reliquary => a.mission = true,
            Cue::Catacombs => a.catacombs = true,
            Cue::Study => a.study = true,
            Cue::Confession => a.apology = true,
            Cue::Mercurio if !a.challenged => {
                a.challenged = true;
                let sin = story::talk::sin(cue, branch, 0);
                a.betrayed = sin.is_some();
                if let Some(sin) = sin {
                    self.conscience(sin);
                }
                self.log("Mercurio lowers his staff   /   Sweep   /   Dodge or parry".into());
            }
            Cue::MercuryFight => a.heard |= 1,
            Cue::FirstCapp => a.heard |= 2,
            Cue::Mural => a.heard |= 4,
            Cue::Clan => a.heard |= 8,
            Cue::Earth => a.heard |= 16,
            Cue::Fragment => a.read = true,

            _ => return false,
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        if matches!(cue, Cue::Mercurio | Cue::FirstCapp | Cue::MercuryFight) {
            if let Some((to, k)) = self.story.opener.take() {
                self.open_attack(h, to, k)
            } else {
                self.detect(h);
            }
        }
        true
    }
}
