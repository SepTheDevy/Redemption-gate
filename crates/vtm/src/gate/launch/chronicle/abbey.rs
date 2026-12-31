use super::*;
use Person::{Christof, Wilhem};
use Room::Place as P;
impl JourneyAudit {
    fn rearm(&mut self, g: &Gate, input: &mut Input, t: u32) -> Result<Option<String>, String> {
        match self.detour {
            0 => keypress(g, input, Bind::Inventory, t),
            1 => self.details(g, input, t, Item::Halberd)?,
            2 if !self.giving(g, input, t, Wilhem, Item::Halberd)? => return Ok(None),
            2 => (),
            3 => keypress(g, input, Bind::Inventory, t),
            4 => click_action(g, input, Action::Focus(Wilhem), t)?,
            5 => keypress(g, input, Bind::Inventory, t),
            6 => click_action(g, input, Action::Item(Item::Halberd), t)?,
            7 => {
                if !g.campaign.bag.worn(Item::Halberd) {
                    return Err("Failed to rearm Wilhem".into());
                }
                keypress(g, input, Bind::Inventory, t)
            }
            8 => click_action(g, input, Action::Focus(Christof), t)?,
            _ => unreachable!(),
        };
        self.detour += 1;
        Ok(self.frame(&format!("kit-{}", self.detour)))
    }

