//! Exercise the live trainer in the apartment and the same sheet after a reload.
use super::*;
use Room::Place as P;
use inventory::Bag;
use prague::Visit::{Coffin, Door};
use ui::gesture::DOUBLE;

/// What the group can spend. The new trade window puts everybody's coins into
/// one purse, so only the sum says whether a price was charged correctly.
pub(super) fn purse(c: &Campaign) -> u32 {
    let others = c.party.others.iter().map(|m| m.bag.wealth());
    c.bag.wealth() + others.sum::<u32>()
}

/// The same things in both bags. The coins move to whoever goes shopping.
pub(super) fn same_goods(now: &Bag, before: &Bag) -> bool {
    let bare = |bag: &Bag| {
        let mut bag = bag.clone();
        // An heirloom comes to its owner by itself, on whatever walk it is due.
        for heirloom in Item::RELICS.iter().filter(|i| i.heir().is_some()) {
            if before.count(*heirloom) == 0 && bag.count(*heirloom) == 1 {
                bag.take(*heirloom);
            }
        }
        for coin in [Item::Silver, Item::Gold] {
            while bag.count(coin) > 0 {
                bag.take(coin);
            }
        }
        bag
    };
    bare(now) == bare(before)
}

/// While the load halves the leader's pace: hand the heaviest spare thing to
/// whoever carries least.
pub(super) fn share_load(g: &Gate) -> Option<Action> {
    if g.hero().f.mods.speed_divisor == 1 {
        return None;
    }
    let c = &g.campaign;
    let spare = c.bag.order.iter().filter(|&&i| c.bag.spare(i) > 0);
    let item = *spare.max_by_key(|i| i.weight())?;
    let friend = c.party.others.iter();
    let friend = friend.min_by_key(|m| m.bag.weight_tenths())?;
    Some(Action::Give(friend.person, item))
}

