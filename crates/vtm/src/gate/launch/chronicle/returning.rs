use super::*;
use Room::Place as P;
use prague::Visit::{self, *};
impl JourneyAudit {
    // Exercise optional side rooms via the regular interaction command.
    // Re-enter with the real autosave and inspect the persisted pickup IDs.
    pub(super) fn check_cache(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        room: u8,
        handles: &[usize],
        items: &[usize],
    ) -> Result<bool, String> {
        let checkpoint = format!("cache-{room}");
        for &key in handles {
            if !g.campaign.level().passages.contains(&key) {
                let i = g
                    .sites
                    .iter()
                    .position(|s| s.key == key && s.kind == SiteKind::Mechanism && !s.used)
                    .ok_or_else(|| format!("Missing switch {key} in {room}"))?;
                let i = g.map.control_links.get(&i).copied().unwrap_or(i);
                g.act(h, Action::Site(i));
                self.routes += 1;
                return Ok(true);
            }
        }
        for &key in items {
            if let Some((i, site)) = g
                .sites
                .iter()
                .enumerate()
                .find(|(_, s)| s.key == key && s.kind == SiteKind::Loot && !s.used)
            {
                if self.snapshots.contains(&checkpoint) {
                    return Err(format!("Loot {key} returned in {room}"));
                }
                if site.container {
                    return Err(format!("Expected loose item {key}"));
                }
                let id = g.map.pickups[&key].id.clone();
                if self.snapshots.insert(format!("{checkpoint}-first-{key}")) {
                    println!("Testing cache {room} / {key} / {}", site.name);
                }
                g.act(h, Action::Site(i));
                self.routes += 1;
                if g.walk.is_none() && !g.campaign.searched.contains_key(&id) {
                    return Err(format!("Cannot collect {room}/{key}: {}", g.note));
                }
                return Ok(true);
            }
        }
        if self.snapshots.insert(checkpoint.clone()) {
            let saved = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
            for &k in items {
                if !self.snapshots.contains(&format!("{checkpoint}-first-{k}"))
                    || !g
                        .map
                        .pickups
                        .get(&k)
                        .is_some_and(|p| saved.searched.contains_key(&p.id))
                {
                    return Err(format!("Missing {room}/{k} in saved cache"));
                }
            }
            g.reload = Some(saved);
            return Ok(true);
        }
        if self.snapshots.insert(format!("{checkpoint}-verified")) {
            println!(
                "Cache {room} passed. Controls {handles:?}, collected {items:?}, persisted after reload."
            );
        }
        Ok(false)
    }

