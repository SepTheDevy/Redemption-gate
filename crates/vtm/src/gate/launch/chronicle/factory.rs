use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn factory_test(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        i: u8,
    ) -> Result<Option<String>, String> {
        // Partners' current wounds and positions live on the units. Test
        // the same synchronized sheets that a save would actually write.
        let c = &g.snapshot();
        let j = &c.journey;
        let s = &j.story;
        let f = &s.factory;
        let entry = j.entry;
        let alt = self.alternate;
        if !s.factory_valid(i)
            || !s.warehouse.exposed
            || !s.warehouse.ledger
            || g.team() != 4
            || c.party.has(Person::Pink)
            || !c.party.has(Person::Wilhem)
            || !c.party.valid(c)
        {
            return Err(format!(
                "Party or clue drift {i}/{entry} {f:?} party={} factory={} ledger={}",
                c.party.valid(c),
                s.factory_valid(i),
                s.warehouse.ledger
            ));
        }
        if self.check_turns && self.detour == 0 && i == 98 && entry == 6 {
            self.detour = 5;
        }
        if f.tossed && i == 98 && f.answer == 0 && !self.snapshots.contains("sisters-ground") {
            if h.run(|r, _| {
                (107..=109).all(|k| {
                    !r.gone[k] && r.anims[k].is_some() && r.world.things[k].motion_set.is_some()
                })
            }) != Some(true)
            {
                return Err("A sister is missing at the lift.".into());
            }
            return Ok(self.frame("sisters-ground"));
        }
        if let Some(frame) = self.frame(&format!("factory-{i}-{entry}")) {
            return Ok(Some(frame));
        }
        let opened = |k| c.level().opened.contains(&k);
        if self.phase == 58 {
            if (s.sealed(94, 106).is_none()) != (f.answer != 0)
                || s.sealed(113, 110).is_none() != f.fred
                || s.sealed(94, 114).is_none() != f.palette
                || s.sealed(94, 98).is_none() != f.permit
            {
                return Err(format!("Barclay exit drift {f:?}"));
            }
            let first = |this: &mut Self, key: &str| this.snapshots.insert(key.to_owned());
            match i {
                94 if !f.fred && first(self, "try-storage") => {
                    return self.interact(g, h, Door(P(114)));
                }
                94 if !f.fred && !self.snapshots.contains("storage-locked") => {
                    if !g.note.contains("Storage /") {
                        return Err(format!("Storage failed to lock {}", g.note));
                    }
                    return Ok(self.frame("storage-locked"));
                }
                94 if !f.fred && !self.snapshots.contains(Cue::NoInvite.file()) => {
                    return self.interact(g, h, Door(P(98)));
                }
                113 if !f.fred && first(self, "try-lift") => {
                    return self.interact(g, h, Door(P(110)));
                }
                113 if !f.fred && !self.snapshots.contains("desk-locked") => {
                    if !g.note.contains("Penthouse /") {
                        return Err(format!("Lift failed to lock {}", g.note));
                    }
                    return Ok(self.frame("desk-locked"));
                }
                113 if f.fred && !f.penthouse && first(self, "desk") => {
                    return self.mark_tunnel(g, "desk");
                }
                113 if f.fred && !f.penthouse && !self.snapshots.contains(Cue::FredBack.file()) => {
                    return self.interact(g, h, Event(43));
                }
                110 if f.palette && first(self, "palette") => {
                    return self.mark_tunnel(g, "palette");
                }
                114 if f.safe && !self.snapshots.contains(Cue::AlexandraBack.file()) => {
                    return self.interact(g, h, Event(12));
                }
                114 if f.easel && first(self, "painting") => {
                    if h.run(|r, _| {
                        !r.gone[9]
                            && r.world.things[9].model.as_deref() == Some(&b"easelEmpty.nod"[..])
                    }) != Some(true)
                        || g.sites.iter().any(|t| t.kind == SiteKind::Prague(Event(9)))
                    {
                        return Err("Easel was not emptied.".into());
                    }
                    return self.mark_tunnel(g, "painting");
                }
                94 if f.permit && !f.inside && first(self, "invitation") => {
                    return self.mark_tunnel(g, "invitation");
                }
                98 if f.tossed && f.answer != 0 && first(self, "sisters-saved") => {
                    return self.mark_tunnel(g, "sisters");
                }
                98 if f.tossed
                    && f.answer != 0
                    && !self.snapshots.contains(Cue::TripletsBack.file()) =>
                {
                    return self.interact(g, h, Event(104));
                }
                94 if f.answer != 0 => {
                    for k in [
                        "storage-locked",
                        "desk-locked",
                        "palette",
                        "painting",
                        "invitation",
                        "sisters-saved",
                        Cue::NoInvite.file(),
                        Cue::FredBack.file(),
                        Cue::AlexandraBack.file(),
                        Cue::TripletsBack.file(),
                    ] {
                        if !self.snapshots.contains(k) {
                            return Err(format!("Missed {k}"));
                        }
                    }
                    if s.scene_for(94) != Some("UTWN_40_1.nsd") {
                        return Err("Uptown did not switch".into());
                    }
                }
                _ => (),
            }
        }
        let v = match i {
            94 if !f.fred => Door(P(113)),
            113 if !f.fred => Event(43),
            113 if !f.palette => Door(P(110)),
            110 if !f.palette => Event(15),
            110 => Door(P(113)),
            113 => Door(P(94)),
            94 if !f.easel => Door(P(114)),
            114 if !f.met => Event(11),
            114 if !f.safe && g.story.alarm_ms < 500 => return Ok(None),
            114 if !f.safe => return Err(format!("Storage failed to engage at {:?}", g.hero().at)),
            114 if !f.easel => Event(9),
            114 => Door(P(94)),
            94 if !f.permit => Event(147),
            94 if !f.inside || self.detour == 4 => {
                if self.detour == 4 {
                    self.detour = 5;
                }
                Door(P(98))
            }
            98 if f.tossed && f.answer == 0 => Event(104),
            98 if f.tossed => Door(P(94)),
            98 if self.detour == 4 => Door(P(94)),
            98 if alt
                && entry == 0
                && self.detour == 5
                && !self.snapshots.contains("factory-return") =>
            {
                let mut before =
                    Campaign::read(&g.saves.as_ref().unwrap().join("exit-factory.json"))?;
                let mut after = g.snapshot();
                for who in [
                    Person::Christof,
                    Person::Lily,
                    Person::Samuel,
                    Person::Wilhem,
                ] {
                    let mut a = before.party.index(who).ok_or("Missing leaving actor")?;
                    before.swap_sheet(a);
                    a = after.party.index(who).ok_or("Missing returning actor")?;
                    after.swap_sheet(a);
                    let traits = |v: vitae::Vitae| {
                        (v.generation, v.potence, v.celerity, v.presence, v.humanity)
                    };
                    if before.bag != after.bag
                        || before.belt != after.belt
                        || before.vitae().map(traits) != after.vitae().map(traits)
                    {
                        return Err(format!(
                            "Equipment, charges or powers changed on exit for {who:?}"
                        ));
                    }
                }
                for k in 95..=98 {
                    if s.floor(k) != before.journey.story.floor(k) {
                        return Err("Lost floor state on exit".into());
                    }
                }
                return Ok(self.frame("factory-return"));
            }
            98 if self.detour == 3 => match entry {
                0 | 1 => {
                    self.detour = 4;
                    return self.mark_tunnel(g, "exit-factory");
                }
                2 | 3 => Passage(2),
                4 | 5 => Passage(4),
                _ => Passage(6),
            },
            95..=97 if self.detour == 3 => Passage(0),
            98 if entry < 6 => s.factory_landing(entry),
            95 if !opened(113) => Event(113),
            95 if self.detour == 0 => {
                self.detour = 1;
                return self.mark_tunnel(g, "line-one");
            }
            96 if !opened(151) => Event(151),
            96 if self.detour == 1 => {
                self.detour = 2;
                return self.mark_tunnel(g, "line-two");
            }
            97 if !opened(108) => Event(108),
            95..=97 => Passage(1),
            98 if self.detour == 2 => {
                self.detour = if alt && self.phase == 57 { 3 } else { 5 };
                return self.mark_tunnel(g, "office-landing");
            }
            98 if !f.office => Event(106),
            98 if g.story.alarm_ms < 500 => return Ok(None),
            98 => return Err(format!("Office failed to engage at {:?}", g.hero().at)),
            94 if f.answer != 0 => {
                if f.answer != if alt { 2 } else { 1 }
                    || self.detour != 5
                    || f.reward() != 25450
                    || !s.floor(98).defeated.contains(&106)
                {
                    return Err(format!("Office outcome {f:?}, detour {}", self.detour));
                }
                if let Some(frame) = self.frame("cathedral-lead") {
                    return Ok(Some(frame));
                }
                let kills: usize = (95..=98).map(|k| s.floor(k).defeated.len()).sum();
                println!(
                    "Phase {} verified. Reply {}, {} down, {} lines, {} restores, {} attacks, {} retries, {} XP.",
                    self.phase,
                    f.answer,
                    kills,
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
            _ => return Err(format!("Unexpected factory {i}/{entry} {f:?}")),
        };
        self.interact(g, h, v)
    }
}
