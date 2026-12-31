//! The scene pass of the world view.
//!
//! The caller passes plain data: the view's camera rectangle, lens and camera, the scene's fog, and the draws of the frame in
//! their order, each with its class, its material mode, the texture ids of the two stages and its world
//! polygons. This module projects and clips the polygons on the CPU, sets the device states of each
//! mode and the fog state and issues the requests to a `RenderDevice`. The wgpu device of `wgpu_device.rs`
//! executes the requests; the tests record them and need no GPU. Keeping the inputs as plain data means this crate
//! does not depend on the game's world or camera types.
//!
//! The caller brackets the frame with `begin_scene` / `end_scene`, and runs the panel views (§2 step 8,
//! [`render_panel_view`]) and the UI with their own calls. Sky layers (class `Sky`, §11) are projected
//! with the view's sky lens and narrowed rectangle ([`SkyView`]) and drawn without depth writes; a draw's texture
//! factor (`× K` of §7.4, the tint of §8.1) is set before it when it changes. Mirrors, shadows, splats, marks
//! and particles need no special handling here: they are draws of their own modes.
//!
//! The draws' polygons are lists in the frame's [`FrameArena`] (`super::arena`); the pass reuses the buffers of a
//! [`SceneScratch`] for clipping, the device triangles and their bytes, so drawing a frame allocates nothing for them
//! once the buffers have grown (performance phase 1b, `rules`; the requests are unchanged).

use thiserror::Error;

use super::arena::{FrameArena, Polys, Uv0};
use super::census::Class;
use super::facing;
use super::fog::{FogRecord, SceneFog, setup_records};
use super::modes::{self as m, DeviceModes, Mode};
use super::motion::PrevPolygons;
use super::projection::{CameraFrame, CameraRect, Lens, clip_coords};
use crate::device::{
    self as dev, Argb, ClearFlags, DrawCall, FastDraw, FastPolys, FastVertex, Primitive,
    RenderDevice, RenderState, RtSurface, StageState, TacticalSight, TextureId, VertexFormat,
    Viewport,
};
use crate::surface::Surface;

/// Bytes of one device vertex: position (16), diffuse (4) and two texture coordinate sets (16).
pub const DEVICE_VERTEX_BYTES: usize = 36;

/// The mode states that `DeviceModes::apply` reports as changed, except the fog ones (handled from the scene).
const DEVICE_STATE_NAMES: [&str; 10] = [
    "blend",
    "alpha_test",
    "zfunc",
    "zwrite",
    "zbias",
    "cull",
    "stage0",
    "stage1",
    "address0",
    "mip0",
];

/// One vertex of a world polygon: the world position, the diffuse colour as a D3DCOLOR word (A·2²⁴ + R·2¹⁶ + G·2⁸ +
/// B, §7.1) and the two texture coordinate sets (set 0 the material, set 1 the lightmap).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldVertex {
    pub pos: [f64; 3],
    pub diffuse: u32,
    pub uv: [[f32; 2]; 2],
}

/// A draw of the frame: a census class, a mode name of `modes::MODES`, the texture ids of stage 0 and stage 1, the
/// texture factor and its convex polygons (a list of the frame's [`FrameArena`]), each fanned from its first vertex.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneDraw {
    pub class: Class,
    pub mode: &'static str,
    pub textures: [Option<TextureId>; 2],
    /// The texture factor as a D3DCOLOR word (A·2²⁴ + R·2¹⁶ + G·2⁸ + B): the grey (255, v, v, v) of a lightmap pass,
    /// the tint colour of a tint pass, the glow colour of a glow pass; white otherwise.
    pub tfactor: u32,
    pub polygons: Polys,
    /// The narrowed camera rectangle the draw is clipped to (§3.1, §5.1: the rectangle through which a world
    /// group's sector is seen); `None` for the view's rectangle. Narrowing sets no device viewport.
    pub clip: Option<CameraRect>,
    /// What the draw shows, for the motion vectors of DLSS: the thing (or
    /// other object) whose vertices these are, so that the same object's draw of the previous frame is found
    /// ([`super::motion::MotionHistory`]). `None`: told apart by its contents only. No effect without DLSS.
    pub object: Option<u64>,
    /// What the draw shows for ray tracing's G-buffer when its class does not say
    /// it (a reflective group at Ultra); `None`: from the class ([`SceneDraw::rt_surface`]). No effect without ray
    /// tracing.
    pub rt: Option<RtSurface>,
    /// What the surface it shows is made of, kept for every pixel by the fast path; `None`: it is no surface of its
    /// own (the sky, a shadow, a light picture, a particle).
    pub surface: Option<Surface>,
    /// The ray-tracing step from which the device's tracing replaces this draw (`raytracing` §7: 1 a
    /// silhouette shadow's fans, 2 a light splat's fan): the scene pass does not issue it while the device draws with
    /// that step or a higher one on the fast path. 0: never replaced.
    pub replaced_at: u8,
    /// Part of a thing that hangs on a wall. The tactical view opens it together with that wall.
    pub hangs: bool,
}

/// The texture factor of draws that do not use it.
pub const TFACTOR_WHITE: u32 = 0xffff_ffff;

impl SceneDraw {
    /// A draw with the white texture factor.
    pub fn new(
        class: Class,
        mode: &'static str,
        textures: [Option<TextureId>; 2],
        polygons: Polys,
    ) -> SceneDraw {
        SceneDraw {
            class,
            mode,
            textures,
            tfactor: TFACTOR_WHITE,
            polygons,
            clip: None,
            object: None,
            rt: None,
            surface: None,
            replaced_at: 0,
            hangs: false,
        }
    }

    /// The same draw with texture factor `k`.
    pub fn with_tfactor(mut self, k: u32) -> SceneDraw {
        self.tfactor = k;
        self
    }

    /// The same draw clipped to the narrowed rectangle `clip`.
    pub fn with_clip(mut self, clip: Option<CameraRect>) -> SceneDraw {
        self.clip = clip;
        self
    }

    /// The same draw marked as showing `object` (DLSS motion vectors only).
    pub fn with_object(mut self, object: Option<u64>) -> SceneDraw {
        self.object = object;
        self
    }

    /// The same draw marked as replaced by ray tracing from step `step` on ([`SceneDraw::replaced_at`]).
    pub fn replaced_from(mut self, step: u8) -> SceneDraw {
        self.replaced_at = step;
        self
    }

    /// The same draw marked as showing `surface` for ray tracing's G-buffer.
    pub fn with_rt(mut self, surface: RtSurface) -> SceneDraw {
        self.rt = Some(surface);
        self
    }

    /// The same draw marked as showing a surface made of `surface`.
    pub fn with_surface(mut self, surface: Surface) -> SceneDraw {
        self.surface = Some(surface);
        self
    }

    /// What the draw shows for ray tracing's G-buffer: the level's world groups
    /// (class World), a thing's model passes (class Model, with its thing), or nothing (every other class: the sky,
    /// transparent groups, tints, shadows, particles, marks and splats).
    pub fn rt_surface(&self) -> RtSurface {
        if let Some(s) = self.rt {
            return s;
        }
        match (self.class, self.object) {
            (Class::World, _) => RtSurface::World,
            (Class::Model, Some(id)) => RtSurface::Thing((id & 0x00ff_ffff) as u32),
            _ => RtSurface::None,
        }
    }

    /// What the draw takes of the tactical view. The level opens in front of the leader and everything
    /// far from them turns grey. Things stay whole, except those that hang on a wall: a tapestry without
    /// its wall would cover the leader.
    fn seen_through(&self, sight: TacticalSight) -> TacticalSight {
        let whole = TacticalSight {
            focus: [sight.focus[0], sight.focus[1], sight.focus[2], 0.],
            ..sight
        };
        match self.class {
            Class::World | Class::Transparent | Class::Fan | Class::Shadow => sight,
            Class::Model | Class::ModelTint if self.hangs => sight,
            Class::Model | Class::ModelTint | Class::Particle => whole,
            _ => TacticalSight::default(),
        }
    }

