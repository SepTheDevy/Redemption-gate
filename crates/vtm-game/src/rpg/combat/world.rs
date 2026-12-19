//! What combat needs from the rest of the engine: the [`CombatWorld`] trait.
//!
//! The engine integration (m6-int-scn) implements it on the running world; the tests implement it with fakes. Every
//! method takes `&self` (a call may re-enter the scripts, which may call natives again; state lives behind interior
//! mutability, as for the service traits of `services::actor`). Thing ids are the script ids ([`Id`], 0 = none).
//!
//! The shared random generator is part of the world ([`CombatWorld::next_rand`]): combat, foley entry choices,
//! variable clip speeds and every other system draw from the one generator, so the foley and
//! animation calls below make their own draws inside the world.

use vtm_formats::ent::foley::Event;
use vtm_script::bridge::Guid;
use vtm_script::natives::actor::Magnitude;

use super::data::{ActorCombatData, ProjectileData, WeaponData};
use super::types::{ActorKind, DamageType, EffectType, HitKind, Stat};

/// A thing id (0 = none).
pub type Id = Guid;

/// A thing's category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Actor,
    Player,
    Item,
    Prop,
    Region,
    Weapon,
    Armour,
    Projectile,
    Container,
    Explosion,
    Other,
}

impl Category {
    /// An actor or a player.
    pub fn is_actor(self) -> bool {
        matches!(self, Category::Actor | Category::Player)
    }
}

/// A collision shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    None,
    Sphere {
        radius: f32,
    },
    /// Vertical cylinder with its base at the position.
    Cylinder {
        radius: f32,
        height: f32,
    },
    /// The box of shape 3: the stored model bounds in the thing's own axes about its position
    /// (minimum and maximum corner), the thing's axes (unit rows of its rotation) and its radius (modifier 13), which
    /// the horizontal part of the reach test and the other radius rules still use.
    Box {
        min: [f32; 3],
        max: [f32; 3],
        axes: [[f32; 3]; 3],
        radius: f32,
    },
}

impl Shape {
    /// The horizontal radius used by the reach test: the thing's
    /// radius for a sphere, cylinder or box, 0 without a shape.
    pub fn radius(&self) -> f32 {
        match *self {
            Shape::Sphere { radius }
            | Shape::Cylinder { radius, .. }
            | Shape::Box { radius, .. } => radius,
            Shape::None => 0.0,
        }
    }

    /// h(t) of `natives thing` §8: half the height of a cylinder, else half the radius.
    pub fn aim_height(&self) -> f32 {
        match *self {
            Shape::Cylinder { height, .. } => height / 2.0,
            other => other.radius() / 2.0,
        }
    }
}

/// Actor flags combat reads or changes (`THING_AF_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActorFlag {
    Invul,
    InvulToPhysical,
    Dead,
    Staked,
    NoBleed,
    CanBehead,
    Party,
    HurtBySilver,
    Neutral,
    TalkTo,
    HumanityLoss,
    HumanityTrack,
    NoSkelDeath,
    AlwaysGibKill,
    CanGibKill,
    Ethereal,
}

/// Second-word actor flags (`THING_AF2_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActorFlag2 {
    Restrained,
    Limping,
    IsBeheaded,
    Feeding,
    Thrown,
    Throwing,
}

/// Thing flags combat reads or changes (`THING_FLAG_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThingFlag {
    Remove,
    CameraBlock,
    Targetted,
}

/// What the AI is told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AiNotice {
    /// A strike missed it.
    Attacked { by: Id },
    /// A damage got through.
    Damaged { by: Id, amount: f32 },
    /// It died.
    Killed { by: Id },
    /// Beheaded with the weaker effect: its AI turns on the attacker.
    TurnOn { target: Id },
}

/// A motion request: a body motion key (`nms`, the `motion_id` numbering: `swordslash` 66,
/// `punch` 89, `hurt` 221, …), its alternate entry, and the frame rate it plays at.
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    pub key: u16,
    pub alternate: bool,
    pub fps: f32,
}

