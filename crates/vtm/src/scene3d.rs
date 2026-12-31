//! The scene pass of a frame that shows the world: the game builds a
//! [`SceneFrame`] from the running location after the frame's updates (game, sound and UI: whether the status bar is
//! open selects the world view; camera, fog, light-style levels, the surface groups of the visible sectors, the sky,
//! the posed and lit models of their things), and the presenter turns it into device draws with [`World3d`] before
//! the UI pass.
//!
//! Implemented: the camera rectangle and projection,
//! the sector walk and the portal narrowing (§5.1: one walk, for the view the frame is drawn in; its list order is the
//! draw order and each sector's world groups, splats and marks included, are clipped to its visible rectangle limited
//! to the view; groups held back for the transparent batch of §12 are drawn after the things, outside the sector loop,
//! clipped to their sector's rectangle as well (rev 8); things and dynamic lights are those of the sectors the walk lists); the render-flag word of a
//! thing; the world pass:
//! single-texture groups by the pass table of §7.4 with the light-style levels, polygons touched by a
//! dynamic light with their light splats (§7.4, §13.2: the polygons of the light's sphere query, radius √(R² − s²),
//! colour × (R − s)/392, at most 2,048 per frame), masked, *addblend*, *alpha*, *fullylit* and multi-layer materials,
//! detail and glow passes, the group flags of §5.2 / §7.5 (0x8, 0x8000000, 0x2000, 0x4000, 0x4000000); marks (§13.3:
//! decals of `combat` §13 laid on the polygons of a sphere query, `maxDecals` slots, fading over their lifetime,
//! drawn after their group's passes); the sky (§11: placement, the window rectangle with the sector rectangles, no
//! viewport of its own, white and unlit); model groups with skinning, their fade, shell (pass 2,
//! `natives thing` §9.1 ramps) and tint passes and the vertex colours of §9.2 from the sector lights, the dynamic
//! lights and the level light, lit in each vertex's own bone space; the dynamic lights of things (§9.3: template
//! modifiers 121–127 and 135, script lights through [`scene_hook`]); shadows (§13.1: the settings of the render
//! configuration and the console `shadow` command, choice, lights, fade, receiving surfaces, silhouette image, blob
//! and drop forms); the light style curves and the animated materials with their one-frame lag, real-time
//! slide and wrap; the wielded weapon sub-model of an animated thing (`animation` §6.2, after the thing's
//! shadows); sorted things and the sorted transparent world groups; particles of all fourteen
//! types ([`crate::particles`], S draws from the item world's shared generator); the queued effects (§13.5,
//! [`queued`]: walk-target marker, twinkles, halos); fog; the status-bar head view; the
//! files the location start loads for drawing.
//!
//! The portrait heads are drawn in their head players' poses;
//! the walk-target marker is started by the controlled character's accepted AI walk orders and ended by the end of its
//! walks; marks follow their group's last pass,
//! newest first; a receiving polygon wholly outside one plane of the view gives no mark pieces and the
//! pieces are clipped like world polygons; every world-view
//! form is clipped, the head models of the head views are drawn whole.
//!
//! The silhouette image draws the model and its sub-models at the level of detail `shadowDetail`.
//!
//! Not implemented, with the reason: mirrors, the worn armour sub-models (no item model is worn by a scene thing at the start).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use render::device::{Layer, RenderDevice, TextureDesc, TextureId};
use render::r2d::image::texel_format;
use render::world3d::arena::{ArenaMark, FrameArena, Polys};
use render::world3d::census::Class;
use render::world3d::fog::SceneFog;
use render::world3d::gentle::Gentle;
use render::world3d::lightmap;
use render::world3d::projection::{CameraFrame, CameraRect, Lens, View, ui_scale};
use render::world3d::scene::{
    PANEL_CLEAR, SKY_FAR, SceneDraw, SceneScratch, SkyView, TFACTOR_WHITE, WorldVertex, WorldView,
    render_panel_view, render_world_view_cleared,
};
use render::world3d::sectors::{WalkCamera, WalkPortal, narrowing, sector_walk_in, show_people_in};
use render::world3d::styles::{CDraws, StyleCurves};
use vtm_formats::archive::Resource;
use vtm_formats::nam::{ImageRef, LayerSource, LookupImages, MODE_NAMES, Material, MaterialCache};
use vtm_formats::nod::Nod;
use vtm_formats::text::read_lines;
use vtm_formats::tga::{self, MipSettings, TextureMode, TextureOptions};
use vtm_formats::world::nil;
use vtm_game::anim::clip::{Clip, read_resource};
use vtm_game::anim::num::dt_from_ms;
use vtm_game::anim::player::{ClipOptions, LayerId, Player};
use vtm_game::anim::pose::{
    Affine, bone_world, bone_world_into, part_skin_transforms, part_skin_transforms_into,
    skin_transforms, skin_transforms_into,
};
use vtm_game::anim::random::RandomSource;
use vtm_game::world::sectors::{ScreenRect, containing_sector};

use crate::data::{GameData, read_all};
use crate::game::Running;
use crate::hd::HdFolder;
use vtm_game::world::modifiers::find;

/// The counters of the most recent drawing of the world (`console` rev 8 §7.2, the frame-rate line of
/// `framerate`): written by the scene pass of each frame that draws the world, read by the UI update.
static LAST_WORLD_DRAW: [std::sync::atomic::AtomicU32; 5] = [
    std::sync::atomic::AtomicU32::new(0),
    std::sync::atomic::AtomicU32::new(0),
    std::sync::atomic::AtomicU32::new(0),
    std::sync::atomic::AtomicU32::new(0),
    std::sync::atomic::AtomicU32::new(0),
];

/// The counters of the most recent world drawing ([`LAST_WORLD_DRAW`]).
pub fn last_world_draw() -> vtm_game::ui::console::framerate::DrawCounts {
    let v = |i: usize| LAST_WORLD_DRAW[i].load(std::sync::atomic::Ordering::Relaxed);
    vtm_game::ui::console::framerate::DrawCounts {
        sector_triangles: v(0),
        sectors: v(1),
        models: v(2),
        mesh_faces: v(3),
        particles: v(4),
    }
}

/// Counts a frame's drawn groups for [`last_world_draw`]: the triangles of the sectors' world groups, the sectors
/// they belong to, the things with a model group and the triangles of the model groups; the particle figure stays 0.
fn count_world_draw<'a>(
    arena: &FrameArena,
    groups: impl Iterator<Item = &'a GroupDraw>,
    seen: &mut Vec<(bool, usize)>,
) {
    let tris = |g: &GroupDraw| -> u32 {
        arena
            .polygons(g.polygons)
            .map(|p| p.len().saturating_sub(2) as u32)
            .sum()
    };
    let (mut sector_tris, mut mesh) = (0u32, 0u32);
    // The sectors (false) and the things (true) met, counted once each.
    seen.clear();
    for g in groups {
        match g.class {
            Class::World | Class::Transparent => {
                sector_tris = sector_tris.saturating_add(tris(g));
                seen.extend(g.sector.map(|s| (false, s)));
            }
            Class::Model | Class::ModelTint => {
                mesh = mesh.saturating_add(tris(g));
                seen.extend(g.thing.map(|t| (true, t)));
            }
            _ => {}
        }
    }
    seen.sort_unstable();
    seen.dedup();
    let models = seen.iter().filter(|e| e.0).count();
    let values = [
        sector_tris,
        (seen.len() - models) as u32,
        models as u32,
        mesh,
        // `console` rev 9 §7.2, `natives seq` rev 8 §9: the particle figure is a counter nothing in
        // the game sets, 0 in every line whatever particles are drawn.
        0,
    ];
    for (slot, v) in LAST_WORLD_DRAW.iter().zip(values) {
        slot.store(v, std::sync::atomic::Ordering::Relaxed);
    }
}

pub(crate) mod atmosphere;
pub mod explights;
pub mod filmed;
// The lights it finds are only surveyed so far. Nothing in the game is lit by them yet.
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub(crate) mod glow;
pub mod ground;
pub mod holds;
pub mod loads;
pub mod location;
pub mod materials;
pub(crate) mod outline;
pub mod queued;
pub(crate) mod reuse;
mod surfaces;

use reuse::{
    BuildScratch, GroupPool, MatName, ModelGroup, ModelScratch, PassScratch, Receiver, Receivers,
    ShadowImage, SurfaceSearch, mat_name,
};

/// The near distance of the world view.
pub const NEAR: f32 = vtm_game::camera::NEAR;
/// Group flag: a sky window, never drawn as a world draw; the sky shows through it.
const GROUP_SKY_WINDOW: u32 = 0x200;
/// Group flag: mirrors the room, which ray tracing at Ultra shows.
const GROUP_REFLECTIVE: u32 = 0x8000;
/// Sector flag: things in the sector are lit by the level light.
const SECTOR_LEVEL_LIGHT: u32 = 0x10000;
/// The divisor of the vertex colour terms and of the splat colour.
const LIGHT_SCALE: f64 = 392.0;
/// First device texture identifier of the scene (below the UI's identifiers).
const FIRST_TEXTURE: u32 = 1;
/// The light styles.
pub const STYLES: usize = render::world3d::styles::STYLES;
/// The sky animation's speed in frames per second.
const SKY_SPEED: f32 = 30.0;
/// The splat image of a dynamic light without its own material.
const SPLAT_MATERIAL: &[u8] = b"lightblob";
/// The status-bar portrait lens.
const PORTRAIT_LENS: Lens = Lens {
    fov_deg: 30.0,
    near: 5.0,
    far: 1000.0,
};
/// The advancement screen's head lens.
const ADVANCEMENT_LENS: Lens = Lens {
    fov_deg: 7.5,
    near: 5.0,
    far: 1000.0,
};

/// The shared slot through which the game hands the presenter the frame's scene.
pub type SharedScene = Rc<RefCell<Option<SceneFrame>>>;

/// A new, empty scene slot.
pub fn shared_scene() -> SharedScene {
    Rc::new(RefCell::new(None))
}

/// The light-style switches: at process start styles 0, 1–9 and 16–23 are on, 10–15 and
/// 24–31 off. Scripts switch them (`EnableLightStyle`, `DisableLightStyle`, M5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightStyles {
    pub on: [bool; STYLES],
}

impl Default for LightStyles {
    fn default() -> Self {
        LightStyles {
            on: std::array::from_fn(|s| matches!(s, 0..=9 | 16..=23)),
        }
    }
}

thread_local! {
    /// The curves of the animated light styles: process-wide, not reset by a location change, a new
    /// game or a load, and not saved. The engine runs its game and render passes on one thread.
    static CURVES: RefCell<StyleCurves> = RefCell::new(StyleCurves::default());
    /// What eyes that do not bear flashes see of the failing lamps among them.
    static GENTLE: RefCell<Gentle> = RefCell::new(Gentle::default());
}

/// Advances the light-style curves by one world frame: once per frame in which the world view is drawn, at
/// the start of its world drawing, by the frame's game time step (0 while paused), drawing from the shared C-library
/// generator (3 draws per frame plus one per fluorescent switch).
pub fn advance_styles(game_step_ms: u32, rand: &mut dyn CDraws) {
    CURVES.with(|c| c.borrow_mut().advance(game_step_ms, rand));
    CURVES.with(|c| GENTLE.with(|g| g.borrow_mut().advance(game_step_ms, &c.borrow())));
}

/// The current state of the light-style curves.
pub fn style_curves() -> StyleCurves {
    CURVES.with(|c| c.borrow().clone())
}

/// The curves as the picture shows them, with softer lamps if the player wants that.
fn shown_curves(gentle: bool) -> StyleCurves {
    let curves = style_curves();
    if gentle {
        GENTLE.with(|g| curves.softened(&g.borrow()))
    } else {
        curves
    }
}

impl LightStyles {
    /// The current levels of the styles as lightmap factors with the curves `c`:
    /// - style 0 is steady: level 255 while it is on; switched off its level is 0, so its lightmap references are
    ///   left out of their polygons' passes;
    /// - a style that is off has level 0;
    /// - 16–23 are constant (level 255); 10–15 and 24–31 have no animation and leave their lightmaps dark (level 0);
    /// - 1–9 follow their curves: v = ⌊255·V⌋.
    pub fn levels_with(&self, c: &StyleCurves) -> StyleLevels {
        StyleLevels(std::array::from_fn(|s| match s {
            _ if !self.on[s] => 0,
            0 => 255,
            1..=9 | 16..=23 => c.level(s).unwrap_or(255),
            _ => 0,
        }))
    }

    /// The levels with the curves at their process-start state.
    pub fn levels(&self) -> StyleLevels {
        self.levels_with(&StyleCurves::default())
    }

    /// The factors V of the styles for lights: 1 for style 0 whatever its
    /// switch (rev 6: a light of style 0 always has its base intensity), 0 for another style that is off, the
    /// curve's value for 1–9, 1 for the other styles that are on.
    pub fn values_with(&self, c: &StyleCurves) -> StyleValues {
        StyleValues(std::array::from_fn(|s| match s {
            0 => 1.0,
            _ if !self.on[s] => 0.0,
            1..=9 => c.value(s).unwrap_or(1.0),
            _ => 1.0,
        }))
    }
}

/// The factor V (0 … 1) of each light style for lights in the current frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StyleValues(pub [f32; STYLES]);

impl Default for StyleValues {
    fn default() -> Self {
        LightStyles::default().values_with(&StyleCurves::default())
    }
}

impl StyleValues {
    /// The factor of a style; a value beyond the style numbers counts as constant.
    pub fn value(&self, style: u16) -> f32 {
        self.0.get(usize::from(style)).copied().unwrap_or(1.0)
    }
}

/// The level v (0..255) of each light style in the current frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StyleLevels(pub [u8; STYLES]);

impl Default for StyleLevels {
    fn default() -> Self {
        LightStyles::default().levels()
    }
}

impl StyleLevels {
    /// The level of a lightmap reference's style; a value beyond the style numbers counts as steady.
    pub fn level(&self, style: u16) -> u8 {
        self.0.get(usize::from(style)).copied().unwrap_or(255)
    }

    /// Whether a style is steady (style 0, or a value beyond the style numbers, §7.3).
    pub fn steady(style: u16) -> bool {
        style == 0 || usize::from(style) >= STYLES
    }
}

/// A dynamic light of a thing in the frame: its position, colour (0..255 scale), current intensity (base ×
/// the style's value), reach and falloff factor, style, splat material and the sector it lies in.
#[derive(Clone, Debug, PartialEq)]
pub struct DynamicLight {
    pub pos: [f64; 3],
    pub colour: [f32; 3],
    pub intensity: f32,
    pub reach: f32,
    pub falloff: f32,
    pub style: u16,
    pub material: Vec<u8>,
    pub sector: Option<usize>,
    /// The thing that owns the light (world order).
    pub thing: usize,
    /// A travelling fill light must see past its own carrier.
    pub carried: bool,
    /// The polygons the light splats by (sector, surface index), with the query's s and
    /// foot point; `None`: the polygons of a group are tested one by one (frames built without a level).
    pub hits: Option<Rc<HashMap<(usize, usize), SphereHit>>>,
}

/// A polygon of a sphere query.
pub type SphereHit = render::world3d::sphere::Hit;

/// A light a script gave a thing: colour, base
/// intensity, radius (the reach), style and splat material. Its falloff factor is 0.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptLight {
    /// Drawn at the world origin in this frame.
    pub at_origin: bool,
    /// Vertical clearance for an actor's travelling light when the renderer
    /// tests actual geometry between receivers and the source.
    pub traced_elevation: f64,
    pub colour: [f32; 3],
    pub intensity: f32,
    pub radius: f32,
    pub style: i32,
    pub material: Vec<u8>,
}

/// What the script layers keep about a thing that the scene pass needs (the narrow hook from the natives' state,
/// filled before each frame's scene is built): a script light, and render flags set or cleared by script.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptThing {
    /// Optional fill light on tactical actors in unlit rooms, in vertex colour units.
    pub fill_light: u8,
    pub light: Option<ScriptLight>,
    /// The render-flag word once written by `SetRenderFlags` / `ClearRenderFlags`; it
    /// replaces the template's value (modifier id 8), whose bits it includes. `None`:
    /// the template's value.
    pub render_flags: Option<i32>,
    /// The model's shell: material, level and whether the base pass is left out.
    pub shell: Option<ShellLook>,
    /// The thing is attached to another.
    pub attached: bool,
    /// The thing it is attached to (world order), when that thing is in the running location.
    pub parent: Option<usize>,
    /// The model's draw scale per axis set by script, about the model's origin;
    /// `None`: unscaled.
    pub scale: Option<[f32; 3]>,
    /// The wielded weapon's model is hidden (`natives actor` §10 `EnableActorWeapon(false)`).
    pub hide_weapon: bool,
    /// The wielded weapon model's arrow mesh (`arrowmeshshape`) is not drawn.
    pub hide_arrow: bool,
    /// The body's drawing: its own meshes, the body variant of the variant place
    /// in their place (no-item armour or worn body armour, posed by the body's pose), or nothing (a loaded variant
    /// hidden by `EnableActorArmor(false)`).
    pub body: crate::live::thing::BodyDraw,
    /// The player's head variant drawn in place of its separate head model in the head views (rev 11 §10, Q103).
    pub head_variant: Option<Vec<u8>>,
    /// The worn shield's sub-model, unless hidden.
    pub shield: Option<Vec<u8>>,
    /// The worn utility item's own model, its attachment point and the item thing (world order), when it is
    /// a thing of the running location.
    pub utility: Option<(Vec<u8>, i32, Option<usize>)>,
}

/// The shell pass of a model: its material, its current level and SHELLONLY.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellLook {
    pub material: Vec<u8>,
    pub level: f32,
    pub shell_only: bool,
}

/// The hook from the natives' thing state into the scene pass, called before each
/// frame's scene is built: the script lights and the render flags set by script of the things of the running
/// location, by thing index.
pub fn scene_hook(state: &crate::live::thing::ThingState, run: &mut Running) {
    let mut out = std::collections::HashMap::new();
    for (&g, e) in &state.ext {
        let Some(ti) = run.index_of(g) else { continue };
        // A light the template gave keeps being drawn from the template (bone, offset, falloff).
        let light = e
            .light
            .as_ref()
            .filter(|l| !l.template)
            .map(|l| ScriptLight {
                at_origin: e.light_at_origin,
                traced_elevation: 0.0,
                colour: l.colour,
                // The base intensity: the drawing applies the frame's style factor to it (`world` §9.3,
                // §14.1 rev 13: the current intensity of a visible light is base × factor of this frame's drawing).
                intensity: l.base,
                radius: l.radius,
                style: l.style,
                material: l.material.as_bytes().to_vec(),
            });
        let shell = e.shell.as_ref().map(|sh| ShellLook {
            material: sh.material.as_bytes().to_vec(),
            level: sh.level,
            shell_only: sh.shell_only(),
        });
        let attached = e.parent.is_some();
        let parent = e.parent.as_ref().and_then(|p| run.index_of(p.0));
        let scale = e.scale.map(|s| s.value).filter(|s| *s != [1.0; 3]);
        let hide_weapon = e.parts.weapon_hidden;
        let hide_arrow = e.parts.arrow_hidden;
        let (body, head_variant) = e.parts.variants();
        let shield = e.parts.shown_shield();
        let utility = e
            .parts
            .utility
            .as_ref()
            .map(|(g, m, a)| (m.clone(), *a, run.index_of(*g)));
        // `natives thing` §9.1 `SetAlpha`: the model's fade value for its draws and its sub-models'.
        if let Some(a) = e.alpha {
            if run.scene.looks.len() <= ti {
                run.scene.looks.resize(ti + 1, ThingLook::default());
            }
            run.scene.looks[ti].alpha = a.value;
        }
        if light.is_some()
            || e.render_flags.is_some()
            || shell.is_some()
            || attached
            || scale.is_some()
            || hide_weapon
            || hide_arrow
            || body != crate::live::thing::BodyDraw::Own
            || head_variant.is_some()
            || shield.is_some()
            || utility.is_some()
        {
            out.insert(
                ti,
                ScriptThing {
                    fill_light: 0,
                    light,
                    render_flags: e.render_flags,
                    shell,
                    attached,
                    parent,
                    scale,
                    hide_weapon,
                    hide_arrow,
                    body,
                    head_variant,
                    shield,
                    utility,
                },
            );
        }
    }
    run.scene.script_things = out;
}

/// How a thing is drawn beyond its model: its alpha (1 opaque, 0 not drawn), its tint colour (the
/// `full_addconstant` pass) and whether it is flagged as sorted. Set by scripts (M5); the default is opaque, untinted.
/// In the scene state `tint` is the highlight colour of the cursor's target (`hud` §13.1, taken when it became
/// the target); a frame's model draws carry the tint factor K = colour × highlight level instead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThingLook {
    pub alpha: f32,
    pub tint: Option<[u8; 3]>,
    pub sorted: bool,
    /// The model's intensity factor of the viewer test: a factor of the passes'
    /// alpha only; the sorted test and the shadows read the thing's own `alpha`.
    pub factor: f32,
    /// Whether the thing is a person or a beast. The build of a frame sets it.
    pub figure: bool,
    /// Whether the thing hangs on a wall. The build of a frame sets it.
    pub hangs: bool,
}

impl ThingLook {
    /// The model's effective alpha a of the passes.
    pub fn pass_alpha(&self) -> f32 {
        self.alpha * self.factor
    }
}

/// The highlight level of a thing's model: h in [0, 1], 0 when
/// the model is made, and whether the model's latest drawing was as the cursor's target.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Highlight {
    pub level: f32,
    pub as_target: bool,
}

impl Highlight {
    /// The rise and fall per second of game time.
    pub const RATE: f32 = 3.0;

    /// The model update (`natives thing` §9.1, the `SetAlpha` ramps' update and time step; `dt` the frame's
    /// game-time step in seconds): after a drawing as the target h rises by 3 dt up to 1, otherwise it falls by 3 dt
    /// down to 0. A conversation participant's level does not rise, and while its latest drawing was as the target
    /// it does not fall either (it is held).
    pub fn update(&mut self, dt: f32, conversing: bool) {
        let step = Self::RATE * dt;
        if self.as_target {
            if !conversing {
                self.level = (self.level + step).min(1.0);
            }
        } else {
            self.level = (self.level - step).max(0.0);
        }
    }

    /// The tint factor of a drawing as the target with interaction colour `c`: c × h, each channel rounded to the
    /// nearest integer (ties to even); black at h = 0.
    pub fn tint(&self, c: [u8; 3]) -> [u8; 3] {
        c.map(|v| {
            (f32::from(v) * self.level)
                .round_ties_even()
                .clamp(0.0, 255.0) as u8
        })
    }

    /// §8.1 "Lighting while the level is not 0", §9.2 "Ambient": the ambient A of the model's vertex colours (0 … 255
    /// scale) is replaced per channel by h × max(A, 150) while h ≠ 0.
    pub fn ambient(&self, a: [f64; 3]) -> [f64; 3] {
        if self.level == 0.0 {
            a
        } else {
            a.map(|v| f64::from(self.level) * v.max(HIGHLIGHT_AMBIENT))
        }
    }
}

/// The cursor's target as the UI's latest target search found it (thing, highlight colour).
fn ui_target(run: &Running) -> Option<(usize, [u8; 3])> {
    run.scene
        .looks
        .iter()
        .enumerate()
        .find_map(|(i, l)| l.tint.map(|c| (i, c)))
}

/// The ambient floor of a highlighted model.
const HIGHLIGHT_AMBIENT: f64 = 150.0;

impl Default for ThingLook {
    fn default() -> Self {
        ThingLook {
            alpha: 1.0,
            tint: None,
            sorted: false,
            factor: 1.0,
            figure: false,
            hangs: false,
        }
    }
}

/// The sky model's animation player.
struct SkyAnim {
    model: Vec<u8>,
    anim: Vec<u8>,
    player: Player,
}

/// A fallen actor keeps its original identity for scripts and Mortis. Its
/// former collision shape is restored only if it is called back to life.
pub(crate) struct Remains {
    pub shape: vtm_game::sim::walk::stub::ShapeKind,
    pub headless: bool,
    pub pool: Option<usize>,
}

/// Scene state kept across the frames of a location: the times the scene animations run on, the light-style switches,
/// the script state of things (a hook for the script layers), the looks of things, the sky animation and the particle
/// emitters.
#[derive(Default)]
pub struct SceneState {
    /// Zero outside active tactical gameplay.
    pub scouting_range: f32,
    /// Door slabs which are still closed, in world coordinates.
    pub shutters: Vec<([f32; 3], [f32; 3])>,
    /// Lines around what the pointer is on. Only the Gate mode asks for them.
    pub(crate) outlines: outline::Outlines,
    /// Cached observer and door-dependent radial visibility.
    pub horizon: Option<([f32; 3], [f32; 256])>,
    /// How calm the place is: one under the open sky where no enemy is left. The far places lose only their colour
    /// then. `None` until the first frame of a level, which shows it at once.
    pub(crate) calm: Option<f32>,
    /// Cached geometry for regular play, including scenes outside Prague.
    pub(crate) environment: Option<atmosphere::Environment>,
    /// Actors in these scenes share light from the surfaces and point sources.
    pub(crate) shared_light: bool,
    /// Relative strength of secondary reflection from local fixtures.
    pub(crate) reflected_light: f32,
    /// Lamps that fail do so softly, and not more than three times a second.
    pub(crate) gentle_flashes: bool,
    /// Only armed by a Silver Mines attack. A new scene always starts clear.
    pub(crate) sweep: crate::gate::blade::Sweep,
    pub(crate) casting: crate::gate::spells::Stage,
    /// Rings, ways and areas on the floor. Empty in the original campaign.
    pub(crate) ground: crate::gate::GroundMarks,
    /// Convent support actor. Only the Silver Mines opening sets this.
    pub(crate) torch_bearer: Option<usize>,
    pub(crate) torch_hit: Option<(u64, [f64; 3])>,
    /// Game time and real time since the location start, in milliseconds.
    pub game_ms: u64,
    /// The game clock of the current frame: the time T of the particle emitters.
    pub clock_ms: u64,
    pub real_ms: u64,
    /// The game time step and the real-time step of the current frame.
    pub frame_ms: u32,
    pub real_step_ms: u32,
    pub styles: LightStyles,
    /// Per thing (world order) the script state the scene needs; filled each frame by the game.
    pub script_things: HashMap<usize, ScriptThing>,
    /// Per thing (world order): how it is drawn; a thing beyond the list has the default look.
    pub looks: Vec<ThingLook>,
    /// Per thing (world order): its model's highlight level; a thing beyond the list has level 0.
    pub highlight: Vec<Highlight>,
    /// Per thing (world order): its model's ambient as the latest drawing of
    /// it by its sector left it (lifted by the highlight level when that drawing was); a model not yet drawn that way
    /// has 0. A worn utility item is drawn with it.
    pub model_ambient: HashMap<usize, [f64; 3]>,
    /// The cursor's target as the world drawing shows it (thing, highlight colour): the target the UI's target search
    /// of the previous frame found (`world` rev 18 §8.1 pass 3, `hud` rev 12 §13.1 point 5: a frame's
    /// world drawing comes before its UI update).
    pub drawn_target: Option<(usize, [u8; 3])>,
    /// The things a conversation holds (`THING_AF2_CONVERSATION`, `conversation`), world order: their level
    /// does not rise and they get no tint pass.
    pub conversing: std::collections::HashSet<usize>,
    /// The things with a model that the viewer cannot see this frame (`world` rev 22 §8 "Things the viewer
    /// cannot see"): visited (their own emitter is touched) but not drawn, no halo or twinkle queued.
    pub unseen: std::collections::HashSet<usize>,
    /// Per thing (world order): the model's intensity factor of the viewer test (`world` rev 23 §8 "Things
    /// the viewer cannot see": 0.3, 0.5 or 1, kept from frame to frame, also on the sub-models), set by the game's
    /// viewer test; a thing without an entry has 1. It multiplies the thing's alpha.
    pub intensity: HashMap<usize, f32>,
    /// The attachments (and theirs) of the [`SceneState::unseen`] things: not visited at all in the frame (no model,
    /// their emitters not touched by it, `particles` rev 16 §2.2).
    pub unvisited: std::collections::HashSet<usize>,
    /// The participants of a running conversation with a model, as the world draw finds them (`world` rev
    /// 28 / 29 §8 "Things in a conversation", Q1004): drawn at alpha 1 without overlay and tint passes, their
    /// attachments not visited (in [`SceneState::unvisited`]) and neither their halo nor their twinkle queued.
    pub held: std::collections::HashSet<usize>,
    /// Per thing (world order): the detail value of its model and its reference depth (`world` rev 12
    /// §8.1 "Level of detail"); a thing beyond the list has a new instance's state.
    pub detail: Vec<render::world3d::lod::Detail>,
    sky: Option<SkyAnim>,
    /// The frame number whose styles were advanced last (styles advance once per world frame).
    pub(crate) styled_frame: Option<u64>,
    /// The particle emitters of the location.
    pub particles: crate::particles::Emitters,
    /// The explosions' lights as their scripts drive them, by thing index ([`explights`]).
    pub exp_lights: explights::ExpLights,
    /// Per lit thing (world order): where its light stood in the last frame (`world` rev 27 §9.3: the light
    /// is placed in its thing's own update, so a thing updated before the root that places it lights from the place
    /// the root gave it in the previous frame).
    pub light_places: HashMap<usize, [f64; 3]>,
    /// The visible sectors of the last world frame drawn: the per-frame recompute of dynamic
    /// light intensities reaches only lights of things in these sectors.
    pub visible_sectors: Vec<usize>,
    /// The rooms of the people in the running film take.
    pub filmed: filmed::Filmed,
    /// The material names the location start loads for drawing, resolved
    /// by the renderer at the first frame it draws of the location.
    pub preload: Rc<Vec<Vec<u8>>>,
    /// Decals asked for since the last world frame, laid when the next frame is built.
    pub mark_requests: Vec<MarkRequest>,
    /// The mark pieces: at most `maxDecals` slots; a new piece takes the first free one, else slot 0.
    pub marks: Vec<Option<MarkPiece>>,
    /// The making order of the next mark piece.
    pub next_mark_seq: u64,
    /// The queued effects' state: walk-target marker, halo fades.
    pub queued: queued::Queued,
    /// The wielded weapon model name of each (weapon template, skeleton number).
    /// By weapon template: each skeleton number met with its model name.
    pub wield_models: HashMap<String, Vec<(i32, Option<MatName>)>>,
    /// The attack may draw a secondary weapon or use empty hands. A different
    /// action or the end of the clip automatically restores the equipped item.
    pub action_gear: HashMap<usize, (Vec<u8>, Option<&'static str>)>,
    pub(crate) remains: HashMap<usize, Remains>,
    /// The inline meshes of scene things as models, by thing index; `None` for none or a region volume.
    pub meshes: HashMap<usize, Option<Rc<Nod>>>,
    /// The material animation requests of scripts not yet applied by the renderer, in
    /// call order ([`materials`]).
    pub material_requests: Rc<RefCell<Vec<materials::MaterialRequest>>>,
    /// The holds of this world on materials and model files as last taken (rev 19 §14.2, [`holds`]); dropping the
    /// world lets go of them.
    pub holding: holds::Holding,
    /// A full-screen screen covers the running game in this frame (`startup loop` §5.1, mode *covered*:
    /// the options, the advancement screen, the trade screen), as the UI update left it before the screens opened at
    /// the end of the frame: the world is not drawn ([`build_frame`] makes no world drawing, only the head views).
    pub world_hidden: bool,
    /// The `detailFlags` of the render settings in force, as the UI last gave them:
    /// value 4 (no light blobs) and 8 (no sky) are read by [`build_frame`].
    pub detail_flags: u32,
    /// The build's working lists, kept between frames (performance phase 1c).
    pub(crate) build: BuildScratch,
}

/// `detailFlags` value 4: no dynamic light blobs.
const DETAIL_NO_LIGHT_BLOBS: u32 = 4;
/// `detailFlags` value 8: no sky.
const DETAIL_NO_SKY: u32 = 8;

/// A decal to lay: material, point P, plane normal n, size s, turn angle θ
/// (degrees) and lifetime L.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkRequest {
    pub material: Vec<u8>,
    pub point: [f64; 3],
    pub normal: [f64; 3],
    pub size: f64,
    pub rotation: f32,
    pub life_ms: f64,
}