    /// The surface that the pixels of the draw keep.
    fn kept_surface(&self) -> Option<Surface> {
        match self.mode {
            // Light and tint lie on a surface that an earlier pass has left.
            "lightmapadd" | "lightmap_mod" | "lightblob" | "full_addconstant" => None,
            // The glow picture of a material is black wherever the surface does not shine.
            "solidglow" => self.surface.map(|s| Surface { glows: true, ..s }),
            _ => self.surface,
        }
    }
}

/// How the sky layers of a view are projected: the camera's near distance with this far distance, clipped to
/// the narrowed rectangle `rect` (inside the view's camera rectangle; F and the centre stay those of the view's
/// rectangle, §3.1 "Narrowed camera rectangle").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyView {
    pub rect: CameraRect,
    pub far: f32,
}

/// The clear colour of a panel view.
pub const PANEL_CLEAR: Argb = Argb {
    a: 0,
    r: 0,
    g: 0,
    b: 1,
};

/// The far distance of the sky layers.
pub const SKY_FAR: f32 = 100_000.0;

/// The world view of a frame: the camera rectangle (real edges, §3.1; the device viewport is its integer part,
/// §3.2), the lens, the camera placement and the scene fog.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldView {
    pub rect: CameraRect,
    pub lens: Lens,
    pub camera: CameraFrame,
    pub fog: SceneFog,
    /// The projection of the sky layers (class `Sky`); `None` when the frame has no sky.
    pub sky: Option<SkyView>,
}

/// The projection of one draw: the view's camera rectangle (F and centre), the rectangle it is clipped to and the
/// lens.
#[derive(Clone, Copy, Debug)]
struct Projector {
    full: CameraRect,
    clip: CameraRect,
    lens: Lens,
    camera: CameraFrame,
}

impl Projector {
    fn of_view(view: &WorldView) -> Projector {
        Projector {
            full: view.rect,
            clip: view.rect,
            lens: view.lens,
            camera: view.camera,
        }
    }

    /// The sky's projection: its narrowed rectangle (x0′, y0′, x1′, y1′) cuts polygons on x = x0′,
    /// x = x1′ + 1, y = y0′ and y = y1′ + 1 (§3.1: the half sizes are (W + 1)/2); narrowing sets no device viewport.
    fn of_sky(view: &WorldView, sky: &SkyView) -> Projector {
        Projector {
            full: view.rect,
            clip: sky.rect,
            lens: Lens {
                far: sky.far,
                ..view.lens
            },
            camera: view.camera,
        }
    }

    /// Clip coordinates whose side planes are the edges of the clip rectangle, while the device position (see
    /// `to_device` with the clip rectangle) stays that of the full rectangle: with h, c of the full rectangle and
    /// h′, c′ of the clip rectangle, X′ = (h_x X + (c_x − c′_x) w) / h′_x and Y′ = (h_y Y + (c′_y − c_y) w) / h′_y.
    fn clip_coords(&self, p: [f64; 3]) -> [f64; 4] {
        let c = clip_coords(self.camera.eye(p), &self.full, &self.lens);
        if self.full == self.clip {
            return c;
        }
        let (hx, hy) = self.full.half_sizes();
        let (cx, cy) = self.full.centre();
        let (hx2, hy2) = self.clip.half_sizes();
        let (cx2, cy2) = self.clip.centre();
        let [x, y, z, w] = c;
        [
            (f64::from(hx) * x + (cx - cx2) * w) / f64::from(hx2),
            (f64::from(hy) * y + (cy2 - cy) * w) / f64::from(hy2),
            z,
            w,
        ]
    }
}

/// A device vertex as the device reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviceVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rhw: f32,
    pub diffuse: u32,
    pub uv: [[f32; 2]; 2],
}

/// Errors of the scene pass. They are found before the first request of a frame is issued where possible.
#[derive(Debug, Error, PartialEq)]
pub enum SceneError {
    #[error("unknown material mode {0:?}")]
    UnknownMode(String),
    #[error("stage text {0:?} is not in the mode table's notation")]
    StageText(String),
    #[error("draw of class {0:?} is out of frame order")]
    Order(Class),
}

/// What a frame's scene pass issued.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SceneStats {
    /// Draw requests issued.
    pub draws: usize,
    /// Triangles after clipping, over all draws.
    pub triangles: usize,
}

/// The reused buffers of the scene pass (cleared, not freed, from draw to draw and frame to frame): the two vertex
/// lists of the polygon clipper (a convex polygon gains at most one vertex per clip plane), a draw's device triangles,
/// their previous screen positions (DLSS), the draw's vertex bytes, the frame's mode rows and the vertex format. One
/// per caller that draws views; the requests do not depend on what the buffers held before.
pub struct SceneScratch {
    clip: ClipScratch,
    triangles: Vec<[DeviceVertex; 3]>,
    prev: Vec<[f32; 3]>,
    bytes: Vec<u8>,
    modes: Vec<&'static Mode>,
    format: VertexFormat,
    /// The world view's draws take the fast path where they can: off, every
    /// draw is drawn exactly as before.
    fast: bool,
    pub sight: TacticalSight,
    /// A fast draw's polygon numbers when they are not one range.
    selection: Vec<u32>,
    /// The level geometry converted for the device (once per location).
    upload: Vec<FastVertex>,
    /// A fast draw's geometry of this frame: its vertices, triangle indices and previous positions (DLSS).
    frame_verts: Vec<FastVertex>,
    frame_idx: Vec<u32>,
    frame_prev: Vec<[f32; 3]>,
}

impl Default for SceneScratch {
    fn default() -> Self {
        SceneScratch {
            clip: ClipScratch::default(),
            triangles: Vec::new(),
            prev: Vec::new(),
            bytes: Vec::new(),
            modes: Vec::new(),
            format: VertexFormat {
                xyzrhw: true,
                diffuse: true,
                tex_sizes: vec![2, 2],
                ..VertexFormat::default()
            },
            fast: false,
            sight: Default::default(),
            selection: Vec::new(),
            upload: Vec::new(),
            frame_verts: Vec::new(),
            frame_idx: Vec::new(),
            frame_prev: Vec::new(),
        }
    }
}

impl SceneScratch {
    pub fn new() -> SceneScratch {
        SceneScratch::default()
    }

    /// Turns the fast path on or off for the world views drawn with this scratch: on, a
    /// draw of the level's world groups is drawn by the GPU from the level geometry the device holds where the device
    /// can, the rest exactly as before; off (the default) every request is the exact path's.
    pub fn set_fast(&mut self, on: bool) {
        self.fast = on;
    }

    /// Whether the fast path is on.
    pub fn fast(&self) -> bool {
        self.fast
    }
}

/// The polygon clipper's two vertex lists: the polygon before a clip plane and after it (swapped plane by plane);
/// then the clipped polygon's vertices in device coordinates and their previous screen positions (DLSS).
#[derive(Default)]
struct ClipScratch {
    poly: Vec<ClipVertex>,
    out: Vec<ClipVertex>,
    device: Vec<DeviceVertex>,
    screen: Vec<[f32; 3]>,
}

/// Renders the world view's draws: viewport, depth clear, then each draw in order. Draws that clip
/// away entirely issue no requests, so they change no state. The draws' polygons are lists of `arena`.
pub fn render_world_view<D: RenderDevice + ?Sized>(
    device: &mut D,
    view: &WorldView,
    arena: &FrameArena,
    draws: &[SceneDraw],
    scratch: &mut SceneScratch,
) -> Result<SceneStats, SceneError> {
    render_view(device, view, arena, draws, 1..=5, None, None, scratch)
}

/// [`render_world_view`] with the motion vectors of DLSS: every draw also
/// gives the device ([`RenderDevice::draw_with_motion`]) the screen position of each of its vertices in the previous
/// frame, the same object's vertex ([`super::motion::MotionHistory`]) projected with that frame's camera. The requests
/// are the same as [`render_world_view`]'s otherwise; `history` then holds this frame for the next.
pub fn render_world_view_motion<D: RenderDevice + ?Sized>(
    device: &mut D,
    view: &WorldView,
    arena: &FrameArena,
    draws: &[SceneDraw],
    history: &mut super::motion::MotionHistory,
    scratch: &mut SceneScratch,
) -> Result<SceneStats, SceneError> {
    render_world_view_cleared_motion(device, view, None, arena, draws, history, scratch)
}