impl Motion {
    /// A body motion by its key word at 30 frames per second. Panics on a word that is not a body key: only called
    /// with the fixed words of the combat rules.
    pub fn named(word: &str) -> Motion {
        Motion {
            key: body_key(word).unwrap_or_else(|| panic!("motion key {word}")),
            alternate: false,
            fps: 30.0,
        }
    }
}

/// The key of a body motion word, `None` for a word that is not a body key.
pub fn body_key(word: &str) -> Option<u16> {
    match vtm_formats::nms::motion_id(word.as_bytes()) {
        Some((k, false)) => Some(k),
        _ => None,
    }
}

/// The attack clip of a motion: its frame count and its tags.
#[derive(Clone, Debug, PartialEq)]
pub struct AttackClip {
    /// Frames L of the clip.
    pub frames: f32,
    /// Frames of the tags of type 4 or 5 (the attack frames), in clip order.
    pub attack_tags: Vec<f32>,
    /// Frame of the hold tag (type 16), if any.
    pub hold_tag: Option<f32>,
    /// Frame of the arrow-mesh tag (type 8), if any.
    pub arrow_tag: Option<f32>,
}

/// A thing to create.
#[derive(Clone, Debug, PartialEq)]
pub struct Spawn {
    pub template: String,
    pub position: [f32; 3],
    /// Rows right, forward, up.
    pub rows: [[f32; 3]; 3],
    /// The owner (projectiles, explosions), 0 for none.
    pub owner: Id,
    /// Created in the location and sector of this thing (the shooter, the explosion, …).
    pub near: Id,
    /// Lifetime in ms; a non-zero lifetime replaces the template's timer (id 83), 0 sets none, so the template's
    /// timer applies (§9.1: a thing built from a template with id 83 expires that many ms after it is built and is
    /// removed in the first update whose game time is past that).
    pub lifetime_ms: u32,
    /// Turn the made thing toward this point after creation, before any attachment, as `LookAtPos` does.
    pub look_at: Option<[f32; 3]>,
    /// Attach to this actor's bone after creation (actor, bone index).
    pub attach: Option<(Id, usize)>,
    /// The attachment stores no rotation of its own (the link is the identity: the thing takes its bone's frame
    /// exactly; §9.1 rev 21, the blood spurt).
    pub link_identity: bool,
    /// The link is made with `ATTACH_FLAG_AUTOREMOVE`: the thing is removed with its parent.
    pub link_autoremove: bool,
    /// Give a physics thing a random push (gibs, heads; the push directions draw in the world).
    pub random_push: bool,
    /// A physics projectile gets no velocity (a degenerate aim, `natives thing` §8); otherwise its template
    /// velocity is turned into the pose.
    pub no_velocity: bool,
}

impl Spawn {
    pub fn at(template: &str, position: [f32; 3], rows: [[f32; 3]; 3], near: Id) -> Spawn {
        Spawn {
            template: template.to_string(),
            position,
            rows,
            owner: 0,
            near,
            lifetime_ms: 0,
            look_at: None,
            attach: None,
            link_identity: false,
            link_autoremove: false,
            random_push: false,
            no_velocity: false,
        }
    }
}

/// Something a moving or tracing projectile touches, nearest first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Contact {
    Thing {
        id: Id,
        /// Distance along the segment or ray.
        distance: f32,
        point: [f32; 3],
    },
    Surface {
        distance: f32,
        point: [f32; 3],
        normal: [f32; 3],
        /// Material sound type of the surface (7 without a material).
        material: i32,
    },
}

/// The outcomes of a death that belong to other systems: the body, experience, humanity and the later fade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeathInfo {
    pub victim: Id,
    /// The killer as delivered (`killed` event): the attacking thing, 0 for none.
    pub killer: Id,
    /// The killer resolved to an actor: a projectile's or explosion's owner.
    pub resolved_killer: Id,
    pub amount: f32,
    pub damage_type: DamageType,
}

/// The engine as combat sees it.
pub trait CombatWorld {
    // ---- clock, generator, options ----
    /// Game time in ms.
    fn now_ms(&self) -> u64;
    /// The shared generator's next value 0 … 32767.
    fn next_rand(&self) -> u32;
    /// The console option `combatmessages`.
    fn combat_messages(&self) -> bool {
        false
    }
    /// The console option `freeammo` / `idkfa`.
    fn free_ammo(&self) -> bool {
        false
    }
    /// The no-gore game option.
    fn no_gore(&self) -> bool {
        false
    }

