//! Effects: the per-actor list, ids, starts by level
//! and by value, negators, lookups, extension, the combined value, timing (expiry, one-shot and over-time types) and
//! what each type does to the actor.

use std::collections::BTreeMap;

use vtm_script::natives::actor::{EffectInfo, EffectKey, EffectStart, Magnitude};

use super::Disciplines;
use super::data::effect_flag;
use super::rules::{effect, kind};
use super::world::{DisciplineWorld, EndReason, Flag, Id};

/// The persistent bit of an effect's flag word.
pub const PERSISTENT: i32 = 0x1;

/// One active effect.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveEffect {
    pub id: i32,
    /// Index in the effect table.
    pub def: usize,
    /// 0..5, −1 for a start by value.
    pub level: i32,
    pub magnitude: f32,
    pub start_ms: u64,
    /// `None`: permanent.
    pub expiry: Option<u64>,
    pub creator: Id,
    pub flags: i32,
    pub iparam: i32,
    pub fparam: f32,
    /// The next action time of an over-time type.
    pub next_tick: u64,
    /// The type-28 quirk: present and findable, but started without recompute or script.
    pub quiet: bool,
    /// Ended: gone from every lookup and combined value, but still in the actor's list (and the dump's `effects`)
    /// until an update of the actor removes it.
    pub ended: bool,
    /// Started after the actor's own update of the frame: a one-shot effect so started is ended by the actor's
    /// update of the next frame, not by the effect pass of its own frame.
    pub after_update: bool,
}

/// The effect lists of every actor (active and ended entries, oldest first) and the game-wide id counter.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectState {
    pub next_id: i32,
    pub lists: BTreeMap<Id, Vec<ActiveEffect>>,
    /// The actors whose own update (their thing update) ran in the current frame ([`Disciplines::thing_updated`]), in
    /// ascending order, each once (a list kept from frame to frame, performance phase 1c).
    pub updated: Vec<Id>,
    /// The ids of the actor's list that [`Disciplines::update_effects`] passes over (a working list).
    pub ids: Vec<i32>,
}

impl Default for EffectState {
    fn default() -> EffectState {
        EffectState {
            next_id: 1,
            lists: BTreeMap::new(),
            updated: Vec::new(),
            ids: Vec::new(),
        }
    }
}

/// The removal of ended entries made by an update of the actor: every
/// ended entry at the head of the list goes; of a run of consecutive ended entries behind an entry that is not ended,
/// only the first, third, … go, and the others stay listed until a later update. Returns the ids of the ended entries
/// left listed.
pub fn remove_ended(list: &mut Vec<ActiveEffect>) -> Vec<i32> {
    let head = list.iter().take_while(|e| e.ended).count();
    list.drain(..head);
    let mut i = 0;
    while i < list.len() {
        if list[i].ended {
            list.remove(i);
            // The entry that moved into this place is passed over.
        }
        i += 1;
    }
    list.iter().filter(|e| e.ended).map(|e| e.id).collect()
}

/// A start of an effect by the engine itself.
pub fn engine_start(name: &str, m: Magnitude, duration_ms: i32, creator: Id) -> EffectStart {
    EffectStart {
        name: name.to_string(),
        duration_ms,
        magnitude: m,
        creator,
        flags: 0,
        iparam: 0,
        fparam: 0.0,
    }
}

impl Disciplines {
    fn matches(&self, e: &ActiveEffect, key: &EffectKey) -> bool {
        let d = self.effect_table.get(e.def);
        match key {
            EffectKey::Id(id) => e.id == *id,
            EffectKey::Name(n) => self.effect_table.find(n) == Some(e.def),
            EffectKey::Kind { kind, subtype } => {
                i64::from(d.kind) == i64::from(*kind) && i64::from(d.subtype) == i64::from(*subtype)
            }
        }
    }

    fn find_active(&self, a: Id, key: &EffectKey) -> Option<ActiveEffect> {
        let fx = self.fx.borrow();
        fx.lists
            .get(&a)?
            .iter()
            .find(|e| !e.ended && self.matches(e, key))
            .cloned()
    }

    /// The actor's active effects, oldest first.
    pub fn effects(&self, a: Id) -> Vec<ActiveEffect> {
        self.fx
            .borrow()
            .lists
            .get(&a)
            .map(|l| l.iter().filter(|e| !e.ended).cloned().collect())
            .unwrap_or_default()
    }