/// One mark piece: the receiving polygon (sector, surface), the material, the clipped and raised corners
/// (with texture coordinates), the remaining fraction f and the lifetime L.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkPiece {
    pub sector: usize,
    pub surface: usize,
    pub material: MatName,
    pub corners: Vec<([f64; 3], [f32; 2])>,
    pub f: f64,
    pub life_ms: f64,
    /// The order the pieces were made in (rev 9: a group's pieces are drawn newest first).
    pub seq: u64,
}

/// A mark piece as a frame draws it: its polygon's (sector, surface), material and fan (a list of one polygon in the
/// frame's arena).
#[derive(Clone, Debug, PartialEq)]
pub struct MarkDraw {
    pub sector: usize,
    pub surface: usize,
    pub material: MatName,
    pub fan: Polys,
    /// The piece's making order (rev 9: newest first within a group).
    pub seq: u64,
}

impl SceneState {
    /// The model update of the highlight levels: every thing's level after its latest drawing, with the
    /// frame's game-time step `game_dt_ms` (single precision seconds) and the things a conversation holds.
    pub fn update_highlights(
        &mut self,
        game_dt_ms: u32,
        conversing: std::collections::HashSet<usize>,
    ) {
        let dt = game_dt_ms as f32 / 1000.0;
        for (ti, h) in self.highlight.iter_mut().enumerate() {
            h.update(dt, conversing.contains(&ti));
        }
        self.conversing = conversing;
    }

    /// Advances the scene times by one frame.
    pub fn advance(&mut self, game_ms: u32, real_ms: u32) {
        self.game_ms += u64::from(game_ms);
        self.real_ms += u64::from(real_ms);
        self.frame_ms = game_ms;
        self.real_step_ms = real_ms;
    }
}

/// A lightmap reference of a world group: the lightmap index and the light style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightmapRef {
    pub index: u32,
    pub style: u16,
}

/// A drawn group with its material.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupDraw {
    /// `World` (a world surface group), `Sky` (a sky layer), `Model` (a thing's model group), `Shadow`,
    /// `Particle` or `PanelModel` (a head of a panel view).
    pub class: Class,
    /// The material name, `None` for a group without one.
    pub material: Option<MatName>,
    /// The lightmap references of a world group.
    pub lightmaps: Vec<LightmapRef>,
    /// The group's polygons: a list of the frame's arena ([`SceneFrame::arena`]).
    pub polygons: Polys,
    /// The thing's look (models; the default otherwise).
    pub look: ThingLook,
    /// The thing a model group belongs to (world order).
    pub thing: Option<usize>,
    /// The view depth of the thing's first bone (the sort key of sorted things, §12).
    pub depth: f64,
    /// The group flags of a world group; [`PARTICLE_EMITTER_DRAW`] for a particle emitter's draw;
    /// 0 otherwise.
    pub flags: u32,
    /// A shadow's image: 128 x 128 `R5G6B5` texels and their identity; `None` for the other classes and for
    /// a blob shadow.
    pub image: Option<Rc<ShadowImage>>,
    /// The sector of a world group (its narrowing and its place in the draw order come from the frame's walk of the
    /// view it is drawn in, §5.1); `None` for the other classes.
    pub sector: Option<usize>,
    /// The shell of a model group's thing.
    pub shell: Option<Rc<ShellLook>>,
    /// The surface index (in its sector) of each polygon of a world group; empty for the other classes.
    pub surfaces: Vec<usize>,
}

impl GroupDraw {
    fn new(class: Class, material: Option<MatName>, polygons: Polys) -> GroupDraw {
        GroupDraw {
            class,
            material,
            lightmaps: Vec::new(),
            polygons,
            look: ThingLook::default(),
            thing: None,
            depth: 0.0,
            flags: 0,
            image: None,
            sector: None,
            shell: None,
            surfaces: Vec::new(),
        }
    }
}

/// A sky-window polygon with the rectangle through which its sector is seen.
#[derive(Clone, Debug, PartialEq)]
pub struct SkyWindow {
    /// The window's polygon: a list of one polygon in the location part of the frame's arena
    /// ([`location::LocationWorld`]).
    pub polygon: Polys,
    pub sector_rect: ScreenRect,
    /// The window's sector (its rectangle is taken from the walk of the view the frame is drawn in).
    pub sector: Option<usize>,
}

/// The sector walk of one world view: the view's camera rectangle and the visible list, in draw order, with
/// each sector's visible rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewWalk {
    pub view: CameraRect,
    pub list: Vec<(usize, CameraRect)>,
}

impl ViewWalk {
    /// The visible rectangle of a listed sector.
    pub fn rect_of(&self, sector: usize) -> Option<CameraRect> {
        self.list.iter().find(|e| e.0 == sector).map(|e| e.1)
    }
}

fn screen_rect(r: &CameraRect) -> ScreenRect {
    ScreenRect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
    }
}

fn portal_blocked(
    origin: [f32; 3],
    corners: &[[f32; 3]; 4],
    doors: &[([f32; 3], [f32; 3])],
) -> bool {
    if doors.is_empty() {
        return false;
    }
    let center: [f32; 3] =
        std::array::from_fn(|i| corners.iter().map(|p| p[i]).sum::<f32>() * 0.25);
    let dir = vtm_game::camera::pose::sub(center, origin);
    let axes = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    doors.iter().any(|&(lo, hi)| {
        vtm_game::sim::collide::query::ray_box(
            [0.; 3],
            &axes,
            f64v(lo),
            f64v(hi),
            f64v(origin),
            f64v(dir),
            1.,
        )
        .is_some()
    })
}

pub(crate) fn tactical_sight(run: &Running) -> render::device::TacticalSight {
    if run.camera.mode() != vtm_game::camera::CameraMode::Follow {
        return Default::default();
    }
    let Some(index) = run.camera.follow().target.map(|id| id.0 as usize) else {
        return Default::default();
    };
    let Some(t) = run.world.things.get(index) else {
        return Default::default();
    };
    let eye = run.camera.eye();
    let relative = |p: [f32; 3], w: f32| [p[0] - eye[0], p[1] - eye[1], p[2] - eye[2], w];
    let mut actor = t.position;
    actor[2] += 52.;
    // Without a range or a tactical view (menus, the lighting panel) nothing is hidden and nothing cut open.
    // The finished picture still has to know where the hero stands, to darken what is in the way.
    let range = run.scene.scouting_range;
    let Some(focus) = run.camera.tactical_focus().filter(|_| range > 0.) else {
        return render::device::TacticalSight {
            actor: relative(actor, 0.),
            ..Default::default()
        };
    };
    let span = vtm_game::camera::pose::length(vtm_game::camera::pose::sub(focus, eye));
    render::device::TacticalSight {
        focus: relative(focus, (span * 0.46).clamp(122., 440.)),
        actor: relative(actor, range),
    }
}

/// The scene of one frame.
#[derive(Clone, Debug)]
pub struct SceneFrame {
    pub sight: render::device::TacticalSight,
    pub horizon: [f32; 256],
    /// See [`SceneState::calm`].
    pub calm: f32,
    pub camera: CameraFrame,
    /// The world view the frame is built for.
    pub view: View,
    /// The field of view of that view.
    pub fov: f32,
    /// What the lens of a filmed conversation shows sharp.
    pub focus: Option<render::atmosphere::Focus>,
    pub far: f32,
    pub fog: SceneFog,
    /// The level's lightmaps (uploaded once per location, keyed by `location`).
    pub lightmaps: Rc<Vec<nil::Lightmap>>,
    /// Identifies the location the lightmaps belong to.
    pub location: u64,
    /// Scene times (material animations, §14).
    pub game_ms: u64,
    pub real_ms: u64,
    /// The real-time step of the frame in ms (the slide clock, §14.2).
    pub real_step_ms: u32,
    /// The light-style levels of the frame.
    pub styles: StyleLevels,
    /// The polygons of the sky-window groups (group flag 0x200) of the visible sectors; the union of their screen
    /// bounds, each limited to its sector's rectangle, is the rectangle the sky is clipped to.
    pub sky_windows: Vec<SkyWindow>,
    /// The sector walk of the world view the frame is built for (§3.1: the full output, or the part above the status
    /// bar while it is open; the frame is built after the UI update of its frame). The world groups and the things
    /// are those of the sectors it lists; a frame drawn in another view (none in the engine) is not narrowed.
    pub walks: Vec<ViewWalk>,
    /// The dynamic lights of things in visible sectors whose current intensity makes splats.
    pub dynamic_lights: Vec<DynamicLight>,
    /// Lights and veils of the magic in the scene.
    pub magic: atmosphere::magic::Magic,
    pub draws: Vec<GroupDraw>,
    /// The head view: the heads' groups, drawn in the portrait panel while the HUD is open.
    pub heads: Vec<GroupDraw>,
    /// The head view has the advancement screen's layout (§3.4: the head of the player being advanced, in
    /// (72, 360) to (152, 448), φ 7.5) instead of the status bar's.
    pub heads_advancement: bool,
    /// While "3d ui heads" is off: the flat picture of each head instead of the head
    /// models (`None` while the option is on).
    pub flat_heads: Option<Vec<FlatHead>>,
    /// The materials the location start loads, resolved when the location is first drawn.
    pub preload: Rc<Vec<Vec<u8>>>,
    /// The mark pieces of the frame, drawn with their polygons' groups.
    pub marks: Vec<MarkDraw>,
    /// The camera's screen overlays of the frame in drawing order, drawn after the UI and
    /// the cursor.
    pub overlays: Vec<vtm_game::camera::OverlayQuad>,
    /// The location's queue of script material requests, drained by the renderer
    /// before the frame's draws.
    pub material_requests: Rc<RefCell<Vec<materials::MaterialRequest>>>,
    /// The materials discarded since the last frame (rev 19 §14.2 "Users and release", [`holds`]): the renderer
    /// forgets their state, so a later use loads them again.
    pub discarded: Vec<Vec<u8>>,
    /// The frame draws the world; `false` in mode *covered*, where
    /// only the head views (step 8) and the UI are drawn over the back buffer as the last world frame left it.
    pub world: bool,
    /// The world view's colour buffer is cleared with its depth buffer (§2 step 2: the sky switched off, `detailFlags`
    /// value 8) with this render clear colour: rev 26, the fog colour of the scene in force at the last scene
    /// begin, each channel rounded to the nearest of 0 … 255. `None`: no colour clear.
    pub clear_colour: Option<[u8; 3]>,
    /// The `detailFlags` of the render settings in force in this frame: values 1
    /// ("vertex" lighting) and 256 (no styled lights) act on the passes of the world groups.
    pub detail_flags: u32,
    /// The polygons of the frame's draws, heads and marks (performance phase 1b): the next frame's build clears and
    /// reuses it; the drawing appends its passes' changed copies after [`SceneFrame::arena_built`].
    pub arena: FrameArena,
    /// The arena as the build left it (the drawing truncates to it before it adds its own lists).
    pub arena_built: ArenaMark,
    /// The location part of the arena (performance phase 2b): the static world groups and sky windows of every
    /// sector, built once per location; the next build keeps it.
    pub location_world: location::LocationWorld,
    /// The traced shadows of the frame (engine extension, `raytracing` §8.4): the silhouette shadows
    /// §13.1 chooses, given to the device instead of drawn, while ray tracing traces shadows; empty otherwise.
    pub rt_shadows: Vec<render::device::RtShadow>,
    pub atmosphere: Option<render::atmosphere::Frame>,
    pub(crate) outlines: outline::Outlines,
}

/// `detailFlags` value 1: "vertex" lighting.
const DETAIL_VERTEX_LIGHT: u32 = 1;
/// `detailFlags` value 256: no styled lights.
const DETAIL_NO_STYLED_LIGHTS: u32 = 256;

/// The lightmap references that count for the polygons of a world group no dynamic light touches:
/// none with flag 1 (it decides when both are set),
/// at most the first with flag 256, all of them otherwise.
fn untouched_refs<T>(refs: &[T], detail_flags: u32) -> &[T] {
    if detail_flags & DETAIL_VERTEX_LIGHT != 0 {
        &[]
    } else if detail_flags & DETAIL_NO_STYLED_LIGHTS != 0 {
        &refs[..refs.len().min(1)]
    } else {
        refs
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn len(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

fn f64v(a: [f32; 3]) -> [f64; 3] {
    a.map(f64::from)
}

/// A half of the virtual screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    Left,
    Right,
}

/// The half of the screen a shown layout covers: its quads, placed by
/// `2d` §3.3, span exactly the left (virtual x 0 .. 320) or the right half (320 .. 640) from the top of the
/// screen. Shipped: `characterPane`, `questPane`, `VaultPane`, `buySellPane` cover the left half, `inventoryPane`
/// and `disciplinePane` the right half (each x 0 .. 320 or 320 .. 640, y 0 .. 360); no other layout spans a half.
pub fn pane_half(pos: (i32, i32), quads: &[vtm_formats::nui::Quad]) -> Option<Half> {
    let mut x0 = i32::MAX;
    let mut x1 = i32::MIN;
    let mut top = i32::MAX;
    for q in quads {
        x0 = x0.min(pos.0 + q.pos.0);
        x1 = x1.max(pos.0 + q.pos.0 + q.size.0);
        top = top.min(480 - (pos.1 + q.pos.1 + q.size.1));
    }
    match (x0, x1) {
        _ if quads.is_empty() || top > 0 => None,
        (0, 320) => Some(Half::Left),
        (320, 640) => Some(Half::Right),
        _ => None,
    }
}

/// The world view of a frame: the full output; the part above the status bar while the HUD is open; its
/// left or right half while a shown pane covers the other half (both halves covered: the part above the bar, which
/// the panes hide).
pub fn world_view(hud_open: bool, covered: impl IntoIterator<Item = Half>) -> View {
    if !hud_open {
        return View::Full;
    }
    let (mut left, mut right) = (false, false);
    for h in covered {
        match h {
            Half::Left => left = true,
            Half::Right => right = true,
        }
    }
    match (left, right) {
        (true, false) => View::RightHalf,
        (false, true) => View::LeftHalf,
        _ => View::AboveStatusBar,
    }
}

/// The field of view of the world view in a half viewport.
pub const HALF_VIEW_FOV: f32 = 40.0;

/// The field of view the world view `view` is drawn with: the camera's, 40 in a half view.
pub fn view_fov(view: View, camera_fov: f32) -> f32 {
    match view {
        View::LeftHalf | View::RightHalf => HALF_VIEW_FOV,
        _ => camera_fov,
    }
}

/// The camera rectangle of the world view `view`.
pub fn world_rect(width: u32, height: u32, view: View) -> CameraRect {
    CameraRect::of_view(view, width, height)
}

/// The camera rectangle of the status-bar portrait: (160, 390) to (480, 478) times the UI scale factors, each
/// edge rounded to a single.
pub fn portrait_rect(width: u32, height: u32) -> CameraRect {
    let (sx, sy) = ui_scale(width, height);
    CameraRect {
        x0: 160.0 * sx,
        y0: 390.0 * sy,
        x1: 480.0 * sx,
        y1: 478.0 * sy,
    }
}

/// The camera rectangle of the advancement screen's head view: (72, 360) to (152, 448) times the UI scale
/// factors.
pub fn advancement_head_rect(width: u32, height: u32) -> CameraRect {
    let (sx, sy) = ui_scale(width, height);
    CameraRect {
        x0: 72.0 * sx,
        y0: 360.0 * sy,
        x1: 152.0 * sx,
        y1: 448.0 * sy,
    }
}

/// The object transform of a thing: its rotation rows as the model axes, its position as the translation.
pub(crate) fn object_of(t: &vtm_game::world::Thing) -> Affine {
    let rot = t.rotation;
    Affine {
        r: std::array::from_fn(|i| std::array::from_fn(|k| f64::from(rot[k][i]))),
        t: f64v(t.position),
    }
}

/// A light as the model lighting of §9.2 uses it: type, position, direction, colour, intensity I (× the style's
/// value V), falloff factor, range and outer cone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LitLight {
    light_type: i32,
    pos: [f64; 3],
    dir: [f64; 3],
    colour: [f32; 3],
    intensity: f64,
    falloff: f64,
    range: f64,
    outer_cos: f64,
}

impl LitLight {
    /// A sector light or the level light: its intensity times the value of its style (its animation
    /// word, 0 = steady).
    fn of_level(l: &nil::Light, values: &StyleValues) -> LitLight {
        let style = u16::try_from(l.animation).unwrap_or(0);
        LitLight {
            light_type: l.light_type,
            pos: f64v(l.position),
            dir: f64v(l.direction),
            colour: l.colour,
            intensity: f64::from(l.intensity) * f64::from(values.value(style)),
            falloff: f64::from(l.falloff),
            range: f64::from(l.range),
            outer_cos: f64::from(l.outer_cos),
        }
    }

    /// A dynamic light of a thing.
    fn of_dynamic(d: &DynamicLight) -> LitLight {
        LitLight {
            light_type: 0,
            pos: d.pos,
            dir: [0.0; 3],
            colour: d.colour,
            intensity: f64::from(d.intensity),
            falloff: f64::from(d.falloff),
            range: f64::from(d.reach),
            outer_cos: -1.0,
        }
    }

    /// The score of §9.2 for a thing at `pos` with collision radius ρ.
    fn score(&self, pos: [f64; 3], radius: f64) -> f64 {
        let i = self.intensity;
        let fo = self.falloff;
        let d = len(sub(self.pos, pos)) - radius;
        match self.light_type {
            0 => i - d * fo,
            1 => {
                let lv = sub(pos, self.pos);
                let dd = len(lv);
                let cosang = if dd > 0.0 {
                    dot(lv, self.dir) / dd
                } else {
                    1.0
                };
                if dd > self.range || cosang < self.outer_cos {
                    0.0
                } else {
                    (i - d * fo) * cosang
                }
            }
            2 => i,
            3 => {
                if d > self.range || d <= 0.0 || fo == 0.0 {
                    0.0
                } else {
                    i / (d * d * fo)
                }
            }
            _ => 0.0,
        }
    }
}

/// The vertex colour of §9.2 for a point and normal.
fn light_vertex(lights: &[LitLight], p: [f64; 3], n: [f64; 3], base: [f64; 3]) -> [f64; 3] {
    let mut c = base;
    for l in lights {
        let i = l.intensity;
        let fo = l.falloff;
        let dir = l.dir;
        let s = match l.light_type {
            2 => -dot(n, dir) * i,
            t => {
                let lv = sub(l.pos, p);
                let d = len(lv);
                if d <= 0.0 {
                    continue;
                }
                let ln = dot(lv, n) / d;
                match t {
                    0 | 1 => {
                        if t == 1 {
                            let cosang = -dot(lv, dir) / d;
                            if cosang < l.outer_cos {
                                continue;
                            }
                        }
                        if dot(lv, n) > 0.0 {
                            ln * (i - d * fo)
                        } else {
                            0.0
                        }
                    }
                    3 => {
                        let cos_a = dot(lv, dir) / d;
                        fo * i * ln * (-cos_a) / (d * d)
                    }
                    _ => 0.0,
                }
            }
        };
        if s > 0.0 {
            for (ck, lc) in c.iter_mut().zip(l.colour) {
                *ck += f64::from(lc) * s / LIGHT_SCALE;
            }
        }
    }
    c
}

/// The diffuse word of a lit vertex.
fn colour_word(mut c: [f64; 3], alpha: f64) -> u32 {
    let m = c[0].max(c[1]).max(c[2]);
    if m > 255.0 {
        for v in &mut c {
            *v *= 255.0 / m;
        }
    }
    let ch = |v: f64| v.round().clamp(0.0, 255.0) as u32;
    (ch(alpha) << 24) | (ch(c[0]) << 16) | (ch(c[1]) << 8) | ch(c[2])
}

/// [`thing_lights`] into `out` (its old contents replaced; `scored` a working list).
#[allow(clippy::too_many_arguments)]
fn thing_lights_into(
    level: &nil::Level,
    sector: Option<usize>,
    pos: [f64; 3],
    radius: f64,
    max: usize,
    values: &StyleValues,
    dynamic: &[DynamicLight],
    baked: bool,
    scored: &mut Vec<(f64, LitLight)>,
    out: &mut Vec<LitLight>,
) {
    out.clear();
    scored.clear();
    let Some(sec) = sector.and_then(|s| level.sectors.get(s)) else {
        return;
    };
    // §9.2: the sector's lights and the level light are not for things with baked vertex colours.
    let sector_lights: &[nil::Light] = if baked { &[] } else { &sec.lights };
    let candidates = sector_lights
        .iter()
        .map(|l| LitLight::of_level(l, values))
        .chain(
            dynamic
                .iter()
                .filter(|d| d.intensity > 0.0)
                .map(LitLight::of_dynamic),
        );
    for l in candidates {
        let s = l.score(pos, radius);
        if s <= 0.0 {
            continue;
        }
        if scored.len() < max {
            scored.push((s, l));
        } else if let Some((wi, _)) = scored
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
            .filter(|(_, w)| w.0 < s)
        {
            scored[wi] = (s, l);
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.extend(scored.drain(..).map(|(_, l)| l));
    // §9.2: up to N lights in all, the level light among them and applied last: it takes a place only when fewer
    // than N lights of the sector and of things were chosen (O-c `c1/c1_fight_vienna` t 169 … 296, the knights of
    // sector 38 with four chosen lights show none of the level light's colour).
    if !baked && sec.flags & SECTOR_LEVEL_LIGHT != 0 && level.has_level_light && out.len() < max {
        out.push(LitLight::of_level(&level.level_light, values));
    }
}

/// The light a thing's template gives it: base intensity,
/// reach, falloff factor, colour, style, bone and offset, splat material.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TemplateLight {
    pub(crate) base: f32,
    pub(crate) reach: f32,
    falloff: f32,
    pub(crate) colour: [f32; 3],
    pub(crate) style: u16,
    bone: Option<usize>,
    offset: [f32; 3],
    pub(crate) material: Vec<u8>,
}

pub(crate) fn template_light(
    modifiers: &[vtm_game::world::modifiers::Mod],
    bones: Option<usize>,
) -> Option<TemplateLight> {
    let mut light: Option<TemplateLight> = None;
    for m in modifiers {
        match m.id {
            121 => {
                let i = m.real();
                light = Some(TemplateLight {
                    base: i,
                    reach: i,
                    falloff: 1.0,
                    colour: [255.0; 3],
                    style: 0,
                    bone: None,
                    offset: [0.0; 3],
                    material: SPLAT_MATERIAL.to_vec(),
                });
            }
            // Without a light the original stops; recommended: ignore the modifier.
            122..=127 | 135 => {
                let Some(l) = light.as_mut() else { continue };
                match m.id {
                    122 => l.material = m.name().to_vec(),
                    123 => l.colour = m.vec3(),
                    124 => {
                        let b = m.int();
                        if let Some(n) = bones
                            && b >= 0
                            && (b as usize) < n
                        {
                            l.bone = Some(b as usize);
                        }
                    }
                    135 => {
                        if bones.is_some() {
                            l.offset = m.vec3();
                        }
                    }
                    126 => l.style = u16::try_from(m.int().clamp(0, 31)).unwrap_or(0),
                    127 => {
                        let x = m.real();
                        if x > 5.0 {
                            l.reach = x;
                            l.falloff = l.base / x;
                        } else {
                            l.reach = l.base;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    light
}

/// The template's render-flag word of a thing: its collected modifier id 8 (`load` §4.3, rev 5: a derived
/// template's value replaces its base's), 0 without one.
pub(crate) fn template_render_flags(t: &vtm_game::world::Thing) -> i32 {
    find(&t.modifiers, 8).map_or(0, |m| m.int())
}

/// The order in which the world draw visits the things of the visible sectors (`particles` rev 5 §6.2 item
/// 5, `world` §5.3): the sectors in walk order, within a sector its things most recently entered first (the
/// movement lists). Things of `in_view` that no list holds follow in world order.
fn visit_order(
    run: &Running,
    visible: &[usize],
    in_view: &[usize],
    seen: &mut Vec<bool>,
    out: &mut Vec<usize>,
) {
    let lists = run.sim.sector_lists();
    // `in_view` is in thing order: a binary search tells whether a thing is wanted.
    let wanted = |ti: usize| in_view.binary_search(&ti).is_ok();
    seen.clear();
    seen.resize(run.world.things.len(), false);
    out.clear();
    for &s in visible {
        for ti in lists.recent_first(s as u32) {
            if wanted(ti)
                && run.world.things[ti].sector == Some(s)
                && !std::mem::replace(&mut seen[ti], true)
            {
                out.push(ti);
            }
        }
    }
    out.extend(in_view.iter().copied().filter(|&ti| !seen[ti]));
}

/// The current render-flag word of a thing: the word a script
/// wrote, else the template's value; never the OR of the two.
fn render_flags(run: &Running, ti: usize) -> i32 {
    run.scene
        .script_things
        .get(&ti)
        .and_then(|s| s.render_flags)
        .unwrap_or_else(|| template_render_flags(&run.world.things[ti]))
}

/// Render flag DONTRENDER: the model is not drawn.
pub(crate) const RENDER_DONTRENDER: i32 = 2;

pub(crate) fn model_suppressed(run: &Running, ti: usize) -> bool {
    render_flags(run, ti) & RENDER_DONTRENDER != 0
}

/// The turn-based wake replaces the original script's ClearRenderFlags(2).
/// Preserve every other flag and leave the installed template untouched.
pub(crate) fn show_emerged(run: &mut Running, ti: usize) {
    if model_suppressed(run, ti) {
        let flags = render_flags(run, ti) & !RENDER_DONTRENDER;
        run.scene.script_things.entry(ti).or_default().render_flags = Some(flags);
    }
}

/// No random draws are made for the sky clip (it starts without the `VARIABLE` option).
struct NoRand;

impl RandomSource for NoRand {
    fn next_rand(&mut self) -> u32 {
        0
    }
}

/// Places one vertex of a model under its skin transforms or the object transform. Returns the drawn
/// position, and the point and (unnormalised) normal it is lit with: the rest position and normal
/// under its own bone's transform, whatever its weight (the blend towards the parent moves the vertex but does not
/// change its lighting).
pub(crate) fn place_vertex(
    model: &Nod,
    skins: Option<&[Affine]>,
    object: &Affine,
    v: &vtm_formats::nod::Vertex,
) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let p = f64v(v.position);
    let n = f64v(v.normal);
    let rot = |a: &Affine, x: [f64; 3]| sub(a.apply(x), a.t);
    match skins {
        Some(sk) => {
            let b = usize::from(v.bone);
            let own = sk.get(b).copied().unwrap_or(*object);
            let lit = own.apply(p);
            let lit_n = rot(&own, n);
            if v.weight >= 1.0 {
                (lit, lit, lit_n)
            } else {
                let parent = model
                    .parent_of(b)
                    .and_then(|pb| sk.get(pb).copied())
                    .unwrap_or(own);
                let w = f64::from(v.weight);
                let c = parent.apply(p);
                (
                    std::array::from_fn(|k| w * lit[k] + (1.0 - w) * c[k]),
                    lit,
                    lit_n,
                )
            }
        }
        None => {
            let q = object.apply(p);
            (q, q, rot(object, n))
        }
    }
}

/// The box test of §5.3: whether the eight corners of the model's bounding box (`nod` §6.2: min x, y, z, max x,
/// y, z) under the object transform all lie outside one plane of the view (the clip volume of §4.1).
fn box_outside(
    camera: &CameraFrame,
    rect: &CameraRect,
    lens: &Lens,
    object: &Affine,
    bounds: &[f32; 6],
) -> bool {
    let corners: [[f64; 4]; 8] = std::array::from_fn(|k| {
        let p = [
            f64::from(bounds[if k & 1 == 0 { 0 } else { 3 }]),
            f64::from(bounds[if k & 2 == 0 { 1 } else { 4 }]),
            f64::from(bounds[if k & 4 == 0 { 2 } else { 5 }]),
        ];
        render::world3d::projection::clip_coords(camera.eye(object.apply(p)), rect, lens)
    });
    // Outside a plane: X < −w, X > w, Y < −w, Y > w, Z < 0, Z > w.
    let outside = |plane: usize, c: &[f64; 4]| match plane {
        0 => c[0] < -c[3],
        1 => c[0] > c[3],
        2 => c[1] < -c[3],
        3 => c[1] > c[3],
        4 => c[2] < 0.0,
        _ => c[2] > c[3],
    };
    (0..6).any(|plane| corners.iter().all(|c| outside(plane, c)))
}

/// The meshes a shown hands-variant part hides on its model.
// The stock head parts are separate material groups. Body and shadow
// must use the same mask or the head will still be visible on the floor.
pub(crate) fn head_mesh(name: &[u8]) -> bool {
    let n = name.to_ascii_lowercase();
    let n = String::from_utf8_lossy(&n);
    [
        "headshape",
        "head2shape",
        "skullshape",
        "teeth",
        "mouth",
        "hairshape",
        "hatshape",
        "sunglasses",
        "eyeshape",
    ]
    .iter()
    .any(|w| n.contains(w))
}

const FIST_MESHES: [&[u8]; 2] = [b"fist_lshape", b"fist_rshape"];

/// A vertex colour of a model drawing: vertex index, lit point and unit normal.
type VertexColour<'a> = &'a dyn Fn(usize, [f64; 3], [f64; 3]) -> u32;

/// What is drawn in a thing's body place: the model there (the thing's own, or its body variant) with its skin
/// transforms (none without an animation) and its vertex colour.
type BodyDraw<'a> = (&'a Nod, Option<&'a [Affine]>, VertexColour<'a>);

/// [`body_and_hands_groups`] appended to `out`, with the working lists of `ms`.
#[allow(clippy::too_many_arguments)]
fn body_and_hands_into(
    body: Option<BodyDraw<'_>>,
    hidden: &[&[u8]],
    hands: Option<&Nod>,
    main_world: &[Affine],
    object: &Affine,
    part_colour: VertexColour<'_>,
    detail: f32,
    arena: &mut FrameArena,
    ms: &mut ModelScratch,
    out: &mut Vec<ModelGroup>,
) {
    if let Some((m, skins, colour)) = body {
        model_groups_into(m, skins, object, colour, hidden, detail, arena, ms, out);
    }
    if let Some(part) = hands {
        let mut sk = std::mem::take(&mut ms.part_skins);
        let mut world = std::mem::take(&mut ms.part_world);
        if part_skin_transforms_into(part, main_world, object, &mut world, &mut sk) {
            model_groups_into(
                part,
                Some(&sk),
                object,
                part_colour,
                &[],
                detail,
                arena,
                ms,
                out,
            );
        }
        ms.part_skins = sk;
        ms.part_world = world;
    }
}

/// [`model_groups_hiding`] with a colour that also gets the vertex's index in the model (its groups' vertices in
/// order, `nsd` §5.6: the index of its baked colour), drawn at detail value `detail` (§8.1 rev 12 "Level of
/// detail"): a model with a detail block draws each group with its first L vertices and its triangles collapsed to
/// them (`render::world3d::lod`); 1 is full detail.
/// The mesh of a weapon model that shows the loaded arrow.
const ARROW_MESH: &[u8] = b"arrowmeshshape";

/// The sub-models drawn with a model: the wielded weapon's with its hidden meshes, then the worn shield's.
fn sub_parts<'a, M: std::ops::Deref<Target = Nod>>(
    weapon: &'a Option<M>,
    shield: &'a Option<M>,
    weapon_hidden: &'a [&'a [u8]],
) -> impl Iterator<Item = (&'a Nod, &'a [&'a [u8]])> {
    let none: &'a [&'a [u8]] = &[];
    weapon
        .iter()
        .map(move |m| (&**m, weapon_hidden))
        .chain(shield.iter().map(move |m| (&**m, none)))
}

/// [`model_groups_indexed`] appended to `out`, with the working lists of `ms`.
#[allow(clippy::too_many_arguments)]
fn model_groups_into(
    model: &Nod,
    skins: Option<&[Affine]>,
    object: &Affine,
    colour: &dyn Fn(usize, [f64; 3], [f64; 3]) -> u32,
    hidden: &[&[u8]],
    detail: f32,
    arena: &mut FrameArena,
    ms: &mut ModelScratch,
    out: &mut Vec<ModelGroup>,
) {
    let mut first_vertex = 0usize;
    let mut first_face = 0usize;
    for g in &model.groups {
        let nv = usize::from(g.vertices);
        let nf = usize::from(g.faces);
        let verts = model.vertices.get(first_vertex..first_vertex + nv);
        let faces = model.faces.get(first_face..first_face + nf);
        first_vertex += nv;
        first_face += nf;
        let (Some(verts), Some(faces)) = (verts, faces) else {
            continue;
        };
        if !hidden.is_empty()
            && model
                .mesh_names
                .get(usize::from(g.mesh))
                .is_some_and(|n| hidden.iter().any(|h| n.eq_ignore_ascii_case(h)))
        {
            continue;
        }
        let base = first_vertex - nv;
        // §8.1 rev 12: the level of the group and its triangles at that level.
        let level = match model.lod.as_ref() {
            Some(_) => render::world3d::lod::level(g.min_vertices, g.vertices, detail),
            None => nv,
        };
        let faces = match model.lod.as_ref().and_then(|l| l.get(base..base + nv)) {
            Some(collapse) if level < nv => {
                render::world3d::lod::faces_at_into(faces, collapse, level, &mut ms.collapsed);
                &ms.collapsed[..]
            }
            _ => faces,
        };
        let placed = &mut ms.placed;
        placed.clear();
        placed.extend(verts[..level.min(nv)].iter().enumerate().map(|(i, v)| {
            let (p, lp, n) = place_vertex(model, skins, object, v);
            let nl = len(n);
            let n = if nl > 0.0 { n.map(|x| x / nl) } else { n };
            WorldVertex {
                pos: p,
                diffuse: colour(base + i, lp, n),
                uv: [v.uv, render::world3d::facing::pack(n)],
            }
        }));
        let mark = arena.mark();
        for f in faces {
            let (Some(a), Some(b), Some(c)) = (
                placed.get(usize::from(f[0])),
                placed.get(usize::from(f[1])),
                placed.get(usize::from(f[2])),
            ) else {
                continue;
            };
            arena.push_polygon([*a, *b, *c]);
        }
        let polygons = arena.since(mark);
        let material = usize::try_from(g.material)
            .ok()
            .and_then(|m| model.materials.get(m))
            .map(|m| mat_name(m));
        out.push((material, polygons));
    }
}

/// The scene's sky model with its animation player: loaded and started once per
/// sky; `None` without a sky or when its model does not load. The location start calls it too (`load` §3.2: the
/// sky model and animation load at the start).
///
/// `world` rev 21 §11 "Which sky": the sky is that of the world's current location scene as it stands when
/// the sky is drawn (the level scene without one), so after a scene replacement without a location start
/// the new scene's sky is drawn from the next frame, none when it has no sky model;
/// fog and far clip stay those of the scene settings until the next scene begin.
pub(crate) fn ensure_sky(install: &vtm_game::world::Install, run: &mut Running) -> Option<Rc<Nod>> {
    let (model_name, clip_name) = sky_of(&run.world);
    if model_name.is_empty() {
        return None;
    }
    let model = run.assets.model(install, model_name)?;
    let state = &mut run.scene;
    let fresh = state
        .sky
        .as_ref()
        .is_none_or(|s| s.model != model_name || s.anim != clip_name);
    if fresh {
        let mut player = Player::new(model.bones.len());
        if !clip_name.is_empty()
            && let Some(bytes) = read_resource(
                &install.fs,
                &install.res,
                &Resource::KeyframeAnim(clip_name),
            )
            && let Ok(parsed) = vtm_formats::nad::parse(&bytes)
        {
            let clip = Arc::new(Clip::new(clip_name, parsed.nad));
            player.start(
                LayerId::Base,
                clip,
                SKY_SPEED,
                ClipOptions::NONE,
                &mut NoRand,
            );
        }
        state.sky = Some(SkyAnim {
            model: model_name.to_vec(),
            anim: clip_name.to_vec(),
            player,
        });
    }
    Some(model)
}

/// The sky model and animation of the world's current location scene (the level scene without one; `world`
/// rev 21 §11 "Which sky").
pub(crate) fn sky_of(world: &vtm_game::world::World) -> (&[u8], &[u8]) {
    match world.scenes[1].as_ref().or(world.scenes[0].as_ref()) {
        Some(sc) => (&sc.trailer.sky_model, &sc.trailer.sky_anim),
        None => (&world.settings.sky_model, &world.settings.sky_anim),
    }
}

/// The sky model of the scene with its animation pose, placed at the camera with the
/// identity orientation and the model's own scale; its vertices are opaque white (the sky is not lit). Called only in
/// frames in which the sky is drawn: the player advances by the frame's game time step before the pose is taken, so
/// the sky stands still while no sky window is seen.
fn sky_draws(
    install: &vtm_game::world::Install,
    run: &mut Running,
    eye: [f64; 3],
    arena: &mut FrameArena,
    sc: &mut BuildScratch,
    out: &mut Vec<GroupDraw>,
) {
    let Some(model) = ensure_sky(install, run) else {
        return;
    };
    let state = &mut run.scene;
    let frame_ms = state.frame_ms;
    let Some(sky) = state.sky.as_mut() else {
        return;
    };
    struct Ignore;
    impl vtm_game::anim::player::EventHandler for Ignore {
        fn event(&mut self, _: &mut Player, _: vtm_game::anim::player::AnimEvent) {}
    }
    sky.player.update(dt_from_ms(frame_ms), &mut Ignore);
    sc.pose.clear();
    sc.pose.extend_from_slice(sky.player.evaluate());
    let object = Affine {
        r: Affine::IDENTITY.r,
        t: eye,
    };
    bone_world_into(&model, &sc.pose, &mut sc.bone_scratch, &mut sc.bones);
    skin_transforms_into(&model, &sc.bones, &object, &mut sc.skins);
    let white = |_: usize, _: [f64; 3], _: [f64; 3]| 0xffff_ffffu32;
    sc.groups.clear();
    model_groups_into(
        &model,
        Some(&sc.skins),
        &object,
        &white,
        &[],
        1.0,
        arena,
        &mut sc.model,
        &mut sc.groups,
    );
    out.extend(
        sc.groups
            .drain(..)
            .map(|(material, polygons)| GroupDraw::new(Class::Sky, material, polygons)),
    );
}

/// The shared generator of `items` §8.1 as the particles draw from it: the live item
/// world's own state.
pub struct ItemShared<'a>(pub &'a crate::live::items::Items);

impl render::world3d::particles::SDraws for ItemShared<'_> {
    fn next_s(&mut self) -> u32 {
        self.0.draw_state()
    }

    fn next_s2(&mut self) -> u32 {
        self.0.draw_with(|x| {
            let mut q = render::world3d::particles::QuickRand { x };
            q.next_s2()
        })
    }
}

/// The C-library generator of the engine as the light styles and particles draw from it.
pub(crate) struct SimRand<'a>(pub(crate) &'a mut dyn vtm_game::sim::walk::rand::RandSource);

impl CDraws for SimRand<'_> {
    fn next_c(&mut self) -> u32 {
        self.0.next_value()
    }
}