/// [`render_world_view`] with a clear of the colour buffer too when `clear_colour` is given (`world` §2 step
/// 2: the sky switched off).
pub fn render_world_view_cleared<D: RenderDevice + ?Sized>(
    device: &mut D,
    view: &WorldView,
    clear_colour: Option<Argb>,
    arena: &FrameArena,
    draws: &[SceneDraw],
    scratch: &mut SceneScratch,
) -> Result<SceneStats, SceneError> {
    render_view(
        device,
        view,
        arena,
        draws,
        1..=5,
        clear_colour,
        None,
        scratch,
    )
}

/// [`render_world_view_cleared`] with the motion vectors of DLSS, as [`render_world_view_motion`] gives them: the same
/// requests as [`render_world_view_cleared`] otherwise; `history` then holds this frame for the next.
pub fn render_world_view_cleared_motion<D: RenderDevice + ?Sized>(
    device: &mut D,
    view: &WorldView,
    clear_colour: Option<Argb>,
    arena: &FrameArena,
    draws: &[SceneDraw],
    history: &mut super::motion::MotionHistory,
    scratch: &mut SceneScratch,
) -> Result<SceneStats, SceneError> {
    let r = render_view(
        device,
        view,
        arena,
        draws,
        1..=5,
        clear_colour,
        Some(history),
        scratch,
    );
    history.end_frame(view);
    r
}