impl JourneyAudit {
    /// Broken armour is gone for good. After a fight the best spare goes on,
    /// as the sheet tells a player. The leader hands out what the others lack.
    pub(super) fn dress(&mut self, g: &Gate) -> Option<Action> {
        let c = &g.campaign;
        // The way back out of the mines compares the whole bag.
        if self.phase == 29
            || g.phase != Phase::Explore
            || g.shown_panel() != Panel::World
            || g.cinematic()
            || g.reload.is_some()
            || !g.ready()
        {
            return None;
        }
        let bare = |b: &inventory::Bag| b.get(inventory::Slot::Body).is_none();
        let lead = (c.party.lead, &c.bag);
        let others = c.party.others.iter().filter(|m| !m.waiting);
        for (who, bag) in std::iter::once(lead).chain(others.map(|m| (m.person, &m.bag))) {
            if !bare(bag) {
                continue;
            }
            let own = bag.spare_armor();
            let Some(i) = own.or_else(|| c.bag.spare_armor()) else {
                continue;
            };
            // One try each, so a refusal cannot hold up the story.
            let n = bag.count(i) + c.bag.count(i);
            let tried = format!("dress-{}-{who:?}-{i:?}-{n}", self.phase);
            if !self.snapshots.insert(tried) {
                continue;
            }
            return Some(if who == c.party.lead {
                Action::Item(i)
            } else if own.is_none() {
                Action::Give(who, i)
            } else {
                self.led.get_or_insert(c.party.lead);
                Action::Focus(who)
            });
        }
        self.led
            .take()
            .filter(|&p| p != c.party.lead)
            .map(Action::Focus)
    }
    // A real, badly wounded group after escaping the cells. Inspect
    // individual stock, give one flask, reload and drink on its new owner.
    fn share_stock(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        before: &Campaign,
        h: &Handle,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let item = Item::Flask;
        let who = before
            .party
            .others
            .iter()
            .find(|p| p.vitality.is_some_and(|v| v.pool == 0) && p.bag.count(item) == 0)
            .ok_or("Expected an empty companion pack")?
            .person;
        let give = Action::Give(who, item);
        match self.detour {
            0 => keypress(g, input, Bind::Inventory, t),
            1 => {
                if let Some(frame) = self.frame("pack") {
                    return Ok(Some(frame));
                }
                self.details(g, input, t, item)?;
            }
            2 => {
                if let Some(frame) = self.frame("flask") {
                    return Ok(Some(frame));
                }
                if !g.new_screen() {
                    let (x, y) = position(g, give)?;
                    input.inject(Injection::MouseMove { x, y }, t);
                }
            }
            3 => {
                if let Some(frame) = self.frame("share") {
                    return Ok(Some(frame));
                }
                if !self.giving(g, input, t, who, item)? {
                    return Ok(None);
                }
            }
            4 => {
                if c.bag.count(item) + 1 != before.bag.count(item)
                    || c.sheet(c.party.index(who).unwrap()).bag.count(item) != 1
                {
                    return Err("Lost flask".into());
                }
                let saved = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
                if saved != g.snapshot() {
                    return Err("Transfer was not saved".into());
                }
                g.reload = Some(saved);
            }
            5 => {
                if let Some(frame) = self.frame("received") {
                    return Ok(Some(frame));
                }
                click_action(g, input, Action::Focus(who), t)?;
            }
            6 => {
                if c.party.lead != who || !g.usable(Action::Item(item)) {
                    return Err("Cannot use gifted flask".into());
                }
                g.act(h, Action::Item(item));
            }
            _ => {
                if !c.valid()
                    || c.bag.count(item) != 0
                    || c.vitae().is_none_or(|v| v.pool != 1)
                    || c.xp() != before.xp()
                {
                    return Err("Blood or XP drift".into());
                }
                println!(
                    "Phase 61 verified. {} received one flask, kept it on reload and gained one blood.",
                    who.name()
                );
                self.finished = true;
            }
        }
        self.detour += 1;
        Ok(None)
    }
    // A real, wounded party at the entrance to the last Prague haven.
    fn check_recovery(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        before: &Campaign,
        h: &Handle,
    ) -> Result<Option<String>, String> {
        if g.campaign.journey.room == P(64) {
            let old = g.snapshot();
            g.act(h, Action::Recover(1));
            if old != g.snapshot() {
                return Err("Rested outside the haven".into());
            }
            return self.interact(g, h, Door(P(65)));
        }
        let c = &g.campaign;
        if c.journey.room != P(65) || c.party.lead != Person::Christof || c.xp() != before.xp() {
            return Err("Wrong haven or award".into());
        }
        let v = c.vitae().ok_or("Missing blood")?;
        if self.restored > 0 {
            let now = g.snapshot();
            let other = |s: &Campaign| s.sheet(s.party.index(Person::Wilhem).unwrap());
            let (a, b) = (other(before), other(&now));
            let original = before.vitae().unwrap();
            if v.pool != 0
                || v.aggravated + 2 != original.aggravated
                || now.wounds + 2 != before.wounds
                || now.bashing != before.bashing
                || now.willpower != (before.willpower + 1).min(6)
                || now.bag.count(Item::Flask) + u16::from(11 - original.pool)
                    != before.bag.count(Item::Flask)
                || (a.wounds, a.vitae(), a.willpower, a.bag)
                    != (b.wounds, b.vitae(), b.willpower, b.bag)
            {
                return Err(format!(
                    "Haven charge mismatch {} blood / {} aggravated / {} wounds / {} flasks / {} Willpower",
                    v.pool,
                    v.aggravated,
                    now.wounds,
                    now.bag.count(Item::Flask),
                    now.willpower
                ));
            }
            // Companions walk back into formation once the map starts ticking.
            // Compare the entire checkpoint before those first steps.
            let expected = Campaign::read(&g.saves.as_ref().unwrap().join("dusk.json"))?;
            if expected != g.checkpoint {
                return Err("The haven checkpoint changed on reload.".into());
            }
            println!(
                "Phase 61 verified. Two aggravated levels, one waking, 11 blood. Companion and XP unchanged on reload."
            );
            self.finished = true;
            return Ok(None);
        }
        if g.shown_panel() != Panel::Training {
            if v.pool < 11 && g.usable(Action::Item(Item::Flask)) {
                g.act(h, Action::Item(Item::Flask));
                return Ok(None);
            }
            return self.interact(g, h, Coffin);
        }
        if !self.gate {
            if let Some(pic) = self.frame("dusk") {
                return Ok(Some(pic));
            }
            click_action(g, input, Action::Recover(2), t)?;
            self.gate = true;
            return Ok(None);
        }
        if let Some(pic) = self.frame("after-dusk") {
            return Ok(Some(pic));
        }
        let paid = g.snapshot();
        g.act(h, Action::Recover(1));
        if paid != g.snapshot() {
            return Err("Spent the same blood twice".into());
        }
        paid.save(&g.saves.as_ref().unwrap().join("dusk.json"))?;
        self.restore(g)
    }