    pub(super) fn interact(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        visit: Visit,
    ) -> Result<Option<String>, String> {
        let id = g
            .sites
            .iter()
            .position(|s| !s.used && s.kind == SiteKind::Prague(visit))
            .ok_or_else(|| format!("Missing {visit:?} in {}", g.campaign.title()))?;
        // Follow the same lever suggestion shown on the player's map.
        let id = g.map.control_links.get(&id).copied().unwrap_or(id);
        g.act(h, Action::Site(id));
        self.routes += 1;
        if let Event(key) = visit
            && let Some(u) = g.units.iter().find(|u| u.key == key)
        {
            log::debug!(
                "route {} to {visit:?} at {:?}: {} at {:?}, cell {}, engaged {}, sight {}, hero {:?}, walk {}, {}",
                self.routes,
                g.sites[id].at,
                u.name(),
                u.at,
                u.cell,
                u.engaged,
                g.map.sight(h, g.hero().at, u.at),
                g.hero().at,
                g.walk.is_some(),
                g.note
            );
        }
        // The place may belong to somebody who said his part and looks away.
        // Then no talk opens there and the party has to go for him.
        if g.walk.is_none()
            && !g.cinematic()
            && g.phase == Phase::Explore
            && let Event(key) = visit
            && let Some(i) = (g.team()..g.units.len()).find(|&i| {
                g.units[i].key == key && g.units[i].alive() && !g.units[i].kind.neutral()
            })
            && !g.walk_to(h, HERO, g.units[i].at, Goal::Enemy(i))
        {
            g.open_attack(h, i, Attack::Strike);
        }
        if g.walk.is_none()
            && !g.cinematic()
            && g.reload.is_none()
            && g.shown_panel() == Panel::World
            && g.note.starts_with("No route")
        {
            return Err(format!(
                "{} / {visit:?} unreachable from {:?} to {:?}",
                g.campaign.title(),
                g.hero().at,
                g.sites[id].at
            ));
        }
        Ok(None)
    }
    pub(super) fn discovered(g: &Gate, expected: &mut Campaign, now: &Campaign) {
        // The visibility budget uncovers a few more faces each frame,
        // even at rest. Only additions on this floor may happen here.
        // The file must still match the original checkpoint exactly.
        let level = g.level_name();
        if let Some(known) = now.notes.seen(&level) {
            for i in 0..g.map.faces.len() {
                if known.has(i) {
                    expected.notes.see(&level, i);
                }
            }
        }
    }
    pub(super) fn restore(&mut self, g: &mut Gate) -> Result<Option<String>, String> {
        let saved = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
        // A draught saves during input. The blood spending clock and party
        // formation may then advance before this check on the next frame.
        // First compare the file with the exact snapshot taken at save time.
        let now = g.snapshot();
        let mut expected = saved.clone();
        Self::discovered(g, &mut expected, &now);
        // The shop also displays the bag. Hover can clear the new-item dot
        // under the pointer between the purchase and this frame. Only allow
        // that one transition in the live comparison, never in the file.
        if g.story.shop.is_some()
            && let Some(s) = g.ui.hot.and_then(|(id, _)| g.ui.spot(id))
            && matches!(s.id, ui::spot::Id::Cell(..) | ui::spot::Id::Worn(..))
            && let Some(key) = s.key
            && !now.tags.unseen(key)
        {
            expected.tags.see(key);
        }
        let catch_up = |then: &mut crate::gate::vitae::Vitae, live: &crate::gate::vitae::Vitae| {
            then.elapsed(if live.spent == 0 {
                3000 - then.clock
            } else {
                live.clock.saturating_sub(then.clock)
            });
        };
        if let (Some(b), Some(live)) = (&mut expected.journey.vitae, now.vitae()) {
            catch_up(b, &live);
        }
        for (then, live) in expected.party.others.iter_mut().zip(&now.party.others) {
            then.at = live.at;
            if let (Some(b), Some(live)) = (&mut then.vitality, &live.vitality) {
                catch_up(b, live);
            }
        }
        if saved != g.checkpoint || expected != now {
            let a = serde_json::to_value(&expected).map_err(|e| e.to_string())?;
            let b = serde_json::to_value(&now).map_err(|e| e.to_string())?;
            let changed = differs(&a, Some(&b));
            return Err(format!(
                "Autosave mismatch in {}. File differs from checkpoint {}, live fields {changed}",
                g.campaign.title(),
                saved != g.checkpoint
            ));
        }
        self.restored += 1;
        g.reload = Some(saved);
        Ok(None)
    }
    pub(super) fn return_test(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
        start: &Campaign,
    ) -> Result<Option<String>, String> {
        let P(i) = g.campaign.journey.room else {
            return Err("Unexpected return area".into());
        };
        let j = &g.campaign.journey;
        if g.campaign.floors != start.floors
            || g.campaign.loot_seed != start.loot_seed
            || j.oath != start.journey.oath
            || g.team() != 2
        {
            return Err("Lost the first expedition, oath, companion or loot seed".into());
        }
        let s = &j.story;
        if let Some(v) = g.story.shop {
            let tag = format!("shop-{}", self.detour);
            if let Some(f) = self.frame(&tag) {
                return Ok(Some(f));
            }
            if self.detour == 1 {
                let item = g.unique(v).filter(|&item| g.in_stock(v, item));
                let row = item
                    .and_then(|item| g.rows(v).iter().position(|w| w.0 == item))
                    .ok_or("Missing unique item")?;
                // The monastery can already have given another copy.
                let held = item.map_or(0, |item| g.campaign.bag.count(item));
                self.ordered = Some((0, held + 1));
                click_action(g, input, Action::Trade(row, false), t)?;
                self.detour = 2;
                return Ok(None);
            }
            let due = self.ordered.map_or(1, |(_, held)| held);
            let kept = |item| !g.in_stock(v, item) && g.campaign.bag.count(item) == due;
            if !g.unique(v).is_some_and(kept) || s.city.stock != 1 {
                return Err(format!("Stock drift {}", g.note));
            }
            if self.detour == 2 {
                self.detour = 3;
                return self.restore(g);
            }
            if self.detour != 3 {
                return Err("Unrequested shop".into());
            }
            self.detour = 4;
            press(input, Dik::ESCAPE, t);
            return Ok(None);
        }
        if g.cinematic() {
            if let Some(talk) = g.story.talk.as_ref() {
                if talk.cue == Cue::VisitAnezka
                    && i == 20
                    && talk.speaker == "Anezka"
                    && let Some(f) = self.frame("visit")
                {
                    return Ok(Some(f));
                }
                if talk.cue == Cue::GolemCharge
                    && talk.waiting
                    && let Some(f) = self.frame("choice")
                {
                    return Ok(Some(f));
                }
            }
            return self.lines(g, input, t);
        }
        if !g.ready() {
            return Ok(None);
        }
        if g.phase != Phase::Explore {
            return self.fight(g, input, t, h);
        }
        match self.detour {
            0 if i != 12 => return self.guide(g, input, t),
            0 => {
                if !s.city.visited
                    || j.entry != 12
                    || !s.returning_nod()
                    || s.destination(i) != Door(P(6))
                {
                    return Err("Anezka visit lost the journal lead".into());
                }
                self.detour = 1;
                return self.interact(g, h, Door(P(13)));
            }
            1 | 3 => return self.interact(g, h, Smith),
            4 if i == 13 => return self.interact(g, h, Door(P(12))),
            4 if i == 12 => return self.interact(g, h, Door(P(11))),
            4 if i == 11 => return self.interact(g, h, Door(P(28))),
            4..=8 if i == 28 => {
                if g.units.len() != 2
                    || !s.floor(28).defeated.is_empty()
                    || j.entry != [0, 2, 1, 4, 3][self.detour as usize - 4]
                {
                    return Err(format!(
                        "Night passage {} / {} / {:?}",
                        self.detour, j.entry, g.note
                    ));
                }
                if self.detour == 4
                    && let Some(f) = self.frame("night-mine")
                {
                    return Ok(Some(f));
                }
                if self.detour == 8 {
                    self.detour = 9;
                    return self.interact(g, h, Door(P(11)));
                }
                let arrival = [2, 1, 4, 3][self.detour as usize - 4];
                let r = self.interact(g, h, Passage(arrival))?;
                self.detour += 1;
                return Ok(r);
            }
            9 if i != 6 => return self.guide(g, input, t),
            9 => {
                // Whoever stood in the way out of the abbey counts as well.
                let kills = |c: &Campaign| c.ledger().0.iter().map(|r| r.kills).sum::<u32>();
                let earned = if self.alternate { 550 } else { 500 } + kills(&g.campaign)
                    - kills(start).min(kills(&g.campaign));
                if !s.warned()
                    || s.returning_nod()
                    || s.city.stock != 1
                    || g.campaign.ledger().original() != start.ledger().original() + earned
                {
                    return Err(format!(
                        "Invalid handoff {:?} XP {}, {} earned of {earned}",
                        s.city,
                        g.campaign.xp(),
                        g.campaign.ledger().original() - start.ledger().original()
                    ));
                }
                self.detour = 10;
                return self.interact(g, h, Door(P(12)));
            }
            10 if i == 12 => {
                if s.city.too_late == self.alternate || !g.campaign.objective().contains("golem") {
                    return Err("Lost warning variant".into());
                }
                self.detour = 11;
                return self.interact(g, h, Door(P(6)));
            }
            11 if i == 6 => {
                self.detour = 12;
                return self.restore(g);
            }
            12 if i == 6 => return self.interact(g, h, Door(P(12))),
            12 if i == 12 => {
                if g.campaign.source_xp()
                    != start.source_xp() + if self.alternate { 55 } else { 50 }
                    || self.restored != 2
                    || j.story.city.stock != 1
                {
                    return Err("Repeat reward, lost purchase or reload".into());
                }
                if let Some(f) = self.frame("city") {
                    return Ok(Some(f));
                }
                println!(
                    "Phase 34 verified. {} voices, {} XP. Anezka, smith stock, four mine passages, two University visits. {:?}.",
                    self.spoken,
                    g.campaign.xp(),
                    s.city.warning
                );
                self.finished = true;
                return Ok(None);
            }
            _ => (),
        }
        Err(format!(
            "Unexpected {} step {} / {}",
            g.campaign.title(),
            self.detour,
            g.note
        ))
    }
}