    /// The dump's view: name and level of each effect, oldest first. An effect that ended
    /// stays in this view until the actor's next update, though lookups and combined values lose it at once (O: in
    /// `feed` the monk's `ef_restrain` ended by `ActorUnrestrain` at t = 336 is listed at that tick's checkpoint
    /// while `THING_AF2_RESTRAINED` is already clear; in `disciplines` `scene:cnvt_3_1#7`, killed at t = 236, lists
    /// its effects at that tick's checkpoint and none at the next).
    pub fn effect_names(&self, a: Id) -> Vec<(String, i32)> {
        let fx = self.fx.borrow();
        fx.lists
            .get(&a)
            .into_iter()
            .flatten()
            .map(|e| (self.effect_table.get(e.def).name.clone(), e.level))
            .collect()
    }

    /// The saved next-tick time of a restored over-time effect (`save` rev 8 §4.2 word 1, `saveload` rev 6
    /// §4.2): the effect keeps it, so it does not tick at the load. Nothing for an effect of another type, an unknown
    /// id or a time of 0.
    pub fn restore_next_tick(&self, a: Id, id: i32, saved_ms: u64) {
        let table = &self.effect_table;
        let mut fx = self.fx.borrow_mut();
        let Some(list) = fx.lists.get_mut(&a) else {
            return;
        };
        for e in list.iter_mut() {
            let hit = e.id == id && !e.ended && saved_ms > 0;
            if hit && kind::is_over_time(table.get(e.def).kind) {
                e.next_tick = saved_ms;
            }
        }
    }

    /// The restored effect instances of actor `a` take their saved instance ids (`save` §4.2 word 3: every
    /// word of a saved instance is restored as read, `saveload` §4.2 "Effects and stats"): each pair (id given
    /// at the restore, saved id) at once. A saved id of 0 keeps the given id.
    pub fn restore_effect_ids(&self, a: Id, pairs: &[(i32, i32)]) {
        let mut fx = self.fx.borrow_mut();
        let Some(list) = fx.lists.get_mut(&a) else {
            return;
        };
        for e in list.iter_mut() {
            if let Some(&(_, saved)) = pairs.iter().find(|(id, saved)| *id == e.id && *saved > 0) {
                e.id = saved;
            }
        }
    }

    /// After restored effect instances took their saved ids ([`Disciplines::restore_effect_ids`]): the ids they were
    /// given first, from `first` on, are handed out again (a restored instance takes no new id), kept above every id
    /// in use.
    pub fn give_back_effect_ids(&self, first: i32) {
        let mut fx = self.fx.borrow_mut();
        let used = fx.lists.values().flatten().map(|e| e.id).max().unwrap_or(0);
        if first < fx.next_id {
            fx.next_id = first.max(used + 1).max(1);
        }
    }

    /// After a save-game load has restored the effect instances with their saved ids: the counter is the saved next
    /// effect id (`save` §3.8 mark 17: the load restores it, so the ids handed out after the load continue
    /// from it), kept above every id in use.
    pub fn set_effect_id_after_load(&self, saved_next: i32) {
        let mut fx = self.fx.borrow_mut();
        let used = fx.lists.values().flatten().map(|e| e.id).max().unwrap_or(0);
        fx.next_id = saved_next.max(used + 1).max(1);
    }

    /// The next effect id (saved with the game, `natives actor` §6.1).
    pub fn next_effect_id(&self) -> i32 {
        self.fx.borrow().next_id
    }

    /// After a load: the counter is raised above the largest loaded id.
    pub fn raise_effect_id(&self, above: i32) {
        let mut fx = self.fx.borrow_mut();
        fx.next_id = fx.next_id.max(above + 1);
    }