/// The screen bounds of a sky-window polygon: projected, cut at the eye depth 0.1; `None` when nothing remains.
fn window_bounds(
    camera: &CameraFrame,
    rect: &CameraRect,
    lens: &Lens,
    poly: &[WorldVertex],
    s: &mut reuse::WindowScratch,
) -> Option<ScreenRect> {
    const CUT: f64 = 0.1;
    let eyes = &mut s.eyes;
    eyes.clear();
    eyes.extend(poly.iter().map(|v| camera.eye(v.pos)));
    let kept = &mut s.kept;
    kept.clear();
    for i in 0..eyes.len() {
        let a = eyes[i];
        let b = eyes[(i + 1) % eyes.len()];
        if a[2] >= CUT {
            kept.push(a);
        }
        if (a[2] >= CUT) != (b[2] >= CUT) {
            let t = (CUT - a[2]) / (b[2] - a[2]);
            kept.push(std::array::from_fn(|k| a[k] + t * (b[k] - a[k])));
        }
    }
    let (cx, cy) = rect.centre();
    let f = f64::from(lens.focal(rect));
    let mut r: Option<ScreenRect> = None;
    for &e in kept.iter() {
        let x = (cx + f * e[0] / e[2]) as f32;
        let y = (cy - f * e[1] / e[2]) as f32;
        let p = ScreenRect {
            x0: x,
            y0: y,
            x1: x,
            y1: y,
        };
        r = Some(r.map_or(p, |q| q.union(&p)));
    }
    r
}

/// The rectangle the sky is clipped to: the union of the sky-window bounds, each limited to its sector's
/// rectangle, limited to the view; `None` when nothing remains (the sky is not drawn).
pub fn sky_rect(
    camera: &CameraFrame,
    rect: &CameraRect,
    lens: &Lens,
    arena: &FrameArena,
    windows: &[SkyWindow],
) -> Option<CameraRect> {
    sky_rect_in(
        camera,
        rect,
        lens,
        windows
            .iter()
            .map(|w| (arena.polygon(w.polygon, 0), w.sector_rect)),
        &mut reuse::WindowScratch::default(),
    )
}

/// [`sky_rect`] of the windows given as (polygon, sector rectangle), with the working lists of `s`.
fn sky_rect_in<'a>(
    camera: &CameraFrame,
    rect: &CameraRect,
    lens: &Lens,
    windows: impl Iterator<Item = (&'a [WorldVertex], ScreenRect)>,
    s: &mut reuse::WindowScratch,
) -> Option<CameraRect> {
    let view = ScreenRect {
        x0: rect.x0,
        y0: rect.y0,
        x1: rect.x1,
        y1: rect.y1,
    };
    let mut union: Option<ScreenRect> = None;
    for (polygon, sector_rect) in windows {
        let Some(b) = window_bounds(camera, rect, lens, polygon, s) else {
            continue;
        };
        let Some(b) = b.intersect(&sector_rect) else {
            continue;
        };
        union = Some(union.map_or(b, |u| u.union(&b)));
    }
    let r = union?.intersect(&view)?;
    (r.x1 > r.x0 && r.y1 > r.y0).then_some(CameraRect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
    })
}

/// Group flags: never in the normal pass; no back-face test; held back
/// for the transparent batch; kept in the normal pass whatever the material and the other flags.
const GROUP_NOT_NORMAL: u32 = 0x8;
const GROUP_TRANSPARENT: u32 = 0x2000 | 0x4000;
const GROUP_KEEP_NORMAL: u32 = 0x400_0000;
const GROUP_NO_BACKFACE: u32 = 0x800_0000;
/// The flag word of a `Particle` group made by a particle emitter (`world` rev 19 §13.4: drawn in its
/// material's alternate mode); the queued effects' particle-class groups have flags 0.
const PARTICLE_EMITTER_DRAW: u32 = 1;
const BLADE_DRAW: u32 = 2;
/// Marks on the floor: drawn over what is there instead of added to it.
const MARK_DRAW: u32 = 4;

/// The head view of the status bar: the camera at (0, 17, 1.35) looking along −y (orientation (0, 0, 180)).
fn head_camera() -> CameraFrame {
    CameraFrame {
        pos: [0.0, 17.0, 1.35],
        right: [-1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
        forward: [0.0, -1.0, 0.0],
    }
}

/// The two fixed lights of the head views: point lights with falloff 0, no style.
fn head_lights() -> [LitLight; 2] {
    let l = |colour: [f32; 3], pos: [f64; 3], intensity: f64| LitLight {
        light_type: 0,
        pos,
        dir: [0.0; 3],
        colour,
        intensity,
        falloff: 0.0,
        range: 0.0,
        outer_cos: -1.0,
    };
    [
        l([255.0, 226.0, 173.0], [-35.0, 26.0, 51.0], 500.0),
        l([191.0, 226.0, 255.0], [26.0, 28.0, -28.0], 200.0),
    ]
}

/// The heads of the status-bar portrait: the party members that have a head model (modifier id 57), in
/// party order, the k-th at x = 1.1·(m − 1) − 2.2·k with the identity orientation, lit by the two head lights and no
/// ambient. An animated head is drawn in its head player's pose (`hud` §6 rev 3: the head motion set's clips and
/// their triggers). With the advancement screen open (`advanced`): the head of the player it shows, at x = 0.
fn head_draws(
    install: &vtm_game::world::Install,
    run: &mut Running,
    advanced: Option<usize>,
    arena: &mut FrameArena,
    sc: &mut BuildScratch,
    out: &mut Vec<GroupDraw>,
) {
    let shown: Vec<usize> = match advanced {
        Some(a) => vec![a],
        None => run.world.party.clone(),
    };
    // x = 1.1·(m − 1) − 2.2·k gives 0 for the one head of the advancement layout (m = 1).
    let m = shown.len();
    let names: Vec<(usize, Vec<u8>)> = shown
        .iter()
        .filter_map(|&p| {
            find(
                &run.world.things[p].modifiers,
                vtm_game::world::modifiers::id::HEAD_MODEL,
            )
            .map(|md| (p, md.name().to_vec()))
            .filter(|n| !n.1.is_empty())
        })
        .collect();
    let lights = head_lights();
    let frame_no = run.frame_no;
    for (k, (member, name)) in names.iter().enumerate() {
        // The member's animated head model (the same file, or a shape change's head, `natives actor` §7.4).
        let model = match run.heads.get(member) {
            Some(h) => Some(Rc::clone(&h.anim.model)),
            None => run.assets.model(install, name),
        };
        let Some(model) = model else {
            continue;
        };
        let object = Affine {
            r: Affine::IDENTITY.r,
            t: [1.1 * (m as f64 - 1.0) - 2.2 * k as f64, 0.0, 0.0],
        };
        // `natives actor` rev 10 §10: the head variant of the armour is drawn in place of the head model,
        // with the head's motions and lip shapes (posed by the head's pose; a variant whose bones the pose does not
        // cover keeps the head's own meshes). Rev 11: the head views are the only drawing of the head model
        // and its variant (never in the world).
        let variant = run
            .scene
            .script_things
            .get(member)
            .and_then(|s| s.head_variant.clone())
            .and_then(|v| run.assets.model(install, &v));
        // `hud` §6 rev 3: an animated head is drawn in its head player's pose.
        let posed = run.heads.get_mut(member).map(|h| {
            let pose = h.anim.player.ensure_pose(frame_no).to_vec();
            let world_b = bone_world(&h.anim.model, &pose);
            (skin_transforms(&h.anim.model, &world_b, &object), world_b)
        });
        // §6.2 (m8-christof): the variant is skinned on the head's bone world transforms.
        let (model, skins) = match (variant, posed) {
            (Some(v), Some((_, world_b))) if v.bones.len() <= world_b.len() => {
                let sk = part_skin_transforms(&v, &world_b, &object);
                (v, sk)
            }
            (_, posed) => (model, posed.map(|(sk, _)| sk)),
        };
        let colour = |_: usize, p: [f64; 3], n: [f64; 3]| {
            colour_word(light_vertex(&lights, p, n, [0.0; 3]), 255.0)
        };
        sc.groups.clear();
        model_groups_into(
            &model,
            skins.as_deref(),
            &object,
            &colour,
            &[],
            1.0,
            arena,
            &mut sc.model,
            &mut sc.groups,
        );
        out.extend(
            sc.groups
                .drain(..)
                .map(|(material, polygons)| GroupDraw::new(Class::PanelModel, material, polygons)),
        );
    }
}

/// Render one of the installation's status-bar heads using the same
/// camera, model pose, two lights and lens as character advancement.
/// Gate companions aren't registered in the legacy party array.
pub(crate) fn party_head(
    model: &Nod,
    pose: Option<&[vtm_game::anim::pose::BonePose]>,
    real_ms: u64,
) -> MenuView {
    let object = Affine::IDENTITY;
    let lights = head_lights();
    let skins = pose.map(|p| skin_transforms(model, &bone_world(model, p), &object));
    let colour = |_: usize, p: [f64; 3], n: [f64; 3]| {
        colour_word(light_vertex(&lights, p, n, [0.; 3]), 255.)
    };
    let mut arena = FrameArena::new();
    let mut groups = Vec::new();
    model_groups_into(
        model,
        skins.as_deref(),
        &object,
        &colour,
        &[],
        1.,
        &mut arena,
        &mut ModelScratch::default(),
        &mut groups,
    );
    let groups = groups
        .into_iter()
        .map(|(material, polygons)| GroupDraw::new(Class::PanelModel, material, polygons))
        .collect();
    let arena_built = arena.mark();
    MenuView {
        clear: render::device::Argb::new(255, 24, 27, 34),
        groups,
        arena,
        arena_built,
        camera: head_camera(),
        lens: ADVANCEMENT_LENS,
        rect: CHARACTER_VIEW_RECT,
        real_ms,
    }
}

/// The character view of the multiplayer character screens: the loaded character's
/// model, posed, under its own camera and lights, drawn in the rectangle x 46 … 301, y 43 … 280 of the virtual
/// screen over the character screen's art and under the layouts drawn after it (O `mp_screens_640x480`: a message
/// box covers the model; the presenter draws the UI in two parts around the view). The view is cleared like the head
/// views. Built by the menus each frame the view is shown
/// ([`character_view`]), drawn by [`World3d::render_menu_view`].
pub struct MenuView {
    pub clear: render::device::Argb,
    /// The model's groups (class `PanelModel`), their polygons in [`MenuView::arena`].
    pub groups: Vec<GroupDraw>,
    pub arena: FrameArena,
    /// The arena as the build left it.
    pub arena_built: ArenaMark,
    pub camera: CameraFrame,
    pub lens: Lens,
    /// The rectangle in 640 × 480 units: x0, y0, x1, y1 (top-left origin).
    pub rect: [f32; 4],
    /// The real time of the build (a material loaded for it starts its animations then).
    pub real_ms: u64,
}

/// The shared slot through which the menus hand the presenter the character view of the frame (`None`: no view).
pub type SharedMenuView = Rc<RefCell<Option<MenuView>>>;

/// A new, empty character-view slot.
pub fn shared_menu_view() -> SharedMenuView {
    Rc::new(RefCell::new(None))
}

/// The rectangle of the character view (`mp screens` §4.3: x 46 … 301, y 43 … 280, the create layout's
/// `pos=46,199 size=256,238`).
pub const CHARACTER_VIEW_RECT: [f32; 4] = [46.0, 43.0, 302.0, 281.0];

/// The lens of the character view (`mp screens` rev 4 §4.3 view item 2: the status-bar head view's φ 30, n 5,
/// f 1,000).
const CHARACTER_VIEW_LENS: Lens = Lens {
    fov_deg: 30.0,
    near: 5.0,
    far: 1_000.0,
};

/// The character view's eye E and the point T it is aimed at.
const CHARACTER_VIEW_EYE: [f32; 3] = [0.0, 280.0, 100.0];
const CHARACTER_VIEW_TARGET: [f32; 3] = [0.0, 0.0, 64.0];

/// The character view's camera: forward f = (T − E) / |T − E|, right r = f × (0, 0, 1)
/// normalised, up u = r × f normalised, each in single precision (f = (0, −0.991836, −0.127522), r = (−1, 0, 0),
/// u = (0, −0.127522, 0.991836)).
pub fn character_view_camera() -> CameraFrame {
    let norm = |v: [f32; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        v.map(|x| x / l)
    };
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let (e, t) = (CHARACTER_VIEW_EYE, CHARACTER_VIEW_TARGET);
    let f = norm([t[0] - e[0], t[1] - e[1], t[2] - e[2]]);
    let r = norm(cross(f, [0.0, 0.0, 1.0]));
    let u = norm(cross(r, f));
    CameraFrame {
        pos: e.map(f64::from),
        right: r.map(f64::from),
        up: u.map(f64::from),
        forward: f.map(f64::from),
    }
}

/// The character view's two lights: point lights of type 0, no light style, falloff 0, fixed in
/// the view's space: (255, 226, 173) at (−50, 50, 100) with intensity 500 and (191, 226, 255) at (50, 50, 0) with
/// intensity 300 (their reach plays no part).
fn character_view_lights() -> [LitLight; 2] {
    let l = |colour: [f32; 3], pos: [f64; 3], intensity: f64, range: f64| LitLight {
        light_type: 0,
        pos,
        dir: [0.0; 3],
        colour,
        intensity,
        falloff: 0.0,
        range,
        outer_cos: -1.0,
    };
    [
        l([255.0, 226.0, 173.0], [-50.0, 50.0, 100.0], 500.0, 500.0),
        l([191.0, 226.0, 255.0], [50.0, 50.0, 0.0], 300.0, 300.0),
    ]
}

/// The lamps before a figure that is shown by itself.
#[derive(Clone, Copy)]
pub(crate) enum Lamps {
    /// The two of the character view.
    Menu,
    /// The same two before this face. Whoever stoops or sits would turn a dark face to the lamps of the menu.
    Face([f64; 3]),
    /// Further away, with some light of the room, for a look at the whole body.
    Body,
}

/// The middle of the face of somebody upright, for whom the lamps of the character view stand right.
const UPRIGHT: [f64; 3] = [2., 8., 109.];

impl Lamps {
    fn lit(self) -> ([LitLight; 2], [f64; 3]) {
        let mut lights = character_view_lights();
        match self {
            Self::Menu => (lights, [0.; 3]),
            Self::Face(at) => {
                for l in &mut lights {
                    for (i, v) in l.pos.iter_mut().enumerate() {
                        *v += at[i] - UPRIGHT[i];
                    }
                }
                (lights, [0.; 3])
            }
            // The key and the fill stay outside even a crouched war ghoul's head.
            Self::Body => {
                lights[0].pos = [-115., 215., 224.];
                lights[0].intensity = 350.;
                lights[1].pos = [126., 163., 50.];
                lights[1].intensity = 175.;
                (lights, [62., 64., 73.])
            }
        }
    }
}

/// The character view of `model`: the body model at the origin of
/// the view's space under the orientation `turn` (rows; no translation, no scale), in `pose` (its rest pose without
/// one), at full detail (the camera's full-detail mark, `world` §8.1: d = 1), lit by the view's two lights
/// in the lighting space of §9.2 with no ambient (the model's own, none for these characters), seen by the view's
/// camera with its lens in the rectangle of [`CHARACTER_VIEW_RECT`].
pub fn character_view(
    model: &Nod,
    pose: Option<&[vtm_game::anim::pose::BonePose]>,
    turn: &[[f32; 3]; 3],
    real_ms: u64,
) -> MenuView {
    equipped_view(model, pose, turn, real_ms, None, &[], Lamps::Menu)
}

/// Draw the same armour, shield and weapon variants as a world actor on its
/// existing skeleton. The stock character menu uses just the base meshes.
pub(crate) fn equipped_view(
    model: &Nod,
    pose: Option<&[vtm_game::anim::pose::BonePose]>,
    turn: &[[f32; 3]; 3],
    real_ms: u64,
    variant: Option<&Nod>,
    parts: &[Rc<Nod>],
    lamps: Lamps,
) -> MenuView {
    let object = Affine {
        r: turn.map(|row| row.map(f64::from)),
        t: [0.0; 3],
    };
    let (lights, ambient) = lamps.lit();
    let colour = |_: usize, p: [f64; 3], n: [f64; 3]| {
        colour_word(light_vertex(&lights, p, n, ambient), 255.0)
    };
    let bones = pose.map(|p| bone_world(model, p));
    let (body, skins) = match (&bones, variant) {
        (Some(bones), Some(v)) if v.bones.len() <= bones.len() => {
            (v, part_skin_transforms(v, bones, &object))
        }
        (Some(bones), _) => (model, Some(skin_transforms(model, bones, &object))),
        _ => (model, None),
    };
    let mut arena = FrameArena::new();
    let mut groups = Vec::new();
    model_groups_into(
        body,
        skins.as_deref(),
        &object,
        &colour,
        &[],
        1.0,
        &mut arena,
        &mut ModelScratch::default(),
        &mut groups,
    );
    if let Some(bones) = bones.as_deref() {
        for part in parts {
            if let Some(sk) = part_skin_transforms(part, bones, &object) {
                model_groups_into(
                    part,
                    Some(&sk),
                    &object,
                    &colour,
                    &[],
                    1.,
                    &mut arena,
                    &mut ModelScratch::default(),
                    &mut groups,
                );
            }
        }
    }
    let groups = groups
        .into_iter()
        .map(|(material, polygons)| GroupDraw::new(Class::PanelModel, material, polygons))
        .collect();
    let arena_built = arena.mark();
    MenuView {
        clear: PANEL_CLEAR,
        groups,
        arena,
        arena_built,
        camera: character_view_camera(),
        lens: CHARACTER_VIEW_LENS,
        rect: CHARACTER_VIEW_RECT,
        real_ms,
    }
}

/// The flat picture of one head: the image named after the member's head model file
/// (template id 57) without its directory and extension (`ui/materials/<name>.tga`, found on the texture path), an
/// 80 × 80 square (640 × 480 units) centred at `centre` with its bottom edge at `bottom`, drawn white or, for a dead
/// member, grey 96.
#[derive(Clone, Debug, PartialEq)]
pub struct FlatHead {
    pub picture: Vec<u8>,
    pub centre: f32,
    pub bottom: f32,
    pub dead: bool,
}

/// The side of a flat head picture in 640 × 480 units.
const FLAT_HEAD_SIDE: f32 = 80.0;
/// The grey of a dead member's flat picture (§3.4: (96, 96, 96) at full alpha).
const FLAT_HEAD_DEAD_GREY: u8 = 96;

/// The texture-path request of a flat head picture: a portrait bitmap, 1-bit alpha with
/// mip levels; the UI states sample level 0 only.
fn flat_head_image(picture: &[u8]) -> ImageRef {
    ImageRef {
        name: picture.to_vec(),
        format: tga::PixelFormat::Argb1555,
        nomip: false,
    }
}

/// The centre x and bottom y (640 × 480 units) of the k-th of m flat head pictures: status bar
/// 320 − 40 (m − 1) + 80 k and 478; advancement screen 112 and 448.
fn flat_head_place(advancement: bool, m: usize, k: usize) -> (f32, f32) {
    if advancement {
        (112.0, 448.0)
    } else {
        (320.0 - 40.0 * (m as f32 - 1.0) + 80.0 * k as f32, 478.0)
    }
}

/// The flat pictures of the head views: on the status bar the k-th party member (k counting every
/// member, also one that shows nothing) centred at x = 320 − 40 (m − 1) + 80 k with the bottom at y = 478; on the
/// advancement screen the advanced character centred at 112 with the bottom at 448. A member without a head model
/// shows nothing (one without the image too, at the drawing).
fn flat_heads(
    install: &vtm_game::world::Install,
    run: &Running,
    advanced: Option<usize>,
) -> Vec<FlatHead> {
    let dead = install.codex.actor_flag("DEAD");
    let shown: Vec<usize> = match advanced {
        Some(a) => vec![a],
        None => run.world.party.clone(),
    };
    let mut out = Vec::new();
    for (k, &p) in shown.iter().enumerate() {
        let t = &run.world.things[p];
        let Some(name) = find(&t.modifiers, vtm_game::world::modifiers::id::HEAD_MODEL)
            .map(|md| md.name().to_vec())
            .filter(|n| !n.is_empty())
        else {
            continue;
        };
        let file = name
            .rsplit(|&b| b == b'/' || b == b'\\')
            .next()
            .unwrap_or(&name);
        let picture = match file.iter().rposition(|&b| b == b'.') {
            Some(i) => file[..i].to_vec(),
            None => file.to_vec(),
        };
        let (centre, bottom) = flat_head_place(advanced.is_some(), shown.len(), k);
        out.push(FlatHead {
            picture,
            centre,
            bottom,
            dead: t.actor_flags & dead != 0,
        });
    }
    out
}

/// What the frame's world drawing decided, for the surface search of a thing's shadow (`world` rev 33
/// §13.1 "Surfaces", Q2022 / V78): the level, its portals, the location's world groups (their polygons in `arena`),
/// the visible sectors with the walk that narrows them, and the view whose clip volume the drawing tests.
struct DrawnWorld<'a> {
    level: &'a nil::Level,
    sectors: &'a [vtm_game::world::sectors::Sector],
    location: &'a location::LocationWorld,
    arena: &'a FrameArena,
    visible: &'a [usize],
    walk: &'a ViewWalk,
    view: &'a render::world3d::scene::WorldView,
    eye: [f64; 3],
}

impl DrawnWorld<'_> {
    /// Whether polygon `i` of world group `g` of sector `s` is one this frame's world drawing draws (§5.2, as
    /// [`world_groups`] and the draw stage decide it): the sector visible, the group a world group with a material,
    /// the eye on the front side of the polygon's plane (unless the group has no back-face test), and its corners not
    /// all outside one plane of the view's clip volume narrowed to the sector's visible rectangle.
    fn draws(
        &self,
        s: usize,
        g: &location::StaticGroup,
        i: usize,
        corners: &mut Vec<[f64; 4]>,
    ) -> bool {
        if g.kind != location::GroupKind::World
            || g.material.is_none()
            || !self.visible.contains(&s)
        {
            return false;
        }
        if g.facing
            .get(i)
            .copied()
            .flatten()
            .is_some_and(|(n, d)| dot(n, self.eye) <= d)
        {
            return false;
        }
        let Some(poly) = self.arena.get(g.polygons, i) else {
            return false;
        };
        let clip = self
            .walk
            .rect_of(s)
            .and_then(|r| narrowing(&r, &self.view.rect));
        !render::world3d::scene::polygon_culled_with(self.view, clip, poly, corners)
    }
}

