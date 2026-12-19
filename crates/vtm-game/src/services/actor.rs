//! The game services behind the `CodexActor` natives.
//!
//! The natives (`vtm_script::natives::actor`) are thin adapters: they resolve the receiver, check their own arguments
//! and map results; what they ask of the game is one service call per step, grouped here by the system that owns the
//! state. A system that arrives in M6 implements its trait here and never edits the natives. Every method takes
//! `&self` (a call may re-enter the scripts, which may call natives again; state lives behind interior mutability);
//! `a` is always a resolved actor (category `THING_TYPE_ACTOR` or `THING_TYPE_PLAYER`).
//!
//! The script crate cannot depend on this crate (this crate depends on it), so the natives call the port
//! [`ActorPort`] declared there; [`ServicesPort`] implements it for any [`ActorServices`] by forwarding, and
//! [`install`] makes it the port of the VM's thread.

use std::rc::Rc;

use vtm_script::bridge::Guid;
pub use vtm_script::natives::actor::{
    ActorPort, AiState, CastTarget, ClanTemplate, ClanTemplateError, EffectInfo, EffectKey,
    EffectStart, IntField, Layer, Magnitude, Part, Speed,
};

/// Thing lookup.
pub trait ThingLookup {
    /// The category (`THING_TYPE_*`) of the live thing with this id; `None` for 0, an id never given out or a
    /// removed thing.
    fn thing_category(&self, thing: Guid) -> Option<i32>;
}

/// The actor record: type, flags words, teams, XP value, speeds. Setters store the value as given (the
/// natives have limited the teams to 0..255 and the type to 0..3) and run no other rule.
pub trait ActorRecord {
    fn int_field(&self, a: Guid, field: IntField) -> i32;
    fn set_int_field(&self, a: Guid, field: IntField, value: i32);
    fn speed(&self, a: Guid, which: Speed) -> f32;
    /// Stored unchanged, also negative or zero.
    fn set_speed(&self, a: Guid, which: Speed, value: f32);
}

/// Stats, soak and health values.
pub trait ActorStats {
    /// Stat 0..18 (`ACTOR_STAT_*`), current or base.
    fn stat(&self, a: Guid, layer: Layer, stat: i32) -> f32;
    /// Store stat 0..18 limited by §4.2. `Current` then runs the per-stat rules of §4.3 (blood: death of a human at
    /// exactly 0, `vox_lowblood`; frenzy: 0 for humans and monsters, the frenzy rules for vampires and ghouls;
    /// humanity: action cancel and loss sequence at 0; manipulation: shop prices; the pane refresh) and, for
    /// humanity, compares the value before the call with the requested `v` (gain / loss messages and foleys).
    /// `Base` stores the base only (the current value follows at the next effect recompute) and refreshes the pane.
    fn set_stat(&self, a: Guid, layer: Layer, stat: i32, v: f32);
    /// Soak against damage type 0..9 (`DAMAGE_TYPE_*`).
    fn soak(&self, a: Guid, layer: Layer, damage_type: i32) -> f32;
    /// Store unchanged (no limit); refresh the viewed character's soak display.
    fn set_soak(&self, a: Guid, layer: Layer, damage_type: i32, v: f32);
    fn health(&self, a: Guid) -> f32;
    fn max_health(&self, a: Guid) -> f32;
    /// Store unchanged: no limit to [0, maximum], no display refresh.
    fn store_health(&self, a: Guid, h: f32);
    /// Store unchanged.
    fn store_max_health(&self, a: Guid, m: f32);
}