    pub(super) fn economy(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        before: &Campaign,
        h: &Handle,
    ) -> Result<Option<String>, String> {
        if g.cinematic() {
            return self.lines(g, input, t);
        }
        if g.phase != Phase::Explore {
            return self.fight(g, input, t, h);
        }
        if !g.ready() || g.walk.is_some() {
            return Ok(None);
        }
        let c = &g.campaign;
        if before.journey.room == P(64) {
            return self.check_recovery(g, input, t, before, h);
        }
        if before.journey.room == P(41) {
            return self.share_stock(g, input, t, before, h);
        }
        if c.journey.room == P(93) {
            return self.interact(g, h, Door(P(112)));
        }
        if c.journey.room != P(112)
            || c.xp() != before.xp()
            || c.vitae().map(|v| v.humanity)
                != before
                    .sheet(
                        before
                            .party
                            .index(c.party.lead)
                            .ok_or("Missing companion")?,
                    )
                    .vitae()
                    .map(|v| v.humanity)
        {
            return Err(format!(
                "Haven travel changed awards or Humanity / {}",
                g.note
            ));
        }
        let choices = if self.alternate {
            [(4, 20), (6, 160), (10, 50), (8, 120)]
        } else {
            [(0, 80), (5, 120), (9, 50), (11, 60)]
        };
        let saved = || Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"));
        if g.shown_panel() == Panel::World {
            if self.detour == 4 && self.restored == 1 {
                g.act(h, Action::Focus(Person::Pink));
                self.detour += 1;
                return Ok(None);
            }
            if self.detour == 6 {
                if c.party.lead != Person::Pink
                    || c.spent_xp() != 40
                    || g.hero().f.mods.firearms != 3
                {
                    return Err(format!("Missing Pink advance / {}", g.note));
                }
                g.act(h, Action::Focus(Person::Christof));
                self.detour += 1;
                return Ok(None);
            }
            if self.detour == 7 {
                if c.party.lead != Person::Christof
                    || c.spent_xp() != before.spent_xp() + choices.iter().map(|p| p.1).sum::<u32>()
                    || c.ledger().split().iter().sum::<u32>() != c.xp()
                    || c.ledger().original()
                        != c.journey.story.reward() + before.ledger().0[0].raw()
                {
                    return Err(format!("Lost sheet on return. {:?}", c.ledger()));
                }
                let total = c.xp();
                let left = c.available_xp();
                let ledger = c.ledger();
                let charge = c.spent_xp();
                g.save(false);
                if Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))? != g.snapshot()
                {
                    return Err("Lost training on disk".into());
                }
                println!(
                    "Phase 61 verified. {total} earned, {charge} spent, {left} left, Pink 2 to 3, 40 XP. {ledger:?}"
                );
                self.finished = true;
                return Ok(None);
            }
            return self.interact(g, h, Coffin);
        }
        if g.shown_panel() != Panel::Training || !g.at_coffin() {
            return Err(format!("Training unavailable / {}", g.note));
        }
        if self.detour == 4 {
            if self.restored == 0 {
                if let Some(frame) = self.frame("lessons") {
                    return Ok(Some(frame));
                }
                let snapshot = saved()?;
                if snapshot != g.snapshot() {
                    return Err("New dots failed to save".into());
                }
                self.restored = 1;
                g.reload = Some(snapshot);
                return Ok(None);
            }
            return Err("Unexpected reload".into());
        }
        if self.detour == 5 && c.party.lead != Person::Pink {
            return Err("Lost Pink".into());
        }
        let idx = self.detour.min(4) as usize;
        let (slot, price) = choices.get(idx).copied().unwrap_or((4, 40));
        let tag = format!("offer-{idx}");
        if !self.snapshots.contains(&tag) {
            if self.detour == 5 {
                input.inject(
                    Injection::Key {
                        dik: Dik(g.keys.primary(Bind::Labels) as u8),
                        down: true,
                    },
                    t,
                );
            }
            return Ok(self.frame(&tag));
        }
        if !self.gate {
            click_action(g, input, Action::Train(slot), t)?;
            self.gate = true;
            return Ok(None);
        }
        let paid = if self.detour == 5 {
            price
        } else {
            before.spent_xp() + choices[..idx].iter().map(|p| p.1).sum::<u32>() + price
        };
        if c.spent_xp() != paid || !c.valid() || saved()?.study != c.study {
            return Err(format!(
                "{} / expected {paid}, spent {}, {}",
                c.party.lead.name(),
                c.spent_xp(),
                g.note
            ));
        }
        let old = g.snapshot();
        g.act(h, Action::Train(slot));
        if old != g.snapshot() {
            return Err("Double charge".into());
        }
        self.gate = false;
        self.detour += 1;
        if self.detour == 6 {
            press(input, Dik::ESCAPE, t);
        }
        Ok(None)
    }
}

