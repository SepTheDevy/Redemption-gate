use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn heart_test(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        input: &mut Input,
        t: u32,
        i: u8,
    ) -> Result<Option<String>, String> {
        if self.loot_test && i == 82 && self.check_cache(g, h, i, &[2], &[153])? {
            return Ok(None);
        }
        let c = &g.campaign;
        let s = &c.journey.story;
        let a = &s.heart;
        if !s.heart_valid(i)
            || !s.temple.heart
            || g.team() != 3
            || s.sealed(79, 80).is_some()
            || s.sealed(79, 92).is_none() != a.free
            || s.quest_object().is_some() != a.carried()
        {
            return Err(format!("Heart state drift {i}, {a:?}"));
        }
        if (80..=83).contains(&i)
            && let Some(f) = self.frame(&format!("tower-{i}"))
        {
            return Ok(Some(f));
        }
        if (80..=83).contains(&i) && self.detour < i - 79 && !a.found {
            self.detour = i - 79;
            return self.mark_tunnel(g, &format!("tower-{i}"));
        }
        if a.carried() && i == 83 {
            if self.detour < 5 {
                self.detour = 5;
                return self.mark_tunnel(g, "heart");
            }
            if !self.snapshots.contains("protected") {
                if g.shown_panel() != Panel::Inventory {
                    keypress(g, input, Bind::Inventory, t);
                    return Ok(None);
                }
                return Ok(self.frame("protected"));
            }
            if g.shown_panel() == Panel::Inventory {
                keypress(g, input, Bind::Inventory, t);
                return Ok(None);
            }
        }
        if i == 89 && a.barter && !a.decided() && self.detour < 7 {
            if !g
                .units
                .iter()
                .any(|u| u.key == 161 && u.kind == Kind::Resident(Resident::Cobra))
            {
                return Err("Missing cobra".into());
            }
            self.detour = 7;
            return self.mark_tunnel(g, "cobra");
        }
        if a.pink && i == 79 && a.free {
            if self.detour < 8 {
                self.detour = 8;
                return self.mark_tunnel(g, "london-end");
            }
            let v = c
                .sheet(c.party.index(Person::Christof).unwrap())
                .vitae()
                .unwrap();
            if a.drained() == self.alternate
                || !a.decided()
                || v.generation != if self.alternate { 9 } else { 8 }
                || a.reward() != if self.alternate { 17150 } else { 17450 }
                || !s.floor(89).defeated.contains(&161)
                || (!self.check_turns && (self.restored < 8 || !s.floor(80).opened.contains(&241)))
                || !g
                    .sites
                    .iter()
                    .any(|e| e.kind == SiteKind::Prague(Door(P(92))))
            {
                return Err(format!(
                    "Bad heart result {a:?} / {} reloads",
                    self.restored
                ));
            }
            if let Some(f) = self.frame("docks") {
                return Ok(Some(f));
            }

            println!(
                "Phase 52 verified. {} voices, {} reloads, {} XP. {} attacks, {} retries. Generation {}, Humanity {}. {a:?}",
                self.spoken,
                self.restored,
                c.xp(),
                self.battles,
                self.retries,
                v.generation,
                v.humanity
            );
            g.save(false);
            self.finished = true;
            return Ok(None);
        }
        if (80..=89).contains(&i) && !a.barter && !g.rules.sneaking && g.can_plan(Plan::Hide) {
            g.act(h, Action::Plan(Plan::Hide));
            return Ok(None);
        }
        let v = match i {
            80 if !s.floor(80).opened.contains(&241) => Event(241),
            81 if !s.floor(81).opened.contains(&196) => Event(196),
            82 if !s.floor(82).opened.contains(&148) => Event(148),
            79 if !a.found && self.detour == 0 && !self.gate => {
                self.gate = true;
                return self.mark_tunnel(g, "east");
            }
            89 if a.barter && !a.decided() => {
                let j = g
                    .units
                    .iter()
                    .position(|u| u.key == 161 && u.alive())
                    .ok_or("Cobra is gone")?;
                self.routes += 1;
                if g.alert(h, Some(j)) {
                    return Ok(None);
                }
                Event(161)
            }
            _ => s.heart_goal(i).1,
        };
        self.interact(g, h, v)
    }
}
