//! Enemy AI: enemy and guard search, fighting and chasing, pursuit, the home walk.

use super::consts::{Mode, effect, fixed};
use super::perception::{dist, gap, living_actor, sees};
use super::system::{Ai, Event, draw};
use super::world::{ActionKind, AiFlag, AiWorld, Id, Pace};
use vtm_platform::draws::fam;

/// Turns a direction by `deg` degrees about z with the game sine and cosine (`camera` §2.1; `ai` §4.3 rev 22,
/// §11.3 rev 23): x′ = x·c − y·s, y′ = x·s + y·c, z′ = z, each a single. The game cosine belongs to an angle one table
/// step larger, so the result lies up to about 0.02° off an exact turn.
pub(super) fn turn(d: [f32; 3], deg: f32) -> [f32; 3] {
    let (s, c) = crate::camera::trig::sin_cos(deg);
    [d[0] * c - d[1] * s, d[0] * s + d[1] * c, d[2]]
}

/// The 3-D unit direction from `a` to `b` (x axis when they coincide).
pub(super) fn dir3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let v = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 0.0 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [1.0, 0.0, 0.0]
    }
}

/// The chase point of §4.3 (rev 15): at distance `d` from `p` in the 3-D direction to `tp` turned by `angle` degrees
/// about z, so its height lies between the two.
pub(crate) fn chase_point(p: [f32; 3], tp: [f32; 3], angle: f32, d: f32) -> [f32; 3] {
    along(p, turn(dir3(p, tp), angle), d)
}