/// Renders a panel view: the panel's viewport, a clear of the depth buffer, and of the colour
/// buffer as well when `clear_colour` is given (OBSERVED in the device-stream goldens: the status-bar portrait
/// viewport is cleared to target and depth with colour [0, 0, 0, 1] every frame before its model draws), then the
/// draws, which must be of the panel classes.
pub fn render_panel_view<D: RenderDevice + ?Sized>(
    device: &mut D,
    view: &WorldView,
    clear_colour: Option<Argb>,
    arena: &FrameArena,
    draws: &[SceneDraw],
    scratch: &mut SceneScratch,
) -> Result<SceneStats, SceneError> {
    render_view(
        device,
        view,
        arena,
        draws,
        6..=6,
        clear_colour,
        None,
        scratch,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_view<D: RenderDevice + ?Sized>(
    device: &mut D,
    view: &WorldView,
    arena: &FrameArena,
    draws: &[SceneDraw],
    steps: std::ops::RangeInclusive<u8>,
    clear_colour: Option<Argb>,
    mut motion: Option<&mut super::motion::MotionHistory>,
    scratch: &mut SceneScratch,
) -> Result<SceneStats, SceneError> {
    let SceneScratch {
        clip,
        triangles,
        prev,
        bytes,
        modes: resolved,
        format,
        fast,
        sight,
        selection,
        upload,
        frame_verts,
        frame_idx,
        frame_prev,
    } = scratch;
    let head_view = steps == (6..=6);
    resolve(draws, steps, resolved)?;
    // The fast path: the level geometry on the device, the view's transforms.
    let fast_view = if *fast && !head_view {
        let previous = motion.as_deref().map(|h| {
            h.previous_view()
                .copied()
                .unwrap_or_else(|| PrevView::of(view))
        });
        FastView::prepare(device, view, previous.as_ref(), arena, upload)
    } else {
        None
    };
    let main_viewport = viewport_request(&view.rect);
    device.set_viewport(main_viewport);
    device.clear(
        None,
        ClearFlags {
            target: clear_colour.is_some(),
            zbuffer: true,
            stencil: false,
        },
        clear_colour.unwrap_or(Argb::new(0, 0, 0, 0)),
        1.0,
        0,
    );
    let mut modes = DeviceModes::default();
    emit_start(device, &view.fog)?;
    // Ray tracing: the step the device traces with, on the fast path only.
    let rt_step = if fast_view.is_some() {
        device.rt_mode().step()
    } else {
        0
    };
    let mut stats = SceneStats::default();
    let mut tfactor = TFACTOR_WHITE;
    // DLSS: the previous frame's projection, the same for every draw of the view (made once, not once per draw).
    let prev_screen = motion.as_deref().map(|h| {
        PrevScreen::of(
            &h.previous_view()
                .copied()
                .unwrap_or_else(|| PrevView::of(view)),
        )
    });
    for (draw, &mode) in draws.iter().zip(resolved.iter()) {
        // A draw the device's tracing replaces is not issued (the scene's loads, textures and images are made as
        // without ray tracing, so turning it off gives the same requests).
        if draw.replaced_at > 0 && rt_step >= u32::from(draw.replaced_at) {
            continue;
        }
        let sky = match (draw.class, view.sky.as_ref()) {
            (Class::Sky, Some(s)) => Some(s),
            _ => None,
        };
        // DLSS: the previous frame's projection and the previous positions of the draw's vertices (the history notes
        // the draw; static classes have none), taken once for whichever path draws it.
        let motion_ctx = motion
            .as_deref_mut()
            .zip(prev_screen)
            .map(|(h, screen)| MotionCtx {
                screen,
                positions: h.previous_positions(draw, arena),
            });
        if let Some(fv) = &fast_view {
            // The fast path, level geometry: the level's world groups (classes World and
            // Transparent) whose polygons all come from the level geometry with one change of coordinate set 0.
            if let Some(lv) = &fv.level
                && matches!(draw.class, Class::World | Class::Transparent)
                && let Some((polygons, uv0)) =
                    fast_selection(arena, draw.polygons, lv.static_polys, selection)
            {
                set_draw_state(device, view, draw, mode, &mut modes, &mut tfactor)?;
                device.rt_surface(draw.rt_surface());
                let fd = FastDraw {
                    sight: *sight,
                    offset: lv.offset,
                    world: lv.id,
                    polygons,
                    transform: lv.transform,
                    previous: lv.previous,
                    uv0: [uv0.scale, uv0.offset[0], uv0.offset[1]],
                    scissor: draw.clip.map(|c| scissor_of(&c)),
                    surface: draw.kept_surface(),
                };
                if device.draw_fast(&fd) {
                    crate::perf::count(crate::perf::Counter::Polygons, draw.polygons.len() as u64);
                    stats.draws += 1;
                    continue;
                }
            }
            // The fast path, this frame's geometry: every other draw of the world view
            // (models, tints, shadows, particles, the sky, marks and splats, world draws not traced to the level
            // geometry) with its vertices as they are, transformed by the GPU; the sky with its own projection.
            let (transform, previous, scissor) = match (sky, &fv.sky) {
                (Some(_), Some(s)) => (s.transform, s.previous, Some(s.scissor)),
                _ => (fv.transform, fv.previous, draw.clip.map(|c| scissor_of(&c))),
            };
            frame_geometry(
                arena,
                draw.polygons,
                fv.origin,
                motion_ctx.as_ref().map(|m| m.positions),
                frame_verts,
                frame_idx,
                frame_prev,
            );
            set_draw_state(device, view, draw, mode, &mut modes, &mut tfactor)?;
            device.rt_surface(draw.rt_surface());
            let fd = FastDraw {
                sight: draw.seen_through(*sight),
                offset: [0.; 3],
                world: 0,
                polygons: FastPolys::Frame {
                    vertices: frame_verts,
                    indices: frame_idx,
                    previous: motion_ctx.as_ref().map(|_| frame_prev.as_slice()),
                },
                transform,
                previous,
                uv0: [1.0, 0.0, 0.0],
                scissor,
                surface: draw.kept_surface(),
            };
            if device.draw_fast(&fd) {
                crate::perf::count(crate::perf::Counter::Polygons, draw.polygons.len() as u64);
                stats.draws += 1;
                continue;
            }
        }
        let projector = match (sky, draw.clip) {
            (Some(s), _) => Projector::of_sky(view, s),
            (None, Some(c)) => Projector {
                clip: c,
                ..Projector::of_view(view)
            },
            (None, None) => Projector::of_view(view),
        };
        let polygons = arena.polygons(draw.polygons);
        triangles.clear();
        // §4.4 rev 11: every world-view form is clipped; the head model of a head view (a panel view) is drawn whole.
        let mut with_motion = false;
        match &motion_ctx {
            // DLSS: the previous screen positions of the same vertices.
            Some(ctx) => {
                prev.clear();
                project_polygons_with(&projector, polygons, Some((ctx, prev)), clip, triangles);
                with_motion = true;
            }
            None if head_view => project_whole(&projector, polygons, &mut clip.poly, triangles),
            None => project_polygons_with(&projector, polygons, None, clip, triangles),
        }
        if triangles.is_empty() {
            continue;
        }
        set_draw_state(device, view, draw, mode, &mut modes, &mut tfactor)?;
        encode(triangles, bytes);
        let call = DrawCall {
            primitive: Primitive::TriangleList,
            format,
            stride: DEVICE_VERTEX_BYTES,
            vertex_count: 3 * triangles.len(),
            vertices: bytes,
            indices: None,
        };
        if with_motion {
            // The previous positions go with the draw: the device reads them where they are.
            device.draw_with_motion(&call, prev);
        } else {
            device.draw(&call);
        }
        stats.draws += 1;
        stats.triangles += triangles.len();
    }
    Ok(stats)
}

/// The device states of a draw: the mode's changed states, a sky layer's depth writes off, the texture
/// factor when it changed and the two stages' textures.
fn set_draw_state<D: RenderDevice + ?Sized>(
    device: &mut D,
    view: &WorldView,
    draw: &SceneDraw,
    mode: &'static Mode,
    modes: &mut DeviceModes,
    tfactor: &mut u32,
) -> Result<(), SceneError> {
    let changed = modes.apply(mode);
    emit_changes(device, &view.fog, mode, modes, &changed)?;
    // §11: sky layers use their mode's states with depth writing off; the next draw sets its own value again.
    if draw.class == Class::Sky && modes.zwrite {
        device.set_render_state(RenderState::ZWriteEnable(false));
        modes.zwrite = false;
        modes.current = None;
    }
    if draw.tfactor != *tfactor {
        let [a, r, g, b] = draw.tfactor.to_be_bytes();
        device.set_render_state(RenderState::TextureFactor(Argb::new(a, r, g, b)));
        *tfactor = draw.tfactor;
    }
    device.set_texture(0, draw.textures[0]);
    device.set_texture(1, draw.textures[1]);
    Ok(())
}

/// The fast path's view of a frame: the level geometry the device holds (its id,
/// polygon count and the view's transforms relative to its origin), and the transforms of this frame's geometry
/// (relative to the camera's position) for the view's lens and for the sky's (with the sky's scissor). Each transform
/// comes with the previous frame's (DLSS).
struct FastView {
    level: Option<FastLevel>,
    origin: [f64; 3],
    transform: [[f64; 4]; 4],
    previous: Option<[[f64; 4]; 4]>,
    sky: Option<FastSky>,
}

/// The level geometry part of a [`FastView`].
struct FastLevel {
    offset: [f32; 3],
    id: u64,
    static_polys: usize,
    transform: [[f64; 4]; 4],
    previous: Option<[[f64; 4]; 4]>,
}

/// The sky's projection on the fast path: the transforms with the sky's far distance and the scissor of its
/// narrowed rectangle.
struct FastSky {
    transform: [[f64; 4]; 4],
    previous: Option<[[f64; 4]; 4]>,
    scissor: [u32; 4],
}

impl FastView {
    /// Makes sure the device holds the arena's static part as its level geometry (uploaded when it does not; the
    /// vertices relative to the centre of their bounding box), then the view's transforms. `None`: a device without a
    /// fast path (it did not take the level geometry).
    fn prepare<D: RenderDevice + ?Sized>(
        device: &mut D,
        view: &WorldView,
        previous: Option<&PrevView>,
        arena: &FrameArena,
        upload: &mut Vec<FastVertex>,
    ) -> Option<FastView> {
        let size = device.size();
        let level = match arena.static_part() {
            None => None,
            Some((id, mark)) => {
                let held = device.fast_world().filter(|(held, _)| *held == id);
                let origin = match held {
                    Some((_, origin)) => origin,
                    None => {
                        let verts = &arena.all_vertices()[..mark.vertex_count()];
                        let origin = bounding_centre(verts);
                        upload.clear();
                        upload.extend(verts.iter().map(|v| FastVertex {
                            pos: std::array::from_fn(|k| (v.pos[k] - origin[k]) as f32),
                            diffuse: v.diffuse,
                            uv: v.uv,
                        }));
                        let ends = &arena.polygon_ends()[..mark.polygon_count()];
                        if !device.set_fast_world(id, origin, upload, ends) {
                            return None;
                        }
                        origin
                    }
                };
                Some(FastLevel {
                    offset: std::array::from_fn(|i| (origin[i] - view.camera.pos[i]) as f32),
                    id,
                    static_polys: mark.polygon_count(),
                    transform: clip_matrix(&view.rect, &view.lens, &view.camera, size, origin),
                    previous: previous
                        .map(|p| clip_matrix(&p.rect, &p.lens, &p.camera, size, origin)),
                })
            }
        };
        // This frame's geometry: relative to the eye, so that its `f32` positions are finest near it.
        let origin = view.camera.pos;
        let sky = view.sky.as_ref().map(|s| {
            let lens = Lens {
                far: s.far,
                ..view.lens
            };
            FastSky {
                transform: clip_matrix(&view.rect, &lens, &view.camera, size, origin),
                previous: previous.map(|p| {
                    let lens = Lens {
                        far: s.far,
                        ..p.lens
                    };
                    clip_matrix(&p.rect, &lens, &p.camera, size, origin)
                }),
                scissor: scissor_of(&s.rect),
            }
        });
        Some(FastView {
            level,
            origin,
            transform: clip_matrix(&view.rect, &view.lens, &view.camera, size, origin),
            previous: previous.map(|p| clip_matrix(&p.rect, &p.lens, &p.camera, size, origin)),
            sky,
        })
    }
}

/// This frame's geometry of a draw for the fast path: the vertices of `polys` relative
/// to `origin` as `f32` into `verts`, each polygon fanned from its first corner into `indices` (a triangle with a
/// position that is not finite left out, as the exact path leaves it out, §8.2) and, with `before` (DLSS, the previous
/// frame's polygons of the same object), each vertex's previous position into `prev`: the matching polygon's vertex
/// when that polygon has as many vertices, else its own position (as the exact path takes them).
fn frame_geometry(
    arena: &FrameArena,
    polys: Polys,
    origin: [f64; 3],
    before: Option<Option<PrevPolygons<'_>>>,
    verts: &mut Vec<FastVertex>,
    indices: &mut Vec<u32>,
    prev: &mut Vec<[f32; 3]>,
) {
    verts.clear();
    indices.clear();
    prev.clear();
    let rel = |p: [f64; 3]| -> [f32; 3] { std::array::from_fn(|k| (p[k] - origin[k]) as f32) };
    let finite = |v: &WorldVertex| v.pos.iter().all(|c| c.is_finite());
    // The previous polygons have the draw's shapes (`PrevPolygons`: the history compared them), so every vertex takes
    // its counterpart's position, in one run over the flat vertices (the same values as polygon by polygon). Without
    // previous polygons every vertex takes its own position (below, after the loop).
    if let Some(Some(ps)) = before {
        prev.extend(ps.arena.vertices(ps.polys).iter().map(|w| rel(w.pos)));
    }
    for poly in arena.polygons(polys) {
        let base = verts.len() as u32;
        verts.extend(poly.iter().map(|v| FastVertex {
            pos: rel(v.pos),
            diffuse: v.diffuse,
            uv: v.uv,
        }));
        let whole = poly.iter().all(finite);
        for i in 1..poly.len().saturating_sub(1) {
            if whole || (finite(&poly[0]) && finite(&poly[i]) && finite(&poly[i + 1])) {
                indices.extend_from_slice(&[base, base + i as u32, base + i as u32 + 1]);
            }
        }
    }
    // DLSS without previous polygons: each vertex's own position (as computed for the vertex above).
    if before.is_some_and(|b| b.is_none()) {
        prev.extend(verts.iter().map(|v| v.pos));
    }
}

/// The centre of the bounding box of the vertices' positions (the origin of the uploaded level geometry, so that its
/// `f32` positions stay small); zero when there are none or a position is not finite.
fn bounding_centre(verts: &[WorldVertex]) -> [f64; 3] {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for v in verts {
        for k in 0..3 {
            lo[k] = lo[k].min(v.pos[k]);
            hi[k] = hi[k].max(v.pos[k]);
        }
    }
    std::array::from_fn(|k| {
        let c = (lo[k] + hi[k]) / 2.0;
        if c.is_finite() { c } else { 0.0 }
    })
}

/// The row-major matrix from a world position relative to `origin` (w = 1) to the back buffer's clip space of a view:
/// the eye coordinates of the camera frame, then with the
/// focal length F, the centre c of the full rectangle `rect` and the lens, for a back buffer of `size`
/// `W × H`: `x = (2F/W)·x_e + (2(c_x + ½)/W − 1)·z_e`, `y = (2F/H)·y_e + (1 − 2(c_y + ½)/H)·z_e`, `z = Q·z_e − Q·n`,
/// `w = z_e`. So `x/w`, `y/w` place the exact path's device position (pixel centres at +½) in −1..1 over the back
/// buffer (y up) and `z/w` is its device z.
pub fn clip_matrix(
    rect: &CameraRect,
    lens: &Lens,
    camera: &CameraFrame,
    size: (u32, u32),
    origin: [f64; 3],
) -> [[f64; 4]; 4] {
    let (w, h) = (f64::from(size.0.max(1)), f64::from(size.1.max(1)));
    let f = f64::from(lens.focal(rect));
    let (cx, cy) = rect.centre();
    let q = lens.q();
    let n = f64::from(lens.near);
    let t = [
        origin[0] - camera.pos[0],
        origin[1] - camera.pos[1],
        origin[2] - camera.pos[2],
    ];
    let row = |a: [f64; 3]| [a[0], a[1], a[2], a[0] * t[0] + a[1] * t[1] + a[2] * t[2]];
    let (ex, ey, ez) = (row(camera.right), row(camera.up), row(camera.forward));
    let kx = 2.0 * (cx + 0.5) / w - 1.0;
    let ky = 1.0 - 2.0 * (cy + 0.5) / h;
    let comb = |a: [f64; 4], sa: f64, b: [f64; 4], sb: f64| -> [f64; 4] {
        std::array::from_fn(|i| a[i] * sa + b[i] * sb)
    };
    let mut z = ez.map(|v| v * q);
    z[3] -= q * n;
    [
        comb(ex, 2.0 * f / w, ez, kx),
        comb(ey, 2.0 * f / h, ez, ky),
        z,
        ez,
    ]
}

/// The scissor rectangle `[x, y, w, h]` of a narrowed rectangle: the pixels whose
/// centres lie in the part the exact path clips to, columns `⌈x0⌉ .. ⌈x1 + 1⌉` and rows `⌈y0⌉ .. ⌈y1 + 1⌉` (ends
/// exclusive), none below 0.
pub fn scissor_of(r: &CameraRect) -> [u32; 4] {
    let lo = |v: f32| f64::from(v).ceil().max(0.0) as u32;
    let hi = |v: f32| (f64::from(v) + 1.0).ceil().max(0.0) as u32;
    let (x0, y0, x1, y1) = (lo(r.x0), lo(r.y0), hi(r.x1), hi(r.y1));
    [x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0)]
}

/// The level-geometry polygons of `polys` and their one coordinate-set-0 change: every
/// polygon a copy of a static polygon (before `static_polys`) with the same change; a range when they are consecutive
/// and ascending, else their numbers in `out`. `None` otherwise (the draw takes the exact path).
fn fast_selection<'a>(
    arena: &FrameArena,
    polys: Polys,
    static_polys: usize,
    out: &'a mut Vec<u32>,
) -> Option<(FastPolys<'a>, Uv0)> {
    out.clear();
    let mut uv0 = None;
    let mut contiguous = true;
    for i in 0..polys.len() {
        let (src, change) = arena.origin(polys, i)?;
        if src as usize >= static_polys {
            return None;
        }
        match uv0 {
            None => uv0 = Some(change),
            Some(u) if u == change => {}
            Some(_) => return None,
        }
        if let Some(&last) = out.last()
            && last + 1 != src
        {
            contiguous = false;
        }
        out.push(src);
    }
    let uv0 = uv0?;
    if contiguous {
        let start = out[0];
        let end = start + out.len() as u32;
        return Some((FastPolys::Range { start, end }, uv0));
    }
    Some((FastPolys::List(out), uv0))
}

