use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn modern_fight(&mut self, g: &mut Gate, h: &Handle) -> Result<bool, String> {
        if g.shown_panel() != Panel::World || !g.ready() {
            return Ok(false);
        }
        // Use the same learned powers and blood budget a player has on
        // the way from the Temple to the ship. Keep blood in reserve
        // for the haven. Don't spend two dots twice on a late turn.
        if (51..=53).contains(&self.phase)
            && g.phase == Phase::Player
            && !g.hero().acted
            && !g.late_action()
            && g.rules.extra.is_none()
            && !g.campaign.bag.ranged
            && let Some(v) = g.campaign.vitae()
        {
            use vitae::Power;
            let cast = |power| Action::Blood(power);
            if v.pool >= 2 && g.hero().f.weapon == Weapon::Unarmed && g.usable(cast(Power::Feral)) {
                g.act(h, cast(Power::Feral));
                return Ok(true);
            }
            if v.pool >= 2
                && g.target.is_some_and(|to| {
                    (g.units[to].unyielding()
                        || matches!(g.units[to].kind, Kind::Resident(Resident::Cobra)))
                        && g.can_hit(h, HERO, to, g.primary())
                })
            {
                for power in [Power::Potence, Power::Celerity] {
                    if power == Power::Celerity && g.hero().condition.powers.speed != 0 {
                        continue;
                    }
                    if g.usable(cast(power)) {
                        g.act(h, cast(power));
                        return Ok(true);
                    }
                }
            }
        }
        // Don't let accumulated aggravated wounds lock a travelling
        // character out of a defense. Spend their own Willpower for the
        // turn, even with double health, then split if a parry is legal.
        if self.phase >= 51
            && g.hero().f.penalty() >= 2
            && !g.hero().acted
            && !g.usable(Action::Heal)
        {
            if g.can_plan(Plan::Pain) {
                g.act(h, Action::Plan(Plan::Pain));
                return Ok(true);
            }
            if g.phase == Phase::React && !g.maneuver().ranged() {
                let plan = Plan::Pair(Defense::Parry(0), Attack::Strike);
                if g.can_plan(plan) {
                    g.act(h, Action::Plan(plan));
                    return Ok(true);
                }
            }
        }
        if self.phase == 49 && self.coverage > 0 && !g.hero().acted {
            // A lone prisoner cannot trade hits with a firing squad. Reserve
            // a dodge alongside a legal shot, using the normal action costs.
            if g.phase == Phase::React && g.maneuver().fire().is_some() && g.campaign.bag.ranged {
                let plan = Plan::Pair(Defense::Dodge(0), g.primary());
                if g.can_plan(plan) {
                    g.act(h, Action::Plan(plan));
                    return Ok(true);
                }
            }
            if g.hero().f.wounds >= g.hero().f.health() / 2
                && !g.usable(Action::Heal)
                && g.can_plan(Plan::Pain)
            {
                g.act(h, Action::Plan(Plan::Pain));
                return Ok(true);
            }
        }
        if g.phase == Phase::Player
            && !g.hero().acted
            && g.hero().condition.prone
            && !g.campaign.bag.ranged
            && g.can_plan(Plan::Rise(false))
        {
            g.act(h, Action::Plan(Plan::Rise(false)));
            return Ok(true);
        }
        if g.phase == Phase::Player
            && !g.hero().acted
            && !g.usable(Action::Heal)
            && g.target.is_some_and(|to| g.range(to) <= g.reach(0) + 0.01)
            && !g.campaign.double_health
            && !g.campaign.bag.ranged
            && g.hero().f.wounds >= 4
            && g.can_plan(Plan::Pain)
        {
            g.act(h, Action::Plan(Plan::Pain));
            return Ok(true);
        }
        if g.phase == Phase::React
            && (g.maneuver().fire().is_some() || g.maneuver().launcher())
            && !g.hero().acted
            && !g.campaign.bag.ranged
            && g.hero().f.wounds >= 3
            && g.target.is_some_and(|to| g.range(to) <= g.reach(0) + 0.01)
        {
            let pair = Plan::Pair(Defense::Dodge(0), Attack::Strike);
            if g.can_plan(pair) {
                g.act(h, Action::Plan(pair));
                return Ok(true);
            }
        }
        if g.phase == Phase::React
            && (g.maneuver().fire().is_some() || g.maneuver().launcher())
            && g.hero().acted
            && g.can_guard(Defense::Dodge(0), 0)
        {
            g.act(h, Action::Defend(Defense::Dodge(0)));
            return Ok(true);
        }
        if g.phase != Phase::Player
            || g.hero().acted
            || g.rules.extra.is_some()
            || !g.campaign.bag.ranged
            || g.rules.grip.is_some()
        {
            return Ok(false);
        }
        if g.can_plan(Plan::Reload(false))
            && g.campaign
                .bag
                .gun()
                .is_some_and(|gun| g.campaign.bag.load(gun).total() == 0)
        {
            g.act(h, Action::Plan(Plan::Reload(false)));
            return Ok(true);
        }
        let k = g.primary();
        if let Some(gun) = g.campaign.bag.gun()
            && g.campaign.bag.load(gun).total() == 0
            && g.can_plan(Plan::Swap)
        {
            g.act(h, Action::Plan(Plan::Swap));
            return Ok(true);
        }
        if k.fire().is_some()
            && let Some(to) = g.target
            && g.can_hit(h, 0, to, k)
            && g.usable(Action::Select(k))
        {
            self.battles += 1;
            g.act(h, Action::Select(k));
            return Ok(true);
        }
        Ok(false)
    }
    pub(super) fn society_test(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        input: &mut Input,
        t: u32,
        i: u8,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let b = &c.bag;
        let s = &c.journey.story;
        if !s.society_valid(i)
            || s.sealed(77, 78).is_none() != s.escaped()
            || g.team() != 1
            || c.trained_gun && !self.alternate
        {
            return Err(format!("Society progression {i} / {:?}", s.society));
        }
        let f = s.floor(i);
        if i == 75 && g.shown_panel() == Panel::Training {
            if let Some(f) = self.frame("society-lessons") {
                return Ok(Some(f));
            }
            if !c.trained_gun {
                if !self.snapshots.insert("society-gun".into()) {
                    return Err(format!("No firearms lesson / {}", g.note));
                }
                click_action(g, input, Action::Train(4), t)?;
            } else {
                press(input, Dik::ESCAPE, t);
            }
            return Ok(None);
        }
        if i == 75 && f.opened.contains(&223) && self.detour < 2 {
            for it in [Item::Ring, Item::Swift, Item::Maker, Item::Blessed] {
                if b.count(it) > 0 && !b.worn(it) {
                    g.act(h, Action::Item(it));
                    return Ok(None);
                }
            }
            if self.alternate && !b.worn(Item::Pistol) {
                g.act(h, Action::Item(Item::Pistol));
                return Ok(None);
            }
            if self.alternate && !c.trained_gun {
                g.act(h, Action::Open(Panel::Training));
                return Ok(None);
            }
        }
        if (75..=77).contains(&i) && self.detour >= 2 && g.shown_panel() == Panel::World {
            if self.alternate
                && let Some(item) = [Item::Shotgun, Item::Pistol].into_iter().find(|it| {
                    b.count(*it) > 0
                        && it
                            .gun()
                            .is_some_and(|gun| b.load(gun).total() > 0 || b.can_reload(gun))
                })
            {
                if !b.worn(item) {
                    g.act(h, Action::Item(item));
                    return Ok(None);
                }
                if !b.ranged {
                    g.act(h, Action::Plan(Plan::Swap));
                    return Ok(None);
                }
            }
            if !g.rules.sneaking && g.can_plan(Plan::Hide) {
                g.act(h, Action::Plan(Plan::Hide));
                return Ok(None);
            }
        }
        if self.alternate
            && g.shown_panel() == Panel::World
            && b.ranged
            && b.gun().is_some_and(|gun| b.load(gun).total() < 5)
            && g.can_plan(Plan::Reload(false))
        {
            g.act(h, Action::Plan(Plan::Reload(false)));
            return Ok(None);
        }
        let v = match i {
            75 => {
                if let Some(frame) = self.frame("laboratory") {
                    return Ok(Some(frame));
                }
                // Recover the actual pack in acquisition order. The sword can be
                // anywhere in the relic cases, especially after a full clear.
                let relics = g
                    .sites
                    .iter()
                    .map(|x| x.key)
                    .filter(|&k| s.recovered_item(k).is_some());
                if let Some(k) = std::iter::once(36)
                    .chain(relics)
                    .chain([223])
                    .find(|k| !f.opened.contains(k))
                {
                    Event(k)
                } else {
                    if !b.worn(Item::Blessed) || !s.society.gun || !f.opened.contains(&223) {
                        return Err("Lost the first room equipment".into());
                    }
                    if self.detour == 0 {
                        self.detour = 1;
                        return self.mark_tunnel(g, "relics");
                    }
                    if self.detour == 1 {
                        if b.load(Gun::Pistol).total() != 14
                            || g.sites.iter().any(|a| {
                                s.recovered_item(a.key).is_some_and(|(item, count)| {
                                    b.count(item) != count || !f.opened.contains(&a.key)
                                })
                            })
                            || !g
                                .sites
                                .iter()
                                .filter(|x| f.opened.contains(&x.key))
                                .all(|x| x.used)
                        {
                            return Err("Reload duplicated gear".into());
                        }
                        self.detour = 2;
                    }
                    if let Some(frame) = self.frame("armed") {
                        return Ok(Some(frame));
                    }
                    if let Some(&k) = [226, 9, 197, 212]
                        .iter()
                        .find(|k| (**k != 212 || self.coverage > 0) && !f.opened.contains(k))
                    {
                        Event(k)
                    } else {
                        Door(P(76))
                    }
                }
            }
            76 => {
                if self.detour < 3 {
                    self.detour = 3;
                    return self.mark_tunnel(g, "archives");
                }
                if let Some(frame) = self.frame("archives") {
                    return Ok(Some(frame));
                }
                if self.alternate && !f.opened.contains(&37) {
                    Event(37)
                } else if (self.coverage > 0 || !c.double_health && !self.alternate)
                    && let Some(&k) = [161, 223].iter().find(|k| !f.opened.contains(k))
                {
                    Event(k)
                } else if let Some(&k) = [172, 148, 229].iter().find(|k| !f.opened.contains(k)) {
                    Event(k)
                } else {
                    Door(P(77))
                }
            }
            77 if !s.escaped() => {
                if self.detour < 4 {
                    self.detour = 4;
                    return self.mark_tunnel(g, "hall");
                }
                if !s.society.father {
                    Event(141)
                } else {
                    if self.detour < 5 {
                        self.detour = 5;
                        return self.mark_tunnel(g, "allatius");
                    }
                    if let Some(frame) = self.frame("vats") {
                        return Ok(Some(frame));
                    }
                    if self.alternate {
                        Event(126)
                    } else if !f.opened.contains(&102) {
                        Event(102)
                    } else {
                        Event(105)
                    }
                }
            }
            77 => {
                if self.alternate != f.defeated.contains(&126)
                    || !s.society.father
                    || (!self.alternate && !s.society.exposed)
                {
                    return Err(format!("Wrong ending {:?}", s.society));
                }
                if self.detour < 6 {
                    self.detour = 6;
                    return self.mark_tunnel(g, "escaped");
                }
                if let Some(frame) = self.frame("escape") {
                    return Ok(Some(frame));
                }
                Door(P(78))
            }
            78 => {
                if self.detour < 7 {
                    self.detour = 7;
                    return self.mark_tunnel(g, "london");
                }
                if !s.escaped()
                    || self.alternate != c.trained_gun
                    || !b.worn(Item::Blessed)
                    || b.count(Item::Pistol) == 0
                    || self.battles == 0
                {
                    return Err(format!("West London drift {}", g.note));
                }
                if !g
                    .sites
                    .iter()
                    .any(|site| site.kind == SiteKind::Prague(Door(P(77))))
                    || c.journey.entry != 0
                {
                    return Err("Lost the way back into the Society".into());
                }
                if !self.alternate && b.load(Gun::Pistol).total() != 14 {
                    return Err("Melee pilot used a bullet".into());
                }
                if let Some(frame) = self.frame("west") {
                    return Ok(Some(frame));
                }
                println!(
                    "Phase 49 verified. Trained {}. {} kills, {} retries, {} attacks, {} voices, {} reloads, {} XP. Humanity {}, blood {}, loaded {}, reserve {}.",
                    c.trained_gun,
                    (75..=77).map(|k| s.floor(k).defeated.len()).sum::<usize>(),
                    self.retries,
                    self.battles,
                    self.spoken,
                    self.restored,
                    c.xp(),
                    c.vitae().unwrap().humanity,
                    c.vitae().unwrap().pool,
                    b.load(Gun::Pistol).total(),
                    b.count(Item::Nine)
                );
                self.finished = true;
                return Ok(None);
            }
            _ => return Err(format!("Unexpected Society room {i}")),
        };
        self.interact(g, h, v)
    }
}
