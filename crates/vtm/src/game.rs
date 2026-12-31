//! The game modules on the [`Game`] hook (M4): the developer start of a level-mode scenario and the location load,
//! the per-frame thing updates (movement, `movement`; animation players,
//! `animation`), the camera update, the scene the render pass draws, and the
//! state records of a checkpoint.
//!
//! Scripts are not run here (M5): things that only scripts move stay at their load pose. The `codex_call` steps of the
//! scenario format reach the few natives that the movement and camera layers implement directly
//! ([`WorldGame::codex_call`]); every other call fails as a step.
//!
//! Frame order: gameplay keys, thing updates (movement of every thing, then
//! each animated thing's player update and pose), camera update, then the UI update resets the rotation rates.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use vtm_formats::archive::Resources;
use vtm_formats::nms::MotionSet;
use vtm_formats::nod::Nod;
use vtm_game::anim::clip::{ClipLibrary, ClipSource, load_model, load_motion_set, read_resource};
use vtm_game::anim::dump::anim_entries;
use vtm_game::anim::motion::{self, StandardInputs};
use vtm_game::anim::num::dt_from_ms;
use vtm_game::anim::player::{AnimEvent, EVENT_LOOP_END, Player};
use vtm_game::anim::pose::HeadSpan;
use vtm_game::anim::random::{CRand, RandomSource};
use vtm_game::camera::{
    Basis, Camera, CameraMode as CamMode, CameraWorld, FrameDelta, ThingId, Vec3,
};
use vtm_game::sim::collide::Body;
use vtm_game::sim::collide::query::{GeoLevel, Obstacles, Prop};
use vtm_game::sim::path::NavLevel;
use vtm_game::sim::walk::rand::RandSource;
use vtm_game::sim::walk::stub::{MoveKind, MoveThing, ShapeKind, ThingType, TrackFrame};
use vtm_game::sim::walk::{MoveEvent, MoveSim, single};
use vtm_game::world::modifiers::{self, Mod, collect_template};
use vtm_game::world::thing::Key;
use vtm_game::world::{Install, Origin, World, load, orient};
use vtm_platform::fs::GameFs;
use vtm_platform::input::Dik;
use vtm_script::events::{Event as ScriptEvent, Stored};
use vtm_trace::dump::{Camera as DumpCamera, CameraMode, Ori, Src, ThingKey};
use vtm_trace::scenario::{CallSelf, Selector, ThingRef as ScnRef, TypedValue, Vec3Arg};
use vtm_trace::writer::CheckpointData;

use self::camera_keys::camera_keys;
use crate::hooks::{CodexCall, Ctx, Game, Location, LocationRequest, Mode};
use crate::live::{Handle, HostWorld, Live, State, UiLink};
use crate::scene3d::{SharedScene, build_frame, object_of};
use crate::script::{JArg, Receiver2, RefTable, Scripts};
use crate::sound::SharedSound;

pub(crate) mod chron;

mod bulky;
mod camera_keys;
mod netclient;
mod nethost;

mod saveload;

pub use chron::Chron;

/// Weapon-template modifier: the weapon's animation type.
const WEAPON_ANIM_TYPE: u32 = 40;
/// The follow camera's target height above the followed thing, used for the head-point fallback.
const HEAD_FALLBACK: f32 = 128.0;

/// `detailFlags` bit 512: the options box "3d ui heads" is cleared.
const UI_HEADS_FLAT_BIT: u32 = 512;

/// The engine's one C-library random generator (scenario format §3 `rand_seed`), shared by the animation draws and
/// the movement detours.
#[derive(Clone)]
pub struct SharedRand(Rc<RefCell<CRand>>);

impl SharedRand {
    pub fn new(seed: u32) -> SharedRand {
        SharedRand(Rc::new(RefCell::new(CRand::new(seed))))
    }
}

thread_local! {
    /// Draws made from the engine's C-library generator since process start (a developer diagnostic: the debug log
    /// prints the count at the end of every frame, see [`c_draws`]).
    static C_DRAWS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Draws made from the engine's C-library generator since process start (all [`SharedRand`] values).
pub fn c_draws() -> u64 {
    C_DRAWS.with(std::cell::Cell::get)
}

impl RandomSource for SharedRand {
    fn next_rand(&mut self) -> u32 {
        C_DRAWS.with(|c| c.set(c.get() + 1));
        vtm_platform::draws::note();
        self.0.borrow_mut().next_rand()
    }
}

impl RandSource for SharedRand {
    fn next_value(&mut self) -> u32 {
        C_DRAWS.with(|c| c.set(c.get() + 1));
        vtm_platform::draws::note();
        self.0.borrow_mut().next_rand()
    }
}

/// Clip files of the install (the keyframe-animation lookup of `archive lookup` §6).
pub struct InstallClips {
    fs: GameFs,
    res: Resources,
}

impl InstallClips {
    /// The clips of the install mounted as `fs` / `res`.
    pub fn new(fs: GameFs, res: Resources) -> InstallClips {
        InstallClips { fs, res }
    }
}

impl ClipSource for InstallClips {
    fn read_clip(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        read_resource(
            &self.fs,
            &self.res,
            &vtm_formats::archive::Resource::KeyframeAnim(name),
        )
    }
}

/// The animation state of an animated thing.
pub struct Animated {
    pub player: Player,
    pub set: Option<Rc<MotionSet>>,
    pub model: Rc<Nod>,
}

/// A member's portrait head: its own animation player with a base and an action layer, and
/// the head motion each layer last started (a repeated request of that motion changes nothing).
pub struct HeadAnim {
    pub anim: Animated,
    pub keys: [Option<u16>; 2],
}

/// Requests a head motion of member `ti` by key (`head_idle` … `head_bite`): `head_idle` and `head_hurt` on the base
/// layer, the others on the action layer, at the game speed (30 frames per second); nothing when the member has no
/// animated head, the set does not define the motion, or the layer already plays it.
pub(crate) fn head_motion<S: ClipSource>(
    run: &mut Running,
    clips: &mut ClipLibrary<S>,
    ti: usize,
    key: &[u8],
    rng: &mut dyn RandomSource,
) -> bool {
    let Some((id, true)) = vtm_formats::nms::motion_id(key) else {
        return false;
    };
    let Some(h) = run.heads.get_mut(&ti) else {
        return false;
    };
    let Some(set) = h.anim.set.clone() else {
        return false;
    };
    let base = vtm_game::ui::hud::head_on_base(&String::from_utf8_lossy(key));
    let k = usize::from(!base);
    if h.keys[k] == Some(id) {
        return false;
    }
    let layer = if base {
        vtm_game::anim::player::LayerId::Base
    } else {
        vtm_game::anim::player::LayerId::Action
    };
    let req = motion::MotionRequest::game(id, layer);
    if motion::request(&mut h.anim.player, &set, clips, &req, rng).is_ok() {
        h.keys[k] = Some(id);
        true
    } else {
        false
    }
}

/// The head motion a member's body motion starts: the hit reaction (`damagelight`,
/// `damagemed`, `damageheavy`) `head_impact`, a death motion `head_torpor`, `staked` `head_staked`, `frenzy`
/// `head_frenzy`, the feeder's grab (`feed`, `feedwrist`) `head_bite`, the feeder's drinking (`feeding`,
/// `feedingwrist`) `head_feed`; the victim's feeding motions start none (`ui::hud::head_for_body`).
pub(crate) fn head_follow_body<S: ClipSource>(
    run: &mut Running,
    clips: &mut ClipLibrary<S>,
    ti: usize,
    body: u16,
    rng: &mut dyn RandomSource,
) {
    if !run.heads.contains_key(&ti) || body == 0 {
        return;
    }
    let Some(name) = vtm_formats::nms::BODY_KEYS.get(usize::from(body) - 1) else {
        return;
    };
    // The feeder's stop and kill motions end its feed (`hud` rev 13 §6 "When a feed ends", `disciplines`
    // rev 12 §8.4): one stop of its head's action layer. A victim's release motion is not in the set and leaves the
    // victim's head untouched (it starts no head motion either).
    if vtm_game::ui::hud::body_ends_feed_face(name) {
        end_feed_face(run, ti);
        return;
    }
    let Some(head) = vtm_game::ui::hud::head_for_body(name) else {
        return;
    };
    head_motion(run, clips, ti, head.as_bytes(), rng);
}

/// `disciplines` rev 12 §8.4 "The stop's sounds and the feeder's head": at every stop and kill
/// the feeder's head has the motion on its action layer stopped, with the cross-fade of `animation` §7, whatever
/// head motion plays there; the head's base layer (idle or `head_hurt`) shows again.
fn end_feed_face(run: &mut Running, ti: usize) {
    stop_head_action(run, ti);
}

/// The stop of the action layer of member `ti`'s portrait head (`hud` §6: emptied with the cross-fade of
/// `animation` §7, so the base layer's idle or `head_hurt` shows again): at the end of a feed (rev 13) and at a
/// revival (VERIFICATION Q760); nothing without a head or with an empty action layer.
pub(crate) fn stop_head_action(run: &mut Running, ti: usize) {
    let Some(h) = run.heads.get_mut(&ti) else {
        return;
    };
    if h.anim.player.action.is_some() || h.keys[1].is_some() {
        h.anim.player.stop_action();
        h.keys[1] = None;
    }
}

/// The portrait heads of the frame: a member with a head model (modifier 57) and a head motion
/// set (58) gets its head at its set-up (`head_idle`, then `head_torpor` when dead or `head_staked` when staked); the
/// drawn heads advance by the real-time step `real_s` (rev 16: while the advancement screen shows member `advanced`
/// only that head, [`vtm_game::ui::hud::head_advances`]). Heads of things that left the party are dropped.
pub(crate) fn update_heads<S: ClipSource>(
    install: &Install,
    run: &mut Running,
    clips: &mut ClipLibrary<S>,
    rng: &mut dyn RandomSource,
    real_s: f32,
    advanced: Option<usize>,
) {
    let members = run.world.party.clone();
    // `hud` rev 21 §6: every player has its head from its template, member or not; while the
    // advancement screen shows a player that is not a member, its head is the one advanced (and drawn) and the
    // members' heads stand still. Whether such a head moves depends on a head motion requested for it (not settled
    // by reading): none is requested here for a non-member.
    let shown = advanced.filter(|a| !members.contains(a));
    run.heads
        .retain(|ti, _| members.contains(ti) || Some(*ti) == shown);
    for ti in members.iter().copied().chain(shown) {
        let member = Some(ti) != shown;
        if !run.heads.contains_key(&ti) {
            let mods = &run.world.things[ti].modifiers;
            let model = modifiers::find(mods, modifiers::id::HEAD_MODEL).map(|m| m.name().to_vec());
            let set =
                modifiers::find(mods, modifiers::id::HEAD_MOTION_SET).map(|m| m.name().to_vec());
            let (Some(model), Some(set)) = (model, set) else {
                continue;
            };
            let Some(model) = run.assets.model(install, &model) else {
                continue;
            };
            let set = run.assets.motion_set(install, &set);
            if set.is_none() {
                continue;
            }
            run.heads.insert(
                ti,
                HeadAnim {
                    anim: Animated {
                        player: Player::new(model.bones.len()),
                        set,
                        model,
                    },
                    keys: [None; 2],
                },
            );
            if member {
                head_motion(run, clips, ti, b"head_idle", rng);
                let flags = run.world.things[ti].actor_flags;
                if flags & install.codex.actor_flag("DEAD") != 0 {
                    head_motion(run, clips, ti, b"head_torpor", rng);
                } else if flags & install.codex.actor_flag("STAKED") != 0 {
                    head_motion(run, clips, ti, b"head_staked", rng);
                }
            }
        }
        if !vtm_game::ui::hud::head_advances(ti, advanced) {
            continue;
        }
        if let Some(h) = run.heads.get_mut(&ti) {
            h.anim
                .player
                .update(real_s, &mut |_: &mut Player, _: AnimEvent| {});
            // An action clip that played once leaves the layer empty: the next request of it starts it again.
            if h.anim.player.action.is_none() {
                h.keys[1] = None;
            }
        }
    }
}

/// The player's head model name (template modifier 57, `animation` §8.6), `None` without one.
pub(crate) fn head_model_name(t: &vtm_game::world::Thing) -> Option<Vec<u8>> {
    modifiers::find(&t.modifiers, modifiers::id::HEAD_MODEL)
        .map(|m| m.name().to_vec())
        .filter(|n| !n.is_empty())
}

/// Thing `ti`'s head model becomes `name`, already loaded as `model` (`natives misc` §3.4 "Head model": the head
/// keeps its animation state, scale and overlays; `save` §4.3 and `saveload` §3: the head model a
/// load restores). The name is the thing's modifier 57, which the head views, the flat picture (`world`
/// §3.4), the head's set-up (`update_heads`) and a save read; a head already set up keeps its player with the new
/// model when the bone counts agree, and is set up anew from the modifier otherwise. The head bitmap is requested
/// again from the model name without its extension (image lookup; O: `m5/newgame` t 3112
/// `ui/materials/christof_humanh.tga` after `christof_humanh.nod`). Nothing for a thing without a head model.
pub(crate) fn replace_head_model(
    install: &Install,
    run: &mut Running,
    ti: usize,
    name: &[u8],
    model: Rc<Nod>,
) {
    let mods = &mut run.world.things[ti].modifiers;
    let mut found = false;
    for m in mods
        .iter_mut()
        .filter(|m| m.id == modifiers::id::HEAD_MODEL)
    {
        *m = modifiers::Mod::with_name(modifiers::id::HEAD_MODEL, name);
        found = true;
    }
    if !found {
        return;
    }
    match run.heads.get_mut(&ti) {
        Some(h) if h.anim.model.bones.len() == model.bones.len() => h.anim.model = model,
        Some(_) => {
            run.heads.remove(&ti);
        }
        None => {}
    }
    let _ = install.res.open_resource(
        &install.fs,
        &vtm_formats::archive::Resource::Texture(&vtm_formats::archive::ext::strip(name)),
    );
}

/// `save` rev 10 §4.1 "what reading does with the model part": a named model (kind 2) re-binds thing `ti`,
/// built from its template, to the model the record names (a `SetModel` before the save, `natives thing` §9.1:
/// `christof_human.nod` on the player of the Prague prologue). The animation player keeps its state when the bone
/// counts agree and starts empty otherwise (the load chooses the base clip afterwards, `animation` §12). A name
/// equal to the current model's (file-name part, ASCII case-insensitive) or a model that does not load changes nothing.
pub(crate) fn rebind_model(install: &Install, run: &mut Running, ti: usize, name: &[u8]) {
    // `nod` §1: the file-name part, `.nod` added when it has no extension, compared without regard to case.
    let file = |n: &[u8]| -> Vec<u8> {
        let mut f = n
            .rsplit(|&b| b == b'/' || b == b'\\')
            .next()
            .unwrap_or(n)
            .to_ascii_lowercase();
        if !f.contains(&b'.') {
            f.extend_from_slice(b".nod");
        }
        f
    };
    if name.is_empty()
        || run.world.things[ti]
            .model
            .as_deref()
            .is_some_and(|cur| file(cur) == file(name))
    {
        return;
    }
    let Some(model) = run.assets.model(install, name) else {
        return;
    };
    if let Some(a) = run.anims[ti].as_mut() {
        if a.model.bones.len() != model.bones.len() {
            a.player = Player::new(model.bones.len());
        }
        a.model = model;
    }
    run.world.things[ti].model = Some(name.to_vec());
}

/// The life of a container's debris: removed 10,000 ms after the container's removal.
pub const DEBRIS_LIFE_MS: i64 = 10_000;
/// The time over which the debris's animation speed factor falls from 1 to 0.
pub const DEBRIS_RAMP_MS: i64 = 9_000;

/// The animation speed factor of a container's debris `elapsed` ms after the removal: 1 → 0, linear, over
/// [`DEBRIS_RAMP_MS`].
pub fn debris_speed(elapsed: i64) -> f32 {
    (1.0 - elapsed.max(0) as f64 / DEBRIS_RAMP_MS as f64).max(0.0) as f32
}

/// Calls `f` with `name` in lower case, made on the stack when it is short (performance phase 1c: the lookups of a
/// frame allocate nothing).
fn with_lower<R>(name: &[u8], f: impl FnOnce(&[u8]) -> R) -> R {
    let mut buf = [0u8; 128];
    match buf.get_mut(..name.len()) {
        Some(b) => {
            for (d, s) in b.iter_mut().zip(name) {
                *d = s.to_ascii_lowercase();
            }
            f(b)
        }
        None => f(&name.to_ascii_lowercase()),
    }
}

/// Models and motion sets of the running location, by lower-case name.
#[derive(Default)]
pub struct Assets {
    models: HashMap<Vec<u8>, Option<Rc<Nod>>>,
    sets: HashMap<Vec<u8>, Option<Rc<MotionSet>>>,
}

impl Assets {
    pub fn model(&mut self, install: &Install, name: &[u8]) -> Option<Rc<Nod>> {
        if let Some(m) = with_lower(name, |key| self.models.get(key).cloned()) {
            return m;
        }
        self.models
            .entry(name.to_ascii_lowercase())
            .or_insert_with(|| load_model(&install.fs, &install.res, name).map(Rc::new))
            .clone()
    }

    /// The model of a file already loaded for this world (nothing is read).
    pub fn loaded_model(&self, name: &[u8]) -> Option<Rc<Nod>> {
        with_lower(name, |key| self.models.get(key).cloned()).flatten()
    }

    pub fn motion_set(&mut self, install: &Install, name: &[u8]) -> Option<Rc<MotionSet>> {
        let key = name.to_ascii_lowercase();
        self.sets
            .entry(key)
            .or_insert_with(|| load_motion_set(&install.fs, &install.res, name).map(Rc::new))
            .clone()
    }
}

/// The running location.
pub struct Running {
    pub world: World,
    pub sim: MoveSim,
    pub geo: GeoLevel,
    pub(crate) camera_walls: Option<vtm_game::camera::collision::Walls>,
    camera_shelves: Option<bulky::Shelves>,
    pub camera: Camera,
    /// Per thing (world order): its animation state.
    pub anims: Vec<Option<Animated>>,
    /// Per thing: the facing yaw last written to its orientation (walkers, movement §3.3).
    pub(crate) yaws: Vec<f64>,
    /// Per thing: the tracker angles last written.
    pub(crate) angles: Vec<[f64; 3]>,
    /// Drawn frames since the location start (the pose evaluation's frame number, `animation` §6.1).
    pub frame_no: u64,
    /// The thing chosen by each scenario selector (scenario format §6.2), fixed at the first `level_loaded`, by guid:
    /// a save-game load rebuilds the world with other thing indices (the records' order, `save` §6.6).
    selectors: Option<BTreeMap<String, Option<i32>>>,
    pub assets: Assets,
    /// Blade trails and their wielders (thing indices; `load` §6.1).
    trails: Vec<(usize, usize)>,
    /// The level's lightmaps, shared with the scene frames.
    pub lightmaps: Rc<Vec<vtm_formats::world::nil::Lightmap>>,
    /// Per thing: its guid (contract §11.2: never reused in a run).
    pub guids: Vec<i32>,
    /// Guid → thing index.
    pub by_guid: HashMap<i32, usize>,
    /// Per thing: deleted (a removed thing is deleted at its next update, natives_thing §4.3).
    pub gone: Vec<bool>,
    /// Things removed by a script, deleted at the next update.
    pub to_delete: Vec<usize>,
    /// The debris of a container removed with a destroy template, by thing index: the game
    /// time of the removal; its animation speed falls linearly from 1 to 0 over [`DEBRIS_RAMP_MS`].
    pub debris_ramps: HashMap<usize, i64>,
    /// Things whose clips run faster or slower than usual, with the factor.
    pub clip_rates: HashMap<usize, f32>,
    /// The people who look at something of their own accord, whatever their clip does.
    pub gazes: HashMap<usize, Looking>,
    /// The portrait heads of the party members, by the member's thing index.
    pub heads: HashMap<usize, HeadAnim>,
    /// The hands-variant model part shown on an actor, by thing index: the part's
    /// file name; its model's `fist_lshape` / `fist_rshape` meshes are hidden meanwhile.
    pub hands: HashMap<usize, Vec<u8>>,
    /// A scene of the campaign is on the screen. Whoever has put a weapon away stands and walks
    /// with empty hands. The original game never sets this.
    pub calm: bool,
    /// Per thing: its own script instance.
    pub scripts: Vec<Option<i32>>,
    /// Per thing: the regions (thing indices) it is inside, as last remembered (movement §9.1).
    pub regions_in: Vec<Vec<usize>>,
    /// Per thing: a move since the frame's last region pass that tests the regions (movement rev 7 §9.1: a walk or
    /// tracker step, or one of the engine moves that place a thing like one).
    pub region_test: Vec<bool>,
    /// The remembered region states a party member brings into this world at a location change, by thing index: the
    /// places of the remembered regions in the region list of the sector it left (movement rev 7 §9.1); taken when
    /// the member is placed.
    pub kept_region_places: HashMap<usize, Vec<usize>>,
    /// Region flag words set by scripts, by region guid.
    pub region_flags: HashMap<i32, i32>,
    /// The current player by guid, 0: the party's first member.
    pub current: i32,
    /// The scene pass's state across frames (scene times, light styles, sky animation; `scene3d`).
    pub scene: crate::scene3d::SceneState,
    /// Entry ranks that replace a thing's index in the entry order: the things a save-game load
    /// restored enter in the world file's record order.
    pub entry_rank: HashMap<usize, i64>,
    /// Whether the sim's sector lists were put in the entry order of [`Running::entry_rank`] ([`Running::order_lists_by_entry`]).
    pub entry_lists_done: bool,
    /// The actor that the controlled character possesses, by guid, while control has passed to it (`ai` rev 26
    /// §8.5): the viewer and the camera's target, whether or not it is a party member ([`Running::viewer`]).
    pub possessed_viewer: Option<i32>,
}

impl Running {
    /// Permanently remove a thing from both the live world and movement.
    /// Temporary hiding during script restoration must keep its movement state.
    pub(crate) fn discard_thing(&mut self, ti: usize) {
        self.gone[ti] = true;
        self.sim.discard(ti);
    }

    /// The controlled character: the current player when it is a member, else the party's first
    /// member; its thing index.
    pub fn controlled(&self) -> Option<usize> {
        self.index_of(self.current)
            .filter(|i| self.world.party.contains(i))
            .or_else(|| self.world.party.first().copied())
    }

    /// The viewer: the actor control passed to by a possession
    /// (`ai` rev 26 §8.5, O `m5/natives_actor_probe` `scn_possessed`: the camera target is the possessed monk, not
    /// a party member) while it exists, else the controlled character.
    pub fn viewer(&self) -> Option<usize> {
        self.possessed_viewer
            .and_then(|g| self.index_of(g))
            .or_else(|| self.controlled())
    }

    /// The guid of thing `ti`.
    pub fn guid(&self, ti: usize) -> i32 {
        self.guids[ti]
    }

    /// The thing with this guid, if it exists (not deleted).
    pub fn index_of(&self, guid: i32) -> Option<usize> {
        let i = *self.by_guid.get(&guid)?;
        (!self.gone[i]).then_some(i)
    }

    /// Whether a point is inside a region thing: in its inline mesh's hull (the half-spaces n·p − d ≥ 0 in the
    /// region's own axes, `nil` §6.2), or anywhere in its sectors when it has no mesh.
    fn in_region(&self, region: usize, p: [f32; 3]) -> bool {
        let t = &self.world.things[region];
        let Some(mesh) = scene_record(&self.world, t).and_then(|r| r.mesh.as_ref()) else {
            return true;
        };
        let d = [
            p[0] - t.position[0],
            p[1] - t.position[1],
            p[2] - t.position[2],
        ];
        let local: [f32; 3] =
            std::array::from_fn(|k| (0..3).map(|i| d[i] * t.rotation[k][i]).sum());
        mesh.hull_planes.iter().all(|pl| {
            pl.normal[0] * local[0] + pl.normal[1] * local[1] + pl.normal[2] * local[2] - pl.d
                <= 0.0
        })
    }

    /// Whether thing `ti` stands in a region that its sector knows.
    pub(crate) fn stands_in(&self, region: usize, ti: usize) -> bool {
        let t = &self.world.things[ti];
        let listed = t
            .sector
            .and_then(|s| self.world.sectors.get(s))
            .is_some_and(|s| s.regions.contains(&region));
        listed && self.in_region(region, t.position)
    }

    /// Marks thing `ti` for the region test of the next pass (movement rev 7 §9.1: a walk or tracker step, a throw, an
    /// unstake, the start of a feeding, a projectile's hit point, an item dropped in the world).
    pub(crate) fn mark_region_test(&mut self, ti: usize) {
        if let Some(m) = self.region_test.get_mut(ti) {
            *m = true;
        }
    }

    /// The region flag word of region thing `r`: the word a script set, else the thing's
    /// template modifier 91, else 0.
    pub(crate) fn region_flags(&self, r: usize) -> i32 {
        if let Some(&f) = self.region_flags.get(&self.guid(r)) {
            return f;
        }
        modifiers::find(&self.world.things[r].modifiers, REGION_FLAGS_MODIFIER)
            .map_or(0, |m| m.int())
    }

    /// The region state of one thing (movement rev 7 §9.1). The carry-over, at every pass (so after every sector
    /// change, quiet moves included): a remembered region the thing's sector does not list is dropped with `exited`
    /// (also for a thing with THING_FLAG_NOREGIONTRIGGER; none for a region that is gone). With `test` (a walk or
    /// tracker step, or an engine move of [`Running::mark_region_test`]) every listed region without
    /// REGION_NOTRACKING is tested (inside: n·p − d ≤ 0 for every hull plane in the region's frame) against the
    /// remembered state; a change raises `entered` / `exited` unless the thing has THING_FLAG_NOREGIONTRIGGER (the
    /// state still changes). A `SetPosition`, the party placements and the placement at a location start test
    /// nothing: the next testing move compares with the state remembered before them.
    pub(crate) fn region_update(
        &mut self,
        ti: usize,
        install: &Install,
        test: bool,
        out: &mut Vec<ScriptEvent>,
    ) {
        let t = &self.world.things[ti];
        if self.gone[ti] || !t.is_living(&install.codex) {
            return;
        }
        let Some(listed) = t
            .sector
            .and_then(|s| self.world.sectors.get(s))
            .map(|s| s.regions.as_slice())
        else {
            return;
        };
        let p = t.position;
        let silent = self.sim.things[ti].no_region_trigger;
        let g = self.guid(ti);
        let mut state = std::mem::take(&mut self.regions_in[ti]);
        state.retain(|r| {
            let keep = listed.contains(r);
            if !keep && !self.gone[*r] {
                out.push(ScriptEvent::exited(self.guid(*r), g));
            }
            keep
        });
        if test {
            for &r in listed {
                if self.gone[r] || self.region_flags(r) & REGION_NOTRACKING != 0 {
                    continue;
                }
                let inside = self.in_region(r, p);
                let was = state.contains(&r);
                if inside == was {
                    continue;
                }
                if inside {
                    state.push(r);
                } else {
                    state.retain(|&x| x != r);
                }
                if !silent {
                    let rg = self.guid(r);
                    out.push(if inside {
                        ScriptEvent::entered(rg, g)
                    } else {
                        ScriptEvent::exited(rg, g)
                    });
                }
            }
        }
        self.regions_in[ti] = state;
    }

    /// A scene change (movement §9.1, `quests chronicle` §5.3): every thing forgets its remembered states for the
    /// things `removed` (the old location scene's regions), without `exited`.
    pub(crate) fn forget_regions(&mut self, removed: &[usize]) {
        for state in &mut self.regions_in {
            state.retain(|r| !removed.contains(r));
        }
    }

    /// The remembered region states of thing `ti` as places in its sector's region list (movement rev 7 §9.1: the
    /// original remembers a state by the region's place in that list), for a thing that changes location.
    pub(crate) fn region_places(&self, ti: usize) -> Vec<usize> {
        let Some(listed) = self.world.things[ti]
            .sector
            .and_then(|s| self.world.sectors.get(s))
            .map(|s| &s.regions)
        else {
            return Vec::new();
        };
        self.regions_in[ti]
            .iter()
            .filter_map(|r| listed.iter().position(|x| x == r))
            .collect()
    }

    /// Thing `ti` arrives with remembered states held by `places` (movement rev 7 §9.1): a kept "inside" stands for the
    /// region at the same place of its new sector's list; no carry-over and no event at the arrival.
    pub(crate) fn set_region_places(&mut self, ti: usize, places: &[usize]) {
        let listed = self.world.things[ti]
            .sector
            .and_then(|s| self.world.sectors.get(s))
            .map(|s| s.regions.clone())
            .unwrap_or_default();
        self.regions_in[ti] = places
            .iter()
            .filter_map(|&q| listed.get(q).copied())
            .collect();
    }

    /// Gives the location's things their guids from `next` on, in the creation order of the start (`load` §4.6,
    /// [`World::start_ids`]): the default player after its weapon, the level scene's then the location scene's things
    /// (each after its default weapon), then the things made while they are brought alive. Returns the next free
    /// guid.
    pub(crate) fn assign_guids(&mut self, next: i32) -> i32 {
        let s = self.world.start_ids(next);
        self.guids = s.ids;
        self.by_guid = self
            .guids
            .iter()
            .enumerate()
            .map(|(i, &g)| (g, i))
            .collect();
        s.next
    }

    /// The guids of a chronicle location's things: the party slot takes the party's guid and stays
    /// gone until the party enters this world; the other things take guids from `next` on in world order, then one
    /// id for each default weapon taken. Returns the next free guid.
    pub(crate) fn assign_chron_guids(&mut self, next: i32, party: i32) -> i32 {
        let s = self.world.start_ids(0);
        let n = self.world.things.len();
        let in_party = |ti: usize| self.world.party.contains(&ti);
        // The start order without the party's player and its weapon, numbered from `next`.
        let mut order: Vec<(i32, Option<usize>)> = (0..n)
            .filter(|&ti| !in_party(ti))
            .map(|ti| (s.ids[ti], Some(ti)))
            .chain(
                s.weapons
                    .iter()
                    .filter(|(ti, _)| !in_party(*ti))
                    .map(|&(_, id)| (id, None)),
            )
            .collect();
        order.sort_by_key(|&(id, _)| id);
        self.guids = vec![0; n];
        let mut g = next;
        for (_, ti) in order {
            if let Some(ti) = ti {
                self.guids[ti] = g;
            }
            g += 1;
        }
        for ti in 0..n {
            if in_party(ti) {
                self.guids[ti] = party;
                self.gone[ti] = true;
            }
        }
        self.by_guid = self
            .guids
            .iter()
            .enumerate()
            .map(|(i, &g)| (g, i))
            .collect();
        g
    }

    /// `saveload` rev 10 §4.2 "Order of the restored things": the order in which the world draw visits a
    /// sector's things (the movement lists, most recently entered first; `particles` §2.2) follows the entry
    /// order of a save-game load as the update order does: once after the load, every sector list is put in the order
    /// of [`Running::entry_order`] (the restored things by their ids, newest first, then the other things in build
    /// order; the restored order of the file, whatever order the file lists them in).
    pub fn order_lists_by_entry(&mut self) {
        if std::mem::replace(&mut self.entry_lists_done, true) || self.entry_rank.is_empty() {
            return;
        }
        let n = self.world.things.len();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|i| self.entry_rank.get(i).copied().unwrap_or(*i as i64));
        let mut place = vec![usize::MAX; n];
        for (k, &i) in order.iter().enumerate() {
            place[i] = k;
        }
        self.sim
            .order_sector_lists(|t| place.get(t).copied().unwrap_or(usize::MAX));
    }

    /// The guids of the world's things in order of entry (contract §6.6).
    pub fn entry_order(&self) -> Vec<i32> {
        self.entry_indices()
            .into_iter()
            .map(|i| self.guid(i))
            .collect()
    }

    /// [`Running::entry_order`] as thing indices (oldest entry first).
    pub fn entry_indices(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.world.things.len())
            .filter(|&i| !self.gone[i])
            .collect();
        if !self.entry_rank.is_empty() {
            order.sort_by_key(|i| self.entry_rank.get(i).copied().unwrap_or(*i as i64));
        }
        order
    }
}

