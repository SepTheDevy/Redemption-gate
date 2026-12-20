//! Combat in the live engine (m6-int-scn): `impl CombatWorld for Handle`, the per-frame attack,
//! projectile, explosion and stake updates, and the `ActorCombat` natives over [`vtm_game::rpg::combat::Combat`].
//!
//! A wielded default weapon is not a thing of the world (`load` §4.4: the template the actor takes when brought
//! alive); combat addresses it by the id `-actor` ([`weapon_id`]), whose template is the wielded one.

use std::cell::RefCell;
use std::collections::HashMap;

use vtm_formats::ent::foley::Event as FoleyEvent;
use vtm_game::anim::motion::{MotionRequest, request};
use vtm_game::anim::player::LayerId;
use vtm_game::anim::random::RandomSource;
use vtm_game::rpg::combat::data::{ActorCombatData, ProjectileData, WeaponData};
use vtm_game::rpg::combat::system::Aim;
use vtm_game::rpg::combat::types::{ActorKind, DamageType, EffectType, Stat};
use vtm_game::rpg::combat::world::{
    ActorFlag, ActorFlag2, AiNotice, AttackClip, Category, CombatWorld, DeathInfo, Id, Motion,
    Shape, Spawn, ThingFlag,
};
use vtm_game::rpg::combat::{Combat, Hit};
use vtm_game::rpg::disciplines::world::{DisciplineWorld, Flag};
use vtm_game::services::actor::ActorStats;
use vtm_game::world::modifiers::{Mod, collect_template};
use vtm_script::bridge::Guid;
use vtm_script::natives::actor::{Layer, Magnitude};

use super::Handle;

/// The stat order of the kill's recompute of every current value (`combat` rev 17 §12 "Humanity" step 2; stat
/// numbers of `natives actor` §4.2).
const RECOMPUTE_ORDER: [i32; 19] = [
    13, 6, 16, 15, 11, 1, 10, 8, 14, 9, 7, 4, 17, 18, 12, 3, 2, 0, 5,
];

/// A clip's length and its attack, hold and arrow-mesh tags.
fn attack_clip_of(clip: &vtm_game::anim::clip::Clip) -> AttackClip {
    let tags = clip.tags();
    AttackClip {
        frames: clip.duration(),
        attack_tags: tags
            .iter()
            .filter(|t| t.kind == 4 || t.kind == 5)
            .map(|t| t.frame)
            .collect(),
        hold_tag: tags.iter().find(|t| t.kind == 16).map(|t| t.frame),
        arrow_tag: tags.iter().find(|t| t.kind == 8).map(|t| t.frame),
    }
}

/// The `ActorActionAttack` flag of a forced attack order (`natives actor` §9.3: "2 when the player attacks, the
/// party joins in even against pedestrians"; the click's CTRL flag, `hud` §13.6).
pub(crate) const ATTACK_FLAG_FORCED: i32 = 2;

/// The id of an actor's wielded default weapon.
pub fn weapon_id(actor: Guid) -> Id {
    -actor
}

/// Whether an attack in its approach makes the actor busy for the AI's tests: no (`ai` rev 24 §4.3 "Busy", Q364
/// answered: an attack order sets the busy time to the order's own moment; only the swing is busy).
pub(crate) const APPROACH_IS_BUSY: bool = false;

