use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn prison_test(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        i: u8,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let s = &c.journey.story;
        let p = &s.prison;
        if g.team() != 4 {
            return Err("Lost the coterie in custody".into());
        }
        let visit = match i {
            45 if s.tower.captured => return Ok(None),
            45 => Event(111),
            52 if !p.orsi => return Err("Missed Orsi".into()),
            52 if !p.free => {
                if self.detour == 0 {
                    self.detour = 1;
                    if self.alternate && !c.bag.sheathed {
                        g.act(h, Action::Plan(Plan::Sheathe));
                        return Ok(None);
                    }
                }
                if self.detour == 1 {
                    if self.alternate && g.hero().f.weapon != Weapon::Unarmed {
                        return Err("Still armed".into());
                    }
                    if !g.map.faces[545].locked {
                        return Err("Cell already open".into());
                    }
                    self.detour = 2;
                    return self.mark_tunnel(g, "in-cell");
                }
                if let Some(f) = self.frame("cell") {
                    return Ok(Some(f));
                }
                Event(363)
            }
            52 => {
                if g.map.faces[545].locked {
                    return Err("Still locked in".into());
                }
                if self.detour < 3 {
                    self.detour = 3;
                    return self.mark_tunnel(g, "released");
                }
                if !p.patrol { Event(364) } else { Door(P(51)) }
            }
            51 if !p.amulet => {
                if self.detour < 4 {
                    self.detour = 4;
                    if self.alternate && self.battles == 0 {
                        return Err("No encounter in the cells".into());
                    }
                    return self.mark_tunnel(g, "seal");
                }
                Event(203)
            }
            51 => {
                if self.detour < 5 {
                    self.detour = 5;
                    return self.mark_tunnel(g, "amulet");
                }
                if let Some(f) = self.frame("amulet") {
                    return Ok(Some(f));
                }
                Door(P(50))
            }
            50 if self.alternate && !p.war => Event(225),
            50 if self.alternate && !p.sword => Event(211),
            50 => {
                if self.alternate {
                    if !p.armory
                        || (0..g.team())
                            .map(|i| c.sheet(i).bag.count(Item::Ainkurn))
                            .sum::<u16>()
                            != 1
                    {
                        return Err("Armory item count".into());
                    }
                    if self.detour < 6 {
                        self.detour = 6;
                        return self.mark_tunnel(g, "sword");
                    }
                    if let Some(f) = self.frame("sword") {
                        return Ok(Some(f));
                    }
                }
                Door(P(49))
            }
            49 if !p.escaped => Event(302),
            49 => {
                if self.detour < 7 {
                    self.detour = 7;
                    return self.mark_tunnel(g, "lever");
                }
                if let Some(f) = self.frame("lever") {
                    return Ok(Some(f));
                }
                Door(P(41))
            }
            41 => {
                if !p.escaped
                    || !p.amulet
                    || !p.free
                    || !s.tower.captured
                    || s.sealed(41, 49).is_some()
                {
                    return Err(format!("Incomplete prison {p:?}"));
                }
                if self.detour < 8 {
                    self.detour = 8;
                    return self.mark_tunnel(g, "escaped");
                }
                if let Some(f) = self.frame("escaped") {
                    return Ok(Some(f));
                }
                println!(
                    "Phase 42 verified. {} voices, {} XP. {} attacks, {} retries, {} restores, {} routes. {p:?}",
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