/// The game modules: world, movement, animation, camera (M4) and the scripts (M5).
pub struct WorldGame {
    game_dir: PathBuf,
    rand: SharedRand,
    selectors: BTreeMap<String, Selector>,
    /// Where each frame's scene goes for the presenter, the frame buffer size and the thing light limit.
    scene: Option<SharedScene>,
    res: (u32, u32),
    /// The run's display state: the game resolution and the render values the display options apply at run time;
    /// taken before each scene is built.
    display: Option<crate::display::SharedDisplay>,
    max_lights: usize,
    /// The options box "3d ui heads" as the render configuration gives
    /// it at start-up: the head views draw the head models only while it is on.
    ui_heads_3d: bool,
    /// The presenter draws with the fast path: the scene build leaves the shadow
    /// silhouettes to the GPU.
    fast_path: bool,
    /// Counts the location starts (the presenter's lightmap key).
    locations: u64,
    /// The sound system (scene music and ambient, `load` §10).
    sound: Option<SharedSound>,
    /// The state shared with the natives.
    pub live: Rc<Live>,
    handle: Handle,
    /// The script VM, once started (jvm_host §11).
    scripts: Option<Scripts>,
    refs: Rc<RefTable>,
    /// The session's user directory (class path, jvm_host §3).
    user_dir: Option<Vec<u8>>,
    /// The save tree as the last checkpoint copied it.
    last_saves: Vec<(String, Vec<u8>)>,
    /// The clock of the last save-game load, until the engine takes it.
    loaded_clock: Option<crate::clock::ClockState>,
    /// The scenario selectors of the location left, for the location a load rebuilds (scenario format §6.2).
    kept_selectors: Option<BTreeMap<String, Option<i32>>>,
    /// The game time of a location start whose start-tick conversation step is still to run before the location's
    /// first thing updates.
    start_tick_ms: Option<i64>,
    /// The things whose clip the start-tick conversation step started: a
    /// clip a script starts in the start tick misses the location's first update (frame 28.71 at t = 36 where a clip
    /// in place before it shows 29.67), so their player update of the start tick does not advance it.
    start_tick_held: std::collections::HashSet<usize>,
    /// The places (position, sector) of the party members at the start of the frame, before its thing updates:
    /// the sound update takes the viewer's (after this frame's input) from them.
    frame_start_places: HashMap<usize, ([f32; 3], Option<u32>)>,
    /// The id bases of the location a network game's client builds, for the build in
    /// progress.
    net_bases: Option<(u32, u32)>,
    /// A network game's client: the walks the host ended (`0x09` with flags 4) that the copy is still walking out, by
    /// thing, with the host's end point.
    net_stops: HashMap<vtm_script::bridge::Guid, [f32; 3]>,
}

/// Loads every sector and point sound of `scenes` (`load` §3.2 "scene sounds"; `nsd` §6: the name without its
/// extension; a sound that does not load drops its record): the point sounds as samples of the sound table. Done when
/// the scene files are read (rev 23: the scenes of a location made resident at a chronicle start, in that tick) and
/// again at a scene begin (the files already read are not opened again).
pub(crate) fn load_scene_sounds(
    snd: &mut crate::sound::SoundSystem,
    scenes: &[Option<vtm_formats::world::nsd::Scene>; 2],
) {
    let stem = |n: &[u8]| {
        let n = String::from_utf8_lossy(n).into_owned();
        match n.rfind('.') {
            Some(i) => n[..i].to_string(),
            None => n,
        }
    };
    // `load` rev 25 §10: the sector and point sounds of both scenes are made in the sound table as samples
    // when the scene files are read, record by record (sector sounds first, then point sounds), so an ambient or
    // music named like one of them (the extension does not count) plays that sample on a 2-D voice.
    for sc in scenes.iter().flatten() {
        for x in &sc.sounds.sector {
            snd.load_point_sound(&stem(&x.name));
        }
        for x in &sc.sounds.point {
            snd.load_point_sound(&stem(&x.name));
        }
    }
}

impl WorldGame {
    /// Game modules over the install `game_dir`; `rand_seed` seeds the engine's random generator; `selectors` are the
    /// scenario's named thing selectors.
    pub fn new(
        game_dir: &Path,
        rand_seed: u32,
        selectors: BTreeMap<String, Selector>,
    ) -> WorldGame {
        let live = Live::new(Rc::default());
        let rand = SharedRand::new(rand_seed);
        live.st.borrow_mut().rand = Some(rand.clone());
        WorldGame {
            game_dir: game_dir.to_path_buf(),
            rand,
            selectors,
            scene: None,
            res: (640, 480),
            display: None,
            max_lights: 4,
            ui_heads_3d: true,
            fast_path: false,
            locations: 0,
            sound: None,
            handle: Handle(Rc::clone(&live)),
            live,
            scripts: None,
            refs: Rc::new(RefTable::load()),
            user_dir: None,
            last_saves: Vec::new(),
            loaded_clock: None,
            kept_selectors: None,
            start_tick_ms: None,
            start_tick_held: Default::default(),
            frame_start_places: HashMap::new(),
            net_bases: None,
            net_stops: HashMap::new(),
        }
    }

    /// Saves and loads in the `SaveGames` folder of the game folder `game_dir` on disk (`vtm play`; see
    /// [`Handle::use_game_folder_saves`]).
    pub fn with_game_folder_saves(self, game_dir: &Path) -> Result<WorldGame, String> {
        self.handle.use_game_folder_saves(game_dir)?;
        Ok(self)
    }

    /// Plays the scene's music and ambient on `sound`.
    pub fn with_sound(mut self, sound: SharedSound) -> WorldGame {
        *self.live.sound.borrow_mut() = Some(Rc::clone(&sound));
        self.sound = Some(sound);
        self
    }

    /// Shares the UI link with the menu runtime (script pane commands, open panes).
    pub fn with_ui(self, ui: UiLink) -> WorldGame {
        let live = Live::new(ui);
        live.st.borrow_mut().rand = Some(self.rand.clone());
        WorldGame {
            handle: Handle(Rc::clone(&live)),
            live,
            ..self
        }
    }

    /// The session's user directory (a class path entry).
    pub fn with_user_dir(mut self, dir: Option<Vec<u8>>) -> WorldGame {
        self.user_dir = dir;
        self
    }

    /// The scenes are drawn with the fast path: the build
    /// leaves the shadow silhouettes to the GPU. Off by default (the exact path).
    pub fn with_fast_path(mut self, on: bool) -> WorldGame {
        self.fast_path = on;
        self
    }

