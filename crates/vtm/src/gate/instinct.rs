//! Enemy decisions in the Silver Mines. One choice per initiative, without
//! consuming the combat dice stream. A tactic is not another kind of action.
use super::*;
use choice::{Act, Ask, Pick, Why};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum Intent {
    #[default]
    Press,
    Circle,
    Guard,
    Mend,
    Earth,
    /// Stand in a doorway and let nobody past.
    Hold,
    /// Out of the fight, by running or by giving up.
    Flee,
}

impl Unit {
    pub(super) fn can_mend(&self) -> bool {
        self.blood > 0
            && self.f.wound_level() >= 3
            && self.f.wounds > self.f.aggravated
            && !self.elder()
    }
}

impl Gate {
    pub(super) fn bound(&self, who: usize) -> bool {
        self.grips().any(|g| g.foe == who)
    }

    /// The near fighter takes the opening. The rest make space at the edge
    /// of reach, or defend where they stand if the tunnel is too narrow.
    /// Guarding doesn't confer immunity and costs the entire regular action.
    pub(super) fn plan_pack(&mut self) {
        use Intent::*;
        self.forget_answers();
        let mut pack: Vec<_> = self
            .order
            .iter()
            .copied()
            .filter(|&i| i >= self.team() && !self.units[i].acted)
            .collect();
        self.test_nerve(&pack);
        // Keep initiative order inside a group. Prefer the one already in
        // contact, then a fresh fighter over a wounded or feeding companion.
        pack.sort_by_key(|&i| {
            let u = &self.units[i];
            (
                !self.bound(i),
                self.range(i) > self.reach(i),
                u.can_mend(),
                u.condition.nerve.mood >= nerve::Mood::Shaken,
                self.round == 1 && u.role == Role::Feeder,
                u.f.wound_level() >= 2,
                self.round > 1 && u.condition.intent == Intent::Press,
            )
        });
        let orders = self.make_plan(&pack);
        // Whoever attacks as part of the plan counts from the start.
        let mut leading = orders.attackers();
        for i in pack.iter().copied() {
            let u = &self.units[i];
            let contact = self.range(i) <= self.reach(i);
            let can_press = self
                .offense(i, Attack::Strike, HERO)
                .attack_pool(Attack::Strike)
                > 0;
            // A second early attacker only commits from an actual opening.
            let opening = self.hero().condition.prone
                || self.hero().condition.flank(u.at, self.hero().at) > 0;
            let mut post = None;
            // The tactic, then whatever the same check ruled out.
            let options = if let Some(way) = self.giving_way(i) {
                vec![(Flee, way.why()), (Press, Why::Second)]
            } else if self.bound(i) {
                vec![(Press, Why::Held)]
            } else if u.wild().rage > 0 {
                vec![(Press, Why::Frenzied)]
            } else if u.kind == Kind::Ahzra && !self.rests(i) {
                vec![(Press, Why::Boss)]
            } else if u.condition.prone {
                vec![(Press, Why::Prone)]
            } else if u
                .condition
                .boss
                .portent
                .is_some_and(|p| p.omen == boss::Omen::Sentinel)
            {
                // While the ward turns incoming blows, use the normal
                // action to attack or cast. Earth can wait until exposed.
                vec![(Press, Why::Boss), (Earth, Why::Second)]
            } else if u.earth_dice().is_some() && u.blood > 0 && !u.condition.invoked {
                vec![(Earth, Why::Earth)]
            } else if u.can_mend() {
                vec![(Mend, Why::Mends)]
            } else if !can_press {
                // Let the normal zero-dice path discharge a stumble.
                if u.condition.stumble {
                    vec![(Press, Why::Footing)]
                } else {
                    vec![(Guard, Why::Helpless), (Press, Why::NoDice)]
                }
            } else if self.rests(i) {
                vec![(Circle, Why::Breather), (Press, Why::Second)]
            } else if let Some(p) = orders.part(i) {
                post = p.post;
                p.options()
            } else if let Some(own) = self.custom(i, leading, contact) {
                if own.0 == Press {
                    vec![own]
                } else {
                    vec![own, (Press, Why::Second)]
                }
            } else if matches!(
                u.kind,
                Kind::Resident(
                    Resident::TeutonHammer | Resident::TeutonSword | Resident::TeutonMace
                )
            ) && (u.f.wound_level() >= 2 || leading > 0 && self.round == 1)
                && u.condition.intent != Guard
                && !u.condition.just_stood(self.round)
                && !opening
            {
                let hurt = u.f.wound_level() >= 2;
                let why = if hurt { Why::Hurt } else { Why::Led };
                vec![(Guard, Why::Veteran), (Press, why)]
            } else if leading == 0 {
                vec![(Press, Why::Leads)]
            } else if self.round == 1 && u.role == Role::Feeder {
                vec![(Guard, Why::Feeding), (Press, Why::Led)]
            } else if let Some(wait) = self.hangs_back(i, leading, contact, opening) {
                let mut still = if u.f.wound_level() >= 3 {
                    Some(Why::BadlyHurt)
                } else if u.condition.crippled > 0 {
                    Some(Why::Lame)
                } else {
                    None
                };
                let circled = !contact && u.condition.intent == Circle;
                if still.is_none() && !contact {
                    post = self.takes_post(i);
                }
                if still.is_none() && post.is_none() && circled {
                    still = Some(Why::HeldOff);
                }
                match (still, post) {
                    (Some(why), _) => vec![(Guard, why), (Press, wait), (Circle, why)],
                    (None, Some(p)) => {
                        let why = if p.exit { Why::Exit } else { Why::Doorway };
                        vec![(Hold, why), (Press, wait), (Circle, Why::Second)]
                    }
                    (None, None) => vec![(Circle, Why::Space), (Press, wait)],
                }
            } else {
                let why = if opening { Why::Opening } else { Why::InReach };
                vec![(Press, why)]
            };
            let intent = options[0].0;
            // One that has to get up first leaves the attack to the others.
            let down = self.units[i].condition.prone && !self.bound(i) && self.finds_its_feet(i);
            if intent == Press && can_press && !down && orders.part(i).is_none() {
                leading += 1;
            }
            self.units[i].condition.intent = intent;
            self.units[i].condition.post = post;
            self.give_duty(i, &orders);
            self.units[i].condition.whim = self.wits.index(1000) as u16;
            self.chose(i, Ask::Stance, choice::options(Pick::Stance, options));
        }
        self.heed_rivals(&pack);
        self.reserve(&pack);
        self.announce();
        self.tell_weakness();
        self.tear_shadows();
    }

