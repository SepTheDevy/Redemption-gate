use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn docks_test(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
        before: &Campaign,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let P(i) = c.journey.room else {
            return Err("Left the city".into());
        };
        let s = &c.journey.story;
        let d = &s.ny;
        if !s.voyage.arrived
            || !s.docks_valid(i)
            || g.team() != 3 + usize::from(d.samuel)
            || s.sealed(93, 103).is_none()
            || c.loot_seed != before.loot_seed
        {
            return Err(format!("Docks state lost: {d:?}"));
        }
        // A long route can trade excess rifle ammunition for vitae at
        // the two ordinary shops. Keep two boxes in reserve and verify
        // both sides of each sale through the on-screen controls.
        let trade = self.coverage == 2 && self.alternate;
        let batches = if trade {
            let hero = before.sheet(before.party.index(Person::Christof).unwrap());
            (hero.bag.count(Item::RifleAmmo).saturating_sub(44) / 22).min(12)
        } else {
            0
        };
        let sales = u32::from(batches) * 22;
        let flasks = (sales / 24) as u16;
        if let Some(v) = g.story.shop {
            if let Some(f) = self.frame(&format!("shop-{i}-{}", self.detour)) {
                return Ok(Some(f));
            }
            if trade
                && self.ordered.take().is_some_and(|(amount, stock)| {
                    let item = if v == Event(55) {
                        Item::RifleAmmo
                    } else {
                        Item::Flask
                    };
                    amount != c.bag.wealth() || stock != c.bag.count(item)
                })
            {
                return Err("Shop quantity or balance changed".into());
            }
            if v == Event(55) {
                if !g.story.market_ammo {
                    if g.stock(v).len() != 6
                        || !g.stock(v).iter().all(|(item, _, _)| item.gun().is_some())
                    {
                        return Err("Gun list mismatch".into());
                    }
                    click_action(g, input, Action::MarketPage, t)?;
                    return Ok(None);
                }
                if let Some(f) = self.frame("ammo") {
                    return Ok(Some(f));
                }
                if trade && c.party.lead == Person::Christof {
                    let cash = c.bag.wealth();
                    let initial = before
                        .sheet(before.party.index(Person::Christof).unwrap())
                        .bag
                        .wealth();
                    if cash < initial + sales {
                        click_action(g, input, Action::Trade(2, true), t)?;
                        self.ordered = Some((cash + 22, c.bag.count(Item::RifleAmmo) - 22));
                        return Ok(None);
                    }
                }
                if !self.alternate {
                    let pink = before.sheet(before.party.index(Person::Pink).unwrap());
                    if c.party.lead != Person::Pink {
                        return Err("Wrong buyer at Gun Haven".into());
                    }
                    if c.bag.wealth() == pink.bag.wealth() {
                        click_action(g, input, Action::Trade(3, false), t)?;
                        return Ok(None);
                    }
                    if c.bag.wealth() + 48 != pink.bag.wealth() || c.bag.count(Item::Shells) < 20 {
                        return Err("Gun Haven sale mismatch".into());
                    }
                }
            }
            if v == Event(33) && trade && self.detour == 7 {
                let cash = c.bag.wealth();
                let initial = before
                    .sheet(before.party.index(Person::Christof).unwrap())
                    .bag
                    .wealth();
                if c.party.lead != Person::Christof {
                    return Err("Supply order switched owner".into());
                }
                if cash > initial + sales % 24 {
                    click_action(g, input, Action::Trade(0, false), t)?;
                    self.ordered = Some((cash - 24, c.bag.count(Item::Flask) + 1));
                    return Ok(None);
                }
                println!("Restocked {flasks} flasks from {batches} rifle boxes. {cash} left.");
            }
            self.detour += 1;
            press(input, Dik::ESCAPE, t);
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
        // Before talking to the ambush trigger, a wounded passenger
        // can still drink and mend. Use their own remaining flasks,
        // never the four Samuel brings when the fight is over.
        if (i, self.detour) == (93, 1) && d.homeless && !d.ambush {
            let pink = c.party.index(Person::Pink).ok_or("Missing passenger")?;
            let f = g.units[pink].f;
            let sheet = c.sheet(pink);
            let stock = sheet.bag.count(Item::Flask);
            if f.wounds >= f.health() / 2
                && f.wounds > f.aggravated
                && let Some(v) = sheet.vitae()
                && (v.pool > 0 || stock > 0)
            {
                if pink != 0 {
                    g.act(h, Action::Focus(Person::Pink));
                } else if g.usable(Action::Heal) {
                    g.act(h, Action::Heal);
                } else if v.pool == 0 && g.usable(Action::Item(Item::Flask)) {
                    g.act(h, Action::Item(Item::Flask));
                } else if v.spent == 0 {
                    return Err(format!("Unable to prepare on the docks: {}", g.note));
                }
                return Ok(None);
            }
            if c.party.lead != Person::Christof {
                g.act(h, Action::Focus(Person::Christof));
                return Ok(None);
            }
        }
        let v = match (i, self.detour) {
            (93, 0) if !g.note.contains("Access codes required") => Door(P(103)),
            (93, 0) => {
                if let Some(f) = self.frame("locked") {
                    return Ok(Some(f));
                }
                self.detour = 1;
                return self.mark_tunnel(g, "closed");
            }
            (93, 1) if !d.george => Event(128),
            (93, 1) if !d.homeless => Event(120),
            (93, 1) if !d.ambush => Event(127),
            (93, 1) if !d.samuel => {
                let j = g
                    .units
                    .iter()
                    .position(|u| matches!(u.key, 126 | 130 | 131) && u.alive())
                    .ok_or("Samuel missing after battle")?;
                if g.alert(h, Some(j)) {
                    return Ok(None);
                }
                Event(127)
            }
            (93, 1) => {
                let sam = c.sheet(c.party.index(Person::Samuel).unwrap());
                if sam.bag.wealth() != 50
                    || sam.bag.count(Item::Flask) != 4
                    || sam
                        .vitae()
                        .is_none_or(|v| v.pool != 13 || v.potence != 0 || v.generation != 10)
                    || d.reward() != 125
                {
                    return Err("Samuel's sheet differs".into());
                }
                self.detour = 2;
                return self.mark_tunnel(g, "samuel");
            }
            (93, 2) if c.party.lead != Person::Samuel => {
                g.act(h, Action::Focus(Person::Samuel));
                return Ok(None);
            }
            (93, 2) => {
                g.field_action(h, Plan::Hide);
                if !g.silence() {
                    return Err("Silent approach failed".into());
                }
                self.detour = 3;
                return Ok(None);
            }
            (93, 3) => {
                if let Some(f) = self.frame("scout") {
                    return Ok(Some(f));
                }
                g.field_action(h, Plan::Hide);
                if g.silence() {
                    return Err("Silence persisted".into());
                }
                self.detour = 4;
                Door(P(109))
            }
            (93, 4) => Door(P(109)),
            (109, 4) if trade && c.party.lead != Person::Christof => {
                g.act(h, Action::Focus(Person::Christof));
                return Ok(None);
            }
            (109, 4) if !self.alternate && c.party.lead != Person::Pink => {
                g.act(h, Action::Focus(Person::Pink));
                return Ok(None);
            }
            (109, 4) => Event(55),
            (109, 5) => {
                self.detour = 6;
                return self.mark_tunnel(g, "supplies");
            }
            (109, 6) => Door(P(93)),
            (93, 6) if !g.note.contains("about the sewers") => Door(P(99)),
            (93, 6) => {
                self.detour = 7;
                Door(P(94))
            }
            (93, 7) => Door(P(94)),
            (94, 7) => {
                if let Some(f) = self.frame("uptown") {
                    return Ok(Some(f));
                }
                Door(P(111))
            }
            (111, 7) if trade && c.party.lead != Person::Christof => {
                g.act(h, Action::Focus(Person::Christof));
                return Ok(None);
            }
            (111, 7 | 8) => Event(33),
            (111, 9) => Door(P(94)),
            (94, 9) => Door(P(93)),
            (93, 9) => {
                if !(d.hank && d.emelia && d.goodbye && d.second && d.george && d.samuel)
                    || d.reward() != 200
                    || self.restored < 3
                    || s.floor(93).defeated.len() != 3
                {
                    return Err(format!("NY postconditions {d:?}"));
                }
                for p in [Person::Pink, Person::Christof, Person::Lily] {
                    let a = c.sheet(c.party.index(p).unwrap());
                    let b = before.sheet(before.party.index(p).unwrap());
                    if a.bag.wealth()
                        + if !self.alternate && p == Person::Pink {
                            48
                        } else {
                            0
                        }
                        != b.bag.wealth() + if p == Person::Christof { sales % 24 } else { 0 }
                    {
                        return Err("Unexpected shopping cost".into());
                    }
                }
                if let Some(f) = self.frame("company") {
                    return Ok(Some(f));
                }
                println!(
                    "Phase 54 verified. No purchases {}, {} voices, {} reloads, {} XP. {} attacks, {} retries. Samuel, George, both shops and locked warehouse.",
                    self.alternate && flasks == 0,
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
            _ => return Err(format!("NY {i} stage {} {d:?}", self.detour)),
        };
        self.interact(g, h, v)
    }
}