// Survey half of each reachable group, or walk the entire hostile roster.
// Use the same pathfinder and encounter triggers as the on-screen tracker.
// Guards, prisoners and the outcome of an unresolved scene are never targets.
impl JourneyAudit {
    // Clear the remaining Society rooms in an optional return visit once
    // Pink and Lily have joined. The direct route boards immediately.
    pub(super) fn return_to_society(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        i: u8,
    ) -> Result<Option<String>, String> {
        use prague::Visit::*;
        let s = &g.campaign.journey.story;
        if !s.escaped() || !s.heart.free || g.team() != 3 {
            return Err("Lost London party before sailing".into());
        }
        let back = self.snapshots.contains("lab-done");
        let visit = match i {
            79 if back => {
                let kills = [75, 76, 77].map(|n| s.floor(n).defeated.len());
                if (self.coverage == 2 && kills != [36, 57, 30])
                    || (self.coverage == 1 && kills.iter().zip([18, 29, 15]).any(|(&n, k)| n < k))
                {
                    return Err(format!("Unfinished Society return {kills:?}"));
                }
                println!("Returned to the Society with Pink and Lily. Society counts {kills:?}");
                self.snapshots.insert("society-done".into());
                return Ok(None);
            }
            79 => Door(P(78)),
            78 if back => Door(P(79)),
            78 if !self.snapshots.contains("stocked") => Door(P(91)),
            91 if self.snapshots.contains("stocked") => Door(P(78)),
            91 if g.campaign.party.lead != Person::Pink => {
                g.act(h, Action::Focus(Person::Pink));
                return Ok(None);
            }
            91 => Event(45),
            78 => Door(P(77)),
            77 | 76 if back => Door(P(i + 1)),
            77 | 76 => Door(P(i - 1)),
            75 => {
                self.snapshots.insert("lab-done".into());
                Door(P(76))
            }
            _ => return Err(format!("Return visit lost at {i}")),
        };
        self.interact(g, h, visit)
    }

    pub(super) fn stock_before_boarding(
        &mut self,
        g: &mut Gate,
        h: &Handle,
    ) -> Result<Option<String>, String> {
        use prague::Visit::Event;
        if !g.ready() {
            return Ok(None);
        }
        let stocked = self.snapshots.contains("stocked");
        let visit = match g.campaign.journey.room {
            P(79) => Door(P(78)),
            P(78) if !stocked => Door(P(91)),
            P(91) if stocked => Door(P(78)),
            P(91) if g.campaign.party.lead != Person::Pink => {
                g.act(h, Action::Focus(Person::Pink));
                return Ok(None);
            }
            P(91) => Event(45),
            P(78) => Door(P(79)),
            _ => return Err("Left the Soho route before stocking up".into()),
        };
        self.interact(g, h, visit)
    }