    /// `AddActorEffectByLevel` / `ByValue` and every engine start: the new id, or 0 (unknown name, negator, the
    /// type-28 quirk).
    pub fn add_effect<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, s: &EffectStart) -> i32 {
        if self.remote_refused() {
            return 0;
        }
        let Some(def_i) = self.effect_table.find(&s.name) else {
            return 0;
        };
        let def = self.effect_table.get(def_i).clone();
        let (level, magnitude) = match s.magnitude {
            Magnitude::Level(l) => (l.min(5), def.value_at_level(l)),
            Magnitude::Value(v) => (-1, v),
        };
        if def.has(effect_flag::NEGATOR) {
            // Ends, oldest first, every effect of the same type and subtype with a magnitude ≤ this value.
            loop {
                let victim = {
                    let fx = self.fx.borrow();
                    fx.lists.get(&a).and_then(|l| {
                        l.iter()
                            .find(|e| {
                                let d = self.effect_table.get(e.def);
                                !e.ended
                                    && d.kind == def.kind
                                    && d.subtype == def.subtype
                                    && e.magnitude <= magnitude
                            })
                            .map(|e| e.id)
                    })
                };
                match victim {
                    Some(id) => {
                        self.end_effect(w, a, id, EndReason::Negated);
                    }
                    None => break,
                }
            }
            return 0;
        }
        let now = w.now_ms();
        let quiet = def.kind == kind::POSSESSING && w.ai_dominated(a);
        let e = {
            let mut fx = self.fx.borrow_mut();
            let id = fx.next_id;
            fx.next_id += 1;
            let e = ActiveEffect {
                id,
                def: def_i,
                level,
                magnitude,
                start_ms: now,
                expiry: match s.duration_ms {
                    0 => None,
                    d if d > 0 => Some(now + d as u64),
                    _ => Some(now),
                },
                creator: s.creator,
                flags: s.flags,
                iparam: s.iparam,
                fparam: s.fparam,
                next_tick: now + 1,
                quiet,
                ended: false,
                after_update: fx.updated.contains(&a),
            };
            fx.lists.entry(a).or_default().push(e.clone());
            e
        };
        if quiet {
            if let Some(script) = &def.script {
                w.effect_script_bound(a, script, e.id);
            }
            return 0;
        }
        // `messages thing` §5.3: a network game's host sends the start after the instance is made and before
        // its first application.
        w.net_effect_started(a, &e, def.flags, &def.name, s.duration_ms);
        // `disciplines` §5.4 rev 18: every effect type does all the engine's work of its start (values
        // worked out again, a one-shot kind marked to end, at-once damage or heal, the AI mode entries) before its
        // script gets `effectstarted`, the start's last step (`natives thing` §10, the mesmerize turn, is one
        // instance; O `c1/c1_disc_prague2` t 491).
        self.apply_start(w, a, &e);
        if let Some(script) = &def.script {
            w.effect_started(a, script, e.id, e.creator, s.duration_ms);
        }
        e.id
    }

    /// `messages thing` §5.3 on a network game's client: the host's effect start `0x19`, by name, with the
    /// host's level, value, creator, flag word, iparam, fparam and id (no lookup of the levels' values, no id of the
    /// client's counter); it lives until the host's end (no expiry of its own). Whether it started (an unknown name,
    /// a negator or an id already held: not).
    #[allow(clippy::too_many_arguments)]
    pub fn add_effect_from_host<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        name: &str,
        level: i32,
        magnitude: f32,
        creator: Id,
        flags: i32,
        id: i32,
        iparam: i32,
        fparam: f32,
    ) -> bool {
        let Some(def_i) = self.effect_table.find(name) else {
            return false;
        };
        let def = self.effect_table.get(def_i).clone();
        if def.has(effect_flag::NEGATOR) || id <= 0 {
            return false;
        }
        let now = w.now_ms();
        let e = {
            let mut fx = self.fx.borrow_mut();
            if fx
                .lists
                .get(&a)
                .is_some_and(|l| l.iter().any(|e| e.id == id && !e.ended))
            {
                return false;
            }
            fx.next_id = fx.next_id.max(id + 1);
            let e = ActiveEffect {
                id,
                def: def_i,
                level,
                magnitude,
                start_ms: now,
                expiry: None,
                creator,
                flags,
                iparam,
                fparam,
                next_tick: now + 1,
                quiet: false,
                ended: false,
                after_update: fx.updated.contains(&a),
            };
            fx.lists.entry(a).or_default().push(e.clone());
            e
        };
        // Its application starts nothing of its own on the client (the host sends what follows from it).
        self.apply_start(w, a, &e);
        if let Some(script) = &def.script {
            w.effect_started(a, script, e.id, e.creator, 0);
        }
        true
    }

    /// `messages thing` §5.4 on a network game's client: the host's effect end `0x1a` (the AI hooks run when
    /// `hooks`). Whether an effect of that id was held.
    pub fn end_effect_from_host<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        id: i32,
        hooks: bool,
    ) -> bool {
        self.from_host.set(true);
        let ended = if hooks {
            self.end_effect(w, a, id, EndReason::Removed)
        } else {
            self.end_effect_quietly(w, a, id)
        };
        self.from_host.set(false);
        ended
    }

    /// An end without the AI hooks (the host's `0x1a` with hooks 0).
    fn end_effect_quietly<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, id: i32) -> bool {
        let e = {
            let mut fx = self.fx.borrow_mut();
            let Some(e) = fx
                .lists
                .get_mut(&a)
                .and_then(|l| l.iter_mut().find(|e| !e.ended && e.id == id))
            else {
                return false;
            };
            e.ended = true;
            e.clone()
        };
        let def = self.effect_table.get(e.def).clone();
        if let Some(script) = &def.script {
            w.effect_ended(a, script, e.id, e.creator, EndReason::Removed);
        }
        self.recompute(w, a, def.kind, def.subtype);
        true
    }

    /// An engine start by name.
    pub fn start_effect<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        name: &str,
        m: Magnitude,
        duration_ms: i32,
        creator: Id,
    ) -> i32 {
        self.add_effect(w, a, &engine_start(name, m, duration_ms, creator))
    }

    /// `FindActorEffect`.
    pub fn find_effect(&self, a: Id, key: &EffectKey) -> i32 {
        self.find_active(a, key).map_or(0, |e| e.id)
    }

    /// `RemoveActorEffect`: ends the oldest match.
    pub fn remove_effect<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        key: &EffectKey,
    ) -> bool {
        match self.find_active(a, key) {
            Some(e) => self.end_effect(w, a, e.id, EndReason::Removed),
            None => false,
        }
    }

    /// Ends every active effect of a name.
    pub fn end_effects_named<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, name: &str) {
        let key = EffectKey::Name(name.to_string());
        while let Some(e) = self.find_active(a, &key) {
            self.end_effect(w, a, e.id, EndReason::Removed);
        }
    }

    /// §6.5 readers.
    pub fn effect_info(&self, a: Id, key: &EffectKey) -> Option<EffectInfo> {
        self.find_active(a, key).map(|e| EffectInfo {
            level: e.level,
            value: e.magnitude,
            iparam: e.iparam,
            fparam: e.fparam,
        })
    }

    /// `ExpandActorEffect`: `extend` false sets the expiry to now + d; true adds d to the expiry (a permanent
    /// effect's expiry counts as 0).
    pub fn expand_effect<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        key: &EffectKey,
        duration_ms: i32,
        extend: bool,
    ) -> bool {
        let Some(found) = self.find_active(a, key) else {
            return false;
        };
        let now = w.now_ms();
        let add = |base: u64| {
            if duration_ms >= 0 {
                base + duration_ms as u64
            } else {
                base.saturating_sub(duration_ms.unsigned_abs() as u64)
            }
        };
        let mut fx = self.fx.borrow_mut();
        if let Some(e) = fx
            .lists
            .get_mut(&a)
            .and_then(|l| l.iter_mut().find(|e| !e.ended && e.id == found.id))
        {
            e.expiry = Some(if extend {
                add(e.expiry.unwrap_or(0))
            } else {
                add(now)
            });
        }
        true
    }

    /// `ComputeActorEffectsValue`: the combined value of the counted effects by the oldest one's compose.
    pub fn effects_value(&self, a: Id, k: u32, subtype: u32) -> f32 {
        let fx = self.fx.borrow();
        let s = kind::start_value(k);
        let Some(list) = fx.lists.get(&a) else {
            return s as f32;
        };
        let mags: Vec<(f64, u32)> = list
            .iter()
            .filter_map(|e| {
                let d = self.effect_table.get(e.def);
                (!e.ended
                    && d.kind == k
                    && d.subtype == subtype
                    && !kind::is_one_shot(d.kind)
                    && !kind::is_over_time(d.kind))
                .then_some((f64::from(e.magnitude), d.compose))
            })
            .collect();
        let Some(&(_, compose)) = mags.first() else {
            return s as f32;
        };
        let m = mags.iter().map(|x| x.0);
        let v = match compose {
            0 => 0.0,
            1 => mags[0].0,
            2 => mags[mags.len() - 1].0,
            3 => m.fold(s, f64::min),
            4 => m.fold(s, f64::max),
            5 => s + m.sum::<f64>(),
            6 => m.fold(s, |acc, x| acc * x),
            7 => s + m.enumerate().map(|(k, x)| x / (k + 1) as f64).sum::<f64>(),
            _ => s,
        };
        v as f32
    }

    /// Ends one effect by id: it is gone from every lookup and combined value at once (it stays listed until the
    /// actor's next update, [`remove_ended`]), its AI hook is undone, its script is told, and its type's value is
    /// recomputed (modifiers revert; one-shot and over-time types do not revert). Whether an active one was found.
    pub fn end_effect<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        id: i32,
        reason: EndReason,
    ) -> bool {
        if self.remote_refused() {
            return false;
        }
        let e = {
            let mut fx = self.fx.borrow_mut();
            let Some(list) = fx.lists.get_mut(&a) else {
                return false;
            };
            let Some(e) = list.iter_mut().find(|e| !e.ended && e.id == id) else {
                return false;
            };
            e.ended = true;
            e.clone()
        };
        let def = self.effect_table.get(e.def).clone();
        // `messages thing` §5.4: a network game's host sends every end.
        w.net_effect_ended(a, &e, def.flags);
        if e.quiet {
            // `startup loop` rev 13 §8 (O `m5/natives_actor_probe` t 146): the type-28 instance started
            // without recompute or script start still has its script told of its end (`GetActorOriTeam`,
            // `SetActorTeam(10)` and `Remove` on no thing at the quit); no AI mode change and no recompute.
            if let Some(script) = &def.script {
                w.effect_ended(a, script, e.id, e.creator, reason);
            }
            return true;
        }
        if kind::is_ai_mode(def.kind) {
            w.ai_mode_effect(a, def.kind, e.creator, false);
        }
        if let Some(script) = &def.script {
            w.effect_ended(a, script, e.id, e.creator, reason);
        }
        self.recompute(w, a, def.kind, def.subtype);
        true
    }

    /// "End all effects" (death, revival, removal; `natives actor` §4.5, §6.2): every effect but the persistent
    /// ones when `keep_persistent`.
    pub fn end_all_effects<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        keep_persistent: bool,
    ) {
        for e in self.effects(a) {
            if keep_persistent && e.flags & PERSISTENT != 0 {
                continue;
            }
            self.end_effect(w, a, e.id, EndReason::EndAll);
        }
    }

    /// A thing died: on every actor, the effects whose definition has flag 0x10 and whose creator it is end.
    pub fn creator_died<W: DisciplineWorld + ?Sized>(&self, w: &W, creator: Id) {
        let hits: Vec<(Id, i32)> = {
            let fx = self.fx.borrow();
            fx.lists
                .iter()
                .flat_map(|(a, l)| {
                    l.iter()
                        .filter(|e| {
                            !e.ended
                                && e.creator == creator
                                && self
                                    .effect_table
                                    .get(e.def)
                                    .has(effect_flag::ENDS_WITH_CREATOR)
                        })
                        .map(move |e| (*a, e.id))
                })
                .collect()
        };
        for (a, id) in hits {
            self.end_effect(w, a, id, EndReason::CreatorDied);
        }
    }

    /// The start of a frame's thing updates: no actor has had its own update yet.
    pub fn begin_thing_pass(&self) {
        self.fx.borrow_mut().updated.clear();
    }

    /// Actor `a`'s own update (its thing update) of the frame has begun: a one-shot effect started on it from now
    /// in this frame is ended by its update of the next frame (`disciplines` rev 16 §5.2: "the actor's first
    /// update after the start"; Q584).
    pub fn thing_updated(&self, a: Id) {
        let updated = &mut self.fx.borrow_mut().updated;
        if let Err(i) = updated.binary_search(&a) {
            updated.insert(i, a);
        }
    }

    /// Forgets an actor's list without any rule (the thing no longer exists).
    pub fn forget_effects(&self, a: Id) {
        self.fx.borrow_mut().lists.remove(&a);
    }

    /// One update of the actor's effects: the ended entries leave the list ([`remove_ended`], with its
    /// quirk), then every listed entry is passed over: one-shot effects started earlier end, expired effects end,
    /// over-time effects act when their time has come. An ended entry left listed is passed over like an active one:
    /// an expired or one-shot one is ended once more, an over-time one acts.
    ///
    /// An over-time effect acts at the first update after its start and then at the first update at or after the game
    /// time of its previous action + `tick` ms (rev 5: a drifting schedule; the goldens: `ef_disc_decay` (500 ms) on
    /// `scene:cnvt_3_1#7` of `disciplines` acts in frames 175, 191, 207, 223).
    pub fn update_effects<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) {
        let left = {
            let mut fx = self.fx.borrow_mut();
            fx.lists.get_mut(&a).map(remove_ended).unwrap_or_default()
        };
        // `sync model` §3.3: on a network game's client the ends and the over-time actions are the host's.
        if self.remote.get() {
            return;
        }
        let now = w.now_ms();
        let mut ids = {
            let mut fx = self.fx.borrow_mut();
            let mut ids = std::mem::take(&mut fx.ids);
            ids.clear();
            if let Some(l) = fx.lists.get(&a) {
                ids.extend(l.iter().map(|e| e.id));
            }
            ids
        };
        for &id in &ids {
            let found = self
                .fx
                .borrow()
                .lists
                .get(&a)
                .and_then(|l| l.iter().find(|e| e.id == id).cloned());
            let Some(e) = found else {
                continue;
            };
            let leftover = left.contains(&id);
            // An effect ended earlier in this update is not passed over again.
            if e.ended && !leftover {
                continue;
            }
            let def = self.effect_table.get(e.def);
            // §5.2 rev 16: a one-shot effect ends at the actor's first update after its start, also when that
            // update comes in the frame of the start (a use in the frame's input step, `animation` §6.3; O
            // `m6/items_probe9`: a blood pearl's `ef_increaseblood` listed at the checkpoint of its frame, gone at
            // the next); it stays listed until the following update removes it ([`remove_ended`]).
            let one_shot = kind::is_one_shot(def.kind);
            let one_shot_due = one_shot && (now > e.start_ms || !e.after_update);
            if one_shot_due || e.expiry.is_some_and(|x| now >= x) {
                if leftover {
                    self.end_again(w, a, &e);
                } else {
                    self.end_effect(w, a, e.id, EndReason::Expired);
                }
                continue;
            }
            if kind::is_over_time(def.kind) && !e.quiet && now >= e.next_tick {
                {
                    let mut fx = self.fx.borrow_mut();
                    if let Some(x) = fx
                        .lists
                        .get_mut(&a)
                        .and_then(|l| l.iter_mut().find(|x| x.id == e.id))
                    {
                        x.next_tick = now + u64::from(def.tick_ms.max(1));
                    }
                }
                self.act(w, a, def.kind, def.subtype, e.magnitude, e.creator);
            }
        }
        ids.clear();
        self.fx.borrow_mut().ids = ids;
    }

    /// The second end of an ended entry left listed: its script receives
    /// `effectended` once more and, unless it is a one-shot effect, its type/subtype is recomputed.
    fn end_again<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, e: &ActiveEffect) {
        if e.quiet {
            return;
        }
        let def = self.effect_table.get(e.def).clone();
        // `messages rpg` §3.2: the second end of a left-over ended effect is sent too.
        w.net_effect_ended(a, e, def.flags);
        if let Some(script) = &def.script {
            w.effect_ended(a, script, e.id, e.creator, EndReason::Expired);
        }
        if !kind::is_one_shot(def.kind) {
            self.recompute(w, a, def.kind, def.subtype);
        }
    }

    /// The action of a one-shot type at its start, or of an over-time type at a tick.
    fn act<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        k: u32,
        subtype: u32,
        m: f32,
        creator: Id,
    ) {
        let s = subtype as i32;
        match k {
            kind::BSTI | kind::BSTOT => {
                let before = w.stat(a, s);
                w.store_base_stat(a, s, w.base_stat(a, s) + m);
                self.recompute_stat(w, a, s, before);
            }
            kind::BSOI | kind::BSOOT => {
                w.store_base_soak(a, s, w.base_soak(a, s) + m);
                self.recompute(w, a, kind::SOAK, subtype);
            }
            kind::DI | kind::DOT => w.damage(a, m, s, creator),
            kind::HI | kind::HOT => w.heal(a, m),
            _ => {}
        }
    }

    fn apply_start<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, e: &ActiveEffect) {
        let def = self.effect_table.get(e.def).clone();
        if kind::is_one_shot(def.kind) {
            self.act(w, a, def.kind, def.subtype, e.magnitude, e.creator);
            return;
        }
        if kind::is_over_time(def.kind) {
            return;
        }
        if kind::is_ai_mode(def.kind) {
            w.ai_mode_effect(a, def.kind, e.creator, true);
            return;
        }
        self.recompute(w, a, def.kind, def.subtype);
    }

    /// current = base + V(3, s), then the stat rules.
    fn recompute_stat<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, s: i32, before: f32) {
        let v = self.effects_value(a, kind::STAT, s as u32);
        w.store_stat(a, s, w.base_stat(a, s) + v);
        self.stat_changed(w, a, s, before);
    }

    /// Applies the combined value of a type and subtype after a start or an end.
    fn recompute<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, k: u32, subtype: u32) {
        match k {
            kind::STAT => {
                let s = subtype as i32;
                let before = w.stat(a, s);
                self.recompute_stat(w, a, s, before);
            }
            kind::SOAK => {
                let t = subtype as i32;
                w.store_soak(a, t, w.base_soak(a, t) + self.effects_value(a, k, subtype));
            }
            kind::MOVESPEED => {
                let v = self.effects_value(a, k, subtype);
                w.set_flag(a, Flag::Limping, v <= 0.8);
                w.effect_value_changed(a, k, subtype, v);
            }
            kind::IMMOBILIZE => {
                let v = self.effects_value(a, k, subtype);
                w.set_flag(a, Flag::Restrained, v > 0.0);
            }
            k if kind::is_one_shot(k) || kind::is_over_time(k) || kind::is_ai_mode(k) => {}
            _ => {
                let v = self.effects_value(a, k, subtype);
                w.effect_value_changed(a, k, subtype, v);
            }
        }
    }

    /// The start effects of a template's actor kind: kind 0 `ef_decreasefrenzy`,
    /// kind 2 `ef_increasemanaot` and `ef_increasebloodot`, other kinds none (all level 0, permanent).
    pub fn start_kind_effects<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        template_kind: i32,
    ) {
        match template_kind {
            0 => {
                self.start_effect(w, a, effect::DECREASE_FRENZY, Magnitude::Level(0), 0, 0);
            }
            2 => {
                self.start_effect(w, a, effect::INCREASE_MANA_OT, Magnitude::Level(0), 0, 0);
                self.start_effect(w, a, effect::INCREASE_BLOOD_OT, Magnitude::Level(0), 0, 0);
            }
            _ => {}
        }
    }

    /// The standing effects by actor type: a vampire or
    /// ghoul `ef_decreasefrenzy` level 0, a human `ef_increasebloodot` and `ef_increasemanaot` level 0.
    pub fn start_standing_effects<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) {
        use crate::rpg::combat::types::ActorKind;
        match w.actor_kind(a) {
            ActorKind::Vampire | ActorKind::Ghoul => {
                self.start_effect(w, a, effect::DECREASE_FRENZY, Magnitude::Level(0), 0, 0);
            }
            ActorKind::Human => {
                self.start_effect(w, a, effect::INCREASE_BLOOD_OT, Magnitude::Level(0), 0, 0);
                self.start_effect(w, a, effect::INCREASE_MANA_OT, Magnitude::Level(0), 0, 0);
            }
            ActorKind::Monster => {}
        }
    }

    /// `ActorRestrain`: one more `ef_restrain`.
    pub fn restrain<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, creator: Id) -> i32 {
        self.start_effect(w, a, effect::RESTRAIN, Magnitude::Level(0), 0, creator)
    }

    /// `ActorUnrestrain`: ends the oldest `ef_restrain` if any.
    pub fn unrestrain<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) {
        self.remove_effect(w, a, &EffectKey::Name(effect::RESTRAIN.to_string()));
    }
}