    pub(super) fn expedition(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
    ) -> Result<Option<String>, String> {
        if self.phase == 60 && (g.story.film.is_some() || !g.story.credits.is_empty() || g.startup)
        {
            return self.finale_screen(g, input, t);
        }
        if g.story.window_ms > 0 {
            if self.skip {
                press(input, Dik::ESCAPE, t);
                return Ok(None);
            }
            let name = match g.story.window_ms {
                3400..=7900 => "dream",
                9000..=10_900 => "nightmare",
                12_500..=14_900 => "running",
                15_500..=15_990 => "reveal",
                17_500..=19_900 => "embrace",
                23_500.. => "search",
                _ => return Ok(None),
            };
            return Ok(self.frame(&format!("window-{name}")));
        }
        if g.story.cathedral_ms > 0 {
            if !self.skip && g.campaign.journey.room == P(106) && g.story.cathedral_ms > 1 {
                let name = if g.story.cathedral_ms < 16300 {
                    "vukodlaktransform"
                } else {
                    "zulotransform"
                };
                if h.run(|r, _| {
                    r.world.things.iter().enumerate().any(|(i, f)| {
                        f.tmpl == name
                            && !r.gone[i]
                            && f.sector.is_some()
                            && f.sector == r.world.things[117].sector
                            && r.anims[i].is_some()
                    })
                }) != Some(true)
                {
                    return Err(format!("Missing {name} at {} ms", g.story.cathedral_ms));
                }
            }
            if self.phase == 59 && self.snapshots.insert("cinematic-cast".into()) {
                let previous = g.snapshot();
                g.blood_power(h, vitae::Power::Strength);
                if g.snapshot() != previous || g.usable(Action::Blood(vitae::Power::Strength)) {
                    return Err("Discipline spent during a scene.".into());
                }
            }
            if self.skip {
                press(input, Dik::ESCAPE, t);
            } else {
                if self.phase == 60
                    && g.campaign.journey.room == P(106)
                    && !matches!(g.story.cathedral_ms / 1000, 1 | 8 | 14 | 16 | 18 | 20)
                {
                    return Ok(None);
                }
                let tag = format!(
                    "cathedral-{}-{}",
                    g.campaign.journey.entry,
                    g.story.cathedral_ms / 1000
                );
                return Ok(self.frame(&tag));
            }
            return Ok(None);
        }
        if g.story.lift_ms > 0 {
            if self.skip {
                press(input, Dik::ESCAPE, t);
            } else if g.story.lift_ms > 9600 {
                return Ok(self.frame("landing"));
            } else if g.story.lift_ms > 4800 {
                return Ok(self.frame("lift"));
            }
            return Ok(None);
        }
        if g.story.skiff_ms > 0 {
            if self.skip {
                press(input, Dik::ESCAPE, t)
            } else if g.story.skiff_ms > 24_500 {
                return Ok(self.frame("gator"));
            } else if g.story.skiff_ms > 10_000 {
                return Ok(self.frame("crossing"));
            }
            return Ok(None);
        }
        if g.cinematic() {
            if self.phase == 43
                && !self.gate
                && g.campaign.journey.story.hex.chamber
                && g.campaign.journey.story.hex.erik.is_none()
            {
                let snap = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
                if snap.journey.story.hex != g.campaign.journey.story.hex
                    || !snap.party.has(Person::Erik)
                {
                    return Err("Lost the chamber checkpoint".into());
                }
                self.gate = true;
                self.restored += 1;
                g.reload = Some(snap);
                return Ok(None);
            }
            return self.lines(g, input, t);
        }
        if self.phase == 36 && self.check_turns && g.campaign.journey.room == P(12) {
            return self.serena_trial(g, h, input, t);
        }
        if self.phase == 38 && g.phase != Phase::Explore {
            return self.chantry_combat(g, h, input, t);
        }
        if self.phase == 56 && self.detour == 57 {
            if let Some(frame) = self.frame("covered-burst") {
                return Ok(Some(frame));
            }
            self.detour = 0;
            g.reload = Some(Campaign::read(
                &g.saves.as_ref().unwrap().join("before-drill.json"),
            )?);
            return Ok(None);
        }
        if self.phase == 56 && self.warehouse_fight(g, h)? {
            return Ok(None);
        }
        if g.phase != Phase::Explore {
            return self.fight(g, input, t, h);
        }
        if !g.ready() {
            return Ok(None);
        }
        if self.phase == 53 && g.campaign.journey.room == P(91) {
            return self.return_to_society(g, h, 91);
        }
        // Enter custody with the exact packs we left the church with.
        // Heal or share supplies only after checking everyone's inventory.
        if self.phase == 42 && g.campaign.journey.room == P(45) && !self.gate {
            return self.prison_test(g, h, 45);
        }
        // The cell check deliberately sheathes one weapon. Draw the party's
        // actual weapons after release instead of punching armoured guards.
        if self.phase == 42
            && self.gate
            && g.campaign.journey.story.prison.free
            && Self::draw_weapons(g, h)
        {
            return Ok(None);
        }
        // On the short route start with two draughts each. Deposit
        // the surplus through normal storage before the supplies check.
        if self.phase == 59
            && !self.alternate
            && g.campaign.journey.room == P(94)
            && !self.snapshots.contains("low-blood")
        {
            if g.campaign.bag.count(Item::Flask) > 2 {
                g.act(
                    h,
                    Action::Stash(Item::Flask, g.campaign.bag.count(Item::Flask) - 2),
                );
                return Ok(None);
            }
            if let Some(partner) = g
                .campaign
                .party
                .others
                .iter()
                .find(|p| p.bag.count(Item::Flask) > 2)
            {
                g.act(h, Action::Focus(partner.person));
                return Ok(None);
            }
            if g.campaign.party.lead != Person::Christof {
                g.act(h, Action::Focus(Person::Christof));
                return Ok(None);
            }
            self.snapshots.insert("low-blood".into());
        }
        if self.phase == 46 && self.ready_castle(g, h, input, t)? {
            return Ok(None);
        }
        if g.shown_panel() == Panel::World && (self.phase != 33 || self.detour >= 9) {
            // Select a wounded companion and use their own draughts and
            // allowed blood expenditure. No injected resources or dice.
            let need = |f: Fighter| f.wounds.saturating_sub(f.aggravated) >= 2;
            if self.phase >= 46 || self.phase >= 42 && self.coverage > 0 {
                // Re-distribute existing flasks to wounded companions through the give command.
                let supply = |k: usize| {
                    if k == 0 {
                        (g.campaign.vitae(), g.campaign.bag.count(Item::Flask))
                    } else {
                        let m = &g.campaign.party.others[k - 1];
                        (m.vitality, m.bag.count(Item::Flask))
                    }
                };
                let dry = |k: usize| {
                    let (v, stock) = supply(k);
                    v.is_some_and(|v| v.pool == 0)
                        && stock == 0
                        && (need(g.units[k].f) || (0..g.team()).any(|j| supply(j).1 >= 3))
                };
                if let Some(receiver) = (0..g.team()).find(|&k| dry(k))
                    && let Some(donor) = (0..g.team()).find(|&k| {
                        let (v, count) = supply(k);
                        // A thirsty actor should drink the last flask, not keep
                        // exchanging it with another empty party member.
                        count > 0 && (count > 1 || v.is_some_and(|p| p.pool > 0))
                    })
                {
                    let q = if donor == 0 {
                        Action::Give(g.units[receiver].person.unwrap(), Item::Flask)
                    } else {
                        Action::Focus(g.units[donor].person.unwrap())
                    };
                    g.act(h, q);
                    return Ok(None);
                }
            }
            if need(g.hero().f) && g.usable(Action::Heal) {
                keypress(g, input, Bind::Slot11, t);
                return Ok(None);
            }
            if let Some(v) = g.campaign.vitae() {
                if v.pool < 4 && g.usable(Action::Item(Item::Flask)) {
                    g.act(h, Action::Item(Item::Flask));
                    return Ok(None);
                }
                if need(g.hero().f) && v.pool > 0 && v.spent > 0 {
                    return Ok(None);
                }
            }
            for i in 1..g.team() {
                if need(g.units[i].f) {
                    let m = &g.campaign.party.others[i - 1];
                    if m.vitality.is_some_and(|v| v.pool > 0) || m.bag.count(Item::Flask) > 0 {
                        g.act(h, Action::Focus(m.person));
                        return Ok(None);
                    }
                }
            }
            if self.phase == 46
                && g.campaign.journey.room == P(73)
                && g.campaign.journey.story.castle.door
                && !g.campaign.journey.story.vozhd_down()
            {
                // Spend only existing blood. Leave at least one point for mending.
                if let Some(i) = (0..g.team()).find(|&k| {
                    let v = if k == 0 {
                        g.campaign.vitae()
                    } else {
                        g.campaign.party.others[k - 1].vitality
                    };
                    g.units[k].f.strength < 6 && v.is_some_and(|v| v.strength < 2 && v.pool >= 2)
                }) {
                    if i != 0 {
                        g.act(h, Action::Focus(g.units[i].person.unwrap()));
                    } else if g.usable(Action::Blood(vitae::Power::Strength)) {
                        g.act(h, Action::Blood(vitae::Power::Strength));
                    }
                    return Ok(None);
                }
            }
            if !(self.phase == 43 && self.detour == 7)
                && let Some((i, _)) =
                    g.units
                        .iter()
                        .take(g.team())
                        .enumerate()
                        .min_by_key(|(_, u)| {
                            if self.phase >= 46 {
                                u.f.wounds.saturating_sub(u.f.aggravated).div_ceil(2)
                                    + u8::from(u.person == Some(Person::Serena)) * 3
                                    + u8::from(!u.f.shield)
                            } else if self.phase >= 37 && !g.campaign.double_health {
                                // When equally hurt, let a mail-clad fighter lead rather
                                // than walking an unarmoured scout into the first blow.
                                2 * u.f.wounds + u8::from(u.f.armor == 0)
                            } else {
                                u.f.wounds.div_ceil(2)
                            }
                        })
                && i > 0
            {
                g.act(h, Action::Focus(g.units[i].person.unwrap()));
                return Ok(None);
            }
        }
        let c = &g.campaign;
        if self.phase == 33 && self.detour < 9 {
            return self.rearm(g, input, t);
        }
        let P(i) = c.journey.room else {
            return Err(format!("Unexpected {}.", c.title()));
        };
        let s = &c.journey.story;
        let f = s.floor(i);
        if g.units.iter().skip(g.team()).filter(|u| u.alive()).count()
            + f.defeated.len()
            + c.waiting()
            != c.population()
        {
            return Err(format!(
                "Population drift in room {i}. {} actors, {} defeated of {}.",
                g.units.len(),
                f.defeated.len(),
                c.population()
            ));
        }
        if self.phase != 49 && self.explore_room(g, h, i) {
            return Ok(None);
        }
        if self.phase == 53 {
            return self.return_to_society(g, h, i);
        }
        if matches!(self.phase, 59 | 60) {
            return self.cathedral_test(g, h, i);
        }
        if matches!(self.phase, 57 | 58) {
            return self.factory_test(g, h, i);
        }
        if self.phase == 56 {
            return self.warehouse_test(g, h, i);
        }
        if self.phase == 55 {
            return self.sewers_test(g, h, i, input, t);
        }
        if self.phase == 52 {
            return self.heart_test(g, h, input, t, i);
        }
        if self.phase == 51 {
            return self.temple_test(g, h, i);
        }
        if self.phase == 49 {
            return self.society_test(g, h, input, t, i);
        }
        if self.phase == 46 {
            return self.castle_test(g, h, i);
        }
        if self.phase == 43 {
            return self.hex_test(g, h, i);
        }
        if self.phase == 42 {
            return self.prison_test(g, h, i);
        }
        if self.phase == 41 {
            return self.tower_test(g, h, i);
        }
        if self.phase == 38 {
            return self.chantry(g, h, i);
        }
        if self.phase == 37 {
            return self.tunnels(g, input, t, h, i);
        }
        if self.phase == 36 {
            return self.vials(g, input, t, h, i);
        }
        if self.phase == 35 {
            return self.north(g, h, i);
        }
        self.abbey(g, input, t, i)
    }