/// Clan and aura.
pub trait ActorClans {
    /// 1..15 for the predefined clans in `clans` §2 order, 16 for any other `game.ncd` clan, −1 without a clan.
    fn clan_id(&self, a: Guid) -> i32;
    /// The `game.nls` text named by the clan name; without an entry the clan name in lower case; "None" without a
    /// clan.
    fn clan_text(&self, a: Guid) -> String;
    /// The `game.ncd` clan of that name (case-insensitive) becomes the actor's; unknown: unchanged; the viewed
    /// character's pane is refreshed; stats do not change at the call.
    fn set_clan(&self, a: Guid, name: &str);
    /// The template name in the clan's `beckon` / `shape` field.
    fn clan_template(&self, a: Guid, which: ClanTemplate) -> Result<String, ClanTemplateError>;
    /// Aura 0..33: the `game.nls` text `ACTOR_AURA_<NAME>`; 34: the actor's own text if any, else that of
    /// `ACTOR_AURA_USERDEFINED`.
    fn aura_text(&self, a: Guid) -> String;
    /// Aura 0..34 becomes the actor's aura (the own text is kept).
    fn set_aura(&self, a: Guid, aura: i32);
    /// `SetActorPredefinedAura`: as [`Self::set_aura`], and the thing's modified-flag pair is set (`save`
    /// rev 18 "Dead actors"). The default is [`Self::set_aura`].
    fn set_predefined_aura(&self, a: Guid, aura: i32) {
        self.set_aura(a, aura);
    }
    /// A copy of the whole text becomes the actor's own aura text.
    fn set_aura_text(&self, a: Guid, text: &str);
}

/// Active effects of the actor.
pub trait ActorEffects {
    /// §6.2: the new effect's id (> 0, from the game-wide counter), or 0: unknown name (no id used), negator
    /// definition (flag 0x4: ends matching effects, no id used), or the type-28 quirk on an already dominated actor
    /// (added with an id, active, but 0 returned). Effects stack; no dead or immunity check at the start.
    fn add_effect(&self, a: Guid, start: &EffectStart) -> i32;
    /// §6.3: the id of the oldest matching active effect, 0 when none.
    fn find_effect(&self, a: Guid, key: &EffectKey) -> i32;
    /// §6.4: end the oldest matching active effect; whether one was found.
    fn remove_effect(&self, a: Guid, key: &EffectKey) -> bool;
    /// §6.5: the oldest matching active effect's level, magnitude and parameters.
    fn effect_info(&self, a: Guid, key: &EffectKey) -> Option<EffectInfo>;
    /// §6.5: `extend` false: expiry = now + duration; true: expiry += duration (a permanent effect's expiry is 0, so
    /// it becomes the absolute time `duration`). Whether the effect was found.
    fn expand_effect(&self, a: Guid, key: &EffectKey, duration_ms: i32, extend: bool) -> bool;
    /// §6.6: the combined value by the compose rule of the oldest counted effect.
    fn effects_value(&self, a: Guid, kind: i32, subtype: i32) -> f32;
    /// §7.3: add one `ef_restrain` effect (type 33, permanent).
    fn restrain(&self, a: Guid);
    /// §7.3: end one `ef_restrain` effect if there is one.
    fn unrestrain(&self, a: Guid);
}

/// Disciplines, feeding, stakes and shape change.
pub trait ActorDisciplines {
    /// −2 without an instance (also for an unknown name), −1 known but not learned, 0..4 the learned level.
    fn discipline_level(&self, a: Guid, name: &str) -> i32;
    /// Level −1..4: the instance is added if missing and gets the level (with level ≥ 0 also the next discipline of
    /// its `game.ndg` group at −1 when missing). False for an unknown name or a class that cannot be instantiated.
    fn set_discipline_level(&self, a: Guid, name: &str, level: i32) -> bool;
    /// Slot −1..5; false when the actor has no instance of the discipline.
    fn set_discipline_slot(&self, a: Guid, name: &str, slot: i32) -> bool;
    /// The actor's normal cast (an out-of-range target is not walked to); it may silently not start. Revision
    /// 4: the discipline script's `cancast` is asked in the request tick, only after the engine's own conditions
    /// passed; an engine refusal makes no script call.
    fn cast(&self, a: Guid, name: &str, target: CastTarget);
    /// §7.2: whether the feeding approach started (refusals and "nothing to do" give false). Revision 4: a drain that
    /// would leave the victim at 0 blood or less kills it (a victim at 6 is drained to 3 and survives,
    /// `disciplines` §8.3); while the feeder is feeding or plays its feeding stop or kill motion, a feed on
    /// another victim does nothing and still gives true.
    fn feed(&self, a: Guid, victim: Guid) -> bool;
    /// §7.2, including the quirk on an actor that is not feeding.
    fn stop_feeding(&self, a: Guid);
    /// §7.2: whether the unstake action started.
    fn unstake(&self, a: Guid, target: Guid) -> bool;
    /// §7.4: false for an unknown template or when already shape-changed.
    fn shape_shift(&self, a: Guid, template: &str, flags: i32) -> bool;
    /// §7.4: false when not shape-changed.
    fn end_shape_shift(&self, a: Guid) -> bool;
    fn is_shape_shifted(&self, a: Guid) -> bool;
}

