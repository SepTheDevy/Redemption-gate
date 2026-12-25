//! What the passes after the world can know of the surface at each pixel: which way it faces, what it is made of and
//! whether it glows. While ray tracing is on, its G-buffer holds all of it. Without it the device draws the same
//! textures for itself, beside the colour of the scene.
use super::*;
use crate::surface::{self, SurfaceView};

/// The surfaces of the world view just drawn, as large as the scene's colour: DLSS's render size while DLSS is on.
/// The normal and the colour are zero where no surface was drawn (the open sky) and where only the exact path drew: a
/// pass takes the normal from the depth buffer there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceViews {
    pub size: (u32, u32),
    /// Rgba16Float: the unit normal of the drawn triangle in the axes of the world, turned towards the eye. The share
    /// of the fog is in w.
    pub normal: wgpu::TextureView,
    /// Rgba8Unorm: the colour of the texture without any light, and in the alpha what the surface is made of, for the
    /// functions `surface_…` of [`crate::surface::wgsl`]. Glass, water and all else that is blended over a surface
    /// changes the alpha alone.
    pub albedo: wgpu::TextureView,
    /// R32Float: the depth along the view (clip w), without the steps of the depth buffer. Only ray tracing draws it.
    pub depth: Option<wgpu::TextureView>,
}

impl SurfaceViews {
    fn new(device: &wgpu::Device, size: (u32, u32)) -> SurfaceViews {
        let make = |label, format| {
            let usage =
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            Targets::texture(device, size.0, size.1, label, format, usage)
                .create_view(&Default::default())
        };
        SurfaceViews {
            size,
            normal: make("surface normals", crate::fast::RT_NORMAL_FORMAT),
            albedo: make("surface colours and kinds", crate::fast::RT_ALBEDO_FORMAT),
            depth: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Surfaces {
    /// The device's own textures, kept from frame to frame.
    own: Option<SurfaceViews>,
    /// The passes of the world view fill them.
    open: bool,
    /// The next of these passes clears them.
    clear: bool,
    /// What the passes of this frame's world view have filled, ray tracing's textures or the device's own.
    current: Option<SurfaceViews>,
    /// Draws the test picture.
    test: Option<wgpu::RenderPipeline>,
}

impl WgpuDevice {
    /// The surfaces of this frame's world view, from its last draw until [`RenderDevice::finish_world_image`]. `None`
    /// when nothing kept them: on the exact path, with multisampling, and without ray tracing in a frame that has no
    /// atmosphere. Ray tracing fills other textures in every second frame, so a bind group of them serves one frame.
    pub fn surface_views(&mut self) -> Option<SurfaceViews> {
        self.flush();
        self.surfaces.current.clone()
    }

    /// The G-buffer in the passes of `layer`, while ray tracing's world view is `traced`.
    fn gbuffer_of(&self, layer: Layer, traced: bool) -> GBuffer {
        match layer {
            Layer::Scene if traced => GBuffer::Traced,
            Layer::Scene if self.surfaces.open => GBuffer::Surfaces,
            _ => GBuffer::None,
        }
    }

    /// The G-buffer in the pass that will hold a request recorded now.
    pub(super) fn recorded_gbuffer(&self) -> GBuffer {
        self.gbuffer_of(self.layer, self.rt_open)
    }

    /// The G-buffer in a pass of `layer` that is carried out now.
    pub(super) fn pass_gbuffer(&self, layer: Layer) -> GBuffer {
        self.gbuffer_of(layer, self.rt_in_world)
    }

    /// The world view starts and the device keeps its surfaces in textures of its own, unless ray tracing has its
    /// G-buffer or a pixel has several samples and therefore no single surface.
    pub(super) fn open_surfaces(&mut self) {
        if self.layer != Layer::Scene || self.rt_open || self.samples > 1 {
            return;
        }
        // Requests from before the world view have pipelines without a G-buffer.
        if !self.seg.cmds.is_empty() {
            self.flush();
        }
        let size = self.scene_size();
        if self
            .surfaces
            .own
            .as_ref()
            .is_none_or(|own| own.size != size)
        {
            self.surfaces.own = Some(SurfaceViews::new(&self.device, size));
        }
        self.surfaces.open = true;
        self.surfaces.clear = true;
    }

    /// The world view ends. Textures that this frame did not fill are given back.
    pub(super) fn close_surfaces(&mut self) {
        if self.surfaces.open {
            self.flush();
            self.surfaces.open = false;
        } else {
            self.surfaces.own = None;
        }
    }

    /// The attachments of `gbuffer` in the order of [`GBuffer::slots`]. The first pass of a frame clears them.
    pub(super) fn gbuffer_attachments(
        &self,
        gbuffer: GBuffer,
    ) -> Vec<Option<wgpu::RenderPassColorAttachment<'_>>> {
        let (views, clear) = match gbuffer {
            GBuffer::None => return Vec::new(),
            GBuffer::Traced => (
                self.rt_gbuffer_views()
                    .map_or(Vec::new(), |views| views.map(Some).to_vec()),
                self.rt_clear_gbuffer,
            ),
            GBuffer::Surfaces => (
                self.surfaces.own.as_ref().map_or(Vec::new(), |own| {
                    vec![Some(&own.normal), None, Some(&own.albedo)]
                }),
                self.surfaces.clear,
            ),
        };
        let attachment = |view| wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: if clear {
                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                } else {
                    wgpu::LoadOp::Load
                },
                store: wgpu::StoreOp::Store,
            },
        };
        views.into_iter().map(|view| view.map(attachment)).collect()
    }

