//! A blow before it falls: may it be tried, how far is the walk, what will
//! it do. All numbers come from the functions that roll it later.
use super::aim::{Area, Cost, Harm, Sign};
use super::*;

/// Hardly ever fewer and hardly ever more: one hit in ten lies outside each end.
const TAIL: f32 = 0.1;

impl Harm {
    fn of(wounds: odds::Odds, left: u8) -> Option<Self> {
        let hits: f32 = wounds[1..].iter().sum();
        if hits < 0.001 {
            return None;
        }
        let at = |share: f32| {
            let mut sum = 0.;
            let n = wounds[1..].iter().position(|p| {
                sum += p;
                sum >= share * hits
            });
            (n.unwrap_or(0) as u8 + 1).min(left.max(1))
        };
        Some(Self {
            least: at(TAIL),
            usual: at(0.5),
            most: at(1. - TAIL),
        })
    }
}

impl Gate {
    /// Why this attack cannot be tried at all. The attack itself asks here.
    pub(in crate::gate) fn strike_reason(&self, kind: Attack, to: usize) -> Option<String> {
        if self.possible(kind, to) {
            return None;
        }
        let first = self.keys.hint(Bind::Slot9);
        let Some(u) = self.units.get(to).filter(|_| to >= self.team()) else {
            return Some("You cannot attack your own group.".into());
        };
        let holder = self.rules.grip.filter(|g| !g.clinch && g.holder != HERO);
        let own = self.hero();
        let weapon = own.f.weapon;
        Some(
            if self.oath_blocks(to) {
                "Lily: resist the bond to attack Lucretia."
            } else if kind == Attack::Riposte && self.rules.extra.is_some_and(|a| self.loose(a)) {
                self.riposte_lacks(to)
            } else if self.rules.extra.is_some() {
                "Use this move or end the turn."
            } else if self.rules.grip.is_some_and(|g| g.clinch) {
                "Held in a clinch. Crush the foe or break free."
            } else if self.closer_first(kind, to) {
                return Some(format!(
                    "Wounds and movement leave no attack dice. Ignore Pain or approach first [{first}]."
                ));
            } else if self.spent_by_walking(kind, to) {
                "Wounds and movement leave no attack dice. Try Ignore Pain or end the turn."
            } else if !u.alive() || u.dormant() {
                "They are already down."
            } else if u.unseen() {
                "You cannot see that foe."
            } else if self.phase == Phase::Player && !u.engaged {
                "They take no part in this fight."
            } else if let Some(why) = self.moment_note() {
                return Some(why);
            } else if self.phase == Phase::Player && own.acted {
                return Some(self.spent_note());
            } else if self.sprint {
                "Running leaves no time to attack this turn."
            } else if holder.is_some() {
                "Break free first."
            } else if own.condition.prone && !kind.ranged() {
                "Stand up first."
            } else if own.wild().in_form() && kind.ranged() {
                "Leave Wolf Form to use weapons."
            } else if self.rules.surprise.is_some_and(|(foe, _)| foe != to) {
                "The ambush is meant for another foe."
            } else if kind.ranged()
                && self.equipped_for(kind, to, self.attack_profile(kind, to))
                && (self.range_cost(HERO, kind, weapon, self.range(to) / METRE)).is_none()
            {
                "Too far away for this weapon."
            } else {
                self.lacks(kind, Some(to), self.attack_profile(kind, to))
                    .unwrap_or(tactics::UNAVAILABLE)
            }
            .into(),
        )
    }

