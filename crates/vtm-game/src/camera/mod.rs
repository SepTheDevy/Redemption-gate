//! The world camera: modes and transitions, the follow camera, camera path playback,
//! cinematic shots, screen overlays, the field of view hand-off and the dump camera record.
//!
//! The camera does not own the world: it asks a [`CameraWorld`] for thing positions, axes, head points and the
//! collision queries, and reports script and UI effects as [`CameraEvent`]s.
//!
//! Status of the parts (see the batch report):
//! * verified against vectors and goldens: game trigonometry, pose and extraction, follow keys and distance law,
//!   path playback, shot directions, fades;
//! * implemented from the spec, unverified: flash, filter, auto-slew, shot kind 0, the party-switch blend, the
//!   blended field of view of shots, the developer path controls;
//! * collision: the queries of `movement` §5 are asked of the world through
//!   [`CameraWorld::follow_sweep`] and [`CameraWorld::shot_line_test`]; a world answers them with
//!   [`crate::sim::collide::query::GeoLevel`] (the sweep with its prop and region tests, the line test with the
//!   collision-tree candidate selection);
//! * mouse look and head look: [`Camera::look_keys`] and [`Camera::look_motion`] (O: `m4/cam_mouselook`,
//!   `m4/cam_headlook`);
//! * not implemented yet: the developer free-camera flight and path editing.

pub mod collision;
pub mod director;
mod film;
pub mod follow;
mod held;
pub mod overlay;
pub mod path;
pub mod pose;
pub mod shot;
pub mod trig;

use crate::anim::pose::HeadSpan;
use vtm_formats::world::ncp;

pub use follow::{Follow, FollowKeys};
pub use held::Source;
pub use overlay::{OverlayQuad, Overlays};
pub use path::{PathCaller, PathError, Playback};
pub use pose::{Angles, Basis, Vec3};

use pose::{add, length, lerp, scale, sub};

/// A thing of the world, as the world layer identifies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ThingId(pub u32);

/// The near plane used for the rendered world and its collision volume.
pub const NEAR: f32 = 10.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Framing {
    Follow,
    Pan,
    Preview,
}

/// What the camera asks of the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeakerPose {
    Standing,
    Seated,
    Reclining,
    Moving,
}

pub trait CameraWorld {
    fn tactical_space(&self) -> Option<collision::Space<'_>> {
        None
    }
    /// The faces of furniture that stands around people. Only the films ask for them.
    fn enclosure(&self) -> Option<&collision::Walls> {
        None
    }
    /// A thing's position; `None` when it does not exist.
    fn thing_position(&self, id: ThingId) -> Option<Vec3>;
    /// A thing's orientation axes; `None` when it does not exist.
    fn thing_basis(&self, id: ThingId) -> Option<Basis>;
    /// The head point H of §8.3: the world position of the thing's `Helmet` attachment point in its current animated
    /// pose, or its position + (0, 0, h) (h = collision height of a cylinder, else collision radius).
    fn head_point(&self, id: ThingId) -> Option<Vec3>;
    /// The world position of the thing's `Helmet` attachment point in its current animated pose; `None` when its
    /// model and motion set define none.
    fn helmet_point(&self, _id: ThingId) -> Option<Vec3> {
        None
    }
    /// The middle of a face that is all there is of somebody, wherever it hangs just now. `None` for everybody with a
    /// body.
    fn bare_face(&self, _id: ThingId) -> Option<Vec3> {
        None
    }
    /// How far its head reaches above and below that point, with a crown or a hat that belongs to its model.
    fn head_span(&self, _id: ThingId) -> Option<HeadSpan> {
        None
    }
    /// Whether the face of its model looks over the back of the thing.
    fn built_backwards(&self, _id: ThingId) -> bool {
        false
    }
    /// The location's viewer thing.
    fn viewer(&self) -> Option<ThingId>;
    /// The current controlled thing.
    fn controlled(&self) -> Option<ThingId>;
    /// §6.6: the follow camera's query of `movement` §5 (`GeoLevel::sweep`): a sphere of `radius` swept from
    /// `from` along `dir` (−f as built, not normalised) over `length`, against the level surfaces, the props with
    /// `THING_FLAG_CAMERABLOCK` and the `REGION_CAMERACLIP` regions, starting from the sector of `followed`.
    /// Returns the distance of the nearest hit that stops the camera; `None` when nothing does.
    fn follow_sweep(
        &self,
        followed: Option<ThingId>,
        from: Vec3,
        dir: Vec3,
        length: f32,
        radius: f32,
    ) -> Option<f32>;
    /// §8.6: the shot camera's line test of `movement` §5.3 (`GeoLevel::line_test`): level surfaces only, from
    /// `from` along the unit `dir` over `length`, starting from the sector of the shot's target A. Returns
    /// the distance of the first hit; `None` when clear.
    fn shot_line_test(
        &self,
        target: Option<ThingId>,
        from: Vec3,
        dir: Vec3,
        length: f32,
    ) -> Option<f32>;
    /// `world` §5.1 rev 14: the sector whose hull contains `p`, `kept` first when its
    /// hull contains it, else the first one in `.nil` order; `None` when no hull contains it.
    fn sector_containing(&self, _p: Vec3, _kept: Option<usize>) -> Option<usize> {
        None
    }
    /// A thing's sector; `None` when it does not exist or has none.
    fn thing_sector(&self, _id: ThingId) -> Option<usize> {
        None
    }
}

/// The camera mode as the dump names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CameraMode {
    Follow,
    Path,
    Shot,
    Free,
    /// The head-look camera.
    Other,
}

impl CameraMode {
    /// The dump name.
    pub fn dump_name(self) -> &'static str {
        match self {
            CameraMode::Follow => "follow",
            CameraMode::Path => "path",
            CameraMode::Shot => "shot",
            CameraMode::Free => "free",
            CameraMode::Other => "other",
        }
    }
}

/// Effects of camera calls and updates on the script host and the UI.
#[derive(Clone, Debug, PartialEq)]
pub enum CameraEvent {
    /// `pathended(viewer)` to the remembered script instance, raised inside the camera update.
    PathEnded(PathCaller),
    /// Shot mode entered: close the advancement screen and the status-bar panes, hide the cursor, clear the
    /// viewer's model highlight flags.
    EnteredShot,
    /// Back to follow from path or shot: show the cursor, open the status bar pane again.
    Released,
    /// The end of a shot (`CodexCamera.Release`, `Codex.EndCutscene`) made in shot mode or during a path, the only
    /// event that clears the world camera's full-detail mark; entering
    /// shot mode ([`CameraEvent::EnteredShot`]) sets it.
    ShotEnded,
    /// A message for the in-game log.
    Log(String),
    /// Head look entered (`false`: the cursor is hidden) or left (`true`: the cursor is shown again).
    Cursor(bool),
}

/// The look keys of one frame, as the caller's key rule lets them through (no pane holding the cursor;
/// for head look also the viewer not barred from control).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LookKeys {
    /// NUMPAD5, X or the fifth mouse button held.
    pub mouse_look: bool,
    /// Z or the fourth mouse button held.
    pub head_look: bool,
}

/// Height of the head-look eye above a viewer without a `Helmet` point.
pub const HEAD_LOOK_HEIGHT: f32 = 128.0;
/// Pitch limits of the head look, degrees.
pub const HEAD_PITCH_LIMIT: f32 = 80.0;

/// The real-time and game-time deltas of one frame, in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameDelta {
    pub real_ms: u32,
    pub game_ms: u32,
}

impl FrameDelta {
    pub fn new(real_ms: u32, game_ms: u32) -> FrameDelta {
        FrameDelta { real_ms, game_ms }
    }

    /// Δr in seconds.
    pub fn real_s(&self) -> f32 {
        self.real_ms as f32 / 1000.0
    }

    /// Δg in seconds.
    pub fn game_s(&self) -> f32 {
        self.game_ms as f32 / 1000.0
    }
}

/// Field of view in follow and path mode and after a location start.
pub const DEFAULT_FOV: f32 = 80.0;

/// The default shot of `SetupCutscene`/`SetupOneShot`: kind, rise, step, mirror, blend in seconds.
pub const DEFAULT_SHOT: (u8, u8, u8, bool, f32) = (6, 1, 2, false, 0.1);

