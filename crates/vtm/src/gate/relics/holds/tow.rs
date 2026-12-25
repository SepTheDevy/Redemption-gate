//! Gallows grip: walking with a foe in the hold, and what waits for it there.
use super::*;
use vtm_game::rpg::dark_ages::Damage;

/// How far the grip drags a foe in one turn.
const TOW: f32 = 3. * METRE;
/// How finely the way is felt out.
const FEEL: f32 = 0.25 * METRE;
/// Where the foe goes when there is no room in a straight line from its holder:
/// so many degrees to one side.
const SWING: [f32; 7] = [0., 15., -15., 30., -30., 45., -45.];

/// The foe that comes along on a walk.
pub(in crate::gate) struct Tow {
    foe: usize,
    /// What the walker had walked in this turn when he set out.
    from: f32,
    /// How far he has gone, and the cell and the place of the foe by then.
    way: Vec<(f32, usize, Pos)>,
}

impl Gate {
    /// The foe this hero can drag along. Nobody drags what a second hero holds
    /// as well.
    pub(in crate::gate) fn drags(&self, i: usize) -> Option<usize> {
        let foe = self.holding(i).filter(|_| self.relic(i, Item::Gallows))?;
        let other = (0..self.team()).any(|k| k != i && self.holding(k) == Some(foe));
        (!other).then_some(foe)
    }
    /// With a foe in tow the hero in control walks no further than this.
    pub(in crate::gate) fn leash(&mut self) {
        if self.phase == Phase::Player && self.drags(HERO).is_some() {
            self.remaining = self.remaining.min(TOW);
        }
    }

    /// The way as far as both have room on it, and the foe that comes along.
    pub(in crate::gate) fn tow(
        &self,
        h: &Handle,
        who: usize,
        route: Vec<Pos>,
    ) -> (Vec<Pos>, Option<Tow>) {
        let dragged = self
            .drags(HERO)
            .filter(|_| who == HERO && self.phase == Phase::Player);
        let Some(foe) = dragged else {
            return (route, None);
        };
        let (start, body) = (self.hero().at, &self.units[foe]);
        let rod = (body.at[0] - start[0]).hypot(body.at[1] - start[1]);
        let whole = nav::length(start, &route);
        let far = whole.min(self.remaining.min(TOW));
        let mut way = vec![(0., body.cell, body.at)];
        let (mut last, mut feet) = (start, body.at);
        for n in 1..=(far / FEEL).ceil() as usize {
            let gone = (n as f32 * FEEL).min(far);
            let next = nav::along(start, &route, gone);
            let Some((cell, at)) = self.comes_along(h, foe, (last, next), (feet, rod)) else {
                break;
            };
            way.push((gone, cell, at));
            (last, feet) = (next, at);
        }
        let done = way.last().map_or(0., |w| w.0);
        let route = if done >= whole {
            route
        } else if done > 0. {
            nav::part(start, &route, done)
        } else {
            Vec::new()
        };
        let from = self.hero().condition.moved;
        (route, Some(Tow { foe, from, way }))
    }
    /// Where the foe ends up in one step of its holder. None if one of the two
    /// has no room.
    fn comes_along(
        &self,
        h: &Handle,
        foe: usize,
        (last, next): (Pos, Pos),
        (feet, rod): (Pos, f32),
    ) -> Option<(usize, Pos)> {
        if self.jostles(foe, last, next) {
            return None;
        }
        let (x, y) = (feet[0] - next[0], feet[1] - next[1]);
        let len = x.hypot(y).max(0.001);
        SWING.into_iter().find_map(|turn| {
            let (s, c) = turn.to_radians().sin_cos();
            let goal = [
                next[0] + (x * c - y * s) / len * rod,
                next[1] + (x * s + y * c) / len * rod,
                feet[2],
            ];
            let (cell, at) = self.map.locate(goal);
            let off = (at[0] - goal[0]).hypot(at[1] - goal[1]) > 1.;
            let steep = (at[2] - feet[2]).abs() > FEEL;
            let shut = !self.map.faces.is_empty() && self.map.flood(cell);
            let free = !off
                && !steep
                && !shut
                && !self.jostles(foe, feet, at)
                && self.map.sight(h, feet, at)
                && self.map.sight(h, next, at);
            free.then_some((cell, at))
        })
    }
    /// Somebody else stands in the way of this step of the two.
    fn jostles(&self, foe: usize, from: Pos, to: Pos) -> bool {
        self.units.iter().enumerate().any(|(i, u)| {
            i != HERO
                && i != foe
                && u.alive()
                && distance(u.at, to) < footing::BODY.min(distance(u.at, from))
        })
    }

