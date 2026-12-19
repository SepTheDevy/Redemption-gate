//! Combat decisions: the threat category, the disciplines and items the AI uses, their timers.

use crate::rpg::combat::types::ActorKind;
use vtm_platform::draws::fam;

use super::consts::{Mode, effect, fixed};
use super::perception::{dist, is_friend, power_rating, threat_category};
use super::system::{Ai, Event, draw};
use super::world::{AiWorld, DiscGroup, DiscInfo, Id};

/// The entry chosen at a time: entry (game time in ms) mod (number of entries).
fn by_time<T: Clone>(entries: &[T], now: u64) -> Option<T> {
    if entries.is_empty() {
        None
    } else {
        Some(entries[(now % entries.len() as u64) as usize].clone())
    }
}

impl Ai {
    /// The threat category of the actor's surroundings within `radius`: the sums run over the actors and
    /// players the sphere query finds, less the pets (linked to a master, or a released summoned pet); P_e over those
    /// that are not friends of the actor, P_f over its friends, the actor itself included. The controlled character,
    /// actors without a brain, AI-paused and dead actors count like any other.
    pub fn threat<W: AiWorld + ?Sized>(&self, w: &W, a: Id, radius: f32) -> u8 {
        let mut friends = power_rating(w, a);
        let mut enemies = 0;
        for c in w.actors_within(a, w.position(a), radius) {
            if c == a || !w.exists(c) || !w.is_actor(c) || self.is_pet(c) {
                continue;
            }
            if is_friend(w, a, c) {
                friends += power_rating(w, c);
            } else {
                enemies += power_rating(w, c);
            }
        }
        threat_category(friends, enemies)
    }

    /// A pet for the threat sums: linked to a master, or a released `THING_AF_SUMMONED` pet until it
    /// expires.
    pub(super) fn is_pet(&self, c: Id) -> bool {
        self.get(c, |b| b.master != 0 || b.released_pet)
            .unwrap_or(false)
    }

    /// The group bit of §7.2 rev 10 that blocks a group for the actor (the party bit for a player character, the
    /// enemy bit for every other actor), and the next-step time a reached blocked group sets.
    fn group_block<W: AiWorld + ?Sized>(&self, w: &W, a: Id, group: DiscGroup) -> (u32, u64) {
        let party = w.is_player_character(a);
        let m = &self.main;
        let pick = |p: u32, e: u32| if party { p } else { e };
        match group {
            DiscGroup::Heal => (pick(m.no_party_cast_heal, m.no_enemy_cast_heal), 1_000),
            DiscGroup::Buff => (pick(m.no_party_cast_buff, m.no_enemy_cast_buff), 1_000),
            DiscGroup::Damage => (pick(m.no_party_cast_damage, m.no_enemy_cast_damage), 250),
            DiscGroup::Summon | DiscGroup::Hide | DiscGroup::Sense | DiscGroup::Feed => {
                (pick(m.no_party_cast_special, m.no_enemy_cast_special), 250)
            }
            DiscGroup::Other => (0, 0),
        }
    }