/// The dump camera record, unrounded. `path` is always null.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraRecord {
    pub pos: Vec3,
    pub ori: Angles,
    pub mode: CameraMode,
    pub target: Option<ThingId>,
}

impl CameraRecord {
    /// `pos` rounded to 1/1000 as the dump writes it.
    pub fn pos_rounded(&self) -> [f64; 3] {
        self.pos.map(|v| pose::round3(v.into()))
    }
}

/// How scenes are filmed. Without it the camera behaves as the original one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cinema {
    /// Travelling and the unrest of a camera carried by hand, 0 to 1.
    pub motion: f32,
}

/// Where the picture is sharp, for the renderer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focus {
    /// Along the view direction, in world units.
    pub distance: f32,
    /// 0 = everything is sharp, 1 = the softest background of a close view.
    pub softness: f32,
}

/// The started shot.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ActiveShot {
    kind: u8,
    rise: u8,
    step: u8,
    mirror: bool,
    /// `None` for kind 0 or a shot without usable geometry: the pose freezes.
    geometry: Option<shot::Geometry>,
}

/// A cached kind geometry with the target positions it was computed from.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cached {
    geometry: shot::Geometry,
    a: Vec3,
    b: Option<Vec3>,
}

/// Shot-mode state.
#[derive(Clone, Debug, Default, PartialEq)]
struct ShotState {
    a: Option<ThingId>,
    b: Option<ThingId>,
    cache: [Option<Cached>; 10],
    active: Option<ActiveShot>,
    blend_from: (Vec3, Vec3),
    blend_total_ms: f32,
    blend_ms: f32,
    /// The takes of the running line.
    film: film::Film,
}

/// The world camera.
#[derive(Clone, Debug)]
pub struct Camera {
    mode: CameraMode,
    eye: Vec3,
    angles: Angles,
    basis: Basis,
    /// The look point: the follow target point, the path eye, or the shot look point.
    look: Vec3,
    fov: f32,
    fov_goal: f32,
    follow: Follow,
    follow_height: f32,
    melee_offset: Vec3,
    opponent: Option<Vec3>,
    melee_width: f32,
    melee_tilt: f32,
    aspect: f32,
    pan_from: Option<Vec3>,
    safe_pivot: Option<Vec3>,
    framing: Framing,
    cutaway: bool,
    previous_orbit: Option<(f32, f32)>,
    path: Option<Playback>,
    shot: ShotState,
    overlays: Overlays,
    /// The real-time millisecond accumulator and game time.
    real_ms: u64,
    game_ms: u64,
    last: FrameDelta,
    events: Vec<CameraEvent>,
    /// The sector the camera keeps from frame to frame: the world draw's walk
    /// starts in it.
    sector: Option<usize>,
    cinema: Option<Cinema>,
    director: director::Director,
    /// Who should be sharp while an original camera track runs.
    star: Option<ThingId>,
    focus: Option<Focus>,
    /// The last picture of a film, while a scene goes on without one.
    held: Option<held::Held>,
}

impl Default for Camera {
    fn default() -> Camera {
        Camera::new()
    }
}

impl Camera {
    /// A camera before any location: follow mode, identity orientation, eye at the origin.
    pub fn new() -> Camera {
        Camera {
            mode: CameraMode::Follow,
            eye: [0.0; 3],
            angles: Angles::default(),
            basis: Basis::IDENTITY,
            look: [0.0; 3],
            fov: DEFAULT_FOV,
            fov_goal: DEFAULT_FOV,
            follow: Follow::default(),
            follow_height: follow::TARGET_HEIGHT,
            melee_offset: [0.; 3],
            opponent: None,
            melee_width: 1.,
            melee_tilt: 0.,
            aspect: 16. / 9.,
            pan_from: None,
            safe_pivot: None,
            framing: Framing::Follow,
            cutaway: false,
            previous_orbit: None,
            path: None,
            shot: ShotState::default(),
            overlays: Overlays::default(),
            real_ms: 0,
            game_ms: 0,
            last: FrameDelta::default(),
            events: Vec::new(),
            sector: None,
            cinema: None,
            director: director::Director::default(),
            star: None,
            focus: None,
            held: None,
        }
    }

    /// The camera's sector: the start of the world draw's sector walk. `None` before
    /// any location.
    pub fn sector(&self) -> Option<usize> {
        self.sector
    }

    /// §5.1 rev 14: at the end of every camera update the eye is tested: the kept sector stays while its hull
    /// contains the eye; otherwise the first sector whose hull contains it becomes the camera's; when none does
    /// (a blended shot passing through solid ground, an eye outside the level) the kept sector stays.
    fn retest_sector(&mut self, world: &dyn CameraWorld) {
        // A tactical lens may be above the roof or behind a wall. Starting
        // the portal walk from that room would reveal its occupants and
        // clip the party. Use the actual aim point's sector instead.
        let sample = self.tactical_focus().unwrap_or(self.eye);
        if let Some(s) = world.sector_containing(sample, self.sector) {
            self.sector = Some(s);
        }
    }

    /// §5.1 rev 14: a new follow target sets the camera's sector to the target's sector; a camera without one starts
    /// in the level's first sector.
    fn sector_of_target(&mut self, world: &dyn CameraWorld) {
        self.sector = match self.follow.target {
            Some(t) => world.thing_sector(t).or(self.sector),
            None => Some(0),
        };
    }

    // ----------------------------------------------------------------------------------------------------------
    // State access.

    /// The mode of the picture on the screen. A picture that [stays](Camera::part) is still one of a shot.
    pub fn mode(&self) -> CameraMode {
        if self.holds() {
            return CameraMode::Shot;
        }
        self.mode
    }

    /// The eye E.
    pub fn eye(&self) -> Vec3 {
        self.eye
    }

    /// The orientation: the matrix the view transform uses.
    pub fn basis(&self) -> Basis {
        self.basis
    }

    /// The camera's Euler angles.
    pub fn angles(&self) -> Angles {
        self.angles
    }

    /// The horizontal field of view in degrees.
    pub fn fov(&self) -> f32 {
        if let Some(last) = self.held() {
            return last.fov;
        }
        if self.melee_width == 1. {
            return self.fov;
        }
        // The lens is horizontal. Preserve the vertical view on wide
        // displays in the renderer, the mouse ray and the HUD projection.
        2. * ((self.fov * 0.5).to_radians().tan() * self.melee_width)
            .atan()
            .to_degrees()
    }

    /// Reserve part of the view for the extra action rows. Both the renderer
    /// and the mouse ray use the adjusted basis and horizontal field of view.
    pub fn set_mines_viewport(&mut self, (width, height): (u32, u32), covered: f32) {
        let aspect = width.max(1) as f32 / height.max(1) as f32;
        self.aspect = aspect;
        let extra = covered.clamp(0., 0.22);
        self.melee_width = (aspect * 9. / 16.).clamp(1., 2.) * (1. + extra);
        let tangent = (self.fov() * 0.5).to_radians().tan() / aspect;
        self.melee_tilt = (extra * tangent).atan().to_degrees().min(8.);
    }

    /// Conversation shots use the original 4:3 vertical framing. Add room on
    /// the sides of wider screens without cropping the speaker's head.
    pub fn set_dialogue_viewport(&mut self, (width, height): (u32, u32)) {
        let aspect = width.max(1) as f32 / height.max(1) as f32;
        self.aspect = aspect;
        self.melee_width = (aspect * 3. / 4.).clamp(1., 2.5);
        self.melee_tilt = 0.;
    }

    /// How much wider than its lens the picture is.
    pub fn shape(&self) -> f32 {
        self.melee_width
    }

    pub fn follow(&self) -> &Follow {
        &self.follow
    }

    pub fn path(&self) -> Option<&Playback> {
        self.path.as_ref()
    }

    pub fn overlays(&self) -> &Overlays {
        &self.overlays
    }

    /// The real-time millisecond accumulator.
    pub fn real_ms(&self) -> u64 {
        self.real_ms
    }

    /// Takes the events raised since the last call.
    pub fn take_events(&mut self) -> Vec<CameraEvent> {
        std::mem::take(&mut self.events)
    }

    /// The dump camera record.
    pub fn record(&self) -> CameraRecord {
        let target = match self.mode {
            CameraMode::Follow => self.follow.target,
            CameraMode::Shot => self.shot.a,
            _ => None,
        };
        CameraRecord {
            pos: self.eye,
            ori: self.basis.angles(),
            mode: self.mode,
            target,
        }
    }

