use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn warehouse_fight(&mut self, g: &mut Gate, h: &Handle) -> Result<bool, String> {
        if g.campaign.journey.room == P(105) && g.pending.is_some() {
            if g.office_ready()
                || g.campaign.journey.story.warehouse.exposed
                    && g.units.iter().any(|u| u.person == Some(Person::Pink))
            {
                return Err("Office accepted a pending turn or kept Pink".into());
            }
            self.snapshots.insert("pending-office".into());
        }
        let restored = self.frozen.take();
        if restored.is_none()
            && (g.phase != Phase::React || !g.ready() || g.maneuver().fire().is_none())
        {
            return Ok(false);
        }
        let i = g.current();
        let hidden = g.cover(h, i, HERO);
        let name = if hidden > 0 { "covered" } else { "firefight" };
        let preview = format!(
            "{:?} {:?} {} {}",
            g.maneuver(),
            g.ammo(i),
            hidden,
            g.order.len()
        );
        if let Some((saved, _)) = restored {
            g.verify_quick_restore(&g.saves.as_ref().unwrap().join("quick.json"))?;
            if saved != g.turn_snapshot()? || !self.snapshots.contains(&preview) {
                return Err("Turn, preview, cover or reinforcement drift.".into());
            }
            self.restored += 1;
            if self.detour == 56 {
                self.detour = 57;
                return Ok(true);
            }
            return Ok(false);
        }
        if !self.snapshots.insert(name.into()) {
            return Ok(false);
        }
        println!("Warehouse {name} {preview}");
        self.snapshots.insert(preview);
        self.freeze_range(g)?;
        Ok(true)
    }
    // An isolated firing lane on this map. Use the existing models, nav
    // projections and weapon, then reload the untouched entry checkpoint.
    fn covered_drill(&mut self, g: &mut Gate, h: &Handle) -> Result<(), String> {
        let who = (g.team()..g.units.len())
            .find(|&i| g.units[i].alive() && g.ammo(i).is_some_and(|a| a.loaded.total() >= 3))
            .ok_or("Missing warehouse shooter")?;
        let shooter = g.units[who].kind.height();
        let target = g.hero().kind.height();
        let mut lane = None;
        let mut full = None;
        'outer: for c in &g.crates {
            for angle in 0..16 {
                let (x, y) = (angle as f32 * std::f32::consts::PI / 8.).sin_cos();
                for radius in [102., 165., 238.] {
                    let point =
                        |s: f32| g.map.locate([c.at[0] + x * s, c.at[1] + y * s, c.at[2]]).1;
                    let a = point(radius);
                    let b = point(-radius);
                    if distance(a, b) < 135.
                        || (a[2] - b[2]).abs() > 85.
                        || [a, b].into_iter().any(|p| {
                            g.crates.iter().any(|c| {
                                c.intersects([p[0], p[1], p[2] + 2.], [p[0], p[1], p[2] + target])
                            })
                        })
                    {
                        continue;
                    }
                    let mut start = a;
                    start[2] += shooter * 0.72;
                    let mut intercepted = 0;
                    for k in [0.18, 0.42, 0.68, 0.92] {
                        let mut end = b;
                        end[2] += target * k;
                        if g.map.ray(h, start, end) && c.intersects(start, end) {
                            intercepted += 1;
                        }
                    }
                    if intercepted == 0 {
                        continue;
                    }
                    let covered = g.obstructions(h, a, shooter, b, target);
                    if covered == 4 {
                        full = Some((a, b));
                    }
                    if (1..=2).contains(&covered) && lane.is_none() {
                        lane = Some((a, b, c.key, covered));
                    }
                    if full.is_some() && lane.is_some() {
                        break 'outer;
                    }
                }
            }
        }
        let (a, b, key, hits) =
            lane.ok_or_else(|| format!("No partial crate lane ({} boxes)", g.crates.len()))?;
        println!("Crate {key}, {hits} blocked samples. Full crate block {full:?}. {a:?} to {b:?}");
        g.snapshot()
            .save(&g.saves.as_ref().unwrap().join("before-drill.json"))?;
        g.phase = Phase::Enemy;
        g.round = 1;
        g.turn = 0;
        g.order = std::iter::once(who).chain(0..g.team()).collect();
        g.target = Some(who);
        g.guard = Defense::None;
        g.armed = None;
        g.aim = None;
        g.rules = Rules::default();
        g.panel = Panel::World;
        g.timer = 0;
        let (near, far) = full.ok_or("Missing fully blocked crate lane")?;
        super::guns::stage(g, h, who, near);
        super::guns::stage(g, h, HERO, far);
        if g.can_hit(
            h,
            who,
            HERO,
            g.ammo(who).unwrap().gun.shot(FireMode::Single),
        ) {
            return Err("Shot crossed a solid crate".into());
        }
        super::guns::stage(g, h, who, a);
        super::guns::stage(g, h, HERO, b);
        for i in 1..g.team() {
            g.units[i].engaged = true;
        }
        g.sample_cover(h);
        g.enemy_attack(h);
        if g.phase != Phase::React || g.cover(h, who, HERO) != hits || g.maneuver().fire().is_none()
        {
            return Err(format!("Invalid incoming shot {:?} / {}", g.phase, g.note));
        }
        self.detour = 56;
        self.warehouse_fight(g, h)?;
        if self.frozen.is_none() {
            return Err("Cover quicksave missing.".into());
        }
        Ok(())
    }
    fn audit_handoff(&self, g: &Gate) -> Result<(), String> {
        let mut probe = g.snapshot();
        probe.journey.story.warehouse.answer = 1;
        probe.swap_sheet(probe.party.index(Person::Pink).unwrap());
        for &i in Item::ALL {
            if probe.bag.count(i) == 0 {
                probe.bag.add(i, 1);
            }
        }
        probe.bag.add(Item::RifleAmmo, 36);
        probe.bag.reload(Gun::Assault);
        let mut next = probe.reunite().ok_or("Could not hand off the full pack.")?;
        if next.reunite().is_some() || next.party.has(Person::Pink) {
            return Err("Repeated handoff.".into());
        }
        next.swap_sheet(next.party.index(Person::Wilhem).unwrap());
        if next.bag != probe.bag || next.belt != probe.belt || !next.valid() {
            return Err("Full bag or loaded weapon lost.".into());
        }
        Ok(())
    }
    pub(super) fn warehouse_test(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        i: u8,
    ) -> Result<Option<String>, String> {
        let c = &g.snapshot();
        let s = &c.journey.story;
        let w = &s.warehouse;
        let alt = self.alternate;
        if !s.warehouse_valid(i)
            || !s.sewer.codes
            || g.team() != 4
            || c.party.has(Person::Pink) == w.exposed
            || c.party.has(Person::Wilhem) != w.exposed
            || !c.party.valid(c)
        {
            return Err(format!("Handoff failed {i} {w:?}"));
        }
        if let Some(f) = self.frame(&format!("warehouse-{i}")) {
            if i == 103 {
                self.check_cover(g, h, Gun::Assault)?;
            }
            return Ok(Some(f));
        }
        let opened = |k| c.level().opened.contains(&k);
        let v = match i {
            93 if !w.exposed => Door(P(103)),
            103 if !w.entered => return Err("Warehouse entry skipped".into()),
            103 if self.check_turns && !self.snapshots.contains("covered") => {
                self.covered_drill(g, h)?;
                return Ok(None);
            }
            103 if !w.exposed && !opened(238) => Event(238),
            103 if self.detour == 0 => {
                if s.sealed(103, 105).is_none() || w.reward() >= 20000 {
                    return Err("Early lift".into());
                }
                self.detour = 1;
                return self.mark_tunnel(g, "bay");
            }
            103 if !w.exposed && alt && !w.smack => Event(248),
            103 if !w.exposed && alt && !w.thorne => Event(250),
            103 if !w.exposed && alt && !opened(230) => Event(230),
            103 if !w.exposed => Door(P(104)),
            104 if alt && !opened(309) => Event(309),
            104 if alt && !opened(311) => Event(311),
            104 if self.detour == 1 => {
                self.detour = 2;
                return self.mark_tunnel(g, "warehouse-middle");
            }
            104 => Door(P(105)),
            105 if !w.exposed && self.detour < 3 => {
                self.detour = 3;
                self.audit_handoff(g)?;
                return self.mark_tunnel(g, "before-allesandro");
            }
            105 if !w.exposed => Event(77),
            105 if !w.ledger => {
                let reply = if alt { 2 } else { 1 };
                if w.answer != reply
                    || w.reward() < 20050
                    || s.quest_object().is_some()
                    || self.detour != 3
                {
                    return Err(format!("Bad answer {w:?} / {}", self.detour));
                }
                if let Some(f) = self.frame("reunion") {
                    return Ok(Some(f));
                }
                Event(85)
            }
            105 if self.detour == 3 => {
                self.detour = 4;
                return self.mark_tunnel(g, "ledger");
            }
            105 => Door(P(103)),
            103 if alt && !w.gone => Event(246),
            103 => Door(P(93)),
            93 => Door(P(94)),
            94 => {
                if !w.ledger
                    || !self.snapshots.contains("pending-office")
                    || !w.exposed
                    || !self.snapshots.contains("firefight") && !self.snapshots.contains("covered")
                {
                    return Err("Unverified warehouse transition".into());
                }
                if let Some(f) = self.frame("uptown") {
                    return Ok(Some(f));
                }
                let kills: usize = (103..=105).map(|k| s.floor(k).defeated.len()).sum();
                println!(
                    "Phase 56 verified. Reply {}, {} down, {} lines, {} restores, {} attacks, {} retries, {} XP. Cover save {}.",
                    w.answer,
                    kills,
                    self.spoken,
                    self.restored,
                    self.battles,
                    self.retries,
                    c.xp(),
                    self.snapshots.contains("covered")
                );
                g.save(false);
                self.finished = true;
                return Ok(None);
            }
            _ => return Err(format!("Warehouse {i} / {w:?}")),
        };
        self.interact(g, h, v)
    }
}