/// The outline test of a shadow's surface search: the point `p`
/// itself, in the two coordinates `movement` §9.3 keeps for a polygon of normal `n`, lies inside the outline
/// `corners` or within `r` of it: an edge whose cross product with `p` is negative still accepts it when that cross
/// product, with the edge vector normalised to unit length in the two coordinates, is at least −r.
fn outline_within(p: [f64; 3], corners: &[[f64; 3]], n: [f64; 3], r: f64) -> bool {
    let (u, v) = vtm_game::sim::path::level::projection_axes(n);
    let m = corners.len();
    if m < 3 {
        return false;
    }
    (0..m).all(|k| {
        let a = corners[k];
        let b = corners[(k + 1) % m];
        let (eu, ev) = (b[u] - a[u], b[v] - a[v]);
        let cross = (p[u] - a[u]) * ev - (p[v] - a[v]) * eu;
        if cross >= 0.0 {
            return true;
        }
        let e = (eu * eu + ev * ev).sqrt();
        e > 0.0 && cross / e >= -r
    })
}

/// The surface search of a thing's blob or silhouette shadow (`world` rev 33 §13.1 "Surfaces" items 1, 2,
/// 4 and 5; Q2022, V78), from the thing's sector `start` with P = `p` (4 units above the thing) and the reach `r`:
/// the sectors reached through portals (a portal of a reached sector leads to its target when the target is drawn in
/// this frame, not reached yet, and 0 ≤ (P − P0)·m < r), depth first in the file's portal order, each sector's own
/// polygons first; a polygon is taken when this frame's world drawing drew it, P lies on its front side within the
/// reach (0 ≤ s ≤ r) and P passes the outline test. The facing test (item 3) needs the light and is made by the
/// caller. The polygons are appended to `out` in search order; `work` holds the working lists.
fn shadow_surfaces(
    world: &DrawnWorld<'_>,
    start: usize,
    p: [f64; 3],
    r: f64,
    work: &mut SurfaceSearch,
    out: &mut Receivers,
) {
    work.reached.clear();
    work.reached.resize(world.sectors.len(), false);
    if start < work.reached.len() {
        shadow_sector(world, start, p, r, work, out);
    }
}

/// [`shadow_surfaces`] of sector `s` and the sectors reached from it.
fn shadow_sector(
    world: &DrawnWorld<'_>,
    s: usize,
    p: [f64; 3],
    r: f64,
    work: &mut SurfaceSearch,
    out: &mut Receivers,
) {
    work.reached[s] = true;
    if let (Some(sec), Some(groups)) = (world.level.sectors.get(s), world.location.sectors.get(s)) {
        for g in groups {
            for (i, &surface) in g.surfaces.iter().enumerate() {
                let Some(pl) = sec
                    .surfaces
                    .get(surface)
                    .and_then(|sf| sec.planes.get(usize::from(sf.plane)))
                else {
                    continue;
                };
                let (n, d0) = (f64v(pl.normal), f64::from(pl.d));
                let side = dot(n, p) - d0;
                if !(0.0..=r).contains(&side) {
                    continue;
                }
                let Some(poly) = world.arena.get(g.polygons, i) else {
                    continue;
                };
                let first = out.corners.len();
                out.corners.extend(poly.iter().map(|q| q.pos));
                if !outline_within(p, &out.corners[first..], n, r)
                    || !world.draws(s, g, i, &mut work.corners)
                {
                    out.corners.truncate(first);
                    continue;
                }
                out.list.push(Receiver {
                    first: first as u32,
                    end: out.corners.len() as u32,
                    normal: n,
                    d: d0,
                });
            }
        }
    }
    let Some(links) = world.sectors.get(s).map(|x| &x.links) else {
        return;
    };
    for l in links {
        let t = l.target;
        if t >= work.reached.len() || work.reached[t] || !world.visible.contains(&t) {
            continue;
        }
        let along = dot(sub(p, f64v(l.corners[0])), f64v(l.normal));
        if (0.0..r).contains(&along) {
            shadow_sector(world, t, p, r, work, out);
        }
    }
}

/// The shadows of one thing: for its shadow lights (the chosen lights strongest first, or the stand-in
/// light) up to `maxThingShadows` shadows with a fade of at least 2, the silhouette or blob quad projected onto the
/// receiving polygons; the silhouette image drawn on the CPU from the thing's placed model (performance phase 2a: kept
/// per thing and light point in the build's [`reuse::ShadowCache`] while its projected triangles do not change).
#[allow(clippy::too_many_arguments)]
fn thing_shadows(
    thing: usize,
    receivers: &Receivers,
    kind: render::world3d::shadow::Kind,
    settings: &render::world3d::shadow::Settings,
    pos: [f64; 3],
    radius: f64,
    h: f64,
    lights: &[LitLight],
    model_tris: &[[[f64; 3]; 3]],
    arena: &mut FrameArena,
    ss: &mut reuse::ShadowScratch,
    pool: &mut GroupPool,
    out: &mut Vec<GroupDraw>,
) -> bool {
    use render::world3d::shadow::{
        Kind, MAX_SURFACES, MIN_FADE, ShadowLight, fade, grey, light_point, project_onto_in, quad,
        stand_in,
    };
    let candidates = &mut ss.candidates;
    candidates.clear();
    candidates.extend(lights.iter().map(|l| ShadowLight {
        light_type: u32::try_from(l.light_type).unwrap_or(0),
        pos: l.pos,
        dir: l.dir,
        // The range of the fade: a dynamic light's reach, a sector light's range.
        reach: l.range,
    }));
    if candidates.is_empty() {
        candidates.push(stand_in(pos));
    }
    let first_out = out.len();
    let mut cast_sum = 0.0;
    // `startup loop` rev 16 §5.7: a shadow cast (fade at least 2) that reaches its surface search; rev 19:
    // also one whose search takes no polygon (the reset belongs to the cast, not to the fans).
    let mut cast = false;
    for &light in candidates.iter() {
        if out.len() - first_out >= settings.max_shadows as usize {
            break;
        }
        let p = light_point(&light, pos, h);
        let to = sub(pos, p);
        let dist = len(to);
        if dist <= 0.0 {
            continue;
        }
        let d = to.map(|c| c / dist);
        let f = fade(&light, dist, radius, cast_sum);
        if f < MIN_FADE {
            continue;
        }
        cast_sum += f;
        let Some((corners, a, c)) = quad(kind, p, d, radius, h, f) else {
            continue;
        };
        cast = true;
        let mark = arena.mark();
        // §13.1 "Surfaces" rev 33 item 3: of the polygons the search took (`receivers`, in its order), those that
        // face the light (n·v ≤ 0, v from the light point to the thing), up to 2,048.
        for r in receivers
            .list
            .iter()
            .filter(|r| dot(to, r.normal) <= 0.0)
            .take(MAX_SURFACES)
        {
            if let Some(piece) = project_onto_in(
                &corners,
                d,
                r.normal,
                r.d,
                receivers.corners_of(r),
                &mut ss.clip,
            ) {
                arena.push_polygon(piece.iter().map(|q| WorldVertex {
                    pos: q.pos,
                    diffuse: grey(q.fade),
                    uv: [q.uv, [0.0, 0.0]],
                }));
            }
        }
        let polygons = arena.since(mark);
        if polygons.is_empty() {
            continue;
        }
        let mut g = pool.group(Class::Shadow, None, polygons);
        match kind {
            Kind::Silhouette => {
                // The image: the quad's rectangle (a from −w/2 to w/2, c from h′ − ρ at the top to −ρ at the
                // bottom) filled by a parallel projection of the model along d.
                let w = 4.0 * radius;
                let (c_top, c_bottom) = (1.5 * h - radius, -radius);
                if w <= 0.0 {
                    arena.truncate(mark);
                    continue;
                }
                let side = render::world3d::shadow::IMAGE_SIDE as f64;
                let to_img = |q: [f64; 3]| {
                    let r = sub(q, p);
                    [
                        (dot(a, r) + w / 2.0) / w * side,
                        (c_top - dot(c, r)) / (c_top - c_bottom) * side,
                    ]
                };
                ss.image_tris.clear();
                ss.image_tris.extend(
                    model_tris
                        .iter()
                        .map(|t| [to_img(t[0]), to_img(t[1]), to_img(t[2])]),
                );
                g.image = Some(ss.cache.image(thing, p, &mut ss.image_tris, pool));
            }
            Kind::Blob => g.material = Some(mat_name(b"silshadow")),
            Kind::Drop => g.material = Some(mat_name(b"shadowblob")),
        }
        out.push(g);
    }
    cast
}

thread_local! {
    /// Heights of the first images of materials, by lower-case material name.
    static IMAGE_HEIGHTS: RefCell<HashMap<Vec<u8>, f32>> = RefCell::new(HashMap::new());
}

/// The height in texels of the first image of a material, read from the
/// image's TGA header; 1 when the material or its image cannot be read.
fn first_image_height(install: &vtm_game::world::Install, material: &[u8]) -> f32 {
    let key = material.to_ascii_lowercase();
    if let Some(h) = IMAGE_HEIGHTS.with(|c| c.borrow().get(&key).copied()) {
        return h;
    }
    let (fs, res) = (&install.fs, &install.res);
    let mut scripts = |script: &[u8]| -> Option<Vec<Vec<u8>>> {
        let mut o = res.open_resource(fs, &Resource::Material(script))?;
        Some(read_lines(&mut o.stream))
    };
    let mut images = LookupImages::new(fs, res, TextureMode::Bits16);
    let mut cache = MaterialCache::default();
    let h = cache
        .get_or_resolve(material, &mut scripts, &mut images)
        .and_then(|r| {
            let m = &r.material;
            let first = m
                .base
                .clone()
                .or_else(|| match m.layers.first().map(|l| &l.source) {
                    Some(LayerSource::Image(i)) => Some(i.clone()),
                    _ => None,
                })?;
            let mut o = res.open_resource(fs, &Resource::Texture(&first.name))?;
            let bytes = read_all(&mut o.stream);
            let h = u16::from_le_bytes([*bytes.get(14)?, *bytes.get(15)?]);
            (h > 0).then_some(f32::from(h))
        })
        .unwrap_or(1.0);
    IMAGE_HEIGHTS.with(|c| c.borrow_mut().insert(key, h));
    h
}

/// The inline mesh of a scene thing as a single-bone model (§8.3: drawn like a single-bone model with the object
/// transform; region volumes are not drawn), cached per thing.
fn inline_mesh(
    install: &vtm_game::world::Install,
    run: &mut Running,
    ti: usize,
) -> Option<Rc<Nod>> {
    if let Some(m) = run.scene.meshes.get(&ti) {
        return m.clone();
    }
    let t = &run.world.things[ti];
    let m = if t.is_region(&install.codex) {
        None
    } else {
        crate::game::scene_record(&run.world, t)
            .and_then(|r| r.mesh.as_ref())
            .map(|m| Rc::new(mesh_model(m)))
    };
    run.scene.meshes.insert(ti, m.clone());
    m
}

/// An inline mesh as a model of one bone at the origin: its materials, vertices (bone 0, weight 1),
/// faces and groups.
pub(crate) fn mesh_model(m: &vtm_formats::world::nsd::Mesh) -> Nod {
    Nod {
        version: 0,
        materials: m.textures.clone(),
        flags: m.flags,
        bounds: m.bounds,
        bones: vec![vtm_formats::nod::Bone {
            rest_translation: [0.0; 3],
            inverse_rest: vtm_formats::nod::IDENTITY,
            next_sibling: -1,
            first_child: -1,
            parent: -1,
        }],
        mesh_names: Vec::new(),
        vertices: m
            .vertices
            .iter()
            .map(|v| vtm_formats::nod::Vertex {
                position: v.position,
                normal: v.normal,
                uv: v.uv,
                weight: 1.0,
                bone: 0,
            })
            .collect(),
        lod: None,
        faces: m.faces.clone(),
        groups: m
            .groups
            .iter()
            .map(|g| vtm_formats::nod::Group {
                material: g.texture,
                faces: g.face_count,
                vertices: g.vertex_count,
                min_vertices: 0,
                word: 0,
                bone: 0,
                mesh: 0,
            })
            .collect(),
    }
}

pub(crate) fn action_weapon(run: &crate::game::Running, ti: usize) -> Option<Option<&'static str>> {
    if let Some((clip, weapon)) = run.scene.action_gear.get(&ti)
        && let Some(l) = run.anims[ti]
            .as_ref()
            .and_then(|a| a.player.layer(LayerId::Action))
        && !l.finished
        && l.clip.name == *clip
    {
        return Some(*weapon);
    }
    None
}

/// The wielded weapon model of thing `ti` wielding weapon template `weapon`: the weapon's id-51
/// name + `_` + the thing's skeleton number (id 118), cached per (weapon, skeleton).
pub(crate) fn wield_model_name(
    install: &vtm_game::world::Install,
    run: &mut Running,
    ti: usize,
    weapon: &str,
) -> Option<MatName> {
    wield_model_of(
        install,
        &run.world.things[ti].modifiers,
        &mut run.scene.wield_models,
        weapon,
    )
}

/// The wielded weapon model name already worked out for `weapon` and `skeleton` ([`wield_model_name`]); `None` when
/// it has not been asked for yet.
pub(crate) fn known_wield_model<'a>(
    models: &'a HashMap<String, Vec<(i32, Option<MatName>)>>,
    weapon: &str,
    skeleton: i32,
) -> Option<&'a Option<MatName>> {
    models
        .get(weapon)
        .and_then(|v| v.iter().find(|e| e.0 == skeleton))
        .map(|e| &e.1)
}

/// [`wield_model_name`] of a thing with `modifiers`, the names kept in `models`.
fn wield_model_of(
    install: &vtm_game::world::Install,
    modifiers: &[vtm_game::world::modifiers::Mod],
    models: &mut HashMap<String, Vec<(i32, Option<MatName>)>>,
    weapon: &str,
) -> Option<MatName> {
    use vtm_game::world::modifiers::{Mod, collect_template, id};
    let skeleton = find(modifiers, id::SKELETON).map(Mod::int)?;
    if let Some(n) = known_wield_model(models, weapon, skeleton) {
        return n.clone();
    }
    let name = collect_template(weapon.as_bytes(), &install.tables.templates)
        .ok()
        .and_then(|m| find(&m, id::WIELD_MODEL).map(|m| m.name().to_vec()))
        .filter(|n| !n.is_empty())
        .map(|base| {
            let mut n = vtm_formats::archive::ext::strip(&base);
            n.extend_from_slice(format!("_{skeleton}").as_bytes());
            mat_name(&n)
        });
    models
        .entry(weapon.to_owned())
        .or_default()
        .push((skeleton, name.clone()));
    name
}

/// The render configuration the scene pass follows beyond the lights (`world` §13.1 "Shadow settings",
/// §13.3 `maxDecals`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effects {
    pub shadow: render::world3d::shadow::Settings,
    /// The level-of-detail settings of the render configuration.
    pub lod: render::world3d::lod::Settings,
    pub max_decals: u32,
    /// The thing index of the player the advancement screen shows while it is open: the head
    /// view takes the advancement layout with that player's head.
    pub advanced: Option<usize>,
    /// The options box "3d ui heads" is on (`detailFlags` bit 512 clear): the head views draw the head models.
    pub heads_3d: bool,
    /// The fast path draws the frame: the shadow silhouettes are left to the
    /// GPU (their triangle lists, [`reuse::ShadowImage::gpu`]) instead of drawn on the CPU. Off (the exact path) as
    /// before.
    pub gpu_silhouettes: bool,
    /// The world camera's full-detail mark: while it is set every model
    /// the world camera draws is at full detail (d = 1, clamped, the reference depth kept).
    pub full_detail: bool,
    /// The ray-tracing step the frame is drawn with (engine extension, `raytracing` §7): from Shadows on
    /// the silhouette shadows are traced instead of projected, at Ultra the reflective groups mirror the room.
    /// Off (the exact path, test mode) as before.
    pub ray_tracing: render::device::RayTracing,
}

impl Default for Effects {
    fn default() -> Self {
        Effects {
            shadow: render::world3d::shadow::Settings::default(),
            lod: render::world3d::lod::Settings::default(),
            max_decals: 500,
            advanced: None,
            heads_3d: true,
            gpu_silhouettes: false,
            full_detail: false,
            ray_tracing: render::device::RayTracing::OFF,
        }
    }
}

/// The level polygon of a surface: its corners (`None` when a vertex index is out of range).
fn surface_polygon(sec: &nil::Sector, surface: usize) -> Option<Vec<[f64; 3]>> {
    let mut sv = 0usize;
    for (i, sf) in sec.surfaces.iter().enumerate() {
        let n = usize::from(sf.vertex_count);
        if i == surface {
            return sec
                .surface_vertices
                .get(sv..sv + n)?
                .iter()
                .map(|v| sec.vertices.get(usize::from(v.vertex)).map(|p| f64v(*p)))
                .collect();
        }
        sv += n;
    }
    None
}

/// The drop shadow of a thing: the sphere query of radius r = 1.25ρ about the point P
/// 4 units above the thing, from its sector, drawn sectors only; on every result polygon the square of half side
/// √(r² − t²) about P's foot point, clipped, raised 0.3, white, material `shadowblob`, one fan per piece in the
/// query's order. ρ = 0 gives no piece.
fn drop_shadow(
    level: &nil::Level,
    pos: [f64; 3],
    radius: f64,
    sector: usize,
    visible: &[usize],
    arena: &mut FrameArena,
) -> Vec<GroupDraw> {
    let r = 1.25 * radius;
    if r <= 0.0 {
        return Vec::new();
    }
    let p = [pos[0], pos[1], pos[2] + 4.0];
    let drawn = |s: usize| visible.contains(&s);
    let mut out = Vec::new();
    for hit in render::world3d::sphere::query(level, p, r, sector, Some(&drawn)) {
        let Some(poly) = level
            .sectors
            .get(hit.sector)
            .and_then(|sec| surface_polygon(sec, hit.surface))
        else {
            continue;
        };
        let Some(piece) =
            render::world3d::shadow::drop_piece(r, hit.s, hit.foot, hit.normal, &poly)
        else {
            continue;
        };
        let mark = arena.mark();
        arena.push_polygon(piece.into_iter().map(|v| WorldVertex {
            pos: v.pos,
            diffuse: v.diffuse,
            uv: [v.uv, [0.0, 0.0]],
        }));
        out.push(GroupDraw::new(
            Class::Shadow,
            Some(mat_name(DROP_SHADOW_MATERIAL)),
            arena.since(mark),
        ));
    }
    out
}

/// The image of the drop shadow.
const DROP_SHADOW_MATERIAL: &[u8] = b"shadowblob";

/// The lists of a previous frame that the next build reuses (cleared, their capacity kept; performance phases 1b and
/// 1c).
#[derive(Default)]
struct KeptLists {
    arena: FrameArena,
    location_world: location::LocationWorld,
    draws: Vec<GroupDraw>,
    heads: Vec<GroupDraw>,
    sky_windows: Vec<SkyWindow>,
    walks: Vec<ViewWalk>,
    dynamic_lights: Vec<DynamicLight>,
    marks: Vec<MarkDraw>,
}

impl KeptLists {
    fn of(prev: Option<SceneFrame>) -> KeptLists {
        let Some(f) = prev else {
            return KeptLists::default();
        };
        let mut k = KeptLists {
            arena: f.arena,
            location_world: f.location_world,
            draws: f.draws,
            heads: f.heads,
            sky_windows: f.sky_windows,
            walks: f.walks,
            dynamic_lights: f.dynamic_lights,
            marks: f.marks,
        };
        // The location part stays (performance phase 2b); the build checks that it is this location's.
        k.arena.truncate(k.location_world.mark);
        k.heads.clear();
        k.dynamic_lights.clear();
        k.marks.clear();
        k
    }
}

/// Builds the frame's scene from the running location. `prev` is the previous frame: its lists (the polygon arena
/// among them) are cleared and reused for the new frame's, so they keep their capacity.
#[allow(clippy::too_many_arguments)]
pub fn build_frame(
    install: &vtm_game::world::Install,
    run: &mut Running,
    width: u32,
    height: u32,
    view: View,
    max_lights: usize,
    location: u64,
    shared: &mut dyn render::world3d::particles::SDraws,
    effects: &Effects,
    prev: Option<SceneFrame>,
) -> SceneFrame {
    let kept = KeptLists::of(prev);
    let mut sc = std::mem::take(&mut run.scene.build);
    let frame = if run.scene.world_hidden {
        covered_frame(install, run, view, location, effects, kept, &mut sc)
    } else {
        build_world_frame(
            install, run, width, height, view, max_lights, location, shared, effects, kept, &mut sc,
        )
    };
    run.scene.build = sc;
    frame
}