    /// The overlay quads of one drawn frame; `light_style_1` = the current value of light style 1.
    pub fn draw_overlays(&mut self, light_style_1: f32) -> Vec<OverlayQuad> {
        self.overlays.draw(light_style_1)
    }

    /// The current fade level.
    pub fn fade_level(&self) -> f32 {
        self.overlays.fade_level()
    }

    /// Takes over the fade level another camera left (§9.1 rev 10: a location start removes the overlays but keeps
    /// the fade level; the engine gives each location's world a camera of its own).
    pub fn keep_fade_level(&mut self, level: f32) {
        self.overlays.set_fade_level(level);
    }

    /// The fade level back to "none".
    pub fn reset_fade(&mut self) {
        self.overlays.reset_fade();
    }

    // ----------------------------------------------------------------------------------------------------------
    // Transitions.

    fn reset_follow(&mut self, world: &dyn CameraWorld, target: Option<ThingId>) {
        let autoslew = self.follow.autoslew.enabled;
        self.follow = Follow::default();
        self.follow.autoslew.enabled = autoslew;
        self.follow.target = target;
        self.follow.yaw = viewer_yaw(world);
        self.sector_of_target(world);
    }

    /// The pose of a camera not updated since its location's scene began: the origin, unturned. A fresh location's
    /// camera has it; a teleport into the current location gives it too (O: `m6/teleport_probe18` camera records at
    /// t = 236 and 257, the checkpoints after the arrivals, `natives seq` §6.6).
    pub fn clear_pose(&mut self) {
        self.eye = [0.0; 3];
        self.basis = Basis::IDENTITY;
    }

    /// A location's scene begins: with a viewer thing, the follow defaults behind it; without one, free mode.
    /// Also the restart of a location with a changed scene. All overlays are removed and the overlay id counter is
    /// reset; the fade level is kept (rev 10).
    pub fn begin_location(&mut self, world: &dyn CameraWorld) {
        self.overlays.reset();
        self.held = None;
        self.path = None;
        self.shot = ShotState::default();
        self.fov = DEFAULT_FOV;
        self.fov_goal = DEFAULT_FOV;
        match world.viewer() {
            Some(v) => {
                self.reset_follow(world, Some(v));
                self.mode = CameraMode::Follow;
            }
            None => {
                // §5.1 rev 14: a camera without a follow target starts in the level's first sector.
                self.mode = CameraMode::Free;
                self.sector = Some(0);
            }
        }
    }

    /// The return to follow of §6.9 (also on a UI reset and when a book or shop opens in head look, §5): the
    /// followed thing becomes the controlled thing, pitch 330, field of view 80, d = g = 300, cursor shown; the yaw
    /// is kept.
    pub fn reset_ui(&mut self, world: &dyn CameraWorld) {
        self.enter_follow(world);
        self.events.push(CameraEvent::Released);
    }

    fn enter_follow(&mut self, world: &dyn CameraWorld) {
        self.mode = CameraMode::Follow;
        self.held = None;
        self.path = None;
        let target = world.controlled();
        if target != self.follow.target {
            self.follow.target = target;
            self.sector_of_target(world);
        }
        self.follow.blend = None;
        self.follow.pitch = follow::DEFAULT_PITCH;
        self.fov = DEFAULT_FOV;
        self.fov_goal = DEFAULT_FOV;
        self.follow.dist = follow::RELEASE_DIST;
        self.follow.goal = follow::RELEASE_DIST;
    }

    /// `CodexCamera.Release(viewer)` and `Codex.EndCutscene(viewer, _)`: from path or shot mode, the
    /// release state; otherwise nothing. Rev 15: the call sets the camera's sector to the followed
    /// thing's sector at once, also when the followed thing is unchanged; the eye stays until the next camera update.
    pub fn release(&mut self, world: &dyn CameraWorld) {
        if !matches!(self.mode, CameraMode::Path | CameraMode::Shot) {
            return;
        }
        self.director.reset();
        self.focus = None;
        self.star = None;
        self.follow.yaw = viewer_yaw(world);
        self.enter_follow(world);
        self.sector_of_target(world);
        self.events.push(CameraEvent::ShotEnded);
        self.events.push(CameraEvent::Released);
    }

    /// The developer free camera: the pose is held. Its flight keys and path editing are not implemented.
    pub fn enter_free(&mut self) {
        self.mode = CameraMode::Free;
        self.held = None;
    }

    /// Changes the followed thing (party member switch, §6.2): a thing at most 1000 units away blends the target
    /// point for 100 ms. A switch by a key is made in the frame's input step, before its camera update, so that update is
    /// the blend's first step (weight 0, O rev 9) or, without a blend, already shows the new thing's pose (rev 12).
    pub fn set_followed(&mut self, world: &dyn CameraWorld, id: ThingId) {
        let prev = self.follow.target.filter(|&p| p != id);
        let changed = self.follow.target != Some(id);
        self.follow.target = Some(id);
        if changed {
            self.sector_of_target(world);
        }
        self.follow.blend = None;
        let (Some(p), Some(new)) = (
            prev.and_then(|p| world.thing_position(p)),
            world.thing_position(id),
        ) else {
            return;
        };
        if length(sub(new, p)) <= follow::SWITCH_BLEND_MAX_DIST {
            self.follow.blend = Some(follow::SwitchBlend {
                from: add(p, [0.0, 0.0, follow::TARGET_HEIGHT]),
                remaining_ms: follow::SWITCH_BLEND_MS,
            });
        }
    }

    /// A nearby visible opponent, for the next tactical camera update.
    pub fn frame_opponent(&mut self, chest: Option<Vec3>) {
        self.opponent = chest;
    }

    /// The option `AutoSlew`.
    pub fn set_autoslew(&mut self, on: bool) {
        self.follow.autoslew.enabled = on;
    }

    // ----------------------------------------------------------------------------------------------------------
    // Keys.

    /// The follow keys of this frame, before the camera update. The caller applies the gameplay key rule.
    pub fn gameplay_keys(&mut self, keys: &FollowKeys, delta: FrameDelta) {
        self.follow.keys(keys, delta.game_s());
    }

    /// The screen-edge strip test of the frame: only in follow mode; in any other
    /// mode no test is made and the last result stands. `cursor`: the cursor on the virtual screen; `motion`: the
    /// frame's mouse movement (mickeys, dy positive down); `mouse_pitch`: the option `MousePitch`.
    pub fn edge_strips(&mut self, cursor: (f32, f32), motion: (i32, i32), mouse_pitch: bool) {
        if self.mode == CameraMode::Follow {
            let strips = follow::EdgeStrips::of(cursor.0, cursor.1);
            self.follow
                .strip_test(strips, motion.0, motion.1, mouse_pitch);
        }
    }

    /// The UI update of the frame: the rotation rates are cleared unless the last screen-edge strip
    /// test found the cursor in a strip.
    pub fn ui_update(&mut self) {
        if !self.follow.in_strip {
            self.follow.rate_pitch = 0.0;
            self.follow.rate_yaw = 0.0;
        }
    }

    /// The look keys of a frame, before the camera update: head look begins from follow mode while
    /// its keys are held and ends (the return of §6.9) when they are released. Returns whether the frame's mouse
    /// movement turns the camera (head look, or mouse look in follow mode) instead of moving the cursor; the caller
    /// then hands the movement to [`Camera::look_motion`].
    pub fn look_keys(&mut self, world: &dyn CameraWorld, keys: LookKeys) -> bool {
        if self.mode == CameraMode::Other && !keys.head_look {
            // §6.9: back to follow; the yaw is kept from the head look.
            self.enter_follow(world);
            self.events.push(CameraEvent::Cursor(true));
        } else if self.mode == CameraMode::Follow && keys.head_look {
            self.mode = CameraMode::Other;
            self.events.push(CameraEvent::Cursor(false));
        }
        match self.mode {
            CameraMode::Other => true,
            CameraMode::Follow => keys.mouse_look,
            _ => false,
        }
    }

