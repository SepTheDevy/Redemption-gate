//! Solo exploration, turn mode, inventory storage and terrain checks.
use super::*;

impl Gate {
    /// The clock controls exploration only. Combat owns its own turn order.
    pub(super) fn toggle_turns(&mut self) {
        if self.phase != Phase::Explore || !self.ready() || !self.world_runs() {
            self.note = if self.phase == Phase::Explore {
                "Finish the current action first."
            } else {
                "Not during a fight."
            }
            .into();
            return;
        }
        self.rules.stepping = !self.rules.stepping;
        self.rules.steps = 0;
        self.units[HERO].acted = false;
        if self.rules.stepping {
            self.explore_turn();
        } else {
            self.remaining = 0.;
            self.note = "Free exploration.".into();
        }
    }

    // DA20 p.225, Silence of Death. While the scout has Obfuscate, the
    // mobile zone suppresses nearby sound. It does not conceal movement.
    pub(super) fn silence(&self) -> bool {
        self.rules.sneaking && self.campaign.obfuscate()
    }
    pub(super) fn field_action(&mut self, h: &Handle, p: Plan) {
        let b = &mut self.campaign.bag;
        match p {
            Plan::Hide => {
                self.units[HERO].condition.powers.hidden = false;
                self.rules.sneaking = !self.rules.sneaking;
                self.note = if self.silence() {
                    "Silence of Death / 7 m. Stay out of sight."
                } else if self.rules.sneaking {
                    "Hidden. Approach for a contested ambush."
                } else {
                    "You leave hiding."
                }
                .into();
            }
            Plan::Swap => {
                b.ranged = !b.ranged;
                b.sheathed = false;
                if b.ranged
                    && let Some(g) = b.gun()
                {
                    self.note = b.gun_line(g);
                } else {
                    self.note = if b.ranged {
                        "Shortbow ready. Primary attack fires one arrow."
                    } else {
                        "Melee weapon ready."
                    }
                    .into();
                }
            }
            Plan::Sheathe => {
                b.sheathed = !b.sheathed;
                b.ranged = false;
                self.note = if b.sheathed {
                    "Weapon sheathed. Primary attack is a punch."
                } else {
                    "Weapon drawn."
                }
                .into();
            }
            Plan::Dual => {
                b.ranged = false;
                b.sheathed = false;
                b.hold_dagger(!b.dual);
                self.note = if b.dual {
                    "Off-hand dagger. Parry at 5. No free extra attack.".into()
                } else {
                    let blade = b.get(Slot::Main).map_or("Sword", Item::name);
                    format!("{blade} in both hands. +1 damage die.")
                };
            }
            _ => return,
        }
        self.aim = None;
        let free = self.free_swap(p);
        if free {
            self.use_gift(HERO, wonders::Gift::Swap);
        }
        self.refresh(h);
        self.units[0].acted = !free && (self.phase == Phase::Player || self.rules.stepping);
        if self.phase == Phase::Explore {
            self.save(false);
        }
    }
    pub(super) fn explore_turn(&mut self) {
        self.rules.steps += 1;
        if let Some(v) = self.campaign.journey.vitae.as_mut() {
            v.next_turn()
        }
        self.units[0].acted = false;
        self.units[0].condition.moved = 0.;
        self.remaining = self.walk_metres(HERO) * METRE;
        self.note.clear();
    }
    pub(super) fn primary(&self) -> Attack {
        if let Some(a) = self.rules.extra {
            a.attack
        } else if self.rules.grip.is_some_and(|g| g.clinch) {
            Attack::Crush
        } else if self.campaign.bag.ranged && !self.hero().wolf_form() {
            self.campaign
                .bag
                .gun()
                .map_or(Attack::Shot, |g| g.shot(FireMode::Single))
        } else {
            Attack::Strike
        }
    }
    /// Why nothing can be put into the storage or taken out of it now.
    pub(super) fn storage_block(&self) -> Option<&'static str> {
        if self.phase != Phase::Explore {
            Some("The storage opens between fights.")
        } else if !self.ready() {
            Some(bench::BUSY)
        } else if !self.action_free() {
            Some("Your action is spent. Close this window and end the turn first.")
        } else {
            None
        }
    }
    pub(super) fn storage(&mut self, h: &Handle, i: Item, n: u16, deposit: bool) {
        if let Some(why) = self.storage_block() {
            self.note = why.into();
            return;
        }
        let limit = self.campaign.capacity();
        let b = &mut self.campaign.bag;
        let slot = &mut self.campaign.stash[i as usize];
        let count = if deposit {
            n.min(b.spare(i)).min(u16::MAX - *slot)
        } else {
            n.min(*slot).min(u16::MAX - b.count(i))
        };
        if deposit {
            for _ in 0..count {
                b.move_one(i, &mut self.campaign.stored);
            }
            *slot += count;
        } else {
            if b.weight_tenths() + u32::from(count) * u32::from(i.weight()) >= 2 * limit {
                self.note = "Too heavy to carry. Store something else first.".into();
                return;
            }
            self.campaign.stored.transfer(&mut b.pieces, i, count);
            *slot -= count;
            b.add(i, count);
        }
        if self.panel == Panel::Camp {
            // The last page may have become empty.
            self.turn_storage(0);
        }
        self.hud.details = None;
        self.note = format!(
            "{}   x{count}   {}",
            i.name(),
            if deposit { "stored." } else { "retrieved." }
        );
        self.refresh(h);
        self.save(false);
    }
    /// One piece of gear into storage or back: exactly the one clicked, `0`
    /// for an ordinary one.
    pub(super) fn store_copy(&mut self, h: &Handle, i: Item, mark: u64, deposit: bool) {
        if let Some(why) = self.storage_block() {
            self.note = why.into();
            return;
        }
        let limit = self.campaign.capacity();
        let c = &mut self.campaign;
        let held = c.stash[i as usize];
        if deposit {
            if held == u16::MAX {
                return;
            }
            let moved = if mark == 0 {
                c.bag.move_one(i, &mut c.stored)
            } else {
                c.bag.send_piece(mark, &mut c.stored).is_ok()
            };
            if !moved {
                self.note = "Unequip it first.".into();
                return;
            }
            c.stash[i as usize] = held + 1;
        } else {
            if c.bag.weight_tenths() + u32::from(i.weight()) >= 2 * limit {
                self.note = "Too heavy to carry. Store something else first.".into();
                return;
            }
            let rolled = c.stored.0.iter().filter(|p| p.item == i).count();
            let own = c
                .stored
                .0
                .iter()
                .position(|p| p.mark == mark && p.item == i);
            if held == 0 || own.is_none() && (mark != 0 || usize::from(held) <= rolled) {
                self.note = "That item is no longer there.".into();
                return;
            }
            if let Some(k) = own {
                let mut piece = c.stored.0.remove(k);
                piece.worn = false;
                c.bag.pieces.0.push(piece);
            }
            c.stash[i as usize] = held - 1;
            c.bag.add(i, 1);
        }
        if self.panel == Panel::Camp {
            self.turn_storage(0);
        }
        self.hud.details = None;
        self.note = format!(
            "{}   {}",
            i.name(),
            if deposit { "stored." } else { "retrieved." }
        );
        self.refresh(h);
        self.save(false);
    }
    fn trim_load(&mut self) -> bool {
        let limit = self.campaign.capacity();
        let b = &mut self.campaign.bag;
        let mut sent = false;
        // Never remove equipped items. Prefer duplicate, heavy items. Leave
        // working supplies accessible unless they alone would immobilize us.
        for pass in 0..3 {
            let mut items = b.order.clone();
            items.sort_by_key(|i| std::cmp::Reverse(i.weight()));
            for i in items {
                if i.weight() == 0 || pass == 0 && i.slot().is_none() {
                    continue;
                }
                let keep = match i {
                    Item::Arrow => 24,
                    Item::Elixir | Item::Minor | Item::Major => 5,
                    Item::Remedy | Item::Holy | Item::Stake => 3,
                    _ => 1,
                };
                let store = &mut self.campaign.stash[i as usize];
                while b.weight_tenths() > limit
                    && *store < u16::MAX
                    && (pass == 2 || b.count(i) > keep)
                    && b.move_one(i, &mut self.campaign.stored)
                {
                    *store += 1;
                    sent = true;
                }
            }
        }
        sent
    }
    pub(super) fn auto_store(&mut self, h: &Handle) {
        if self.trim_load() {
            self.log("Excess supplies moved to storage. Retrieve them through inventory.".into());
        }
        self.refresh(h);
    }

    // Sample both directions at decision points so declarations, hit
    // previews and the actual roll account for the same obstructions.
    pub(super) fn sample_cover(&mut self, h: &Handle) {
        for i in self.team()..self.units.len() {
            if self.units[i].alive() && self.units[i].engaged {
                self.units[i].condition.lanes = (0..self.team())
                    .filter(|&j| self.units[j].alive())
                    .map(|j| footing::Lane {
                        hero: self.units[j].person.unwrap_or_default(),
                        own: self.blocked(h, j, i),
                        foe: self.blocked(h, i, j),
                    })
                    .collect();
            }
        }
        self.load_cover();
    }
    /// The marks on the enemies are those of the hero in control.
    pub(super) fn load_cover(&mut self) {
        for i in self.team()..self.units.len() {
            if let Some(lane) = self.lane(i, HERO) {
                self.units[i].condition.cover = lane.own.min(3);
                self.units[i].condition.shooter_cover = lane.foe.min(3);
            }
        }
    }
    /// A turn from an older save, or somebody who has just turned up, has no
    /// lanes yet. Measure them before anyone counts on them.
    pub(super) fn find_lanes(&mut self, h: &Handle) {
        let unknown = |u: &Unit| u.alive() && u.engaged && u.condition.lanes.is_empty();
        if self.phase != Phase::Explore && self.units[self.team()..].iter().any(unknown) {
            self.sample_cover(h);
        }
    }
    /// How much of a body the shooter cannot see. Four hides all of it.
    fn blocked(&self, h: &Handle, from: usize, to: usize) -> u8 {
        let (a, b) = (&self.units[from], &self.units[to]);
        self.obstructions(h, a.at, a.kind.height(), b.at, b.kind.height())
    }
    pub(super) fn cover(&self, h: &Handle, from: usize, to: usize) -> u8 {
        self.blocked(h, from, to).min(3)
    }
    // A fourth blocked sample closes the lane entirely. Cover penalties max out
    // at three so the same four rays must also guard a shot before spending ammo.
    pub(super) fn obstructions(
        &self,
        h: &Handle,
        mut start: Pos,
        shooter: f32,
        at: Pos,
        target: f32,
    ) -> u8 {
        start[2] += shooter * 0.72;
        [0.18, 0.42, 0.68, 0.92]
            .into_iter()
            .filter(|z| {
                let mut end = at;
                end[2] += target * z;
                !self.map.ray(h, start, end) || self.crates.iter().any(|c| c.intersects(start, end))
            })
            .count() as u8
    }

    /// Why nobody can climb now, wherever the slope is.
    pub(super) fn climb_reason(&self) -> Option<&'static str> {
        (!self.action_free()
            || !self.movable()
            || self.rules.grip.is_some()
            || self.hero().condition.prone
            || self.rules.surprise.is_some())
        .then_some("Climbing requires an action and free movement.")
    }
    pub(super) fn climb(&mut self, h: &Handle, point: Pos) {
        if let Some(why) = self.climb_reason() {
            self.note = why.into();
            return;
        }
        let from = self.hero().at;
        let (_, to) = self.map.locate(point);
        if (to[2] - from[2]).abs() < METRE * 0.5 || !self.walk_to(h, HERO, to, Goal::Climb) {
            self.note = "Choose a connected slope at least half a metre higher or lower.".into();
            return;
        }
        let bounded = self.phase == Phase::Player || self.rules.stepping;
        let f = self.profile(HERO);
        let diff = (6 + f.difficulty_penalty() + self.outnumbered(None)).min(10);
        let r = self.wp_roll(f.active(f.athletics), diff);
        self.units[0].acted = bounded;
        let vertical = f32::from(r.successes) * 3. * METRE;
        self.record_test(
            HERO,
            "Climb",
            &r,
            diff,
            dice::athletic(f),
            &format!("Climbed {} m.", 3 * r.successes),
        );
        self.trace(format!(
            "Climb   {}   /   {} m vertical progress.",
            dice::action(&r, diff),
            3 * r.successes
        ));
        if r.successes == 0 {
            self.stop(h);
            self.note = if r.botch {
                self.units[0].condition.prone = bounded;
                "You lose your footing and slip."
            } else {
                "No progress. Try again on your next action."
            }
            .into();
            return;
        }
        if let Some(w) = &mut self.walk {
            w.route = nav::pitch(from, w.route.make_contiguous(), vertical, w.left).into();
            self.note = format!(
                "Climbing   /   {} successes   /   up to {} m",
                r.successes,
                3 * r.successes
            );
        }
    }
}

