//! A single alarm has a source. Nobody relays it down the whole map.
//! Keep the walk check lazy, especially for blows with nobody nearby.
use super::*;
use faction::Faction;

struct Signal {
    at: Pos,
    tree: Option<nav::Tree>,
}

impl Signal {
    fn new(at: Pos) -> Self {
        Self { at, tree: None }
    }

    fn reaches(&mut self, map: &nav::Map, to: Pos, metres: f32) -> bool {
        self.by_route(map, to, metres, 2.)
    }

    fn by_route(&mut self, map: &nav::Map, to: Pos, metres: f32, climb: f32) -> bool {
        let limit = metres * METRE;
        if map.faces.is_empty()
            || (self.at[2] - to[2]).abs() > 2. * METRE
            || distance(self.at, to) > limit
            || map.shut_between(self.at, to)
        {
            return false;
        }
        let tree = self.tree.get_or_insert_with(|| map.tree(self.at));
        let Some(route) = map.route(tree, self.at, to) else {
            return false;
        };
        let mut last = self.at;
        nav::length(self.at, &route) <= limit
            && route.into_iter().all(|p| {
                let clear =
                    (self.at[2] - p[2]).abs() <= climb * METRE && !map.shut_between(last, p);
                last = p;
                clear
            })
    }
}

impl Gate {
    /// Only a conspicuous party gives itself away. Waiting companions and
    /// those strung out on the far side of a door do not count.
    fn marching(&self) -> bool {
        if self.team() < 3
            || !self.lavish()
            || self.rules.sneaking
            || self.campaign.party.waiting
            || !self.hero().alive()
        {
            return false;
        }
        let at = self.hero().at;
        self.campaign
            .party
            .others
            .iter()
            .zip(self.units.iter().skip(1))
            .filter(|(p, u)| {
                !p.waiting
                    && u.alive()
                    && u.wild().shelter.is_none()
                    && !u.thought().shelter()
                    && (at[2] - u.at[2]).abs() <= 2. * METRE
                    && distance(at, u.at) <= 8. * METRE
                    && !self.map.shut_between(at, u.at)
            })
            .take(2)
            .count()
            == 2
    }

    /// A lookout covering the approach can distinguish a full party farther
    /// down a straight lane. Both displays of the cone use this distance.
    pub(in crate::gate) fn watch_range(&self, u: &Unit, delta: [f32; 2]) -> f32 {
        if self.phase == Phase::Explore
            && !u.dormant()
            && u.condition.blinded == 0
            && !u.condition.disarmed
            && let Kind::Resident(r) = u.kind
            && (r == Resident::BowGhoul || r.gunner().is_some() && u.boss().is_none())
            && u.facing(delta)
            && self.marching()
        {
            // A gunner can cover a longer stretch of corridor.
            return if r == Resident::BowGhoul { 11. } else { 15. } * METRE;
        }
        u.alert_range(delta, self.rules.sneaking, self.silence())
    }

    /// One Lasombra can spend its own blood to try a shadow ambush.
    /// The sentry must see the company for itself and win the normal
    /// opposed roll. Scouting, a torch or Auspex denies that opening.
    pub(super) fn set_watch(&mut self, first: &[usize]) -> Option<usize> {
        if !self.marching() || self.auspex() || self.torchlit(self.hero().at) {
            return None;
        }
        let at = self.hero().at;
        let who = first
            .iter()
            .copied()
            .filter(|&i| {
                let u = &self.units[i];
                u.kind == Kind::Resident(Resident::BowGhoul)
                    && self.range(i) > self.reach(i)
                    && u.condition.blinded == 0
                    && u.facing([at[0] - u.at[0], at[1] - u.at[1]])
                    && !self.torchlit(u.at)
            })
            .min_by(|&a, &b| self.range(a).total_cmp(&self.range(b)))?;
        if !self.open_shadow(who) {
            return None;
        }
        self.log(
            "A crossbow waits in shadow. Sneak, scout or carry a lit torch to prevent this ambush."
                .into(),
        );
        Some(who)
    }

    /// The sentry was already watching this approach at a distance.
    /// 'first' contains only those who actually detected the party,
    /// before the neighbours joined. A tie or win spends the ordinary
    /// turn first. Visible gunmen cannot deny a defense.
    pub(super) fn ready_gunner(&self, first: &[usize]) -> Option<usize> {
        if !self.marching() || self.auspex() {
            return None;
        }
        let at = self.hero().at;
        first
            .iter()
            .copied()
            .filter(|&i| {
                let u = &self.units[i];
                u.alive()
                    && !u.dormant()
                    && !u.unseen()
                    && u.boss().is_none()
                    && !u.condition.disarmed
                    && u.condition.blinded == 0
                    && !u.condition.prone
                    && self.range(i) >= 8. * METRE
                    && u.facing([at[0] - u.at[0], at[1] - u.at[1]])
                    && self.ammo(i).is_some_and(|a| a.loaded.total() > 0)
            })
            .min_by(|&a, &b| self.range(a).total_cmp(&self.range(b)))
    }

