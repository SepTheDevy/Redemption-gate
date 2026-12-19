//! What the AI needs from the rest of the engine: the [`AiWorld`] trait.
//!
//! The engine integration (m6-int-scn) implements it on the running world; the tests implement it with fakes. Every
//! method takes `&self` (an order may re-enter the AI through a notification, so the AI keeps no borrow of its own
//! state across a call). Thing ids are the script ids ([`Id`], 0 = none).
//!
//! The shared random generator is part of the world ([`AiWorld::next_rand`]): the AI draws from the one C-library
//! generator in the order its rules state; barks draw their foley entry inside the world.

use vtm_script::bridge::Guid;

use crate::rpg::combat::types::ActorKind;
use crate::rpg::combat::world::Shape;

/// A thing id (0 = none).
pub type Id = Guid;

/// The speed of a walk order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    Walk,
    Run,
    /// The 300-unit rule of `movement` §3.1 (walk within 300 units of the destination, run farther).
    ByDistance,
}

/// A walkable polygon of the level (sector, surface): the goal polygon an AI walk order brings (`movement` §3.1
/// rev 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Floor {
    pub sector: u32,
    pub surface: u32,
}

/// Actor flags the AI reads or changes (`THING_AF_*`, `THING_AF2_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AiFlag {
    Dead,
    AiPaused,
    /// `THING_AF2_CONVERSATION`.
    Conversation,
    /// `THING_AF2_RESTRAINED`.
    Restrained,
    TalkTo,
    Neutral,
    StartHidden,
    Party,
    AiNoReturnHome,
    Summoned,
    /// `THING_AF2_FEEDING`: the actor feeds.
    Feeding,
}

/// What an actor's current action is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ActionKind {
    #[default]
    None,
    /// Approaching to attack, swinging, or a further attack action.
    Attack,
    /// Feeding.
    Feed,
    /// Approaching to feed.
    ApproachFeed,
    /// Casting a discipline (a scroll's cast too), from the request to the end of the cast motion.
    Cast,
    /// Any other action.
    Other,
}

/// The current action of an actor and the thing it is directed at (0 for none).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Action {
    pub kind: ActionKind,
    pub target: Id,
}

/// The stats of §7.1 an actor's thresholds use.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pools {
    pub blood: f32,
    pub bloodpool: f32,
    pub mana: f32,
    pub manapool: f32,
}

/// The inputs of the power rating.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PowerParts {
    pub soak_normal: f32,
    pub soak_lethal: f32,
    pub strength: f32,
    pub dexterity: f32,
    pub stamina: f32,
    pub max_health: f32,
    /// With a weapon: the damage and the accuracy of its current attack mode.
    pub weapon: Option<(f32, f32)>,
    /// The generation (vampires add (14 − g) × 50 for g ≤ 13).
    pub generation: i32,
    /// The level of each discipline instance.
    pub discipline_levels: Vec<i32>,
}

/// An AI type of a discipline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscGroup {
    Heal,
    Buff,
    Summon,
    Hide,
    Sense,
    Feed,
    /// Every type ≥ 10 (damage 10, mind 11, frenzy 12).
    Damage,
    /// Any other type: never chosen by the AI.
    Other,
}

impl DiscGroup {
    /// The group of a `game.ndd` `type` value.
    pub fn of_type(t: i32) -> DiscGroup {
        match t {
            1 => DiscGroup::Heal,
            2 => DiscGroup::Buff,
            3 => DiscGroup::Summon,
            4 => DiscGroup::Hide,
            5 => DiscGroup::Sense,
            6 => DiscGroup::Feed,
            t if t >= 10 => DiscGroup::Damage,
            _ => DiscGroup::Other,
        }
    }
}

/// A discipline instance of an actor as the AI's choice sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct DiscInfo {
    pub name: String,
    /// The `game.ndd` `type`.
    pub ai_type: i32,
    pub level: i32,
    /// The cost of its level (before the factor of effect type 31).
    pub cost: f32,
    pub min_dist: f32,
    pub max_dist: f32,
    /// The quick slot 0..5 of a player character, `None` without one.
    pub quick_slot: Option<i32>,
    /// The `game.ndd` flags (0x10000 aggression, 0x20 counts as an attack).
    pub flags: u32,
}