    /// The frame's mouse movement in counts (dy positive down) when [`Camera::look_keys`] gave it to the camera:
    /// head look turns the view from the viewer's head, mouse look the follow camera.
    pub fn look_motion(&mut self, dx: i32, dy: i32) {
        if (dx, dy) == (0, 0) {
            return;
        }
        let (dx, dy) = (dx as f32, dy as f32);
        let f = &mut self.follow;
        match self.mode {
            CameraMode::Other => {
                let pitch = (trig::normalise180(f.pitch) - dy / 2.0)
                    .clamp(-HEAD_PITCH_LIMIT, HEAD_PITCH_LIMIT);
                f.pitch = trig::normalise360(pitch);
                f.yaw = trig::normalise360(f.yaw - dx / 2.0);
            }
            CameraMode::Follow => {
                f.pitch = trig::normalise360(
                    (f.pitch - dy / 2.0).clamp(follow::PITCH_MIN, follow::PITCH_MAX),
                );
                f.yaw = trig::normalise360(f.yaw + trig::normalise360(-dx / 2.0));
            }
            _ => {}
        }
    }

    /// Developer path speed keys: `steps` = +1 per frame EQUALS is held, −1 per frame
    /// MINUS is held.
    pub fn dev_path_speed(&mut self, steps: i32) {
        if self.mode == CameraMode::Path
            && let Some(p) = &mut self.path
        {
            p.change_speed(20.0 * steps as f32);
        }
    }

    /// Developer ESCAPE in path mode: the path is finished at once, the mode becomes shot with the pose kept,
    /// and the script receives `pathended` (not on a network client: `notify` false).
    pub fn dev_finish_path(&mut self, notify: bool) {
        if self.mode != CameraMode::Path {
            return;
        }
        if let Some(p) = self.path.take()
            && notify
        {
            self.events.push(CameraEvent::PathEnded(p.caller));
        }
        self.mode = CameraMode::Shot;
        self.shot.active = None;
    }

    // ----------------------------------------------------------------------------------------------------------
    // Paths.

    fn enter_shot(&mut self) {
        // Until the new film shows something, the picture before stays as it is.
        if let Some(last) = self.held.take() {
            self.fov = last.lens;
            self.fov_goal = last.lens;
        }
        if self.mode == CameraMode::Shot {
            return;
        }
        self.events.push(CameraEvent::EnteredShot);
        self.mode = CameraMode::Shot;
        self.path = None;
        self.shot.a = None;
        self.shot.b = None;
        self.shot.active = None;
        self.shot.film.clear();
        self.shot.blend_ms = 0.0;
        self.shot.blend_total_ms = 0.0;
    }

    /// `CodexCamera.PlayPath(viewer, instance, file, speed)` with the path as [`path::load`] read it.
    pub fn play_path(
        &mut self,
        loaded: Result<ncp::Path, PathError>,
        speed: f32,
        caller: PathCaller,
    ) -> bool {
        self.enter_shot();
        self.shot.film.clear();
        self.director.interrupted();
        self.focus = None;
        match loaded {
            Ok(p) if !p.keys.is_empty() && p.keys.len() <= ncp::MAX_KEYS as usize => {
                let mut play = Playback::new(p, speed, caller);
                play.soft_stop = self.cinema.is_some();
                self.path = Some(play);
                self.fov = DEFAULT_FOV;
                self.fov_goal = DEFAULT_FOV;
                self.mode = CameraMode::Path;
                true
            }
            Ok(_) => {
                self.events
                    .push(CameraEvent::Log("camera path: bad key count".into()));
                false
            }
            Err(e) => {
                self.events.push(CameraEvent::Log(e.to_string()));
                false
            }
        }
    }

    // ----------------------------------------------------------------------------------------------------------
    // Shots.

    /// `CodexCamera.SetupCutscene(viewer, A, B)`: with an existing A, shot mode with targets A and B (B absent
    /// or not existing: a one-target shot), all shot geometry forgotten, then the default shot.
    pub fn setup_cutscene(&mut self, world: &dyn CameraWorld, a: ThingId, b: Option<ThingId>) {
        if world.thing_position(a).is_none() {
            return;
        }
        self.enter_shot();
        self.shot.a = Some(a);
        self.shot.b = b.filter(|&b| world.thing_position(b).is_some());
        self.shot.cache = Default::default();
        let (kind, rise, step, mirror, blend) = DEFAULT_SHOT;
        self.set_shot(world, kind, rise, step, mirror, blend);
    }

    /// `CodexCamera.SetupOneShot(A)`.
    /// Frame a speaking actor from the listener's side. In narrow streets,
    /// choose a clear angle before shortening the lens-to-actor distance.
    pub fn frame_dialogue(
        &mut self,
        world: &dyn CameraWorld,
        actor: ThingId,
        listener: ThingId,
        crowd: &[ThingId],
        pose: SpeakerPose,
    ) {
        let line = director::Line {
            actor,
            listener: Some(listener),
            crowd,
            pose,
            ms: 4000,
            begun: 0,
            cut: false,
            beat: director::Beat::Line,
            layout: self.layout(0.),
            reading: &Default::default(),
            next: None,
            last: false,
            progress: 0.5,
            mentions: &[],
            wish: None,
            orders: &[],
        };
        if self.direct(world, &line) {
            return;
        }
        let Some(origin) = world.thing_position(actor) else {
            return;
        };
        let mut focus = world.head_point(actor).unwrap_or(origin);
        let height = focus[2] - origin[2];
        if !(63.0..=185.0).contains(&height) || length(sub(focus, origin)) > 208. {
            focus = add(origin, [0., 0., 112.]);
        }
        let seated = pose == SpeakerPose::Seated;
        let reclining = pose == SpeakerPose::Reclining;
        let moving = pose == SpeakerPose::Moving;
        let reach = if moving { 187. } else { 118. };
        if moving {
            focus = add(origin, [0., 0., 74.]);
        } else if reclining {
            focus = add(origin, [0., 0., 12.]);
        } else {
            focus[2] -= if seated { 38. } else { 13. };
        }
        let mut axis = world
            .thing_position(listener)
            .map_or([0.; 3], |p| sub(p, origin));
        axis[2] = 0.;
        if length(axis) < 8. {
            axis = world.thing_basis(actor).unwrap_or_default().forward;
            axis[2] = 0.;
        }
        if length(axis) < 0.1 {
            axis = [0., 1., 0.];
        }
        let axis = pose::normalise(axis);
        let mut best = (f32::NEG_INFINITY, axis, 90.);
        for turn in [
            28., -28., 45., -45., 0., 64., -64., 85., -85., 120., -120., 180.,
        ] {
            let mut dir = shot::rot_z(axis, if seated { turn * 0.1 } else { turn });
            dir[2] = if reclining {
                1.15
            } else if moving {
                0.42
            } else {
                0.045
            };
            let dir = pose::normalise(dir);
            let d = world
                .shot_line_test(Some(actor), focus, dir, reach + 10.)
                .map_or(reach, |n| (n - 12.).clamp(0., reach));
            if d < 25. {
                continue;
            }
            let mut score =
                d - (turn.abs() - if reclining || moving { 80. } else { 24. }).abs() * 0.58;
            for &id in crowd {
                if id == actor {
                    continue;
                }
                let Some(p) = world.thing_position(id) else {
                    continue;
                };
                if p[2] > focus[2] + 30. || p[2] + 164. < focus[2] {
                    continue;
                }
                let v = sub(p, origin);
                let along = v[0] * dir[0] + v[1] * dir[1];
                if along > 0. && along < d + 24. {
                    let across = (v[0] * dir[1] - v[1] * dir[0]).abs();
                    score -= (64. - across).max(0.) * 5.;
                }
            }
            if score > best.0 {
                best = (score, dir, d);
            }
        }
        let (_, dir, d) = best;
        self.enter_shot();
        self.shot.film.clear();
        self.focus = None;
        self.shot.a = Some(actor);
        self.shot.b = None;
        self.shot.cache = Default::default();
        self.shot.blend_ms = 0.;
        self.fov = if reclining || moving { 73. } else { 52. };
        self.fov_goal = self.fov;
        self.shot.active = Some(ActiveShot {
            kind: 6,
            rise: 2,
            step: 0,
            mirror: false,
            geometry: Some(shot::Geometry {
                fov: self.fov,
                aim: focus,
                centre: focus,
                dir: [dir[0], dir[1], dir[2] - 0.1],
                near: d,
                far: d,
                ramp: [d; 5],
            }),
        });
        self.shot_pose(world, 0.);
    }