/// Checks the frame: the classes must follow the steps of §2 (world 1, sky 2, things 3, transparent 4, particles 5,
/// panel views 6; the UI is not in this pass) within `steps`, and each mode must exist. Leaves the mode rows in draw
/// order in `out`.
fn resolve(
    draws: &[SceneDraw],
    steps: std::ops::RangeInclusive<u8>,
    out: &mut Vec<&'static Mode>,
) -> Result<(), SceneError> {
    let mut last_step = 0;
    out.clear();
    for d in draws {
        let step = d.class.step();
        if !steps.contains(&step) || step < last_step {
            return Err(SceneError::Order(d.class));
        }
        last_step = step;
        let mode = m::mode(d.mode).ok_or_else(|| SceneError::UnknownMode(d.mode.to_string()))?;
        out.push(mode);
    }
    Ok(())
}

/// Clips and projects the polygons of a draw. Returns the device triangles.
///
/// A polygon with a vertex whose position is not finite (a skinned vertex with a NaN weight, §8.2) is split into its
/// fan triangles and every triangle with such a vertex is dropped; the others are drawn as usual.
pub fn device_triangles(view: &WorldView, polygons: &[Vec<WorldVertex>]) -> Vec<[DeviceVertex; 3]> {
    let mut out = Vec::new();
    project_polygons_with(
        &Projector::of_view(view),
        polygons.iter().map(Vec::as_slice),
        None,
        &mut ClipScratch::default(),
        &mut out,
    );
    out
}

/// [`device_triangles`] of the list `polygons` of `arena` clipped to the narrowed rectangle `clip` (§5.1 step 6;
/// `None`: the view's rectangle), as a draw with that clip is drawn; the triangles are left in `scratch`.
pub fn device_triangles_clipped<'s>(
    view: &WorldView,
    clip: Option<CameraRect>,
    arena: &FrameArena,
    polygons: Polys,
    scratch: &'s mut SceneScratch,
) -> &'s [[DeviceVertex; 3]] {
    let projector = match clip {
        Some(c) => Projector {
            clip: c,
            ..Projector::of_view(view)
        },
        None => Projector::of_view(view),
    };
    scratch.triangles.clear();
    project_polygons_with(
        &projector,
        arena.polygons(polygons),
        None,
        &mut scratch.clip,
        &mut scratch.triangles,
    );
    &scratch.triangles
}

/// Whether a polygon lies wholly outside one plane of §4.1 (the side planes those of the narrowed rectangle `clip`,
/// `None`: the view's rectangle), tested on its own corners; a corner behind the eye (w ≤ 0) counts as outside the
/// near plane (`world` §13.3 rev 10: such a receiving polygon is not taken, and its mark pieces are not
/// drawn).
pub fn polygon_culled(view: &WorldView, clip: Option<CameraRect>, poly: &[WorldVertex]) -> bool {
    polygon_culled_with(view, clip, poly, &mut Vec::new())
}

