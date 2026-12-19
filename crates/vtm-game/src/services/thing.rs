//! Services behind the `CodexThing` natives.
//!
//! The natives (`vtm_script::natives::thing`) are thin: each resolves its receiver, checks its arguments and calls the
//! port [`ThingPort`] declared next to them (the script crate cannot name a trait of this crate, which depends on it).
//! Here the port is split into one service trait per system (the `system` column of `natives.tsv`), and
//! [`ServicesPort`] implements the port by forwarding each call to its system. The game systems (M5 world; M6 combat,
//! items, particles, lights) implement only the service traits; the engine builds a [`ServicesPort`] and installs it on
//! the VM's thread with [`install`].
//!
//! | trait | system | natives (spec §) |
//! |---|---|---|
//! | [`ThingRegistry`] | thing registry, string tables, chronicle | §3.2, §3.3, §4.1, §4.3, §5 thing flags, §6.2 orientation |
//! | [`PartyCast`] | party and cast (rpg) | §3.1 |
//! | [`Movement`] | movement, collision, trackers | §5 physics flags, §6, §7 |
//! | [`Projectiles`] | combat (M6) | §8 |
//! | [`Items`] | items (M6) | §4.2 |
//! | [`RenderModel`] | render model | §5 render flags, §9.1 |
//! | [`Animation`] | animation | §9.2 |
//! | [`Attachments`] | attachments | §10 |
//! | [`DynamicLights`] | dynamic lights (render; M6) | §11 |
//! | [`Particles`] | particles (M6) | §12 |
//! | [`SoundSurfaces`] | sound (foley) and level surfaces | §13 |
//! | [`ThingScripts`] | script host | §4.4 ([`deliver_triggered`] delivers `triggered` through the host) |

use std::rc::Rc;

use vtm_script::bridge::Guid;

pub use vtm_script::natives::thing::{
    ALLOCATED_LIGHT, Aim, ColourMember, FloatMember, Frame, IntMember, NewLight, Surface,
    ThingList, ThingNatives, ThingPort, Vec3, Walk, deliver_triggered, install, uninstall,
};

/// Thing registry, string tables and chronicle location index.
pub trait ThingRegistry {
    /// Whether a thing with this id exists: also a removed thing until it is deleted at its next update.
    fn exists(&self, thing: Guid) -> bool;
    /// `Codex.THING_TYPE_*`.
    fn thing_type(&self, thing: Guid) -> i32;
    /// The template name as the template file writes it.
    fn template_name(&self, thing: Guid) -> String;
    /// The thing's description id, `None` without one.
    fn description_id(&self, thing: Guid) -> Option<String>;
    /// Set the description id (already cut to 31 bytes); from now on it names the thing (GetName, hover caption).
    fn set_description_id(&self, thing: Guid, id: &str);
    /// The text of a string-table id; `None` when the tables do not have it.
    fn string_text(&self, id: &str) -> Option<String>;
    /// The location index of the thing's location; `None` in no location.
    fn location_num(&self, thing: Guid) -> Option<i32>;
    /// The index of the thing's sector in the level's sector list; `None` in no sector.
    fn sector(&self, thing: Guid) -> Option<i32>;
    /// One step of a list walk: the id found, 0 at the end, for an empty list or when the thing is in no
    /// sector / location.
    fn walk(&self, thing: Guid, list: ThingList, step: Walk) -> Guid;
    /// Create a thing of the template at `at` and bring it alive; 0 when nothing is created.
    fn spawn(&self, at: Guid, template: &str) -> Guid;
    /// Create a thing of the template next to `near`;
    /// `overlap_test` is false when flag bit 0x8 was given. 0 when nothing is created (a failed placement discards
    /// the thing completely).
    fn spawn_near(&self, near: Guid, template: &str, distance: f32, overlap_test: bool) -> Guid;
    /// Mark the thing removed and do the immediate work of §4.3 (sets THING_FLAG_REMOVE). Revision 4: the running
    /// conversation ends (aborted, `convended` with aborted = true) only when the thing is the conversation's `npc`
    /// argument (`Codex.ExecuteConversation`), not any speaker; the shipped calls pass `npc` = 0.
    fn remove(&self, thing: Guid);
    /// Expiry time (game clock, ms; 0 never), §4.3.
    fn expire_time(&self, thing: Guid) -> i32;
    fn set_expire_time(&self, thing: Guid, ms: i32);
    /// Thing flags.
    fn thing_flags(&self, thing: Guid) -> i32;
    fn set_thing_flags(&self, thing: Guid, flags: i32);
    /// Reported angles (pitch, roll, yaw), `load` §8.2.
    fn orientation(&self, thing: Guid) -> Vec3;
    /// Rebuild the matrix from angles and the current position.
    fn set_orientation(&self, thing: Guid, angles: Vec3);
    /// Make the rotation the pure heading rotation facing the horizontal direction (dx, dy), not both 0 (§6.2
    /// `LookAtThing` / `LookAtPos`).
    fn set_heading(&self, thing: Guid, dx: f32, dy: f32);
}