    pub(super) fn aim_strike(&mut self, h: &Handle, i: usize, k: Attack) -> Aim {
        let mut aim = Aim::new(Target::Foe(i), Deed::Strike(k));
        aim.toward = Some(k);
        aim.cost = Cost {
            action: true,
            ammo: self.rounds(k),
            ..Default::default()
        };
        if let Some(why) = self.strike_reason(k, i) {
            return aim.no(why);
        }
        if self.hud.world.chain.is_some() && self.phase == Phase::Player {
            return self.aim_link(h, aim, i, k);
        }
        let exploring = self.phase == Phase::Explore;
        let (at, foe) = (self.hero().at, self.units[i].at);
        if exploring && !self.map.sight(h, at, foe) {
            return aim.no("There is no open line to that target.");
        }
        let mut stand = (at, 0.);
        if k != Attack::Crush && !self.can_hit(h, HERO, i, k) {
            if matches!(k, Attack::Bite | Attack::Feed(_)) {
                return aim.no("Contact lost.");
            }
            if k.ranged() {
                return aim.no("Something stands in the line of the shot.");
            }
            if !self.movable() {
                let why = self.walk_reason();
                return aim.no(why);
            }
            aim.walk = self.trail(h, foe, Goal::Strike(i, k));
            let Some(way) = &aim.walk else {
                let why = self.walk_reason();
                return aim.no(why);
            };
            let still = way.points.last().is_none_or(|&b| distance(at, b) < 0.25);
            if let Some(n) = way.held {
                let text = self.in_the_way(n);
                if still {
                    return aim.no(text);
                }
                aim.warn.push(text);
                aim.deed = Deed::Walk;
                aim.cost = Cost::default();
                return aim;
            }
            stand = (way.stand, way.within * METRE);
            if still || !self.strikes_there(h, stand.0, i, k) {
                if still {
                    return aim.no("No way to that foe from here.");
                }
                aim.warn.push("Too far to strike this turn.".into());
                aim.deed = Deed::Walk;
                aim.cost = Cost::default();
                return aim;
            }
            // The rules measure the way in a straight line before the walk and
            // count every step after it. A way around may take the last dice.
            let mut spent = false;
            self.standing_at(stand, |g| spent = g.spent_by_walking(k, i));
            if spent {
                aim.warn
                    .push("Wounds and this walk leave no dice to strike.".into());
                aim.deed = Deed::Walk;
                aim.cost = Cost::default();
                return aim;
            }
        }
        if exploring {
            // The alarm only wakes a foe that somebody can walk to.
            if aim.walk.is_none() && self.movable() && self.trail(h, foe, Goal::Enemy(i)).is_none()
            {
                return aim.no("There is no way to that foe on foot.");
            }
            let talks = self.campaign.journey.scene_waiting(self.units[i].key);
            let what = ["Starts a fight.", "They speak before they fight."];
            aim.warn.push(what[usize::from(talks)].into());
            if humanity::innocent(self.units[i].kind).is_some() {
                let what = "An innocent. Killing them tests Humanity.";
                aim.warn.push(what.into());
            }
        }
        self.facing_from(stand, i, |g| g.weigh_strike(h, &mut aim, i, k));
        aim
    }

    /// Asks something as if the hero had walked there and turned to this foe.
    /// Every blow turns the striker before the guard is chosen, and a foe with
    /// no back to strike at may have no better use for its action.
    pub(super) fn facing_from(&mut self, stand: (Pos, f32), foe: usize, ask: impl FnOnce(&Self)) {
        let (facing, to) = (self.units[HERO].condition.facing, self.units[foe].at);
        self.units[HERO].condition.face(stand.0, to);
        self.standing_at(stand, ask);
        self.units[HERO].condition.facing = facing;
    }
    /// Asks something as if the hero had already walked there.
    pub(super) fn standing_at(&mut self, (at, walked): (Pos, f32), ask: impl FnOnce(&Self)) {
        let old = (
            self.units[HERO].at,
            self.units[HERO].condition.moved,
            self.remaining,
        );
        if walked > 0. {
            self.units[HERO].at = at;
            self.units[HERO].condition.moved += walked;
            self.remaining -= walked;
        }
        ask(self);
        (
            self.units[HERO].at,
            self.units[HERO].condition.moved,
            self.remaining,
        ) = old;
    }

    /// Whether the walk ends where the blow can fall.
    pub(super) fn strikes_there(&mut self, h: &Handle, at: Pos, i: usize, k: Attack) -> bool {
        let mut hit = false;
        self.standing_at((at, f32::MIN_POSITIVE), |g| hit = g.can_hit(h, HERO, i, k));
        hit
    }

    /// Both sides of a blow as they are when it falls, and the guard against
    /// it.
    pub(super) fn meeting(
        &self,
        h: &Handle,
        hit: &Impact,
    ) -> (Fighter, Fighter, Option<odds::Throw>) {
        self.meeting_as(h, hit, self.offense(hit.who, hit.kind, hit.to))
    }
    /// The same with the dice the striker has left at that moment.
    pub(super) fn meeting_as(
        &self,
        h: &Handle,
        hit: &Impact,
        mut f: Fighter,
    ) -> (Fighter, Fighter, Option<odds::Throw>) {
        let (k, defense) = (hit.kind, hit.defense);
        let mut v = self.defending(hit.who, hit.to, defense);
        self.shelter(h, hit, &mut f, &mut v);
        (f, v, odds::Throw::guard(v, defense, k, f))
    }
    /// What else decides over the wounds of a blow: how many share it and
    /// what the victim is.
    pub(super) fn terms(&self, h: &Handle, hit: &Impact) -> odds::Terms {
        let shared = hit.who == HERO && hit.kind.strafing();
        odds::Terms {
            group: if shared {
                self.swung_at(h, hit.to, hit.kind).len()
            } else {
                0
            },
            share: self.past_guard(hit.who, hit.to, hit.kind),
            heart: self.heart_in_place(hit.to),
        }
    }
    /// Everybody a blow of the hero falls on, the one it is aimed at first.
    fn swung_at(&self, h: &Handle, i: usize, k: Attack) -> Vec<usize> {
        let mut all = self.sweep_targets(i, k);
        all.retain(|&n| n == i || self.can_hit(h, HERO, n, k));
        all
    }