/// An inventory item as the AI's choice sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemInfo {
    pub id: Id,
    /// An effect of type 9 or 10.
    pub heals: bool,
    /// An effect of type 1, 2 or 3 on blood (on mana for a human owner).
    pub restores_blood: bool,
    /// In the belt of a player character.
    pub belt: bool,
}

/// The engine as the AI sees it.
pub trait AiWorld {
    // ---- clock, generator, master flags ----
    /// Game time in ms.
    fn now_ms(&self) -> u64;
    /// The shared generator's next value 0 … 32767.
    fn next_rand(&self) -> u32;
    /// The AI master flag word.
    fn main_flags(&self) -> u32;

    // ---- things ----
    /// Whether the thing exists (not removed).
    fn exists(&self, t: Id) -> bool;
    /// An actor or a player.
    fn is_actor(&self, t: Id) -> bool;
    /// Category `player`.
    fn is_player_character(&self, t: Id) -> bool;
    /// Both things are in the same world.
    fn same_world(&self, a: Id, b: Id) -> bool {
        let _ = (a, b);
        true
    }
    /// The actor's world is the running world.
    fn in_running_world(&self, a: Id) -> bool {
        let _ = a;
        true
    }
    /// The thing is in a sector.
    fn has_sector(&self, t: Id) -> bool {
        let _ = t;
        true
    }
    fn position(&self, t: Id) -> [f32; 3];
    fn shape(&self, t: Id) -> Shape;
    /// The yaw in degrees.
    fn yaw(&self, t: Id) -> f32 {
        let _ = t;
        0.0
    }
    fn set_yaw(&self, t: Id, yaw: f32) {
        let _ = (t, yaw);
    }
    /// The position and the reported angles of the pose the actor had when it was brought alive:
    /// for a thing restored from a save, the restored pose of that moment, not the restored position.
    fn birth_pose(&self, t: Id) -> ([f32; 3], [f32; 3]) {
        (self.position(t), self.angles(t))
    }
    /// The reported angles (pitch, roll, yaw) of the thing's rotation.
    fn angles(&self, t: Id) -> [f32; 3] {
        [0.0, 0.0, self.yaw(t)]
    }
    /// Sets the thing's rotation to the `camera` §1.2 composition of the angles (pitch, roll, yaw), its position
    /// unchanged: the facing restore of `ai` §4.6 rev 10 (R_rt, `load` §8.3).
    fn set_rotation_of_angles(&self, t: Id, angles: [f32; 3]) {
        self.set_yaw(t, angles[2]);
    }
    /// Turns the actor to face a point.
    fn face(&self, a: Id, p: [f32; 3]) {
        let _ = (a, p);
    }
    /// The AI's sphere query, every "things within R" of the AI: the actors and players (dead
    /// ones included) linked to a sector that the walk from `of`'s own sector collects (the sector as `of` records
    /// it, no containment test; portal targets with the centre on the sector's side of the portal plane at
    /// 0 ≤ d < R, [`super::sight::SightLevel::sphere_sectors`]) whose collision shape meets the sphere of `radius`
    /// around `centre` ([`super::sight::sphere_meets`]); shape 0 and `THING_FLAG_DISABLECOLLIDE` things are never
    /// found; at most 256 are kept (a nearer one replaces the farthest kept).
    fn actors_within(&self, of: Id, centre: [f32; 3], radius: f32) -> Vec<Id>;
    /// The sphere query of §5.6 that finds actors only (no players): the alert pick of §11.5. The default filters
    /// [`Self::actors_within`]; an engine whose query applies the type filter before the 256 limit overrides it.
    fn actors_only_within(&self, of: Id, centre: [f32; 3], radius: f32) -> Vec<Id> {
        self.actors_within(of, centre, radius)
            .into_iter()
            .filter(|&x| !self.is_player_character(x))
            .collect()
    }
    /// The line from `from` to `to` meets no level surface whose group has neither flag 0x2000 nor 0x4000 and no
    /// thing with `THING_FLAG_VISBLOCK`.
    fn line_of_sight(&self, from: [f32; 3], to: [f32; 3]) -> bool;
    /// The straight line between two points is free for a flyer.
    fn line_free(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        self.line_of_sight(from, to)
    }
    /// The height of the walkable polygon below `p` within `depth` (measured down from p), if any.
    fn floor_below(&self, p: [f32; 3], depth: f32) -> Option<f32>;
    /// The floor of a chase point: the walkable polygon the standing-polygon ray of `movement` §9.2
    /// finds for `p` with the shape and sector of `t`, as if `t` stood there (a vertical ray from 50 units above `p`,
    /// 140 long, plus the radius for a sphere, minus the box bottom for a box; the ray start's sector looked for from
    /// `t`'s sector first; no current standing polygon preferred); `None` when it finds none or `t` is in no sector.
    /// The point keeps its height. The default asks [`Self::floor_below`] along that ray.
    fn floor_as(&self, t: Id, p: [f32; 3]) -> Option<Floor> {
        let _ = t;
        self.floor_below([p[0], p[1], p[2] + 50.0], 140.0)
            .map(|_| Floor::default())
    }
    /// The destination search of an AI order: the §6.1 search from `a`'s standing
    /// polygon and sector for `p`, whose last step accepts a polygon up to 128 + `extra` below `p` (the walk home: 20;
    /// the dazed and afraid steps: 100). The default asks [`Self::floor_below`] within `extra`.
    fn destination_floor(&self, a: Id, p: [f32; 3], extra: f32) -> Option<Floor> {
        let _ = a;
        self.floor_below(p, extra).map(|_| Floor::default())
    }
    /// The polygon of a point by the `movement` §6.1 rule in the point's own sector, with no standing polygon.
    /// The default: a floor everywhere.
    fn point_floor(&self, p: [f32; 3]) -> Option<Floor> {
        let _ = p;
        Some(Floor::default())
    }
    /// The height of polygon `f`'s plane at `p`'s (x, y).
    /// The default asks [`Self::floor_below`].
    fn floor_height(&self, f: Floor, p: [f32; 3]) -> Option<f32> {
        let _ = f;
        self.floor_below(p, f32::INFINITY)
    }
    /// The stored standing polygon of `t` as it is (`movement` rev 28 §9.2 "Stored, not looked up", V81: the
    /// pursuit and the follows without a floor read it so, also after a script's `SetPosition`), `None` without one.
    /// The default: [`Self::standing_floor`].
    fn stored_floor(&self, t: Id) -> Option<Floor> {
        self.standing_floor(t)
    }
    /// The standing polygon of `t` brought up to date by the rule of `movement` §9.2 (§4.3 rev 15: the chase's
    /// order to the target's own position), `None` without one. The default: a floor everywhere.
    fn standing_floor(&self, t: Id) -> Option<Floor> {
        let _ = t;
        Some(Floor::default())
    }
    /// The point beside the controlled character `c` that member `a` walks to after a damage without attacker.
    /// The default: `c`'s position.
    fn point_beside(&self, a: Id, c: Id) -> [f32; 3] {
        let _ = a;
        self.position(c)
    }
    fn improved_movement(&self) -> bool {
        false
    }

