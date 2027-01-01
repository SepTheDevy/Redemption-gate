//! Initiative, activation, reactions, and the impact point of attack animations.
use super::*;
use choice::{Act, Ask, Pick, Why};
mod alarm;
mod motions;
mod stones;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Opening {
    Ambush,
    /// A visible sentry can win the first place in initiative, never a free shot.
    Watch,
}

/// Ends the note of a blow that waits for an answer.
pub(super) const ASKS: &str = "Defend or keep your action.";
#[cfg(test)]
pub(super) use motions::caught;
pub(super) use motions::{Bite, Release, Repertoire, cue as play_first, death, restore_standing};

// A missing presentation cue must never abort a roll or lose a checkpoint.
// The animation player can also return None when this actor lacks the clip.
pub(super) fn play_cue(h: &Handle, id: i32, word: &str) -> Option<u32> {
    motions::cue(h, id, &[word])
}

impl Gate {
    pub(super) fn detect(&mut self, h: &Handle) -> bool {
        self.cathedral_region(h)
            || self.factory_region(h)
            || self.warehouse_region(h)
            || self.sewer_region(h)
            || self.docks_region(h)
            || self.ship_region(h)
            || self.heart_region(h)
            || self.temple_region(h)
            || self.london_region(h)
            || self.society_region(h)
            || self.castle_region(h)
            || self.hex_region(h)
            || self.prison_region(h)
            || self.tower_region(h)
            || self.abbey_region(h)
            || self.alert(h, None)
    }

    // Choosing an opening attack starts the same encounter as walking into an
    // alarm. Only a successful ambush earns a free action before initiative.
    pub(super) fn open_attack(&mut self, h: &Handle, to: usize, kind: Attack) {
        if self.phase != Phase::Explore || !self.ready() || !self.possible(kind, to) {
            let spent = self.phase == Phase::Explore && self.spent_by_walking(kind, to);
            self.note = if spent {
                "Wounds and movement leave no attack dice. Move closer first."
            } else {
                "Choose a visible target and check your weapon and ammunition."
            }
            .into();
            return;
        }
        if self.needs_challenge()
            && self.units[to].kind == Kind::Ahzra
            && self.map.sight(h, self.hero().at, self.units[to].at)
        {
            self.story.opener = Some((to, kind));
            self.challenge(h);
            return;
        }
        if !self.raise_alarm(h, Some(to), Some(kind)) {
            self.note = "There is no open line to that target.".into();
        } else if self.cinematic() {
            self.story.opener = Some((to, kind));
        } else {
            self.resolve_opening(h);
        }
    }

    /// Keep initiative, free actions and defenses on the usual turn clock.
    /// No ammunition is committed before the attack itself. PersonalTurn
    /// exchanges the pending action with its owner's sheet.
    fn resolve_opening(&mut self, h: &Handle) {
        if self.phase != Phase::Player || !self.ready() || self.current() != HERO {
            return;
        }
        let Some((to, kind)) = self.rules.opening.take() else {
            return;
        };
        if to < self.team()
            || !self.possible(kind, to)
            || (kind.ranged() && !self.can_hit(h, HERO, to, kind))
        {
            self.message(format!(
                "{} canceled / Target or weapon unavailable. Choose another action.",
                kind.label()
            ));
            return;
        }
        self.target = Some(to);
        self.attack(h, kind);
        if self.phase == Phase::Player && self.walk.is_none() {
            self.log(format!("{} canceled / {}", kind.label(), self.note));
        }
    }

    pub(super) fn resume_opening(&mut self, h: &Handle) -> bool {
        if let Some((to, kind)) = self.story.opener.take() {
            self.open_attack(h, to, kind);
            return self.phase != Phase::Explore || self.cinematic();
        }
        false
    }

    fn needs_challenge(&self) -> bool {
        self.campaign.floor == 3
            && self.campaign.journey.oath.is_some()
            && !self.campaign.journey.faced_ahzra
    }
    pub(super) fn alert(&mut self, h: &Handle, opener: Option<usize>) -> bool {
        self.raise_alarm(h, opener, None)
    }

    fn roll_opening(&mut self, who: usize, to: usize, opening: Opening) {
        let surprise = opening == Opening::Ambush;
        let title = if surprise { "Ambush" } else { "On watch" };
        let f = self.units[who].f;
        let difficulty = f.trial(6);
        let a = self.action_roll(who, f.active(tactics::STEALTH), difficulty);
        // Ambush, DA20 p. 345. A distracted feeder and a trained
        // lookout resist surprise with their own traits.
        let (per, alert) = if to == HERO {
            // Same Perception as the character sheet. Alertness and
            // Stealth use the campaign's fixed two-dot training.
            (3, 2)
        } else {
            self.units[to].role.ambush_traits()
        };
        let watch = self.profile(to).pool_for(per + alert, false);
        let d = self.action_roll(to, watch, 6);
        let result = if a.successes >= d.successes {
            let free = surprise && a.successes > d.successes;
            if who == HERO {
                self.rules.surprise = Some((to, free));
            } else {
                self.rules.enemy_ambush = Some((who, free));
            }
            if free {
                if who == HERO {
                    "Free unopposed action."
                } else {
                    "A foe gets one unopposed action."
                }
            } else {
                if who == HERO {
                    "You act first. Target may defend."
                } else {
                    "The foe acts first. You may defend."
                }
            }
        } else if surprise {
            "Ambush failed. Normal initiative."
        } else {
            "You spotted the gunner. Normal initiative."
        };
        self.opposed(
            title,
            (
                who,
                &a,
                difficulty,
                dice::pool(f, format!("Dexterity {} + Stealth 2", f.dex), true),
            ),
            (
                to,
                &d,
                6,
                dice::pool(
                    self.profile(to),
                    format!("Perception {per} + Alertness {alert}"),
                    false,
                ),
            ),
            match a.successes.cmp(&d.successes) {
                std::cmp::Ordering::Greater if surprise => "Surprised",
                std::cmp::Ordering::Greater | std::cmp::Ordering::Equal => "Acts first",
                std::cmp::Ordering::Less if surprise => "Ambush failed",
                std::cmp::Ordering::Less => "Spotted",
            },
            result,
        );
        self.trace(format!(
            "Alertness   {}   /   Perception {per} + Alertness {alert}",
            dice::action(&d, 6)
        ));
        self.trace(format!(
            "{title}   {}   /   {result}",
            dice::action(&a, difficulty)
        ));
    }

    fn raise_alarm(&mut self, h: &Handle, opener: Option<usize>, action: Option<Attack>) -> bool {
        let start = self.phase == Phase::Explore;
        let at = self.hero().at;
        if start {
            self.search_shadows(h);
        }
        let mut group = Vec::new();
        let mut tree = None;
        if let Some(i) = opener {
            let u = &self.units[i];
            let t = self.map.tree(at);
            if !self.map.sight(h, at, u.at) || t.cost[u.cell] == u32::MAX {
                return false;
            }
            group.push(i);
            tree = Some(t);
        }
        for (i, u) in self.units.iter().enumerate().skip(self.team()) {
            if u.kind == Kind::Resident(Resident::Allatius)
                || u.kind.neutral()
                || u.engaged
                || !u.alive()
                || opener == Some(i)
            {
                continue;
            }
            let d = distance(at, u.at);
            let delta = [at[0] - u.at[0], at[1] - u.at[1]];
            if d > self.watch_range(u, delta) {
                continue;
            }
            if !self.map.sight(h, at, u.at) {
                continue;
            }
            let t = tree.get_or_insert_with(|| self.map.tree(at));
            if t.cost[u.cell] == u32::MAX {
                continue;
            }
            let Some(path) = self.map.route(t, at, u.at) else {
                continue;
            };
            let length = nav::length(at, &path);
            if length < d + 135. {
                group.push(i);
            }
        }
        let scout = start && self.in_shadow();
        let mut spotted = false;
        if scout {
            group.retain(|&i| {
                if opener == Some(i) || self.range(i) < METRE * 0.75 {
                    return true;
                }
                if self.senses_scout(i) {
                    spotted = true;
                    return true;
                }
                false
            });
        }
        if group.is_empty() {
            return false;
        }
        if start && self.temple_alarm(h, &group) {
            return true;
        }
        if start && self.society_alarm(h, &group) {
            return true;
        }
        if start && self.abbey_alarm(h, &group) {
            return true;
        }
        if start && self.street_alarm(h, &group) {
            return true;
        }
        if start && self.needs_challenge() {
            self.challenge(h);
            return true;
        }
        // A speaker reserved for a story scene cannot give the alarm
        // by proxy. The scripts above still see the original approach.
        group.retain(|&i| !self.campaign.journey.scene_waiting(self.units[i].key));
        if group.is_empty() || opener.is_some_and(|i| !group.contains(&i)) {
            return false;
        }
        let first = group.clone();
        let lookout = if start && opener.is_none() && !scout {
            self.ready_gunner(&first)
        } else {
            None
        };
        let tree = tree.unwrap();
        self.alert_neighbours(
            h,
            &tree,
            &mut group,
            start && (scout || self.rules.sneaking),
            lookout,
        );
        if start {
            self.stop(h);
            self.save(false);
            self.rules.stepping = false;
            self.remaining = 0.;
            for local in &mut self.turns {
                local.rules.sneaking = false;
            }
            for u in self.units.iter_mut().take(self.campaign.party.size()) {
                u.condition.powers.hidden = false;
                u.engaged = true;
            }
            self.round = 0;
            self.log(format!(
                "The fight begins. {}.",
                match group.len() {
                    1 => "1 foe".to_owned(),
                    n => format!("{n} foes"),
                }
            ));
            self.women_cower(h);
        }
        // Only a directly triggered ambusher can surprise the party. A
        // reinforcement, a scripted battle or an opening shot cannot add
        // another free action. Pick the closest eligible attacker once.
        let ambusher = if start && opener.is_none() {
            first
                .iter()
                .copied()
                .filter(|&i| {
                    (self.units[i].dormant() || self.units[i].unseen()) && group.contains(&i)
                })
                .min_by(|&a, &b| self.range(a).total_cmp(&self.range(b)))
        } else {
            None
        };
        self.break_wall(h, &group);
        self.engage_group(h, at, &group, start);
        if start {
            let opening = if let Some(i) = ambusher {
                Some((i, Opening::Ambush))
            } else if opener.is_none() && !scout {
                self.set_watch(&first)
                    .map(|i| (i, Opening::Ambush))
                    .or_else(|| lookout.map(|i| (i, Opening::Watch)))
            } else {
                None
            };
            if let Some(i) = opener {
                self.target = Some(i);
            } else {
                self.choose(h);
            }
            let hidden = self.rules.sneaking;
            self.units[HERO].condition.powers.hidden = false;
            if let Some((i, opening)) = opening {
                if !self.units[i].unseen() {
                    self.target = Some(i);
                }
                if opening == Opening::Watch {
                    self.log(format!(
                        "{} covers the approach. Sneak, scout or use Auspex to avoid the lookout.",
                        self.units[i].name()
                    ));
                }
                self.roll_opening(i, HERO, opening);
                for &foe in &group {
                    let u = &mut self.units[foe];
                    u.condition.face(u.at, at);
                    CombatWorld::face(h, u.id, at);
                }
            } else if let Some(to) = self.target
                && (hidden || action.is_some())
                && !spotted
                && (scout || !self.units[to].spots(at))
            {
                self.roll_opening(HERO, to, Opening::Ambush);
                for (i, u) in self
                    .units
                    .iter_mut()
                    .enumerate()
                    .skip(self.campaign.party.size())
                {
                    if u.engaged && !(i == to && self.rules.surprise.is_some()) {
                        u.condition.face(u.at, at);
                        CombatWorld::face(h, u.id, at);
                    }
                }
            }
            self.sample_cover(h);
            self.round_start();
            self.rules.sneaking = false;
            if !hidden && !scout && self.rules.ambusher().is_none() {
                self.warn_of_help(h);
            }
            if let Some((to, k)) = opener.zip(action) {
                self.rules.opening = Some((to, k));
                self.log(format!(
                    "{} opens with {} on {}.",
                    self.hero().name(),
                    k.label(),
                    self.units[to].name()
                ));
            }
            self.activate();
        } else {
            self.sample_cover(h);
            self.note = "Another foe has joined this round.".into();
        }
        true
    }
    pub(super) fn choose(&mut self, h: &Handle) {
        self.target = (self.team()..self.units.len())
            .filter(|&i| self.units[i].engaged && self.units[i].alive() && !self.units[i].unseen())
            .min_by_key(|&i| {
                (
                    !self.map.sight(h, self.hero().at, self.units[i].at),
                    self.range(i) as u32,
                )
            });
    }

    fn engage_group(&mut self, h: &Handle, at: Pos, group: &[usize], start: bool) {
        if start && !group.is_empty() {
            let alert = group
                .iter()
                .copied()
                .find(|&i| {
                    matches!(
                        self.units[i].kind,
                        Kind::Ahzra
                            | Kind::Resident(
                                Resident::Vukodlak
                                    | Resident::Zulo
                                    | Resident::Ardan
                                    | Resident::Underprince
                                    | Resident::Virstania
                                    | Resident::Lucretia
                            )
                    )
                })
                .unwrap_or(HERO);
            self.sound
                .voices
                .ask(&self.units[alert], acoustics::Line::Alert);
        }
        for &i in group {
            self.wake_actor(h, i);
            self.breaks_off(h, self.units[i].id);
            let u = &mut self.units[i];
            if u.unseen() {
                u.condition.powers.veil = true;
                u.condition.powers.pierced = true;
                self.log("Obfuscate   /   An unseen foe approaches.".into());
            }
            let u = &mut self.units[i];
            u.engaged = true;
            if !start {
                u.condition.face(u.at, at);
                CombatWorld::face(h, u.id, at);
                let (score, rating, _) = self.roll_initiative(i);
                let insert = self
                    .order
                    .iter()
                    .enumerate()
                    .skip(self.turn + 1)
                    .find(|&(_, &j)| {
                        let u = &self.units[j];
                        self.went_last(j) || (u.score, u.rating) < (score, rating)
                    })
                    .map_or(self.order.len(), |(n, _)| n);
                self.join_pack(i);
                self.order.insert(insert, i);
                self.log(format!(
                    "{} joins the fight with initiative {score}.",
                    self.log_name(i)
                ));
            }
        }
    }
    /// A drawn spear anywhere in the company slows every foe without one.
    pub(super) fn outreached(&self, i: usize) -> bool {
        let spear = |u: &Unit| u.attack_weapon() == Weapon::Spear;
        i >= self.team()
            && !spear(&self.units[i])
            && self.units[..self.team()]
                .iter()
                .any(|u| u.alive() && spear(u))
    }
    fn roll_initiative(&mut self, i: usize) -> (i16, u8, u8) {
        let d = self.die();
        let spear = self.outreached(i);
        let f = self.geared(i);
        let (score, rating) = self.tempo(i, d, &mut ());
        let u = &mut self.units[i];
        let slow = u.condition.rise_slow == self.round;
        let charm = u.condition.imprint.initiative();
        u.score = score;
        u.rating = rating;
        u.condition.initiative = dice::initiative_log(u.name(), f, d, score, spear, slow);
        if charm != 0 {
            u.condition.initiative.push_str(&format!(" {charm:+} gear"));
        }
        let line = u.condition.initiative.clone();
        self.trace(line);
        (score, rating, d)
    }

    pub(super) fn round_start(&mut self) {
        self.settle_turns();
        self.armed = None;
        self.sprint = false;
        self.round += 1;
        if self.round > 2 {
            self.interrupt_calls();
        }
        for t in &mut self.turns {
            t.reset()
        }
        for p in &mut self.campaign.party.others {
            if let Some(v) = p.vitality.as_mut() {
                v.next_turn()
            }
        }
        if let Some(v) = &mut self.campaign.journey.vitae {
            v.next_turn();
        }
        self.campaign.rounds += 1;
        for i in 0..self.team() {
            self.units[i].f.mods.kit.beat = (self.campaign.rounds % 5) as u8;
            self.units[i].f.mods.kit.first = self.round == 1;
        }
        self.guard = Defense::None;
        self.turn = 0;
        self.order.clear();
        self.rules.start = Default::default();
        self.rules.opening = None;
        self.rules.queue.clear();
        self.rules.guards.clear();
        self.rules.delayed = false;
        self.rules.guard_step = 0;
        self.rules.first = 0;
        self.rules.pain = false;
        self.rules.fortified = false;
        self.rules.willpower = false;
        self.rules.spent = false;
        self.rules.riposte_ok = false;
        self.rules.shots = 0;
        self.rules.riposte_target = None;
        self.rules.extra = None;
        self.end_fades(None);
        for i in 0..self.units.len() {
            if !self.units[i].engaged || !self.units[i].alive() {
                continue;
            }
            if self.units[i].tick_earth() {
                self.log(format!(
                    "{}   /   Strength of the Earth ends.",
                    self.units[i].name()
                ));
            }
            self.units[i].condition.powers.next_round();
            self.roll_initiative(i);
            self.shake_off(i);
            let u = &mut self.units[i];
            u.acted = u.condition.dazed == self.round;
            u.condition.full_guard = None;
            u.condition.last_moved = std::mem::take(&mut u.condition.moved);
            self.order.push(i);
        }
        self.portend();
        self.relic_round();
        self.order
            .sort_by_key(|&i| std::cmp::Reverse((self.units[i].score, self.units[i].rating)));
        self.relic_order();
        if let Some((first, free)) = self.rules.ambusher() {
            if !free {
                self.order.retain(|&i| i != first);
            }
            self.order.insert(0, first);
        }
        self.roll_torch();
        self.plan_pack();
        let mut scores = self
            .order
            .iter()
            .enumerate()
            .map(|(n, &i)| {
                let u = &self.units[i];
                if n == 0 && self.rules.ambusher() == Some((i, true)) {
                    return format!("{} ambush", u.name());
                }
                format!(
                    "{} {}{}{}",
                    u.name(),
                    u.score,
                    if n > 0 && self.tied(n - 1, n) {
                        " tied"
                    } else {
                        ""
                    },
                    if self.burnt_out(i) {
                        " no turn"
                    } else if u.acted {
                        " dazed"
                    } else {
                        ""
                    }
                )
            })
            .collect::<Vec<_>>();
        if let (Some(slot), Some(a)) = (self.torch_slot(), &self.ally) {
            scores.insert(slot, format!("Anezka {}", a.score));
        }
        let scores = scores.join("   ");
        self.trace(format!("Round {}    {scores}", self.round));
        self.initiative_entry();
    }