/// Combat's engine-side state.
#[derive(Default)]
pub struct CombatPart {
    pub combat: Combat,
    /// The owner of each projectile or explosion combat created (a script may set a projectile's,
    /// `natives misc` §6).
    pub(crate) owners: RefCell<HashMap<Id, Id>>,
    /// Things combat created that it updates each frame (projectiles, explosions).
    flying: RefCell<Vec<Id>>,
    /// Explosion scripts read so far, by lower-case
    /// name; `None` for a script that cannot be read or has no accepted command (read again next time).
    scripts: RefCell<HashMap<Vec<u8>, std::rc::Rc<vtm_formats::ent::explosions::Script>>>,
    /// The physics step of a flying projectile computed by `physics_target` and not yet committed or reacted to.
    steps: RefCell<HashMap<Id, vtm_game::sim::walk::PhysicsStep>>,
    /// The flying things updated in this frame's thing pass (their own update, `animation` §14).
    updated: RefCell<std::collections::HashSet<Id>>,
    /// The flying things there were when this frame's thing pass began.
    pass_start: RefCell<std::collections::HashSet<Id>>,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl Handle {
    pub(crate) fn combat_part(&self) -> Option<std::rc::Rc<super::rpg::Rpg>> {
        self.rpg()
    }

    /// The collected template modifiers of a thing (its own) or a pseudo weapon (its template's). An item held in
    /// an inventory or a hand (gone from the world, record kept) has its own record's modifiers too: `hud`
    /// §13.5, a weapon picked up from the world (the spear of `m6/items_probe`) keeps its weapon lines.
    fn thing_mods(&self, t: Id) -> Option<Vec<Mod>> {
        if t < 0 {
            let w = self
                .on(-t, |r, ti, _| r.world.things[ti].wielded.clone())
                .flatten()?;
            return self
                .run(|_, i| collect_template(w.as_bytes(), &i.tables.templates).ok())
                .flatten();
        }
        self.on(t, |r, ti, _| r.world.things[ti].modifiers.clone())
            .or_else(|| self.on_held(t, |r, ti, _| r.world.things[ti].modifiers.clone()))
    }

    /// The XP value of an actor: as set by `SetActorXPValue`,
    /// else the template's (data id 53, default 100).
    pub(crate) fn xp_value(&self, a: Guid) -> i32 {
        if let Some(v) = self.aext(a, |e| e.xp_value) {
            return v;
        }
        ActorCombatData::from_mods(&self.thing_mods(a).unwrap_or_default()).xp
    }

    /// One frame of an actor's attack, in that actor's update ([`Handle::update_ai`]).
    pub fn update_actor_attack(&self, g: Guid) {
        if let Some(rpg) = self.combat_part() {
            rpg.combat.combat.update_attack(self, g);
        }
    }

    /// One frame of combat after the actors' updates (group A of contract §7.1; the actors' attacks run in their own
    /// updates, [`Handle::update_ai`]): the projectiles and explosions combat made, then the stakes.
    /// The flight or explosion step of a projectile or explosion in its own thing update (`animation` §14, `ai`
    /// §4.3: things in the update order; O `feed` t = 372: `spawn:proj_stake#13` hits in its update, before the scene
    /// things' updates). A thing not in the flying list does nothing.
    pub fn update_flying_thing(&self, p: Id) {
        let Some(rpg) = self.combat_part() else {
            return;
        };
        // Things made during the pass are not in it (the order is taken before it): they take their first step in
        // the frame's combat update below, as before.
        if !rpg.combat.flying.borrow().contains(&p) || !CombatWorld::exists(self, p) {
            return;
        }
        rpg.combat.updated.borrow_mut().insert(p);
        self.flying_step(&rpg, p);
    }

    fn flying_step(&self, rpg: &super::rpg::Rpg, p: Id) {
        if rpg.combat.combat.is_flying(p) {
            rpg.combat.combat.update_projectile(self, p);
        }
        if rpg.combat.combat.is_exploding(p) {
            rpg.combat.combat.explosion_update(self, p);
        }
    }

    /// Tag 8 of a clip: the wielded model's arrow mesh is shown.
    pub fn arrow_tag(&self, a: Id) {
        vtm_game::rpg::combat::world::CombatWorld::arrow_mesh(self, a, true);
    }

    /// An attack-frame tag of a clip with no attack of the actor running.
    pub fn free_attack_tag(&self, a: Id) {
        if let Some(rpg) = self.combat_part() {
            rpg.combat.combat.free_attack_tag(self, a);
        }
    }

    /// `combat` §3.4 rev 19: sets (`Some`) or clears (`None`) the actor's attack target, the target of
    /// its last action (a use, a pick-up, a cast, a feed, an unstake, a walking drop order set it; the end of a walk,
    /// the cancel of a click order, the end of a feed and a point or self discipline's cast request clear it).
    pub(crate) fn note_action_target(&self, a: Guid, t: Option<Guid>) {
        if let Some(rpg) = self.combat_part() {
            rpg.combat.combat.set_action_target(a, t);
        }
    }

    /// `combat` §3.4 rev 19: stores the actor's attack point (a walking drop order's point, a cast
    /// request that reaches the target rules).
    pub(crate) fn note_attack_point(&self, a: Guid, p: [f32; 3]) {
        if let Some(rpg) = self.combat_part() {
            rpg.combat.combat.store_attack_point(a, p);
        }
    }

    /// The start of the frame's thing pass: the flying things there are now.
    pub fn combat_pass_start(&self) {
        if let Some(rpg) = self.combat_part() {
            *rpg.combat.pass_start.borrow_mut() =
                rpg.combat.flying.borrow().iter().copied().collect();
        }
    }

    pub fn update_combat(&self) {
        let Some(rpg) = self.combat_part() else {
            return;
        };
        let flying = rpg.combat.flying.borrow().clone();
        let updated = std::mem::take(&mut *rpg.combat.updated.borrow_mut());
        let pass_start = std::mem::take(&mut *rpg.combat.pass_start.borrow_mut());
        let mut keep = Vec::new();
        for &p in &flying {
            if !CombatWorld::exists(self, p) {
                // A network game's host: a flying thing of another live location flies on in that location's update.
                if self.net_elsewhere(p) {
                    keep.push(p);
                }
                continue;
            }
            // `combat` §6.3 (rev 7 spin, rev 14 O `ranged` crossbow bolts): a projectile an attack made during
            // this frame's thing pass takes its first step in the next frame; §11.1 "Script timing": so does an
            // explosion created during the things' updates (by a projectile in its own update), and every other
            // flying thing that was not there when the pass began.
            let made_in_pass = !pass_start.contains(&p);
            if !updated.contains(&p) && !made_in_pass {
                self.flying_step(&rpg, p);
            }
            if CombatWorld::exists(self, p)
                && (rpg.combat.combat.is_flying(p) || rpg.combat.combat.is_exploding(p))
            {
                keep.push(p);
            }
        }
        // Things made during these updates (explosions of hits, children of commands) are first updated in the next
        // frame and stay listed.
        rpg.combat
            .flying
            .borrow_mut()
            .retain(|x| keep.contains(x) || !flying.contains(x));
        rpg.combat.combat.update_stakes(self);
    }

    pub(crate) fn combat_busy(&self, a: Guid) -> bool {
        self.combat_part()
            .is_some_and(|r| r.combat.combat.is_attacking(a))
    }

    /// The AI's busy test of a running attack (`ai` rev 24 §4.3 "Busy", §7.2 "a busy actor"; Q364 answered,
    /// [`APPROACH_IS_BUSY`] false): only the swing counts, an attack still approaching its target does not (O
    /// `m6/ai_party`: Wilhem's attack order of t = 122 walks to its target and his decisions of t = 138, 154, …
    /// still make the rank-9 draw of §7.2).
    ///
    /// Rev 25 ("When the busy actor decides again"): the busy test is "busy time later than now"; a swing whose
    /// next-action time has been reached is free for the brain although it ends only in the action step that follows
    /// (O `m4/movement_dense` t = 267), so the swing itself adds nothing to the next-action-time test of
    /// `AiWorld::busy`; only an approach can (with [`APPROACH_IS_BUSY`]).
    pub(crate) fn combat_busy_for_ai(&self, a: Guid) -> bool {
        self.combat_part().is_some_and(|r| {
            APPROACH_IS_BUSY && r.combat.combat.is_attacking(a) && !r.combat.combat.is_swinging(a)
        })
    }

    /// The target of the actor's running attack (`AiWorld::action`), `None` without one.
    pub(crate) fn combat_action_target(&self, a: Guid) -> Option<Guid> {
        // `ai` §4.2 rev 15: the guard search finds an attack directed at an actor or player (the attacking player of
        // `m6/ai_guard` frame 70), so the attack's target is reported (0 for a position attack).
        self.combat_part()?.combat.combat.attack_target(a)
    }

    pub(crate) fn combat_in_reach(&self, a: Guid, target: Guid) -> bool {
        let Some(r) = self.combat_part() else {
            return false;
        };
        let w = weapon_id(a);
        let Some((data, m)) = (CombatWorld::weapon(self, a) != 0)
            .then(|| r.combat.combat.current_mode(self, w))
            .flatten()
        else {
            return false;
        };
        let reach = data.modes[m].max_distance;
        vtm_game::rpg::combat::rules::in_reach(
            CombatWorld::position(self, a),
            &CombatWorld::shape(self, a),
            CombatWorld::position(self, target),
            &CombatWorld::shape(self, target),
            reach,
        )
    }

    pub(crate) fn combat_cancel(&self, a: Guid) {
        if let Some(r) = self.combat_part() {
            r.combat.combat.cancel_attack_in(self, a);
        }
    }

    pub(crate) fn combat_attack(&self, a: Guid, target: Guid, alt: bool) -> bool {
        self.combat_part().is_some_and(|r| {
            r.combat
                .combat
                .start_attack(self, a, Aim::Thing(target), i32::from(alt), 0)
        })
    }

    /// `ActorActionAttack`. `ai` §6.3 "party order": an attack the controlled character is ordered to make
    /// on an actor alerts the party (O `m6/ai_party` s 130: the player's order on `cappA`; its pet takes the target
    /// and wakes, `ai` §9.2); the alert is made by the start itself (`CombatWorld::attack_started`).
    pub fn native_attack(&self, a: Guid, target: Guid, mode: i32, flags: i32) -> bool {
        self.combat_part().is_some_and(|r| {
            r.combat
                .combat
                .start_attack(self, a, Aim::Thing(target), mode, flags)
        })
    }

    /// `ai` §6.3 "party order": the controlled character orders an attack on an actor; the party is alerted,
    /// against a pedestrian walker or a guard-style actor only when the order is forced. The forced order is the one
    /// with flag 2 (`natives actor` §9.3 `ActorActionAttack`: "2 when the player attacks, the party joins in even
    /// against pedestrians"; `hud` §13.6: a click attack with CTRL held carries flag 2; Q545). Rev 27: made at
    /// every start of an attack of the controlled character, whatever made it (a script, a click, the held attack
    /// button, its own brain), with that start's flag 2 as the forced choice; starts by other actors make none.
    pub(crate) fn attack_ordered(&self, a: Guid, target: Guid, flags: i32) {
        if self.is_controlled(a)
            && let Some(r) = self.rpg()
        {
            r.ai.ai
                .party_order(self, target, flags & ATTACK_FLAG_FORCED != 0);
        }
    }

    pub(crate) fn is_controlled(&self, a: Guid) -> bool {
        a != 0
            && self
                .run(|r, _| r.controlled().map(|ti| r.guid(ti)))
                .flatten()
                == Some(a)
    }

    /// `DamageActor`: a direct hit with the soak.
    pub fn native_damage(&self, a: Guid, amount: f32, damage_type: i32, attacker: Guid) {
        let (Some(r), Some(t)) = (self.combat_part(), DamageType::from_i32(damage_type)) else {
            return;
        };
        r.combat.combat.damage(
            self,
            a,
            Hit::new(
                amount,
                t,
                vtm_game::rpg::combat::types::HitKind::Direct,
                attacker,
            ),
        );
    }

    pub fn native_kill(&self, a: Guid, killer: Guid) {
        if let Some(r) = self.combat_part() {
            r.combat.combat.kill(
                self,
                a,
                killer,
                0.0,
                DamageType::Normal,
                vtm_game::rpg::combat::types::HitKind::Direct,
            );
        }
    }

    pub fn native_heal(&self, a: Guid, amount: f32) {
        if let Some(r) = self.combat_part() {
            r.combat.combat.heal(self, a, amount);
        }
    }

    /// `FireProjectileAtThing` / `FireProjectileAtPos`.
    pub fn native_fire(
        &self,
        shooter: Guid,
        template: &str,
        aim: vtm_game::services::thing::Aim,
        offset: [f32; 3],
    ) -> Guid {
        use vtm_game::rpg::combat::system::aim_rows;
        use vtm_game::services::thing::Aim as FireAim;
        let Some(rpg) = self.combat_part() else {
            return 0;
        };
        if !CombatWorld::exists(self, shooter) {
            return 0;
        }
        let raised = |t: Guid| {
            let p = CombatWorld::position(self, t);
            [p[0], p[1], p[2] + CombatWorld::shape(self, t).aim_height()]
        };
        let target = match aim {
            FireAim::Thing(t) => {
                if !CombatWorld::exists(self, t) {
                    return 0;
                }
                raised(t)
            }
            FireAim::Pos(p) => p,
        };
        let rows = CombatWorld::rows(self, shooter);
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
        let pose = if degenerate { rows } else { aim_rows(d) };
        let mut s = Spawn::at(template, start, pose, shooter);
        s.owner = shooter;
        s.no_velocity = degenerate;
        let Some(id) = CombatWorld::spawn(self, &s) else {
            return 0;
        };
        if CombatWorld::category(self, id) != Category::Projectile {
            CombatWorld::remove(self, id);
            return 0;
        }
        rpg.combat.combat.projectile_created(self, id);
        id
    }

    fn actor_flag_name(f: ActorFlag) -> &'static str {
        match f {
            ActorFlag::Invul => "INVUL",
            ActorFlag::InvulToPhysical => "INVULTOPHYSICAL",
            ActorFlag::Dead => "DEAD",
            ActorFlag::Staked => "STAKED",
            ActorFlag::NoBleed => "NOBLEED",
            ActorFlag::CanBehead => "CANBEHEAD",
            ActorFlag::Party => "PARTY",
            ActorFlag::HurtBySilver => "HURTBYSILVER",
            ActorFlag::Neutral => "NEUTRAL",
            ActorFlag::TalkTo => "TALKTO",
            ActorFlag::HumanityLoss => "HUMANITYLOSS",
            ActorFlag::HumanityTrack => "HUMANITYTRACK",
            ActorFlag::NoSkelDeath => "NOSKELDEATH",
            ActorFlag::AlwaysGibKill => "ALWAYSGIBKILL",
            ActorFlag::CanGibKill => "CANGIBKILL",
            ActorFlag::Ethereal => "ETHEREAL",
        }
    }