    /// Whether actor `a` standing at `p` would overlap another thing.
    fn overlaps(&self, a: Id, p: [f32; 3]) -> bool {
        let _ = (a, p);
        false
    }

    // ---- actor state ----
    fn flag(&self, a: Id, f: AiFlag) -> bool;
    fn set_flag(&self, a: Id, f: AiFlag, on: bool) {
        let _ = (a, f, on);
    }
    fn team(&self, a: Id) -> i32;
    fn actor_kind(&self, a: Id) -> ActorKind;
    fn health(&self, a: Id) -> f32;
    fn max_health(&self, a: Id) -> f32;
    fn pools(&self, a: Id) -> Pools {
        let _ = a;
        Pools::default()
    }
    /// The combined value of the actor's effects of a type, 0 without such effects.
    fn effect_value(&self, a: Id, effect_type: i32) -> f32;
    /// Whether the actor has an active effect of the type.
    fn has_effect(&self, a: Id, effect_type: i32) -> bool {
        self.effect_value(a, effect_type) != 0.0
    }
    /// The actor feeding on `t`, 0 when none.
    fn feeder_of(&self, t: Id) -> Id {
        let _ = t;
        0
    }
    /// Starts a named effect (`ef_wanted`, §4.2) with a duration and value, created by `creator`.
    fn start_effect(&self, a: Id, name: &str, duration_ms: u32, value: f32, creator: Id) {
        let _ = (a, name, duration_ms, value, creator);
    }
    /// Ends the actor's effects of a type.
    fn end_effects(&self, a: Id, effect_type: i32) {
        let _ = (a, effect_type);
    }
    fn power_parts(&self, a: Id) -> PowerParts {
        PowerParts {
            max_health: self.max_health(a),
            ..PowerParts::default()
        }
    }