    /// The scene settings, music and ambient of the scene that begins: the music gain m/100 (0..1)
    /// times the `musicVolume` setting; the ambient loop at the current ambient gain, 0.25 before any scene has set
    /// it. The level the scene then sets, L(a), only lowers a playing loop (its gain never rises above its start gain),
    /// so a loop started at 0.25 by this scene keeps it unless L(a) is lower.
    fn scene_sound(&self, ctx: &mut Ctx) {
        // `load` §10, §2 item 7: the settings of the scene that begins come from the world's scenes as they are
        // now; a location scene replaced since the world was loaded (`quests chronicle` §5.3, which begins no
        // scene itself) gives its own at this begin (O `m5/newgame` t = 1201: `CNVT_3_3`'s music).
        if let Some(run) = self.live.st.borrow_mut().running.as_mut() {
            run.world.settings = vtm_game::world::SceneSettings::choose(&run.world.scenes);
        }
        let Some(sound) = self.sound.as_ref() else {
            return;
        };
        let st = self.live.st.borrow();
        let Some(run) = st.running.as_ref() else {
            return;
        };
        let s = &run.world.settings;
        let mut snd = sound.borrow_mut();
        let music_volume = snd.settings().music_volume;
        let name = |n: &[u8]| String::from_utf8_lossy(n).into_owned();
        let music = (!s.music.is_empty()).then(|| {
            let m = (s.music_volume as f32 / 100.0).clamp(0.0, 1.0);
            (name(&s.music), m * music_volume)
        });
        let ambient =
            (!s.ambient.is_empty()).then(|| (name(&s.ambient), load::scene_ambient_level(s)));
        let stem = |n: &[u8]| {
            let n = name(n);
            match n.rfind('.') {
                Some(i) => n[..i].to_string(),
                None => n,
            }
        };
        // Every sector and point sound of both scenes is loaded with the scene (`load` §3.2 "scene sounds",
        // `nsd` §6: the name without its extension; a sound that does not load drops its record), also those
        // not heard in the listener's sector.
        load_scene_sounds(&mut snd, &run.world.scenes);
        // `load` rev 13 §10 (V29): the sector and point sounds of both scenes (`nsd` §6: the name without its
        // extension, volume v / 100) are not started by the scene begin: the frame's sound update starts them by the
        // listener's sector ([`crate::sound::SoundSystem::game_sound_update`], from [`WorldGame::sound_update`]).
        let mut sector = Vec::new();
        let mut point = Vec::new();
        for sc in run.world.scenes.iter().flatten() {
            for x in &sc.sounds.sector {
                sector.push(crate::sound::SectorSound {
                    name: stem(&x.name),
                    vol: x.volume as f32 / 100.0,
                    sectors: x.sectors.clone(),
                });
            }
            for x in &sc.sounds.point {
                point.push(crate::sound::PointSound {
                    name: stem(&x.name),
                    vol: x.volume as f32 / 100.0,
                    pos: x.position,
                    range: x.max_distance,
                    sectors: x.sectors.clone(),
                });
            }
        }
        snd.set_scene_sounds(ctx.events, ctx.t, sector, point);
        // `load` rev 19 §10, `mixer` §1.1 item 4: the distance law of a stereo point sound on a 2-D voice runs
        // from the record's minimum distance, in the order of the point sounds above.
        snd.set_point_sound_min(
            run.world
                .scenes
                .iter()
                .flatten()
                .flat_map(|sc| sc.sounds.point.iter().map(|x| x.min_distance))
                .collect(),
        );
        // The location change switches the duck / mute, which cuts the stored levels first (`natives misc` §4.4
        // rule 2; `neutral dump` rev 15 §6.1, D): the ambient loop below starts at the cut level.
        snd.cut_ambient_level();
        snd.cut_music_level();
        snd.play_scene_streams(
            ctx.events,
            ctx.t,
            music.as_ref().map(|(n, g)| (n.as_str(), *g)),
            ambient.as_ref().map(|(n, g)| (n.as_str(), *g)),
        );
        // The scene's music sets the stored music level to L(m) (`natives misc` §4.5: scene music 50 reads back
        // 50; §4.4 rules 1, 4); a name that does not load changes nothing. The level outlives the
        // location: the main menu's music of a return to the main menu starts at it (`m3/m34_scn_probe` t 85).
        if let Some((n, _)) = &music
            && snd.music() == Some(n.to_ascii_lowercase().as_str())
        {
            snd.set_music_level(load::percent_level(i64::from(s.music_volume)));
        }
    }

    /// The viewer (the thing the camera and the player's input follow, `load` rev 14 §10), its position and sector.
    fn viewer_position(&self) -> Option<([f32; 3], Option<u32>)> {
        let st = self.live.st.borrow();
        st.running.as_ref().and_then(|run| {
            let t = &run.world.things[run.viewer()?];
            Some((t.position, t.sector.map(|x| x as u32)))
        })
    }

    /// The things with a model that the viewer cannot see in this frame's world draw (`world` rev 22 §8
    /// "Things the viewer cannot see"; Q420): H the thing's effective hiding level
    /// or its stored hiding level (other things), D the viewer's detection level; H = 0, the viewer itself and an
    /// actor or player the viewer counts as a friend are seen, else the thing is unseen when D < H. Rev 23:
    /// with H > 0 the seen ones get the model intensity factor that multiplies their alpha: 0.5 for the viewer
    /// and its friends, else 0.3 for D = H, 0.5 for D = H + 1, 1 for D ≥ H + 2 (returned per tested thing).
    fn unseen_things(
        &self,
    ) -> (
        std::collections::HashSet<usize>,
        std::collections::HashMap<usize, f32>,
    ) {
        use vtm_game::ai::AiWorld;
        use vtm_game::ai::consts::effect;
        use vtm_game::ai::perception;
        let (viewer, things) = {
            let st = self.live.st.borrow();
            let Some(run) = st.running.as_ref() else {
                return Default::default();
            };
            let Some(v) = run.viewer() else {
                return Default::default();
            };
            let things: Vec<(usize, i32)> = (0..run.world.things.len())
                .filter(|&ti| {
                    !run.gone[ti]
                        && (run.anims[ti].is_some()
                            || run.world.things[ti].model.is_some()
                            || run.scene.meshes.get(&ti).is_some_and(Option::is_some))
                })
                .map(|ti| (ti, run.guid(ti)))
                .collect();
            (run.guid(v), things)
        };
        let w = &self.handle;
        let d = perception::detection(w, viewer);
        let mut unseen = std::collections::HashSet::new();
        let mut factors = std::collections::HashMap::new();
        for (ti, g) in things {
            let actor = w.is_actor(g) || w.is_player_character(g);
            let h = if actor {
                perception::effective_hiding(w, g)
            } else {
                w.effect_value(g, effect::HIDE)
            };
            let factor = if h <= 0.0 {
                1.0
            } else if g == viewer || (actor && perception::is_friend(w, viewer, g)) {
                0.5
            } else if d < h {
                unseen.insert(ti);
                continue;
            } else if d < h + 1.0 {
                0.3
            } else if d < h + 2.0 {
                0.5
            } else {
                1.0
            };
            factors.insert(ti, factor);
        }
        (unseen, factors)
    }

    /// The listener position of the frame's sound update: the
    /// viewer's position at the start of the frame, before its thing updates (O `m6/teleport_probe18`: the point
    /// sound stops at the first tick whose checkpoint position, taken before the frame, is beyond its range).
    fn sound_listener_position(&mut self) {
        self.frame_start_places = {
            let st = self.live.st.borrow();
            st.running.as_ref().map_or_else(HashMap::new, |run| {
                run.world
                    .party
                    .iter()
                    .copied()
                    .chain(run.viewer())
                    .map(|m| {
                        let t = &run.world.things[m];
                        (m, (t.position, t.sector.map(|x| x as u32)))
                    })
                    .collect()
            })
        };
        let (Some(sound), Some((pos, _))) = (self.sound.as_ref(), self.viewer_position()) else {
            return;
        };
        sound.borrow_mut().set_listener_position(pos);
        self.live.st.borrow_mut().sys.misc.listener_pos = Some(pos);
    }

    /// The frame's sound update (`load` rev 17 §10: after the input step and before the world update; VERIFICATION
    /// Q406, Q561 answered): the party keys are taken in the UI's input step before it,
    /// so a TAB of the frame is a sector change in it (O `party`: the TAB of t 286, the stop at t 316); the listener at
    /// the viewer's place from the start of the frame and the viewer's sector as the listener sector, then the voice
    /// update by the frame's real-time step (voices the world update starts get their first step in the next frame).
    /// Outside the game mode and its paused form (a save or load screen open over the running game) there is no
    /// listener sector: no sector change is noticed and no point sound starts; the voice update still runs.
    fn sound_update(&self, ctx: &mut Ctx) {
        let Some(sound) = self.sound.as_ref() else {
            return;
        };
        let menu_screen = self
            .live
            .ui
            .borrow()
            .open
            .iter()
            .any(|p| crate::sound::NO_LISTENER_SECTOR_SCREENS.contains(&p.as_str()));
        // `load` rev 17 §10: the sound update follows the frame's input and precedes the world update: the
        // viewer after this frame's input (a TAB of the frame), at its place from the start of the frame.
        let viewer = self
            .live
            .st
            .borrow()
            .running
            .as_ref()
            .and_then(|r| r.viewer());
        let start = viewer.and_then(|v| self.frame_start_places.get(&v).copied());
        if let (Some((pos, _)), Some(s)) = (start, self.sound.as_ref()) {
            s.borrow_mut().set_listener_position(pos);
            self.live.st.borrow_mut().sys.misc.listener_pos = Some(pos);
        }
        let sector = start
            .map(|(_, sector)| sector)
            .or_else(|| self.viewer_position().map(|(_, sector)| sector))
            .filter(|_| !menu_screen);
        let dt_s = (ctx.real_dt_ms.max(0.0) / 1000.0) as f32;
        // The film supplies the complete mix. Defer point and sector sounds
        // until we cut to the room, but keep the streaming clock ticking.
        if ctx.gate.as_ref().is_some_and(|g| g.playing_intro()) {
            sound.borrow_mut().voice_update(ctx.events, ctx.t, dt_s);
            return;
        }
        sound
            .borrow_mut()
            .game_sound_update(ctx.events, ctx.t, sector, dt_s);
    }

    /// Publishes each frame's scene in `scene` for a `res` frame buffer, with the render configuration `render`
    ///
    pub fn with_scene(
        mut self,
        scene: SharedScene,
        res: (u32, u32),
        render: &vtm_formats::config::RenderValues,
    ) -> WorldGame {
        self.scene = Some(scene);
        self.res = res;
        self.apply_render(render);
        self
    }

    /// Follows the run's display state: the scene is built for its game resolution, and render values the display
    /// options apply reach the scene as the start-up configuration does.
    pub fn with_display(mut self, display: crate::display::SharedDisplay) -> WorldGame {
        self.res = display.output_size();
        self.display = Some(display);
        self
    }

    /// The render configuration the scene uses: the thing light limit, the UI heads box and the console's render
    /// settings (shadows, decals, model LOD).
    fn apply_render(&mut self, render: &vtm_formats::config::RenderValues) {
        self.max_lights = render.max_thing_lights as usize;
        self.ui_heads_3d = render.detail_flags & UI_HEADS_FLAT_BIT == 0;
        self.live
            .console_settings
            .borrow_mut()
            .configure_render(render);
    }

    /// The player the advancement screen shows while it is open (`party` §5.1: the pane `statusbaradv` is open
    /// and a player is being advanced), else `None`: the head view's player and the one
    /// portrait head the UI update advances.
    fn advancement_shows(&self) -> Option<vtm_script::bridge::Guid> {
        let open = self
            .live
            .ui
            .borrow()
            .open
            .iter()
            .any(|p| p == "statusbaradv");
        self.handle
            .rpg()
            .and_then(|r| r.party.advancing())
            .filter(|_| open)
    }

    fn publish_scene(&mut self, gate: Option<&crate::gate::Gate>) {
        let tactical = gate.is_some();
        if let Some(d) = self.display.clone() {
            if let Some(gate) = gate {
                d.set_size(gate.target_size());
                // Choose the same lighting path for scene preparation and GPU
                // submission, including the first frame after changing floors.
                if d.rt_step() != gate.ray_tracing() {
                    d.set_rt_step(gate.ray_tracing());
                }
                if d.dlss_step() != gate.dlss() {
                    d.set_dlss_step(gate.dlss());
                }
                d.set_hd_enabled(gate.hd_textures());
            }
            self.res = d.output_size();
            if let Some(v) = d.take_render() {
                self.apply_render(&v);
            }
        }
        let Some(slot) = self.scene.as_ref() else {
            return;
        };
        // `max_lights`: the render configuration's, or the console's `thinglights`.
        let (shadow, max_decals, lod, max_lights) = {
            let c = self.live.console_settings.borrow();
            (c.shadow(), c.max_decals, c.lod, c.max_thing_lights as usize)
        };
        self.max_lights = max_lights;
        // `particles` §1 rev 3: the particles' S draws come from the item world's shared generator.
        let rpg = self.handle.rpg();
        // `party` §5.1, `world` §3.4: while the advancement screen is shown, the head view shows the
        // player it advances.
        let advanced = self.advancement_shows();
        let mut item_shared = rpg.as_ref().map(|r| crate::scene3d::ItemShared(&r.items));
        let mut process_shared = crate::particles::ProcessShared;
        let shared: &mut dyn render::world3d::particles::SDraws = match item_shared.as_mut() {
            Some(s) => s,
            None => &mut process_shared,
        };
        let (mut unseen, factors) = self.unseen_things();
        if let Some(gate) = gate {
            gate.conceal_scouted(&self.handle, &mut unseen);
        }
        let filmed = gate.and_then(|g| g.filmed_rooms(&self.handle));
        let mut st = self.live.st.borrow_mut();
        // `world` rev 28 §8 "Things in a conversation": the participants that carry
        // `THING_AF2_CONVERSATION` at this draw; the hold is kept on the model, so one without a model is not held.
        let held: std::collections::HashSet<usize> = conversing_things(&st)
            .into_iter()
            .filter(|&ti| {
                st.running.as_ref().is_some_and(|run| {
                    !run.gone[ti]
                        && (run.anims[ti].is_some()
                            || run.world.things[ti].model.is_some()
                            || run.scene.meshes.get(&ti).is_some_and(Option::is_some))
                })
            })
            .collect();
        let State {
            install,
            running,
            sys,
            full_detail_mark,
            ..
        } = &mut *st;
        let full_detail = *full_detail_mark;
        if let Some(run) = running.as_mut() {
            crate::scene3d::scene_hook(&sys.thing, run);
            // The exact device path remains available for capture replay.
            if self.fast_path
                && gate.is_none()
                && run.scene.environment.as_ref().is_none_or(|a| {
                    a.scene != run.world.scene_stem || a.level != run.world.level_stem
                })
            {
                use crate::scene3d::{atmosphere::Environment, glow};
                let (shining, paint) = install.as_ref().map_or_else(Default::default, |install| {
                    (
                        glow::shining(install, &mut run.assets, &run.world),
                        glow::paint(install, &run.world),
                    )
                });
                run.scene.environment = Some(Environment::from_world(&run.world, &shining, &paint));
            }
            run.scene.shared_light = gate.map_or_else(
                || {
                    self.fast_path
                        && run
                            .scene
                            .environment
                            .as_ref()
                            .is_some_and(|e| !e.place.convent())
                },
                |g| g.lit_world() && !g.convent(),
            );
            run.scene.reflected_light = gate.map_or_else(
                || {
                    run.scene
                        .environment
                        .as_ref()
                        .filter(|e| e.room.fill > 0.)
                        .map_or(0., |e| {
                            crate::scene3d::atmosphere::Look::for_place(e.place).flames as f32
                                * 0.01
                        })
                },
                |g| g.reflected_light(),
            );
            run.scene.gentle_flashes = gate.is_some_and(|g| g.gentle_flashes());
            run.scene.filmed.follow(filmed);
            // Gate framing also attenuates foreground foliage. Apply perception first.
            run.scene.intensity.extend(factors);
            if let Some(gate) = gate
                && let Some(p) = run.controlled()
            {
                gate.style(run, p);
            }
            // `particles` rev 15 §2.2: a thing's own emitter is touched before its attachments' emitters,
            // those the most recently made attachment first (the holder's attach order).
            let mut attached = HashMap::new();
            let holders = sys
                .thing
                .ext
                .iter()
                .filter_map(|(&c, e)| {
                    let (p, ..) = e.parent.as_ref()?;
                    let (ci, pi) = (run.index_of(c)?, run.index_of(*p)?);
                    if let Some(n) = sys
                        .thing
                        .ext
                        .get(p)
                        .and_then(|h| h.children.iter().rposition(|&x| x == c))
                    {
                        attached.insert(ci, n);
                    }
                    Some((ci, pi))
                })
                .chain(
                    // `particles` rev 20 §2.2, `load` §6.1: a blade trail is attached to its
                    // wielder's `Weapon` point, so it is visited after the wielder, and not while the wielder is held
                    // by a conversation or unseen (its emitter, which makes no draw, then leaves by the 60-frame rule).
                    run.trails
                        .iter()
                        .copied()
                        .filter(|&(t, w)| !run.gone[t] && !run.gone[w]),
                )
                .collect();
            // `world` rev 22 §8, `particles` rev 16 §2.2: a thing the viewer cannot see
            // visits none of its attachments (nor their attachments).
            // Rev 28 §8: nor does a thing held by a running conversation.
            let not_visiting: std::collections::HashSet<usize> =
                unseen.union(&held).copied().collect();
            run.scene.unvisited = crate::particles::unvisited_attachments(&holders, &not_visiting);
            run.scene.held = held;
            // Rev 23 / 24 §8: the factor is kept from frame to frame and set again at every test; every
            // visited thing with a model is tested itself, an attached thing included (its own factor); the copy
            // into sub-models reaches only the parts drawn with the thing's own model (`scene3d`), not the things
            // attached to it.

            run.scene.unseen = unseen;
            run.scene.particles.set_holders(holders, attached);
        }
        // The drawn world view: the status bar's when the UI has it open, its left or
        // right half while a shown pane covers the other half.
        let view = {
            let ui = self.live.ui.borrow();
            let hud_open = !tactical && ui.open.iter().any(|p| crate::present::is_hud_pane(p));
            crate::scene3d::world_view(hud_open, ui.covered.iter().copied())
        };
        let styled_before = running.as_ref().and_then(|r| r.scene.styled_frame);
        let frame = match (install.as_ref(), running.as_mut()) {
            (Some(install), Some(run)) => {
                let advanced = advanced.and_then(|g| run.index_of(g));
                // The previous frame, its lists cleared and reused (their capacity kept, performance phases 1b and
                // 1c); the slot gets the new frame below.
                let prev = slot.borrow_mut().take();
                let mut frame = build_frame(
                    install,
                    run,
                    self.res.0,
                    self.res.1,
                    view,
                    self.max_lights,
                    self.locations,
                    shared,
                    &crate::scene3d::Effects {
                        shadow,
                        lod,
                        max_decals,
                        advanced,
                        heads_3d: self.ui_heads_3d,
                        gpu_silhouettes: self.fast_path,
                        full_detail,
                        // `raytracing` §7: the step the presenter draws this frame with (Off on the
                        // exact path, where ray tracing never acts).
                        ray_tracing: if self.fast_path {
                            self.display
                                .as_ref()
                                .map_or(render::device::RayTracing::OFF, |d| {
                                    render::device::RayTracing::new(d.rt())
                                })
                        } else {
                            render::device::RayTracing::OFF
                        },
                    },
                    prev,
                );
                if self.fast_path
                    && gate.is_none()
                    && let Some(env) = &run.scene.environment
                {
                    env.draw(&mut frame);
                }
                Some(frame)
            }
            _ => None,
        };
        // `world` §14.1 rev 13: the dynamic lights' current intensities are recomputed in the world
        // drawing, after the frame's style advance, so a script read at tick point t returns the value of the frame
        // drawn after tick point t − 1 (the reads were one frame late while the recompute ran in the frame's
        // updates, before the drawing advanced the styles).
        if let Some(run) = running.as_ref()
            && run.scene.styled_frame != styled_before
        {
            refresh_light_intensities(&mut sys.thing, &sys.codex.styles.on, run);
        }
        *slot.borrow_mut() = frame;
    }

    fn open_install(&mut self) {
        let mut st = self.live.st.borrow_mut();
        if st.install.is_some() {
            return;
        }
        match Install::open(&self.game_dir) {
            Ok(i) => st.install = Some(i),
            Err(e) => log::error!("game install: {e}"),
        }
        if let Ok(fs) = GameFs::new(&self.game_dir) {
            let res = vtm_formats::model_census::mount(&fs);
            st.clips = Some(ClipLibrary::new(InstallClips { fs, res }));
        }
        drop(st);
        self.handle.open_rpg();
    }