    /// The world transforms of an actor's bones in the current pose.
    fn bone_frames(&self, a: Id) -> Option<Vec<vtm_game::anim::pose::Affine>> {
        self.on(a, |r, ti, _| {
            let frame_no = r.frame_no;
            let t = &r.world.things[ti];
            let rot = t.rotation;
            let object = vtm_game::anim::pose::Affine {
                r: std::array::from_fn(|i| std::array::from_fn(|c| f64::from(rot[c][i]))),
                t: t.position.map(f64::from),
            };
            let an = r.anims[ti].as_mut()?;
            let pose = an.player.ensure_pose(frame_no).to_vec();
            let bones = vtm_game::anim::pose::bone_world(&an.model, &pose);
            Some(bones.iter().map(|b| object.mul(b)).collect())
        })
        .flatten()
    }

    /// Things with an expiry time: a thing with 0 < expiry < G (G the
    /// frame's game time; the viewed player never expires) is removed as by `Remove` (with its destroy template) and
    /// deleted at once, at the start of the frame's thing pass (the equivalence of §4.3.1: deciding rule 1 for every
    /// thing at the start of the pass), newest first. It makes no update of its own in the frame, is never listed
    /// with `THING_FLAG_REMOVE` and is not drawn; its emitter drains. A container's debris has its own rule
    /// ([`Handle::expire_debris`]).
    pub fn expire_things(&self) {
        let now = self.st().game_ms;
        self.start_body_fades(now);
        let viewed = self
            .run(|r, _| r.controlled().map(|ti| r.guid(ti)))
            .flatten();
        let due: Vec<Guid> = {
            let st = self.st();
            st.sys
                .thing
                .ext
                .iter()
                .filter(|&(&g, e)| {
                    e.expire_ms > 0 && i64::from(e.expire_ms) < now && Some(g) != viewed
                })
                .map(|(&g, _)| g)
                .collect()
        };
        // A network game's host: a thing of another live location expires in that location's update.
        let due: Vec<Guid> = due
            .into_iter()
            .filter(|&g| !self.net_elsewhere(g))
            .collect();
        if due.is_empty() {
            return;
        }
        // The visit order of the thing pass: the most recently entered first.
        let order: Vec<Guid> = self.run(|r, _| r.entry_order()).unwrap_or_default();
        let mut due: Vec<(usize, Guid)> = due
            .into_iter()
            .map(|g| (order.iter().position(|&x| x == g).unwrap_or(usize::MAX), g))
            .collect();
        due.sort_by_key(|&(i, g)| (std::cmp::Reverse(i), g));
        for (_, g) in due {
            self.st().sys.thing.ext.entry(g).or_default().expire_ms = 0;
            if DisciplineWorld::exists(self, g) {
                // Removed as by `Remove`: with its destroy template; then deleted at once.
                self.make_destroy_template(g);
                self.remove_thing(g);
                self.delete_now(g);
            }
        }
    }

    /// `combat` rev 26 §12 "Later": a dead non-player actor's model starts to fade out (its alpha to 0
    /// over 4800 ms, `world` §8.1) in the first frame whose game time is above its fade start; a kept body
    /// fades as well and stays as an invisible thing.
    fn start_body_fades(&self, now: i64) {
        let due: Vec<Guid> = self
            .st()
            .sys
            .thing
            .ext
            .iter()
            .filter(|(_, e)| {
                e.death_fade_ms > 0 && !e.death_fade_started && i64::from(e.death_fade_ms) < now
            })
            .map(|(&g, _)| g)
            .collect();
        for g in due {
            self.st()
                .sys
                .thing
                .ext
                .entry(g)
                .or_default()
                .death_fade_started = true;
            if DisciplineWorld::exists(self, g)
                && vtm_game::services::thing::RenderModel::has_model(self, g)
            {
                vtm_game::services::thing::RenderModel::set_alpha(
                    self,
                    g,
                    0.0,
                    vtm_game::rpg::combat::system::BODY_FADE_MS,
                );
            }
        }
    }

    /// Deletes a removed thing at once (`natives thing` §4.3.1 rule 1: an expired thing is deleted at its visit,
    /// not at the next one): it leaves the world now, the item system forgets it and its scripts are told.
    pub fn delete_now(&self, g: Guid) {
        let deleted = self
            .run(|r, _| {
                let ti = r.index_of(g)?;
                r.discard_thing(ti);
                r.to_delete.retain(|&x| x != ti);
                Some(())
            })
            .flatten()
            .is_some();
        if !deleted {
            return;
        }
        self.item_thing_deleted(g);
        if let Some(h) = self.0.host.borrow().clone() {
            h.thing_destroyed(g);
        }
    }

    /// A thing brought alive while the location runs: an explosion, whoever created it (a script's `SpawnThing`, an
    /// explosion command, a projectile), starts its script; combat's own spawns register again
    /// with their owner.
    pub fn combat_thing_created(&self, g: Guid) {
        let Some(rpg) = self.combat_part() else {
            return;
        };
        if CombatWorld::category(self, g) != Category::Explosion
            || rpg.combat.combat.is_exploding(g)
        {
            return;
        }
        if let Some((data, commands)) = CombatWorld::explosion_setup(self, g) {
            rpg.combat.combat.explosion_created(self, g, data, commands);
            let mut f = rpg.combat.flying.borrow_mut();
            if !f.contains(&g) {
                f.push(g);
            }
        }
    }

    /// An explosion script by name.
    fn explosion_script(
        &self,
        name: &str,
    ) -> Option<std::rc::Rc<vtm_formats::ent::explosions::Script>> {
        let rpg = self.combat_part()?;
        let key = name.to_ascii_lowercase().into_bytes();
        if let Some(s) = rpg.combat.scripts.borrow().get(&key) {
            return Some(s.clone());
        }
        let script = self
            .run(|_, i| {
                let mut o = i
                    .res
                    .open_resource(&i.fs, &vtm_formats::archive::Resource::Explosion(&key))?;
                let mut bytes = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = o.stream.read(&mut buf, 1, 4096);
                    if n == 0 {
                        break;
                    }
                    bytes.extend_from_slice(&buf[..n]);
                }
                let s = vtm_formats::ent::explosions::Script::parse(&bytes, &i.tables.templates);
                s.is_kept().then_some(s)
            })
            .flatten()?;
        let script = std::rc::Rc::new(script);
        rpg.combat.scripts.borrow_mut().insert(key, script.clone());
        Some(script)
    }

    fn foley_source_file(&self, source: Id) -> Option<Vec<u8>> {
        if source < 0 {
            let w = self
                .on(-source, |r, ti, _| r.world.things[ti].wielded.clone())
                .flatten()?;
            return self.template_foley_file(&w);
        }
        self.thing_foley_file(source)
    }
}

/// Turns a frame's rows by the angles (a, b, c) in degrees (`particles` §1 "Turning a frame": each axis
/// replaced by the combination of the old axes given by the turn's rows, single precision, game sine and cosine).
pub fn turn_frame(rows: [[f32; 3]; 3], angles: [f32; 3]) -> [[f32; 3]; 3] {
    render::world3d::particles::EmitterFrame {
        axes: rows,
        origin: [0.0; 3],
    }
    .turned(angles)
    .axes
}

/// `combat` §6.3 rev 7 "Spin": the turn of one physics step of a thing with rotation velocity `w` (degrees per
/// second) over a frame step of `ms` milliseconds (dt as a single): the angles dt·w.
pub fn spin_angles(w: [f64; 3], ms: u32) -> [f32; 3] {
    let dt = ms as f32 / 1000.0;
    w.map(|v| dt * v as f32)
}

/// The template id of a thing's material sound type.
const MATERIAL_ID: u32 = 110;

/// `natives actor` rev 19: the fade of a vampire's body that turns into its skeleton lasts 1,000 ms.
const SKELETON_BODY_FADE_MS: f32 = 1000.0;

impl CombatWorld for Handle {
    fn now_ms(&self) -> u64 {
        DisciplineWorld::now_ms(self)
    }

