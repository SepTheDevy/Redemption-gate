//! Effect modes and pets.

use super::consts::{Mode, effect, fixed};
use super::enemy::along;
use super::perception::{dist, living_actor, sees};
use super::system::{Ai, Event, draw};
use super::world::{AiFlag, AiWorld, Id, Pace};
use vtm_platform::draws::fam;

/// The 3-D unit vector from `p` to `q` (zero when they coincide).
fn unit_towards(p: [f32; 3], q: [f32; 3]) -> [f32; 3] {
    let d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
    let l = dist(p, q);
    if l > 0.0 && l.is_finite() {
        [d[0] / l, d[1] / l, d[2] / l]
    } else {
        [0.0; 3]
    }
}

/// A direction turned about the vertical axis by `deg` degrees with the game sine and cosine (§11.2: positive turns
/// counter-clockwise seen from above).
fn turn_game(d: [f32; 3], deg: f32) -> [f32; 3] {
    let (s, c) = crate::camera::trig::sin_cos(deg);
    [d[0] * c - d[1] * s, d[0] * s + d[1] * c, d[2]]
}

/// The effect type that keeps an effect mode, `None` for the other modes.
fn effect_of(mode: Mode) -> Option<i32> {
    match mode {
        Mode::Mesmerized => Some(effect::MESMERIZED),
        Mode::Afraid => Some(effect::AFRAID),
        Mode::Dazed => Some(effect::DAZED),
        Mode::Majesty => Some(effect::MAJESTY),
        _ => None,
    }
}

/// The effect mode an effect type puts a brain into.
fn mode_of(effect_type: i32) -> Option<Mode> {
    match effect_type {
        effect::MESMERIZED => Some(Mode::Mesmerized),
        effect::AFRAID => Some(Mode::Afraid),
        effect::DAZED => Some(Mode::Dazed),
        effect::MAJESTY => Some(Mode::Majesty),
        _ => None,
    }
}

impl Ai {
    /// Enters an effect mode toward `creator`. Refused when the brain's mode is locked, the class's mind flag
    /// forbids it, or the brain is already in a stronger mode. On entry (frenzy aside) the actor
    /// stops walking, the creator becomes the target and the brain thinks after 100 ms. Whether it entered.
    pub fn enter_mode<W: AiWorld + ?Sized>(&self, w: &W, a: Id, mode: Mode, creator: Id) -> bool {
        let Some((cur, locked, mind)) = self.get(a, |b| (b.mode, b.locked, b.config.mind_flags))
        else {
            return false;
        };
        let rank = mode.effect_rank().unwrap_or(0);
        if locked || mind & self.mind.bit_of(mode) != 0 {
            return false;
        }
        if cur.effect_rank().is_some_and(|r| r > rank) {
            return false;
        }
        // Weaker effect modes end. The end of an afraid effect here is an end of §8.4 rev 26 too:
        // `effect_ended` faces the afraid target before the new mode is taken.
        let ends: &[i32] = match mode {
            Mode::Frenzied => &[effect::MESMERIZED, effect::AFRAID, effect::DAZED],
            Mode::Mesmerized => &[effect::DAZED, effect::AFRAID],
            Mode::Dazed => &[effect::AFRAID],
            _ => &[],
        };
        for &e in ends {
            w.end_effects(a, e);
        }
        let now = w.now_ms();
        self.set(a, |b| b.mode = mode);
        if mode != Mode::Frenzied {
            w.stop(a);
            self.set_target(w, a, creator);
            // §8.4 rev 12: every entry sets the first bark check more than 1,000 ms ahead (the first step after
            // `now + 1,000`); the first fear alarm comes in the first step.
            self.set(a, |b| {
                b.mode = mode;
                b.next_ms = now + 100;
                b.fear_check_ms = now + fixed::FEAR_FIRST_CHECK_MS + 1;
                b.fear_alarm_ms = None;
            });
        } else {
            self.set(a, |b| b.next_ms = now);
        }
        true
    }

    /// An effect of a type started on actor `a` with creator `creator`: types 23, 25, 26,
    /// 32 put the brain into their mode, 27 makes it a pet, 28 lets the creator dominate it. The creator must be an
    /// actor.
    pub fn effect_started<W: AiWorld + ?Sized>(&self, w: &W, a: Id, effect_type: i32, creator: Id) {
        if !self.has_brain(a) || creator == 0 || !w.is_actor(creator) {
            return;
        }
        if let Some(m) = mode_of(effect_type) {
            self.enter_mode(w, a, m, creator);
        } else if effect_type == effect::PET {
            self.link_pet(w, a, creator);
        } else if effect_type == effect::POSSESSION {
            self.dominate(w, creator, a);
        }
    }