/// [`build_frame`] of a frame that draws the world, with the build's working lists `sc`.
#[allow(clippy::too_many_arguments)]
fn build_world_frame(
    install: &vtm_game::world::Install,
    run: &mut Running,
    width: u32,
    height: u32,
    view: View,
    max_lights: usize,
    location: u64,
    shared: &mut dyn render::world3d::particles::SDraws,
    effects: &Effects,
    kept: KeptLists,
    sc: &mut BuildScratch,
) -> SceneFrame {
    let KeptLists {
        mut arena,
        mut location_world,
        draws: mut prev_draws,
        heads: kept_heads,
        mut sky_windows,
        mut walks,
        mut dynamic_lights,
        marks: kept_marks,
    } = kept;
    sc.groups_pool.refill(&mut prev_draws);
    let mut draws = prev_draws;
    sky_windows.clear();
    // Performance phase 2b: the level's world groups and sky windows are built once per location into the front of
    // the arena ([`location`]); a frame of the same location keeps them.
    if !location_world.holds(location, &run.world.level) {
        let open = atmosphere::Place::at(&run.world).open_air();
        location_world.build(&run.world.level, location, open, &mut arena);
    }
    let cam_basis = run.camera.basis();
    let eye = run.camera.eye();
    let camera = CameraFrame {
        pos: f64v(eye),
        right: f64v(cam_basis.right),
        up: f64v(cam_basis.up),
        forward: f64v(cam_basis.forward),
    };
    let settings = &run.world.settings;
    let lens = Lens {
        fov_deg: view_fov(view, run.camera.fov()),
        near: NEAR,
        far: settings.far_clip,
    };
    let rect = world_rect(width, height, view);
    let fog = SceneFog {
        mode: settings.fog_mode,
        near: settings.fog_near,
        far: settings.fog_far,
        colour: settings.fog_colour.map(|c| c.clamp(0.0, 255.0) as u8),
    };
    // The view the draw stage clips this frame's world polygons with (`World3d::render`): the shadows' surface search
    // takes only polygons it draws.
    let cull_view = render::world3d::scene::WorldView {
        rect,
        lens,
        camera,
        fog,
        sky: None,
    };
    let hint = run
        .world
        .party
        .first()
        .and_then(|&p| run.world.things[p].sector);
    // §5.1: the sector walk from the camera's sector, for both world views; the list order is the draw order, and
    // each listed sector carries the rectangle through which it is seen. Rev 14: the camera keeps its sector from
    // frame to frame and changes it only to a sector whose hull contains the eye (`Camera::sector`); a camera that
    // has none yet (no location begun) takes the sector containing the eye.
    let start = run
        .camera
        .sector()
        .filter(|&s| s < run.world.sectors.len())
        .or_else(|| containing_sector(&run.world.sectors, eye, hint));
    let sight = tactical_sight(run);
    let scout = (sight.actor[3] > 0.).then(|| {
        let at: [f32; 3] = std::array::from_fn(|k| eye[k] + sight.actor[k]);
        (
            at,
            containing_sector(&run.world.sectors, at, hint).or(start),
        )
    });
    let portals = &mut sc.portals;
    portals.truncate(run.world.sectors.len());
    portals.resize_with(run.world.sectors.len(), Vec::new);
    for (p, s) in portals.iter_mut().zip(&run.world.sectors) {
        p.clear();
        p.extend(s.links.iter().map(|l| WalkPortal {
            target: l.target,
            corners: l.corners,
            normal: l.normal,
            enabled: l.enabled
                && !scout.is_some_and(|(o, _)| portal_blocked(o, &l.corners, &run.scene.shutters)),
        }));
    }
    // §5.1 (rev 7): one walk, for the view the frame is drawn in (the status bar's when it is open, §3.1).
    let cam = WalkCamera {
        frame: camera,
        view: rect,
        lens,
    };
    walks.truncate(1);
    if walks.is_empty() {
        walks.push(ViewWalk {
            view: rect,
            list: Vec::new(),
        });
    }
    walks[0].view = rect;
    if let Some((at, Some(cs))) = scout {
        render::world3d::sectors::tactical_walk_in(
            portals,
            cs,
            f64v(at),
            rect,
            &mut sc.walk,
            &mut walks[0].list,
        );
    } else if let Some(cs) = start {
        sector_walk_in(portals, cs, &cam, &mut sc.walk, &mut walks[0].list);
        let filmed = run.scene.filmed.rooms();
        show_people_in(portals, &cam, filmed, &mut sc.walk, &mut walks[0].list);
    } else {
        walks[0].list.clear();
    }
    let mut visible = std::mem::take(&mut sc.visible);
    visible.clear();
    visible.extend(walks[0].list.iter().map(|e| e.0));

    run.scene.visible_sectors.clone_from(&visible);

    // §14.1: the light styles advance once per world frame, before the lights and splats are gathered.
    if run.scene.styled_frame != Some(run.frame_no) {
        run.scene.styled_frame = Some(run.frame_no);
        let step = run.scene.frame_ms;
        // Developer diagnostic (`VTM_LOG_DEBUG`): the generator position of the frame's torch triple.
        log::debug!(target: "vtm::draws", "styles f={} pos={}", run.frame_no, crate::game::c_draws());
        advance_styles(step, &mut SimRand(run.sim.rand.as_mut()));
    }
    let curves = shown_curves(run.scene.gentle_flashes);
    let levels = run.scene.styles.levels_with(&curves);
    let values = run.scene.styles.values_with(&curves);

    // The things of the visible sectors (not removed).
    let mut in_view = std::mem::take(&mut sc.in_view);
    in_view.clear();
    in_view.extend((0..run.world.things.len()).filter(|&ti| {
        !run.gone.get(ti).copied().unwrap_or(false)
            && run.world.things[ti]
                .sector
                .is_some_and(|s| visible.contains(&s))
    }));

    // §9.3: the dynamic lights of the things in visible sectors, with their current intensity.
    let mut placed = std::mem::take(&mut sc.light_places);
    placed.clear();
    for &ti in &in_view {
        let t = &run.world.things[ti];
        let bones = run.anims[ti].as_ref().map(|a| a.model.bones.len());
        let script_light = run
            .scene
            .script_things
            .get(&ti)
            .and_then(|s| s.light.clone());
        let at_origin = script_light.as_ref().is_some_and(|l| l.at_origin);
        let elevation = if effects.ray_tracing.lights() {
            script_light.as_ref().map_or(0.0, |l| l.traced_elevation)
        } else {
            0.0
        };
        let light = match script_light {
            Some(l) => Some(TemplateLight {
                base: l.intensity,
                reach: l.radius,
                falloff: 0.0,
                colour: l.colour,
                style: u16::try_from(l.style.clamp(0, 31)).unwrap_or(0),
                bone: None,
                offset: [0.0; 3],
                material: l.material,
            }),
            None => template_light(&t.modifiers, bones),
        };
        // An explosion's light as its script commands left it.
        let light = match (light, run.scene.exp_lights.get(&ti)) {
            (Some(l), Some(x)) => x.apply(l, run.scene.game_ms),
            (l, _) => l,
        };
        let Some(l) = light else { continue };
        let mut pos = f64v(t.position);
        pos[2] += elevation;
        if l.bone.is_some() || l.offset != [0.0; 3] {
            // The offset turned by the bone's current orientation (the thing's without a pose).
            let mut r = object_of(t);
            if let (Some(b), Some(a)) = (l.bone, run.anims[ti].as_mut()) {
                sc.pose.clear();
                sc.pose
                    .extend_from_slice(a.player.ensure_pose(run.frame_no));
                bone_world_into(&a.model, &sc.pose, &mut sc.bone_scratch, &mut sc.bones);
                if let Some(bw) = sc.bones.get(b) {
                    r = Affine {
                        r: std::array::from_fn(|i| {
                            std::array::from_fn(|k| (0..3).map(|j| r.r[i][j] * bw.r[j][k]).sum())
                        }),
                        t: r.t,
                    };
                }
            }
            let off = sub(r.apply(f64v(l.offset)), r.t);
            pos = std::array::from_fn(|k| pos[k] + off[k]);
        }
        // Rev 27 §9.3: the light's place is taken in its thing's own update, before the attachment update; a thing
        // placed by its root's attachment update and updated before the root (the update order of
        // `saveload` §4.2: the most recently entered thing first) lights from the place of the previous frame.
        let now_pos = pos;
        let entry = |i: usize| run.entry_rank.get(&i).copied().unwrap_or(i as i64);
        let behind = run
            .scene
            .script_things
            .get(&ti)
            .and_then(|s| s.parent)
            .is_some_and(|p| entry(ti) > entry(p));
        if behind && let Some(&prev) = run.scene.light_places.get(&ti) {
            pos = prev;
        }
        // Rev 28 §9.3: a light made after its thing's update of this frame stands at the origin until the
        // thing's next update.
        if at_origin {
            pos = [0.0; 3];
        }
        placed.insert(ti, now_pos);
        dynamic_lights.push(DynamicLight {
            pos,
            colour: l.colour,
            intensity: l.base * values.value(l.style),
            reach: l.reach,
            falloff: l.falloff,
            style: l.style,
            material: l.material,
            sector: t.sector,
            thing: ti,
            carried: elevation > 0.0,
            hits: None,
        });
    }
    sc.light_places = std::mem::replace(&mut run.scene.light_places, placed);

    // §2 step 3, §5.1 steps 5 and 6: the world pass, the visible sectors' groups in level-file order (the order of
    // the sectors and their narrowing are those of the drawn view's walk, `World3d::render`).
    world_groups(
        &location_world,
        &visible,
        &walks[0],
        rect,
        f64v(eye),
        &mut arena,
        &mut sc.facing,
        &mut sc.groups_pool,
        &mut draws,
        &mut sky_windows,
    );
    // Where nobody means harm the paving goes on below the houses and past the end of the level.
    if run.scene.calm.unwrap_or(0.) >= 1. {
        for piece in location_world.ground.iter().filter(|p| p.seen(&cull_view)) {
            let material = piece.material.clone();
            draws.push(sc.groups_pool.group(Class::World, material, piece.polygons));
        }
    }
    let mut rt_shadows: Vec<render::device::RtShadow> = Vec::new();

    // §2 step 4: the sky, when the sky windows of the visible sectors leave a rectangle on screen.
    let sky = walks.iter().any(|w| {
        sky_rect_in(
            &camera,
            &w.view,
            &lens,
            walk_windows(&arena, &sky_windows, Some(w)),
            &mut sc.window,
        )
        .is_some()
    });
    // `render settings` §2 (`detailFlags` value 8, the console's `sky`): no sky; the colour buffer of the
    // world view is cleared with the depth buffer instead.
    let no_sky = run.scene.detail_flags & DETAIL_NO_SKY != 0;
    if sky && !no_sky {
        sky_draws(install, run, f64v(eye), &mut arena, sc, &mut draws);
    }

    // §2 step 5: the things of the visible sectors, each model group in its base mode, then its shadows
    //
    let frame_no = run.frame_no;
    let shadow_settings = effects.shadow;
    // §8.1 rev 18: the target this frame draws is the one the previous frame's UI update found.
    let shown_target = run.scene.drawn_target;
    // `camera` §6.9: in head look the viewer's model is not drawn.
    let head_look_viewer = (run.camera.mode() == vtm_game::camera::CameraMode::Other)
        .then(|| run.controlled())
        .flatten();
    // Performance phase 2a: the silhouettes kept from the last build are this location's.
    sc.shadow.cache.begin(location, effects.gpu_silhouettes);
    let mut shadow_cast = false;
    let mut torch_tip = None;
    for &ti in &in_view {
        // `world` rev 22 §8: a thing the viewer cannot see is not drawn (model, shadows, attachments).
        if model_suppressed(run, ti)
            || head_look_viewer == Some(ti)
            || run.scene.unseen.contains(&ti)
            || run.scene.unvisited.contains(&ti)
        {
            continue;
        }
        let model = if let Some(a) = run.anims[ti].as_ref() {
            Some(a.model.clone())
        } else if let Some(name) = run.world.things[ti].model.as_deref() {
            run.assets.model(install, name)
        } else {
            inline_mesh(install, run, ti)
        };
        let Some(model) = model else { continue };
        // §8.1 pass 1 rev 20: a model at alpha 0 (or not a number) is still drawn; only its base pass is left out
        // (`model_passes`), its shell and tint passes are made as at any other alpha.
        let mut look = run.scene.looks.get(ti).copied().unwrap_or_default();
        // §8 "Things the viewer cannot see" rev 23: the model's intensity factor multiplies its alpha (a < 1
        // draws the base pass in `rgba`, translucent; the overlay and tint passes keep their own alpha). Rev 24: the
        // factor does not make the thing a sorted thing nor stop its shadows; its
        // weapon, shield and armour parts drawn with the model take it (`look` below), its attachments their own.
        look.factor = run.scene.intensity.get(&ti).copied().unwrap_or(1.0);
        // `world` rev 29 §8 "Things in a conversation": a held participant's passes use alpha 1 (not the
        // thing's alpha nor the intensity factor).
        if run.scene.held.contains(&ti) {
            look.alpha = 1.0;
            look.factor = 1.0;
        }
        let t = &run.world.things[ti];
        let Some(sector) = t.sector else { continue };
        // `combat` rev 17 §10.2: a model with a pending feeding link (the helper of an
        // unstake) is drawn in the linked thing's pose (position and orientation); its own place is unchanged.
        let object = run.anims[ti]
            .as_ref()
            .and_then(|a| a.player.link())
            .and_then(|g| run.index_of(g))
            .map_or_else(|| object_of(t), |li| object_of(&run.world.things[li]));
        // `natives thing` §9.1 `SetScale`: the model is drawn scaled about its origin (lit as unscaled, §9.2 "a
        // scale of the thing is not undone"); its box test takes the scaled box.
        let draw_scale = run.scene.script_things.get(&ti).and_then(|s| s.scale);
        let boxed = draw_scale.map_or(object, |s| scaled_object(&object, s));
        let pos = f64v(t.position);
        let radius = run.sim.things[ti].path_radius();
        let thing_type = t.thing_type;
        look.figure = matches!(thing_type, 0 | 7);
        look.hangs = surfaces::hangs_on_a_wall(&t.tmpl);
        let (posed, first_bone) = match run.anims[ti].as_mut() {
            Some(a) => {
                sc.pose.clear();
                sc.pose.extend_from_slice(a.player.ensure_pose(frame_no));
                bone_world_into(&model, &sc.pose, &mut sc.bone_scratch, &mut sc.bones);
                let first = sc.bones.first().map_or(pos, |b| object.apply(b.t));
                skin_transforms_into(&model, &sc.bones, &object, &mut sc.skins);
                (true, first)
            }
            None => {
                sc.bones.clear();
                (false, pos)
            }
        };
        let main_world: &[Affine] = &sc.bones;
        let skins: Option<&[Affine]> = posed.then_some(&sc.skins[..]);
        let main_pose: Option<&[vtm_game::anim::pose::BonePose]> = posed.then_some(&sc.pose[..]);
        // §6.2 "Sub-models" (m8-christof): a part (weapon, shield, body variant, hands variant) is skinned on the
        // model's bone world transforms, not on its own rest translations; into `out` (`false`: no main bone).
        let part_skins = |part: &Nod, world: &mut Vec<Affine>, out: &mut Vec<Affine>| {
            part_skin_transforms_into(part, main_world, &object, world, out)
        };
        // §2 step 5, `animation` §6.2: the wielded weapon's sub-model, its bone i posed by
        // the main model's bone i.
        let script = run
            .scene
            .script_things
            .get(&ti)
            .cloned()
            .unwrap_or_default();
        // `combat` §3.4 rev 19: the wielded model's hidden arrow mesh is not drawn.
        let arrow_hidden: &[&[u8]] = if script.hide_arrow {
            &[ARROW_MESH]
        } else {
            &[]
        };
        let weapon = action_weapon(run, ti).unwrap_or(run.world.things[ti].wielded.as_deref());
        let sub_model = match (&main_pose, weapon) {
            (Some(_), Some(w)) if !script.hide_weapon => wield_model_of(
                install,
                &run.world.things[ti].modifiers,
                &mut run.scene.wield_models,
                w,
            )
            .and_then(|name| run.assets.model(install, &name)),
            _ => None,
        };
        // `natives actor` rev 10 §10, `animation` rev 10 §6.2: the body variant (no-item armour or worn body
        // armour) replaces the body's own meshes and is posed by the body's pose.
        let variant_model = match (&main_pose, &script.body) {
            (Some(_), crate::live::thing::BodyDraw::Variant(name)) => run
                .assets
                .model(install, name)
                .filter(|v| v.bones.len() <= main_world.len()),
            _ => None,
        };
        // Rev 11: while a body variant is loaded the body's own meshes are not drawn, also while the variant is
        // hidden: the actor then shows only its other parts.
        let body_hidden = script.body == crate::live::thing::BodyDraw::Hidden;
        // §6.2: the worn shield's sub-model, skinned to the wearer's bones (none with another bone count).
        let shield_model = match (&main_pose, &script.shield) {
            (Some(_), Some(name)) => run
                .assets
                .model(install, name)
                .filter(|m| crate::live::worn::sub_model_fits(m.bones.len(), main_world.len())),
            _ => None,
        };
        // §6.2: the worn utility item's own model at the wearer's attachment point (the motion set's attachment of
        // that id: bone and offset), in the bone's axes.
        let utility = match (&main_pose, &script.utility) {
            (Some(pose), Some((name, point, _))) => {
                let at = run.anims[ti].as_ref().and_then(|a| {
                    let set = a.set.as_ref()?;
                    let id = u8::try_from(*point).ok()?;
                    let at = set.attach.iter().find(|x| x.id == id)?;
                    let bones = bone_world(&a.model, pose);
                    let w = bones.get(usize::try_from(at.bone).ok()?)?;
                    let frame = object.mul(w);
                    Some(Affine {
                        r: frame.r,
                        t: frame.apply(at.offset.map(f64::from)),
                    })
                });
                at.zip(run.assets.model(install, name))
            }
            _ => None,
        };
        let world = &run.world;
        // §9.2 "Start value": a scene thing's baked vertex colours; such a thing is lit by the
        // dynamic lights alone (no sector lights, no level light).
        let shared = run.scene.shared_light && matches!(thing_type, 0 | 7);
        let baked: &[u32] = if shared {
            &[]
        } else {
            &run.world.things[ti].colours
        };
        thing_lights_into(
            &world.level,
            Some(sector),
            pos,
            radius,
            max_lights,
            &values,
            &dynamic_lights,
            !baked.is_empty(),
            &mut sc.scored,
            &mut sc.lights,
        );
        let lights: &[LitLight] = &sc.lights;
        let sec = &world.level.sectors[sector];
        let ambient: [f64; 3] = std::array::from_fn(|k| {
            f64::from(sec.ambient[k].max(world.level.ambient_floor[k])) / LIGHT_SCALE
        });
        let itemish = matches!(thing_type, 1 | 5 | 6);
        let ambient = if itemish {
            ambient.map(|v| v.max(100.0))
        } else {
            ambient
        };
        // §8.1 rev 17: the model's highlight level after this frame's model update; while it is not 0 the
        // ambient is h × max(A, 150) for the model and the sub-models drawn with it.
        let highlight = run.scene.highlight.get(ti).copied().unwrap_or_default();
        let fill = run.scene.script_things.get(&ti).map_or(0, |s| s.fill_light);
        let bounce = if shared {
            atmosphere::probe::bounce(world, &run.lightmaps, sector, t.position)
        } else {
            None
        };
        let spill = if shared && run.scene.reflected_light > 0. {
            atmosphere::probe::reflected(sec, t.position, run.scene.reflected_light)
        } else {
            [0.; 3]
        };
        let ambient = if let Some(irradiance) = bounce {
            // The same indirect source as the ground, sampled under the actor.
            // Keep the sector contribution small at the edge of a light pool.
            std::array::from_fn(|k| {
                let v = f64::from(irradiance[k]) * 0.79 + ambient[k] * 0.21;
                let v = v + f64::from(spill[k]) * (1. - v / 72.).clamp(0., 1.).powi(2);
                1.94 * v / (1. + 0.0078 * v)
            })
        } else if shared {
            std::array::from_fn(|k| {
                let v = ambient[k].clamp(0., 168.);
                (v + f64::from(spill[k]) * (1. - v / 72.).clamp(0., 1.).powi(2)) * 1.24
            })
        } else {
            ambient
        };
        let ambient = highlight.ambient(ambient).map(|v| v.max(f64::from(fill)));
        // §9.2 rev 19: the ambient this drawing (the sector drawing reaching the thing directly) sets on its model.
        run.scene.model_ambient.insert(ti, ambient);
        let alpha = 255.0 * f64::from(look.pass_alpha().min(1.0));
        let colour = |p: [f64; 3], n: [f64; 3]| {
            let c = light_vertex(lights, p, n, [0.0; 3]);
            colour_word(
                std::array::from_fn(|k| {
                    // Secondary illumination remains in the vertex colour. Direct
                    // light and visibility are evaluated at the surface in the GPU pass.
                    if shared {
                        // Compress the sector's indirect irradiance into the
                        // colour buffer, preserving the local tint and normals.
                        // A dark sector with no lights contributes zero.
                        let sky = 0.87 + 0.19 * n[2].clamp(-1., 1.);
                        sky * ambient[k] + 0.31 * c[k].min(205.)
                    } else {
                        c[k] + ambient[k]
                    }
                }),
                alpha,
            )
        };
        // The thing's own model: start + lights + ambient, the start being the vertex's baked colour when the thing
        // has them; without lights its baked colours are used unchanged.
        let own_colour = |i: usize, p: [f64; 3], n: [f64; 3]| match baked.get(i) {
            Some(&argb) => {
                let start = [
                    f64::from((argb >> 16) & 0xff),
                    f64::from((argb >> 8) & 0xff),
                    f64::from(argb & 0xff),
                ];
                if lights.is_empty() {
                    colour_word(start, alpha)
                } else {
                    let c = light_vertex(lights, p, n, start);
                    colour_word(std::array::from_fn(|k| c[k] + ambient[k]), alpha)
                }
            }
            None => colour(p, n),
        };
        let depth = camera.eye(first_bone)[2];
        // `conversation` §2.4 rev 3: with the hands variant on, the fist meshes of the model (and of its body
        // variant, the part in the model's own place) are hidden and the part is drawn with the model, its bone i on
        // the model's bone i. The part's own meshes are all drawn: `christof_F.nod` holds the open left hand
        // `Hand_LShape` and the right fist `FIST_RShape`, the body's right fist again (equal in its bone's frame);
        // the goldens draw both (O: `devstream/conv_choice_640x480`, every conversation frame).
        let hands_part = run.hands.get(&ti).cloned();
        let severed;
        let hidden: &[&[u8]] = if run.scene.remains.get(&ti).is_some_and(|d| d.headless) {
            severed = model
                .mesh_names
                .iter()
                .filter(|n| head_mesh(n))
                .map(|n| &n[..])
                .collect::<Vec<_>>();
            &severed
        } else if hands_part.is_some() {
            &FIST_MESHES
        } else {
            &[]
        };
        // §8.1 rev 12 "Level of detail": the thing's detail value, updated each time its model passes the box test
        // of §5.3, from the depth term Q · (z − n) of the model origin (the thing's position; with an animation the
        // origin as placed by the skin transform of bone 0); rev 32: while the world camera carries the
        // full-detail mark (set by entering shot mode, cleared only by a shot's end) d = 1.
        let origin = skins.and_then(|sk| sk.first()).map_or(pos, |a| a.t);
        if run.scene.detail.len() <= ti {
            run.scene
                .detail
                .resize(ti + 1, render::world3d::lod::Detail::default());
        }
        if !box_outside(&camera, &rect, &lens, &boxed, &model.bounds) {
            let det = &mut run.scene.detail[ti];
            if effects.full_detail {
                det.shot(&effects.lod);
            } else {
                let z = camera.eye(origin)[2];
                det.drawn(lens.q() * (z - f64::from(lens.near)), &effects.lod);
            }
        }
        let detail = run.scene.detail[ti].d;
        // The body variant's skin transforms, on the body's bone world transforms (rev 10 §10: posed by the pose of
        // the model it belongs to; §6.2 sub-models, m8-christof; VERIFICATION Q219).
        let variant_skins = variant_model
            .as_deref()
            .is_some_and(|v| part_skins(v, &mut sc.part_world, &mut sc.variant_skins));
        let variant_skins: Option<&[Affine]> = variant_skins.then_some(&sc.variant_skins[..]);
        let hands_model = hands_part
            .as_ref()
            .filter(|_| main_pose.is_some())
            .and_then(|name| run.assets.model(install, name));
        let part_colour = |_: usize, p: [f64; 3], n: [f64; 3]| colour(p, n);
        let body: Option<BodyDraw<'_>> = match (&variant_model, variant_skins) {
            _ if body_hidden => None,
            (Some(v), Some(sk)) => Some((v, Some(sk), &part_colour)),
            _ => Some((&model, skins, &own_colour)),
        };
        let groups = &mut sc.groups;
        groups.clear();
        body_and_hands_into(
            body,
            hidden,
            hands_model.as_deref(),
            main_world,
            &object,
            &part_colour,
            detail,
            &mut arena,
            &mut sc.model,
            groups,
        );
        let sub_groups = &mut sc.sub_groups;
        sub_groups.clear();
        // §8.1 rev 18, rev 19: the worn utility item is a thing of its own, drawn after its wearer with
        // its own lights, never as the target (no tint pass). §9.2 chooses its lights for the item itself: at its
        // attachment point (where its model is drawn), with its own collision radius (its template's, not changed by
        // wearing) and in the sector that contains that point, looked up from the wearer's sector (rev 20, Q146: the
        // wearer's sector when no hull contains the point). It takes no sector ambient: its model keeps the ambient of its latest drawing as a loose thing (0
        // if it never was one), lifted by its own highlight level while that is not 0 (a level brought from a loose
        // drawing as the target, which falls from its next model update on: this drawing is not as the target).
        let utility_groups = &mut sc.utility_groups;
        utility_groups.clear();
        if let Some((frame, m)) = &utility {
            let item = script.utility.as_ref().and_then(|u| u.2);
            let rho = item
                .and_then(|i| run.sim.things.get(i))
                .map_or(0.0, |mt| mt.path_radius());
            let at = frame.t.map(|x| x as f32);
            let own_sector =
                vtm_game::world::sectors::containing_sector(&run.world.sectors, at, Some(sector))
                    .or(Some(sector));
            thing_lights_into(
                &world.level,
                own_sector,
                frame.t,
                rho,
                max_lights,
                &values,
                &dynamic_lights,
                false,
                &mut sc.scored,
                &mut sc.own_lights,
            );
            let own_lights: &[LitLight] = &sc.own_lights;
            let kept = item
                .and_then(|i| run.scene.model_ambient.get(&i).copied())
                .unwrap_or([0.0; 3]);
            let item_level = item
                .and_then(|i| run.scene.highlight.get(i).copied())
                .unwrap_or_default();
            let own_ambient = item_level.ambient(kept);
            if let Some(i) = item
                && let Some(h) = run.scene.highlight.get_mut(i)
            {
                h.as_target = false;
            }
            let own_colour = |p: [f64; 3], n: [f64; 3]| {
                let c = light_vertex(own_lights, p, n, [0.0; 3]);
                colour_word(std::array::from_fn(|k| c[k] + own_ambient[k]), 255.0)
            };
            model_groups_into(
                m,
                None,
                frame,
                &|_, p, n| own_colour(p, n),
                &[],
                detail,
                &mut arena,
                &mut sc.model,
                utility_groups,
            );
        }
        let mut weapon_groups = 0;
        if main_pose.is_some() {
            for (sub, hide) in sub_parts(&sub_model, &shield_model, arrow_hidden) {
                if !part_skins(sub, &mut sc.part_world, &mut sc.part_skins) {
                    continue;
                }
                // The sub-models share the thing's detail value.
                model_groups_into(
                    sub,
                    Some(&sc.part_skins),
                    &object,
                    &|_, p, n| colour(p, n),
                    hide,
                    detail,
                    &mut arena,
                    &mut sc.model,
                    sub_groups,
                );
                if sub_model
                    .as_deref()
                    .is_some_and(|weapon| std::ptr::eq(weapon, sub))
                {
                    weapon_groups = sub_groups.len();
                }
            }
        }
        // The drawn model is scaled about its origin (`SetScale`) before its shadows are made: in place, so its lists
        // and values are those of a scaling after them; the silhouette may take its triangles (below).
        if let Some(s) = draw_scale {
            scale_groups(groups, &object, s, &mut arena);
            scale_groups(sub_groups, &object, s, &mut arena);
            scale_groups(utility_groups, &object, s, &mut arena);
        }
        let now = run.scene.game_ms;
        if run.scene.casting.follows(ti)
            && let Some(set) = run.anims[ti].as_ref().and_then(|a| a.set.as_ref())
        {
            run.scene.casting.sample(ti, now, |part| {
                let id = vtm_formats::nms::attach_id(part)?;
                vtm_game::anim::pose::attachment_point(set, id, main_world, &boxed)
                    .map(|p| p.map(|x| x as f32))
            });
        }
        if run.scene.torch_bearer == Some(ti)
            && weapon_groups > 0
            && let Some(set) = run.anims[ti].as_ref().and_then(|a| a.set.as_ref())
            && let Some(id) = vtm_formats::nms::attach_id(b"User0")
        {
            torch_tip = vtm_game::anim::pose::attachment_point(set, id, main_world, &object);
        }
        if weapon_groups > 0
            && run.scene.sweep.sampling(ti, now)
            && let Some(set) = run.anims[ti].as_ref().and_then(|a| a.set.as_ref())
            && let Some(id) = vtm_formats::nms::attach_id(b"Weapon")
            && let Some(grip) = vtm_game::anim::pose::trail_frame(set, id, main_world, &object)
        {
            run.scene.sweep.sample(
                now,
                grip.t,
                sub_groups[..weapon_groups]
                    .iter()
                    .flat_map(|(_, polys)| arena.vertices(*polys))
                    .map(|v| v.pos),
            );
        }
        // §13.1: the thing's shadows, after its model, when it is drawn with the other things.
        let flags = render_flags(run, ti);
        let shadow_kind = if look.alpha >= 1.0 && !look.sorted {
            render::world3d::shadow::kind(&shadow_settings, flags, len(sub(camera.pos, pos)))
        } else {
            None
        };
        let shadows = &mut sc.shadows;
        shadows.clear();
        if shadow_kind == Some(render::world3d::shadow::Kind::Drop) {
            shadows.extend(drop_shadow(
                &run.world.level,
                pos,
                radius,
                sector,
                &visible,
                &mut arena,
            ));
        } else if let Some(kind) = shadow_kind {
            let mt = &run.sim.things[ti];
            let h = if mt.shape == vtm_game::sim::walk::stub::ShapeKind::Cylinder {
                mt.height
            } else {
                mt.radius
            };
            // Ray tracing: the silhouette shadows are traced by the device with the
            // same choice; they are still made below (their images and textures as without ray tracing), and the
            // scene pass does not issue their fans.
            if kind == render::world3d::shadow::Kind::Silhouette && effects.ray_tracing.shadows() {
                rt_thing_shadows(
                    ti,
                    &shadow_settings,
                    pos,
                    radius,
                    h,
                    lights,
                    &mut rt_shadows,
                );
            }
            // §13.1 "Surfaces" rev 33: the surface search from the thing's sector with P 4 units above
            // it and the reach h·`shadowHeight`, over the polygons this frame's world drawing drew.
            sc.receivers.clear();
            shadow_surfaces(
                &DrawnWorld {
                    level: &run.world.level,
                    sectors: &run.world.sectors,
                    location: &location_world,
                    arena: &arena,
                    visible: &visible,
                    walk: &walks[0],
                    view: &cull_view,
                    eye: f64v(eye),
                },
                sector,
                [pos[0], pos[1], pos[2] + 4.0],
                h * f64::from(shadow_settings.height),
                &mut sc.surface_search,
                &mut sc.receivers,
            );
            // §13.1 "Shadow settings": the silhouette image draws the model and its sub-models at the level of
            // detail `shadowDetail`; the world draws keep their own d.
            let sd = shadow_settings.detail.clamp(0.0, 1.0);
            let tris = &mut sc.model_tris;
            tris.clear();
            if detail == sd {
                // Performance phase 2b (m10-world): at the thing's own detail value the silhouette's groups are the
                // drawn model's (the same model, parts, skins, faces and placed positions, in the same order; only
                // their colours, which the silhouette does not read, differ), so its triangles are taken from them.
                tris.extend(
                    groups
                        .iter()
                        .chain(sub_groups.iter())
                        .flat_map(|(_, polys)| arena.polygons(*polys))
                        .filter(|p| p.len() == 3)
                        .map(|p| [p[0].pos, p[1].pos, p[2].pos]),
                );
            } else {
                // The silhouette's own groups are a scratch list: dropped from the arena once its triangles are
                // taken.
                let sil_mark = arena.mark();
                let zero = |_: usize, _: [f64; 3], _: [f64; 3]| 0u32;
                let body: Option<BodyDraw<'_>> = match (&variant_model, variant_skins) {
                    _ if body_hidden => None,
                    (Some(v), Some(sk)) => Some((v, Some(sk), &zero)),
                    _ => Some((&model, skins, &zero)),
                };
                let sil = &mut sc.sil;
                sil.clear();
                body_and_hands_into(
                    body,
                    hidden,
                    hands_model.as_deref(),
                    main_world,
                    &object,
                    &zero,
                    sd,
                    &mut arena,
                    &mut sc.model,
                    sil,
                );
                if main_pose.is_some() {
                    for (part, hide) in sub_parts(&sub_model, &shield_model, arrow_hidden) {
                        if part_skins(part, &mut sc.part_world, &mut sc.part_skins) {
                            model_groups_into(
                                part,
                                Some(&sc.part_skins),
                                &object,
                                &zero,
                                hide,
                                sd,
                                &mut arena,
                                &mut sc.model,
                                sil,
                            );
                        }
                    }
                }
                // The silhouette is the drawn (scaled) model.
                if let Some(s) = draw_scale {
                    scale_groups(sil, &object, s, &mut arena);
                }
                tris.extend(
                    sil.iter()
                        .flat_map(|(_, polys)| arena.polygons(*polys))
                        .filter(|p| p.len() == 3)
                        .map(|p| [p[0].pos, p[1].pos, p[2].pos]),
                );
                arena.truncate(sil_mark);
            }
            // `startup loop` rev 16 §5.7: every shadow cast sets the start rounding again.
            shadow_cast |= thing_shadows(
                ti,
                &sc.receivers,
                kind,
                &shadow_settings,
                pos,
                radius,
                h,
                lights,
                tris,
                &mut arena,
                &mut sc.shadow,
                &mut sc.groups_pool,
                shadows,
            );
        }
        // `world` rev 29 §8 "Things in a conversation": a held participant's model takes no overlay pass.
        let held = run.scene.held.contains(&ti);
        let shell = run
            .scene
            .script_things
            .get(&ti)
            .filter(|_| !held)
            .and_then(|st| st.shell.clone())
            .map(Rc::new);
        // §8.1 pass 3 rev 17: the cursor's target is drawn with the tint factor colour × level (K black at
        // level 0); a conversation participant gets no tint pass. The drawing is recorded as one as the target or not
        // for the next model update. The target drawn is the one the previous frame's UI update found (rev 18, Q130).
        let target_colour = shown_target.filter(|&(t, _)| t == ti).map(|(_, c)| c);
        let as_target = target_colour.is_some();
        if run.scene.highlight.len() <= ti {
            run.scene.highlight.resize(ti + 1, Highlight::default());
        }
        run.scene.highlight[ti].as_target = as_target;
        if as_target || highlight.level > 0.0 {
            // Developer diagnostic (`VTM_LOG_DEBUG`): a highlighted model's level in the frame's drawing.
            log::debug!(
                target: "vtm::highlight",
                "highlight frame={frame_no} thing={ti} target={as_target} h={:.3} dt={}",
                highlight.level,
                run.scene.frame_ms
            );
        }
        let model_look = ThingLook {
            tint: target_colour
                .filter(|_| !run.scene.conversing.contains(&ti) && !held)
                .map(|c| highlight.tint(c)),
            ..look
        };
        for (material, polygons) in groups.drain(..) {
            let mut d = GroupDraw::new(Class::Model, material, polygons);
            d.look = model_look;
            d.shell = shell.clone();
            d.thing = Some(ti);
            d.depth = depth;
            draws.push(d);
        }
        draws.append(shadows);
        // The attachments after the shadows: the sub-model takes the thing's look and shell, but no tint pass (§8.1
        // rev 17).
        for (material, polygons) in sub_groups.drain(..) {
            let mut d = GroupDraw::new(Class::Model, material, polygons);
            d.look = ThingLook { tint: None, ..look };
            d.shell = shell.clone();
            d.thing = Some(ti);
            d.depth = depth;
            draws.push(d);
        }
        // §8.1 rev 18: then the worn utility item as a thing of its own (its own look: no tint pass, no shell).
        for (material, polygons) in utility_groups.drain(..) {
            let mut d = GroupDraw::new(Class::Model, material, polygons);
            d.look.figure = look.figure;
            d.thing = Some(ti);
            d.depth = depth;
            draws.push(d);
        }
    }
    // The silhouettes this build did not use are not kept.
    sc.shadow.cache.end(&mut sc.groups_pool);
    // `startup loop` rev 16 §5.7: the end of a shadow cast sets the start rounding again.
    if shadow_cast {
        run.sim.round_down = false;
    }

    // §2 step 7, `particles` §2, §3: touch, update and draw the particle emitters. `particles` rev 5 §6.2
    // item 5: the world draw visits the visible sectors in walk order and within a sector its things most recently
    // entered first; newly touched emitters join the active list in that order.
    visit_order(run, &visible, &in_view, &mut sc.seen, &mut sc.visit);
    let visited = &mut sc.visited;
    visited.clear();
    visited.extend(
        sc.visit
            .iter()
            .filter(|&&ti| {
                render_flags(run, ti) & RENDER_DONTRENDER == 0 && !run.scene.unvisited.contains(&ti)
            })
            .map(|&ti| {
                let t = &run.world.things[ti];
                (
                    ti,
                    crate::particles::Owner {
                        frame: crate::particles::frame_of(t),
                        in_world: t.sector.is_some(),
                        track: run
                            .sim
                            .things
                            .get(ti)
                            .and_then(|m| m.track.get(1))
                            .map(|f| f.pos.map(|x| x as f32)),
                    },
                )
            }),
    );
    let gone = &run.gone;
    // `particles` §1: T is the game time (the game clock, not the time since the location start); §9.10 rev 4
    // depends on it (a `spurt` made while it is below the spurt's lifespan emits once).
    let t_ms = run.scene.clock_ms as i64;
    let dt = run.scene.frame_ms as f32 / 1000.0;
    let particle_view = crate::particles::View {
        right: cam_basis.right,
        up: cam_basis.up,
        pos: eye,
    };
    // §2.3: an emitter stops emitting when its owner is deleted (`natives thing` §4.3.1 rev 9: an expired owner
    // is deleted at the start of the frame's thing pass, so it drains in this frame; an owner that is only marked
    // `REMOVE` still makes it emit, the emitter stops at the owner's deletion in a later frame; `rand_frames.tsv`: the
    // `blood0` spurts of tick point 46 expire in frame 55 and make no draw in its particle pass).
    let particle_draws = &mut sc.particle_draws;
    run.scene.particles.frame_into(
        &install.tables,
        &run.world.things,
        visited,
        &|ti| gone.get(ti).copied().unwrap_or(true),
        t_ms,
        dt,
        1.0,
        &mut SimRand(run.sim.rand.as_mut()),
        shared,
        particle_view,
        &|m| first_image_height(install, m),
        particle_draws,
    );
    run.scene.casting.draw(
        run.scene.game_ms,
        &run.world.things,
        &run.scene.unseen,
        particle_view,
        particle_draws,
    );
    let magic = run.scene.casting.shine(
        run.scene.game_ms,
        &run.world.things,
        &run.scene.unseen,
        particle_view.pos,
        &run.scene.sweep,
    );
    for (i, material) in particle_draws.materials.iter().enumerate() {
        let mark = arena.mark();
        for poly in particle_draws.draws.draw(i) {
            arena.push_polygon(poly.iter().map(|v| WorldVertex {
                pos: f64v(v.pos),
                diffuse: v.colour,
                uv: [v.uv, [0.0, 0.0]],
            }));
        }
        let mut d = GroupDraw::new(
            Class::Particle,
            Some(Rc::clone(material)),
            arena.since(mark),
        );
        d.flags = PARTICLE_EMITTER_DRAW;
        draws.push(d);
    }
    if !run.scene.ground.is_empty() {
        let start = arena.mark();
        run.scene.ground.draw(&mut arena, &camera);
        let mut g = GroupDraw::new(
            Class::Particle,
            Some(Rc::from(SPLAT_MATERIAL)),
            arena.since(start),
        );
        g.flags = MARK_DRAW;
        draws.push(g);
    }
    let effects_start = arena.mark();
    if let Some(tip) = torch_tip {
        crate::gate::blade::torch(
            run.scene.game_ms,
            &mut arena,
            camera.right,
            camera.up,
            tip,
            run.scene.torch_hit,
        );
    }
    run.scene
        .sweep
        .draw(run.scene.game_ms, &mut arena, camera.right, camera.up);
    let ribbon = arena.since(effects_start);
    if !ribbon.is_empty() {
        let mut g = GroupDraw::new(Class::Particle, Some(Rc::from(SPLAT_MATERIAL)), ribbon);
        g.flags = BLADE_DRAW;
        draws.push(g);
    }
    // §13.5: the queued effects after the particles (walk-target marker, twinkles, halos).
    // `world` rev 22 §8: neither the halo nor the twinkle of a thing the viewer cannot see is queued.
    let visited_things = &mut sc.visited_things;
    visited_things.clear();
    visited_things.extend(
        visited
            .iter()
            .map(|v| v.0)
            .filter(|ti| !run.scene.unseen.contains(ti) && !run.scene.held.contains(ti)),
    );
    let flags_of = &mut sc.flags_of;
    flags_of.clear();
    flags_of.extend(visited_things.iter().map(|&ti| (ti, render_flags(run, ti))));
    let attached = &mut sc.attached;
    attached.clear();
    attached.extend(
        run.scene
            .script_things
            .iter()
            .filter(|(_, st)| st.attached)
            .map(|(&ti, _)| ti),
    );
    queued::frame(
        run,
        visited_things,
        &|ti| flags_of.iter().find(|f| f.0 == ti).map_or(0, |f| f.1),
        &|ti| attached.contains(&ti),
        eye,
        cam_basis.right,
        cam_basis.up,
        &mut arena,
        &mut draws,
    );

    // §13.3: the marks of the world frame.
    let marks = frame_marks(run, effects.max_decals, &mut arena, kept_marks);

    // `natives actor` rev 11 §10: the head model (with a head variant in place of its meshes) is drawn only
    // in the head views and only while "3d ui heads" is on; never in the world. With the box cleared the views show
    // the flat pictures of §3.4 (rev 15, Q110).
    let mut heads = kept_heads;
    let flat_heads = if effects.heads_3d {
        head_draws(install, run, effects.advanced, &mut arena, sc, &mut heads);
        None
    } else {
        Some(flat_heads(install, run, effects.advanced))
    };
    // The splats use the lights whose current intensity is above the margin; each light's polygons are those
    // of the sphere query of radius R − 50 from the sector containing it, drawn sectors only (rev 7).
    // `render settings` §2 (`detailFlags` value 4, the console's `lightblobs`): no light blobs at all.
    let blobs = run.scene.detail_flags & DETAIL_NO_LIGHT_BLOBS == 0;
    dynamic_lights
        .retain(|l| blobs && f64::from(l.intensity) > render::world3d::splat::SPLAT_MARGIN);
    let drawn = |s: usize| visible.contains(&s);
    for l in &mut dynamic_lights {
        let p = l.pos.map(|x| x as f32);
        let Some(start) = containing_sector(&run.world.sectors, p, l.sector).or(l.sector) else {
            l.hits = Some(Rc::new(HashMap::new()));
            continue;
        };
        let r = f64::from(l.intensity) - render::world3d::splat::SPLAT_MARGIN;
        let hits = render::world3d::sphere::query(&run.world.level, l.pos, r, start, Some(&drawn));
        l.hits = Some(Rc::new(
            hits.into_iter()
                .map(|h| ((h.sector, h.surface), h))
                .collect(),
        ));
    }

    sc.visible = visible;
    sc.in_view = in_view;
    // §8.1 rev 18 "The frame of the first drawing as the target": the target of this frame's UI update is drawn
    // as the target from the next frame on.
    run.scene.drawn_target = ui_target(run).filter(|_| !run.scene.outlines.instead);
    // §14.2 rev 19: the holds of the running world after this frame's drawing.
    holds::update(run);

    SceneFrame {
        sight,
        horizon: run.scene.horizon.map_or([4096.; 256], |(_, ring)| ring),
        calm: run.scene.calm.unwrap_or(0.),
        camera,
        view,
        fov: lens.fov_deg,
        focus: run.camera.focus().map(|f| render::atmosphere::Focus {
            distance: f.distance,
            softness: f.softness,
        }),
        far: run.world.settings.far_clip,
        fog,
        lightmaps: Rc::clone(&run.lightmaps),
        location,
        game_ms: run.scene.game_ms,
        real_ms: run.scene.real_ms,
        real_step_ms: run.scene.real_step_ms,
        styles: levels,
        sky_windows,
        walks,
        dynamic_lights,
        magic,
        draws,
        heads,
        heads_advancement: effects.advanced.is_some(),
        flat_heads,
        preload: Rc::clone(&run.scene.preload),
        material_requests: Rc::clone(&run.scene.material_requests),
        discarded: holds::take_discarded(),
        marks,
        // camera §9.3: one call per drawn frame (the filter scrolls), λ = the value of light style 1.
        overlays: (run.scene.casting)
            .spare(run.scene.game_ms, run.camera.draw_overlays(values.value(1))),
        world: true,
        detail_flags: run.scene.detail_flags,
        // Rev 26 §2 step 2: the render clear colour is the fog colour of the scene settings set at the last
        // scene begin (`run.world.settings`), rounded per channel.
        clear_colour: no_sky.then(|| {
            if sight.actor[3] > 0. {
                return [8, 7, 10];
            }
            run.world
                .settings
                .fog_colour
                .map(|c| c.round().clamp(0.0, 255.0) as u8)
        }),
        arena_built: arena.mark(),
        arena,
        location_world,
        rt_shadows,
        atmosphere: None,
        outlines: run.scene.outlines.clone(),
    }
}