    /// A blow of the hero and the guard this foe would choose.
    pub(super) fn blow_at(&self, to: usize, kind: Attack) -> Impact {
        Impact {
            who: HERO,
            to,
            kind,
            defense: self.enemy_guard(to, kind),
        }
    }
    fn weigh_strike(&self, h: &Handle, aim: &mut Aim, i: usize, k: Attack) {
        self.weigh_as(h, aim, i, k, self.offense(HERO, k, i));
    }
    pub(super) fn weigh_as(&self, h: &Handle, aim: &mut Aim, i: usize, k: Attack, f: Fighter) {
        let hit = self.blow_at(i, k);
        let (f, mut v, guard) = self.meeting_as(h, &hit, f);
        aim.cover = k.ranged().then_some((f.mods.cover, v.mods.cover));
        // A foe pays for Endurance only when the blow comes.
        let braced = self.struck(i, k, wonders::Used::default());
        v.mods.active_fortitude |= braced.mods.active_fortitude;
        let on = self.terms(h, &hit);
        let (blow, wounds) = odds::weigh(f, v, k, guard, on);
        aim.chance = Some(blow.hit);
        // A guard that turns everything leaves nothing to promise.
        if on.share > 0. {
            aim.harm = Harm::of(wounds, v.health().saturating_sub(v.wounds));
            aim.kill = Some(blow.kill);
        }
        self.name_reasons(aim, i, k, f, v, guard);
        aim.hits = self.swung_at(h, i, k);
        if k.strafing() {
            aim.area = Some(Area {
                at: self.units[i].at,
                radius: ballistics::SWEEP,
            });
        }
        for &n in aim.hits.iter().filter(|&&n| n < self.team()) {
            aim.warn.push(format!("Hits {} too.", self.units[n].name()));
        }
        if k == Attack::Suppress {
            aim.warn.push("Ends your turn.".into());
        }
        if let Some(note) = self.guard_note(HERO, i, k) {
            aim.warn.push(note.into());
        }
    }

    /// The modifiers `offense` and `defending` have applied, in plain words.
    /// A step of difficulty counts a little more than a die.
    fn name_reasons(
        &self,
        aim: &mut Aim,
        i: usize,
        k: Attack,
        f: Fighter,
        v: Fighter,
        guard: Option<odds::Throw>,
    ) {
        use Sign::*;
        let u = &self.units[i];
        let own = &self.units[HERO].condition;
        let side = if k == Attack::Crush {
            0
        } else {
            self.open_side(HERO, i)
        };
        let far = if k.ranged() && k.fire().is_none() {
            self.range_cost(HERO, k, f.weapon, self.range(i) / METRE)
                .unwrap_or(0)
        } else {
            0
        };
        let share = self.past_guard(HERO, i, k);
        let mut all = [
            (Plus, "Behind", if side == 2 { 4 } else { 0 }),
            (Plus, "From the side", if side == 1 { 2 } else { 0 }),
            (
                Plus,
                "Helpless",
                if self.helpless(i) || u.condition.blinded > 0 {
                    4
                } else {
                    0
                },
            ),
            (Plus, "No defense", if guard.is_none() { 3 } else { 0 }),
            (Plus, "Reckless foe", u8::from(self.furious(i)) * 2),
            (Plus, "Aimed", u8::from(f.mods.kit.aimed) * 3),
            (Plus, "Surprised", u8::from(f.mods.kit.surprise) * 3),
            (Minus, "Defends itself", guard.map_or(0, |g| g.dice)),
            (
                Minus,
                "Behind cover",
                if k.ranged() { v.mods.cover * 3 } else { 0 },
            ),
            (Minus, "Far away", far * 3),
            (
                Minus,
                "Wounded and walking",
                self.walk_penalty(HERO, k, i, self.profile(HERO)) * 2,
            ),
            (Minus, "Own wounds", f.penalty() * 2),
            (Minus, "You are surrounded", f.outnumbered * 3),
            (
                Minus,
                "Shaken",
                u8::from(own.nerve.mood == nerve::Mood::Shaken) * 2,
            ),
            (
                Minus,
                "Hurt arm or leg",
                u8::from(own.arm > 0 || own.crippled > 0) * 3,
            ),
            (Minus, "Boss guard", if share < 1. { 5 } else { 0 }),
        ];
        all.sort_by_key(|&(_, _, n)| std::cmp::Reverse(n));
        aim.why = all
            .into_iter()
            .filter(|r| r.2 > 0)
            .take(4)
            .map(|(sign, text, _)| (sign, text))
            .collect();
    }

    /// What leaves the bag or the magazine, as the magazine itself counts it.
    pub(in crate::gate) fn rounds(&self, k: Attack) -> u8 {
        match k {
            Attack::Suppress => 3,
            Attack::Water | Attack::Stake => 1,
            k if k.bow() => 1,
            k => k
                .fire()
                .and_then(|s| self.campaign.bag.load(s.gun).cost(s))
                .unwrap_or(0),
        }
    }
}
