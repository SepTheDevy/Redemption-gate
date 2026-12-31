//! The picture after the light pass: the target that keeps its linear light in full range, the pass that turns this
//! light into the game's eight bits, and what DLSS is told about the way of each pixel. Whatever needs the whole range
//! of a lamp or of the sun belongs between the light pass and [`Picture::grade`]. Whatever works on finished colour
//! belongs into its shader, and what repairs the eight bits of DLSS into [`Picture::smooth_darks`].
use super::{
    DlssState, DlssTargets, MOTION_FORMAT, SurfaceViews, TARGET_FORMAT, Targets, WgpuDevice,
    atmosphere::{Depth, cover, group_at},
    cinema::Cinema,
    dlss_jitter, f32s_to_bytes,
    glow::Glow,
};
use crate::{
    atmosphere::{Frame, Raster},
    style::{
        Style,
        mood::{Mood, SIDE},
    },
    world3d::scene::{PrevView, WorldView},
};
use std::sync::Arc;
use wgpu::{BindingResource as Binding, TextureFormat, TextureUsages as Usage};

/// Linear light with the exposure applied: 1 is white, lamps and the sun may lie above it.
pub(super) const RADIANCE: TextureFormat = TextureFormat::Rgba16Float;

/// Where the lights are worked out: the drawn scene before DLSS enlarges it, or the whole image.
pub(super) struct Stage<'a> {
    pub size: (u32, u32),
    pub colour: &'a wgpu::TextureView,
    pub depth: &'a wgpu::TextureView,
    /// The world's viewport in these targets, `[x, y, w, h]`.
    pub scissor: [u32; 4],
    pub raster: Raster,
    /// Pixels per side of one sample of the mist.
    pub cell: u32,
}

/// The last lit frame as the shader of [`Picture::motion`] takes it, in rows of four.
pub(super) type Past = [f32; 280];

/// What the frame after a lit one has to know of it.
pub(super) struct Seen {
    frame: u64,
    view: PrevView,
    /// The tactical observer in the world and his range.
    sight: [f32; 4],
    horizon: [f32; 256],
}

pub(super) struct Picture {
    grade: wgpu::RenderPipeline,
    /// The same with the colours of a look, which come from a table.
    grade_mood: wgpu::RenderPipeline,
    smooth_darks: wgpu::RenderPipeline,
    /// The colour table of the look on screen.
    mood: Option<(Arc<Style>, wgpu::TextureView)>,
    glow: Glow,
    cinema: Cinema,
    /// Whether the last picture was drawn small and with a look.
    refine: bool,
    smooth: wgpu::Sampler,
    motion: wgpu::RenderPipeline,
    past: wgpu::Buffer,
    radiance: Option<((u32, u32), wgpu::TextureView)>,
}

