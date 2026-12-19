//! Discipline instances and casting.

use vtm_script::natives::actor::{CastTarget, Magnitude};

use super::Disciplines;
use super::data::{Aiming, CastAnim, DisciplineDef, flag};
use super::rules::{
    TargetFacts, cast_cost, effect, kind, requirement_holds, stat, target_accepted,
};
use super::world::{Bark, DisciplineWorld, Flag, Id};
use crate::rpg::combat::types::ActorKind;

/// The select sound of the quick-cast keys, 2-D at volume 0.5.
pub const SELECT_SOUND: &str = "ui_selectdisc.wav";
pub const SELECT_VOLUME: f32 = 0.5;
/// The volume of a discipline's casting sound at the cast point, 3-D.
pub const CAST_SOUND_VOLUME: f32 = 0.75;
/// The frame rate of the cast motion before the attack-speed factor.
pub const CAST_FPS: f32 = 30.0;

/// An actor's copy of a discipline.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    /// Index in the catalogue.
    pub def: usize,
    /// −1 known but not castable, 0..4 learned.
    pub level: i32,
    /// −1 none, 0..5.
    pub slot: i32,
    /// The state mark of `natives misc` §3.4 (false when gained; nothing reads it).
    pub mark: bool,
    /// The instance cannot be cast before this time.
    pub recast_until: u64,
    /// The use counter.
    pub uses: u32,
}

/// A started cast waiting for its cast point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PendingCast {
    pub def: usize,
    pub level: i32,
    /// The target the script receives (`CastTarget::None` for a cast on the caster).
    pub target: CastTarget,
    pub requested_ms: u64,
    pub cast_point_ms: u64,
    /// A scroll's temporary instance.
    pub scroll: bool,
    /// The scroll item that is used up at the cast point: gone by then, the cast is cancelled.
    pub scroll_item: Option<Id>,
    /// The flags of the click that made the request.
    pub flags: i32,
}

/// An actor's disciplines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActorDisciplines {
    pub instances: Vec<Instance>,
    /// The current discipline (index into `instances`).
    pub current: Option<usize>,
    pub pending: Option<PendingCast>,
    /// A request waiting for the walk into range (player and AI casts, §3.3), with its options.
    pub approaching: Option<(usize, CastTarget, CastOptions)>,
    /// The end time of the cast's action (the end of its cast motion, §3.3) while the actor casts: `ai` §5.2
    /// rev 30, the effective hiding's −3 holds from the cast request to this time (the cast point does not end it).
    pub cast_until: Option<u64>,
}

/// Why a cast request did not start. No refusal leaves a trace; the natives return true either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The caster cannot act: busy, dead or restrained.
    Busy,
    /// No instance of that discipline (unknown name included).
    NoInstance,
    NoDisc,
    NoShapeDisc,
    ShapeChanged,
    Beheaded,
    Requirement,
    Recast,
    Level,
    Cost,
    /// The target rules fail, or a target is needed and there is none.
    Target,
    /// Out of range for a caster that does not walk (the natives).
    OutOfRange,
    /// The script's `cancast` answered false.
    Script,
}

/// How a request is made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CastOptions {
    /// The player's and the AI's casts walk into range; the natives do not.
    pub walk: bool,
    /// A scroll's temporary instance at this level.
    pub scroll: Option<i32>,
    /// The scroll item, used up at the cast point.
    pub scroll_item: Option<Id>,
    /// The click's flags, which go with a player's request.
    pub flags: i32,
}