    // ---- things ----
    fn exists(&self, t: Id) -> bool;
    fn category(&self, t: Id) -> Category;
    /// The thing's template name.
    fn template(&self, t: Id) -> String {
        let _ = t;
        String::new()
    }
    fn position(&self, t: Id) -> [f32; 3];
    /// Sets the position directly (placements, `movement` §8).
    fn set_position(&self, t: Id, p: [f32; 3]) {
        let _ = (t, p);
    }
    /// The orientation rows right, forward, up.
    fn rows(&self, t: Id) -> [[f32; 3]; 3];
    /// Sets the orientation rows right, forward, up (an explosion with flag bit 128 takes the world axes, §11.1).
    fn set_rows(&self, t: Id, rows: [[f32; 3]; 3]) {
        let _ = (t, rows);
    }
    /// Turns the thing to face a point (yaw only for actors).
    fn face(&self, t: Id, p: [f32; 3]) {
        let _ = (t, p);
    }
    fn shape(&self, t: Id) -> Shape;
    /// Whether both things are in the same location.
    fn same_location(&self, a: Id, b: Id) -> bool {
        let _ = (a, b);
        true
    }
    /// Whether the thing is in a location.
    fn in_location(&self, t: Id) -> bool {
        let _ = t;
        true
    }
    fn thing_flag(&self, t: Id, f: ThingFlag) -> bool;
    fn set_thing_flag(&self, t: Id, f: ThingFlag, on: bool) {
        let _ = (t, f, on);
    }
    /// The owner of a projectile, explosion, weapon or item (0 for none).
    fn owner(&self, t: Id) -> Id;
    /// The material sound type of a thing (template id 110, §1.2).
    fn material(&self, t: Id) -> i32 {
        let _ = t;
        0
    }
    /// Whether the thing's foley set has an entry for the event.
    fn knows_foley_event(&self, t: Id, e: Event) -> bool;
    /// The arrow mesh (`arrowmeshshape`) of `a`'s wielded weapon model is shown or hidden: a part
    /// visibility the model's draw honours; a newly wielded model shows it.
    fn arrow_mesh(&self, a: Id, shown: bool) {
        let _ = (a, shown);
    }
    /// Plays an event of `source`'s foley set at thing `at` (`natives thing` §13; nothing without a set or an
    /// entry; the entry choice draws from the shared generator). Returns whether a sound was started (false: the set
    /// has no entry for the event, or no sound started).
    fn play_foley(&self, source: Id, e: Event, at: Id) -> bool;
    /// The thing's description for the combat log.
    fn describe(&self, t: Id) -> String {
        let _ = t;
        String::new()
    }
    /// Creates a thing; `None` when the template does not exist or does not make a thing.
    fn spawn(&self, s: &Spawn) -> Option<Id>;
    /// Removes a thing (marks it for removal).
    fn remove(&self, t: Id);
    /// An expired thing: removed as by `Remove` and deleted at once (never listed
    /// with `THING_FLAG_REMOVE`).
    fn remove_expired(&self, t: Id) {
        self.remove(t);
    }
    /// The number of bones of an actor's model (0 without a model).
    fn bone_count(&self, a: Id) -> usize {
        let _ = a;
        0
    }
    /// Whether the thing has a model.
    fn has_model(&self, a: Id) -> bool {
        self.bone_count(a) > 0
    }
    /// A named bone (`Head`, `Neck`).
    fn bone(&self, a: Id, name: &str) -> Option<usize> {
        let _ = (a, name);
        None
    }
    /// The bone nearest to a point.
    fn nearest_bone(&self, a: Id, p: [f32; 3]) -> usize {
        let _ = (a, p);
        0
    }
    /// The world position of a bone.
    fn bone_position(&self, a: Id, bone: usize) -> [f32; 3] {
        let _ = bone;
        self.position(a)
    }
    /// The orientation rows (right, forward, up) a thing attached to a bone takes.
    fn bone_rows(&self, a: Id, bone: usize) -> [[f32; 3]; 3] {
        let _ = bone;
        self.rows(a)
    }
    /// Whether a template exists.
    fn template_exists(&self, name: &str) -> bool {
        let _ = name;
        false
    }