/// The traced shadows of a thing: the silhouette shadows `thing_shadows` would cast
/// (the same lights, light points, fades and limit, the stand-in light), each as an [`RtShadow`] with its reach
/// h·`shadowHeight` and the point P 4 units above the thing, instead of projected fans. Returns whether a shadow was
/// cast.
#[allow(clippy::too_many_arguments)]
fn rt_thing_shadows(
    thing: usize,
    settings: &render::world3d::shadow::Settings,
    pos: [f64; 3],
    radius: f64,
    h: f64,
    lights: &[LitLight],
    out: &mut Vec<render::device::RtShadow>,
) -> bool {
    use render::world3d::shadow::{MIN_FADE, ShadowLight, fade, light_point, stand_in};
    let mut candidates: Vec<ShadowLight> = lights
        .iter()
        .map(|l| ShadowLight {
            light_type: u32::try_from(l.light_type).unwrap_or(0),
            pos: l.pos,
            dir: l.dir,
            reach: l.range,
        })
        .collect();
    if candidates.is_empty() {
        candidates.push(stand_in(pos));
    }
    let mut cast_sum = 0.0;
    let mut cast = false;
    let mut made = 0usize;
    for light in candidates {
        if made >= settings.max_shadows as usize {
            break;
        }
        let p = light_point(&light, pos, h);
        let to = sub(pos, p);
        let dist = len(to);
        if dist <= 0.0 {
            continue;
        }
        let f = fade(&light, dist, radius, cast_sum);
        if f < MIN_FADE {
            continue;
        }
        cast_sum += f;
        cast = true;
        // §13.1: a thing that does not collide (w = 4ρ = 0) casts no visible silhouette.
        if radius <= 0.0 || h <= 0.0 {
            continue;
        }
        out.push(render::device::RtShadow {
            thing: thing as u32,
            light_point: p,
            dir: to.map(|c| c / dist),
            fade: f,
            radius,
            height: h,
            reach: h * f64::from(settings.height),
            p: [pos[0], pos[1], pos[2] + 4.0],
        });
        made += 1;
    }
    cast
}

/// The world groups of the visible sectors `visible` (§2 step 3, §5.1 steps 5 and 6; in the order given, each
/// sector's groups in level-file order) appended to `draws`, and their sky-window polygons to `sky_windows`,
/// each with its sector's rectangle in `walk` (the view rectangle `rect` for a sector it does not list). The polygons
/// are those of the location part of `arena` ([`location`], performance phase 2b): a group draws the polygons that
/// face the eye `eye`; a group none of whose polygons does is not drawn.
#[allow(clippy::too_many_arguments)]
fn world_groups(
    location_world: &location::LocationWorld,
    visible: &[usize],
    walk: &ViewWalk,
    rect: CameraRect,
    eye: [f64; 3],
    arena: &mut FrameArena,
    facing: &mut Vec<usize>,
    pool: &mut GroupPool,
    draws: &mut Vec<GroupDraw>,
    sky_windows: &mut Vec<SkyWindow>,
) {
    for &s in visible {
        let sector_rect = screen_rect(&walk.rect_of(s).unwrap_or(rect));
        for g in &location_world.sectors[s] {
            match g.kind {
                // §11: each sky-window polygon is a window of its own (its bounds, never drawn).
                location::GroupKind::Window => {
                    sky_windows.extend((0..g.polygons.len()).map(|i| SkyWindow {
                        polygon: g.polygons.slice(i..i + 1),
                        sector_rect,
                        sector: Some(s),
                    }));
                }
                location::GroupKind::Hidden => {}
                location::GroupKind::World => {
                    location::LocationWorld::facing_into(g, eye, facing);
                    if facing.is_empty() {
                        continue;
                    }
                    let polygons = location::LocationWorld::drawn(g, facing, arena);
                    let mut d = pool.group(Class::World, g.material.clone(), polygons);
                    d.lightmaps.extend_from_slice(&g.lightmaps);
                    d.flags = g.flags;
                    d.sector = Some(s);
                    d.surfaces.extend(facing.iter().map(|&i| g.surfaces[i]));
                    draws.push(d);
                }
            }
        }
    }
}

/// The model files a covered frame still loads (VERIFICATION Q462): the sub-models the world drawing would load for
/// the things of the sectors visible in the last world frame (a wielded weapon's model, a body variant, a worn
/// shield; `load` §3.2), so a weapon wielded while a screen covers the game is loaded then (O `m6/charpane_probe11`
/// `loaded`: `broadsword_0.nod`, wielded under the advancement screen), nothing drawn.
fn covered_part_loads(install: &vtm_game::world::Install, run: &mut Running) {
    let visible = run.scene.visible_sectors.clone();
    let things: Vec<usize> = (0..run.world.things.len())
        .filter(|&ti| {
            !run.gone.get(ti).copied().unwrap_or(false)
                && run.anims[ti].is_some()
                && run.world.things[ti]
                    .sector
                    .is_some_and(|s| visible.contains(&s))
        })
        .collect();
    for ti in things {
        let script = run
            .scene
            .script_things
            .get(&ti)
            .cloned()
            .unwrap_or_default();
        if let Some(w) = run.world.things[ti].wielded.clone()
            && !script.hide_weapon
            && let Some(name) = wield_model_name(install, run, ti, &w)
        {
            let _ = run.assets.model(install, &name);
        }
        if let crate::live::thing::BodyDraw::Variant(name) = &script.body {
            let _ = run.assets.model(install, name);
        }
        if let Some(name) = &script.shield {
            let _ = run.assets.model(install, name);
        }
    }
}

/// The frame of mode *covered* (`startup loop` §5.1: a full-screen screen covers the running game, the
/// world is not drawn): no world drawing takes place, so none of its steps runs (§2 steps 1 to 7: no light-style
/// advance and no torch draws, §14.1; no particle emitter is touched or updated, `particles` §2.2; no mark
/// ages, §13.3; no highlight step, §8.1) and the camera's overlays are not drawn (rev 6: no fade quad,
/// `camera` §9). Only the head views (step 8; the advancement screen's head, §3.4) are built.
fn covered_frame(
    install: &vtm_game::world::Install,
    run: &mut Running,
    view: View,
    location: u64,
    effects: &Effects,
    kept: KeptLists,
    sc: &mut BuildScratch,
) -> SceneFrame {
    let mut arena = kept.arena;
    let cam_basis = run.camera.basis();
    let eye = run.camera.eye();
    let camera = CameraFrame {
        pos: f64v(eye),
        right: f64v(cam_basis.right),
        up: f64v(cam_basis.up),
        forward: f64v(cam_basis.forward),
    };
    let settings = &run.world.settings;
    let fog = SceneFog {
        mode: settings.fog_mode,
        near: settings.fog_near,
        far: settings.fog_far,
        colour: settings.fog_colour.map(|c| c.clamp(0.0, 255.0) as u8),
    };
    let levels = run
        .scene
        .styles
        .levels_with(&shown_curves(run.scene.gentle_flashes));
    covered_part_loads(install, run);
    let mut heads = kept.heads;
    let flat_heads = if effects.heads_3d {
        head_draws(install, run, effects.advanced, &mut arena, sc, &mut heads);
        None
    } else {
        Some(flat_heads(install, run, effects.advanced))
    };
    SceneFrame {
        sight: Default::default(),
        horizon: [4096.; 256],
        calm: 0.,
        camera,
        view,
        fov: view_fov(view, run.camera.fov()),
        focus: None,
        far: run.world.settings.far_clip,
        fog,
        lightmaps: Rc::clone(&run.lightmaps),
        location,
        game_ms: run.scene.game_ms,
        real_ms: run.scene.real_ms,
        real_step_ms: run.scene.real_step_ms,
        styles: levels,
        sky_windows: Vec::new(),
        walks: Vec::new(),
        dynamic_lights: Vec::new(),
        magic: Default::default(),
        draws: Vec::new(),
        heads,
        heads_advancement: effects.advanced.is_some(),
        flat_heads,
        preload: Rc::clone(&run.scene.preload),
        material_requests: Rc::clone(&run.scene.material_requests),
        discarded: holds::take_discarded(),
        marks: Vec::new(),
        overlays: Vec::new(),
        world: false,
        clear_colour: None,
        detail_flags: run.scene.detail_flags,
        arena_built: arena.mark(),
        arena,
        location_world: kept.location_world,
        rt_shadows: Vec::new(),
        atmosphere: None,
        outlines: run.scene.outlines.clone(),
    }
}

/// The marks of a world frame: the decals asked for since the last frame are laid (no mark while `maxDecals`
/// is 0), every piece ages by the frame's game time step and the pieces left are the frame's mark draws.
fn frame_marks(
    run: &mut Running,
    max_decals: u32,
    arena: &mut FrameArena,
    mut out: Vec<MarkDraw>,
) -> Vec<MarkDraw> {
    out.clear();
    let requests = std::mem::take(&mut run.scene.mark_requests);
    let cap = max_decals as usize;
    if run.scene.marks.len() != cap {
        run.scene.marks.resize(cap, None);
    }
    if cap > 0 {
        for m in requests {
            lay_mark(run, &m);
        }
    }
    let step = f64::from(run.scene.frame_ms);
    for slot in &mut run.scene.marks {
        let Some(p) = slot.as_mut() else { continue };
        match render::world3d::effects::mark_age(p.f, step, p.life_ms) {
            Some(f) => p.f = f,
            None => {
                *slot = None;
                continue;
            }
        }
        let diffuse = render::world3d::effects::mark_diffuse(p.f, p.life_ms);
        let mark = arena.mark();
        arena.push_polygon(p.corners.iter().map(|&(pos, uv)| WorldVertex {
            pos,
            diffuse,
            uv: [uv, [0.0, 0.0]],
        }));
        out.push(MarkDraw {
            seq: p.seq,
            sector: p.sector,
            surface: p.surface,
            material: p.material.clone(),
            fan: arena.since(mark),
        });
    }
    out
}

/// Lays one decal: one piece on every polygon of the sphere query of radius s about P from P's sector (all
/// sectors, drawn or not), each in the first free slot or, with none free, in slot 0.
fn lay_mark(run: &mut Running, m: &MarkRequest) {
    let p32 = m.point.map(|x| x as f32);
    let Some(start) = containing_sector(&run.world.sectors, p32, None) else {
        return;
    };
    let n = render::world3d::splat::unit3(m.normal);
    let hits = render::world3d::sphere::query(&run.world.level, m.point, m.size, start, None);
    for hit in hits {
        let Some(poly) = run
            .world
            .level
            .sectors
            .get(hit.sector)
            .and_then(|sec| surface_polygon(sec, hit.surface))
        else {
            continue;
        };
        let Some(piece) = render::world3d::effects::mark_piece(
            m.size, m.rotation, n, m.point, &poly, hit.normal, hit.foot,
        ) else {
            continue;
        };
        let piece = MarkPiece {
            sector: hit.sector,
            surface: hit.surface,
            material: mat_name(&m.material),
            corners: piece.iter().map(|v| (v.pos, v.uv)).collect(),
            f: 1.0,
            life_ms: m.life_ms,
            seq: run.scene.next_mark_seq,
        };
        run.scene.next_mark_seq += 1;
        let slot = run
            .scene
            .marks
            .iter()
            .position(Option::is_none)
            .unwrap_or(0);
        if let Some(s) = run.scene.marks.get_mut(slot) {
            *s = Some(piece);
        }
    }
}

/// The sky windows of the sectors a walk lists, each with its sector's rectangle in that walk; their
/// polygons are in `arena`.
fn walk_windows<'a>(
    arena: &'a FrameArena,
    windows: &'a [SkyWindow],
    walk: Option<&'a ViewWalk>,
) -> impl Iterator<Item = (&'a [WorldVertex], ScreenRect)> + 'a {
    windows.iter().filter_map(move |w| match walk {
        Some(walk) => {
            let r = walk.rect_of(w.sector?)?;
            Some((arena.polygon(w.polygon, 0), screen_rect(&r)))
        }
        None => Some((arena.polygon(w.polygon, 0), w.sector_rect)),
    })
}

/// A material on the device: its resolved definition, the textures of its images and when it was loaded (the start
/// of its animations, `nam` §6).
#[derive(Clone, Debug)]
struct MatTex {
    material: Material,
    /// What its surfaces are made of, for the geometry buffer.
    surface: render::surface::Surface,
    /// The base mode; `None` for a multi-layer material.
    mode: Option<&'static str>,
    base: Option<TextureId>,
    /// The frames of a frame animation, the base image first.
    frames: Vec<TextureId>,
    glow: Option<TextureId>,
    detail: Option<TextureId>,
    /// The image of each layer of a multi-layer material.
    layers: [Option<TextureId>; 4],
    /// The material's name in lower case (the key of its animation state).
    key: Vec<u8>,
    loaded_real_ms: u64,
}

/// The animation state of the materials: updated once per world frame at the end of its world drawing, so
/// a frame's draws show the state of the previous update. `levels` are the style levels of the previous world frame
/// (flicker, glow ramp), `real_ms` its real time (page flip), `slides` the current offsets of each material's layers.
#[derive(Clone, Debug, Default)]
struct AnimState {
    levels: StyleLevels,
    real_ms: u64,
    slides: HashMap<Vec<u8>, [[f32; 2]; 4]>,
    /// The materials a script has animated, by key: their state replaces the `.nam` data's.
    scripted: HashMap<Vec<u8>, materials::ScriptAnim>,
}

/// The real-time step of the slide clock: the accumulator delta times the single nearest 0.001, rounded to a
/// single.
fn slide_seconds(real_step_ms: u32) -> f32 {
    real_step_ms as f32 * 0.001f32
}

/// One slide step of an offset coordinate: grows by speed × t, then brought back into [−1, 1] by whole units
/// (the ends kept).
fn slide_step(v: f32, speed: f32, t: f32) -> f32 {
    let mut v = v + speed * t;
    while v > 1.0 {
        v -= 1.0;
    }
    while v < -1.0 {
        v += 1.0;
    }
    v
}

/// The slide offsets of material `key` (zero when new), without a copy of the key once it has an entry.
fn slide_entry<'a>(
    slides: &'a mut HashMap<Vec<u8>, [[f32; 2]; 4]>,
    key: &[u8],
) -> &'a mut [[f32; 2]; 4] {
    if !slides.contains_key(key) {
        slides.insert(key.to_vec(), Default::default());
    }
    slides.get_mut(key).expect("inserted")
}

impl AnimState {
    /// The update at the end of a world frame.
    fn advance(&mut self, frame: &SceneFrame, materials: &HashMap<Vec<u8>, Option<Rc<MatTex>>>) {
        let t = slide_seconds(frame.real_step_ms);
        for (key, m) in materials {
            let Some(m) = m else { continue };
            let count = m.material.layer_count.clamp(1, 4);
            // A material a script animates: its own state, its speeds; nothing moves while it is frozen.
            if let Some(s) = self.scripted.get_mut(key) {
                s.advance(m.frames.len(), &frame.styles, frame.real_ms);
                if s.frozen || s.speeds[..count].iter().all(|v| *v == [0.0; 2]) {
                    continue;
                }
                let off = slide_entry(&mut self.slides, key);
                for (o, v) in off.iter_mut().zip(&s.speeds).take(count) {
                    *o = [slide_step(o[0], v[0], t), slide_step(o[1], v[1], t)];
                }
                continue;
            }
            if !m.material.layers[..count].iter().any(|l| l.scroll_set) {
                continue;
            }
            let off = slide_entry(&mut self.slides, key);
            for (o, l) in off.iter_mut().zip(&m.material.layers).take(count) {
                if l.scroll_set {
                    *o = [
                        slide_step(o[0], l.scroll[0], t),
                        slide_step(o[1], l.scroll[1], t),
                    ];
                }
            }
        }
        self.levels = frame.styles;
        self.real_ms = frame.real_ms;
    }

    /// Applies a script's request on a loaded material at the frame's real time; the
    /// material's own animation is taken over at its first request. Nothing for a material that is not loaded.
    fn request(
        &mut self,
        r: &materials::MaterialRequest,
        textures: &HashMap<Vec<u8>, Option<Rc<MatTex>>>,
        now_ms: u64,
    ) {
        let key = r.material.to_ascii_lowercase();
        let Some(Some(mat)) = textures.get(&key) else {
            return;
        };
        if matches!(r.op, materials::MaterialOp::Playback { .. }) {
            let playing = self.scripted.values().filter(|s| s.video.is_some()).count();
            let own = self.scripted.get(&key).is_some_and(|s| s.video.is_some());
            if playing >= materials::MAX_PLAYBACKS && !own {
                return;
            }
        }
        if !self.scripted.contains_key(&key) {
            let s = materials::ScriptAnim::take_over(mat, self);
            self.scripted.insert(key.clone(), s);
        }
        if let Some(s) = self.scripted.get_mut(&key) {
            s.apply(&r.op, mat.frames.len(), now_ms);
        }
    }
}

impl MatTex {
    /// The texture of the material's current frame: `flicker` shows frame 1 while its style's
    /// level (of the previous world frame) is non-zero, else frame 0; `pageflip` steps one frame per interval of
    /// real time since the load, wrapping; limited to the frames present.
    fn texture(&self, anim: &AnimState) -> Option<TextureId> {
        if self.frames.is_empty() {
            return self.base;
        }
        let n = self.frames.len();
        self.frames.get(self.frame_index(anim).min(n - 1)).copied()
    }

    /// The index of the frame the material shows (§14.2; the script state of `natives codex` §13.1 when a script
    /// animates it), not yet limited to the frames present.
    fn frame_index(&self, anim: &AnimState) -> usize {
        if let Some(s) = anim.scripted.get(&self.key) {
            return s.frame;
        }
        let n = self.frames.len().max(1);
        let m = &self.material;
        if m.flicker != 0 {
            usize::from(anim.levels.level(u16::from(m.flicker)) != 0)
        } else {
            match m.flip_ms {
                Some(ms) if ms > 0 => {
                    let t = anim.real_ms.saturating_sub(self.loaded_real_ms);
                    (t / ms as u64) as usize % n
                }
                _ => 0,
            }
        }
    }

    /// The current texture-coordinate offset of a layer (`slide`, §14.2).
    fn offset(&self, anim: &AnimState, layer: usize) -> [f32; 2] {
        anim.slides
            .get(&self.key)
            .and_then(|o| o.get(layer).copied())
            .unwrap_or([0.0; 2])
    }

    /// The glow colour: opaque white, or the grey of the `glowramp` style's level.
    fn glow_colour(&self, anim: &AnimState) -> u32 {
        if let Some(s) = anim.scripted.get(&self.key) {
            return s.glow_colour;
        }
        match self.material.glow_style {
            Some(s) if s != 0 => {
                let v = u32::from(anim.levels.level(u16::from(s)));
                0xff00_0000 | v << 16 | v << 8 | v
            }
            _ => 0xffff_ffff,
        }
    }
}

/// The object transform of a thing drawn at scale `s` per model axis: model point p goes
/// to R·S·p + t.
fn scaled_object(object: &Affine, s: [f32; 3]) -> Affine {
    Affine {
        r: std::array::from_fn(|i| std::array::from_fn(|k| object.r[i][k] * f64::from(s[k]))),
        t: object.t,
    }
}

/// Model groups placed with the unscaled object transform, drawn at scale `s` about the model's origin: each world
/// point q becomes t + R·S·Rᵀ·(q − t) (R the object rotation, t its position). The vertex colours stay those of the
/// unscaled model. The
/// groups' lists in `arena` are changed in place (no draw shares them yet).
fn scale_groups(groups: &[ModelGroup], object: &Affine, s: [f32; 3], arena: &mut FrameArena) {
    let r = &object.r;
    let t = object.t;
    let place = |q: [f64; 3]| -> [f64; 3] {
        let d = sub(q, t);
        // Model axes: Rᵀ·d, scaled, then back by R.
        let m: [f64; 3] =
            std::array::from_fn(|k| (0..3).map(|i| r[i][k] * d[i]).sum::<f64>() * f64::from(s[k]));
        std::array::from_fn(|i| t[i] + (0..3).map(|k| r[i][k] * m[k]).sum::<f64>())
    };
    for (_, polys) in groups {
        for v in arena.vertices_mut(*polys) {
            v.pos = place(v.pos);
        }
    }
}

/// The passes of a particle emitter's draw: a
/// single-layer material in its alternate mode (`nam` §5.2: `blendparticle` for the base modes `rgb`,
/// `rgb_texalpha` and `rgb2sided`, else the base mode), so the particle's alpha is the texture alpha times the vertex
/// alpha and no depth is written; a multi-layer material as one pass per image layer in that layer's pass mode, layer
/// k at the slide offsets of the layers drawn so far.
fn particle_passes(
    mat: &MatTex,
    anim: &AnimState,
    polygons: Polys,
    arena: &mut FrameArena,
    out: &mut Vec<SceneDraw>,
) {
    if mat.mode.is_some() {
        let alt = mat
            .material
            .alt_mode()
            .and_then(|i| MODE_NAMES.get(usize::from(i)).copied());
        out.extend(alt.map(|mode| {
            SceneDraw::new(Class::Particle, mode, [mat.texture(anim), None], polygons)
        }));
        return;
    }
    let mut polys = polygons;
    for (li, layer) in mat
        .material
        .layers
        .iter()
        .enumerate()
        .take(mat.material.layer_count)
    {
        if !matches!(layer.source, LayerSource::Image(_)) {
            continue;
        }
        let lmode = MODE_NAMES
            .get(usize::from(layer.mode))
            .copied()
            .unwrap_or("rgb");
        polys = shifted(arena, polys, mat.offset(anim, li));
        out.push(SceneDraw::new(
            Class::Particle,
            lmode,
            [mat.layers[li], None],
            polys,
        ));
    }
}

/// The polygons `polys` of `arena` with `off` added to coordinate set 0: the same list without an offset, else a changed
/// copy in the arena (`FrameArena::copy_shifted`: the expression of [`shifted_vertex`], with the copy's origin for the
/// fast path).
fn shifted(arena: &mut FrameArena, polys: Polys, off: [f32; 2]) -> Polys {
    if off == [0.0; 2] {
        return polys;
    }
    arena.copy_shifted(polys, off)
}

/// A vertex with `off` added to coordinate set 0 (unchanged without an offset).
fn shifted_vertex(v: &WorldVertex, off: [f32; 2]) -> WorldVertex {
    if off == [0.0; 2] {
        return *v;
    }
    WorldVertex {
        uv: [[v.uv[0][0] + off[0], v.uv[0][1] + off[1]], v.uv[1]],
        ..*v
    }
}

/// The shell pass's polygons: a copy of `polys` with `off` added to coordinate set 0 and
/// every vertex's diffuse alpha replaced by `alpha` = ⌊level × 255⌋, its colour bytes kept (not multiplied by the
/// thing's own alpha).
fn shelled(arena: &mut FrameArena, polys: Polys, off: [f32; 2], alpha: u8) -> Polys {
    arena.copy_map(polys, |v| {
        let v = shifted_vertex(v, off);
        WorldVertex {
            diffuse: (v.diffuse & 0x00ff_ffff) | u32::from(alpha) << 24,
            ..v
        }
    })
}

/// A copy of the polygons `polys` of `arena` with coordinate set 0 multiplied by `s` (the detail pass, §7.5;
/// `FrameArena::copy_scaled`, `c · s` per coordinate, with the copy's origin for the fast path).
fn scaled(arena: &mut FrameArena, polys: Polys, s: f32) -> Polys {
    arena.copy_scaled(polys, s)
}

/// The grey texture factor (255, v, v, v) of a lightmap pass.
fn grey(v: u8) -> u32 {
    let v = u32::from(v);
    0xff00_0000 | v << 16 | v << 8 | v
}

/// The plane (unit normal, offset) of a polygon from its vertices (Newell's method), `None` when degenerate.
fn polygon_plane(poly: &[WorldVertex]) -> Option<([f64; 3], f64)> {
    let mut n = [0.0f64; 3];
    for (i, a) in poly.iter().enumerate() {
        let b = &poly[(i + 1) % poly.len()];
        n[0] += (a.pos[1] - b.pos[1]) * (a.pos[2] + b.pos[2]);
        n[1] += (a.pos[2] - b.pos[2]) * (a.pos[0] + b.pos[0]);
        n[2] += (a.pos[0] - b.pos[0]) * (a.pos[1] + b.pos[1]);
    }
    let l = len(n);
    if l <= 0.0 || !l.is_finite() {
        return None;
    }
    // The level's polygons wind so that the facing test of §5.2 holds for the camera; the normal is oriented
    // towards the side the polygon is seen from by the caller.
    let n = n.map(|c| c / l);
    Some((n, dot(n, poly[0].pos)))
}

/// [`splat`] as the change of each vertex of the polygon into its fan's vertex, `None` when the light does not reach
/// it.
fn splat_vertex(
    light: &DynamicLight,
    poly: &[WorldVertex],
    camera: [f64; 3],
) -> Option<impl Fn(&WorldVertex) -> WorldVertex + use<>> {
    let (mut n, mut d) = polygon_plane(poly)?;
    if dot(n, camera) < d {
        n = n.map(|c| -c);
        d = -d;
    }
    let r = f64::from(light.intensity);
    let disc = render::world3d::splat::disc(light.pos, r, n, d)?;
    let pts: Vec<[f64; 3]> = poly.iter().map(|v| v.pos).collect();
    if !disc.reaches(&pts) {
        return None;
    }
    let diffuse = render::world3d::splat::diffuse(light.colour, r - disc.s);
    Some(move |v: &WorldVertex| WorldVertex {
        pos: v.pos,
        diffuse,
        uv: [disc.uv(v.pos), [0.0, 0.0]],
    })
}

/// The splat fan of a polygon the light's sphere query found: the disc of radius ρ = √(R² − s²) about the
/// query's foot point F in the frame of −n (n the polygon's level plane normal), one diffuse colour × (R − s)/392; as
/// the change of each vertex of the polygon into its fan's vertex.
fn splat_at_vertex(
    light: &DynamicLight,
    hit: &SphereHit,
) -> impl Fn(&WorldVertex) -> WorldVertex + use<> {
    let r = f64::from(light.intensity);
    let rho = (r * r - hit.s * hit.s).max(0.0).sqrt();
    let (a, c) = render::world3d::splat::frame_of(hit.normal.map(|x| -x));
    let diffuse = render::world3d::splat::diffuse(light.colour, r - hit.s);
    let foot = hit.foot;
    move |v: &WorldVertex| {
        let d = sub(v.pos, foot);
        WorldVertex {
            pos: v.pos,
            diffuse,
            uv: [
                [
                    (0.5 + dot(a, d) / (2.0 * rho)) as f32,
                    (0.5 + dot(c, d) / (2.0 * rho)) as f32,
                ],
                [0.0, 0.0],
            ],
        }
    }
}