    /// Starts the script VM (jvm_host §11: once, before the main menu opens). A failure leaves the game without
    /// scripts (logged).
    fn start_scripts(&mut self, ctx: &mut Ctx) {
        if self.scripts.is_some() {
            return;
        }
        let world = Box::new(HostWorld(self.handle.clone()));
        match Scripts::boot(
            &self.game_dir,
            self.user_dir.as_deref(),
            ctx.clock.java_clock(),
            world,
        ) {
            Ok(s) => {
                crate::live::install_ports(&self.handle);
                *self.live.host.borrow_mut() = Some(Rc::clone(&s.host));
                self.live.ui.borrow_mut().host = Some(Rc::clone(&s.host));
                self.live.ui.borrow_mut().live = Some(self.handle.clone());
                let conv = crate::live::conv::system(&self.handle);
                self.live.ui.borrow_mut().conv = Some(Rc::clone(&conv));
                *self.live.conv.borrow_mut() = Some(conv);
                // `neutral dump` §6.2 rev 26: the refs of a recorded call are named at the call (during a
                // load, a thing of a later record is not there yet and stays "?").
                let refs = Rc::clone(&self.refs);
                let handle = self.handle.clone();
                vtm_script::bridge::record::set_namer(Some(Box::new(move |c| {
                    crate::script::names_of(c, &refs, &LiveNamer(&handle))
                })));
                self.scripts = Some(s);
            }
            Err(e) => log::error!("script vm: {e}; the game runs without scripts"),
        }
    }

    /// The developer start: loads the location and begins its scene.
    fn developer_start(&mut self, ctx: &mut Ctx, level: &str, scene: &str) -> bool {
        self.open_install();
        if let (Some(gate), Some(sound)) = (ctx.gate.as_deref_mut(), self.sound.as_ref()) {
            gate.begin_sound(&mut sound.borrow_mut(), ctx.events, ctx.t);
        }
        // The current save folder is emptied.
        self.handle.clear_current_saves();
        {
            let mut st = self.live.st.borrow_mut();
            let base = st.next_guid;
            // The light-style switches are process-wide (natives_codex §13.2).
            let styles = st.sys.codex.styles;
            let State { install, clips, .. } = &mut *st;
            let Some(install) = install.as_mut() else {
                return false;
            };
            let loaded = if ctx.gate.is_some() {
                install.chronicle_location(
                    level.as_bytes(),
                    Some(scene.as_bytes()),
                    ctx.t,
                    b"christof",
                )
            } else {
                install.developer_start(level.as_bytes(), Some(scene.as_bytes()), ctx.t)
            };
            let world = match loaded {
                Ok(w) => w,
                Err(e) => {
                    log::error!("developer start {level} / {scene}: {e}");
                    return false;
                }
            };
            let install = &*install;
            let mut world = world;
            if let Some(gate) = ctx.gate.as_deref()
                && !gate.stage_company(install, &mut world)
            {
                log::error!("Missing party actor for {scene}");
                return false;
            }
            let mut running = build_running(install, world, &self.rand, ctx.clock.game_ms() as i64);
            running.scene.styles = styles;
            let next = running.assign_guids(base);
            if let Some(gate) = ctx.gate.as_deref_mut() {
                gate.prepare(&mut running, install);
            }
            // movement rev 7 §9.1: the things made for the location remember "outside" for every region; a thing
            // that starts inside one gets `entered` at its first step there.
            if let Some(clips) = clips.as_mut() {
                level_start_motions(install, &mut running, clips, &mut self.rand, false);
            }
            let mut camera = std::mem::take(&mut running.camera);
            camera.begin_location(&View::of(&running, install));
            if ctx.gate.is_some() {
                camera.frame_melee();
            }
            running.camera = camera;
            // Guids are never given again in a run (contract §11.2).
            st.next_guid = next;
            st.running = Some(running);
            st.sys.seq.location_name = level.to_string();
        }
        self.dev_chronicle(level, scene);
        self.handle.register_start_effects();
        self.handle.register_items();
        self.handle.register_scene_players();
        self.handle.party_location_start(ctx.gate.is_none());
        self.handle.create_brains();
        self.handle.preload_foley();
        self.handle.start_create_foleys();
        // `gate/turns/arena/rooms.rs` sets its rooms up the same way.
        if let Some(gate) = ctx.gate.as_deref() {
            gate.settle_bodies(&self.handle);
        }
        self.locations += 1;
        self.scene_sound(ctx);
        self.begin_scripts(ctx);
        true
    }

    /// Sets the time the scripts see and the tick of stream events made by natives.
    fn script_clock(&self, ctx: &Ctx) {
        let mut st = self.live.st.borrow_mut();
        st.t = ctx.t;
        st.game_ms = ctx.clock.game_ms() as i64;
        drop(st);
        if let Some(h) = self.live.host.borrow().as_ref() {
            h.set_time(ctx.clock.game_ms() as i64);
        }
    }

    /// Writes the natives calls and stream events made since the last flush, at the current tick.
    fn flush(&self, ctx: &mut Ctx, src: Src) {
        let t = ctx.t;
        self.flush_at(ctx, t, src);
    }

    /// Writes what was made after the last flush of the previous frame (by the UI: an answer pick's callbacks) at
    /// that frame's tick.
    fn flush_left(&self, ctx: &mut Ctx) {
        let t = self.live.st.borrow().t;
        self.flush_at(ctx, t, Src::Script);
    }

    fn flush_at(&self, ctx: &mut Ctx, t: u64, src: Src) {
        // A time scale set by a script takes effect from the next frame (natives_codex §16.1).
        let scale = self.live.st.borrow_mut().sys.codex.pending_scale.take();
        if let Some(scale) = scale {
            ctx.clock.set_scale(scale);
        }
        self.handle.take_dialogue();
        let calls = vtm_script::bridge::record::take_typed();
        let streams = std::mem::take(&mut self.live.st.borrow_mut().streams);
        if !calls.is_empty() {
            let namer = LiveNamer(&self.handle);
            for c in &calls {
                ctx.events
                    .push(crate::script::call_event(c, t, src, &self.refs, &namer));
            }
        }
        for mut e in streams {
            set_tick(&mut e, t);
            ctx.events.push(e);
        }
    }

    /// The scripts of a location start (contract §7.2): instances for the scripted scene things in record order;
    /// per scene file, in record order, each one's constructor and `created`; the location save (`save(0)` on each
    /// saved script); `beginscene` to world+chron.
    fn begin_scripts(&mut self, ctx: &mut Ctx) {
        let Some(host) = self.live.host.borrow().clone() else {
            return;
        };
        self.construct_scripts(ctx);
        // Steps 3–4: the location save, then `beginscene`.
        let things = self.handle.run(|r, _| r.entry_order()).unwrap_or_default();
        self.handle.build_cast();
        crate::live::seq::save_world(&self.handle, &host, &things);
        self.autosave(ctx);
        host.begin_scene(None);
        self.flush(ctx, Src::Script);
        self.start_tick_ms = Some(ctx.clock.game_ms() as i64);
    }

    /// The autosave of a location start, before `beginscene`; its file opens go to the `files`
    /// stream.
    pub(crate) fn autosave(&mut self, ctx: &mut Ctx) {
        let clock = ctx.clock.state();
        let opens = self.handle.autosave(&clock);
        self.push_opens(ctx, opens);
    }

    /// File opens of the save tree as `files` events of this tick.
    pub(crate) fn push_opens(
        &mut self,
        ctx: &mut Ctx,
        opens: Vec<vtm_game::save::store::OpenEvent>,
    ) {
        crate::live::save::push_opens(ctx.events, ctx.t, opens);
    }

    /// Steps 1–2 of a location start (contract §7.2) for the live world's scripted things that have no script yet:
    /// instances in record order, then per thing its constructor and `created`.
    fn construct_scripts(&mut self, ctx: &mut Ctx) {
        let Some(host) = self.live.host.borrow().clone() else {
            return;
        };
        self.script_clock(ctx);
        // Step 1: instances, in record order, level scene first.
        let plan: Vec<(usize, i32, String)> = self
            .handle
            .run(|r, _| {
                (0..r.world.things.len())
                    .filter(|&ti| !r.gone[ti] && r.scripts[ti].is_none())
                    .filter_map(|ti| {
                        let t = &r.world.things[ti];
                        let class = t.class.as_ref()?;
                        let class = String::from_utf8_lossy(class).into_owned();
                        let class = class
                            .rsplit_once('.')
                            .map_or(class.clone(), |(s, _)| s.to_owned());
                        Some((ti, r.guid(ti), class))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut made = Vec::new();
        for (ti, guid, class) in &plan {
            if let Some(id) = host.scene_thing(*guid, class) {
                made.push((*ti, *guid, id, class.clone()));
            }
        }
        self.handle.run(|r, _| {
            for (ti, _, id, _) in &made {
                r.scripts[*ti] = Some(*id);
            }
        });
        // Step 2: constructors with the scene arguments, then `created`.
        for (ti, guid, id, class) in &made {
            let types = host.constructor_param_types(class).unwrap_or_default();
            let args = self
                .handle
                .run(|r, _| scene_args(r, *ti, &types))
                .unwrap_or_default();
            host.construct(*id, &args);
            host.thing_alive(*guid);
        }
        self.flush(ctx, Src::Script);
    }

    /// The scene ends (contract §7.3): `endscene(0, 0, exit)` while its things still exist, then the things' scripts
    /// are destroyed.
    fn end_scripts(&mut self, ctx: &mut Ctx, exit: i32) {
        let Some(host) = self.live.host.borrow().clone() else {
            return;
        };
        if self.live.st.borrow().running.is_none() {
            return;
        }
        self.flush_left(ctx);
        self.script_clock(ctx);
        host.end_scene(exit);
        if let Some(c) = self.handle.conv() {
            c.scene_end();
        }
        self.flush(ctx, Src::Script);
        // `startup loop` rev 17 §8: the scene's end stops a member's walk action with its stop foley.
        self.handle.scene_end_walk_stops();
        // `particles` rev 19 §2.2: the scene end empties the active emitter list.
        if let Some(r) = self.live.st.borrow_mut().running.as_mut() {
            r.scene.particles.location_start();
        }
        let guids = self.handle.run(|r, _| r.entry_order()).unwrap_or_default();
        for g in guids {
            host.thing_destroyed(g);
        }
    }

    /// The scenario thing a reference names (scenario format §6.1), as a thing index.
    fn resolve(&self, r: &ScnRef, bindings: &BTreeMap<String, i64>) -> Option<usize> {
        let st = self.live.st.borrow();
        let run = st.running.as_ref()?;
        match r {
            ScnRef::Player => run.world.party.first().copied(),
            ScnRef::Party(n) => run.world.party.get(*n as usize).copied(),
            ScnRef::Selector(k) => run
                .selectors
                .as_ref()?
                .get(k)
                .copied()
                .flatten()
                .and_then(|g| run.index_of(g)),
            ScnRef::Binding(name) => {
                let g = *bindings.get(name.trim_start_matches('$'))?;
                run.index_of(i32::try_from(g).ok()?)
            }
            ScnRef::World => None,
        }
    }

    /// The guid of a scenario thing reference (0 when it names none).
    fn guid_of(&self, r: &ScnRef, bindings: &BTreeMap<String, i64>) -> i32 {
        if let ScnRef::Binding(name) = r {
            return bindings
                .get(name.trim_start_matches('$'))
                .map_or(0, |&g| g as i32);
        }
        if *r == ScnRef::World {
            return vtm_script::natives::seq::WORLD_CURRENT;
        }
        // A selector names its thing by guid, also once the thing is gone (a call then names an id without a thing).
        if let ScnRef::Selector(k) = r {
            let st = self.live.st.borrow();
            return st
                .running
                .as_ref()
                .and_then(|run| run.selectors.as_ref()?.get(k).copied().flatten())
                .unwrap_or(0);
        }
        self.resolve(r, bindings)
            .and_then(|ti| self.handle.run(|run, _| run.guid(ti)))
            .unwrap_or(0)
    }

    /// The script instance bound to the referenced thing.
    fn script_of(&self, r: &ScnRef, bindings: &BTreeMap<String, i64>) -> i32 {
        let g = self.guid_of(r, bindings);
        self.live
            .host
            .borrow()
            .as_ref()
            .and_then(|h| h.own_script(g))
            .unwrap_or(0)
    }

    /// The running instance of a script class (the chronicle's first, else the location's).
    fn script_class(&self, class: &str) -> i32 {
        let host = self.live.host.borrow();
        let Some(h) = host.as_ref() else {
            return 0;
        };
        let all = h.instances();
        h.chronicle()
            .into_iter()
            .find(|id| all.iter().any(|i| i.id == *id && i.class == class))
            .or_else(|| all.iter().find(|i| i.class == class).map(|i| i.id))
            .unwrap_or(0)
    }

    /// Fixes the scenario selectors at the first `level_loaded` checkpoint (scenario format §6.2).
    fn fix_selectors(&mut self) {
        let mut st = self.live.st.borrow_mut();
        let State {
            install, running, ..
        } = &mut *st;
        let Some(run) = running.as_mut() else {
            return;
        };
        if run.selectors.is_some() {
            return;
        }
        let codex = install.as_ref().map(|i| &i.codex);
        let mut out = BTreeMap::new();
        for (name, sel) in &self.selectors {
            let ty = sel.category.as_deref().and_then(|c| {
                codex.and_then(|x| x.type_value(c.trim_start_matches("THING_TYPE_")))
            });
            let mut best: Option<(f64, usize)> = None;
            for (i, t) in run.world.things.iter().enumerate() {
                if run.gone[i] || !t.tmpl.eq_ignore_ascii_case(&sel.template) {
                    continue;
                }
                if ty.is_some_and(|ty| ty != t.thing_type) {
                    continue;
                }
                let p = t.position.map(f64::from);
                let d = ((p[0] - sel.near[0]).powi(2)
                    + (p[1] - sel.near[1]).powi(2)
                    + (p[2] - sel.near[2]).powi(2))
                .sqrt();
                if best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, i));
                }
            }
            let chosen = best.filter(|(d, _)| *d <= 64.0).map(|(_, i)| run.guid(i));
            if chosen.is_none() {
                log::error!("selector @{name}: no {} within 64 units", sel.template);
            }
            out.insert(name.clone(), chosen);
        }
        run.selectors = Some(out);
    }

    fn vec3_arg(&self, a: &Vec3Arg, bindings: &BTreeMap<String, i64>) -> Option<[f64; 3]> {
        match a {
            Vec3Arg::Literal(v) => Some(*v),
            Vec3Arg::PosOf(p) => {
                let ti = self.resolve(&p.pos_of, bindings)?;
                let pos = self.handle.run(|r, _| r.world.things[ti].position)?;
                Some([
                    f64::from(pos[0]) + p.offset[0],
                    f64::from(pos[1]) + p.offset[1],
                    f64::from(pos[2]) + p.offset[2],
                ])
            }
        }
    }

    /// The update of thing `g` in the frame's thing updates: its
    /// movement step and the movement events of its own (the standard motion a walk end,
    /// pause or detour calls for, `animation` §9.3; arrived events, delivered to the scripts at once, §3.5 rev 15;
    /// the walk start / stop foley, `foley` §4.1 rev 6), the region test of its move with the handlers of the
    /// events at once, then an actor's brain and actions ([`Handle::update_actor`]; the click orders
    /// under way in the controlled character's update), then its player update with the foley of its tags and its
    /// attachments (a blade trail at its `Weapon` point, §6.4).
    fn thing_update(
        &mut self,
        ctx: &mut Ctx,
        g: i32,
        lips: &crate::live::conv::LipAdditions,
        controlled: Option<i32>,
        items_done: &mut bool,
    ) {
        let game_ms = ctx.game_dt_ms;
        // `disciplines` §5.2 rev 17: an actor's effect step runs inside its update (`update_actor`),
        // which marks it as updated for the one-shot rule.
        // `neutral dump` §6.7: the draws of the whole update are the updated thing's.
        let _ctx = vtm_platform::draws::context(vtm_platform::draws::Context::Update, || {
            self.live
                .st
                .borrow()
                .running
                .as_ref()
                .and_then(|r| {
                    r.index_of(g)
                        .map(|ti| r.world.things[ti].key.text_untracked())
                })
                .unwrap_or_else(|| vtm_platform::draws::NO_KEY.to_string())
        });
        // `foley` §4.1 rev 6: the walk start / stop foley of actors and players (guid, start).
        let mut walk_foleys: Vec<(i32, bool)> = Vec::new();
        // `movement` §8: the bounce foley of a physics thing (guid, hit surface).
        let mut bounces: Vec<(i32, u32, u32)> = Vec::new();
        let region_now: Vec<ScriptEvent>;
        // `movement` rev 15 §3.5: the arrived events of the walk step reach the scripts inside this update.
        let mut arrived_now: Vec<ScriptEvent> = Vec::new();
        // A walk ended, a pause began or ended: the standard motion is chosen once, after the region events.
        let mut standard = false;
        // `movement` rev 24 §4.3 "Pause": a pause ended in this step at this walk speed.
        let mut pause_end: Option<f32> = None;
        let mut blocked_by = None;
        {
            let mut st = self.live.st.borrow_mut();
            let State {
                install,
                running,
                clips,
                ..
            } = &mut *st;
            let (Some(install), Some(run), Some(_clips)) =
                (install.as_ref(), running.as_mut(), clips.as_mut())
            else {
                return;
            };
            let Some(ti) = run.index_of(g) else {
                return;
            };
            // movement rev 7 §9.1: a walk or tracker step tests the regions.
            if run.sim.steps_in_frame(ti) {
                run.mark_region_test(ti);
            }
            // `movement` §8 rev 20, rev 23: a physics thing that is not frozen turns in each of its steps by
            // its rotation velocity, about its own axes (`combat` §6.3 "Spin", as combat turns a flying
            // projectile), before the move is tested and also when its reaction keeps it in place; a frozen one makes
            // no step. The velocities stored while it was frozen apply once a script clears the bit.
            let spin = run
                .sim
                .physics_turns(ti)
                .then(|| crate::live::combat::spin_angles(run.sim.rot_velocity(ti), game_ms));
            // `neutral dump` rev 30 §6.9: a traced walker's state as its walk work begins.
            crate::wtrace::walk_work(run, ti);
            run.sim.step_thing(ti, u64::from(game_ms));
            // `neutral dump` rev 31 §6.9 `clip`: the standard-motion choices of the step that the engine leaves out.
            crate::wtrace::walk_done(run, ti, |run, speed| {
                standard_walk_entry(install, run, ti, speed)
            });
            if let Some(angles) = spin.filter(|a| *a != [0.0; 3]) {
                let t = &mut run.world.things[ti];
                t.rotation = crate::live::combat::turn_frame(t.rotation, angles);
                t.euler = None;
                run.sim.things[ti].axes = axes_of(&t.rotation);
            }
            for e in run.sim.take_events_of(ti) {
                match e {
                    // The standard motion is chosen once, from the state after the step (a pause's end and the
                    // detour it turns to, `movement` §4.3 rev 12, ask for the same choice).
                    MoveEvent::Blocked { blocker, .. } => blocked_by = Some(run.guid(blocker)),
                    MoveEvent::Idle { .. } => standard = true,
                    MoveEvent::PauseEnd { speed, .. } => pause_end = Some(speed),
                    MoveEvent::Arrived { thing, frame } if !run.gone[thing] => {
                        arrived_now.push(ScriptEvent::arrived(run.guid(thing), frame));
                    }
                    MoveEvent::WalkStart { thing } | MoveEvent::WalkStop { thing }
                        if !run.gone[thing]
                            && run.world.things[thing].is_living(&install.codex) =>
                    {
                        let start = matches!(e, MoveEvent::WalkStart { .. });
                        walk_foleys.push((run.guid(thing), start));
                    }
                    MoveEvent::Bounce {
                        thing,
                        at: Some(at),
                    } if !run.gone[thing] => {
                        bounces.push((run.guid(thing), at.sector, at.surface));
                    }
                    _ => {}
                }
            }
            run.sync_thing_from_sim(ti);
            // `movement` §9.1 rev 10: the region events of the move, handled at once inside it.
            let test = std::mem::take(&mut run.region_test[ti]);
            let mut evs = Vec::new();
            run.region_update(ti, install, test, &mut evs);
            region_now = evs;
        }
        // `movement` §3.5 rev 18: inside the walker's update, first the region events of the move (the
        // handlers at the frame's game time; their natives act at once), then the end of the walk (the stop's foley,
        // `foley` §4.1 rev 8, and the idle clip taken as the standard motion), then the arrived events (rev 15, O
        // `m6/gw2_start_probe17` t = 250: a walk the callback orders starts its clip at frame 0 here and the player
        // update below advances it).
        let host = if region_now.is_empty() && arrived_now.is_empty() {
            None
        } else {
            self.live.host.borrow().clone()
        };
        if let Some(host) = &host {
            host.set_time(ctx.clock.game_ms() as i64);
            for ev in &region_now {
                // `scripts` §3.2: a network game's client raises no region event.
                if self.handle.raises(ev) {
                    host.deliver(ev);
                }
            }
        }
        if let Some(other) = blocked_by
            && let Some(rpg) = self.handle.ai_part()
            && rpg.party.is_member(g)
            && rpg.party.is_member(other)
            && controlled != Some(other)
        {
            rpg.ai.ai.ask_to_yield(&self.handle, g, other);
        }
        for (w, start) in walk_foleys {
            self.handle.walk_foley(w, start);
        }
        // `combat` §3.4 rev 19: the end of a walk (its arrival) clears the walker's attack target.
        if !arrived_now.is_empty() {
            self.handle.note_action_target(g, None);
        }
        for (w, sector, surface) in bounces {
            self.handle.bounce_foley(w, sector, surface);
        }
        if standard {
            let mut st = self.live.st.borrow_mut();
            let State {
                install,
                running,
                clips,
                ..
            } = &mut *st;
            if let (Some(install), Some(run), Some(clips)) =
                (install.as_ref(), running.as_mut(), clips.as_mut())
                && let Some(ti) = run.index_of(g)
            {
                // `world` §13.5 item 1 rev 9: the end of any walk of the controlled character (a scripted
                // one included) ends a running walk-target marker.
                if run.controlled() == Some(ti) && !run.sim.is_moving(ti) {
                    run.scene.queued.end_walk_marker();
                }
                let mut rng = self.rand.clone();
                // Rev 24: the pause's end took the walk clip before the step; when the step then stands the
                // walker again (blocked once more, or its walk ended), the idle clip replaces the walk clip from
                // frame 0, so a walker that stays blocked restarts its idle clip at every pause.
                if let Some(speed) = pause_end
                    && standard_inputs(install, run, ti, false).walking.is_none()
                {
                    request_walk_clip(install, run, ti, clips, &mut rng, speed);
                }
                request_standard(install, run, ti, clips, &mut rng);
            }
        }
        if let Some(host) = &host {
            for ev in &arrived_now {
                host.deliver(ev);
            }
        }
        // A projectile's flight or an explosion's commands: its own movement step.
        self.handle.update_flying_thing(g);
        // `startup loop` rev 18 §8: the thing's action update, after its arrived events: one that
        // finds the walker stopped ends its walk action (a script's walk ordered in an `arrived` handler keeps it).
        if let Some(run) = self.live.st.borrow_mut().running.as_mut()
            && let Some(ti) = run.index_of(g)
        {
            run.sim.action_update(ti);
        }
        // An actor's brain and actions; the player's click orders in the controlled character's update.
        if ctx.gate.is_none() {
            self.handle.update_actor(g, controlled, items_done);
        }
        let mut tags: Vec<(i32, i32)> = Vec::new();
        {
            let mut st = self.live.st.borrow_mut();
            let State {
                install,
                running,
                clips,
                ..
            } = &mut *st;
            let (Some(install), Some(run), Some(clips)) =
                (install.as_ref(), running.as_mut(), clips.as_mut())
            else {
                return;
            };
            let Some(ti) = run.index_of(g) else {
                return;
            };
            let mut rng = self.rand.clone();
            // Q1101: a clip the start-tick conversation step started is not advanced by the start tick's update.
            let held = self.start_tick_held.remove(&ti);
            let step_ms = if held { 0 } else { game_ms };
            // `startup loop` rev 16 §5.7: the lip-sync step of a speaker (after its move
            // step) sets the rounding toward minus infinity for the walk steps that follow, until a shadow cast.
            if lips.rounding.contains(&ti) {
                run.sim.round_down = true;
            }
            player_update(install, run, ti, clips, &mut rng, step_ms, lips, &mut tags);
            // Attachments after the player update: a blade trail follows its wielder's `Weapon`
            // point.
            run.place_trails_of(ti);
        }
        for (t, kind) in tags {
            if kind == -6 {
                if let Some(r) = self.handle.rpg() {
                    r.cast_tags.borrow_mut().push(t);
                }
                continue;
            }
            if kind == -19 {
                if let Some(r) = self.handle.rpg() {
                    r.disc.feeding_clip_end(&self.handle, t);
                }
                continue;
            }
            if kind == -4 {
                self.handle.free_attack_tag(t);
                continue;
            }
            if kind == -8 {
                self.handle.arrow_tag(t);
                continue;
            }
            self.handle.tag_foley(t, kind);
        }
        // `natives thing` §10 rev 16: after the actor and model update (with its tags), the thing, when it
        // is a top-most parent, writes the composed poses of the things attached below it.
        self.handle.compose_links_of(g);
    }

    /// Deletes the things removed since the last update (natives_thing §4.3): their scripts and captures go.
    fn delete_removed(&mut self) {
        let gone: Vec<i32> = self
            .handle
            .run(|r, _| {
                let list = std::mem::take(&mut r.to_delete);
                let mut out = Vec::new();
                for ti in list {
                    if !r.gone[ti] {
                        r.discard_thing(ti);
                        out.push(r.guid(ti));
                    }
                }
                out
            })
            .unwrap_or_default();
        for &g in &gone {
            self.handle.item_thing_deleted(g);
        }
        if let Some(h) = self.live.host.borrow().clone() {
            for g in gone {
                h.thing_destroyed(g);
            }
        }
    }
}

/// Sets the tick of a stream event made by a native.
fn set_tick(e: &mut vtm_trace::dump::Event, t: u64) {
    use vtm_trace::dump::Event as E;
    match e {
        E::Line(l) => l.t = t,
        E::Pane(p) => p.t = t,
        _ => {}
    }
}

/// The cursor the screen-edge strip test of a frame uses, on the virtual 640 × 480 screen: a
/// position a scenario put this tick, else the held pointer's position, else the UI's cursor of the frame before (a
/// pane that holds the cursor: the cursor of the frame before); and the option `MousePitch` (`config` §1.2, on by
/// default).
fn edge_cursor(ctx: &Ctx, ui: &crate::live::UiLinkState) -> ((f32, f32), bool) {
    let cursor = match *ctx.cursor {
        Some(c) => c,
        None if ctx.input.captured() && !ui.cursor_pane => {
            let (x, y) = ctx.input.cursor();
            let (w, h) = ctx.input.config().game_size;
            (
                x as f32 * 640.0 / w.max(1) as f32,
                y as f32 * 480.0 / h.max(1) as f32,
            )
        }
        None => ui.cursor,
    };
    (cursor, !ui.mouse_pitch_off)
}

/// Names guids and instances for the natives stream.
struct LiveNamer<'a>(&'a Handle);

