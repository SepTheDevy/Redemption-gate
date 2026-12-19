//! What the disciplines system needs from the rest of the engine: the [`DisciplineWorld`] trait.
//!
//! The engine integration (m6-int-scn) implements it on the running world; the tests implement it with fakes. Every
//! method takes `&self`: a call may re-enter this system (a damage starts a frenzy effect, a script starts effects),
//! so the system never holds its own state borrowed across a world call. Thing ids are the script ids ([`Id`],
//! 0 = none).
//!
//! The world owns the stored stat, soak and health values (with the limits of `natives actor` §4.2), the AI, the
//! animation, sounds, scripts and combat; this system owns effects, discipline instances, casts, frenzy and feeding.

use vtm_script::natives::actor::CastTarget;

use crate::rpg::combat::types::ActorKind;
pub use crate::rpg::combat::world::Id;

/// Actor and thing flags the system reads or changes (`THING_AF_*`, `THING_AF2_*`, `THING_FLAG_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Flag {
    Dead,
    Staked,
    NoDisc,
    NoShapeDisc,
    NoBleed,
    NoFeed,
    Ethereal,
    TalkTo,
    Pickup,
    Neutral,
    FastDrinker,
    Restrained,
    Limping,
    IsBeheaded,
    ScrollCast,
    PermaFrenzy,
    Feeding,
    /// `THING_FLAG_TARGETTED` (a thing flag).
    Targetted,
    /// `THING_AF_HUMANITYTRACK`, `THING_AF_HUMANITYLOSS` (the end bark of a feed's kill, §8.4 rev 12).
    HumanityTrack,
    HumanityLoss,
}

/// Why an effect ended (`effectended` reason, contract §9); the script receives 2 for every cause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    /// `RemoveActorEffect` (reason 2, `natives actor` §6.4).
    Removed,
    /// Expiry, or the end of a one-shot effect.
    Expired,
    /// The actor died, was revived or removed ("end all effects").
    EndAll,
    /// Its creator died (definition flag 0x10).
    CreatorDied,
    /// Ended by a negator definition.
    Negated,
}

/// A feeding stage of `actorfeed` (`ACTORFEED_STATUS_*`, contract §9); the world maps it to the Codex value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedStage {
    Start,
    InProgress,
    Stopped,
    StopKilled,
}

/// The motions of feeding and frenzy; the world picks the motion of the actor's set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedMotion {
    /// Feeder and victim start a normal feed.
    Feed,
    /// Feeder and victim start a gentle (wrist) feed.
    FeedWrist,
    /// The feeder recoils from a resisted feed (`chrisfeedfail` for Christof).
    Recoil,
    /// Both recover after a normal stop.
    Release,
    /// Both recover after a gentle stop.
    ReleaseWrist,
    /// The feeder kills the victim (`feedervd` / `victimvd`).
    Kill,
    /// The start clip of a normal feed has ended (its clip-end event, tag type 19), and again at each end:
    /// `feeding` / `draining`.
    Feeding,
    /// The same for a gentle feed: `feedingwrist` / `drainingwrist`.
    FeedingWrist,
    /// The frenzy motion.
    Frenzy,
}

/// The barks and foley events of this system; the world plays them when the actor can bark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bark {
    /// `vox_lowblood`.
    LowBlood,
    /// `vox_nearfrenzy`.
    NearFrenzy,
    /// The frenzy foley when entering.
    FrenzyStart,
    /// The end-of-frenzy foley.
    FrenzyEnd,
    /// The "no blood" event of a refused cast.
    NoBlood,
    /// The feeder's "full" bark.
    Full,
    /// The feeder's foley event `kiss` at the start of a feed.
    Kiss,
    /// The feeder's event `suck`, 10 % at a drain.
    Suck,
    /// The victim's event `bloodpointdrain`, 10 % at a drain.
    BloodPointDrain,
    /// A gentle feed: the victim's `vox_partyfeedok` at the start, `vox_partyfeedno` when it refuses at the start,
    /// `vox_partyfeedstop` at the end by the limit.
    PartyFeedOk,
    PartyFeedNo,
    PartyFeedStop,
    /// The feeder's `detach` foley at a stop or kill.
    Detach,
    /// The feeder's end barks: `vox_endfeed` after a gentle feed, `vox_endfeedwrist` after a normal
    /// one, `vox_endfeedkill` at a kill, `vox_endfeedkillinnocent` at a kill by a `THING_AF_HUMANITYTRACK` feeder of
    /// a `THING_AF_HUMANITYLOSS` victim.
    EndFeed,
    EndFeedWrist,
    EndFeedKill,
    EndFeedKillInnocent,
    /// The feeder's `vox_feedchase` at the start of a running approach, chance 0.2.
    FeedChase,
}