    /// Why a fighter leaves the attack to those already pressing it, if so.
    fn hangs_back(&self, i: usize, leading: usize, contact: bool, opening: bool) -> Option<Why> {
        let wounds = self.units[i].f.wound_level();
        // Half the company has an attacker each before the others need an
        // opening.
        let heroes = (0..self.team()).filter(|&t| self.units[t].alive()).count();
        let (level, first) = (self.level(), self.first_steps());
        if leading < level.front(heroes) && !first {
            return (wounds >= 3).then_some(Why::BadlyHurt);
        }
        let most = self.crowd();
        if leading >= if first { most.min(2) } else { most } {
            return Some(Why::Crowded);
        }
        if self.wary() {
            return if self.round == 1 {
                Some(Why::Early)
            } else if !opening {
                Some(Why::NoOpening)
            } else {
                (wounds >= 2).then_some(Why::Hurt)
            };
        }
        if wounds >= 3 {
            return Some(Why::BadlyHurt);
        }
        (!opening && (!contact || self.round == 1)).then_some(Why::NoOpening)
    }

    /// Do they feel their way into a fight here? Story enemies always do, and
    /// ruthless ones only where the player still learns to walk.
    fn wary(&self) -> bool {
        match self.level() {
            Level::Story => true,
            Level::Standard => self.campaign.floor == 1,
            Level::Ruthless => self.first_steps(),
        }
    }

    /// Did it hurt somebody or use a power last round, on a level where that
    /// earns the heroes a moment? A hero without friends gets that moment from
    /// all of them. What a boss has announced still comes.
    pub(super) fn rests(&self, i: usize) -> bool {
        let fresh = |u: &Unit| {
            let landed = u.condition.landed;
            landed > 0 && landed + 1 == self.round
        };
        self.level().rests()
            && self.units[i].condition.boss.portent.is_none()
            && (fresh(&self.units[i]) || self.alone() && self.units.iter().any(fresh))
    }

    /// Remembers a round in which it hurt a hero or used a power.
    pub(super) fn lands(&mut self, i: usize) {
        if self.level().rests() {
            self.units[i].condition.landed = self.round;
        }
    }

