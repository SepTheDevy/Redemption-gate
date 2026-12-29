//! Controlled firing drill. Temporary equipment, formation and initiative
//! live only in --verify. Restore the untouched laboratory on completion.
use super::awakening::same_turn;
use super::*;

use vtm_game::rpg::dark_ages as da;

pub(super) fn stage(g: &mut Gate, h: &Handle, who: usize, at: Pos) {
    let u = &mut g.units[who];
    (u.cell, u.at) = g.map.locate(at);
    u.condition = Condition::default();
    u.acted = false;
    u.engaged = true;
    h.run(|r, _| world::place(r, u.key, u.at));
}
fn marks(g: &Gate) -> [usize; 2] {
    [210, 213].map(|key| {
        g.units
            .iter()
            .position(|u| u.key == key)
            .expect("laboratory pistol worker")
    })
}
fn reset(g: &mut Gate, h: &Handle) {
    let [one, two] = marks(g);
    g.phase = Phase::Player;
    g.round = 1;
    g.turn = 0;
    g.order = vec![0, one, two];
    g.target = Some(one);
    g.guard = Defense::None;
    g.armed = None;
    g.aim = None;
    g.rules = Rules::default();
    g.panel = Panel::World;
    g.remaining = g.hero().f.movement() * METRE;
    g.timer = 0;
    for (i, p) in [[-799., -539., 8.], [-658., -690., 8.], [-623., -674., 8.]]
        .into_iter()
        .enumerate()
    {
        let u = g.order[i];
        stage(g, h, u, p);
        g.units[u].score = 18 - i as i16;
    }
    g.sample_cover(h);
}
impl JourneyAudit {
    pub(super) fn freeze_range(&mut self, g: &mut Gate) -> Result<(), String> {
        self.frozen = Some((to_be_saved(g)?, true));
        g.quicksave();
        g.settle_saves();
        if g.note != "Quicksave written." {
            return Err(format!("Range save {} / {}", self.detour, g.note));
        }
        g.quickload();
        if g.resume.is_none() {
            return Err("Lost exact-turn test state".into());
        }
        Ok(())
    }
    pub(super) fn range_test(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        before: &Campaign,
    ) -> Result<Option<String>, String> {
        if self.steps > 850 {
            return Err(format!(
                "Range stalled at {} / {:?} / {}",
                self.detour, g.phase, g.note
            ));
        }
        if let Some((saved, _)) = self.frozen.take() {
            g.verify_quick_restore(&g.saves.as_ref().unwrap().join("quick.json"))?;
            if saved != g.turn_snapshot()? {
                return Err(format!("Range state drift {}", self.detour));
            }
            self.restored += 1;
        }
        let [one, two] = marks(g);
        let gun = Gun::Smg;
        let bullet = gun.shot(FireMode::Single);
        let burst = gun.shot(FireMode::Burst);
        let sweep = gun.shot(FireMode::Strafe);
        match self.detour {
            0 => {
                if g.campaign.journey.room != Room::Place(75) || !g.ready() || g.units.len() < 3 {
                    return Err("Need laboratory checkpoint".into());
                }
                let c = &mut g.campaign;
                c.bag.add(Item::Smg, 1);
                c.bag.add(Item::Nine, 48);
                c.bag.add(Item::Pistol, 1);
                c.bag.add(Item::Sword, 1);
                c.bag.equip(Item::Smg);
                let u = &mut g.units[0];
                u.f.wounds = 0;
                u.f.bashing = 0;
                u.f.aggravated = 0;
                c.wounds = 0;
                c.bashing = 0;
                g.refresh(h);
                if g.hero().f.mods.firearms != 0 {
                    return Err("Learned guns at the awakening".into());
                }
                g.panel = Panel::Training;
                let xp = g.campaign.available_xp();
                g.act(h, Action::Train(4));
                if g.hero().f.mods.firearms != 1 || xp != g.campaign.available_xp() + 30 {
                    return Err(format!("Training / {}", g.note));
                }
                self.detour = 1;
                return Ok(self.frame("firearms"));
            }
            1 => {
                reset(g, h);
                if !g.can_hit(h, 0, one, bullet) || !g.can_hit(h, 0, two, bullet) {
                    return Err("Range obstructed.".into());
                }
                let combo = Series([
                    Some(Step::Reload),
                    Some(Step::Guard(Defense::Dodge(0))),
                    Some(Step::Attack(bullet, Some(one))),
                    None,
                ]);
                let preview = g
                    .series_preview(combo)
                    .map_err(|why| format!("Reload combo / {why}"))?;
                if preview[0] != (0, 0) || preview[1].1 != 8 || !matches!(preview[2].1, 7..=9) {
                    return Err(format!("Action penalties {preview:?}"));
                }
                g.declare_series(h, Plan::Series(combo));
                if g.rules.loading.is_none()
                    || g.rules.guard_step != 2
                    || g.rules.queue[0].step != 3
                {
                    return Err("Reload did not reserve the dodge or shot".into());
                }
                g.progress_reload(h, 300);
                self.detour = 2;
                self.freeze_range(g)?;
            }
            2 => {
                if g.rules.loading.is_some() {
                    return Ok(self.frame("reload"));
                }
                if g.campaign.bag.load(gun).total() != 30 || g.campaign.bag.count(Item::Nine) != 18
                {
                    return Err("Magazine drift".into());
                }
                reset(g, h);
                // The laboratory worker carries a pistol. A different gun on this
                // actor would make the saved encounter invalid.
                if g.ammo(one).is_none_or(|a| {
                    a.gun != Gun::Pistol || a.loaded.total() != Gun::Pistol.profile().capacity
                }) {
                    return Err("Missing worker's pistol".into());
                }
                g.order.swap(0, 1);
                g.phase = Phase::Enemy;
                g.enemy_attack(h);
                if g.phase != Phase::React
                    || g.maneuver() != Gun::Pistol.shot(FireMode::Single)
                    || g.can_guard(Defense::Block(0), 0)
                    || g.can_guard(Defense::Parry(0), 0)
                    || !g.can_guard(Defense::Dodge(0), 0)
                {
                    return Err(format!(
                        "Incoming pistol shot / {:?} / {:?} / {}",
                        g.phase,
                        g.maneuver(),
                        g.note
                    ));
                }
                self.detour = 3;
                self.freeze_range(g)?;
            }
            3 => {
                if let Some(f) = self.frame("incoming") {
                    return Ok(Some(f));
                }
                g.defend(h, Defense::Dodge(0));
                if g.ammo(one).unwrap().loaded.total() + 1 != Gun::Pistol.profile().capacity {
                    return Err("Pistol did not debit one round".into());
                }
                self.detour = 4;
            }
            4 => {
                if g.pending.is_some() {
                    return Ok(None);
                }
                if !g.hero().condition.prone && g.hero().condition.moved < METRE {
                    return Err("Dodge did not seek cover".into());
                }
                reset(g, h);
                let combo = Series([
                    Some(Step::Guard(Defense::Dodge(0))),
                    Some(Step::Attack(bullet, Some(two))),
                    None,
                    None,
                ]);
                g.units[one].acted = true;
                g.units[two].acted = true;
                g.declare_series(h, Plan::Series(combo));
                if g.rules.extra.is_none() {
                    return Err(format!(
                        "Could not declare gun and dodge / {:?} / {}",
                        g.phase, g.note
                    ));
                }
                self.detour = 5;
                self.freeze_range(g)?;
            }
            5 => {
                if !g
                    .rules
                    .extra
                    .is_some_and(|a| a.step == 2 && a.attack == bullet)
                {
                    return Err("Declaration changed on load".into());
                }
                reset(g, h);
                let saved_bag = g.campaign.bag.clone();
                g.campaign.bag.add(Item::Compact, 1);
                g.campaign.bag.add(Item::Nine, 24);
                g.campaign.bag.equip(Item::Compact);
                g.campaign.bag.reload(Gun::Compact);
                g.campaign.bag.reload(Gun::Pistol);
                g.refresh(h);
                let off = Attack::called(
                    Delivery::Bullet(Fire {
                        gun: Gun::Pistol,
                        mode: FireMode::Single,
                        off: true,
                    }),
                    da::Location::Body,
                    false,
                );
                let pair = |j| {
                    Series([
                        Some(Step::Attack(Gun::Compact.shot(FireMode::Single), Some(one))),
                        Some(Step::Attack(off, Some(j))),
                        None,
                        None,
                    ])
                };
                if g.series_preview(pair(one)).is_ok() {
                    return Err("Duplicate target allowed".into());
                }
                g.series_preview(pair(two))
                    .map_err(|why| format!("Two guns / {why}"))?;
                g.campaign.bag = saved_bag;
                g.refresh(h);
                let blocked = (g.team()..g.units.len())
                    .filter(|&j| j != one && j != two)
                    .find(|&i| {
                        g.range(i) < bullet.range(g.hero().f.weapon) * METRE
                            && !g.can_hit(h, HERO, i, bullet)
                    })
                    .ok_or("No solid cover probe")?;
                let engaged = g.units[blocked].engaged;
                g.units[blocked].engaged = true;
                g.target = Some(blocked);
                g.attack(h, bullet);
                if g.pending.is_some() || g.campaign.bag.load(gun).total() != 30 {
                    return Err("Fired through a solid wall".into());
                }
                g.units[blocked].engaged = engaged;
                g.target = Some(one);
                if !g.usable(Action::Aim) {
                    return Err("Could not aim after training".into());
                }
                g.act(h, Action::Select(burst));
                if g.armed != Some(burst) {
                    return Err(format!(
                        "Gun targeting / {:?} / {}",
                        g.shown_panel(),
                        g.note
                    ));
                }
                self.detour = 6;
                return Ok(self.frame("burst"));
            }
            6 => {
                g.act(h, Action::Target(one));
                if g.pending.is_none() || g.campaign.bag.load(gun).total() != 27 {
                    return Err("Invalid fired burst".into());
                }
                self.detour = 7;
            }
            7 => {
                if g.pending.is_some() {
                    if g.timer <= 145 {
                        return Ok(self.frame("flash"));
                    }
                    return Ok(None);
                }
                if let Some(f) = self.frame("muzzle") {
                    return Ok(Some(f));
                }
                reset(g, h);
                for i in [one, two] {
                    g.units[i].f.wounds = 0;
                    g.units[i].f.bashing = 0;
                }
                if g.sweep_targets(one, sweep).len() != 2 {
                    return Err("Strafe area".into());
                }
                g.act(h, Action::Select(sweep));
                self.detour = 8;
                return Ok(self.frame("sweep"));
            }
            8 => {
                g.act(h, Action::Target(one));
                if g.pending.is_none() || g.campaign.bag.load(gun).total() != 0 {
                    return Err("Strafe didn't empty magazine".into());
                }
                self.detour = 9;
            }
            9 => {
                if g.pending.is_some() {
                    return Ok(None);
                }
                if !g
                    .history
                    .iter()
                    .any(|e| e.starts_with("Strafe /") && e.ends_with("2 targets"))
                {
                    return Err("Sweep roll missing".into());
                }
                // The sweep may have killed a three-box extra. The next exercise
                // needs two living targets on both settings.
                reset(g, h);
                for j in [one, two] {
                    let f = &mut g.units[j].f;
                    f.wounds = 0;
                    f.aggravated = 0;
                    f.bashing = 0;
                }
                g.campaign.bag.equip(Item::Sword);
                g.campaign.bag.add(Item::Nine, 10);
                g.campaign.bag.reload(gun);
                g.refresh(h);
                stage(g, h, two, [-740., -555., 8.]);
                let pair = Series([
                    Some(Step::Attack(bullet, Some(one))),
                    Some(Step::Attack(Attack::Strike, Some(two))),
                    None,
                    None,
                ]);
                if !g.series_preview(pair).is_ok_and(|steps| steps[1].1 == 8) {
                    return Err(format!("Gun and sword / {:?}", g.series_preview(pair)));
                }
                self.detour = 10;
                g.reload = Some(before.clone());
            }
            10 => {
                if g.snapshot() != *before || self.restored != 3 || !same_turn(before, &g.campaign)
                {
                    return Err("Range drill affected story".into());
                }
                g.save(false);
                println!(
                    "Phase 48 verified. Reload, incoming pistol shot and declaration restored. Body targeting, two-target sweep, gun and sword, dodge and 30/27/0 loaded rounds verified. Laboratory restored."
                );
                self.finished = true;
            }
            _ => unreachable!(),
        }
        Ok(None)
    }
}