impl crate::script::Namer for LiveNamer<'_> {
    fn thing_key(&self, guid: i32) -> Option<String> {
        // §5.3 "Birth tick" rule 3: an event that names an unseen thing finds it.
        let t = self.0.st().t;
        self.0.look_named(guid, t);
        self.0
            .on(guid, |r, ti, _| r.world.things[ti].key.text())
            .or_else(|| {
                self.0
                    .on_held(guid, |r, ti, _| r.world.things[ti].key.text())
            })
    }

    fn script(&self, id: i32) -> Option<(String, Option<String>)> {
        let inst = self.0.host()?.instance(id)?;
        let on = inst.thing.and_then(|g| self.thing_key(g));
        Some((inst.class, on))
    }
}

/// The constructor arguments of a scripted scene thing from its scene record's parameters (contract §4.3,
/// `nsd` §5.3): read by the declared parameter types; thing parameters name things of the same scene file.
pub(crate) fn scene_args(r: &Running, ti: usize, types: &[String]) -> Vec<Stored> {
    let t = &r.world.things[ti];
    let Some(rec) = scene_record(&r.world, t) else {
        return Vec::new();
    };
    let (stem, instance) = match t.scene_key() {
        Key::Scene { stem, instance, .. } => (stem.clone(), *instance),
        _ => return Vec::new(),
    };
    let word = |p: &vtm_formats::world::nsd::Param| match p.value {
        vtm_formats::world::nsd::ParamValue::Word(w) => Some(w),
        _ => None,
    };
    types
        .iter()
        .enumerate()
        .map(|(i, ty)| {
            let p = rec.params.get(i);
            match ty.as_str() {
                "int" | "short" | "long" => Stored::Int(p.and_then(word).map_or(0, |w| w as i32)),
                "float" => Stored::Float(p.and_then(word).map_or(0.0, f32::from_bits)),
                "java.lang.String" => Stored::Text(
                    p.and_then(|p| p.string())
                        .map(|b| String::from_utf8_lossy(b).into_owned())
                        .unwrap_or_default(),
                ),
                "CodexThing" | "CodexActor" | "CodexRegion" | "CodexPlayer" | "CodexItem"
                | "CodexProp" => {
                    let target = p.and_then(word).filter(|&w| w != u32::MAX);
                    Stored::Thing(target.and_then(|index| {
                        r.world
                            .things
                            .iter()
                            .position(|o| {
                                *o.scene_key()
                                    == Key::Scene {
                                        stem: stem.clone(),
                                        index,
                                        instance,
                                    }
                            })
                            .map(|oi| r.guid(oi))
                    }))
                }
                _ => Stored::Thing(None),
            }
        })
        .collect()
}

/// The movement view of a world thing (movement §2): its template and scene movement modifiers in collected order,
/// the box of shape 3, its pose, sector and the flags the collision rules read.
pub(crate) fn move_thing(
    install: &Install,
    world: &World,
    ti: usize,
    assets: &mut Assets,
) -> MoveThing {
    let t = &world.things[ti];
    let codex = &install.codex;
    let mut m = MoveThing::default();
    for md in &t.modifiers {
        m.apply_modifier(md.id, &md.payload);
    }
    m.ttype = ThingType::from_code(t.thing_type);
    m.pos = t.position.map(f64::from);
    m.yaw = t.reported_orientation()[2];
    m.angles = t.euler.unwrap_or([0.0; 3]).map(f64::from);
    m.axes = t.rotation.map(|r| r.map(f64::from));
    m.sector = t.sector.map(|s| s as u32);
    m.disable_collide = t.flags & codex.flag("DISABLECOLLIDE") != 0;
    m.no_block = t.flags & codex.flag("NOBLOCK") != 0;
    m.camera_block = t.flags & codex.flag("CAMERABLOCK") != 0;
    m.no_region_trigger = t.flags & codex.flag("NOREGIONTRIGGER") != 0;
    m.dead = t.actor_flags & codex.actor_flag("DEAD") != 0;
    m.health = f64::from(t.health);
    let record = scene_record(world, t);
    if let Some(rec) = record {
        m.track = rec
            .frames
            .iter()
            .map(|f| TrackFrame {
                angles: f.angles.map(f64::from),
                pos: f.position.map(f64::from),
            })
            .collect();
    }
    if m.shape == ShapeKind::Box {
        // Movement §2: the stored bounds of the inline mesh of the scene record, else of the id-4 model.
        let inline = record.and_then(|r| r.mesh.as_ref()).map(|mesh| mesh.bounds);
        let model = if inline.is_none() {
            t.model
                .as_ref()
                .and_then(|n| assets.model(install, n))
                .map(|n| n.bounds)
        } else {
            None
        };
        m.bbox = vtm_game::sim::collide::box_of_model(inline, model);
    }
    m
}

/// The scene record a scene thing was built from.
pub(crate) fn scene_record<'a>(
    world: &'a World,
    t: &vtm_game::world::Thing,
) -> Option<&'a vtm_formats::world::nsd::Thing> {
    let Key::Scene { index, .. } = t.scene_key() else {
        return None;
    };
    let slot = match t.origin {
        Origin::LevelScene => 0,
        Origin::LocationScene => 1,
        _ => return None,
    };
    world.scenes[slot].as_ref()?.things.get(*index as usize)
}

/// The running world of a location its load made at game time `made_ms` (the start tick point, `load`):
/// every thing of the world is made there.
#[cfg(test)]
pub(crate) fn rehearsal(install: &Install, world: World) -> Running {
    let mut r = build_running(install, world, &SharedRand::new(1), 0);
    r.assign_guids(1);
    r
}

/// The same without the files that only drawing needs. Most of the loading time goes there.
#[cfg(test)]
pub(crate) fn rehearsal_unseen(install: &Install, world: World) -> Running {
    let mut r = build_unseen(install, world, &SharedRand::new(1));
    r.assign_guids(1);
    r
}

fn build_running(install: &Install, world: World, rand: &SharedRand, made_ms: i64) -> Running {
    let n = world.things.len();
    let mut run = build_unseen(install, world, rand);
    // `load` §3.2: the files the start loads for drawing.
    run.scene.preload = Rc::new(crate::scene3d::loads::start_loads(install, &mut run));
    // `world` rev 30 §14.2: the things' halo materials are held from the build (a resident location never
    // entered included).
    crate::scene3d::holds::hold_halos(&mut run);
    run.scene.particles.location_made(made_ms, n);
    run
}

/// Everything of [`build_running`] but the files the start loads for drawing.
fn build_unseen(install: &Install, world: World, rand: &SharedRand) -> Running {
    let mut assets = Assets::default();
    let mut sim = MoveSim::new(NavLevel::new(&world.level));
    sim.rand = Box::new(rand.clone());
    for ti in 0..world.things.len() {
        let m = move_thing(install, &world, ti, &mut assets);
        sim.add(m);
    }
    let mut anims = Vec::with_capacity(world.things.len());
    for t in &world.things {
        let a = match (&t.model, &t.motion_set) {
            (Some(model), Some(set)) => assets.model(install, model).map(|nod| Animated {
                player: Player::new(nod.bones.len()),
                set: assets.motion_set(install, set),
                model: nod,
            }),
            _ => None,
        };
        anims.push(a);
    }
    // Each blade trail was placed at its wielder's position when it was created; that ties it to
    // the living thing standing there.
    let mut trails = Vec::new();
    for (ti, t) in world.things.iter().enumerate() {
        if t.origin != Origin::BladeTrail {
            continue;
        }
        if let Some(w) = world.things.iter().position(|a| {
            a.origin != Origin::BladeTrail && a.wielded.is_some() && a.position == t.position
        }) {
            trails.push((ti, w));
        }
    }
    let yaws = sim.things.iter().map(|m| m.yaw).collect();
    let angles = sim.things.iter().map(|m| m.angles).collect();
    let n = world.things.len();
    Running {
        guids: Vec::new(),
        by_guid: HashMap::new(),
        gone: vec![false; n],
        to_delete: Vec::new(),
        debris_ramps: HashMap::new(),
        clip_rates: HashMap::new(),
        gazes: HashMap::new(),
        heads: HashMap::new(),
        hands: HashMap::new(),
        calm: false,
        scripts: vec![None; n],
        regions_in: vec![Vec::new(); n],
        region_test: vec![false; n],
        kept_region_places: HashMap::new(),
        region_flags: HashMap::new(),
        entry_rank: HashMap::new(),
        entry_lists_done: false,
        possessed_viewer: None,
        current: 0,
        trails,
        lightmaps: Rc::new(world.level.lightmaps.clone()),
        geo: GeoLevel::new(&world.level),
        camera_walls: None,
        camera_shelves: None,
        world,
        sim,
        camera: Camera::new(),
        anims,
        yaws,
        angles,
        frame_no: 0,
        selectors: None,
        assets,
        scene: crate::scene3d::SceneState::default(),
    }
}

/// The template modifier holding a region's flag word.
const REGION_FLAGS_MODIFIER: u32 = 91;
/// `REGION_NOTRACKING`: the region is not tested (movement §9.1).
const REGION_NOTRACKING: i32 = 1;

/// The animation type of a weapon template (modifier 40), `None` without one.
fn weapon_anim_type(install: &Install, weapon: &str) -> Option<i32> {
    let mods = collect_template(weapon.as_bytes(), &install.tables.templates).ok()?;
    modifiers::find(&mods, WEAPON_ANIM_TYPE).map(Mod::int)
}

/// The inputs of the standard motion choice of a thing; `ai_enemy`: its brain is in its enemy
/// mode (`ai` §3.5 rev 13: the wake-up's request names the mode the brain had before the target).
pub(crate) fn standard_inputs(
    install: &Install,
    run: &Running,
    ti: usize,
    ai_enemy: bool,
) -> StandardInputs {
    let t = &run.world.things[ti];
    let player = matches!(t.key, Key::Player(_));
    // `animation` §8.5 rev 20: a new game's starting character counts the weapon of its character file until its
    // item is made (`Thing::start_weapon`).
    let weapon_type = t
        .start_weapon
        .as_deref()
        .or(t.wielded.as_deref())
        .filter(|_| {
            let put_away = |t: &crate::scene3d::ScriptThing| t.hide_weapon;
            !(run.calm && run.scene.script_things.get(&ti).is_some_and(put_away))
        })
        .map(|w| weapon_anim_type(install, w).unwrap_or(0));
    // Step 1: the weapon type counts for the player, an actor without AI and an actor whose AI is in its enemy mode
    // (the brain's current mode, or the mode the wake-up's request names). Rev 17: the wielded weapon includes the
    // template's default weapon (`wielded` holds it while no weapon item is worn).
    let weapon_counts =
        player || t.ai.is_none() || ai_enemy || crate::live::rpg::brain_in_enemy_mode(run.guid(ti));
    let walking = run.sim.walk(ti).and_then(|w| {
        if w.pause_until.is_none() {
            Some(w.speed as f32)
        } else {
            None
        }
    });
    StandardInputs {
        weapon_type,
        weapon_counts,
        walking,
        hurt: false,
        carry_special: false,
    }
}

/// The standard motion as it is for a walker walking at `speed` (its walk or run clip, `animation` §9.1), whatever
/// its walk state: the clip a pause's end takes.
pub(crate) fn request_walk_clip(
    install: &Install,
    run: &mut Running,
    ti: usize,
    clips: &mut ClipLibrary<InstallClips>,
    rng: &mut dyn RandomSource,
    speed: f32,
) {
    if !run.world.things[ti].is_living(&install.codex) {
        return;
    }
    let mut inputs = standard_inputs(install, run, ti, false);
    inputs.walking = Some(speed);
    if let Some(a) = run.anims[ti].as_mut()
        && let Some(set) = a.set.clone()
    {
        let _ = motion::request_standard(&mut a.player, &set, clips, &inputs, rng);
    }
}

/// The clip file of the standard motion a walker walking at `speed` would be given (`animation` §9.1: the first
/// entry of the chosen identity) and the number of entries of that identity; `None` when no request would be made
/// (not living, no motion set, no identity). Asks nothing of the player and draws no random value: the walker trace
/// record's view of a choice the engine does not make.
fn standard_walk_entry(
    install: &Install,
    run: &Running,
    ti: usize,
    speed: f64,
) -> Option<(Vec<u8>, usize)> {
    if !run.world.things[ti].is_living(&install.codex) {
        return None;
    }
    let mut inputs = standard_inputs(install, run, ti, false);
    inputs.walking = Some(speed as f32);
    let set = run.anims.get(ti)?.as_ref()?.set.as_ref()?;
    let m = motion::standard_motion(set, &inputs)?;
    let entries = set.run(m, false);
    Some((entries.first()?.clip_name(), entries.len()))
}