    pub fn setup_one_shot(&mut self, world: &dyn CameraWorld, a: ThingId) {
        self.setup_cutscene(world, a, None);
    }

    /// How scenes are filmed from now on; `None` for the original camera.
    pub fn set_cinema(&mut self, cinema: Option<Cinema>) {
        self.cinema = cinema;
    }
    pub fn cinema(&self) -> Option<Cinema> {
        self.cinema
    }
    /// The person who stays sharp while an original camera track runs.
    pub fn set_star(&mut self, star: Option<ThingId>) {
        self.star = star;
    }
    /// What the renderer draws sharp; `None` outside scenes.
    pub fn focus(&self) -> Option<Focus> {
        if let Some(last) = self.held() {
            return last.focus;
        }
        self.focus
            .filter(|_| matches!(self.mode, CameraMode::Shot | CameraMode::Path))
    }
    /// The running take, and how long it has been on the screen.
    pub fn take(&self) -> Option<(director::Take, f32)> {
        (self.mode == CameraMode::Shot).then(|| self.shot.film.now())?
    }
    /// Whether the running take shows the one it was made for, with none of the `crowd` in front.
    pub fn shows_subject(&self, world: &dyn CameraWorld, crowd: &[ThingId]) -> bool {
        let Some((take, _)) = self.take() else {
            return true;
        };
        let aspect = self.aspect.max(1.2);
        director::shows(world, &self.picture(), aspect, take.subject, crowd)
    }
    /// In how many milliseconds the next cut is due, and whether it will show the one it was made for with none of the
    /// `crowd` in front. All takes of a line are planned when it begins, and people walk while someone speaks.
    pub fn coming(&self, world: &dyn CameraWorld, crowd: &[ThingId]) -> Option<(f32, bool)> {
        self.take()?;
        let motion = self.cinema.map_or(0., |c| c.motion).min(1.);
        let (ms, take, frame) = self.shot.film.coming(world, motion, self.aspect)?;
        let aspect = self.aspect.max(1.2);
        let clear = director::shows(world, &frame, aspect, take.subject, crowd);
        Some((ms, clear))
    }
    /// Those of the `crowd` whose heads the take on the screen shows past the walls, and where the heads are.
    pub fn in_picture(&self, world: &dyn CameraWorld, crowd: &[ThingId]) -> Vec<(ThingId, Vec3)> {
        if self.on_screen().is_none() {
            return Vec::new();
        }
        let (frame, aspect) = (self.picture(), self.aspect.max(1.2));
        (crowd.iter())
            .filter_map(|&id| Some((id, director::seen(world, &frame, aspect, id)?)))
            .collect()
    }
    fn picture(&self) -> director::Frame {
        let fov = self.held().map_or(self.fov, |last| last.lens);
        let half = (fov * 0.5).to_radians().tan() * 0.75;
        director::Frame {
            eye: self.eye,
            look: self.look,
            lens: 2. * half.atan().to_degrees(),
            roll: 0.,
        }
    }
    /// The free part of the picture above a text that covers `foot` of the height.
    pub fn layout(&self, foot: f32) -> director::Layout {
        director::Layout {
            aspect: self.aspect.max(1.2),
            foot,
        }
    }

    /// Film one line of a conversation. Returns false when scenes use the original camera or no view was found.
    pub fn direct(&mut self, world: &dyn CameraWorld, line: &director::Line) -> bool {
        !self.film_line(world, line).is_empty() || self.cinema.is_some() && self.take().is_some()
    }

    /// The same, and the new takes. Without new ones the running take goes on.
    pub fn film_line(
        &mut self,
        world: &dyn CameraWorld,
        line: &director::Line,
    ) -> Vec<director::Take> {
        if self.cinema.is_none() {
            return Vec::new();
        }
        let now = self.take();
        let takes = self.director.direct(world, line, now);
        if takes.is_empty() && now.is_none() {
            return takes;
        }
        self.enter_shot();
        self.shot.a = Some(line.actor);
        self.shot.b = None;
        self.shot.active = None;
        self.shot.cache = Default::default();
        self.shot.blend_ms = 0.;
        self.shot.film.next_line(&takes);
        self.film_pose(world, 0.);
        self.retest_sector(world);
        takes
    }

    /// `Codex.BeginCutscene(viewer, _)`: shot mode without targets; the pose freezes until a shot is set up.
    pub fn begin_cutscene(&mut self) {
        self.enter_shot();
        self.shot.film.clear();
        self.shot.a = None;
        self.shot.b = None;
        self.shot.active = None;
    }

    /// `CodexCamera.SetShot(viewer, kind, rise, step, mirror, blend)`: only in shot mode and for kind
    /// 0–9, rise 0–4, step 0–4. Performs one complete camera update at once.
    pub fn set_shot(
        &mut self,
        world: &dyn CameraWorld,
        kind: u8,
        rise: u8,
        step: u8,
        mirror: bool,
        blend_s: f32,
    ) {
        if self.mode != CameraMode::Shot || kind > 9 || rise > 4 || step > 4 {
            return;
        }
        let geometry = if kind == 0 {
            None
        } else {
            self.shot_geometry(world, kind)
        };
        if let Some(g) = &geometry {
            self.fov_goal = g.fov.clamp(0.0, 360.0);
        }
        self.shot.film.clear();
        self.focus = None;
        self.shot.active = Some(ActiveShot {
            kind,
            rise,
            step,
            mirror,
            geometry,
        });
        self.shot.blend_from = (self.look, self.eye);
        let blend_ms = (blend_s * 1000.0).trunc().max(0.0);
        self.shot.blend_total_ms = blend_ms;
        self.shot.blend_ms = blend_ms;
        let last = self.last;
        self.step(world, last);
    }

    /// `ShotType(v)`, `ShotAngle(v)`: nothing.
    pub fn shot_type(&mut self, _v: i32) {}

    pub fn shot_angle(&mut self, _v: i32) {}

    fn shot_geometry(&mut self, world: &dyn CameraWorld, kind: u8) -> Option<shot::Geometry> {
        let a_id = self.shot.a?;
        let a_pos = world.thing_position(a_id)?;
        let b_id = self.shot.b;
        let mut b_pos = b_id.and_then(|b| world.thing_position(b));
        if b_id.is_some() && b_pos.is_none() {
            // B has ceased to exist: A takes its place in kinds 7 and 9; in the other two-target kinds the
            // spec does not say (reported as open), the pose freezes.
            if matches!(kind, 7 | 9) {
                b_pos = Some(a_pos);
            } else {
                return None;
            }
        }
        let slot = usize::from(kind);
        if let Some(c) = &self.shot.cache[slot] {
            let moved = |from: Vec3, to: Vec3| length(sub(to, from)) > 1.0;
            let b_moved = match (c.b, b_pos) {
                (Some(x), Some(y)) => moved(x, y),
                (None, None) => false,
                _ => true,
            };
            if !moved(c.a, a_pos) && !b_moved {
                return Some(c.geometry);
            }
        }
        let target = |id: ThingId, pos: Vec3| -> Option<shot::Target> {
            let basis = world.thing_basis(id).unwrap_or_default();
            Some(shot::Target {
                pos,
                head: world.head_point(id)?,
                right: basis.right,
                forward: basis.forward,
            })
        };
        let ta = target(a_id, a_pos)?;
        let g = match (b_id, b_pos) {
            (Some(b), Some(pos)) => {
                let tb = if world.thing_position(b).is_some() {
                    target(b, pos)?
                } else {
                    ta
                };
                shot::two_targets(kind, &ta, &tb)?
            }
            _ => shot::one_target(kind, &ta)?,
        };
        self.shot.cache[slot] = Some(Cached {
            geometry: g,
            a: a_pos,
            b: b_pos,
        });
        Some(g)
    }

    // ----------------------------------------------------------------------------------------------------------
    // Overlays.

    /// `CodexCamera.AddFade(viewer, a, b, sec, back)` → id (0 when 8 overlays exist).
    pub fn add_fade(&mut self, a: f32, b: f32, sec: f32, back: bool) -> u32 {
        self.overlays.add_fade(a, b, sec, back, self.real_ms)
    }