/// [`polygon_culled`] with a reused list for the corners' clip coordinates.
pub fn polygon_culled_with(
    view: &WorldView,
    clip: Option<CameraRect>,
    poly: &[WorldVertex],
    corners: &mut Vec<[f64; 4]>,
) -> bool {
    let projector = match clip {
        Some(c) => Projector {
            clip: c,
            ..Projector::of_view(view)
        },
        None => Projector::of_view(view),
    };
    corners.clear();
    corners.extend(poly.iter().map(|v| projector.clip_coords(v.pos)));
    if corners.is_empty() {
        return true;
    }
    (0..6).any(|plane| {
        corners.iter().all(|&c| {
            let behind = c[3].is_nan() || c[3] <= 0.0;
            plane_distance(c, plane) < 0.0 || (plane == 5 && behind)
        })
    })
}

/// The device triangles of a head view's polygons: not clipped to the view's planes (the viewport
/// scissor cuts what lies outside the rectangle), each polygon fanned from its first corner; a polygon with a corner
/// behind the eye or not finite is not drawn.
pub fn device_triangles_whole(
    view: &WorldView,
    polygons: &[Vec<WorldVertex>],
) -> Vec<[DeviceVertex; 3]> {
    let mut out = Vec::new();
    project_whole(
        &Projector::of_view(view),
        polygons.iter().map(Vec::as_slice),
        &mut Vec::new(),
        &mut out,
    );
    out
}

/// [`device_triangles_whole`] appended to `out`; `corners` is a reused buffer.
fn project_whole<'a>(
    view: &Projector,
    polygons: impl ExactSizeIterator<Item = &'a [WorldVertex]>,
    corners: &mut Vec<ClipVertex>,
    out: &mut Vec<[DeviceVertex; 3]>,
) {
    crate::perf::count(crate::perf::Counter::Polygons, polygons.len() as u64);
    for poly in polygons {
        corners.clear();
        corners.extend(poly.iter().map(|v| ClipVertex {
            c: view.clip_coords(v.pos),
            argb: argb_channels(v.diffuse),
            uv: [v.uv[0], facing::light_map(v.uv[1])].map(|s| s.map(f64::from)),
            prev: [0.0; 3],
        }));
        if corners.len() < 3
            || corners
                .iter()
                .any(|v| !v.c.iter().all(|c| c.is_finite()) || v.c[3] <= 0.0)
        {
            continue;
        }
        for i in 1..corners.len() - 1 {
            out.push([
                to_device(&corners[0], &view.clip),
                to_device(&corners[i], &view.clip),
                to_device(&corners[i + 1], &view.clip),
            ]);
        }
    }
}

/// The previous frame's projection of the world view (DLSS motion vectors, `dlss` §5): its camera
/// rectangle, lens and camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrevView {
    pub rect: CameraRect,
    pub lens: Lens,
    pub camera: CameraFrame,
}

impl PrevView {
    /// The projection of a view (as the previous frame's of the next).
    pub fn of(view: &WorldView) -> PrevView {
        PrevView {
            rect: view.rect,
            lens: view.lens,
            camera: view.camera,
        }
    }
}

/// The previous frame's projection made ready for its vertices: the camera, the focal length F and the screen centre
/// of the view's full rectangle (computed once per draw, not once per vertex; the same values).
#[derive(Clone, Copy, Debug)]
struct PrevScreen {
    camera: CameraFrame,
    f: f64,
    cx: f64,
    cy: f64,
}

impl PrevScreen {
    fn of(prev: &PrevView) -> PrevScreen {
        let (cx, cy) = prev.rect.centre();
        PrevScreen {
            camera: prev.camera,
            f: f64::from(prev.lens.focal(&prev.rect)),
            cx,
            cy,
        }
    }

    /// The screen position of a previous-frame eye point (§3.1 with the view's full rectangle: `x = c_x + F x/z`,
    /// `y = c_y − F y/z`) and its rhw `1/z` (the device vertex's `rhw`, `to_device`); `None` behind the eye or not
    /// finite.
    fn screen(&self, eye: [f64; 3]) -> Option<[f32; 3]> {
        let [x, y, z] = eye;
        if z.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
            || !x.is_finite()
            || !y.is_finite()
        {
            return None;
        }
        let (f, cx, cy) = (self.f, self.cx, self.cy);
        let p = [
            (cx + f * x / z) as f32,
            (cy - f * y / z) as f32,
            (1.0 / z) as f32,
        ];
        (p.iter().all(|c| c.is_finite()) && p[2] > 0.0).then_some(p)
    }
}

/// The motion of a draw: the previous frame's projection and, when the same object was drawn then, its vertices'
/// world positions then (the previous frame's polygons, as the draw's polygons); `None`: the vertices did not move.
struct MotionCtx<'a> {
    screen: PrevScreen,
    positions: Option<PrevPolygons<'a>>,
}

/// The device triangles of the polygons under one projection (see `device_triangles`), appended to `out`; with
/// `motion` also the previous screen position of each device vertex, three per triangle. The
/// device triangles are the same either way.
fn project_polygons_with<'a>(
    view: &Projector,
    polygons: impl ExactSizeIterator<Item = &'a [WorldVertex]>,
    mut motion: Option<(&MotionCtx<'_>, &mut Vec<[f32; 3]>)>,
    clip: &mut ClipScratch,
    out: &mut Vec<[DeviceVertex; 3]>,
) {
    crate::perf::count(crate::perf::Counter::Polygons, polygons.len() as u64);
    for (pi, poly) in polygons.enumerate() {
        let before = motion
            .as_ref()
            .and_then(|(m, _)| m.positions)
            .and_then(|ps| ps.arena.get(ps.polys, pi))
            .filter(|b| b.len() == poly.len());
        let finite = |v: &WorldVertex| v.pos.iter().all(|c| c.is_finite());
        if poly.iter().all(finite) {
            let m = motion.as_mut().map(|(m, o)| (*m, &mut **o));
            clip_and_fan(view, poly, before, clip, out, m);
        } else {
            for i in 1..poly.len().saturating_sub(1) {
                let tri = [poly[0], poly[i], poly[i + 1]];
                let tb = before.map(|b| [b[0], b[i], b[i + 1]]);
                if tri.iter().all(finite) {
                    let m = motion.as_mut().map(|(m, o)| (*m, &mut **o));
                    clip_and_fan(view, &tri, tb.as_ref().map(|b| b.as_slice()), clip, out, m);
                }
            }
        }
    }
}