    pub(super) fn tied(&self, a: usize, b: usize) -> bool {
        let (Some(&i), Some(&j)) = (self.order.get(a), self.order.get(b)) else {
            return false;
        };
        if self.rules.ambusher().is_some() && (a == 0 || b == 0)
            || self.was_delayed(i)
            || self.was_delayed(j)
            || [i, j]
                .iter()
                .any(|&n| self.went_first(n) || self.went_last(n) || self.called_up(n))
        {
            return false;
        }
        let (u, v) = (&self.units[i], &self.units[j]);
        !u.condition.powers.late
            && !v.condition.powers.late
            && u.score == v.score
            && u.rating == v.rating
    }
    pub(super) fn next_actor(&self) -> Option<usize> {
        (self.turn + 1..self.order.len()).find(|&n| {
            let u = &self.units[self.order[n]];
            u.alive()
                && (!u.acted
                    || u.condition.dazed != self.round
                        && self.rules.ambusher() == Some((self.order[n], true)))
        })
    }
    pub(super) fn activate(&mut self) {
        loop {
            self.rules.extra = None;
            while self.turn < self.order.len() {
                let u = &self.units[self.current()];
                if u.alive() && !u.acted {
                    break;
                }
                self.turn += 1;
            }
            if self.begin_torch_turn() {
                return;
            }
            if self.turn >= self.order.len() {
                if self.rules.queue.is_empty()
                    && let Some(n) = self.turns.iter().position(|t| !t.rules.queue.is_empty())
                {
                    self.take_control(n + 1);
                }
                if let Some(a) = self.rules.queue.pop_front() {
                    let loose = self.loose(a);
                    if a.attack == Attack::Riposte
                        && (!loose && !self.units[a.target].alive() || !self.rules.riposte_ok)
                    {
                        self.log(
                            if loose {
                                "Riposte lost. It needs a successful defense."
                            } else {
                                "Riposte lost. It needs a successful defense and a living attacker."
                            }
                            .into(),
                        );
                        continue;
                    }
                    if let Some(by) = a.relic {
                        if self.begin_promised(a, by) {
                            return;
                        }
                        continue;
                    }
                    self.rules.extra = Some(a);
                    self.guard = Defense::None;
                    self.rules.guard_step = 0;
                    self.rules.guards.clear();
                    self.units[HERO].acted = false;
                    self.phase = Phase::Player;
                    self.remaining = 0.;
                    let Some(to) = std::iter::once(a.target)
                        .chain(self.team()..self.units.len())
                        .find(|&i| self.possible(a.attack, i))
                    else {
                        self.log(format!("Follow-up lost. {}", self.lost_follow_up(a)));
                        self.units[HERO].acted = true;
                        continue;
                    };
                    self.target = Some(to);
                    self.armed = Some(a.attack);
                    self.note_choice(a, to);
                    let f = self.attack_profile(a.attack, to);
                    let v = self.profile(to);
                    let live = (f.attack_pool(a.attack), a.attack.difficulty(f, v));
                    let key = self.keys.hint(Bind::Proceed);
                    if let Some((pool, diff)) = a.forecast.filter(|&old| old != live) {
                        self.trace(dice::live_attack(a.attack, f, v));
                        self.note = format!(
                            "Changed from {pool}d at {diff} to {}d at {}.   {key}   Confirm",
                            live.0, live.1
                        );
                        self.log(self.note.clone());
                    } else {
                        self.note = format!(
                            "Follow-up against {}. Click target or press {key}.",
                            self.units[to].name()
                        );
                    }
                    return;
                }
                if !self.grant_speed_action() && !self.light_candle() {
                    self.round_start();
                    continue;
                }
            }
            self.turn_begins();
            self.focus_next_actor();
            if self.units[self.current()].condition.powers.late {
                self.rules.first = 0;
                self.rules.shots = 0;
            }
            let i = self.current();
            self.open_turn(i);
            self.ease_hold(i);
            if let Some(g) = self.rules.grip
                && !g.clinch
                && i != g.holder
                && (i == HERO || i == g.foe)
                && !self.contest(i, g.holder)
            {
                self.turned(i, Act::Struggle, Why::Held);
                self.units[i].condition.powers.late = false;
                self.units[i].acted = true;
                if self.pending_wounds() {
                    self.phase = Phase::Resolve;
                    self.timer = pace::NEXT;
                    return;
                }
                self.turn += 1;
                continue;
            }
            if i == HERO {
                // A defense that cost no turn ends where the turn begins.
                if !self.units[i].condition.powers.late && !self.goes_on() {
                    self.guard = Defense::None;
                    self.rules.guard_step = 0;
                    self.rules.guards.clear();
                }
                self.units[i].wild_mut().shelter = None;
                self.owe(i);
                self.note_stand(i);
                self.ebb();
                if self.units[i].thought().hidden == self.units[i].person {
                    self.break_mask(i);
                }
                self.end_fades(self.units[i].person);
            }
            let metres = self.walk_metres(i);
            let pinned = self.rules.grip.is_some_and(|g| g.foe == i || i == HERO)
                && !(i == HERO && self.drags(HERO).is_some());
            (self.remaining, self.rules.start) = self.units[i].condition.set_out(metres, pinned);
            self.relic_begins(i);
            if i == HERO {
                self.phase = Phase::Player;
                self.leash();
                self.hold_beast();
            }
            let u = &self.units[i];
            if i == HERO {
                if let Some(grip) = self.rules.grip.filter(|p| p.clinch) {
                    self.target = Some(grip.foe);
                    self.armed = None;
                }
                let key = self.keys.hint(Bind::Skills);
                self.note = if self.beast_rides() {
                    self.beast_note()
                } else if let Some(s) = u.hostile().spell {
                    format!("{}   /   {}", s.art.label(), s.effect())
                } else if u.condition.powers.late {
                    "Celerity   /   One physical action".into()
                } else if self.rules.surprise.is_some() {
                    "Ambush   /   Strike first".into()
                } else if self.rules.grip.is_some_and(|g| g.clinch) {
                    if !self.can_plan(Plan::Escape) && self.can_plan(Plan::Pain) {
                        format!(
                            "No dice to break free. Ignore Pain [{}], then try Escape [{key}].",
                            self.keys.hint(Bind::Pain)
                        )
                    } else {
                        format!("Clinched   /   Crush or escape [{key}]")
                    }
                } else if self.hero().condition.prone {
                    format!("Prone   /   Shoot or stand [{key}]")
                } else if self.target.is_some_and(|to| {
                    self.attack_profile(Attack::Strike, to)
                        .attack_pool(Attack::Strike)
                        == 0
                }) {
                    if self.best_heal().is_some() {
                        format!(
                            "No melee dice   /   Heal    [{}]",
                            self.keys.hint(Bind::Slot11)
                        )
                    } else if self.can_plan(Plan::Pain) {
                        format!(
                            "No melee dice   /   Ignore pain    [{}]",
                            self.keys.hint(Bind::Pain)
                        )
                    } else if self.hero().condition.stumble {
                        format!("Stumbling   /   Pass [{}]", self.keys.hint(Bind::End))
                    } else if self
                        .target
                        .is_some_and(|to| self.closer_first(Attack::Strike, to))
                    {
                        format!(
                            "Too hurt to walk there and strike   /   Approach    [{}]",
                            self.keys.hint(Bind::Slot9)
                        )
                    } else {
                        format!("No melee dice   /   Moves    [{key}]")
                    }
                } else if self.second_turn(HERO) {
                    "Both Ends of the Candle   /   Second turn. None in round 2".into()
                } else {
                    String::new()
                };
            } else {
                self.phase = Phase::Enemy;
                self.timer = pace::THINK.max(self.rising(self.units[i].id));
                self.note = self
                    .stance(i)
                    .map_or_else(String::new, |s| format!("{}   /   {}", u.name(), s.hint()));
            }
            return;
        }
    }

    // A botch costs one die on the next attack. If it leaves no attack
    // to roll, losing the action must also discharge the penalty.
    fn recover_footing(&mut self, who: usize) {
        if std::mem::take(&mut self.units[who].condition.stumble) {
            self.log(format!(
                "{} spends the action regaining footing.",
                self.units[who].name()
            ));
        }
    }

    /// The turn is passed. A hero whose stumble left no dice to strike with
    /// uses it to stand steady again.
    pub(super) fn end_turn(&mut self) {
        let who = self.current();
        if who == HERO
            && self.phase == Phase::Player
            && !self.hero().acted
            && self.hero().condition.stumble
            && self.rules.extra.is_none()
            && self.target.is_some_and(|to| {
                self.attack_profile(Attack::Strike, to)
                    .attack_pool(Attack::Strike)
                    == 0
            })
        {
            self.recover_footing(HERO);
        }
        self.close_turn();
    }
    /// The turn is over, whatever it was used for.
    pub(super) fn close_turn(&mut self) {
        self.disarm();
        self.sprint = false;
        let who = self.current();
        if self.turn_untold(who) {
            if self.rules.interrupt {
                self.turned(who, Act::Pinned, Why::Stunned);
            } else {
                self.fell_short(who, Act::Idle, Why::Stopped, Why::Stopped);
            }
        }
        let free = self.rules.ambusher() == Some((who, true));
        let over = self.rules.over.take();
        let ended = over.unwrap_or_else(|| self.how_over(who, free));
        if who == HERO {
            self.rules.surprise = None;
        } else if self.rules.enemy_ambush.is_some_and(|(foe, _)| foe == who) {
            self.rules.enemy_ambush = None;
        }
        if who >= self.team()
            && self.units[who].unseen()
            && !self.units[who].condition.powers.vanished_once
        {
            self.show_attacker(who);
        }
        self.units[who].acted = !free;
        self.units[who].condition.powers.late = false;
        // A non-attack (stand, defend, pass, etc.) can close a simultaneous
        // group too. Flush pending wounds before entering the next initiative.
        if self.pending_wounds() && !self.next_actor().is_some_and(|n| self.tied(self.turn, n)) {
            self.rules.ending_tie = true;
            self.rules.over = Some(ended);
            self.phase = Phase::Resolve;
            self.timer = pace::NEXT;
            return;
        }
        self.relic_turn_over(who, ended);
        self.turn += 1;
        self.activate();
    }
    /// What kind of turn is ending here, unless the player gave it away.
    fn how_over(&self, who: usize, free: bool) -> relics::Turn {
        use relics::Turn;
        if self.turn >= self.order.len() {
            Turn::Extra
        } else if self.units[who].condition.powers.late {
            Turn::Late
        } else if self.second_turn(who) {
            Turn::Extra
        } else if free {
            Turn::Ambush
        } else if self.idled(who) {
            Turn::Passed
        } else {
            Turn::Regular
        }
    }
    pub(super) fn defend(&mut self, h: &Handle, d: Defense) {
        if !self.can_guard(d, self.rules.guard_step) {
            return;
        }
        self.aim = None;
        let answer = self.phase == Phase::React;
        let free = self.guards_free();
        self.rules.guard_step = self.rules.guard_step.max(self.kept_step());
        self.guard = d;
        if self.rules.guard_step == 0 {
            self.note_manner(relics::styles::Manner::Guard);
        }
        if !free {
            if let Some((_, k)) = self.rules.opening.take() {
                self.log(format!(
                    "{} canceled / Defense spends the action.",
                    k.label()
                ));
            }
            self.units[HERO].acted = true;
            if answer {
                self.units[HERO].condition.answered = self.round;
            }
        }
        self.relic_guards();
        let timing = if answer { "in response" } else { "in advance" };
        let cost = if self.rules.guard_step > 0 {
            format!("Uses move {}", self.rules.guard_step)
        } else if self.firm(d) {
            "Full defense. One fewer die on each later roll from the fourth on".into()
        } else {
            "Full defense. One fewer die on each later roll".into()
        };
        let price = match (free, answer && self.rules.queue.is_empty()) {
            (true, _) => " It costs no turn, as the last one was lost.",
            (_, true) => " It takes the turn of this round.",
            _ => "",
        };
        self.log(format!(
            "{} {timing}. {cost}.{price}",
            Step::Guard(d).label()
        ));
        if answer {
            self.enemy_swing(h);
        } else {
            self.end_turn();
        }
    }
    /// Dice that so many turns of aiming add to the next single shot.
    pub(super) fn aim_dice(&self, who: usize, turns: u8) -> u8 {
        let skill = self.units[who].f.mods.firearms;
        self.kit_bag(who)
            .gun()
            .map_or(turns, |g| g.aim(skill, 3, turns))
    }
    pub(super) fn hold(&mut self) {
        let Some(i) = self.target else { return };
        let dice = if let Some((u, n)) = self.aim
            && u == i
        {
            (n + 1).min(3)
        } else {
            1
        };
        self.aim = Some((i, dice));
        let dice = self.aim_dice(HERO, dice);
        self.message(format!(
            "Aiming at {}. Next shot gains {dice} dice.",
            self.units[i].name()
        ));
        self.close_turn();
    }
    pub(super) fn delay(&mut self) {
        let mut left = self.order.iter().skip(self.turn + 1).rev();
        if let Some(&i) = left.find(|&&i| !self.went_last(i)) {
            self.delay_after(i);
        }
    }
    /// Why the turn cannot wait until after this one.
    pub(super) fn delay_block(&self, i: usize) -> Option<String> {
        if !self.usable(Action::Delay) {
            Some(self.reason(Action::WaitFor(i)))
        } else if !self.order.iter().skip(self.turn + 1).any(|&n| n == i) {
            Some("Not after you in this round.".into())
        } else if !self.can_wait_for(i) {
            Some(self.last_in_line(i))
        } else {
            None
        }
    }
    /// This one is still to come, and nothing has put it at the end of the line.
    pub(super) fn can_wait_for(&self, i: usize) -> bool {
        self.order.iter().skip(self.turn + 1).any(|&n| n == i) && !self.went_last(i)
    }
    fn last_in_line(&self, i: usize) -> String {
        let name = self.log_name(i);
        format!("{name} acts last this round. Nobody can wait for it.")
    }
    pub(super) fn delay_after(&mut self, i: usize) {
        if self.turn + 1 >= self.order.len() {
            return;
        }
        if self.went_last(i) {
            self.note = self.last_in_line(i);
            return;
        }
        let Some(mut slot) = self.order.iter().rposition(|&id| i == id) else {
            return;
        };
        if slot <= self.turn || i == HERO {
            return;
        }
        while self.tied(slot, slot + 1) {
            slot += 1;
        }
        self.disarm();
        self.rules.delayed = true;
        let start = std::mem::take(&mut self.rules.start);
        self.units[HERO].condition.step_back(start);
        let hero = self.order.remove(self.turn);
        self.order.insert(slot, hero);
        self.log(format!(
            "{} delays until after {}.",
            self.hero().name(),
            self.units[i].name()
        ));
        let foe = self.nearest_foe(HERO);
        self.deed(HERO, wonders::Cue::Wait, foe);
        self.activate();
    }

    pub(super) fn maneuver(&self) -> Attack {
        self.weigh_attack()[0].0
    }

    /// The attack for this round and what it was picked over, with reasons.
    fn weigh_attack(&self) -> Vec<(Attack, Why)> {
        use Attack::*;
        let i = self.current();
        let u = &self.units[i];
        let dice = |k| self.offense(i, k, HERO).attack_pool(k) > 0;
        if self.rules.grip.is_some_and(|g| g.foe == i && g.clinch) {
            return if u.kind != Kind::Ahzra {
                vec![(Crush, Why::Held)]
            } else if u.condition.bite != self.round {
                vec![(Crush, Why::Held), (Bite, Why::Unready)]
            } else if dice(Bite) {
                vec![(Bite, Why::Bites), (Crush, Why::Second)]
            } else {
                vec![(Crush, Why::Held), (Bite, Why::NoDice)]
            };
        }
        if u.hostile().active(discipline::Gift::Maw) {
            return vec![(Strike, Why::Tongue)];
        }
        if u.hostile().raised(discipline::Gift::Shape) {
            return vec![(Strike, Why::Claws)];
        }
        // Settled at the start of the turn, for as long as it can be rolled.
        if let Some((round, k)) = u.condition.settled
            && round == self.round
            && dice(k)
        {
            return vec![(k, Why::Stance)];
        }
        let bare = u.condition.disarmed;
        let gun = self
            .ammo(i)
            .filter(|_| !bare)
            .map(|a| match a.next(self.round) {
                Some(k) if dice(k) => (k, Why::Loaded),
                Some(k) => (k, Why::NoDice),
                None => (a.gun.shot(FireMode::Single), Why::Empty),
            });
        if let Some((k, Why::Loaded)) = gun {
            return vec![(k, Why::Loaded)];
        }

        let (usual, special) = (self.plain_attack(i), self.signature(i));
        let mut options = match special {
            Some((k, Ok(why))) => vec![(k, why), (usual.0, Why::Second)],
            Some((k, Err(why))) => vec![usual, (k, why)],
            None => vec![usual],
        };
        options.extend(gun);
        let preferred = options[0].0;
        if preferred != Strike && !dice(preferred) {
            options[0].1 = Why::NoDice;
            options.retain(|x| x.0 != Strike && x.1 != Why::Second);
            options.insert(0, (Strike, Why::Fallback));
        }
        options
    }
    /// Decide on the attack and write down why. The hero's answer may change
    /// the pick: claws put a spear away, and a die lost to its reach returns.
    fn pick_attack(&mut self, who: usize) -> Attack {
        let options = self.weigh_attack();
        let kind = options[0].0;
        if self.choices.attack.replace(kind) != Some(kind) {
            // A settled attack brings the reasons it was picked for.
            let told = std::mem::take(&mut self.choices.reasons);
            let known = told.first().is_some_and(|r| r.pick == Pick::Attack(kind));
            let options = if known {
                told
            } else {
                choice::options(Pick::Attack, options)
            };
            self.chose(who, Ask::Attack, options);
        }
        kind
    }
    pub(super) fn enemy_swing(&mut self, h: &Handle) {
        if !self.begin_trade(h) {
            self.enemy_swing_at(h, HERO);
        }
    }
    /// The same against anybody else who stands in for the hero in control.
    pub(super) fn enemy_swing_at(&mut self, h: &Handle, to: usize) {
        let who = self.current();
        let kind = self.pick_attack(who);
        self.swing(h, who, to, kind);
        if self.pending.is_none() {
            self.turned(who, Act::Idle, Why::Empty);
            return;
        }
        let side = if kind.ranged() {
            0
        } else {
            let target = &self.units[to];
            target.condition.flank(self.units[who].at, target.at)
        };
        let why = if self.rules.grip.is_some_and(|g| g.foe == who && g.clinch) {
            Why::Held
        } else if side > 0 && self.stepped(who) {
            if side == 2 { Why::Behind } else { Why::Flank }
        } else if kind.ranged() && self.units[who].condition.cover >= 2 {
            Why::Shelter
        } else if kind.ranged() {
            if self.stepped(who) {
                Why::Vantage
            } else {
                Why::Shot
            }
        } else if self.stepped(who) {
            Why::Closed
        } else {
            Why::InReach
        };
        self.turned(who, Act::Attack, why);
        self.count_press(who);
    }
    pub(super) fn enemy_attack(&mut self, h: &Handle) {
        let who = self.current();
        self.show_attacker(who);
        // The walk fell short of the move it was meant for. Another may do.
        let planned = self.maneuver();
        let cramped = planned == Attack::Grenade
            && matches!(self.signature(who), Some((_, Err(Why::TooClose))));
        if planned != Attack::Crush && (cramped || !self.can_hit(h, who, HERO, planned)) {
            self.settle_attack(h, who, false);
        }
        let kind = self.maneuver();
        if self.hero().thought().shelter() {
            self.message(format!(
                "{} loses sight of {}",
                self.units[who].name(),
                self.hero().name()
            ));
            self.turned(who, Act::Lost, Why::Hidden);
            self.pass_enemy();
            return;
        }
        if self.hero().wild().ignores(kind, self.profile(who)) {
            let art = self.hero().wild().shelter.unwrap();
            self.message(format!(
                "{}   /   {} cannot reach {}",
                art.label(),
                self.units[who].name(),
                self.hero().name()
            ));
            self.turned(who, Act::Lost, Why::Untouchable);
            self.pass_enemy();
            return;
        }
        self.enemy_physical(h, who, kind);
        if self.hero().hostile().threatens()
            && (kind == Attack::Crush || self.can_hit(h, who, HERO, kind))
        {
            self.release_spell("Danger breaks the gaze");
        }
        if kind == Attack::Crush && kind.damage_pool(self.profile(who), 0) == 0 {
            // A wounded foe that cannot crush tries the other legal action
            // in a clinch. Never fabricate dice or make the hero spend Willpower.
            let escape = |f: Fighter| f.pool_for(f.strength_dice() + f.brawl, false);
            if escape(self.profile(who)) > 0 {
                self.turned(who, Act::Struggle, Why::TooWeak);
                self.contest(who, HERO);
            } else if escape(self.profile(HERO)) == 0 {
                self.rules.grip = None;
                self.units[HERO].condition.bite_foe = None;
                self.log("Both are too wounded to keep hold of each other.".into());
            } else {
                self.log(format!(
                    "{} has no dice to crush or break free.",
                    self.units[who].name()
                ));
                if self.rules.grip.is_some_and(|g| g.holder == who) {
                    self.rules.grip = None;
                    self.units[HERO].condition.bite_foe = None;
                    self.log(format!("{} lets go.", self.units[who].name()));
                    self.turned(who, Act::Struggle, Why::TooWeak);
                }
            }
            self.turned(who, Act::Idle, Why::NoDice);
            self.pass_enemy();
        } else if kind != Attack::Crush && self.offense(who, kind, HERO).attack_pool(kind) == 0 {
            self.log(format!(
                "{} cannot attack. No dice left.",
                self.units[who].name()
            ));
            self.spend_veil(h);
            if self.units[who].condition.stumble {
                // Steady again. That is the whole turn.
                self.fell_short(who, Act::Rise, Why::Footing, Why::Footing);
                self.recover_footing(who);
                self.pass_enemy();
            } else if self.bound(who) {
                self.fell_short(who, Act::Idle, Why::NoDice, Why::NoDice);
                self.pass_enemy();
            } else {
                self.take_guard(h, Why::NoDice);
            }
        } else if !self.can_hit(h, who, HERO, kind) && kind != Attack::Crush {
            let u = &self.units[who];
            let free = !self.bound(who) && !u.condition.prone;
            if free && !self.stepped(who) && self.map.sight(h, u.at, self.hero().at) {
                self.take_guard(h, Why::NoRoute);
                return;
            }
            // Nobody runs at a gun with the guard down.
            let guard = Defense::Dodge(0);
            let wary = free && u.f.defense_pool(guard) > 0 && self.under_aim(u.at);
            if wary {
                self.units[who].condition.full_guard = Some(guard);
            }
            // It may have stood where it was: held, rooted or without a path.
            let (name, hero) = (self.units[who].name(), self.hero().name());
            self.log(if self.stepped(who) {
                format!("{name} advances{}.", if wary { " on guard" } else { "" })
            } else if wary {
                format!("{name} cannot reach {hero} and stays on guard.")
            } else {
                format!("{name} cannot reach {hero}.")
            });
            self.out_of_reach(h, who, kind);
            self.pass_enemy();
        } else if let Some(k) = self.waiting_strike(h, who, kind) {
            self.rules.interrupt = true;
            self.swing(h, HERO, who, k);
        } else {
            if self.knot(h, who, kind) {
                return;
            }
            self.pass_blow(h, who, kind);
            // On record before the defense prompt opens.
            self.choices.attack = None;
            self.pick_attack(who);
            // A defense that cost no turn stands until the own one. It answers
            // the later blows as well, without a second question.
            if !self.hero().acted
                && self.guard == Defense::None
                && self.rules.enemy_ambush != Some((who, true))
                && kind != Attack::Crush
                && self
                    .rules
                    .grip
                    .is_none_or(|g| !g.clinch && g.holder == HERO)
                && !self.hero().condition.prone
                && !self.ridden(HERO)
            {
                self.phase = Phase::React;
                let habit = self.keys.habit_for(self.against_kind(who, kind));
                let trade = self.offer_trade(h, who, kind);
                if !trade && habit == keys::Habit::Never {
                    self.enemy_swing(h);
                    return;
                }
                self.hud.views.refuge = None;
                self.scout_refuge(h);
                if !trade
                    && let keys::Habit::Auto(first) = habit
                    && let Some(d) = first.defense()
                    && self.can_guard(d, 0)
                {
                    self.log(format!("{}    /    Chosen for every time.", first.label()));
                    self.defend(h, d);
                    return;
                }
                let choice = self
                    .trade_prompt()
                    .or_else(|| self.no_defence(HERO))
                    .unwrap_or(ASKS);
                self.note = format!(
                    "{}   /   incoming {}. {choice}",
                    self.units[who].name(),
                    self.incoming_name()
                );
            } else {
                self.enemy_swing(h);
            }
        }
    }
    /// The turn is over and the attack was never legal.
    fn out_of_reach(&mut self, h: &Handle, who: usize, kind: Attack) {
        let u = &self.units[who];
        let sight = self.map.sight(h, u.at, self.hero().at);
        let cause = if !sight {
            Why::NoSight
        } else if kind
            .range_penalty(u.attack_weapon(), self.range(who) / METRE)
            .is_none()
        {
            Why::TooFar
        } else {
            Why::NoShot
        };
        let (act, why) = if !sight {
            (Act::Lost, Why::NoSight)
        } else if self.bound(who) {
            (Act::Idle, Why::Held)
        } else if self.remaining <= 0.5 {
            (Act::Idle, Why::Rooted)
        } else {
            (Act::Idle, Why::NoRoute)
        };
        self.fell_short(who, act, why, cause);
    }
    pub(super) fn pass_enemy(&mut self) {
        let who = self.current();
        // An answer such as Earth Meld takes the target away mid-attack.
        if self.phase == Phase::React && self.hero().wild().shelter.is_some() {
            self.turned(who, Act::Lost, Why::Untouchable);
        }
        self.units[who].acted = true;
        self.phase = Phase::Resolve;
        self.timer = pace::NEXT;
    }
    fn ai(&mut self, h: &Handle) {
        if self.resume_blow(h) {
            return;
        }
        let who = self.current();
        self.answer_call(h, who);
        if self.rules.suppression == Some(who) {
            self.rules.suppression = None;
            if !self.can_hit(h, HERO, who, Attack::Suppress)
                || self
                    .offense(HERO, Attack::Suppress, who)
                    .attack_pool(Attack::Suppress)
                    == 0
                || self
                    .rules
                    .grip
                    .is_some_and(|g| g.clinch || g.holder != HERO)
            {
                self.log("Suppressive fire lost. No legal shot remains.".into());
            } else if self.die() <= 5 {
                self.log(format!(
                    "{} holds back under suppressive fire.",
                    self.units[who].name()
                ));
                self.turned(who, Act::Pinned, Why::Covered);
                self.pass_enemy();
                return;
            } else {
                self.rules.interrupt = true;
                self.swing(h, HERO, who, Attack::Suppress);
                return;
            }
        }
        // Nobody walks, reloads or strikes from the ground. A hold keeps it down.
        let down = self.units[who].condition.prone && !self.bound(who);
        // A command comes before an empty gun.
        let obeys =
            self.rules.enemy_ambush.is_none() && !self.units[who].unseen() && self.commanded(who);
        if !down && !obeys && self.enemy_reload(who) {
            self.turned(who, Act::Reload, Why::Empty);
            return;
        }
        if self.rules.enemy_ambush.is_none() {
            if self.units[who].unseen() {
                self.drop_plan(who, Why::Unseen);
            } else if self.enemy_choice(h) {
                return;
            }
        }
        // An ambush or an unseen approach skips the choice above.
        if self.rise(h, who) {
            return;
        }
        // From the ground it can only shoot.
        self.settle_attack(h, who, !down);
        let kind = self.maneuver();
        if self.trudge(h, who, kind) || self.take_ground(h, who, kind) {
            return;
        }
        // Without dice there is nothing to walk up for.
        if down
            || self.can_hit(h, who, HERO, kind)
            || self.offense(who, kind, HERO).attack_pool(kind) == 0
            || !self.walk_to(h, who, self.hero().at, Goal::Strike(HERO, kind))
        {
            self.enemy_attack(h);
        }
    }