/// Party and cast lists.
pub trait PartyCast {
    /// The id of the thing with this cast id (already cut to 31 bytes; ASCII case ignored), the party list first, then
    /// the location's cast list; 0 when none.
    fn cast_lookup(&self, cast_id: &str) -> Guid;
}

/// Movement and collision.
pub trait Movement {
    fn move_kind(&self, thing: Guid) -> i32;
    /// Change only the kind.
    fn set_move_kind(&self, thing: Guid, kind: i32);
    fn collide_type(&self, thing: Guid) -> i32;
    fn set_collide_type(&self, thing: Guid, shape: i32);
    fn collide_radius(&self, thing: Guid) -> f32;
    fn set_collide_radius(&self, thing: Guid, r: f32);
    fn collide_height(&self, thing: Guid) -> f32;
    fn set_collide_height(&self, thing: Guid, h: f32);
    fn position(&self, thing: Guid) -> Vec3;
    /// Move at once, orientation kept, sector updated, no collision.
    fn set_position(&self, thing: Guid, pos: Vec3);
    /// Velocity and rotation velocity of the physics state.
    fn velocity(&self, thing: Guid) -> Vec3;
    fn set_velocity(&self, thing: Guid, v: Vec3);
    fn rot_velocity(&self, thing: Guid) -> Vec3;
    fn set_rot_velocity(&self, thing: Guid, w: Vec3);
    /// Physics flags of the physics state.
    fn physics_flags(&self, thing: Guid) -> i32;
    fn set_physics_flags(&self, thing: Guid, flags: i32);
    /// A walk or track move (including a relative rotation) is in progress.
    fn move_in_progress(&self, thing: Guid) -> bool;
    /// End a walk or track move where the thing stands.
    fn stop_move(&self, thing: Guid);
    fn num_frames(&self, thing: Guid) -> i32;
    /// Frame `index` (0 ≤ index < [`Movement::num_frames`]).
    fn frame(&self, thing: Guid, index: i32) -> Frame;
    fn set_frame_position(&self, thing: Guid, index: i32, pos: Vec3);
    fn set_frame_angles(&self, thing: Guid, index: i32, angles: Vec3);
    /// Replace the whole frame list (empty: no frames).
    fn set_frames(&self, thing: Guid, frames: Vec<Frame>);
    /// Reset the movement state to rest: no move, current and goal frame 0, zero velocity,
    /// rotation velocity and physics flags, the tracker's angle state (0, 0, 0).
    fn reset_movement(&self, thing: Guid);
    /// The tracker's current / goal frame.
    fn cur_frame(&self, thing: Guid) -> i32;
    fn goal_frame(&self, thing: Guid) -> i32;
    /// Start a track move.
    fn move_to_frame(&self, thing: Guid, frame: i32, speed: f32);
    /// Start a relative rotation by `amounts` (degrees in total) about `pivot` over `seconds` (> 0) of game
    /// time; `arrived` names `frame`.
    fn rotate_about(&self, thing: Guid, frame: i32, pivot: Vec3, amounts: Vec3, seconds: f32);
}