    // ---- party ----
    /// The controlled character (0 for none).
    fn controlled(&self) -> Id;
    /// The party's members in slot order (the controlled character included).
    fn party(&self) -> Vec<Id> {
        Vec::new()
    }
    /// The member's party-active (follow) flag.
    fn party_active(&self, a: Id) -> bool {
        let _ = a;
        true
    }
    /// The member's stance.
    fn stance(&self, a: Id) -> super::consts::Stance {
        let _ = a;
        super::consts::Stance::Neutral
    }

    // ---- actions ----
    /// An action or a recoil of the actor runs; it cannot start another one now.
    fn busy(&self, a: Id) -> bool;
    /// The actor's busy time (its next-action time, §4.3 "Busy" rev 25): the busy outcome of the enemy decision sets
    /// the next decision to it. 0 when none is known.
    fn busy_time(&self, a: Id) -> u64 {
        let _ = a;
        0
    }
    /// The actor walks (or flies).
    fn walking(&self, a: Id) -> bool;
    fn action(&self, a: Id) -> Action {
        let _ = a;
        Action::default()
    }
    /// The actor wields a weapon.
    fn has_weapon(&self, a: Id) -> bool;
    /// The target lies within the reach of the current attack mode of the actor's weapon (combat spec); for a ranged
    /// mode its range.
    fn in_reach(&self, a: Id, target: Id) -> bool;
    /// The current attack mode of the actor's weapon is ranged.
    fn ranged_weapon(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    /// The sideways-move test of §11.2 (rev 8): the current mode of the actor's weapon is a ranged mode, the target
    /// lies within the mode's largest distance (the reach test of `combat` §3.2 with ρ = that distance) and the
    /// line of fire to the target is not clear.
    fn out_of_line_of_fire(&self, a: Id, target: Id) -> bool {
        let _ = (a, target);
        false
    }
    /// The actor's ranged weapon is out of ammunition and cannot be reloaded.
    fn out_of_ammo(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    /// A player character switches to another weapon that is not out of ammunition; whether it did.
    fn switch_to_loaded_weapon(&self, a: Id) -> bool {
        let _ = a;
        false
    }

    // ---- orders ----
    /// A walk order to a point; whether it started.
    fn walk_to(&self, a: Id, p: [f32; 3], pace: Pace) -> bool;
    /// A walk order that brings its goal polygon: the chase
    /// and the pursuit's walk to its target (§4.4, the only AI order without the occupied-destination test of
    /// `movement` §4.4: `occupied_test` false). A refused order changes nothing. Whether it started. The default
    /// is [`Self::walk_to`].
    fn walk_on(&self, a: Id, p: [f32; 3], goal: Floor, pace: Pace, occupied_test: bool) -> bool {
        let _ = (goal, occupied_test);
        self.walk_to(a, p, pace)
    }
    /// [`Self::walk_on`] to a thing's own position (`movement` rev 28 §3.1, V81: the pursuit's target; the chase's
    /// target and the follows' leader when their point has no floor): the order's border push works on that position,
    /// so a push that moves the point moves the thing `t` (no sector or standing polygon update). The default walks to
    /// `t`'s position.
    fn walk_on_thing(&self, a: Id, t: Id, goal: Floor, pace: Pace, occupied_test: bool) -> bool {
        self.walk_on(a, self.position(t), goal, pace, occupied_test)
    }
    /// [`Self::walk_on`] to a stored point of the walker's own (`movement` rev 28 §3.1: the walk home is given the
    /// home position itself): whether it started and the pushed point when the border push moved it, which the caller
    /// stores. The default pushes nothing.
    fn walk_on_stored(
        &self,
        a: Id,
        p: [f32; 3],
        goal: Floor,
        pace: Pace,
        occupied_test: bool,
    ) -> (bool, Option<[f32; 3]>) {
        (self.walk_on(a, p, goal, pace, occupied_test), None)
    }
    /// A straight flight at the run speed, ignoring the path graph (§10.2; `movement` §3.1 rev 11: no walk order,
    /// the point's polygon, no occupied test, no path search, no border push).
    fn fly_to(&self, a: Id, p: [f32; 3]) -> bool {
        self.walk_to(a, p, Pace::Run)
    }
    /// Stops walking.
    fn stop(&self, a: Id);
    /// Cancels the current action.
    fn cancel_action(&self, a: Id) {
        let _ = a;
    }
    /// Starts an attack on the target with the weapon's first (or, with `alt`, second) attack mode; whether it
    /// started.
    fn attack(&self, a: Id, target: Id, alt: bool) -> bool;
    /// Casts a discipline at a target (0: none); whether the cast started.
    fn cast(&self, a: Id, discipline: &str, target: Id) -> bool {
        let _ = (a, discipline, target);
        false
    }
    /// Starts to feed on a victim; whether it started.
    fn feed(&self, a: Id, victim: Id) -> bool {
        let _ = (a, victim);
        false
    }
    /// Uses an inventory item; whether it was used.
    fn use_item(&self, a: Id, item: Id) -> bool {
        let _ = (a, item);
        false
    }
    /// Plays the idle motion of the actor's weapon; its length in ms.
    fn play_idle(&self, a: Id) -> Option<u32>;
    /// Requests the actor's standard motion on the base layer, as at the wake-up of its brain:
    /// a base clip that already is the chosen clip runs on, another one is replaced from frame 0
    /// (with the speed draw of a `variable` clip). `enemy`: the brain is in `AI_MODE_ENEMY`, so the weapon type
    /// counts in the choice.
    fn request_standard(&self, a: Id, enemy: bool) {
        let _ = (a, enemy);
    }
    /// Plays `MOTION_AWAKEN`; its length in ms.
    fn play_awaken(&self, a: Id) -> Option<u32> {
        let _ = a;
        None
    }
    /// Plays an actor foley word on the actor (a bark; silent without an entry).
    fn bark(&self, a: Id, word: &str);
    /// The actor may not act until this time.
    fn hold(&self, a: Id, until_ms: u64) {
        let _ = (a, until_ms);
    }
    /// The scripts receive `awaken(actor, cause, cap)`.
    fn awaken(&self, a: Id, cause: Id) {
        let _ = (a, cause);
    }
    /// Control (viewer, interface, camera) passes to the actor (possession, §8.5).
    fn give_control(&self, to: Id) {
        let _ = to;
    }
    /// The disciplines of the actor in its discipline order (rev 12): the most recently learned first (for an
    /// AI actor the reverse of its class's lines, i.e. quick slots 0, 1, 2, …).
    fn disciplines(&self, a: Id) -> Vec<DiscInfo> {
        let _ = a;
        Vec::new()
    }
    /// The inventory items of the actor.
    fn items(&self, a: Id) -> Vec<ItemInfo> {
        let _ = a;
        Vec::new()
    }
    /// The actor learns a discipline at a level; a quick slot when given.
    fn learn_discipline(&self, a: Id, name: &str, level: i32, slot: Option<i32>) {
        let _ = (a, name, level, slot);
    }
    /// The brain numbers a non-player actor's quick slots: in its list order (the most recently
    /// learned first) the first six instances whose level is not −1 get slots 0 … 5, the one with slot 0 becomes the
    /// selected discipline, every other instance keeps its slot.
    fn number_quick_slots(&self, a: Id) {
        let _ = a;
    }
    /// A pet with `THING_AF_SUMMONED` fades out over the time and expires after it.
    fn fade_out(&self, a: Id, ms: u32) {
        let _ = (a, ms);
    }
    /// A message-log line of actor `a` (`RPG_OUTOFAMMO`, §11.2, `hud` §15.3: `%A` = its name).
    fn log_line(&self, a: Id, key: &str) {
        let _ = (a, key);
    }
}