    pub(super) fn attack(&mut self, h: &Handle, kind: Attack) {
        let Some(to) = self.friend_due().or(self.target) else {
            self.note = "Choose a foe first.".into();
            return;
        };
        if let Some(why) = self.strike_reason(kind, to) {
            self.note = why;
            return;
        }
        self.armed = None;
        if !self.can_hit(h, HERO, to, kind) && kind != Attack::Crush {
            if matches!(kind, Attack::Bite | Attack::Feed(_)) {
                self.note = "Contact lost.".into();
                return;
            }
            if !kind.ranged()
                && self.movable()
                && self.walk_to(h, HERO, self.units[to].at, Goal::Strike(to, kind))
            {
                self.note = format!("Moving in for {}. Right-click to stop.", kind.label());
            } else {
                self.note = "Out of reach or behind cover.".into();
                if self.rules.first != 0 {
                    self.rules.queue.clear();
                    self.rules.guards.clear();
                    self.guard = Defense::None;
                    self.rules.guard_step = 0;
                    self.rules.first = 0;
                }
            }
            return;
        }
        let b = &mut self.campaign.bag;
        let ok = match kind {
            k if k.fire().is_some() => b.fire(k.fire().unwrap()),
            Attack::Suppress => b.take(Item::Arrow) && b.take(Item::Arrow) && b.take(Item::Arrow),
            k if k.bow() => b.take(Item::Arrow),
            Attack::Water => b.take(Item::Holy),
            Attack::Stake => b.take(Item::Stake),
            _ => true,
        };
        if !ok {
            self.note = "Missing equipment or ammunition.".into();
            return;
        }
        if kind == Attack::Suppress {
            self.rules.suppression = Some(to);
            self.aim = None;
            self.message(
                "Three arrows committed. Advancing into the volley risks a shot at -2 difficulty.",
            );
            self.note_manner(relics::styles::Manner::Shot);
            self.close_turn();
            return;
        }
        if kind.bow() {
            h.on(self.hero().id, |r, p, _| {
                r.world.things[p].wielded = Some("shortbow".into());
            });
        }
        self.swing(h, HERO, to, kind);
    }

    pub(super) fn enemy_guard(&self, to: usize, kind: Attack) -> Defense {
        self.weigh_defense(to, kind)[0].0
    }

    /// The defense against this attack and what it was picked over, with reasons.
    fn weigh_defense(&self, to: usize, kind: Attack) -> Vec<(Defense, Why)> {
        let foe = &self.units[to];
        let ambush = self.rules.surprise;
        let caught = if foe.thought().exposed {
            Some(Why::Invaded)
        } else if foe.wild().rage > 0 {
            Some(Why::Frenzied)
        } else if ambush.is_some_and(|(_, free)| free) || self.hooded(HERO) {
            Some(Why::Surprised)
        } else if self.held(to) {
            Some(Why::Held)
        } else if foe.condition.prone {
            Some(Why::Prone)
        } else if foe.condition.dazed == self.round {
            Some(Why::Dazed)
        } else if self.rules.effects.iter().any(|e| e.who == to) {
            Some(Why::Acted)
        } else {
            None
        };
        if let Some(why) = caught {
            return vec![(Defense::None, why)];
        }
        let attacker = self.attack_profile(kind, to);
        let refusal = |d| {
            let f = self.defending(HERO, to, d);
            if foe.rites().bars(d) {
                Some(Why::Bent)
            } else if f.can_defend(d, kind, attacker) {
                None
            } else if f.defense_pool(d) == 0 {
                Some(Why::NoGuard)
            } else {
                Some(Why::Useless)
            }
        };
        if let Some(d) = foe.condition.full_guard {
            // The first defense already spent this actor's action. A later
            // arrow can still be opposed, with one fewer die on each roll.
            return match refusal(d) {
                None => vec![(d, Why::Guarding)],
                Some(why) => vec![(Defense::None, Why::Misfit), (d, why)],
            };
        }
        if foe.acted {
            return vec![(Defense::None, Why::Acted)];
        }
        if self.tied_to_current(to) {
            // Covering fire catches it in the middle of its own turn.
            let own = self.order.get(self.turn) == Some(&to);
            let why = if own { Why::OwnTurn } else { Why::Tied };
            return vec![(Defense::None, why)];
        }
        let trained = matches!(foe.kind, Kind::Ahzra | Kind::Captain | Kind::Leader);
        let threatened = matches!(
            kind,
            Attack::Stake | Attack::Impale | Attack::Water | Attack::Great
        ) || matches!(kind.aimed(), Some((_, Location::Heart | Location::Eye, _)));
        let can_fight = self
            .offense(to, Attack::Strike, HERO)
            .attack_pool(Attack::Strike)
            > 0;
        // A dodge from gunfire can end on the ground again. After getting up
        // it takes a turn of its own first, or steady fire would keep it there.
        let dives = kind.fire().is_some() || kind.launcher();
        let turn_due = dives
            && can_fight
            && foe.condition.intent != Intent::Guard
            && foe.condition.just_stood(self.round);
        // What makes a defense worth the action it costs.
        let yields = if turn_due {
            None
        } else if ambush.is_some() {
            Some(Why::Alert)
        } else if !can_fight {
            Some(Why::NoDice)
        } else if foe.lives() > 0 {
            // An elder who can still rise has no need to hide.
            None
        } else if !matches!(
            foe.condition.intent,
            Intent::Press | Intent::Circle | Intent::Flee
        ) {
            Some(Why::Defensive)
        } else if foe.f.wound_level() + 1 >= foe.f.track.levels() {
            Some(Why::Dying)
        } else if trained && foe.f.wound_level() >= 2 {
            Some(Why::Hurt)
        } else if trained && threatened {
            Some(Why::Danger)
        } else if self.round == 1
            && foe.boss().is_none()
            && self.under_pressure(to)
            && foe.condition.intent != Intent::Flee
            && (threatened
                || odds::blow(
                    attacker,
                    self.defending(HERO, to, Defense::None),
                    kind,
                    None,
                )
                .harm
                    >= f32::from(foe.f.boxes(2)))
        {
            // An outnumbered guard can spend the opening action on full
            // defense. Further blocks use the normal dwindling pool. On
            // later rounds keep an action to fight back.
            Some(Why::Outnumbered)
        } else {
            None
        };
        // Compare expected successful faces, favoring a parry on a tie
        // when the attacker is vulnerable to a counter.
        let odds = |d| {
            let f = self.defending(HERO, to, d);
            let faces = 11 - f.defense_difficulty(d, kind) + u8::from(f.defense_specialty(d));
            (
                u16::from(f.defense_pool(d)) * u16::from(faces),
                matches!(d, Defense::Parry(_)) && kind.unarmed(attacker.weapon),
            )
        };
        let all = [Defense::Parry(0), Defense::Block(0), Defense::Dodge(0)];
        let mut works: Vec<_> = all.into_iter().filter(|&d| refusal(d).is_none()).collect();
        works.sort_by_key(|&d| std::cmp::Reverse(odds(d)));
        let Some(why) = yields else {
            let best = works.first().map(|&d| (d, Why::Costs));
            return std::iter::once((Defense::None, Why::Saves))
                .chain(best)
                .collect();
        };
        let Some(&best) = works.first() else {
            let failed = all.into_iter().filter_map(|d| Some((d, refusal(d)?)));
            return std::iter::once((Defense::None, Why::NoneWorks))
                .chain(failed)
                .collect();
        };
        let edge = match works.get(1) {
            None => Why::Sole,
            Some(&next) if odds(best).0 == odds(next).0 && odds(best).1 => Why::Counter,
            Some(_) => Why::Odds,
        };
        std::iter::once((best, edge))
            .chain(works[1..].iter().map(|&d| (d, Why::Worse)))
            .chain([(Defense::None, why)])
            .collect()
    }

    pub(super) fn enemy_defense(&mut self, to: usize, kind: Attack) -> Defense {
        let options = self.weigh_defense(to, kind);
        let defense = options[0].0;
        self.chose(to, Ask::Defense, choice::options(Pick::Defense, options));
        if defense == Defense::None {
            return defense;
        }
        let foe = &mut self.units[to];
        foe.acted = true;
        foe.condition.full_guard = Some(defense.next());
        let line = format!(
            "{}   /   Full defense   /   {}",
            foe.name(),
            Step::Guard(defense).label()
        );
        self.trace(line);
        defense
    }

    /// The guard the hero holds can answer this attack, with these dice.
    pub(super) fn guard_holds(&self, who: usize, kind: Attack) -> Option<Fighter> {
        let defender = self.defending(who, HERO, self.guard);
        let free = self
            .rules
            .grip
            .is_none_or(|g| !g.clinch && g.holder == HERO);
        (self.guard != Defense::None
            && free
            && !self.hero().condition.prone
            && defender.can_defend(self.guard, kind, self.profile(who)))
        .then_some(defender)
    }

    fn player_defense(&mut self, who: usize, kind: Attack) -> Defense {
        if self.rules.enemy_ambush == Some((who, true)) || self.ridden(HERO) {
            return Defense::None;
        }
        self.raise_kept(kind);
        let defense = self.guard;
        if defense == Defense::None {
            return defense;
        }
        // Recheck at declaration time, before the attack roll. Wounds,
        // pressure, a grapple or broken armour may invalidate a reservation.
        if let Some(defender) = self.guard_holds(who, kind) {
            self.trace(format!(
                "{}   /   {} dice vs {} before the attack.",
                Step::Guard(defense).label(),
                defender.defense_pool(defense),
                defender.defense_difficulty(defense, kind)
            ));
            return defense;
        }
        self.log(format!(
            "{} unavailable against {}.",
            Step::Guard(defense).label(),
            dice::attack_name(kind, self.units[who].attack_weapon())
        ));
        self.skip_guard();
        Defense::None
    }

    pub(super) fn swing(&mut self, h: &Handle, who: usize, to: usize, kind: Attack) {
        let quiet_opener = self
            .rules
            .ambusher()
            .is_some_and(|(i, free)| i == who && free)
            || (who < self.team() && self.hooded(who));
        self.strike_from_shadows(who);
        self.break_mask(who);
        self.break_truce(who, to);
        if who != HERO
            && matches!(
                kind,
                Attack::Jet | Attack::Vial | Attack::Grenade | Attack::StakeBolt
            )
        {
            self.campaign.level_mut().spent.push(self.units[who].key);
        }
        if who != HERO
            && let Some(s) = kind.fire()
        {
            let Some(mut ammo) = self.ammo(who) else {
                self.pass_enemy();
                return;
            };
            if ammo.gun != s.gun || ammo.loaded.discharge(s).is_none() {
                self.pass_enemy();
                return;
            }
            self.store_ammo(ammo);
        }
        if kind.fire().is_some() || kind.launcher() {
            self.report_gunfire(h, who);
        } else if !quiet_opener {
            self.report_clash(h, who, to, kind);
        }
        let id = self.units[who].id;
        let (from, at) = (self.units[who].at, self.units[to].at);
        self.units[who].condition.face(from, at);
        CombatWorld::face(h, id, at);
        // A cry would keep the mouth busy when the teeth go in.
        let bites = matches!(kind, Attack::Bite | Attack::Feed(_));
        if !bites && (self.round + self.units[who].key as u32).is_multiple_of(3) {
            self.sound
                .voices
                .ask(&self.units[who], acoustics::Line::Swing);
        }
        let played = self.strike_motion(h, who, kind);
        let duration = played.unwrap_or(pace::SWING);
        self.timer = played
            .and_then(|_| motions::impact(h, id))
            .unwrap_or((duration / 2).clamp(*pace::CONTACT.start(), *pace::CONTACT.end()));
        let defense = if self.trading_blows() || (who < self.team()) == (to < self.team()) {
            // Trading blows gives up both guards. A friend is unexpected.
            Defense::None
        } else if who == HERO {
            self.enemy_defense(to, kind)
        } else {
            self.player_defense(who, kind)
        };
        self.defense_motion(h, to, defense);
        self.pending = Some(Impact {
            who,
            to,
            kind,
            defense,
        });
        self.phase = Phase::Resolve;
        self.note =
            if kind == Attack::Strike && self.units[who].hostile().active(discipline::Gift::Maw) {
                "Typhonic Maw"
            } else {
                dice::attack_name(kind, self.units[who].attack_weapon())
            }
            .to_owned();
    }
    pub(super) fn tied_to_current(&self, i: usize) -> bool {
        self.order
            .iter()
            .enumerate()
            .any(|(n, &j)| j == i && self.tied(n, self.turn))
    }

    fn impact(&mut self, h: &Handle, hit: Impact) {
        let own = (hit.who == HERO && !self.rules.interrupt).then_some(hit.kind);
        let (who, aimed, kind) = (hit.who, hit.to, hit.kind);
        let alone = self.rules.first == 0 && self.rules.extra.is_none();
        if hit.kind.strafing() && hit.who == HERO {
            let kind = hit.kind;
            let to = hit.to;
            let mut group = self.sweep_targets(to, kind);
            group.retain(|&i| i == to || self.can_hit(h, HERO, i, kind));
            let mut f = self.offense(HERO, kind, to);
            f.mods.cover = f.mods.cover.max(self.cover(h, to, HERO));
            let mut v = self.profile(to);
            v.mods.cover = v.mods.cover.max(self.cover(h, HERO, to));
            let roll = Roll::action(
                f.attack_pool(kind),
                kind.difficulty(f, v),
                false,
                f.mods.willpower,
                f.mods.exploding,
                &mut || self.die(),
            );
            self.record_test(
                HERO,
                "Strafe",
                &roll,
                kind.difficulty(f, v),
                dice::attack_source(kind, f),
                &format!("Split across {} targets.", group.len()),
            );
            self.trace(format!(
                "Strafe / {} / {} targets",
                dice::action(&roll, kind.difficulty(f, v)),
                group.len()
            ));
            for (j, &i) in group.iter().enumerate() {
                let mut portion = roll.clone();
                portion.successes = vtm_game::rpg::firearms::sweep(roll.successes, group.len(), j);
                if j > 0 {
                    portion.botch = false;
                    portion.willpower = false;
                    portion.dice.clear();
                }
                let defense = if j == 0 {
                    hit.defense
                } else if i < self.team() {
                    Defense::None
                } else {
                    self.enemy_defense(i, kind)
                };
                self.impact_one(
                    h,
                    Impact {
                        who: HERO,
                        to: i,
                        kind,
                        defense,
                    },
                    Some(portion),
                );
            }
        } else {
            let blast = (hit.kind == Attack::Grenade).then_some((hit.who, hit.to));
            self.impact_one(h, hit, None);
            // The original launcher's burst is a local adaptation. Use one hit and
            // independent damage and soak for each exposed actor inside two metres.
            if let Some((who, to)) = blast
                && self.rules.effects.last().is_some_and(|e| e.s.connected)
            {
                let at = self.units[to].at;
                self.opening_sound("fireball_02", at, 0.5);
                for i in 0..self.units.len() {
                    let u = &self.units[i];
                    if i != to
                        && u.alive()
                        && (i < self.team() || u.engaged)
                        && distance(u.at, at) < 2. * METRE
                        && self.map.sight(h, at, u.at)
                    {
                        self.impact_one(
                            h,
                            Impact {
                                who,
                                to: i,
                                kind: Attack::Grenade,
                                defense: Defense::None,
                            },
                            Some(Roll {
                                successes: 1,
                                ..Default::default()
                            }),
                        )
                    }
                }
            }
        }
        if let Some(kind) = own {
            self.note_manner(relics::styles::Manner::of(kind));
        }
        if who == HERO {
            self.relic_rolled(aimed, kind, alone);
        }
        self.finish_impact(h);
    }
    /// Cover and charms at the moment of the blow, for both sides.
    pub(super) fn shelter(&self, h: &Handle, hit: &Impact, a: &mut Fighter, d: &mut Fighter) {
        let (who, to, ranged) = (hit.who, hit.to, hit.kind.ranged());
        if ranged {
            d.mods.cover = d.mods.cover.max(self.cover(h, who, to));
            a.mods.cover = a.mods.cover.max(self.cover(h, to, who));
        }
        self.charm_protection(to, ranged, d);
        self.charm_protection(who, false, a);
    }

