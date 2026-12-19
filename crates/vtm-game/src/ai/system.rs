//! The AI system: the brains of one game, their think steps, targets and wake-up, back to base,
//! the event broadcast, the direct notifications and the party alert.
//!
//! The mode steps live in the sibling modules: enemies (`enemy`), pedestrians (`ped`), party members (`party`),
//! effect modes and pets (`modes`), discipline and item use (`cast`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use vtm_platform::draws::fam;

use vtm_script::natives::actor::AiState;

use crate::rpg::combat::types::unit;
use crate::rpg::combat::world::AiNotice;

use super::brain::Brain;
use super::config::AiConfig;
use super::consts::{MainBits, MindBits, Mode, Stance, effect, fixed};
use super::perception::{Thresholds, detects, dist, is_friend, living_actor, sees};
use super::world::{AiFlag, AiWorld, Id, Pace};

/// An AI event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Attacked,
    Damaged,
    Killed,
    Aggression,
    FearAlarm,
    FrenzyAlarm,
    Attack,
    CastHeal,
    CastBuff,
    CastDamage,
    CastSpecial,
    StepAside,
}

/// The AI of one game: every brain, keyed by its actor's id.
pub struct Ai {
    brains: RefCell<BTreeMap<Id, Brain>>,
    /// The master flag bits.
    pub main: MainBits,
    /// The class mind-flag bits.
    pub mind: MindBits,
    /// B of `ai` §11.2 rev 10: the next-step time (ms) set by the last blocked cast group the current decision
    /// reached, `None` when it reached none.
    pub(super) blocked: std::cell::Cell<Option<u64>>,
}

impl Default for Ai {
    fn default() -> Ai {
        Ai::new(MainBits::default(), MindBits::default())
    }
}

/// One draw u (conventions), counted under its rule `family` in the attributed draw record.
pub(super) fn draw<W: AiWorld + ?Sized>(w: &W, family: &'static str) -> f64 {
    let _f = vtm_platform::draws::family(family);
    unit(w.next_rand())
}

impl Ai {
    pub fn new(main: MainBits, mind: MindBits) -> Ai {
        Ai {
            brains: RefCell::new(BTreeMap::new()),
            main,
            mind,
            blocked: std::cell::Cell::new(None),
        }
    }

    // ---- brain access (no borrow is held across a world call) ----

    /// Reads a brain.
    pub fn get<R>(&self, a: Id, f: impl FnOnce(&Brain) -> R) -> Option<R> {
        self.brains.borrow().get(&a).map(f)
    }

    /// Changes a brain (nothing without one).
    pub fn set(&self, a: Id, f: impl FnOnce(&mut Brain)) {
        if let Some(b) = self.brains.borrow_mut().get_mut(&a) {
            f(b);
        }
    }

    pub fn has_brain(&self, a: Id) -> bool {
        self.brains.borrow().contains_key(&a)
    }

    /// The ids of every brain, in id order.
    pub fn ids(&self) -> Vec<Id> {
        self.brains.borrow().keys().copied().collect()
    }

    pub fn mode(&self, a: Id) -> Option<Mode> {
        self.get(a, |b| b.mode)
    }

    /// The brain is frenzied, mesmerised, dazed or afraid (modes 9–12), dominated or a pet's: the player's
    /// clicks are refused and the repeats of the held buttons wait (`hud` rev 7 §13.6, `movement` rev 5
    /// §3.6, `combat` rev 10 §3.5). False without a brain.
    pub fn input_barred(&self, a: Id) -> bool {
        self.get(a, |b| {
            b.mode.thinks_when_controlled() || b.dominated_by != 0 || b.master != 0
        })
        .unwrap_or(false)
    }

    pub fn target(&self, a: Id) -> Id {
        self.get(a, |b| b.target).unwrap_or(0)
    }

    pub(super) fn config(&self, a: Id) -> Option<Rc<AiConfig>> {
        self.get(a, |b| b.config.clone())
    }

    pub(super) fn next_in(&self, a: Id, now: u64, ms: u64) {
        self.set(a, |b| b.next_ms = now + ms);
    }

    // ---- creation ----