    /// `CodexCamera.AddFlash(thing, a, b, sec, rgb, back)` → id; ignored (0) when the thing exists and is in a
    /// different world than the camera (unverified).
    pub fn add_flash(
        &mut self,
        a: f32,
        b: f32,
        sec: f32,
        rgb: u32,
        back: bool,
        other_world: bool,
    ) -> u32 {
        if other_world {
            return 0;
        }
        self.overlays.add_flash(a, b, sec, rgb, back, self.real_ms)
    }

    /// `CodexCamera.AddFilter(viewer, sec, rgb)` → id (unverified).
    pub fn add_filter(&mut self, sec: f32, rgb: u32) -> u32 {
        self.overlays.add_filter(sec, rgb, self.real_ms)
    }

    /// `CodexCamera.ClearAllEffects(viewer)`; also on opening the escape menu.
    pub fn clear_all_effects(&mut self) {
        self.overlays.clear();
    }

    // ----------------------------------------------------------------------------------------------------------
    // The camera update.

    /// The camera update of one frame: the real-time accumulator advances by Δr, then overlay levels, easing and the
    /// mode's pose rule.
    pub fn update(&mut self, world: &dyn CameraWorld, delta: FrameDelta) {
        self.real_ms += u64::from(delta.real_ms);
        self.game_ms += u64::from(delta.game_ms);
        self.last = delta;
        self.step(world, delta);
    }

    /// One complete camera update (overlays, easing, pose) without advancing the clocks.
    fn step(&mut self, world: &dyn CameraWorld, delta: FrameDelta) {
        let dt_s = delta.real_s();
        let dt_ms = delta.real_ms as f32;
        self.overlays.update(self.real_ms, dt_ms);
        self.ease_fov(dt_s);
        self.follow.ease(dt_s);
        match self.mode {
            CameraMode::Follow if self.holds() => self.hold(dt_ms),
            CameraMode::Follow => self.follow_pose(world, dt_s, dt_ms),
            CameraMode::Path => self.path_pose(world, dt_s),
            CameraMode::Shot if self.shot.film.runs() => self.film_pose(world, dt_ms),
            CameraMode::Shot => self.shot_pose(world, dt_ms),
            CameraMode::Other => self.head_pose(world),
            CameraMode::Free => {}
        }
        self.retest_sector(world);
    }

    /// The field-of-view easing.
    fn ease_fov(&mut self, dt_s: f32) {
        if self.fov != self.fov_goal {
            let b = if self.mode == CameraMode::Shot {
                self.shot.blend_ms
            } else {
                0.0
            };
            if b == 0.0 {
                self.fov = self.fov_goal;
            } else {
                self.fov += (self.fov_goal - self.fov) * dt_s / b;
            }
            self.fov_goal = self.fov.clamp(0.0, 360.0);
        }
    }

    fn set_pose(&mut self, eye: Vec3, angles: Angles) {
        self.eye = eye;
        self.angles = angles;
        self.basis = Basis::from_euler(angles);
    }

    /// Frame a ground-level melee while retaining orbit, zoom and collision.
    pub fn frame_melee(&mut self) {
        self.set_autoslew(false);
        self.follow_height = 48.;
        self.melee_offset = [0.; 3];
        self.pan_from = None;
        self.safe_pivot = None;
        self.framing = Framing::Follow;
        self.follow.pitch = 303.;
        self.fov = 91.;
        self.fov_goal = self.fov;
        self.follow.yaw += 33.;
        self.follow.update_goal();
        self.follow.dist = self.follow.goal;
    }

    /// Stand behind the party leader as after an arrival, but at a given heading. The distance in game units and the
    /// angle below the horizon in degrees are those of play unless they are given.
    pub fn frame_spot(&mut self, yaw: f32, distance: Option<f32>, down: Option<f32>) {
        self.mode = CameraMode::Follow;
        self.held = None;
        self.follow.blend = None;
        self.follow.scale = 1.;
        self.frame_melee();
        self.follow.yaw = yaw.rem_euclid(360.);
        if let Some(down) = down {
            self.follow.pitch = (360. - down).clamp(follow::PITCH_MIN, 358.);
        }
        if let Some(distance) = distance {
            self.follow.scale = distance / follow::goal(self.follow.pitch, 1.);
        }
        self.cutaway = true;
        self.update_orbit_goal();
        self.follow.dist = self.follow.goal;
    }

    /// Hold the lens at a free place of the level. The next [`Camera::frame_spot`] returns to the party.
    pub fn frame_free(&mut self, eye: Vec3, yaw: f32, down: f32) {
        self.mode = CameraMode::Free;
        self.held = None;
        self.cutaway = false;
        self.fov = 91.;
        self.fov_goal = self.fov;
        self.set_pose(eye, Angles::new((360. - down).rem_euclid(360.), 0., yaw));
        self.look = add(eye, self.basis.forward);
    }

    /// Seed an orbit from a repeatable lighting review angle, then use the
    /// usual follow sweep so the view still respects world geometry.
    pub fn frame_review(&mut self, offset: Vec3, yaw: f32, pitch: f32, scale: f32) {
        self.set_autoslew(false);
        self.melee_offset = offset;
        self.pan_from = None;
        self.safe_pivot = None;
        self.framing = Framing::Preview;
        self.cutaway = false;
        self.follow_height = 48.;
        self.follow.yaw = yaw.rem_euclid(360.);
        self.follow.pitch = pitch.clamp(follow::PITCH_MIN, 358.);
        self.follow.scale = scale.clamp(0.39, 1.);
        self.follow.update_goal();
        self.follow.dist = self.follow.goal;
        self.fov = 91. + ((offset[0].hypot(offset[1]) - 85.) * 0.095).clamp(0., 13.);
        self.fov_goal = self.fov;
    }

    pub fn set_mines_overhead(&mut self, overhead: bool) {
        if overhead {
            self.previous_orbit
                .get_or_insert((self.follow.pitch, self.follow.scale));
            self.follow.pitch = follow::PITCH_MIN;
            self.follow.scale = 1.94;
        } else {
            (self.follow.pitch, self.follow.scale) =
                self.previous_orbit.take().unwrap_or((303., 1.));
        }
        self.update_orbit_goal();
    }

    /// A tactical view is anchored to a real floor. The eye is a virtual
    /// projection point and can safely pass through foreground scenery.
    pub fn tactical_focus(&self) -> Option<Vec3> {
        (self.cutaway && self.mode() == CameraMode::Follow).then_some(self.look)
    }

    fn orbit_pitch(&self) -> f32 {
        if !self.cutaway {
            return self.follow.pitch;
        }
        // Pulling back lifts the view. Keep the requested pitch so zooming
        // back in restores the user's angle instead of forcing another orbit.
        let t = ((self.follow.scale - 1.) / 1.2).clamp(0., 1.);
        self.follow.pitch + (275. - self.follow.pitch) * t * t * (3. - 2. * t)
    }
    fn update_orbit_goal(&mut self) {
        self.follow.goal =
            follow::goal(self.orbit_pitch().max(follow::PITCH_MIN), self.follow.scale);
    }

    /// Keep a user's orbit and zoom when a closer wall enters the view.
    pub fn tactical_view(
        &mut self,
        offset: Vec3,
        orbit: [f32; 2],
        scroll: f32,
        dt: u32,
        outdoors: bool,
        framing: Framing,
    ) {
        self.framing = framing;
        self.cutaway = framing != Framing::Preview;
        let weight = 1. - (-0.011 * dt as f32).exp();
        let spread = offset[0].hypot(offset[1]);
        let goal = 91. + ((spread - 85.) * 0.095).clamp(0., 13.);
        self.fov += (goal - self.fov) * weight;
        self.fov_goal = self.fov;
        let mut aim = offset;
        // A shallow close orbit should keep the face inside the top edge.
        if framing == Framing::Follow {
            aim[2] += 18.
                * ((self.follow.pitch - 309.) / 25.).clamp(0., 1.)
                * ((0.8 - self.follow.scale) / 0.28).clamp(0., 1.);
        }
        for (p, to) in self.melee_offset.iter_mut().zip(aim) {
            *p += (to - *p) * weight;
        }
        self.follow.yaw = (self.follow.yaw + orbit[0]).rem_euclid(360.);
        // A near-horizontal orbit still allows the outdoor skyline.
        let limit = if outdoors { 358. } else { follow::PITCH_MAX };
        self.follow.pitch = (self.follow.pitch + orbit[1]).clamp(follow::PITCH_MIN, limit);
        self.follow.scale = (self.follow.scale * (-scroll * 0.105).exp()).clamp(0.39, 2.2);
        self.update_orbit_goal();
    }