impl Bark {
    /// The foley event name of the barks this spec names; `None` for the others, whose events the
    /// world picks.
    pub fn event(self) -> Option<&'static str> {
        Some(match self {
            Bark::LowBlood => "vox_lowblood",
            Bark::NearFrenzy => "vox_nearfrenzy",
            Bark::Kiss => "kiss",
            Bark::Suck => "suck",
            Bark::BloodPointDrain => "bloodpointdrain",
            Bark::PartyFeedOk => "vox_partyfeedok",
            Bark::PartyFeedNo => "vox_partyfeedno",
            Bark::PartyFeedStop => "vox_partyfeedstop",
            Bark::Detach => "detach",
            Bark::EndFeed => "vox_endfeed",
            Bark::EndFeedWrist => "vox_endfeedwrist",
            Bark::EndFeedKill => "vox_endfeedkill",
            Bark::EndFeedKillInnocent => "vox_endfeedkillinnocent",
            Bark::FeedChase => "vox_feedchase",
            _ => return None,
        })
    }
}

/// The cast motion that started: its whole length and the time of its cast point (the motion's cast tag,
/// `animation` §10 type 6), both in ms from the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastMotion {
    pub duration_ms: u64,
    pub cast_point_ms: u64,
}

/// The engine as the disciplines system sees it.
pub trait DisciplineWorld {
    // ---- clock and engine generator ----
    /// Game time in ms.
    fn now_ms(&self) -> u64;
    /// The engine generator's next value 0 … 32767.
    fn next_rand(&self) -> u32;
    /// The console switches "ignore requirements" and "free casting".
    fn ignore_requirements(&self) -> bool {
        false
    }
    fn free_casting(&self) -> bool {
        false
    }
    /// A scroll cast's cast point: use up one of the scroll item the caster holds; false when it is gone (no
    /// longer the caster's), which cancels the cast.
    fn use_up_scroll(&self, a: Id, item: Id) -> bool {
        let _ = (a, item);
        true
    }