    fn impact_one(&mut self, h: &Handle, hit: Impact, allocation: Option<Roll>) {
        let Impact {
            who,
            to,
            kind,
            defense,
        } = hit;
        let shaky = [who, to].map(|i| self.off_balance(i));
        let mut attacker = self.offense(who, kind, to);
        // A crush and the shares of a spray or a blast roll nothing to hit.
        // What changes the next attack roll waits until one is made.
        if kind != Attack::Crush && allocation.as_ref().is_none_or(|r| !r.dice.is_empty()) {
            self.units[to].rites_mut().ward = 0;
            self.units[to].thought_mut().mask = 0;
            if who < self.team() {
                self.units[to].condition.powers.opening = 0;
            }
            self.tell_hedge(who, to);
        }
        if to >= self.team() {
            self.enemy_soak(to, kind);
        }
        let mut defender = self.defending(who, to, defense);
        // A crush rolls no attack and meets no guard, so it uses up neither.
        if kind != Attack::Crush {
            self.units[to].thought_mut().exposed = false;
            self.units[who].thought_mut().memory = 0;
        }
        self.shelter(h, &hit, &mut attacker, &mut defender);
        let (before_attack, before_defense) = (attacker, defender);
        let mut s = if allocation.is_some() {
            vtm_game::rpg::dark_ages::strike_share(
                &mut attacker,
                &mut defender,
                defense,
                kind,
                allocation,
                || self.die(),
            )
        } else {
            strike(&mut attacker, &mut defender, defense, kind, || self.die())
        };
        let turned = self.guard_blow(&hit, &mut s);
        self.relic_strike(&hit, &mut s);
        self.spend_charms(&hit, before_attack, before_defense, &s);
        if to == HERO {
            self.rules.fortified = false;
        }
        if kind != Attack::Crush {
            self.units[who].hostile_mut().precision = 0;
        }
        self.units[who].hostile_mut().fangs = false;
        if (who == HERO || to == HERO)
            && self
                .hero()
                .hostile()
                .spell
                .is_some_and(|s| s.art == discipline::Gift::Wisp)
        {
            self.release_spell("The clash breaks the trance");
        }
        self.units[to].hostile_mut().iron = false;
        if !s.connected || s.counter || !self.bites_aloud(h, who, kind) {
            self.contact_sound(who, to, kind, defense, &s);
        }
        // A crush rolls nothing to hit, so the lost die waits for an attack that does.
        if kind != Attack::Crush {
            self.units[who].condition.stumble = false;
        }
        if who == HERO {
            self.aim = None;
            self.rules.first = 0;
            self.units[HERO].condition.answered = 0;
        }
        if to == HERO && defense != Defense::None {
            let raven = self.relic(HERO, Item::Raven);
            let meant = self.rules.riposte_target;
            if s.defense.successes > 0
                && s.defense.successes >= s.attack.successes
                && (raven || meant.is_none_or(|to| to == who))
                // A bonus swing or a shot may wait in front of it.
                && let Some(a) = self
                    .rules
                    .queue
                    .iter_mut()
                    .find(|a| a.attack == Attack::Riposte)
                && a.step > self.rules.guard_step
            {
                self.rules.riposte_ok = true;
                a.target = meant.unwrap_or(who);
            }
            self.next_guard();
        }
        if self.rules.willpower
            && (who == HERO && !s.attack.dice.is_empty()
                || to == HERO && !s.defense.dice.is_empty())
        {
            self.trace("Willpower added one guaranteed success.".into());
            self.rules.willpower = false;
        }
        if who == HERO
            && !kind.ranged()
            && !kind.unarmed(attacker.weapon)
            && kind != Attack::Stake
            && (s.connected
                || s.attack.successes > 0
                    && matches!(defense, Defense::Parry(_) | Defense::Block(_)))
        {
            let metal = !s.connected || s.lost == 0;
            let mut at = self.units[to].at;
            at[2] += self.units[to].kind.height() * 0.64;
            h.on(self.hero().id, |r, p, _| {
                r.scene
                    .sweep
                    .contact(p, r.scene.game_ms, at.map(f64::from), metal)
            });
        }
        let result = if let Some(word) = turned {
            word
        } else if s.staked {
            "Staked"
        } else if s.counter {
            "Counter"
        } else if s.attack.botch {
            "Botch"
        } else if s.attack.successes == 0 {
            "Miss"
        } else if !s.connected {
            match defense {
                Defense::Dodge(_) => "Dodged",
                Defense::Block(_) => "Blocked",
                _ => "Parried",
            }
        } else if matches!(kind, Attack::Feed(_)) {
            "Bite"
        } else if matches!(kind, Attack::Clinch | Attack::Hold) {
            "Grappled"
        } else if s.lost == 0 {
            combat_log::unhurt(&s)
        } else {
            "Hit"
        };
        if s.lost == 0 {
            self.hud.world.rise.say(self.units[to].id, result);
        }
        for line in dice::strike_log(
            self.units[who].name(),
            kind,
            defense,
            before_attack,
            before_defense,
            &s,
        ) {
            self.trace(line);
        }
        self.strike_entry(&hit, (before_attack, before_defense), &s, None);
        let victim = if s.counter { who } else { to };
        let u = &self.units[victim];
        self.note = if s.lost > 0 {
            format!(
                "{result}   /   {} suffers {} {}",
                u.name(),
                s.lost,
                s.damage_type.label()
            )
        } else {
            result.into()
        };
        self.trace(self.note.clone());
        if s.counter {
            CombatWorld::face(h, self.units[to].id, self.units[who].at);
            self.strike_motion(h, to, Attack::Riposte);
        }
        if !self.rules.interrupt {
            self.units[who].acted = true;
        }
        self.keep_turn(&hit, &s);
        let reeled = shaky[usize::from(!s.counter)];
        self.rules.effects.push(Effect {
            reeled,
            who,
            to,
            kind,
            s,
            follow: before_attack.mods.step >= 2 || who == HERO && self.rules.extra.is_some(),
        });
    }
    fn finish_impact(&mut self, h: &Handle) {
        if !self.rules.interrupt
            && !self.trading_blows()
            && self.next_actor().is_some_and(|n| self.tied(self.turn, n))
        {
            self.log("Both act at once, so the wounds of both count.".into());
            self.timer = pace::TOGETHER;
        } else {
            self.apply_effects(h);
        }
    }

    /// Whether this fighter went down. A good roll keeps the feet.
    pub(super) fn knockdown(&mut self, i: usize) -> bool {
        let f = self.profile(i);
        let r = self.action_roll(i, f.active(f.athletics), 6);
        let next = self.round + 1;
        let name = self.units[i].name();
        if r.successes > 0 {
            self.units[i].condition.rise_slow = next;
            self.record_test(
                i,
                "Regained footing",
                &r,
                6,
                dice::athletic(f),
                "-2 initiative next round.",
            );
            self.trace(format!(
                "{name} regains footing   {}   /   -2 initiative next round.",
                dice::action(&r, 6)
            ));
            return false;
        } else if i < self.team() && !self.units[i].acted && self.denied_last(i) {
            self.units[i].condition.rise_slow = next;
            self.units[i].condition.floored = self.round;
            self.units[i].condition.prone = false;
            self.log(format!("{name} goes down, but is up again at once."));
        } else {
            let mut effect = "Lost an action standing up.";
            let mut told = "Action lost standing up.";
            // Whoever got up from a fall in this round has paid with it.
            if self.units[i].acted && !self.units[i].up_again(self.round) {
                if self.keeps_next(i) {
                    effect = "Up again at once.";
                    told = effect;
                }
                self.units[i].condition.dazed = next;
                self.units[i].condition.floored = next;
            } else {
                self.units[i].acted = true;
                self.units[i].condition.floored = self.round;
                if i < self.team() {
                    self.units[i].condition.denied = self.round;
                }
            }
            // The lost action is the one that gets it up. Somebody who dived
            // to the ground before does not pay for it a second time.
            self.units[i].condition.prone = false;
            self.record_test(i, "Knocked down", &r, 6, dice::athletic(f), effect);
            self.trace(format!(
                "{name} knocked down   {}   /   {told}",
                dice::action(&r, 6)
            ));
        }
        self.unsettle(i, "The fall takes the stored dice");
        true
    }

    pub(super) fn wound_cue(
        h: &Handle,
        u: &Unit,
        kind: PopKind,
        voices: &mut acoustics::Voices,
    ) -> Pop {
        voices.ask(
            u,
            match kind {
                _ if !u.alive() && !aftermath::writhes(u) => acoustics::Line::Fallen,
                PopKind::Fire => acoustics::Line::Burnt,
                _ => acoustics::Line::Pain,
            },
        );
        if u.alive() {
            motions::hurt(h, u);
        } else {
            aftermath::struck_down(h, u);
        }
        Pop {
            remaining: 1150,
            kind,
        }
    }

    /// A thrown weapon leaves the hand of whoever threw it.
    fn lose_thrown(&mut self, who: usize) {
        let c = &mut self.campaign;
        let bag = match who {
            HERO => &mut c.bag,
            _ => &mut c.party.others[who - 1].bag,
        };
        if bag.keeps_thrown() {
            return;
        }
        let Some(i) = bag.get(Slot::Main) else {
            return;
        };
        if c.stash[i as usize] < u16::MAX {
            bag.move_worn(Slot::Main, &mut c.stored);
            c.stash[i as usize] += 1;
            self.log(format!(
                "{} thrown. Retrieve it from storage after combat.",
                i.name()
            ));
        } else {
            bag.equip(i);
            self.log("Storage full. Thrown weapon returned to pack.".into());
        }
    }

    /// In a tie the other may walk off before the hold lands. Half a metre is
    /// allowed for, so that nobody slips out of an ordinary one.
    fn slipped(&self, who: usize, to: usize, kind: Attack) -> bool {
        let (a, b) = (&self.units[who], &self.units[to]);
        let jaws = kind == Attack::Strike && a.kind == Kind::Resident(Resident::Alligator);
        (jaws || matches!(kind, Attack::Clinch | Attack::Hold))
            && distance(a.at, b.at) / METRE > kind.range(a.attack_weapon()) + 0.5
    }

    /// A hold belongs to the party member in it, whoever acts by then.
    fn grapple(&mut self, holder: usize, other: usize, clinch: bool) {
        let ours = holder < self.team();
        if ours == (other < self.team()) {
            return;
        }
        let (member, foe) = if ours {
            (holder, other)
        } else {
            (other, holder)
        };
        if member == HERO {
            self.target = Some(foe);
        } else {
            self.turns[member - 1].target = Some(foe);
        }
        self.rules_mut(member).grip = Some(Grip {
            foe,
            clinch,
            holder: if ours { HERO } else { foe },
        });
        if !ours {
            self.unsettle(member, "The hold takes the stored dice");
        }
    }

    pub(super) fn apply_effects(&mut self, h: &Handle) {
        // Drain only at the end of an exact tie. A lethal hit cannot suppress
        // a combatant's simultaneous attack, alter its pool, or break armour early.
        let mut triggers = Vec::new();
        let mut wonders = Vec::new();
        let mut thrown = Vec::new();
        let watched = self.relics_about();
        let mut blows: Vec<relics::Blow> = Vec::new();
        let effects = std::mem::take(&mut self.rules.effects);
        let mut spared: Vec<_> = effects
            .iter()
            .filter(|e| e.s.charm.rescued)
            .map(Effect::victim)
            .collect();
        let mut killed = self.resolve_burns(h, &mut spared, &mut wonders);
        for mut effect in effects {
            self.spare_friend(effect.who, effect.to, &mut effect.s);
            self.stay_death(&mut effect, &mut spared);
            // A friend is no foe of the gems and techniques in the weapon.
            if !self.on_friend(effect.who, effect.to) {
                self.collect_wonders(&effect, &mut wonders);
                self.find_triggers(&effect, &mut triggers);
                self.note_blow(&effect);
            }
            let victim = effect.victim();
            let Effect {
                who,
                to,
                kind,
                s,
                follow,
                ..
            } = effect;
            let source = if s.counter { to } else { who };
            if s.attack.botch || s.defense.botch {
                let i = if s.attack.botch { who } else { to };
                self.units[i].condition.stumble = true;
                self.log(format!(
                    "{} stumbles. One fewer die on their next attack.",
                    self.log_name(i)
                ));
            }
            if who < self.team() && matches!(kind.aimed(), Some((Delivery::Throw, _, _))) {
                self.lose_thrown(who);
                if who != HERO {
                    thrown.push(who);
                }
            }
            // Ainkurn's original hit script, adapted to whole blood points.
            // An off-hand dagger parries and answers without the sword.
            let by_sword = if s.counter {
                !self.units[source].f.mods.parrying_dagger
            } else {
                kind == Attack::Great || matches!(kind.aimed(), Some((Delivery::Melee, _, _)))
            };
            if by_sword
                && source < self.team()
                && s.lost > 0
                && self.kit_bag(source).worn(Item::Ainkurn)
                && self.units[source].attack_weapon() == Weapon::Sword
                && self.units[victim].available_blood() > 0
                && self.die() == 10
                && self.drink(source, victim, 1) > 0
            {
                self.log("Ainkurn  /  +1 blood".into());
            }
            let action = if s.counter { Attack::Strike } else { kind };
            let weapon = self.units[source].attack_weapon();
            let keeps = self.keeps_next(victim);
            let spare = if watched {
                self.left_over(victim, &s)
            } else {
                0
            };
            let away = distance(self.units[who].at, self.units[to].at) / METRE;
            let cry = acoustics::Line::cry(action, self.units[source].kind);
            let u = &mut self.units[victim];
            let was_alive = u.alive();
            let toll = u.suffer(s.damage_type, s.lost, self.round);
            if s.staked {
                u.f.wounds = u.f.health();
                u.f.bashing = 0;
                if u.kind == Kind::Ahzra {
                    self.campaign.staked = true;
                }
            }
            if was_alive && !u.alive() {
                u.fall = aftermath::end(action, weapon, s.lost, s.staked);
            }
            let name = u.name();
            if s.lost > 0 && was_alive {
                self.pop = Some(Self::wound_cue(
                    h,
                    u,
                    PopKind::Wound,
                    &mut self.sound.voices,
                ));
                if u.alive() {
                    self.sound.voices.ask(u, cry);
                }
            }
            if s.broken {
                if action.hits_helmet() {
                    u.f.helmet = false;
                } else {
                    u.f.armor = 0;
                }
            }
            killed |= !u.alive();
            let died = was_alive && !u.alive();
            let mut fell = false;
            self.tell_toll(victim, toll);
            if matches!(toll, boss::Toll::Rose(..)) {
                // No earlier wound of this instant is left on him either.
                for b in &mut blows {
                    b.stays &= b.victim() != victim;
                }
            }
            self.set_off(victim, s.lost);
            let u = &mut self.units[victim];
            if s.dazed && u.alive() && toll == boss::Toll::None {
                u.condition.dazed = self.round + 1;
                let (then, note) = if keeps {
                    (
                        "is dazed, but keeps the next turn",
                        "Dazed, but keeps the next turn.",
                    )
                } else {
                    (
                        "is dazed and will lose the next turn",
                        "Dazed. Loses the next turn.",
                    )
                };
                self.log(format!("{} {then}.", self.log_name(victim)));
                self.daze_entry(&s, note);
            }
            // Whoever dies of a bite is let go first. The words come after that.
            let bitten = source == who && matches!(kind, Attack::Bite | Attack::Feed(_));
            if !bitten
                && !self.units[victim].alive()
                && source < self.team()
                && self.units[source].alive()
            {
                self.sound
                    .voices
                    .ask(&self.units[source], acoustics::Line::Kill);
            }
            if Self::dives(kind) && !s.defense.dice.is_empty() {
                self.dive(h, who, to);
            }
            if s.connected && action.bypass() {
                self.log(format!("{name}'s armour bypassed. No armour dice to soak."));
            }
            if s.broken {
                if victim < self.team() {
                    self.kit_bag_mut(victim).break_armor_at(action);
                    self.units[victim].f.mods.kit =
                        self.kit_bag(victim).kit(self.campaign.rounds, false);
                }
                let part = if action.hits_helmet() {
                    "helmet"
                } else if self.units[victim].f.bone_plates {
                    "bone plates"
                } else {
                    "body armour"
                };
                self.log(format!("{name}'s {part} broke."));
            }
            if s.lost > 0 && source < self.team() && victim >= self.team() {
                self.units[victim].condition.grudge = self.units[source].person;
            }
            if s.lost > 0 && source >= self.team() && victim < self.team() {
                self.lands(source);
            }
            self.wake_beasts(h, (source, victim), action, (s.damage_type, s.lost));
            if s.lost > 0
                && victim == HERO
                && !self.hero().f.vampire
                && !self.campaign.infected
                && self.units[source].role.infectious()
                && self.die() == 1
            {
                self.campaign.infected = true;
                self.log("Fever   /   Dexterity -1   /   Take an antidote or visit Anezka.".into());
            }
            let landed = s.connected && !s.counter;
            if landed && who >= self.team() {
                motions::caught(h, &self.units[who], &self.units[to]);
            }
            let taken = if who < self.team()
                && let Attack::Feed(amount) = kind
            {
                self.finish_drink(h, who, to, amount, landed)
            } else {
                landed.then_some(0)
            };
            self.feeding_pose(h, who, to, kind, taken);
            if kind == Attack::Disarm && s.disarmed > 0 && to >= self.team() {
                let c = &mut self.units[to].condition;
                c.disarmed = true;
                c.settled = None;
                h.on(self.units[to].id, |r, k, _| {
                    r.world.things[k].wielded = None
                });
            }

            if s.connected && !s.counter && self.units[to].alive() {
                let slipped = self.slipped(who, to, kind);
                if slipped {
                    self.log(format!("{name} has already moved away."));
                }
                if who < self.team()
                    && !slipped
                    && matches!(kind, Attack::Tackle | Attack::Clinch | Attack::Hold)
                {
                    self.units[who].condition.bite_foe = Some(to);
                    if who == HERO
                        && self.hero().f.vampire
                        && self.units[to].available_blood() > 0
                        && self.settings.taste.hints
                        && !self.hint_learned("feed")
                    {
                        self.log(format!(
                            "Next round, stay within 1 m. Right-click {name} and choose Feed."
                        ));
                    }
                }
                // The blow that fells a boss who rises costs blood alone.
                if s.lost > 0
                    && toll == boss::Toll::None
                    && let Some((_, location, _)) = kind.aimed()
                {
                    let c = &mut self.units[to].condition;
                    match location {
                        Location::Leg => {
                            c.crippled = c.crippled.saturating_add(s.lost);
                            self.log(format!(
                                "{name} suffers a leg wound. +2 difficulty using it."
                            ));
                        }
                        Location::Arm | Location::Hand => {
                            c.arm = c.arm.saturating_add(s.lost);
                            self.log(format!(
                                "{name} suffers an arm or hand wound. +2 difficulty using it."
                            ));
                        }
                        Location::Eye => {
                            c.blinded = c.blinded.saturating_add(s.lost);
                            self.log(format!(
                                "{name} blinded. Attacks against them gain two dice."
                            ));
                        }
                        Location::Body | Location::Head | Location::Heart => {}
                    }
                }
                match kind {
                    _ if slipped => {}
                    Attack::Sweep => fell = self.knockdown(to),
                    Attack::Tackle => {
                        for i in [who, to] {
                            let f = self.profile(i);
                            let r = self.action_roll(i, f.active(f.athletics), 7);
                            self.record_test(i, "Balance", &r, 7, dice::athletic(f), "");
                            self.trace(format!(
                                "{} balance   {}",
                                self.units[i].name(),
                                dice::action(&r, 7)
                            ));
                            if r.successes == 0 && self.knockdown(i) {
                                fell |= i == to;
                            }
                            self.units[i].condition.unbalance(self.round);
                        }
                        self.units[who].condition.bite = self.round + 1;
                    }
                    // DA20 p.396. This animal locks on with its ordinary lethal
                    // bite. A Cainite feed is a separate maneuver.
                    Attack::Strike
                        if self.units[who].kind == Kind::Resident(Resident::Alligator)
                            && to < self.team()
                            && self.rules_of(to).grip.is_none() =>
                    {
                        self.grapple(who, to, true);
                    }
                    Attack::Clinch | Attack::Hold => {
                        self.grapple(who, to, kind == Attack::Clinch);
                        self.units[who].condition.bite = self.round + 1;
                    }
                    _ => {}
                }
            }
            if watched {
                blows.push(relics::Blow {
                    who,
                    to,
                    kind,
                    s,
                    follow,
                    by: self
                        .rules
                        .extra
                        .filter(|_| who == HERO)
                        .and_then(|a| a.relic),
                    fell,
                    killed: died,
                    meant: self.units[who].condition.relics.passed.take(),
                    spare,
                    away,
                    stays: toll == boss::Toll::None,
                });
            }
        }
        self.trigger_stones(triggers);
        self.relics_settled(h, &blows);
        self.fire_wonders(wonders);
        self.refresh(h);
        for i in thrown {
            self.refit(h, i);
        }
        self.timer = pace::after_wounds(self.current() < self.team(), killed);
    }

