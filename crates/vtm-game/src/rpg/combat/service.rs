//! The `ActorCombat` service of the `CodexActor` natives (`services::actor`; `natives actor` §4.5, §9.2, §9.3) on
//! top of [`Combat`].
//!
//! The natives check their own arguments (amount above 0, type 0..9, the target id); the service answers as
//! `natives actor` states and leaves the parts other systems own (the rest of a revival, `ActorStill`,
//! `ActorActionActivate`) to [`OtherActions`].

use std::rc::Rc;

use vtm_script::bridge::Guid;

use super::system::{Aim, Combat, Hit, aim_rows};
use super::types::{DamageType, HitKind};
use super::world::{Category, CombatWorld, Spawn};
use crate::services::actor::ActorCombat;
use crate::services::thing::{Aim as FireAim, Projectiles, Vec3};

/// The actions of `ActorCombat` that other systems own.
pub trait OtherActions {
    /// `ActorStill`.
    fn still(&self, a: Guid);
    /// `ActorActionActivate`.
    fn activate(&self, a: Guid, target: Guid, flags: i32) -> bool;
    /// The parts of `ReviveActor` other than the flags, the stake and the health: removal cancelled, shape
    /// change ended, frenzy and limping cleared, effects restarted, blood and mana, humanity, idle motion, AI reset,
    /// `death_awaken`.
    fn revive_rest(&self, a: Guid, hp_share: f32, blood_share: f32);
}

/// The combat service of one world.
pub struct CombatService<W: ?Sized> {
    pub combat: Combat,
    pub world: Rc<W>,
}

impl<W: CombatWorld + OtherActions + ?Sized> CombatService<W> {
    pub fn new(world: Rc<W>) -> CombatService<W> {
        CombatService {
            combat: Combat::new(),
            world,
        }
    }
}

impl<W: CombatWorld + OtherActions + ?Sized> ActorCombat for CombatService<W> {
    /// Death without damage (`SetActorHealth`, `SetActorMaxHealth`): damage type normal, amount 0.
    fn kill(&self, a: Guid, killer: Guid) {
        self.combat.kill(
            &*self.world,
            a,
            killer,
            0.0,
            DamageType::Normal,
            HitKind::Direct,
        );
    }

    /// `DamageActor`: a direct hit with the soak.
    fn damage(&self, a: Guid, amount: f32, damage_type: i32, attacker: Guid) {
        let Some(t) = DamageType::from_i32(damage_type) else {
            return;
        };
        self.combat.damage(
            &*self.world,
            a,
            Hit::new(amount, t, HitKind::Direct, attacker),
        );
    }

    fn heal(&self, a: Guid, amount: f32) {
        self.combat.heal(&*self.world, a, amount);
    }

    fn revive(&self, a: Guid, hp_share: f32, blood_share: f32) {
        self.combat.revive(&*self.world, a, hp_share);
        self.world.revive_rest(a, hp_share, blood_share);
    }

    /// `CancelActorAction`: nothing while the actor cannot act; an attack or swing ends; any other action is the
    /// world's.
    fn cancel_action(&self, a: Guid) {
        let w = &*self.world;
        if w.now_ms() < w.action_time(a)
            || w.actor_flag(a, super::world::ActorFlag::Dead)
            || w.actor_flag2(a, super::world::ActorFlag2::Restrained)
        {
            return;
        }
        self.combat.cancel_attack_in(w, a);
        w.cancel_action(a);
    }

    fn still(&self, a: Guid) {
        self.combat.cancel_attack_in(&*self.world, a);
        self.world.still(a);
    }

    fn attack(&self, a: Guid, target: Guid, mode: i32, flags: i32) -> bool {
        self.combat
            .start_attack(&*self.world, a, Aim::Thing(target), mode, flags)
    }

    fn activate(&self, a: Guid, target: Guid, flags: i32) -> bool {
        self.world.activate(a, target, flags)
    }
}

/// `FireProjectileAtThing` / `FireProjectileAtPos`: not an attack (no attack motion,
/// no weapon foley, no ammunition).
impl<W: CombatWorld + OtherActions + ?Sized> Projectiles for CombatService<W> {
    fn fire(&self, shooter: Guid, template: &str, aim: FireAim, offset: Vec3) -> Guid {
        let w = &*self.world;
        if !w.exists(shooter) {
            return 0;
        }
        let raised = |t: Guid| {
            let p = w.position(t);
            [p[0], p[1], p[2] + w.shape(t).aim_height()]
        };
        let target = match aim {
            FireAim::Thing(t) => {
                if !w.exists(t) {
                    return 0;
                }
                raised(t)
            }
            FireAim::Pos(p) => p,
        };
        // S = position + (0, 0, h(shooter)) + offset in the shooter's axes.
        let rows = w.rows(shooter);
        let mut start = raised(shooter);
        for (k, s) in start.iter_mut().enumerate() {
            *s += offset[0] * rows[0][k] + offset[1] * rows[1][k] + offset[2] * rows[2][k];
        }
        let d = [
            target[0] - start[0],
            target[1] - start[1],
            target[2] - start[2],
        ];
        let degenerate = d == [0.0; 3];
        // A = S: implementation-defined; created at S with the shooter's rotation and no velocity (recommended).
        let pose = if degenerate { rows } else { aim_rows(d) };
        let mut s = Spawn::at(template, start, pose, shooter);
        s.owner = shooter;
        s.no_velocity = degenerate;
        let Some(id) = w.spawn(&s) else {
            return 0;
        };
        if w.category(id) != Category::Projectile {
            w.remove(id);
            return 0;
        }
        self.combat.projectile_created(w, id);
        id
    }
}