/// Combat: projectiles.
pub trait Projectiles {
    /// Fire a projectile of the template from the shooter (`offset` in the shooter's axes); its id, 0 when the
    /// template is unknown or not a projectile.
    fn fire(&self, shooter: Guid, template: &str, aim: Aim, offset: Vec3) -> Guid;
}

/// Items: treasure.
pub trait Items {
    /// Roll and place an item of the class (0..=255) at the thing; its id or 0. Revision 4: the class items are tried
    /// in order, one uniform number of the game's shared treasure generator per item tried (`items` §8.1,
    /// §8.2), not the C library.
    fn spawn_treasure(&self, at: Guid, class: i32, force: bool) -> Guid;
}

/// Render model and render flags.
pub trait RenderModel {
    fn has_model(&self, thing: Guid) -> bool;
    /// The bone count of the thing's model (only asked when it has one).
    fn bone_count(&self, thing: Guid) -> i32;
    fn render_flags(&self, thing: Guid) -> i32;
    fn set_render_flags(&self, thing: Guid, flags: i32);
    /// Replace the model (name cut to 31 bytes, extension rule and bone check of §9.1); false when the old one stays.
    fn set_model(&self, thing: Guid, model: &str) -> bool;
    /// Alpha (already clamped to 0..1) at once (`ms` 0) or as a ramp over `ms` milliseconds.
    fn set_alpha(&self, thing: Guid, alpha: f32, ms: f32);
    /// Draw scale per axis (already clamped to 0.01..50), at once (`seconds` < 0) or as a ramp.
    fn set_scale(&self, thing: Guid, scale: Vec3, seconds: f32);
    /// A shell.
    fn set_shell(&self, thing: Guid, material: &str, flags: i32, from: f32, to: f32, seconds: f32);
    fn end_shell(&self, thing: Guid);
}

/// Animation.
pub trait Animation {
    /// A script motion request with motion 1..=257 and speed ≠ 0 on a thing with a model: the
    /// play time in ms, or −1.
    fn play_motion(&self, thing: Guid, motion: i32, base: bool, speed: f32) -> i32;
    /// [`Animation::play_motion`] for a script's motion native (`PlayMotionSetMode` and the other motion natives):
    /// it starts no head motion of a member.
    fn play_script_motion(&self, thing: Guid, motion: i32, base: bool, speed: f32) -> i32 {
        self.play_motion(thing, motion, base, speed)
    }
    fn stop_motion(&self, thing: Guid);
    fn stop_action(&self, thing: Guid);
    fn set_frozen(&self, thing: Guid, frozen: bool);
    /// The bone index and offset of the first `tag` line (1..=43) of the thing's motion set; `None` without.
    fn find_tag(&self, thing: Guid, tag: i32) -> Option<(i32, Vec3)>;
}

/// Attachments.
pub trait Attachments {
    /// The parent, 0 when not attached.
    fn parent(&self, thing: Guid) -> Guid;
    /// The direct children, newest first.
    fn children(&self, thing: Guid) -> Vec<Guid>;
    /// Make the link (all checks done; bone −1 or a valid bone of the parent's model).
    fn attach(&self, parent: Guid, child: Guid, bone: i32, offset: Vec3, flags: i32);
    /// End the child's link (AUTOREMOVE removes it).
    fn detach(&self, child: Guid);
}

/// Dynamic lights. The light getters and setters are only asked for a thing with a light.
pub trait DynamicLights {
    fn has_light(&self, thing: Guid) -> bool;
    fn create_light(&self, thing: Guid, light: NewLight);
    fn remove_light(&self, thing: Guid);
    fn intensity(&self, thing: Guid) -> f32;
    fn set_intensity(&self, thing: Guid, v: f32);
    fn radius(&self, thing: Guid) -> f32;
    fn set_radius(&self, thing: Guid, v: f32);
    fn colour(&self, thing: Guid) -> Vec3;
    fn set_colour(&self, thing: Guid, rgb: Vec3);
    /// The splat material's name, `None` for a light without material.
    fn material(&self, thing: Guid) -> Option<String>;
    /// Look the material up (unknown: the default material); false only when even that fails (old kept).
    fn set_material(&self, thing: Guid, name: &str) -> bool;
    fn style(&self, thing: Guid) -> i32;
    fn set_style(&self, thing: Guid, style: i32);
}