    // `combat` §5.3, §14.3: the console's `freeammo` / `idkfa` and `combatmessages`.
    fn free_ammo(&self) -> bool {
        self.0
            .console_settings
            .borrow()
            .switch(vtm_game::ui::console::Switch::FreeAmmo)
    }

    fn combat_messages(&self) -> bool {
        self.0
            .console_settings
            .borrow()
            .switch(vtm_game::ui::console::Switch::CombatMessages)
    }

    // §5.1: the muzzle M, the weapon's fire position (id 95, in the weapon's axes) placed by the pose of the
    // attacker's `Weapon` attachment bone and the attacker's matrix; without a model the attacker's position.
    fn muzzle(&self, a: Id, weapon: Id, fire_position: [f32; 3]) -> [f32; 3] {
        let _ = weapon;
        let at = CombatWorld::position(self, a);
        let Some(point) = vtm_formats::nms::attach_id(b"Weapon") else {
            return at;
        };
        let frame = self.on(a, |r, ti, _| {
            let t = &r.world.things[ti];
            let rot = t.rotation;
            let object = vtm_game::anim::pose::Affine {
                r: std::array::from_fn(|i| std::array::from_fn(|c| f64::from(rot[c][i]))),
                t: t.position.map(f64::from),
            };
            let anim = r.anims.get(ti)?.as_ref()?;
            let set = anim.set.as_ref()?;
            let bones = vtm_game::anim::pose::bone_world(&anim.model, &anim.player.pose);
            vtm_game::anim::pose::trail_frame(set, point, &bones, &object)
        });
        match frame.flatten() {
            Some(f) => {
                let m = f.apply(fire_position.map(f64::from)).map(|v| v as f32);
                if m.iter().all(|v| v.is_finite()) {
                    m
                } else {
                    at
                }
            }
            None => at,
        }
    }

    // §5.2: the aim pose turned the way a physics thing's per-frame rotation turns it.
    fn turn_rows(&self, rows: [[f32; 3]; 3], euler: [f32; 3]) -> [[f32; 3]; 3] {
        turn_frame(rows, euler)
    }

    fn next_rand(&self) -> u32 {
        let rand = self.st().rand.clone();
        rand.map_or(0, |mut r| r.next_rand())
    }

    fn exists(&self, t: Id) -> bool {
        if t < 0 {
            return DisciplineWorld::exists(self, -t)
                && self
                    .on(-t, |r, ti, _| r.world.things[ti].wielded.is_some())
                    .unwrap_or(false);
        }
        DisciplineWorld::exists(self, t)
    }

    fn category(&self, t: Id) -> Category {
        if t < 0 {
            return Category::Weapon;
        }
        let c = self
            .on(t, |r, ti, i| r.world.things[ti].category(&i.codex))
            .unwrap_or_default();
        match c.as_str() {
            "actor" => Category::Actor,
            "player" => Category::Player,
            "item" => Category::Item,
            "prop" => Category::Prop,
            "region" => Category::Region,
            "weapon" => Category::Weapon,
            "armor" => Category::Armour,
            "projectile" => Category::Projectile,
            "container" => Category::Container,
            "explosion" => Category::Explosion,
            _ => Category::Other,
        }
    }

    fn template(&self, t: Id) -> String {
        if t < 0 {
            return self
                .on(-t, |r, ti, _| r.world.things[ti].wielded.clone())
                .flatten()
                .unwrap_or_default();
        }
        self.on(t, |r, ti, _| r.world.things[ti].tmpl.clone())
            .unwrap_or_default()
    }

    fn position(&self, t: Id) -> [f32; 3] {
        DisciplineWorld::position(self, t.abs())
    }

    fn set_position(&self, t: Id, p: [f32; 3]) {
        if t > 0 && p.iter().all(|v| v.is_finite()) {
            vtm_game::services::thing::Movement::set_position(self, t, p);
            // `movement` rev 7 §9.1: the engine's placements (the unstaking helper before the staked one, a
            // projectile at its hit point) test the regions as a walk step does.
            self.on(t, |r, ti, _| r.mark_region_test(ti));
        }
    }

    fn rows(&self, t: Id) -> [[f32; 3]; 3] {
        DisciplineWorld::rows(self, t.abs())
    }

    fn set_rows(&self, t: Id, rows: [[f32; 3]; 3]) {
        if t > 0 && rows.iter().flatten().all(|v| v.is_finite()) {
            self.on(t, |r, ti, _| {
                r.world.things[ti].rotation = rows;
                r.world.things[ti].euler = None;
            });
        }
    }

    fn face(&self, t: Id, p: [f32; 3]) {
        DisciplineWorld::face(self, t, p);
    }

    fn shape(&self, t: Id) -> Shape {
        if t < 0 {
            return Shape::None;
        }
        vtm_game::ai::AiWorld::shape(self, t)
    }

    fn thing_flag(&self, t: Id, f: ThingFlag) -> bool {
        if t < 0 {
            return false;
        }
        let n = match f {
            ThingFlag::Remove => "REMOVE",
            ThingFlag::CameraBlock => "CAMERABLOCK",
            ThingFlag::Targetted => "TARGETTED",
        };
        self.on(t, |r, ti, i| {
            r.world.things[ti].flags & i.codex.flag(n) != 0
        })
        .unwrap_or(false)
    }

    fn set_thing_flag(&self, t: Id, f: ThingFlag, on: bool) {
        if t < 0 {
            return;
        }
        let n = match f {
            ThingFlag::Remove => "REMOVE",
            ThingFlag::CameraBlock => "CAMERABLOCK",
            ThingFlag::Targetted => "TARGETTED",
        };
        self.on(t, |r, ti, i| {
            let bit = i.codex.flag(n);
            if on {
                r.world.things[ti].flags |= bit;
            } else {
                r.world.things[ti].flags &= !bit;
            }
        });
    }

    fn owner(&self, t: Id) -> Id {
        if t < 0 {
            return -t;
        }
        self.combat_part()
            .and_then(|r| r.combat.owners.borrow().get(&t).copied())
            .unwrap_or(0)
    }

    fn knows_foley_event(&self, t: Id, e: FoleyEvent) -> bool {
        self.foley_source_file(t)
            .is_some_and(|f| self.foley_knows(&f, i32::from(e.index())))
    }

    fn play_foley(&self, source: Id, e: FoleyEvent, at: Id) -> bool {
        let Some(f) = self.foley_source_file(source) else {
            return false;
        };
        self.play_foley_of(&f, i32::from(e.index()), at.abs()) != 0
    }

    fn spawn(&self, s: &Spawn) -> Option<Id> {
        let sector = self
            .on(s.near.abs(), |r, ti, _| r.world.things[ti].sector)
            .flatten();
        let g = self.create_thing(&s.template, s.position, s.rows, sector);
        if g == 0 {
            return None;
        }
        if s.lifetime_ms != 0 {
            let at = self.st().game_ms + i64::from(s.lifetime_ms);
            self.st().sys.thing.ext.entry(g).or_default().expire_ms = at as i32;
        }
        // `combat` rev 18 §9.1: the blood spurt is turned toward its attacker as `LookAtPos` turns a thing
        // before it is attached, so the link keeps that heading.
        if let Some(p) = s.look_at {
            let at = self.on(g, |r, ti, _| r.world.things[ti].position);
            if let Some(at) = at {
                let (dx, dy) = (p[0] - at[0], p[1] - at[1]);
                if dx != 0.0 || dy != 0.0 {
                    vtm_game::services::thing::ThingRegistry::set_heading(self, g, dx, dy);
                }
            }
        }
        if let Some((parent, bone)) = s.attach {
            // `combat` §9.1 rev 21: the spurt's link is the identity (flag 32768 of `natives thing`
            // §10: no link rotation).
            // `combat` §12.1 rev 25: the death smoke's link is the identity too, made with
            // `ATTACH_FLAG_AUTOREMOVE` (1).
            let flags = if s.link_identity { 32768 } else { 0 } | i32::from(s.link_autoremove);
            vtm_game::services::thing::Attachments::attach(
                self,
                parent,
                g,
                bone as i32,
                [0.0; 3],
                flags,
            );
        }
        // `combat` §12.1 (b) rev 13: a gib (or a beheading's head) whose move kind is physics gets its push, a random
        // direction e added to its velocity as 20 · (e_x, e_y, |e_z|)
        // units per second; another move kind gets no push and makes no draw.
        // Rev 20: the push is added in world axes after the template velocity is turned into the pose
        // (below); it is drawn here, in the gib's creation.
        let mut push: Option<[f64; 3]> = None;
        if s.random_push {
            let rand = self.st().rand.clone();
            push = self
                .on(g, |r, ti, _| {
                    let m = &r.sim.things[ti];
                    if m.move_kind != vtm_game::sim::walk::stub::MoveKind::Physics {
                        return None;
                    }
                    let mut rand = rand?;
                    let _f = vtm_platform::draws::family(vtm_platform::draws::fam::COMBAT_GIB_PUSH);
                    let mut next = || vtm_game::anim::random::RandomSource::next_rand(&mut rand);
                    let e = render::world3d::particles::random_direction(&mut next);
                    Some([e[0], e[1], e[2].abs()].map(|p| 20.0 * f64::from(p)))
                })
                .flatten();
        }
        if let Some(r) = self.combat_part() {
            if s.owner != 0 {
                r.combat.owners.borrow_mut().insert(g, s.owner);
            }
            let cat = CombatWorld::category(self, g);
            if matches!(cat, Category::Projectile | Category::Explosion) {
                let mut f = r.combat.flying.borrow_mut();
                if !f.contains(&g) {
                    f.push(g);
                }
            }
            if cat == Category::Projectile {
                // A physics projectile gets its template velocity turned into its pose (or none for a degenerate
                // aim, `natives thing` §8); combat makes its physics steps.
                let rows = s.rows;
                self.on(g, |r, ti, _| {
                    let m = &mut r.sim.things[ti];
                    if m.move_kind == vtm_game::sim::walk::stub::MoveKind::Physics {
                        let v = m.physics.velocity;
                        m.physics.velocity = if s.no_velocity {
                            [0.0; 3]
                        } else {
                            std::array::from_fn(|k| {
                                v[0] * f64::from(rows[0][k])
                                    + v[1] * f64::from(rows[1][k])
                                    + v[2] * f64::from(rows[2][k])
                            })
                        };
                        m.driven = true;
                    }
                });
            }
        }
        if let Some(push) = push {
            self.on(g, |r, ti, _| {
                let m = &mut r.sim.things[ti];
                for (v, p) in m.physics.velocity.iter_mut().zip(push) {
                    *v += p;
                }
            });
        }
        Some(g)
    }

