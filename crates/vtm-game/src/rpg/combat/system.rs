//! The combat system: damage, reactions, death, healing, stakes, the attack action,
//! melee strikes, ranged shots, projectiles and explosions, on a [`CombatWorld`].
//!
//! [`Combat`] keeps the state that belongs to combat alone (reaction times, stakes, weapon modes and rounds, running
//! attacks, projectiles and explosion scripts) behind a `RefCell` whose borrows never span a world call, so world
//! callbacks (scripts) may re-enter it. Every random draw goes through the world's shared generator in the order of
//! §15.

use std::cell::RefCell;
use std::collections::HashMap;
use vtm_platform::draws::fam;

use vtm_formats::ent::explosions::{Command, Op};
use vtm_script::natives::actor::Magnitude;

use super::data::{
    AttackMode, ExplosionData, NO_GIB_BIT, ProjectileData, WeaponData, blast_flag, proj_flag,
    weapon_flag,
};
use super::explosion::{DamageSpec, Due, ScriptRun, create_positions};
use super::rolls::{Grade, HitRoll, damage_roll, hit_roll, soak_roll, spread_roll};
use super::rules::{
    attack_fps, blast_damage, blast_reach, death_motion, frenzy_gain, hurt_key, in_reach,
    modified_amount, reaction_allowed, reload_until, soak_terms, stagger_chance, takes_damage,
    wound_effects, wound_level,
};
use super::types::{
    ActorKind, DamageType, EffectType, HitKind, Stat, damage_event, death_event, effect, event,
    hit_event, unit, vox_damage_event, vox_death_event, walk_event,
};
use super::world::{
    ActorFlag, ActorFlag2, AiNotice, Category, CombatWorld, Contact, DeathInfo, Id, Motion, Spawn,
    ThingFlag, body_key,
};

/// After this many ms a stake falls out.
pub const STAKE_MS: u64 = 20_000;
/// A thrown or rescued actor is placed this far in front.
pub const UNSTAKE_DISTANCE: f32 = 60.0;
/// Re-path interval of an approach.
pub const REPATH_MS: u64 = 500;
/// Lifetime of a blood spurt.
pub const BLOOD_MS: u32 = 300;
/// Lifetime of a type effect at a death.
pub const DEATH_EFFECT_MS: u32 = 8000;
/// §12 "Humanity": the base humanity a tracked vampire loses for killing a `THING_AF_HUMANITYLOSS` victim.
pub const KILL_HUMANITY_LOSS: f32 = 5.0;
/// §12 "Later": a non-player actor's model fades out from this long after the death …
pub const BODY_FADE_AFTER_MS: i64 = 30_000;
/// … over this long …
pub const BODY_FADE_MS: f32 = 4800.0;
/// … and its body is removed this long after the death (its expiry, rev 26), unless its brain keeps it.
pub const BODY_REMOVE_AFTER_MS: i64 = 35_000;

/// §12 "Later" (rev 26, Q1454): the fade start and the expiry (game times in ms, 0 for none) that a non-player
/// actor's death at game time `now` sets: the fade for an actor with a model, the expiry unless `kept` (its brain's
/// base mode is the pedestrian walker or its AI class is guard-style, `ai` §3.1, §4.2; an actor without a brain is
/// removed). A player character gets neither (its own fade, from 5000 ms, belongs to the party).
pub fn body_times(now: i64, player: bool, has_model: bool, kept: bool) -> (i64, i64) {
    if player {
        return (0, 0);
    }
    let fade = if has_model {
        now + BODY_FADE_AFTER_MS
    } else {
        0
    };
    let expiry = if kept { 0 } else { now + BODY_REMOVE_AFTER_MS };
    (fade, expiry)
}

/// A damage request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub amount: f32,
    pub damage_type: DamageType,
    pub kind: HitKind,
    /// The attacking thing (actor, projectile, explosion owner), 0 for none.
    pub attacker: Id,
    /// Whether the soak applies (the console `damage` command takes none).
    pub soak: bool,
}

impl Hit {
    pub fn new(amount: f32, damage_type: DamageType, kind: HitKind, attacker: Id) -> Hit {
        Hit {
            amount,
            damage_type,
            kind,
            attacker,
            soak: true,
        }
    }
}

/// The outcome of a projectile touching an actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    /// The flight goes on (friendly fire, a passed thing).
    Passed,
    /// The projectile is removed.
    Removed,
}