/// Requests the standard motion of an actor or player on its base layer.
pub(crate) fn request_standard(
    install: &Install,
    run: &mut Running,
    ti: usize,
    clips: &mut ClipLibrary<InstallClips>,
    rng: &mut dyn RandomSource,
) {
    request_standard_as(install, run, ti, clips, rng, false);
}

/// [`request_standard`] with the brain's enemy mode given (`ai_enemy`: the weapon type counts, `animation` §9.1
/// step 1).
pub(crate) fn request_standard_as(
    install: &Install,
    run: &mut Running,
    ti: usize,
    clips: &mut ClipLibrary<InstallClips>,
    rng: &mut dyn RandomSource,
    ai_enemy: bool,
) {
    if !run.world.things[ti].is_living(&install.codex) {
        return;
    }
    let inputs = standard_inputs(install, run, ti, ai_enemy);
    if let Some(a) = run.anims[ti].as_mut()
        && let Some(set) = a.set.clone()
    {
        let _ = motion::request_standard(&mut a.player, &set, clips, &inputs, rng);
    }
    // `hud` §6 rev 3: every choice of a member's standard motion requests its head's idle (`head_hurt` while
    // limping, which the limp's start requests and keeps).
    let hurt = vtm_formats::nms::motion_id(b"head_hurt").map(|m| m.0);
    if run.heads.get(&ti).is_some_and(|h| h.keys[0] != hurt) {
        head_motion(run, clips, ti, b"head_idle", rng);
    }
}

/// The events of a thing's player update that the frame acts on: the foley of footstep and event
/// tags and the cast tag (type 6), collected to be played after the update, and a loop end (type 20).
pub(crate) struct TagSink<'a> {
    guid: i32,
    tags: &'a mut Vec<(i32, i32)>,
    pub loop_end: bool,
}

impl<'a> TagSink<'a> {
    /// A sink for the thing `guid` (0 for a thing that is gone: its tags play nothing).
    pub(crate) fn new(guid: i32, tags: &'a mut Vec<(i32, i32)>) -> TagSink<'a> {
        TagSink {
            guid,
            tags,
            loop_end: false,
        }
    }
}

impl vtm_game::anim::player::EventHandler for TagSink<'_> {
    fn event(&mut self, _p: &mut Player, ev: AnimEvent) {
        if ev.kind == EVENT_LOOP_END {
            self.loop_end = true;
        }
        // §10 type 19 (a `noloop` + `endtag` clip's end, or a tag): the feeding motion restarts [feeding,
        // `disciplines` §8.3 rev 11 "Motions"].
        if ev.kind == vtm_game::anim::player::EVENT_CLIP_END && self.guid != 0 {
            self.tags.push((self.guid, -19));
            return;
        }
        if self.guid == 0 || ev.tag_frame.is_none() {
            return;
        }
        // `animation` §10: the foley of footstep and event tags (played after the update).
        if matches!(ev.kind, 0..=3 | 7 | 9 | 11 | 12) {
            self.tags.push((self.guid, ev.kind as i32));
            // `neutral dump` rev 31 §6.9 `foley` `tag`: the layer, clip and frame of the tag (walker trace record).
            crate::wtrace::note_tag(self.guid, ev.kind, ev.layer, _p);
        }
        // §10 type 6: the discipline being cast takes effect [disciplines].
        if ev.kind == 6 {
            self.tags.push((self.guid, -6));
        }
        // §10 types 4 and 5, the attack frames: a
        // running swing counts its own tags; the others are handed to combat after the update.
        if ev.kind == 4 || ev.kind == 5 {
            self.tags.push((self.guid, -4));
        }
        // §10 type 8: the wielded model's arrow mesh is shown.
        if ev.kind == 8 {
            self.tags.push((self.guid, -8));
        }
    }
}

/// The player update of thing `ti` in the frame's thing updates: the mouth shapes of a
/// talking thing first, then the update with the frame's step (`game_ms`), a loop end choosing the standard motion,
/// and the pose. The tags' foleys are collected in `tags`.
#[allow(clippy::too_many_arguments)]
fn player_update(
    install: &Install,
    run: &mut Running,
    ti: usize,
    clips: &mut ClipLibrary<InstallClips>,
    rng: &mut SharedRand,
    game_ms: u32,
    lips: &crate::live::conv::LipAdditions,
    tags: &mut Vec<(i32, i32)>,
) {
    let frame_no = run.frame_no;
    // `animation` §8.7 rev 6: a start-hidden actor's `hidden` clip (action layer, requested when it was brought
    // alive) plays and holds its last frame; the covered base clip stays at frame 0.
    let mut dt = dt_from_ms(game_ms);
    // `items` §7 rev 6: a container's debris slows its clip to a stop over 9,000 ms.
    if let Some(&start) = run.debris_ramps.get(&ti) {
        dt *= debris_speed(i64::from(game_ms) - start);
    }
    if let Some(&rate) = run.clip_rates.get(&ti) {
        dt *= rate;
    }
    // `neutral dump` rev 31 §6.9: the walker trace record's players are handed again (a grown thing list moves them).
    crate::wtrace::refresh(run);
    let Some(a) = run.anims[ti].as_mut() else {
        return;
    };
    let g = if run.gone[ti] { 0 } else { run.guids[ti] };
    let mut handler = TagSink::new(g, tags);
    if let Some(adds) = lips.things.get(&ti) {
        a.player.ensure_pose(frame_no);
        vtm_game::rpg::conversation::lips::add_to_pose(&mut a.player.pose, adds);
    }
    // The update first; the pose is evaluated after a loop end was handled, so that the cross-fade a replacement
    // starts takes the last pose shown, never the pose of the fidget's frame past its end (which extrapolates past
    // the last key, §5.4, and may be infinite).
    a.player.update(dt, &mut handler);
    // `animation` §10 type 20: actors choose their standard motion (the fidget clip is replaced at frame 0 in the
    // same update, §5.4).
    if handler.loop_end {
        let starts = a.player.starts();
        request_standard(install, run, ti, clips, rng);
        if let Some(a) = run.anims[ti].as_mut() {
            // §5.5 rev 13: a cross-fade started inside the update counts it as its update 1 (O `m5/newgame` t = 706:
            // the blade trail is the blend with w = 0.835).
            if a.player.starts() != starts && a.player.weight == 1.0 {
                a.player.fade_step(dt);
            }
            a.player.evaluate();
        }
    } else if let Some(a) = run.anims[ti].as_mut()
        && !a.player.frozen
    {
        // `animation` §6.4 rev 19: a frozen model is not evaluated by its thing's update, only when drawn.
        a.player.ensure_pose(frame_no);
    }
    if let Some(look) = run.gazes.get_mut(&ti)
        && let Some(a) = run.anims[ti].as_mut()
    {
        look.turn(a, dt_from_ms(game_ms));
    }
}

/// Somebody whose head follows what goes on around them.
#[derive(Debug, Default)]
pub struct Looking {
    pub gaze: vtm_game::anim::gaze::Gaze,
    neck: Option<Option<vtm_game::anim::gaze::Neck>>,
}

impl Looking {
    /// Turns the head on top of the pose of this frame.
    fn turn(&mut self, a: &mut Animated, dt: f32) {
        let neck = self.neck.get_or_insert_with(|| {
            a.set
                .as_deref()
                .and_then(|set| vtm_game::anim::gaze::Neck::of(&a.model, set))
        });
        a.player.unbend();
        let Some(neck) = neck else { return };
        let world = vtm_game::anim::pose::bone_world(&a.model, &a.player.pose);
        let add = self.gaze.step(neck.facing(&world), dt);
        let turned = neck.turned(&a.model, &a.player.pose, &world, add);
        a.player.bend(&turned);
    }
}

/// The animation part of bringing things alive and of the scene begin: every animated
/// thing requests its creation motion on the action layer, then actors and players take their standard motion on
/// the base layer, in world order. `restored`: the things come from a saved state (a save-game load, a location
/// entered again from its saved file) and are not brought alive again.
pub(crate) fn level_start_motions(
    install: &Install,
    run: &mut Running,
    clips: &mut ClipLibrary<InstallClips>,
    rng: &mut SharedRand,
    restored: bool,
) {
    let order: Vec<usize> = (0..run.world.things.len()).collect();
    level_start_motions_in(install, run, clips, rng, restored, &order);
}

/// [`level_start_motions`] with the things visited in `order` (thing indices; `saveload` rev 12 §4.2: a load
/// makes the standard motions' speed draws in the world file's record order, a scene-file thing at its own place).
pub(crate) fn level_start_motions_in(
    install: &Install,
    run: &mut Running,
    clips: &mut ClipLibrary<InstallClips>,
    rng: &mut SharedRand,
    restored: bool,
    order: &[usize],
) {
    for &ti in order {
        bring_alive_motions(install, run, ti, clips, rng, restored);
    }
    // `animation` §6.4 rev 13, 14: the blade trails made in the location-load tick take their wielders' pose now,
    // before the location's first update (the standard motion at frame 0, §8.5). No frame is drawn before that update,
    // so it does not evaluate the pose again: in the location's first frame the
    // trails show this pose under the wielders' rotation after their first update (O `m6/reorient_load_probe12`
    // t = 7, `trail_pose24c.tsv` group `reorient`).
    let first = run.frame_no + 1;
    let wielders: Vec<usize> = run.trails.iter().map(|&(_, w)| w).collect();
    for w in wielders {
        if let Some(a) = run.anims[w].as_mut() {
            a.player.ensure_pose(first);
        }
        run.place_trails_of(w);
    }
}

/// The render flag of the things that request their `create` motion a first time when they are
/// brought alive (`load` §4.4 rev 12, `animation` §8.4 rev 11; shipped: flags, banners, signs, curtains, a buoy).
const RENDERFLAG_CREATE_TWICE: i32 = 256;

/// The things a conversation holds (`THING_AF2_CONVERSATION` set, `conversation`), world order: the
/// participants of `world` rev 17 §8.1 "Highlight level".
fn conversing_things(st: &crate::live::State) -> std::collections::HashSet<usize> {
    let (Some(install), Some(run)) = (st.install.as_ref(), st.running.as_ref()) else {
        return Default::default();
    };
    let bit = install
        .codex
        .actor_flag2
        .value_of("THING_AF2_CONVERSATION")
        .unwrap_or(0);
    if bit == 0 {
        return Default::default();
    }
    st.sys
        .actor
        .ext
        .iter()
        .filter(|(_, e)| e.flags2.unwrap_or(0) & bit != 0)
        .filter_map(|(&g, _)| run.index_of(g))
        .collect()
}

/// `world` §14.1 rev 13, `natives thing` §11 rev 8: the current intensities of the dynamic lights,
/// recomputed in the world drawing after the frame's style advance (base × the factor of the light's style, from the
/// curves just advanced) for the lights whose thing is in a sector of the drawing's visible set; any other light keeps
/// its value. A script read at tick point t therefore sees the frame drawn after tick point t − 1, and a value set by
/// script holds until the next drawing.
fn refresh_light_intensities(
    thing: &mut crate::live::thing::ThingState,
    on: &[bool],
    run: &Running,
) {
    let visible = |g: i32| {
        run.index_of(g)
            .and_then(|ti| {
                let s = run.world.things[ti].sector?;
                Some(!run.gone[ti] && run.scene.visible_sectors.contains(&s))
            })
            .unwrap_or(false)
    };
    thing.recompute_lights(on, visible);
}

/// The motions of bringing one thing alive: the creation motion on the
/// action layer; for an actor with `THING_AF_STARTHIDDEN` the `hidden` motion (257) on the action layer at speed 30
/// (its brain's creation, before the standard motion is chosen; a set without the entry changes nothing); the
/// standard motion on the base layer; then the pose is evaluated once with these clips at frame 0, so that a clip
/// started later in the start tick with a cross-fade takes it as the fade source.
fn bring_alive_motions(
    install: &Install,
    run: &mut Running,
    ti: usize,
    clips: &mut ClipLibrary<InstallClips>,
    rng: &mut dyn RandomSource,
    restored: bool,
) {
    bring_alive_first(run, ti, clips, rng);
    bring_alive_rest(install, run, ti, clips, rng, restored);
}

/// The steps of bringing a thing alive before its `create` foley: its home pose (`save`
/// rev 7 §4.1: the pose it has when it is brought alive; a restored thing keeps the one of its record) and, for a
/// thing with render flag 256, the first request of its `create` motion (an action-layer start, with the speed draw of
/// a `variable` clip, `animation` §4.2, §4.3, §8.4 rev 11). These steps also run again for a restored thing.
pub(crate) fn bring_alive_first(
    run: &mut Running,
    ti: usize,
    clips: &mut ClipLibrary<InstallClips>,
    rng: &mut dyn RandomSource,
) {
    {
        let t = &mut run.world.things[ti];
        if t.birth_pose.is_none() {
            t.birth_pose = Some((t.rotation, t.position));
        }
    }
    let twice =
        crate::scene3d::template_render_flags(&run.world.things[ti]) & RENDERFLAG_CREATE_TWICE != 0;
    if twice
        && let Some(a) = run.anims[ti].as_mut()
        && let Some(set) = a.set.clone()
    {
        let _ = motion::request(&mut a.player, &set, clips, &motion::create_request(), rng);
    }
}

/// The animation steps of bringing a thing alive after its `create` foley: the `create`
/// motion request of every thing with a motion set (the second one of a render-flag-256 thing, the one that stays;
/// not for a `restored` thing, which is not brought alive again); for an actor with `THING_AF_STARTHIDDEN` the `hidden`
/// motion (257) on the action layer at speed 30; the standard motion on the base layer;
/// then the pose is evaluated once with these clips at frame 0.
pub(crate) fn bring_alive_rest(
    install: &Install,
    run: &mut Running,
    ti: usize,
    clips: &mut ClipLibrary<InstallClips>,
    rng: &mut dyn RandomSource,
    restored: bool,
) {
    let start_hidden = install.codex.actor_flag("STARTHIDDEN");
    let hidden = start_hidden != 0
        && run.world.things[ti].is_living(&install.codex)
        && run.world.things[ti].actor_flags & start_hidden != 0;
    if let Some(a) = run.anims[ti].as_mut()
        && let Some(set) = a.set.clone()
    {
        if !restored {
            let _ = motion::request(&mut a.player, &set, clips, &motion::create_request(), rng);
        }
        if hidden && let Some((id, _)) = vtm_formats::nms::motion_id(b"hidden") {
            let req = motion::MotionRequest::game(id, vtm_game::anim::player::LayerId::Action);
            let _ = motion::request(&mut a.player, &set, clips, &req, rng);
        }
    }
    request_standard(install, run, ti, clips, rng);
    if let Some(a) = run.anims[ti].as_mut() {
        a.player.evaluate();
    }
}

/// The movement state's axes of a thing's rotation (its rows; `movement` §2: the box of shape 3 lies in the thing's
/// own axes).
pub(crate) fn axes_of(rot: &orient::Matrix) -> [[f64; 3]; 3] {
    rot.map(|r| r.map(f64::from))
}

/// The rotation matrix of a walker facing `yaw` (movement §1, §3.3): the facing direction as its forward row, upright.
pub(crate) fn facing_matrix(yaw: f64) -> orient::Matrix {
    // P1: the platform-independent sine and cosine (the walkers' matrices are saved, `save` §4.1).
    let (s, c) = vtm_game::maths::sin_cos_deg(yaw);
    [
        [c as f32, s as f32, 0.0],
        [-s as f32, c as f32, 0.0],
        [0.0, 0.0, 1.0],
    ]
}

/// What the camera sees of the running location.
pub(crate) struct View<'a> {
    run: &'a Running,
    obstacles: Obstacles,
}

impl<'a> View<'a> {
    pub(crate) fn of(run: &'a Running, install: &Install) -> View<'a> {
        // Movement §5.4: the props without `THING_FLAG_DISABLECOLLIDE` (the sweep counts only the `CAMERABLOCK`
        // ones) and the regions with `REGION_CAMERACLIP` and a hull mesh.
        let prop = install.codex.type_value("PROP");
        let mut obstacles = Obstacles {
            regions: crate::camclip::camera_clip_regions(run),
            ..Obstacles::default()
        };
        for (i, t) in run.world.things.iter().enumerate() {
            let m = &run.sim.things[i];
            let is_prop = Some(t.thing_type) == prop;
            // The films know furniture that stands around people by its faces.
            let shelf = (run.camera_shelves.as_ref()).is_some_and(|s| s.things.contains(&i));
            if shelf || run.gone.get(i) == Some(&true) {
                continue;
            }
            let pane = bulky::pane(run, i);
            let glass = pane.is_some();
            let body = if glass {
                pane
            } else if m.disable_collide {
                let seen = run.scene.looks.get(i).is_none_or(|l| l.alpha > 0.2);
                seen.then(|| bulky::clutter(run, i)).flatten()
            } else if is_prop || m.shape == ShapeKind::Box {
                Some(Body::of(m, m.pos))
            } else {
                bulky::van(run, i)
            };
            let Some(body) = body else { continue };
            obstacles.props.push(Prop {
                sector: m.sector,
                body,
                camera_block: glass || is_prop && m.camera_block,
            });
        }
        View { run, obstacles }
    }

    fn thing(&self, id: ThingId) -> Option<&vtm_game::world::Thing> {
        self.run.world.things.get(id.0 as usize)
    }
}

impl CameraWorld for View<'_> {
    fn tactical_space(&self) -> Option<vtm_game::camera::collision::Space<'_>> {
        Some(vtm_game::camera::collision::Space {
            walls: self.run.camera_walls.as_ref()?,
            level: &self.run.geo,
            obstacles: &self.obstacles,
        })
    }

    fn enclosure(&self) -> Option<&vtm_game::camera::collision::Walls> {
        let shelves = self.run.camera_shelves.as_ref()?;
        let gone = |&i: &usize| self.run.gone.get(i) == Some(&true);
        (!shelves.things.iter().any(gone)).then_some(&shelves.faces)
    }

    fn thing_position(&self, id: ThingId) -> Option<Vec3> {
        self.thing(id).map(|t| t.position)
    }

    fn sector_containing(&self, p: Vec3, kept: Option<usize>) -> Option<usize> {
        vtm_game::world::sectors::containing_sector(&self.run.world.sectors, p, kept)
    }

    fn thing_sector(&self, id: ThingId) -> Option<usize> {
        self.thing(id).and_then(|t| t.sector)
    }

    fn thing_basis(&self, id: ThingId) -> Option<Basis> {
        self.thing(id).map(|t| Basis {
            right: t.rotation[0],
            forward: t.rotation[1],
            up: t.rotation[2],
        })
    }

    fn helmet_point(&self, id: ThingId) -> Option<Vec3> {
        self.thing(id)?;
        self.run.helmet(id.0 as usize)
    }

    fn bare_face(&self, id: ThingId) -> Option<Vec3> {
        self.run.bare_face(id.0 as usize)
    }

    fn head_span(&self, id: ThingId) -> Option<HeadSpan> {
        self.thing(id)?;
        let a = self.run.anims.get(id.0 as usize)?.as_ref()?;
        HeadSpan::of(&a.model, a.set.as_ref()?)
    }

    fn built_backwards(&self, id: ThingId) -> bool {
        self.run.built_backwards(id.0 as usize)
    }

    fn head_point(&self, id: ThingId) -> Option<Vec3> {
        // `camera` §8.3: the `Helmet` point; otherwise the position raised by the collision height (cylinder) or
        // radius. Rev 5: in the location's start tick the pose is the standard motion at frame 0, evaluated when the
        // thing was brought alive.
        if let Some(p) = self.helmet_point(id) {
            return Some(p);
        }
        let i = id.0 as usize;
        let t = self.thing(id)?;
        let m = &self.run.sim.things[i];
        let h = match m.shape {
            ShapeKind::Cylinder => m.height as f32,
            ShapeKind::None => HEAD_FALLBACK,
            _ => m.radius as f32,
        };
        Some([t.position[0], t.position[1], t.position[2] + h])
    }

    fn viewer(&self) -> Option<ThingId> {
        self.run.viewer().map(|i| ThingId(i as u32))
    }

    fn controlled(&self) -> Option<ThingId> {
        self.viewer()
    }

    fn follow_sweep(
        &self,
        followed: Option<ThingId>,
        from: Vec3,
        dir: Vec3,
        length: f32,
        radius: f32,
    ) -> Option<f32> {
        let hint = followed.and_then(|f| self.run.sim.things.get(f.0 as usize)?.sector);
        self.run
            .geo
            .follow_sweep_f32(hint, from, dir, length, radius, &self.obstacles)
    }

    fn shot_line_test(
        &self,
        target: Option<ThingId>,
        from: Vec3,
        dir: Vec3,
        length: f32,
    ) -> Option<f32> {
        let hint = target.and_then(|f| self.run.sim.things.get(f.0 as usize)?.sector);
        self.run.geo.shot_line_f32(hint, from, dir, length)
    }
}