// NIL sight only tests world surfaces. A separate wooden crate is a
// rotated NOD mesh. Keep its local bounds once per map and clip each ray
// in the same model frame as scene3d::object_of.
#[derive(Clone, Copy, Debug)]
pub(super) struct CrateCover {
    pub key: usize,
    pub at: Pos,
    axes: [Pos; 3],
    min: Pos,
    max: Pos,
}
impl CrateCover {
    /// A box on the floor: half its depth, half its width and its height.
    #[cfg(test)]
    pub(super) fn block(at: Pos, [x, y, z]: Pos) -> Self {
        Self {
            key: 900,
            at,
            axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            min: [-x, -y, 0.],
            max: [x, y, z],
        }
    }
    pub(super) fn load(r: &mut Running, install: &Install) -> Vec<Self> {
        let mut crates = Vec::new();
        for (key, t) in r.world.things.iter().enumerate() {
            if r.gone[key]
                || !(t.tmpl.contains("crate")
                    || matches!(t.tmpl.as_str(), "boxespalettized" | "boxsingle"))
                || t.thing_type == 0
            {
                continue;
            }
            let Some(m) = t.model.as_deref().and_then(|b| r.assets.model(install, b)) else {
                continue;
            };
            let mut min = [f32::INFINITY; 3];
            let mut max = [f32::NEG_INFINITY; 3];
            for v in &m.vertices {
                for k in 0..3 {
                    min[k] = min[k].min(v.position[k]);
                    max[k] = max[k].max(v.position[k]);
                }
            }
            if (0..3).all(|k| min[k] < max[k]) {
                crates.push(Self {
                    key,
                    at: t.position,
                    axes: t.rotation,
                    min,
                    max,
                });
            }
        }
        crates
    }
    pub(super) fn intersects(&self, a: Pos, b: Pos) -> bool {
        let mut lo = 0.0001f32;
        let mut hi = 0.9999f32;
        for i in 0..3 {
            let axis = self.axes[i];
            let x = (0..3).map(|k| axis[k] * (a[k] - self.at[k])).sum::<f32>();
            let d = (0..3).map(|k| axis[k] * (b[k] - a[k])).sum::<f32>();
            if d.abs() < 0.0001 {
                if x < self.min[i] || x > self.max[i] {
                    return false;
                }
                continue;
            }
            let p = (self.min[i] - x) / d;
            let q = (self.max[i] - x) / d;
            lo = lo.max(p.min(q));
            hi = hi.min(p.max(q));
            if lo > hi {
                return false;
            }
        }
        true
    }
}
#[cfg(test)]
mod crate_tests {
    use super::*;
    #[test]
    fn rotated_cover_clips_both_directions_but_allows_shots_above() {
        let c = CrateCover {
            key: 8,
            at: [20., 80., 0.],
            axes: [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]],
            min: [-25., -10., 0.],
            max: [25., 10., 40.],
        };
        let (a, b) = ([0., 101., 35.], [50., 101., 35.]);
        assert!(c.intersects(a, b) && c.intersects(b, a));
        assert!(!c.intersects([0., 101., 43.], [50., 101., 43.]));
        assert!(!c.intersects(a, [8., 101., 35.]));
        assert!(!c.intersects([31., 55., 5.], [31., 105., 5.]));
    }

    #[test]
    fn cover_is_measured_again_when_another_hero_takes_the_turn() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut c = Campaign::default();
        c.journey.vitae = Some(vitae::Vitae::christof(true));
        c.journey.story.fealty = 2;
        c.recruit_wilhem();
        let mut g = Gate::new(1, c, None);
        g.map = nav::Map::practice_floor();
        // Christof stands behind a tall crate, Wilhem has an open line.
        g.crates.push(CrateCover {
            key: 8,
            at: [100., 0., 0.],
            axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            min: [-10., -30., 0.],
            max: [10., 30., 200.],
        });
        for (i, (kind, at)) in [
            (Kind::Christof, [0.; 3]),
            (Kind::Christof, [0., 250., 0.]),
            (Kind::Szlachta, [200., 0., 0.]),
        ]
        .into_iter()
        .enumerate()
        {
            let mut u = Unit::new(15 + i as i32, 100 + i, kind, at, 0);
            if i < 2 {
                let c = g.campaign.sheet(i);
                u.person = Some(c.party.lead);
                u.f = Gate::equipped_fighter(&c, i as u8);
            }
            u.engaged = true;
            u.score = 15 - i as i16;
            g.units.push(u);
        }
        g.order = vec![0, 1, 2];
        g.round = 1;
        g.phase = Phase::Player;
        g.target = Some(2);
        g.sample_cover(&h);
        let seen = |g: &Gate| {
            let c = &g.units[2].condition;
            (c.cover, c.shooter_cover)
        };
        assert_eq!(seen(&g), (3, 3));
        let check = |who, to| {
            let k = Attack::Shot;
            let (f, v) = g.forecast_pair(who, k, to, g.offense(who, k, to));
            (f.mods.cover, v.mods.cover)
        };
        assert_eq!(check(0, 2), (3, 3));
        assert_eq!(check(1, 2), (0, 0));
        assert_eq!(check(2, 1), (0, 0));
        g.end_turn();
        assert_eq!(g.hero().person, Some(party::Person::Wilhem));
        g.advance(&h, 16);
        assert_eq!(seen(&g), (0, 0), "Wilhem has a clear shot");
        assert_eq!(g.profile(2).mods.cover, 0);
        // The enemy's turn puts the hero it goes for into the first place.
        g.units[2].condition.grudge = Some(party::Person::Christof);
        g.units[2].condition.quarry = Some((1, party::Person::Christof));
        g.wits = wits::Wits::from_dice(1);
        g.end_turn();
        g.advance(&h, 16);
        assert_eq!(g.hero().person, Some(party::Person::Christof));
        assert_eq!(seen(&g), (3, 3), "Christof is still behind the crate");
    }

    #[test]
    fn a_shooter_behind_a_crate_walks_to_an_open_lane_and_fires() {
        use crate::gate::choice::{Act, tests};
        let (mut g, h) = tests::scene(&[Kind::Resident(Resident::LeopoldAide)]);
        g.units[1].at = [250., 0., 0.];
        g.crates = vec![CrateCover {
            key: 8,
            at: [170., 0., 0.],
            axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            min: [-10., -60., 0.],
            max: [10., 60., 200.],
        }];
        let shot = g.shots(1)[0];
        assert!(shot.ranged() && !g.can_hit(&h, 1, HERO, shot));
        let rows = tests::play(&mut g, &h);
        let fires = |c: &choice::Choice| c.options[0].pick == choice::Pick::Turn(Act::Attack);
        assert!(rows.iter().any(fires), "{rows:#?}");
        assert!(g.can_hit(&h, 1, HERO, shot));
    }
}