/// The horizontal unit direction from `a` to `b` (x axis when they coincide).
pub(super) fn hdir(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    let l = (x * x + y * y).sqrt();
    if l > 0.0 {
        [x / l, y / l, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    }
}

pub(super) fn along(p: [f32; 3], d: [f32; 3], k: f32) -> [f32; 3] {
    [p[0] + d[0] * k, p[1] + d[1] * k, p[2] + d[2] * k]
}

impl Ai {
    /// §4.6 rev 10: the home is the position the actor had when it was brought alive, taken at its first think step
    /// at which a walkable polygon is found for it; `movement` §3.1 rev 11: the home polygon is the
    /// destination search of §6.1 for the home position from the actor's standing polygon and sector with the extra
    /// reach e = 20 (rev 20: a polygon up to 148 units below the home in its sector), searched at each think step
    /// until it is found, then kept (the goal polygon of every walk home).
    pub(super) fn note_home<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let Some((false, home)) = self.get(a, |b| (b.home.is_some(), b.birth_pos)) else {
            return;
        };
        if let Some(f) = w.destination_floor(a, home, fixed::HOME_FLOOR_DEPTH) {
            self.set(a, |b| {
                b.home = Some(b.birth_pos);
                b.home_floor = Some(f);
            });
        }
    }

    /// §4.6 rev 10: with no target, a searching actor farther than 40 from home walks there at walk speed; within 40
    /// it keeps its place and its rotation is set to R_rt, the composition of the reported angles of the rotation it
    /// had when brought alive (`load` §8.3: the same matrix at every such step, so a resting actor's angles change
    /// once and a turned actor turns back). Nothing with `THING_AF_AINORETURNHOME` or without a home.
    fn go_home<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        if w.flag(a, AiFlag::AiNoReturnHome) {
            return;
        }
        let Some((Some(home), floor, angles)) =
            self.get(a, |b| (b.home, b.home_floor, b.birth_angles))
        else {
            return;
        };
        if dist(w.position(a), home) > fixed::HOME_NEAR {
            // `movement` §3.1 rev 11: the home position with the home polygon. Rev 20: a walk order
            // of `movement` §3.6 to the home position itself (3-D distance above), refused when that point is
            // taken or no path leads there; the next search step tries again.
            // `movement` rev 28 §3.1: the order is given the home position
            // itself, so a border push that moves it moves the stored home.
            if let Some(f) = floor
                && let (_, Some(pushed)) = w.walk_on_stored(a, home, f, Pace::Walk, true)
            {
                self.set(a, |b| b.home = Some(pushed));
            }
        } else {
            w.set_rotation_of_angles(a, angles);
        }
    }

    /// Enemy search and guard search, every 500 ms. The candidates come from the sphere query of §5.6
    /// (radius `searchDist`); setting the target wakes a brain that has not woken (§3.5: its `vox_wakeup` bark comes
    /// first), then the searcher barks `vox_alert` at every find (rev 6). The guard-style wanted test reads the
    /// combined value of effect type 22, which is 0 with the shipped data (quirk, §4.2): only attacking or feeding
    /// actors are candidates, and each candidate whose value is 0 gets `ef_wanted` again at every such search.
    pub(super) fn search_step<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        let Some(cfg) = self.config(a) else {
            return;
        };
        let off = match cfg.search_style {
            0 => self.main.no_enemy_search,
            1 => self.main.no_guard_search,
            _ => {
                self.next_in(a, now, fixed::SEARCH_MS);
                return;
            }
        };
        if w.main_flags() & off != 0 {
            self.next_in(a, now, fixed::SEARCH_OFF_MS);
            return;
        }
        self.next_in(a, now, fixed::SEARCH_MS);
        if w.flag(a, AiFlag::TalkTo) {
            return;
        }
        let pos = w.position(a);
        let range = cfg.search_dist;
        let near = w.actors_within(a, pos, range);
        let guard = cfg.guard_style();
        let cands: Vec<Id> = near
            .into_iter()
            .filter(|&c| c != a && living_actor(w, a, c))
            .filter(|&c| {
                if guard {
                    let act = w.action(c);
                    let acting = matches!(
                        act.kind,
                        ActionKind::Attack | ActionKind::Feed | ActionKind::ApproachFeed
                    ) && act.target != 0
                        && w.is_actor(act.target);
                    (acting || w.effect_value(c, effect::WANTED) > 0.0)
                        && sees(w, a, c, Some(range))
                } else {
                    !self.ignored(w, a, c) && sees(w, a, c, Some(range))
                }
            })
            .collect();
        let Some(t) = Self::nearest(w, a, &cands) else {
            self.go_home(w, a);
            return;
        };
        if guard {
            for &c in &cands {
                if w.effect_value(c, effect::WANTED) <= 0.0 {
                    w.start_effect(c, "ef_wanted", fixed::WANTED_MS, 1.0, a);
                }
            }
        }
        self.set_target(w, a, t);
        self.set(a, |b| b.mode = Mode::Enemy);
        w.bark(a, "vox_alert");
        if guard {
            let delay = cfg.wakeup_delay.max(0) as u64;
            let motion = u64::from(w.play_awaken(a).unwrap_or(0));
            self.hold(w, a, now + delay.max(motion));
            self.next_in(a, now, delay);
        } else {
            // Due at once; a wake-up hold still keeps the actor from acting (rev 15: the hold is busy for §4.3).
            self.next_in(a, now, 0);
        }
    }

    /// The decision of `AI_MODE_ENEMY`.
    pub(super) fn enemy_step<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        let Some(cfg) = self.config(a) else {
            return;
        };
        // Weaponless: the target is cleared at every decision, the mode stays; clearing it makes the next decision
        // due at once, so the actor decides again in each of its updates.
        if !w.has_weapon(a) {
            self.set(a, |b| {
                b.target = 0;
                b.next_ms = now;
            });
            return;
        }
        let t = self.target(a);
        // Hidden target: a sense discipline first. Rev 11 ("Next decision"): a started one leaves 1,000 ms; a sense
        // try whose special group was blocked makes a pursuit that begins in this decision due after 250 ms.
        self.blocked.set(None);
        let mut sense_blocked = false;
        // Rev 31: the hidden-target rule (and the friend test) do not ask whether the target lives.
        if t != 0 && w.exists(t) && !super::perception::detects(w, a, t) {
            if self.try_sense(w, a) {
                self.next_in(a, now, 1_000);
                return;
            }
            sense_blocked = self.blocked.get().is_some();
        }
        // The fight ends (rev 11: back to base at once, an ignored target too). Rev 31: only a target that is
        // gone (no thing of its id), a friend or ignored ends it; a target that exists but is not valid (dead, in
        // another world) fails the sight test below and is pursued.
        if t == 0 || !w.exists(t) || self.ignored(w, a, t) {
            self.back_to_base(w, a, 0);
            return;
        }
        // Rev 14 ("Busy"): a restrained actor is busy for this decision like one whose action or recoil runs: no
        // give-up, no chase (and so no chase draws); a target within reach still gets the strike decision. Rev 15:
        // so is an actor in its wake-up hold, which decides again when the hold ends.
        let held = self.held(a, now);
        let busy = w.busy(a) || held.is_some() || w.flag(a, AiFlag::Restrained);
        let (set_ms, last_attack) = self
            .get(a, |b| (b.target_set_ms, b.last_attack_ms))
            .unwrap_or((now, None));
        let attacked_since = last_attack.is_some_and(|l| l >= set_ms);
        // Target lost from sight: pursuit, its first step 1,000 ms later (250 ms after a blocked sense try).
        if !sees(w, a, t, None) {
            let first = if sense_blocked { 250 } else { 1_000 };
            self.set(a, |b| {
                b.mode = Mode::Pursuit;
                b.pursuit_until = now + fixed::PURSUIT_MS;
                b.next_ms = now + first;
            });
            return;
        }
        // Seen target: cast or strike. Rev 11: a started discipline cast leaves B (the time of the last blocked cast
        // group its attempt reached, else `attackRate`); an item use its own 500 ms.
        match self.cast_choice(w, a, t, true) {
            super::cast::CastOutcome::Item => return,
            super::cast::CastOutcome::Discipline => {
                let b = self.blocked.get().unwrap_or(cfg.attack_rate.max(0) as u64);
                self.next_in(a, now, b);
                return;
            }
            super::cast::CastOutcome::None => {}
        }
        // Rev 11: with `AIMAIN_FLAG_NOENEMYCOMBAT` there is no strike; the decision goes on as for a target out of
        // reach (busy wait, chase). Rev 12 ("Busy"): a target within reach is no busy case: the strike decision is
        // made at every decision, also during the actor's swing or a hurt reaction; a refused attack start still
        // makes its draws, sends the attack event, notes the attack time and sets the next decision.
        let no_combat = w.main_flags() & self.main.no_enemy_combat != 0;
        if !no_combat && w.in_reach(a, t) {
            self.strike(w, a, t, cfg.attack_rate, cfg.attack_alt);
            return;
        }
        if busy {
            // Rev 25 ("When the busy actor decides again"): the next decision is the busy time itself (the end of the
            // action or recoil, or of the hold); it falls in the first frame whose game time reaches it, where the
            // actor is free for the brain (O `m4/movement_dense` t = 267). Restrained without a busy time: the next
            // update.
            let at = held.unwrap_or(0).max(w.busy_time(a)).max(now);
            self.set(a, |b| b.next_ms = at);
            return;
        }
        // Rev 22 (O `lv_hhx1` t = 347): the 6,000 ms give-up is tested late, after the cast attempt (with its draws),
        // the strike, the lost-from-sight and busy tests, just before the chase.
        if !attacked_since && now.saturating_sub(set_ms) > fixed::GIVE_UP_MS {
            self.back_to_base(w, a, 0);
            return;
        }
        self.chase(w, a, t);
    }

    /// The strike of §4.3: two draws, the delay of the next decision `attackRate` + ⌊0.2 u × `attackRate`⌋ ms, then
    /// the attack mode (the second with chance `attackAlt`, no draw when it is 0); the attack start, the attack event
    /// (radius 500) and the attack time. Rev 12: a start refused because the attacker cannot
    /// act (its swing's reload, a hurt reaction) changes nothing, yet the decision still sends the event and notes the
    /// time. Whether the attack started.
    pub(super) fn strike<W: AiWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        t: Id,
        rate: i32,
        alt: f32,
    ) -> bool {
        let now = w.now_ms();
        let rate = f64::from(rate.max(0));
        let delay = rate + (0.2 * draw(w, fam::AI_ATTACK_DELAY) * rate).floor();
        let second = alt > 0.0 && draw(w, fam::AI_ATTACK_MODE) < f64::from(alt);
        self.next_in(a, now, delay as u64);
        let started = w.attack(a, t, second);
        self.set(a, |b| b.last_attack_ms = Some(now));
        self.broadcast(w, a, Event::Attack, fixed::R_ATTACK, 0);
        started
    }

    /// The attack order of the party and pet attack steps: no reach test and no random extra
    /// delay; the attack-mode draw of §4.3 (none when `attackAlt` is 0), the order at any distance (it approaches the
    /// target), the next decision `attackRate` later (or `next_ms` when given); the attack event and the attack time
    /// when the order starts.
    pub(super) fn attack_order<W: AiWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        t: Id,
        rate: i32,
        alt: f32,
        next_ms: Option<u64>,
    ) {
        let now = w.now_ms();
        let second = alt > 0.0 && draw(w, fam::AI_PET_ATTACK_MODE) < f64::from(alt);
        self.next_in(a, now, next_ms.unwrap_or(rate.max(0) as u64));
        if w.attack(a, t, second) {
            self.set(a, |b| b.last_attack_ms = Some(now));
            self.broadcast(w, a, Event::Attack, fixed::R_ATTACK, 0);
        }
    }

    /// The chase of §4.3 (rev 15): two draws give the chase point (it keeps its height); with a floor (the §9.2 ray
    /// with the target's shape and sector) the actor walks to the point with that floor as its goal polygon, then the
    /// taunt draw whatever the order returned; without one the order goes to the target's own position and standing
    /// polygon (refused while the target collides there, `movement` §4.4) and no taunt draw is made. A refused
    /// order changes nothing. The next decision `moveRate` later.
    pub(super) fn chase<W: AiWorld + ?Sized>(&self, w: &W, a: Id, t: Id) {
        let now = w.now_ms();
        let Some(cfg) = self.config(a) else {
            return;
        };
        let g = gap(w, a, t);
        if g < 0.0 {
            self.next_in(a, now, 1_000);
            return;
        }
        let pace = if cfg.runs_to_chase() {
            Pace::Run
        } else {
            Pace::Walk
        };
        let p = w.position(a);
        let tp = w.position(t);
        // Rev 22: θ = 60 u − 30 is a single; the turn uses the game sine and cosine.
        let angle = (60.0 * draw(w, fam::AI_CHASE_POINT) - 30.0) as f32;
        let c = (draw(w, fam::AI_CHASE_POINT) * f64::from(cfg.chase_dist)) as f32;
        let d = if c < 50.0 { 50.0 } else { c.min(g) };
        let point = chase_point(p, tp, angle, d);
        // Rev 33 (r-trace-40b), `movement` rev 28 §9.2 "Stored, not looked up": every decision that computes a
        // chase point brings the target's stored standing polygon up to date, with a floor for the point or without.
        let standing = w.standing_floor(t);
        match w.floor_as(t, point) {
            Some(floor) => {
                w.walk_on(a, point, floor, pace, true);
                if draw(w, fam::AI_TAUNT) < 0.2 {
                    w.bark(a, "vox_taunt");
                }
            }
            None => {
                // `movement` rev 28 §3.1: the target's own position, whose border push moves the target.
                if let Some(floor) = standing {
                    w.walk_on_thing(a, t, floor, pace, true);
                }
            }
        }
        self.next_in(a, now, cfg.move_rate.max(0) as u64);
    }

    /// Pursuit (mode 16, §4.4), every 250 ms.
    pub(super) fn pursuit_step<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        let Some(cfg) = self.config(a) else {
            return;
        };
        let (t, until) = self
            .get(a, |b| (b.target, b.pursuit_until))
            .unwrap_or((0, 0));
        // §4.4: dead, a friend or gone, or the 10 s over; no world test (rev 31: a living target that has left the
        // actor's world is pursued to the limit).
        let ended = t == 0
            || !w.exists(t)
            || !w.is_actor(t)
            || w.flag(t, AiFlag::Dead)
            || super::perception::is_friend(w, a, t)
            || now > until;
        // §3.6 rev 11: the end of a pursuit goes back to base at once.
        if !w.has_weapon(a) {
            self.set(a, |b| b.target = 0);
            if ended {
                self.back_to_base(w, a, 0);
            } else {
                self.next_in(a, now, 250);
            }
            return;
        }
        if ended {
            self.back_to_base(w, a, 0);
            return;
        }
        if sees(w, a, t, None) && w.in_reach(a, t) {
            self.set(a, |b| {
                b.mode = Mode::Enemy;
                b.next_ms = now + 250;
            });
            return;
        }
        if w.busy(a) {
            self.next_in(a, now, 0);
            return;
        }
        if gap(w, a, t) < 10.0 {
            self.next_in(a, now, 250);
            return;
        }
        // A target in another world has no place to walk to here (implementation-defined): wait as for the gap.
        if !w.same_world(a, t) {
            self.next_in(a, now, 250);
            return;
        }
        let pace = if cfg.runs_to_chase() {
            Pace::Run
        } else {
            Pace::ByDistance
        };
        // Rev 15: to the target's own position and polygon, without the occupied-destination test. Rev 33 (V81): the
        // polygon is the target's stored standing polygon as it is (a script's `SetPosition` does not change it,
        // `movement` rev 28 §9.2), none: no walk; the border push works on the target's own position.
        if let Some(floor) = w.stored_floor(t) {
            w.walk_on_thing(a, t, floor, pace, false);
        }
        self.next_in(a, now, 500);
    }
}
