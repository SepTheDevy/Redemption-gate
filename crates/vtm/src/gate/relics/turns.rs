//! The two ways a relic gives a hero more to do in a round: one more strike at
//! its end, and a turn that goes on after its blow. A hero gets one of them
//! at most in a round, and both cost what a second action costs.
use super::*;
use tactics::{Follow, Plan};

/// What a turn that was given back still allows.
const KEPT: &str = "This turn was given back. Attack, defend or end it.";

impl Follow {
    /// The wearer has no say in this strike, neither when nor at whom.
    pub(in crate::gate) fn forced(&self) -> bool {
        self.fixed && self.relic.is_some_and(Item::forces)
    }
}

impl Gate {
    /// The strike a relic promised is due and its owner is in control. False
    /// when it finds nobody to hit. Then it is lost.
    pub(in crate::gate) fn begin_promised(&mut self, a: Follow, by: Item) -> bool {
        self.rules.extra = Some(a);
        self.units[HERO].acted = false;
        self.phase = Phase::Player;
        self.remaining = 0.;
        let others = if a.fixed {
            0..0
        } else {
            self.team()..self.units.len()
        };
        let found = std::iter::once(a.target)
            .chain(others)
            .find(|&i| self.possible(a.attack, i));
        let Some(to) = found else {
            let foe = a.target >= self.team() && self.units[a.target].alive();
            let why = if a.fixed && !foe {
                "Nobody it may hit is within reach.".into()
            } else {
                self.lost_follow_up(a)
            };
            let line = format!("The extra strike is lost. {why}");
            self.relic_log(HERO, by, None, line);
            self.rules.extra = None;
            self.units[HERO].acted = true;
            return false;
        };
        if to >= self.team() {
            self.target = Some(to);
        }
        self.armed = Some(a.attack);
        let name = self.units[to].name();
        self.note = if a.forced() {
            format!("{}   /   It strikes at {name}.", by.rule_name())
        } else {
            let key = self.keys.hint(Bind::Proceed);
            format!(
                "{} against {name}. Click target or press {key}.",
                by.rule_name()
            )
        };
        self.relic_log(HERO, by, Some(to), "One more strike".into());
        true
    }
    /// The companion at whom the wearer now has to strike.
    pub(in crate::gate) fn friend_due(&self) -> Option<usize> {
        self.rules
            .extra
            .filter(|a| a.forced() && (1..self.team()).contains(&a.target))
            .map(|a| a.target)
    }
    /// This forced strike can fall on that companion. `Gate::possible` asks.
    pub(in crate::gate) fn may_hit_friend(&self, kind: Attack, to: usize) -> bool {
        let friend = &self.units[to];
        let f = self.attack_profile(kind, to);
        self.phase == Phase::Player
            && self.rules.extra.is_some_and(|a| a.attack == kind)
            && !self.hero().acted
            && !self.hero().condition.prone
            && self.rules.grip.is_none()
            && friend.alive()
            && !friend.thought().shelter()
            && !friend.wild().ignores(kind, self.profile(HERO))
            && f.attack_pool(kind) > 0
            && self
                .range_cost(HERO, kind, f.weapon, self.range(to) / METRE)
                .is_some()
    }
    /// A forced strike falls by itself as soon as the wearer is ready. When it
    /// cannot fall after all, his turn is over.
    pub(in crate::gate) fn play_forced(&mut self, h: &Handle) {
        let Some(a) = self.rules.extra else { return };
        if a.target >= self.team() {
            self.target = Some(a.target);
        }
        self.attack(h, a.attack);
        if self.pending.is_none() && self.walk.is_none() {
            if let Some(by) = a.relic {
                self.relic_log(HERO, by, None, "The strike finds no way.".into());
            }
            self.end_turn();
        }
    }
    /// A forced strike is waiting to fall.
    pub(in crate::gate) fn compelled(&self) -> bool {
        self.phase == Phase::Player
            && !self.hero().acted
            && self.rules.extra.is_some_and(|a| a.forced())
    }
    /// This is the blow of a relic at a companion.
    pub(in crate::gate) fn on_friend(&self, who: usize, to: usize) -> bool {
        who == HERO && self.friend_due() == Some(to)
    }
    /// A relic never takes the last health level of a companion. `rescued` stays as
    /// it is, because that is the mark of an old gift.
    pub(in crate::gate) fn spare_friend(&self, who: usize, to: usize, s: &mut Strike) {
        if self.on_friend(who, to) {
            let f = self.units[to].f;
            if s.fells(f) {
                let own = s.charm.rescued;
                s.reprieve(f);
                s.charm.rescued = own;
            }
        }
    }

    /// A blow of the hero in control may give his turn back. The turn and the
    /// words of the forecast both ask here. A declared series, an ambush and a
    /// second swing never do.
    pub(in crate::gate) fn may_keep(&self) -> bool {
        let r = &self.rules;
        self.current() == HERO
            && !r.interrupt
            && r.extra.is_none()
            && r.queue.is_empty()
            && r.guards.is_empty()
            && self.guard == Defense::None
            && r.surprise.is_none()
            && self.may_earn(HERO)
    }
    /// The hero has rolled his blow and acted with it. A relic may give the
    /// turn back.
    pub(in crate::gate) fn keep_turn(&mut self, hit: &Impact, s: &Strike) {
        // Shots and blasts at several bodies are one action with many blows.
        let many = hit.kind.strafing() || hit.kind == Attack::Grenade;
        if hit.who != HERO || many || !self.relics_about() || !self.may_keep() {
            return;
        }
        let Some(by) = hooks::PARTS.iter().find_map(|p| p.keeps(self, hit, s)) else {
            return;
        };
        let round = self.round;
        let u = &mut self.units[HERO];
        u.acted = false;
        u.condition.relics.earned = round;
        u.condition.relics.kept = round;
        self.relic_log(HERO, by, None, "The turn goes on".into());
    }
    /// The hero in control is in a turn that was given back.
    pub(in crate::gate) fn goes_on(&self) -> bool {
        self.round > 0
            && self.current() == HERO
            && self.rules.extra.is_none()
            && !self.hero().acted
            && self.hero().condition.relics.kept == self.round
    }
    /// How long a defence taken now holds.
    pub(in crate::gate) fn guard_lasts(&self, d: Defense) -> &'static str {
        if self.goes_on() {
            "This defense applies to one attack."
        } else if self.firm(d) {
            "Later defenses lose one die each, from the fourth on."
        } else {
            "Later defenses lose one die each."
        }
    }
    /// What he does in it is a second action.
    pub(in crate::gate) fn kept_step(&self) -> u8 {
        2 * u8::from(self.goes_on())
    }
    /// Why he cannot use a power in it.
    pub(in crate::gate) fn kept_reason(&self) -> Option<&'static str> {
        self.goes_on().then_some(KEPT)
    }
    /// Why he cannot give this command in it.
    pub(in crate::gate) fn kept_refusal(&self, p: Plan) -> Option<&'static str> {
        self.kept_reason().filter(|_| {
            matches!(
                p,
                Plan::Delay
                    | Plan::Run
                    | Plan::Feint
                    | Plan::Hide
                    | Plan::Hail(_)
                    | Plan::Pair(..)
                    | Plan::Series(_)
                    | Plan::Ready(_)
                    | Plan::Rise(true)
            )
        })
    }
    /// The blow is done and the turn is still his.
    pub(in crate::gate) fn go_on(&mut self) {
        self.phase = Phase::Player;
        self.note = format!(
            "Your turn goes on. The next action counts as a second one. End it with {}.",
            self.keys.hint(Bind::End)
        );
    }
}