/// The actor's AI brain.
pub trait ActorAi {
    /// `None` when the actor has no brain.
    fn ai(&self, a: Guid) -> Option<AiState>;
    /// §8 `AISetTarget` (target an actor or player): target, timers, pets, wake-up, then mode `AI_MODE_ENEMY` even
    /// when refused or locked.
    fn ai_set_target(&self, a: Guid, target: Guid);
    fn ai_set_locked(&self, a: Guid, locked: bool);
}

/// Combat: death, damage, healing, revival, and the actor's actions.
pub trait ActorCombat {
    /// Death; `killer` 0 = none.
    fn kill(&self, a: Guid, killer: Guid);
    /// Damage as from a hit.
    fn damage(&self, a: Guid, amount: f32, damage_type: i32, attacker: Guid);
    /// Healing: none below 1 health.
    fn heal(&self, a: Guid, amount: f32);
    /// Revival, whether or not the actor is dead.
    fn revive(&self, a: Guid, hp_share: f32, blood_share: f32);
    /// §9.2 `CancelActorAction`.
    fn cancel_action(&self, a: Guid);
    /// §9.2 `ActorStill`.
    fn still(&self, a: Guid);
    /// §9.3: whether the attack started (false also, O since revision 4, for a target with `THING_AF_NEUTRAL`).
    fn attack(&self, a: Guid, target: Guid, mode: i32, flags: i32) -> bool;
    /// §9.3: whether the activation started. Revision 4: an item in the actor's own inventory is not used by this
    /// action (a non-container only gets its scripts' `clicked`); using an item is the inventory pane's right click.
    fn activate(&self, a: Guid, target: Guid, flags: i32) -> bool;
}

/// Inventory, held item and weapon override.
pub trait ActorItems {
    /// Whether the loose item was picked up or the approach started.
    fn pickup(&self, a: Guid, item: Guid, flags: i32) -> bool;
    /// Whether the item was taken.
    fn add_to_inventory(&self, a: Guid, item: Guid) -> bool;
    /// The most recently added item, 0 when empty.
    fn first_inventory_item(&self, a: Guid) -> Guid;
    /// The item in the hand (cursor item for the controlled character), 0 when none.
    fn held_item(&self, a: Guid) -> Guid;
    /// Empty the hand and destroy the held item (one is held).
    fn destroy_held_item(&self, a: Guid);
    /// §9.3 `OverrideActorWeapon`.
    fn override_weapon(&self, a: Guid, template: &str, armour_off: bool, fist_meshes: bool)
    -> bool;
    /// §9.3 `CancelOverrideActorWeapon`.
    fn cancel_weapon_override(&self, a: Guid);
}

/// Animation, foley and model parts.
pub trait ActorAnimation {
    /// `animation` §8.2: play time in ms or −1.
    fn play_motion(&self, a: Guid, motion: i32, base: bool, speed: f32) -> i32;
    fn stop_motion(&self, a: Guid);
    fn stop_action_layer(&self, a: Guid);
    /// Event 0..150: 0 without a foley set (nothing plays), else nonzero.
    fn play_foley(&self, a: Guid, event: i32) -> i32;
    fn show_part(&self, a: Guid, part: Part, show: bool);
    fn set_no_item_armor(&self, a: Guid, name: &str);
}

/// Walk orders.
pub trait ActorMovement {
    fn send_to_pos(&self, a: Guid, pos: [f32; 3], speed: f32) -> bool;
}

/// Every service the `CodexActor` natives use.
pub trait ActorServices:
    ThingLookup
    + ActorRecord
    + ActorStats
    + ActorClans
    + ActorEffects
    + ActorDisciplines
    + ActorAi
    + ActorCombat
    + ActorItems
    + ActorAnimation
    + ActorMovement
{
}

impl<T> ActorServices for T where
    T: ThingLookup
        + ActorRecord
        + ActorStats
        + ActorClans
        + ActorEffects
        + ActorDisciplines
        + ActorAi
        + ActorCombat
        + ActorItems
        + ActorAnimation
        + ActorMovement
        + ?Sized
{
}