    /// A ward can hear a group around a bend even if its maker only
    /// sees the leader. A different storey or a shut door blocks it.
    pub(in crate::gate) fn ward_hears_company(&self, who: usize) -> bool {
        if self.team() < 3 || !self.lavish() || self.rules.sneaking {
            return false;
        }
        let mut signal = Signal::new(self.units[who].at);
        self.units[..self.team()]
            .iter()
            .filter(|u| {
                u.alive()
                    && u.wild().shelter.is_none()
                    && !u.thought().shelter()
                    && signal.reaches(&self.map, u.at, 12.)
            })
            .take(3)
            .count()
            == 3
    }

    fn idle_guard(&self, u: &Unit) -> bool {
        !u.engaged
            && u.alive()
            && !u.kind.neutral()
            && u.kind != Kind::Resident(Resident::Allatius)
            && !self.campaign.journey.scene_waiting(u.key)
    }

    /// Keep the original close group. A guard around two turns of a
    /// stairwell, or looking away from a quiet approach, can be bypassed.
    pub(super) fn alert_neighbours(
        &self,
        h: &Handle,
        tree: &nav::Tree,
        group: &mut Vec<usize>,
        quiet: bool,
        lookout: Option<usize>,
    ) {
        let mut signals: Vec<_> = group
            .iter()
            .map(|&i| (i, Signal::new(self.units[i].at)))
            .collect();
        // The three attackers in Samuel's scene already agreed to spring
        // the ambush together. One stands behind the dumpster in the alley.
        let docks = self.campaign.journey.room == prague::Room::Place(93)
            && self.campaign.journey.story.ny.ambush
            && group
                .iter()
                .any(|&i| self.units[i].kind == Kind::Resident(Resident::DockSabbat));
        for (i, u) in self.units.iter().enumerate().skip(self.team()) {
            if !self.idle_guard(u) || group.contains(&i) || tree.cost[u.cell] == u32::MAX {
                continue;
            }
            if docks && u.kind == Kind::Resident(Resident::DockSabbat)
                || signals.iter_mut().any(|(from, s)| {
                    let d = distance(s.at, u.at);
                    let delta = [s.at[0] - u.at[0], s.at[1] - u.at[1]];
                    // The armed guards covering a lane can see their
                    // sentry take aim. Only the original lookout signals.
                    let watch = lookout == Some(*from)
                        && d <= 8. * METRE
                        && !quiet
                        && !u.dormant()
                        && !u.unseen()
                        && u.boss().is_none()
                        && u.condition.blinded == 0
                        && u.faction().is_some()
                        && u.faction() == self.units[*from].faction()
                        && self.ammo(i).is_some();
                    // Someone standing at arm's length can hear a quiet
                    // approach from behind. Admit them now so a free
                    // ambush is not cancelled on its final step.
                    (watch || d < 325.)
                        && (!quiet
                            || (!u.dormant() && u.detects_at(delta, d, true, self.silence())))
                        && self.map.sight(h, s.at, u.at)
                        && s.reaches(&self.map, u.at, if watch { 8. } else { 7. })
                })
            {
                group.push(i);
            }
        }
    }

    fn hushed(&self, at: Pos) -> bool {
        self.silence() && distance(at, self.hero().at) <= 7. * METRE
    }

    // Test from the muzzle, not the party leader.
    pub(super) fn report_gunfire(&mut self, h: &Handle, who: usize) {
        let at = self.units[who].at;
        if !self.hushed(at) {
            self.witnesses(h, at, None, true);
        }
    }

    pub(super) fn report_clash(&mut self, h: &Handle, who: usize, to: usize, kind: Attack) {
        if self.level() == Level::Story
            || self.first_steps()
            || self.alone()
            || (who < self.team()) == (to < self.team())
        {
            return;
        }
        let foe = if who < self.team() { to } else { who };
        let u = &self.units[foe];
        let Some(banner) = u.faction() else { return };
        if !u.engaged || u.kind.neutral() || u.kind == Kind::Resident(Resident::Allatius) {
            return;
        }
        // Arrows and feeding can be seen, but carry no clash of steel.
        let loud =
            !kind.ranged() && !matches!(kind, Attack::Bite | Attack::Feed(_)) && !self.hushed(u.at);
        self.witnesses(h, u.at, Some(banner), loud);
    }