    // ---- actors ----
    fn actor_kind(&self, a: Id) -> ActorKind;
    /// Category `player`.
    fn is_player_character(&self, a: Id) -> bool {
        self.category(a) == Category::Player
    }
    fn actor_flag(&self, a: Id, f: ActorFlag) -> bool;
    fn set_actor_flag(&self, a: Id, f: ActorFlag, on: bool);
    fn actor_flag2(&self, a: Id, f: ActorFlag2) -> bool;
    fn set_actor_flag2(&self, a: Id, f: ActorFlag2, on: bool) {
        let _ = (a, f, on);
    }
    /// Template data of the actor (material, gib class, drop, XP value, skeleton).
    fn actor_data(&self, a: Id) -> ActorCombatData;
    /// A current stat value.
    fn stat(&self, a: Id, s: Stat) -> f32;
    /// The current soak against a damage type.
    fn soak(&self, a: Id, t: DamageType) -> f32;
    /// E_n: the combined value of the actor's effects of a type; E17 and E18 are 1 without effects.
    fn effect_value(&self, a: Id, t: EffectType) -> f32;
    fn health(&self, a: Id) -> f32;
    fn max_health(&self, a: Id) -> f32;
    /// Stores the health (and refreshes the display).
    fn set_health(&self, a: Id, h: f32);
    /// Clan `ACTOR_CLAN_CAPPADOCIAN`.
    fn is_cappadocian(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    /// Starts an effect with a duration in ms (0: the definition's).
    fn start_effect(&self, a: Id, name: &str, m: Magnitude, duration_ms: i32, creator: Id);
    /// Ends every instance of a named effect.
    fn end_effect(&self, a: Id, name: &str);
    /// §12: all effects end except persistent ones, and the effects of others that end when their creator dies.
    fn end_effects_at_death(&self, a: Id);
    /// The AI's frenzy mode (`AIIsFrenzied`), §8.5.
    fn ai_frenzied(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    /// Tells the actor's AI.
    fn tell_ai(&self, a: Id, n: AiNotice) {
        let _ = (a, n);
    }
    /// Stops the actor's speech.
    fn stop_speech(&self, a: Id) {
        let _ = a;
    }

    // ---- scripts ----
    /// `killed(thing, killer, cap)`. The caller reads `THING_AF_DEAD` afterwards (veto).
    fn deliver_killed(&self, victim: Id, killer: Id);
    /// The killing of an actor sets its modified-flag pair before the scripts are told of the death, so the pair stays
    /// when a script refuses the death. The default does nothing.
    fn mark_modified(&self, a: Id) {
        let _ = a;
    }
    /// `hit(owner, target, damage, cap)`.
    fn deliver_hit(&self, owner: Id, target: Id, damage: f32) {
        let _ = (owner, target, damage);
    }

    // ---- actions and motions ----
    /// The time from which the actor may start a new action.
    fn action_time(&self, a: Id) -> u64;
    fn set_action_time(&self, a: Id, ms: u64);
    /// Ends the actor's current (non-combat) action.
    fn cancel_action(&self, a: Id) {
        let _ = a;
    }
    fn stop_walking(&self, a: Id) {
        let _ = a;
    }
    /// Plays a motion; the playing clip's duration in ms, `None` when the motion set lacks it. A variable clip draws
    /// its speed.
    fn play_motion(&self, a: Id, m: &Motion) -> Option<u32>;
    /// Plays a head motion of a player character (`head_impact`, `head_staked`, `head_torpor`).
    fn play_head(&self, a: Id, name: &str) {
        let _ = (a, name);
    }
    /// Hides or freezes the model (skeleton death), hides the head (`nohead`).
    fn hide_model(&self, a: Id) {
        let _ = a;
    }
    fn hide_head(&self, a: Id) {
        let _ = a;
    }
    /// The entry choice of a motion key of the actor's motion set: `None` when the set
    /// lacks it, `Some(true)` when it starts a run of two or more entries (the clip is picked when the motion starts,
    /// and only the picked clip is read, rev 21), `Some(false)` for a single entry.
    fn attack_motion_choice(&self, a: Id, key: u16, alternate: bool) -> Option<bool> {
        self.attack_clip(a, key, alternate).map(|_| false)
    }
    /// The attack clip of a motion key of the actor's motion set, `None` when the set lacks it.
    fn attack_clip(&self, a: Id, key: u16, alternate: bool) -> Option<AttackClip> {
        let _ = (a, key, alternate);
        None
    }
    /// An attack of `a` on the thing `target` started with `flags` (§3.1, whatever asked for it: a script, a click, the
    /// held attack button, the AI): for the controlled character the party is alerted (`ai` §6.3 "party order";
    /// rev 27: every start passes its own flag 2 on as the alert's forced choice).
    fn attack_started(&self, a: Id, target: Id, flags: i32) {
        let _ = (a, target, flags);
    }
    /// The attack of `a` reached its swing on the thing `target` (the attack motion started, §3.3): for the controlled
    /// character the party is alerted against an actor target.
    fn swing_started(&self, a: Id, target: Id) {
        let _ = (a, target);
    }
    /// The clip now playing on the actor's action layer as an attack clip (§3.4 rev 17: the tags are those of the
    /// entry the motion entry choice picked), `None` when the layer is empty or not known.
    fn action_clip(&self, a: Id) -> Option<AttackClip> {
        let _ = a;
        None
    }
    /// Multiplies the playback speed of the clip on the actor's action layer by `factor` (a random start speed of
    /// the entry's options is kept in proportion).
    fn scale_action_speed(&self, a: Id, factor: f32) {
        let _ = (a, factor);
    }
    /// Starts or refreshes the approach run toward a target at the given speed; false when no path exists.
    fn approach(&self, a: Id, target: Id, speed: f32) -> bool {
        let _ = (a, target, speed);
        false
    }
    /// The actor's run speed.
    fn run_speed(&self, a: Id) -> f32 {
        let _ = a;
        0.0
    }

    /// Whether the thing is moving (walking or flying), for the melee reach of §3.2.
    fn is_moving(&self, t: Id) -> bool {
        let _ = t;
        false
    }
    /// The next attack of the player's input when a swing's reload has run out: the
    /// aim, mode and flags of the attack the held attack button asks for, `None` when no attack button is held (or
    /// the actor is not the controlled character, or the continuous-attack option is off, or the thing under the
    /// cursor cannot be attacked).
    fn held_attack(&self, a: Id) -> Option<(super::system::Aim, i32, i32)> {
        let _ = a;
        None
    }
    /// Restoring a temporary weapon, asked at the attack frame of a consumed mode (bit 0x20) right after
    /// its shot or strike and before the unit is used up, and at the end of a swing or the cancel of an attack
    /// whose current weapon then has a consumed mode: when a temporary weapon is in the hand, the remembered
    /// weapon goes back in the hand while it is still a weapon thing and the remembered armour back on while it is
    /// still an armour thing (a remembered "none" re-equips nothing), both memories are cleared and the fist shapes
    /// hidden unless the fist model is on. Nothing without a temporary weapon. `weapon` is the consumed weapon.
    fn restore_after_consumed(&self, a: Id, weapon: Id) {
        let _ = (a, weapon);
    }
    /// Starts a grab-throw when it can start: both actors have motion sets with the thrower and victim
    /// motions, neither is dead, the victim is not being removed. Returns whether it started.
    fn grab_throw(&self, thrower: Id, victim: Id, g: super::data::GrabThrow) -> bool {
        let _ = (thrower, victim, g);
        false
    }
    /// The thrower's busy time of a grab-throw that [`CombatWorld::grab_throw`] started: its
    /// throw clip's length at 30 frames per second, in ms (0 by default: no throw runs in a world without one).
    fn throw_busy_ms(&self, thrower: Id) -> u64 {
        let _ = thrower;
        0
    }

    // ---- weapons, items ----
    /// The wielded weapon thing, 0 for none.
    fn weapon(&self, a: Id) -> Id;
    fn weapon_data(&self, w: Id) -> Option<WeaponData>;
    fn projectile_data(&self, p: Id) -> Option<ProjectileData>;
    /// Worn armour and shield, 0 for none.
    fn worn_armour(&self, a: Id) -> Id {
        let _ = a;
        0
    }
    fn shield(&self, a: Id) -> Id {
        let _ = a;
        0
    }
    /// A container takes damage (items spec: it breaks at zero).
    fn container_damage(&self, c: Id, amount: f32) {
        let _ = (c, amount);
    }
    /// One unit of a consumed weapon is used up.
    fn use_up_unit(&self, a: Id, w: Id) {
        let _ = (a, w);
    }
    /// A staking weapon was used: the stake leaves the attacker's inventory and is destroyed, the attacker
    /// takes up its default weapon again (a weapon override ends).
    fn stake_used(&self, a: Id, w: Id) {
        let _ = (a, w);
    }
    /// The smallest carried stack of ammunition items of a type (item type 9, template id 24 = the type, not in the
    /// stash grid; ties: the first in the inventory list) and its count.
    fn ammo_stack(&self, a: Id, ammo_type: u32) -> Option<(Id, i32)> {
        let _ = (a, ammo_type);
        None
    }
    /// The stack a reload used whole leaves the owner's inventory and is destroyed.
    fn ammo_used(&self, a: Id, stack: Id) {
        let _ = a;
        self.remove(stack);
    }

    /// The muzzle M of a shot: the weapon's fire position placed by the pose of the attacker's `Weapon`
    /// attachment bone and the attacker's matrix; without a model, the attacker's position.
    fn muzzle(&self, a: Id, weapon: Id, fire_position: [f32; 3]) -> [f32; 3] {
        let _ = (weapon, fire_position);
        self.position(a)
    }
    /// Turns an aim pose by Euler angles (x, y, z) in degrees the way a physics thing's per-frame rotation turns it.
    fn turn_rows(&self, rows: [[f32; 3]; 3], euler: [f32; 3]) -> [[f32; 3]; 3] {
        let _ = euler;
        rows
    }

    // ---- projectiles ----
    /// The things and surfaces a segment touches, nearest first.
    fn sweep(&self, p: Id, from: [f32; 3], to: [f32; 3]) -> Vec<Contact> {
        let _ = (p, from, to);
        Vec::new()
    }
    /// The physics move of one frame without its hit tests: the new position after gravity.
    fn physics_target(&self, p: Id, dt: f32) -> [f32; 3] {
        let _ = dt;
        self.position(p)
    }
    /// Moves a physics thing to the end of its step (velocity already applied by [`Self::physics_target`]).
    fn physics_advance(&self, p: Id, to: [f32; 3]) {
        self.set_position(p, to);
    }
    /// The default physics reaction of a surface hit: reflection, damping, freezing, bounce foley.
    fn bounce(&self, p: Id, c: &Contact) {
        let _ = (p, c);
    }
    /// Whether a position lies in a sector.
    fn in_sector(&self, p: [f32; 3]) -> bool {
        let _ = p;
        true
    }
    /// Puts a decal.
    fn decal(
        &self,
        material: &str,
        point: [f32; 3],
        normal: [f32; 3],
        size: f32,
        rotation: f32,
        ms: u32,
    ) {
        let _ = (material, point, normal, size, rotation, ms);
    }

    // ---- explosions ----
    /// The things whose shapes may meet a sphere of a radius about a point (candidates of §11.3; combat applies the
    /// shape test), in the order the area damage of explosion `e` visits them (rev 27, Q2009): sector by sector,
    /// breadth first from the explosion's sector through the portals whose plane lies in front of the centre closer
    /// than the radius, and within a sector the thing that entered it last first.
    fn things_near(&self, e: Id, centre: [f32; 3], radius: f32) -> Vec<Id> {
        let _ = (e, centre, radius);
        Vec::new()
    }
    /// Whether a ray from `from` to `to` reaches thing `t`: false when a level surface or a thing with
    /// `THING_FLAG_CAMERABLOCK` comes before it.
    fn line_clear(&self, from: [f32; 3], to: [f32; 3], t: Id) -> bool {
        let _ = (from, to, t);
        true
    }
    /// Whether actor `a` counts actor `b` as a friend (`m6-s-ai`), for blast flag 2.
    fn is_friend(&self, a: Id, b: Id) -> bool {
        let _ = (a, b);
        false
    }
    /// The data and script commands of an explosion thing just created (§11.1; the script is read when an explosion
    /// first needs it, `explosions` §1), `None` for a thing that is not an explosion or has no script.
    fn explosion_setup(
        &self,
        e: Id,
    ) -> Option<(
        super::data::ExplosionData,
        Vec<vtm_formats::ent::explosions::Command>,
    )> {
        let _ = e;
        None
    }
    /// The light and model commands of an explosion (`DYNAON`, `DYNAOFF`, `DYNAINTENSITY`, `DYNACOLOR`,
    /// `MODELALPHA`, `MODELSCALE`; render specs), and `NOP`, `GAUSS`, `SETDAMAGE` (stored by combat).
    fn explosion_command(&self, e: Id, c: &vtm_formats::ent::explosions::Command) {
        let _ = (e, c);
    }

    // ---- network game ----
    /// A network game's client: combat is the host's; a swing's tags strike and
    /// shoot nothing, no damage is taken but the host's (`0x0d`), no grab-and-throw chance is drawn. False in single
    /// player and on the host.
    fn remote(&self) -> bool {
        false
    }
    /// A network game's host: a damage taken that did not kill, after soak and modifiers.
    /// Nothing in single player.
    fn net_damaged(&self, victim: Id, attacker: Id, amount: f32, t: DamageType, kind: HitKind) {
        let _ = (victim, attacker, amount, t, kind);
    }
    /// A network game's host: a swing starts (`grab` true: it became a grab-and-throw).
    /// `point` is the swing's point (the target's place for a thing target), `mode` the weapon's current mode.
    #[allow(clippy::too_many_arguments)]
    fn net_swing(&self, a: Id, target: Id, weapon: Id, point: [f32; 3], mode: usize, grab: bool) {
        let _ = (a, target, weapon, point, mode, grab);
    }
    /// A network game's host: a ranged shot made projectile `p` from muzzle `m` towards
    /// `aim`, turned by the spread angles (degrees: a_x, 0, a_z; zero without a spread).
    #[allow(clippy::too_many_arguments)]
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
        let _ = (a, weapon, p, m, aim, angles, mode);
    }
    /// A network game's host: a death, after its own death steps.
    fn net_died(&self, victim: Id, killer: Id, amount: f32, t: DamageType, kind: HitKind) {
        let _ = (victim, killer, amount, t, kind);
    }

    // ---- death and log ----
    /// The outcomes of §12 that belong to other systems: drop or treasure, experience, humanity, the later fade and
    /// removal, a player character's death message, UI sound and party change.
    fn death_outcomes(&self, d: &DeathInfo) {
        let _ = d;
    }
    /// §12 "Later" (rev 26, Q1454): a non-player actor's fade (from 30 000 ms after the death) and, unless its brain
    /// keeps the body (a pedestrian walker or a guard-style AI class), its removal 35 000 ms after the death (the
    /// actor's expiry). Called after the AI notice, before the player's death line.
    fn body_later(&self, victim: Id) {
        let _ = victim;
    }
    /// The death of a thing of the player kind: the log line `RPG_DIEDV` / `RPG_DIED` in
    /// red with the UI sound event `STMESSAGE1`; nothing for other kinds. Called after the AI notice of every death.
    fn death_line(&self, victim: Id) {
        let _ = victim;
    }
    /// §12 "Humanity": the killer loses `amount` base humanity with the messages of `natives actor` §4.3 (the
    /// last outcome of a death).
    fn lose_humanity(&self, killer: Id, amount: f32) {
        let _ = (killer, amount);
    }
    /// A message-log line.
    fn log_line(&self, text: &str) {
        let _ = text;
    }
    /// The `game.nls` text of a key.
    fn text(&self, key: &str) -> String {
        key.to_string()
    }
}
