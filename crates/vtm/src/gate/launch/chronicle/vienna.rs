use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn vienna_test(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
        before: &Campaign,
    ) -> Result<Option<String>, String> {
        let P(i) = g.campaign.journey.room else {
            return Err("Left Vienna".into());
        };
        let s = &g.campaign.journey.story;
        let v = &s.vienna;
        if g.team() != 4 || g.phase != Phase::Explore || !s.departure.crossed {
            return Err(format!("Vienna party or guard alarm in {i}"));
        }
        if g.story.shop.is_some() {
            if !v.smith || i != 56 || g.stock(Smith).len() != 6 {
                return Err("Wrong shop state".into());
            }
            if let Some(f) = self.frame("friedrich") {
                return Ok(Some(f));
            }
            if self.detour == 2 && before.bag.wealth() >= 4 {
                if !self.snapshots.contains("bought") {
                    click_action(g, input, Action::Trade(5, false), t)?;
                    return Ok(self.frame("bought"));
                }
                if g.campaign.bag.count(Item::Arrow) != before.bag.count(Item::Arrow) + 8
                    || g.campaign.bag.wealth() + 4 != before.bag.wealth()
                {
                    return Err("Trade did not deliver".into());
                }
            }
            self.detour += 1;
            press(input, Dik::ESCAPE, t);
            return Ok(None);
        }
        if g.cinematic() {
            if g.story
                .talk
                .as_ref()
                .is_some_and(|t| t.cue == Cue::HausGate)
            {
                self.gate = true;
            }
            return self.lines(g, input, t);
        }
        if g.shown_panel() == Panel::Training {
            if let Some(f) = self.frame("church") {
                return Ok(Some(f));
            }
            self.detour = 1;
            press(input, Dik::ESCAPE, t);
            return Ok(None);
        }
        if !g.ready() {
            return Ok(None);
        }
        if matches!(i, 41 | 42) && g.units.len() != 4 + g.campaign.population() {
            return Err("Lost watchmen".into());
        }
        let visit = match (i, self.detour) {
            (40, 0) => Door(P(55)),
            (55, 0) => Coffin,
            (55, 1) => Door(P(40)),
            (40, 1) => Door(P(42)),
            (42, 1) => {
                self.detour = 2;
                Door(P(56))
            }
            (56, 2 | 3) => Smith,
            (56, 4) => Door(P(42)),
            (42, 4) => Door(P(53)),
            (53, 4) => {
                self.detour = 5;
                Door(P(54))
            }
            (53, 5) => {
                if !g.note.contains("sisters") {
                    return Err(format!("Expected locked door, got {}", g.note));
                }
                self.detour = 6;
                Door(P(42))
            }
            (42, 6) => Door(P(58)),
            (58, 6) => {
                self.detour = 7;
                Event(53)
            }
            (58, 7) if !self.gate => Event(53),
            (58, 7) => Door(P(42)),
            (42, 7) => Door(P(41)),
            (41, 7) => {
                if g.campaign.journey.entry != 0 {
                    return Err("Wrong east gate".into());
                }
                if let Some(f) = self.frame("watch") {
                    return Ok(Some(f));
                }
                self.detour = 8;
                Door(P(46))
            }
            (46, 8) => Door(P(48)),
            (48, 8) => {
                self.detour = 9;
                Keeper
            }
            (48, 9) if !v.invited => Event(56),
            (48, 9) => {
                if s.quest_object().is_none() {
                    return Err("No invitation".into());
                }
                self.detour = 10;
                return self.mark_tunnel(g, "invited");
            }
            (48, 10) => Door(P(46)),
            (46, 10) => Door(P(42)),
            (42, 10) => {
                let k = g
                    .sites
                    .iter()
                    .position(|s| s.kind == SiteKind::Prague(Door(P(41))) && s.key == 513)
                    .ok_or("Missing west gate")?;
                g.act(h, Action::Site(k));
                self.routes += 1;
                return Ok(None);
            }
            (41, 10) => {
                if g.campaign.journey.entry != 1 {
                    return Err("Wrong west gate".into());
                }
                self.detour = 11;
                Door(P(53))
            }
            (53, 11) => Door(P(54)),
            (54, 11) => {
                self.detour = 12;
                return self.mark_tunnel(g, "party");
            }
            (54, 12) if !v.mission => Event(40),
            (54, 12) => {
                if !v.arrived || !v.met || v.agreed != self.alternate || s.quest_object().is_some()
                {
                    return Err(format!("Party outcome {v:?}"));
                }
                if let Some(f) = self.frame("reception") {
                    return Ok(Some(f));
                }
                self.detour = 13;
                return self.mark_tunnel(g, "mission");
            }
            (54, 13) => {
                self.detour = 14;
                Event(43)
            }
            (54, 14) => {
                self.detour = 15;
                Event(40)
            }
            (54, 15) => Door(P(53)),
            (53, 15) => {
                if !v.haus_seen
                    || !self.gate
                    || self.restored != 3
                    || !v.church
                    || !v.smith
                    || !v.mission
                    || g.campaign.source_xp()
                        != before.source_xp() + 10 + 5 * u32::from(self.alternate)
                    || s.destination(i) != Door(P(42))
                {
                    return Err(format!(
                        "Wrong Vienna outcome {v:?} {} -> {} {:?}",
                        before.xp(),
                        g.campaign.xp(),
                        s.destination(i)
                    ));
                }
                println!(
                    "Phase 40 verified. {} voices, {} XP. Three reloads, both gates, locked mansion, party. {v:?}",
                    self.spoken,
                    g.campaign.xp()
                );
                self.finished = true;
                return Ok(None);
            }
            _ => {
                return Err(format!(
                    "Unexpected room {i}, route {} / {}",
                    self.detour, g.note
                ));
            }
        };
        self.interact(g, h, visit)
    }
}
