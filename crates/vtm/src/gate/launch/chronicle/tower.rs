use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn tower_test(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        i: u8,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let s = &c.journey.story;
        let t = &s.tower;
        if g.team() != 4 {
            return Err("Lost the coterie on the roof".into());
        }
        let visit = match i {
            53 => Door(P(42)),
            42 => Door(P(41)),
            41 if c.journey.entry == 5 => {
                if t.climb != 4 {
                    return Err("Unrolled climb".into());
                }
                if self.detour == 2 {
                    self.detour = 3;
                    return self.mark_tunnel(g, "roof");
                }
                if self.alternate && self.detour == 3 {
                    self.detour = 4;
                    let k = g
                        .sites
                        .iter()
                        .position(|a| a.key == 517)
                        .ok_or("Missing attic return")?;
                    g.act(h, Action::Site(k));
                    self.routes += 1;
                    return Ok(None);
                }
                if let Some(f) = self.frame("roof") {
                    return Ok(Some(f));
                }
                Door(P(43))
            }
            41 if self.detour == 0 => {
                self.detour = 1;
                Event(9)
            }
            41 => {
                if !g.note.contains("Barred") {
                    return Err(format!("Main gate {}", g.note));
                }
                self.detour = 2;
                Door(P(57))
            }
            57 => Passage(5),
            43 => {
                if !t.sunrise || s.sealed(43, 41).is_none() {
                    return Err("Clock exit should be shut".into());
                }
                if let Some(f) = self.frame("clock") {
                    return Ok(Some(f));
                }
                if t.brake && t.levers == 2 && self.detour < 5 {
                    self.detour = 5;
                    return self.mark_tunnel(g, "clock-one");
                }
                if self.detour == 5 && !self.alternate {
                    self.detour = 6;
                    Event(112)
                } else {
                    s.destination(i)
                }
            }
            44 if self.detour < 7 && t.stones == 0 => {
                if let Some(f) = self.frame("descent") {
                    return Ok(Some(f));
                }
                Event(102)
            }
            44 => {
                if self.detour < 7 {
                    self.detour = 7;
                    return self.mark_tunnel(g, "stone");
                }
                if t.second_open()
                    && let Some(f) = self.frame("stones")
                {
                    return Ok(Some(f));
                }
                s.destination(i)
            }
            45 if !t.met => {
                if self.detour < 8 {
                    self.detour = 8;
                    return self.mark_tunnel(g, "luther");
                }
                if let Some(f) = self.frame("nave") {
                    return Ok(Some(f));
                }
                Event(116)
            }
            45 if t.bound == self.alternate => return Err(format!("Luther choice {t:?}")),
            45 if !t.dead => {
                if !t.unlocked {
                    Event(107)
                } else if t.shutter == 0
                    && let Some(give) = economy::share_load(g)
                {
                    g.act(h, give);
                    return Ok(None);
                } else if t.shutter != 0 && self.detour < 9 {
                    self.detour = 9;
                    return self.mark_tunnel(g, "west");
                } else if self.detour == 9 && t.remaining_ms > 0 {
                    return Ok(None);
                } else {
                    if self.detour == 9 {
                        self.detour = 10;
                        if let Some(f) = self.frame("shutter") {
                            if h.run(|r, _| distance(g.hero().at, r.camera.eye()) < 112.)
                                .unwrap_or(true)
                            {
                                return Err("Shutter camera inside the party".into());
                            }
                            return Ok(Some(f));
                        }
                    }
                    s.destination(i)
                }
            }
            45 if !t.captured => {
                if self.detour < 11 {
                    self.detour = 11;
                    return self.mark_tunnel(g, "before-capture");
                }
                Event(111)
            }
            45 | 52 => {
                if !t.glass
                    || !t.dead
                    || !t.shadows
                    || !t.first_open()
                    || !t.second_open()
                    || t.reward() != if self.alternate { 2000 } else { 2050 }
                {
                    return Err(format!("Invalid result {t:?}"));
                }
                if self.detour < 12 {
                    self.detour = 12;
                    return self.mark_tunnel(g, "captured");
                }
                println!(
                    "Phase 41 verified. {} voices, {} XP. {} attacks, {} retries, {} restores, {} routes. {t:?}",
                    self.spoken,
                    c.xp(),
                    self.battles,
                    self.retries,
                    self.restored,
                    self.routes
                );
                self.finished = true;
                return Ok(None);
            }
            _ => return Err(format!("Stranded in {i}")),
        };
        self.interact(g, h, visit)
    }
}