/// The natives' port onto a set of services.
pub struct ServicesPort<S: ?Sized>(pub Rc<S>);

/// Make `services` the port of the `CodexActor` natives on this thread (the VM's thread); returns the previous one.
pub fn install<S: ActorServices + 'static>(services: Rc<S>) -> Option<Rc<dyn ActorPort>> {
    vtm_script::natives::actor::install(Rc::new(ServicesPort(services)))
}

impl<S: ActorServices + ?Sized> ActorPort for ServicesPort<S> {
    fn thing_category(&self, thing: Guid) -> Option<i32> {
        self.0.thing_category(thing)
    }
    fn int_field(&self, a: Guid, field: IntField) -> i32 {
        self.0.int_field(a, field)
    }
    fn set_int_field(&self, a: Guid, field: IntField, value: i32) {
        self.0.set_int_field(a, field, value);
    }
    fn speed(&self, a: Guid, which: Speed) -> f32 {
        self.0.speed(a, which)
    }
    fn set_speed(&self, a: Guid, which: Speed, value: f32) {
        self.0.set_speed(a, which, value);
    }
    fn stat(&self, a: Guid, layer: Layer, stat: i32) -> f32 {
        self.0.stat(a, layer, stat)
    }
    fn set_stat(&self, a: Guid, layer: Layer, stat: i32, v: f32) {
        self.0.set_stat(a, layer, stat, v);
    }
    fn soak(&self, a: Guid, layer: Layer, damage_type: i32) -> f32 {
        self.0.soak(a, layer, damage_type)
    }
    fn set_soak(&self, a: Guid, layer: Layer, damage_type: i32, v: f32) {
        self.0.set_soak(a, layer, damage_type, v);
    }
    fn health(&self, a: Guid) -> f32 {
        self.0.health(a)
    }
    fn max_health(&self, a: Guid) -> f32 {
        self.0.max_health(a)
    }
    fn store_health(&self, a: Guid, h: f32) {
        self.0.store_health(a, h);
    }
    fn store_max_health(&self, a: Guid, m: f32) {
        self.0.store_max_health(a, m);
    }
    fn kill(&self, a: Guid, killer: Guid) {
        self.0.kill(a, killer);
    }
    fn damage(&self, a: Guid, amount: f32, damage_type: i32, attacker: Guid) {
        self.0.damage(a, amount, damage_type, attacker);
    }
    fn heal(&self, a: Guid, amount: f32) {
        self.0.heal(a, amount);
    }
    fn revive(&self, a: Guid, hp_share: f32, blood_share: f32) {
        self.0.revive(a, hp_share, blood_share);
    }
    fn clan_id(&self, a: Guid) -> i32 {
        self.0.clan_id(a)
    }
    fn clan_text(&self, a: Guid) -> String {
        self.0.clan_text(a)
    }
    fn set_clan(&self, a: Guid, name: &str) {
        self.0.set_clan(a, name);
    }
    fn clan_template(&self, a: Guid, which: ClanTemplate) -> Result<String, ClanTemplateError> {
        self.0.clan_template(a, which)
    }
    fn aura_text(&self, a: Guid) -> String {
        self.0.aura_text(a)
    }
    fn set_aura(&self, a: Guid, aura: i32) {
        self.0.set_aura(a, aura);
    }
    fn set_predefined_aura(&self, a: Guid, aura: i32) {
        self.0.set_predefined_aura(a, aura);
    }
    fn set_aura_text(&self, a: Guid, text: &str) {
        self.0.set_aura_text(a, text);
    }
    fn add_effect(&self, a: Guid, start: &EffectStart) -> i32 {
        self.0.add_effect(a, start)
    }
    fn find_effect(&self, a: Guid, key: &EffectKey) -> i32 {
        self.0.find_effect(a, key)
    }
    fn remove_effect(&self, a: Guid, key: &EffectKey) -> bool {
        self.0.remove_effect(a, key)
    }
    fn effect_info(&self, a: Guid, key: &EffectKey) -> Option<EffectInfo> {
        self.0.effect_info(a, key)
    }
    fn expand_effect(&self, a: Guid, key: &EffectKey, duration_ms: i32, extend: bool) -> bool {
        self.0.expand_effect(a, key, duration_ms, extend)
    }
    fn effects_value(&self, a: Guid, kind: i32, subtype: i32) -> f32 {
        self.0.effects_value(a, kind, subtype)
    }
    fn restrain(&self, a: Guid) {
        self.0.restrain(a);
    }
    fn unrestrain(&self, a: Guid) {
        self.0.unrestrain(a);
    }
    fn discipline_level(&self, a: Guid, name: &str) -> i32 {
        self.0.discipline_level(a, name)
    }
    fn set_discipline_level(&self, a: Guid, name: &str, level: i32) -> bool {
        self.0.set_discipline_level(a, name, level)
    }
    fn set_discipline_slot(&self, a: Guid, name: &str, slot: i32) -> bool {
        self.0.set_discipline_slot(a, name, slot)
    }
    fn cast(&self, a: Guid, name: &str, target: CastTarget) {
        self.0.cast(a, name, target);
    }
    fn feed(&self, a: Guid, victim: Guid) -> bool {
        self.0.feed(a, victim)
    }
    fn stop_feeding(&self, a: Guid) {
        self.0.stop_feeding(a);
    }
    fn unstake(&self, a: Guid, target: Guid) -> bool {
        self.0.unstake(a, target)
    }
    fn shape_shift(&self, a: Guid, template: &str, flags: i32) -> bool {
        self.0.shape_shift(a, template, flags)
    }
    fn end_shape_shift(&self, a: Guid) -> bool {
        self.0.end_shape_shift(a)
    }
    fn is_shape_shifted(&self, a: Guid) -> bool {
        self.0.is_shape_shifted(a)
    }
    fn ai(&self, a: Guid) -> Option<AiState> {
        self.0.ai(a)
    }
    fn ai_set_target(&self, a: Guid, target: Guid) {
        self.0.ai_set_target(a, target);
    }
    fn ai_set_locked(&self, a: Guid, locked: bool) {
        self.0.ai_set_locked(a, locked);
    }
    fn cancel_action(&self, a: Guid) {
        self.0.cancel_action(a);
    }
    fn still(&self, a: Guid) {
        self.0.still(a);
    }
    fn attack(&self, a: Guid, target: Guid, mode: i32, flags: i32) -> bool {
        self.0.attack(a, target, mode, flags)
    }
    fn activate(&self, a: Guid, target: Guid, flags: i32) -> bool {
        self.0.activate(a, target, flags)
    }
    fn pickup(&self, a: Guid, item: Guid, flags: i32) -> bool {
        self.0.pickup(a, item, flags)
    }
    fn add_to_inventory(&self, a: Guid, item: Guid) -> bool {
        self.0.add_to_inventory(a, item)
    }
    fn first_inventory_item(&self, a: Guid) -> Guid {
        self.0.first_inventory_item(a)
    }
    fn held_item(&self, a: Guid) -> Guid {
        self.0.held_item(a)
    }
    fn destroy_held_item(&self, a: Guid) {
        self.0.destroy_held_item(a);
    }
    fn override_weapon(
        &self,
        a: Guid,
        template: &str,
        armour_off: bool,
        fist_meshes: bool,
    ) -> bool {
        self.0.override_weapon(a, template, armour_off, fist_meshes)
    }
    fn cancel_weapon_override(&self, a: Guid) {
        self.0.cancel_weapon_override(a);
    }
    fn play_motion(&self, a: Guid, motion: i32, base: bool, speed: f32) -> i32 {
        self.0.play_motion(a, motion, base, speed)
    }
    fn stop_motion(&self, a: Guid) {
        self.0.stop_motion(a);
    }
    fn stop_action_layer(&self, a: Guid) {
        self.0.stop_action_layer(a);
    }
    fn play_foley(&self, a: Guid, event: i32) -> i32 {
        self.0.play_foley(a, event)
    }
    fn show_part(&self, a: Guid, part: Part, show: bool) {
        self.0.show_part(a, part, show);
    }
    fn set_no_item_armor(&self, a: Guid, name: &str) {
        self.0.set_no_item_armor(a, name);
    }
    fn send_to_pos(&self, a: Guid, pos: [f32; 3], speed: f32) -> bool {
        self.0.send_to_pos(a, pos, speed)
    }
}