    /// A pass with `gbuffer` is recorded. The views are taken here because ray tracing goes on to its other textures
    /// when it has traced the frame.
    pub(super) fn gbuffer_drawn(&mut self, gbuffer: GBuffer) {
        match gbuffer {
            GBuffer::None => {}
            GBuffer::Traced => {
                self.rt_clear_gbuffer = false;
                self.surfaces.current =
                    self.rt_gbuffer_views()
                        .map(|[normal, depth, albedo, _]| SurfaceViews {
                            size: self.scene_size(),
                            normal: normal.clone(),
                            albedo: albedo.clone(),
                            depth: Some(depth.clone()),
                        });
            }
            GBuffer::Surfaces => {
                self.surfaces.clear = false;
                self.surfaces.current = self.surfaces.own.clone();
            }
        }
    }

    /// Ray tracing is turned off: its pipelines go, and what its passes have left of the frame.
    pub(super) fn drop_traced_surfaces(&mut self) {
        self.surfaces.current = None;
        self.pipelines
            .retain(|(key, _), _| key.gbuffer != GBuffer::Traced);
        if let Some(fast) = self.fast.as_mut() {
            fast.pipelines
                .retain(|(key, _), _| key.gbuffer != GBuffer::Traced);
        }
    }

    /// The image of the world lies finished in `rect` of the back buffer and nothing asks for its surfaces any more.
    /// The test picture ([`DeviceOptions::show_surfaces`]) takes its place.
    pub(super) fn finish_surfaces(&mut self, [x, y, w, h]: [u32; 4]) {
        let (Some(views), Some(view)) = (self.surfaces.current.take(), self.options.show_surfaces)
        else {
            return;
        };
        if w == 0 || h == 0 || x + w > self.width || y + h > self.height {
            return;
        }
        // DLSS puts its image there first.
        self.flush_all();
        let pipeline = self
            .surfaces
            .test
            .get_or_insert_with(|| test_pipeline(&self.device, view));
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("surface test picture"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&views.normal),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&views.albedo),
                },
            ],
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        crate::marks::mark(&mut enc, "idle");
        {
            perf::count(perf::Counter::RenderPasses, 1);
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("surface test picture"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.set_scissor_rect(x, y, w, h);
            pass.draw(0..3, 0..1);
        }
        crate::marks::mark(&mut enc, "final image");
        self.submit(enc);
        self.msaa_stale = self.msaa.is_some();
    }
}

