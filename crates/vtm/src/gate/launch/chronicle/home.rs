use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn home_test(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
        before: &Campaign,
    ) -> Result<Option<String>, String> {
        if let Some((dt, _)) = &g.story.road {
            if *dt > 400
                && let Some(f) = self.frame("fade")
            {
                return Ok(Some(f));
            }
            if self.alternate {
                press(input, Dik::ESCAPE, t);
            }
            return Ok(None);
        }
        if g.cinematic() {
            return self.lines(g, input, t);
        }
        if g.phase != Phase::Explore {
            return self.fight(g, input, t, h);
        }
        let c = &g.campaign;
        let s = &c.journey.story;
        let P(i) = c.journey.room else {
            return Err("Left the campaign".into());
        };
        if c.party.has(Person::Erik) || c.party.size() != 3 || s.hex.erik.is_none() {
            return Err("Lost the departure roster".into());
        }
        let dir = g.saves.as_ref().unwrap();
        if g.shown_panel() == Panel::Departure {
            if !s.hex.journal || i != 40 || s.vienna.home || !g.leaving_vienna() {
                return Err("Invalid departure enabled".into());
            }
            if self.detour == 0 {
                if let Some(art) = self.frame("cancel") {
                    return Ok(Some(art));
                }
                self.detour = 1;
                press(input, Dik::ESCAPE, t);
            } else if self.detour == 2 {
                let mut bad = g.snapshot();
                bad.journey.story.hex.journal = false;
                if bad.returning_home().is_some() {
                    return Err("Left without the journal".into());
                }
                let mut bad = g.snapshot();
                bad.journey.story.hex.erik = None;
                if bad.returning_home().is_some() {
                    return Err("Missing Erik accepted".into());
                }
                if let Some(art) = self.frame("depart") {
                    return Ok(Some(art));
                }
                self.detour = 3;
                click_action(g, input, Action::Depart, t)?;
            } else {
                return Err("Departure confirmation did not close".into());
            }
            return Ok(None);
        }
        if !g.ready() {
            return Ok(None);
        }
        let v = match i {
            47 => Door(P(46)),
            46 | 58 => Door(P(42)),
            59 => Door(P(58)),
            42 => Door(P(40)),
            40 if !s.hex.journal && g.note.starts_with("Find Etrius") => {
                if c.can_return_home()
                    || dir.join(resume::VIENNA).exists()
                    || !self.check_turns
                    || g.reload.is_some()
                {
                    return Err("Closed road wrote a save".into());
                }
                println!("Incomplete return blocked. No Vienna slot written.");
                self.finished = true;
                return Ok(None);
            }
            40 => {
                if self.detour == 1 {
                    if dir.join(resume::VIENNA).exists() {
                        return Err("Cancel changed the Vienna save".into());
                    }
                    self.detour = 2;
                    return self.mark_tunnel(g, "city");
                }
                if s.hex.journal && s.destination(40) != Event(42) {
                    return Err("Lost the road home".into());
                }
                Event(42)
            }
            63 => {
                let mut last = Campaign::read(&dir.join(resume::VIENNA))?;
                if !s.vienna.home
                    || last.journey.room != P(40)
                    || last.journey.story.vienna.home
                    || !last.journey.story.hex.journal
                    || last.source_xp() != c.source_xp()
                    || last.journey.story.hex != before.journey.story.hex
                    || c.returning_home().is_some()
                    || c.vitae().is_none_or(|v| v.strength != 0 || v.feral)
                    || c.party
                        .others
                        .iter()
                        .any(|e| e.vitality.is_none_or(|v| v.strength != 0 || v.feral))
                {
                    return Err("Party, reward or power drift at the gate".into());
                }
                last.journey.story.vienna.home = true;
                let mut want = last.enter(P(63), 0);
                want.journey.story.marks.insert(prague::MORNING);
                let mut actual = g.snapshot();
                Self::discovered(g, &mut want, &actual);
                for m in [&mut want, &mut actual] {
                    m.at = None;
                    m.journey.vitae.as_mut().unwrap().clock = 0;
                    for p in &mut m.party.others {
                        p.at = None;
                        p.vitality.as_mut().unwrap().clock = 0;
                    }
                }
                if actual != want {
                    let a = serde_json::to_value(&want).map_err(|e| e.to_string())?;
                    let b = serde_json::to_value(&actual).map_err(|e| e.to_string())?;
                    return Err(format!(
                        "Return to Prague changed {}",
                        differs(&a, Some(&b))
                    ));
                }
                if self.detour == 3 && g.story.threshold_ms > 0 {
                    return Ok(None);
                }
                if self.detour == 3
                    && let Some(f) = self.frame("arrival-before-load")
                {
                    return Ok(Some(f));
                }
                if self.detour == 3 {
                    self.detour = 4;
                    return self.mark_tunnel(g, "arrival");
                }
                if g.story.threshold_ms > 0 {
                    return Ok(None);
                }
                if let Some(art) = self.frame("arrival") {
                    return Ok(Some(art));
                }
                println!(
                    "Phase 44 verified. {} XP unchanged, {} restores, {} routes. Orvus {}, gear {}, tower choice {}. All three sheets and archive verified.",
                    c.xp(),
                    self.restored,
                    self.routes,
                    s.hex.reported,
                    s.hex.reclaimed,
                    s.tower.bound
                );
                self.finished = true;
                return Ok(None);
            }
            _ => return Err(format!("Off course {i}")),
        };
        self.interact(g, h, v)
    }
}
impl JourneyAudit {
    pub(super) fn prague_return(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
        before: &Campaign,
    ) -> Result<Option<String>, String> {
        if g.cinematic() {
            return self.lines(g, input, t);
        }
        if !g.ready() {
            return Ok(None);
        }
        let c = &g.campaign;
        let s = &c.journey.story;
        let P(i) = c.journey.room else {
            return Err("Missing Prague".into());
        };
        if !s.vienna.home
            || !s.hex.journal
            || s.hex != before.journey.story.hex
            || c.source_xp() != before.source_xp() + 15 * u32::from(s.council)
            || g.team() != 3
            || g.units.len() != 3
            || (67..=69).any(|n| s.sealed(64, n).is_none())
            || s.council != s.sealed(64, 70).is_none()
        {
            return Err(format!(
                "Return mismatch {i}, {} XP from {}. Council {}",
                c.xp(),
                before.xp(),
                s.council
            ));
        }
        if g.shown_panel() == Panel::Training {
            if i != 65 || !g.at_coffin() {
                return Err("Lost the new sarcophagus".into());
            }
            if let Some(art) = self.frame("haven") {
                return Ok(Some(art));
            }
            self.detour = 6;
            press(input, Dik::ESCAPE, t);
            return Ok(None);
        }
        let v = match i {
            63 if self.detour == 0 => {
                if g.sites
                    .iter()
                    .filter(|s| matches!(s.kind, SiteKind::Prague(_)))
                    .count()
                    != 1
                    || c.scene().1 != "EGNT_25_1.nsd"
                {
                    return Err("Earlier night leaked through".into());
                }
                if let Some(art) = self.frame("gate") {
                    return Ok(Some(art));
                }
                self.detour = 1;
                Door(P(64))
            }
            63 => Door(P(64)),
            64 if self.detour <= 4 => {
                if g.sites
                    .iter()
                    .filter(|s| matches!(s.kind, SiteKind::Prague(_)))
                    .count()
                    != 7
                    || c.scene().1 != "OLDT_25_1.nsd"
                {
                    return Err("Wrong Old Town".into());
                }
                if self.gate {
                    if !g.note.contains(if self.detour == 4 {
                        "Ecaterina"
                    } else {
                        "barricaded"
                    }) {
                        return Err(format!("Missing lock {} / {}", self.detour, g.note));
                    }
                    self.detour += 1;
                    self.gate = false;
                    if self.detour == 5 {
                        return self.mark_tunnel(g, "closed");
                    }
                }
                if let Some(art) = self.frame(if self.detour > 1 { "street" } else { "rioters" }) {
                    return Ok(Some(art));
                }
                self.gate = true;
                Door(P(66 + self.detour))
            }
            64 if self.detour == 5 => Door(P(65)),
            65 if self.detour == 5 => Coffin,
            65 => {
                if self.detour == 6 {
                    self.detour = 7;
                    return self.mark_tunnel(g, "haven");
                }
                if let Some(art) = self.frame("sarcophagus") {
                    return Ok(Some(art));
                }
                Door(P(64))
            }
            64 if !s.council => Door(P(66)),
            66 if !s.council => Event(34),
            66 if self.detour == 7 => {
                self.detour = 8;
                return self.mark_tunnel(g, "met");
            }
            66 if self.detour == 8 => {
                self.detour = 9;
                Event(34)
            }
            66 => Door(P(64)),
            64 if self.detour == 9 && self.alternate => {
                self.detour = 10;
                Door(P(63))
            }
            64 => {
                if s.destination(64) != Door(P(70)) || !s.council {
                    return Err("No mountain objective".into());
                }
                if self.detour < 11 {
                    self.detour = 11;
                    return self.mark_tunnel(g, "mountain");
                }
                if let Some(art) = self.frame("open") {
                    return Ok(Some(art));
                }
                println!(
                    "Phase 45 verified. {} voices, {} XP, {} restores, {} routes. Three closed streets and one council unlock. Met twice. No duplicate reward.",
                    self.spoken,
                    c.xp(),
                    self.restored,
                    self.routes
                );
                self.finished = true;
                return Ok(None);
            }
            _ => return Err(format!("Unexpected room {i}")),
        };
        self.interact(g, h, v)
    }
}
