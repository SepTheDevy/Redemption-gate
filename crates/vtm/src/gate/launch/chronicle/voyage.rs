use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn voyage_test(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
        before: &Campaign,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let s = &c.journey.story;
        let a = &s.voyage;
        let dir = g.saves.as_ref().unwrap();
        let departure = dir.join("atlantic.json");
        if g.team() != 3
            || !s.heart.free
            || c.loot_seed != before.loot_seed
            || c.stash != before.stash
        {
            return Err("Ship manifest changed".into());
        }
        if g.playing_intro() {
            if !self.gate {
                if !a.dream || s.floor(92).defeated.len() != 2 || a.reward() != 150 {
                    return Err(format!("Premature departure: {a:?}"));
                }
                let at = g.snapshot();
                if at.clone().land().is_none() {
                    return Err("Voyage save rejected".into());
                }
                at.save(&departure)?;
                self.gate = true;
            }
            if self.skip {
                press(input, Dik::ESCAPE, t)
            } else if g.story.elapsed > 5200 {
                return Ok(self.frame("nyc-film"));
            }
            return Ok(None);
        }
        if g.story.ship_ms > 0 {
            if g.story.ship_ms > 280 {
                return Ok(self.frame("ambush"));
            }
            return Ok(None);
        }
        if g.cinematic() {
            return self.lines(g, input, t);
        }
        if g.phase != Phase::Explore {
            return self.fight(g, input, t, h);
        }
        if !g.ready() {
            return Ok(None);
        }
        let v = match c.journey.room {
            P(79) => Door(P(92)),
            P(92) if self.detour == 0 => {
                let old = Campaign::read(&dir.join(resume::LONDON))?;
                if old.journey.room != P(79)
                    || a.reward() != 100
                    || old.source_xp() + 10 != c.source_xp()
                    || old.party.size() != 3
                    || (0..g.team()).any(|i| {
                        let after = c.sheet(i);
                        let Some(j) = old.party.index(after.party.lead) else {
                            return true;
                        };
                        let passenger = old.sheet(j);
                        passenger.bag != after.bag
                            || passenger.belt != after.belt
                            || passenger.study != after.study
                            || passenger.spent_xp() != after.spent_xp()
                    })
                {
                    return Err("Last London checkpoint changed".into());
                }
                self.detour = 1;
                return self.mark_tunnel(g, "hold");
            }
            P(92) if self.alternate && self.detour == 1 => {
                self.detour = 2;
                Door(P(79))
            }
            P(92) if !a.ambush => {
                if let Some(frame) = self.frame("hold") {
                    return Ok(Some(frame));
                }
                if g.units.len() != g.team() || a.reward() != 100 {
                    return Err("Early attack or repeat boarding XP".into());
                }
                Event(42)
            }
            P(92) => {
                let Some(j) = g
                    .units
                    .iter()
                    .position(|u| matches!(u.key, 40 | 45) && u.alive())
                else {
                    return Err("Missing last Interpol conversation".into());
                };
                if self.detour < 3 {
                    self.detour = 3;
                    return self.mark_tunnel(g, "stowaways");
                }
                if g.alert(h, Some(j)) {
                    return Ok(None);
                }
                Event(39)
            }
            P(93) => {
                let left = Campaign::read(&departure)?;
                if !self.gate
                    || !a.arrived
                    || !s.voyage_valid(93)
                    || self.detour < 4 && !self.check_turns && self.restored < 1
                    || !self.skip && !self.snapshots.contains("nyc-film")
                {
                    return Err("Skipped a ship milestone".into());
                }
                let expected = left.clone().land().ok_or("Invalid crossing")?;
                for i in 0..g.team() {
                    let y = c.sheet(i);
                    let x = left.sheet(left.party.index(y.party.lead).ok_or("Missing passenger")?);
                    if x.study != y.study
                        || x.spent_xp() != y.spent_xp()
                        || (
                            x.party.lead,
                            &x.bag,
                            x.belt,
                            x.wounds,
                            x.bashing,
                            x.willpower,
                        ) != (
                            y.party.lead,
                            &y.bag,
                            y.belt,
                            y.wounds,
                            y.bashing,
                            y.willpower,
                        )
                        || x.vitae()
                            .map(|v| (v.pool, v.humanity, v.aggravated, v.generation))
                            != y.vitae()
                                .map(|v| (v.pool, v.humanity, v.aggravated, v.generation))
                    {
                        return Err(format!("Passenger {i} changed during landing"));
                    }
                }
                if c.journey.story != expected.journey.story
                    || c.source_xp() != left.source_xp()
                    || left.stash != c.stash
                    || !awakening::same_turn(&expected, c)
                {
                    return Err("The voyage altered the campaign".into());
                }
                if self.detour < 4 {
                    self.detour = 4;
                    return self.mark_tunnel(g, "arrival");
                }
                if let Some(f) = self.frame("arrival") {
                    return Ok(Some(f));
                }
                println!(
                    "Phase 53 verified. Film {}, {} voices, {} reloads, {} XP. {} attacks, {} retries. Cargo, ammunition, wounds, blood and journal intact.",
                    !self.skip,
                    self.spoken,
                    self.restored,
                    c.xp(),
                    self.battles,
                    self.retries
                );
                g.save(false);
                self.finished = true;
                return Ok(None);
            }
            _ => return Err(format!("Lost passage in {}", c.title())),
        };
        self.interact(g, h, v)
    }
}