    // On the return trip, operate the same map markers and chest rows as
    // the player. The next visit must find all six objects consumed.
    fn monastery_loot(&mut self, g: &mut Gate, input: &mut Input, t: u32) -> Result<bool, String> {
        let altar = g.campaign.journey.room == P(30);
        let keys: &[usize] = if altar {
            &[0, 249, 258, 248]
        } else {
            &[355, 350, 393, 394, 396, 352]
        };
        if altar {
            let opened = g.campaign.level().passages.contains(&0);
            let gifts = g
                .sites
                .iter()
                .filter(|s| matches!(s.key, 249 | 258) && !s.used)
                .count();
            if !opened && gifts != 0 {
                return Err("Offering available before the altar opened".into());
            }
            if opened && self.snapshots.insert("altar-open".into()) {
                if gifts != 2 {
                    return Err("Altar did not expose both offerings".into());
                }
                let checkpoint = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
                if !checkpoint.level().passages.contains(&0) {
                    return Err("Altar state not saved".into());
                }
                g.reload = Some(checkpoint);
                return Ok(true);
            }
        }
        if !altar && self.detour == 11 {
            if g.campaign.searched.len() != keys.len()
                || g.sites.iter().any(|s| keys.contains(&s.key))
            {
                return Err("A looted object returned to the Monastery".into());
            }
            if self.snapshots.insert("loot-return".into()) {
                println!(
                    "Monastery loot verified. Three chests, rubies, buckler and bracelets. Partial reload and return visit."
                );
            }
            return Ok(false);
        }
        if let Panel::Loot(i) = g.shown_panel() {
            let s = &g.sites[i];
            if s.key == 355 && self.snapshots.insert("split-chest".into()) {
                click_action(g, input, Action::Take(Some(Item::Silver)), t)?;
            } else if s.key == 355 && self.snapshots.insert("resume-chest".into()) {
                let checkpoint = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
                if checkpoint.searched != g.campaign.searched
                    || checkpoint.armoury != g.campaign.armoury
                    || s.loot.len() < 2
                {
                    return Err("Missing split chest checkpoint".into());
                }
                self.snapshots
                    .insert(format!("chest-contents-{:?}", s.loot));
                g.reload = Some(checkpoint);
            } else {
                if s.key == 355
                    && (!self
                        .snapshots
                        .contains(&format!("chest-contents-{:?}", s.loot))
                        || s.loot.iter().any(|p| p.0 == Item::Silver))
                {
                    return Err("Split chest reset".into());
                }
                click_action(g, input, Action::Take(None), t)?;
            }
            return Ok(true);
        }
        let Some((i, site)) = keys.iter().copied().find_map(|k| {
            g.sites
                .iter()
                .enumerate()
                .find(|(_, s)| s.key == k && !s.used)
        }) else {
            if g.campaign.searched.len() != if altar { 9 } else { keys.len() } {
                return Err(format!("Missing objects: {:?}", g.campaign.searched));
            }
            if altar && self.snapshots.insert("altar-taken".into()) {
                println!(
                    "Monastery II verified. Two altar offerings and the hidden chamber purse. Lever and reward state survived a reload."
                );
            }
            return Ok(false);
        };
        match g.shown_panel() {
            Panel::World => keypress(g, input, Bind::Map, t),
            Panel::Map => {
                let i = g.map.control_links.get(&i).copied().unwrap_or(i);
                let site = &g.sites[i];
                let step = format!(
                    "chest-{}-{}-{:?}-{}-{}",
                    site.key,
                    g.campaign.journey.story.abbey.heard,
                    g.hero().at.map(|v| v.round() as i32),
                    g.campaign.level().defeated.len(),
                    g.campaign.searched.len()
                );
                if self.snapshots.contains(&step) {
                    return Err(format!(
                        "Cannot reach {} #{}: {}",
                        site.name, site.key, g.note
                    ));
                }
                if map_site(g, input, i, t)? {
                    self.snapshots.insert(step);
                }
            }
            _ => {
                return Err(format!(
                    "Unexpected {:?} near {}.",
                    g.shown_panel(),
                    site.name
                ));
            }
        }
        Ok(true)
    }