    // ---- things ----
    fn exists(&self, t: Id) -> bool;
    /// An actor or a player.
    fn is_actor(&self, t: Id) -> bool;
    /// Category player (a player character).
    fn is_player_character(&self, a: Id) -> bool;
    /// An item, weapon or armour thing.
    fn is_inventory_thing(&self, t: Id) -> bool {
        let _ = t;
        false
    }
    /// The controlled character.
    fn is_controlled(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    fn position(&self, t: Id) -> [f32; 3];
    /// Orientation rows right, forward, up.
    fn rows(&self, t: Id) -> [[f32; 3]; 3];
    /// Places a thing (feeding placement, §8.3).
    fn place(&self, t: Id, position: [f32; 3], rows: [[f32; 3]; 3]);
    /// Turns an actor toward a point.
    fn face(&self, a: Id, p: [f32; 3]) {
        let _ = (a, p);
    }
    fn flag(&self, t: Id, f: Flag) -> bool;
    fn set_flag(&self, t: Id, f: Flag, on: bool);

    // ---- actor record ----
    fn actor_kind(&self, a: Id) -> ActorKind;
    /// `GetActorClanId`.
    fn clan_id(&self, a: Id) -> i32 {
        let _ = a;
        -1
    }
    /// The actor's clan has the weakness "decrement social on frenzy".
    fn loses_social_on_frenzy(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    /// Same side (the friend relation of m6-s-ai, §3.5, §8.2, §8.3).
    fn friends(&self, a: Id, b: Id) -> bool;
    /// On team `TEAM_PEDESTRIANS`.
    fn pedestrian(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    /// Holds a weapon.
    fn holds_weapon(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    /// A party member.
    fn in_party(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    /// The actor can bark.
    fn can_bark(&self, a: Id) -> bool {
        let _ = a;
        true
    }
    /// Whether a feed's victim is still there for its feeder: it exists, is an actor and is in the
    /// feeder's world.
    fn feed_victim_present(&self, f: Id, v: Id) -> bool {
        let _ = f;
        self.exists(v)
    }
    /// Whether the actor can be fed on: it has an animation set and, unless it is a player, a "being fed" motion.
    fn can_be_fed(&self, v: Id) -> bool {
        let _ = v;
        true
    }

    // ---- stats ----
    /// A current stat 0..18.
    fn stat(&self, a: Id, s: i32) -> f32;
    fn base_stat(&self, a: Id, s: i32) -> f32;
    /// Store a current stat, limited by `natives actor` §4.2; no other rule (this system runs the rules of
    /// §6 and §7 itself, [`super::Disciplines::stat_changed`]).
    fn store_stat(&self, a: Id, s: i32, v: f32);
    /// Store a base stat, limited by §4.2.
    fn store_base_stat(&self, a: Id, s: i32, v: f32);
    /// Current and base soak against damage type 0..9.
    fn soak(&self, a: Id, t: i32) -> f32 {
        let _ = (a, t);
        0.0
    }
    fn base_soak(&self, a: Id, t: i32) -> f32 {
        let _ = (a, t);
        0.0
    }
    fn store_soak(&self, a: Id, t: i32, v: f32) {
        let _ = (a, t, v);
    }
    fn store_base_soak(&self, a: Id, t: i32, v: f32) {
        let _ = (a, t, v);
    }
    fn health(&self, a: Id) -> f32;
    fn max_health(&self, a: Id) -> f32;

    // ---- combat ----
    /// Damage of an effect (types 7, 8), credited to `by` (combat's damage rules, frenzy gain included).
    fn damage(&self, a: Id, amount: f32, damage_type: i32, by: Id);
    /// Healing (types 9, 10; combat's rule: the frenzy decrease included).
    fn heal(&self, a: Id, amount: f32);
    /// Death with a killer (feeding, §8.3, §8.4; combat's death sequence).
    fn kill(&self, a: Id, killer: Id);

    // ---- AI (m6-s-ai) ----
    /// An AI-mode effect (types 23, 25, 26, 27, 28, 32) starts or ends toward its creator.
    fn ai_mode_effect(&self, a: Id, kind: u32, creator: Id, on: bool) {
        let _ = (a, kind, creator, on);
    }
    /// Already dominated (the type-28 quirk of `natives actor` §6.2).
    fn ai_dominated(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    /// The AI enters or leaves its frenzy mode.
    fn ai_frenzy(&self, a: Id, on: bool) {
        let _ = (a, on);
    }
    /// The AI is told it was attacked or alarmed by `by`.
    fn ai_attacked(&self, a: Id, by: Id) {
        let _ = (a, by);
    }
    /// The actor's AI has a target (the dead-target rows of §3.5).
    fn ai_has_target(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    /// The AI's dazed mode.
    fn ai_dazed(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    /// A feeder with an AI class (the controlled character included, rev 11: its stop time counts only while it is
    /// not controlled), and its AI's feed duration Lf in ms.
    fn ai_feed_duration(&self, a: Id) -> Option<f32> {
        let _ = a;
        None
    }
    /// The actor has an AI class (a brain), the controlled player character included (`player.nai`; §8.3 rev 9).
    fn has_ai_class(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    /// A feed started: the victim's brain takes the feeder as its target and raises the
    /// fear alarm.
    fn ai_feed_victim(&self, feeder: Id, victim: Id) {
        let _ = (feeder, victim);
    }
    /// The feeder's brain waits by the feed-time draw `u`.
    fn ai_feed_wait(&self, feeder: Id, u: f64) {
        let _ = (feeder, u);
    }
    /// The feed ended: the victim becomes afraid of the feeder when it is a pedestrian walker or
    /// guard-style, else it drops its target.
    fn ai_feed_ended(&self, feeder: Id, victim: Id) {
        let _ = (feeder, victim);
    }
    /// `combat` §3.4 rev 19: a cast request that reaches the target rules sets (`Some`) or clears
    /// (`None`) the caster's attack target ([`Self::cast_attack_point`] stores its attack point).
    fn cast_attack_target(&self, a: Id, t: Option<Id>) {
        let _ = (a, t);
    }
    /// `combat` §3.4 rev 19: the attack point a cast request that reaches the target rules stores.
    fn cast_attack_point(&self, a: Id, p: [f32; 3]) {
        let _ = (a, p);
    }
    /// A terrifying cast alerts the surroundings.
    fn alert_surroundings(&self, a: Id) {
        let _ = a;
    }
    /// The player's party is alerted by an offensive cast at `target`.
    fn alert_party(&self, a: Id, target: Id) {
        let _ = (a, target);
    }

    // ---- scripts ----
    /// A network game's host: an effect instance was made (before its first
    /// application); `def_flags` the definition's flags (0x40 owner only, 0x80 never synced). Nothing in single player.
    fn net_effect_started(
        &self,
        _a: Id,
        _e: &super::effects::ActiveEffect,
        _def_flags: u32,
        _name: &str,
        _duration_ms: i32,
    ) {
    }
    /// A network game's host: an effect ended (every cause, the second end of a
    /// left-over entry included).
    fn net_effect_ended(&self, _a: Id, _e: &super::effects::ActiveEffect, _def_flags: u32) {}
    /// `effectstarted(actor, id, creator, duration)` of the effect's script object, bound at the start.
    fn effect_started(&self, a: Id, script: &str, id: i32, creator: Id, duration_ms: i32) {
        let _ = (a, script, id, creator, duration_ms);
    }
    /// The effect's script object bound at a start that sends no `effectstarted` (the type-28 quirk of
    /// `natives actor` §6.2): it receives only the `effectended` of the instance's end (`startup loop`
    /// rev 13 §8, O `m5/natives_actor_probe` t 146).
    fn effect_script_bound(&self, a: Id, script: &str, id: i32) {
        let _ = (a, script, id);
    }
    /// `effectended(actor, id, creator, reason)`; the script object is destroyed after it.
    fn effect_ended(&self, a: Id, script: &str, id: i32, creator: Id, reason: EndReason) {
        let _ = (a, script, id, creator, reason);
    }
    /// The discipline script's `cancast`: asked in the request after every engine condition passed.
    fn can_cast(&self, a: Id, script: &str, level: i32, target: CastTarget) -> bool;
    /// The discipline script's `cast` at the cast point: the variant follows the target.
    fn cast(&self, a: Id, script: &str, level: i32, target: CastTarget);
    /// `actorcast(caster, discipline, level, count)`.
    fn actor_cast(&self, a: Id, discipline: &str, level: i32, count: u32) {
        let _ = (a, discipline, level, count);
    }
    /// `actorfeed(feeder, victim, stage)`.
    fn actor_feed(&self, feeder: Id, victim: Id, stage: FeedStage) {
        let _ = (feeder, victim, stage);
    }

    // ---- effects on other systems ----
    /// The combined value of an effect type and subtype that another system reads changed (§5.3: speed, attack
    /// speed, hide, sense, model alpha and scale, …).
    fn effect_value_changed(&self, a: Id, kind: u32, subtype: u32, value: f32) {
        let _ = (a, kind, subtype, value);
    }

    // ---- actions and motions ----
    /// The time from which the actor may start a new action.
    fn action_time(&self, a: Id) -> u64;
    fn set_action_time(&self, a: Id, ms: u64);
    fn cancel_action(&self, a: Id) {
        let _ = a;
    }
    fn stop_walking(&self, a: Id) {
        let _ = a;
    }
    /// The actor walks (a walk in progress or in a pause, `movement` §3).
    fn is_walking(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    /// Plays the cast motion of `game.ndd` `cast` 0..3 at the given frame rate (30 × the attack-speed factor); `None`
    /// when the actor has no such motion.
    fn cast_motion(&self, a: Id, cast: u32, fps: f32) -> Option<CastMotion>;
    /// Plays a feeding or frenzy motion on an actor; its length in ms (`None` when the set lacks it).
    fn motion(&self, a: Id, m: FeedMotion, victim_side: bool) -> Option<u64> {
        let _ = (a, m, victim_side);
        None
    }
    /// A thing's collision shape, for the feeding reach.
    fn collision_shape(&self, t: Id) -> crate::rpg::combat::world::Shape {
        let _ = t;
        crate::rpg::combat::world::Shape::None
    }
    /// Whether a feeder is close enough to its victim to feed: the reach test of `combat` §3.2 with
    /// ρ = 60, i.e. the horizontal distance of the positions minus both collision radii is at most 60 and the
    /// vertical extents overlap.
    fn in_feeding_reach(&self, f: Id, v: Id) -> bool {
        crate::rpg::combat::rules::in_reach(
            self.position(f),
            &self.collision_shape(f),
            self.position(v),
            &self.collision_shape(v),
            super::rules::feeding::REACH,
        )
    }
    /// Starts or refreshes a walk toward a thing until it is within `distance`; false when no path exists.
    fn approach(&self, a: Id, target: Id, distance: f32) -> bool {
        let _ = (a, target, distance);
        false
    }
    /// Shape change of `natives actor` §7.4 (models, motion and foley sets, weapon, head).
    fn shape_changed(&self, a: Id) -> bool {
        let _ = a;
        false
    }
    fn template_exists(&self, template: &str) -> bool {
        let _ = template;
        false
    }
    fn begin_shape_change(&self, a: Id, template: &str, flags: i32) {
        let _ = (a, template, flags);
    }
    fn end_shape_change(&self, a: Id) {
        let _ = a;
    }
    /// The unstake action: walk, face, remove the stake, motions. Whether it started.
    fn start_unstake(&self, a: Id, target: Id) -> bool {
        let _ = (a, target);
        false
    }

    // ---- sounds, messages, screen ----
    /// A 3-D sound on a thing.
    fn sound_3d(&self, at: Id, name: &str, volume: f32) {
        let _ = (at, name, volume);
    }
    /// A 2-D sound.
    fn sound_2d(&self, name: &str, volume: f32) {
        let _ = (name, volume);
    }
    /// A bark or foley event of the actor.
    fn bark(&self, a: Id, b: Bark) {
        let _ = (a, b);
    }
    /// A `game.nls` message with `%P` = the actor's name in the message log.
    fn log_actor(&self, a: Id, key: &str) {
        let _ = (a, key);
    }
    /// The red screen flash of a controlled player entering frenzy, in ms.
    fn screen_flash(&self, ms: u32) {
        let _ = ms;
    }
}