/// The outcome of a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Started {
    /// The cast started; its cast point comes later.
    Motion,
    /// No motion: the cast took effect in the request.
    AtOnce,
    /// The caster walks into range first.
    Walking,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl Disciplines {
    fn with_actor<R>(&self, a: Id, f: impl FnOnce(&mut ActorDisciplines) -> R) -> R {
        f(self.discs.borrow_mut().entry(a).or_default())
    }

    /// The actor's instances.
    pub fn instances(&self, a: Id) -> Vec<Instance> {
        self.discs
            .borrow()
            .get(&a)
            .map(|d| d.instances.clone())
            .unwrap_or_default()
    }

    /// The actor's discipline record (instances, current, pending cast).
    pub fn actor_disciplines(&self, a: Id) -> ActorDisciplines {
        self.discs.borrow().get(&a).cloned().unwrap_or_default()
    }

    fn instance_index(&self, a: Id, def: usize) -> Option<usize> {
        self.discs
            .borrow()
            .get(&a)?
            .instances
            .iter()
            .position(|i| i.def == def)
    }

    /// `GetActorDisciplineLevel`: −2 without an instance or for an unknown name.
    pub fn discipline_level(&self, a: Id, name: &str) -> i32 {
        let Some(d) = self.catalogue.find(name) else {
            return -2;
        };
        self.instance_index(a, d)
            .map_or(-2, |i| self.discs.borrow()[&a].instances[i].level)
    }

    fn give(&self, a: Id, def: usize, level: i32) {
        self.with_actor(a, |d| match d.instances.iter_mut().find(|i| i.def == def) {
            Some(i) => i.level = level,
            None => d.instances.push(Instance {
                def,
                level,
                slot: -1,
                mark: false,
                recast_until: 0,
                uses: 0,
            }),
        });
    }

    /// `SetActorDisciplineLevel`: level −1..4, else false; false for an unknown name. A level other than
    /// −1 also gives the next discipline of the group at −1 when the actor lacks it.
    pub fn set_discipline_level(&self, a: Id, name: &str, level: i32) -> bool {
        if !(-1..=4).contains(&level) {
            return false;
        }
        let Some(d) = self.catalogue.find(name) else {
            return false;
        };
        self.give(a, d, level);
        if level >= 0
            && let Some(n) = self.catalogue.next_in_group(d)
            && self.instance_index(a, n).is_none()
        {
            self.give(a, n, -1);
        }
        true
    }

    /// The engine's own level setting (advancement screen, character file, §2.1): a level above 4 is stored as 4.
    pub fn learn(&self, a: Id, name: &str, level: i32) -> bool {
        self.set_discipline_level(a, name, level.clamp(-1, 4))
    }

    /// Removes the actor's instance of a discipline (the advancement screen's reset, `party` §5.7: instances
    /// gained since the starting state are gone again). The current discipline stays the same instance; it is
    /// cleared when it was the removed one. False without such an instance.
    pub fn remove_discipline(&self, a: Id, name: &str) -> bool {
        let Some(d) = self.catalogue.find(name) else {
            return false;
        };
        self.with_actor(a, |x| {
            let Some(k) = x.instances.iter().position(|i| i.def == d) else {
                return false;
            };
            x.instances.remove(k);
            x.current = match x.current {
                Some(c) if c == k => None,
                Some(c) if c > k => Some(c - 1),
                c => c,
            };
            true
        })
    }

    /// The disciplines of a saved actor put back by a load: the
    /// actor's instances become the saved ones, each with its saved level and quick slot, in the **reverse** of the
    /// saved order (the file lists the most recently learned first; read back, the earliest learned comes first in
    /// the list); the named discipline (`None`: `...`) becomes the current one. Names the catalogue does not know are
    /// dropped. `saved`: (name, level, slot) in file order.
    pub fn restore_saved(&self, a: Id, saved: &[(String, i32, i32)], selected: Option<&str>) {
        // The list order is the reverse of the instance order kept here (instances are kept in the order they were
        // gained, the list shows the most recently gained first), so the file order is the order kept.
        let mut instances: Vec<Instance> = Vec::new();
        for (name, level, slot) in saved {
            let Some(def) = self.catalogue.find(name) else {
                continue;
            };
            if instances.iter().any(|i| i.def == def) {
                continue;
            }
            instances.push(Instance {
                def,
                level: (*level).clamp(-1, 4),
                slot: if (0..=5).contains(slot) { *slot } else { -1 },
                mark: false,
                recast_until: 0,
                uses: 0,
            });
        }
        let current = selected
            .and_then(|n| self.catalogue.find(n))
            .and_then(|d| instances.iter().position(|i| i.def == d));
        self.with_actor(a, |x| {
            x.instances = instances;
            x.current = current;
            x.pending = None;
            x.approaching = None;
        });
    }

    /// The quick slots of a non-player actor numbered by its brain: in the actor's list
    /// order (the most recently learned first) the first six instances whose level is not −1 get the slots 0 … 5 and
    /// the one given slot 0 becomes the current discipline; every other instance keeps its slot. At the creation this
    /// gives the class's last line slot 0; after a load (the restored list reversed) its first line.
    pub fn number_quick_slots(&self, a: Id) {
        self.with_actor(a, |x| {
            let mut next = 0;
            for k in (0..x.instances.len()).rev() {
                if next > 5 {
                    break;
                }
                if x.instances[k].level == -1 {
                    continue;
                }
                x.instances[k].slot = next;
                if next == 0 {
                    x.current = Some(k);
                }
                next += 1;
            }
        });
    }

    /// The name of the current discipline (the save's selected discipline, `save` §4.2), `None` when there is none.
    pub fn current_name(&self, a: Id) -> Option<String> {
        self.current_discipline(a)
            .map(|d| self.catalogue.get(d).name.to_ascii_lowercase())
    }

    /// `SetActorDisciplineSlot`: slot −1..5; false without an instance.
    pub fn set_discipline_slot(&self, a: Id, name: &str, slot: i32) -> bool {
        if !(-1..=5).contains(&slot) {
            return false;
        }
        let Some(d) = self.catalogue.find(name) else {
            return false;
        };
        self.with_actor(a, |x| match x.instances.iter_mut().find(|i| i.def == d) {
            Some(i) => {
                i.slot = slot;
                true
            }
            None => false,
        })
    }

    /// The state mark; `None` without the instance.
    pub fn discipline_mark(&self, a: Id, name: &str) -> Option<bool> {
        let d = self.catalogue.find(name)?;
        let i = self.instance_index(a, d)?;
        Some(self.discs.borrow()[&a].instances[i].mark)
    }

    pub fn set_discipline_mark(&self, a: Id, name: &str, on: bool) {
        let Some(d) = self.catalogue.find(name) else {
            return;
        };
        self.with_actor(a, |x| {
            if let Some(i) = x.instances.iter_mut().find(|i| i.def == d) {
                i.mark = on;
            }
        });
    }

    /// The current discipline's catalogue index.
    pub fn current_discipline(&self, a: Id) -> Option<usize> {
        let discs = self.discs.borrow();
        let d = discs.get(&a)?;
        d.current.map(|i| d.instances[i].def)
    }

    /// `GetPlayerDisciplineReloadTime`: the selected discipline's recast at level 0..4.
    pub fn selected_recast(&self, a: Id, level: i32) -> Option<i32> {
        if !(0..=4).contains(&level) {
            return None;
        }
        let d = self.current_discipline(a)?;
        Some(self.catalogue.get(d).recast(level) as i32)
    }

    /// Quick-cast key k of the six (default `1` … `6`, §3.1 rev 4): it selects quick slot k − 1
    /// ([`Self::select_slot`]). A key outside 1 … 6 does nothing.
    pub fn select_key<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, key: i32) {
        if (1..=6).contains(&key) {
            self.select_slot(w, a, key - 1);
        }
    }

    /// A quick slot 0 … 5 selected: the 2-D select sound (also when no instance has that slot), and the first
    /// instance, in the actor's discipline order, with that slot becomes current. Never casts.
    pub fn select_slot<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, slot: i32) {
        w.sound_2d(SELECT_SOUND, SELECT_VOLUME);
        self.with_actor(a, |d| {
            if let Some(i) = d.instances.iter().position(|i| i.slot == slot) {
                d.current = Some(i);
            }
        });
    }

    /// The `Feed` and healing keys: select a named instance when the actor has it, with the select sound.
    pub fn select_named<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, name: &str) -> bool {
        let Some(def) = self.catalogue.find(name) else {
            return false;
        };
        let Some(i) = self.instance_index(a, def) else {
            return false;
        };
        w.sound_2d(SELECT_SOUND, SELECT_VOLUME);
        self.with_actor(a, |d| d.current = Some(i));
        true
    }

    /// The healing key: `BloodHealing`, or `Heal` when the actor has no `BloodHealing`.
    pub fn select_healing<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        self.select_named(w, a, "bloodhealing") || self.select_named(w, a, "heal")
    }

    /// The pool stat of an actor: mana for a human, blood otherwise.
    pub fn pool_stat<W: DisciplineWorld + ?Sized>(w: &W, a: Id) -> i32 {
        if w.actor_kind(a) == ActorKind::Human {
            stat::MANA
        } else {
            stat::BLOOD
        }
    }

    /// The cost of a cast: c_L × F, 0 with free casting or for a scroll.
    pub fn cast_cost<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        def: &DisciplineDef,
        level: i32,
        scroll: bool,
    ) -> f32 {
        if scroll || w.free_casting() {
            return 0.0;
        }
        cast_cost(def.cost(level), self.effects_value(a, kind::BLOODCOST, 0))
    }

    fn target_facts<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, t: Id) -> TargetFacts {
        TargetFacts {
            inventory_thing: w.is_inventory_thing(t),
            actor: w.is_actor(t),
            talk_or_pickup: w.flag(t, Flag::TalkTo) || w.flag(t, Flag::Pickup),
            dead: w.flag(t, Flag::Dead),
            friend: w.friends(a, t),
            engaged: w.is_player_character(t) || w.ai_has_target(t),
            neutral: w.flag(t, Flag::Neutral),
        }
    }

    /// The target the script receives, or a refusal: a discipline without target flags and without
    /// 0x02 ignores a thing named with the request and acts on the caster (no range test, no target test, no mark, no
    /// turn); a flag-0x02 one needs a point (a named thing gives its position); a targeted one needs a thing its
    /// flags accept.
    fn resolve_target<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        def: &DisciplineDef,
        target: CastTarget,
    ) -> Result<CastTarget, Refusal> {
        match (def.aiming(), target) {
            (Aiming::Caster | Aiming::Nothing, _) => Ok(CastTarget::None),
            (Aiming::Point, CastTarget::Pos(p)) => Ok(CastTarget::Pos(p)),
            (Aiming::Point, CastTarget::Thing(t)) if w.exists(t) => {
                Ok(CastTarget::Pos(w.position(t)))
            }
            (Aiming::Thing, CastTarget::Thing(t))
                if w.exists(t) && target_accepted(def.flags, &self.target_facts(w, a, t)) =>
            {
                Ok(CastTarget::Thing(t))
            }
            _ => Err(Refusal::Target),
        }
    }

    fn can_act<W: DisciplineWorld + ?Sized>(w: &W, a: Id) -> bool {
        w.now_ms() >= w.action_time(a) && !w.flag(a, Flag::Dead) && !w.flag(a, Flag::Restrained)
    }

    /// A cast request: player, AI, `ActorActionCast` / `ActorActionCastPos`.
    pub fn request_cast<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        name: &str,
        target: CastTarget,
        opts: CastOptions,
    ) -> Result<Started, Refusal> {
        if !Self::can_act(w, a) {
            return Err(Refusal::Busy);
        }
        w.cancel_action(a);
        w.stop_walking(a);
        let def_i = self.catalogue.find(name).ok_or(Refusal::NoInstance)?;
        let (level, scroll) = match opts.scroll {
            Some(l) => (l.clamp(0, 4), true),
            None => {
                let i = self.instance_index(a, def_i).ok_or(Refusal::NoInstance)?;
                (self.discs.borrow()[&a].instances[i].level, false)
            }
        };
        let def = self.catalogue.get(def_i).clone();
        let now = w.now_ms();
        if w.flag(a, Flag::NoDisc) {
            return Err(Refusal::NoDisc);
        }
        if w.flag(a, Flag::NoShapeDisc) && def.has(flag::SHAPE_CHANGE) {
            return Err(Refusal::NoShapeDisc);
        }
        if w.shape_changed(a) {
            return Err(Refusal::ShapeChanged);
        }
        if w.flag(a, Flag::IsBeheaded) {
            return Err(Refusal::Beheaded);
        }
        if !scroll {
            if w.is_player_character(a)
                && !w.ignore_requirements()
                && !def
                    .requirements
                    .iter()
                    .all(|&(s, v)| requirement_holds(w.stat(a, s), v))
            {
                return Err(Refusal::Requirement);
            }
            let i = self.instance_index(a, def_i).ok_or(Refusal::NoInstance)?;
            if now < self.discs.borrow()[&a].instances[i].recast_until {
                return Err(Refusal::Recast);
            }
            if level < 0 {
                return Err(Refusal::Level);
            }
        }
        let cost = self.cast_cost(w, a, &def, level, scroll);
        if cost > w.stat(a, Self::pool_stat(w, a)) {
            if w.actor_kind(a).has_frenzy() && (w.is_controlled(a) || w.can_bark(a)) {
                w.bark(a, Bark::NoBlood);
            }
            return Err(Refusal::Cost);
        }
        let resolved = self.resolve_target(w, a, &def, target)?;
        // `combat` §3.4 rev 19: a request that reaches the target rules: a point discipline clears
        // the attack target and stores its point (a given thing's place), a self discipline clears it and stores
        // (0, 0, 0). Rev 26: a targeted discipline whose target passed the target tests
        // sets it to its target and stores (0, 0, 0) only when the target is in range; out of range only the walk's
        // start below writes it, and a request refused for range at once writes nothing.
        match (def.aiming(), resolved) {
            (Aiming::Point, CastTarget::Pos(p)) => {
                w.cast_attack_target(a, None);
                w.cast_attack_point(a, p);
            }
            (Aiming::Caster, _) => {
                w.cast_attack_target(a, None);
                w.cast_attack_point(a, [0.0; 3]);
            }
            (Aiming::Thing, CastTarget::Thing(t))
                if dist(w.position(a), w.position(t)) <= def.max_dist =>
            {
                w.cast_attack_target(a, Some(t));
                w.cast_attack_point(a, [0.0; 3]);
            }
            _ => {}
        }
        if let CastTarget::Thing(t) = resolved
            && dist(w.position(a), w.position(t)) > def.max_dist
        {
            if opts.walk && w.approach(a, t, def.max_dist) {
                // Rev 26 (b): the walk's start makes the target the attack target.
                w.cast_attack_target(a, Some(t));
                self.with_actor(a, |d| d.approaching = Some((def_i, resolved, opts)));
                return Ok(Started::Walking);
            }
            return Err(Refusal::OutOfRange);
        }
        if !w.can_cast(a, &def.script, level, resolved) {
            return Err(Refusal::Script);
        }
        // Start.
        if !scroll && let Some(i) = self.instance_index(a, def_i) {
            self.with_actor(a, |d| {
                d.instances[i].recast_until = now + u64::from(def.recast(level));
            });
        }
        match resolved {
            CastTarget::Thing(t) => {
                w.set_flag(t, Flag::Targetted, true);
                w.face(a, w.position(t));
            }
            CastTarget::Pos(p) => w.face(a, p),
            CastTarget::None => {}
        }
        let motion = match def.cast_anim() {
            CastAnim::None => None,
            _ => {
                let fps = CAST_FPS * self.effects_value(a, kind::ATTACKSPEED, 0);
                w.cast_motion(a, def.cast, fps)
            }
        };
        let pending = PendingCast {
            def: def_i,
            level,
            target: resolved,
            requested_ms: now,
            cast_point_ms: now + motion.map_or(0, |m| m.cast_point_ms),
            scroll,
            scroll_item: opts.scroll_item.filter(|_| scroll),
            flags: opts.flags,
        };
        let cast_until = motion.map(|m| now + m.duration_ms);
        self.with_actor(a, |d| {
            d.pending = Some(pending);
            d.approaching = None;
            d.cast_until = cast_until;
        });
        match motion {
            Some(m) => {
                w.set_action_time(a, now + m.duration_ms);
                Ok(Started::Motion)
            }
            None => {
                self.cast_point(w, a);
                Ok(Started::AtOnce)
            }
        }
    }

    /// The use button: casts the current discipline at the thing or point under the cursor.
    pub fn use_current<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        target: CastTarget,
    ) -> Result<Started, Refusal> {
        let def = self.current_discipline(a).ok_or(Refusal::NoInstance)?;
        let name = self.catalogue.get(def).name.clone();
        self.request_cast(
            w,
            a,
            &name,
            target,
            CastOptions {
                walk: true,
                ..CastOptions::default()
            },
        )
    }

    /// Drops a started cast that has not reached its cast point (its action was cancelled).
    pub fn cancel_cast(&self, a: Id) {
        if let Some(d) = self.discs.borrow_mut().get_mut(&a) {
            d.pending = None;
            d.approaching = None;
            d.cast_until = None;
        }
    }

    /// Whether the actor is casting a discipline (`ai` §5.2 rev 30, Q883: the cast's action, from the request to
    /// its end time, the end of the cast motion; a scroll's cast included): its cast action is still the actor's
    /// action (`action_end`, the actor's action end time) and has not ended at `now`.
    pub fn casting(&self, a: Id, now: u64, action_end: u64) -> bool {
        self.discs
            .borrow()
            .get(&a)
            .and_then(|d| d.cast_until)
            .is_some_and(|end| end == action_end && now < end)
    }

    /// The cast point of the actor's started cast: the motion's cast tag, or [`Self::update_casts`] when its
    /// time has come.
    pub fn cast_point<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) {
        let Some(p) = self.with_actor(a, |d| d.pending.take()) else {
            return;
        };
        // §3.6: the scroll is used up at the cast point; gone by then, the cast is cancelled.
        if let Some(item) = p.scroll_item
            && !w.use_up_scroll(a, item)
        {
            return;
        }
        let def = self.catalogue.get(p.def).clone();
        let cost = self.cast_cost(w, a, &def, p.level, p.scroll);
        if cost > w.stat(a, Self::pool_stat(w, a)) {
            return;
        }
        if let CastTarget::Thing(t) = p.target
            && (!w.exists(t) || !target_accepted(def.flags, &self.target_facts(w, a, t)))
        {
            return;
        }
        if p.scroll {
            w.set_flag(a, Flag::ScrollCast, true);
        }
        // A discipline with neither 0x01, 0x02 nor a target flag gets no `cast` call.
        if def.aiming() != Aiming::Nothing {
            w.cast(a, &def.script, p.level, p.target);
        }
        if p.scroll {
            w.set_flag(a, Flag::ScrollCast, false);
        }
        if cost > 0.0 {
            let name = if w.actor_kind(a) == ActorKind::Human {
                effect::DECREASE_MANA
            } else {
                effect::DECREASE_BLOOD
            };
            self.start_effect(w, a, name, Magnitude::Value(-cost), 0, 0);
        }
        if let Some(s) = &def.sound {
            w.sound_3d(a, s, CAST_SOUND_VOLUME);
        }
        if def.has(flag::TERRIFYING) {
            w.alert_surroundings(a);
        }
        if def.has(flag::OFFENSIVE)
            && let CastTarget::Thing(t) = p.target
        {
            w.ai_attacked(t, a);
            if w.is_player_character(a) && !def.has(flag::NO_PARTY_NOTIFY) {
                w.alert_party(a, t);
            }
        }
        let uses = if p.scroll {
            1
        } else {
            self.with_actor(a, |d| {
                d.instances
                    .iter_mut()
                    .find(|i| i.def == p.def)
                    .map_or(1, |i| {
                        i.uses += 1;
                        i.uses
                    })
            })
        };
        w.actor_cast(a, &def.name, p.level, uses);
    }

    /// The cast point by time, and the walk-into-range requests: call once per update of the actor.
    pub fn update_casts<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) {
        let (due, walk) = {
            let discs = self.discs.borrow();
            let Some(d) = discs.get(&a) else {
                return;
            };
            (
                d.pending.is_some_and(|p| w.now_ms() >= p.cast_point_ms),
                d.approaching,
            )
        };
        if due {
            self.cast_point(w, a);
        }
        if let Some((def_i, CastTarget::Thing(t), opts)) = walk {
            let def = self.catalogue.get(def_i);
            if dist(w.position(a), w.position(t)) <= def.max_dist {
                let name = def.name.clone();
                self.with_actor(a, |d| d.approaching = None);
                // The request made in range keeps its options (a scroll's level and item, the click's flags).
                let _ = self.request_cast(w, a, &name, CastTarget::Thing(t), opts);
            }
        }
    }

    /// Clears every instance's recast time (a load or a reset of the actor's timers, §2.4).
    pub fn reset_recast(&self, a: Id) {
        self.with_actor(a, |d| {
            d.instances.iter_mut().for_each(|i| i.recast_until = 0)
        });
    }
}