/// Where an attack is aimed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    Thing(Id),
    /// A position attack: the stored ground point.
    Point([f32; 3]),
}

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    Approach {
        last_path_ms: u64,
    },
    Swing {
        updates: u32,
        fps: f32,
        frames: f32,
        tags: Vec<f32>,
        fired: usize,
        /// The weapon swung and whether its mode is ranged (bit 0x1), for the end of the swing.
        weapon: Id,
        ranged: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
struct Attack {
    aim: Aim,
    flags: i32,
    phase: Phase,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct WeaponState {
    mode: usize,
    /// Rounds loaded per mode (start full: the magazine size, §2.1).
    rounds: Option<[i32; 2]>,
}

#[derive(Clone, Debug)]
struct ProjectileRun {
    created_ms: u64,
}

#[derive(Clone, Debug)]
struct ExplosionRun {
    owner: Id,
    data: ExplosionData,
    script: ScriptRun,
}

#[derive(Default)]
struct State {
    /// Last hit reaction per actor.
    reaction: HashMap<Id, u64>,
    /// Staking time and staker per staked actor.
    staked: HashMap<Id, (u64, Id)>,
    weapons: HashMap<Id, WeaponState>,
    attacks: HashMap<Id, Attack>,
    /// Swings that ended while their clip plays on with attack-frame tags still ahead: a ranged mode's tag still
    /// shoots; a new motion of the actor ends them.
    tails: HashMap<Id, Attack>,
    projectiles: HashMap<Id, ProjectileRun>,
    explosions: HashMap<Id, ExplosionRun>,
    /// The attack point last stored per actor (§3.4 rev 19 "A tag with no swing running": an attack at a point, a
    /// walking drop order, a cast request that reaches the target rules); never cleared, not saved.
    last_point: HashMap<Id, [f32; 3]>,
    /// The attack target per actor: the target of the actor's last action (an attack, a swing,
    /// a use, a pick-up, a cast, a feed, an unstake, a walking drop order); the end or cancel of an attack or swing
    /// keeps it.
    target: HashMap<Id, Id>,
    /// The throwers of a running grab-throw: the game time (ms) of their busy time's end, the
    /// throw clip's length at 30 frames per second from the swing start that began the throw.
    throwing: HashMap<Id, u64>,
}

/// The provisional speed a swing's motion starts at when its clip is picked from a run of entries (V01b); the picked
/// clip's length then sets the speed.
const PROVISIONAL_FPS: f32 = 30.0;

/// The world axes (no turn): rows right, forward, up.
const WORLD_AXES: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The combat system.
pub struct Combat {
    state: RefCell<State>,
    /// The frame time in seconds (the pinned clock's 33 ms by default).
    pub frame_s: f32,
}

impl Default for Combat {
    fn default() -> Combat {
        Combat::new()
    }
}

/// One draw u, counted under its rule `family` in the attributed draw record.
fn draw<W: CombatWorld + ?Sized>(w: &W, family: &'static str) -> f64 {
    let _f = vtm_platform::draws::family(family);
    unit(w.next_rand())
}

/// The range of the reach test of a running attack: a melee mode's midpoint (minimum + maximum) / 2 against a
/// moving target (rev 17: a running walk or track move, or a physics thing with a velocity), else its maximum.
fn attack_reach(mode: &AttackMode, target_moving: bool) -> f32 {
    if !mode.is_ranged() && target_moving {
        (mode.min_distance + mode.max_distance) / 2.0
    } else {
        mode.max_distance
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn normalise(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 0.0 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0; 3]
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// A skeleton death's smoke at bone `bone` of `a` (§12.1 (a), rev 25, Q1252): made at the actor's bone and attached to
/// it there with link translation 0, the identity as link rotation and `ATTACH_FLAG_AUTOREMOVE` (`natives thing`
/// §10: flags 1 and 32768), 1000 ms; from the actor's update on its pose is the actor's pose composed with the bone's
/// world transform, so its orientation includes the actor's own rotation.
pub(crate) fn death_smoke<W: CombatWorld + ?Sized>(w: &W, a: Id, bone: usize) -> Spawn {
    let mut s = Spawn::at("vampDeathSmoke", w.bone_position(a, bone), w.rows(a), a);
    s.attach = Some((a, bone));
    s.link_identity = true;
    s.link_autoremove = true;
    s.lifetime_ms = 1000;
    s
}

/// The aim pose of a direction: forward = d, right = normalise(d × z), up = right × forward;
/// for a vertical d, up = normalise(x × d) and right = d × up.
pub fn aim_rows(d: [f32; 3]) -> [[f32; 3]; 3] {
    let f = normalise(d);
    let r = cross(f, [0.0, 0.0, 1.0]);
    if r == [0.0; 3] {
        let up = normalise(cross([1.0, 0.0, 0.0], f));
        let right = cross(f, up);
        [right, f, up]
    } else {
        let right = normalise(r);
        [right, f, cross(right, f)]
    }
}

impl Combat {
    pub fn new() -> Combat {
        Combat {
            state: RefCell::new(State::default()),
            frame_s: 0.033,
        }
    }

    // ------------------------------------------------------------------------------------------------------------
    // Damage, reactions, death, healing
    // ------------------------------------------------------------------------------------------------------------

    /// An actor takes a damage. Returns the amount taken: 0 when nothing happens, when the soak takes
    /// it all or when it kills.
    pub fn damage<W: CombatWorld + ?Sized>(&self, w: &W, victim: Id, hit: Hit) -> f32 {
        if w.remote() || !w.exists(victim) || !w.category(victim).is_actor() {
            return 0.0;
        }
        let kind = w.actor_kind(victim);
        let t = hit.damage_type;
        if !takes_damage(
            w.health(victim),
            w.actor_flag(victim, ActorFlag::Invul),
            w.actor_flag(victim, ActorFlag::InvulToPhysical),
            kind,
            t,
            hit.amount,
        ) {
            return 0.0;
        }
        let mut amount = hit.amount;
        if hit.soak {
            let (b, f) = soak_terms(
                t,
                w.soak(victim, t),
                w.stat(victim, Stat::Stamina),
                kind == ActorKind::Human,
                w.effect_value(victim, EffectType::Soak),
                w.effect_value(victim, EffectType::Fortitude),
            );
            let s = soak_roll(b, f, || draw(w, fam::COMBAT_SOAK));
            amount = (f64::from(amount) - s) as f32;
            if amount <= 0.0 {
                if hit.kind == HitKind::Melee
                    && w.worn_armour(victim) != 0
                    && self.can_act(w, victim)
                {
                    w.play_motion(victim, &Motion::named("shield"));
                }
                return 0.0;
            }
        }
        let amount = modified_amount(
            amount,
            t,
            hit.kind,
            w.is_player_character(victim),
            w.is_cappadocian(victim),
        );
        let before = w.health(victim);
        let health = before - amount;
        w.set_health(victim, health);
        if health < 1.0 || health.is_nan() {
            self.kill(w, victim, hit.attacker, amount, t, hit.kind);
            return 0.0;
        }
        w.net_damaged(victim, hit.attacker, amount, t, hit.kind);
        // Frenzy.
        if kind.has_frenzy() {
            let g = frenzy_gain(
                w.stat(victim, Stat::FrenzyRating),
                w.stat(victim, Stat::Blood),
                w.stat(victim, Stat::Wits),
                t,
                amount,
            );
            w.start_effect(
                victim,
                effect::INCREASE_FRENZY,
                Magnitude::Value(g),
                0,
                hit.attacker,
            );
        }
        // Hit reactions and damage effects.
        if w.in_location(victim) {
            self.reactions(w, victim, amount, hit);
        }
        // Wound effects: the health fell.
        self.set_wound_effects(w, victim);
        w.tell_ai(
            victim,
            AiNotice::Damaged {
                by: hit.attacker,
                amount,
            },
        );
        amount
    }

    /// The wound level an actor counts as: 0 in the AI's frenzy mode.
    pub fn counted_wound_level<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) -> u8 {
        if w.ai_frenzied(a) {
            0
        } else {
            wound_level(w.health(a), w.max_health(a))
        }
    }

    /// The three wound effects end and those of the current level start.
    fn set_wound_effects<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) {
        for name in effect::WOUNDS {
            w.end_effect(a, name);
        }
        for e in wound_effects(self.counted_wound_level(w, a)) {
            w.start_effect(a, e.name, Magnitude::Level(e.level), e.duration_ms, 0);
        }
    }

    fn can_act<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        w.now_ms() >= w.action_time(a)
            && !w.actor_flag(a, ActorFlag::Dead)
            && !w.actor_flag2(a, ActorFlag2::Restrained)
    }

    /// The actor's running attack is in its swing, not in its approach.
    pub fn is_swinging(&self, a: Id) -> bool {
        matches!(
            self.state.borrow().attacks.get(&a).map(|x| &x.phase),
            Some(Phase::Swing { .. })
        )
    }

    /// §9.1 after a damage that did not kill, in the order of the draws.
    fn reactions<W: CombatWorld + ?Sized>(&self, w: &W, a: Id, amount: f32, hit: Hit) {
        let t = hit.damage_type;
        let now = w.now_ms();
        let staked = w.actor_flag(a, ActorFlag::Staked);
        let last = self.state.borrow().reaction.get(&a).copied();
        // Damage foley and stagger.
        if amount > 1.0 && (staked || reaction_allowed(last, now)) {
            if let Some(e) = damage_event(t) {
                w.play_foley(a, e, a);
            }
            if let Some(e) = vox_damage_event(t) {
                w.play_foley(a, e, a);
            }
            let thrown =
                w.actor_flag2(a, ActorFlag2::Thrown) || w.actor_flag2(a, ActorFlag2::Throwing);
            if !staked && !thrown {
                let u = draw(w, fam::COMBAT_STAGGER);
                if f64::from(stagger_chance(amount, w.stat(a, Stat::Stamina))) >= 100.0 * u {
                    self.stagger(w, a);
                }
            }
        }
        // Behead (melee, weapon mode with bit 0x40, victim that can be beheaded).
        if hit.kind == HitKind::Melee && w.actor_flag(a, ActorFlag::CanBehead) {
            let attacker = hit.attacker;
            let behead_weapon = self
                .current_mode(w, w.weapon(attacker))
                .is_some_and(|(d, m)| d.modes[m].has(weapon_flag::BEHEAD));
            if behead_weapon {
                let u = draw(w, fam::COMBAT_BEHEAD_CHANCE);
                let strength = w.stat(attacker, Stat::Strength);
                if f64::from(0.1 * strength + amount) > 100.0 * u
                    && !w.actor_flag2(a, ActorFlag2::IsBeheaded)
                {
                    self.behead(w, a, attacker);
                }
            }
        }
        // Gibs (melee or area hit, actor without the no-gib bit): one draw.
        if matches!(hit.kind, HitKind::Melee | HitKind::Area) {
            let data = w.actor_data(a);
            if data.actor_flags & NO_GIB_BIT == 0 {
                let u = draw(w, fam::COMBAT_GIB_CHANCE);
                if let Some(class) = data.gib_variant
                    && f64::from(2.0 * amount) > u * f64::from(w.health(a))
                {
                    self.spawn_gib(w, a, class, 0, false);
                }
            }
        }
        // Type effect.
        self.type_effect(w, a, t, amount, hit.attacker, 0.25, false, None);
    }

    /// A stagger: the action and walk end; an actor that can react plays its hurt motion and is busy for it.
    fn stagger<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        let can_react = !w.actor_flag(a, ActorFlag::Staked)
            && !w.actor_flag2(a, ActorFlag2::Restrained)
            && (now >= w.action_time(a) || self.is_swinging(a));
        self.end_attack(a);
        w.cancel_action(a);
        w.stop_walking(a);
        if !can_react {
            return;
        }
        let class = self
            .current_mode(w, w.weapon(a))
            .map_or(0, |(d, _)| d.class);
        let mut m = Motion::named("hurt");
        m.key = hurt_key(class);
        let played = w
            .play_motion(a, &m)
            .or_else(|| w.play_motion(a, &Motion::named("hurt")));
        if let Some(ms) = played {
            w.set_action_time(a, now + u64::from(ms));
        }
        if w.is_player_character(a) {
            w.play_head(a, "head_impact");
        }
        self.state.borrow_mut().reaction.insert(a, now);
    }

    fn behead<W: CombatWorld + ?Sized>(&self, w: &W, a: Id, attacker: Id) {
        if w.no_gore() {
            self.kill(w, a, attacker, 0.0, DamageType::Normal, HitKind::Melee);
            return;
        }
        let head = w.bone(a, "Head").unwrap_or(0);
        let template = format!("{}_head", w.template(a));
        let mut s = Spawn::at(&template, w.bone_position(a, head), w.rows(a), a);
        s.random_push = true;
        w.spawn(&s);
        w.hide_head(a);
        let max = w.max_health(a);
        let u = draw(w, fam::COMBAT_BEHEAD_COIN);
        let value = if u >= 0.5 { 10.0 * max } else { 0.2 * max };
        w.start_effect(
            a,
            effect::BEHEADED,
            Magnitude::Value(value),
            100_000,
            attacker,
        );
        if u < 0.5 {
            w.tell_ai(a, AiNotice::TurnOn { target: attacker });
        }
        w.set_actor_flag2(a, ActorFlag2::IsBeheaded, true);
        if !w.actor_flag(a, ActorFlag::NoBleed) {
            let neck = w.bone(a, "Neck").unwrap_or(0);
            let mut s = Spawn::at("blood0", w.bone_position(a, neck), w.rows(a), a);
            s.attach = Some((a, neck));
            w.spawn(&s);
        }
    }

    /// A gib `gib_<class>_<i>`. A gib that asks for the `Head` bone (`random_bone` false) is made
    /// there; a burst gib, or one whose actor has no `Head` attachment point, takes a random bone: one draw u, made
    /// only when the template exists and the actor has a model, bone ⌊u · N⌋ of N bones. The gib
    /// gets the position and orientation of a thing attached to its bone; without a model, the actor's own (no draw).
    /// The draw comes before the sector test: a gib outside every sector is not made, its draw counts. A gib gets a
    /// random push (its own draws, in the world) and the actor as owner.
    fn spawn_gib<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        class: i32,
        i: i32,
        random_bone: bool,
    ) {
        // §12.1 (b) rev 6: with the no-gore option no gib is attempted and no bone draw is made.
        if w.no_gore() {
            return;
        }
        let template = format!("gib_{class}_{i}");
        let head = if random_bone { None } else { w.bone(a, "Head") };
        let n = w.bone_count(a);
        let (position, rows) = match head {
            Some(b) => (w.bone_position(a, b), w.bone_rows(a, b)),
            None if n == 0 => (w.position(a), w.rows(a)),
            None => {
                if !w.template_exists(&template) {
                    return;
                }
                let bone = ((draw(w, fam::COMBAT_GIB_BONE) * n as f64) as usize).min(n - 1);
                (w.bone_position(a, bone), w.bone_rows(a, bone))
            }
        };
        if !w.in_sector(position) {
            return;
        }
        let mut s = Spawn::at(&template, position, rows, a);
        s.owner = a;
        s.random_push = true;
        // §12.1 rev 17 (O `m5/newgame` t = 706 … 708): the gib templates are physics projectiles, brought alive as
        // every one: the bone's pose, the template velocity turned into it plus the push, and its flight from the
        // next frame on (the physics step with its spin, bounces with their foley).
        if let Some(g) = w.spawn(&s) {
            self.made(w, g);
        }
    }

    /// The type effect of §9.1 (and §12.1 c with `chance` 0.33 and the death lifetime).
    #[allow(clippy::too_many_arguments)]
    fn type_effect<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        t: DamageType,
        amount: f32,
        attacker: Id,
        chance: f32,
        at_death: bool,
        lifetime: Option<u32>,
    ) {
        use DamageType as D;
        // `neutral dump` §6.7: the per-bone draws of §9.1 and those at death are separate families.
        let family = if at_death {
            fam::COMBAT_DEATH_EFFECTS
        } else {
            fam::COMBAT_TYPE_EFFECT
        };
        let bones = w.bone_count(a);
        let life = lifetime.unwrap_or((80.0 * amount).max(0.0) as u32);
        let attach = |template: &str, bone: usize, ms: u32| {
            let mut s = Spawn::at(template, w.bone_position(a, bone), w.rows(a), a);
            s.attach = Some((a, bone));
            s.lifetime_ms = ms;
            w.spawn(&s);
        };
        match t {
            D::Electric => {
                for bone in 1..bones {
                    if draw(w, family) < f64::from(chance) {
                        attach("syssfx_electricdamage", bone, 0);
                        attach("syssfx_electricsparks", bone, 0);
                    }
                }
            }
            D::Fire | D::Sun | D::Cold => {
                let first = if t == D::Cold && at_death { 0 } else { 1 };
                let template = if t == D::Cold {
                    "syssfx_colddamage"
                } else {
                    "syssfx_firedamage"
                };
                for bone in first..bones {
                    if draw(w, family) < f64::from(chance) {
                        attach(template, bone, life);
                    }
                }
                if t != D::Cold && bones > 0 {
                    attach("syssfx_firedynalight", 0, life);
                }
            }
            D::Faith | D::Poison | D::Disease => {}
            D::Normal | D::Lethal | D::Aggravated => {
                if w.actor_flag(a, ActorFlag::NoBleed) || w.no_gore() {
                    return;
                }
                // §9.1 rev 18: the spurt is made at the actor (its position and its whole rotation); only
                // then is an attacker's spurt turned toward the attacker's position (horizontally, as `LookAtPos`)
                // and attached: to the first bone for an actor, player or explosion attacker, to the bone nearest
                // to a projectile attacker. Another kind of attacker, and a projectile on a boneless model, turn it
                // without attaching it; an actor without a model has it turned by any attacker, never attached.
                // Without an attacker it is neither turned nor attached (O:
                // `m6/busystep_probe12`, `m6/busystep_rand_probe20` `spawn:blood0#1`, `m6/saveload_corpse_probe25s`
                // `#1`, `#2`: `DamageActor` with attacker 0).
                let mut s = Spawn::at("blood0", w.position(a), w.rows(a), a);
                if attacker != 0 && w.exists(attacker) {
                    let bone = match w.category(attacker) {
                        _ if !w.has_model(a) => None,
                        Category::Actor | Category::Player | Category::Explosion => Some(0),
                        Category::Projectile if w.bone_count(a) > 0 => {
                            Some(w.nearest_bone(a, w.position(attacker)))
                        }
                        _ => None,
                    };
                    // Rev 21: the turn has no lasting effect on an attached spurt (the link stores no rotation
                    // and gives it the actor's whole matrix); only a spurt that is not attached shows the turn.
                    match bone {
                        Some(b) => {
                            s.attach = Some((a, b));
                            s.link_identity = true;
                        }
                        None => s.look_at = Some(w.position(attacker)),
                    }
                }
                // §12.1 (c) rev 13: at death too the spurt of §9.1 only, 300 ms (the 8,000 ms are the electric, fire,
                // sun and cold effects').
                s.lifetime_ms = BLOOD_MS;
                w.spawn(&s);
            }
        }
    }

    /// A death with the attacking thing as killer (0 for none). Nothing happens to an invulnerable actor.
    pub fn kill<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        victim: Id,
        killer: Id,
        amount: f32,
        t: DamageType,
        kind: HitKind,
    ) {
        if w.actor_flag(victim, ActorFlag::Invul) {
            return;
        }
        w.set_actor_flag(victim, ActorFlag::Dead, true);
        w.set_health(victim, 0.0);
        // `save` rev 18: the pair is set before the scripts are told (it stays when one refuses the death).
        w.mark_modified(victim);
        w.deliver_killed(victim, killer);
        if !w.actor_flag(victim, ActorFlag::Dead) {
            return;
        }
        w.end_effects_at_death(victim);
        w.stop_speech(victim);
        if let Some(e) = vox_death_event(t) {
            w.play_foley(victim, e, victim);
        }
        if let Some(e) = death_event(t) {
            w.play_foley(victim, e, victim);
        }
        w.stop_walking(victim);
        self.death_effects(w, victim, amount, t, kind, killer);
        // Rev 12 "Order of the outcomes": the action ends after the death effects, then the drop, the
        // experience and the AI notice.
        w.cancel_action(victim);
        self.end_attack(victim);
        let resolved = if killer != 0
            && w.exists(killer)
            && matches!(
                w.category(killer),
                Category::Projectile | Category::Explosion
            ) {
            w.owner(killer)
        } else {
            killer
        };
        w.death_outcomes(&DeathInfo {
            victim,
            killer,
            resolved_killer: resolved,
            amount,
            damage_type: t,
        });
        w.tell_ai(victim, AiNotice::Killed { by: killer });
        // §12 "Order of the outcomes": for a non-player actor the fade and removal times (rev 26 "Later", Q1454).
        w.body_later(victim);
        // `hud` §15.3 rev 5: a player's death line and the UI sound, after the script event and the AI notice.
        w.death_line(victim);
        // §12 "Humanity" and "Order of the outcomes" (last): a victim with `THING_AF_HUMANITYLOSS` killed by a vampire
        // with `THING_AF_HUMANITYTRACK` (the killer resolved as for the experience) costs that vampire 5 base humanity.
        if resolved != 0
            && w.exists(resolved)
            && w.actor_flag(victim, ActorFlag::HumanityLoss)
            && w.actor_kind(resolved) == ActorKind::Vampire
            && w.actor_flag(resolved, ActorFlag::HumanityTrack)
        {
            w.lose_humanity(resolved, KILL_HUMANITY_LOSS);
        }
        w.net_died(victim, killer, amount, t, kind);
    }

    /// `messages rpg` §7.2 on a network game's client: the host's damage `0x0d` of an actor: the amount comes
    /// off its health without soak and modifiers; while the health stays at least 1 the frenzy gain, the hit
    /// reactions, the wound level and the AI's damage notice follow as on the host, in the host's order; the
    /// effects those steps start or end are the host's (a client starts and ends none itself, they come by `0x19` /
    /// `0x1a`); below 1 the actor does not die (it waits for the host's death `0x0f`).
    pub fn damage_from_host<W: CombatWorld + ?Sized>(&self, w: &W, victim: Id, hit: Hit) {
        if !w.exists(victim) || !w.category(victim).is_actor() || hit.amount <= 0.0 {
            return;
        }
        let health = w.health(victim) - hit.amount;
        w.set_health(victim, health);
        if health < 1.0 || health.is_nan() {
            return;
        }
        let kind = w.actor_kind(victim);
        if kind.has_frenzy() {
            let g = frenzy_gain(
                w.stat(victim, Stat::FrenzyRating),
                w.stat(victim, Stat::Blood),
                w.stat(victim, Stat::Wits),
                hit.damage_type,
                hit.amount,
            );
            w.start_effect(
                victim,
                effect::INCREASE_FRENZY,
                Magnitude::Value(g),
                0,
                hit.attacker,
            );
        }
        if w.in_location(victim) {
            self.reactions(w, victim, hit.amount, hit);
        }
        self.set_wound_effects(w, victim);
        w.tell_ai(
            victim,
            AiNotice::Damaged {
                by: hit.attacker,
                amount: hit.amount,
            },
        );
    }

    /// §12.1.
    fn death_effects<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        amount: f32,
        t: DamageType,
        kind: HitKind,
        killer: Id,
    ) {
        let data = w.actor_data(a);
        let can_gib = data.actor_flags & NO_GIB_BIT == 0;
        if matches!(kind, HitKind::Melee | HitKind::Area)
            && can_gib
            && let Some(class) = data.gib_variant
        {
            if amount > 5.0 {
                self.spawn_gib(w, a, class, 0, false);
            }
            if amount > 19.0 {
                self.spawn_gib(w, a, class, 0, false);
            }
        }
        if w.is_player_character(a) {
            w.play_head(a, "head_torpor");
        }
        if w.actor_flag2(a, ActorFlag2::Thrown) {
            return;
        }
        let staked = w.actor_flag(a, ActorFlag::Staked);
        let fed_on = w.actor_flag2(a, ActorFlag2::Feeding);
        let mut motion = death_motion(staked, fed_on, amount, t);
        if w.play_motion(a, &Motion::named(motion)).is_none() {
            motion = "deathslow";
            w.play_motion(a, &Motion::named(motion));
        }
        // (a) skeleton, (b) burst, (c) type effect.
        let skeleton = data.skeleton.map(|n| format!("skeleton_{n}"));
        if w.actor_kind(a) == ActorKind::Vampire
            && !w.is_player_character(a)
            && w.bone_count(a) > 0
            && !w.actor_flag(a, ActorFlag::NoSkelDeath)
            && let Some(sk) = skeleton.filter(|s| w.template_exists(s))
        {
            let mut s = Spawn::at(&sk, w.position(a), w.rows(a), a);
            s.lifetime_ms = 5000;
            // §12.1 (a): the skeleton is created with the death motion (the one the actor plays, from the
            // skeleton's own motion set).
            if let Some(skel) = w.spawn(&s)
                && w.play_motion(skel, &Motion::named(motion)).is_none()
            {
                w.play_motion(skel, &Motion::named("deathslow"));
            }
            w.hide_model(a);
            w.play_foley(a, event("death_sun"), a);
            for bone in 1..w.bone_count(a) {
                if draw(w, fam::COMBAT_SKELETON_SMOKE) < 0.33 {
                    w.spawn(&death_smoke(w, a, bone));
                }
            }
        } else if w.actor_flag(a, ActorFlag::AlwaysGibKill)
            || (w.actor_flag(a, ActorFlag::CanGibKill) && amount > 80.0)
        {
            // With the no-gore option no gib is made (and no gib draw, `spawn_gib`); the burst still removes the actor.
            let class = data.gib_variant.unwrap_or(0);
            for i in 0..8 {
                self.spawn_gib(w, a, class, i, true);
                self.spawn_gib(w, a, class, i, true);
            }
            w.remove(a);
        } else {
            self.type_effect(w, a, t, amount, killer, 0.33, true, Some(DEATH_EFFECT_MS));
        }
    }

    /// Healing: nothing for an actor below 1 health; else health = min(health + amount, maximum), a vampire
    /// or ghoul loses `amount` frenzy, and the wound effects follow when the level changed.
    pub fn heal<W: CombatWorld + ?Sized>(&self, w: &W, a: Id, amount: f32) {
        let h = w.health(a);
        if h < 1.0 || h.is_nan() {
            return;
        }
        let level_before = self.counted_wound_level(w, a);
        w.set_health(a, (h + amount).min(w.max_health(a)));
        if w.actor_kind(a).has_frenzy() {
            w.start_effect(a, effect::INCREASE_FRENZY, Magnitude::Value(-amount), 0, 0);
        }
        if self.counted_wound_level(w, a) != level_before {
            self.set_wound_effects(w, a);
        }
    }

    /// The combat part of a revival: `THING_AF_DEAD` and `THING_AF_STAKED` clear, the stake
    /// and the reaction throttle are forgotten, health = share × maximum (limited to [0, maximum]).
    pub fn revive<W: CombatWorld + ?Sized>(&self, w: &W, a: Id, hp_share: f32) {
        w.set_actor_flag(a, ActorFlag::Dead, false);
        w.set_actor_flag(a, ActorFlag::Staked, false);
        {
            let mut s = self.state.borrow_mut();
            s.staked.remove(&a);
            s.reaction.remove(&a);
            s.attacks.remove(&a);
        }
        let max = w.max_health(a);
        w.set_health(a, (hp_share * max).clamp(0.0, max.max(0.0)));
    }

    // ------------------------------------------------------------------------------------------------------------
    // Stakes
    // ------------------------------------------------------------------------------------------------------------

    /// Stakes an actor that is not staked already; `staker` 0 for none.
    pub fn stake<W: CombatWorld + ?Sized>(&self, w: &W, victim: Id, staker: Id) {
        if w.actor_flag(victim, ActorFlag::Staked) {
            return;
        }
        w.set_actor_flag(victim, ActorFlag::Staked, true);
        w.set_actor_flag2(victim, ActorFlag2::Restrained, true);
        w.start_effect(victim, effect::RESTRAIN, Magnitude::Level(0), 0, staker);
        w.start_effect(victim, effect::STAKED, Magnitude::Level(0), 0, staker);
        if staker != 0 && w.exists(staker) && w.category(staker).is_actor() {
            w.face(victim, w.position(staker));
        }
        self.end_attack(victim);
        w.cancel_action(victim);
        w.stop_walking(victim);
        w.play_motion(victim, &Motion::named("staked"));
        w.play_foley(victim, event("staked"), victim);
        if w.is_player_character(victim) {
            w.play_head(victim, "head_staked");
        }
        self.state
            .borrow_mut()
            .staked
            .insert(victim, (w.now_ms(), staker));
    }

    /// Unstaking: the stake flag clears, `unstaked` plays (busy for it), the restraint, the head overlay and
    /// `ef_staked` end.
    pub fn unstake<W: CombatWorld + ?Sized>(&self, w: &W, victim: Id) {
        self.state.borrow_mut().staked.remove(&victim);
        if !w.actor_flag(victim, ActorFlag::Staked) {
            return;
        }
        w.set_actor_flag(victim, ActorFlag::Staked, false);
        if let Some(ms) = w.play_motion(victim, &Motion::named("unstaked")) {
            w.set_action_time(victim, w.now_ms() + u64::from(ms));
        }
        w.play_foley(victim, event("unstaked"), victim);
        w.end_effect(victim, effect::RESTRAIN);
        w.set_actor_flag2(victim, ActorFlag2::Restrained, false);
        w.end_effect(victim, effect::STAKED);
    }

    /// Whether the actor is staked and when.
    pub fn staked_at(&self, a: Id) -> Option<u64> {
        self.state.borrow().staked.get(&a).map(|s| s.0)
    }

    /// Per-frame stake timer: after more than 20 000 ms the stake falls out (a dead victim's action just
    /// ends).
    pub fn update_stakes<W: CombatWorld + ?Sized>(&self, w: &W) {
        let now = w.now_ms();
        let due: Vec<Id> = {
            let s = self.state.borrow();
            let mut v: Vec<Id> = s
                .staked
                .iter()
                .filter(|(_, (at, _))| now.saturating_sub(*at) > STAKE_MS)
                .map(|(&a, _)| a)
                .collect();
            v.sort_unstable();
            v
        };
        for a in due {
            if w.actor_flag(a, ActorFlag::Dead) {
                self.state.borrow_mut().staked.remove(&a);
            } else {
                self.unstake(w, a);
            }
        }
    }

    // ------------------------------------------------------------------------------------------------------------
    // Weapons and the attack action
    // ------------------------------------------------------------------------------------------------------------

    /// The weapon's data and current mode.
    pub fn current_mode<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        weapon: Id,
    ) -> Option<(WeaponData, usize)> {
        if weapon == 0 {
            return None;
        }
        let data = w.weapon_data(weapon)?;
        let mode = self
            .state
            .borrow()
            .weapons
            .get(&weapon)
            .map_or(0, |s| s.mode)
            .min(data.mode_count - 1);
        Some((data, mode))
    }

    /// The rounds loaded in each mode of a weapon (start: the magazine sizes, §2.1).
    pub fn rounds<W: CombatWorld + ?Sized>(&self, w: &W, weapon: Id) -> [i32; 2] {
        let data = w.weapon_data(weapon);
        let start = data.map_or([0, 0], |d| [d.modes[0].magazine, d.modes[1].magazine]);
        self.state
            .borrow()
            .weapons
            .get(&weapon)
            .and_then(|s| s.rounds)
            .unwrap_or(start)
    }

    /// The engine changed what a weapon id names (an actor's wielded weapon is another template now): its rounds and
    /// state start afresh from the new weapon's data.
    pub fn forget_weapon(&self, weapon: Id) {
        self.state.borrow_mut().weapons.remove(&weapon);
    }

    /// The rounds loaded in each mode of a weapon (a network game's client takes the host's, `messages thing`
    /// §5.1).
    pub fn set_rounds(&self, weapon: Id, r: [i32; 2]) {
        self.state
            .borrow_mut()
            .weapons
            .entry(weapon)
            .or_default()
            .rounds = Some(r);
    }

    fn end_attack(&self, a: Id) {
        let mut s = self.state.borrow_mut();
        s.attacks.remove(&a);
        s.tails.remove(&a);
    }

    /// Whether the actor is running an attack.
    pub fn is_attacking(&self, a: Id) -> bool {
        self.state.borrow().attacks.contains_key(&a)
    }

    /// The thing the actor's running attack is directed at (`ai` §4.2: the guard search looks for attacks directed
    /// at an actor or player): `Some(0)` for a position attack, `None` without a running attack.
    pub fn attack_target(&self, a: Id) -> Option<Id> {
        self.state
            .borrow()
            .attacks
            .get(&a)
            .map(|att| match att.aim {
                Aim::Thing(t) => t,
                Aim::Point(_) => 0,
            })
    }

    /// `combat` §3.4 rev 19: sets (`Some`) or clears (`None`) the actor's attack target, the target
    /// of its last action. The world calls it for the actions this system does not run (a use, a pick-up, a cast, a
    /// feed, an unstake, a walking drop order) and for what clears it (the end of a walk, the cancel of an action
    /// other than an attack, a swing, a feed, a cast motion or a script-started action, the end of a feed, a cast
    /// request of a point or self discipline).
    pub fn set_action_target(&self, a: Id, t: Option<Id>) {
        let mut s = self.state.borrow_mut();
        match t {
            Some(t) if t != 0 => {
                s.target.insert(a, t);
            }
            _ => {
                s.target.remove(&a);
            }
        }
    }

    /// The actor's attack target, whether or not it still exists.
    pub fn action_target(&self, a: Id) -> Option<Id> {
        self.state.borrow().target.get(&a).copied()
    }

    /// `combat` §3.4 rev 19: stores the actor's attack point (never cleared, not saved).
    pub fn store_attack_point(&self, a: Id, p: [f32; 3]) {
        self.state.borrow_mut().last_point.insert(a, p);
    }

    /// The attack point last stored for the actor, `None` when nothing has stored one.
    pub fn attack_point(&self, a: Id) -> Option<[f32; 3]> {
        self.state.borrow().last_point.get(&a).copied()
    }

    /// Cancels the actor's attack (`CancelActorAction`, `natives actor` §9.2).
    pub fn cancel_attack(&self, a: Id) {
        self.end_attack(a);
    }

    /// Cancels the actor's attack: when one was running and the actor's current weapon then has a
    /// consumed mode (bit 0x20), the equipment its temporary weapon replaced comes back.
    pub fn cancel_attack_in<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) {
        let running = self.is_attacking(a);
        self.end_attack(a);
        if running {
            self.restore_if_consumed(w, a);
        }
    }

    /// §3.7: the restore of a temporary weapon when the actor's current weapon has a consumed mode.
    fn restore_if_consumed<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) {
        let weapon = w.weapon(a);
        if self
            .current_mode(w, weapon)
            .is_some_and(|(d, m)| d.modes[m].has(weapon_flag::CONSUMED))
        {
            w.restore_after_consumed(a, weapon);
        }
    }

    /// `ActorActionAttack`: whether the attack started.
    pub fn start_attack<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        aim: Aim,
        mode: i32,
        flags: i32,
    ) -> bool {
        if !self.can_act(w, a) || w.actor_flag(a, ActorFlag::Ethereal) {
            return false;
        }
        let weapon = w.weapon(a);
        let Some(data) = (weapon != 0).then(|| w.weapon_data(weapon)).flatten() else {
            return false;
        };
        if let Aim::Thing(t) = aim {
            if !w.exists(t) || w.thing_flag(t, ThingFlag::Remove) {
                return false;
            }
            if w.category(t).is_actor()
                && (w.actor_flag(t, ActorFlag::Dead)
                    || w.actor_flag(t, ActorFlag::TalkTo)
                    || w.actor_flag(t, ActorFlag::Neutral))
            {
                return false;
            }
            if self
                .state
                .borrow()
                .attacks
                .get(&a)
                .is_some_and(|x| x.aim == aim)
            {
                return false;
            }
        }
        self.end_attack(a);
        w.cancel_action(a);
        w.stop_walking(a);
        {
            let mut s = self.state.borrow_mut();
            let ws = s.weapons.entry(weapon).or_default();
            ws.mode = data.select_mode(ws.mode, mode);
        }
        if let Aim::Thing(t) = aim {
            w.set_thing_flag(t, ThingFlag::Targetted, true);
        }
        // §3.4 rev 19: an attack sets the actor's attack target; an attack at a point clears it and
        // stores the point.
        match aim {
            Aim::Thing(t) => self.set_action_target(a, Some(t)),
            Aim::Point(p) => {
                self.set_action_target(a, None);
                self.store_attack_point(a, p);
            }
        }
        // §3.2 rev 17: the reach of the start is that of the attack's every frame: the midpoint of a melee mode's
        // distances against a moving target, so a target between the two distances is approached first (O
        // `m6/ai_party` t = 153 … 156: the strike decision tests the maximum, the order then approaches).
        let reach = match aim {
            Aim::Thing(t) => {
                let m = &data.modes[self.current_mode(w, weapon).map_or(0, |x| x.1)];
                in_reach(
                    w.position(a),
                    &w.shape(a),
                    w.position(t),
                    &w.shape(t),
                    attack_reach(m, w.is_moving(t)),
                )
            }
            Aim::Point(_) => true,
        };
        if flags & 8 != 0 || reach {
            self.state.borrow_mut().attacks.insert(
                a,
                Attack {
                    aim,
                    flags,
                    phase: Phase::Approach { last_path_ms: 0 },
                },
            );
            self.swing(w, a);
            if let Aim::Thing(t) = aim {
                w.attack_started(a, t, flags);
            }
            return true;
        }
        let Aim::Thing(t) = aim else { return false };
        let speed = w.run_speed(a) * w.effect_value(a, EffectType::MoveSpeed);
        if !w.approach(a, t, speed) {
            return false;
        }
        self.state.borrow_mut().attacks.insert(
            a,
            Attack {
                aim,
                flags,
                phase: Phase::Approach {
                    last_path_ms: w.now_ms(),
                },
            },
        );
        w.attack_started(a, t, flags);
        true
    }

    /// The swing. Called when the attack starts in reach, with flag 8, or when the approach reaches.
    fn swing<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) {
        let Some(att) = self.state.borrow().attacks.get(&a).cloned() else {
            return;
        };
        let weapon = w.weapon(a);
        let Some((data, m)) = self.current_mode(w, weapon) else {
            self.end_attack(a);
            return;
        };
        if !self.can_act(w, a) {
            return;
        }
        let mode = &data.modes[m];
        let now = w.now_ms();
        w.stop_walking(a);
        // §3.4 rev 19: a swing sets the attack target to its own target.
        if let Aim::Thing(t) = att.aim {
            self.set_action_target(a, Some(t));
        }
        let point = match att.aim {
            Aim::Thing(t) => w.position(t),
            Aim::Point(p) => p,
        };
        w.face(a, point);
        // `ai` §6.3 rev 6: the controlled character's attack reaching its swing alerts the party; rev 27: the alert
        // is made when the swing starts, before its grab-throw test, so a swing that becomes a grab-throw alerts too.
        if let Aim::Thing(t) = att.aim {
            w.swing_started(a, t);
        }
        // Grab-throw instead: for a grab-throw mode against an actor target the draw is made first (the
        // throw is never forced here); only a successful draw tests whether the throw can start.
        if mode.has(weapon_flag::GRAB_THROW)
            && !w.remote()
            && let Aim::Thing(t) = att.aim
            && w.category(t).is_actor()
        {
            let u = draw(w, fam::COMBAT_GRAB_THROW);
            if u < f64::from(data.grab_throw.chance) && w.grab_throw(a, t, data.grab_throw) {
                w.net_swing(a, t, weapon, point, m, true);
                self.end_attack(a);
                // §3.4 rev 28: the thrower is throwing until its busy time, the throw clip's length.
                let until = w.now_ms() + w.throw_busy_ms(a);
                self.state.borrow_mut().throwing.insert(a, until);
                return;
            }
        }
        w.net_swing(
            a,
            match att.aim {
                Aim::Thing(t) => t,
                Aim::Point(_) => 0,
            },
            weapon,
            point,
            m,
            false,
        );
        // The attack motion.
        let key = 65 + mode.attack_type.min(u32::from(u16::MAX - 65)) as u16;
        let alternate = mode.has(weapon_flag::ALTERNATE);
        let swordslash = body_key("swordslash").unwrap_or(66);
        // `animation` rev 21 §8.1 (V01b): a clip is read when a layer starts it or its length is asked for;
        // of a run of entries only the picked clip is read (O `m6/ai_guard`: `chrisattackhalberd.nad`, the run's first
        // clip, is never loaded). A single entry's clip is asked for its length here; for a run the motion starts at a
        // provisional speed and the picked clip's length sets the speed below.
        let (key, clip_alt, choice) = match w.attack_motion_choice(a, key, alternate) {
            Some(c) => (key, alternate, Some(c)),
            None => (
                swordslash,
                false,
                w.attack_motion_choice(a, swordslash, false),
            ),
        };
        let clip = match choice {
            Some(false) => w.attack_clip(a, key, clip_alt),
            _ => None,
        };
        let speed_of = |frames: f32| {
            attack_fps(
                frames,
                mode.strike_time,
                !mode.is_ranged(),
                w.effect_value(a, EffectType::AttackSpeed),
            )
        };
        let mut frames = clip.as_ref().map_or(0.0, |c| c.frames);
        let mut fps = if choice == Some(true) {
            PROVISIONAL_FPS
        } else {
            speed_of(frames)
        };
        let played = w.play_motion(
            a,
            &Motion {
                key,
                alternate,
                fps,
            },
        );
        // §3.4 rev 17 (O `m6/ai_guard` t = 151): the attack-frame tags (and the clip length of the speed) are those of
        // the clip that plays, the entry the motion entry choice picked, not those of the motion's first entry.
        let mut clip = clip;
        if played.is_some()
            && let Some(c) = w.action_clip(a)
        {
            if c.frames != frames {
                frames = c.frames;
                let picked = speed_of(frames);
                if fps > 0.0 && picked > 0.0 {
                    w.scale_action_speed(a, picked / fps);
                }
                fps = picked;
            }
            clip = Some(c);
        }
        // Reload.
        w.set_action_time(
            a,
            reload_until(
                now,
                mode.reload_ms,
                mode.is_ranged(),
                w.effect_value(a, EffectType::AttackSpeed),
            ),
        );
        // Swing foley: `swing2` (index 6) for mode 2; `swing` when that plays nothing.
        if m != 1 || !w.play_foley(weapon, event("swing2"), a) {
            w.play_foley(weapon, event("swing"), a);
        }
        // vox_attack with probability 1/2.
        if draw(w, fam::COMBAT_ATTACK_BARK) < 0.5 {
            w.play_foley(a, event("vox_attack"), a);
        }
        if let Some(x) = self.state.borrow_mut().attacks.get_mut(&a) {
            x.phase = Phase::Swing {
                updates: 0,
                fps,
                frames,
                tags: clip.map(|c| c.attack_tags).unwrap_or_default(),
                fired: 0,
                weapon,
                ranged: mode.is_ranged(),
            };
        }
    }

    /// One frame of an actor's attack.
    pub fn update_attack<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) {
        let Some(att) = self.state.borrow().attacks.get(&a).cloned() else {
            self.advance_tail(w, a);
            return;
        };
        let weapon = w.weapon(a);
        let target_gone = match att.aim {
            Aim::Thing(t) => {
                !w.exists(t)
                    || (w.category(t).is_actor()
                        && (w.actor_flag(t, ActorFlag::Neutral)
                            || w.actor_flag(t, ActorFlag::TalkTo)))
            }
            Aim::Point(_) => false,
        };
        if weapon == 0 || w.actor_flag(a, ActorFlag::Dead) || target_gone {
            self.end_attack(a);
            return;
        }
        match att.phase {
            Phase::Approach { last_path_ms } => {
                let Aim::Thing(t) = att.aim else { return };
                let Some((data, m)) = self.current_mode(w, weapon) else {
                    return;
                };
                let rho = attack_reach(&data.modes[m], w.is_moving(t));
                if in_reach(w.position(a), &w.shape(a), w.position(t), &w.shape(t), rho) {
                    self.swing(w, a);
                    self.advance_swing(w, a);
                    return;
                }
                let now = w.now_ms();
                if now.saturating_sub(last_path_ms) >= REPATH_MS {
                    let sense = w.effect_value(a, EffectType::Sense) as i32;
                    let hide = w.effect_value(t, EffectType::Hide) as i32;
                    let speed = w.run_speed(a) * w.effect_value(a, EffectType::MoveSpeed);
                    if sense < hide || !w.approach(a, t, speed) {
                        self.end_attack(a);
                        return;
                    }
                    if let Some(x) = self.state.borrow_mut().attacks.get_mut(&a) {
                        x.phase = Phase::Approach { last_path_ms: now };
                    }
                }
            }
            Phase::Swing { .. } => self.advance_swing(w, a),
        }
    }

    /// One clip update of a swing: attack frames whose tag is reached fire; then the end of the swing.
    fn advance_swing<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) {
        let Some(att) = self.state.borrow().attacks.get(&a).cloned() else {
            return;
        };
        let fire = self.advance_clip(&mut self.state.borrow_mut().attacks, a);
        for _ in 0..fire {
            self.attack_frame(w, a, att.aim);
        }
        // The swing lasts until its reload has run out: the first frame in which the actor can act now, i.e. the game
        // time has reached the next-action time and it is neither dead nor restrained (§3.3 rev 6: "busy" is
        // `THING_AF2_RESTRAINED`; `natives actor` §9.1).
        let swinging = matches!(
            self.state.borrow().attacks.get(&a).map(|x| &x.phase),
            Some(Phase::Swing { .. })
        );
        if swinging && self.can_act(w, a) {
            self.end_swing(w, a);
        }
    }

    /// One clip update of the swing or tail of `a` in `map`: the number of attack-frame tags it reaches.
    fn advance_clip(&self, map: &mut HashMap<Id, Attack>, a: Id) -> usize {
        let Some(Attack {
            phase:
                Phase::Swing {
                    updates,
                    fps,
                    tags,
                    fired,
                    ..
                },
            ..
        }) = map.get_mut(&a)
        else {
            return 0;
        };
        *updates += 1;
        let reached = *updates as f32 * *fps * self.frame_s;
        let first = *fired;
        while *fired < tags.len() && reached >= tags[*fired] {
            *fired += 1;
        }
        *fired - first
    }

    /// The end of a swing: the next attack of the held attack button starts when it can; otherwise the
    /// actor has no action any more and its next-action time is cleared, the equipment a temporary weapon replaced
    /// comes back when the current weapon then has a consumed mode, and the clip plays on (a ranged
    /// mode's later tags still shoot, a melee mode's make no strike).
    fn end_swing<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) {
        let Some(att) = self.state.borrow_mut().attacks.remove(&a) else {
            return;
        };
        self.state.borrow_mut().tails.remove(&a);
        if let Some((aim, mode, flags)) = w.held_attack(a)
            && self.start_attack(w, a, aim, mode, flags)
        {
            return;
        }
        let Phase::Swing {
            ranged,
            ref tags,
            fired,
            ..
        } = att.phase
        else {
            return;
        };
        if ranged && fired < tags.len() {
            self.state.borrow_mut().tails.insert(a, att.clone());
        }
        w.set_action_time(a, 0);
        self.restore_if_consumed(w, a);
    }

    /// One clip update of a swing that has ended: a ranged tag reached still shoots; the tail ends with its
    /// last tag or the attacker's death.
    fn advance_tail<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) {
        let Some(att) = self.state.borrow().tails.get(&a).cloned() else {
            return;
        };
        let target_gone = matches!(att.aim, Aim::Thing(t) if !w.exists(t));
        if w.actor_flag(a, ActorFlag::Dead) || target_gone {
            self.state.borrow_mut().tails.remove(&a);
            return;
        }
        let fire = self.advance_clip(&mut self.state.borrow_mut().tails, a);
        for _ in 0..fire {
            self.attack_frame(w, a, att.aim);
        }
        let done = match self.state.borrow().tails.get(&a).map(|x| &x.phase) {
            Some(Phase::Swing { tags, fired, .. }) => *fired >= tags.len(),
            _ => true,
        };
        if done {
            self.state.borrow_mut().tails.remove(&a);
        }
    }

    /// The swing update number (1 = the swing frame) in which the clip of a swing reaches a tag.
    pub fn strike_update(&self, fps: f32, tag: f32) -> u32 {
        super::rules::tag_update(fps, self.frame_s, tag)
    }

    /// An attack-frame tag: a ranged mode's shot or a melee mode's strike, after a reload check of a mode with
    /// a magazine; a consumed weapon loses a unit after it, and (rev 6, §3.7) the equipment its temporary weapon
    /// replaced is put back right after the shot or strike and before the unit is used up.
    fn attack_frame<W: CombatWorld + ?Sized>(&self, w: &W, a: Id, aim: Aim) {
        // `messages rpg` §7.1, §7.6: a client's swing strikes nothing; its shot comes as the host's `0x50`.
        if w.remote() {
            return;
        }
        let weapon = w.weapon(a);
        let Some((data, m)) = self.current_mode(w, weapon) else {
            return;
        };
        let mode = data.modes[m].clone();
        // §3.4 (audit m8-audit8-4 item 2): every mode with a magazine (size ≠ 0), melee or ranged, is reloaded first
        // when no round is loaded, and only plays `outofammo` when nothing can be loaded (the arrow mesh of a ranged
        // mode: Q542).
        if mode.magazine != 0 {
            if self.rounds(w, weapon)[m] <= 0 {
                self.reload(w, a, weapon);
            }
            if self.rounds(w, weapon)[m] <= 0 {
                w.play_foley(weapon, event("outofammo"), a);
                // Rev 19: the out-of-ammunition tag of a ranged mode hides the arrow mesh.
                if mode.is_ranged() {
                    w.arrow_mesh(a, false);
                }
                return;
            }
        }
        if mode.is_ranged() {
            self.shoot(w, a, weapon, aim);
        } else if let Aim::Thing(t) = aim {
            self.melee_strike(w, a, t, weapon);
        }
        if mode.has(weapon_flag::CONSUMED) {
            w.restore_after_consumed(a, weapon);
            w.use_up_unit(a, weapon);
        }
    }

    /// §3.4 rev 16 "A tag with no swing running": an attack-frame tag reached by a clip of an actor or player
    /// whose wielded item is a weapon while no attack of it runs (a clip a script started, `PlayMotionSetMode`). The
    /// tags of a running swing or of its tail are the attack's own. The out-of-ammunition test and the
    /// reload come first. Rev 19: the attack target is the target of the actor's last action
    /// ([`Combat::set_action_target`]), kept by the end of an attack. A ranged mode fires at it when it exists (in
    /// whatever world), else at the attack point last stored (none stored: no shot, the open case of rev 19). A melee
    /// mode's strike misses (the weapon's `swing` at the actor, its foley entry draw, nothing else) when the target
    /// does not exist or is in another location; with the target in the actor's location nothing happens (no attack
    /// runs, so the actor neither swings nor throws). A consumed weapon then loses a unit.
    pub fn free_attack_tag<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) {
        if w.remote() {
            return;
        }
        {
            let s = self.state.borrow();
            if s.attacks.contains_key(&a) || s.tails.contains_key(&a) {
                return;
            }
        }
        if !w.exists(a) || !w.category(a).is_actor() {
            return;
        }
        let weapon = w.weapon(a);
        if weapon == 0 {
            return;
        }
        let Some((data, m)) = self.current_mode(w, weapon) else {
            return;
        };
        let mode = data.modes[m].clone();
        // §3.4 (audit m8-audit8-4 item 2): every mode with a magazine (size ≠ 0), melee or ranged, is reloaded first
        // when no round is loaded, and only plays `outofammo` when nothing can be loaded (the arrow mesh of a ranged
        // mode: Q542).
        if mode.magazine != 0 {
            if self.rounds(w, weapon)[m] <= 0 {
                self.reload(w, a, weapon);
            }
            if self.rounds(w, weapon)[m] <= 0 {
                w.play_foley(weapon, event("outofammo"), a);
                // Rev 19: the out-of-ammunition tag of a ranged mode hides the arrow mesh.
                if mode.is_ranged() {
                    w.arrow_mesh(a, false);
                }
                return;
            }
        }
        let target = self.action_target(a).filter(|&t| w.exists(t));
        if mode.is_ranged() {
            match (target, self.attack_point(a)) {
                (Some(t), _) => {
                    self.shoot(w, a, weapon, Aim::Thing(t));
                }
                (None, Some(p)) => {
                    self.shoot(w, a, weapon, Aim::Point(p));
                }
                (None, None) => {}
            }
        } else if target.is_none_or(|t| !w.same_location(a, t)) {
            w.play_foley(weapon, event("swing"), a);
        } else if let Some(t) = target.filter(|_| self.is_throwing(w, a)) {
            // §3.4 rev 28: a melee tag while throwing strikes the attack target (the victim) without the
            // target checks of §4.1 and the hit roll of §4.2.
            self.throw_strike(w, a, t, weapon);
        } else {
            return;
        }
        if mode.has(weapon_flag::CONSUMED) {
            w.restore_after_consumed(a, weapon);
            w.use_up_unit(a, weapon);
        }
    }

    // ------------------------------------------------------------------------------------------------------------
    // Melee strike
    // ------------------------------------------------------------------------------------------------------------

    /// The melee hit roll of §4.2 (two draws).
    pub fn melee_roll<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        attacker: Id,
        target: Id,
        accuracy: f32,
    ) -> HitRoll {
        let u1 = draw(w, fam::COMBAT_HIT_ROLL);
        let u2 = draw(w, fam::COMBAT_HIT_ROLL);
        let mut offset = w.effect_value(target, EffectType::Defense);
        if w.actor_flag2(target, ActorFlag2::Restrained)
            || w.actor_flag2(target, ActorFlag2::Feeding)
        {
            offset -= 30.0;
        }
        if w.is_player_character(attacker) {
            let ft = w.rows(target)[1];
            let fa = w.rows(attacker)[1];
            let f = ft[0] * fa[0] + ft[1] * fa[1];
            if f > 0.2 {
                offset -= 20.0 * f;
            }
        }
        hit_roll(
            u1,
            u2,
            accuracy + w.stat(attacker, Stat::Dexterity),
            w.effect_value(attacker, EffectType::Offense),
            w.stat(target, Stat::Dexterity),
            offset,
        )
    }

    /// Whether actor `a` is throwing: its current action is the thrower's part of a grab-throw,
    /// from the swing start that began it to the first action update at or after its busy time.
    pub fn is_throwing<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        let mut s = self.state.borrow_mut();
        match s.throwing.get(&a) {
            Some(&until) if w.now_ms() < until && w.exists(a) => true,
            Some(_) => {
                s.throwing.remove(&a);
                false
            }
            None => false,
        }
    }

    /// Marks actor `a` as throwing until game time `until_ms` (the start of a grab-throw, §3.6; tests).
    pub fn begin_throw(&self, a: Id, until_ms: u64) {
        self.state.borrow_mut().throwing.insert(a, until_ms);
    }

    /// The strike of a melee tag while throwing: the damage of §4.3 (doubled for a silver
    /// weapon on a target hurt by silver) applied as in §4.4 with its hit sound, without the target checks of §4.1
    /// and the hit roll of §4.2. The margin of §4.3 has no defined value on this path in the original; this engine
    /// treats it as no critical (the spec's MAY), so no special kill follows.
    fn throw_strike<W: CombatWorld + ?Sized>(&self, w: &W, attacker: Id, target: Id, weapon: Id) {
        let Some((data, m)) = self.current_mode(w, weapon) else {
            return;
        };
        let mode = &data.modes[m];
        let d = mode.damage as f32
            + if mode.has(weapon_flag::NO_STRENGTH) {
                0.0
            } else {
                w.stat(attacker, Stat::Strength)
            };
        let bonus = w.effect_value(attacker, EffectType::Damage)
            + w.effect_value(attacker, EffectType::Potence);
        let mut x = damage_roll(d, bonus, || draw(w, fam::COMBAT_MELEE_DAMAGE));
        let mut mult = 0.0f32;
        if mode.has(weapon_flag::SILVER) && w.actor_flag(target, ActorFlag::HurtBySilver) {
            x *= 2.0;
            mult = 2.0;
        }
        let t = DamageType::from_i32(mode.damage_type as i32).unwrap_or(DamageType::Normal);
        let taken = self.damage(w, target, Hit::new(x, t, HitKind::Melee, attacker));
        self.combat_log(w, attacker, target, x, mult, taken);
        self.hit_foley(w, weapon, attacker, target, taken);
        let owner = w.owner(weapon);
        if owner != 0 {
            w.deliver_hit(owner, target, taken);
        }
    }

    /// A melee strike of `attacker`'s weapon at `target`. Returns the hit roll when one was made.
    pub fn melee_strike<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        attacker: Id,
        target: Id,
        weapon: Id,
    ) -> Option<HitRoll> {
        let (data, m) = self.current_mode(w, weapon)?;
        let mode = &data.modes[m];
        let swing = event("swing");
        if !w.exists(target)
            || !w.same_location(attacker, target)
            || !in_reach(
                w.position(attacker),
                &w.shape(attacker),
                w.position(target),
                &w.shape(target),
                mode.max_distance,
            )
        {
            w.play_foley(weapon, swing, attacker);
            return None;
        }
        let d = mode.damage as f32
            + if mode.has(weapon_flag::NO_STRENGTH) {
                0.0
            } else {
                w.stat(attacker, Stat::Strength)
            };
        let bonus = w.effect_value(attacker, EffectType::Damage)
            + w.effect_value(attacker, EffectType::Potence);
        let cat = w.category(target);
        if cat == Category::Container {
            let x = damage_roll(d, bonus, || draw(w, fam::COMBAT_MELEE_DAMAGE));
            w.container_damage(target, x + 1.0);
            return None;
        }
        if !cat.is_actor() {
            return None;
        }
        let roll = self.melee_roll(w, attacker, target, mode.accuracy);
        let grade = roll.grade();
        if grade == Grade::Miss {
            w.tell_ai(target, AiNotice::Attacked { by: attacker });
            w.play_foley(weapon, swing, attacker);
            return Some(roll);
        }
        let mut x = damage_roll(d, bonus, || draw(w, fam::COMBAT_MELEE_DAMAGE));
        let mut mult = 0.0f32;
        if mode.has(weapon_flag::SILVER) && w.actor_flag(target, ActorFlag::HurtBySilver) {
            x *= 2.0;
            mult = 2.0;
        }
        if grade == Grade::Critical {
            x *= 2.0;
            mult += 2.0;
            if mode.has(weapon_flag::STAKING)
                && w.actor_kind(target) == ActorKind::Vampire
                && self.staking_draw(w, target)
            {
                w.stake_used(attacker, weapon);
                self.stake(w, target, attacker);
                return Some(roll);
            }
        }
        let t = DamageType::from_i32(mode.damage_type as i32).unwrap_or(DamageType::Normal);
        let taken = self.damage(w, target, Hit::new(x, t, HitKind::Melee, attacker));
        self.combat_log(w, attacker, target, x, mult, taken);
        self.hit_foley(w, weapon, attacker, target, taken);
        let owner = w.owner(weapon);
        if owner != 0 {
            w.deliver_hit(owner, target, taken);
        }
        Some(roll)
    }

    /// The staking draw: p = ⌊100 u⌋ above the victim's stake protection E21; made right after the damage
    /// dice, before anything else of the strike (rev 5, O: `m6/combat_more`).
    fn staking_draw<W: CombatWorld + ?Sized>(&self, w: &W, victim: Id) -> bool {
        let p = (100.0 * draw(w, fam::COMBAT_STAKING)).floor();
        p > f64::from(w.effect_value(victim, EffectType::StakeProtection))
    }

    /// `hit<material>` of `source`'s set at `at`: the target's material when damage got through, else that of
    /// its worn armour, else its shield, else its own.
    fn hit_foley<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        source: Id,
        at: Id,
        target: Id,
        taken: f32,
    ) {
        let material_of = if taken > 0.0 {
            target
        } else {
            [w.worn_armour(target), w.shield(target)]
                .into_iter()
                .find(|&x| x != 0)
                .unwrap_or(target)
        };
        if let Some(e) = hit_event(w.material(material_of)) {
            w.play_foley(source, e, at);
        }
    }

    /// A combat-log line.
    fn combat_log<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        attacker: Id,
        victim: Id,
        x: f32,
        mult: f32,
        taken: f32,
    ) {
        if !w.combat_messages() || x <= 0.0 {
            return;
        }
        let who = if attacker != 0
            && matches!(
                w.category(attacker),
                Category::Projectile | Category::Explosion
            ) {
            w.owner(attacker)
        } else {
            attacker
        };
        let head = if who != 0 && w.exists(who) && w.category(who).is_actor() {
            w.text("RPG_HIT")
                .replace("%A", &w.describe(who))
                .replace("%T", &w.describe(victim))
        } else {
            w.text("RPG_NOCAUSEHIT").replace("%T", &w.describe(victim))
        };
        let s = x - taken;
        let tail = if mult != 0.0 {
            format!(
                " ({:.1} * {}) - {} = {})",
                x / mult,
                mult.round(),
                s.round(),
                taken.round()
            )
        } else {
            format!(" ({}) - {} = {})", x.round(), s.round(), taken.round())
        };
        w.log_line(&format!("{head}{tail}"));
    }

    // ------------------------------------------------------------------------------------------------------------
    // Ranged shots and projectiles
    // ------------------------------------------------------------------------------------------------------------

    /// A ranged mode's shot: muzzle, aim, spread, launch (the projectile's whole creation, an instant-fire
    /// projectile's trace with its hits included), then the `use` foley, muzzle flash and ammunition.
    pub fn shoot<W: CombatWorld + ?Sized>(&self, w: &W, a: Id, weapon: Id, aim: Aim) -> Option<Id> {
        let (data, m) = self.current_mode(w, weapon)?;
        let mode = data.modes[m].clone();
        let muzzle = w.muzzle(a, weapon, data.fire_position);
        let target_point = match aim {
            Aim::Thing(t) => {
                let p = w.position(t);
                [p[0], p[1], p[2] + w.shape(t).aim_height()]
            }
            Aim::Point(p) => p,
        };
        w.face(a, target_point);
        let mut rows = aim_rows(sub(target_point, muzzle));
        let spread = spread_roll(mode.accuracy, w.stat(a, Stat::Dexterity), || {
            draw(w, fam::COMBAT_SPREAD)
        });
        if spread.turned {
            rows = w.turn_rows(rows, [spread.pitch, 0.0, spread.yaw]);
        }
        let template = mode.projectile.clone()?;
        let mut s = Spawn::at(&template, muzzle, rows, a);
        s.owner = a;
        let proj = w.spawn(&s);
        // §3.4 rev 19: every shot hides the wielded model's arrow mesh.
        w.arrow_mesh(a, false);
        // §5.3 rev 25: the projectile is made first with everything its creation
        // does (its `create` entry in the spawn; for an instant-fire projectile the whole trace of §6.3 with the draws
        // of every hit), and only then does the weapon play `use`, the muzzle flash appear and the ammunition go. A
        // template that makes no projectile plays no `use`.
        let p = proj?;
        w.net_shot(
            a,
            weapon,
            p,
            muzzle,
            target_point,
            if spread.turned {
                [spread.pitch, 0.0, spread.yaw]
            } else {
                [0.0; 3]
            },
            m,
        );
        self.projectile_created(w, p);
        w.play_foley(weapon, event("use"), a);
        if let Some(flash) = &mode.muzzle_flash {
            w.spawn(&Spawn::at(flash, muzzle, w.rows(a), a));
        }
        if w.is_player_character(a) && !w.free_ammo() {
            let mut r = self.rounds(w, weapon);
            for (rounds, md) in r.iter_mut().zip(&data.modes).take(data.mode_count) {
                if md.ammo_type == mode.ammo_type {
                    *rounds = (*rounds - mode.ammo_per_shot).max(0);
                }
            }
            self.set_rounds(weapon, r);
            if r[m] == 0 {
                self.reload(w, a, weapon);
            }
        }
        Some(p)
    }

    /// `messages rpg` §7.1 on a network game's client: the host's swing `0x0c`. The mode (at most 1) becomes
    /// current when below the weapon's mode count; a target thing becomes the attacker's target, a point is stored;
    /// then the swing starts (`grab`: the throw starts without a chance draw of the client's own).
    pub fn swing_from_host<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        aim: Aim,
        mode: usize,
        grab: bool,
    ) {
        let weapon = w.weapon(a);
        let Some(data) = (weapon != 0).then(|| w.weapon_data(weapon)).flatten() else {
            return;
        };
        let mode = mode.min(1);
        if mode < data.mode_count.max(1) {
            self.state
                .borrow_mut()
                .weapons
                .entry(weapon)
                .or_default()
                .mode = mode;
        }
        match aim {
            Aim::Thing(t) => self.set_action_target(a, Some(t)),
            Aim::Point(p) => self.store_attack_point(a, p),
        }
        if grab {
            if let Aim::Thing(t) = aim
                && w.grab_throw(a, t, data.grab_throw)
            {
                self.end_attack(a);
                let until = w.now_ms() + w.throw_busy_ms(a);
                self.state.borrow_mut().throwing.insert(a, until);
            }
            return;
        }
        self.end_attack(a);
        self.state.borrow_mut().attacks.insert(
            a,
            Attack {
                aim,
                flags: 0,
                phase: Phase::Approach { last_path_ms: 0 },
            },
        );
        self.swing(w, a);
    }

    /// `messages rpg` §7.6 on a network game's client: the host's shot `0x50`: the mode becomes current, the
    /// shooter turns to the aim point, the aim pose from the muzzle towards it turned by the received angles (no
    /// draw), the projectile made with it (its id is the caller's), then the weapon's `use` and the muzzle flash. The
    /// projectile, `None` when none was made.
    #[allow(clippy::too_many_arguments)]
    pub fn shot_from_host<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        a: Id,
        weapon: Id,
        muzzle: [f32; 3],
        aim: [f32; 3],
        angles: [f32; 3],
        mode: usize,
    ) -> Option<Id> {
        let data = w.weapon_data(weapon)?;
        let mode = mode.min(1);
        if mode < data.mode_count.max(1) {
            self.state
                .borrow_mut()
                .weapons
                .entry(weapon)
                .or_default()
                .mode = mode;
        }
        let m = self.current_mode(w, weapon).map_or(0, |x| x.1);
        let md = data.modes[m].clone();
        w.face(a, aim);
        let mut rows = aim_rows(sub(aim, muzzle));
        if angles != [0.0; 3] {
            rows = w.turn_rows(rows, angles);
        }
        let template = md.projectile.clone()?;
        let mut s = Spawn::at(&template, muzzle, rows, a);
        s.owner = a;
        let p = w.spawn(&s)?;
        w.arrow_mesh(a, false);
        self.projectile_created(w, p);
        w.play_foley(weapon, event("use"), a);
        if let Some(flash) = &md.muzzle_flash {
            w.spawn(&Spawn::at(flash, muzzle, w.rows(a), a));
        }
        Some(p)
    }

    /// The weapon test of the party attack step: the current attack mode of
    /// the actor's wielded weapon has a magazine (size ≠ 0), holds no loaded round, and a reload from the actor's
    /// inventory (tried here) fails.
    pub fn out_of_ammo<W: CombatWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        let weapon = w.weapon(a);
        let Some((data, m)) = self.current_mode(w, weapon) else {
            return false;
        };
        if data.modes[m].magazine == 0 || self.rounds(w, weapon)[m] > 0 {
            return false;
        }
        self.reload(w, a, weapon);
        self.rounds(w, weapon)[m] == 0
    }

    /// Whether a weapon of the inventory may be switched to by a member out of ammunition:
    /// its current mode is not ranged, or has no magazine, or holds loaded rounds. `data` is the weapon's data (an
    /// inventory weapon is no world thing); its mode and rounds are those combat keeps for it (start: mode 0 and the
    /// magazine sizes, §2.1).
    pub fn switchable_weapon(&self, weapon: Id, data: &WeaponData) -> bool {
        // `items` rev 16 §4.4: a weapon template without any mode-2 id still has its mode 1 with the defaults of
        // §2.1, so it is tried like any other (there is no weapon without an attack mode).
        let count = data.mode_count.max(1);
        let st = self.state.borrow();
        let s = st.weapons.get(&weapon);
        let m = s.map_or(0, |s| s.mode).min(count - 1);
        let rounds = s
            .and_then(|s| s.rounds)
            .unwrap_or([data.modes[0].magazine, data.modes[1].magazine]);
        !data.modes[m].is_ranged() || data.modes[m].magazine == 0 || rounds[m] > 0
    }

    /// Reload: when the current mode's magazine is not full and the owner carries ammunition of its type, the
    /// smallest stack is used whole for every mode of that type, capped at the magazine size.
    fn reload<W: CombatWorld + ?Sized>(&self, w: &W, a: Id, weapon: Id) {
        let Some((data, m)) = self.current_mode(w, weapon) else {
            return;
        };
        let mut r = self.rounds(w, weapon);
        if r[m] >= data.modes[m].magazine {
            return;
        }
        let ammo = data.modes[m].ammo_type;
        let Some((stack, count)) = w.ammo_stack(a, ammo) else {
            return;
        };
        for (rounds, md) in r.iter_mut().zip(&data.modes).take(data.mode_count) {
            if md.ammo_type == ammo {
                *rounds = (*rounds + count).min(md.magazine);
            }
        }
        self.set_rounds(weapon, r);
        w.play_foley(stack, event("use"), a);
        w.ammo_used(a, stack);
    }

    /// A projectile was brought alive: an instant-fire projectile traces its whole path now and is
    /// removed; a flying one is registered for its per-frame flight.
    pub fn projectile_created<W: CombatWorld + ?Sized>(&self, w: &W, p: Id) {
        let Some(data) = w.projectile_data(p) else {
            return;
        };
        if data.has(proj_flag::INSTANT_FIRE) {
            self.instant_fire(w, p, &data);
            return;
        }
        self.state.borrow_mut().projectiles.insert(
            p,
            ProjectileRun {
                created_ms: w.now_ms(),
            },
        );
    }

    fn instant_fire<W: CombatWorld + ?Sized>(&self, w: &W, p: Id, data: &ProjectileData) {
        let owner = w.owner(p);
        let from = w.position(p);
        let dir = w.rows(p)[1];
        let to = [
            from[0] + dir[0] * data.sweep_range,
            from[1] + dir[1] * data.sweep_range,
            from[2] + dir[2] * data.sweep_range,
        ];
        for c in w.sweep(p, from, to) {
            match c {
                Contact::Thing { id, .. } => {
                    if id == p || id == owner {
                        continue;
                    }
                    match w.category(id) {
                        c if c.is_actor() => {
                            if w.actor_flag(id, ActorFlag::Dead) {
                                continue;
                            }
                            if self.projectile_hits_actor(w, p, id, data) == Touch::Removed {
                                return;
                            }
                        }
                        Category::Container => {
                            w.container_damage(id, data.damage as f32);
                            break;
                        }
                        _ => {}
                    }
                }
                Contact::Surface { point, .. } => {
                    w.set_position(p, point);
                    self.surface_hit(w, p, data, &c);
                    break;
                }
            }
        }
        self.remove_projectile(w, p);
    }

    fn remove_projectile<W: CombatWorld + ?Sized>(&self, w: &W, p: Id) {
        self.state.borrow_mut().projectiles.remove(&p);
        w.remove(p);
    }

    /// The projectile's explosion: at its position and orientation, owned by its owner.
    fn explode_projectile<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        p: Id,
        data: &ProjectileData,
    ) -> Option<Id> {
        let template = data.explosion.as_ref()?;
        let mut s = Spawn::at(template, w.position(p), w.rows(p), p);
        s.owner = w.owner(p);
        let e = w.spawn(&s)?;
        self.made(w, e);
        Some(e)
    }

    /// A thing combat created: an explosion starts its script, a projectile its flight.
    fn made<W: CombatWorld + ?Sized>(&self, w: &W, id: Id) {
        match w.category(id) {
            Category::Explosion => {
                if let Some((data, commands)) = w.explosion_setup(id) {
                    self.explosion_created(w, id, data, commands);
                }
            }
            Category::Projectile => self.projectile_created(w, id),
            _ => {}
        }
    }

    /// A projectile touches an actor. The quality draws, friendly fire, the dice, staking, the damage, the log,
    /// the hit foley, the explosion and the removal.
    pub fn projectile_hits_actor<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        p: Id,
        victim: Id,
        data: &ProjectileData,
    ) -> Touch {
        let owner = w.owner(p);
        let u1 = draw(w, fam::COMBAT_QUALITY_ROLL);
        let u2 = draw(w, fam::COMBAT_QUALITY_ROLL);
        let owner_actor = owner != 0 && w.exists(owner) && w.category(owner).is_actor();
        let accuracy = 0.0f32;
        let (scale, bonus) = if owner_actor {
            (
                w.stat(owner, Stat::Dexterity),
                accuracy + w.effect_value(owner, EffectType::Offense),
            )
        } else {
            (accuracy + 50.0, 0.0)
        };
        let q = hit_roll(
            u1,
            u2,
            scale,
            bonus,
            w.stat(victim, Stat::Dexterity),
            w.effect_value(victim, EffectType::Defense),
        );
        if w.is_player_character(victim)
            && w.actor_flag(victim, ActorFlag::Party)
            && owner_actor
            && w.is_player_character(owner)
            && w.actor_flag(owner, ActorFlag::Party)
        {
            return Touch::Passed;
        }
        let mut x = damage_roll(data.damage as f32, 0.0, || {
            draw(w, fam::COMBAT_PROJECTILE_DAMAGE)
        });
        let great = q.margin > 60;
        let mut mult = 0.0;
        if great {
            x *= 2.0;
            mult = 2.0;
        }
        let kind = w.actor_kind(victim);
        if great
            && data.has(proj_flag::STAKING)
            && kind == ActorKind::Vampire
            && self.staking_draw(w, victim)
        {
            self.stake(w, victim, if owner_actor { owner } else { 0 });
            if data.has(proj_flag::EXPLODE_ONTHING) {
                self.explode_projectile(w, p, data);
            }
            self.remove_projectile(w, p);
            return Touch::Removed;
        }
        let mut t = DamageType::from_i32(data.damage_type as i32).unwrap_or(DamageType::Normal);
        if data.has(proj_flag::BULLET) && kind.has_frenzy() {
            t = if q.margin < 20 {
                DamageType::Normal
            } else {
                DamageType::Lethal
            };
        }
        let taken = self.damage(w, victim, Hit::new(x, t, HitKind::Projectile, p));
        self.combat_log(w, p, victim, x, mult, taken);
        self.hit_foley(w, p, p, victim, taken);
        if data.has(proj_flag::EXPLODE_ONTHING) {
            self.explode_projectile(w, p, data);
        }
        self.remove_projectile(w, p);
        Touch::Removed
    }

    /// A surface hit: decal, then the explosion and removal with `PROJ_EXPLODE_ONWALL`, else a bounce. Returns
    /// whether the projectile was removed.
    fn surface_hit<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        p: Id,
        data: &ProjectileData,
        c: &Contact,
    ) -> bool {
        let Contact::Surface {
            point,
            normal,
            material,
            ..
        } = *c
        else {
            return false;
        };
        if let Some(decal) = &data.decal {
            let size = 2.0 * data.radius.unwrap_or(0.0);
            let rotation = (360.0 * draw(w, fam::COMBAT_DECAL_ROTATION)) as f32;
            w.decal(decal, point, normal, size, rotation, 20_000);
        }
        if data.has(proj_flag::EXPLODE_ONWALL) {
            self.explode_projectile(w, p, data);
            if let Some(e) = walk_event(material) {
                w.play_foley(p, e, p);
            }
            self.remove_projectile(w, p);
            true
        } else {
            w.bounce(p, c);
            false
        }
    }

    /// One frame of a flying projectile.
    pub fn update_projectile<W: CombatWorld + ?Sized>(&self, w: &W, p: Id) {
        let Some(run) = self.state.borrow().projectiles.get(&p).cloned() else {
            return;
        };
        let Some(data) = w.projectile_data(p) else {
            return;
        };
        // `natives thing` §4.3.1 rev 9 rule 1: the template timer expires the projectile in the first frame whose
        // game time is above its expiry (strictly), at its visit; with `PROJ_EXPLODE_ONTIMER` and an explosion
        // template its explosion is made first (first updated in the next frame); it is deleted at once.
        if let Some(timer) = data.timer_ms
            && timer >= 0
            && w.now_ms().saturating_sub(run.created_ms) > timer as u64
        {
            if data.has(proj_flag::EXPLODE_ONTIMER) {
                self.explode_projectile(w, p, &data);
            }
            self.state.borrow_mut().projectiles.remove(&p);
            w.remove_expired(p);
            return;
        }
        let from = w.position(p);
        let to = w.physics_target(p, self.frame_s);
        let owner = w.owner(p);
        for c in w.sweep(p, from, to) {
            match c {
                Contact::Thing { id, .. } => {
                    if id == p || id == owner {
                        continue;
                    }
                    match w.category(id) {
                        cat if cat.is_actor() => {
                            if w.actor_flag(id, ActorFlag::Dead) {
                                continue;
                            }
                            if self.projectile_hits_actor(w, p, id, &data) == Touch::Removed {
                                return;
                            }
                        }
                        Category::Container => {
                            w.container_damage(id, data.damage as f32);
                            self.hit_foley(w, p, p, id, data.damage as f32);
                            self.thing_stop(w, p, &data);
                            return;
                        }
                        Category::Prop => {
                            self.thing_stop(w, p, &data);
                            return;
                        }
                        _ => {}
                    }
                }
                Contact::Surface { .. } => {
                    self.surface_hit(w, p, &data, &c);
                    return;
                }
            }
        }
        // §6.3 rev 20: a step whose end lies in no sector is made like any other; the projectile keeps its
        // sector and flies on.
        w.physics_advance(p, to);
    }

    fn thing_stop<W: CombatWorld + ?Sized>(&self, w: &W, p: Id, data: &ProjectileData) {
        if data.has(proj_flag::EXPLODE_ONTHING) {
            self.explode_projectile(w, p, data);
        }
        self.remove_projectile(w, p);
    }

    /// Whether a projectile is flying.
    pub fn is_flying(&self, p: Id) -> bool {
        self.state.borrow().projectiles.contains_key(&p)
    }

    // ------------------------------------------------------------------------------------------------------------
    // Explosions
    // ------------------------------------------------------------------------------------------------------------

    /// An explosion was created with its script's commands, at the current game time. It comes alive here:
    /// one with flag bit 128 takes the world axes at once, keeping its position, inside the creation (a script's
    /// `SpawnThing` included), so a script that attaches it afterwards links it upright (`natives thing` §10
    /// rev 16, Q882: O `c1/c1_disc_newyork`, `exp_eyesofthebeast2` on the player at yaw 90 stands at yaw 90).
    pub fn explosion_created<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        e: Id,
        data: ExplosionData,
        commands: Vec<Command>,
    ) {
        if data.flags & blast_flag::WORLD_AXES != 0 {
            w.set_rows(e, WORLD_AXES);
        }
        let owner = w.owner(e);
        self.state.borrow_mut().explosions.insert(
            e,
            ExplosionRun {
                owner,
                data,
                script: ScriptRun::new(commands, w.now_ms()),
            },
        );
    }

    /// Whether an explosion is running.
    pub fn is_exploding(&self, e: Id) -> bool {
        self.state.borrow().explosions.contains_key(&e)
    }

    /// One update of an explosion: a pulse due comes
    /// first, then the commands due run in file order; the explosion is removed in the update in which its last
    /// command ran.
    pub fn explosion_update<W: CombatWorld + ?Sized>(&self, w: &W, e: Id) {
        let due = {
            let mut s = self.state.borrow_mut();
            let Some(run) = s.explosions.get_mut(&e) else {
                return;
            };
            run.script.update(w.now_ms())
        };
        for d in due {
            match d {
                Due::Command(c) => self.run_command(w, e, &c),
                Due::Pulse(spec) => self.area_damage(w, e, spec),
                Due::Remove => {
                    self.state.borrow_mut().explosions.remove(&e);
                    w.remove(e);
                }
            }
        }
    }

    fn run_command<W: CombatWorld + ?Sized>(&self, w: &W, e: Id, c: &Command) {
        match &c.op {
            Op::Create {
                repeat,
                chance,
                timer,
                template,
                distance,
                offset,
            } => {
                let pos = w.position(e);
                let rows = w.rows(e);
                let owner = self
                    .state
                    .borrow()
                    .explosions
                    .get(&e)
                    .map_or(0, |r| r.owner);
                let name = String::from_utf8_lossy(template).into_owned();
                for p in create_positions(*repeat, *chance, *distance, *offset, pos, rows, || {
                    draw(w, fam::COMBAT_CREATE_COPIES)
                }) {
                    let mut s = Spawn::at(&name, p, rows, e);
                    s.owner = owner;
                    s.lifetime_ms = timer.unsigned_abs();
                    if let Some(id) = w.spawn(&s) {
                        self.made(w, id);
                    }
                }
            }
            Op::ApplyDamage => {
                let spec = self
                    .state
                    .borrow()
                    .explosions
                    .get(&e)
                    .and_then(|r| r.script.damage);
                if let Some(spec) = spec {
                    self.area_damage(w, e, spec);
                }
            }
            Op::WallMark { size, lifetime } => {
                let decal = self
                    .state
                    .borrow()
                    .explosions
                    .get(&e)
                    .and_then(|r| r.data.decal.clone());
                if let Some(decal) = decal
                    && *size != 0.0
                    && *lifetime != 0
                {
                    let up = w.rows(e)[2];
                    w.decal(
                        &decal,
                        w.position(e),
                        up,
                        *size,
                        0.0,
                        lifetime.unsigned_abs(),
                    );
                }
            }
            // SETDAMAGE is stored by the script run; light and model commands belong to the render specs; NOP and
            // GAUSS do nothing.
            _ => w.explosion_command(e, c),
        }
    }

    /// The area damage of an explosion.
    pub fn area_damage<W: CombatWorld + ?Sized>(&self, w: &W, e: Id, spec: DamageSpec) {
        let (owner, flags) = {
            let s = self.state.borrow();
            match s.explosions.get(&e) {
                Some(r) => (r.owner, r.data.flags),
                None => (w.owner(e), 0),
            }
        };
        let centre = w.position(e);
        let t = DamageType::from_i32(spec.damage_type).unwrap_or(DamageType::Normal);
        let owner_alive = owner != 0 && w.exists(owner);
        // Rev 27: each thing's outcome (an actor's hit with all its draws, a projectile's blast with the
        // explosion it makes) is complete before the next thing of the order is visited.
        for id in w.things_near(e, centre, spec.radius) {
            if id == e || !w.exists(id) || w.thing_flag(id, ThingFlag::Remove) {
                continue;
            }
            let cat = w.category(id);
            let exempt = (flags & blast_flag::OWNER != 0 && id == owner)
                || (flags & blast_flag::FRIENDS != 0
                    && cat.is_actor()
                    && owner_alive
                    && w.category(owner).is_actor()
                    && w.is_friend(owner, id))
                || (flags & blast_flag::PLAYERS != 0 && cat == Category::Player)
                || (flags & blast_flag::ACTORS != 0 && cat == Category::Actor)
                || (flags & blast_flag::CONTAINERS != 0 && cat == Category::Container)
                || (flags & blast_flag::PROJECTILES != 0 && cat == Category::Projectile)
                || (flags & blast_flag::PROPS != 0 && cat == Category::Prop);
            if exempt
                || !matches!(
                    cat,
                    Category::Actor
                        | Category::Player
                        | Category::Container
                        | Category::Projectile
                        | Category::Prop
                )
            {
                continue;
            }
            let Some(d) = blast_reach(centre, spec.radius, w.position(id), &w.shape(id)) else {
                continue;
            };
            if !self.blast_sees(w, e, centre, id, d) {
                continue;
            }
            let amount = blast_damage(spec.radius, d, spec.min, spec.max);
            match cat {
                Category::Actor | Category::Player => {
                    if amount > 0.0 {
                        let attacker = if owner_alive { owner } else { 0 };
                        self.damage(w, id, Hit::new(amount, t, HitKind::Area, attacker));
                    }
                }
                Category::Container => w.container_damage(id, amount),
                Category::Projectile => self.blasted_projectile(w, id),
                _ => {}
            }
        }
    }

    /// The line of sight of §11.3: a ray from the centre toward the thing over d; when it fails, a ray straight up
    /// over the explosion's own height (or radius), which passes when it hits nothing or the thing first.
    fn blast_sees<W: CombatWorld + ?Sized>(
        &self,
        w: &W,
        e: Id,
        centre: [f32; 3],
        t: Id,
        d: f32,
    ) -> bool {
        let p = w.position(t);
        let dir = normalise(sub(p, centre));
        let to = [
            centre[0] + dir[0] * d,
            centre[1] + dir[1] * d,
            centre[2] + dir[2] * d,
        ];
        if w.line_clear(centre, to, t) {
            return true;
        }
        let len = match w.shape(e) {
            super::world::Shape::Cylinder { height, .. } => height,
            other => other.radius(),
        };
        if len <= 0.0 {
            return true;
        }
        w.line_clear(centre, [centre[0], centre[1], centre[2] + len], t)
    }

    /// A blast reaches a projectile.
    fn blasted_projectile<W: CombatWorld + ?Sized>(&self, w: &W, p: Id) {
        let Some(data) = w.projectile_data(p) else {
            return;
        };
        if data.has(proj_flag::EXPLODE_ONDAMAGE) && data.explosion.is_some() {
            self.explode_projectile(w, p, &data);
            self.remove_projectile(w, p);
        }
    }
}