impl Running {
    /// Adds a thing created while the location runs (natives_thing §4.1): it enters the world (newest), gets its
    /// movement state, animation player, creation and standard motions. Returns its index.
    pub(crate) fn add_thing(
        &mut self,
        install: &Install,
        thing: vtm_game::world::Thing,
        guid: i32,
        clips: Option<&mut ClipLibrary<InstallClips>>,
        rand: &mut SharedRand,
    ) -> usize {
        self.add_thing_as(install, thing, guid, clips, rand, true)
    }

    /// [`Running::add_thing`] with only the bring-alive steps before the `create` foley: the
    /// caller plays the foley and then runs [`bring_alive_rest`].
    pub(crate) fn add_thing_staged(
        &mut self,
        install: &Install,
        thing: vtm_game::world::Thing,
        guid: i32,
        clips: Option<&mut ClipLibrary<InstallClips>>,
        rand: &mut SharedRand,
    ) -> usize {
        self.add_thing_as(install, thing, guid, clips, rand, false)
    }

    fn add_thing_as(
        &mut self,
        install: &Install,
        thing: vtm_game::world::Thing,
        guid: i32,
        clips: Option<&mut ClipLibrary<InstallClips>>,
        rand: &mut SharedRand,
        whole: bool,
    ) -> usize {
        let ti = self.world.things.len();
        let mut thing = thing;
        // `save` rev 7 §4.1: a thing created while the game runs keeps the pose it was created with as its home.
        if thing.birth_pose.is_none() {
            thing.birth_pose = Some((thing.rotation, thing.position));
        }
        self.world.things.push(thing);
        self.guids.push(guid);
        self.by_guid.insert(guid, ti);
        let m = move_thing(install, &self.world, ti, &mut self.assets);
        self.yaws.push(m.yaw);
        self.angles.push(m.angles);
        self.sim.add(m);
        let t = &self.world.things[ti];
        let a = match (&t.model, &t.motion_set) {
            (Some(model), Some(set)) => {
                let (model, set) = (model.clone(), set.clone());
                self.assets.model(install, &model).map(|nod| Animated {
                    player: Player::new(nod.bones.len()),
                    set: self.assets.motion_set(install, &set),
                    model: nod,
                })
            }
            _ => None,
        };
        self.anims.push(a);
        self.gone.push(false);
        self.scripts.push(None);
        self.regions_in.push(Vec::new());
        self.region_test.push(false);
        if let Some(clips) = clips {
            if whole {
                bring_alive_motions(install, self, ti, clips, rand, false);
            } else {
                bring_alive_first(self, ti, clips, rand);
            }
        }
        ti
    }
}

impl Running {
    /// The blade trails and their wielders (thing indices), for a wielded weapon that changes (m6-int-scn2).
    pub(crate) fn trails_mut(&mut self) -> &mut Vec<(usize, usize)> {
        &mut self.trails
    }

    /// Moves every blade trail to its wielder's `Weapon` attachment point in the current pose.
    #[allow(dead_code)]
    fn place_trails(&mut self) {
        for wi in self.trails.iter().map(|&(_, w)| w).collect::<Vec<_>>() {
            self.place_trails_of(wi);
        }
    }

    /// Moves the blade trails of wielder `wielder` to its `Weapon` attachment point: the bone
    /// part from the pose last evaluated, the object part from the wielder's rotation and position as they stand
    /// now (rev 14). The trail's sector: the wielder's sector when that contains the
    /// point, else the first sector in `.nil` order that contains it, else the wielder's sector (a wielder in no
    /// sector leaves it unchanged).
    pub(crate) fn place_trails_of(&mut self, wielder: usize) {
        let weapon = vtm_formats::nms::attach_id(b"Weapon").unwrap_or(0);
        for k in 0..self.trails.len() {
            let (ti, wi) = self.trails[k];
            if wi != wielder {
                continue;
            }
            let frame_no = self.frame_no;
            let wielder = &self.world.things[wi];
            let rot = wielder.rotation;
            let object = vtm_game::anim::pose::Affine {
                r: std::array::from_fn(|i| std::array::from_fn(|c| f64::from(rot[c][i]))),
                t: wielder.position.map(f64::from),
            };
            let Some(a) = self.anims[wi].as_mut() else {
                continue;
            };
            let Some(set) = a.set.clone() else { continue };
            let pose = a.player.attachment_pose(frame_no).to_vec();
            let bones = vtm_game::anim::pose::bone_world(&a.model, &pose);
            // `load` §6.1 rev 3: the bone of the `Weapon` point, no offset, no turn of its own.
            let Some(f) = vtm_game::anim::pose::trail_frame(&set, weapon, &bones, &object) else {
                continue;
            };
            let p = f.t.map(|v| v as f32);
            if p.iter().any(|v| !v.is_finite()) {
                log::debug!(
                    "trail of {}: non-finite pose ({:?})",
                    self.world.things[wi].key.text_untracked(),
                    anim_entries(&a.player)
                );
                continue;
            }
            let rot: vtm_game::world::orient::Matrix =
                std::array::from_fn(|c| std::array::from_fn(|i| f.r[i][c] as f32));
            let hint = self.world.things[wi].sector;
            let sector = vtm_game::world::sectors::containing_sector(&self.world.sectors, p, hint)
                .or(hint)
                .or(self.world.things[ti].sector);
            let t = &mut self.world.things[ti];
            t.position = p;
            t.rotation = rot;
            t.euler = None;
            t.sector = sector;
            let m = &mut self.sim.things[ti];
            m.pos = p.map(f64::from);
            m.sector = sector.map(|s| s as u32);
        }
    }

    /// Writes a whole rotation that the movement state keeps as it is (the Euler round trips and the composition of
    /// `load` rev 9 §8.3 and `natives thing` rev 10 §6.2): the facing yaw is the reported one and is noted as
    /// written, so the write-back does not rebuild the matrix from the yaw. `angles` are the tracker angles to note.
    pub(crate) fn keep_rotation(
        &mut self,
        ti: usize,
        rot: orient::Matrix,
        angles: Option<[f32; 3]>,
    ) {
        let t = &mut self.world.things[ti];
        t.rotation = rot;
        t.euler = None;
        let yaw = orient::reported(&rot)[2];
        let m = &mut self.sim.things[ti];
        m.yaw = yaw;
        // `movement` §2: the box turns with the thing (see [`Running::sync_thing_from_sim`]).
        m.axes = axes_of(&rot);
        if let Some(a) = angles {
            m.angles = a.map(f64::from);
            self.angles[ti] = m.angles;
        }
        self.yaws[ti] = yaw;
    }

    /// Whether the face of a thing's model looks over its back.
    pub(crate) fn built_backwards(&self, i: usize) -> bool {
        let a = self.anims.get(i).and_then(Option::as_ref);
        a.is_some_and(|a| {
            a.set
                .as_deref()
                .is_some_and(|set| vtm_game::anim::gaze::built_backwards(&a.model, set))
        })
    }

    /// `camera` §8.3, §6.9: the world position of the `Helmet` attachment point in the thing's current animated
    /// pose when its model and motion set define it.
    pub(crate) fn helmet(&self, i: usize) -> Option<Vec3> {
        let t = self.world.things.get(i)?;
        let a = self.anims.get(i).and_then(Option::as_ref)?;
        let set = a.set.as_ref()?;
        let helmet = vtm_formats::nms::attach_id(b"Helmet")?;
        let bones = vtm_game::anim::pose::bone_world(&a.model, &a.player.pose);
        vtm_game::anim::pose::attachment_point(set, helmet, &bones, &object_of(t))
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .map(|p| p.map(|v| v as f32))
    }

    /// Where the face of somebody without a body hangs just now.
    pub(crate) fn bare_face(&self, i: usize) -> Option<Vec3> {
        let t = self.world.things.get(i)?;
        let a = self.anims.get(i).and_then(Option::as_ref)?;
        let p = vtm_game::anim::pose::bare_face(&a.model, a.set.as_ref()?, &a.player.pose)?;
        let p = object_of(t).apply(p);
        (p.iter().all(|v| v.is_finite())).then(|| p.map(|v| v as f32))
    }

    /// Writes the movement state back to the world things: position, sector, and the orientation of a thing whose
    /// facing (walkers) or track angles (trackers) changed.
    pub(crate) fn sync_from_sim(&mut self) {
        for i in 0..self.world.things.len() {
            self.sync_thing_from_sim(i);
        }
    }

    /// [`Running::sync_from_sim`] for thing `i` alone.
    ///
    /// `movement` §2 "The box of shape 3": the box is the model's bounds **in the thing's own axes**, so a
    /// rotation written back here also turns the movement state's axes.
    /// Before, the axes stayed those of the thing's setup: a door turned by `RotatePivot`
    /// or by a track move with angles was drawn open while its box (the cursor ray of `hud` §13.1, the reach of
    /// `combat` §3.2, the walkers' thing collisions) stood as the closed leaf at the turned position.
    pub(crate) fn sync_thing_from_sim(&mut self, i: usize) {
        let (Some(m), Some(t)) = (self.sim.things.get_mut(i), self.world.things.get_mut(i)) else {
            return;
        };
        t.position = m.pos.map(|v| single(v) as f32);
        t.sector = m.sector.map(|s| s as usize);
        if m.move_kind == MoveKind::Tracker && m.angles != self.angles[i] {
            self.angles[i] = m.angles;
            let a = m.angles.map(|v| v as f32);
            t.euler = Some(a);
            t.rotation = orient::matrix_of_euler(a);
            m.axes = axes_of(&t.rotation);
        } else if m.yaw != self.yaws[i] {
            self.yaws[i] = m.yaw;
            t.rotation = facing_matrix(m.yaw);
            t.euler = None;
            m.axes = axes_of(&t.rotation);
        }
    }
}

impl Game for WorldGame {
    fn module_start(&mut self, ctx: &mut Ctx) {
        self.open_install();
        // Script videos play only with videos on (startup_loop §6.3, §6.4).
        self.handle.set_videos_on(!ctx.options.videos_off);
        if let Some(d) = crate::data::GameData::open(&self.game_dir, self.user_dir.as_deref()) {
            *self.live.strings.borrow_mut() = Some(d.start_tables());
        }
        if ctx.gate.is_none() {
            self.start_scripts(ctx);
        }
        // startup loop §2.4: the module start loads the sounds and foley sets of the UI.
        self.handle.preload_foley_set(b"ui.nag");
        // §2.4 rev 3: the rest of the module-start load set (layouts with their images, fonts, HUD images, the data
        // tables' icons, world materials, start-up sounds).
        if let Some(i) = self.live.st.borrow().install.as_ref() {
            crate::startloads::load(&i.fs, &i.res, &i.tables);
        }
    }

    fn start_location(&mut self, ctx: &mut Ctx, request: &LocationRequest) -> bool {
        match request {
            LocationRequest::DeveloperStart { level, scene } => {
                self.developer_start(ctx, level, scene)
            }
            LocationRequest::NewGame => self.new_game(ctx),
            LocationRequest::LoadSave { save } => self.load_game(ctx, save),
            LocationRequest::Network if self.net_host() => self.net_host_start(ctx),
            LocationRequest::Network => self.net_start(ctx),
            other => {
                log::warn!("location request {other:?}: not supported in this build");
                false
            }
        }
    }

    fn restarts_game_time(&self, request: &LocationRequest) -> bool {
        matches!(request, LocationRequest::Network) && self.net_host()
    }

    fn start_keeps_location(&self, request: &LocationRequest) -> bool {
        // `session` rev 10 §18.3, §19: a client's travel keeps its chronicle and every slot's
        // player; the entry takes the old world over ([`WorldGame::net_start`]).
        matches!(request, LocationRequest::Network)
            && self.net_client()
            && self.live.st.borrow().running.is_some()
    }

    fn take_loaded_clock(&mut self) -> Option<crate::clock::ClockState> {
        self.loaded_clock()
    }

    fn leave_location(&mut self, ctx: &mut Ctx) {
        self.kept_selectors = self
            .live
            .st
            .borrow()
            .running
            .as_ref()
            .and_then(|r| r.selectors.clone());
        self.end_scripts(ctx, -1);
        // `saveload` rev 16 §4.2: after the scene's end the members in play are freed.
        if !ctx.requests.shutting_down {
            self.handle.free_members();
        }
        self.chron_leave(ctx);
        self.live.st.borrow_mut().running = None;
        if self.live.net_client.get()
            && let Some(r) = self.handle.rpg()
        {
            r.disc.set_remote(false);
        }
        self.live.net_client.set(false);
        self.live.net_host.set(false);
        self.handle.net_worlds_clear();
        self.publish_scene(None);
    }

    fn frame_start(&mut self, ctx: &mut Ctx) {
        if self.live.st.borrow().running.is_none() {
            return;
        }
        self.flush_left(ctx);
        self.script_clock(ctx);
        // `disciplines` rev 16 §5.2: no actor has had its own update of this frame yet.
        if let Some(r) = self.handle.rpg() {
            r.disc.begin_thing_pass();
        }
    }

    fn update(&mut self, ctx: &mut Ctx) {
        // No look mode takes the mouse unless this frame's camera step says so.
        ctx.input.set_look(false);
        if self.live.st.borrow().running.is_none() {
            self.sound_update(ctx);
            return;
        }
        self.sound_listener_position();
        // `load` rev 17 §10: the frame's sound update comes after the input
        // step (the party keys TAB, F6 … F8 are taken in the UI's input step before this update, `party` rev 14
        // §2.4) and before the world update (scripts, AI, thing updates), the UI update and the draw.
        self.sound_update(ctx);
        self.update_world(ctx, false);
        // The camera has found its picture. The light of a scene goes along.
        if let Some(gate) = ctx.gate.as_deref_mut() {
            gate.light_face(&self.handle, ctx.game_dt_ms);
        }
        // Include animation tags started this frame before the device pump.
        if let (Some(gate), Some(sound)) = (ctx.gate.as_deref_mut(), self.sound.as_ref()) {
            gate.place_sound(&self.handle, &mut sound.borrow_mut(), ctx.events, ctx.t);
        }
    }

    fn build_scene(&mut self, ctx: &mut Ctx) {
        // A check run prepares only the pictures that it looks at.
        if !ctx
            .gate
            .as_deref()
            .is_some_and(crate::gate::Gate::draws_nothing)
        {
            self.publish_scene(ctx.gate.as_deref());
        }
        // Q1054: a light made after the draw (the end-of-frame work) is placed by the next frame's update.
        self.live.st.borrow_mut().sys.thing.updates_done = false;
    }

    /// The console's `pause`: the game clock stands still until `resume`.
    fn paused(&self) -> bool {
        self.live.console_settings.borrow().paused
    }

    fn live(&self) -> Option<Handle> {
        Some(self.handle.clone())
    }

    fn chronicle_running(&self) -> bool {
        let st = self.live.st.borrow();
        st.running.is_some() || st.chron.is_some()
    }

    fn forming_chronicle(&self) -> Option<String> {
        let st = self.live.st.borrow();
        if st.running.is_some() {
            return None;
        }
        st.chron
            .as_ref()
            .filter(|c| c.forming && !c.stem.is_empty())
            .map(|c| c.stem.clone())
    }

    fn end_of_frame(&mut self, ctx: &mut Ctx) -> Option<(LocationRequest, bool)> {
        // A network game's host: the session's work and what the frame changed (`crate::nethost`).
        if self.live.net_host.get() {
            self.net_host_frame(ctx);
        }
        // A network game's client: what the host described in this frame; its scripts' location
        // requests and the end of the game do nothing (`scripts` §6.2: `Jump`, `PlayerJump`; travel is the
        // host's, `session` §19).
        if self.net_client() {
            self.net_frame(ctx);
            let _ = self.handle.take_end_game();
            let mut st = self.live.st.borrow_mut();
            if let Some(c) = st.chron.as_mut() {
                let _ = c.locs.take_request();
                let _ = c.locs.take_scene_changes();
            }
            return None;
        }
        // `party` §2.4 rev 6: a humanity end request of the frame is carried out at its end.
        self.handle.humanity_end_step();
        // natives_seq §6.4: `EndGame` of the frame: back to the main menu and the credits (the engine's request).
        if self.handle.take_end_game() {
            ctx.requests.post(crate::hooks::Request::EndGame);
            return None;
        }
        // `party` §5.8: the set-up jump of an advancement screen closed in the previous frame, as by
        // `Jump(location, n)` (carried out by the location request below).
        let jump = self
            .handle
            .rpg()
            .and_then(|r| r.advance.borrow_mut().end_frame());
        if let Some((loc, entry)) = jump {
            vtm_game::services::seq::LocationSequence::request_jump(
                &mut self.handle.clone(),
                loc,
                entry,
            );
        }
        let r = self.chron_end_frame(ctx);
        // `world` §14.1, `particles` §6.1: the location begun at the end of the frame is first
        // drawn in the next frame (its light styles and emitters advance there; O `m5/quest_chronicle` t = 70: one
        // torch triple in the frame of the change, the next at t = 71); a scene is published here only to clear the
        // view when no location runs.
        if r.is_some() && self.live.st.borrow().running.is_none() {
            self.publish_scene(None);
        }
        r
    }

    fn take_script_video(&mut self) -> Option<String> {
        self.handle.take_script_video()
    }

    fn script_video_dropped(&mut self, _ctx: &mut Ctx) {
        self.handle.script_video_dropped();
    }

    fn script_video_ended(&mut self, _ctx: &mut Ctx) {
        self.handle.script_video_ended();
    }

    fn script_video_not_played(&mut self, ctx: &mut Ctx) {
        // natives_codex §9.2 rev 13: `videoended` and what its handler calls belong to the requesting frame.
        self.script_clock(ctx);
        self.handle.script_video_not_played();
        self.flush(ctx, Src::Script);
    }

    fn tick_end(&mut self, t: u64) {
        // `neutral dump` rev 16 §5.3 "Birth tick" rule 1: the dump producer's end-of-tick look.
        self.handle.look_at_tick_end(t);
    }

    fn location(&self) -> Option<Location> {
        let st = self.live.st.borrow();
        let chronicle = st
            .chron
            .as_ref()
            .filter(|c| !c.stem.is_empty())
            .map(|c| c.stem.clone());
        // `neutral dump` `scene`: the stem of the loaded scene: the location scene's, or the level scene's when
        // no location scene file was loaded (O `m5/quest_chronicle` `level_loaded.7`: `p1_smyd` after a
        // `ChangeScene` to a file that does not exist).
        st.running.as_ref().map(|r| Location {
            chronicle,
            level: Some(r.world.level_stem.clone()),
            scene: match (&r.world.scenes[1], &r.world.scenes[0]) {
                (Some(_), _) => r.world.scene_stem.clone(),
                (None, Some(_)) => Some(r.world.level_stem.clone()),
                (None, None) => None,
            },
        })
    }

    fn conversation(&self) -> Option<String> {
        let stem = self.handle.conv()?.running_stem()?;
        Some(String::from_utf8_lossy(&stem).to_ascii_lowercase())
    }

    fn ref_guid(&self, r: &ScnRef, bindings: &BTreeMap<String, i64>) -> i32 {
        self.guid_of(r, bindings)
    }