    /// The covering shot has landed. Say so if it also cost this foe its turn.
    fn interrupted(&mut self) {
        let who = self.current();
        let u = &self.units[who];
        let why = if self.was_met(who) {
            Why::Stopped
        } else if !u.alive() {
            Why::CutDown
        } else if u.condition.full_guard.is_some() {
            Why::Evades
        } else {
            Why::Stunned
        };
        if !u.alive() || u.acted {
            self.turned(who, Act::Pinned, why);
        }
    }
    pub(super) fn finish(&mut self, h: &Handle) {
        if self.pending_wounds() {
            if self.next_actor().is_some_and(|n| self.tied(self.turn, n)) {
                if self.goes_on() {
                    self.go_on();
                } else if !self.walk_on() {
                    self.end_turn();
                }
                return;
            }
            self.apply_effects(h);
            return;
        }
        let exchange = self.trading_blows();
        let interrupted = std::mem::take(&mut self.rules.interrupt) && !exchange;
        if exchange && self.finish_trade(h) {
            return;
        }
        let ending_tie = std::mem::take(&mut self.rules.ending_tie);
        if interrupted {
            self.interrupted();
        }
        if let Some(fallen) = self.units.iter().take(self.team()).find(|u| !u.alive()) {
            self.phase = Phase::Defeat;
            let mut line = format!("{} has fallen.", fallen.name());
            // The new screen has a window for the ways on.
            if !self.new_screen() {
                let key = self.keys.hint(Bind::Proceed);
                line += &format!(" Press {key} to retry the fight.");
            }
            self.message(line);
            self.settle_turns();
            return;
        }
        self.settle_bites(h);
        self.interrupt_calls();
        let (mut boss, mut looted) = (false, false);
        // The dead who crumble with their master can stand before him in the
        // list, so it is gone through twice.
        let foes = self.team()..self.units.len();
        for i in foes.clone().chain(foes) {
            let u = &mut self.units[i];
            if !u.engaged || u.alive() {
                continue;
            }
            let left = u.condition.nerve.gone;
            let dormant = left.is_none()
                && matches!(self.campaign.journey.room, prague::Room::Place(_))
                && mortis::body(u.kind);
            u.engaged = false;
            u.condition.saw_cast = None;
            u.condition.calling = None;
            // Fire and blasts reach the unseen. Death shows the body.
            u.condition.powers.veil = false;
            // An action bought with Celerity is not owed by the fallen.
            u.condition.powers.late = false;
            boss |= u.kind == Kind::Ahzra;
            if self.campaign.level().defeated.contains(&u.key) {
                continue;
            }
            looted = true;
            self.campaign.level_mut().defeated.push(u.key);
            self.campaign.journey.settle_scenes();
            if aftermath::scripted_exit(&self.campaign, u.key) {
                CombatWorld::remove(h, u.id);
            } else if left.is_some() {
                self.campaign.level_mut().left.push(u.key);
                CombatWorld::remove(h, u.id);
            } else if let Some(body) = aftermath::lay(h, u) {
                self.campaign.level_mut().fallen.push(body);
            } else if dormant {
                h.on(u.id, |r, k, _| r.gone[k] = true);
            } else {
                CombatWorld::remove(h, u.id);
            }
            if self.campaign.journey.room == prague::Room::Place(106) && u.key == 116 {
                self.note = "Iris open / Descend.".into();
            }
            if self.campaign.journey.room == prague::Room::Place(51) && u.key == 279 {
                self.campaign.journey.story.prison.amulet = true;

                self.note = "Amulet recovered  /  Seal opened".into();
            }
            let carried = match u.kind {
                Kind::Resident(Resident::BoneBow) => Some((Item::Arrow, 6)),
                Kind::Resident(r)
                    if !matches!(
                        r,
                        Resident::Viper
                            | Resident::Spider
                            | Resident::Cobra
                            | Resident::Alligator
                            | Resident::SewerSpider
                    ) && r.blood() > 0 =>
                {
                    Some((Item::Flask, 1))
                }
                Kind::Leader => Some((Item::Remedy, 1)),
                Kind::Captain => Some((Item::Mail, 1)),
                Kind::WarGhoul => Some((Item::Major, 2)),
                Kind::Ahzra => {
                    // The end of the battle names these two.
                    self.campaign.bag.add(Item::Gold, 5);
                    self.campaign.receive(
                        &self.campaign.loot_site("ahzra", u.key),
                        Item::Dagger,
                        1,
                    );
                    None
                }
                _ => None,
            };
            let name = u.name();
            let key = u.key;
            let at = u.at;
            let prize = matches!(
                u.kind,
                Kind::Ahzra
                    | Kind::Resident(
                        Resident::Mercurio
                            | Resident::Vaclav
                            | Resident::Ardan
                            | Resident::Virstania
                            | Resident::Etrius
                            | Resident::Vozhd
                            | Resident::Lucretia
                            | Resident::Underprince
                            | Resident::Zulo
                            | Resident::Vukodlak
                    )
            );
            let choice = prize && !matches!(u.kind, Kind::Resident(Resident::Vukodlak));
            let mut items = Vec::new();
            if let Some((item, n)) = carried {
                // Only the captain's mail is a rolled piece with a site of its own.
                self.campaign
                    .receive(&self.campaign.loot_site("captain", key), item, n);
                items.push(item.counted(n));
            }
            let choice = choice && self.lay_trophy(key, at, name);
            items.extend(
                self.campaign
                    .pay_spoils(key, prize, choice)
                    .into_iter()
                    .map(String::from),
            );
            items.extend(self.relic_spoils(key).map(String::from));
            if !items.is_empty() {
                self.log(format!("Recovered / {}", items.join(", ")));
            }
            if dormant {
                self.campaign.journey.record_corpse(key, at);
            }
            self.first_to_fall(h, key, dormant, at);
            self.loot_gun(i);
            self.chronicle_death(key, at);
            if self.campaign.journey.room == prague::Room::Place(77) && key == 126 {
                self.open_society(h);
            }
            // Which of several with this name.
            let name = match self.same_name(i) {
                Some(n) => format!("{name} {n}"),
                None => name.to_owned(),
            };
            match left {
                None => {
                    self.log(format!("{name} defeated."));
                    self.feel_loss(i);
                    self.weigh_death(i);
                }
                Some(nerve::Way::Yield) => self.log(format!("{name} gives up the fight.")),
                Some(_) => self.log(format!("{name} escapes.")),
            }
            // Mercy is worth as much as a kill.
            self.award_xp(i);
            self.recover_party_willpower();
        }
        if looted {
            // What they carried weighs on its finder at once.
            self.refresh(h);
        }
        // A companion can kill somebody else's grappler between their turns.
        for rules in
            std::iter::once(&mut self.rules).chain(self.turns.iter_mut().map(|t| &mut t.rules))
        {
            if rules.grip.is_some_and(|g| !self.units[g.foe].alive()) {
                rules.grip = None;
            }
            if rules.suppression.is_some_and(|i| !self.units[i].alive()) {
                rules.suppression = None;
            }
        }
        if !self.units.iter().skip(self.team()).any(|u| u.engaged) {
            self.settle_turns();
            self.rest_marked(h);
            self.relics_over();
            for u in self.units.iter_mut().take(self.campaign.party.size()) {
                u.condition = Condition::default();
                u.acted = false;
                u.engaged = false;
            }
            self.turns.fill(Default::default());
            self.rules = Rules::default();
            self.phase = Phase::Explore;
            // Keep the positions about to be written into the victory
            // checkpoint. A move or regroup resumes normal following.
            self.formation_held = self.team() > 1;
            self.sprint = false;
            self.aim = None;
            self.disarm();
            self.units[0].acted = false;
            self.units[0].engaged = false;
            self.order.clear();
            self.turn = 0;
            self.target = None;
            self.guard = Defense::None;
            self.campaign.level_mut().fights += 1;
            self.round = 0;
            if let Some(ally) = &mut self.ally {
                ally.stand_down();
            }
            if self.campaign.city() {
                self.save(false);
                self.after_street_fight(h);
                return;
            }
            if boss {
                self.log("Recovered   /   Dagger and 5 gold".into());
                self.campaign.shortcuts[1] = true;
                self.open_handle(h, 31);
                self.message("Ahzra has fallen. The passage back to level I is open.");
                if self.campaign.journey.oath.is_some() {
                    self.save(false);
                    self.ending(h);
                    return;
                }
                self.panel = Panel::Victory;
            } else {
                let supply = if self.campaign.bag.count(Item::Elixir) < 2 {
                    Item::Elixir
                } else {
                    Item::Minor
                };
                self.campaign.bag.add(supply, 1);
                let next = if self.campaign.can_afford_lesson() {
                    format!("Train [{}]", self.keys.name(Bind::Sheet))
                } else {
                    format!("Scout [{}]", self.keys.name(Bind::Slot9))
                };
                self.message(format!(
                    "Cleared.   {}   /   {} XP   /   {next}",
                    supply.name(),
                    self.campaign.available_xp()
                ));
            }
            self.auto_store(h);
            self.save(false);
            self.detect(h);
        } else {
            if self.target.is_none_or(|i| !self.units[i].alive()) {
                self.choose(h);
            }
            if self.phase == Phase::Ally {
                // Anezka leaves the next combatant's place in the order intact.
                self.activate();
            } else if interrupted
                && self.units[self.current()].alive()
                && !self.units[self.current()].acted
            {
                self.phase = Phase::Enemy;
                self.timer = pace::RESUME;
            } else if !ending_tie
                && self.current() == HERO
                && self.hero().acted
                && self.ridden(HERO)
            {
                // Nobody is there to end this turn by hand.
                self.end_turn();
            } else if self.goes_on() && !ending_tie {
                self.go_on();
            } else if !ending_tie && self.walk_on() {
                // The rest of the turn is for walking.
            } else if self.current() == HERO && !ending_tie {
                self.phase = Phase::Player;
                self.note = self.turn_over();
            } else {
                self.end_turn();
            }
        }
    }
    /// One step as long as the caller likes, for tests of the rules.
    #[cfg(test)]
    pub(super) fn advance(&mut self, h: &Handle, dt: u32) {
        self.look_around(h, dt);
        self.beat(h, dt);
    }
    /// What every picture brings, whatever the rules are waiting for.
    pub(super) fn look_around(&mut self, h: &Handle, dt: u32) {
        self.find_lanes(h);
        self.hold_gazes(h);
        if let Some(p) = &mut self.pop {
            p.remaining = p.remaining.saturating_sub(dt);
            if p.remaining == 0 {
                self.pop = None;
            }
        }
        self.refresh_exits();
        if !self.startup
            && !self.cinematic()
            && matches!(self.phase, Phase::Explore | Phase::Player | Phase::Enemy)
            && !self.units.is_empty()
        {
            self.search_shadows(h);
            self.tread_wards();
        }
        self.update_passages(h, dt);
    }
    /// One wait or walk of the fight. What is left of the time stays in `tempo.spare`.
    pub(super) fn beat(&mut self, h: &Handle, dt: u32) {
        self.tempo.spare = 0;
        let rising = self.waking.0;
        if self.advance_entry(h, dt) {
            self.tempo.spare = dt.saturating_sub(rising);
            return;
        }
        if self.walk.is_some() {
            self.walk_tick(h, dt);
            return;
        }
        if self.progress_reload(h, dt) {
            return;
        }
        let before = self.timer;
        let spare = dt.saturating_sub(before);
        self.timer = self.timer.saturating_sub(dt);
        if self.phase == Phase::Ally
            && before > pace::SWING_SOUND
            && self.timer <= pace::SWING_SOUND
            && let Some(a) = &self.ally
            && a.swinging()
        {
            self.opening_sound("swing_fist", a.at, 0.39);
        }
        if let Some(hit) = &self.pending {
            let lead = if hit.kind.bow() {
                pace::BOW_SOUND
            } else {
                pace::SWING_SOUND
            };
            if before > lead && self.timer <= lead {
                if hit.kind.fire().is_some() {
                    self.muzzle(h, hit.who, hit.to, hit.kind);
                }
                self.windup_sound(hit.who, hit.kind);
            }
        }
        if self.timer > 0 {
            return;
        }
        self.tempo.spare = spare;
        match self.phase {
            Phase::Player if self.compelled() => self.play_forced(h),
            Phase::Player if self.beast_rides() => self.beast_acts(h),
            // Walking and scouting already trigger detection. A restored
            // checkpoint stays quiet until the player chooses to move.
            Phase::Player if self.rules.opening.is_none() => {
                self.command_dead(h);
            }
            Phase::Enemy => self.ai(h),
            Phase::Ally => self.advance_torch(h, spare),
            Phase::Resolve => {
                if let Some(hit) = self.pending.take() {
                    self.impact(h, hit);
                } else {
                    self.finish(h);
                }
            }
            _ => {}
        }
        self.resolve_opening(h);
    }
}

pub(super) trait Maneuver {
    fn label(self) -> &'static str;
}
impl Maneuver for Attack {
    fn label(self) -> &'static str {
        match self {
            Self::Strike => "Strike",
            Self::Head => "Head strike",
            Self::Great => "Great blow",
            Self::Shot => "Bow shot",
            Self::Stake => "Stake",
            Self::Jet => "Flame jet",
            Self::StakeBolt => "Stake gun",
            Self::Grenade => "Grenade",
            Self::Vial => "Thrown vial",
            Self::Water => "Holy water",
            Self::Punch => "Punch",
            Self::Limb => "Leg strike",
            Self::Precise => "Eye strike",
            Self::Bypass => "Bypass armour",
            Self::Kick => "Kick",
            Self::Tackle => "Tackle",
            Self::Sweep => "Sweep",
            Self::Clinch => "Clinch",
            Self::Hold => "Hold",
            Self::Bite => "Bite",
            Self::Feed(_) => "Feed",
            Self::Riposte => "Riposte",
            Self::Impale => "Impale",
            Self::Throw => "Throw",
            Self::Suppress => "Suppress",
            Self::Crush => "Crush",
            Self::Disarm => "Disarm",
            Self::Called(delivery, location, bypass) => {
                macro_rules! called {
                    ($name:literal) => {
                        match (delivery, bypass) {
                            (Delivery::Bullet(s), _) if location == Location::Body && !bypass => {
                                s.label()
                            }
                            (Delivery::Bullet(_), false) => concat!($name, " shot"),
                            (Delivery::Bullet(_), true) => concat!($name, " shot / bypass"),
                            (Delivery::Melee, false) => concat!($name, " strike"),
                            (Delivery::Bow, false) => concat!($name, " shot"),
                            (Delivery::Throw, false) => concat!("Throw / ", $name),
                            (Delivery::Melee, true) => concat!($name, " strike / bypass"),
                            (Delivery::Bow, true) => concat!($name, " shot / bypass"),
                            (Delivery::Throw, true) => concat!("Throw / ", $name, " / bypass"),
                        }
                    };
                }
                match location {
                    Location::Body => called!("Body"),
                    Location::Head => called!("Head"),
                    Location::Leg => called!("Leg"),
                    Location::Arm => called!("Arm"),
                    Location::Hand => called!("Hand"),
                    Location::Eye => called!("Eye"),
                    Location::Heart => called!("Heart"),
                }
            }
        }
    }
}

#[cfg(test)]
pub(super) mod arena;
// Scripted chapter starts need the same legal journey as the encounter tests.
// Leave the simulator and its measurements out of the playable build.
#[cfg(not(test))]
mod arena {
    use super::*;
    pub(in crate::gate) mod company;
}
pub(super) use arena::company::{before, chapter};
#[cfg(test)]
pub(super) use arena::{retell, story};
#[cfg(test)]
mod power_balance;
#[cfg(test)]
mod pressure;

#[cfg(test)]
mod tests {
    use super::super::keys::{Habit, Reaction};
    use super::super::tactics::Follow;
    use super::*;
    fn scene() -> (Gate, Handle) {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut g = Gate::new(5, Campaign::default(), None);
        for (i, k) in [Kind::Christof, Kind::Szlachta, Kind::Leader]
            .into_iter()
            .enumerate()
        {
            let mut u = Unit::new((i + 1) as i32, i, k, [40. * i as f32, 0., 0.], 0);
            u.engaged = true;
            u.score = 10;
            u.rating = 7;
            g.units.push(u);
        }
        g.units[2].score = 8;
        g.order = vec![0, 1, 2];
        g.phase = Phase::Player;
        g.target = Some(1);
        g.remaining = g.hero().f.movement() * METRE;
        g.round = 1;
        (g, h)
    }
    #[test]
    fn bond_is_personal_targeted_and_lasts_one_turn() {
        let (mut g, _) = scene();
        g.campaign.journey.room = prague::Room::Place(89);
        g.units[1].kind = Kind::Resident(Resident::Lucretia);
        assert!(!g.oath_blocks(1));
        g.campaign.party.lead = Person::Lily;
        g.campaign.willpower = 5;
        assert!(g.oath_blocks(1) && !g.oath_blocks(2) && g.can_resist_bond());
        g.resist_bond();
        let (turn, free) = g.hero().condition.oath.unwrap();
        assert_eq!(turn, g.round);
        assert_eq!(g.campaign.willpower, 5 - u8::from(free));
        assert_eq!(g.oath_blocks(1), !free);
        assert!(!g.can_resist_bond());
        for success in [true, false] {
            g.units[HERO].condition.oath = Some((g.round, success));
            assert_eq!(g.oath_blocks(1), !success);
            assert!(!g.can_resist_bond());
        }
        g.round += 1;
        g.rules.spent = false;
        assert!(g.oath_blocks(1) && g.can_resist_bond());
        g.campaign.willpower = 0;
        assert!(!g.can_resist_bond());
        g.phase = Phase::React;
        assert!(g.bond_label().is_none());
    }
    #[test]
    fn only_a_carrier_wounding_the_hero_rolls_fever_once() {
        for (role, lost, infected) in [
            (Role::Rat, 1, false),
            (Role::FeverRat, 0, false),
            (Role::FeverRat, 1, true),
            (Role::Carrier, 1, true),
            (Role::FeverCaptain, 1, true),
        ] {
            let (mut g, h) = scene();
            g.units[1].assign(role, &g.campaign);
            g.rng = 10; // The next d10 is a one.
            let effect = Effect {
                reeled: false,
                follow: false,
                who: 1,
                to: HERO,
                kind: Attack::Strike,
                s: Strike {
                    connected: true,
                    lost,
                    damage_type: Attack::Strike.damage_type(g.units[1].f),
                    ..Default::default()
                },
            };
            g.rules.effects.push(effect.clone());
            g.apply_effects(&h);
            assert_eq!(g.campaign.infected, infected);
            assert_eq!(g.hero().f.dex, KNIGHT.dex - u8::from(infected));
            assert_eq!(g.rng != 10, infected);
            let before = g.rng;
            g.rules.effects.push(effect);
            g.apply_effects(&h);
            assert_eq!(before, g.rng);
        }
    }

