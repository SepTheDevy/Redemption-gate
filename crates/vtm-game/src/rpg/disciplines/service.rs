//! The services of the script natives on top of [`Disciplines`]: `ActorEffects` and `ActorDisciplines` of the
//! `CodexActor` natives and `DisciplineStates` of the `CodexPlayer` natives.
//!
//! The natives check their own arguments (receiver, names cut to 31 bytes, thing-id kinds); the service answers as the
//! specs state.

use std::rc::Rc;

use vtm_script::bridge::Guid;
use vtm_script::natives::actor::{CastTarget, EffectInfo, EffectKey, EffectStart};

use super::Disciplines;
use super::casting::CastOptions;
use super::world::{DisciplineWorld, Flag};
use crate::services::actor::{ActorDisciplines, ActorEffects};
use crate::services::misc::DisciplineStates;

/// The disciplines service of one world.
pub struct DisciplineService<W: ?Sized> {
    pub system: Rc<Disciplines>,
    pub world: Rc<W>,
}

impl<W: DisciplineWorld + ?Sized> DisciplineService<W> {
    pub fn new(system: Rc<Disciplines>, world: Rc<W>) -> DisciplineService<W> {
        DisciplineService { system, world }
    }
}

impl<W: DisciplineWorld + ?Sized> ActorEffects for DisciplineService<W> {
    fn add_effect(&self, a: Guid, start: &EffectStart) -> i32 {
        self.system.add_effect(&*self.world, a, start)
    }

    fn find_effect(&self, a: Guid, key: &EffectKey) -> i32 {
        self.system.find_effect(a, key)
    }

    fn remove_effect(&self, a: Guid, key: &EffectKey) -> bool {
        self.system.remove_effect(&*self.world, a, key)
    }

    fn effect_info(&self, a: Guid, key: &EffectKey) -> Option<EffectInfo> {
        self.system.effect_info(a, key)
    }

    fn expand_effect(&self, a: Guid, key: &EffectKey, duration_ms: i32, extend: bool) -> bool {
        self.system
            .expand_effect(&*self.world, a, key, duration_ms, extend)
    }

    /// A negative type or subtype matches no definition: the start value of §6.6.
    fn effects_value(&self, a: Guid, kind: i32, subtype: i32) -> f32 {
        match (u32::try_from(kind), u32::try_from(subtype)) {
            (Ok(k), Ok(s)) => self.system.effects_value(a, k, s),
            (Ok(k), Err(_)) => super::rules::kind::start_value(k) as f32,
            _ => 0.0,
        }
    }

    fn restrain(&self, a: Guid) {
        self.system.restrain(&*self.world, a, 0);
    }

    fn unrestrain(&self, a: Guid) {
        self.system.unrestrain(&*self.world, a);
    }
}

impl<W: DisciplineWorld + ?Sized> ActorDisciplines for DisciplineService<W> {
    fn discipline_level(&self, a: Guid, name: &str) -> i32 {
        self.system.discipline_level(a, name)
    }

    fn set_discipline_level(&self, a: Guid, name: &str, level: i32) -> bool {
        self.system.set_discipline_level(a, name, level)
    }

    fn set_discipline_slot(&self, a: Guid, name: &str, slot: i32) -> bool {
        self.system.set_discipline_slot(a, name, slot)
    }

    /// The natives' cast: an out-of-range target is not walked to; a refusal is silent.
    fn cast(&self, a: Guid, name: &str, target: CastTarget) {
        let _ = self
            .system
            .request_cast(&*self.world, a, name, target, CastOptions::default());
    }

    fn feed(&self, a: Guid, victim: Guid) -> bool {
        self.system.feed(&*self.world, a, victim)
    }

    fn stop_feeding(&self, a: Guid) {
        self.system.stop_feeding(&*self.world, a);
    }

    /// §7.2 `ActorActionUnstake`: false for a target without `THING_AF_STAKED`, the actor itself, or an actor that
    /// cannot act.
    fn unstake(&self, a: Guid, target: Guid) -> bool {
        let w = &*self.world;
        if target == a || !w.flag(target, Flag::Staked) {
            return false;
        }
        if w.now_ms() < w.action_time(a) || w.flag(a, Flag::Dead) || w.flag(a, Flag::Restrained) {
            return false;
        }
        w.start_unstake(a, target)
    }

    /// §7.4: false for an unknown template or when already shape-changed.
    fn shape_shift(&self, a: Guid, template: &str, flags: i32) -> bool {
        let w = &*self.world;
        if !w.template_exists(template) || w.shape_changed(a) {
            return false;
        }
        w.begin_shape_change(a, template, flags);
        true
    }

    fn end_shape_shift(&self, a: Guid) -> bool {
        let w = &*self.world;
        if !w.shape_changed(a) {
            return false;
        }
        w.end_shape_change(a);
        true
    }

    fn is_shape_shifted(&self, a: Guid) -> bool {
        self.world.shape_changed(a)
    }
}

impl<W: DisciplineWorld + ?Sized> DisciplineStates for DisciplineService<W> {
    fn discipline_mark(&self, a: Guid, discipline: &str) -> Option<bool> {
        self.system.discipline_mark(a, discipline)
    }

    fn set_discipline_mark(&self, a: Guid, discipline: &str, on: bool) {
        self.system.set_discipline_mark(a, discipline, on);
    }

    fn selected_discipline_recast(&self, p: Guid, level: i32) -> Option<i32> {
        self.system.selected_recast(p, level)
    }
}