    pub(super) fn club_supplies(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        if g.story.shop != Some(prague::Visit::Event(45)) || g.campaign.party.lead != Person::Pink {
            return Err("Wrong buyer at the club".into());
        }
        let cash = purse(&g.campaign);
        let held = g.campaign.bag.count(Item::Flask);
        if let Some(frame) = self.frame("club-stock") {
            return Ok(Some(frame));
        }
        // The shop ignores a second click right after the first one, so that
        // nobody buys what has just moved under the pointer.
        if g.new_screen() && self.bought > 0 && g.ui.wire.now < self.bought + 2 * DOUBLE {
            return Ok(None);
        }
        if let Some(expected) = self.ordered.take()
            && expected != (cash, held)
        {
            return Err(format!(
                "Club price or quantity drift {cash} / {held}, expected {expected:?}"
            ));
        }
        // The club may run out before the bag is full.
        let there = g.in_stock(prague::Visit::Event(45), Item::Flask);
        if g.campaign.bag.wealth() >= 24 && held < 16 && there {
            // The driver counts frames. Two purchases need the time of the
            // window, or the second one looks like a double-click.
            let at = match g.new_screen() {
                true => g.ui.wire.now as u32,
                false => t,
            };
            click_action(g, input, Action::Trade(0, false), at)?;
            self.ordered = Some((cash - 24, held + 1));
            self.bought = g.ui.wire.now;
        } else {
            println!("Club balance {cash}, carrying {held} flasks.");
            self.snapshots.insert("stocked".into());
            press(input, Dik::ESCAPE, t);
        }
        Ok(None)
    }
    pub(super) fn explore_room(&mut self, g: &mut Gate, h: &Handle, i: u8) -> bool {
        // In the Northern Quarter let the route speak to Mendel before
        // approaching the sole foe. His optional request has its own award.
        // Take the starting kit before fighting. Sample cover with the
        // live actors in place before following a detour through the room.
        if self.coverage == 0
            || i == 21
            || i == 52 && !g.campaign.journey.story.prison.free
            || i == 99 && !self.snapshots.contains("sewer-99")
            || i == 103
                && (!self.snapshots.contains("warehouse-103")
                    || self.check_turns && !self.snapshots.contains("covered"))
            || g.shown_panel() != Panel::World
            || !g.action_free()
            || !g.ready()
        {
            return false;
        }
        let f = g.campaign.journey.story.floor(i);
        let foes = || {
            g.units.iter().enumerate().skip(g.team()).filter(|(_, u)| {
                u.alive()
                    && !u.kind.neutral()
                    && u.kind != Kind::Resident(crate::gate::chronicle::Resident::Allatius)
            })
        };
        let remaining = foes().count();
        if remaining == 0 || self.coverage == 1 && remaining <= f.defeated.len() {
            return false;
        }
        let tree = g.map.tree(g.hero().at);
        let mut candidates = foes()
            .filter(|(_, u)| tree.cost[u.cell] != u32::MAX)
            .map(|(slot, u)| (tree.cost[u.cell], slot, u.key))
            .collect::<Vec<_>>();
        candidates.sort_unstable();
        for (_, slot, key) in candidates {
            let attempt = format!("walk-{i}-{key}-{}-{}", f.defeated.len(), f.opened.len());
            if !self.snapshots.insert(attempt) {
                continue;
            }
            if g.detect(h) || g.walk_to(h, HERO, g.units[slot].at, Goal::Enemy(slot)) {
                return true;
            }
            return false;
        }
        false
    }

    /// Walk to a sarcophagus, share and drink existing supplies, then
    /// purchase full levels of aggravated healing at the displayed price.
    pub(super) fn tend(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
        marker: String,
    ) -> Result<Option<String>, String> {
        if matches!(self.phase, 52 | 53 | 59)
            && let Some(shot) = self.advance_at_haven(g, input, t, h)?
        {
            return Ok(shot);
        }
        let c = &g.campaign;
        if g.shown_panel() == Panel::Training {
            if !g.at_coffin() {
                return Err("Recovery away from a haven".into());
            }
            let f = g.hero().f;
            let v = c.vitae().ok_or("Missing blood pool")?;
            let n = f
                .aggravated
                .div_ceil(f.boxes(1))
                .min(v.pool.saturating_sub(1) / 5);
            if n == 0 {
                self.snapshots.insert(format!("ready-{:?}", c.party.lead));
                press(input, Dik::ESCAPE, t);
            } else if let Some(tag) = self.frame(&format!(
                "recover-{marker}-{:?}-{}",
                c.party.lead, f.aggravated
            )) {
                return Ok(Some(tag));
            } else {
                click_action(g, input, Action::Recover(n), t)?;
            }
            return Ok(None);
        }
        let stock = |i: usize| {
            let (v, b) = if i == 0 {
                (c.vitae(), &c.bag)
            } else {
                let m = &c.party.others[i - 1];
                (m.vitality, &m.bag)
            };
            let levels = g.units[i].f.aggravated.div_ceil(g.units[i].f.boxes(1));
            let (pool, cap) = v.map_or((0, 0), |a| (a.pool, a.limits().0));
            let required = if levels == 0 {
                0
            } else {
                5 * levels.min(cap.saturating_sub(1) / 5) + 1
            };
            (pool, b.count(Item::Flask), required)
        };
        let spare = |i| {
            let (pool, held, required) = stock(i);
            held.saturating_sub(u16::from(required.saturating_sub(pool)))
        };
        // Focus exchanges the leader with the selected actor. Prefer the
        // current donor so two equally stocked companions cannot cycle.
        let donor = (0..g.team()).find(|&i| spare(i) > 0);
        for i in 0..g.team() {
            let (pool, held, required) = stock(i);
            if required == 0 || (u16::from(pool) + held < 6 && donor.is_none()) {
                continue;
            }
            let who = |i: usize| g.units[i].person.unwrap();
            if pool < required
                && held == 0
                && let Some(d) = donor
            {
                let a = if d == 0 {
                    Action::Give(who(i), Item::Flask)
                } else {
                    Action::Focus(who(d))
                };
                g.act(h, a);
            } else if i > 0 {
                g.act(h, Action::Focus(who(i)));
            } else if pool < required && held > 0 {
                g.act(h, Action::Item(Item::Flask));
            } else {
                self.interact(g, h, Coffin)?;
            }
            return Ok(None);
        }
        // The return through the Bridge and the last New York haven
        // are both opportunities to spend the party's accrued XP.
        if matches!(self.phase, 52 | 59)
            && let Some(who) = g
                .units
                .iter()
                .take(g.team())
                .filter_map(|u| u.person)
                .find(|p| !self.snapshots.contains(&format!("ready-{p:?}")))
        {
            if who != c.party.lead {
                g.act(h, Action::Focus(who));
            } else {
                return self.interact(g, h, Coffin);
            }
            return Ok(None);
        }
        if self.phase == 59 {
            for i in 0..g.team() {
                let who = g.units[i].person.unwrap();
                if !matches!(who, Person::Wilhem | Person::Samuel) {
                    continue;
                }
                let b = if i == 0 {
                    &c.bag
                } else {
                    &c.party.others[i - 1].bag
                };
                if b.count(Item::Pistol) > 0 && !b.ranged {
                    if i > 0 {
                        g.act(h, Action::Focus(who));
                    } else if !b.worn(Item::Pistol) {
                        g.act(h, Action::Item(Item::Pistol));
                    } else if g.can_plan(Plan::Swap) {
                        g.act(h, Action::Plan(Plan::Swap));
                    } else {
                        return Err(format!("Undrawable pistol for {who:?}"));
                    }
                    return Ok(None);
                }
            }
        }
        if c.party.lead != Person::Christof {
            g.act(h, Action::Focus(Person::Christof));
            return Ok(None);
        }
        self.snapshots.insert(marker);
        self.restore(g)
    }