    /// Reinforcements do not get to rewrite a decision already visible in
    /// the initiative strip, even if a faster ally has since been killed.
    pub(super) fn join_pack(&mut self, i: usize) {
        let closing = self.order.iter().copied().any(|j| {
            let u = &self.units[j];
            j >= self.team()
                && u.alive()
                && u.condition.intent == Intent::Press
                && (!u.condition.prone || self.bound(j) || !self.finds_its_feet(j))
        });
        let options = if self.bound(i) {
            vec![(Intent::Press, Why::Held)]
        } else if !closing {
            vec![(Intent::Press, Why::Leads)]
        } else if !self.wary() {
            vec![(Intent::Press, Why::Joins)]
        } else {
            vec![(Intent::Circle, Why::Space), (Intent::Press, Why::Led)]
        };
        self.units[i].condition.intent = options[0].0;
        self.units[i].condition.whim = self.wits.index(1000) as u16;
        self.chose(i, Ask::Stance, choice::options(Pick::Stance, options));
    }

    /// DA20 pp. 340, 400. Reflexive, limited to a point per turn for a
    /// ghoul. The choice to defend while mending is a tactic. No free attack.
    pub(super) fn spend_blood(&mut self, who: usize) -> bool {
        let u = &mut self.units[who];
        if !u.can_mend() {
            return false;
        }
        u.blood -= 1;
        u.hostile_mut().paid = true;
        let n = u.f.boxes(1).min(u.f.wounds - u.f.aggravated);
        u.f.heal(n);
        u.condition.mend(n);
        self.log(format!(
            "{} spends blood to recover {n} health.",
            self.units[who].name()
        ));
        true
    }

    /// Called only after suppressive fire has resolved. A second entry
    /// following an interrupt must never spend blood twice.
    pub(super) fn enemy_choice(&mut self, h: &Handle) -> bool {
        let who = self.current();
        self.units[who].condition.powers.faded = false;
        let sway = self.sway(who);
        if self.influenced(h, who) {
            self.turned(who, Act::Swayed, sway);
            return true;
        }
        if self.rise(h, who) {
            return true;
        }
        if self.give_way(h, who) {
            return true;
        }
        if self.units[who].wild().rage > 0 {
            self.drop_plan(who, Why::Frenzied);
            return false;
        }
        if self.units[who].wild().pacified > 0 {
            self.drop_plan(who, Why::Silenced);
            return false;
        }
        if self.units[who].condition.powers.late {
            return false;
        }
        if self.boss_turn(h, who) {
            return true;
        }
        // Challenged. No trick and no rest comes before the blow.
        if self.answering(who) {
            return false;
        }
        if self.try_vanish(who) {
            self.turned(who, Act::Vanish, Why::Hurt);
            return true;
        }
        if self.slip_off(h, who) {
            return true;
        }
        let intent = self.units[who].condition.intent;
        if intent == Intent::Earth
            && !self.bound(who)
            && !self.units[who].condition.prone
            && !self.units[who].hostile().paid
            && !self.units[who].hostile().cast
            && self.invoke_earth(who)
        {
            self.units[who].hostile_mut().paid = true;
            self.turned(who, Act::Earth, Why::Earth);
            return true;
        }
        if self.job(who) == Some(pack::Job::Retreat) && !self.bound(who) {
            self.retreat(h, who);
            return true;
        }
        if !self.rests(who) && self.makes_room(h, who) {
            return true;
        }
        if intent != Intent::Mend && !self.rests(who) && self.enemy_disciplines(h, who) {
            self.lands(who);
            self.turned(who, Act::Cast, Why::Ready);
            return true;
        }
        let healed = (self.units[who].kind == Kind::Ahzra || intent == Intent::Mend)
            && !self.units[who].hostile().paid
            && self.spend_blood(who);
        if healed && intent != Intent::Mend {
            let mend = Pick::Stance(Intent::Mend).why(Why::Mends);
            self.chose(who, Ask::Power, vec![mend]);
        }
        if intent == Intent::Press || self.bound(who) || self.units[who].condition.prone {
            return false;
        }
        if intent == Intent::Hold {
            return self.keep_post(h, who);
        }
        // The front line strikes whoever walks up to it.
        if self
            .duty(who)
            .is_some_and(|d| d.planned && d.job == pack::Job::Wait)
            && self.hero_near(h, who)
        {
            return false;
        }
        if intent == Intent::Circle && self.can_shoot(who) && self.reposition(h, who) {
            return true;
        }
        if intent == Intent::Circle
            && let Some(place) = self.circle_point(h, who)
            && self.walk_to(h, who, place, Goal::Circle)
        {
            self.message(format!("{} circles.", self.units[who].name()));
            self.turned(who, Act::Circle, Why::Space);
            return true;
        }
        let why = match intent {
            Intent::Circle if self.under_aim(self.units[who].at) => Why::Aimed,
            Intent::Circle => Why::NoWay,
            Intent::Mend if healed => Why::Mends,
            Intent::Mend | Intent::Earth if self.units[who].blood == 0 => Why::NoBlood,
            Intent::Mend | Intent::Earth if self.units[who].hostile().paid => Why::Paid,
            Intent::Earth => Why::Paid,
            _ => Why::Stance,
        };
        self.take_guard(h, why);
        true
    }