    /// Creates the brain of an actor or player whose template names a readable AI class: start mode and base
    /// mode, the class disciplines learned in file order (an instance the actor has keeps its place and takes the
    /// class level), then a non-player actor's quick slots numbered over its list order (§3.8 rev 13: at the
    /// creation slots 0..5 in the reverse of the file order; after a load, on top of the restored instances), the
    /// pedestrian's interest-point run and, for a flyer without points, the first record of the world's table.
    pub fn create<W: AiWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        config: Rc<AiConfig>,
        interest: Vec<[f32; 3]>,
        fly_fallback: Option<[f32; 3]>,
    ) {
        let player = w.is_player_character(a);
        for d in &config.disciplines {
            w.learn_discipline(a, &d.name, d.level, None);
        }
        if !player && !config.disciplines.is_empty() {
            w.number_quick_slots(a);
        }
        let mut b = Brain::new(config, player, w.now_ms());
        // §4.6, §10.1 rev 10: the position and rotation the actor had when it was brought alive; §3.8 rev 11: after a
        // load, that pose as restored with the thing (not its restored position).
        (b.birth_pos, b.birth_angles) = w.birth_pose(a);
        b.interest = interest;
        b.fly_fallback = fly_fallback;
        self.brains.borrow_mut().insert(a, b);
    }

    /// The brain goes with its actor.
    pub fn remove(&self, a: Id) {
        self.brains.borrow_mut().remove(&a);
        for b in self.brains.borrow_mut().values_mut() {
            b.pets.retain(|&p| p != a);
            if b.master == a {
                b.master = 0;
            }
        }
    }

    /// What the AI natives read. The target is reported when it is an actor or player of the
    /// actor's world (alive or not).
    pub fn state<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> Option<AiState> {
        let (mode, target, locked, master, pets, mind) = self.get(a, |b| {
            (
                b.mode,
                b.target,
                b.locked,
                b.master,
                b.pets.len(),
                b.config.mind_flags,
            )
        })?;
        let shown =
            if target != 0 && w.exists(target) && w.is_actor(target) && w.same_world(a, target) {
                target
            } else {
                0
            };
        Some(AiState {
            mode: mode.value(),
            target: shown,
            locked,
            master,
            pets: pets as i32,
            mind_flags: mind as i32,
        })
    }

    // ---- thinking ----

    /// Whether the brain may take a think step now, its time aside.
    pub fn may_think<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        let Some((mode, master, dominated)) = self.get(a, |b| (b.mode, b.master, b.dominated_by))
        else {
            return false;
        };
        if w.flag(a, AiFlag::Dead) || w.flag(a, AiFlag::Conversation) || w.flag(a, AiFlag::AiPaused)
        {
            return false;
        }
        let word = w.main_flags();
        if word & (self.main.paused | self.main.stop_all) != 0 {
            return false;
        }
        if !w.in_running_world(a) {
            return false;
        }
        let controlled = w.controlled() == a;
        if (controlled || dominated != 0) && !mode.thinks_when_controlled() && master == 0 {
            return false;
        }
        true
    }

    /// The actor's update (group A of contract §7.1): the idle-fidget check, then the think step when its
    /// time has come and the gates of §3.3 hold.
    pub fn update<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        if !self.has_brain(a) {
            return;
        }
        self.fidget(w, a);
        let now = w.now_ms();
        let due = self.get(a, |b| b.next_ms <= now).unwrap_or(false);
        if due && self.may_think(w, a) {
            self.step(w, a);
        }
    }

    /// Updates every brain in id order. (The engine updates the things of a world once per frame in the reverse
    /// order of their entry into the world, `ai` §4.3 rev 6, and calls [`Ai::update`] in that order.)
    pub fn update_all<W: AiWorld + ?Sized>(&self, w: &W) {
        for a in self.ids() {
            self.update(w, a);
        }
    }

    /// §3.4: at most every 4,000 ms (also while the AI is paused), a living actor that is not in a conversation and
    /// is idle plays its idle motion with chance 0.2 and checks again after 30,000 ms; a busy actor takes no draw. A
    /// check is due in the first update whose game time is above the stored time (rev 5: 122 / 910 frames under the
    /// pinned 33 ms clock); the first one in the actor's first update.
    fn fidget<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        let due = self
            .get(a, |b| b.fidget_next.is_none_or(|t| now > t))
            .unwrap_or(false);
        if !due || w.flag(a, AiFlag::Dead) || w.flag(a, AiFlag::Conversation) {
            return;
        }
        // §3.4 rev 16: "no action running" includes the wake-up hold of §3.5.
        let idle = !w.busy(a)
            && self.held(a, now).is_none()
            && !w.walking(a)
            && !w.flag(a, AiFlag::Restrained);
        let mut next = fixed::FIDGET_CHECK_MS;
        if idle && draw(w, fam::AI_IDLE_FIDGET) < fixed::FIDGET_CHANCE {
            w.play_idle(a);
            next = fixed::FIDGET_PAUSE_MS;
        }
        self.set(a, |b| b.fidget_next = Some(now + next));
    }

    /// One think step by mode.
    pub fn step<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let Some(mode) = self.mode(a) else {
            return;
        };
        self.note_home(w, a);
        let now = w.now_ms();
        match mode {
            Mode::Party => self.party_step(w, a),
            Mode::Pet => self.pet_step(w, a),
            Mode::Enemy => self.enemy_step(w, a),
            Mode::EnemySearch => self.search_step(w, a),
            Mode::Pursuit => self.pursuit_step(w, a),
            Mode::PedWander => self.ped_step(w, a),
            Mode::PedFly => self.fly_step(w, a),
            Mode::Frenzied => self.frenzied_step(w, a),
            Mode::Mesmerized => self.mesmerized_step(w, a),
            Mode::Dazed => self.dazed_step(w, a),
            Mode::Afraid => self.afraid_step(w, a),
            Mode::Possessing => self.possessing_step(w, a),
            Mode::Majesty => self.majesty_step(w, a),
            Mode::Idle | Mode::Asleep | Mode::Neutral => self.next_in(a, now, 1_000),
        }
    }

    // ---- target, wake-up, back to base ----

    /// Sets the brain's target: the actor itself is ignored; a thing that is not a living actor or player of
    /// the actor's world clears it. Setting restarts the target timers and makes the next step due at once; the
    /// master's idle pets get the same target; the first target wakes the brain.
    pub fn set_target<W: AiWorld + ?Sized>(&self, w: &W, a: Id, t: Id) {
        if t == a || !self.has_brain(a) {
            return;
        }
        let chosen = Some(t).filter(|&x| living_actor(w, a, x)).unwrap_or(0);
        let at = w.now_ms();
        self.set(a, |b| b.aim_at(chosen, at));
        if chosen == 0 {
            // §3.5 rev 13 (D): a thing given as the first target that the brain refuses (dead, in another world)
            // still wakes it.
            if t != 0 && w.exists(t) && !self.get(a, |b| b.woken).unwrap_or(true) {
                self.wake(w, a, t);
            }
            return;
        }
        let t = chosen;
        let pets = self.get(a, |b| b.pets.clone()).unwrap_or_default();
        for p in pets {
            let free = self
                .get(p, |b| b.mode.effect_rank().is_none() && b.dominated_by == 0)
                .unwrap_or(false);
            if free {
                self.set_target(w, p, t);
            }
        }
        if !self.get(a, |b| b.woken).unwrap_or(true) {
            self.wake(w, a, t);
        }
    }

    /// `AISetTarget`: the target, then mode `AI_MODE_ENEMY` even when refused or locked.
    pub fn native_set_target<W: AiWorld + ?Sized>(&self, w: &W, a: Id, t: Id) {
        self.set_target(w, a, t);
        self.set(a, |b| b.mode = Mode::Enemy);
    }

    /// Wake-up: the actor's standard motion is requested on the base layer (`animation` §9.1, chosen
    /// with the brain's mode before the target: the weapon type counts only when the brain already was in
    /// `AI_MODE_ENEMY`; a base clip that already is the chosen clip runs on, an idle fidget is cut) and `vox_wakeup`
    /// plays; an actor with `THING_AF_STARTHIDDEN` plays `MOTION_AWAKEN` and loses the flag; the actor may not act for
    /// max(`wakeupDelay`, the awaken motion's length); the next step is `wakeupDelay` later; the scripts receive
    /// `awaken(actor, cause)`. Once per brain (a load gives a fresh one, §3.8). Revisions 1–12 said "its idle motion".
    pub fn wake<W: AiWorld + ?Sized>(&self, w: &W, a: Id, cause: Id) {
        let Some((delay, enemy)) = self.get(a, |b| {
            (b.config.wakeup_delay.max(0) as u64, b.mode == Mode::Enemy)
        }) else {
            return;
        };
        self.set(a, |b| b.woken = true);
        let now = w.now_ms();
        w.request_standard(a, enemy);
        w.bark(a, "vox_wakeup");
        let mut motion = 0;
        if w.flag(a, AiFlag::StartHidden) {
            motion = u64::from(w.play_awaken(a).unwrap_or(0));
            w.set_flag(a, AiFlag::StartHidden, false);
        }
        self.hold(w, a, now + delay.max(motion));
        self.next_in(a, now, delay);
        w.awaken(a, cause);
    }

    /// The wake-up hold: the actor may not act until `until_ms`. Rev 15: the hold is a busy time like a running
    /// action for every busy test of §4.3 and §8 ([`Ai::held`]).
    pub(super) fn hold<W: AiWorld + ?Sized>(&self, w: &W, a: Id, until_ms: u64) {
        self.set(a, |b| b.hold_until = until_ms);
        w.hold(a, until_ms);
    }

    /// The end of the actor's wake-up hold while it lasts at `now`, else `None`.
    pub fn held(&self, a: Id, now: u64) -> Option<u64> {
        self.get(a, |b| b.hold_until).filter(|&t| now < t)
    }

    /// Back to base: the stored base mode (the start mode, never `AI_MODE_PET`; also for a linked pet,
    /// which stays linked), no target, the next step after `delay_ms`: the end of a fight or a pursuit and the
    /// sideways move's friend or dead drop (at once), the party step's drop of an ignored target (100 ms), a
    /// domination (at once), the end of a pet link (at once).
    pub fn back_to_base<W: AiWorld + ?Sized>(&self, w: &W, a: Id, delay_ms: u64) {
        let now = w.now_ms();
        self.set(a, |b| {
            b.mode = b.base;
            b.target = 0;
            b.next_ms = now + delay_ms;
        });
    }

    /// The end of an effect mode (§3.6 rev 11: frenzied, mesmerised, dazed, afraid, majesty; by the end of the
    /// effect or by the mode's own step without a target): `AI_MODE_PET` for a linked pet, else the base mode; no
    /// target; the next step after 100 ms.
    pub fn effect_mode_end<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        self.set(a, |b| {
            b.mode = b.return_mode();
            b.target = 0;
            b.next_ms = now + 100;
        });
    }

    /// Revival: the base mode (not `AI_MODE_PET`) without target; lock, pet and domination marks cleared; the
    /// wake-up state is kept.
    pub fn revived<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let master = self.get(a, |b| b.master).unwrap_or(0);
        if master != 0 {
            self.set(master, |m| m.pets.retain(|&p| p != a));
        }
        let now = w.now_ms();
        self.set(a, |b| {
            b.mode = b.base;
            b.target = 0;
            b.locked = false;
            b.master = 0;
            b.dominated_by = 0;
            b.next_ms = now;
        });
    }

    /// The mode lock.
    pub fn set_locked(&self, a: Id, locked: bool) {
        self.set(a, |b| b.locked = locked);
    }

    // ---- helpers shared by the steps ----

    /// A party character's stance (s of §7.1), `None` for everyone else.
    pub(super) fn stance_of<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> Option<Stance> {
        (w.flag(a, AiFlag::Party) && w.is_player_character(a)).then(|| w.stance(a))
    }

    /// The thresholds of §7.1 for the actor.
    pub(super) fn with_thresholds<W: AiWorld + ?Sized, R>(
        &self,
        w: &W,
        a: Id,
        f: impl FnOnce(&Thresholds<'_>) -> R,
    ) -> Option<R> {
        let config = self.config(a)?;
        let t = Thresholds {
            config: &config,
            stance: self.stance_of(w, a),
        };
        Some(f(&t))
    }

    pub(super) fn very_low_health<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        self.with_thresholds(w, a, |t| t.very_low_health(w, a))
            .unwrap_or(false)
    }

    pub(super) fn low_health<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        self.with_thresholds(w, a, |t| t.low_health(w, a))
            .unwrap_or(false)
    }

    pub(super) fn low_blood<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        self.with_thresholds(w, a, |t| t.low_blood(w, a))
            .unwrap_or(false)
    }

    /// A party character (`THING_AF_PARTY` on a player).
    pub(super) fn is_party_character<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        a != 0 && w.is_player_character(a) && w.flag(a, AiFlag::Party)
    }

    /// Guard-style class (`searchStyle` 1).
    pub(super) fn guard_style(&self, a: Id) -> bool {
        self.get(a, |b| b.config.guard_style()).unwrap_or(false)
    }

    /// `natives actor` rev 19 §4.5: a dead actor revived is first put back at the place it was brought alive at
    /// when its brain's base mode is `AI_MODE_PEDWANDER` or its AI type has the guard search style (`searchStyle` 1).
    pub fn returns_home_at_revival(&self, a: Id) -> bool {
        self.get(a, |b| b.base == Mode::PedWander || b.config.guard_style())
            .unwrap_or(false)
    }

    /// A pedestrian walker (base mode `AI_MODE_PEDWANDER`).
    pub(super) fn ped_walker(&self, a: Id) -> bool {
        self.get(a, |b| b.base == Mode::PedWander).unwrap_or(false)
    }

    /// Ignored: no brain, a friend, `THING_AF_NEUTRAL` or `THING_AF_TALKTO`, being fed upon by a friend
    /// of the observer other than the observer; for a party member (a player-kind actor of the party) also a
    /// mesmerised actor (mode 10) whose own target is a friend of the member.
    pub fn ignored<W: AiWorld + ?Sized>(&self, w: &W, a: Id, t: Id) -> bool {
        if !self.has_brain(t)
            || is_friend(w, a, t)
            || w.flag(t, AiFlag::Neutral)
            || w.flag(t, AiFlag::TalkTo)
        {
            return true;
        }
        // Rev 20: a victim fed upon (normal or gentle feed) by a friend of the observer that is not the
        // observer itself.
        let feeder = w.feeder_of(t);
        if feeder != 0 && feeder != a && is_friend(w, a, feeder) {
            return true;
        }
        if self.is_party_character(w, a) {
            let (mode, tt) = self
                .get(t, |b| (b.mode, b.target))
                .unwrap_or((Mode::Idle, 0));
            if mode == Mode::Mesmerized && tt != 0 && is_friend(w, a, tt) {
                return true;
            }
        }
        false
    }

    /// The nearest of `cands` (ties: the first).
    pub(super) fn nearest<W: AiWorld + ?Sized>(w: &W, a: Id, cands: &[Id]) -> Option<Id> {
        let p = w.position(a);
        let mut best: Option<(f32, Id)> = None;
        for &c in cands {
            let d = dist(p, w.position(c));
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, c));
            }
        }
        best.map(|(_, c)| c)
    }

    // ---- events ----

    /// Broadcasts an event from `sender` to every brain within `radius` of the sender's position, the sender's own
    /// brain excepted, at once. Not delivered when the sender has no sector; the frenzy alarm is never delivered.
    pub fn broadcast<W: AiWorld + ?Sized>(
        &self,
        w: &W,
        sender: Id,
        ev: Event,
        radius: f32,
        subject: Id,
    ) {
        if ev == Event::FrenzyAlarm || !w.has_sector(sender) {
            return;
        }
        let centre = w.position(sender);
        for r in w.actors_within(sender, centre, radius) {
            if r == sender || !self.has_brain(r) {
                continue;
            }
            self.receive(w, r, sender, ev, subject);
        }
    }

    /// Only the companion in the way should move. Leave the rest of the formation alone.
    pub fn ask_to_yield<W: AiWorld + ?Sized>(&self, w: &W, sender: Id, member: Id) {
        if member != w.controlled()
            && self.mode(member) == Some(Mode::Party)
            && !w.busy(member)
            && !w.walking(member)
            && !w.flag(member, AiFlag::Dead)
            && !w.flag(member, AiFlag::Restrained)
        {
            self.receive(w, member, sender, Event::StepAside, 0);
        }
    }

    /// The reaction of a receiving brain.
    fn receive<W: AiWorld + ?Sized>(&self, w: &W, r: Id, sender: Id, ev: Event, subject: Id) {
        let now = w.now_ms();
        match ev {
            Event::Damaged | Event::Killed => {
                if subject != 0
                    && living_actor(w, r, subject)
                    && !detects(w, r, subject)
                    && self.is_party_character(w, sender) == self.is_party_character(w, r)
                {
                    // §6.2 rev 30: the forced sense cast, then the next step 1,000 ms ahead either way.
                    self.forced_sense(w, r);
                    self.next_in(r, now, 1_000);
                }
            }
            Event::Aggression => {
                if self.ped_walker(r) {
                    self.enter_mode(w, r, Mode::Afraid, sender);
                } else if self.guard_style(r) && w.main_flags() & self.main.no_guard_search == 0 {
                    self.set_target(w, r, sender);
                    self.set(r, |b| {
                        b.mode = Mode::Enemy;
                        b.next_ms = now + 200;
                    });
                }
            }
            Event::FearAlarm => {
                let sender_ok = self.ped_walker(sender) || self.guard_style(sender);
                if !sender_ok || self.target(r) != 0 {
                    return;
                }
                let st = self.target(sender);
                if st == 0 {
                    return;
                }
                if self.guard_style(r) && w.main_flags() & self.main.no_guard_search == 0 {
                    self.set_target(w, r, st);
                    self.set(r, |b| b.mode = Mode::Enemy);
                } else if self.ped_walker(r) {
                    self.enter_mode(w, r, Mode::Afraid, st);
                }
            }
            Event::Attack | Event::CastDamage => {
                let st = self.target(sender);
                if self.guard_style(sender)
                    && self.guard_style(r)
                    && self.target(r) == 0
                    && st != 0
                    && w.main_flags() & self.main.no_guard_search == 0
                {
                    self.set_target(w, r, st);
                    self.set(r, |b| b.mode = Mode::Enemy);
                }
                // Rev 6: a guard-style sender never alerts a party (although its base mode is enemy search).
                if ev == Event::Attack
                    && !self.guard_style(sender)
                    && self
                        .get(sender, |b| b.base == Mode::EnemySearch)
                        .unwrap_or(false)
                    && self.is_party_character(w, st)
                {
                    self.party_alert(w, st, r, false);
                }
            }
            Event::StepAside => {
                if self.is_party_character(w, sender)
                    && self.is_party_character(w, r)
                    && !w.flag(r, AiFlag::Feeding)
                {
                    self.set(r, |b| {
                        b.step_aside_from = Some(sender);
                        b.next_ms = now;
                    });
                }
            }
            Event::Attacked
            | Event::FrenzyAlarm
            | Event::CastHeal
            | Event::CastBuff
            | Event::CastSpecial => {}
        }
    }

    // ---- direct notifications ----

    /// Combat's notices.
    pub fn notice<W: AiWorld + ?Sized>(&self, w: &W, a: Id, n: AiNotice) {
        match n {
            AiNotice::Attacked { by } => self.attacked(w, a, by),
            AiNotice::Damaged { by, amount } => self.damaged(w, a, by, amount),
            AiNotice::Killed { by } => self.killed(w, a, by),
            AiNotice::TurnOn { target } => self.panics(w, a, target),
        }
    }

    /// The attacker an event stands for: a projectile or explosion stands for its owner (resolved by the caller);
    /// 0 when it is not an actor.
    fn attacker<W: AiWorld + ?Sized>(w: &W, by: Id) -> Id {
        if by != 0 && w.exists(by) && w.is_actor(by) {
            by
        } else {
            0
        }
    }

    /// Attacked by an actor (a strike that failed its hit roll, a feed attempt, a discipline with flag 0x20): the
    /// broadcast "attacked" event, the reaction by mode, then the attacker's aggression event.
    pub fn attacked<W: AiWorld + ?Sized>(&self, w: &W, a: Id, by: Id) {
        let by = Self::attacker(w, by);
        if by == 0 || by == a {
            return;
        }
        self.broadcast(w, a, Event::Attacked, fixed::R_ATTACKED, by);
        self.attacked_reaction(w, a, by);
        self.broadcast(w, by, Event::Aggression, fixed::R_AGGRESSION, 0);
    }

    /// The reaction of §6.3 "attacked by an actor" (no broadcast).
    fn attacked_reaction<W: AiWorld + ?Sized>(&self, w: &W, a: Id, by: Id) {
        if w.is_player_character(a) && w.is_player_character(by) {
            return;
        }
        let Some((mode, master)) = self.get(a, |b| (b.mode, b.master)) else {
            return;
        };
        if mode == Mode::Party || (master != 0 && self.is_party_character(w, master)) {
            let alerting = if mode == Mode::Party { a } else { master };
            self.party_alert(w, alerting, by, false);
            return;
        }
        match mode {
            Mode::Enemy | Mode::Pursuit => {
                if self.low_health(w, a) {
                    self.enter_mode(w, a, Mode::Afraid, by);
                }
            }
            Mode::PedWander => {
                self.enter_mode(w, a, Mode::Afraid, by);
            }
            Mode::EnemySearch => {
                if self.low_health(w, a) {
                    self.enter_mode(w, a, Mode::Afraid, by);
                } else {
                    self.set_target(w, a, by);
                    self.set(a, |b| b.mode = Mode::Enemy);
                }
            }
            Mode::Afraid => self.set_target(w, a, by),
            _ => {}
        }
    }

    /// Damage that got through: the broadcasts, the "attacked" reaction for the attacker, then
    /// the damage reactions by mode.
    pub fn damaged<W: AiWorld + ?Sized>(&self, w: &W, a: Id, by: Id, amount: f32) {
        let by = Self::attacker(w, by);
        let alive = !w.flag(a, AiFlag::Dead);
        if by != 0 && by != a && alive {
            self.broadcast(w, a, Event::Attacked, fixed::R_ATTACKED, by);
        }
        self.broadcast(w, a, Event::Damaged, fixed::R_ATTACKED, by);
        if !self.has_brain(a) {
            return;
        }
        let now = w.now_ms();
        if by == 0 || by == a {
            // Damage without attacker on a party character apart from the controlled character.
            let c = w.controlled();
            // Rev 21: "apart" is a centre distance above the sum of the two radii.
            if self.is_party_character(w, a)
                && c != 0
                && c != a
                && super::perception::gap(w, a, c) > 0.0
            {
                // `movement` rev 13 §3.1: the point beside the controlled character, with the floor ray of
                // the controlled character's shape as the goal polygon; without one no order.
                let q = w.point_beside(a, c);
                if let Some(f) = w.floor_as(c, q) {
                    w.walk_on(a, q, f, Pace::Run, true);
                }
                self.next_in(a, now, 1_500);
            }
            return;
        }
        if alive {
            self.attacked_reaction(w, a, by);
            self.broadcast(w, by, Event::Aggression, fixed::R_AGGRESSION, 0);
        }
        let (mode, target) = self
            .get(a, |b| (b.mode, b.target))
            .unwrap_or((Mode::Idle, 0));
        let high = self
            .with_thresholds(w, a, |t| t.high_damage(w, a, amount))
            .unwrap_or(false);
        let new_attacker = target != by;
        match mode {
            Mode::Party if new_attacker && high => {
                self.set_target(w, a, by);
                self.party_alert(w, a, by, false);
            }
            Mode::Enemy if new_attacker && high => self.set_target(w, a, by),
            Mode::Pursuit if new_attacker && high => {
                self.set_target(w, a, by);
                self.set(a, |b| b.mode = Mode::Enemy);
            }
            Mode::Mesmerized if draw(w, fam::AI_DAMAGE_NOTICE) < 0.9 => {
                w.end_effects(a, effect::MESMERIZED);
                self.effect_ended(w, a, effect::MESMERIZED);
                let base = self.get(a, |b| b.base).unwrap_or(Mode::Idle);
                if base == Mode::PedWander {
                    self.enter_mode(w, a, Mode::Afraid, by);
                } else if base == Mode::EnemySearch {
                    self.set_target(w, a, by);
                    self.set(a, |b| b.mode = Mode::Enemy);
                }
            }
            _ => {}
        }
    }

    /// Death: the killed event and the killer's aggression event.
    pub fn killed<W: AiWorld + ?Sized>(&self, w: &W, a: Id, by: Id) {
        let by = Self::attacker(w, by);
        self.broadcast(w, a, Event::Killed, fixed::R_ATTACKED, by);
        if by != 0 {
            self.broadcast(w, by, Event::Aggression, fixed::R_AGGRESSION, 0);
        }
    }

    /// A beheaded actor that panics: afraid of its attacker even when locked, and locked from then on.
    pub fn panics<W: AiWorld + ?Sized>(&self, w: &W, a: Id, attacker: Id) {
        if !self.has_brain(a) {
            return;
        }
        self.set(a, |b| b.locked = false);
        self.enter_mode(w, a, Mode::Afraid, attacker);
        self.set(a, |b| b.locked = true);
    }

    /// A discipline took effect (§6.2 aggression with `game.ndd` flag 0x10000, radius 1,000; §6.3 an attack with
    /// flag 0x20 on its target).
    pub fn cast_took_effect<W: AiWorld + ?Sized>(&self, w: &W, caster: Id, target: Id, flags: u32) {
        if flags & 0x20 != 0 && target != 0 && target != caster && w.is_actor(target) {
            self.attacked(w, target, caster);
        }
        if flags & 0x10000 != 0 {
            self.broadcast(w, caster, Event::Aggression, fixed::R_CAST_AGGRESSION, 0);
        }
    }

    /// The controlled character orders an attack on an actor: the party is alerted; against a
    /// pedestrian walker or a guard-style actor only when the order is forced.
    pub fn party_order<W: AiWorld + ?Sized>(&self, w: &W, target: Id, forced: bool) {
        let c = w.controlled();
        if c == 0 || !w.is_actor(target) {
            return;
        }
        if !forced && (self.ped_walker(target) || self.guard_style(target)) {
            return;
        }
        self.party_alert(w, c, target, forced);
    }

    /// The controlled character orders a discipline with `game.ndd` flag 0x20 on an actor: the
    /// party is alerted whatever the target, forced or not as the order is.
    pub fn party_discipline_order<W: AiWorld + ?Sized>(&self, w: &W, target: Id, forced: bool) {
        let c = w.controlled();
        if c == 0 || !w.is_actor(target) {
            return;
        }
        self.party_alert(w, c, target, forced);
    }

    /// The controlled character's attack reaches its swing (the attack motion starts) on `target`: on
    /// an actor, or a player that is not a party character, the party is alerted against it, unforced, whatever kind
    /// of actor it is (the controlled character's own brain takes the alert's current choice at once, §11.5: the
    /// swung-at actor unless the members before it in slot order left another choice, wording rev 10).
    ///
    /// Rev 27: the alert is made when the swing starts, before its grab-throw test (a swing that becomes a grab-throw
    /// alerts too); it needs the controlled character to have a brain, one without a brain makes no alert.
    pub fn controlled_swing<W: AiWorld + ?Sized>(&self, w: &W, target: Id) {
        let c = w.controlled();
        if c == 0
            || !self.has_brain(c)
            || target == 0
            || target == c
            || !w.exists(target)
            || !w.is_actor(target)
        {
            return;
        }
        self.party_alert(w, c, target, false);
    }

    // ---- party alert ----

    /// Raises a party alert against threat `t` from the alerting character `from`: one current choice
    /// C, T at the start, carried from member to member in slot order. Members left out take no part; the controlled
    /// character takes C; any other member has a proposal P (the pick's candidate when its draw is below 0.66 and the
    /// candidate is an actor in enemy-search base mode, else C) and, visibility judged from the alerting character,
    /// takes P (C = P), or T when P is not seen, P ≠ T and T is seen (C = T), or nothing (C = P). Rev 10: a member
    /// left out never draws; the members are taken one after the other, so a member's draws come after everything
    /// the earlier members' target-taking caused (wake-up barks, their pets' targets).
    pub fn party_alert<W: AiWorld + ?Sized>(&self, w: &W, from: Id, t: Id, forced: bool) {
        if t == 0 || !w.is_actor(t) || (w.is_player_character(t) && w.flag(t, AiFlag::Party)) {
            return;
        }
        let controlled = w.controlled();
        let unforced = !forced && !self.very_low_health(w, from);
        let mut query: Option<Vec<Id>> = None;
        let mut c = t;
        for m in w.party() {
            // Members left out: no change, no draw.
            if !self.has_brain(m) || !w.party_active(m) {
                continue;
            }
            if w.flag(m, AiFlag::Feeding) && !forced {
                continue;
            }
            if m != from && !w.stance(m).joins_alerts() {
                continue;
            }
            if m != controlled && dist(w.position(m), w.position(from)) > fixed::ALERT_RANGE {
                continue;
            }
            if m != controlled && self.target(m) != 0 && unforced {
                continue;
            }
            if m == controlled {
                // The controlled character takes the current choice, seen or not; no draw, C unchanged.
                if c != 0 {
                    self.set_target(w, m, c);
                }
                continue;
            }
            let mut p = c;
            if m != from && unforced && draw(w, fam::AI_PARTY_ALERT) < fixed::ALERT_CHANCE {
                // The sphere query of §5.6 from T's sector, made once per alert at the first member that needs it;
                // each member draws its own index into the found things (rev 8). An empty result leaves P = C
                // (implementation-defined, the recommended choice).
                let near = query.get_or_insert_with(|| {
                    w.actors_only_within(t, w.position(t), fixed::ALERT_PICK_RANGE)
                });
                if !near.is_empty() {
                    let i = ((draw(w, fam::AI_PARTY_ALERT) * near.len() as f64) as usize)
                        .min(near.len() - 1);
                    let pick = near[i];
                    if self
                        .get(pick, |b| b.base == Mode::EnemySearch)
                        .unwrap_or(false)
                    {
                        p = pick;
                    }
                }
            }
            // The outcome, visibility judged from the alerting character (quirk).
            if p != 0 && sees(w, from, p, None) {
                self.set_target(w, m, p);
                c = p;
            } else if p != t && sees(w, from, t, None) {
                self.set_target(w, m, t);
                c = t;
            } else {
                c = p;
            }
        }
    }

    // ---- feeding ----

    /// A feed started: the victim's brain takes the
    /// feeder as its target (a first target wakes it, with the draws of the wake-up, §3.5) and raises the fear alarm.
    /// Made after the feeder's `kiss` foley, before the feeder's feed-time draw
    /// ([`Ai::feed_wait`]).
    pub fn feed_victim<W: AiWorld + ?Sized>(&self, w: &W, feeder: Id, victim: Id) {
        if self.has_brain(victim) {
            self.set_target(w, victim, feeder);
            self.broadcast(w, victim, Event::FearAlarm, fixed::R_FEED_ALARM, 0);
        }
    }

    /// The feeder's brain waits 4,000 + u × 5,000 ms (a party character 9,000 + u × 5,000) from the feed's start, u
    /// being the feed-time draw that every feeder with an AI class makes at the start.
    pub fn feed_wait<W: AiWorld + ?Sized>(&self, w: &W, feeder: Id, u: f64) {
        if !self.has_brain(feeder) {
            return;
        }
        let base = if self.is_party_character(w, feeder) {
            9_000.0
        } else {
            4_000.0
        };
        self.next_in(feeder, w.now_ms(), (base + u * 5_000.0) as u64);
    }

    /// A feed was refused, ended or the feeder stopped: the victim becomes afraid of the feeder when it is a
    /// pedestrian walker or guard-style, else it drops its target.
    pub fn feed_ended<W: AiWorld + ?Sized>(&self, w: &W, feeder: Id, victim: Id) {
        if !self.has_brain(victim) {
            return;
        }
        if self.ped_walker(victim) || self.guard_style(victim) {
            self.enter_mode(w, victim, Mode::Afraid, feeder);
        } else {
            self.set(victim, |b| b.target = 0);
        }
    }

    // ---- party orders ----

    /// The orders that stop members: a Ctrl+click walk order of the controlled
    /// character (the members with the follow flag) and the regroup button (every member). Each member given ends
    /// its action and stops walking and, unless its brain is frenzied, mesmerised, dazed, afraid, a pet or dominated,
    /// loses its target and thinks again 100 ms later. Switching the controlled character is not such an order: it
    /// changes no member's target, action or walk.
    pub fn members_stopped<W: AiWorld + ?Sized>(&self, w: &W, members: &[Id]) {
        let now = w.now_ms();
        for &m in members {
            w.cancel_action(m);
            w.stop(m);
            let kept = self
                .get(m, |b| {
                    b.mode.thinks_when_controlled() || b.master != 0 || b.dominated_by != 0
                })
                .unwrap_or(true);
            if !kept {
                self.set(m, |b| {
                    b.target = 0;
                    b.next_ms = now + 100;
                });
            }
        }
    }

    /// Setting one member's stance (not by the keys): `vox_attackmodeok` / `vox_neutralok` / `vox_defendmodeok` with
    /// chance 0.5.
    pub fn stance_answer<W: AiWorld + ?Sized>(&self, w: &W, a: Id, s: Stance) {
        if draw(w, fam::AI_STANCE_BARK) < 0.5 {
            w.bark(
                a,
                match s {
                    Stance::Attack => "vox_attackmodeok",
                    Stance::Neutral => "vox_neutralok",
                    Stance::Defend => "vox_defendmodeok",
                },
            );
        }
    }
}