/// Particle emitters. The member calls are only made for a thing with an emitter and a member of its type.
pub trait Particles {
    /// The emitter's type (1..=14 by type word), `None` without emitter.
    fn emitter_kind(&self, thing: Guid) -> Option<i32>;
    /// The emitter definition's name (lower case).
    fn emitter_name(&self, thing: Guid) -> String;
    fn int_member(&self, thing: Guid, m: IntMember) -> i32;
    fn set_int_member(&self, thing: Guid, m: IntMember, v: i32);
    fn float_member(&self, thing: Guid, m: FloatMember) -> f32;
    fn set_float_member(&self, thing: Guid, m: FloatMember, v: f32);
    fn colour_member(&self, thing: Guid, m: ColourMember) -> u32;
    fn set_colour_member(&self, thing: Guid, m: ColourMember, argb: u32);
    /// The hidden state.
    fn set_hidden(&self, thing: Guid, hidden: bool);
}

/// Sound (foley) and level surfaces.
pub trait SoundSurfaces {
    /// Make the set file the thing's foley set (name cut to 31 bytes); false when it stays as it was.
    fn set_foley(&self, thing: Guid, set: &str) -> bool;
    /// Play event 0..=150 of the thing's foley set (not SILENT): a non-zero handle, or 0. The entry played is
    /// [`foley_entry`] of the event's kept entries (revision 4, `foley` §3).
    fn play_foley(&self, thing: Guid, event: i32) -> i32;
    fn surface(&self, thing: Guid) -> Surface;
}

/// The entry of a foley event that plays: with `entries`
/// = n > 1 kept entries, one value r (0 … 32767) of the game's shared C-library generator is taken (`draw`) and entry
/// r mod n plays, counted from the event's **last** line: the result is the index in file order, n − 1 − (r mod n).
/// One entry takes no draw (index 0); no entry gives `None` and takes no draw.
pub fn foley_entry(entries: usize, draw: impl FnOnce() -> u16) -> Option<usize> {
    match entries {
        0 => None,
        1 => Some(0),
        n => Some(n - 1 - usize::from(draw()) % n),
    }
}

/// Script host side of §4.4.
pub trait ThingScripts {
    /// Deliver `triggered` to the thing's script and its capturers, synchronously (contract §6.5).
    fn trigger(&self, thing: Guid, triggerer: i32, trigger_id: i32, params: [f32; 4]);
    /// Drop every capture link of the thing, no callback.
    fn release_all_captures(&self, thing: Guid);
}

/// The port over one implementation per system: every call goes to the system named in the table above.
#[derive(Clone)]
pub struct ServicesPort {
    pub registry: Rc<dyn ThingRegistry>,
    pub cast: Rc<dyn PartyCast>,
    pub movement: Rc<dyn Movement>,
    pub projectiles: Rc<dyn Projectiles>,
    pub items: Rc<dyn Items>,
    pub model: Rc<dyn RenderModel>,
    pub animation: Rc<dyn Animation>,
    pub attachments: Rc<dyn Attachments>,
    pub lights: Rc<dyn DynamicLights>,
    pub particles: Rc<dyn Particles>,
    pub sound: Rc<dyn SoundSurfaces>,
    pub scripts: Rc<dyn ThingScripts>,
}

/// Everything one value can serve (tests, simple engines).
pub trait AllServices:
    ThingRegistry
    + PartyCast
    + Movement
    + Projectiles
    + Items
    + RenderModel
    + Animation
    + Attachments
    + DynamicLights
    + Particles
    + SoundSurfaces
    + ThingScripts
{
}

impl<T> AllServices for T where
    T: ThingRegistry
        + PartyCast
        + Movement
        + Projectiles
        + Items
        + RenderModel
        + Animation
        + Attachments
        + DynamicLights
        + Particles
        + SoundSurfaces
        + ThingScripts
{
}