    /// The enemy goes for its target whatever it meant to do this round. The
    /// markers keep showing the plan.
    pub(super) fn drop_plan(&mut self, who: usize, why: Why) {
        let u = &self.units[who];
        let plan = u.condition.intent;
        if plan != Intent::Press && !u.condition.powers.late {
            let plan = Pick::Stance(plan).why(Why::Second);
            let press = Pick::Stance(Intent::Press).why(why);
            self.chose(who, Ask::Stance, vec![press, plan]);
        }
    }

    /// What would take this enemy's own turn away, if anything does.
    fn sway(&self, who: usize) -> Why {
        use discipline::Art::{Charm, Summon};
        let u = &self.units[who];
        let magic = &u.condition.powers.magic;
        if u.wild().obey {
            Why::Obeys
        } else if magic
            .influence
            .is_some_and(|v| matches!(v.art, Charm | Summon) || v.strength >= 3)
        {
            Why::Charmed
        } else {
            Why::Awed
        }
    }

    // Repositioning is a commitment. Leave a window to strike instead of
    // granting a free full defense at the end of the move.
    pub(super) fn finish_circle(&mut self, h: &Handle) {
        self.face_hero(h);
        self.pass_enemy();
    }

    fn face_hero(&mut self, h: &Handle) {
        let who = self.current();
        let (at, foe) = (self.units[who].at, self.hero().at);
        let u = &mut self.units[who];
        u.condition.face(at, foe);
        CombatWorld::face(h, u.id, foe);
    }

    pub(super) fn take_guard(&mut self, h: &Handle, why: Why) {
        self.face_hero(h);
        let who = self.current();
        // Out of dice. Blood is the only way back into the fight.
        let healed = self.units[who].f.defense_pool(Defense::Dodge(0)) == 0
            && !self.units[who].hostile().paid
            && self.spend_blood(who);
        let u = &mut self.units[who];
        if u.f.defense_pool(Defense::Dodge(0)) > 0 {
            u.condition.full_guard = Some(Defense::Dodge(0));
            self.message(format!("{} guards.", self.units[who].name()));
            self.turned(who, Act::Guard, why);
        } else if self.fall_back(h, who, Why::Helpless) {
            return;
        } else if healed {
            self.turned(who, Act::Guard, Why::Mends);
        } else {
            self.message(format!("{} has no defense dice.", self.units[who].name()));
            self.fell_short(who, Act::Idle, Why::NoGuard, Why::NoGuard);
        }
        self.pass_enemy();
        self.timer = pace::GUARD;
    }

    /// Pick one clear lateral step, outside claw reach and within sword
    /// reach. Verify the actual routed path before starting any animation.
    pub(super) fn circle_point(&self, h: &Handle, who: usize) -> Option<Pos> {
        if self.map.faces.is_empty() || self.remaining < 0.5 * METRE || self.walk_price(who) > 0. {
            return None;
        }
        let centre = self.hero().at;
        let from = self.units[who].at;
        let (eyes, height) = (self.hero().kind.height(), self.units[who].kind.height());
        let tree = self.map.tree(from);
        let angle = (from[1] - centre[1]).atan2(from[0] - centre[0]);
        let side = if self.units[who].key.is_multiple_of(2) {
            1.
        } else {
            -1.
        };
        for arc in [0.7, -0.7, 1.15, -1.15, 0.38, -0.38] {
            let (s, c) = (angle + side * arc).sin_cos();
            let raw = [
                centre[0] + c * 1.65 * METRE,
                centre[1] + s * 1.65 * METRE,
                centre[2],
            ];
            let (_, p) = self.map.locate(raw);
            if distance(p, raw) > 0.28 * METRE
                || distance(p, from) < 0.45 * METRE
                || self
                    .units
                    .iter()
                    .enumerate()
                    .any(|(i, a)| i != who && a.alive() && distance(p, a.at) < 51.)
                || !self.map.sight(h, p, centre)
                || self.under_aim(p)
                    && distance(from, centre) - distance(p, centre) >= METRE
                    && self.obstructions(h, centre, eyes, p, height) == 0
            {
                continue;
            }
            let Some(route) = self.map.route(&tree, from, p) else {
                continue;
            };
            let length = nav::length(from, &route);
            if length > self.remaining || length > distance(from, p) + METRE {
                continue;
            }
            if self.clear_way(who, from, &route) {
                return Some(p);
            }
        }
        None
    }