    fn abbey(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        i: u8,
    ) -> Result<Option<String>, String> {
        if (29..=31).contains(&i)
            && let Some(f) = self.frame(&format!("monastery-{i}"))
        {
            return Ok(Some(f));
        }
        if i == 29
            && self.loot_test
            && let Panel::Loot(k) = g.shown_panel()
            && let Some(view) = self.frame(&format!(
                "chest-{}-contents-{}",
                g.sites[k].key,
                g.sites[k].loot.len()
            ))
        {
            return Ok(Some(view));
        }
        if ((i == 29 && self.detour >= 10) || (i == 30 && self.detour == 11))
            && self.loot_test
            && self.monastery_loot(g, input, t)?
        {
            return Ok(None);
        }
        if i == 30 && self.detour == 9 {
            self.detour = 10
        }
        if self.detour == 10 {
            if i == 15 {
                self.detour = 11
            } else {
                return self.door(
                    g,
                    input,
                    t,
                    match i {
                        30 => 29,
                        29 => 18,
                        18 => 15,
                        _ => return Err(format!("Reverse stairs {i}")),
                    },
                );
            }
        }
        if i == 31 {
            let c = &g.campaign;
            let s = &c.journey.story;
            let a = &s.abbey;
            if !a.key {
                let raised = &c.level().passages;
                let step = if !raised.contains(&2) {
                    2
                } else if !raised.contains(&178) {
                    178
                } else {
                    206
                };
                if let Some(f) = self.frame(&format!("grate-{step}")) {
                    let k = match g.street_goal() {
                        Some((Action::Site(i), _, _)) => g.sites[i].key,
                        other => return Err(format!("Missing gate direction {other:?}")),
                    };
                    let at = g.hero().at;
                    let blocked = |key| g.map.doors.iter().any(|d| d.key == key);
                    println!(
                        "At {at:?} via {k}, passages {raised:?}, upper locked {}, side locked {}",
                        blocked(178),
                        blocked(201)
                    );
                    if k != step
                        || blocked(1) == raised.contains(&2)
                        || blocked(178) == raised.contains(&178)
                        || blocked(201) == raised.contains(&177)
                    {
                        return Err(format!("Incorrect grate state, next {k}, expected {step}"));
                    }
                    return Ok(Some(f));
                }
            } else if let Some(f) = self.frame("grate-return") {
                println!("Bone key with passages {:?}", c.level().passages);
                if self.snapshots.contains("grate-178")
                    && g.map.doors.iter().any(|d| matches!(d.key, 1 | 178 | 201))
                {
                    return Err("Iron grate still closed after reaching the bone key".into());
                }
                return Ok(Some(f));
            }
            if let Some(f) = self.frame(&format!("study-{}-{}-{}", a.key, a.skull, a.unlocked)) {
                return Ok(Some(f));
            }
            if matches!(a.fragment, crate::gate::chronicle::Fragment::Ground(_)) && !self.gate {
                if let Some(f) = self.frame("fragment") {
                    return Ok(Some(f));
                }
                self.gate = true;
                g.reload = Some(Campaign::read(
                    &g.saves.as_ref().unwrap().join("autosave.json"),
                )?);
                return Ok(None);
            }
            if a.read {
                if self.detour != 11
                    || !self.gate
                    || !a.has_fragment()
                    || !a.challenged
                    || !s.floor(31).defeated.contains(&230)
                    || !c.valid()
                    || a.betrayed != self.alternate
                    || a.betrayed != a.apology
                {
                    return Err(format!("Custody check failed {a:?}"));
                }
                if let Some(f) = self.frame("nod") {
                    return Ok(Some(f));
                }
                println!(
                    "Phase 33 verified. {} voices, {} strikes, {} retries, {} XP. {}Mercurio and fragment recovery after reload. Defeats {:?}.",
                    self.spoken,
                    self.battles,
                    self.retries,
                    c.xp(),
                    if self.snapshots.contains("resume-abbey") {
                        "Monastery III resume, "
                    } else {
                        "Reverse crossing, both locks, "
                    },
                    [29, 30, 31].map(|n| s.floor(n).defeated.len())
                );
                self.finished = true;
                return Ok(None);
            }
        }
        self.guide(g, input, t)
    }
}