    fn witnesses(&mut self, h: &Handle, at: Pos, banner: Option<Faction>, loud: bool) {
        if self.order.is_empty() || self.phase == Phase::Explore || self.map.faces.is_empty() {
            return;
        }
        let mut signal = Signal::new(at);
        let mut group = Vec::new();
        let mut listening = Vec::new();
        for (i, u) in self.units.iter().enumerate().skip(self.team()) {
            if !self.idle_guard(u) || distance(at, u.at) > 8. * METRE {
                continue;
            }
            let clear = self.map.sight(h, at, u.at);
            let reach = if let Some(side) = banner {
                if u.faction() != Some(side) || u.boss().is_some() || u.unseen() || u.dormant() {
                    continue;
                }
                if clear && u.condition.blinded == 0 && u.facing([at[0] - u.at[0], at[1] - u.at[1]])
                {
                    8.
                } else if !loud {
                    continue;
                } else if clear {
                    6.
                } else {
                    3.
                }
            } else if clear {
                8.
            } else {
                4.
            };
            if signal.reaches(&self.map, u.at, reach) {
                group.push(i);
            } else if loud
                && self.level() != Level::Story
                && !self.first_steps()
                && !u.unseen()
                && !u.dormant()
                && u.boss().is_none()
                && u.speaks()
                && distance(at, u.at) <= 4. * METRE
                && self.map.through_one_door(h, u.at, at)
            {
                listening.push(i);
            }
        }
        // Watch the door from the safe side. Nobody gets a target or a
        // place in initiative until there is an actual way through.
        for i in listening {
            let u = &mut self.units[i];
            u.condition.face(u.at, at);
            CombatWorld::face(h, u.id, at);
        }
        if !group.is_empty() {
            let reason = if banner.is_some() {
                "The fighting alerts"
            } else {
                "Gunfire heard by"
            };
            self.log(format!("{reason} {} nearby.", group.len()));
            self.engage_group(h, at, &group, false);
        }
    }

    fn can_call(&self, i: usize) -> bool {
        let u = &self.units[i];
        let c = &u.condition;
        u.engaged
            && u.alive()
            && (u.speaks() || u.kind == Kind::Resident(Resident::Vozhd))
            && u.faction().is_some()
            && !u.unseen()
            && !u.kind.neutral()
            && !self.bound(i)
            && !self.commanded(i)
            && !c.grounded(self.round)
            && c.dazed < self.round
            && c.nerve.gone.is_none()
            && c.nerve.broke.is_none()
            && !self.hushed(u.at)
            && !(0..self.team()).any(|j| self.rules_of(j).suppression == Some(i))
            && !self.campaign.journey.scene_waiting(u.key)
    }

    fn can_answer(&self, h: &Handle, from: usize, signal: &mut Signal, j: usize) -> bool {
        let u = &self.units[j];
        let caller = &self.units[from];
        if !self.idle_guard(u) || u.unseen() || u.dormant() || u.boss().is_some() {
            return false;
        }
        // A ritual can reach across the hall, beyond earshot. It still
        // needs a living gargoyle on this floor and an open route.
        if caller.kind == Kind::Resident(Resident::Virstania) {
            return caller.blood > 2
                && u.kind == Kind::Resident(Resident::Gargoyle)
                // The sloping passage in the hall climbs about 2.3 m.
                // The guard itself must still be on the caster's floor.
                && signal.by_route(&self.map, u.at, 80., 2.5);
        }
        let friendly = if caller.kind == Kind::Resident(Resident::Vozhd) {
            u.kind == Kind::Resident(Resident::Hellhound)
        } else {
            u.faction() == caller.faction()
        };
        if !friendly || distance(signal.at, u.at) > 13. * METRE {
            return false;
        }
        let reach = if self.map.sight(h, signal.at, u.at) {
            13.
        } else {
            8.
        };
        signal.reaches(&self.map, u.at, reach)
    }

    /// One warning per encounter on Ruthless. Reserve a particular
    /// ally so that moving, closing a door or killing that ally matters.
    pub(super) fn warn_of_help(&mut self, h: &Handle) {
        if self.round != 1 || !self.marching() {
            return;
        }
        for &i in &self.order {
            let u = &self.units[i];
            let howl = u.kind == Kind::Resident(Resident::Vozhd);
            let ritual = u.kind == Kind::Resident(Resident::Virstania);
            if i < self.team() || u.boss().is_some() && !howl && !ritual || !self.can_call(i) {
                continue;
            }
            let mut s = Signal::new(u.at);
            let Some(j) = (self.team()..self.units.len())
                .filter(|&j| self.can_answer(h, i, &mut s, j))
                .min_by(|&a, &b| {
                    distance(u.at, self.units[a].at).total_cmp(&distance(u.at, self.units[b].at))
                })
            else {
                continue;
            };
            self.units[i].condition.calling = Some(j);
            if ritual {
                let can_respond = self
                    .order
                    .iter()
                    .take_while(|&&n| n != i)
                    .any(|&n| n < self.team());
                let warning = if can_respond {
                    "Virstania calls a gargoyle. Wound her arm or hand before she acts."
                } else {
                    "Gargoyle due in round two. Wound Virstania’s arm or hand."
                };
                self.log(warning.into());
            } else if howl {
                self.log(
                    "Howl in round two. Hold the Vozhd or lure it away from its hound.".into(),
                );
            } else {
                self.log(format!(
                    "Call for help in round two. Hold or daze {}.",
                    self.log_name(i)
                ));
            }
            return;
        }
    }

