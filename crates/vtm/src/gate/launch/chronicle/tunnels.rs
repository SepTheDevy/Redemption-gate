use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn mark_tunnel(
        &mut self,
        g: &mut Gate,
        tag: &str,
    ) -> Result<Option<String>, String> {
        g.save(false);
        g.snapshot()
            .save(&g.saves.as_ref().unwrap().join(format!("{tag}.json")))?;
        self.restore(g)
    }

    pub(super) fn tunnels(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        tick: u32,
        h: &Handle,
        i: u8,
    ) -> Result<Option<String>, String> {
        if self.loot_test
            && i == 38
            && g.campaign.journey.entry == 2
            && g.campaign.journey.story.tunnels.aftermath
            && self.check_cache(g, h, i, &[3, 4, 2], &[185, 186])?
        {
            return Ok(None);
        }
        let c = &g.campaign;
        let s = &c.journey.story;
        let t = &s.tunnels;
        if g.team() != 3 || !c.party.has(Person::Serena) || s.sealed(24, 37).is_none() != t.shortcut
        {
            return Err("Party or shortcut drift".into());
        }
        let entry = c.journey.entry;
        let leg = match i {
            36 | 37 if !self.snapshots.contains(c.title()) => return Ok(self.frame(c.title())),
            37 if self.alternate && !t.shortcut && self.detour <= 1 => {
                self.detour = 1;
                Door(P(24))
            }
            24 if self.detour == 1 && t.shortcut => {
                self.detour = 2;
                return self.mark_tunnel(g, "alley");
            }
            24 if self.detour == 2 => Door(P(37)),
            37 if self.detour == 2 => {
                self.detour = 3;
                Event(135)
            }
            38 if self.restored == u8::from(self.alternate) && entry == 0 => {
                return self.mark_tunnel(g, "crossing");
            }
            38 if entry == 0 && self.alternate && self.detour == 3 => {
                self.detour = 4;
                Door(P(37))
            }
            37 if matches!(self.detour, 4 | 5) => {
                self.detour = 5;
                Door(P(36))
            }
            36 if matches!(self.detour, 5 | 6) => {
                self.detour = 6;
                Door(P(21))
            }
            21 if self.detour == 6 => {
                self.detour = 7;
                Door(P(36))
            }
            38 if entry == 11 && self.detour == 7 => {
                self.detour = 8;
                Event(43)
            }
            38 if entry == 10 && self.detour == 8 => {
                self.detour = 9;
                return self.mark_tunnel(g, "loop");
            }
            38 if entry == 14 && !self.snapshots.contains("maze") => return Ok(self.frame("maze")),
            38 if t.aftermath && !t.arm && !self.snapshots.contains("vault") => {
                let shot = self.frame("vault");
                g.snapshot()
                    .save(&g.saves.as_ref().unwrap().join("vault.json"))?;
                return Ok(shot);
            }
            38 if t.arm => {
                if !self.gate {
                    self.gate = true;
                    return self.mark_tunnel(g, "arm");
                }
                if !self.snapshots.contains("reliquary") {
                    if g.shown_panel() != Panel::Inventory {
                        keypress(g, input, Bind::Inventory, tick);
                        return Ok(None);
                    }
                    return Ok(self.frame("reliquary"));
                }
                if g.shown_panel() == Panel::Inventory {
                    keypress(g, input, Bind::Inventory, tick);
                    return Ok(None);
                }
                Door(P(37))
            }
            37 if t.arm => Door(P(if self.alternate { 24 } else { 36 })),
            23 if t.reported => {
                if self.alternate && (self.detour < 9 || !t.shortcut || self.restored < 4) {
                    return Err("Failed to return through both exits and restore the loop".into());
                }
                if !t.arm || !t.aftermath || !t.met || !s.floor(38).defeated.contains(&211) {
                    return Err("Skipped Václav".into());
                }
                let path = g.saves.as_ref().unwrap().join("report.json");
                if !self.snapshots.contains("report") {
                    g.snapshot().save(&path)?;
                    return Ok(self.frame("report"));
                }
                let before = Campaign::read(&path)?;
                if before.xp() != c.xp() || t.mercy == self.alternate || t.reward() != 1000 {
                    return Err(format!("Report drift {t:?}"));
                }
                if self.detour < 10 {
                    self.detour = 10;
                    return self.mark_tunnel(g, "paid");
                }
                if self.detour == 10 {
                    self.detour = 11;
                    Event(29)
                } else {
                    println!(
                        "Phase 37 verified. {} voices, {} XP. {} enemies, {} reloads, shortcut {}. One report.",
                        self.spoken,
                        c.xp(),
                        (36..=38).map(|k| s.floor(k).defeated.len()).sum::<usize>(),
                        self.restored,
                        t.shortcut
                    );
                    self.finished = true;
                    return Ok(None);
                }
            }
            38 => s.maze_goal(entry),
            _ => s.destination(i),
        };
        self.interact(g, h, leg)
    }
}