    /// Never run straight through Christof or an ally to get there.
    pub(super) fn clear_way(&self, who: usize, from: Pos, route: &[Pos]) -> bool {
        let mut last = from;
        route.iter().all(|&end| {
            let steps = (distance(last, end) / 15.).ceil().max(1.) as u32;
            let good = (1..=steps).all(|n| {
                let step = nav::mix(last, end, n as f32 / steps as f32);
                self.units.iter().enumerate().all(|(i, a)| {
                    i == who
                        || !a.alive()
                        || distance(step, a.at) >= 38.0_f32.min(distance(from, a.at))
                })
            });
            last = end;
            good
        })
    }

    /// Whether the coming turn goes into standing up or steadying itself.
    pub(super) fn finds_its_feet(&self, who: usize) -> bool {
        let c = &self.units[who].condition;
        if c.prone {
            return !self.can_shoot(who);
        }
        let strike = Attack::Strike;
        c.stumble && self.offense(who, strike, HERO).attack_pool(strike) == 0
    }

    /// Back on its feet, as its whole turn. It costs a foe what it costs a
    /// hero: no roll and no step. A loaded gun shoots from the ground instead.
    pub(super) fn rise(&mut self, h: &Handle, who: usize) -> bool {
        if !self.units[who].condition.prone || self.bound(who) {
            return false;
        }
        let shot = self.maneuver();
        if shot.ranged() && self.can_hit(h, who, HERO, shot) {
            return false;
        }
        let c = &mut self.units[who].condition;
        c.prone = false;
        c.stood = self.round;
        self.message(format!(
            "{} gets back up. That was its action.",
            self.units[who].name()
        ));
        self.turned(who, Act::Rise, Why::Prone);
        self.pass_enemy();
        self.timer = pace::GUARD;
        true
    }

    /// With nothing left to strike or defend with, get out of reach.
    pub(super) fn fall_back(&mut self, h: &Handle, who: usize, why: Why) -> bool {
        let Some(place) = self.retreat_point(h, who) else {
            return false;
        };
        if !self.walk_to(h, who, place, Goal::Circle) {
            return false;
        }
        self.message(format!("{} falls back.", self.units[who].name()));
        self.turned(who, Act::Retreat, why);
        true
    }

    /// Get farther from every blade. An outnumbered fighter tries to
    /// fall in behind a companion. The same half-stride keeps a retreat
    /// short enough that whoever gives chase catches up.
    pub(super) fn retreat_point(&self, h: &Handle, who: usize) -> Option<Pos> {
        if self.map.faces.is_empty() || self.remaining < 0.2 * METRE || self.bound(who) {
            return None;
        }
        let from = self.units[who].at;
        let room = |p: Pos| self.nearest_hero(p);
        let tree = self.map.tree(from);
        let stride = self.stride();
        let safe = room(from) + 0.15 * METRE;
        let allies: Vec<_> = if self.under_pressure(who) {
            self.standing()
                .filter(|&j| {
                    let u = &self.units[j];
                    j != who
                        && u.faction() == self.units[who].faction()
                        && !u.condition.grounded(self.round)
                        && !self.bound(j)
                        && !u.unseen()
                        && u.condition.nerve.broke.is_none()
                        && distance(from, u.at) < stride + 2. * METRE
                        && self.map.sight(h, from, u.at)
                })
                .map(|j| self.units[j].at)
                .collect()
        } else {
            Vec::new()
        };
        let (mut best, mut most) = (None, safe);
        for n in 0..48 {
            let (s, c) = ((n / 3) as f32 * std::f32::consts::TAU / 16.).sin_cos();
            let far = stride * [0.95, 0.6, 0.3][n % 3];
            let raw = [from[0] + c * far, from[1] + s * far, from[2]];
            let (_, p) = self.map.locate(raw);
            let space = room(p);
            if space <= safe
                || self
                    .units
                    .iter()
                    .enumerate()
                    .any(|(i, a)| i != who && a.alive() && distance(p, a.at) < 51.)
            {
                continue;
            }
            let covered = allies.iter().any(|&a| {
                distance(p, a) < 2. * METRE && room(a) < space && self.map.sight(h, p, a)
            });
            let worth = space + if covered { METRE } else { 0. };
            if worth <= most {
                continue;
            }
            let Some(route) = self.map.route(&tree, from, p) else {
                continue;
            };
            if nav::length(from, &route) > self.remaining
                || !self.map.sight(h, from, p)
                || !self.map.sight(h, p, from)
                || !self.clear_way(who, from, &route)
            {
                continue;
            }
            most = worth;
            best = Some(p);
        }
        best
    }
}