    pub(super) fn interrupt_calls(&mut self) {
        for i in self.team()..self.units.len() {
            if let Some(j) = self.units[i].condition.calling
                && (self.round > 2 || !self.can_call(i) || !self.idle_guard(&self.units[j]))
            {
                self.units[i].condition.calling = None;
                if !self.units[j].engaged {
                    self.log(format!(
                        "{} loses the chance to call for help.",
                        self.log_name(i)
                    ));
                }
            }
        }
    }

    /// Recall the actual guard. Preserve its identity, wounds, loot and
    /// ordinary initiative. A packed or obstructed floor spoils the ritual.
    fn recall_gargoyle(&mut self, h: &Handle, i: usize, j: usize) -> bool {
        let at = self.units[i].at;
        let mut signal = Signal::new(at);
        let landing = (0..12).find_map(|k| {
            let (s, c) = (k as f32 * std::f32::consts::TAU / 12.).sin_cos();
            let p = [at[0] + 2.5 * METRE * c, at[1] + 2.5 * METRE * s, at[2]];
            let q = self.map.locate(p).1;
            (distance(p, q) < 0.6 * METRE
                && self
                    .units
                    .iter()
                    .all(|u| !u.alive() || distance(q, u.at) > 1.5 * METRE)
                && signal.reaches(&self.map, q, 3.5)
                && self.map.sight(h, at, q))
            .then_some(q)
        });
        let Some(q) = landing else {
            return false;
        };
        self.units[i].blood -= 2;
        let id = self.units[j].id;
        self.breaks_off(h, id);
        h.on(id, |r, k, _| world::place(r, k, q));
        self.units[j].at = q;
        self.spell_cue(i, Some(j), spells::Sign::Earth, true, true);
        self.log("Virstania spends 2 blood. Her gargoyle rises through the stone.".into());
        true
    }

