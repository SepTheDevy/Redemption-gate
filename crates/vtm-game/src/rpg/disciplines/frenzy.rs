//! Blood and frenzy rules after a stat change.

use vtm_script::natives::actor::Magnitude;

use super::Disciplines;
use super::rules::{
    FRENZY_APPEARANCE_CHANCE, FRENZY_ENTER, FRENZY_LEAVE, FRENZY_NEAR, effect, stat,
};
use super::world::{Bark, DisciplineWorld, FeedMotion, Flag, Id};
use crate::rpg::combat::types::{ActorKind, effect as combat_effect, unit};

/// The red flash of a controlled player entering frenzy, ms.
pub const FRENZY_FLASH_MS: u32 = 800;

impl Disciplines {
    /// Whether the actor is in frenzy (the AI's frenzy mode, `AIIsFrenzied`).
    pub fn is_frenzied(&self, a: Id) -> bool {
        self.frenzied.borrow().contains(&a)
    }

    /// The rules after any change of a current stat: call it after every store of `blood` or `frenzy` made
    /// outside this system too (`SetActorStat`, `natives actor` §4.3). `before` is the current value before the
    /// change.
    pub fn stat_changed<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, s: i32, before: f32) {
        match s {
            stat::FRENZY => self.frenzy_changed(w, a, before),
            stat::BLOOD => {
                let b = w.stat(a, stat::BLOOD);
                let k = w.actor_kind(a);
                if k == ActorKind::Human && !w.flag(a, Flag::NoBleed) && b == 0.0 && before != 0.0 {
                    w.kill(a, 0);
                } else if k.has_frenzy() {
                    let low = 0.2 * w.stat(a, stat::BLOOD_POOL);
                    if before > low && b <= low && w.can_bark(a) {
                        w.bark(a, Bark::LowBlood);
                    }
                }
            }
            _ => {}
        }
    }

    fn frenzy_changed<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id, before: f32) {
        if !w.actor_kind(a).has_frenzy() {
            // Other types keep frenzy 0.
            if w.stat(a, stat::FRENZY) != 0.0 || w.base_stat(a, stat::FRENZY) != 0.0 {
                w.store_base_stat(a, stat::FRENZY, 0.0);
                w.store_stat(a, stat::FRENZY, 0.0);
            }
            return;
        }
        let f = w.stat(a, stat::FRENZY);
        if before <= FRENZY_NEAR && f > FRENZY_NEAR && w.can_bark(a) {
            w.bark(a, Bark::NearFrenzy);
        }
        let frenzied = self.is_frenzied(a);
        if !frenzied && !w.flag(a, Flag::Staked) && f >= FRENZY_ENTER {
            self.enter_frenzy(w, a);
        } else if frenzied && f <= FRENZY_LEAVE && !w.flag(a, Flag::PermaFrenzy) {
            self.leave_frenzy(w, a);
        }
    }

    fn end_wounds<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) {
        for name in combat_effect::WOUNDS {
            self.end_effects_named(w, a, name);
        }
    }

    /// Entering frenzy.
    pub fn enter_frenzy<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) {
        if !self.frenzied.borrow_mut().insert(a) {
            return;
        }
        self.start_effect(w, a, effect::FRENZY, Magnitude::Value(0.0), 0, 0);
        self.start_effect(w, a, effect::FRZ_STRENGTH, Magnitude::Level(0), 0, 0);
        self.start_effect(w, a, effect::FRZ_DEXTERITY, Magnitude::Level(0), 0, 0);
        self.start_effect(
            w,
            a,
            effect::DECREASE_FRENZY_FAST,
            Magnitude::Level(1),
            0,
            0,
        );
        self.end_effects_named(w, a, effect::DECREASE_FRENZY);
        w.ai_frenzy(a, true);
        w.log_actor(a, "RPG_FRENZY");
        self.end_wounds(w, a);
        if w.can_bark(a) {
            w.bark(a, Bark::FrenzyStart);
        }
        if w.is_controlled(a) {
            w.screen_flash(FRENZY_FLASH_MS);
        }
        if w.loses_social_on_frenzy(a)
            && vtm_platform::draws::tagged(vtm_platform::draws::fam::DISC_FRENZY_HUMANITY, || {
                unit(w.next_rand())
            }) < FRENZY_APPEARANCE_CHANCE
        {
            let before = w.stat(a, stat::APPEARANCE);
            w.store_base_stat(a, stat::APPEARANCE, w.base_stat(a, stat::APPEARANCE) - 1.0);
            let v = self.effects_value(a, super::rules::kind::STAT, stat::APPEARANCE as u32);
            w.store_stat(a, stat::APPEARANCE, w.base_stat(a, stat::APPEARANCE) + v);
            self.stat_changed(w, a, stat::APPEARANCE, before);
        }
        let can_act = w.now_ms() >= w.action_time(a)
            && !w.flag(a, Flag::Dead)
            && !w.flag(a, Flag::Restrained);
        self.cancel_cast(a);
        w.cancel_action(a);
        if can_act && let Some(ms) = w.motion(a, FeedMotion::Frenzy, false) {
            w.set_action_time(a, w.now_ms() + ms);
        }
    }

    /// Leaving frenzy.
    pub fn leave_frenzy<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) {
        if !self.frenzied.borrow_mut().remove(&a) {
            return;
        }
        for name in [
            effect::FRENZY,
            effect::FRZ_STRENGTH,
            effect::FRZ_DEXTERITY,
            effect::DECREASE_FRENZY_FAST,
        ] {
            self.end_effects_named(w, a, name);
        }
        self.start_effect(w, a, effect::DECREASE_FRENZY, Magnitude::Level(0), 0, 0);
        self.end_wounds(w, a);
        w.ai_frenzy(a, false);
        w.log_actor(a, "RPG_UNFRENZY");
        if w.can_bark(a) {
            w.bark(a, Bark::FrenzyEnd);
        }
    }

    /// A revival ends frenzy: the state only; the revival restarts the effects.
    pub fn clear_frenzy(&self, a: Id) {
        self.frenzied.borrow_mut().remove(&a);
    }
}