    /// Takes the foe along as far as its holder has gone by now. If it died or
    /// got away he walks on alone.
    pub(in crate::gate) fn drag(&mut self, h: &Handle, t: &Tow, moved: f32) {
        if self.holding(HERO) != Some(t.foe) {
            return;
        }
        let gone = (moved - t.from).max(0.);
        let n = t.way.partition_point(|w| w.0 < gone).min(t.way.len() - 1);
        let at = if n == 0 {
            t.way[0].2
        } else {
            let (a, b) = (&t.way[n - 1], &t.way[n]);
            nav::mix(a.2, b.2, ((gone - a.0) / (b.0 - a.0)).clamp(0., 1.))
        };
        if self.units[t.foe].at != at {
            let cell = self.map.locate(at).0;
            let u = &mut self.units[t.foe];
            (u.at, u.cell) = (at, cell);
            h.on(u.id, |r, i, _| world::place(r, i, at));
        }
        let towed = &mut self.units[t.foe].condition.relics.holds.towed;
        if gone > 0.5 && self.round > 0 && *towed != self.round {
            *towed = self.round;
            let line = format!("drags {} along", self.log_name(t.foe));
            self.relic_log(HERO, Item::Gallows, Some(t.foe), line);
        }
    }
    /// Why a walk did not begin.
    pub(in crate::gate) fn stuck(&self) -> String {
        match self.drags(HERO).filter(|_| self.remaining > 0.5) {
            Some(foe) => {
                let name = self.units[foe].name();
                format!("There is no room that way for you and {name}.")
            }
            None => "No open path or movement left.".into(),
        }
    }

    /// Foes on marked ground that a grip holds there or brought there in this
    /// round. Everybody else knows to stay off it.
    pub(in crate::gate) fn brought(&self, boss: usize, covers: impl Fn(Pos) -> bool) -> Vec<usize> {
        (self.team()..self.units.len())
            .filter(|&x| {
                let u = &self.units[x];
                x != boss
                    && u.engaged
                    && u.alive()
                    && covers(u.at)
                    && (self.round > 0 && u.condition.relics.holds.towed == self.round
                        || (0..self.team()).any(|i| self.drags(i) == Some(x)))
            })
            .collect()
    }
    /// The ground does to such a foe what it does to a hero.
    pub(in crate::gate) fn overrun_foe(
        &mut self,
        h: &Handle,
        (who, x): (usize, usize),
        (name, kind): (&str, Damage),
        hit: &Roll,
    ) {
        let f = self.units[x].f;
        let soak = Roll::make(f.soak(kind, 0, false), 6, false, &mut || self.die());
        let mut lost = hit.successes.saturating_sub(soak.successes);
        if f.vampire && kind == Damage::Bashing {
            lost /= 2;
        }
        let (round, weapon) = (self.round, self.units[who].attack_weapon());
        let u = &mut self.units[x];
        let toll = u.suffer(kind, lost, round);
        if !u.alive() {
            u.fall = aftermath::end(Attack::Strike, weapon, lost, false);
        }
        self.tell_toll(x, toll);
        if lost > 0 {
            self.pop = Some(Self::wound_cue(
                h,
                &self.units[x],
                PopKind::Wound,
                &mut self.sound.voices,
            ));
        }
        self.refresh(h);
        self.omen_entry(name, (who, x), kind, (hit, &soak), lost);
    }
    /// The call takes blood from it as it does from a hero.
    pub(in crate::gate) fn bleed_foe(&mut self, who: usize, x: usize) {
        let u = &mut self.units[x];
        let taken = u.available_blood().min(3);
        if u.f.vampire || u.f.ghoul {
            u.blood -= taken;
        } else {
            u.condition.drained += taken;
        }
        let u = &mut self.units[who];
        u.blood = u.blood.saturating_add(taken).min(u.role.reserve());
        self.log(format!(
            "Call of the blood. {} loses {taken} blood to {}.",
            self.units[x].name(),
            self.units[who].name()
        ));
    }
}