fn test_pipeline(device: &wgpu::Device, view: SurfaceView) -> wgpu::RenderPipeline {
    let source = [
        surface::wgsl(),
        surface::wgsl_colours(),
        include_str!("../shaders/surfaces.wgsl").to_string(),
    ]
    .concat();
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("surface test picture"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let normals = f64::from(u8::from(view == SurfaceView::Normal));
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("surface test picture"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &[("NORMALS", normals)],
                ..Default::default()
            },
            // The alpha of the back buffer stays as the world left it.
            targets: &[Some(wgpu::ColorTargetState {
                format: TARGET_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::COLOR,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        surface::{Surface, SurfaceKind},
        world3d::{
            arena::{FrameArena, Polys},
            census::Class,
            fog::SceneFog,
            lightmap,
            projection::{CameraFrame, CameraRect, Lens},
            scene::{
                SceneDraw, SceneScratch, TFACTOR_WHITE, WorldVertex, WorldView,
                render_world_view_cleared,
            },
        },
    };

    const W: u32 = 320;
    const H: u32 = 64;
    /// The width of one strip of the picture.
    const STRIP: u32 = 32;
    /// The glow picture of the lamps, white all over.
    const GLOW_PICTURE: TextureId = 1;

    /// A view straight down on a floor that fills it, and the same floor in a colour that is hardly there.
    fn floor() -> (WorldView, FrameArena, [Polys; 2]) {
        let view = WorldView {
            rect: CameraRect::from_size(0, 0, W, H),
            lens: Lens {
                fov_deg: 90.0,
                near: 1.0,
                far: 1000.0,
            },
            camera: CameraFrame {
                pos: [40.0, 8.0, 100.0],
                forward: [0.0, 0.0, -1.0],
                right: [1.0, 0.0, 0.0],
                up: [0.0, 1.0, 0.0],
            },
            fog: SceneFog {
                mode: 0,
                near: 0.0,
                far: 1000.0,
                colour: [0; 3],
            },
            sky: None,
        };
        let mut arena = FrameArena::new();
        let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        let polys = [0xffc0_8040, 0x20c0_8040].map(|diffuse| {
            let polygon = corners.map(|[x, y]: [f64; 2]| WorldVertex {
                pos: [900.0 * x, 900.0 * y, 0.0],
                diffuse,
                uv: [[0.0; 2]; 2],
            });
            arena.push_polygons(&[polygon.to_vec()])
        });
        (view, arena, polys)
    }

    /// A pass over the strip `n`.
    fn pass(n: u32, class: Class, mode: &'static str, polys: Polys) -> SceneDraw {
        SceneDraw::new(class, mode, [None, None], polys).with_clip(Some(CameraRect::from_size(
            n * STRIP,
            0,
            STRIP,
            H,
        )))
    }

    /// The strips: glowing metal; wood in two passes; stone; a sky; glass over wood; water over its stone bed; a pane
    /// over wood that one hardly sees; soot on wood; a metal lamp with its glow picture, lit and gone out. Then the
    /// exact path draws over the stone and the sky, which leaves their surfaces as they are. The picture that
    /// `finish_world_image` leaves.
    fn picture(d: &mut WgpuDevice, view: Option<SurfaceView>) -> RgbImage {
        d.options.show_surfaces = view;
        d.surfaces.test = None;
        let (world, arena, [floor, faint]) = floor();
        let glowing = Surface {
            glows: true,
            ..Surface::new(SurfaceKind::Metal)
        };
        let [metal, wood, stone, glass, water] = [
            SurfaceKind::Metal,
            SurfaceKind::Wood,
            SurfaceKind::Stone,
            SurfaceKind::Glass,
            SurfaceKind::Water,
        ]
        .map(Surface::new);
        let world_pass =
            |n, mode, surface| pass(n, Class::World, mode, floor).with_surface(surface);
        let over = |n, mode, polys, surface| {
            pass(n, Class::Transparent, mode, polys).with_surface(surface)
        };
        let glow = |n, tfactor| SceneDraw {
            textures: [Some(GLOW_PICTURE), None],
            tfactor,
            ..world_pass(n, "solidglow", metal)
        };
        let street = world_pass(2, "rgb", stone);
        let sky = pass(3, Class::Sky, "rgb", floor);
        let draws = [
            world_pass(0, "rgb", glowing),
            world_pass(1, "rgb", wood),
            world_pass(1, "fullmodulate", wood),
            street,
            world_pass(4, "rgb", wood),
            world_pass(5, "rgb", stone),
            world_pass(6, "rgb", wood),
            world_pass(7, "rgb", wood),
            world_pass(8, "rgb", metal),
            glow(8, TFACTOR_WHITE),
            world_pass(9, "rgb", metal),
            glow(9, 0xff20_1008),
            sky,
            over(4, "rgba_texalpha", floor, glass),
            over(5, "full_modplusdest", floor, water),
            over(6, "rgba_texalpha", faint, glass),
            over(7, "rgba_texalpha", floor, Surface::default()),
        ];
        let exact = [street, sky];
        let clear = Some(Argb::new(0, 0, 0, 0));
        let mut scratch = SceneScratch::new();
        scratch.set_fast(true);
        d.begin_world_image();
        d.set_layer(Layer::Scene);
        d.surfaces_begin();
        render_world_view_cleared(d, &world, clear, &arena, &draws, &mut scratch).unwrap();
        scratch.set_fast(false);
        render_world_view_cleared(d, &world, None, &arena, &exact, &mut scratch).unwrap();
        let views = d.surface_views();
        assert_eq!(views.is_some(), d.samples == 1);
        if let Some(views) = views {
            assert_eq!((views.size, views.depth), ((W, H), None));
        }
        d.finish_world_image([0, 0, W, H]);
        assert_eq!(d.surface_views(), None);
        d.read_back_buffer().unwrap()
    }

    fn pixel(image: &RgbImage, x: u32, y: u32) -> [i32; 3] {
        let at = ((y * image.width + x) * 3) as usize;
        std::array::from_fn(|k| i32::from(image.rgb[at + k]))
    }

    fn near(a: [i32; 3], b: [i32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 2)
    }

    #[test]
    #[ignore = "Requires a graphics adapter"]
    fn surfaces_of_a_floor() {
        let mut d = WgpuDevice::new_offscreen(W, H, Default::default()).unwrap();
        let scope = d.device.push_error_scope(wgpu::ErrorFilter::Validation);
        lightmap::upload(&mut d, GLOW_PICTURE, 1, 1, &[0xffff]).unwrap();
        // A floor's light in the test picture.
        let kind = |kind: SurfaceKind| {
            let light = 0.78 + 0.22 * 0.8;
            kind.colour().map(|c| (f32::from(c) * light).round() as i32)
        };
        let world = picture(&mut d, None);
        let kinds = picture(&mut d, Some(SurfaceView::Kind));
        let normals = picture(&mut d, Some(SurfaceView::Normal));
        // What glows has white stripes and what covers another surface black ones.
        let (white, black) = (Some([255; 3]), Some([0; 3]));
        for (strip, (want, stripes)) in [
            (Some(SurfaceKind::Metal), white),
            (Some(SurfaceKind::Wood), None),
            (Some(SurfaceKind::Stone), None),
            (None, None),
            (Some(SurfaceKind::Glass), black),
            (Some(SurfaceKind::Water), black),
            (Some(SurfaceKind::Wood), None),
            (Some(SurfaceKind::Wood), None),
            (Some(SurfaceKind::Metal), white),
            (Some(SurfaceKind::Metal), None),
        ]
        .into_iter()
        .enumerate()
        {
            let want = want.map_or(([0; 3], [0; 3]), |k| (kind(k), [128, 128, 255]));
            // Between the stripes and on one of them.
            for (x, colour) in [(8, want.0), (17, stripes.unwrap_or(want.0))] {
                let (x, y) = (strip as u32 * STRIP + x, 32);
                let got = (pixel(&kinds, x, y), pixel(&normals, x, y));
                assert!(
                    near(got.0, colour) && near(got.1, want.1),
                    "strip {strip}: {got:?}, not {colour:?} and {:?}",
                    want.1
                );
            }
        }
        // Several samples a pixel: the world's own picture stays.
        assert!(d.set_anti_alias(AntiAlias::new(2)) > 1);
        let sampled = picture(&mut d, Some(SurfaceView::Kind));
        assert!(near(pixel(&sampled, 8, 32), pixel(&world, 8, 32)));
        if let Some(error) = super::super::block_on(scope.pop()) {
            panic!("{error}");
        }
    }
}
