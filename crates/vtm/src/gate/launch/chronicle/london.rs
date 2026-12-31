use super::economy::{purse, same_goods};
use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn london_test(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
        before: &Campaign,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let P(i) = c.journey.room else {
            return Err("Left London".into());
        };
        let s = &c.journey.story;
        let l = &s.london;
        if !s.escaped()
            || !s.london_valid(i)
            || g.team() != 1 + usize::from(l.pink)
            || g.phase != Phase::Explore
            || s.sealed(79, 80).is_none()
            || s.sealed(79, 92).is_none()
            || s.sealed(79, 85).is_none() && !l.pink
            || s.legacy != before.journey.story.legacy
            || c.loot_seed != before.loot_seed
        {
            return Err(format!("State drift {i}/{l:?}"));
        }
        let stage = self.detour;
        if let Some(v) = g.story.shop {
            if let Some(f) = self.frame(&format!("shop-{i}-{stage}")) {
                return Ok(Some(f));
            }
            if v == Event(65) && l.pink {
                if !g.story.market_ammo {
                    click_action(g, input, Action::MarketPage, t)?;
                    return Ok(None);
                }
                if let Some(f) = self.frame("ammo") {
                    return Ok(Some(f));
                }
                if c.party.lead != Person::Pink {
                    return Err("Missing customer".into());
                }
                // The others' coins are in the same purse on the new screen.
                let own = purse(before);
                if purse(c) == own + 500 {
                    click_action(g, input, Action::Trade(3, false), t)?;
                    return Ok(None);
                }
                if purse(c) != own + 452 || c.bag.count(Item::Shells) != 20 {
                    return Err("Ammunition charge drift".into());
                }
            }
            self.detour += 1;
            press(input, Dik::ESCAPE, t);
            return Ok(None);
        }
        if g.cinematic() {
            return self.lines(g, input, t);
        }
        if g.shown_panel() == Panel::Training {
            if !g.at_coffin() {
                return Err("Lost the London coffin".into());
            }
            if let Some(f) = self.frame("coffin") {
                return Ok(Some(f));
            }
            press(input, Dik::ESCAPE, t);
            self.detour = 9;
            return Ok(None);
        }
        if !g.ready() {
            return Ok(None);
        }
        if !l.intro {
            return Err("West entrance missed".into());
        }
        if let Some(f) = self.frame(&format!("street-{i}-{}", l.pink)) {
            return Ok(Some(f));
        }
        let v = match (i, stage) {
            (78, 0) if !l.mugger => Event(53),
            (78, 0) => {
                self.detour = if self.alternate { 1 } else { 3 };
                return self.mark_tunnel(g, "clothes");
            }
            (78, 1) => Door(P(90)),
            (90, 1) => Event(53),
            (90, 2) => Door(P(78)),
            (78, 2) => Door(P(79)),
            (79, 2) => {
                if l.update || l.otto || l.front || s.sealed(79, 85).is_none() {
                    return Err("Opened theatre early".into());
                }
                Event(65)
            }
            (79, 3) => Door(P(78)),
            (78, 3) => Door(P(91)),
            (91, 3) => Event(45),
            (91, 4) if !l.pink => Event(48),
            (91, 4) => {
                let k = c.party.index(Person::Pink).unwrap();
                let p = c.sheet(k);
                if p.bag.load(Gun::Shotgun).total() != 6
                    || p.bag.count(Item::Flask) != 4
                    || p.vitae().unwrap().generation != 8
                    || purse(c) != purse(before) + 500
                    || g.sites
                        .iter()
                        .any(|a| a.kind == SiteKind::Prague(Event(48)))
                {
                    return Err("Pink duplicated or missing gear".into());
                }
                self.detour = 5;
                return self.mark_tunnel(g, "pink");
            }
            (91, 5) => Door(P(78)),
            (78, 5) if l.modern => Door(P(90)),
            (90, 5) => Event(53),
            (90, 6) if !self.gate => Door(P(78)),
            (78, 6) if !self.alternate => {
                self.gate = true;
                Door(P(90))
            }
            (90, 6) => Event(53),
            (90, 7) => Door(P(78)),
            (78, 6 | 7) => {
                self.detour = 7;
                Door(P(79))
            }
            (79, 7) if !l.feeding => {
                g.act(h, Action::Move([-1727., -784., 384.]));
                self.routes += 1;
                return Ok(None);
            }
            (79, 7) if c.party.lead != Person::Pink => {
                g.act(h, Action::Focus(Person::Pink));
                return Ok(None);
            }
            (79, 7) => Event(65),
            (79, 8) if c.party.lead == Person::Pink => {
                g.act(h, Action::Focus(Person::Christof));
                return Ok(None);
            }
            (79, 8) => Door(P(84)),
            (84, 8) => Coffin,
            (84, 9) => {
                self.detour = 10;
                return self.mark_tunnel(g, "haven");
            }
            (84, 10) => Door(P(79)),
            (79, 10) if !l.front => Door(P(85)),
            (79, 10) => {
                self.detour = 11;
                return self.mark_tunnel(g, "theatre");
            }
            (79, 11) => Door(P(78)),
            (78, 11) => Door(P(91)),
            (91, 11) => {
                if g.sites
                    .iter()
                    .any(|a| a.kind == SiteKind::Prague(Event(48)))
                {
                    return Err("Second Pink".into());
                }
                self.detour = 12;
                Door(P(78))
            }
            (78, 12) => Door(P(79)),
            (79, 12) => {
                if !l.modern
                    || !l.update
                    || !l.van
                    || !l.otto
                    || !l.front
                    || !l.feeding
                    || l.answer != self.alternate
                    || l.reward() != if self.alternate { 350 } else { 250 }
                    || c.party.lead != Person::Christof
                    || c.sheet(1).bag.count(Item::Shells) != 20
                    || !same_goods(&c.bag, &before.bag)
                    || purse(c) != purse(before) + 500 - 48
                    || before.source_xp() + l.reward() / 10 != c.source_xp()
                    || self.restored < 4
                {
                    return Err(format!(
                        "London outcome {l:?} {} -> {} XP, awards {} + {} -> {}, purse {} -> {}, {} shells, {} reloads, leader {:?}, bags {}",
                        before.xp(),
                        c.xp(),
                        before.source_xp(),
                        l.reward(),
                        c.source_xp(),
                        purse(before),
                        purse(c),
                        c.sheet(1).bag.count(Item::Shells),
                        self.restored,
                        c.party.lead,
                        super::super::differs(
                            &serde_json::to_value(&before.bag).unwrap_or_default(),
                            serde_json::to_value(&c.bag).ok().as_ref()
                        )
                    ));
                }
                if let Some(f) = self.frame("east") {
                    return Ok(Some(f));
                }

                println!(
                    "Phase 50 verified. Sumner first {}, {} voices, {} reloads, {} XP. Pink, clothes, supplies, coffin, distinct locks. {:?}",
                    self.alternate,
                    self.spoken,
                    self.restored,
                    c.xp(),
                    l
                );
                g.save(false);
                self.finished = true;
                return Ok(None);
            }
            _ => return Err(format!("London {i} stage {stage} {l:?}")),
        };
        self.interact(g, h, v)
    }
}