    /// An effect of a type ended on actor `a` (the last one of the type): its mode returns to base; a pet is
    /// unlinked; a possession ends.
    ///
    /// §8.4 rev 26 "End of the effect": the end of the afraid mode by the end of its effect (a removal, the
    /// expiry, or the entry into a stronger mode that ends it) faces the actor to its target at
    /// once, when it still has one, as `LookAtPos` turns a thing; a run under way goes on along its leg with the new
    /// facing (the next leg sets the facing again, `movement` §3.3). The ends of the other modes make no turn.
    pub fn effect_ended<W: AiWorld + ?Sized>(&self, w: &W, a: Id, effect_type: i32) {
        let Some(mode) = self.mode(a) else {
            return;
        };
        if effect_of(mode) == Some(effect_type) {
            if mode == Mode::Afraid {
                let t = self.get(a, |b| b.target).unwrap_or(0);
                if t != 0 && w.exists(t) {
                    w.face(a, w.position(t));
                }
            }
            self.effect_mode_end(w, a);
        } else if effect_type == effect::PET {
            self.unlink_pet(w, a);
        } else if effect_type == effect::POSSESSION {
            self.end_domination(w, a);
        }
    }

    /// Frenzy starts.
    pub fn frenzy_started<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        self.enter_mode(w, a, Mode::Frenzied, 0);
    }

    /// Frenzy ends: back to base.
    pub fn frenzy_ended<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        if self.mode(a) == Some(Mode::Frenzied) {
            self.effect_mode_end(w, a);
        }
    }

    /// Idle for an effect-mode step: no action or recoil running, no wake-up hold, not walking, not
    /// restrained and not dead.
    fn free<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        !w.busy(a)
            && self.held(a, w.now_ms()).is_none()
            && !w.walking(a)
            && !w.flag(a, AiFlag::Restrained)
            && !w.flag(a, AiFlag::Dead)
    }

    /// §8 "Step timing while busy" (rev 12): a step that finds the actor walking, busy or restrained does nothing and
    /// makes no draw; the next step comes one period later (not when the walk or action ends or the restraint is
    /// lifted). Whether the step may go on.
    fn step_free<W: AiWorld + ?Sized>(&self, w: &W, a: Id, period: u64) -> bool {
        if self.free(w, a) {
            return true;
        }
        self.next_in(a, w.now_ms(), period);
        false
    }

    /// Frenzied: every 2,000 ms when idle, the frenzy alarm (never delivered) at most every 2,000 ms; the
    /// nearest visible actor with a brain within 500 becomes the target; with chance 0.9 a feed first, else an attack.
    pub(super) fn frenzied_step<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        if !self.step_free(w, a, 2000) {
            return;
        }
        self.next_in(a, now, 2_000);
        let last = self.get(a, |b| b.frenzy_alarm_ms).flatten();
        if last.is_none_or(|l| now >= l + 2_000) {
            self.set(a, |b| b.frenzy_alarm_ms = Some(now));
            self.broadcast(w, a, Event::FrenzyAlarm, fixed::R_FRENZY, 0);
        }
        let cands: Vec<Id> = w
            .actors_within(a, w.position(a), 500.0)
            .into_iter()
            .filter(|&c| c != a && self.has_brain(c) && sees(w, a, c, Some(500.0)))
            .collect();
        let Some(t) = Self::nearest(w, a, &cands) else {
            return;
        };
        self.set_target(w, a, t);
        self.set(a, |b| b.next_ms = now + 2_000);
        // §7.2 rev 10: the 0.9 draw is made whatever the flags; a pass reaches the feed group, which the special
        // bit may block (the actor then attacks).
        if draw(w, fam::AI_FRENZIED_FEED) < 0.9
            && !self.group_blocked(w, a, super::world::DiscGroup::Feed)
            && w.feed(a, t)
        {
            return;
        }
        w.attack(a, t, false);
    }

    /// Mesmerised: every 800 ms when idle, follow the mesmeriser while it is seen (factor 1), else back to base.
    pub(super) fn mesmerized_step<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        if !self.step_free(w, a, 800) {
            return;
        }
        self.next_in(a, now, 800);
        let t = self.target(a);
        if !sees(w, a, t, None) {
            self.effect_mode_end(w, a);
            return;
        }
        self.follow(w, a, t, 1.0, Some(0));
    }

    /// Dazed: a step every 500 ms; a step that finds the actor walking, busy or restrained
    /// makes no draw and the next step comes 500 ms later. An idle
    /// actor draws u₁ (the angle θ = 359 u₁ degrees), then u₂ (the distance 10 + 30 u₂), and walks (walk speed) to the
    /// point at that distance in the 3-D direction to its target (zero without a valid target) turned about the
    /// vertical axis by θ as in §11.2, raised by 50 and dropped onto a walkable polygon within 100. No polygon: no walk
    /// and a retry after 200 ms (the two draws made all the same).
    pub(super) fn dazed_step<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        if !self.step_free(w, a, 500) {
            return;
        }
        let t = self.target(a);
        let p = w.position(a);
        let towards = if living_actor(w, a, t) {
            unit_towards(p, w.position(t))
        } else {
            [0.0; 3]
        };
        let theta = (359.0 * draw(w, fam::AI_DAZED_STEP)) as f32;
        let len = (10.0 + 30.0 * draw(w, fam::AI_DAZED_STEP)) as f32;
        let dir = turn_game(towards, theta);
        let mut q = along(p, dir, len);
        q[2] += 50.0;
        // `movement` §3.1 rev 11: the goal polygon is the destination search with e = 100 for the raised
        // point, and the destination that point on the polygon.
        match w.destination_floor(a, q, 100.0) {
            Some(f) => {
                if let Some(z) = w.floor_height(f, q) {
                    q[2] = z;
                }
                w.walk_on(a, q, f, Pace::Walk, true);
                self.next_in(a, now, 500);
            }
            None => self.next_in(a, now, 200),
        }
    }

    /// Afraid: a step every 400 ms; a step that finds the actor walking, busy or restrained makes
    /// no draw and the next step comes 400 ms later. When the idle actor no longer sees its target (range test) it
    /// faces it and goes back to base, with no draw. While it sees it: the bark check when it is due (the first one
    /// more than 1,000 ms after the entry; 1,000 ms after a check without bark, 5,000 ms after a bark): a draw u, the bark `vox_fear` when u < 0.5; the fear alarm at most every 1,000 ms; then three
    /// draws: u₁ the angle θ = 90 + 90 u₁, u₂ its sign (negative when u₂ < 0.5), u₃ the distance 40 + 200 u₃; it runs
    /// to the point at that distance in the direction to the target turned about the vertical axis by θ,
    /// raised by 50 and dropped onto a walkable polygon within 100. No polygon: no run and a retry after 30 ms.
    pub(super) fn afraid_step<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        if !self.step_free(w, a, 400) {
            return;
        }
        let Some((t, range, check, alarm)) = self.get(a, |b| {
            (
                b.target,
                b.config.search_dist,
                b.fear_check_ms,
                b.fear_alarm_ms,
            )
        }) else {
            return;
        };
        if !sees(w, a, t, Some(range)) {
            if t != 0 && w.exists(t) {
                w.face(a, w.position(t));
            }
            self.effect_mode_end(w, a);
            return;
        }
        if now >= check {
            let next_check = if draw(w, fam::AI_AFRAID_BARK) < 0.5 {
                w.bark(a, "vox_fear");
                now + 5_000
            } else {
                now + 1_000
            };
            self.set(a, |b| b.fear_check_ms = next_check);
        }
        if alarm.is_none_or(|l| now >= l + 1_000) {
            self.set(a, |b| b.fear_alarm_ms = Some(now));
            self.broadcast(w, a, Event::FearAlarm, fixed::R_FEAR, 0);
        }
        let p = w.position(a);
        let tp = w.position(t);
        let mut theta = (90.0 + 90.0 * draw(w, fam::AI_AFRAID_FLEE)) as f32;
        if draw(w, fam::AI_AFRAID_FLEE) < 0.5 {
            theta = -theta;
        }
        let len = (40.0 + 200.0 * draw(w, fam::AI_AFRAID_FLEE)) as f32;
        let dir = turn_game(unit_towards(p, tp), theta);
        let mut q = along(p, dir, len);
        q[2] += 50.0;
        // `movement` §3.1 rev 11: as the dazed step.
        match w.destination_floor(a, q, 100.0) {
            Some(f) => {
                if let Some(z) = w.floor_height(f, q) {
                    q[2] = z;
                }
                w.walk_on(a, q, f, Pace::Run, true);
                self.next_in(a, now, 400);
            }
            None => self.next_in(a, now, 30),
        }
    }

    /// Majesty: every 250 ms the actor stops and cancels its action; while it sees its target it faces it
    /// (unless being fed upon), else back to base.
    pub(super) fn majesty_step<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        w.stop(a);
        w.cancel_action(a);
        let t = self.target(a);
        if !sees(w, a, t, None) {
            self.effect_mode_end(w, a);
            return;
        }
        if w.feeder_of(a) == 0 {
            w.face(a, w.position(t));
        }
        self.next_in(a, now, 250);
    }

    // ---- possession ----

    /// A type-28 effect on `b` with creator `a`.
    fn dominate<W: AiWorld + ?Sized>(&self, w: &W, a: Id, b: Id) {
        let ok = self
            .get(a, |x| !x.locked && x.dominated_by == 0)
            .unwrap_or(false)
            && self
                .get(b, |x| {
                    x.dominated_by == 0 && x.config.mind_flags & self.mind.no_possessed == 0
                })
                .unwrap_or(false);
        if !ok {
            return;
        }
        let now = w.now_ms();
        // §3.6 rev 11: the dominated brain goes to its stored base mode, at once.
        self.set(b, |x| {
            x.dominated_by = a;
            x.mode = x.base;
            x.target = 0;
            x.next_ms = now;
        });
        for e in [effect::MESMERIZED, effect::AFRAID, effect::DAZED] {
            w.end_effects(b, e);
        }
        let controlled = w.controlled() == a;
        self.set(a, |x| {
            x.mode = Mode::Possessing;
            x.target = b;
            x.target_set_ms = now;
            x.next_ms = now + 200;
        });
        if controlled {
            w.give_control(b);
        }
    }

    /// The possession effect on `b` ended.
    fn end_domination<W: AiWorld + ?Sized>(&self, w: &W, b: Id) {
        let a = self.get(b, |x| x.dominated_by).unwrap_or(0);
        if a == 0 {
            return;
        }
        // The controlled character possessing `b` gave it control (§8.5; rev 26: the viewer and the camera's target,
        // while the controlled character stays the possessor) and takes it back.
        let gave_control = w.controlled() == b || w.controlled() == a;
        // §3.6 rev 11: the released brain to its base mode at once; the dominating brain to its base mode after
        // 100 ms, keeping its target.
        self.set(b, |x| x.dominated_by = 0);
        self.back_to_base(w, b, 0);
        if self.mode(a) == Some(Mode::Possessing) {
            let now = w.now_ms();
            self.set(a, |x| {
                x.mode = x.base;
                x.next_ms = now + 100;
            });
        }
        if gave_control {
            w.give_control(a);
        }
    }

    /// Possessing: every 200 ms; at very low health the type-28 effects on the possessed actor end.
    pub(super) fn possessing_step<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        self.next_in(a, now, 200);
        let b = self.target(a);
        if b != 0 && self.very_low_health(w, a) {
            w.end_effects(b, effect::POSSESSION);
            self.end_domination(w, b);
        }
    }

    // ---- pets ----

    /// Effect type 27 on `p` with creator `m`: a pet when `m` has a free slot.
    fn link_pet<W: AiWorld + ?Sized>(&self, w: &W, p: Id, m: Id) {
        if p == m || !self.has_brain(m) {
            return;
        }
        let free = self
            .get(m, |b| {
                b.pets.len() < fixed::MAX_PETS && !b.pets.contains(&p)
            })
            .unwrap_or(false);
        if !free {
            return;
        }
        let now = w.now_ms();
        self.set(m, |b| b.pets.push(p));
        let mt = self.target(m);
        self.set(p, |b| {
            b.master = m;
            b.mode = Mode::Pet;
            b.next_ms = now + 100;
        });
        if mt != 0 {
            self.set_target(w, p, mt);
            self.set(p, |b| b.next_ms = now + 100);
        }
    }

    /// The pet effect was removed: a summoned pet becomes afraid of its master and fades out over 5,000 ms;
    /// any other returns to its base mode without target.
    fn unlink_pet<W: AiWorld + ?Sized>(&self, w: &W, p: Id) {
        let m = self.get(p, |b| b.master).unwrap_or(0);
        if m == 0 {
            return;
        }
        self.set(m, |b| b.pets.retain(|&x| x != p));
        self.set(p, |b| b.master = 0);
        if w.flag(p, AiFlag::Summoned) {
            // §7.1 rev 10: a released summoned pet stays a pet (out of the threat sums) until it expires.
            self.set(p, |b| {
                b.mode = b.base;
                b.released_pet = true;
            });
            self.enter_mode(w, p, Mode::Afraid, m);
            w.fade_out(p, 5_000);
        } else {
            // §3.6 rev 11: the end of the link of a pet without `THING_AF_SUMMONED`: its base mode, at once.
            self.back_to_base(w, p, 0);
        }
    }

    /// The member's pets are released at a location change: every actor that
    /// follows it as a pet stops following it and is no longer its pet (the end of the link, §9.3).
    pub fn release_pets<W: AiWorld + ?Sized>(&self, w: &W, m: Id) {
        let pets = self.get(m, |b| b.pets.clone()).unwrap_or_default();
        for p in pets {
            self.unlink_pet(w, p);
        }
        self.set(m, |b| b.pets.clear());
    }

    /// A master leaves the party: its slots of pets that no longer exist are emptied.
    pub fn master_left_party<W: AiWorld + ?Sized>(&self, w: &W, m: Id) {
        self.set(m, |b| b.pets.retain(|&p| w.exists(p)));
    }

    /// A pet's step, every 1,000 ms: at very low health a heal try (a started heal ends the step);
    /// with a target the pet attack step ([`Ai::pet_attack`]); then, unless that step started a cast or gave the
    /// attack order, and while the pet is free (no action or recoil, not dead), the follow of its master (factor 1,
    /// formation index 0: within a gap of 180 it stops walking, else it walks to its spot).
    pub(super) fn pet_step<W: AiWorld + ?Sized>(&self, w: &W, p: Id) {
        let now = w.now_ms();
        self.next_in(p, now, fixed::PET_STEP_MS);
        let Some(m) = self.get(p, |b| b.master) else {
            return;
        };
        if self.very_low_health(w, p) && self.try_heal_discipline(w, p) {
            return;
        }
        let t = self.target(p);
        if t != 0 && self.pet_attack(w, p, t, m) {
            return;
        }
        if !w.busy(p) && !w.flag(p, AiFlag::Dead) {
            self.follow(w, p, m, 1.0, Some(0));
        }
    }

    /// The pet attack step: no reach test, no random extra delay, no combat-flag test and no
    /// out-of-ammunition row. Its outcomes by precedence (B: the time of the last blocked cast group the cast attempt
    /// reached, else `attackRate`): the master farther than the break-off distance 500 or an invalid target:
    /// the target is dropped (the mode stays), next step at once; an ignored target or no weapon: dropped,
    /// after 100 ms; a started cast or item use: the step ends, next B or 500 ms; a ranged weapon out of
    /// its line of fire: the sideways move of §11.2 with its draws and times (its friend or dead drop sends the pet to
    /// its stored base mode at once); otherwise the attack order at any distance with the attack-mode draw and the
    /// attack event, the step ends, next B. Whether the step ended (a cast or the attack order).
    fn pet_attack<W: AiWorld + ?Sized>(&self, w: &W, p: Id, t: Id, m: Id) -> bool {
        let now = w.now_ms();
        let Some(cfg) = self.config(p) else {
            return false;
        };
        let far = m == 0 || !w.exists(m) || dist(w.position(p), w.position(m)) > fixed::BREAK_OFF;
        if far || !living_actor(w, p, t) {
            self.set(p, |b| b.target = 0);
            self.next_in(p, now, 0);
            return false;
        }
        if self.ignored(w, p, t) || !w.has_weapon(p) {
            self.set(p, |b| b.target = 0);
            self.next_in(p, now, 100);
            return false;
        }
        // §7.1 rev 10: a pet's casts use the threat category of its last computation (from before its link).
        let attack_rate = cfg.attack_rate.max(0) as u64;
        match self.cast_choice(w, p, t, false) {
            super::cast::CastOutcome::Item => return true,
            super::cast::CastOutcome::Discipline => {
                self.next_in(p, now, self.blocked.get().unwrap_or(attack_rate));
                return true;
            }
            super::cast::CastOutcome::None => {}
        }
        let b = self.blocked.get().unwrap_or(attack_rate);
        if w.out_of_line_of_fire(p, t) {
            self.sideways(w, p, t);
            return false;
        }
        self.attack_order(w, p, t, cfg.attack_rate, cfg.attack_alt, Some(b));
        true
    }
}