    fn codex_call(&mut self, ctx: &mut Ctx, call: &CodexCall) -> Result<Option<i64>, String> {
        if self.live.st.borrow().running.is_none() {
            return Err(format!("{}.{}: no location", call.class, call.method));
        }
        let Some(scripts) = self.scripts.as_ref() else {
            return Err(format!("{}.{}: no script VM", call.class, call.method));
        };
        let b = call.bindings;
        let recv = match call.this {
            None => Receiver2::Static,
            Some(CallSelf::Thing(r)) => Receiver2::Guid(self.guid_of(r, b)),
            Some(CallSelf::ScriptOf { script_of }) => {
                Receiver2::Script(self.script_of(script_of, b))
            }
            Some(CallSelf::ScriptClass { script_class }) => {
                Receiver2::Script(self.script_class(script_class))
            }
        };
        let mut args = Vec::with_capacity(call.args.len());
        for a in call.args {
            args.push(match a {
                TypedValue::Int(v) => JArg::Int(*v),
                TypedValue::Float(v) => JArg::Float(*v),
                TypedValue::Bool(v) => JArg::Bool(*v),
                TypedValue::String(s) => JArg::Str(s.clone()),
                TypedValue::Vec3(v) => {
                    let p = self
                        .vec3_arg(v, b)
                        .ok_or("vec3 argument does not resolve")?;
                    JArg::Floats(p.iter().map(|&x| x as f32).collect())
                }
                TypedValue::Guid(r) => JArg::Int(self.guid_of(r, b)),
                TypedValue::ScriptOf(r) => JArg::Int(self.script_of(r, b)),
                TypedValue::ScriptClass(c) => JArg::Int(self.script_class(c)),
                TypedValue::ValueOf(n) => {
                    JArg::Int(b.get(n.trim_start_matches('$')).copied().unwrap_or(0) as i32)
                }
            });
        }
        self.flush_left(ctx);
        self.script_clock(ctx);
        let r = scripts.call(call.class, call.method, call.sig, recv, &args);
        self.flush(ctx, Src::Scenario);
        r
    }

    fn checkpoint_state(&mut self, data: &mut CheckpointData) {
        // `neutral dump` rev 16 §5.3 "Birth tick" rule 2: the producer looks at every checkpoint.
        self.handle.look(data.checkpoint.t);
        if data.checkpoint.cp == "level_loaded" {
            self.fix_selectors();
        }
        data.quests = self.handle.dump_quests("");
        // A save checkpoint: the save tree differs from the previous checkpoint's.
        let tree = self.handle.save_tree();
        if tree != self.last_saves {
            data.save_files = tree.clone();
            self.last_saves = tree;
        }
        let st = self.live.st.borrow();
        let (Some(install), Some(run)) = (st.install.as_ref(), st.running.as_ref()) else {
            data.party = Some(vtm_trace::dump::Party {
                cp: String::new(),
                slots: [None, None, None, None],
                members: Vec::new(),
            });
            // `startup loop` rev 7 §8: the return to the main menu does not reset the party; its gold stays
            // (O `m3/m34_scn_probe` `quit`: 10).
            data.money = Some(vtm_trace::dump::Money {
                cp: String::new(),
                gold: self.handle.money().map_or(0, i64::from),
            });
            return;
        };
        let codex = &install.codex;
        let world = &run.world;
        let mut things = Vec::new();
        for ti in 0..world.things.len() {
            if run.gone[ti] {
                continue;
            }
            let Some(mut t) = world.dump_thing(ti, codex) else {
                continue;
            };
            t.anim = run.anims[ti].as_ref().map(|a| anim_entries(&a.player));
            things.push((run.guid(ti), t));
        }
        drop(st);
        // The gameplay systems' state of the actors (m6-int-scn).
        let mut things: Vec<_> = things
            .into_iter()
            .map(|(g, mut t)| {
                if t.effects.is_some()
                    && let Some(e) = self.handle.dump_effects(g)
                {
                    t.effects = Some(
                        e.into_iter()
                            .map(|(name, level)| vtm_trace::dump::Effect {
                                name,
                                level: i64::from(level),
                            })
                            .collect(),
                    );
                }
                if let Some(a) = t.aflags.as_mut() {
                    a.extend(self.handle.dump_af2(g));
                    a.sort();
                }
                if t.disc.is_some()
                    && let Some(d) = self.handle.dump_disc(g)
                {
                    t.disc = Some(d);
                }
                // The party (m6-int-scn2): a player's own name and experience total.
                if t.name.is_some()
                    && let Some((name, xp)) = self.handle.dump_player(g)
                {
                    t.name = Some(name);
                    t.xp = Some(xp);
                }
                // Items (m6-int-scn2): an actor's inventory, a loose item's amount and flags.
                if t.inv.is_some() && t.hp.is_some() {
                    t.inv = Some(self.handle.dump_inv(g));
                }
                if t.count.is_some()
                    && let Some((flags, amount)) = self.handle.dump_item_state(g)
                {
                    t.count = Some(amount.max(0) as u64);
                    t.iflags = Some(vtm_game::rpg::items::data::dump_flag_names(flags));
                }
                t.canonicalise();
                t
            })
            .collect();
        things.sort_by(|a, b| a.key.cmp(&b.key));
        let st = self.live.st.borrow();
        let Some(run) = st.running.as_ref() else {
            return;
        };
        let world = &run.world;
        data.things = things;
        // Counted over the things that still exist (a removed thing is gone from the world, §5.2).
        data.checkpoint.counts = data.things.iter().fold(BTreeMap::new(), |mut m, t| {
            *m.entry(t.cat).or_insert(0) += 1;
            m
        });
        data.party = Some(world.dump_party(""));
        let mut money = world.dump_money("");
        drop(st);
        if let Some(gold) = self.handle.money() {
            money.gold = i64::from(gold);
        }
        data.money = Some(money);
        data.shops = self.handle.dump_shops();
        let st = self.live.st.borrow();
        let Some(run) = st.running.as_ref() else {
            return;
        };
        let world = &run.world;
        let rec = run.camera.record();
        let [pitch, roll, yaw] = rec.ori.rounded();
        data.camera = Some(DumpCamera {
            cp: String::new(),
            pos: rec.pos.map(f64::from),
            ori: Ori { pitch, roll, yaw },
            mode: match rec.mode {
                CamMode::Follow => CameraMode::Follow,
                CamMode::Path => CameraMode::Path,
                CamMode::Shot => CameraMode::Shot,
                CamMode::Free => CameraMode::Free,
                CamMode::Other => CameraMode::Other,
            },
            target: rec
                .target
                .and_then(|id| world.things.get(id.0 as usize))
                .map(|t| ThingKey(t.key.text())),
            path: (),
        });
    }

    fn shutdown(&mut self, _ctx: &mut Ctx) {}
}

impl WorldGame {
    /// The world update of the frame for the running world. `background`: a network game's host updates another live
    /// location than its own player's (`session` §19, §20; `scripts` §3.2, §3.5; `crate::game`'s network
    /// host): its things, AI, combat, disciplines, items and scripts run as in the live one; what belongs to the host's
    /// own view (input, camera, portrait heads, lips, the start tick's conversation, the timed messages, lights and
    /// highlights) does not.
    pub(crate) fn update_world(&mut self, ctx: &mut Ctx, background: bool) {
        if let Some(run) = self.live.st.borrow_mut().running.as_mut() {
            run.sim
                .set_improved_movement(self.live.ui.borrow().improved_movement);
        }
        // What the UI made after the last flush (by `frame_start` the last frame's; now the input step's, at this
        // frame's tick).
        self.flush_left(ctx);
        self.script_clock(ctx);
        if !background {
            self.live.ui.borrow_mut().game_ms = ctx.clock.game_ms() as i64;
        }
        // `items` §7 rev 6: a container's debris is removed at the first update whose game time is strictly later
        // than its expiry and is gone from that update on (O `m6/items_probe9`: present at t 433, game time 14,288,
        // gone at t 434, 14,321; expiry 14,289).
        self.handle.expire_debris();
        // `natives thing` §4.3.1 rev 9: expired things (rule 1) are deleted at the start of the thing pass; things
        // marked before this frame (rule 2) are deleted at their visit in it.
        self.handle.expire_things();
        self.delete_removed();
        // V22: a conversation the location
        // start began (`beginscene`) is due in the start tick, and the original runs its first node (the opening
        // line and the shot it sets up) before the location's first update; so it runs here, before this frame's
        // thing updates take the first cross-fade step of a clip started at the start, and the shot's head point
        // and the attached flame take the pose the location start left (O `lv_mon1`, `party`, `m4/world_room`
        // `level_loaded`). Its waits count from the frame's game time (O `conv_scene`: the second line at t = 37).
        // The start's timers fire at the frame's group C as in every frame (O `conv_scene`: the conversation a timer
        // starts at t = 6 comes after the player's first idle check). A SPACE of the frame postpones the first node
        // by one frame, so with one the UI update takes the conversation as usual.
        if !background && self.start_tick_ms.take().is_some() {
            let skip = ctx
                .input
                .key_events()
                .any(|k| k.down && k.dik == Dik::SPACE);
            if !skip && let Some(c) = self.handle.conv() {
                let starts = |w: &Self| -> Vec<Option<u64>> {
                    w.live.st.borrow().running.as_ref().map_or(Vec::new(), |r| {
                        r.anims
                            .iter()
                            .map(|a| a.as_ref().map(|a| a.player.starts()))
                            .collect()
                    })
                };
                let before = starts(self);
                c.update(ctx.clock.game_ms() as i64);
                self.handle.take_dialogue();
                self.flush(ctx, Src::Script);
                let after = starts(self);
                self.start_tick_held = after
                    .iter()
                    .enumerate()
                    .filter(|&(ti, s)| s.is_some() && before.get(ti).copied().flatten() != *s)
                    .map(|(ti, _)| ti)
                    .collect();
            }
        }
        // The player's clicks on the game view: orders given before the thing updates of the frame.
        if let Some(gate) = ctx.gate.as_deref_mut() {
            gate.clock(ctx.clock.last_reading());
            gate.update(&self.handle, ctx.input, ctx.game_dt_ms);
            gate.stage_casts(&self.handle);
            if let Some(sound) = self.sound.as_ref() {
                gate.stage_footsteps(&mut sound.borrow_mut());
            }
        } else if !background && ctx.mode == Mode::Game {
            self.handle.world_input(ctx.input, ctx.clock.game_ms());
        }
        // `lipsync` §3: a lip synchronisation lasts while its voice exists.
        if !background {
            self.handle.end_stopped_lip_voices();
        }
        let mut script_events = Vec::new();
        // The frame number, the lip shapes and the frame's update order (guids).
        let frame_no: u64;
        let lips: crate::live::conv::LipAdditions;
        let order: Vec<i32>;
        let controlled: Option<i32>;
        {
            let mut st = self.live.st.borrow_mut();
            let State {
                install,
                running,
                queued,
                sys,
                ..
            } = &mut *st;
            script_events.append(queued);
            let (Some(install), Some(run)) = (install.as_ref(), running.as_mut()) else {
                return;
            };
            let game_ms = ctx.game_dt_ms;
            let real_ms = ctx.real_dt_ms.max(0.0) as u32;
            let delta = FrameDelta::new(real_ms, game_ms);
            run.frame_no += 1;
            run.scene.advance(game_ms, real_ms);
            run.scene.clock_ms = ctx.clock.game_ms();

            // The look keys of the frame, under the gameplay key rule; nothing of the host's
            // own view in another live location's update.
            let game = ctx.mode == Mode::Game && !background;
            let (look, keys) = camera_keys(ctx.input, game && ctx.gate.is_none());
            // The screen-edge strips: the test of every follow frame, before the keys, with
            // the frame's mouse push; its result decides the clearing of the rates at the UI update.
            if !background && ctx.gate.is_none() {
                let (cursor, mouse_pitch) = edge_cursor(ctx, &self.live.ui.borrow());
                // A position a scenario put (`mouse_move`) is no mouse movement (§6.10: the reference run sets the
                // cursor); relative movement is.
                let d = ctx.input.mouse_delta();
                let motion = if ctx.cursor.is_some() {
                    (0, 0)
                } else {
                    (d.dx, d.dy)
                };
                run.camera.edge_strips(cursor, motion, mouse_pitch);
            }
            // Gameplay keys: only while no screen covers the game, and not while the trade or
            // vault screen is open.
            let trade_screen = self
                .live
                .ui
                .borrow()
                .open
                .iter()
                .any(|p| p == "buysellpane" || p == "vaultpane");
            if game && !trade_screen {
                run.camera.gameplay_keys(&keys, delta);
            }
            // Mouse look and head look: their keys under the same gameplay key rule; the
            // frame's mouse movement turns the camera instead of moving the cursor while one of them acts. (No spec
            // names a state that bars the viewer from control, so head look is never barred here.)
            // While a look mode acts, a held pointer leaves the cursor where it is.
            if !background {
                let mut camera = std::mem::take(&mut run.camera);
                let looking = camera.look_keys(&View::of(run, install), look);
                if looking {
                    let (dx, dy) = ctx.input.take_motion();
                    camera.look_motion(dx, dy);
                }
                ctx.input.set_look(looking);
                run.camera = camera;
            }

            // `lipsync` §4, `animation` §6.3: the mouth shapes of the talking things, added to the current pose
            // in their own update before the player update (which then does not evaluate again).
            lips = if background {
                crate::live::conv::LipAdditions::default()
            } else {
                crate::live::conv::lip_additions(&mut sys.lips, run)
            };
            frame_no = run.frame_no;
            run.order_lists_by_entry();
            run.sim.begin_frame(u64::from(game_ms));
            // The update order: the reverse order of the things' entry into the world, the most recently entered
            // first.
            order = run.entry_order().into_iter().rev().collect();
            controlled = if background {
                None
            } else {
                run.controlled().map(|ti| run.guid(ti))
            };
        }
        // The thing updates: each thing's whole update runs before the
        // next thing's: its movement step with the handlers of the region events its move
        // raises and the standard motions its movement events call for, an actor's AI with its
        // actions, then its player update and its attachments. So a walker's step sees the places that the things
        // updated before it took in this frame (O `m4/movement_dense` s 161: the player's step, then `#6`'s) and
        // the brains' draws and the walk steps' detour draws fall in the things' order (O `m6/ai_party_rand_probe20`
        // frame 43, `party_frame43.tsv`).
        self.handle.combat_pass_start();
        // `world` rev 28 §9.3: the things' own updates place their lights.
        if !background {
            let mut st = self.live.st.borrow_mut();
            for e in st.sys.thing.ext.values_mut() {
                e.light_at_origin = false;
            }
        }
        let mut items_done = false;
        for &g in &order {
            self.thing_update(ctx, g, &lips, controlled, &mut items_done);
        }
        if !background {
            self.start_tick_held.clear();
            self.live.st.borrow_mut().sys.thing.updates_done = true;
        }
        if !items_done && ctx.gate.is_none() {
            self.handle.update_items();
        }
        let advanced = self.advancement_shows();
        let camera_events: Vec<vtm_game::camera::CameraEvent>;
        {
            let mut st = self.live.st.borrow_mut();
            let State {
                install,
                running,
                clips,
                ..
            } = &mut *st;
            let (Some(install), Some(run), Some(clips)) =
                (install.as_ref(), running.as_mut(), clips.as_mut())
            else {
                return;
            };
            // The movement events of things that made no update in this frame are not kept.
            let gone: Vec<bool> = run.gone.clone();
            run.sim
                .drop_events(|ti| gone.get(ti).copied().unwrap_or(true));
            if background {
                // Neither portrait heads nor a camera in another live location.
                drop(st);
                self.update_world_rest(ctx, Vec::new(), script_events, true);
                return;
            }
            let real_ms = ctx.real_dt_ms.max(0.0) as u32;
            let delta = FrameDelta::new(real_ms, ctx.game_dt_ms);
            let mut rng = self.rand.clone();

            // `lipsync` §4: the player character's separate head takes the same shapes from its own set.
            for (ti, adds) in &lips.heads {
                if let Some(h) = run.heads.get_mut(ti) {
                    h.anim.player.ensure_pose(frame_no);
                    vtm_game::rpg::conversation::lips::add_to_pose(&mut h.anim.player.pose, adds);
                }
            }
            // `hud` §6: the portrait heads advance by the real-time step (rev 16: on the advancement screen
            // only the advanced character's).
            let advanced = advanced.and_then(|g| run.index_of(g));
            update_heads(install, run, clips, &mut rng, dt_from_ms(real_ms), advanced);

            // Camera update, then the UI update's rate reset.
            let mut camera = std::mem::take(&mut run.camera);
            camera.update(&View::of(run, install), delta);
            camera_events = camera.take_events();
            camera.ui_update();
            run.camera = camera;
        }
        self.update_world_rest(ctx, camera_events, script_events, false);
    }

    /// The rest of [`WorldGame::update_world`] after the thing updates, the heads and the camera.
    fn update_world_rest(
        &mut self,
        ctx: &mut Ctx,
        camera_events: Vec<vtm_game::camera::CameraEvent>,
        mut script_events: Vec<ScriptEvent>,
        background: bool,
    ) {
        // The gameplay systems' part of the frame after the thing updates (m6-int-scn): projectiles and explosions,
        // then effects, cast points and feeding.
        self.handle.update_combat();
        self.handle.update_disciplines();
        // `natives thing` §10 rev 16: no pass of its own; the attached things took their poses in their top-most
        // parents' updates (`thing_update`), the cast points' links in `update_disciplines`.
        self.handle.particle_spawns();
        // The timed messages of the frame (natives_codex §11), printed to the message log.
        if !background {
            let now = ctx.clock.game_ms() as u32;
            let mut lines: Vec<Vec<u8>> = Vec::new();
            self.live
                .st
                .borrow_mut()
                .sys
                .codex
                .messages
                .update(now, |line| lines.push(line.to_vec()));
            // `natives codex` §11, §17.1: each line goes to the message log once the borrow is released.
            for line in &lines {
                self.handle.log_print(line, None);
            }
        }
        if !background {
            self.update_view_marks(ctx, camera_events);
        }
        script_events.append(&mut self.live.st.borrow_mut().queued);
        // The scripts of the frame (contract §7.1): world events, path ends, due timers, conversation, screens.
        if let Some(host) = self.live.host.borrow().clone() {
            host.run_frame(ctx.clock.game_ms() as i64, script_events);
        }
        // Conversation progress (group D, contract §7.1) follows in the UI update of this frame, after the frame's
        // keys and clicks reached the conversation (conversation §3.1, §7.1: a skip in the start frame postpones
        // the first node).
        self.flush(ctx, Src::Script);
    }

    /// The host's own view after its world's update: the camera's events, the marks the UI reads, the template lights,
    /// the shells' models and the highlight levels.
    fn update_view_marks(
        &mut self,
        ctx: &mut Ctx,
        camera_events: Vec<vtm_game::camera::CameraEvent>,
    ) {
        self.handle.camera_events(camera_events);
        self.live.ui.borrow_mut().path_playing = self
            .live
            .st
            .borrow()
            .running
            .as_ref()
            .is_some_and(|r| r.camera.path().is_some());
        self.live.ui.borrow_mut().follow_camera = self
            .live
            .st
            .borrow()
            .running
            .as_ref()
            .is_some_and(|r| r.camera.mode() == vtm_game::camera::CameraMode::Follow);
        // The template lights of the things not seen yet (natives_thing §11); their current intensities are
        // recomputed in the frame's world drawing (`refresh_light_intensities`, render world §14.1 rev 13).
        {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            if let Some(r) = st.running.as_ref() {
                st.sys.thing.take_template_lights(r);
            }
            // The model update of the shells (natives_thing §9.1).
            st.sys.thing.update_shells(f64::from(ctx.game_dt_ms));
            // `world` rev 17 §8.1 "Highlight level": the models' highlight levels in the same update.
            let conversing = conversing_things(st);
            if let Some(r) = st.running.as_mut() {
                r.scene.update_highlights(ctx.game_dt_ms, conversing);
            }
        }
    }
}