impl Picture {
    pub fn new(dev: &wgpu::Device, module: &wgpu::ShaderModule) -> Self {
        let pipe = |frag, target| {
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(frag),
                layout: None,
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("screen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(frag),
                    compilation_options: Default::default(),
                    targets: &[Some(target)],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        // The game's own use of the alpha channel goes on.
        let colour = wgpu::ColorTargetState {
            format: TARGET_FORMAT,
            blend: None,
            write_mask: wgpu::ColorWrites::COLOR,
        };
        Self {
            grade: pipe("grade", colour.clone()),
            grade_mood: pipe("grade_mood", colour.clone()),
            smooth_darks: pipe("smooth_darks", colour),
            mood: None,
            glow: Glow::new(dev, module),
            cinema: Cinema::new(dev, module),
            refine: false,
            smooth: dev.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Colour table"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            motion: pipe("motion", MOTION_FORMAT.into()),
            past: dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Last lit frame"),
                size: size_of::<Past>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            radiance: None,
        }
    }

    /// The target of the light pass, made anew when the size changes.
    pub fn radiance(&mut self, dev: &wgpu::Device, size: (u32, u32)) -> wgpu::TextureView {
        if let Some((was, view)) = &self.radiance
            && *was == size
        {
            return view.clone();
        }
        let view = Targets::texture(
            dev,
            size.0,
            size.1,
            "Radiance",
            RADIANCE,
            Usage::RENDER_ATTACHMENT | Usage::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        self.radiance = Some((size, view.clone()));
        view
    }

    /// Sees the light of the last light pass through the lens of a filmed take.
    pub fn refocus(
        &mut self,
        dev: &WgpuDevice,
        enc: &mut wgpu::CommandEncoder,
        stage: &Stage<'_>,
        params: &wgpu::Buffer,
        air: &Frame,
    ) {
        if let Some((_, radiance)) = &self.radiance {
            self.cinema.draw(dev, enc, stage, (params, radiance), air);
        }
    }

    /// The grain and the corners of a filmed take, on the finished image that `screen` describes.
    pub fn film(
        &self,
        dev: &WgpuDevice,
        view: &WorldView,
        screen: &wgpu::Buffer,
        enc: &mut wgpu::CommandEncoder,
    ) {
        let r = view.rect.device_viewport();
        self.cinema.film(dev, enc, screen, [r.x, r.y, r.w, r.h]);
    }

    /// Turns the light of the last light pass into the finished colour of the stage. A place with a look, which `dressed`
    /// brings along, gets its glow, the eyes that open behind a door, its colours and a darker edge. Then follow the
    /// tactical veil and the grain.
    pub fn grade(
        &mut self,
        dev: &WgpuDevice,
        enc: &mut wgpu::CommandEncoder,
        stage: &Stage<'_>,
        (params, streets): (&wgpu::Buffer, &wgpu::TextureView),
        dressed: Option<(&Frame, &SurfaceViews)>,
    ) {
        let gpu = &dev.device;
        let Some((size, radiance)) = &self.radiance else {
            return;
        };
        let radiance = self.cinema.seen().unwrap_or(radiance);
        self.refine = dressed.is_some();
        if let Some((air, _)) = dressed {
            self.glow
                .draw(dev, enc, (*size, radiance), air, stage.raster.phase);
            self.mood = Some(match self.mood.take() {
                Some((was, table)) if same_colours(&was, &air.room.style) => (was, table),
                _ => {
                    let style = air.room.style.clone();
                    let table = table(gpu, &dev.queue, &style.mood);
                    (style, table)
                }
            });
        }
        let toned = self.mood.as_ref().zip(dressed);
        let pipe = match toned {
            Some(_) => &self.grade_mood,
            None => &self.grade,
        };
        let shared = [
            (0, params.as_entire_binding()),
            (1, Binding::TextureView(stage.depth)),
            (6, Binding::TextureView(streets)),
            (11, Binding::TextureView(radiance)),
            (12, self.past.as_entire_binding()),
        ];
        let own = toned.map(|((_, table), (_, surfaces))| {
            [
                (16, Binding::TextureView(&surfaces.normal)),
                (17, Binding::TextureView(&surfaces.albedo)),
                (24, Binding::TextureView(table)),
                (25, Binding::Sampler(&self.smooth)),
            ]
        });
        let glow = self.glow.finished().filter(|_| toned.is_some());
        let bindings = group_at(
            gpu,
            pipe,
            shared
                .into_iter()
                .chain(own.into_iter().flatten())
                .chain(glow.into_iter().flatten()),
        );
        cover(
            enc,
            "Finished picture",
            stage.colour,
            wgpu::LoadOp::Load,
            Some(stage.scissor),
            pipe,
            &bindings,
        );
    }

    /// Takes the steps of eight bits out of the dark parts of the picture that DLSS has enlarged, on its way to the
    /// screen. What was drawn in full size has none.
    pub fn smooth_darks(&self, dev: &WgpuDevice, view: &WorldView, enc: &mut wgpu::CommandEncoder) {
        let Some(dlss) = dev.dlss.as_ref().filter(|_| self.refine) else {
            return;
        };
        let bindings = group_at(
            &dev.device,
            &self.smooth_darks,
            [
                (34, self.glow.rows()),
                (39, Binding::TextureView(&dlss.targets.out_view)),
            ],
        );
        let r = view.rect.device_viewport();
        cover(
            enc,
            "Smooth darks",
            &dev.target_view,
            wgpu::LoadOp::Load,
            Some([r.x, r.y, r.w, r.h]),
            &self.smooth_darks,
            &bindings,
        );
        crate::marks::mark(enc, "smooth darks");
    }

    /// Completes the motion the scene drew: the open sky draws without depth and leaves none, and what was hidden in
    /// the last frame must not be looked for in it.
    pub fn motion(
        &self,
        dev: &WgpuDevice,
        enc: &mut wgpu::CommandEncoder,
        targets: &DlssTargets,
        scissor: [u32; 4],
        params: &wgpu::Buffer,
        past: &Past,
    ) {
        dev.write_buf(&self.past, 0, f32s_to_bytes(past));
        let bindings = group_at(
            &dev.device,
            &self.motion,
            [
                (0, params.as_entire_binding()),
                (1, Binding::TextureView(&targets.zcopy_view)),
                (12, self.past.as_entire_binding()),
                (13, Binding::TextureView(&targets.drawn.1)),
                (14, Binding::TextureView(&targets.before.1)),
            ],
        );
        cover(
            enc,
            "Completed motion",
            &targets.motion_view,
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            Some(scissor),
            &self.motion,
            &bindings,
        );
    }
}

/// Whether one colour table serves both looks. Another visit to a place reads its look again.
fn same_colours(a: &Arc<Style>, b: &Arc<Style>) -> bool {
    Arc::ptr_eq(a, b) || a.mood == b.mood
}

/// Finished colour in, finished colour out: [`SIDE`] steps for red, green and blue.
fn table(dev: &wgpu::Device, queue: &wgpu::Queue, mood: &Mood) -> wgpu::TextureView {
    let side = SIDE as u32;
    let size = wgpu::Extent3d {
        width: side,
        height: side,
        depth_or_array_layers: side,
    };
    let texture = dev.create_texture(&wgpu::TextureDescriptor {
        label: Some("Colour table"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: TextureFormat::Rgba16Float,
        usage: Usage::TEXTURE_BINDING | Usage::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    queue.write_texture(
        texture.as_image_copy(),
        bytemuck::cast_slice(&mood.table()),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(side * 8),
            rows_per_image: Some(side),
        },
        size,
    );
    texture.create_view(&Default::default())
}

impl WgpuDevice {
    /// The targets the lights of a frame are drawn on: those of the scene before DLSS enlarges it with `small`.
    pub(super) fn stage(&self, view: &WorldView, quality: usize, small: bool) -> Stage<'_> {
        let r = view.rect.device_viewport();
        let rect = [r.x, r.y, r.w, r.h];
        let output = (self.width, self.height);
        let mut stage = Stage {
            size: output,
            colour: &self.target_view,
            depth: self.scene_depth().1,
            scissor: rect,
            raster: Raster::screen(view, output),
            cell: 2,
        };
        if let Some(st) = self.dlss.as_ref().filter(|_| small) {
            stage.size = st.targets.render;
            stage.colour = &st.targets.color_view;
            stage.scissor = st.scale_rect(rect);
            stage.raster = grid(output, st.scale, st.jitter, stage.scissor, st.frame);
        }
        // The low setting saves on the mist, unless DLSS has already done so.
        if quality == 0 && stage.size == output {
            stage.cell = 3;
        }
        stage
    }

    /// The depth of the world in the size and with the samples it was drawn with, and how it is kept.
    pub(super) fn scene_depth(&self) -> (Depth, &wgpu::TextureView) {
        match (&self.dlss, &self.msaa) {
            (Some(dlss), _) => (Depth::Fine, &dlss.targets.zcopy_view),
            (_, Some(ms)) => (Depth::Samples, &ms.depth),
            _ => (Depth::Drawn, &self.depth_view),
        }
    }
}

impl DlssState {
    /// The last lit frame, to find the pixels of this one in it. The motion the scene has drawn is set aside for
    /// [`Picture::motion`] to complete. `None` when DLSS has no history that belongs to this view.
    pub(super) fn past(&mut self, view: &WorldView, air: &Frame) -> Option<Past> {
        let now = PrevView::of(view);
        let [x, y, z, range] = air.sight;
        let [ex, ey, ez] = now.camera.pos.map(|v| v as f32);
        let last = self.seen.replace(Seen {
            frame: self.frame,
            view: now,
            sight: [ex + x, ey + y, ez + z, range],
            horizon: air.horizon,
        })?;
        if last.frame + 1 != self.frame || self.reset {
            return None;
        }
        let before = last.view;
        self.targets.free_motion();
        let [x, y, z] = far_point(&now, &before);
        let step = on_screen(
            &before,
            std::array::from_fn(|i| now.camera.pos[i] - before.camera.pos[i]),
        );
        let jitter = [self.jitter, dlss_jitter(last.frame, self.phases)].map(|j| j.map(f64::from));
        let q = before.lens.q();
        let rows = [
            [x[0], x[1], x[2], step[0]],
            [y[0], y[1], y[2], step[1]],
            [z[0], z[1], z[2], step[2]],
            [self.scale[0], self.scale[1], jitter[0][0], jitter[0][1]],
            [
                jitter[1][0],
                jitter[1][1],
                q,
                f64::from(before.lens.near) * q,
            ],
        ];
        let mut past = [0.; 280];
        let rows = rows.into_iter().flatten().map(|v| v as f32);
        for (to, from) in past
            .iter_mut()
            .zip(rows.chain(last.sight).chain(last.horizon))
        {
            *to = from;
        }
        Some(past)
    }
}

/// The sample points of a scene drawn at `scale` times the size of the finished image, moved by `jitter` of its own
/// pixels. `part` is the covered rectangle `[x, y, w, h]` in these pixels.
fn grid(
    output: (u32, u32),
    scale: [f64; 2],
    jitter: [f32; 2],
    part: [u32; 4],
    frame: u64,
) -> Raster {
    let [x, y, w, h] = part.map(f64::from);
    let [sx, sy] = scale;
    Raster {
        size: output,
        shift: [
            (f64::from(jitter[0]) / sx) as f32,
            (f64::from(jitter[1]) / sy) as f32,
        ],
        clip: [x / sx, y / sy, (x + w) / sx, (y + h) / sy].map(|v| v as f32),
        phase: (1 + frame % 64) as f32,
    }
}

/// Where a point infinitely far away was on the screen before: three rows of a matrix for its place (x, y, 1) now.
/// Pixel centres lie at one half.
fn far_point(now: &PrevView, before: &PrevView) -> [[f64; 3]; 3] {
    // The direction seen at a place is linear in it.
    let (f, x, y) = lens(now);
    let c = &now.camera;
    let ray: [[f64; 3]; 3] = [
        c.right.map(|v| v / f),
        c.up.map(|v| -v / f),
        std::array::from_fn(|i| c.forward[i] + (y * c.up[i] - x * c.right[i]) / f),
    ];
    let columns = ray.map(|d| on_screen(before, d));
    std::array::from_fn(|row| columns.map(|c| c[row]))
}

/// The focal length of a view and the middle of its picture.
fn lens(view: &PrevView) -> (f64, f64, f64) {
    let (x, y) = view.rect.centre();
    (f64::from(view.lens.focal(&view.rect)), x + 0.5, y + 0.5)
}

/// The place (x, y, 1) at which `view` shows a step of its eye by `d`, times its depth.
fn on_screen(view: &PrevView, d: [f64; 3]) -> [f64; 3] {
    let dot = |a: [f64; 3]| a[0] * d[0] + a[1] * d[1] + a[2] * d[2];
    let (f, x, y) = lens(view);
    let c = &view.camera;
    let z = dot(c.forward);
    [x * z + f * dot(c.right), y * z - f * dot(c.up), z]
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::device::{Argb, ClearFlags, Dlss, Layer, RenderDevice};
    use crate::style::mood::{Lean, Pull};
    use crate::world3d::projection::{CameraFrame, CameraRect, Lens};

    /// A camera turned to the side and tilted, both in radians.
    fn looking(turn: f64, tilt: f64, fov_deg: f32) -> PrevView {
        let ((s, c), (u, t)) = (turn.sin_cos(), tilt.sin_cos());
        PrevView {
            rect: CameraRect::from_size(0, 0, 2560, 1213),
            lens: Lens {
                fov_deg,
                near: 8.,
                far: 4096.,
            },
            camera: CameraFrame {
                pos: [0.; 3],
                forward: [s * t, c * t, u],
                right: [c, -s, 0.],
                up: [-s * u, -c * u, t],
            },
        }
    }

    #[test]
    fn the_sky_is_found_where_it_was() {
        let place = |v: &PrevView, d: [f64; 3]| {
            let along = |a: [f64; 3]| a.iter().zip(d).map(|(a, d)| a * d).sum::<f64>();
            let f = f64::from(v.lens.focal(&v.rect)) / along(v.camera.forward);
            let (x, y) = v.rect.centre();
            [
                x + 0.5 + f * along(v.camera.right),
                y + 0.5 - f * along(v.camera.up),
            ]
        };
        let (before, now) = (looking(0.40, -0.20, 60.), looking(0.43, -0.16, 57.));
        let way = far_point(&now, &before);
        for d in [[0.4, 0.9, -0.1], [0.1, 1., 0.2], [0.7, 0.6, -0.3]] {
            let [x, y] = place(&now, d);
            let [u, v, w] = way.map(|row| row[0] * x + row[1] * y + row[2]);
            let [a, b] = place(&before, d);
            assert!((u / w - a).abs() < 1e-6 && (v / w - b).abs() < 1e-6);
        }
    }

    #[test]
    fn a_smaller_picture_looks_along_the_same_lines() {
        let (output, render) = ([2560., 1600.], [1707., 1067.]);
        let scale = [render[0] / output[0], render[1] / output[1]];
        let jitter = [0.3125, -0.4375];
        let raster = grid((2560, 1600), scale, jitter, [0, 100, 1707, 800], 70);
        for axis in 0..2 {
            for pixel in [0.5, 371.5, 1066.5] {
                // As the shader finds the place on the screen, and as the scene was drawn: scaled, then moved.
                let lit = pixel / render[axis] * output[axis] - f64::from(raster.shift[axis]);
                let drawn = (pixel - f64::from(jitter[axis])) / scale[axis];
                assert!((lit - drawn).abs() < 1e-4, "{lit} {drawn}");
            }
        }
        assert_eq!(raster.size, (2560, 1600));
        assert_eq!(raster.clip[0], 0.);
        assert!(
            (raster.clip[1] - 149.953).abs() < 1e-2 && (raster.clip[3] - 1349.578).abs() < 1e-2
        );
        assert_eq!(raster.phase, 7.);
    }

    /// A device on which DLSS only goes through the motions: it counts its frames and takes the scene in full size,
    /// but enlarges nothing.
    fn rehearsal(size: (u32, u32)) -> WgpuDevice {
        let mut device = WgpuDevice::new_offscreen(size.0, size.1, Default::default()).unwrap();
        device.dlss_pipes();
        device.dlss = Some(DlssState {
            mode: Dlss { step: 1 },
            targets: DlssTargets::new(&device.device, size, size),
            scale: [1.; 2],
            phases: 1,
            frame: 0,
            jitter: [0.; 2],
            reset: true,
            pending: false,
            clear_motion: true,
            globals_due: true,
            rect: None,
            recorded: None,
            held: false,
            lit: false,
            seen: None,
            #[cfg(vtm_dlss)]
            feature: None,
        });
        device
    }

    /// A wall across the view, with a board in front of its left half.
    fn scene(device: &mut WgpuDevice, lens: &Lens, board: bool) {
        let half = device.width as i32 / 2;
        let rows = device.height as i32;
        let everything = ClearFlags {
            target: true,
            zbuffer: true,
            stencil: false,
        };
        let mut fill = |rect: Option<&[_]>, grey, distance: f32| {
            let depth = lens.q() as f32 * (1. - lens.near / distance);
            device.clear(rect, everything, Argb::new(255, grey, grey, grey), depth, 0);
        };
        fill(None, 90, 320.);
        if board {
            fill(Some(&[[0, 0, half, rows]]), 140, 120.);
        }
        device.flush();
        // Cleared rectangles alone do not count as a scene.
        if let Some(st) = &mut device.dlss {
            st.pending = true;
        }
    }

    /// The lights must reach the picture before DLSS takes it, once per frame, and a place that comes into view must
    /// not be looked for in the frame before.
    pub fn verify_order(view: &WorldView, air: &Frame) {
        let size = (view.rect.x1 as u32, view.rect.y1 as u32);
        let mut plain = WgpuDevice::new_offscreen(size.0, size.1, Default::default()).unwrap();
        scene(&mut plain, &view.lens, true);
        let dark = plain.read_back_buffer().unwrap().rgb;
        plain.draw_air(air, view);
        let lit = plain.read_back_buffer().unwrap().rgb;
        let apart =
            |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(apart(&dark, &lit) > 20, "the lights changed nothing");

        let mut device = rehearsal(size);
        let state = |d: &WgpuDevice| {
            let st = d.dlss.as_ref().unwrap();
            (st.frame, st.held, st.pending)
        };
        device.set_layer(Layer::Scene);
        device.expect_atmosphere(true);
        scene(&mut device, &view.lens, true);
        assert_eq!(state(&device), (0, true, true), "DLSS did not wait");
        device.draw_air(air, view);
        assert_eq!(state(&device), (1, false, false));
        let input = device.dlss.as_ref().unwrap().targets.color.clone();
        let taken = device.read_texture(&input).unwrap().rgb;
        println!(
            "With and without DLSS at most {} apart",
            apart(&lit, &taken)
        );
        assert!(apart(&lit, &taken) <= 2, "DLSS took another picture");

        // The board is gone. The motion is two numbers of half precision, of which the first one is looked at: twice
        // the width, 386, sends a place out of the picture.
        device.set_layer(Layer::Ui);
        device.set_layer(Layer::Scene);
        device.expect_atmosphere(true);
        scene(&mut device, &view.lens, false);
        device.draw_air(air, view);
        assert_eq!(state(&device), (2, false, false));
        let motion = device.dlss.as_ref().unwrap().targets.motion.clone();
        let motion = device.read_texture(&motion).unwrap();
        let across = |x: u32| {
            let at = 3 * (64 * motion.width + x) as usize;
            u16::from_le_bytes([motion.rgb[at], motion.rgb[at + 1]])
        };
        assert_eq!((across(40), across(150)), (0x5E08, 0));

        // Lights that were announced and never drawn must not keep the picture back, and the plain picture starts
        // without the history of the lit one.
        device.expect_atmosphere(true);
        scene(&mut device, &view.lens, false);
        device.set_layer(Layer::Ui);
        assert_eq!(state(&device), (3, false, false));
        device.set_layer(Layer::Scene);
        device.expect_atmosphere(false);
        assert!(device.dlss.as_ref().unwrap().reset);
        scene(&mut device, &view.lens, false);
        device.flush_all();
        assert_eq!(state(&device), (4, false, false));
    }

    #[test]
    #[ignore = "Requires a graphics adapter"]
    fn the_card_finds_the_colours_of_the_look() {
        let device = WgpuDevice::new_offscreen(64, 64, Default::default()).unwrap();
        let lean = |colour, amount| Lean { colour, amount };
        let mood = Mood {
            contrast: [1.18, 0.4],
            black: [0.02, 0.024, 0.02],
            toe: 0.3,
            saturation: [0.95, 1.05, 1.2],
            lean: [
                lean([0.11, 0.13, 0.12], 0.6),
                lean([0.46, 0.47, 0.42], 0.22),
                lean([1., 0.84, 0.6], 0.3),
            ],
            pulls: vec![Pull {
                from: 268.,
                width: 80.,
                to: 185.,
                strength: 0.85,
                chroma: 0.42,
            }],
            night: 0.2,
            ..Mood::default()
        };
        let shader = include_str!("../shaders/picture.wgsl");
        let start = shader.find("fn in_mood").unwrap();
        let end = start + shader[start..].find("\n}").unwrap() + 2;
        let smooth = device.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let colours = [
            [0.; 3],
            [0.07, 0.06, 0.05],
            [0.2; 3],
            [0.5; 3],
            [1.; 3],
            [0.62, 0.1, 0.1],
            [0.2, 0.26, 0.45],
            [0.78, 0.62, 0.12],
            [0.95, 0.55, 0.2],
            [0.55, 0.42, 0.36],
            [0.1, 0.35, 0.3],
        ];
        let seen = super::super::ask::ask(
            &device,
            &format!(
                "@group(0) @binding(2) var mood: texture_3d<f32>;
                @group(0) @binding(3) var mood_smooth: sampler;
                {}
                fn answer(p:vec4f)->vec4f {{return vec4f(in_mood(p.rgb),1.);}}",
                &shader[start..end]
            ),
            &colours.map(|[r, g, b]| [r, g, b, 1.]),
            &[
                Binding::TextureView(&table(&device.device, &device.queue, &mood)),
                Binding::Sampler(&smooth),
            ],
        );
        for (c, seen) in colours.iter().zip(seen) {
            let want = mood.grade(*c);
            for i in 0..3 {
                let off = (seen[i] - want[i]).abs();
                assert!(off < 0.012, "{c:?} should be {want:?} and is {seen:?}");
            }
        }
    }
}