/// The device side of the scene pass: material textures and lightmaps on the device.
pub struct World3d {
    data: Option<GameData>,
    materials: MaterialCache,
    textures: HashMap<Vec<u8>, Option<Rc<MatTex>>>,
    images: HashMap<Vec<u8>, Option<TextureId>>,
    lightmaps: HashMap<u32, TextureId>,
    lightmap_quality: u32,
    uploaded_quality: u32,
    location: Option<u64>,
    next: u32,
    /// The animation state of the materials.
    anim: AnimState,
    /// Splats still allowed in the current frame.
    splats_left: usize,
    /// The shadow image textures, one per shadow of a frame, reused across frames, each with the identity of
    /// the image it holds ([`ShadowImage::id`]; `None` before the first upload or after a failed one).
    shadow_textures: Vec<(TextureId, Option<u64>)>,
    /// The entries of the location's material list resolved so far.
    preloaded: usize,
    /// The HD folder of the session, `None` when HD replacement is off (the default).
    hd: Option<HdFolder>,
    hd_disabled: bool,
    /// F10 can restore the same HD uploads while the current location stays open.
    paused_hd: HashMap<Vec<u8>, Option<TextureId>>,
    /// The previous frame of the world view for DLSS's motion vectors; kept only while the
    /// device draws with DLSS.
    motion: render::world3d::motion::MotionHistory,
    /// The scene pass's reused buffers (clipping, device triangles, vertex bytes).
    scratch: SceneScratch,
    /// The passes' working lists (performance phase 1c).
    pass: PassScratch,
    /// The lower-case material name of the last lookup ([`World3d::material`]).
    key: Vec<u8>,
    /// The fast path: `vtm play` draws the level's world groups
    /// with it; off (test mode, scenario runs, goldens) every request is the exact path's.
    fast: bool,
    /// A GPU silhouette drawn on the CPU for a device that cannot draw it (its texels).
    silhouette_texels: Vec<u8>,
    /// Ray tracing (engine extension, `raytracing`): the kinds of the location part's polygons (§8.3,
    /// by its id, and whether every group's material was known), the location they were made for and the previous
    /// frame's camera (a cut resets the denoiser's history).
    rt_groups: Vec<render::device::RtMaterial>,
    rt_kinds: Option<(u64, Vec<u8>, bool)>,
    rt_location: Option<u64>,
    rt_camera: Option<CameraFrame>,
    /// Ray tracing's own copy of the splat image (`lightblob`, §8.5) as texture [`RT_SPLAT_TEXTURE`], outside the
    /// scene's sequence of identifiers and the material cache, so that the identifiers and requests of the rendering
    /// without ray tracing are unchanged by it; released when ray tracing goes off.
    rt_splat: Option<TextureId>,
}

/// The texture identifier of ray tracing's splat image: below the UI's identifiers (`present.rs`, from 0x4000_0000)
/// and far above the scene's sequence (from [`FIRST_TEXTURE`]).
const RT_SPLAT_TEXTURE: TextureId = 0x3fff_fff0;

/// The camera cut of DLSS (`dlss` §5 "a camera cut": Q905 (m8-dlss)): between two frames the camera moved
/// more than this many world units or turned its forward axis by more than [`CUT_TURN_COS`].
const CUT_DISTANCE: f64 = 128.0;
/// The cosine of the largest turn of the forward axis between two frames that is not a cut (30°).
const CUT_TURN_COS: f64 = 0.866_025_403_784_438_6;

/// Whether the camera jumped between two frames (a cut: DLSS starts its history anew).
pub fn camera_cut(before: &CameraFrame, now: &CameraFrame) -> bool {
    let d = sub(now.pos, before.pos);
    let (a, b) = (before.forward, now.forward);
    let turn = dot(a, b) / (len(a) * len(b)).max(f64::MIN_POSITIVE);
    len(d) > CUT_DISTANCE || turn < CUT_TURN_COS || !turn.is_finite()
}

/// The draws of a world group: those drawn in the world pass and, for the classes of §7.5 held back, those of the
/// transparent batch.
#[derive(Default)]
pub(crate) struct GroupPasses {
    world: Vec<SceneDraw>,
    transparent: Vec<SceneDraw>,
}

impl World3d {
    pub fn new(data: Option<GameData>) -> World3d {
        World3d {
            data,
            materials: MaterialCache::default(),
            textures: HashMap::new(),
            images: HashMap::new(),
            lightmaps: HashMap::new(),
            lightmap_quality: 0,
            uploaded_quality: 0,
            location: None,
            next: FIRST_TEXTURE,
            anim: AnimState::default(),
            splats_left: render::world3d::splat::MAX_SPLATS,
            shadow_textures: Vec::new(),
            preloaded: 0,
            hd: None,
            hd_disabled: false,
            paused_hd: HashMap::new(),
            motion: Default::default(),
            scratch: SceneScratch::new(),
            pass: PassScratch::default(),
            key: Vec::new(),
            fast: false,
            silhouette_texels: Vec::new(),
            rt_groups: Vec::new(),
            rt_kinds: None,
            rt_location: None,
            rt_camera: None,
            rt_splat: None,
        }
    }

    /// The kind of each polygon of the location part, in the part's order (its
    /// sectors' groups in level-file order): 1 for an opaque polygon, 2 for a masked polygon, 0 for one left out of the scene
    /// for rays (sky windows, multi-layer, additive, alpha and transparent groups). Only materials the
    /// drawing has loaded already are read (nothing is loaded here, so that the scene's texture identifiers stay those
    /// of the rendering without ray tracing, §1 layer 3); a group whose material is not loaded yet counts as opaque
    /// for now, and the second value says whether every group's material was known.
    fn rt_world_kinds(&self, frame: &SceneFrame) -> (Vec<u8>, bool) {
        let mut out = Vec::new();
        let mut complete = true;
        for sector in &frame.location_world.sectors {
            for g in sector {
                let n = g.polygons.len();
                let kind = match g.kind {
                    location::GroupKind::World if g.flags & GROUP_TRANSPARENT == 0 => {
                        let opaque = match &g.material {
                            None => true,
                            Some(name) => match self.textures.get(&name.to_ascii_lowercase()) {
                                Some(Some(m)) => {
                                    let p = &m.material.props;
                                    if p.masked && m.mode.is_some() && !p.addblend {
                                        out.extend(std::iter::repeat_n(2, n));
                                        continue;
                                    }
                                    m.mode.is_some() && !(p.addblend || p.alpha)
                                }
                                // A material that does not load draws nothing: left out.
                                Some(None) => false,
                                None => {
                                    complete = false;
                                    true
                                }
                            },
                        };
                        u8::from(opaque)
                    }
                    _ => 0,
                };
                out.extend(std::iter::repeat_n(kind, n));
            }
        }
        // The ground below the houses throws no shadow.
        let ground = frame.location_world.ground.iter();
        out.extend(ground.flat_map(|p| std::iter::repeat_n(0, p.polygons.len())));
        (out, complete)
    }

    /// Ray tracing's splat image on the device as [`RT_SPLAT_TEXTURE`], loaded at the first frame that traces
    /// lights: the base image of material `lightblob` (resolved without the material cache's textures).
    fn rt_splat_texture(&mut self, dev: &mut dyn RenderDevice) -> Option<TextureId> {
        if self.rt_splat.is_some() {
            return self.rt_splat;
        }
        let d = self.data.as_ref()?;
        let (fs, res) = (&d.fs, &d.res);
        let mut scripts = |script: &[u8]| -> Option<Vec<Vec<u8>>> {
            let mut o = res.open_resource(fs, &Resource::Material(script))?;
            Some(read_lines(&mut o.stream))
        };
        let mut images = LookupImages::new(fs, res, TextureMode::Bits16);
        let base = self
            .materials
            .get_or_resolve(SPLAT_MATERIAL, &mut scripts, &mut images)?
            .material
            .base
            .clone()?;
        self.rt_splat = self.upload_image_with(dev, &base, Some(RT_SPLAT_TEXTURE));
        self.rt_splat
    }

    /// Ray tracing is off on the device: what the scene pass held for it goes.
    fn rt_release(&mut self, dev: &mut dyn RenderDevice) {
        if let Some(id) = self.rt_splat.take() {
            dev.release_texture(id);
        }
        self.rt_groups = Vec::new();
        self.rt_kinds = None;
        self.rt_location = None;
        self.rt_camera = None;
    }

    /// Ray tracing's start of the world view: a new location resets the scene for
    /// rays and the history, the location part's kinds once per part, then
    /// the frame's eye, view transform, shadows and lights (nearest to the eye first), the splat texture and the fog
    /// colour.
    fn rt_begin(
        &mut self,
        dev: &mut dyn RenderDevice,
        frame: &SceneFrame,
        arena: &FrameArena,
        view: &WorldView,
        mirrors: bool,
    ) {
        if self.rt_location != Some(frame.location) {
            dev.rt_reset();
            self.rt_location = Some(frame.location);
            self.rt_kinds = None;
            self.rt_camera = None;
        }
        if let Some((id, mark)) = arena.static_part() {
            // Made again while a group's material was not loaded yet (the device rebuilds its level structure only
            // when the kinds change).
            if self
                .rt_kinds
                .as_ref()
                .is_none_or(|(k, _, complete)| *k != id || !complete)
            {
                let (kinds, complete) = self.rt_world_kinds(frame);
                // Kinds that do not fit the part are not given (the device then takes every polygon).
                let fits = kinds.len() == mark.polygon_count();
                self.rt_kinds =
                    Some((id, if fits { kinds } else { Vec::new() }, complete || !fits));
            }
            if let Some((id, k, _)) = &self.rt_kinds
                && !k.is_empty()
            {
                if dev.rt_mode().lights() {
                    dev.rt_world_kinds(*id, k);
                    let mut groups = std::mem::take(&mut self.rt_groups);
                    groups.clear();
                    for g in frame.location_world.sectors.iter().flatten() {
                        let Some(kind) = k.get(g.polygons.indices().start).copied() else {
                            continue;
                        };
                        if g.polygons.is_empty() || kind == 0 || kind == 1 && !mirrors {
                            continue;
                        }
                        let mat = g
                            .material
                            .as_ref()
                            .and_then(|name| self.textures.get(&name.to_ascii_lowercase()))
                            .and_then(Option::as_ref);
                        let lm = g
                            .lightmaps
                            .first()
                            .filter(|_| frame.detail_flags & DETAIL_VERTEX_LIGHT == 0)
                            .filter(|_| !mat.is_some_and(|m| m.material.props.fullylit));
                        groups.push(render::device::RtMaterial {
                            polygons: g.polygons,
                            texture: mat.and_then(|m| m.texture(&self.anim)),
                            lightmap: lm
                                .filter(|_| mirrors)
                                .and_then(|r| self.lightmaps.get(&r.index).copied()),
                            level: lm.map_or(255, |r| frame.styles.level(r.style)),
                            offset: mat.map_or([0.; 2], |m| m.offset(&self.anim, 0)),
                        });
                    }
                    dev.rt_materials(arena, &groups, mirrors);
                    self.rt_groups = groups;
                } else if k.contains(&2) {
                    let opaque: Vec<_> = k.iter().map(|&kind| u8::from(kind == 1)).collect();
                    dev.rt_world_kinds(*id, &opaque);
                } else {
                    dev.rt_world_kinds(*id, k);
                }
            }
        }
        let eye = view.camera.pos;
        let near = |p: [f64; 3]| {
            let v = sub(p, eye);
            dot(v, v)
        };
        let mut shadows = frame.rt_shadows.clone();
        shadows.sort_by(|a, b| near(a.p).total_cmp(&near(b.p)));
        let mut lights: Vec<render::device::RtLight> = frame
            .dynamic_lights
            .iter()
            .map(|l| render::device::RtLight {
                pos: l.pos,
                intensity: f64::from(l.intensity),
                colour: l.colour.map(f64::from),
                carrier: l.carried.then_some(l.thing as u32),
            })
            .collect();
        lights.sort_by(|a, b| near(a.pos).total_cmp(&near(b.pos)));
        let splat = if dev.rt_mode().lights() {
            self.rt_splat_texture(dev)
        } else {
            None
        };
        let cut = self
            .rt_camera
            .is_some_and(|c| camera_cut(&c, &frame.camera));
        self.rt_camera = Some(frame.camera);
        let transform = render::world3d::scene::clip_matrix(
            &view.rect,
            &view.lens,
            &view.camera,
            dev.size(),
            eye,
        );
        dev.rt_world_begin(&render::device::RtFrame {
            eye,
            transform,
            shadows: &shadows,
            lights: &lights,
            splat_texture: splat,
            fog_colour: frame.fog.colour.map(|c| f32::from(c) / 255.0),
            defer_occlusion: frame.atmosphere.is_some(),
            reset: cut,
        });
    }

    /// Draws the world with the fast path where it can: `vtm play` always (no option, R8),
    /// `vtm bench` / `vtm run` with `--path fast`; off by default.
    pub fn with_fast_path(mut self, on: bool) -> World3d {
        self.fast = on;
        self.scratch.set_fast(on);
        self
    }

    pub fn has_hd(&self) -> bool {
        self.hd.is_some()
    }

    pub(crate) fn hd_active(&self) -> bool {
        self.has_hd() && !self.hd_disabled
    }

    fn release_paused_hd(&mut self, dev: &mut dyn RenderDevice) {
        for id in self.paused_hd.drain().filter_map(|(_, id)| id) {
            dev.release_texture(id);
        }
    }

    /// Keep HD uploads during a temporary comparison. Disabling HD from
    /// the menu or leaving the location releases the inactive textures.
    pub fn set_hd_disabled(&mut self, dev: &mut dyn RenderDevice, disabled: bool, paused: bool) {
        if self.hd.is_none() {
            return;
        }
        if disabled && !paused && !self.paused_hd.is_empty() {
            self.release_paused_hd(dev);
        }
        if disabled == self.hd_disabled {
            return;
        }
        self.hd_disabled = disabled;
        self.rt_release(dev);
        if paused {
            self.paused_hd = std::mem::take(&mut self.images);
        } else {
            for id in self.images.drain().filter_map(|(_, id)| id) {
                dev.release_texture(id);
            }
            if !disabled {
                self.images = std::mem::take(&mut self.paused_hd);
            }
        }
        self.textures.clear();
        self.preloaded = 0;
        dev.dlss_reset();
        dev.rt_reset();
    }

    /// Turns HD texture replacement on for the session; `None` keeps it off.
    pub fn with_hd(mut self, hd: Option<HdFolder>) -> World3d {
        self.hd = hd;
        self
    }

    fn new_id(&mut self) -> TextureId {
        let id = self.next;
        self.next += 1;
        id
    }

    /// The device material of a material name.
    fn material(
        &mut self,
        dev: &mut dyn RenderDevice,
        name: &[u8],
        frame: &SceneFrame,
    ) -> Option<Rc<MatTex>> {
        self.material_at(dev, name, frame.real_ms)
    }

    /// [`Self::material`] at the real time `real_ms` (the time a newly loaded material starts its animations).
    fn material_at(
        &mut self,
        dev: &mut dyn RenderDevice,
        name: &[u8],
        real_ms: u64,
    ) -> Option<Rc<MatTex>> {
        self.key.clear();
        self.key.extend(name.iter().map(u8::to_ascii_lowercase));
        if let Some(m) = self.textures.get(&self.key[..]) {
            return m.clone();
        }
        let key = self.key.clone();
        let r = self.load_material(dev, name, real_ms).map(Rc::new);
        self.textures.insert(key, r.clone());
        r
    }

    fn load_material(
        &mut self,
        dev: &mut dyn RenderDevice,
        name: &[u8],
        real_ms: u64,
    ) -> Option<MatTex> {
        let d = self.data.as_ref()?;
        let (fs, res) = (&d.fs, &d.res);
        let mut scripts = |script: &[u8]| -> Option<Vec<Vec<u8>>> {
            let mut o = res.open_resource(fs, &Resource::Material(script))?;
            Some(read_lines(&mut o.stream))
        };
        let mut images = LookupImages::new(fs, res, TextureMode::Bits16);
        let m = self
            .materials
            .get_or_resolve(name, &mut scripts, &mut images)?
            .material
            .clone();
        let mode = m
            .base_mode()
            .and_then(|i| MODE_NAMES.get(usize::from(i)).copied());
        if mode.is_none() && !m.multi {
            return None;
        }
        let base = m.base.as_ref().and_then(|i| self.image(dev, i));
        let frames = m.frames.iter().filter_map(|i| self.image(dev, i)).collect();
        let glow = m.glow.as_ref().and_then(|i| self.image(dev, i));
        let detail = m.detail.as_ref().and_then(|i| self.image(dev, i));
        let mut layers = [None; 4];
        if m.multi {
            for (slot, l) in layers.iter_mut().zip(&m.layers).take(m.layer_count) {
                if let LayerSource::Image(i) = &l.source {
                    *slot = self.image(dev, i);
                }
            }
        }
        if mode.is_some() && base.is_none() {
            return None;
        }
        Some(MatTex {
            surface: surfaces::of_material(name, &m),
            material: m,
            mode,
            base,
            frames,
            glow,
            detail,
            layers,
            key: name.to_ascii_lowercase(),
            loaded_real_ms: real_ms,
        })
    }

    /// Draws the character view of the menus ([`MenuView`]): the model's passes in the view's rectangle, cleared to
    /// the head views' colour with its depth, on the UI layer.
    pub fn render_menu_view(&mut self, dev: &mut dyn RenderDevice, v: &mut MenuView) {
        let mut arena = std::mem::take(&mut v.arena);
        arena.truncate(v.arena_built);
        let mut draws = Vec::new();
        for g in &v.groups {
            let Some(mat) = g
                .material
                .as_ref()
                .and_then(|m| self.material_at(dev, m, v.real_ms))
            else {
                continue;
            };
            self.model_passes(g, &mat, None, &mut arena, &mut draws);
        }
        let (w, h) = dev.size();
        let (sx, sy) = ui_scale(w, h);
        let view = WorldView {
            rect: CameraRect {
                x0: v.rect[0] * sx,
                y0: v.rect[1] * sy,
                x1: v.rect[2] * sx,
                y1: v.rect[3] * sy,
            },
            lens: v.lens,
            camera: v.camera,
            fog: SceneFog {
                mode: 0,
                near: 0.0,
                far: 0.0,
                colour: [0, 0, 0],
            },
            sky: None,
        };
        dev.set_layer(Layer::Ui);
        if let Err(e) =
            render_panel_view(dev, &view, Some(v.clear), &arena, &draws, &mut self.scratch)
        {
            log::error!("character view: {e}");
        }
        v.arena = arena;
    }

    /// The flat head pictures of §3.4 (rev 15, rev 16 "The quad"; Q116): each picture mapped whole onto its square by
    /// a UI quad of `2d` §4.1, vertices lower-left, lower-right, upper-right, upper-left with (u, v) (0, 0),
    /// (1, 0), (1, 1), (0, 1), diffuse white (grey 96 for a dead member) at full alpha, placed by the UI mapping
    /// and drawn with the UI state set. The
    /// picture is a portrait bitmap of the texture path ([`flat_head_image`]). A picture the install lacks is not
    /// drawn.
    fn draw_flat_heads(&mut self, dev: &mut dyn RenderDevice, flat: &[FlatHead]) {
        use render::device::{Argb, DrawCall, Viewport};
        use render::r2d::mapping::{Output, Shift};
        use render::r2d::quad::{
            PRIMITIVE, STRIDE, UI_Z, UiVertex, VERTICES, encode, vertex_format,
        };
        let (w, h) = dev.size();
        let out = Output::new(w, h);
        let mut first = true;
        for head in flat {
            let image = flat_head_image(&head.picture);
            let Some(tex) = self.image(dev, &image) else {
                continue;
            };
            if first {
                dev.set_viewport(Viewport {
                    x: 0,
                    y: 0,
                    w,
                    h,
                    min_z: 0.0,
                    max_z: 1.0,
                });
                render::r2d::frame::apply_states(dev, render::r2d::quad::StateClass::Ui);
                first = false;
            }
            let g = if head.dead { FLAT_HEAD_DEAD_GREY } else { 255 };
            let diffuse = Argb::new(255, g, g, g);
            let half = FLAT_HEAD_SIDE / 2.0;
            let (l, r) = (head.centre - half, head.centre + half);
            let (t, b) = (head.bottom - FLAT_HEAD_SIDE, head.bottom);
            let corner = |x: f32, y: f32, u: f32, v: f32| {
                let [px, py] = out.vertex(x, y, Shift::HalfPixel);
                UiVertex {
                    x: px,
                    y: py,
                    z: UI_Z,
                    rhw: 1.0,
                    diffuse,
                    u,
                    v,
                }
            };
            let vs = [
                corner(l, b, 0.0, 0.0),
                corner(r, b, 1.0, 0.0),
                corner(r, t, 1.0, 1.0),
                corner(l, t, 0.0, 1.0),
            ];
            dev.set_texture(0, Some(tex));
            dev.set_texture(1, None);
            let fmt = vertex_format();
            let bytes = encode(&vs);
            dev.draw(&DrawCall {
                primitive: PRIMITIVE,
                format: &fmt,
                stride: STRIDE,
                vertex_count: VERTICES,
                vertices: &bytes,
                indices: None,
            });
        }
    }

    /// The device texture of an image, uploaded once.
    fn image(&mut self, dev: &mut dyn RenderDevice, image: &ImageRef) -> Option<TextureId> {
        let key = image.name.to_ascii_lowercase();
        if let Some(t) = self.images.get(&key) {
            return *t;
        }
        let t = self.upload_image(dev, image);
        self.images.insert(key, t);
        t
    }

    fn upload_image(&mut self, dev: &mut dyn RenderDevice, image: &ImageRef) -> Option<TextureId> {
        self.upload_image_with(dev, image, None)
    }

    /// [`Self::upload_image`] as texture `id` when given (outside the scene's sequence of identifiers), else the next
    /// one of the sequence.
    fn upload_image_with(
        &mut self,
        dev: &mut dyn RenderDevice,
        image: &ImageRef,
        id: Option<TextureId>,
    ) -> Option<TextureId> {
        let d = self.data.as_ref()?;
        let (bytes, hd_key) = {
            let mut o = d
                .res
                .open_resource(&d.fs, &Resource::Texture(&image.name))?;
            // `hd textures` §3, §4: the key of the resolved member, only when HD replacement is on.
            let hd_key = self
                .hd
                .as_ref()
                .filter(|_| !self.hd_disabled)
                .and_then(|_| crate::hd::found_key(&d.res, &o.found));
            (read_all(&mut o.stream), hd_key)
        };
        let alpha4 = image.format == tga::PixelFormat::Argb4444;
        let tex = tga::decode_texture(
            &bytes,
            TextureOptions {
                alpha4,
                nomip: image.nomip,
            },
            TextureMode::Bits16,
            &MipSettings::default(),
        )?;
        // `hd textures` §5–§8: the original is built first; an HD file that passes §5 replaces its pixels only.
        let tex = match (&self.hd, hd_key, tga::Header::parse(&bytes)) {
            (Some(hd), Some(key), Some(header)) => {
                hd.texture(&key, &header, &tex, image.nomip).unwrap_or(tex)
            }
            _ => tex,
        };
        let first = tex.levels.first()?;
        let id = id.unwrap_or_else(|| self.new_id());
        let format = texel_format(tex.format);
        dev.create_texture(
            id,
            TextureDesc {
                width: first.width as u32,
                height: first.height as u32,
                levels: tex.levels.len() as u32,
                format,
            },
        )
        .ok()?;
        for (l, img) in tex.levels.iter().enumerate() {
            let _ = dev.upload_texture(
                id,
                l as u32,
                render::device::Rect {
                    x: 0,
                    y: 0,
                    w: img.width as u32,
                    h: img.height as u32,
                },
                &img.data,
            );
        }
        Some(id)
    }

    pub fn set_lightmap_quality(&mut self, step: u32) {
        self.lightmap_quality = step;
    }

    /// Keep material preloads and paused HD textures across lighting changes.
    /// The original mode remains lazy. Enhanced maps belong to the whole
    /// location, even when a mirror happens to be the first surface using one.
    fn prepare_lightmaps(&mut self, dev: &mut dyn RenderDevice, frame: &SceneFrame) {
        let moved = self.location != Some(frame.location);
        if !moved && self.uploaded_quality == self.lightmap_quality {
            return;
        }
        if moved {
            self.release_paused_hd(dev);
            self.location = Some(frame.location);
            self.preloaded = 0;
        } else {
            // Discard temporal history from the previous lighting.
            dev.dlss_reset();
            dev.rt_reset();
        }
        for (_, id) in self.lightmaps.drain() {
            dev.release_texture(id);
        }
        self.uploaded_quality = self.lightmap_quality;
        if self.lightmap_quality == 0 {
            return;
        }
        let start = std::time::Instant::now();
        lightmap::prepare_level(&frame.lightmaps, self.lightmap_quality, |index, image| {
            let id = self.new_id();
            match image.upload(dev, id) {
                Ok(()) => {
                    self.lightmaps.insert(index as u32, id);
                }
                Err(e) => log::warn!("lightmap {index}: reverting to original lighting ({e})"),
            }
        });
        log::info!(
            "baked lighting: enhanced {}/{} maps at step {} in {:?}",
            self.lightmaps.len(),
            frame.lightmaps.len(),
            self.lightmap_quality,
            start.elapsed()
        );
    }

    fn lightmap(
        &mut self,
        dev: &mut dyn RenderDevice,
        frame: &SceneFrame,
        i: u32,
    ) -> Option<TextureId> {
        if let Some(&id) = self.lightmaps.get(&i) {
            return Some(id);
        }
        let lm = frame.lightmaps.get(i as usize)?;
        let id = self.new_id();
        lightmap::upload(
            dev,
            id,
            u32::from(lm.width),
            u32::from(lm.height),
            &lm.cells,
        )
        .ok()?;
        self.lightmaps.insert(i, id);
        Some(id)
    }

