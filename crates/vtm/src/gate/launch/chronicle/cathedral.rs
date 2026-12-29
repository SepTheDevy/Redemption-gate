use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    fn check_anatomy(&mut self, g: &Gate, h: &Handle) -> Result<(), String> {
        let mut state = h.st();
        let state = &mut *state;
        let (Some(r), Some(install), Some(clips)) = (
            state.running.as_mut(),
            state.install.as_ref(),
            state.clips.as_mut(),
        ) else {
            return Err("No actor view".into());
        };
        for u in g.units.iter().skip(g.team()).filter(|u| u.alive()) {
            let key = format!("rig-{:?}-{}", u.kind, r.world.things[u.key].tmpl);
            if !self.snapshots.insert(key.clone()) {
                continue;
            }
            let mut mask = targeting::BodyMap::default();
            let mut missing = Location::ALL.to_vec();
            for yaw in [-16., 26., -55., 74., 141.] {
                mask.yaw = yaw;
                if g.view(r, install, u, Some(clips), Some(&mut mask))
                    .is_none()
                {
                    return Err(format!("Missing {key} model"));
                }
                missing.retain(|p| mask.point(*p).is_none());
                if missing.is_empty() {
                    break;
                }
            }
            if !missing.is_empty() {
                return Err(format!("No visible {missing:?} on {key}"));
            }
        }
        Ok(())
    }
    pub(super) fn cathedral_test(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        i: u8,
    ) -> Result<Option<String>, String> {
        let c = &g.snapshot();
        let j = &c.journey;
        let s = &j.story;
        let t = &s.cathedral;
        let alt = self.alternate;
        if !s.cathedral_valid(i) || s.factory.answer == 0 || g.team() != 4 || !c.party.valid(c) {
            return Err(format!("Cathedral drift {i}/{t:?}"));
        }
        let opened = |k| c.level().opened.contains(&k);
        if matches!(i, 106..=108) {
            self.check_anatomy(g, h)?;
        }
        if self.phase == 60 {
            return self.finale_test(g, h, i);
        }
        if let Some(frame) = self.frame(&format!("flesh-{i}-{}", j.entry)) {
            return Ok(Some(frame));
        }
        if i == 106
            && h.run(|r, _| {
                r.gone[117]
                    && !t.help
                    && (108..=115).all(|k| {
                        !r.gone[k]
                            && r.sim.things[k].disable_collide == s.iris_open()
                            && r.sim.things[k].camera_block != s.iris_open()
                    })
            }) != Some(true)
        {
            return Err("Iris or hidden elder mismatch".into());
        }
        if i == 107
            && (!s.iris_open()
                || s.sealed(107, 106).is_some()
                || g.units
                    .iter()
                    .any(|u| matches!(u.key, 74 | 93 | 95 | 96 | 97))
                || h.run(|r, _| [93, 96].iter().all(|&k| !r.gone[k] && r.anims[k].is_some()))
                    != Some(true))
        {
            return Err("Chamber actors missing, targetable or no return.".into());
        }
        let v = match i {
            94 => Door(P(106)),
            106 if alt && self.detour == 0 => {
                self.detour = 1;
                Door(P(94))
            }
            106 if alt && !opened(90) => Event(90),
            106 if alt && !opened(92) => Event(92),
            106 if !s.iris_open() => {
                if !matches!(g.street_goal(),Some((Action::Target(k),_,_))if g.units[k].key==116)
                    || s.sealed(106, 107).is_none()
                {
                    return Err("No Vozhd objective.".into());
                }
                self.routes += 1;
                g.follow_objective(h);
                return Ok(None);
            }
            106 if alt && !opened(91) => Event(91),
            106 if self.snapshots.insert("open-iris".into()) => {
                return self.mark_tunnel(g, "open-iris");
            }
            106 => Door(P(107)),
            107 if alt && !t.libussa => Event(97),
            107 if alt && self.detour == 1 => {
                self.detour = 2;
                Door(P(106))
            }
            107 if alt && !opened(119) => Event(119),
            107 if alt && !opened(120) => Event(120),
            107 if !t.threshold => Event(95),
            107 => {
                let dir = g.saves.as_ref().unwrap();
                let saved = Campaign::read(&dir.join(resume::FINALE))?;
                if !saved.journey.story.cathedral.threshold
                    || saved.journey.story.cathedral.duel
                    || saved.loot_seed != c.loot_seed
                    || saved.journey.room != P(107)
                    || saved.journey.story != *s
                    || !saved.party.valid(&saved)
                    || t.libussa != alt
                    || alt && self.detour != 2
                    || !g.hero().alive()
                {
                    return Err("Bad protected save or party.".into());
                }
                if self.snapshots.insert("read-finale".into()) {
                    self.restored += 1;
                    g.reload = Some(saved);
                    return Ok(None);
                }
                if let Some(frame) = self.frame("before-vuk") {
                    return Ok(Some(frame));
                }
                let kills = s.floor(106).defeated.len() + s.floor(107).defeated.len();
                println!(
                    "Phase 59 verified. {kills} down, {} lines, {} restores, {} attacks, {} retries, {} XP.",
                    self.spoken,
                    self.restored,
                    self.battles,
                    self.retries,
                    c.xp()
                );
                g.save(false);
                self.finished = true;
                return Ok(None);
            }
            _ => return Err(format!("Unexpected room {i}")),
        };
        self.interact(g, h, v)
    }
}
impl JourneyAudit {
    pub(super) fn finale_screen(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        use crate::gate::chronicle::Ending;
        let c = &g.campaign;
        let s = &c.journey.story;
        let end = s.cathedral.ending.ok_or("Missing finale")?;
        let file = end.file();
        let value = c.final_humanity();
        if self.snapshots.insert(format!("checked-{file}")) {
            let dir = g.saves.as_ref().unwrap();
            let protected = Campaign::read(&dir.join(resume::FINALE))?;
            let finished = Campaign::read(&dir.join("autosave.json"))?;
            let value = protected.final_humanity();
            let expected = match value {
                0..=24 => Ending::Diablerie,
                25..=49 if self.detour != 0 => Ending::Diablerie,
                25..=49 if !self.check_turns => {
                    if self.alternate {
                        Ending::Diablerie
                    } else {
                        Ending::Servitude
                    }
                }
                _ => Ending::Redemption,
            };
            if end != expected
                || protected.journey.story.cathedral.duel
                || protected.journey.story.cathedral.ending.is_some()
                || !protected.journey.story.cathedral.threshold
                || protected.loot_seed != c.loot_seed
                || protected.journey.room != P(107)
                || !finished.party.valid(&finished)
                || finished.journey.story.cathedral.ending != Some(end)
                || finished.ledger() != c.ledger()
                || finished.spent_xp() != c.spent_xp()
            {
                return Err(format!(
                    "Finale {end:?}/{expected:?} or protected save mismatch at {value}"
                ));
            }
            // The final control reloads the pre-choice slot. Preserve the
            // actual post-fight ledger in the isolated verification directory.
            finished.save(&dir.join(format!("result-{file}.json")))?;
        }
        if let Some(film) = &g.story.film {
            if g.story.elapsed > 1300 && g.story.voice.is_none() {
                return Err(format!("No {file} audio"));
            }
            if g.story.elapsed > 13_000 {
                if let Some(frame) = self.frame(file) {
                    println!(
                        "{file} confirmed at Humanity {value}, {} ms, {} XP.",
                        film.duration(),
                        c.xp()
                    );
                    return Ok(Some(frame));
                }
                if self.skip || self.detour == 1 {
                    press(input, Dik::ESCAPE, t);
                }
            }
            return Ok(None);
        }
        if !g.story.credits.is_empty() {
            if g.story.credits.len() < 300 || !self.snapshots.contains(file) {
                return Err("Lost film or credits".into());
            }
            if g.story.elapsed > 7800 {
                if let Some(frame) = self.frame(&format!("{file}-credits")) {
                    return Ok(Some(frame));
                }
                if self.skip || self.detour == 1 {
                    press(input, Dik::ESCAPE, t);
                }
            }
            return Ok(None);
        }
        if !g.startup || !self.snapshots.contains(&format!("{file}-credits")) {
            return Err("Credits failed to return to title.".into());
        }
        match g.shown_panel() {
            Panel::Start => {
                if let Some(frame) = self.frame(&format!("{file}-menu")) {
                    return Ok(Some(frame));
                }
                if self.detour == 1 {
                    self.detour = 2;
                }
                click_action(g, input, Action::Open(Panel::Saves), t)?;
            }
            Panel::Saves => {
                if let Some(frame) = self.frame(&format!("{file}-reload")) {
                    return Ok(Some(frame));
                }
                if self.detour == 0 {
                    self.detour = if end == Ending::Servitude { 1 } else { 2 };
                }
                click_action(g, input, Action::ReadSlot(11), t)?;
            }
            _ => return Err(format!("Wrong menu {:?}", g.shown_panel())),
        }
        Ok(None)
    }
    fn finale_test(&mut self, g: &mut Gate, h: &Handle, i: u8) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let s = &c.journey.story;
        let t = &s.cathedral;
        if !t.threshold || t.ending.is_some() {
            return Err("Invalid threshold".into());
        }
        let v = match i {
            107 if !t.duel => {
                if self.detour != 0 {
                    let saved = Campaign::read(&g.saves.as_ref().unwrap().join(resume::FINALE))?;
                    if saved.journey.story != *s || saved.final_humanity() != c.final_humanity() {
                        return Err("Finale save did not restore.".into());
                    }
                    if self.detour == 2 {
                        println!(
                            "Phase 60 verified. Humanity {}, {} lines, {} restores, {} attacks, {} retries, {} XP on the protected save. Film and credits verified.",
                            c.final_humanity(),
                            self.spoken,
                            self.restored + 1,
                            self.battles,
                            self.retries,
                            c.xp()
                        );
                        self.finished = true;
                        return Ok(None);
                    }
                }
                Event(95)
            }
            107 | 106 if i == 107 || t.zulo => {
                let key = if i == 107 { 96 } else { 117 };
                if !matches!(g.street_goal(),Some((Action::Target(k),_,_))if g.units[k].key==key) {
                    return Err(format!("Missing boss {key}."));
                }
                self.routes += 1;
                g.follow_objective(h);
                return Ok(None);
            }
            108 => {
                if s.sealed(108, 106).is_none() != t.help
                    || h.run(|r, _| {
                        (35..=42).all(|k| {
                            !r.gone[k]
                                && r.sim.things[k].disable_collide == (t.memories == 255)
                                && r.sim.things[k].camera_block != (t.memories == 255)
                        })
                    }) != Some(true)
                {
                    return Err("Memory iris or gate mismatch".into());
                }
                if !t.wall {
                    Event(21)
                } else if t.memories != 255 {
                    if t.memories.count_ones() == 4 && self.snapshots.insert("half-wall".into()) {
                        return self.mark_tunnel(g, "half-wall");
                    }
                    if g.sites.iter().filter(|s|matches!(s.kind,SiteKind::Prague(Event(k)) if k==27||(47..=53).contains(&k))).count()!=8-t.memories.count_ones() as usize{return Err("Duplicate head".into());}
                    Event(if self.alternate {
                        [27, 47, 48, 49, 53, 52, 51, 50]
                            .into_iter()
                            .find(|&k| t.wall_key(k))
                            .unwrap()
                    } else {
                        t.memory_key().unwrap()
                    })
                } else if !t.help {
                    Event(33)
                } else {
                    Door(P(106))
                }
            }
            106 if t.help => Event(129),
            _ => return Err(format!("Bad finale room {i}")),
        };
        self.interact(g, h, v)
    }
}