    fn remove(&self, t: Id) {
        if let Some(r) = self.combat_part() {
            r.combat.steps.borrow_mut().remove(&t);
        }
        if t > 0 {
            self.remove_thing(t);
        }
    }

    fn remove_expired(&self, t: Id) {
        CombatWorld::remove(self, t);
        if t > 0 {
            self.delete_now(t);
        }
    }

    fn template_exists(&self, name: &str) -> bool {
        DisciplineWorld::template_exists(self, name)
    }

    fn bone_count(&self, a: Id) -> usize {
        vtm_game::services::thing::RenderModel::bone_count(self, a).max(0) as usize
    }

    fn has_model(&self, a: Id) -> bool {
        vtm_game::services::thing::RenderModel::has_model(self, a)
    }

    fn bone(&self, a: Id, name: &str) -> Option<usize> {
        let id = vtm_formats::nms::attach_id(name.as_bytes())?;
        let (b, _) = vtm_game::services::thing::Animation::find_tag(self, a, i32::from(id))?;
        usize::try_from(b).ok()
    }

    fn nearest_bone(&self, a: Id, p: [f32; 3]) -> usize {
        let Some(frames) = self.bone_frames(a) else {
            return 0;
        };
        let p = p.map(f64::from);
        frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let d = (0..3).map(|k| (f.t[k] - p[k]).powi(2)).sum::<f64>();
                (d, i)
            })
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .map_or(0, |x| x.1)
    }

    // `combat` §12.1: the orientation a thing attached to the bone takes:
    // the rows of the bone's world frame.
    fn bone_rows(&self, a: Id, bone: usize) -> [[f32; 3]; 3] {
        self.bone_frames(a)
            .and_then(|f| {
                f.get(bone)
                    .map(|b| std::array::from_fn(|i| std::array::from_fn(|c| b.r[c][i] as f32)))
            })
            .filter(|r: &[[f32; 3]; 3]| r.iter().flatten().all(|v| v.is_finite()))
            .unwrap_or_else(|| CombatWorld::rows(self, a))
    }

    fn bone_position(&self, a: Id, bone: usize) -> [f32; 3] {
        self.bone_frames(a)
            .and_then(|f| f.get(bone).map(|b| b.t.map(|v| v as f32)))
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .unwrap_or_else(|| CombatWorld::position(self, a))
    }

    fn actor_kind(&self, a: Id) -> ActorKind {
        DisciplineWorld::actor_kind(self, a)
    }

    fn actor_flag(&self, a: Id, f: ActorFlag) -> bool {
        let n = Handle::actor_flag_name(f);
        self.on(a, |r, ti, i| {
            r.world.things[ti].actor_flags & i.codex.actor_flag(n) != 0
        })
        .unwrap_or(false)
    }

    fn set_actor_flag(&self, a: Id, f: ActorFlag, on: bool) {
        if f == ActorFlag::Dead {
            self.set_rpg_flag(a, Flag::Dead, on);
            return;
        }
        let n = Handle::actor_flag_name(f);
        self.on(a, |r, ti, i| {
            let bit = i.codex.actor_flag(n);
            if on {
                r.world.things[ti].actor_flags |= bit;
            } else {
                r.world.things[ti].actor_flags &= !bit;
            }
        });
    }

    fn actor_flag2(&self, a: Id, f: ActorFlag2) -> bool {
        match f {
            ActorFlag2::Restrained => self.rpg_flag(a, Flag::Restrained),
            ActorFlag2::Limping => self.rpg_flag(a, Flag::Limping),
            ActorFlag2::IsBeheaded => self.rpg_flag(a, Flag::IsBeheaded),
            ActorFlag2::Feeding => self.rpg_flag(a, Flag::Feeding),
            ActorFlag2::Thrown | ActorFlag2::Throwing => false,
        }
    }

    fn set_actor_flag2(&self, a: Id, f: ActorFlag2, on: bool) {
        match f {
            ActorFlag2::Restrained => self.set_rpg_flag(a, Flag::Restrained, on),
            ActorFlag2::Limping => self.set_rpg_flag(a, Flag::Limping, on),
            ActorFlag2::IsBeheaded => self.set_rpg_flag(a, Flag::IsBeheaded, on),
            ActorFlag2::Feeding => self.set_rpg_flag(a, Flag::Feeding, on),
            ActorFlag2::Thrown | ActorFlag2::Throwing => {}
        }
    }

    fn actor_data(&self, a: Id) -> ActorCombatData {
        ActorCombatData::from_mods(&self.thing_mods(a).unwrap_or_default())
    }

    fn stat(&self, a: Id, s: Stat) -> f32 {
        ActorStats::stat(self, a, Layer::Current, s as i32)
    }

    fn soak(&self, a: Id, t: DamageType) -> f32 {
        ActorStats::soak(self, a, Layer::Current, t.index())
    }

    fn effect_value(&self, a: Id, t: EffectType) -> f32 {
        self.rpg()
            .map_or(1.0, |r| r.disc.effects_value(a, t as u32, 0))
    }

    fn health(&self, a: Id) -> f32 {
        ActorStats::health(self, a)
    }

    fn max_health(&self, a: Id) -> f32 {
        ActorStats::max_health(self, a)
    }

    fn set_health(&self, a: Id, h: f32) {
        if log::log_enabled!(log::Level::Debug) {
            let t = self.st().t;
            let old = ActorStats::health(self, a);
            log::debug!("t={t} health of {a}: {old} -> {h}");
        }
        ActorStats::store_health(self, a, h);
    }

    fn start_effect(&self, a: Id, name: &str, m: Magnitude, duration_ms: i32, creator: Id) {
        if let Some(r) = self.rpg() {
            r.disc.start_effect(self, a, name, m, duration_ms, creator);
        }
    }

    fn end_effect(&self, a: Id, name: &str) {
        if let Some(r) = self.rpg() {
            r.disc.end_effects_named(self, a, name);
        }
    }

    fn end_effects_at_death(&self, a: Id) {
        if let Some(r) = self.rpg() {
            r.disc.actor_died(self, a);
        }
    }

    fn ai_frenzied(&self, a: Id) -> bool {
        self.rpg()
            .and_then(|r| r.ai.ai.mode(a))
            .is_some_and(|m| m == vtm_game::ai::Mode::Frenzied)
    }

    fn tell_ai(&self, a: Id, n: AiNotice) {
        if let Some(r) = self.rpg() {
            r.ai.ai.notice(self, a, n);
        }
    }

    fn mark_modified(&self, a: Id) {
        Handle::mark_modified(self, a);
    }

    fn net_damaged(
        &self,
        victim: Id,
        attacker: Id,
        amount: f32,
        t: DamageType,
        kind: vtm_game::rpg::combat::types::HitKind,
    ) {
        self.net_send_damage(victim, attacker, amount, t as u8, kind.net_source());
    }

    fn remote(&self) -> bool {
        self.net_client()
    }

    fn net_swing(&self, a: Id, target: Id, weapon: Id, point: [f32; 3], mode: usize, grab: bool) {
        self.net_send_swing(a, target, weapon, point, mode, grab);
    }

    fn net_shot(
        &self,
        a: Id,
        weapon: Id,
        p: Id,
        m: [f32; 3],
        aim: [f32; 3],
        angles: [f32; 3],
        mode: usize,
    ) {
        self.net_send_shot(a, weapon, p, m, aim, angles, mode);
    }

    fn net_died(
        &self,
        victim: Id,
        killer: Id,
        amount: f32,
        t: DamageType,
        kind: vtm_game::rpg::combat::types::HitKind,
    ) {
        self.net_send_death(victim, killer, amount, t as u8, kind.net_source());
    }

    fn deliver_killed(&self, victim: Id, killer: Id) {
        self.deliver_now(&vtm_script::events::Event::killed(victim, killer));
    }

    fn deliver_hit(&self, owner: Id, target: Id, damage: f32) {
        // The weapon has no script of its own when it is a wielded default weapon.
        self.deliver_now(&vtm_script::events::Event::hit(0, owner, target, damage));
    }

    fn action_time(&self, a: Id) -> u64 {
        DisciplineWorld::action_time(self, a)
    }

    fn set_action_time(&self, a: Id, ms: u64) {
        DisciplineWorld::set_action_time(self, a, ms);
    }

    fn cancel_action(&self, a: Id) {
        if let Some(r) = self.rpg() {
            r.disc.cancel_cast(a);
        }
        // `disciplines` rev 12 §8.4: a stagger of a hit (and every engine step that ends the actor's
        // action) ends its feed as `StopFeeding` while it can act (not in the first 1,000 ms of the feed).
        self.cancel_feeding(a);
    }

    fn stop_walking(&self, a: Id) {
        vtm_game::services::thing::Movement::stop_move(self, a);
    }

    fn play_motion(&self, a: Id, m: &Motion) -> Option<u32> {
        if !m.fps.is_finite() || m.fps <= 0.0 {
            return None;
        }
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run), Some(clips)) = (st.running.as_mut(), st.clips.as_mut()) else {
            return None;
        };
        let ti = run.index_of(a)?;
        let mut rng = st.rand.clone()?;
        let an = run.anims[ti].as_mut()?;
        let set = an.set.clone()?;
        let req = MotionRequest {
            motion: m.key,
            alternative: m.alternate,
            layer: LayerId::Action,
            speed: m.fps,
            extra: Default::default(),
        };
        let started = request(&mut an.player, &set, clips, &req, &mut rng).ok()?;
        let frames = started.clip.duration();
        crate::game::head_follow_body(run, clips, ti, m.key, &mut rng);
        Some(if m.fps > 0.0 {
            (frames / m.fps * 1000.0) as u32
        } else {
            0
        })
    }

    /// `combat` §12.1 (a): the body of a vampire that turns into its skeleton is hidden; `natives actor` rev 19
    /// ("The model's alpha"): by a fade of the model's alpha over 1,000 ms (a ramp as `SetAlpha(0, 1)` makes).
    fn hide_model(&self, a: Id) {
        vtm_game::services::thing::RenderModel::set_alpha(self, a, 0.0, SKELETON_BODY_FADE_MS);
    }

    /// `combat` §9.1, `natives actor` rev 12 §4.5: a stagger's `head_impact` (and `head_staked`, `head_torpor`)
    /// on the player character's portrait head.
    fn play_head(&self, a: Id, name: &str) {
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run), Some(clips), Some(mut rng)) =
            (st.running.as_mut(), st.clips.as_mut(), st.rand.clone())
        else {
            return;
        };
        if let Some(ti) = run.index_of(a) {
            crate::game::head_motion(run, clips, ti, name.as_bytes(), &mut rng);
        }
    }

    fn attack_motion_choice(&self, a: Id, key: u16, alternate: bool) -> Option<bool> {
        let st = self.st();
        let run = st.running.as_ref()?;
        let ti = run.index_of(a)?;
        let set = run.anims[ti].as_ref()?.set.clone()?;
        match set.run(key, alternate).len() {
            0 => None,
            1 => Some(false),
            _ => Some(true),
        }
    }

    fn attack_clip(&self, a: Id, key: u16, alternate: bool) -> Option<AttackClip> {
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run), Some(clips)) = (st.running.as_mut(), st.clips.as_mut()) else {
            return None;
        };
        let ti = run.index_of(a)?;
        let set = run.anims[ti].as_ref()?.set.clone()?;
        let entry = set.run(key, alternate).first()?.clone();
        let clip = clips.get(&entry.clip_name()).ok()?;
        Some(attack_clip_of(&clip))
    }

    // `ai` §6.3 rev 27 ("party order"): every attack start of the controlled character alerts the party, forced
    // when the start carries flag 2.
    fn attack_started(&self, a: Id, target: Id, flags: i32) {
        self.attack_ordered(a, target, flags);
    }

    // `ai` §6.3 rev 6 ("controlled character's swing"): the party is alerted against the swung-at actor, unforced.
    fn swing_started(&self, a: Id, target: Id) {
        if self.is_controlled(a)
            && let Some(r) = self.rpg()
        {
            r.ai.ai.controlled_swing(self, target);
        }
    }

    fn action_clip(&self, a: Id) -> Option<AttackClip> {
        let st = self.st();
        let run = st.running.as_ref()?;
        let ti = run.index_of(a)?;
        let layer = run.anims[ti].as_ref()?.player.layer(LayerId::Action)?;
        Some(attack_clip_of(&layer.clip))
    }

    fn scale_action_speed(&self, a: Id, factor: f32) {
        let mut st = self.st();
        let Some(run) = st.running.as_mut() else {
            return;
        };
        let Some(ti) = run.index_of(a) else {
            return;
        };
        if let Some(layer) = run.anims[ti]
            .as_mut()
            .and_then(|an| an.player.layer_mut(LayerId::Action))
        {
            layer.speed *= factor;
        }
    }

    /// `combat` §3.2, §10.2 rev 15: the approach is a walk order to the target's current place with the
    /// target's standing polygon as the goal polygon (no destination search of `movement` §6.1 from the attacker).
    /// `movement` rev 26 / 28 §6.1, §9.2: the target's **stored** polygon as it is, the destination's z
    /// on its plane; a target without one gets one by the ray at its place, else an actor is not approached and
    /// another thing is approached at its fallback point ([`Handle::approach_goal`]).
    fn approach(&self, a: Id, target: Id, speed: f32) -> bool {
        let Some((p, goal)) = self.approach_goal(a, target) else {
            return false;
        };
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run), Some(install), Some(clips)) =
            (st.running.as_mut(), st.install.as_ref(), st.clips.as_mut())
        else {
            return false;
        };
        let Some(ti) = run.index_of(a) else {
            return false;
        };
        let ok = run
            .sim
            .send_actor_to_thing_on(ti, p, goal, f64::from(speed))
            .is_ok();
        if ok {
            // A walk start chooses the standard motion.
            let mut rng = st.rand.clone().expect("random generator");
            crate::game::request_standard(install, run, ti, clips, &mut rng);
            run.sync_from_sim();
        }
        ok
    }

    fn run_speed(&self, a: Id) -> f32 {
        self.on(a, |r, ti, _| r.sim.things[ti].run_speed as f32)
            .unwrap_or(0.0)
    }

    fn is_moving(&self, t: Id) -> bool {
        self.on(t, |r, ti, _| r.sim.is_moving(ti)).unwrap_or(false)
    }

    fn weapon(&self, a: Id) -> Id {
        let has = self
            .on(a, |r, ti, _| r.world.things[ti].wielded.is_some())
            .unwrap_or(false);
        if has { weapon_id(a) } else { 0 }
    }

    fn weapon_data(&self, w: Id) -> Option<WeaponData> {
        Some(WeaponData::from_mods(&self.thing_mods(w)?))
    }

    fn projectile_data(&self, p: Id) -> Option<ProjectileData> {
        Some(ProjectileData::from_mods(&self.thing_mods(p)?))
    }

    // The items in combat (m6-int-scn5; `items` §3.2, §7; §4.4, §3.4, §10.1).
    fn worn_armour(&self, a: Id) -> Id {
        self.rpg().map_or(0, |r| r.items.worn_armour(a))
    }

    /// `combat` §1.2 "Material": a thing's sound type, its template id 110 (default 0), which selects its hit
    /// foley (§4.4: `hitflesh` + value; O `c1/c1_fight_vienna` t 324, the dark Teutonic knight's `hitmetal`).
    fn material(&self, t: Id) -> i32 {
        use vtm_game::world::modifiers::find;
        let of = |r: &crate::game::Running, ti: usize| {
            find(&r.world.things[ti].modifiers, MATERIAL_ID).map_or(0, |m| m.int())
        };
        self.on(t, |r, ti, _| of(r, ti))
            .or_else(|| self.on_held(t, |r, ti, _| of(r, ti)))
            .unwrap_or(0)
    }

    fn shield(&self, a: Id) -> Id {
        self.rpg().map_or(0, |r| r.items.worn_shield(a))
    }

    fn container_damage(&self, c: Id, amount: f32) {
        if let Some(r) = self.rpg() {
            r.items.container_damage(c, amount);
        }
    }

    // `combat` §3.5: the next attack of the held attack button (the player's world input, `crate::menus`).
    fn held_attack(&self, a: Id) -> Option<(Aim, i32, i32)> {
        let held = self.st().sys.input.attack_held?;
        (held.0 == a).then_some((held.1, held.2, held.3))
    }

    // `combat` §3.7: the remembered weapon back in the hand.
    fn restore_after_consumed(&self, a: Id, _weapon: Id) {
        if let Some(r) = self.rpg() {
            r.items.restore_temporary_weapon(a);
        }
    }

    fn use_up_unit(&self, a: Id, _w: Id) {
        if let Some(r) = self.rpg() {
            r.items.use_up_weapon_unit(a);
        }
    }

    fn stake_used(&self, a: Id, _w: Id) {
        if let Some(r) = self.rpg() {
            r.items.stake_used(a);
        }
    }

    fn ammo_stack(&self, a: Id, ammo_type: u32) -> Option<(Id, i32)> {
        let r = self.rpg()?;
        r.items.ammo_stack(a, i32::try_from(ammo_type).ok()?)
    }

    fn ammo_used(&self, _a: Id, stack: Id) {
        if let Some(r) = self.rpg() {
            r.items.ammo_used(stack);
        }
    }

    // `movement` §8: the physics step of a flying projectile by the frame's game time step; the projectile is
    // driven by combat (the movement frame skips it), which tests the segment before the step is committed.
    fn physics_target(&self, p: Id, dt: f32) -> [f32; 3] {
        let step = self
            .on(p, |r, ti, _| {
                let ms = r.scene.frame_ms;
                let dt = if ms > 0 {
                    f64::from(ms) / 1000.0
                } else {
                    f64::from(dt)
                };
                // §6.3 rev 7: a thing with a rotation velocity turns in every physics step, about its own axes,
                // before the move is tested (and also when the move is then refused); its position is not changed.
                // `movement` §8 rev 20: a frozen thing makes no step at all, so it does not turn.
                let step = r.sim.physics_step(ti, dt);
                let angles = spin_angles(r.sim.rot_velocity(ti), ms);
                if step.is_some() && angles != [0.0; 3] {
                    let t = &mut r.world.things[ti];
                    t.rotation = turn_frame(t.rotation, angles);
                    t.euler = None;
                }
                step
            })
            .flatten();
        let Some(rpg) = self.combat_part() else {
            return CombatWorld::position(self, p);
        };
        match step {
            Some(s) => {
                rpg.combat.steps.borrow_mut().insert(p, s);
                s.to.map(|v| v as f32)
            }
            None => {
                rpg.combat.steps.borrow_mut().remove(&p);
                CombatWorld::position(self, p)
            }
        }
    }

    fn physics_advance(&self, p: Id, to: [f32; 3]) {
        let step = self
            .combat_part()
            .and_then(|r| r.combat.steps.borrow_mut().remove(&p));
        self.on(p, |r, ti, _| {
            match step {
                Some(s) => r.sim.physics_advance(ti, &s),
                None => r.sim.things[ti].pos = to.map(f64::from),
            }
            let m = &r.sim.things[ti];
            let t = &mut r.world.things[ti];
            t.position = m.pos.map(|v| v as f32);
            t.sector = m.sector.map(|s| s as usize);
        });
    }

    // §6.5 without `PROJ_EXPLODE_ONWALL`: the default physics reaction and, when hard, the bounce
    // foley `walk_<material>` of the surface.
    fn bounce(&self, p: Id, c: &vtm_game::rpg::combat::world::Contact) {
        let vtm_game::rpg::combat::world::Contact::Surface {
            distance,
            normal,
            material,
            ..
        } = *c
        else {
            return;
        };
        let Some(rpg) = self.combat_part() else {
            return;
        };
        let Some(mut step) = rpg.combat.steps.borrow_mut().remove(&p) else {
            return;
        };
        let hard = self
            .on(p, |r, ti, _| {
                let from = r.sim.things[ti].pos;
                let len = dist(from.map(|v| v as f32), step.to.map(|v| v as f32));
                let frac = if len > 0.0 {
                    f64::from(distance / len)
                } else {
                    0.0
                };
                match r
                    .sim
                    .physics_reaction(ti, &mut step, frac, normal.map(f64::from))
                {
                    Some(hard) => hard,
                    None => {
                        // v·n > 1: no reaction, the step goes on (movement §8).
                        r.sim.physics_advance(ti, &step);
                        false
                    }
                }
            })
            .unwrap_or(false);
        if hard && let Some(e) = vtm_game::rpg::combat::types::walk_event(material) {
            CombatWorld::play_foley(self, p, e, p);
        }
    }

    // `combat` §6.3, `movement` §8: the things and level surfaces a segment touches, nearest first. Things:
    // a ray against each collision shape, things with `THING_FLAG_DISABLECOLLIDE` left out;
    // surfaces: the first surface crossed from its front side.
    fn sweep(
        &self,
        p: Id,
        from: [f32; 3],
        to: [f32; 3],
    ) -> Vec<vtm_game::rpg::combat::world::Contact> {
        use vtm_game::rpg::combat::world::Contact;
        use vtm_game::sim::collide::{Body, query::ray_body};
        let o = from.map(f64::from);
        let e = to.map(f64::from);
        let d = [e[0] - o[0], e[1] - o[1], e[2] - o[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let mut out: Vec<Contact> = Vec::new();
        let surface = self
            .run(|r, _| {
                let sector = r.index_of(p).and_then(|ti| r.sim.things[ti].sector);
                if len == 0.0 {
                    return None;
                }
                let unit = d.map(|v| v / len);
                for (ti, m) in r.sim.things.iter().enumerate() {
                    if r.gone[ti] || r.guid(ti) == p || m.disable_collide {
                        continue;
                    }
                    if let Some(t) = ray_body(&Body::of(m, m.pos), o, unit, len) {
                        out.push(Contact::Thing {
                            id: r.guid(ti),
                            distance: t as f32,
                            point: [o[0] + unit[0] * t, o[1] + unit[1] * t, o[2] + unit[2] * t]
                                .map(|v| v as f32),
                        });
                    }
                }
                r.sim.nav.segment_contact(o, e, sector)
            })
            .flatten();
        if let Some((frac, n, at)) = surface {
            let t = frac * len;
            out.push(Contact::Surface {
                distance: t as f32,
                point: [o[0] + d[0] * frac, o[1] + d[1] * frac, o[2] + d[2] * frac]
                    .map(|v| v as f32),
                normal: n.map(|v| v as f32),
                material: self.surface_sound_type(at.sector, at.surface),
            });
        }
        let key = |c: &Contact| match c {
            Contact::Thing { distance, .. } | Contact::Surface { distance, .. } => *distance,
        };
        out.sort_by(|a, b| key(a).total_cmp(&key(b)));
        out
    }

    // §13: a decal is laid by the scene pass when it next draws the world.
    fn decal(
        &self,
        material: &str,
        point: [f32; 3],
        normal: [f32; 3],
        size: f32,
        rotation: f32,
        ms: u32,
    ) {
        self.run(|r, _| {
            r.scene.mark_requests.push(crate::scene3d::MarkRequest {
                material: material.as_bytes().to_vec(),
                point: point.map(f64::from),
                normal: normal.map(f64::from),
                size: f64::from(size),
                rotation,
                life_ms: f64::from(ms),
            })
        });
    }

    // §6.3: a step that ends outside every sector removes the projectile.
    fn in_sector(&self, p: [f32; 3]) -> bool {
        self.run(|r, _| r.sim.nav.first_sector(p.map(f64::from)).is_some())
            .unwrap_or(true)
    }

    fn things_near(&self, e: Id, centre: [f32; 3], radius: f32) -> Vec<Id> {
        // `combat` rev 27 §11.3: the sectors breadth first from the explosion's
        // own sector (`movement` §4.1's sector search: per listed sector, in portal order, the sectors behind the
        // portals whose plane lies in front of the centre closer than R, each once), and within a sector its things
        // most recently entered first. The shape and sight tests are combat's.
        self.run(|r, _| {
            let own = r.index_of(e).and_then(|ti| r.sim.things[ti].sector);
            let c = centre.map(f64::from);
            let lists = r.sim.sector_lists();
            vtm_game::sim::collide::area_visit_order(&r.sim.nav, lists, own, c, f64::from(radius))
                .into_iter()
                .filter(|&ti| !r.gone.get(ti).copied().unwrap_or(true))
                .map(|ti| r.guid(ti))
                .collect()
        })
        .unwrap_or_default()
    }

    fn is_friend(&self, a: Id, b: Id) -> bool {
        DisciplineWorld::friends(self, a, b)
    }

    fn explosion_setup(
        &self,
        e: Id,
    ) -> Option<(
        vtm_game::rpg::combat::data::ExplosionData,
        Vec<vtm_formats::ent::explosions::Command>,
    )> {
        let data = vtm_game::rpg::combat::data::ExplosionData::from_mods(&self.thing_mods(e)?);
        let script = self.explosion_script(data.script.as_deref()?)?;
        Some((data, script.commands.clone()))
    }

    fn arrow_mesh(&self, a: Id, shown: bool) {
        // §3.4 rev 19: the part visibility the wielded model's draw honours (`scene3d.rs`).
        if self.on(a, |_, _, _| ()).is_some() {
            self.ext(a, |e| e.parts.arrow_hidden = !shown);
        }
    }

    fn explosion_command(&self, e: Id, c: &vtm_formats::ent::explosions::Command) {
        // `combat` §11.1: the light commands drive the explosion's dynamic light (`scene3d/explights.rs`).
        self.explosion_light_command(e, c);
    }

    fn death_outcomes(&self, d: &DeathInfo) {
        // `messages rpg` §7.3, §8.1: a network game's client makes no drop, award or party change.
        if self.net_client() {
            return;
        }
        // `combat` rev 12 §12 "Body", `items` rev 16 §8.3: the drop template (id 115, any category) or
        // a roll of the treasure class (id 92), placed next to the body by the drop placement of §7 with its `drop`
        // foley; after the death effects and the end of the action, before the experience and the AI notice.
        if let Some(r) = self.rpg() {
            r.items.actor_drop(d.victim);
            // `combat` §12 "Experience", `party` §3.3 "Kill award": when the resolved killer (the owner of
            // a killing projectile or explosion) is a player character, the party award of the victim's XP value.
            // `disciplines` rev 13 §5.3: a damage effect's creator is the damage's attacker, so its kill counts.
            use vtm_game::rpg::party::PartyHost;
            let k = d.resolved_killer;
            if k != 0 && r.party.host.is_player(k) {
                let xp = self.xp_value(d.victim);
                // `party` §3.4: in a network game each player is its own party of one, so the kill of a
                // client slot's player is that player's award (its new sheet goes to it, `messages rpg` §6.1).
                if self.net_hosting()
                    && !r.party.members().contains(&k)
                    && self.net_players().contains(&k)
                {
                    if xp != 0 && !r.party.host.is_dead(k) {
                        vtm_game::services::misc::Party::award_experience(self, k, xp);
                    }
                } else {
                    r.party.kill(xp, true);
                }
            }
            // `party` §2.4 "Death of the current player": the next living member becomes current, or the
            // party-dead end notice is requested when every member is dead.
            r.party.member_died(d.victim);
        }
    }

    fn body_later(&self, victim: Id) {
        // `sync model` §3 point 1: a client's things are removed by the host's `0x10`.
        if self.net_client() {
            return;
        }
        // `combat` rev 26 §12 "Later": a non-player actor's fade from 30 000 ms after the death (with a
        // model) and its expiry 35 000 ms after it, unless its brain's base mode is the pedestrian walker or its AI
        // class is guard-style (`Ai::returns_home_at_revival`, the same test as the revival's place); an actor
        // without a brain is removed.
        let player = self
            .run(|r, i| {
                let ti = r.index_of(victim)?;
                Some(Some(r.world.things[ti].thing_type) == i.codex.type_value("PLAYER"))
            })
            .flatten();
        let Some(player) = player else { return };
        let has_model = vtm_game::services::thing::RenderModel::has_model(self, victim);
        let kept = self
            .rpg()
            .is_some_and(|r| r.ai.ai.returns_home_at_revival(victim));
        let now = self.st().game_ms;
        let (fade, expiry) =
            vtm_game::rpg::combat::system::body_times(now, player, has_model, kept);
        if fade == 0 && expiry == 0 {
            return;
        }
        let e = &mut *self.st();
        let e = e.sys.thing.ext.entry(victim).or_default();
        e.death_fade_ms = fade as i32;
        e.death_fade_started = false;
        if expiry != 0 {
            e.expire_ms = expiry as i32;
        }
    }

    fn death_line(&self, victim: Id) {
        // `hud` §15.3 rev 5: a thing of the player kind (a party member or a player not in the party); every
        // death, a second one included. `RPG_DIEDV` for a vampire, else `RPG_DIED`, `%P` the player's name, the whole
        // line red (its own colour), with the UI sound event `STMESSAGE1`.
        let is_player = self
            .run(|r, i| {
                let ti = r.index_of(victim)?;
                Some(
                    !r.gone[ti]
                        && Some(r.world.things[ti].thing_type) == i.codex.type_value("PLAYER"),
                )
            })
            .flatten()
            .unwrap_or(false);
        if !is_player {
            return;
        }
        let Some(rpg) = self.rpg() else { return };
        use vtm_game::rpg::party::PartyHost;
        let key = vtm_game::ui::hud::death_line_key(rpg.party.host.actor_type(victim));
        let name = rpg.party.host.name(victim);
        self.ui_nag_sound("STMESSAGE1");
        let Some(text) = self.string_table(key.as_bytes()) else {
            return;
        };
        let line = String::from_utf8_lossy(&text).replacen("%P", &name, 1);
        let [r, g, b] =
            vtm_game::ui::hud::line_colour(key).unwrap_or(vtm_game::ui::hud::LOG_BOX_COLOUR);
        self.log_print(
            line.as_bytes(),
            Some(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)),
        );
    }

    // `combat` rev 17 §12 "Humanity", its steps: (1) the base humanity becomes the base minus the amount,
    // limited as every base value of the stat; (2) rev 17 (audit m8-audit8-4
    // item 1): all 19 current values are set again, each to its base value plus the combined value of its stat
    // effects, through the current-value setter of `SetActorStat` (§4.3: the limits, blood to its pool before
    // the pool is refreshed, the frenzy rules, the low-blood bark, humanity at exactly 0 with its end sequence), in
    // the fixed stat order of [`RECOMPUTE_ORDER`]; (3) the viewer (controlled character) gets `RPG_HUMANITYLOST`
    // with its name; (4) when it can bark, `vox_lowhumanity` below 20 current humanity, else `vox_losthumanity`. No
    // gain bark, no comparison with a requested value, no event (unlike `SetActorStat`).
    fn lose_humanity(&self, killer: Id, amount: f32) {
        // `messages rpg` §8.2: only on the host, and in a network game only with the "track humanity" option
        // (bit 0x200).
        if !super::netrpg::humanity_loss_here(
            self.net_client(),
            self.net_hosting(),
            self.net_options(),
        ) {
            return;
        }
        const HUMANITY: i32 = 7;
        let base = ActorStats::stat(self, killer, Layer::Base, HUMANITY);
        if base < 0.0 {
            return;
        }
        self.set_stat_with(killer, Layer::Base, HUMANITY, base - amount, false);
        for stat in RECOMPUTE_ORDER {
            let effects = self.rpg().map_or(0.0, |r| {
                r.disc.effects_value(
                    killer,
                    vtm_game::rpg::disciplines::rules::kind::STAT,
                    stat as u32,
                )
            });
            let v = ActorStats::stat(self, killer, Layer::Base, stat) + effects;
            self.set_current_stat_rules(killer, stat, v);
        }
        // §8.2: a client's player gets its new sheet (`0x36`, §6.1).
        self.net_send_sheet(killer);
        let current = ActorStats::stat(self, killer, Layer::Current, HUMANITY);
        let viewer = self
            .run(|r, _| r.controlled().map(|ti| r.guid(ti)))
            .flatten();
        if viewer == Some(killer) {
            use vtm_game::rpg::party::PartyHost;
            let name = self
                .rpg()
                .map(|r| r.party.host.name(killer))
                .unwrap_or_default();
            if let Some(text) = self.string_table(b"RPG_HUMANITYLOST") {
                let line = String::from_utf8_lossy(&text).replacen("%P", &name, 1);
                self.log_print(line.as_bytes(), None);
            }
        }
        if self.can_bark(killer) {
            let word = if current < 20.0 {
                "vox_lowhumanity"
            } else {
                "vox_losthumanity"
            };
            if let Some(ev) = vtm_formats::ent::foley::event_of(word.as_bytes()) {
                self.play_foley_event(killer, i32::from(ev.index()));
            }
        }
    }

    fn text(&self, key: &str) -> String {
        self.string_table(key.as_bytes())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_else(|| key.to_string())
    }
}