    /// Spend through a real haven only. Follow two different itineraries for
    /// the two builds without giving them any items, blood or refunds.
    /// Returns the picture to take, if any, while it is still busy.
    pub(super) fn advance_at_haven(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        h: &Handle,
    ) -> Result<Option<Option<String>>, String> {
        if (self.coverage == 0 && !matches!(self.phase, 52 | 53))
            || g.shown_panel() != Panel::Training
            || !g.at_coffin()
        {
            return Ok(None);
        }
        let blade = g.campaign.double_health;
        let lessons: &[usize] = match (self.phase, blade) {
            (52 | 53, _) if g.campaign.party.lead == Person::Pink => &[training::POWER, 2, 6, 7],
            (52, _) if g.campaign.party.lead == Person::Lily => &[training::SPEED, 0, 6, 7],
            (52, _) => &[training::POWER, training::SPEED, 0, 7],
            (36, true) => &[9, 7],
            (36, false) => &[10, 8],
            (40, true) => &[5, 9],
            (40, false) => &[6, 10],
            (46, true) => &[6],
            (46, false) => &[7],
            (50, true) => &[9],
            (50, false) => &[4, 10],
            (55, true) => &[5, 9],
            (55, false) => &[4, 10],
            (59, _) if matches!(g.campaign.party.lead, Person::Wilhem | Person::Samuel) => {
                &[7, 6, 4, 2]
            }
            (59, _) => &[7, 6, 0],
            _ => &[],
        };
        let lead = g.campaign.party.lead;
        if !lessons.is_empty()
            && g.new_screen()
            && let Some(shot) = self.frame(&format!("lessons-{}-{lead:?}", self.phase))
        {
            return Ok(Some(Some(shot)));
        }
        for &i in lessons {
            if !self.snapshots.insert(format!("paid-{lead:?}-{i}")) {
                continue;
            }
            if g.new_screen() {
                // The dot has a button only while the XP suffice. The next
                // step presses Learn for whatever is marked.
                if click_action(g, input, Action::Train(i), t).is_ok() {
                    return Ok(Some(None));
                }
                continue;
            }
            let xp = g.campaign.spent_xp();
            g.act(h, Action::Train(i));
            if g.campaign.spent_xp() > xp {
                return Ok(Some(None));
            }
        }
        Ok(None)
    }
}
