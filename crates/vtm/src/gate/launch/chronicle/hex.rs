use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn hex_test(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        i: u8,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let s = &c.journey.story;
        let a = &s.hex;
        if !s.prison.amulet
            || !s.prison.escaped
            || g.team() != 4 - usize::from(a.erik.is_some())
            || s.sealed(58, 59).is_none() != a.accepted
            || a.fled != s.floor(59).defeated.contains(&63)
            || a.journal && !a.fled
        {
            return Err(format!("Order or roster mismatch {a:?}"));
        }
        let visit = match i {
            41 => Door(P(46)),
            46 if self.alternate && self.detour == 0 || a.accepted && !a.journal => Door(P(42)),
            46 => Door(P(47)),
            42 if a.journal || !a.accepted && self.detour > 0 => Door(P(46)),
            42 => Door(P(58)),
            58 if !a.accepted && self.detour == 0 && g.story.seal_ms == 0 => Door(P(59)),
            58 if !a.accepted => {
                self.detour = 1;
                if let Some(art) = self.frame("closed") {
                    return Ok(Some(art));
                }
                Door(P(42))
            }
            58 if a.journal => Door(P(42)),
            58 => Door(P(59)),
            47 if !a.accepted || a.journal && !a.reported => Event(37),
            47 if !a.journal => {
                if self.detour < 2 {
                    self.detour = 2;
                    return self.mark_tunnel(g, "commission");
                }
                Door(P(46))
            }
            47 if self.alternate && !a.tome => Event(35),
            47 => {
                if self.detour < 11 {
                    self.detour = 11;
                    return self.mark_tunnel(g, "returned");
                }
                if !a.reported
                    || a.found != 7
                    || a.inlaid != 7
                    || !a.duel
                    || a.erik.is_none()
                    || a.reclaimed != self.alternate
                    || c.party.has(Person::Erik)
                {
                    return Err(format!("Invalid journal return {a:?}"));
                }
                if let Some(art) = self.frame("returned") {
                    return Ok(Some(art));
                }
                println!(
                    "Phase 43 verified. {} voices, {} XP. {} attacks, {} retries, {} restores, {} routes. Found {} placed {}. Orvus {}. Erik's effects {}. Seal {}, lab {}, library {}, gargoyles {}, Virstania {}.",
                    self.spoken,
                    c.xp(),
                    self.battles,
                    self.retries,
                    self.restored,
                    self.routes,
                    a.found,
                    a.inlaid,
                    a.reported,
                    a.reclaimed,
                    a.seal,
                    a.labs,
                    a.library,
                    a.gargoyles,
                    a.virstania
                );
                self.finished = true;
                return Ok(None);
            }
            59 if a.open() == g.map.faces[224].locked => {
                return Err("Seal collision out of sync".into());
            }
            59 if a.journal => {
                if self.detour < 10 {
                    self.detour = 10;
                    return self.mark_tunnel(g, "journal");
                }
                Door(P(58))
            }
            59 if a.fled && self.alternate && !a.reclaimed => Event(55),
            59 if a.fled => {
                if self.detour < 9 {
                    self.detour = 9;
                    return self.mark_tunnel(g, "fled");
                }
                if let Some(art) = self.frame("journal") {
                    return Ok(Some(art));
                }
                Event(56)
            }
            59 if a.chamber => {
                let k = if a.duel { 63 } else { 53 };
                let Some(u) = g.units.iter().find(|u| u.key == k && u.alive()) else {
                    return Err(format!("Missing {k} in the upper chamber"));
                };
                if !matches!(g.street_goal(),Some((Action::Target(i),_,_)) if g.units[i].key==u.key)
                {
                    return Err("Missing confrontation route".into());
                }
                if self.detour < 8 {
                    self.detour = 8;
                    return self.mark_tunnel(g, "transformed");
                }
                if let Some(art) = self.frame(if a.duel { "elder" } else { "gargoyle" }) {
                    return Ok(Some(art));
                }
                self.routes += 1;
                g.follow_objective(h);
                return Ok(None);
            }
            59 if a.open() => {
                if self.detour < 7 {
                    self.detour = 7;
                    return self.mark_tunnel(g, "all-three");
                }
                if self.alternate && c.party.lead != Person::Erik {
                    g.act(h, Action::Focus(Person::Erik));
                    return Ok(None);
                }
                if let Some(art) = self.frame("open") {
                    return Ok(Some(art));
                }
                Event(54)
            }
            59 if self.detour < 3 => {
                if g.story.seal_ms == 0 {
                    return self.interact(g, h, Event(58));
                }
                if let Some(art) = self.frame("ward") {
                    return Ok(Some(art));
                }
                self.detour = 3;
                return self.mark_tunnel(g, "sealed");
            }
            59 if self.alternate && !a.seal => Event(54),
            59 if a.found != a.inlaid && (!self.alternate || a.found == 7) => {
                if let Some(art) = self.frame("inlay") {
                    return Ok(Some(art));
                }
                Event(58)
            }
            59 => {
                let count = a.found.count_ones() as u8;
                if self.detour < count + 3 {
                    self.detour = count + 3;
                    return self.mark_tunnel(g, if count == 1 { "one" } else { "two" });
                }
                let list = if self.alternate {
                    [(61, 4), (60, 1), (62, 2)]
                } else {
                    [(60, 1), (62, 2), (61, 4)]
                };
                let n = list
                    .into_iter()
                    .find(|&(_, bit)| a.found & bit == 0)
                    .unwrap()
                    .0;
                Door(P(n))
            }
            62 if self.alternate && !a.library && self.detour >= 6 => {
                self.routes += 1;
                g.walk_to(h, HERO, [-988., 1256., 0.], Goal::Ground);

                return Ok(None);
            }
            60..=62 => {
                let (bit, key, ret) = match i {
                    60 => (1, 156, 159),
                    61 => (4, 311, 339),
                    _ => (2, 296, 315),
                };
                if a.found & bit == 0 {
                    if a.found.count_ones() == 2 && self.detour < 6 {
                        self.detour = 6;
                        return self.mark_tunnel(g, "last-wing");
                    }
                    Event(key)
                } else {
                    Event(ret)
                }
            }
            _ => return Err(format!("Unplanned stop {i}")),
        };
        self.interact(g, h, visit)
    }
}