    /// Whether the group is blocked by its AI flag; a reached blocked group makes none of its draws and
    /// sets the brain's next step to the group's time from now (B of §11.2), and the decision goes on.
    pub(super) fn group_blocked<W: AiWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        group: DiscGroup,
    ) -> bool {
        let (bit, ms) = self.group_block(w, a, group);
        if bit == 0 || w.main_flags() & bit == 0 {
            return false;
        }
        self.next_in(a, w.now_ms(), ms);
        self.blocked.set(Some(ms));
        true
    }

    /// The bit that blocks every use of the §7.2 table for the actor (`AIMAIN_FLAG_NOPARTYCAST` for a player
    /// character, `AIMAIN_FLAG_NOENEMYCAST` for every other actor).
    fn every_use_bit<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> u32 {
        if w.is_player_character(a) {
            self.main.no_party_cast
        } else {
            self.main.no_enemy_cast
        }
    }

    /// The pool a cost is paid from: blood, a human's mana.
    fn pool<W: AiWorld + ?Sized>(w: &W, a: Id) -> f32 {
        let p = w.pools(a);
        if w.actor_kind(a) == ActorKind::Human {
            p.mana
        } else {
            p.blood
        }
    }

    /// The disciplines of a group the actor can pay and whose distance range admits the target, each player
    /// quick-slot discipline entered five times.
    fn group_entries<W: AiWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        group: DiscGroup,
        target: Id,
    ) -> Vec<DiscInfo> {
        let blood = Self::pool(w, a);
        let factor = if w.has_effect(a, effect::COST) {
            w.effect_value(a, effect::COST)
        } else {
            1.0
        };
        let player = w.is_player_character(a);
        let d = (target != 0 && w.exists(target)).then(|| dist(w.position(a), w.position(target)));
        let mut out = Vec::new();
        for di in w.disciplines(a) {
            if DiscGroup::of_type(di.ai_type) != group || di.level < 0 {
                continue;
            }
            if di.cost * factor > blood {
                continue;
            }
            if let Some(d) = d
                && (d < di.min_dist || d > di.max_dist)
            {
                continue;
            }
            let n = if player && di.quick_slot.is_some() {
                5
            } else {
                1
            };
            for _ in 0..n {
                out.push(di.clone());
            }
        }
        out
    }

    /// Casts the chosen discipline of a group; the cast event on success. Whether the cast started.
    fn cast_group<W: AiWorld + ?Sized>(&self, w: &W, a: Id, group: DiscGroup, target: Id) -> bool {
        let now = w.now_ms();
        let entries = self.group_entries(w, a, group, target);
        let Some(d) = by_time(&entries, now) else {
            return false;
        };
        if self.is_party_character(w, a) && matches!(group, DiscGroup::Summon) {
            let blood = Self::pool(w, a);
            if blood - d.cost < 30.0 {
                return false;
            }
        }
        if self.is_party_character(w, a) && matches!(group, DiscGroup::Buff) {
            let s = w.stance(a).buff();
            if Self::pool(w, a) - d.cost < 30.0 / s {
                return false;
            }
        }
        let cast_target = match group {
            DiscGroup::Damage | DiscGroup::Feed => target,
            _ => 0,
        };
        if !w.cast(a, &d.name, cast_target) {
            return false;
        }
        let ev = match group {
            DiscGroup::Heal => Event::CastHeal,
            DiscGroup::Buff => Event::CastBuff,
            DiscGroup::Damage => Event::CastDamage,
            _ => Event::CastSpecial,
        };
        self.broadcast(w, a, ev, fixed::R_CAST, cast_target);
        true
    }

    /// Tries a group whose timer is due (with its chance roll); sets the timer as §7.2 states. Whether a cast started.
    /// `neutral dump` rev 23 §6.7: the feed group's own draws (its chance roll and its postponement) are counted
    /// under the feed attempt wherever the group is reached (rank 8, a passing rank-9 draw); every other group's under
    /// the discipline cast.
    fn try_group<W: AiWorld + ?Sized>(&self, w: &W, a: Id, group: DiscGroup, target: Id) -> bool {
        let family = if group == DiscGroup::Feed {
            fam::AI_FEED_ATTEMPT
        } else {
            fam::AI_DISCIPLINE_CAST
        };
        self.try_group_counted(w, a, group, target, family)
    }

    /// [`Ai::try_group`] with its draws counted under `family`.
    fn try_group_counted<W: AiWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        group: DiscGroup,
        target: Id,
        family: &'static str,
    ) -> bool {
        let now = w.now_ms();
        let Some((cfg, timers)) = self.get(a, |b| (b.config.clone(), b.timers)) else {
            return false;
        };
        // §7.2 rev 10: a group blocked by its AI flag makes none of its draws, sets the next step and lets the
        // decision go on.
        if self.group_blocked(w, a, group) {
            return false;
        }
        let stance = self.stance_of(w, a);
        let due = match group {
            DiscGroup::Heal => timers.heal,
            DiscGroup::Buff => timers.buff,
            DiscGroup::Damage => timers.damage,
            DiscGroup::Feed => timers.feed,
            DiscGroup::Hide => timers.hide,
            DiscGroup::Summon => timers.summon,
            DiscGroup::Sense => timers.sense,
            DiscGroup::Other => return false,
        };
        if due > now {
            return false;
        }
        match group {
            DiscGroup::Buff => {
                let s = stance.map_or(1.0, |s| s.buff());
                if draw(w, family) >= f64::from(cfg.disc_buff_percent * s) {
                    let k = 1.0 + 0.25 * draw(w, family);
                    let t = now + (f64::from(cfg.disc_buff_rate.max(0)) * k) as u64;
                    self.set(a, |b| b.timers.buff = t);
                    return false;
                }
            }
            DiscGroup::Damage => {
                let s = stance.map_or(1.0, |s| s.damage());
                if draw(w, family) >= f64::from(cfg.disc_damage_percent * s) {
                    let t = now + (draw(w, family) * f64::from(cfg.disc_damage_rate.max(0))) as u64;
                    self.set(a, |b| b.timers.damage = t);
                    return false;
                }
            }
            DiscGroup::Feed if draw(w, family) >= fixed::FEED_CHANCE => {
                let t = now + (draw(w, family) * fixed::FEED_RATE_MS as f64) as u64;
                self.set(a, |b| b.timers.feed = t);
                return false;
            }
            _ => {}
        }
        if !self.cast_group(w, a, group, target) {
            return false;
        }
        let after = |ms: i64| now + ms.max(0) as u64;
        self.set(a, |b| match group {
            DiscGroup::Heal => b.timers.heal = after(i64::from(cfg.disc_heal_rate)),
            DiscGroup::Buff => b.timers.buff = after(i64::from(cfg.disc_buff_rate)),
            DiscGroup::Damage => b.timers.damage = after(i64::from(cfg.disc_damage_rate)),
            DiscGroup::Feed => b.timers.feed = now + fixed::FEED_RATE_MS,
            DiscGroup::Hide => b.timers.hide = now + fixed::HIDE_RATE_MS,
            DiscGroup::Summon => b.timers.summon = now + fixed::SUMMON_RATE_MS,
            DiscGroup::Sense => b.timers.sense = now + fixed::SENSE_RATE_MS,
            DiscGroup::Other => {}
        });
        true
    }

    /// Uses an item of a kind when its timer is due: a player character's belt items entered five times, the
    /// entry chosen by the game time; after a use the timer is 2,000 ms and the brain thinks again after 500 ms.
    fn try_item<W: AiWorld + ?Sized>(&self, w: &W, a: Id, heal: bool) -> bool {
        let now = w.now_ms();
        let due = self
            .get(a, |b| {
                if heal {
                    b.timers.heal_item
                } else {
                    b.timers.blood_item
                }
            })
            .unwrap_or(u64::MAX);
        if due > now {
            return false;
        }
        let player = w.is_player_character(a);
        let mut entries = Vec::new();
        for it in w.items(a) {
            if (heal && it.heals) || (!heal && it.restores_blood) {
                let n = if player && it.belt { 5 } else { 1 };
                for _ in 0..n {
                    entries.push(it.id);
                }
            }
        }
        let Some(item) = by_time(&entries, now) else {
            return false;
        };
        if !w.use_item(a, item) {
            return false;
        }
        self.set(a, |b| {
            if heal {
                b.timers.heal_item = now + fixed::ITEM_RATE_MS;
            } else {
                b.timers.blood_item = now + fixed::ITEM_RATE_MS;
            }
            b.next_ms = now + 500;
        });
        true
    }

    pub(super) fn try_heal_item<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        self.try_item(w, a, true)
    }

    pub(super) fn try_blood_item<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        self.try_item(w, a, false)
    }

    pub(super) fn try_heal_discipline<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        self.may_cast(w, a) && self.try_group(w, a, DiscGroup::Heal, 0)
    }

    /// A sense discipline (AI type 5), §4.3 and §6.2.
    pub(super) fn try_sense<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        self.may_cast(w, a) && self.try_group(w, a, DiscGroup::Sense, 0)
    }

    /// The sense cast of the damaged and killed reactions: made whatever the sense group's timer
    /// says, with no chance roll and no draw; only the group's block bits stop it; the discipline is chosen by game
    /// time. A successful cast sets the group's timer and raises the cast event (O `c1/c1_disc_newyork` t 517:
    /// Dev/Null's Heightened Senses, no draw in the record).
    pub(super) fn forced_sense<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        if self.group_blocked(w, a, DiscGroup::Sense) {
            return false;
        }
        if !self.cast_group(w, a, DiscGroup::Sense, 0) {
            return false;
        }
        let now = w.now_ms();
        self.set(a, |b| b.timers.sense = now + fixed::SENSE_RATE_MS);
        true
    }

    /// The general conditions of an AI cast: not frenzied, not busy, some discipline and a due timer. The AI flags
    /// are tested apart (the every-use bit by [`Ai::cast_choice`], the group bits by each group).
    fn may_cast<W: AiWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        let now = w.now_ms();
        let Some((mode, due)) = self.get(a, |b| (b.mode, b.timers.any_discipline_due(now))) else {
            return false;
        };
        mode != Mode::Frenzied && !w.busy(a) && due && !w.disciplines(a).is_empty()
    }

    /// The discipline and item choice of a fighting brain: what started. `compute` is true for the steps
    /// of §4.3 and §11.1, which compute the threat category and keep it; a pet uses the kept one.
    /// B of §11.2 (the time of the last blocked group reached) is in [`Ai::blocked`] afterwards.
    pub(super) fn cast_choice<W: AiWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        target: Id,
        compute: bool,
    ) -> CastOutcome {
        let now = w.now_ms();
        self.blocked.set(None);
        // §7.2 rev 10: the every-use bit: no use and no draw, next step 1,000 ms ahead, whatever the timers and the
        // actor's state.
        let every = self.every_use_bit(w, a);
        if every != 0 && w.main_flags() & every != 0 {
            self.next_in(a, now, 1_000);
            self.blocked.set(Some(1_000));
            return CastOutcome::None;
        }
        if !self.may_cast(w, a) {
            return CastOutcome::None;
        }
        let threat = if compute {
            let t = self.threat(w, a, fixed::THREAT_RADIUS);
            self.set(a, |b| b.threat = t);
            t
        } else {
            self.get(a, |b| b.threat).unwrap_or(0)
        };
        let item = |ok: bool| {
            if ok {
                CastOutcome::Item
            } else {
                CastOutcome::None
            }
        };
        let low_h = self.low_health(w, a);
        let vlow_h = self.very_low_health(w, a);
        let low_b = self.low_blood(w, a);
        let set_ms = self.get(a, |b| b.target_set_ms).unwrap_or(now);
        let since = now.saturating_sub(set_ms);
        let party = self.is_party_character(w, a);
        // Rank 1.
        if low_h {
            if self.try_heal_item(w, a) {
                return item(true);
            }
            if self.try_group(w, a, DiscGroup::Heal, 0) || self.try_group(w, a, DiscGroup::Hide, 0)
            {
                return CastOutcome::Discipline;
            }
        }
        // Rank 2.
        if (vlow_h || low_b) && self.try_blood_item(w, a) {
            return item(true);
        }
        // Rank 3.
        if threat > 1 && vlow_h {
            if self.try_heal_item(w, a) {
                return item(true);
            }
            if self.try_group(w, a, DiscGroup::Heal, 0) {
                return CastOutcome::Discipline;
            }
        }
        // Rank 4.
        if threat > 2 && vlow_h && self.try_group(w, a, DiscGroup::Hide, 0) {
            return CastOutcome::Discipline;
        }
        if threat <= 3 && low_b {
            return CastOutcome::None;
        }
        // Ranks 5–7.
        if threat > 2 && since < 2_000 && self.try_group(w, a, DiscGroup::Buff, 0) {
            return CastOutcome::Discipline;
        }
        if threat > 3 && since < 8_000 && self.try_group(w, a, DiscGroup::Hide, 0) {
            return CastOutcome::Discipline;
        }
        if threat > 4 && since < 5_000 && self.try_group(w, a, DiscGroup::Summon, 0) {
            return CastOutcome::Discipline;
        }
        if target == 0 {
            return CastOutcome::None;
        }
        // Rank 8.
        if threat < 2 && low_b && self.try_group(w, a, DiscGroup::Feed, target) {
            return CastOutcome::Discipline;
        }
        // Rank 9: a feed attempt of a vampire. Its draws are outside the groups (made whatever the flags); an
        // attempt that passes reaches the feed group, which its special bit may block.
        if w.actor_kind(a) == ActorKind::Vampire {
            // `neutral dump` §6.7 rev 23 (O `lv_mon1` positions 24,820 / 24,821, `m6/ai_party` t = 535): the
            // rank's own chance draws (the low-blood draw and the second draw) are counted with the discipline choice,
            // the feed group's roll and postponement ([`Ai::try_group`]) under the feed attempt.
            // `ai` rev 27 ("The two rank-9 draws"): the low-blood draw and the second draw are independent tests. A
            // passing draw tries the feed group; only a started feed (a refused victim included, rev 25 below) ends the
            // decision, so the second draw follows a failed low-blood draw and also a passing one whose feed group
            // started nothing (timer not due, chance roll failed, nothing castable, group bit set).
            // Rev 25 ("A feed attempt whose victim is refused", O `lv_mon1` t = 265): an attempt that passes reaches
            // the feed group (its timer, its chance roll, the feed discipline cast at the target); the cast counts as
            // started whatever the feed request then does, so the decision ends there with the feed timer as after a
            // cast and the cast event.
            if low_b
                && draw(w, fam::AI_DISCIPLINE_CAST) < if party { 0.3 } else { 0.15 }
                && self.try_group(w, a, DiscGroup::Feed, target)
            {
                return CastOutcome::Discipline;
            }
            if draw(w, fam::AI_DISCIPLINE_CAST) < if party { 0.1 } else { 0.05 }
                && self.try_group(w, a, DiscGroup::Feed, target)
            {
                return CastOutcome::Discipline;
            }
        }
        // Rank 10.
        if threat > 1 && self.try_group(w, a, DiscGroup::Damage, target) {
            return CastOutcome::Discipline;
        }
        CastOutcome::None
    }
}

/// What the decision of the §7.2 table started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CastOutcome {
    /// No use started.
    None,
    /// A discipline (or the feed of rank 9).
    Discipline,
    /// A healing or blood item.
    Item,
}