impl ServicesPort {
    /// Every system served by one value.
    pub fn from_one<T: AllServices + 'static>(s: Rc<T>) -> ServicesPort {
        ServicesPort {
            registry: s.clone(),
            cast: s.clone(),
            movement: s.clone(),
            projectiles: s.clone(),
            items: s.clone(),
            model: s.clone(),
            animation: s.clone(),
            attachments: s.clone(),
            lights: s.clone(),
            particles: s.clone(),
            sound: s.clone(),
            scripts: s,
        }
    }
}

impl ThingPort for ServicesPort {
    fn exists(&self, thing: Guid) -> bool {
        self.registry.exists(thing)
    }
    fn thing_type(&self, thing: Guid) -> i32 {
        self.registry.thing_type(thing)
    }
    fn template_name(&self, thing: Guid) -> String {
        self.registry.template_name(thing)
    }
    fn description_id(&self, thing: Guid) -> Option<String> {
        self.registry.description_id(thing)
    }
    fn set_description_id(&self, thing: Guid, id: &str) {
        self.registry.set_description_id(thing, id)
    }
    fn string_text(&self, id: &str) -> Option<String> {
        self.registry.string_text(id)
    }
    fn location_num(&self, thing: Guid) -> Option<i32> {
        self.registry.location_num(thing)
    }
    fn sector(&self, thing: Guid) -> Option<i32> {
        self.registry.sector(thing)
    }
    fn walk(&self, thing: Guid, list: ThingList, step: Walk) -> Guid {
        self.registry.walk(thing, list, step)
    }
    fn spawn(&self, at: Guid, template: &str) -> Guid {
        self.registry.spawn(at, template)
    }
    fn spawn_near(&self, near: Guid, template: &str, distance: f32, overlap_test: bool) -> Guid {
        self.registry
            .spawn_near(near, template, distance, overlap_test)
    }
    fn remove(&self, thing: Guid) {
        self.registry.remove(thing)
    }
    fn expire_time(&self, thing: Guid) -> i32 {
        self.registry.expire_time(thing)
    }
    fn set_expire_time(&self, thing: Guid, ms: i32) {
        self.registry.set_expire_time(thing, ms)
    }
    fn thing_flags(&self, thing: Guid) -> i32 {
        self.registry.thing_flags(thing)
    }
    fn set_thing_flags(&self, thing: Guid, flags: i32) {
        self.registry.set_thing_flags(thing, flags)
    }
    fn orientation(&self, thing: Guid) -> Vec3 {
        self.registry.orientation(thing)
    }
    fn set_orientation(&self, thing: Guid, angles: Vec3) {
        self.registry.set_orientation(thing, angles)
    }
    fn set_heading(&self, thing: Guid, dx: f32, dy: f32) {
        self.registry.set_heading(thing, dx, dy)
    }
    fn cast_lookup(&self, cast_id: &str) -> Guid {
        self.cast.cast_lookup(cast_id)
    }
    fn move_kind(&self, thing: Guid) -> i32 {
        self.movement.move_kind(thing)
    }
    fn set_move_kind(&self, thing: Guid, kind: i32) {
        self.movement.set_move_kind(thing, kind)
    }
    fn collide_type(&self, thing: Guid) -> i32 {
        self.movement.collide_type(thing)
    }
    fn set_collide_type(&self, thing: Guid, shape: i32) {
        self.movement.set_collide_type(thing, shape)
    }
    fn collide_radius(&self, thing: Guid) -> f32 {
        self.movement.collide_radius(thing)
    }
    fn set_collide_radius(&self, thing: Guid, r: f32) {
        self.movement.set_collide_radius(thing, r)
    }
    fn collide_height(&self, thing: Guid) -> f32 {
        self.movement.collide_height(thing)
    }
    fn set_collide_height(&self, thing: Guid, h: f32) {
        self.movement.set_collide_height(thing, h)
    }
    fn position(&self, thing: Guid) -> Vec3 {
        self.movement.position(thing)
    }
    fn set_position(&self, thing: Guid, pos: Vec3) {
        self.movement.set_position(thing, pos)
    }
    fn velocity(&self, thing: Guid) -> Vec3 {
        self.movement.velocity(thing)
    }
    fn set_velocity(&self, thing: Guid, v: Vec3) {
        self.movement.set_velocity(thing, v)
    }
    fn rot_velocity(&self, thing: Guid) -> Vec3 {
        self.movement.rot_velocity(thing)
    }
    fn set_rot_velocity(&self, thing: Guid, w: Vec3) {
        self.movement.set_rot_velocity(thing, w)
    }
    fn physics_flags(&self, thing: Guid) -> i32 {
        self.movement.physics_flags(thing)
    }
    fn set_physics_flags(&self, thing: Guid, flags: i32) {
        self.movement.set_physics_flags(thing, flags)
    }
    fn move_in_progress(&self, thing: Guid) -> bool {
        self.movement.move_in_progress(thing)
    }
    fn stop_move(&self, thing: Guid) {
        self.movement.stop_move(thing)
    }
    fn num_frames(&self, thing: Guid) -> i32 {
        self.movement.num_frames(thing)
    }
    fn frame(&self, thing: Guid, index: i32) -> Frame {
        self.movement.frame(thing, index)
    }
    fn set_frame_position(&self, thing: Guid, index: i32, pos: Vec3) {
        self.movement.set_frame_position(thing, index, pos)
    }
    fn set_frame_angles(&self, thing: Guid, index: i32, angles: Vec3) {
        self.movement.set_frame_angles(thing, index, angles)
    }
    fn set_frames(&self, thing: Guid, frames: Vec<Frame>) {
        self.movement.set_frames(thing, frames)
    }
    fn reset_movement(&self, thing: Guid) {
        self.movement.reset_movement(thing)
    }
    fn cur_frame(&self, thing: Guid) -> i32 {
        self.movement.cur_frame(thing)
    }
    fn goal_frame(&self, thing: Guid) -> i32 {
        self.movement.goal_frame(thing)
    }
    fn move_to_frame(&self, thing: Guid, frame: i32, speed: f32) {
        self.movement.move_to_frame(thing, frame, speed)
    }
    fn rotate_about(&self, thing: Guid, frame: i32, pivot: Vec3, amounts: Vec3, seconds: f32) {
        self.movement
            .rotate_about(thing, frame, pivot, amounts, seconds)
    }
    fn fire(&self, shooter: Guid, template: &str, aim: Aim, offset: Vec3) -> Guid {
        self.projectiles.fire(shooter, template, aim, offset)
    }
    fn spawn_treasure(&self, at: Guid, class: i32, force: bool) -> Guid {
        self.items.spawn_treasure(at, class, force)
    }
    fn has_model(&self, thing: Guid) -> bool {
        self.model.has_model(thing)
    }
    fn bone_count(&self, thing: Guid) -> i32 {
        self.model.bone_count(thing)
    }
    fn render_flags(&self, thing: Guid) -> i32 {
        self.model.render_flags(thing)
    }
    fn set_render_flags(&self, thing: Guid, flags: i32) {
        self.model.set_render_flags(thing, flags)
    }
    fn set_model(&self, thing: Guid, model: &str) -> bool {
        self.model.set_model(thing, model)
    }
    fn set_alpha(&self, thing: Guid, alpha: f32, ms: f32) {
        self.model.set_alpha(thing, alpha, ms)
    }
    fn set_scale(&self, thing: Guid, scale: Vec3, seconds: f32) {
        self.model.set_scale(thing, scale, seconds)
    }
    fn set_shell(&self, thing: Guid, material: &str, flags: i32, from: f32, to: f32, seconds: f32) {
        self.model
            .set_shell(thing, material, flags, from, to, seconds)
    }
    fn end_shell(&self, thing: Guid) {
        self.model.end_shell(thing)
    }
    fn play_motion(&self, thing: Guid, motion: i32, base: bool, speed: f32) -> i32 {
        self.animation
            .play_script_motion(thing, motion, base, speed)
    }
    fn stop_motion(&self, thing: Guid) {
        self.animation.stop_motion(thing)
    }
    fn stop_action(&self, thing: Guid) {
        self.animation.stop_action(thing)
    }
    fn set_frozen(&self, thing: Guid, frozen: bool) {
        self.animation.set_frozen(thing, frozen)
    }
    fn find_tag(&self, thing: Guid, tag: i32) -> Option<(i32, Vec3)> {
        self.animation.find_tag(thing, tag)
    }
    fn parent(&self, thing: Guid) -> Guid {
        self.attachments.parent(thing)
    }
    fn children(&self, thing: Guid) -> Vec<Guid> {
        self.attachments.children(thing)
    }
    fn attach(&self, parent: Guid, child: Guid, bone: i32, offset: Vec3, flags: i32) {
        self.attachments.attach(parent, child, bone, offset, flags)
    }
    fn detach(&self, child: Guid) {
        self.attachments.detach(child)
    }
    fn has_light(&self, thing: Guid) -> bool {
        self.lights.has_light(thing)
    }
    fn create_light(&self, thing: Guid, light: NewLight) {
        self.lights.create_light(thing, light)
    }
    fn remove_light(&self, thing: Guid) {
        self.lights.remove_light(thing)
    }
    fn intensity(&self, thing: Guid) -> f32 {
        self.lights.intensity(thing)
    }
    fn set_intensity(&self, thing: Guid, v: f32) {
        self.lights.set_intensity(thing, v)
    }
    fn radius(&self, thing: Guid) -> f32 {
        self.lights.radius(thing)
    }
    fn set_radius(&self, thing: Guid, v: f32) {
        self.lights.set_radius(thing, v)
    }
    fn colour(&self, thing: Guid) -> Vec3 {
        self.lights.colour(thing)
    }
    fn set_colour(&self, thing: Guid, rgb: Vec3) {
        self.lights.set_colour(thing, rgb)
    }
    fn material(&self, thing: Guid) -> Option<String> {
        self.lights.material(thing)
    }
    fn set_material(&self, thing: Guid, name: &str) -> bool {
        self.lights.set_material(thing, name)
    }
    fn style(&self, thing: Guid) -> i32 {
        self.lights.style(thing)
    }
    fn set_style(&self, thing: Guid, style: i32) {
        self.lights.set_style(thing, style)
    }
    fn emitter_kind(&self, thing: Guid) -> Option<i32> {
        self.particles.emitter_kind(thing)
    }
    fn emitter_name(&self, thing: Guid) -> String {
        self.particles.emitter_name(thing)
    }
    fn int_member(&self, thing: Guid, m: IntMember) -> i32 {
        self.particles.int_member(thing, m)
    }
    fn set_int_member(&self, thing: Guid, m: IntMember, v: i32) {
        self.particles.set_int_member(thing, m, v)
    }
    fn float_member(&self, thing: Guid, m: FloatMember) -> f32 {
        self.particles.float_member(thing, m)
    }
    fn set_float_member(&self, thing: Guid, m: FloatMember, v: f32) {
        self.particles.set_float_member(thing, m, v)
    }
    fn colour_member(&self, thing: Guid, m: ColourMember) -> u32 {
        self.particles.colour_member(thing, m)
    }
    fn set_colour_member(&self, thing: Guid, m: ColourMember, argb: u32) {
        self.particles.set_colour_member(thing, m, argb)
    }
    fn set_hidden(&self, thing: Guid, hidden: bool) {
        self.particles.set_hidden(thing, hidden)
    }
    fn set_foley(&self, thing: Guid, set: &str) -> bool {
        self.sound.set_foley(thing, set)
    }
    fn play_foley(&self, thing: Guid, event: i32) -> i32 {
        self.sound.play_foley(thing, event)
    }
    fn surface(&self, thing: Guid) -> Surface {
        self.sound.surface(thing)
    }
    fn trigger(&self, thing: Guid, triggerer: i32, trigger_id: i32, params: [f32; 4]) {
        self.scripts.trigger(thing, triggerer, trigger_id, params)
    }
    fn release_all_captures(&self, thing: Guid) {
        self.scripts.release_all_captures(thing)
    }
}
