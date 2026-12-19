//! Party AI: the party-mode decision, leash, own search, following in formation, step aside.

use super::consts::{Mode, fixed};
use super::enemy::{along, hdir, turn};
use super::perception::{dist, gap, is_friend, living_actor, sees};
use super::system::{Ai, Event, draw};
use super::world::{AiFlag, AiWorld, Id, Pace};
use vtm_platform::draws::fam;

/// The formation spot of party place `i` (0-based, without the controlled character) with follow factor `f`:
/// d is the horizontal direction from the leader to the member.
pub fn formation_spot(leader: [f32; 3], d: [f32; 3], i: usize, f: f32) -> [f32; 3] {
    let (dir, len) = match i % 6 {
        0 => (d, 130.0),
        1 => (turn(d, 45.0), 130.0),
        2 => (turn(d, -45.0), 130.0),
        3 => (d, 80.0),
        4 => (turn(d, 45.0), 80.0),
        _ => (turn(d, -45.0), 80.0),
    };
    along(leader, dir, len * f)
}

impl Ai {
    /// The party-mode decision: every 800 ms (`attackRate` after a decision with a target). Its activities,
    /// most urgent first: a step-aside it was asked for; with a target the attack step of §11.2, whose cast or attack
    /// order ends the decision (so a member keeps a target it cannot reach); in the attack stance, when the attack
    /// step neither cast nor gave an order, its own search; following; at very low health an item or a heal.
    pub(super) fn party_step<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        self.next_in(a, now, fixed::PARTY_STEP_MS);
        if !self.is_party_character(w, a) {
            return;
        }
        // A step-aside it was asked for.
        if let Some(from) = self.get(a, |b| b.step_aside_from).flatten() {
            self.set(a, |b| b.step_aside_from = None);
            self.step_aside(w, a, from);
            return;
        }
        let stance = w.stance(a);
        let t = self.target(a);
        if t != 0 {
            if self.party_attack(w, a, t) {
                return;
            }
            if self.mode(a) != Some(Mode::Party) {
                return;
            }
        }
        // Own search (attack stance), only when the attack step neither cast nor gave an order.
        if stance.searches() && self.own_search(w, a) {
            return;
        }
        // Following (rev 20, §14 point 7): only while the member is free to act (next-action time reached, not dead,
        // not restrained); an active member that is not free to act makes no further activity in this step, the
        // healing activities included.
        let mut walked = false;
        if w.party_active(a) {
            let free = !w.busy(a) && !w.flag(a, AiFlag::Dead) && !w.flag(a, AiFlag::Restrained);
            if !free {
                return;
            }
            walked = self.follow(w, a, w.controlled(), stance.follow(), None);
        }
        // Very low health, when it did not walk.
        if !walked && self.very_low_health(w, a) {
            let _ = self.try_heal_item(w, a)
                || self.try_heal_discipline(w, a)
                || (self.low_blood(w, a) && self.try_blood_item(w, a));
        }
    }

    /// The party attack step, its outcomes by precedence: the leash or an invalid target drops
    /// the target (next decision at once); an ignored target returns to base (after 100 ms); a cast (§7.2;
    /// `attackRate` later); `AIMAIN_FLAG_NOPARTYCOMBAT` (nothing, after 100 ms); a ranged weapon out of ammunition
    /// that cannot be reloaded (a player character switches weapons, else `RPG_OUTOFAMMO` unless the next out-of-ammo
    /// time lies ahead, `hud` §15.3 rev 5;
    /// no attack; `attackRate` later); a ranged weapon out of its line of fire: the sideways move (rev 8, see
    /// [`Ai::sideways`]); otherwise the attack order at any distance (`attackRate` later), which counts as the
    /// member's attack whether or not it starts and raises the attack event either way (rev 8). There is no reach test and no random extra delay. Next
    /// decision (rev 10): B, the time of the last blocked cast group the decision reached (§7.2: 1,000 ms for
    /// `AIMAIN_FLAG_NOPARTYCAST` and the heal and buff bits, 250 ms for the damage and special bits), else
    /// `attackRate`, for a started discipline cast, the out-of-ammunition row and the attack order; the other rows
    /// keep their own times. Whether the decision ended (a cast or an attack order).
    fn party_attack<W: AiWorld + ?Sized>(&self, w: &W, a: Id, t: Id) -> bool {
        let now = w.now_ms();
        let c = w.controlled();
        let leash = fixed::BREAK_OFF * w.stance(a).leash();
        if (c != 0 && c != a && dist(w.position(a), w.position(c)) > leash)
            || !living_actor(w, a, t)
        {
            self.set(a, |b| {
                b.target = 0;
                b.next_ms = now;
            });
            return false;
        }
        if self.ignored(w, a, t) {
            self.back_to_base(w, a, 100);
            return false;
        }
        let Some(cfg) = self.config(a) else {
            return false;
        };
        // The cast. Next decision (rev 10): B = the time set by the last blocked cast group the decision reached
        // (`AIMAIN_FLAG_NOPARTYCAST` and the group bits), else `attackRate`; a started discipline cast leaves B, a
        // started item use 500 ms.
        let attack_rate = cfg.attack_rate.max(0) as u64;
        match self.cast_choice(w, a, t, true) {
            super::cast::CastOutcome::Item => return true,
            super::cast::CastOutcome::Discipline => {
                if self.blocked.get().is_none() {
                    self.next_in(a, now, attack_rate);
                }
                return true;
            }
            super::cast::CastOutcome::None => {}
        }
        let next = self.blocked.get();
        if w.main_flags() & self.main.no_party_combat != 0 {
            self.next_in(a, now, 100);
            return false;
        }
        let rate = next.unwrap_or(attack_rate);
        // `hud` §15.3 rev 5: the weapon test (a magazine, no loaded round, a failed reload). A player-kind
        // member first switches to a loaded weapon (no line then); otherwise `RPG_OUTOFAMMO` unless the next
        // out-of-ammo time lies after the game time, which then becomes now + 5,000 ms. A step that passes the
        // test sets the time back to 0.
        if w.ranged_weapon(a) && w.out_of_ammo(a) {
            if !(w.is_player_character(a) && w.switch_to_loaded_weapon(a)) {
                let next = self.get(a, |b| b.next_out_of_ammo_ms).unwrap_or(0);
                let (write, next) = crate::ui::hud::out_of_ammo_line(next, now);
                if write {
                    w.log_line(a, "RPG_OUTOFAMMO");
                    self.set(a, |b| b.next_out_of_ammo_ms = next);
                }
            }
            self.next_in(a, now, rate);
            return false;
        }
        self.set(a, |b| b.next_out_of_ammo_ms = 0);
        if w.out_of_line_of_fire(a, t) {
            self.sideways(w, a, t);
            return true;
        }
        // Rev 8: the attack event is raised right after the order is given, whatever the order's result (a
        // refused order, e.g. on a `THING_AF_NEUTRAL` target, raises it too).
        let now = w.now_ms();
        let second =
            cfg.attack_alt > 0.0 && draw(w, fam::AI_PARTY_ATTACK_MODE) < f64::from(cfg.attack_alt);
        self.next_in(a, now, rate);
        if w.attack(a, t, second) {
            self.set(a, |b| b.last_attack_ms = Some(now));
        }
        self.broadcast(w, a, Event::Attack, fixed::R_ATTACK, 0);
        true
    }

    /// The sideways move of §11.2 (rev 8, D): a target that has become a friend or died is dropped first (back
    /// to base, next decision at once; rev 10: before the overlap test and any draw); the member's aim is brought up
    /// to date (a = the unit vector from its position to the target's, D = their distance); no draw and no move while D minus both collision radii is below 0 (or
    /// not a number). Otherwise four draws: u₁ the angle θ = 40 + 50 u₁ degrees, u₂ its sign (θ ← −θ when u₂ < 0.5;
    /// positive turns counter-clockwise seen from above), u₃ the distance factor d = 30 u₃ (a single), u₄ the offset
    /// s = 50 + u₄ d; the point is the position + s × (a turned about the vertical axis by θ with the game sine and
    /// cosine); with a floor below it the member walks there. It counts as the member's attack and raises no attack
    /// event. Next decision: 250 ms first, then 500 ms after the move (or the no-move case) and 100 ms without floor.
    pub(super) fn sideways<W: AiWorld + ?Sized>(&self, w: &W, a: Id, t: Id) {
        let now = w.now_ms();
        self.next_in(a, now, 250);
        // Rev 10: a target that is now a friend (or dead) is dropped before the overlap test and before any draw.
        if is_friend(w, a, t) || !living_actor(w, a, t) {
            self.set(a, |b| b.target = 0);
            self.back_to_base(w, a, 0);
            self.next_in(a, now, 0);
            return;
        }
        self.set(a, |b| b.last_attack_ms = Some(now));
        let (p, q) = (w.position(a), w.position(t));
        let d = dist(p, q);
        let g = gap(w, a, t);
        if g.is_nan() || g < 0.0 {
            self.next_in(a, now, 500);
            return;
        }
        let aim = [(q[0] - p[0]) / d, (q[1] - p[1]) / d, (q[2] - p[2]) / d];
        let mut theta = (40.0 + 50.0 * draw(w, fam::AI_SIDEWAYS)) as f32;
        if draw(w, fam::AI_SIDEWAYS) < 0.5 {
            theta = -theta;
        }
        let factor = (30.0 * draw(w, fam::AI_SIDEWAYS)) as f32;
        let s = (50.0 + draw(w, fam::AI_SIDEWAYS) * f64::from(factor)) as f32;
        let (sn, cs) = crate::camera::trig::sin_cos(theta);
        let dir = [aim[0] * cs - aim[1] * sn, aim[0] * sn + aim[1] * cs, aim[2]];
        let point = [p[0] + s * dir[0], p[1] + s * dir[1], p[2] + s * dir[2]];
        // Rev 33 (r2-trace-40b), `movement` rev 28 §9.2 "Stored, not looked up": a move that computes its point
        // brings the target's stored standing polygon up to date, with a floor for the point or without.
        let _ = w.standing_floor(t);
        // `movement` §3.1 rev 11: the sideways point with the floor ray of the target's shape; without one
        // no order.
        match w.floor_as(t, point) {
            Some(f) => {
                w.walk_on(a, point, f, Pace::Walk, true);
                self.next_in(a, now, 500);
            }
            None => self.next_in(a, now, 100),
        }
    }

    /// Own search of the attack stance, at most every 300 ms: the nearest living actor with a brain within
    /// 2,500 units that is not a friend, is visible with the range test and not ignored becomes the target; the
    /// member barks `vox_alert` and thinks at once. Whether it found one.
    fn own_search<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        let now = w.now_ms();
        if self.get(a, |b| b.own_search_ms > now).unwrap_or(true) {
            return false;
        }
        if w.main_flags() & self.main.no_party_search != 0 {
            self.set(a, |b| b.own_search_ms = now + 1_000);
            return false;
        }
        self.set(a, |b| b.own_search_ms = now + fixed::OWN_SEARCH_MS);
        let Some(cfg) = self.config(a) else {
            return false;
        };
        let cands: Vec<Id> = w
            .actors_within(a, w.position(a), fixed::OWN_SEARCH_RADIUS)
            .into_iter()
            .filter(|&c| {
                c != a
                    && living_actor(w, a, c)
                    && self.has_brain(c)
                    && !self.ignored(w, a, c)
                    && sees(w, a, c, Some(cfg.search_dist))
            })
            .collect();
        let Some(t) = Self::nearest(w, a, &cands) else {
            return false;
        };
        if t == self.target(a) {
            return false;
        }
        self.set_target(w, a, t);
        w.bark(a, "vox_alert");
        self.next_in(a, now, 0);
        true
    }

    /// Following a leader: beyond a gap of 180 × f the member walks to its formation spot (index `place`, or
    /// its place among the party slots without the controlled character); within it it stops walking. Whether it
    /// walked.
    pub(super) fn follow<W: AiWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        leader: Id,
        f: f32,
        place: Option<usize>,
    ) -> bool {
        if leader == 0 || leader == a || !w.exists(leader) {
            return false;
        }
        if gap(w, a, leader) <= fixed::FOLLOW_GAP * f {
            if w.walking(a) {
                w.stop(a);
            }
            return false;
        }
        let lp = w.position(leader);
        let d = hdir(lp, w.position(a));
        let first = place.unwrap_or_else(|| {
            let c = w.controlled();
            w.party()
                .into_iter()
                .filter(|&m| m != c)
                .position(|m| m == a)
                .unwrap_or(0)
        });
        // `movement` §3.1 rev 11: the formation spot with the floor ray of the leader's shape; a spot
        // without one: the leader's position with the leader's standing polygon, rev 28 (V81) the stored one as it is,
        // the border push working on the leader's own position.
        let improved = w.improved_movement();
        for k in 0..6 {
            let spot = formation_spot(lp, d, first + k, f);
            let Some(floor) = w.floor_as(leader, spot) else {
                if improved {
                    continue;
                }
                return w
                    .stored_floor(leader)
                    .is_some_and(|g| w.walk_on_thing(a, leader, g, Pace::ByDistance, true));
            };
            if !w.overlaps(a, spot) {
                let accepted = w.walk_on(a, spot, floor, Pace::ByDistance, true);
                if accepted || !improved {
                    return accepted;
                }
            }
        }
        false
    }

    /// Step aside: away from the asking character along their horizontal line, 80 units halving down to more
    /// than 10 until a free point with floor is accepted; then a wait of 500 ms.
    fn step_aside<W: AiWorld + ?Sized>(&self, w: &W, a: Id, from: Id) {
        let now = w.now_ms();
        let p = w.position(a);
        let d = hdir(w.position(from), p);
        // Try clearing the lane first. Back up when there is no space at either side.
        let angles: &[f32] = if w.improved_movement() {
            &[-90., 90., 0.]
        } else {
            &[0.]
        };
        'find: for len in [80., 40., 20.] {
            for &angle in angles {
                let direction = if angle == 0. { d } else { turn(d, angle) };
                let q = along(p, direction, len);
                if let Some(f) = w.floor_as(a, q)
                    && !w.overlaps(a, q)
                    && w.walk_on(a, q, f, Pace::Walk, true)
                {
                    break 'find;
                }
            }
        }
        self.next_in(a, now, 500);
    }

    /// The follow flag of a living member was toggled (G or a check box, §11.3; `party` §2.5): it barks
    /// `vox_startfollow` (set) or `vox_stopfollow` (cleared).
    pub fn follow_toggled<W: AiWorld + ?Sized>(&self, w: &W, a: Id, on: bool) {
        if !w.flag(a, AiFlag::Dead) {
            w.bark(
                a,
                if on {
                    "vox_startfollow"
                } else {
                    "vox_stopfollow"
                },
            );
        }
    }

    /// A party-mode walker blocked by a thing asks it to step aside.
    pub fn blocked<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        if self.mode(a) == Some(Mode::Party) && !w.flag(a, AiFlag::Dead) {
            self.broadcast(
                w,
                a,
                super::system::Event::StepAside,
                fixed::R_STEP_ASIDE,
                0,
            );
        }
    }
}
