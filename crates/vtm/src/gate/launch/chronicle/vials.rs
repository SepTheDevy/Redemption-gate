use super::*;
use crate::gate::chronicle::Commission::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn vials(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
        i: u8,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let s = &c.journey.story;
        if g.team() != 3
            || !c.party.has(Person::Serena)
            || g.units
                .iter()
                .take(3)
                .filter(|u| u.person == Some(Person::Serena))
                .count()
                != 1
            || g.turns.len() != 2
        {
            return Err("Lost the third sheet".into());
        }
        let n = c.party.index(Person::Serena).unwrap();
        let serena = c.sheet(n);
        if g.units[n].f.fortitude != Gate::equipped_fighter(&serena, 0).fortitude
            || g.units[n].f.fortitude < 1
            || serena.vitae().unwrap().potence != 0
        {
            return Err("Invalid Serena sheet".into());
        }
        match s.court.progress {
            Haven if i == 18 && self.detour == 0 => {
                self.detour = 1;
                g.save(false);
                return self.restore(g);
            }
            Haven if i == 18 => {
                if let Some(f) = self.frame("three") {
                    return Ok(Some(f));
                }
                if self.detour == 1 {
                    self.detour = 2;
                    g.act(h, Action::Focus(Person::Serena));
                    return Ok(None);
                }
                if c.party.lead != Person::Serena {
                    return Err("Focus failed".into());
                }
            }
            Haven if self.alternate && !s.court.met_josef && i == 12 => {
                return self.interact(g, h, Door(P(21)));
            }
            Haven if self.alternate && !s.court.met_josef && i == 21 => {
                return self.interact(g, h, Event(133));
            }
            Ready if g.shown_panel() == Panel::Training => {
                if let Some(f) = self.frame("advance") {
                    return Ok(Some(f));
                }
                click_action(g, input, Action::AdvanceStory, t)?;
                return Ok(None);
            }
            Quest if i == 23 => {
                if s.court.accord == self.alternate {
                    return Err("Audience outcome".into());
                }
                if let Some(f) = self.frame("prince") {
                    return Ok(Some(f));
                }
            }
            Asked if i == 21 && self.detour == 2 => {
                if !(0..g.team()).any(|i| g.kit_bag(i).count(Item::Flask) > 0) {
                    return Err("Ordinary blood test missing".into());
                }
                self.detour = 3;
                return self.interact(g, h, Event(105));
            }
            Asked if i == 21 && self.detour == 3 => {
                self.detour = 4;
                return self.restore(g);
            }
            Carrying if i == 6 && self.detour == 4 => {
                self.detour = 5;
                return self.restore(g);
            }
            Carrying if i == 6 && self.detour == 5 => {
                if g.shown_panel() != Panel::Inventory {
                    keypress(g, input, Bind::Inventory, t);
                    return Ok(None);
                }
                if let Some(f) = self.frame("vessel") {
                    return Ok(Some(f));
                }
                self.detour = 6;
                keypress(g, input, Bind::Inventory, t);
                return Ok(None);
            }
            Carrying if i == 21 && self.detour == 6 => {
                self.detour = 7;
                g.snapshot()
                    .save(&g.saves.as_ref().unwrap().join("exchange.json"))?;
                return self.restore(g);
            }
            Delivered => {
                if i != 21
                    || self.detour != 7
                    || s.court.met_josef != self.alternate
                    || s.court.reward() != 250
                {
                    return Err(format!("Exchange failed {:?} / {}", s.court, self.detour));
                }
                if self.restored == 4 {
                    return self.restore(g);
                }
                let mut before = Campaign::read(&g.saves.as_ref().unwrap().join("exchange.json"))?;
                // Josef returns the sealed sample's reward, never party blood.
                // Account for his one-off gift before comparing the whole bag.
                if !before.owns_relic(Item::LongCount) {
                    let site = before.loot_site("relic", 105);
                    before.receive(&site, Item::LongCount, 1);
                }
                if c.source_xp() != before.source_xp() + 10
                    || c.vitae() != before.vitae()
                    || c.bag != before.bag
                    || c.party
                        .others
                        .iter()
                        .zip(&before.party.others)
                        .any(|(x, y)| x.vitality != y.vitality || x.bag != y.bag)
                {
                    return Err("Consumed a party resource".into());
                }
                if let Some(f) = self.frame("tunnels") {
                    return Ok(Some(f));
                }
                println!(
                    "Phase 36 verified. {} voices, {} XP. Three sheets, prior meeting {}, {} restores. Sealed quest sample only.",
                    self.spoken,
                    c.xp(),
                    s.court.met_josef,
                    self.restored
                );
                self.finished = true;
                return Ok(None);
            }
            _ => (),
        }
        self.interact(g, h, s.destination(i))
    }
}
impl JourneyAudit {
    pub(super) fn serena_trial(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        use vitae::Power::*;
        if g.phase == Phase::Defeat {
            return Err("Lost the practice encounter".into());
        }
        if !g.ready() {
            return Ok(None);
        }
        // The two neutral knights have no bounty. Earlier optional
        // objectives change the incoming XP, so compare to this run.
        let (starting_xp, raised_at) = *self
            .knight_trial
            .get_or_insert_with(|| (g.campaign.source_xp(), None));
        if let Some(raised) = raised_at {
            if h.run(|r, _| r.scene.game_ms)
                .unwrap_or_default()
                .saturating_sub(raised)
                < 800
            {
                return Ok(None);
            }
            if self.effects_test && !self.snapshots.contains("power-Hordes-impact") {
                return Err("Missing Shambling Hordes impact".into());
            }
            self.knight_trial = Some((starting_xp, None));
            return self.restore(g);
        }
        if g.phase != Phase::Explore {
            if !(0..3).all(|n| g.order.contains(&n)) {
                return Err(format!("Missing participant {:?}", g.order));
            }
            if let Some(f) = self.frame("initiative3") {
                return Ok(Some(f));
            }
            self.gate = true;
            return self.fight(g, input, t, h);
        }
        if g.campaign.party.lead != Person::Serena {
            g.act(h, Action::Focus(Person::Serena));
            return Ok(None);
        }
        if !g.auspex() {
            let before = g.campaign.vitae();
            g.act(h, Action::Blood(Senses));
            if before != g.campaign.vitae() {
                return Err("Auspex cost blood".into());
            }
            if !g.auspex() || g.hero().acted {
                return Err("Auspex is reflexive".into());
            }
            return Ok(None);
        }
        let count = g.campaign.level().defeated.len();
        if count == 1
            && !g
                .campaign
                .journey
                .remains(g.campaign.level().defeated[0])
                .is_some_and(|d| d.raised)
        {
            let v = g.campaign.vitae().unwrap();
            if v.allowance() == 0 {
                return Ok(None);
            }
            let k = g.campaign.level().defeated[0];
            let at = g.campaign.journey.remains(k).ok_or("Missing body")?.at;
            if distance(g.hero().at, at) > 6. * METRE || !g.map.sight(h, g.hero().at, at) {
                if !g.walk_to(h, HERO, at, Goal::Ground) {
                    return Err("Cannot reach body".into());
                }
                return Ok(None);
            }
            if self.detour >= 14 {
                return Err(format!("Unable to raise knight / {}", g.note));
            }
            self.detour += 1;
            g.act(h, Action::Blood(Hordes));
            if !g.campaign.journey.remains(k).unwrap().raised {
                return Ok(None);
            }
            if g.campaign.vitae().unwrap().pool + 1 != v.pool {
                return Err("Blood limit".into());
            }
            self.knight_trial = Some((
                starting_xp,
                Some(
                    h.run(|r, _| r.scene.game_ms)
                        .ok_or("Missing casting clock")?,
                ),
            ));
            return Ok(None);
        }
        if count == 1
            && let Some(f) = self.frame("horde")
        {
            return Ok(Some(f));
        }
        if count == 2 && self.gate {
            if g.campaign.source_xp() != starting_xp
                || g.campaign.level().defeated[0] == g.campaign.level().defeated[1]
                || !g
                    .campaign
                    .journey
                    .remains(g.campaign.level().defeated[0])
                    .is_some_and(|d| d.raised)
            {
                return Err(format!(
                    "Defeats {:?}, original XP {starting_xp} -> {}, raised knight must persist",
                    g.campaign.level().defeated,
                    g.campaign.source_xp()
                ));
            }
            println!(
                "Phase 36 verified. Three initiative slots, Auspex, raised knight and second fight. {} XP.",
                g.campaign.xp()
            );
            self.finished = true;
            return Ok(None);
        }
        let i = (g.team()..g.units.len())
            .filter(|&n| g.units[n].alive())
            .min_by_key(|&n| g.range(n) as u32)
            .ok_or("No knight")?;
        if g.range(i) < 120. && g.alert(h, Some(i)) {
            return Ok(None);
        }
        if !g.walk_to(h, HERO, g.units[i].at, Goal::Enemy(i)) {
            return Err("Knight route".into());
        }
        Ok(None)
    }
}