/// Clips one convex polygon and appends its fan triangles in device coordinates; with `motion`, also the previous
/// screen positions of their vertices (from `before`, the polygon's previous vertices, or its own positions), three
/// per triangle. The clipping works in the two lists of `clip`; each clipped vertex is put into device coordinates
/// (and its previous screen position found) once, not once per fan triangle it belongs to.
fn clip_and_fan(
    view: &Projector,
    poly: &[WorldVertex],
    before: Option<&[WorldVertex]>,
    clip: &mut ClipScratch,
    out: &mut Vec<[DeviceVertex; 3]>,
    mut motion: Option<(&MotionCtx<'_>, &mut Vec<[f32; 3]>)>,
) {
    let ClipScratch {
        poly: kept,
        out: spare,
        device,
        screen,
    } = clip;
    kept.clear();
    kept.extend(poly.iter().enumerate().map(|(k, v)| {
        ClipVertex {
            c: view.clip_coords(v.pos),
            argb: argb_channels(v.diffuse),
            uv: [v.uv[0], facing::light_map(v.uv[1])].map(|s| s.map(f64::from)),
            prev: match &motion {
                Some((m, _)) => m
                    .screen
                    .camera
                    .eye(before.and_then(|b| b.get(k)).map_or(v.pos, |w| w.pos)),
                None => [0.0; 3],
            },
        }
    }));
    clip_polygon(kept, spare);
    if kept.len() < 3
        || kept
            .iter()
            .any(|v| !v.c.iter().all(|c| c.is_finite()) || v.c[3] <= 0.0)
    {
        return;
    }
    device.clear();
    device.extend(kept.iter().map(|v| to_device(v, &view.clip)));
    if let Some((m, _)) = motion.as_ref() {
        // A vertex without a previous position on screen (behind the previous eye) keeps its own: no motion.
        screen.clear();
        screen.extend(
            kept.iter()
                .zip(device.iter())
                .map(|(c, d)| m.screen.screen(c.prev).unwrap_or([d.x, d.y, d.rhw])),
        );
    }
    for i in 1..kept.len() - 1 {
        if let Some((_, o)) = motion.as_mut() {
            o.push(screen[0]);
            o.push(screen[i]);
            o.push(screen[i + 1]);
        }
        out.push([device[0], device[i], device[i + 1]]);
    }
}

/// A vertex in clip coordinates with its colour channels (A, R, G, B) and its two coordinate sets; with DLSS's motion
/// vectors also its eye coordinates in the previous frame (linear in the world position, so clipping interpolates
/// them as the rest; zero otherwise).
#[derive(Clone, Copy, Debug)]
struct ClipVertex {
    c: [f64; 4],
    argb: [f64; 4],
    uv: [[f64; 2]; 2],
    prev: [f64; 3],
}

/// Signed distance of a clip-space point to one of the six frustum planes: `-w <= X <= w`, `-w <= Y <= w`,
/// `Z <= w` and `Z >= -w`. Inside is non-negative.
fn plane_distance(c: [f64; 4], plane: usize) -> f64 {
    let [x, y, z, w] = c;
    match plane {
        0 => x + w,
        1 => w - x,
        2 => y + w,
        3 => w - y,
        4 => w - z,
        _ => z + w,
    }
}

/// Clips the polygon `poly` against the six planes, Sutherland-Hodgman style, in place; `spare` is the second
/// list each plane writes into. New vertices interpolate the clip coordinates, the coordinate sets and each colour
/// channel, which is rounded to an integer.
fn clip_polygon(poly: &mut Vec<ClipVertex>, spare: &mut Vec<ClipVertex>) {
    for plane in 0..6 {
        if poly.is_empty() {
            break;
        }
        let out = &mut *spare;
        out.clear();
        for i in 0..poly.len() {
            let cur = poly[i];
            let next = poly[(i + 1) % poly.len()];
            let dc = plane_distance(cur.c, plane);
            let dn = plane_distance(next.c, plane);
            if dc >= 0.0 {
                out.push(cur);
            }
            if (dc > 0.0 && dn < 0.0) || (dc < 0.0 && dn > 0.0) {
                let t = dc / (dc - dn);
                out.push(lerp(&cur, &next, t));
            }
        }
        std::mem::swap(poly, spare);
    }
}

fn lerp(a: &ClipVertex, b: &ClipVertex, t: f64) -> ClipVertex {
    let mix = |p: f64, q: f64| p + t * (q - p);
    ClipVertex {
        c: std::array::from_fn(|i| mix(a.c[i], b.c[i])),
        argb: std::array::from_fn(|i| mix(a.argb[i], b.argb[i]).round()),
        uv: std::array::from_fn(|s| std::array::from_fn(|k| mix(a.uv[s][k], b.uv[s][k]))),
        prev: std::array::from_fn(|i| mix(a.prev[i], b.prev[i])),
    }
}

/// The device position of a clip-space vertex: `x = c_x + h_x X / w`, `y = c_y - h_y Y / w`, `z = Z / w`,
/// `rhw = 1 / w`.
fn to_device(v: &ClipVertex, rect: &CameraRect) -> DeviceVertex {
    let [x, y, z, w] = v.c;
    let (hx, hy) = rect.half_sizes();
    let (hx, hy) = (f64::from(hx), f64::from(hy));
    let (cx, cy) = rect.centre();
    let channel = |i: usize| v.argb[i].round().clamp(0.0, 255.0) as u32;
    DeviceVertex {
        x: (cx + hx * x / w) as f32,
        y: (cy - hy * y / w) as f32,
        z: (z / w) as f32,
        rhw: (1.0 / w) as f32,
        diffuse: channel(0) << 24 | channel(1) << 16 | channel(2) << 8 | channel(3),
        uv: v.uv.map(|s| s.map(|k| k as f32)),
    }
}

fn argb_channels(word: u32) -> [f64; 4] {
    [
        f64::from(word >> 24),
        f64::from((word >> 16) & 0xff),
        f64::from((word >> 8) & 0xff),
        f64::from(word & 0xff),
    ]
}

/// Little-endian bytes of the triangles, in the layout of `DEVICE_VERTEX_BYTES`, into `out` (emptied first).
fn encode(triangles: &[[DeviceVertex; 3]], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(triangles.len() * 3 * DEVICE_VERTEX_BYTES);
    for tri in triangles {
        for v in tri {
            for f in [v.x, v.y, v.z, v.rhw] {
                out.extend_from_slice(&f.to_le_bytes());
            }
            out.extend_from_slice(&v.diffuse.to_le_bytes());
            for set in v.uv {
                for f in set {
                    out.extend_from_slice(&f.to_le_bytes());
                }
            }
        }
    }
}

/// The device viewport of the camera rectangle: the integer parts of §3.2.
fn viewport_request(r: &CameraRect) -> Viewport {
    let v = r.device_viewport();
    Viewport {
        x: v.x,
        y: v.y,
        w: v.w,
        h: v.h,
        min_z: 0.0,
        max_z: 1.0,
    }
}

/// The scene's start state: every device state set to the values of `DeviceModes::default()`, the fog setup of §10 and
/// the filters and addressing of §6 that hold for all modes.
fn emit_start<D: RenderDevice + ?Sized>(device: &mut D, fog: &SceneFog) -> Result<(), SceneError> {
    device.set_render_state(RenderState::ZEnable(dev::ZEnable::True));
    for record in setup_records(fog) {
        device.set_render_state(fog_request(&record));
    }
    let defaults = DeviceModes::default();
    emit_device_states(device, &defaults, DEVICE_STATE_NAMES)?;
    device.set_render_state(RenderState::TextureFactor(Argb::new(255, 255, 255, 255)));
    for stage in 0..2 {
        device.set_stage_state(stage, StageState::MagFilter(dev::Filter::Linear));
        device.set_stage_state(stage, StageState::MinFilter(dev::Filter::Linear));
    }
    device.set_stage_state(1, StageState::AddressU(dev::Address::Clamp));
    device.set_stage_state(1, StageState::AddressV(dev::Address::Clamp));
    Ok(())
}

fn fog_request(record: &FogRecord) -> RenderState {
    use super::fog::TableMode;
    match record {
        FogRecord::Enable(on) => RenderState::FogEnable(*on),
        FogRecord::TableMode(TableMode::Linear) => RenderState::FogTableMode(dev::FogMode::Linear),
        FogRecord::TableMode(TableMode::None) => RenderState::FogTableMode(dev::FogMode::None),
        FogRecord::Start(v) => RenderState::FogStart(*v),
        FogRecord::End(v) => RenderState::FogEnd(*v),
        FogRecord::Colour([a, r, g, b]) => RenderState::FogColor(Argb::new(*a, *r, *g, *b)),
    }
}

/// The requests of the changed states of one draw's mode.
fn emit_changes<D: RenderDevice + ?Sized>(
    device: &mut D,
    fog: &SceneFog,
    mode: &Mode,
    modes: &DeviceModes,
    changed: &[&str],
) -> Result<(), SceneError> {
    let fog_changed = changed.iter().any(|n| *n == "fog" || *n == "fog_colour");
    if fog_changed {
        device.set_render_state(RenderState::FogEnable(fog.enabled_in(mode)));
        let [a, r, g, b] = fog.colour_in(mode);
        device.set_render_state(RenderState::FogColor(Argb::new(a, r, g, b)));
    }
    let device_changed = changed
        .iter()
        .copied()
        .filter(|n| *n != "fog" && *n != "fog_colour");
    emit_device_states(device, modes, device_changed)
}

/// Requests for the named mode states, with their current values from `modes`.
fn emit_device_states<'a, D: RenderDevice + ?Sized>(
    device: &mut D,
    modes: &DeviceModes,
    names: impl IntoIterator<Item = &'a str>,
) -> Result<(), SceneError> {
    for name in names {
        match name {
            "blend" => match modes.blend {
                None => device.set_render_state(RenderState::AlphaBlendEnable(false)),
                Some((src, dst)) => {
                    device.set_render_state(RenderState::AlphaBlendEnable(true));
                    device.set_render_state(RenderState::SrcBlend(blend(src)));
                    device.set_render_state(RenderState::DestBlend(blend(dst)));
                }
            },
            "alpha_test" => {
                device.set_render_state(RenderState::AlphaTestEnable(modes.alpha_test.is_some()));
                device.set_render_state(RenderState::AlphaFunc(dev::CmpFunc::Greater));
                device.set_render_state(RenderState::AlphaRef(modes.alpha_test.unwrap_or(m::CUT)));
            }
            "zfunc" => device.set_render_state(RenderState::ZFunc(match modes.zfunc {
                m::ZFunc::LessEqual => dev::CmpFunc::LessEqual,
                m::ZFunc::Always => dev::CmpFunc::Always,
            })),
            "zwrite" => device.set_render_state(RenderState::ZWriteEnable(modes.zwrite)),
            "zbias" => device.set_render_state(RenderState::ZBias(modes.zbias)),
            "cull" => device.set_render_state(RenderState::CullMode(match modes.cull {
                m::Cull::Cw => dev::Cull::Cw,
                m::Cull::Ccw => dev::Cull::Ccw,
                m::Cull::None => dev::Cull::None,
            })),
            "stage0" => emit_stage(device, 0, modes.stage0)?,
            "stage1" => emit_stage(device, 1, modes.stage1)?,
            "address0" => {
                let a = match modes.address0 {
                    m::Address::Wrap => dev::Address::Wrap,
                    m::Address::Clamp => dev::Address::Clamp,
                };
                device.set_stage_state(0, StageState::AddressU(a));
                device.set_stage_state(0, StageState::AddressV(a));
            }
            "mip0" => device.set_stage_state(
                0,
                StageState::MipFilter(match modes.mip0 {
                    m::MipFilter::Point => dev::MipFilter::Point,
                    m::MipFilter::None => dev::MipFilter::None,
                }),
            ),
            other => return Err(SceneError::StageText(other.to_string())),
        }
    }
    Ok(())
}