    #[test]
    fn delaying_past_a_tie_preserves_the_group_and_the_action() {
        let (mut g, _) = scene();
        g.units[2].score = g.units[1].score;
        g.delay_after(1);
        assert_eq!(g.order, vec![1, 2, HERO]);
        assert!(g.tied(0, 1));
        assert!(!g.tied(1, 2));
        assert_eq!(g.current(), 1);
        assert!(!g.hero().acted);
        g.end_turn();
        g.end_turn();
        assert_eq!(g.phase, Phase::Player);
        assert!(g.action_free());
        assert!(!g.usable(Action::Delay));
    }
    #[test]
    fn cover_and_aim_are_checked_before_a_multiple_attack() {
        let (mut g, _) = scene();
        assert!(g.can_plan(Plan::Hail(2)));
        g.units[1].condition.cover = 2;
        assert!(!g.can_plan(Plan::Hail(2)));
        g.units[1].condition.cover = 0;
        g.units[0].f.archery = 2;
        g.units[0].f.wounds = 6;
        g.aim = Some((1, 3));
        assert!(!g.can_plan(Plan::Hail(2)));
        assert!(g.can_plan(Plan::Single(Attack::Shot)));
    }
    #[test]
    fn facing_hearing_and_silence_use_the_drawn_areas() {
        let (mut g, _) = scene();
        let u = &mut g.units[1];
        u.condition.facing = [1., 0.];
        assert_eq!(u.alert_range([1., 0.], true, false), 285.);
        assert!(u.alert_range([-1., 0.], true, false) < 150.);
        assert!(u.alert_range([-1., 0.], false, false) < 150.);
        assert!(!u.detects_at([-130., 0.], 130., true, false));
        assert!(u.detects_at([-130., 0.], 130., false, false));
        assert!(!u.spots([-1., 0., 0.]));
        assert!(u.spots([200., 0., 0.]));
        assert!(u.detects_at([85., 0.], 85., true, true));
        assert!(u.detects_at([-85., 0.], 85., true, false));
        assert!(!u.detects_at([-85., 0.], 85., true, true));
        assert!(u.detects_at([-12., 0.], 12., true, true));
        assert_eq!(u.condition.flank([-1., 0., 0.], [0.; 3]), 2);
    }
    #[test]
    fn exact_tie_defers_even_an_incapacitating_hit() {
        let (mut g, h) = scene();
        g.units[0].f.damage = 32;
        g.rules.willpower = true;
        g.impact(
            &h,
            Impact {
                who: 0,
                to: 1,
                kind: Attack::Strike,
                defense: Defense::None,
            },
        );
        assert_eq!(g.rules.effects.len(), 1);
        assert!(g.rules.effects[0].s.lost >= 7);
        assert_eq!(g.units[1].f.wounds, 0);
        g.finish(&h);
        assert_eq!(g.current(), 1);
        let before = g.units[1].f.pool();
        g.impact(
            &h,
            Impact {
                who: 1,
                to: 0,
                kind: Attack::Strike,
                defense: Defense::None,
            },
        );
        assert!(g.rules.effects.is_empty());
        assert!(!g.units[1].alive());
        assert!(before > 0);
        let label = format!("{}   Talons", g.units[1].name());
        assert!(g.history.iter().any(|e| e.starts_with(&label)));
    }
    #[test]
    fn ratings_break_score_ties_and_delay_breaks_simultaneity() {
        let (mut g, _) = scene();
        assert!(g.tied(0, 1));
        g.units[1].rating = 6;
        assert!(!g.tied(0, 1));
        g.units[1].rating = 7;
        g.delay();
        assert_eq!(g.order, vec![1, 2, 0]);
        assert!(!g.tied(0, 2));
    }
    #[test]
    fn dazed_loses_one_round_only() {
        let (mut g, _) = scene();
        g.units[0].condition.dazed = 2;
        g.round_start();
        assert!(g.hero().acted);
        g.activate();
        assert_ne!(g.current(), HERO);
        g.round_start();
        assert!(!g.hero().acted);
    }
    /// Lands one stunning blow and returns the notes on its card.
    fn stun(g: &mut Gate, h: &Handle, who: usize, to: usize) -> Vec<String> {
        let s = Strike {
            connected: true,
            dazed: true,
            lost: 1,
            damage: Roll {
                dice: vec![7],
                successes: 1,
                ..Default::default()
            },
            ..Default::default()
        };
        let hit = Impact {
            who,
            to,
            kind: Attack::Strike,
            defense: Defense::None,
        };
        g.strike_entry(&hit, (g.profile(who), g.profile(to)), &s, None);
        g.rules.effects.push(Effect {
            reeled: false,
            who,
            to,
            kind: Attack::Strike,
            s,
            follow: false,
        });
        g.apply_effects(h);
        let cards = serde_json::to_value(&g.feed).unwrap();
        let card = |c: &&serde_json::Value| c["checks"].as_array().is_some_and(|v| v.len() > 1);
        let card = cards.as_array().unwrap().iter().rev().find(card).unwrap();
        serde_json::from_value(card["notes"].clone()).unwrap()
    }
    #[test]
    fn a_card_says_dazed_only_when_the_turn_is_lost() {
        let dazed = |notes: Vec<String>| notes.into_iter().find(|n| n.starts_with("Dazed"));
        let (mut g, h) = scene();
        let lost = Some("Dazed. Loses the next turn.".to_string());
        assert_eq!(dazed(stun(&mut g, &h, 1, HERO)), lost);
        assert_eq!(dazed(stun(&mut g, &h, HERO, 1)), lost);
        // This turn was lost already, so the next one is safe.
        g.units[HERO].condition.denied = g.round;
        assert_eq!(
            dazed(stun(&mut g, &h, 1, HERO)).as_deref(),
            Some("Dazed, but keeps the next turn.")
        );
        // The dead lose no turn.
        g.units[1].f.wounds = g.units[1].f.health() - 1;
        assert_eq!(dazed(stun(&mut g, &h, HERO, 1)), None);
        assert!(!g.units[1].alive());
    }
    #[test]
    fn a_second_fall_in_a_round_does_not_promise_a_lost_turn() {
        for seed in 1..200 {
            let (mut g, _) = scene();
            g.rng = seed;
            g.units[HERO].acted = false;
            g.knockdown(HERO);
            if !g.hero().acted {
                continue;
            }
            g.knockdown(HERO);
            if g.hero().condition.dazed == 0 {
                continue;
            }
            let cards = serde_json::to_value(&g.feed).unwrap();
            let notes = |back: usize| {
                let v = cards.as_array().unwrap();
                v[v.len() - back]["notes"][0].as_str().unwrap().to_owned()
            };
            assert_eq!(notes(2), "Lost an action standing up.");
            assert_eq!(notes(1), "Up again at once.");
            g.round_start();
            assert!(!g.hero().acted);
            return;
        }
        panic!("never fell twice");
    }
    /// Christof in the middle of these foes, before the first round.
    fn gang(seed: u64, foes: &[(Kind, Pos)]) -> (Gate, Handle) {
        let h = Handle(crate::live::Live::new(Default::default()));
        let campaign = Campaign::starting(true, false, Level::Standard);
        let mut g = Gate::new(seed, campaign, None);
        g.map = nav::Map::rooms(&[(-1500., 1500., 800.)], &[]);
        let mut hero = Unit::new(1, 0, Kind::Christof, [0.; 3], 0);
        hero.f = Gate::equipped_fighter(&g.campaign, 0);
        g.units = vec![hero];
        for (i, &(kind, at)) in foes.iter().enumerate() {
            let mut u = Unit::new(i as i32 + 2, 43 + i, kind, at, 0);
            u.assign(Role::ordinary(kind, g.campaign.floor), &g.campaign);
            u.condition.face(at, [0.; 3]);
            g.units.push(u);
        }
        for u in &mut g.units {
            u.engaged = true;
        }
        let to = g.units[1].at;
        g.units[HERO].condition.face([0.; 3], to);
        g.target = Some(1);
        g.keys.places = true;
        (g, h)
    }
    /// Nobody dies of a scratch in these fights.
    fn heal_all(g: &mut Gate) {
        for u in &mut g.units {
            (u.f.wounds, u.f.bashing, u.f.aggravated) = (0, 0, 0);
        }
    }
    /// Plays up to thirty rounds against these foes and says how many turns
    /// the hero lost. Two of them in a row are the fault to look for.
    fn lost_turns(seed: u64, foes: &[(Kind, Pos)], habit: Habit) -> u32 {
        let (mut g, h) = gang(seed, foes);
        g.choose_habit(habit);
        g.round_start();
        g.activate();
        let (mut had, mut lost) = (0, 0);
        for _ in 0..4_000 {
            if g.round > 30 || matches!(g.phase, Phase::Explore | Phase::Defeat) {
                return lost;
            }
            assert!(
                g.round <= had + 2,
                "{habit:?}, seed {seed}: no turn since round {had}, {:#?}",
                g.history
            );
            heal_all(&mut g);
            if g.give_in(&h) {
                continue;
            }
            let held = g.rules.grip.is_some_and(|p| p.holder >= g.team());
            match g.phase {
                Phase::Enemy | Phase::Ally | Phase::Resolve => g.advance(&h, 10_000),
                Phase::React => {
                    let guards = [Defense::Dodge(0), Defense::Parry(0), Defense::Block(0)];
                    let guard = guards.into_iter().find(|&d| g.can_guard(d, 0));
                    match guard.filter(|_| habit == Habit::Ask) {
                        Some(d) => g.defend(&h, d),
                        None => g.enemy_swing(&h),
                    }
                }
                Phase::Player if g.hero().acted => g.end_turn(),
                Phase::Player => {
                    if !held && !g.hero().condition.prone {
                        lost += g.round.saturating_sub(had + 1);
                        had = g.round;
                    }
                    let up = [Plan::Escape, Plan::Rise(false)];
                    let kind = g.primary();
                    if let Some(p) = up.into_iter().find(|&p| g.can_plan(p)) {
                        g.declare(&h, p);
                    } else if let Some(to) = (1..g.units.len())
                        .find(|&i| g.can_hit(&h, HERO, i, kind) && g.possible(kind, i))
                    {
                        g.target = Some(to);
                        g.attack(&h, kind);
                    } else {
                        g.end_turn();
                    }
                }
                Phase::Explore | Phase::Defeat => unreachable!(),
            }
        }
        panic!(
            "{habit:?}, seed {seed}: stalled in {:?}, {}",
            g.phase, g.note
        );
    }
    /// A blow can cost a turn, and so can the answer to one. Together they
    /// once kept a hero from ever striking back.
    #[test]
    fn nobody_goes_two_rounds_without_a_turn() {
        let gun = Kind::Resident(Resident::SewerGun);
        let near = [
            (Kind::Captain, [40., 0., 0.]),
            (Kind::WarGhoul, [-40., 0., 0.]),
            (Kind::Leader, [0., 40., 0.]),
        ];
        let far = [(gun, [250., 0., 0.]), (gun, [-250., 0., 0.])];
        let habits = [
            Habit::Ask,
            Habit::Auto(Reaction::Dodge),
            Habit::Auto(Reaction::Parry),
            Habit::Never,
        ];
        for foes in [&near[..], &far[..]] {
            for habit in habits {
                let lost: u32 = (1..=8).map(|seed| lost_turns(seed, foes, habit)).sum();
                println!("{habit:?} against {}: {lost} turns lost", foes.len());
                assert!(lost > 0, "{habit:?} against {} never lost one", foes.len());
            }
        }
    }
    /// Both foes strike before Christof, and the first one is about to.
    fn asked(denied: u32) -> (Gate, Handle) {
        let (mut g, h) = scene();
        g.map = nav::Map::rooms(&[(-1500., 1500., 800.)], &[]);
        g.order = vec![1, 2, HERO];
        g.round = 5;
        g.phase = Phase::React;
        g.units[HERO].condition.denied = denied;
        (g, h)
    }
    #[test]
    fn a_defense_after_a_lost_turn_costs_none_and_ends_with_the_own_one() {
        let d = Defense::Dodge(0);
        let says = |g: &Gate, text: &str| g.history.iter().any(|x| x.contains(text));
        // The usual answer takes the turn, and the round counts as lost.
        let (mut g, h) = asked(3);
        assert!(!g.guards_free());
        g.defend(&h, d);
        assert!(g.hero().acted && g.hero().condition.answered == 5);
        assert!(g.keeps_next(HERO));
        assert!(says(&g, "It takes the turn of this round."));
        g.round_start();
        g.phase = Phase::React;
        assert!(!g.hero().acted && g.guards_free());

        // The next one is free and stands until the own turn begins.
        let (mut g, h) = asked(4);
        assert!(g.guards_free() && g.can_guard(d, 0));
        g.defend(&h, d);
        assert!(!g.hero().acted && g.guard == d);
        assert_eq!(g.hero().condition.answered, 0);
        assert!(says(&g, "It costs no turn, as the last one was lost."));
        for _ in 0..200 {
            if g.phase == Phase::Player {
                break;
            }
            assert!(g.phase != Phase::React, "asked a second time");
            heal_all(&mut g);
            g.advance(&h, 10_000);
        }
        assert!(g.phase == Phase::Player && g.current() == HERO);
        assert_eq!(g.round, 5);
        assert!(!g.hero().acted && g.action_free());
        assert!(g.guard == Defense::None && g.rules.guard_step == 0);
    }
    #[test]
    fn a_strike_that_follows_the_answer_is_a_turn() {
        let (mut g, h) = asked(3);
        g.declare(&h, Plan::Pair(Defense::Parry(0), Attack::Strike));
        assert_eq!(g.hero().condition.answered, 5);
        assert!(!g.keeps_next(HERO), "the strike is still to come");
        for _ in 0..200 {
            if g.phase == Phase::Player {
                break;
            }
            heal_all(&mut g);
            g.advance(&h, 10_000);
        }
        assert!(g.phase == Phase::Player && g.rules.extra.is_some());
        let near = (1..3).find(|&i| g.possible(Attack::Strike, i)).unwrap();
        g.target = Some(near);
        g.attack(&h, Attack::Strike);
        for _ in 0..10 {
            if g.hero().condition.answered == 0 {
                return;
            }
            g.advance(&h, 10_000);
        }
        panic!("the strike did not count as a turn");
    }
    #[test]
    fn who_lies_down_after_a_lost_turn_is_up_at_once() {
        for (denied, prone) in [(3, true), (4, false)] {
            let (mut g, _) = asked(denied);
            g.units[HERO].condition.prone = true;
            g.ease_hold(HERO);
            assert_eq!(g.hero().condition.prone, prone, "lost round {denied}");
        }
    }
    #[test]
    fn paired_guard_uses_first_penalty_then_only_declared_attack() {
        let (mut g, h) = scene();
        let d = Defense::Parry(0);
        g.declare(&h, Plan::Pair(d, Attack::Strike));
        assert_eq!(g.current(), 1);
        assert_eq!(g.guard, d);
        let defense = g.defending(1, 0, d);
        assert_eq!(defense.defense_pool(d), g.hero().f.pool() - 1);
        assert_eq!(defense.defense_difficulty(d, Attack::Strike), 7);
        g.end_turn();
        assert_eq!(g.current(), 2);
        g.end_turn();
        assert_eq!(g.current(), 0);
        assert_eq!(g.rules.extra.unwrap().step, 2);
        assert_eq!(g.remaining, 0.);
        assert!(!g.action_free());
        assert!(!g.possible(Attack::Great, 1));
        assert!(g.possible(Attack::Strike, 1));
        assert_eq!(
            g.attack_profile(Attack::Strike, 1)
                .attack_pool(Attack::Strike),
            4
        );
        g.end_turn();
        assert_eq!(g.round, 2);
        assert!(g.rules.extra.is_none());
    }
    #[test]
    fn invalid_riposte_has_no_follow_up() {
        let (mut g, _) = scene();
        g.rules.queue.push_back(Follow {
            attack: Attack::Riposte,
            step: 2,
            target: 1,
            fixed: false,
            forecast: None,
            relic: None,
        });
        g.turn = 2;
        g.end_turn();
        assert_eq!(g.round, 2);
        assert!(g.rules.queue.is_empty());
    }
    #[test]
    fn pain_does_not_restore_movement_and_willpower_is_limited() {
        let (mut g, h) = scene();
        g.units[HERO].f.wounds = 5;
        g.declare(&h, Plan::Pain);
        assert_eq!(g.campaign.willpower, 5);
        assert_eq!(g.profile(0).movement(), 3.);
        assert_eq!(g.profile(0).penalty(), 0);
        assert!(!g.can_plan(Plan::Will));
        g.round_start();
        assert_eq!(g.profile(0).penalty(), 2);
    }

    #[test]
    fn a_clinch_pins_quick_attack_and_maneuvers_to_the_grappler() {
        let (mut g, h) = scene();
        g.target = Some(2);
        g.armed = Some(Attack::Strike);
        g.rules.grip = Some(Grip {
            foe: 1,
            holder: 1,
            clinch: true,
        });
        g.activate();
        assert_eq!(g.target, Some(1));
        g.target = Some(2);
        assert_eq!(g.plan_target(), Some(1));
        assert!(g.can_plan(Plan::Single(Attack::Crush)));
        g.act(&h, Action::QuickAttack);
        assert_eq!(g.target, Some(1));
        assert!(g.hero().acted || g.phase != Phase::Player);
    }
    #[test]
    fn a_crippled_fighter_can_ignore_pain_to_attempt_escape() {
        let (mut g, h) = scene();
        g.units[HERO].f.wounds = 6;
        g.rules.grip = Some(Grip {
            foe: 1,
            holder: 1,
            clinch: true,
        });
        g.activate();
        assert_eq!(Attack::Crush.damage_pool(g.profile(HERO), 0), 0);
        assert!(!g.can_plan(Plan::Escape));
        assert!(g.note.contains("Ignore Pain"));
        g.declare(&h, Plan::Pain);
        assert!(g.can_plan(Plan::Escape));
        g.declare(&h, Plan::Escape);
        assert!(g.hero().acted);
        assert_eq!(g.current(), 1);
    }
    #[test]
    fn no_multiple_action_at_difficulty_ten() {
        let (mut g, _) = scene();
        g.units[2].at = [0.; 3];
        assert!(!g.can_plan(Plan::Pair(Defense::Parry(0), Attack::Riposte)));
        assert!(g.can_plan(Plan::Pair(Defense::Parry(0), Attack::Strike)));
        assert!(g.can_plan(Plan::Hail(2)));
        assert!(!g.can_plan(Plan::Hail(3)));
    }

    #[test]
    fn ending_a_tied_turn_without_attacking_does_not_defer_damage_another_round() {
        let (mut g, h) = scene();
        g.order = vec![1, HERO, 2];
        g.turn = 1;
        g.units[1].acted = true;
        g.rules.effects.push(Effect {
            reeled: false,
            follow: false,
            who: 1,
            to: HERO,
            kind: Attack::Strike,
            s: Strike {
                connected: true,
                lost: 1,
                ..Default::default()
            },
        });
        g.end_turn();
        assert_eq!(g.phase, Phase::Resolve);
        g.advance(&h, 2_000);
        assert_eq!(g.hero().f.wounds, 1);
        assert!(g.rules.effects.is_empty());
        g.advance(&h, 2_000);
        assert_eq!(g.current(), 2);
        assert_eq!(g.round, 1);
    }

    #[test]
    fn enemy_defense_costs_one_action_diminishes_and_never_uses_an_empty_pool() {
        let (mut g, _) = scene();
        g.units[2].f.wounds = 2;
        assert_eq!(g.enemy_guard(2, Attack::Shot), Defense::Dodge(0));
        assert!(!g.units[2].acted);
        assert_eq!(g.enemy_defense(2, Attack::Shot), Defense::Dodge(0));
        assert!(g.units[2].acted);
        assert_eq!(g.enemy_defense(2, Attack::Shot), Defense::Dodge(1));
        g.round_start();
        assert!(g.units[2].condition.full_guard.is_none());
        g.units[2].f.wounds = 6;
        assert_eq!(g.enemy_defense(2, Attack::Shot), Defense::None);
        assert!(!g.units[2].acted);
    }

    #[test]
    fn passing_recovers_a_stumble_that_took_the_last_attack_die() {
        let (mut g, h) = scene();
        g.units[HERO].f.wounds = 6;
        g.units[HERO].condition.stumble = true;
        g.units[1].condition.face([40., 0., 0.], [0.; 3]);
        assert_eq!(
            g.attack_profile(Attack::Strike, 1)
                .attack_pool(Attack::Strike),
            0
        );
        g.end_turn();
        assert!(!g.hero().condition.stumble);
        assert_eq!(
            g.attack_profile(Attack::Strike, 1)
                .attack_pool(Attack::Strike),
            1
        );
        g.units[1].f = Kind::Leader.stats();
        g.units[1].f.wounds = g.units[1].f.health() - 1;
        g.units[1].condition.stumble = true;
        g.units[HERO].condition.face([0.; 3], [40., 0., 0.]);
        g.enemy_attack(&h);
        assert!(!g.units[1].condition.stumble);
        assert!(g.pending.is_none());
    }

    #[test]
    fn a_wounded_enemy_attempts_escape_instead_of_crushing_for_zero() {
        let (mut g, h) = scene();
        g.turn = 1;
        g.phase = Phase::Enemy;
        g.units[1].f = Kind::Ahzra.stats();
        g.units[1].f.wounds = 6;
        g.units[HERO].f.wounds = 6;
        g.rules.grip = Some(Grip {
            foe: 1,
            holder: 1,
            clinch: true,
        });
        let old = g.rng;
        g.enemy_attack(&h);
        assert_ne!(g.rng, old);
        assert!(g.pending.is_none());
        assert!(g.units[1].acted);
        assert_eq!(g.hero().f.wounds, 6);
        assert_eq!(g.campaign.willpower, 6);
        g.units[1].f = Kind::Leader.stats();
        g.units[1].f.wounds = g.units[1].f.health() - 1;
        // A trained ghoul can still roll one escape die thanks to Potence.
        g.units[1].f.brawl = 3;
        let f = g.units[1].f;
        assert_eq!(f.pool_for(f.strength_dice() + f.brawl, false), 1);
        g.units[1].f.brawl -= 1;
        g.rules.grip = Some(Grip {
            foe: 1,
            holder: HERO,
            clinch: true,
        });
        let old = g.rng;
        g.enemy_attack(&h);
        assert!(g.rules.grip.is_none());
        assert_eq!(g.rng, old);
    }

    #[test]
    fn zero_dice_do_not_trigger_a_defense_prompt_or_consume_willpower() {
        let (mut g, h) = scene();
        g.turn = 1;
        g.phase = Phase::Enemy;
        g.units[1].f.wounds = 6;
        g.rules.willpower = true;
        let seed = g.rng;
        g.enemy_attack(&h);
        assert_eq!(g.phase, Phase::Resolve);
        assert!(g.pending.is_none());
        assert_eq!(g.rng, seed);
        assert!(g.rules.willpower);
        g.units[HERO].f.armor = 0;
        g.guard = Defense::Block(0);
        g.rules.guard_step = 2;
        assert_eq!(g.player_defense(1, Attack::Strike), Defense::None);
        assert_eq!(g.guard, Defense::None);
    }

    #[test]
    fn called_throw_consumes_the_weapon_and_wounds_only_the_targeted_limb() {
        let (mut g, h) = scene();
        g.campaign.bag.equip(Item::Dagger);
        g.refresh(&h);
        let kind = Attack::called(Delivery::Throw, Location::Hand, false);
        assert!(g.possible(kind, 1));
        let strike = g.offense(1, Attack::Strike, HERO).mods.difficulty;
        let kick = g.offense(1, Attack::Kick, HERO).mods.difficulty;
        g.rules.effects.push(Effect {
            reeled: false,
            follow: false,
            who: HERO,
            to: 1,
            kind,
            s: Strike {
                connected: true,
                lost: 1,
                ..Default::default()
            },
        });
        g.apply_effects(&h);
        assert_eq!(g.campaign.stash[Item::Dagger as usize], 1);
        assert_eq!(g.campaign.bag.count(Item::Dagger), 0);
        assert!(!g.possible(kind, 1));
        assert_eq!(
            g.offense(1, Attack::Strike, HERO).mods.difficulty,
            strike + 2
        );
        assert_eq!(g.offense(1, Attack::Kick, HERO).mods.difficulty, kick);
        g.units[1].condition.mend(1);
        assert_eq!(g.offense(1, Attack::Strike, HERO).mods.difficulty, strike);
        let heart = Attack::called(Delivery::Bow, Location::Heart, false);
        g.rules.effects.push(Effect {
            reeled: false,
            follow: false,
            who: HERO,
            to: 1,
            kind: heart,
            s: Strike {
                connected: true,
                lost: 1,
                ..Default::default()
            },
        });
        g.apply_effects(&h);
        assert_eq!(g.units[1].condition.blinded, 0);
    }

    #[test]
    fn bypass_checks_coverage_and_head_breakage_leaves_spares_and_body_armour() {
        let (mut g, h) = scene();
        g.units[1].f.armor = 2;
        let bypass = |zone| Attack::called(Delivery::Melee, zone, true);
        assert!(g.possible(bypass(Location::Arm), 1));
        assert!(!g.possible(bypass(Location::Leg), 1));
        assert!(!g.possible(bypass(Location::Hand), 1));
        assert!(!g.possible(bypass(Location::Eye), 1));
        g.campaign.bag.add(Item::Helm, 2);
        g.campaign.bag.equip(Item::Helm);
        g.refresh(&h);
        assert!(g.hero().f.helmet);
        for who in [1, 2] {
            g.rules.effects.push(Effect {
                reeled: false,
                follow: false,
                who,
                to: HERO,
                kind: Attack::Head,
                s: Strike {
                    connected: true,
                    broken: true,
                    ..Default::default()
                },
            });
        }
        g.apply_effects(&h);
        assert_eq!(g.campaign.bag.count(Item::Helm), 1);
        assert!(!g.hero().f.helmet);
        assert_eq!(g.hero().f.armor, 2);
        assert!(g.campaign.bag.worn(Item::Cloth));
    }

    #[test]
    fn an_unknown_motion_does_not_abort_combat() {
        let (g, h) = scene();
        assert_eq!(play_cue(&h, g.hero().id, "jump"), None);
        for word in [
            "bow",
            "throw",
            "stake",
            "punch",
            "polethrust",
            "daggerstab",
            "swordslash",
            "parry1h",
            "dodge",
            "deathslow",
            "hurt",
        ] {
            assert!(
                vtm_game::rpg::combat::world::body_key(word).is_some(),
                "{word}"
            );
        }
    }

    #[test]
    fn exploration_clock_cannot_clear_an_encounter_or_grant_recovery() {
        let (mut g, h) = scene();
        g.phase = Phase::Player;
        g.panel = Panel::World;
        g.units[1].at[0] += 20. * METRE;
        g.units[1].engaged = true;
        g.units[HERO].f.wounds = 2;
        g.units[HERO].f.bashing = 1;
        g.campaign.willpower = 2;
        let order = g.order.clone();
        let random = g.rng;
        for phase in [Phase::Player, Phase::React] {
            g.phase = phase;
            assert!(!g.usable(Action::ToggleTurns));
            g.act(&h, Action::ToggleTurns);
            assert!(g.phase == phase && g.units[1].engaged && !g.rules.stepping);
            assert_eq!(g.order, order);
        }
        g.phase = Phase::Explore;
        g.units[1].engaged = false;
        for on in [true, false] {
            g.act(&h, Action::ToggleTurns);
            assert_eq!(g.rules.stepping, on);
            assert_eq!(
                (g.hero().f.wounds, g.hero().f.bashing, g.campaign.willpower),
                (2, 1, 2)
            );
            assert_eq!(g.rng, random);
        }
    }