    /// Constrain a manual pan at the same height as the visible pivot.
    /// Returning the constrained anchor avoids accumulating hidden movement
    /// on the other side of a wall while a direction key is held.
    pub fn pan_anchor(&self, world: &dyn CameraWorld, from: Vec3, to: Vec3) -> Vec3 {
        let Some(space) = world.tactical_space() else {
            return to;
        };
        let lift = [0., 0., self.follow_height];
        // The pivot slides along architecture. A canopy, hanging light or
        // wooden bench is not a wall. Gate doors are tested by the caller.
        let geometry = collision::Space {
            obstacles: &Default::default(),
            ..space
        };
        sub(geometry.slide(add(from, lift), add(to, lift), 4.), lift)
    }

    /// Enclose all four near corners, including the expanded-bar framing
    /// and the wider horizontal FOV on ultrawide displays.
    pub fn lens_radius(&self) -> f32 {
        let w = NEAR * (self.fov() * 0.5).to_radians().tan();
        let h = w / self.aspect.max(0.1);
        NEAR.hypot(w.hypot(h)) + 1.5
    }

    fn constrained_pose(
        &mut self,
        space: collision::Space<'_>,
        pos: Vec3,
        desired: Vec3,
        back: Vec3,
    ) -> f32 {
        let root = add(pos, [0., 0., self.follow_height]);
        if self.cutaway {
            let geometry = collision::Space {
                obstacles: &Default::default(),
                ..space
            };
            let focus = if self.framing == Framing::Pan {
                geometry.slide(self.pan_from.unwrap_or(root), desired, 4.)
            } else {
                geometry.limit(root, desired, 3.)
            };
            self.pan_from = Some(focus);
            self.safe_pivot = Some(focus);
            self.eye = add(focus, scale(pose::normalise(back), self.follow.dist));
            self.look = focus;
            return self.orbit_pitch();
        }
        let r = self.lens_radius();
        let focus = match self.framing {
            Framing::Preview => desired,
            Framing::Pan => space.slide(self.pan_from.unwrap_or(root), desired, r),
            Framing::Follow => space.limit(root, desired, r),
        };
        // Smoothing two legal pan points can cut across a corner. Start the
        // next frame from the last reachable point, including on a recenter.
        self.pan_from = Some(focus);
        self.melee_offset = sub(focus, root);
        let (mut focus, mut eye) = space.frame(focus, self.safe_pivot, back, self.follow.dist, r);
        // When terrain forces the lens inside the party, try the nearest
        // clear azimuth. Respect close zoom, panning and aimed previews.
        let reach = length(sub(eye, focus));
        if reach < 110. && self.framing == Framing::Follow && self.follow.goal > 128. {
            let distance = self.follow.goal.min(250.);
            let yaw = self.follow.yaw;
            let mut best = reach;
            for turn in [40., -40., 80., -80., 120., -120., 180.] {
                let dir = scale(
                    Basis::from_euler(Angles::new(self.follow.pitch, 0., yaw + turn)).forward,
                    -1.,
                );
                let (_, candidate) = space.frame(focus, Some(focus), dir, distance, r);
                let span = length(sub(candidate, focus));
                if span > best + 16. {
                    eye = candidate;
                    self.follow.yaw = (yaw + turn).rem_euclid(360.);
                    best = span;
                    if best >= 170. {
                        break;
                    }
                }
            }
            if best > reach {
                self.follow.dist = best;
            }
        }
        // A collision-free orbit can still leave the second fighter behind
        // a door jamb. Test the final eye, including the switch blend.
        let opponent = self
            .opponent
            .take()
            .filter(|_| self.framing == Framing::Follow);
        // During a party switch the old fighter can be on the other side
        // of a pillar, or the new one can be below the action bar.
        let chest = add(pos, [0., 0., 78.]);
        let clear = |p, q| length(sub(space.limit(p, q, 0.05), q)) < 1.;
        let tangent = (self.fov() * 0.5).to_radians().tan();
        let in_view = |p, pivot, yaw, subject| {
            let pitch = collision::pitch(sub(p, pivot), self.follow.pitch) - self.melee_tilt;
            let basis = Basis::from_euler(Angles::new(pitch, 0., yaw));
            let ray = sub(subject, p);
            let half = pose::dot(ray, basis.forward) * tangent;
            let height = pose::dot(ray, basis.up) * self.aspect;
            half > NEAR
                && pose::dot(ray, basis.right).abs() < half * 0.86
                && height > -half * 0.49
                && height < half * 0.8
                && clear(p, subject)
        };
        if self.framing == Framing::Follow
            && (opponent.is_some_and(|target| !in_view(eye, focus, self.follow.yaw, target))
                || length(self.melee_offset) > 12. && !in_view(eye, focus, self.follow.yaw, chest))
        {
            // Prefer a steeper pitch on the same azimuth. Turn only if
            // there is no overhead clearance, e.g. under a low lintel.
            // Start the new view between the fighters to keep
            // both clear of the initiative strip at the far end of the room.
            let centre = opponent.map_or(root, |target| {
                space.limit(root, scale(add(chest, target), 0.5), r)
            });
            let distance = self.follow.dist;
            for (pitch, turn) in [
                (self.follow.pitch, 0.),
                (292., 0.),
                (282., 0.),
                (303., 35.),
                (303., -35.),
                (303., 75.),
                (303., -75.),
                (303., 180.),
            ] {
                let yaw = self.follow.yaw + turn;
                let dir = scale(Basis::from_euler(Angles::new(pitch, 0., yaw)).forward, -1.);
                let (pivot, candidate) = space.frame(centre, Some(focus), dir, distance, r);
                if length(sub(candidate, pivot)) > 110.
                    && in_view(candidate, pivot, yaw, chest)
                    && opponent.is_none_or(|target| in_view(candidate, pivot, yaw, target))
                {
                    focus = pivot;
                    self.pan_from = Some(pivot);
                    self.melee_offset = sub(pivot, root);
                    self.follow.blend = None;
                    eye = candidate;
                    self.follow.yaw = yaw.rem_euclid(360.);
                    break;
                }
            }
        }
        self.safe_pivot = Some(focus);
        self.follow.dist = self.follow.dist.min(length(sub(eye, focus)).max(85.));
        self.eye = eye;
        self.look = focus;
        let pitch = collision::pitch(sub(eye, focus), self.follow.pitch);
        // Keep the far face below the initiative strip without moving the
        // lens or changing the player's preferred orbit. The swept sphere
        // already encloses every orientation of the near plane.
        let Some(target) = opponent else {
            return pitch;
        };
        let basis = Basis::from_euler(Angles::new(pitch - self.melee_tilt, 0., self.follow.yaw));
        let to_head = sub(add(target, [0., 0., 42.]), eye);
        let forward = pose::dot(to_head, basis.forward);
        if forward <= NEAR {
            return pitch;
        }
        let elevation = pose::dot(to_head, basis.up).atan2(forward);
        let limit = (0.56 * (self.fov() * 0.5).to_radians().tan() / self.aspect).atan();
        (pitch + (elevation - limit).to_degrees().clamp(0., 12.)).min(358.)
    }