    pub(super) fn answer_call(&mut self, h: &Handle, i: usize) {
        // The ritual can finish on her first turn, but never before
        // someone in the coterie has had a chance to disrupt it.
        let ritual = self.units[i].kind == Kind::Resident(Resident::Virstania);
        if self.round != 2
            && !(self.round == 1
                && ritual
                && self
                    .order
                    .iter()
                    .take(self.turn)
                    .any(|&a| a < self.team() && self.units[a].acted))
        {
            return;
        }
        let Some(j) = self.units[i].condition.calling.take() else {
            return;
        };
        let at = self.units[i].at;
        if self.can_call(i) && self.can_answer(h, i, &mut Signal::new(at), j) {
            if ritual {
                if !self.recall_gargoyle(h, i, j) {
                    self.log("No space for the gargoyle. The ritual fails.".into());
                    return;
                }
            } else {
                self.log(format!("{} calls {}.", self.log_name(i), self.log_name(j)));
            }
            self.engage_group(h, at, &[j], false);
            self.sample_cover(h);
        } else if !self.units[j].engaged {
            self.log(format!("No one answers {}.", self.log_name(i)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Resident::*;
    use choice::tests::{hold, wall};
    const CALLER: usize = 3;
    const GUARD: usize = 4;

    fn corridor(metres: f32) -> (Gate, Handle) {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut c = Campaign::with_wilhem();
        c.party.others.push(party::Partner::serena());
        c.level = Level::Ruthless;
        let mut g = Gate::new(47, c, None);
        g.map = nav::Map::rooms(&[(-1200., 1200., 180.)], &[]);
        for (i, p) in [Person::Christof, Person::Wilhem, Person::Serena]
            .into_iter()
            .enumerate()
        {
            let mut u = Unit::new(
                10 + i as i32,
                i,
                Kind::Christof,
                [-60., i as f32 * 55., 0.],
                0,
            );
            u.person = Some(p);
            u.f = Gate::equipped_fighter(&g.campaign.sheet(i), 0);
            u.engaged = true;
            g.units.push(u);
        }
        for (i, r) in [GreatGhoul, BowGhoul, AxeGhoul].into_iter().enumerate() {
            let x = [0., metres, metres + 2.][i];
            let mut u = Unit::new(
                25 + i as i32,
                500 + i,
                Kind::Resident(r),
                [x * METRE, 0., 0.],
                0,
            );
            u.assign(Role::Resident(r), &g.campaign);
            u.condition.facing = [-1., 0.];
            u.engaged = i == 0;
            g.units.push(u);
        }
        g.order = (0..=CALLER).collect();
        g.round = 1;
        g.phase = Phase::Player;
        g.target = Some(CALLER);
        g.hud.views.visible = vec![true; g.units.len()];
        (g, h)
    }

    #[test]
    fn a_lookout_distinguishes_a_marching_party_and_fears_the_light() {
        let (mut g, _) = corridor(9.);
        g.phase = Phase::Explore;
        g.round = 0;
        let range = |g: &Gate| g.watch_range(&g.units[GUARD], [-1., 0.]);
        let distance = 11. * METRE;
        assert_eq!(range(&g), distance);
        assert!(g.watch_range(&g.units[GUARD], [1., 0.]) < distance);
        g.campaign.party.others[1].waiting = true;
        assert!(range(&g) < distance);
        g.campaign.party.others[1].waiting = false;
        g.campaign.level = Level::Standard;
        assert!(range(&g) < distance);
        g.campaign.level = Level::Ruthless;
        g.rules.sneaking = true;
        assert!(range(&g) < distance);
        assert!(!g.ward_hears_company(GUARD));
        g.rules.sneaking = false;
        assert!(g.ward_hears_company(GUARD));
        let blood = g.units[GUARD].blood;
        g.units[GUARD].engaged = true;
        g.campaign.bag.add(Item::Torch, 1);
        g.campaign.bag.lit = true;
        assert_eq!(g.set_watch(&[GUARD]), None);
        assert_eq!(g.units[GUARD].blood, blood);
        g.campaign.bag.lit = false;
        assert_eq!(g.set_watch(&[GUARD]), Some(GUARD));
        assert_eq!(g.set_watch(&[GUARD]), None);
        assert_eq!(g.units[GUARD].blood, blood - 1);
    }

    #[test]
    fn a_gunner_needs_an_open_lane_and_a_conspicuous_company() {
        let (mut g, _) = corridor(12.);
        g.phase = Phase::Explore;
        g.round = 0;
        g.units[GUARD].kind = Kind::Resident(VenPistol);
        let range = |g: &Gate| g.watch_range(&g.units[GUARD], [-1., 0.]);
        let normal = g.units[GUARD].sight_range();
        assert_eq!(range(&g), 15. * METRE);
        assert!(g.set_watch(&[GUARD]).is_none());
        g.units[GUARD].condition.disarmed = true;
        assert_eq!(range(&g), normal);
        g.units[GUARD].condition.disarmed = false;
        g.units[GUARD].condition.blinded = 1;
        assert_eq!(range(&g), normal);
        g.units[GUARD].condition.blinded = 0;
        g.units[1].at[2] += 3. * METRE;
        assert_eq!(range(&g), normal);
        g.units[1].at[2] = 0.;
        g.units[GUARD].kind = Kind::Resident(ModernOrsi);
        assert_eq!(range(&g), normal);
    }

    #[test]
    fn a_lookout_signals_the_adjacent_gun_line_but_not_another_faction() {
        let (mut g, h) = corridor(7.);
        g.units[CALLER].kind = Kind::Resident(GioRifle);
        g.units[GUARD].kind = Kind::Resident(GioAuto);
        let neighbours = |g: &Gate, lookout| {
            let mut group = vec![CALLER];
            let tree = g.map.tree(g.hero().at);
            g.alert_neighbours(&h, &tree, &mut group, false, lookout);
            group
        };
        assert_eq!(neighbours(&g, None), vec![CALLER]);
        assert_eq!(neighbours(&g, Some(CALLER)), vec![CALLER, GUARD]);
        g.units[GUARD].kind = Kind::Resident(VenShot);
        assert_eq!(neighbours(&g, Some(CALLER)), vec![CALLER]);
        g.units[GUARD].kind = Kind::Resident(GioRifle);
        g.units[GUARD].condition.blinded = 1;
        assert_eq!(neighbours(&g, Some(CALLER)), vec![CALLER]);
    }

    #[test]
    fn one_loaded_sentry_can_win_a_normal_turn_but_no_free_shot() {
        let (mut g, _) = corridor(11.);
        g.phase = Phase::Explore;
        g.round = 0;
        g.units[GUARD].kind = Kind::Resident(GioRifle);
        g.units[GUARD].engaged = true;
        let ready = |g: &Gate| g.ready_gunner(&[GUARD]);
        assert_eq!(ready(&g), Some(GUARD));
        assert_eq!(g.ready_gunner(&[CALLER]), None);
        g.rules.sneaking = true;
        assert_eq!(ready(&g), None);
        g.rules.sneaking = false;
        g.units[GUARD].condition.facing = [1., 0.];
        assert_eq!(ready(&g), None);
        g.units[GUARD].condition.facing = [-1., 0.];
        g.units[GUARD].condition.disarmed = true;
        assert_eq!(ready(&g), None);
        g.units[GUARD].condition.disarmed = false;
        let full = g.ammo(GUARD).unwrap();
        let mut empty = full;
        empty.loaded = Default::default();
        g.store_ammo(empty);
        assert_eq!(ready(&g), None);
        g.store_ammo(full);
        let mut first = 0;
        for _ in 0..64 {
            g.rules.enemy_ambush = None;
            g.roll_opening(GUARD, HERO, Opening::Watch);
            if let Some((i, free)) = g.rules.ambusher() {
                assert_eq!((i, free), (GUARD, false));
                first += 1;
            }
        }
        assert!(first > 0 && first < 64);
    }

    #[test]
    fn outnumbered_guards_can_spend_one_action_on_opening_defense() {
        let (mut g, _) = corridor(9.);
        g.units[HERO].score = 15;
        g.units[HERO].f.weapon = Weapon::Greatsword;
        g.units[HERO].f.damage = 8;
        g.units[CALLER].score = 7;
        let guard = |g: &Gate| g.enemy_guard(CALLER, Attack::Great);
        assert!(g.under_pressure(CALLER));
        assert_ne!(guard(&g), Defense::None);
        g.campaign.level = Level::Standard;
        assert_eq!(guard(&g), Defense::None);
        g.campaign.level = Level::Ruthless;
        g.units[2].at = [-1000., 0., 0.];
        assert!(!g.under_pressure(CALLER));
        assert_eq!(guard(&g), Defense::None);
        g.units[2].at = [-100., 0., 0.];
        g.round = 2;
        assert_eq!(guard(&g), Defense::None);
        g.round = 1;
        g.rules.surprise = Some((CALLER, true));
        assert_eq!(guard(&g), Defense::None);
        g.rules.surprise = None;
        let d = g.enemy_defense(CALLER, Attack::Great);
        assert_ne!(d, Defense::None);
        assert!(g.units[CALLER].acted);
        assert_eq!(g.units[CALLER].condition.full_guard, Some(d.next()));
    }

    #[test]
    fn only_a_witness_targets_a_recent_caster_and_only_while_reachable() {
        let (mut g, _) = corridor(9.);
        let rate = |g: &Gate| {
            g.rate_heroes(CALLER)
                .into_iter()
                .find(|r| r.0 == HERO)
                .unwrap()
        };
        let before = rate(&g);
        g.notice_caster(&[]);
        assert_eq!(rate(&g), before);
        g.notice_caster(&[CALLER]);
        let after = rate(&g);
        assert_eq!(after.2, Why::Sorcery);
        assert!(after.1 > before.1);
        assert!(g.units[GUARD].condition.saw_cast.is_none());
        g.round = 2;
        assert_eq!(rate(&g).2, Why::Sorcery);
        g.units[HERO].at = [-1100., 0., 0.];
        assert_ne!(rate(&g).2, Why::Sorcery);
        g.units[HERO].at = [-60., 0., 0.];
        g.round = 3;
        assert_ne!(rate(&g).2, Why::Sorcery);
    }

    #[test]
    fn only_a_witness_sees_a_quiet_hit_and_no_one_relays_it() {
        let (mut g, h) = corridor(7.);
        g.units[GUARD].condition.facing = [1., 0.];
        g.report_clash(&h, HERO, CALLER, Attack::Bite);
        assert!(!g.units[GUARD].engaged);
        g.units[GUARD].condition.facing = [-1., 0.];
        g.turn = 2;
        let already = g.order[..=g.turn].to_vec();
        g.report_clash(&h, HERO, CALLER, Attack::Bite);
        assert!(g.units[GUARD].engaged);
        assert_eq!(g.order[..=g.turn], already);
        assert!(!g.units[GUARD + 1].engaged);
        g.report_clash(&h, CALLER, HERO, Attack::Strike);
        assert_eq!(g.order.iter().filter(|&&i| i == GUARD).count(), 1);
    }

    #[test]
    fn hear_the_clash_at_the_fighter_even_with_your_back_turned() {
        let (mut g, h) = corridor(5.);
        g.units[HERO].at = [-700., 0., 0.];
        g.units[GUARD].condition.facing = [1., 0.];
        g.campaign.level = Level::Story;
        g.report_clash(&h, 1, CALLER, Attack::Strike);
        assert!(!g.units[GUARD].engaged);
        g.campaign.level = Level::Standard;
        g.report_clash(&h, 1, CALLER, Attack::Strike);
        assert!(g.units[GUARD].engaged);
        assert!(g.units[GUARD + 1].engaged);
    }

    #[test]
    fn quiet_approach_needs_a_witness_or_steps_in_earshot() {
        let (mut g, h) = corridor(4.);
        let t = g.map.tree(g.hero().at);
        g.units[GUARD].condition.facing = [1., 0.];
        let mut group = vec![CALLER];
        g.alert_neighbours(&h, &t, &mut group, true, None);
        assert_eq!(group, [CALLER]);
        g.alert_neighbours(&h, &t, &mut group, false, None);
        assert_eq!(group, [CALLER, GUARD]);
        group.truncate(1);
        g.units[GUARD].at = [METRE, 0., 0.];
        g.alert_neighbours(&h, &t, &mut group, true, None);
        assert_eq!(group, [CALLER, GUARD]);
    }

    #[test]
    fn a_muffled_clash_turns_a_guard_to_the_door_but_does_not_drag_him_in() {
        let (mut g, h) = corridor(3.);
        g.units.truncate(GUARD + 1);
        let at = g.units[GUARD].at;
        g.units[GUARD].condition.facing = [1., 0.];
        g.map.doors.extend([wall(80.), wall(130.)]);
        g.report_clash(&h, HERO, CALLER, Attack::Strike);
        assert!(!g.units[GUARD].facing([-1., 0.]));
        g.map.doors.pop();
        g.report_clash(&h, HERO, CALLER, Attack::Shot);
        assert!(!g.units[GUARD].facing([-1., 0.]));
        g.report_clash(&h, HERO, CALLER, Attack::Strike);
        assert!(g.units[GUARD].facing([-1., 0.]));
        assert_eq!(g.units[GUARD].at, at);
        assert!(!g.units[GUARD].engaged && !g.order.contains(&GUARD));
        g.map.doors.clear();
        g.report_clash(&h, HERO, CALLER, Attack::Strike);
        assert!(g.units[GUARD].engaged);
    }

    #[test]
    fn stragglers_or_a_lone_scout_do_not_trigger_a_call() {
        let (mut g, h) = corridor(10.);
        g.units[2].at[1] = 9. * METRE;
        g.warn_of_help(&h);
        assert_eq!(g.units[CALLER].condition.calling, None);
        g.units[2].at[1] = 2. * METRE;
        g.campaign.party.others[1].waiting = true;
        g.warn_of_help(&h);
        assert_eq!(g.units[CALLER].condition.calling, None);
        g.campaign.party.others[1].waiting = false;
        g.warn_of_help(&h);
        assert_eq!(g.units[CALLER].condition.calling, Some(GUARD));
    }

    #[test]
    fn doors_disconnected_floors_and_scripted_opponents_stay_out() {
        for n in 0..4 {
            let (mut g, h) = corridor(3.);
            g.units.truncate(GUARD + 1);
            match n {
                0 => g.map.doors.push(wall(90.)),
                1 => g.units[GUARD].at[2] = 3. * METRE,
                2 => g.map = nav::Map::rooms(&[(-200., 60., 125.), (80., 400., 125.)], &[]),
                _ => g.units[GUARD].kind = Kind::Resident(Allatius),
            }
            g.report_gunfire(&h, CALLER);
            g.report_clash(&h, HERO, CALLER, Attack::Strike);
            g.warn_of_help(&h);
            assert!(!g.units[GUARD].engaged, "case {n}");
            assert_eq!(g.units[CALLER].condition.calling, None);
        }
        for role in [WatchPole, TeutonSword, Regent] {
            let (mut g, h) = corridor(4.);
            g.units[GUARD].kind = Kind::Resident(role);
            g.report_clash(&h, HERO, CALLER, Attack::Strike);
            assert!(!g.units[GUARD].engaged, "{role:?}");
        }
    }

    #[test]
    fn the_ritual_recalls_a_living_gargoyle_once_and_only_if_there_is_room() {
        let setup = || {
            let (mut g, h) = corridor(17.);
            g.units[CALLER].kind = Kind::Resident(Virstania);
            g.units[CALLER].blood = 12;
            g.units[GUARD].kind = Kind::Resident(Gargoyle);
            g.units[GUARD + 1].kind = Kind::Resident(Magus);
            g.warn_of_help(&h);
            assert_eq!(g.units[CALLER].condition.calling, Some(GUARD));
            g.round = 2;
            (g, h)
        };
        let (mut g, h) = setup();
        assert!(g.history.iter().any(|l| l.contains("before she acts")));
        g.round = 1;
        g.order.swap(0, CALLER);
        g.units[CALLER].condition.calling = None;
        g.warn_of_help(&h);
        assert!(
            g.history
                .iter()
                .any(|l| l.contains("Gargoyle due in round two"))
        );
        g.answer_call(&h, CALLER);
        assert_eq!(g.units[CALLER].condition.calling, Some(GUARD));
        assert_eq!(g.units[CALLER].blood, 12);
        assert!(!g.units[GUARD].engaged);
        g.round = 2;
        g.answer_call(&h, CALLER);
        assert!(g.units[GUARD].engaged);
        let (mut g, h) = setup();
        g.round = 1;
        g.turn = CALLER;
        g.units[HERO].acted = true;
        let count = g.units.len();
        let key = g.units[GUARD].key;
        g.units[GUARD].f.wounds = 1;
        g.answer_call(&h, CALLER);
        g.answer_call(&h, CALLER);
        let u = &g.units[GUARD];
        assert_eq!((g.units.len(), u.key, u.f.wounds), (count, key, 1));
        assert!(u.engaged && distance(u.at, g.units[CALLER].at) < 3. * METRE);
        assert!(!g.units[GUARD + 1].engaged);
        assert_eq!(g.units[CALLER].blood, 10);
        assert_eq!(g.order.iter().filter(|&&i| i == GUARD).count(), 1);
        for n in 0..3 {
            let (mut g, h) = setup();
            let at = g.units[GUARD].at;
            match n {
                0 => g.units[GUARD].f.wounds = 40,
                1 => g.units[CALLER].condition.dazed = g.round,
                _ => g.map = nav::Map::rooms(&[(-60., 60., 60.)], &[]),
            }
            g.answer_call(&h, CALLER);
            assert!(!g.units[GUARD].engaged);
            assert_eq!(at, g.units[GUARD].at);
            assert_eq!(g.units[CALLER].blood, 12);
        }
    }

    #[test]
    fn one_hellhound_can_answer_a_vozhd_but_no_other_beast_or_guard() {
        let (mut g, h) = corridor(9.);
        g.units[CALLER].kind = Kind::Resident(Vozhd);
        g.units[GUARD].kind = Kind::Resident(RevenantGuard);
        g.units[GUARD + 1].kind = Kind::Resident(Hellhound);
        g.warn_of_help(&h);
        assert_eq!(g.units[CALLER].condition.calling, Some(GUARD + 1));
        g.round = 2;
        g.answer_call(&h, CALLER);
        assert!(g.units[GUARD + 1].engaged && !g.units[GUARD].engaged);
        g.answer_call(&h, CALLER);
        assert_eq!(g.order.len(), 5);
    }

    #[test]
    fn only_one_real_ally_can_answer_on_the_next_turn() {
        let (mut g, h) = corridor(10.);
        g.campaign.level = Level::Standard;
        g.warn_of_help(&h);
        assert_eq!(g.units[CALLER].condition.calling, None);
        g.campaign.level = Level::Ruthless;
        g.warn_of_help(&h);
        assert_eq!(g.units[CALLER].condition.calling, Some(GUARD));
        g.turn = CALLER;
        g.answer_call(&h, CALLER);
        assert!(!g.units[GUARD].engaged);
        g.round = 2;
        g.answer_call(&h, CALLER);
        g.answer_call(&h, CALLER);
        assert_eq!(g.order, [0, 1, 2, CALLER, GUARD]);
        assert!(g.units[GUARD].engaged && !g.units[GUARD + 1].engaged);
        assert_eq!(g.units[CALLER].condition.calling, None);
    }

    #[test]
    fn interrupting_a_warning_cancels_it_even_after_recovery() {
        for n in 0..8 {
            let (mut g, h) = corridor(10.);
            g.warn_of_help(&h);
            assert_eq!(g.units[CALLER].condition.calling, Some(GUARD));
            match n {
                0 => g.units[CALLER].condition.prone = true,
                1 => g.units[CALLER].condition.dazed = 1,
                2 => g.turns[0].rules.grip = hold(CALLER, false, 1),
                3 => g.turns[0].rules.suppression = Some(CALLER),
                4 => g.units[CALLER].f.wounds = g.units[CALLER].f.health(),
                5 => g.map.doors.push(wall(300.)),
                6 => g.units[GUARD].at[0] = 16. * METRE,
                _ => g.round = 3,
            }
            g.interrupt_calls();
            if n != 5 && n != 6 {
                assert_eq!(g.units[CALLER].condition.calling, None, "case {n}");
            }
            g.units[CALLER].condition.prone = false;
            g.turns[0].rules = Default::default();
            g.round = 2;
            g.answer_call(&h, CALLER);
            assert!(
                !g.units[GUARD].engaged && !g.units[GUARD + 1].engaged,
                "case {n}"
            );
            assert_eq!(g.units[CALLER].condition.calling, None);
        }
    }
}