fn blend(f: m::Factor) -> dev::Blend {
    match f {
        m::Factor::Zero => dev::Blend::Zero,
        m::Factor::One => dev::Blend::One,
        m::Factor::SrcAlpha => dev::Blend::SrcAlpha,
        m::Factor::InvSrcAlpha => dev::Blend::InvSrcAlpha,
        m::Factor::SrcColor => dev::Blend::SrcColor,
        m::Factor::InvSrcColor => dev::Blend::InvSrcColor,
        m::Factor::DestColor => dev::Blend::DestColor,
    }
}

/// Sets one texture stage from a mode-table stage text (`modes.rs`): `DISABLE`, or
/// `colour_op/alpha_op tciN` where each op is `NAME(ARG1,ARG2)` or `DISABLE`.
fn emit_stage<D: RenderDevice + ?Sized>(
    device: &mut D,
    stage: usize,
    text: &str,
) -> Result<(), SceneError> {
    let (states, n) = stage_states(text)?;
    for state in &states[..n] {
        device.set_stage_state(stage, *state);
    }
    Ok(())
}

/// The stage states of a stage text.
pub fn parse_stage(text: &str) -> Result<Vec<StageState>, SceneError> {
    let (states, n) = stage_states(text)?;
    Ok(states[..n].to_vec())
}

/// The most stage states one stage text sets: the coordinate index, then an op and its two arguments for colour and
/// for alpha.
const MAX_STAGE_STATES: usize = 7;

/// [`parse_stage`] without a list: the first `n` entries of the array are the states.
fn stage_states(text: &str) -> Result<([StageState; MAX_STAGE_STATES], usize), SceneError> {
    let err = || SceneError::StageText(text.to_string());
    let mut out = [StageState::ColorOp(dev::TexOp::Disable); MAX_STAGE_STATES];
    if text == "DISABLE" {
        return Ok((out, 1));
    }
    let mut n = 0;
    let mut push = |s: StageState| {
        out[n] = s;
        n += 1;
    };
    let (ops, tci) = text.rsplit_once(" tci").ok_or_else(err)?;
    let tci: u32 = tci.parse().map_err(|_| err())?;
    let (colour, alpha) = ops.split_once('/').ok_or_else(err)?;
    push(StageState::TexCoordIndex(tci));
    let (c_op, c_args) = parse_op(colour).ok_or_else(err)?;
    push(StageState::ColorOp(c_op));
    if let Some((a1, a2)) = c_args {
        push(StageState::ColorArg1(dev::TexArg::plain(a1)));
        push(StageState::ColorArg2(dev::TexArg::plain(a2)));
    }
    let (a_op, a_args) = parse_op(alpha).ok_or_else(err)?;
    push(StageState::AlphaOp(a_op));
    if let Some((a1, a2)) = a_args {
        push(StageState::AlphaArg1(dev::TexArg::plain(a1)));
        push(StageState::AlphaArg2(dev::TexArg::plain(a2)));
    }
    Ok((out, n))
}

/// One op of a stage text: the operation and, unless it is `DISABLE`, its two argument sources.
type OpArgs = Option<(dev::ArgSource, dev::ArgSource)>;

fn parse_op(text: &str) -> Option<(dev::TexOp, OpArgs)> {
    if text == "DISABLE" {
        return Some((dev::TexOp::Disable, None));
    }
    let (name, args) = text.strip_suffix(')')?.split_once('(')?;
    let op = match name {
        "MODULATE" => dev::TexOp::Modulate,
        "MODULATECOLOR_ADDALPHA" => dev::TexOp::ModulateColorAddAlpha,
        "SELECTARG1" => dev::TexOp::SelectArg1,
        "SELECTARG2" => dev::TexOp::SelectArg2,
        _ => return None,
    };
    let (a, b) = args.split_once(',')?;
    Some((op, Some((arg_source(a)?, arg_source(b)?))))
}

fn arg_source(name: &str) -> Option<dev::ArgSource> {
    Some(match name {
        "TEXTURE" => dev::ArgSource::Texture,
        "DIFFUSE" => dev::ArgSource::Diffuse,
        "CURRENT" => dev::ArgSource::Current,
        "TFACTOR" => dev::ArgSource::TFactor,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::SurfaceKind;

    #[test]
    fn light_leaves_the_surface_it_falls_on() {
        let stone = Surface::new(SurfaceKind::Stone);
        let kept = |mode| {
            assert!(m::mode(mode).is_some(), "{mode}");
            SceneDraw::new(Class::World, mode, [None, None], Polys::EMPTY)
                .with_surface(stone)
                .kept_surface()
        };
        for mode in ["rgb", "lightmap", "fullmodulate", "full_modplusdest"] {
            assert_eq!(kept(mode), Some(stone), "{mode}");
        }
        for mode in [
            "lightmapadd",
            "lightmap_mod",
            "lightblob",
            "full_addconstant",
        ] {
            assert_eq!(kept(mode), None, "{mode}");
        }
        assert!(kept("solidglow").is_some_and(|s| s.glows && s.kind == stone.kind));
        let sky = SceneDraw::new(Class::Sky, "solidglow", [None, None], Polys::EMPTY);
        assert_eq!(sky.kept_surface(), None);
    }

    #[test]
    fn a_tapestry_opens_with_its_wall_and_a_table_stays_whole() {
        let sight = TacticalSight {
            focus: [0., 300., -300., 250.],
            actor: [0., 300., -300., 770.],
        };
        let taken = |class, hangs| {
            let mut draw = SceneDraw::new(class, "rgb", [None, None], Polys::EMPTY);
            draw.hangs = hangs;
            draw.seen_through(sight)
        };
        // A point between the lens and the leader, on the wall as on what hangs there.
        let hole = |s: TacticalSight| s.cut([0., 150., -150.], [0., 1., 0.]);
        assert!(hole(taken(Class::World, false)));
        for class in [Class::Model, Class::ModelTint] {
            assert_eq!(taken(class, true), sight);
            assert!(!hole(taken(class, false)));
            assert_eq!(taken(class, false).actor, sight.actor);
        }
        assert!(!hole(taken(Class::Particle, false)));
        assert_eq!(taken(Class::Sky, false), TacticalSight::default());
    }
}