    #[test]
    fn healing_uses_named_levels_and_consumes_an_elixir() {
        for doubled in [false, true] {
            let (mut g, h) = scene();
            g.phase = Phase::Explore;
            g.campaign.double_health = doubled;
            let n = 1 + u8::from(doubled);
            g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 4 * n);
            g.units[HERO].f.bashing = 1;
            g.act(&h, Action::Item(Item::Elixir));
            assert_eq!(g.hero().f.bashing, 0);
            assert_eq!(g.hero().f.wounds, n);
            assert_eq!(g.campaign.bag.count(Item::Elixir), 3);
            g.units[HERO].f.wounds = 2;
            assert_eq!(
                g.best_heal(),
                Some(if doubled { Item::Minor } else { Item::Elixir })
            );
            g.act(&h, Action::Item(Item::Minor));
            assert_eq!(g.hero().f.wounds, 2 - n);
            assert_eq!(g.campaign.bag.count(Item::Minor), 1);
        }
    }

    #[test]
    fn optional_explosions_apply_to_action_rolls_and_stakes_fill_the_selected_track() {
        let (mut g, h) = scene();
        g.rng = 9;
        g.units[HERO].f.mods.exploding = true;
        let roll = g.wp_roll(1, 6);
        assert_eq!(roll.dice[0], 10);
        assert!(roll.dice.len() > 1);
        g.rng = 9;
        g.units[HERO].f.mods.exploding = false;
        assert_eq!(g.wp_roll(1, 6).dice, [10]);
        g.units[1].f = Kind::Ahzra.stats();
        g.units[1].f.double_health = true;
        g.rules.effects.push(Effect {
            reeled: false,
            follow: false,
            who: HERO,
            to: 1,
            kind: Attack::Stake,
            s: Strike {
                connected: true,
                lost: 3,
                staked: true,
                ..Default::default()
            },
        });
        g.apply_effects(&h);
        assert_eq!(g.units[1].f.wounds, 14);
        assert!(!g.units[1].alive());
    }

    #[test]
    fn movement_while_wounded_costs_dice_until_the_next_initiative() {
        let (mut g, _) = scene();
        let k = Attack::Strike;
        g.units[HERO].f.double_health = true;
        g.units[HERO].f.wounds = 7;
        g.units[HERO].condition.moved = 1.1 * METRE;
        assert_eq!(g.attack_profile(k, 1).mods.attack_penalty, 0);
        g.units[HERO].f.wounds = 8;
        assert_eq!(g.attack_profile(k, 1).mods.attack_penalty, 2);
        assert_eq!(g.attack_profile(k, 1).attack_pool(k), 2);
        g.units[HERO].condition.moved = 4. * METRE;
        assert!(!g.possible(k, 1));
        g.rules.pain = true;
        assert_eq!(g.attack_profile(k, 1).attack_pool(k), 6);
        assert_eq!(g.hero().f.movement(), 7.);
        g.rules.pain = false;
        g.round_start();
        assert_eq!(g.attack_profile(k, 1).mods.attack_penalty, 0);
        assert_eq!(g.hero().condition.last_moved, 4. * METRE);
    }

    #[test]
    fn simultaneous_fatal_hits_resolve_together_before_defeat_or_rewards() {
        let (mut g, h) = scene();
        for (who, to) in [(1, HERO), (HERO, 1)] {
            g.rules.effects.push(Effect {
                reeled: false,
                follow: false,
                who,
                to,
                kind: Attack::Strike,
                s: Strike {
                    connected: true,
                    lost: 7,
                    ..Default::default()
                },
            });
        }
        g.apply_effects(&h);
        g.finish(&h);
        assert!(!g.hero().alive() && !g.units[1].alive());
        assert_eq!(g.phase, Phase::Defeat);
        assert_eq!(g.campaign.total(), 0);
    }

    #[test]
    fn killing_a_grappler_frees_the_companion_who_is_not_in_focus() {
        let (mut g, h) = scene();
        g.turns.push(Default::default());
        g.turns[0].rules.grip = Some(Grip {
            foe: 1,
            holder: 1,
            clinch: true,
        });
        g.units[1].f.wounds = g.units[1].f.health();
        g.phase = Phase::Resolve;
        g.finish(&h);
        assert!(g.turns[0].rules.grip.is_none());
        assert!(g.units[2].engaged);
    }
    #[test]
    fn dropping_a_stack_during_combat_consumes_just_one_available_action() {
        let (mut g, h) = scene();
        g.panel = Panel::Inventory;
        g.request_drop(Item::Arrow);
        g.act(&h, Action::ChangeCount(2));
        g.act(&h, Action::ConfirmSplit);
        assert_eq!(g.campaign.bag.count(Item::Arrow), 13);
        assert_eq!(g.sites.last().unwrap().loot, [(Item::Arrow, 3)]);
        assert!(g.hero().acted);
        g.request_drop(Item::Arrow);
        assert!(g.hud.split.is_none());
        assert_eq!(g.campaign.bag.count(Item::Arrow), 13);
    }

    #[test]
    fn simultaneous_defeats_restore_once_and_revisiting_a_body_gives_no_credit() {
        let (mut g, h) = scene();
        g.campaign.willpower = 3;
        g.campaign.willpower_progress = 2;
        for u in &mut g.units[1..] {
            u.f.wounds = u.f.health();
        }
        g.phase = Phase::Resolve;
        g.finish(&h);
        assert_eq!(
            (g.campaign.willpower, g.campaign.willpower_progress),
            (4, 1)
        );
        assert_eq!(g.checkpoint.willpower, 4);
        assert_eq!(g.checkpoint.willpower_progress, 1);
        g.units[1].engaged = true;
        g.phase = Phase::Resolve;
        g.finish(&h);
        assert_eq!(
            (g.campaign.willpower, g.campaign.willpower_progress),
            (4, 1)
        );
        assert_eq!(
            g.history
                .iter()
                .filter(|s| s.contains("+1 Willpower"))
                .count(),
            1
        );
    }

    #[test]
    fn victory_records_the_defeated_actor_once_before_the_checkpoint() {
        let (mut g, h) = scene();
        g.campaign.floor = 3;
        g.units.truncate(2);
        g.order.truncate(2);
        g.units[1].kind = Kind::Ahzra;
        g.units[1].key = 43;
        g.units[1].f = Kind::Ahzra.stats();
        g.units[1].f.wounds = g.units[1].f.health();
        g.phase = Phase::Resolve;
        g.finish(&h);
        assert_eq!(g.panel, Panel::Victory);
        assert!(g.campaign.done() && g.checkpoint.done());
        assert_eq!(g.checkpoint.level().defeated, [43]);
        assert_eq!(g.checkpoint.total(), 1);
        assert!(g.checkpoint.xp() > 0);
        assert_eq!(g.checkpoint.xp(), g.campaign.xp());
        assert!(g.rules.effects.is_empty() && g.rules.queue.is_empty());
    }

    const FOES: [Kind; 6] = [
        Kind::Rat,
        Kind::Leader,
        Kind::Szlachta,
        Kind::Captain,
        Kind::WarGhoul,
        Kind::Ahzra,
    ];

    #[derive(Debug, PartialEq, Eq)]
    enum Outcome {
        Won,
        Lost,
        BothFell,
        Limit,
    }

    // Two combatants face each other 40 world units apart. Use real initiative,
    // AI, declarations, attacks, follow-ups, healing, wounds and end-of-fight
    // logic. Both policies try to break a clinch or stand up before striking,
    // so they cannot deliberately loop on zero-damage crushes or pass prone.
    // Only skip the renderer and advance each animation to its next event.
    fn duel(
        h: &Handle,
        foe: Kind,
        seed: u64,
        exploding: bool,
        doubled: bool,
        paired: bool,
    ) -> (Outcome, u32) {
        let mut campaign = Campaign::starting(exploding, doubled, Level::Standard);
        if foe == Kind::Ahzra {
            campaign.floor = 3;
        }
        let mut g = Gate::new(seed, campaign, None);
        let mut hero = Unit::new(1, 0, Kind::Christof, [0.; 3], 0);
        let mut enemy = Unit::new(2, 43, foe, [40., 0., 0.], 0);
        hero.f = Gate::equipped_fighter(&g.campaign, 0);
        enemy.assign(Role::ordinary(foe, g.campaign.floor), &g.campaign);
        hero.engaged = true;
        enemy.engaged = true;
        hero.condition.face(hero.at, enemy.at);
        enemy.condition.face(enemy.at, hero.at);
        g.units = vec![hero, enemy];
        g.target = Some(1);
        g.round_start();
        g.activate();
        let pair = Plan::Pair(Defense::Parry(0), Attack::Strike);
        for _ in 0..1_000 {
            let rounds = g.campaign.rounds;
            if rounds > 100 {
                return (Outcome::Limit, rounds - 1);
            }
            if g.give_in(h) {
                continue;
            }
            match g.phase {
                Phase::Explore => {
                    assert!(g.hero().alive() && !g.units[1].alive());
                    assert_eq!(g.campaign.level().defeated, [43]);
                    assert_eq!(g.campaign.level().fights, 1);
                    assert_eq!(g.panel == Panel::Victory, foe == Kind::Ahzra);
                    return (Outcome::Won, rounds);
                }
                Phase::Defeat => {
                    assert!(!g.hero().alive());
                    return (
                        if g.units[1].alive() {
                            Outcome::Lost
                        } else {
                            Outcome::BothFell
                        },
                        rounds,
                    );
                }
                Phase::Enemy | Phase::Ally | Phase::Resolve => g.advance(h, 10_000),
                Phase::Player if g.hero().acted => g.end_turn(),
                Phase::Player if g.can_plan(Plan::Escape) => g.declare(h, Plan::Escape),
                Phase::Player if g.can_plan(Plan::Rise(false)) => g.declare(h, Plan::Rise(false)),
                Phase::React | Phase::Player if paired && g.can_plan(pair) => g.declare(h, pair),
                Phase::React => g.enemy_swing(h),
                Phase::Player => {
                    let attack = g.primary();
                    if g.possible(attack, 1) {
                        g.attack(h, attack);
                    } else {
                        g.end_turn();
                    }
                }
            }
        }
        panic!(
            "Duel stalled against {foe:?}, seed {seed}, {:?}, {}",
            g.phase, g.note
        );
    }

    #[test]
    fn headless_duels_use_the_real_engine_and_end_consistently() {
        let h = Handle(crate::live::Live::new(Default::default()));
        for foe in FOES {
            for doubled in [false, true] {
                let result = duel(&h, foe, 17, true, doubled, true);
                assert_eq!(result, duel(&h, foe, 17, true, doubled, true));
                assert_ne!(result.0, Outcome::Limit, "{foe:?} doubled={doubled}");
            }
        }
    }

    #[test]
    #[ignore = "Reproducible balance report. Run with --ignored --nocapture."]
    fn duel_balance() {
        const RUNS: usize = 256;
        let h = Handle(crate::live::Live::new(Default::default()));
        println!(
            "foe,paired,exploding,double_hp,trials,wins,win_pct,both_fell,timeouts,median_rounds,p90_rounds,mean_rounds,over_30"
        );
        for foe in FOES {
            for paired in [false, true] {
                for doubled in [false, true] {
                    for exploding in [false, true] {
                        let (mut wins, mut both) = (0, 0);
                        let mut lengths = vec![];
                        for n in 1..=RUNS {
                            let seed = (n as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                            let (outcome, rounds) = duel(&h, foe, seed, exploding, doubled, paired);
                            assert_ne!(
                                outcome,
                                Outcome::Limit,
                                "Stalled at 100 rounds. {foe:?} {seed} paired={paired} exploding={exploding} doubled={doubled}"
                            );
                            lengths.push(rounds);
                            wins += usize::from(outcome == Outcome::Won);
                            both += usize::from(outcome == Outcome::BothFell);
                        }
                        lengths.sort_unstable();
                        let count = lengths.len();
                        let mean = f64::from(lengths.iter().sum::<u32>()) / count as f64;
                        let rate = wins as f64 * 100. / RUNS as f64;
                        println!(
                            "{foe:?},{paired},{exploding},{doubled},{RUNS},{wins},{rate:.1},{both},{},{},{},{mean:.5},{}",
                            RUNS - count,
                            lengths[(count - 1) / 2],
                            lengths[(9 * count).div_ceil(10) - 1],
                            lengths.iter().filter(|&&rounds| rounds > 30).count(),
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_tied_throw_takes_the_throwers_weapon() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut c = Campaign::default();
        let mut v = vitae::Vitae::christof(true);
        v.instructed = true;
        c.journey.vitae = Some(v);
        c.journey.story.fealty = 2;
        c.recruit_wilhem();
        c.bag.equip(Item::Dagger);
        let mut g = Gate::new(5, c, None);
        for i in 0..3 {
            let mut u = Unit::new(
                15 + i as i32,
                100 + i,
                if i < 2 { Kind::Christof } else { Kind::Knight },
                [40. * i as f32, 0., 0.],
                0,
            );
            u.engaged = true;
            if i < 2 {
                let c = g.campaign.sheet(i);
                u.person = Some(c.party.lead);
                u.f = Gate::equipped_fighter(&c, 0);
            }
            g.units.push(u);
        }
        g.order = vec![0, 1, 2];
        g.phase = Phase::Player;
        g.rules.effects.push(Effect {
            reeled: false,
            follow: false,
            who: HERO,
            to: 2,
            kind: Attack::called(Delivery::Throw, Location::Body, false),
            s: Strike {
                connected: true,
                lost: 1,
                ..Default::default()
            },
        });
        // This is what activate() does when a companion is tied for the next action.
        g.take_control(1);
        assert!(g.campaign.bag.worn(Item::Halberd));
        g.apply_effects(&h);
        assert!(g.campaign.bag.worn(Item::Halberd));
        assert_eq!(g.campaign.stash[Item::Halberd as usize], 0);
        assert_eq!(g.campaign.stash[Item::Dagger as usize], 1);
    }

    #[test]
    fn a_disarmed_foe_fights_and_defends_with_bare_hands() {
        let (mut g, h) = tied_pair();
        g.map = nav::Map::practice_floor();
        g.units[2].kind = Kind::Knight;
        g.units[2].f = Kind::Knight.stats();
        g.take_control(1);
        let armed = g.profile(2);
        assert!(!armed.weapon.natural());
        assert!(g.possible(Attack::Disarm, 2));
        g.units[2].condition.settled = Some((g.round, Attack::Great));
        g.rules.effects.push(Effect {
            reeled: false,
            follow: false,
            who: HERO,
            to: 2,
            kind: Attack::Disarm,
            s: Strike {
                connected: true,
                disarmed: 0,
                ..Default::default()
            },
        });
        g.apply_effects(&h);
        assert!(
            !g.units[2].condition.disarmed,
            "a failed roll keeps the weapon"
        );
        assert!(g.units[2].condition.settled.is_some());
        g.rules.effects.push(Effect {
            reeled: false,
            follow: false,
            who: HERO,
            to: 2,
            kind: Attack::Disarm,
            s: Strike {
                connected: true,
                disarmed: 1,
                ..Default::default()
            },
        });
        g.apply_effects(&h);
        assert_eq!(
            g.units[2].condition.settled, None,
            "the blow planned with the lost weapon is planned again"
        );
        let bare = g.profile(2);
        assert_eq!(bare.weapon, Weapon::Unarmed);
        assert_eq!(bare.damage, bare.strength);
        assert!(!g.possible(Attack::Disarm, 2), "nothing is left to take");
        assert!(!g.units[HERO].condition.disarmed && !g.units[1].condition.disarmed);
        let saved = serde_json::to_string(&g.units[2].condition).unwrap();
        let back: Condition = serde_json::from_str(&saved).unwrap();
        assert!(back.disarmed);
    }

    #[test]
    fn an_archer_without_its_bow_comes_close_and_punches() {
        let (mut g, _) = tied_pair();
        g.map = nav::Map::practice_floor();
        g.units[2].kind = Kind::Resident(Resident::BoneBow);
        g.units[2].f = g.units[2].kind.opponent(&g.campaign);
        g.units[2].at = [200., 0., 0.];
        g.turn = 2;
        assert_eq!(g.maneuver(), Attack::Shot);
        g.units[2].condition.disarmed = true;
        assert_eq!(g.maneuver(), Attack::Punch);
    }

    #[test]
    fn a_held_foe_is_held_for_the_whole_company() {
        use super::super::{bestiary::Role, instinct::Intent};
        let mut campaign = Campaign::starting(true, false, Default::default());
        campaign.recruit_wilhem();
        let mut g = Gate::new(7, campaign, None);
        for i in 0..2 {
            let sheet = g.campaign.sheet(i);
            let mut u = Unit::new(i as i32 + 1, i, Kind::Christof, [0., 30. * i as f32, 0.], 0);
            u.person = Some(sheet.party.lead);
            u.f = Gate::equipped_fighter(&sheet, 0);
            u.engaged = true;
            g.units.push(u);
        }
        let mut foe = Unit::new(10, 43, Kind::Captain, [40., 0., 0.], 0);
        foe.assign(Role::ordinary(Kind::Captain, 2), &g.campaign);
        foe.engaged = true;
        foe.condition.intent = Intent::Guard;
        foe.condition.face([40., 0., 0.], [0.; 3]);
        g.units.push(foe);
        g.map = nav::Map::practice_floor();
        g.target = Some(2);
        g.round = 1;
        let look = |g: &Gate| {
            (
                g.enemy_guard(2, Attack::Strike),
                g.offense(HERO, Attack::Strike, 2).mods.attack_bonus,
            )
        };
        assert_ne!(look(&g).0, Defense::None, "free, it defends");
        g.rules.grip = Some(Grip {
            foe: 2,
            clinch: false,
            holder: HERO,
        });
        assert_eq!(look(&g), (Defense::None, 2));
        g.take_control(1);
        assert_eq!(look(&g), (Defense::None, 2), "a friend sees the same hold");
    }

    #[test]
    fn the_rat_leaders_remedy_is_named_in_the_log() {
        let (mut g, h) = scene();
        g.units[1].kind = Kind::Leader;
        g.units[1].f.wounds = g.units[1].f.health();
        g.target = Some(2);
        let before = g.campaign.bag.count(Item::Remedy);
        g.phase = Phase::Resolve;
        g.finish(&h);
        assert!(g.campaign.bag.count(Item::Remedy) > before);
        assert!(g.history.iter().any(|l| l.contains(Item::Remedy.name())));
    }

    /// Christof in control, Wilhem and one foe beside him, all in one round.
    fn company() -> (Gate, Handle) {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut c = Campaign::default();
        c.recruit_wilhem();
        let mut g = Gate::new(5, c, None);
        for (i, k) in [Kind::Christof, Kind::Christof, Kind::Szlachta]
            .into_iter()
            .enumerate()
        {
            let mut u = Unit::new((i + 1) as i32, i, k, [40. * i as f32, 0., 0.], 0);
            u.engaged = true;
            u.score = 10 - i as i16;
            u.rating = 7;
            u.person = [Some(Person::Christof), Some(Person::Wilhem), None][i];
            g.units.push(u);
        }
        g.order = vec![0, 1, 2];
        g.phase = Phase::Player;
        g.target = Some(2);
        g.round = 1;
        (g, h)
    }

    /// Walks the hero over open ground, step by step as in a fight.
    fn stroll(g: &mut Gate, h: &Handle, metres: f32) {
        g.map = nav::Map::practice_floor();
        let [x, y, z] = g.hero().at;
        assert!(g.walk_to(h, HERO, [x, y - metres * METRE, z], Goal::Ground));
        while g.walk.is_some() {
            g.walk_tick(h, 100);
        }
        assert!(g.hero().condition.moved > (metres - 0.1) * METRE);
    }

    #[test]
    fn a_delayed_turn_keeps_its_bonus_metres_and_its_halving() {
        for (stride, hobbled) in [(4, false), (0, true), (4, true)] {
            let (mut g, h) = scene();
            let c = &mut g.units[HERO].condition;
            (c.next_stride, c.hobbled) = (stride, hobbled);
            g.activate();
            let budget = g.remaining;
            g.act(&h, Action::WaitFor(1));
            assert_eq!(g.current(), 1);
            g.end_turn();
            assert_eq!((g.current(), g.phase), (HERO, Phase::Player));
            assert_eq!(g.remaining, budget, "{stride} {hobbled}");
            let c = &g.hero().condition;
            assert_eq!((c.next_stride, c.hobbled), (0, false));
        }
    }

    #[test]
    fn a_companion_who_delays_keeps_their_own_bonus_metres() {
        let (mut g, _) = company();
        g.order = vec![1, 0, 2];
        g.units[1].condition.next_stride = 4;
        g.activate();
        assert_eq!(g.campaign.party.lead, Person::Wilhem);
        let budget = g.remaining;
        g.delay_after(1);
        assert_eq!(g.campaign.party.lead, Person::Christof);
        assert_eq!(g.remaining, g.hero().f.movement() * METRE);
        g.end_turn();
        assert_eq!(g.campaign.party.lead, Person::Wilhem);
        assert_eq!(g.remaining, budget);
    }

    #[test]
    fn a_halved_move_still_allows_aiming_and_delaying() {
        let (mut g, _) = scene();
        g.units[HERO].condition.hobbled = true;
        g.activate();
        assert!(g.remaining < g.hero().f.movement() * METRE);
        assert!(g.usable(Action::Delay) && g.usable(Action::Aim));
    }

    #[test]
    fn extra_metres_do_not_count_as_standing_still() {
        let more: [fn(&mut Unit); 2] = [
            |u| u.condition.next_stride = 4,
            |u| u.wild_mut().wolf = true,
        ];
        for more in more {
            let (mut g, h) = scene();
            more(&mut g.units[HERO]);
            g.activate();
            assert!(g.usable(Action::Delay));
            // Paws cannot aim a bow, whether or not they have moved.
            let hands = !g.hero().wolf_form();
            let aims = (g.usable(Action::Aim), g.can_plan(Plan::Aim));
            assert_eq!(aims, (hands, hands));
            stroll(&mut g, &h, 2.);
            assert!(g.remaining >= g.hero().f.movement() * METRE);
            let moved = "You have already moved this turn.";
            // A wolf has no hands to aim with, moved or not.
            let aim = if g.hero().wolf_form() {
                "Leave Wolf Form to use weapons."
            } else {
                moved
            };
            for (a, p, why) in [
                (Action::Delay, Plan::Delay, moved),
                (Action::Aim, Plan::Aim, aim),
            ] {
                assert!(!g.usable(a) && !g.can_plan(p));
                assert_eq!(g.plan_reason(p), why);
                g.note.clear();
                g.act(&h, a);
                assert_eq!((g.current(), g.note.as_str()), (HERO, why));
                assert!(!g.hero().acted && g.aim.is_none());
            }
        }
    }

    #[test]
    fn a_prone_hero_stands_before_aiming_or_delaying() {
        let (mut g, _) = scene();
        g.units[HERO].condition.prone = true;
        g.activate();
        for (a, p) in [(Action::Delay, Plan::Delay), (Action::Aim, Plan::Aim)] {
            assert!(!g.usable(a) && !g.can_plan(p));
            assert_eq!(g.plan_reason(p), "Stand first.");
        }
    }

    #[test]
    fn steps_of_a_free_ambush_do_not_spoil_the_regular_turn() {
        let (mut g, h) = scene();
        g.order = vec![HERO, HERO, 1, 2];
        g.rules.surprise = Some((1, true));
        g.activate();
        stroll(&mut g, &h, 1.);
        g.end_turn();
        assert_eq!((g.turn, g.phase), (1, Phase::Player));
        assert!(g.hero().condition.moved > 0.);
        assert!(g.usable(Action::Delay) && g.usable(Action::Aim));
        stroll(&mut g, &h, 1.);
        assert!(!g.usable(Action::Delay) && !g.usable(Action::Aim));
    }

    #[test]
    fn a_delay_never_refunds_metres_already_walked() {
        let (mut g, h) = scene();
        g.units[HERO].condition.next_stride = 4;
        g.activate();
        stroll(&mut g, &h, 2.);
        g.delay_after(1);
        assert_eq!(g.hero().condition.next_stride, 0);
    }

    #[test]
    fn a_blast_catches_bystanders_without_a_second_roll() {
        let mut hits = 0;
        for seed in 1..=64 {
            let (mut g, h) = scene();
            g.map = nav::Map::practice_floor();
            g.rng = seed;
            // The thrower stands clear of the blast.
            g.units[2].at[0] = 6. * METRE;
            g.units[1].rites_mut().ward = 1;
            g.impact(
                &h,
                Impact {
                    who: 2,
                    to: HERO,
                    kind: Attack::Grenade,
                    defense: Defense::None,
                },
            );
            let blast = &g.rules.effects;
            if !blast[0].s.connected {
                assert_eq!(blast.len(), 1);
                continue;
            }
            hits += 1;
            assert_eq!(blast.len(), 2, "seed {seed}");
            let e = &blast[1];
            assert_eq!((e.who, e.to), (2, 1));
            assert!(e.s.connected && e.s.attack.dice.is_empty());
            assert_eq!(e.s.damage.dice.len(), 5);
            // Nothing was rolled against the ward, so it stays ready.
            assert_eq!(g.units[1].rites().ward, 1);
            let told = serde_json::to_string(&g.feed).unwrap();
            assert!(told.contains("No roll to hit"), "{told}");
        }
        assert!(hits > 0);
    }

    #[test]
    fn a_strafe_keeps_the_opening_it_did_not_use() {
        // The first target carries the dice of the roll. The others get a share.
        for (dice, kept) in [(vec![], 2), (vec![8], 0)] {
            let (mut g, h) = scene();
            g.units[1].condition.powers.opening = 2;
            g.units[1].rites_mut().ward = 2;
            g.units[1].thought_mut().mask = 2;
            g.impact_one(
                &h,
                Impact {
                    who: HERO,
                    to: 1,
                    kind: Gun::Smg.shot(FireMode::Strafe),
                    defense: Defense::None,
                },
                Some(Roll {
                    successes: 1,
                    dice,
                    ..Default::default()
                }),
            );
            let u = &g.units[1];
            assert_eq!(
                (u.condition.powers.opening, u.rites().ward, u.thought().mask),
                (kept, kept, kept)
            );
        }
    }

    #[test]
    fn a_crush_does_not_use_up_a_ward() {
        for (kind, kept) in [(Attack::Crush, 2), (Attack::Strike, 0)] {
            let (mut g, h) = scene();
            g.rules.grip = Some(Grip {
                foe: 1,
                holder: 1,
                clinch: true,
            });
            g.units[HERO].rites_mut().ward = 2;
            g.units[HERO].thought_mut().mask = 2;
            g.impact(
                &h,
                Impact {
                    who: 1,
                    to: HERO,
                    kind,
                    defense: Defense::None,
                },
            );
            let u = g.hero();
            assert_eq!((u.rites().ward, u.thought().mask), (kept, kept), "{kind:?}");
        }
    }

    #[test]
    fn a_waiting_bonus_swing_does_not_cancel_a_declared_riposte() {
        let (mut g, h) = scene();
        // Far enough away not to help the attacker.
        g.units[2].at = [20. * METRE, 0., 0.];
        let swing = Follow {
            attack: Attack::Strike,
            step: 2,
            target: 2,
            fixed: false,
            forecast: None,
            relic: None,
        };
        let riposte = Follow {
            attack: Attack::Riposte,
            ..swing
        };
        let mut parried = false;
        for _ in 0..200 {
            g.rules.queue = [swing, riposte].into();
            g.guard = Defense::Parry(0);
            g.rules.guard_step = 1;
            let blow = Impact {
                who: 1,
                to: HERO,
                kind: Attack::Strike,
                defense: g.guard,
            };
            g.impact_one(&h, blow, None);
            let s = g.rules.effects.pop().unwrap().s;
            parried = s.defense.successes > 0 && s.defense.successes >= s.attack.successes;
            assert_eq!(g.rules.riposte_ok, parried);
            if parried {
                break;
            }
        }
        assert!(parried);
        // The swing keeps its target. The riposte answers the attacker.
        let answer = Follow {
            target: 1,
            ..riposte
        };
        assert_eq!(g.rules.queue, [swing, answer]);
        g.turn = g.order.len();
        g.activate();
        assert_eq!(g.rules.extra.map(|a| a.attack), Some(Attack::Strike));
        g.end_turn();
        assert_eq!(g.rules.extra, Some(answer));
    }

    fn tied_pair() -> (Gate, Handle) {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut c = Campaign::default();
        c.journey.vitae = Some(vitae::Vitae::christof(true));
        c.recruit_wilhem();
        c.bag.equip(Item::Dagger);
        let mut g = Gate::new(5, c, None);
        for (i, k) in [Kind::Christof, Kind::Christof, Kind::Leader]
            .into_iter()
            .enumerate()
        {
            let mut u = Unit::new((i + 1) as i32, i, k, [40. * i as f32, 0., 0.], 0);
            u.engaged = true;
            u.score = 10;
            u.rating = 7;
            g.units.push(u);
        }
        g.units[0].person = Some(Person::Christof);
        g.units[1].person = Some(Person::Wilhem);
        g.order = vec![0, 1, 2];
        g.phase = Phase::Player;
        g.target = Some(2);
        g.round = 1;
        (g, h)
    }

    #[test]
    fn a_grab_held_back_by_a_tie_holds_its_own_victim() {
        let (mut g, h) = tied_pair();
        g.rules.effects.push(Effect {
            reeled: false,
            follow: false,
            who: 2,
            to: HERO,
            kind: Attack::Clinch,
            s: Strike {
                connected: true,
                ..Default::default()
            },
        });
        g.take_control(1);
        g.apply_effects(&h);
        assert!(g.rules.grip.is_none(), "Wilhem was never grabbed");
        assert!(
            g.turns[0].rules.grip.is_some_and(|p| p.foe == 2),
            "Christof is held"
        );
    }

    #[test]
    fn a_members_own_hold_survives_a_tie() {
        let (mut g, h) = tied_pair();
        g.rules.effects.push(Effect {
            reeled: false,
            follow: false,
            who: HERO,
            to: 2,
            kind: Attack::Clinch,
            s: Strike {
                connected: true,
                ..Default::default()
            },
        });
        g.take_control(1);
        g.apply_effects(&h);
        assert!(g.rules.grip.is_none(), "Wilhem holds nobody");
        assert!(
            g.turns[0]
                .rules
                .grip
                .is_some_and(|p| p.foe == 2 && p.holder == HERO)
        );
    }

    fn tied_pair_s() -> (Gate, Handle) {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut c = Campaign::default();
        c.recruit_wilhem();
        let mut g = Gate::new(5, c, None);
        for (i, kind) in [Kind::Christof, Kind::Christof, Kind::Szlachta]
            .into_iter()
            .enumerate()
        {
            let mut u = Unit::new(i as i32 + 1, i, kind, [40. * i as f32, 0., 0.], 0);
            u.engaged = true;
            u.score = 10;
            u.rating = 7;
            if i < 2 {
                u.person = Some(if i == 0 {
                    Person::Christof
                } else {
                    Person::Wilhem
                });
            }
            g.units.push(u);
        }
        g.units[2].score = 5;
        g.order = vec![0, 1, 2];
        g.phase = Phase::Player;
        g.target = Some(2);
        g.round = 1;
        (g, h)
    }
    fn tied_effect(kind: Attack) -> Effect {
        Effect {
            reeled: false,
            follow: false,
            who: HERO,
            to: 2,
            kind,
            s: Strike {
                connected: true,
                ..Default::default()
            },
        }
    }
    #[test]
    fn a_tie_played_to_its_end_takes_only_the_thrown_weapon() {
        let (mut g, h) = tied_pair_s();
        let b = &mut g.campaign.bag;
        if b.count(Item::Dagger) == 0 {
            b.add(Item::Dagger, 1);
        }
        assert!(b.equip(Item::Dagger));
        g.rules.effects.push(tied_effect(Attack::Throw));
        g.finish(&h); // Christof is done. Wilhem acts in the same instant.
        assert_eq!(g.campaign.party.lead, Person::Wilhem);
        g.end_turn();
        g.finish(&h); // The tie is over and the effects land.
        assert!(g.rules.effects.is_empty());
        let bag = |g: &Gate, p: Person| match g.campaign.party.index(p) {
            Some(0) => g.campaign.bag.get(Slot::Main),
            Some(i) => g.campaign.party.others[i - 1].bag.get(Slot::Main),
            None => None,
        };
        assert_eq!(bag(&g, Person::Wilhem), Some(Item::Halberd));
        assert_eq!(bag(&g, Person::Christof), None);
    }
    #[test]
    fn a_spear_in_the_party_slows_foes_whoever_has_the_lead() {
        use Weapon::{Spear, Sword};
        // The foe's score, and how often its note names the spear.
        let roll = |weapons: [Weapon; 3], prepare: fn(&mut Gate)| {
            let (mut g, _) = company();
            for (u, w) in g.units.iter_mut().zip(weapons) {
                u.f.weapon = w;
            }
            prepare(&mut g);
            let score = g.roll_initiative(2).0;
            let note = &g.units[2].condition.initiative;
            (score, note.matches(" - 2 reach").count())
        };
        let (free, _) = roll([Sword; 3], |_| {});
        let slowed = (free - 2, 1);
        assert_eq!(roll([Spear, Sword, Sword], |_| {}), slowed);
        assert_eq!(roll([Sword, Spear, Sword], |_| {}), slowed);
        assert_eq!(roll([Spear, Sword, Sword], |g| g.take_control(1)), slowed);
        assert_eq!(roll([Spear, Spear, Sword], |_| {}), slowed, "once only");
        let fall: fn(&mut Gate) = |g| g.units[1].f.wounds = g.units[1].f.health();
        assert_eq!(roll([Sword, Spear, Sword], fall), (free, 0));
        assert_eq!(roll([Spear, Spear, Spear], |_| {}), (free, 0));
    }

    #[test]
    fn the_forecast_before_a_fight_counts_a_companions_spear() {
        for (weapon, slowed) in [(Weapon::Spear, true), (Weapon::Sword, false)] {
            let (mut g, _) = company();
            g.units[1].f.weapon = weapon;
            g.units[2].engaged = false;
            let lines = g.initiative_hint(2);
            let now = lines.iter().find(|l| l.starts_with("Initiative now"));
            assert_eq!(now.unwrap().ends_with(" - 2 reach"), slowed, "{lines:?}");
        }
    }

    /// Two heroes. The chosen one wears quick mail and holds a sword that is
    /// quick and light on its feet.
    fn swift(i: usize) -> Gate {
        let (mut g, _) = company();
        let bag = g.kit_bag_mut(i);
        *bag = Default::default();
        bag.add(Item::Mail, 1);
        for (item, mark, stones) in [
            (Item::Sword, 5, [Some(Item::Matins), Some(Item::Ford)]),
            (Item::Mail, 6, [Some(Item::Canticle), None]),
        ] {
            bag.pieces.0.push(inventory::Piece {
                stats: [None; 5],
                curse: None,
                slots: 2,
                stones: [stones[0], stones[1], None, None],
                ..inventory::Piece::example(item, mark, Item::Matins)
            });
            assert!(bag.wear_piece(mark));
        }
        g.units[i].f = Gate::equipped_fighter(&g.campaign.sheet(i), 0);
        g
    }

    #[test]
    fn a_wolf_gets_nothing_from_the_sword_it_does_not_hold() {
        for i in [HERO, 1] {
            let [(score, metres), (wolf_score, wolf_metres)] = [false, true].map(|wolf| {
                let mut g = swift(i);
                g.units[i].wild_mut().wolf = wolf;
                let score = g.roll_initiative(i).0;
                let note = &g.units[i].condition.initiative;
                assert!(
                    note.ends_with(if wolf { " +1 gear" } else { " +2 gear" }),
                    "{note}"
                );
                g.order = vec![i, 1 - i, 2];
                g.activate();
                (score, g.remaining / METRE)
            });
            assert_eq!(wolf_score, score - 1);
            assert_eq!(wolf_metres, 2. * (metres - 1.));
        }
    }

    #[test]
    fn running_and_exploring_in_turns_use_the_same_stride() {
        for wolf in [false, true] {
            let h = Handle(crate::live::Live::new(Default::default()));
            let mut g = swift(HERO);
            g.units[HERO].wild_mut().wolf = wolf;
            g.activate();
            let metres = g.remaining;
            g.act(&h, Action::Sprint);
            assert_eq!(g.remaining, 2. * metres);
            g.phase = Phase::Explore;
            g.toggle_turns();
            assert_eq!(g.remaining, metres);
        }
    }

    #[test]
    fn a_crush_does_not_use_up_a_lost_attack_die() {
        let (mut g, h) = scene();
        g.rules.grip = Some(Grip {
            foe: 1,
            holder: HERO,
            clinch: true,
        });
        for (who, to) in [(1, HERO), (HERO, 1)] {
            g.units[who].condition.stumble = true;
            // A crush rolls nothing to hit. The punch after it does.
            for (kind, waits) in [(Attack::Crush, true), (Attack::Punch, false)] {
                let hit = Impact {
                    who,
                    to,
                    kind,
                    defense: Defense::None,
                };
                g.impact_one(&h, hit, None);
                assert_eq!(g.units[who].condition.stumble, waits, "{who} {kind:?}");
            }
        }
    }

    #[test]
    fn the_cursed_blade_drinks_only_from_wounds_it_dealt_itself() {
        // The off-hand dagger parries and answers without the sword.
        for (dagger, drinks) in [(false, true), (true, false)] {
            let drank = (0..100).any(|seed| {
                let (mut g, h) = scene();
                g.campaign.journey.vitae = Some(vitae::Vitae {
                    pool: 1,
                    ..vitae::Vitae::christof(true)
                });
                g.campaign.bag.add(Item::Ainkurn, 1);
                assert!(g.campaign.bag.equip(Item::Ainkurn));
                g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
                g.units[HERO].f.mods.parrying_dagger = dagger;
                g.rng = seed;
                g.rules.effects.push(Effect {
                    reeled: false,
                    follow: false,
                    who: 1,
                    to: HERO,
                    kind: Attack::Strike,
                    s: Strike {
                        connected: true,
                        counter: true,
                        lost: 1,
                        damage_type: vtm_game::rpg::dark_ages::Damage::Lethal,
                        ..Default::default()
                    },
                });
                g.apply_effects(&h);
                g.campaign.journey.vitae.as_ref().unwrap().pool > 1
            });
            assert_eq!(drank, drinks);
        }
    }

    /// A blow that got through, before it is applied.
    fn landed(who: usize, to: usize, kind: Attack, lost: u8) -> Effect {
        Effect {
            reeled: false,
            follow: false,
            who,
            to,
            kind,
            s: Strike {
                connected: true,
                lost,
                damage_type: vtm_game::rpg::dark_ages::Damage::Lethal,
                ..Default::default()
            },
        }
    }

    #[test]
    fn a_boss_who_rises_keeps_no_wound_of_the_blow_that_felled_him() {
        let arm = Attack::Called(Delivery::Melee, Location::Arm, false);
        for kind in [Attack::Limb, Attack::Precise, arm] {
            let (mut g, h) =
                crate::gate::choice::tests::scene(&[Kind::Resident(Resident::Underprince)]);
            let marks = |g: &Gate| {
                let c = &g.units[1].condition;
                c.crippled + c.arm + c.blinded
            };
            let told = |g: &Gate| {
                let lame = |l: &&String| l.contains("suffers a") || l.contains("blinded.");
                g.history.iter().filter(lame).count()
            };
            let health = g.units[1].f.health();
            g.rules.effects.push(landed(HERO, 1, kind, health));
            g.apply_effects(&h);
            assert!(g.units[1].risen(g.round), "{kind:?}");
            assert_eq!((marks(&g), told(&g)), (0, 0), "{kind:?} felled him");
            g.rules.effects.push(landed(HERO, 1, kind, 2));
            g.apply_effects(&h);
            assert_eq!((marks(&g), told(&g)), (0, 0), "{kind:?} cost blood alone");
            g.round += 1;
            g.rules.effects.push(landed(HERO, 1, kind, 2));
            g.apply_effects(&h);
            assert!(marks(&g) > 0 && told(&g) == 1, "{kind:?} stays");
        }
    }

    #[test]
    fn a_stumble_waits_through_every_action_and_ends_with_a_pass() {
        let footing = |g: &Gate| g.history.iter().any(|l| l.contains("regaining footing"));
        for what in ["aim", "prone", "feint", "escape", "pass"] {
            let (mut g, h) = scene();
            g.campaign.willpower = 5;
            g.rules.pain = what != "pass";
            g.units[HERO].f.wounds = 6;
            g.units[HERO].condition.stumble = true;
            g.units[HERO].f.skill = 0;
            g.units[HERO].f.dex = 1;
            assert_eq!(
                g.attack_profile(Attack::Strike, 1)
                    .attack_pool(Attack::Strike),
                0,
                "{what}"
            );
            match what {
                "aim" => g.hold(),
                "prone" => g.declare(&h, Plan::Prone),
                "feint" => g.declare(&h, Plan::Feint),
                "escape" => {
                    g.rules.grip = Some(Grip {
                        foe: 1,
                        holder: 1,
                        clinch: true,
                    });
                    g.declare(&h, Plan::Escape);
                }
                _ => g.end_turn(),
            }
            assert!(g.hero().acted, "{what}: {}", g.note);
            let gone = what == "pass";
            assert_eq!(g.hero().condition.stumble, !gone, "{what}");
            assert_eq!(footing(&g), gone, "{what}");
            // Whoever passes the next turn is steady again.
            (g.turn, g.phase, g.units[HERO].acted) = (0, Phase::Player, false);
            g.end_turn();
            assert!(!g.hero().condition.stumble && footing(&g), "{what}");
        }
    }

    #[test]
    fn a_hold_needs_both_within_reach_when_it_lands() {
        let foe = Resident::Stalker;
        for (who, to) in [(0, 2), (1, 2), (2, 0), (2, 1)] {
            for kind in [Attack::Hold, Attack::Clinch] {
                for (metres, holds) in [(0.8, true), (1.3, true), (3., false), (9., false)] {
                    let (mut g, h) = crate::gate::pack::tests::field(
                        [[0.; 3], [0.; 3]],
                        &[(foe, [metres * METRE, 0., 0.])],
                    );
                    g.rules.effects.push(landed(who, to, kind, 0));
                    g.apply_effects(&h);
                    let hero = who.min(to);
                    let what = format!("{kind:?} of {who} on {to} at {metres} m");
                    assert_eq!(g.rules_of(hero).grip.is_some(), holds, "{what}");
                    let line = format!("{} has already moved away.", g.units[to].name());
                    assert_eq!(g.history.contains(&line), !holds, "{what}");
                    let c = &g.units[who].condition;
                    assert_eq!(c.bite > 0, holds, "{what}");
                    assert_eq!(c.bite_foe.is_some(), holds && who < 2, "{what}");
                }
            }
        }
        // An alligator locks its jaws with an ordinary bite.
        for (metres, holds) in [(0.8, true), (9., false)] {
            let (mut g, h) = crate::gate::pack::tests::field(
                [[0.; 3], [-900., 0., 0.]],
                &[(Resident::Alligator, [metres * METRE, 0., 0.])],
            );
            g.rules.effects.push(landed(2, HERO, Attack::Strike, 1));
            g.apply_effects(&h);
            assert_eq!(g.rules.grip.is_some(), holds, "{metres}");
            let gone = g.history.iter().any(|l| l.contains("already moved away"));
            assert_eq!(gone, !holds, "{metres}");
        }
    }

    #[test]
    fn a_crush_uses_up_nothing_that_waits_for_an_attack_or_a_guard() {
        let (mut g, h) = scene();
        g.rules.grip = Some(Grip {
            foe: 1,
            holder: 1,
            clinch: true,
        });
        g.units[HERO].thought_mut().exposed = true;
        g.units[1].thought_mut().memory = 2;
        g.units[1].hostile_mut().precision = 2;
        for (kind, waits) in [(Attack::Crush, true), (Attack::Punch, false)] {
            let hit = Impact {
                who: 1,
                to: HERO,
                kind,
                defense: Defense::None,
            };
            g.impact_one(&h, hit, None);
            assert_eq!(g.units[HERO].thought().exposed, waits, "{kind:?}");
            assert_eq!(g.units[1].thought().memory == 2, waits, "{kind:?}");
            assert_eq!(g.units[1].hostile().precision == 2, waits, "{kind:?}");
        }
    }
}