    /// The passes of a world group, with the light splats of its polygons touched by dynamic lights. The
    /// group's polygons are a list of `arena`; the passes' changed copies and the splat fans are added to it.
    #[allow(clippy::too_many_arguments)]
    fn world_passes(
        &mut self,
        dev: &mut dyn RenderDevice,
        frame: &SceneFrame,
        g: &GroupDraw,
        mat: &MatTex,
        arena: &mut FrameArena,
        ps: &mut reuse::WorldPassScratch,
        out: &mut GroupPasses,
    ) {
        out.world.clear();
        out.transparent.clear();
        let refs = &mut ps.refs;
        refs.clear();
        for r in &g.lightmaps {
            if let Some(id) = self.lightmap(dev, frame, r.index) {
                refs.push((id, r.style, frame.styles.level(r.style)));
            }
        }
        let refs: &[(TextureId, u16, u8)] = refs;
        // §7.4 rev 27 (V57): flag 1 takes every lightmap of the masked, alpha and transparent groups (touched polygons
        // too) and the lightmap layers of a multi-layer group; flag 256 counts only the first reference of the untouched
        // polygons (those groups use only the first one anyway).
        let vertex = frame.detail_flags & DETAIL_VERTEX_LIGHT != 0;
        let first_steady = refs
            .first()
            .copied()
            .filter(|r| StyleLevels::steady(r.1))
            .filter(|_| !vertex);
        let tex = mat.texture(&self.anim);
        let polys = shifted(arena, g.polygons, mat.offset(&self.anim, 0));
        let push = |list: &mut Vec<SceneDraw>, mode: &'static str, textures, k, polygons| {
            list.push(SceneDraw::new(Class::World, mode, textures, polygons).with_tfactor(k));
        };
        let p = &mat.material.props;
        let Some(mode) = mat.mode else {
            // Multi-layer material: one pass per layer in layer order, held back as transparent. Each image
            // layer's pass adds its slide offset to the coordinates the image passes before it left (§14.2 rev 18,
            // `nam` §5.4 rev 2); the light-map layers add none.
            let mut layered = g.polygons;
            for (li, layer) in mat
                .material
                .layers
                .iter()
                .enumerate()
                .take(mat.material.layer_count)
            {
                let lmode = MODE_NAMES
                    .get(usize::from(layer.mode))
                    .copied()
                    .unwrap_or("rgb");
                match &layer.source {
                    LayerSource::Image(_) => {
                        layered = shifted(arena, layered, mat.offset(&self.anim, li));
                        push(
                            &mut out.transparent,
                            lmode,
                            [mat.layers[li], None],
                            TFACTOR_WHITE,
                            layered,
                        );
                    }
                    LayerSource::Lightmap if vertex => {}
                    LayerSource::LightAdd if vertex => {}
                    LayerSource::Lightmap => {
                        if let Some(r) = first_steady {
                            push(
                                &mut out.transparent,
                                lmode,
                                [Some(r.0), None],
                                TFACTOR_WHITE,
                                polys,
                            );
                        }
                    }
                    LayerSource::LightAdd => {
                        for r in refs.iter().filter(|r| !StyleLevels::steady(r.1) && r.2 > 0) {
                            push(
                                &mut out.transparent,
                                lmode,
                                [Some(r.0), None],
                                grey(r.2),
                                polys,
                            );
                        }
                    }
                    LayerSource::None => {}
                }
            }
            for d in &mut out.transparent {
                d.class = Class::Transparent;
            }
            return;
        };
        if p.addblend {
            push(&mut out.world, "rgb_add", [tex, None], TFACTOR_WHITE, polys);
            return;
        }
        if p.masked {
            match first_steady {
                Some(r) => push(
                    &mut out.world,
                    "maskedwall",
                    [tex, Some(r.0)],
                    TFACTOR_WHITE,
                    polys,
                ),
                None => push(
                    &mut out.world,
                    "rgb_masked",
                    [tex, None],
                    TFACTOR_WHITE,
                    polys,
                ),
            }
            return;
        }
        if p.fullylit {
            push(
                &mut out.world,
                "fullbright",
                [tex, None],
                TFACTOR_WHITE,
                polys,
            );
            return;
        }
        if p.alpha || g.flags & GROUP_TRANSPARENT != 0 {
            // §7.5: the transparent batch, then the detail and glow passes.
            match first_steady {
                Some(r) => push(
                    &mut out.transparent,
                    "alphalightmapped",
                    [tex, Some(r.0)],
                    TFACTOR_WHITE,
                    polys,
                ),
                None => push(
                    &mut out.transparent,
                    "rgba_texalpha",
                    [tex, None],
                    TFACTOR_WHITE,
                    polys,
                ),
            }
            self.extra_passes(mat, polys, &mut out.transparent, arena);
            for d in &mut out.transparent {
                d.class = Class::Transparent;
            }
            return;
        }
        if !matches!(mode, "rgb" | "rgb2sided") {
            push(&mut out.world, mode, [tex, None], TFACTOR_WHITE, polys);
            return;
        }
        // §7.4: single-texture materials. Split off the polygons touched by a dynamic light with their splats (the
        // fans in the arena, each with the index of its light; the touched polygons' indices in order).
        let touched_at = &mut ps.touched_at;
        touched_at.clear();
        let splats = &mut ps.splats;
        splats.clear();
        for pi in 0..polys.len() {
            let mut any = false;
            let key = g.sector.zip(g.surfaces.get(pi).copied());
            for (li, l) in frame.dynamic_lights.iter().enumerate() {
                if self.splats_left == 0 {
                    break;
                }
                let fan = match (&l.hits, key) {
                    (Some(hits), Some(k)) => hits
                        .get(&k)
                        .map(|h| arena.copy_polygon_map(polys, pi, splat_at_vertex(l, h))),
                    (Some(_), None) => None,
                    (None, _) => splat_vertex(l, arena.polygon(polys, pi), frame.camera.pos)
                        .map(|f| arena.copy_polygon_map(polys, pi, f)),
                };
                if let Some(f) = fan {
                    self.splats_left -= 1;
                    splats.push((li, f));
                    any = true;
                }
            }
            if any {
                touched_at.push(pi);
            }
        }
        // The untouched and the touched polygons, each in their order (the whole list when none is touched).
        let (untouched, touched) = if touched_at.is_empty() {
            (polys, Polys::EMPTY)
        } else {
            let mut next = 0;
            let untouched = arena.copy_select(polys, |i| {
                if touched_at.get(next) == Some(&i) {
                    next += 1;
                    false
                } else {
                    true
                }
            });
            (
                untouched,
                arena.copy_select(polys, |i| touched_at.contains(&i)),
            )
        };
        let lit = &mut ps.lit;
        lit.clear();
        lit.extend(refs.iter().filter(|r| r.2 > 0));
        // §7.4 rev 27 (V57): the touched polygons keep all their references; the untouched ones count none with flag 1
        // and only the first with flag 256.
        let refs_u = untouched_refs(refs, frame.detail_flags);
        let lit_u = &mut ps.lit_u;
        lit_u.clear();
        lit_u.extend(refs_u.iter().filter(|r| r.2 > 0));
        if !untouched.is_empty() {
            match (refs_u, lit_u.as_slice()) {
                ([], _) | (_, []) => {
                    push(&mut out.world, "rgb", [tex, None], TFACTOR_WHITE, untouched)
                }
                ([only], _) if only.2 == 255 => push(
                    &mut out.world,
                    "lightmappedwall",
                    [tex, Some(only.0)],
                    TFACTOR_WHITE,
                    untouched,
                ),
                (_, [first, rest @ ..]) => {
                    if first.2 == 255 {
                        push(
                            &mut out.world,
                            "(lightmap-only)",
                            [Some(first.0), None],
                            TFACTOR_WHITE,
                            untouched,
                        );
                    } else {
                        push(
                            &mut out.world,
                            "lightmap",
                            [Some(first.0), None],
                            grey(first.2),
                            untouched,
                        );
                    }
                    for r in rest {
                        push(
                            &mut out.world,
                            "lightmapadd",
                            [Some(r.0), None],
                            grey(r.2),
                            untouched,
                        );
                    }
                    push(
                        &mut out.world,
                        "fullmodulate",
                        [tex, None],
                        TFACTOR_WHITE,
                        untouched,
                    );
                }
            }
        }
        if !touched.is_empty() {
            match lit.as_slice() {
                [] if refs.is_empty() => push(
                    &mut out.world,
                    "(vertex-colour-only)",
                    [None, None],
                    TFACTOR_WHITE,
                    touched,
                ),
                [] => {}
                [first, rest @ ..] => {
                    push(
                        &mut out.world,
                        "lightmap",
                        [Some(first.0), None],
                        grey(first.2),
                        touched,
                    );
                    for r in rest {
                        push(
                            &mut out.world,
                            "lightmapadd",
                            [Some(r.0), None],
                            grey(r.2),
                            touched,
                        );
                    }
                }
            }
            // Ray tracing from Lights on: the device adds the splats' light itself
            // (with occlusion); the fans are made as before and the scene pass does not issue them (step 2 on).
            for &(li, fan) in splats.iter() {
                let material = &frame.dynamic_lights[li].material;
                let name: &[u8] = if material.is_empty() {
                    SPLAT_MATERIAL
                } else {
                    material
                };
                let st = self
                    .material(dev, name, frame)
                    .and_then(|m| m.texture(&self.anim));
                out.world.push(
                    SceneDraw::new(Class::Fan, "lightblob", [st, None], fan).replaced_from(2),
                );
            }
            push(
                &mut out.world,
                "fullmodulate",
                [tex, None],
                TFACTOR_WHITE,
                touched,
            );
        }
        self.extra_passes(mat, polys, &mut out.world, arena);
    }

    /// The detail and glow passes of §7.5 (after the passes of §7.4 and of *alpha* groups).
    fn extra_passes(
        &self,
        mat: &MatTex,
        polys: Polys,
        out: &mut Vec<SceneDraw>,
        arena: &mut FrameArena,
    ) {
        if let Some(d) = mat.detail {
            out.push(SceneDraw::new(
                Class::World,
                "detailmodulate",
                [Some(d), None],
                scaled(arena, polys, mat.material.detail_scale),
            ));
        }
        if let Some(gl) = mat.glow {
            let k = mat.glow_colour(&self.anim);
            if k & 0x00ff_ffff != 0 {
                out.push(
                    SceneDraw::new(Class::World, "solidglow", [Some(gl), None], polys)
                        .with_tfactor(k),
                );
            }
        }
    }

    /// The draw of a shadow: mode `shadow`, the silhouette image in a texture of its own (the frame's
    /// `used`-th), or the blob or drop material's image.
    ///
    /// Performance phase 2a: the image is uploaded only when that texture does not hold it already (an image of the
    /// same identity has the same texels, so every draw samples what it sampled before; R4). The uploads happen while
    /// the frame's draws are being listed, before its first scene draw, so no pending draw uses the texture and the
    /// render pass is not cut.
    fn shadow_draw(
        &mut self,
        dev: &mut dyn RenderDevice,
        frame: &SceneFrame,
        g: &GroupDraw,
        used: &mut usize,
    ) -> Option<SceneDraw> {
        let tex = match &g.image {
            Some(image) => {
                if *used >= self.shadow_textures.len() {
                    let id = self.new_id();
                    let side = render::world3d::shadow::IMAGE_SIDE as u32;
                    dev.create_texture(
                        id,
                        TextureDesc {
                            width: side,
                            height: side,
                            levels: 1,
                            format: render::device::TexelFormat::R5G6B5,
                        },
                    )
                    .ok()?;
                    self.shadow_textures.push((id, None));
                }
                let (id, held) = &mut self.shadow_textures[*used];
                let id = *id;
                *used += 1;
                if *held != Some(image.id) {
                    *held = None;
                    // The fast path: the device draws the image from its
                    // triangles; a device that cannot gets it drawn on the CPU (the same image as the exact path's).
                    let drawn = image.gpu && dev.draw_silhouette(id, &image.tris);
                    if !drawn {
                        let texels = if image.gpu {
                            render::world3d::shadow::silhouette_into(
                                &image.tris,
                                &mut self.silhouette_texels,
                            );
                            &self.silhouette_texels
                        } else {
                            &image.texels
                        };
                        let side = render::world3d::shadow::IMAGE_SIDE as u32;
                        dev.upload_texture(
                            id,
                            0,
                            render::device::Rect {
                                x: 0,
                                y: 0,
                                w: side,
                                h: side,
                            },
                            texels,
                        )
                        .ok()?;
                    }
                    *held = Some(image.id);
                }
                Some(id)
            }
            None => {
                let name = g.material.as_ref()?;
                self.material(dev, name, frame)?.texture(&self.anim)
            }
        };
        // Ray tracing: a silhouette's fans (it has an image; the blob and drop forms
        // have none) are replaced from step 1 on.
        let replaced = if g.image.is_some() { 1 } else { 0 };
        Some(
            SceneDraw::new(Class::Shadow, "shadow", [tex, None], g.polygons)
                .with_object(g.thing.map(|t| t as u64))
                .replaced_from(replaced),
        )
    }

    /// The passes of a model group or a sky layer: the base pass in the material's base mode (another one
    /// while the thing fades; left out under SHELLONLY), or the layers of a multi-layer material, then the shell pass
    /// with `shell` (its material, level alpha and SHELLONLY), then the tint pass.
    ///
    /// Rev 18: the drawing starts from the model's texture coordinates and
    /// each pass adds its slide offset to the coordinates the passes before it left: layer k of a multi-layer material
    /// is drawn at the offsets of layers 0 … k together (a layer that is no pass, a light-map layer, adds none), the
    /// shell pass adds its material's layer-0 offset to that, and the tint pass is drawn where the passes before it
    /// left the coordinates.
    fn model_passes(
        &self,
        g: &GroupDraw,
        mat: &MatTex,
        shell: Option<(&MatTex, Option<u8>, bool)>,
        arena: &mut FrameArena,
        out: &mut Vec<SceneDraw>,
    ) {
        let first = out.len();
        let mut polys = g.polygons;
        let base = !shell.is_some_and(|s| s.2);
        // §8.1 pass 1 rev 20: while the alpha is 0 (or not a number) the base pass is not drawn; the passes after it
        // are made as at any other alpha (the base pass's slide offsets stay in the coordinates they are drawn at).
        let visible = g.look.pass_alpha() > 0.0;
        match mat.mode {
            _ if !base => {}
            Some(mode) => {
                polys = shifted(arena, polys, mat.offset(&self.anim, 0));
                let fading = g.look.pass_alpha() < 1.0 && g.class == Class::Model;
                if visible {
                    out.push(SceneDraw::new(
                        if fading { Class::ModelTint } else { g.class },
                        if fading {
                            render::world3d::modes::fading(mode)
                        } else {
                            mode
                        },
                        [mat.texture(&self.anim), None],
                        polys,
                    ));
                }
            }
            None => {
                for (li, layer) in mat
                    .material
                    .layers
                    .iter()
                    .enumerate()
                    .take(mat.material.layer_count)
                {
                    if !matches!(layer.source, LayerSource::Image(_)) {
                        continue;
                    }
                    let lmode = MODE_NAMES
                        .get(usize::from(layer.mode))
                        .copied()
                        .unwrap_or("rgb");
                    polys = shifted(arena, polys, mat.offset(&self.anim, li));
                    if visible {
                        out.push(SceneDraw::new(
                            g.class,
                            lmode,
                            [mat.layers[li], None],
                            polys,
                        ));
                    }
                }
            }
        }
        // Pass 2: the shell, the same triangles with the mode and image of the shell material's first layer, its
        // slide offset added to the coordinates pass 1 left (rev 18); the level ⌊level × 255⌋ replaces every vertex's
        // diffuse alpha and the texture factor is left as it was (rev 16, Q115); none while the level is 0. The
        // replaced alpha and the slide offset stay in the vertices for the tint pass of the same drawing.
        if let Some((sm, Some(alpha), _)) = shell {
            let (mode, texture) = match sm.mode {
                Some(mode) => (Some(mode), sm.texture(&self.anim)),
                None => (
                    sm.material
                        .layers
                        .first()
                        .and_then(|l| MODE_NAMES.get(usize::from(l.mode)).copied()),
                    sm.layers[0],
                ),
            };
            if let Some(mode) = mode {
                let shell_polys = shelled(arena, polys, sm.offset(&self.anim, 0), alpha);
                let draw = SceneDraw::new(g.class, mode, [texture, None], shell_polys);
                // A glowing shell only adds its light. Were its pixels a lamp's, a fading body would show the
                // picture of the wall behind it as if that shone.
                let glows = sm.surface.kind == render::surface::SurfaceKind::Glow;
                out.push(if glows {
                    draw
                } else {
                    draw.with_surface(sm.surface)
                });
                polys = shell_polys;
            }
        }
        if let (Some([r, gr, b]), Class::Model) = (g.look.tint, g.class) {
            let k = 0xff00_0000 | u32::from(r) << 16 | u32::from(gr) << 8 | u32::from(b);
            out.push(
                SceneDraw::new(Class::ModelTint, "full_addconstant", [None, None], polys)
                    .with_tfactor(k),
            );
        }
        // DLSS's motion vectors find the previous frame's draws of the same thing. The sky is no surface.
        let object = g.thing.map(|t| t as u64);
        let surface = (g.class != Class::Sky).then_some(mat.surface);
        for d in &mut out[first..] {
            d.object = object;
            d.hangs = g.look.hangs;
            d.surface = d.surface.or(surface).map(|s| render::surface::Surface {
                figure: s.figure || g.look.figure,
                ..s
            });
        }
    }

    /// Draws the frame's scene. The passes' lists are added to the frame's arena after the build's
    /// lists (those of an earlier drawing of the same frame dropped first).
    pub fn render(&mut self, dev: &mut dyn RenderDevice, frame: &mut SceneFrame, hud_open: bool) {
        let mut arena = std::mem::take(&mut frame.arena);
        arena.truncate(frame.arena_built);
        // The fast path follows each polygon's copy back to the level geometry (from this frame's passes on; the
        // arena keeps it for the next build). Off nothing is recorded.
        arena.set_origin_tracking(self.fast);
        self.render_frame(dev, frame, &mut arena, hud_open);
        frame.arena = arena;
    }

    /// [`World3d::render`] with the frame's arena taken out of the frame.
    fn render_frame(
        &mut self,
        dev: &mut dyn RenderDevice,
        frame: &SceneFrame,
        arena: &mut FrameArena,
        hud_open: bool,
    ) {
        let mut ps = std::mem::take(&mut self.pass);
        self.render_frame_with(dev, frame, arena, hud_open, &mut ps);
        self.pass = ps;
    }

    /// [`World3d::render_frame`] with the passes' working lists `ps`.
    fn render_frame_with(
        &mut self,
        dev: &mut dyn RenderDevice,
        frame: &SceneFrame,
        arena: &mut FrameArena,
        hud_open: bool,
        ps: &mut PassScratch,
    ) {
        // DLSS: after a location change (a load starts its location as well) or a camera cut the
        // next evaluation is a reset and the motion vectors start from no previous frame.
        if dev.motion_wanted() {
            let cut = self
                .motion
                .previous_view()
                .is_some_and(|p| camera_cut(&p.camera, &frame.camera));
            if self.location != Some(frame.location) || cut {
                self.motion.reset();
                dev.dlss_reset();
            }
        } else {
            self.motion.reset();
        }
        self.prepare_lightmaps(dev, frame);
        // §14.2 rev 19: a discarded material is loaded anew at its next use, its animations from the start.
        for key in &frame.discarded {
            self.textures.remove(key);
            self.anim.slides.remove(key);
            self.anim.scripted.remove(key);
        }
        // `load` §3.2: the materials of the location start, resolved (with their images) before its first frame is
        // drawn; those added later (created things, shells) before the next frame.
        let names: Vec<Vec<u8>> = frame.preload.get(self.preloaded..).unwrap_or(&[]).to_vec();
        for name in &names {
            self.material(dev, name, frame);
        }
        self.preloaded = frame.preload.len();
        // `natives codex` §13.1: the scripts' material requests since the last frame drawn, in call order, on the
        // materials loaded by now.
        let requests = std::mem::take(&mut *frame.material_requests.borrow_mut());
        for r in &requests {
            self.anim.request(r, &self.textures, frame.real_ms);
        }
        self.splats_left = render::world3d::splat::MAX_SPLATS;
        if !dev.rt_mode().is_on() && (self.rt_splat.is_some() || self.rt_location.is_some()) {
            self.rt_release(dev);
        }
        let (w, h) = dev.size();
        self.scratch.sight = frame.sight;
        let output_rect = world_rect(w, h, frame.view);
        if frame.world {
            dev.begin_world_image();
            dev.expect_atmosphere(frame.atmosphere.is_some());
        }
        let (rw, rh) = dev.size();
        let mut view = WorldView {
            rect: world_rect(rw, rh, frame.view),
            lens: Lens {
                fov_deg: frame.fov,
                near: NEAR,
                far: frame.far,
            },
            camera: frame.camera,
            fog: frame.fog,
            sky: None,
        };
        // §5.1: the walk of this view gives the order of the sectors' world groups and their narrowing. A frame
        // built without a walk of this view keeps its groups in build order, not narrowed.
        let walk = frame.walks.iter().find(|w| w.view == output_rect);
        // Keep the frame builder's sector order and scale portal clipping
        // rectangles along with the supersampled projection.
        let scaled;
        let walk = if let Some(old) = walk
            && view.rect != output_rect
        {
            let sx = rw as f32 / w as f32;
            let sy = rh as f32 / h as f32;
            scaled = ViewWalk {
                view: view.rect,
                list: old
                    .list
                    .iter()
                    .map(|(i, r)| {
                        (
                            *i,
                            CameraRect {
                                x0: r.x0 * sx,
                                x1: r.x1 * sx,
                                y0: r.y0 * sy,
                                y1: r.y1 * sy,
                            },
                        )
                    })
                    .collect(),
            };
            Some(&scaled)
        } else {
            walk
        };
        draw_order(frame, walk, &mut ps.by_sector, &mut ps.order);
        let order = std::mem::take(&mut ps.order);
        // §11: the sky is clipped to the union of the sky-window bounds (narrowing sets no viewport, §3.1).
        if frame.draws.iter().any(|g| g.class == Class::Sky) {
            view.sky = sky_rect_in(
                &view.camera,
                &view.rect,
                &view.lens,
                walk_windows(arena, &frame.sky_windows, walk),
                &mut ps.window,
            )
            .map(|rect| SkyView { rect, far: SKY_FAR });
        }
        let world = &mut ps.world;
        let sky = &mut ps.sky;
        let things = &mut ps.things;
        let particles = &mut ps.particles;
        world.clear();
        sky.clear();
        things.clear();
        particles.clear();
        // Sorted things (depth, thing, their passes in `sorted_draws`) and the held-back transparent world groups
        // (sort key, their passes in `transparent_draws`).
        let sorted = &mut ps.sorted;
        let sorted_draws = &mut ps.sorted_draws;
        let transparent = &mut ps.transparent;
        let transparent_draws = &mut ps.transparent_draws;
        sorted.clear();
        sorted_draws.clear();
        transparent.clear();
        transparent_draws.clear();
        let mut passes = std::mem::take(&mut ps.passes);
        let mut shadows_used = 0usize;
        // Ray tracing at Ultra: a reflective group's passes show the mirror class in the G-buffer. On the lower steps
        // the group takes shadows and light as the other walls and floors do.
        let mirrors = dev.rt_mode().reflections();
        for g in order.iter().map(|&i| &frame.draws[i]) {
            // The original picture ends with the level.
            if frame.atmosphere.is_none() && g.class == Class::World && g.sector.is_none() {
                continue;
            }
            // The authored daylight shafts are fixed translucent wedges.
            if frame.atmosphere.is_some()
                && g.material
                    .as_ref()
                    .is_some_and(|m| m.eq_ignore_ascii_case(b"general\\lightvolume"))
            {
                continue;
            }
            if g.class == Class::Shadow {
                if let Some(d) = self.shadow_draw(dev, frame, g, &mut shadows_used) {
                    things.push(d);
                }
                continue;
            }
            let Some(mat) = g
                .material
                .as_ref()
                .and_then(|m| self.material(dev, m, frame))
            else {
                continue;
            };
            match g.class {
                Class::World => {
                    self.world_passes(dev, frame, g, &mat, arena, &mut ps.wp, &mut passes);
                    // Every pass of the group shows the same surface; the fans of moving lights only light it.
                    let surface = surfaces::of_group(mat.surface, &mat.material, g.flags);
                    for d in passes.world.iter_mut().chain(passes.transparent.iter_mut()) {
                        if d.class != Class::Fan {
                            d.surface = Some(surface);
                        }
                    }
                    if mirrors && g.flags & GROUP_REFLECTIVE != 0 {
                        for d in passes.world.iter_mut().chain(passes.transparent.iter_mut()) {
                            *d = d.with_rt(render::device::RtSurface::Mirror);
                        }
                    }
                    // §7.5: alpha and multi-layer materials and the transparent flags hold a group back for the
                    // transparent batch, unless flag 0x4000000 keeps it in the normal pass.
                    let held = (mat.mode.is_none()
                        || mat.material.props.alpha
                        || g.flags & GROUP_TRANSPARENT != 0)
                        && g.flags & GROUP_KEEP_NORMAL == 0;
                    if held {
                        passes.world.append(&mut passes.transparent);
                        std::mem::swap(&mut passes.world, &mut passes.transparent);
                        for d in &mut passes.transparent {
                            d.class = Class::Transparent;
                        }
                    } else {
                        for mut d in passes.transparent.drain(..) {
                            d.class = Class::World;
                            passes.world.push(d);
                        }
                        // §2 step 3, §7.4, §13.3 (rev 9): the marks of the group's drawn polygons (those the facing
                        // test kept), as fans in their material's base mode, after the group's last pass (both of its
                        // lists when a dynamic light touches it), newest piece first. Groups held back for the sorted
                        // transparent batch draw no marks. Rev 10: a receiving polygon wholly outside one plane of
                        // the view (its own corners) is not taken and its pieces are not drawn; the pieces of a taken
                        // polygon are clipped like world polygons.
                        let group_clip = walk
                            .zip(g.sector)
                            .and_then(|(w, s)| w.rect_of(s))
                            .and_then(|r| narrowing(&r, &view.rect));
                        let mut marks: Vec<&MarkDraw> = frame
                            .marks
                            .iter()
                            .filter(|m| {
                                g.sector == Some(m.sector)
                                    && g.surfaces
                                        .iter()
                                        .position(|&s| s == m.surface)
                                        .and_then(|pi| arena.get(g.polygons, pi))
                                        .is_some_and(|poly| {
                                            !render::world3d::scene::polygon_culled(
                                                &view, group_clip, poly,
                                            )
                                        })
                            })
                            .collect();
                        marks.sort_by_key(|m| std::cmp::Reverse(m.seq));
                        for m in marks {
                            let Some(mm) = self.material(dev, &m.material, frame) else {
                                continue;
                            };
                            if let Some(mode) = mm.mode {
                                passes.world.push(SceneDraw::new(
                                    Class::Fan,
                                    mode,
                                    [mm.texture(&self.anim), None],
                                    m.fan,
                                ));
                            }
                        }
                    }
                    // §5.1 step 6: the passes of a group drawn with its sector (splats included) are clipped to
                    // the sector's rectangle. Rev 8: groups held back for the transparent batch are clipped
                    // and projected the same way when their sector is drawn and kept so (drawn after the things,
                    // outside the sector loop), their sort key taken from the clipped vertices.
                    let clip = walk
                        .zip(g.sector)
                        .and_then(|(w, s)| w.rect_of(s))
                        .and_then(|r| narrowing(&r, &view.rect));
                    world.extend(passes.world.drain(..).map(|d| d.with_clip(clip)));
                    if !passes.transparent.is_empty() {
                        let start = transparent_draws.len();
                        transparent_draws
                            .extend(passes.transparent.drain(..).map(|d| d.with_clip(clip)));
                        let held = &transparent_draws[start..];
                        transparent.push((
                            min_depth(&view, arena, held, &mut self.scratch),
                            start..transparent_draws.len(),
                        ));
                    }
                }
                Class::Sky => {
                    if view.sky.is_some() {
                        self.model_passes(g, &mat, None, arena, sky);
                    }
                }
                Class::Particle => {
                    // §13.4, diffuse the particle colours: an emitter's draw in the material's mode for particles
                    // ([`particle_passes`]), a queued effect's in its base mode.
                    let object = g.thing.map(|t| t as u64);
                    let emitter_draw = g.flags & PARTICLE_EMITTER_DRAW != 0;
                    if g.flags == MARK_DRAW {
                        particles.push(SceneDraw::new(
                            Class::Particle,
                            "blendparticle",
                            [mat.texture(&self.anim), None],
                            g.polygons,
                        ));
                        continue;
                    }
                    if g.flags == BLADE_DRAW {
                        // Additive, depth-tested, no depth write or backface culling.
                        particles.push(SceneDraw::new(
                            Class::Particle,
                            "addparticle",
                            [mat.texture(&self.anim), None],
                            g.polygons,
                        ));
                    } else if emitter_draw {
                        // Appended after the draws so far; each carries the emitter's thing (DLSS's motion vectors).
                        let made_before = particles.len();
                        particle_passes(&mat, &self.anim, g.polygons, arena, particles);
                        for pass in particles.iter_mut().skip(made_before) {
                            pass.object = object;
                        }
                    } else if let Some(mode) = mat.mode {
                        particles.push(
                            SceneDraw::new(
                                Class::Particle,
                                mode,
                                [mat.texture(&self.anim), None],
                                g.polygons,
                            )
                            .with_object(object),
                        );
                    }
                }
                _ => {
                    let shell = g.shell.as_ref().and_then(|sh| {
                        let m = self.material(dev, &sh.material, frame)?;
                        Some((
                            m,
                            render::world3d::effects::shell_alpha(sh.level),
                            sh.shell_only,
                        ))
                    });
                    let shell = shell.as_ref().map(|(m, a, o)| (&**m, *a, *o));
                    // §12 (rev 24 §8): sorted by the thing's alpha, not the effective alpha of the passes.
                    if g.look.alpha < 1.0 || g.look.sorted {
                        let t = g.thing.unwrap_or(usize::MAX);
                        self.model_passes(g, &mat, shell, arena, sorted_draws);
                        let end = sorted_draws.len();
                        match sorted.last_mut() {
                            Some(last) if last.1 == t => last.2.end = end,
                            _ => {
                                let start = sorted.last().map_or(0, |l| l.2.end);
                                sorted.push((g.depth, t, start..end));
                            }
                        }
                    } else {
                        self.model_passes(g, &mat, shell, arena, things);
                    }
                }
            }
        }
        // §12: sorted things farthest first; transparent world groups by the smallest z of their clipped polygons,
        // smallest first.
        sorted.sort_by(|a, b| b.0.total_cmp(&a.0));
        transparent.sort_by(|a, b| a.0.total_cmp(&b.0));
        ps.passes = passes;
        let draws = &mut ps.draws;
        draws.clear();
        draws.extend_from_slice(world);
        draws.extend_from_slice(sky);
        draws.extend_from_slice(things);
        for s in sorted.iter() {
            draws.extend_from_slice(&sorted_draws[s.2.clone()]);
        }
        for t in transparent.iter() {
            draws.extend_from_slice(&transparent_draws[t.1.clone()]);
        }
        draws.extend_from_slice(particles);
        let draws: &[SceneDraw] = draws;
        // The world view is the scene layer (the multisampled target with anti-aliasing on); the head view and the
        // flat head pictures after it are 2D-layer portraits.
        // `startup loop` §5.1: in mode *covered* the world is not drawn (no viewport, no depth clear); the
        // back buffer keeps what the last world frame left there. With DLSS on the world view
        // also gives its motion vectors; a frame that does not draw the world leaves the motion history as it was.
        if frame.world {
            // `console` rev 8 §7.2: the counters of this world drawing for the frame-rate line.
            count_world_draw(
                arena,
                order.iter().map(|&i| &frame.draws[i]),
                &mut ps.counted,
            );
            dev.set_layer(Layer::Scene);
            // Ray tracing: the world view's draws write the G-buffer between its
            // start and end; only the fast path traces (the exact path's device never has a step on).
            let rt_on = self.fast && dev.rt_mode().is_on();
            if rt_on {
                let mirrors = dev.rt_mode().reflections()
                    && draws
                        .iter()
                        .any(|d| d.rt_surface() == render::device::RtSurface::Mirror);
                self.rt_begin(dev, frame, arena, &view, mirrors);
            } else if self.fast && frame.atmosphere.is_some() {
                // Without ray tracing the light and air passes get the surfaces of the picture from a buffer of
                // their own. The original picture has no use for it and does not pay for it.
                dev.surfaces_begin();
            }
            let clear = frame
                .clear_colour
                .or_else(|| frame.atmosphere.is_some().then_some([12, 11, 15]))
                .map(|[r, g, b]| render::device::Argb { a: 0, r, g, b });
            let mut draw_world = |dev: &mut dyn RenderDevice, draws: &[SceneDraw], retry: bool| {
                if retry {
                    self.motion.reset();
                    dev.dlss_reset();
                }
                let drawn = if dev.motion_wanted() {
                    render::world3d::scene::render_world_view_cleared_motion(
                        dev,
                        &view,
                        clear,
                        arena,
                        draws,
                        &mut self.motion,
                        &mut self.scratch,
                    )
                } else {
                    render_world_view_cleared(dev, &view, clear, arena, draws, &mut self.scratch)
                };
                if let Err(e) = drawn {
                    log::error!("scene pass: {e}");
                }
            };
            draw_world(dev, draws, false);
            if rt_on {
                dev.rt_world_end();
                if !dev.rt_mode().is_on() {
                    // Only replay the prepared world. The UI, scene animation, simulation and
                    // material requests run once. Off restores all skipped silhouettes and splats.
                    draw_world(dev, draws, true);
                    self.rt_release(dev);
                }
            }
            if let Some(light) = &frame.atmosphere {
                dev.illuminate_room(light, &view);
            }
            let vp = output_rect.device_viewport();
            dev.finish_world_image([vp.x, vp.y, vp.w, vp.h]);
            view.rect = output_rect;
            outline::draw(dev, frame, &view, arena);
        }
        dev.set_layer(Layer::Ui);
        // §2 step 8, §3.4: the status-bar head view, cleared to colour [0, 0, 0, 1] and depth every frame, with the
        // heads of the party lit by the two head lights.
        if hud_open || frame.heads_advancement {
            let heads = &mut ps.heads;
            heads.clear();
            for g in &frame.heads {
                let Some(mat) = g
                    .material
                    .as_ref()
                    .and_then(|m| self.material(dev, m, frame))
                else {
                    continue;
                };
                self.model_passes(g, &mat, None, arena, heads);
            }
            let (rect, lens) = if frame.heads_advancement {
                (advancement_head_rect(w, h), ADVANCEMENT_LENS)
            } else {
                (portrait_rect(w, h), PORTRAIT_LENS)
            };
            let portrait = WorldView {
                rect,
                lens,
                camera: head_camera(),
                fog: SceneFog {
                    mode: 0,
                    near: 0.0,
                    far: 0.0,
                    colour: [0, 0, 0],
                },
                sky: None,
            };
            if let Err(e) = render_panel_view(
                dev,
                &portrait,
                Some(PANEL_CLEAR),
                arena,
                heads,
                &mut self.scratch,
            ) {
                log::error!("portrait view: {e}");
            }
            // §3.4 rev 15: with "3d ui heads" off the cleared view shows the flat pictures instead.
            if let Some(flat) = &frame.flat_heads {
                self.draw_flat_heads(dev, flat);
            }
        }
        // §14.2: the material animations advance at the end of the frame's world drawing (none in mode *covered*,
        // VERIFICATION Q462).
        if frame.world {
            self.anim.advance(frame, &self.textures);
        }
        ps.order = order;
    }
}

/// The order in which a frame's draws are taken: with a walk, the world groups sector by sector in the
/// walk's list order (each sector's groups in level-file order; groups of sectors the walk does not list are not
/// drawn), then every other draw in build order; without one, build order.
fn draw_order(
    frame: &SceneFrame,
    walk: Option<&ViewWalk>,
    by_sector: &mut HashMap<usize, Vec<usize>>,
    out: &mut Vec<usize>,
) {
    out.clear();
    let Some(walk) = walk else {
        out.extend(0..frame.draws.len());
        return;
    };
    // Each sector's groups (the lists kept from frame to frame, emptied); `usize::MAX` holds the other draws.
    for v in by_sector.values_mut() {
        v.clear();
    }
    for (i, g) in frame.draws.iter().enumerate() {
        let key = match (g.class, g.sector) {
            (Class::World, Some(s)) => s,
            _ => usize::MAX,
        };
        by_sector.entry(key).or_default().push(i);
    }
    for (s, _) in &walk.list {
        if let Some(v) = by_sector.get(s) {
            out.extend_from_slice(v);
        }
    }
    if let Some(rest) = by_sector.get(&usize::MAX) {
        out.extend_from_slice(rest);
    }
}

/// The sort key of a transparent world group: the smallest device z of its clipped polygons.
fn min_depth(
    view: &WorldView,
    arena: &FrameArena,
    draws: &[SceneDraw],
    scratch: &mut SceneScratch,
) -> f64 {
    draws
        .first()
        .map(|d| {
            render::world3d::scene::device_triangles_clipped(
                view, d.clip, arena, d.polygons, scratch,
            )
            .iter()
            .flatten()
            .map(|v| f64::from(v.z))
            .fold(f64::INFINITY, f64::min)
        })
        .unwrap_or(f64::INFINITY)
}