    /// The follow pose rule.
    fn follow_pose(&mut self, world: &dyn CameraWorld, dt_s: f32, dt_ms: f32) {
        let rotating = self.follow.rotate(dt_s);
        let target = self.follow.target;
        let thing = target.and_then(|t| world.thing_position(t));
        if self.follow.autoslew.enabled
            && let Some(facing) = target.and_then(|t| world.thing_basis(t)).map(|b| b.forward)
            && let Some(yaw) =
                self.follow
                    .autoslew
                    .update(self.game_ms, facing, self.basis.forward, rotating)
        {
            self.follow.yaw = yaw;
        }
        let initial_yaw = self.follow.yaw;
        let mut angles = Angles::new(self.orbit_pitch(), 0.0, initial_yaw);
        let basis = Basis::from_euler(angles);
        if let Some(pos) = thing {
            let t = add(add(pos, self.melee_offset), [0.0, 0.0, self.follow_height]);
            let t = self.follow.blended_target(t, dt_ms);
            let back = scale(basis.forward, -1.0);
            if let Some(space) = world.tactical_space() {
                angles.pitch = self.constrained_pose(space, pos, t, back);
                angles.yaw = self.follow.yaw;
            } else {
                if let Some(hit) =
                    world.follow_sweep(target, t, back, self.follow.dist, follow::SPHERE_RADIUS)
                {
                    self.follow.dist = hit;
                    self.follow.goal = hit;
                }
                let d = self.follow.dist;
                let f = basis.forward;
                self.eye = [t[0] - d * f[0], t[1] - d * f[1], t[2] - d * f[2]];
                self.look = t;
            }
        }
        // Sweep from the true focus as usual, then look a little farther
        // down. Enlarging the HUD cannot move the eye through a ceiling.
        if self.melee_tilt > 0. || angles.pitch != self.follow.pitch || angles.yaw != initial_yaw {
            self.angles = Angles::new((angles.pitch - self.melee_tilt).max(272.), 0., angles.yaw);
            self.basis = Basis::from_euler(self.angles);
        } else {
            self.angles = angles;
            self.basis = basis;
        }
        self.update_orbit_goal();
    }

    /// The head-look pose rule: the eye at the viewer's `Helmet` point (without one, its position raised by
    /// 128), the orientation from the head-look pitch and yaw with roll 0.
    fn head_pose(&mut self, world: &dyn CameraWorld) {
        let angles = Angles::new(self.follow.pitch, 0.0, self.follow.yaw);
        let eye = world.viewer().and_then(|v| {
            world.helmet_point(v).or_else(|| {
                world
                    .thing_position(v)
                    .map(|p| add(p, [0.0, 0.0, HEAD_LOOK_HEIGHT]))
            })
        });
        match eye {
            Some(eye) => {
                self.set_pose(eye, angles);
                self.look = eye;
            }
            None => {
                self.angles = angles;
                self.basis = Basis::from_euler(angles);
            }
        }
    }

    /// The path pose rule.
    fn path_pose(&mut self, world: &dyn CameraWorld, dt_s: f32) {
        let Some(p) = &mut self.path else { return };
        if let path::Step::Pose { eye, angles, ended } = p.step(dt_s) {
            let caller = p.caller;
            self.set_pose(eye, angles);
            self.look = eye;
            if ended {
                self.events.push(CameraEvent::PathEnded(caller));
            }
        }
        let Some(cinema) = self.cinema else { return };
        if cinema.motion > 0.
            && let Some(fov) = self.path.as_mut().and_then(|p| p.creep(dt_s, self.fov))
        {
            self.fov = fov;
            self.fov_goal = fov;
        }
        // A track that has come to its end still breathes. Start from the
        // track itself, so the unrest never adds up.
        if let Some(p) = &self.path {
            let (eye, angles, _) = path::pose_at(&p.path, p.p.min(p.end_time()));
            let lens = 2.
                * ((self.fov * 0.5).to_radians().tan() * 0.75)
                    .atan()
                    .to_degrees();
            let ([yaw, pitch], [aside, up]) =
                director::sway(self.real_ms as f64, lens, cinema.motion);
            self.set_pose(
                eye,
                Angles::new(angles.pitch + pitch, angles.roll, angles.yaw + yaw),
            );
            self.eye = add(
                eye,
                add(scale(self.basis.right, aside), scale(self.basis.up, up)),
            );
            self.look = self.eye;
        }
        self.focus_star(world, dt_s);
    }

    /// Ease the background out of focus while the speaker is in the picture of an original track.
    fn focus_star(&mut self, world: &dyn CameraWorld, dt_s: f32) {
        let t = (self.fov() * 0.5).to_radians().tan();
        let face = |id| world.bare_face(id).or_else(|| world.head_point(id));
        let seen = self.star.and_then(face).and_then(|p| {
            let v = self.basis.to_view(self.eye, p);
            (v[2] > 60.
                && v[2] < 620.
                && v[0].abs() < v[2] * t * 0.9
                && v[1].abs() < v[2] * t / self.aspect * 0.9)
                .then_some(v[2])
        });
        let old = self.focus.unwrap_or(Focus {
            distance: seen.unwrap_or(300.),
            softness: 0.,
        });
        let k = 1. - (-2.4 * dt_s).exp();
        let goal = seen.map_or(0., |d| 0.5 * (1. - (d - 220.).max(0.) / 500.));
        self.focus = Some(Focus {
            distance: old.distance + (seen.unwrap_or(old.distance) - old.distance) * k,
            softness: old.softness + (goal - old.softness) * k,
        });
    }

    /// The film of a conversation, held by a hand that is never quite still.
    fn film_pose(&mut self, world: &dyn CameraWorld, dt_ms: f32) {
        let motion = self.cinema.map_or(0., |c| c.motion);
        let Some(shown) = self
            .shot
            .film
            .roll(world, dt_ms, motion.min(1.), self.aspect)
        else {
            return;
        };
        let frame = shown.frame;
        let Some(basis) = Basis::look_at(frame.eye, frame.look) else {
            return;
        };
        let ([yaw, pitch], [aside, up]) =
            director::sway(self.real_ms as f64, frame.lens, motion * shown.unrest);
        let far = length(sub(frame.look, frame.eye));
        self.look = add(
            frame.look,
            add(
                scale(basis.right, -yaw.to_radians().tan() * far),
                scale(basis.up, pitch.to_radians().tan() * far),
            ),
        );
        self.eye = add(
            frame.eye,
            add(scale(basis.right, aside * 0.5), scale(basis.up, up * 0.5)),
        );
        self.fov = 2.
            * ((frame.lens * 0.5).to_radians().tan() / 0.75)
                .atan()
                .to_degrees();
        self.fov_goal = self.fov;
        if let Some(b) = Basis::look_at(self.eye, self.look) {
            self.basis = b.rolled(frame.roll);
            self.angles = self.basis.angles();
        }
        self.focus = Some(Focus {
            distance: shown.distance,
            softness: shown.softness,
        });
    }

    /// The shot pose rule.
    fn shot_pose(&mut self, world: &dyn CameraWorld, dt_ms: f32) {
        let Some(shot) = self.shot.active else { return };
        let Some(g) = shot.geometry else { return };
        if self
            .shot
            .a
            .is_none_or(|a| world.thing_position(a).is_none())
        {
            return;
        }
        let (look_t, eye_t) = g.look_and_eye(shot.step, shot.rise, shot.mirror);
        let s = &mut self.shot;
        let (look, eye) = if s.blend_ms <= 0.0 {
            (look_t, eye_t)
        } else {
            let total = s.blend_total_ms;
            let psi = (1.0 + trig::cos(180.0 - 180.0 * (total - s.blend_ms) / total)) / 2.0;
            s.blend_ms = (s.blend_ms - dt_ms).max(0.0);
            (
                lerp(s.blend_from.0, look_t, psi),
                lerp(s.blend_from.1, eye_t, psi),
            )
        };
        let eye = shot_collision(world, self.shot.a, look, eye);
        self.look = look;
        self.eye = eye;
        if let Some(b) = Basis::look_at(eye, look) {
            self.basis = b;
            self.angles = b.angles();
        }
    }
}

/// §8.6: the line test from the look point P towards the eye E (unit direction, length |E − P|); at a hit the eye
/// becomes the hit point. A zero-length segment (E = P) is not tested (the spec allows the skip: the line test would
/// hit nothing, `movement` §5.3); the eye stays E = P and the orientation is left unchanged.
fn shot_collision(world: &dyn CameraWorld, a: Option<ThingId>, look: Vec3, eye: Vec3) -> Vec3 {
    let seg = sub(eye, look);
    let l = length(seg);
    if l <= 0.0 {
        return eye;
    }
    let dir = scale(seg, 1.0 / l);
    match world.shot_line_test(a, look, dir, l) {
        Some(t) => add(look, scale(dir, t)),
        None => eye,
    }
}

/// The viewer's yaw (extracted as in §3.2) + 360, normalised.
fn viewer_yaw(world: &dyn CameraWorld) -> f32 {
    let yaw = world
        .viewer()
        .and_then(|v| world.thing_basis(v))
        .map_or(0.0, |b| b.angles().yaw);
    trig::normalise360(yaw + 360.0)
}
