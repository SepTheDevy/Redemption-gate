//! The answer to an incoming attack.
use super::{odds::Threat, *};

const DEFENCES: [Defense; 3] = [Defense::Parry(0), Defense::Dodge(0), Defense::Block(0)];

impl Mind<'_> {
    pub(super) fn answer(&self) -> Input {
        let g = self.g;
        let who = g.current();
        let blow = Threat {
            who,
            kind: g.maneuver(),
            odds: 1.,
        };
        if let Some(p) = self.brace(blow) {
            return p;
        }
        if self.badly_hurt() && self.can_heal() {
            return Input::Act(Action::Heal);
        }
        // Everybody takes what is free.
        if g.guards_free()
            && let Some(d) = self.guard_against(blow, 0)
        {
            return Input::Act(Action::Defend(d));
        }
        if self.t.weighs && !self.chance(Ask::Slip, self.t.slip) {
            return self.weigh_answer(blow);
        }
        let hurt = usize::from(g.hero().f.wound_level() >= 3);
        let full = self.guard_against(blow, 0);
        let idle = !self.has_prey();
        if let Some(d) = full
            && (self.chance(Ask::Guard, self.t.guard[hurt])
                || idle && self.chance(Ask::Spare, self.t.spare))
        {
            return Input::Act(Action::Defend(d));
        }
        if let Some(d) = self.guard_against(blow, 1)
            && self.chance(Ask::Split, self.t.split)
        {
            let k = g.primary();
            let to = self.mark().filter(|&i| g.can_hit(self.h, HERO, i, k));
            if let Some(p) = to.and(self.pair(d, k)) {
                return p;
            }
        }
        Input::Swing
    }

    /// Fortitude soaks a heavy blow. Earth swallows a hero near the end.
    fn brace(&self, t: Threat) -> Option<Input> {
        let g = self.g;
        if !self.chance(Ask::Power, self.t.power) {
            return None;
        }
        let meld = Power::Art(discipline::Art::Meld);
        if self.badly_hurt() && self.fresh(meld) && g.usable(Action::Blood(meld)) {
            return Some(Input::Blood(None, meld));
        }
        let heavy = if self.t.weighs {
            self.harm(t, None) >= 1.5
        } else {
            g.hero().f.wound_level() >= 2
        };
        (heavy
            && self.t.known > 1
            && g.usable(Action::Blood(Power::Fortitude))
            && self.blood() > self.t.reserve)
            .then_some(Input::Blood(None, Power::Fortitude))
    }

    /// The defence this player would pick, zero steps for the whole action.
    pub(super) fn guard_against(&self, t: Threat, step: u8) -> Option<Defense> {
        let legal = DEFENCES
            .into_iter()
            .filter(|&d| self.g.can_guard(d, step))
            .filter_map(|d| Some((d, self.defence(t.who, t.kind, d, step)?)));
        if self.t.focus == Nearest {
            // The first button.
            return legal.map(|(d, _)| d).next();
        }
        legal
            .max_by_key(|&(_, (n, diff))| i32::from(n) * (100 - 10 * i32::from(diff)))
            .map(|(d, _)| d)
    }

    fn pair(&self, d: Defense, k: Attack) -> Option<Input> {
        let p = Plan::Pair(d, k);
        self.g.can_plan(p).then_some(Input::Declare(None, p))
    }

    /// Compare taking the blow, a full defence and a split action.
    fn weigh_answer(&self, t: Threat) -> Input {
        let g = self.g;
        let later = self.threats(g.hero().at, Some(t.who));
        let open = self.exposure(&later, None);
        let mut best = (
            self.prospect() - self.cost(self.harm(t, None) + open),
            Input::Swing,
        );
        let mut offer = |value: f32, input: Input| {
            if value > best.0 {
                best = (value, input);
            }
        };
        if let Some(d) = self.guard_against(t, 0) {
            let shut = self.exposure(&later, Some((d, 0)));
            offer(
                self.shut(self.harm(t, Some((d, 0))) + shut),
                Input::Act(Action::Defend(d)),
            );
        }
        if let Some(d) = self.guard_against(t, 1) {
            // The attack comes at the end of the round, at whoever is near.
            for k in self.kinds() {
                let Some(gain) = self
                    .foes()
                    .into_iter()
                    .filter(|&i| g.target == Some(i) && self.in_reach(i, k))
                    .map(|i| self.gain(i, k, 2))
                    .max_by(f32::total_cmp)
                else {
                    continue;
                };
                if let Some(p) = self.pair(d, k) {
                    let harm = self.harm(t, Some((d, 1))) + open;
                    offer(gain * 0.9 - self.cost(harm), p);
                }
            }
        }
        best.1
    }

    /// The best attack this hero could still make on their own turn.
    fn prospect(&self) -> f32 {
        self.kinds()
            .into_iter()
            .flat_map(|k| self.foes().into_iter().map(move |i| (i, k)))
            .filter(|&(i, k)| self.in_reach(i, k) || !k.ranged() && self.near_enough(i, k))
            .map(|(i, k)| self.gain(i, k, 0))
            .fold(0., f32::max)
    }

    /// Someone to attack this round, without a long look.
    fn has_prey(&self) -> bool {
        let k = self.g.primary();
        self.foes()
            .into_iter()
            .any(|i| self.in_reach(i, k) || self.near_enough(i, k))
    }

    /// Before the hero's own turn the next stride is still whole.
    pub(super) fn near_enough(&self, i: usize, k: Attack) -> bool {
        let g = self.g;
        let step = if g.phase == Phase::Player {
            g.remaining
        } else {
            g.hero().f.movement() * METRE
        };
        !g.hero().condition.prone
            && g.rules.grip.is_none()
            && g.range(i) <= step + k.range(g.hero().attack_weapon()) * METRE
    }
}
