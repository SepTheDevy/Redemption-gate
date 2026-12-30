//! Directional and local shadows, contact occlusion and in-scattering, then
//! a depth-aware resolve onto the world. The UI never enters these passes.
//! With DLSS on they work on the small scene it enlarges afterwards.
use super::{
    SurfaceViews, TARGET_FORMAT, Targets, WgpuDevice,
    air::Air,
    f32s_to_bytes, glow,
    picture::{Past, Picture, RADIANCE, Stage},
    relight::{Pipes, Relight},
};
use crate::{
    atmosphere::{Frame, Interior, LOCAL_SHADOWS, MAX_PLUMES, Raster, STREET, Source, TERRAIN},
    bounce, lights, magic, movers, sight,
    style::manner,
    surface,
    world3d::scene::WorldView,
};
use std::sync::Arc;
use wgpu::{BindingResource as Binding, TextureFormat, TextureUsages as Usage};

const SHADOW: TextureFormat = TextureFormat::Depth32Float;
const VOLUME: TextureFormat = TextureFormat::Rgba16Float;

/// How the scene keeps its depth for the shaders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Depth {
    /// The sixteen bits it was drawn with.
    Drawn,
    /// The same with several samples per pixel.
    Samples,
    /// The copy for DLSS in full precision, which leaves no steps in the light on a distant floor.
    Fine,
}

pub(super) struct AirGpu {
    depth: Depth,
    params: wgpu::Buffer,
    /// The same values for what is drawn on the finished image.
    screen: wgpu::Buffer,
    open: wgpu::RenderPipeline,
    local: wgpu::RenderPipeline,
    block: wgpu::RenderPipeline,
    contacts: wgpu::RenderPipeline,
    march: wgpu::RenderPipeline,
    resolve: wgpu::RenderPipeline,
    /// Lights places that have a look of their own. It needs one surface for each pixel.
    relight: Option<Relight>,
    /// Whether that one did the frame that is being drawn.
    dressed: bool,
    /// The air of the same places.
    air: Option<Air>,
    dust: wgpu::RenderPipeline,
    compare: wgpu::Sampler,
    soft: wgpu::Sampler,
    shadow: wgpu::TextureView,
    shadow_size: (u32, u32),
    nearby: wgpu::TextureView,
    ground: wgpu::Texture,
    ground_view: wgpu::TextureView,
    streets: wgpu::TextureView,
    /// Stands in for the surfaces of a picture that has none.
    blank: wgpu::TextureView,
    casters: wgpu::Buffer,
    resident: Option<Arc<Interior>>,
    targets: Option<Images>,
    picture: Picture,
}

const FACE: u32 = 256;

fn street_texture(dev: &wgpu::Device, size: u32) -> wgpu::Texture {
    Targets::texture(
        dev,
        size,
        size,
        "Street surfaces",
        TextureFormat::Rgba16Sint,
        Usage::COPY_DST | Usage::TEXTURE_BINDING,
    )
}

fn depth_map(dev: &wgpu::Device, w: u32, h: u32, name: &str) -> wgpu::TextureView {
    Targets::texture(
        dev,
        w,
        h,
        name,
        SHADOW,
        Usage::RENDER_ATTACHMENT | Usage::TEXTURE_BINDING,
    )
    .create_view(&Default::default())
}

struct Images {
    size: (u32, u32, u32),
    contacts: wgpu::TextureView,
    volume: wgpu::TextureView,
}

fn vertices(dev: &wgpu::Device, size: u64) -> wgpu::Buffer {
    dev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Sun casters"),
        size: size.max(4096).next_power_of_two(),
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn group(
    dev: &wgpu::Device,
    pipe: &wgpu::RenderPipeline,
    entries: &[Binding<'_>],
) -> wgpu::BindGroup {
    group_at(dev, pipe, (0..).zip(entries.iter().cloned()))
}

/// The inputs of a pass, each with its slot.
pub(super) fn group_at<'a>(
    dev: &wgpu::Device,
    pipe: &wgpu::RenderPipeline,
    entries: impl IntoIterator<Item = (u32, Binding<'a>)>,
) -> wgpu::BindGroup {
    let resources = entries
        .into_iter()
        .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
        .collect::<Vec<_>>();
    dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Atmosphere"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &resources,
    })
}

/// One pass over the whole target, or over the part `[x, y, w, h]` of it.
pub(super) fn cover(
    enc: &mut wgpu::CommandEncoder,
    name: &str,
    target: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    part: Option<[u32; 4]>,
    pipe: &wgpu::RenderPipeline,
    bindings: &wgpu::BindGroup,
) {
    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(name),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    if let Some([x, y, w, h]) = part {
        pass.set_scissor_rect(x, y, w, h);
    }
    pass.set_pipeline(pipe);
    pass.set_bind_group(0, bindings, &[]);
    pass.draw(0..3, 0..1);
}

/// The files of the light passes in their order.
const SHADERS: [(&str, &str); 7] = [
    ("atmosphere", include_str!("../shaders/atmosphere.wgsl")),
    ("lanterns", include_str!("../shaders/lanterns.wgsl")),
    ("prague", include_str!("../shaders/prague.wgsl")),
    ("picture", include_str!("../shaders/picture.wgsl")),
    ("glow", glow::WGSL),
    ("manner", manner::WGSL),
    ("people", include_str!("../shaders/people.wgsl")),
];
/// Those for places with a look of their own. There every lamp has a map of the walls it sees, and the lanterns with
/// six maps for everything give way to one sheet for what moves.
pub(super) const DRESSED: [(&str, &str); 16] = [
    SHADERS[0],
    ("movers", movers::WGSL),
    SHADERS[2],
    SHADERS[3],
    SHADERS[4],
    SHADERS[5],
    SHADERS[6],
    ("lamps", lights::WGSL),
    ("sight", sight::WGSL),
    ("bounce", bounce::WGSL),
    ("windows", include_str!("../shaders/windows.wgsl")),
    ("materials", include_str!("../shaders/materials.wgsl")),
    ("relight", include_str!("../shaders/relight.wgsl")),
    ("air", include_str!("../shaders/air.wgsl")),
    ("weather", include_str!("../shaders/weather.wgsl")),
    ("magic", magic::WGSL),
];

/// The text of light passes for one kind of depth. Files in the folder that the variable `VTM_SHADERS` names take
/// the place of the built-in ones, which saves a build for every step of tuning.
pub(super) fn shader(depth: Depth, files: &[(&str, &str)], fast: bool) -> String {
    let folder = std::env::var_os("VTM_SHADERS").map(std::path::PathBuf::from);
    let mut wgsl = format!("const FAST_LIGHTING = {fast};\n");
    for (name, built_in) in files {
        let file = folder.as_ref().map(|f| f.join(name).with_extension("wgsl"));
        match file.and_then(|f| std::fs::read_to_string(f).ok()) {
            Some(own) => wgsl += &own,
            None => wgsl += built_in,
        }
        wgsl += "\n";
    }
    wgsl += &surface::wgsl();
    let declared = "scene_depth: texture_depth_2d";
    match depth {
        Depth::Drawn => wgsl,
        Depth::Samples => wgsl.replace(declared, "scene_depth: texture_depth_multisampled_2d"),
        Depth::Fine => wgsl
            .replace(declared, "scene_depth: texture_2d<f32>")
            .replace(
                "textureLoad(scene_depth,px,0)",
                "textureLoad(scene_depth,px,0).x",
            ),
    }
}

impl AirGpu {
    fn new(dev: &wgpu::Device, queue: &wgpu::Queue, depth: Depth, fast: bool) -> Self {
        // A counter that ends every loop after a while would cost the light pass a tenth of its time.
        let checks = wgpu::ShaderRuntimeChecks {
            force_loop_bounding: false,
            ..wgpu::ShaderRuntimeChecks::checked()
        };
        let module = |label, files: &[_]| {
            let shader = wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(shader(depth, files, fast).into()),
            };
            // SAFETY: all loops in these files end. They count up to a fixed number or to one that
            // this program wrote. All other checks stay.
            unsafe { dev.create_shader_module_trusted(shader, checks) }
        };
        let plain = module("Window light", &SHADERS);
        let shadow_vertex = [Some(wgpu::VertexBufferLayout {
            array_stride: 12,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            }],
        })];
        let pipe_from = |module: &wgpu::ShaderModule,
                         vert,
                         frag: Option<&str>,
                         fmt: TextureFormat,
                         cmp: Option<wgpu::CompareFunction>| {
            let mut target = wgpu::ColorTargetState::from(fmt);
            if vert == "mote" {
                target.blend = Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::SrcAlpha,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::Zero,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                });
            }
            let targets = [Some(target)];
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(frag.unwrap_or(vert)),
                layout: None,
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vert),
                    compilation_options: Default::default(),
                    buffers: if cmp.is_some() { &shadow_vertex } else { &[] },
                },
                primitive: Default::default(),
                depth_stencil: cmp.map(|test| wgpu::DepthStencilState {
                    format: SHADOW,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(test),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: frag.map(|name| wgpu::FragmentState {
                    module,
                    entry_point: Some(name),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipe = |vert, frag, fmt, cmp| pipe_from(&plain, vert, frag, fmt, cmp);
        let (relight, mist) = (depth != Depth::Samples)
            .then(|| {
                let own = module("Light of a look", &DRESSED);
                let pipe = |vert, frag, fmt| pipe_from(&own, vert, Some(frag), fmt, None);
                let pipes = Pipes {
                    lamp_contacts: fast.then(|| pipe("screen", "lamp_contacts", VOLUME)),
                    light: pipe(
                        "screen",
                        if fast { "fast_relit" } else { "relit" },
                        RADIANCE,
                    ),
                    dust: pipe("mote", "dust", TARGET_FORMAT),
                };
                (Relight::new(dev, queue, &own, pipes), Air::new(dev, &own))
            })
            .unzip();
        let uniform = |label| {
            dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: crate::atmosphere::PARAM_BYTES,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let compare = dev.create_sampler(&wgpu::SamplerDescriptor {
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let soft = dev.create_sampler(&wgpu::SamplerDescriptor {
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let ground = Targets::texture(
            dev,
            TERRAIN as u32,
            TERRAIN as u32,
            "Heights under mist",
            TextureFormat::Rgba16Sint,
            Usage::COPY_DST | Usage::TEXTURE_BINDING,
        );
        let ground_view = ground.create_view(&Default::default());
        Self {
            depth,
            ground,
            ground_view,
            streets: street_texture(dev, 1).create_view(&Default::default()),
            shadow_size: (1, 1),
            shadow: depth_map(dev, 1, 1, "Sky"),
            nearby: depth_map(dev, FACE * 6, FACE * LOCAL_SHADOWS as u32, "Lamp shadows"),
            local: pipe(
                "local_caster",
                None,
                SHADOW,
                Some(wgpu::CompareFunction::Less),
            ),
            params: uniform("Room lights"),
            screen: uniform("Room lights on the screen"),
            open: pipe(
                "aperture",
                None,
                SHADOW,
                Some(wgpu::CompareFunction::Always),
            ),
            block: pipe("caster", None, SHADOW, Some(wgpu::CompareFunction::Less)),
            contacts: pipe("screen", Some("contacts"), VOLUME, None),
            march: pipe("screen", Some("integrate"), VOLUME, None),
            resolve: pipe("screen", Some("illuminate"), RADIANCE, None),
            relight,
            dressed: false,
            air: mist,
            dust: pipe("mote", Some("dust"), TARGET_FORMAT, None),
            compare,
            soft,
            blank: Targets::texture(
                dev,
                1,
                1,
                "No surfaces",
                TextureFormat::Rgba8Unorm,
                Usage::TEXTURE_BINDING,
            )
            .create_view(&Default::default()),
            casters: vertices(dev, 4096),
            resident: None,
            targets: None,
            picture: Picture::new(dev, &plain),
        }
    }

    /// Makes the reduced targets for a picture of this size, with one sample of the mist for `cell` pixels a side.
    fn fit(&mut self, gpu: &wgpu::Device, (w, h): (u32, u32), cell: u32) {
        let size = (w, h, cell);
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let reduced = |name, scale| {
            Targets::texture(
                gpu,
                w.div_ceil(scale),
                h.div_ceil(scale),
                name,
                VOLUME,
                Usage::RENDER_ATTACHMENT | Usage::TEXTURE_BINDING,
            )
            .create_view(&Default::default())
        };
        self.targets = Some(Images {
            size,
            contacts: reduced("Ambient visibility", 2),
            volume: reduced("Haze", cell),
        });
    }

    /// Brings the casters and the surveyed ground up to date. Returns the number of vertices of the level, and of the
    /// level with the actors.
    fn upload(&mut self, dev: &WgpuDevice, air: &Frame) -> (u32, u32) {
        let gpu = &dev.device;
        let static_mesh = &air.room.triangles;
        let split = static_mesh.len() as u32;
        let count = split + air.actors.len() as u32;
        let bytes = u64::from(count) * 12;
        if self.casters.size() < bytes {
            self.casters = vertices(gpu, bytes);
            self.resident = None;
        }
        if self
            .resident
            .as_ref()
            .is_none_or(|m| !Arc::ptr_eq(m, &air.room))
        {
            if !static_mesh.is_empty() {
                dev.write_buf(&self.casters, 0, f32s_to_bytes(static_mesh.as_flattened()));
            }
            if !air.room.terrain.is_empty() {
                let bytes: Vec<u8> = air
                    .room
                    .terrain
                    .iter()
                    .flatten()
                    .flat_map(|z| z.to_le_bytes())
                    .collect();
                dev.write_tex(
                    self.ground.as_image_copy(),
                    &bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(TERRAIN as u32 * 8),
                        rows_per_image: None,
                    },
                    self.ground.size(),
                );
            }
            if !air.room.streets.is_empty() {
                let map = street_texture(gpu, STREET as u32);
                let bytes: Vec<u8> = air
                    .room
                    .streets
                    .iter()
                    .flatten()
                    .flat_map(|z| z.to_le_bytes())
                    .collect();
                dev.write_tex(
                    map.as_image_copy(),
                    &bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(STREET as u32 * 8),
                        rows_per_image: None,
                    },
                    map.size(),
                );
                self.streets = map.create_view(&Default::default());
            }
            self.resident = Some(air.room.clone());
        }
        if !air.actors.is_empty() {
            dev.write_buf(
                &self.casters,
                u64::from(split) * 12,
                f32s_to_bytes(air.actors.as_flattened()),
            );
        }
        (split, count)
    }

    /// Draws the shadow maps of the sun or moon and of the nearest `lamps`.
    fn cast(
        &self,
        gpu: &wgpu::Device,
        air: &Frame,
        lamps: u32,
        (split, count): (u32, u32),
        enc: &mut wgpu::CommandEncoder,
    ) {
        if air.room.has_sun() {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Sun through windows"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(if air.room.source == Source::Sun {
                            1.
                        } else {
                            0.
                        }),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            // Only panes start transparent. The walls, window bars, furniture
            // and animated characters all write their nearest light-space depth.
            let pane_end = air.room.aperture_vertices;
            pass.set_vertex_buffer(0, self.casters.slice(..));
            for (pipe, range) in [(&self.open, 0..pane_end), (&self.block, pane_end..count)] {
                let bindings = group(gpu, pipe, &[self.params.as_entire_binding()]);
                pass.set_pipeline(pipe);
                pass.set_bind_group(0, &bindings, &[]);
                pass.draw(range, 0..1);
            }
        }
        crate::marks::mark(enc, "sun map");
        crate::marks::note(|| {
            format!(
                "level triangles {} actor triangles {} shadow lamps {} sun {}",
                split / 3,
                (count - split) / 3,
                lamps,
                air.room.has_sun()
            )
        });
        // One depth atlas holds all six directions of each local light.
        // Each face uses one viewport, no per-face uniform upload or submit.
        if lamps > 0 {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Point light visibility"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.nearby,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            let bindings = group(gpu, &self.local, &[self.params.as_entire_binding()]);
            pass.set_pipeline(&self.local);
            pass.set_bind_group(0, &bindings, &[]);
            pass.set_vertex_buffer(0, self.casters.slice(..));
            for lamp in 0..lamps {
                for face in 0..6 {
                    let i = 6 * lamp + face;
                    pass.set_viewport(
                        (face * FACE) as f32,
                        (lamp * FACE) as f32,
                        FACE as f32,
                        FACE as f32,
                        0.,
                        1.,
                    );
                    pass.draw(0..count, i..i + 1);
                }
            }
        }
    }

    /// Lights the scene of the stage and finishes its picture and, with a past, the motion DLSS is told. The surfaces
    /// are for the light pass of a place with a look of its own.
    fn light(
        &mut self,
        dev: &WgpuDevice,
        air: &Frame,
        view: &WorldView,
        stage: &Stage<'_>,
        (surfaces, past): (Option<SurfaceViews>, Option<Past>),
    ) -> wgpu::CommandEncoder {
        let gpu = &dev.device;
        let map = air.room.shadow_size(air.quality);
        if self.shadow_size != map {
            self.shadow_size = map;
            self.shadow = depth_map(gpu, map.0, map.1, "Sun and windows");
        }
        self.fit(gpu, stage.size, stage.cell);
        let radiance = self.picture.radiance(gpu, stage.size);
        let mut enc = gpu.create_command_encoder(&Default::default());
        crate::marks::mark(&mut enc, "idle");
        let casters = self.upload(dev, air);
        #[cfg(feature = "raytracing")]
        let traced = dev
            .rt
            .as_ref()
            .filter(|_| dev.rt_step.ambient_occlusion() && dev.options.rt_debug.is_none())
            .and_then(|rt| rt.visibility());
        #[cfg(not(feature = "raytracing"))]
        let traced: Option<&wgpu::TextureView> = None;
        let mut data = air.uniforms(view, &stage.raster, traced.is_some());
        let surfaces = surfaces.filter(|s| s.size == stage.size);
        // Which pixels are people, for the light without a look of its own.
        let people = surfaces
            .as_ref()
            .map_or([&self.blank; 2], |s| [&s.normal, &s.albedo]);
        let people = people.map(|view| view.clone());
        // Prague by day has a sun and a sky of its own.
        let surfaces = surfaces.filter(|_| air.room.style.dressed() && !data.prague());
        if let (Some(relight), Some(mist), Some(_)) = (&mut self.relight, &mut self.air, &surfaces)
        {
            let shaded = air.shaded(view);
            data.air(relight.update(gpu, &dev.queue, air, view));
            data.number(|at| relight.lamp_at(air, at));
            // The walls are in the sight maps, people and things in a sheet of their own.
            data.shadows = 0;
            let size = (
                stage.size.0.div_ceil(stage.cell),
                stage.size.1.div_ceil(stage.cell),
            );
            let queue = (gpu, &dev.queue);
            mist.update(queue, air, (relight, &shaded), &data.values, size);
        } else if let Some(mist) = &mut self.air {
            mist.forget();
        }
        dev.write_buf(&self.params, 0, f32s_to_bytes(&data.values));
        data.place(view, &Raster::screen(view, (dev.width, dev.height)));
        dev.write_buf(&self.screen, 0, f32s_to_bytes(&data.values));
        self.cast(gpu, air, data.shadows, casters, &mut enc);
        let relight = self
            .relight
            .as_ref()
            .zip(self.air.as_ref())
            .zip(surfaces.as_ref());
        self.dressed = relight.is_some();
        if let Some(((own, _), _)) = relight {
            own.shadows.draw(&mut enc, &self.casters, casters.0);
            crate::marks::note(|| own.shadows.note());
        }
        crate::marks::mark(&mut enc, "lamp shadows");
        let tex = self.targets.as_ref().unwrap();
        // The fast interior pass shares the half-size contact image with local lights.
        // Keep it populated even when the player turns ambient occlusion off.
        let inputs = [
            self.params.as_entire_binding(),
            Binding::TextureView(stage.depth),
            Binding::TextureView(&self.shadow),
            Binding::Sampler(&self.compare),
            Binding::TextureView(&self.nearby),
            Binding::TextureView(&self.ground_view),
            Binding::TextureView(&self.streets),
            Binding::TextureView(stage.colour),
            Binding::TextureView(&tex.volume),
            Binding::TextureView(&tex.contacts),
            Binding::TextureView(traced.unwrap_or(stage.colour)),
            Binding::Sampler(&self.soft),
        ];
        for (name, mark, pipe, target, slots, part) in [
            (
                "Contact occlusion",
                "contact occlusion",
                &self.contacts,
                &tex.contacts,
                2,
                None,
            ),
            (
                "Volumetric scattering",
                "volumetric fog",
                &self.march,
                &tex.volume,
                7,
                None,
            ),
            (
                "Direct and scattered light",
                "light pass",
                &self.resolve,
                &radiance,
                inputs.len(),
                Some(stage.scissor),
            ),
        ] {
            let (pipe, bindings) = match relight {
                Some(((own, _), surfaces))
                    if std::ptr::eq(pipe, &self.contacts) && own.pipes.lamp_contacts.is_some() =>
                {
                    let lamps = own.pipes.lamp_contacts.as_ref().unwrap();
                    (lamps, own.lamp_bindings(gpu, lamps, &inputs, surfaces))
                }
                _ if air.occlusion <= 0. && std::ptr::eq(pipe, &self.contacts) => continue,
                Some(((own, mist), _)) if std::ptr::eq(pipe, &self.march) => {
                    mist.draw(gpu, &mut enc, &inputs, own, target);
                    crate::marks::mark(&mut enc, mark);
                    continue;
                }
                Some(((own, mist), surfaces)) if std::ptr::eq(pipe, &self.resolve) => {
                    (&own.pipes.light, own.bindings(gpu, &inputs, surfaces, mist))
                }
                None if std::ptr::eq(pipe, &self.resolve) => {
                    let people = (16..).zip(people.iter().map(Binding::TextureView));
                    let slots = (0..).zip(inputs.iter().cloned()).chain(people);
                    (pipe, group_at(gpu, pipe, slots))
                }
                _ => (pipe, group(gpu, pipe, &inputs[..slots])),
            };
            let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
            cover(&mut enc, name, target, clear, part, pipe, &bindings);
            crate::marks::mark(&mut enc, mark);
        }
        let dressed = relight.map(|(_, surfaces)| (air, surfaces));
        self.picture
            .grade(dev, &mut enc, stage, (&self.params, &self.streets), dressed);
        if let (Some(past), Some(st)) = (&past, &dev.dlss) {
            self.picture.motion(
                dev,
                &mut enc,
                &st.targets,
                stage.scissor,
                &self.params,
                past,
            );
        }
        crate::marks::mark(&mut enc, "grade");
        enc
    }

    /// Dust, snow and sparks. They are finer than the pixels DLSS starts from and are drawn on the finished image.
    fn particles(
        &self,
        dev: &WgpuDevice,
        air: &Frame,
        view: &WorldView,
        enc: &mut wgpu::CommandEncoder,
    ) {
        let own = self.relight.as_ref().filter(|_| self.dressed);
        let burning = !air.room.plumes.is_empty() && air.fire > 0.;
        // A look of its own brings its own snow and dust.
        let floating = own.is_none() && (air.density > 0. || !air.room.plumes.is_empty());
        if !air.dust {
            return;
        }
        let inputs = [
            self.screen.as_entire_binding(),
            Binding::TextureView(dev.scene_depth().1),
            Binding::TextureView(&self.shadow),
            Binding::Sampler(&self.compare),
            Binding::TextureView(&self.nearby),
        ];
        let r = view.rect.device_viewport();
        if let (Some(own), Some(mist)) = (own, &self.air) {
            let target = (&dev.target_view, [r.x, r.y, r.w, r.h]);
            own.weather
                .draw(&dev.device, enc, target, own.around(&inputs, mist));
            crate::marks::mark(enc, "weather");
        }
        if !floating && !burning {
            return;
        }
        let (pipe, bindings) = match own {
            Some(own) => {
                let pipe = &own.pipes.dust;
                (pipe, own.bindings_in_air(&dev.device, pipe, &inputs))
            }
            None => (&self.dust, group(&dev.device, &self.dust, &inputs)),
        };
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("dust"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &dev.target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_scissor_rect(r.x, r.y, r.w, r.h);
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &bindings, &[]);
        if floating {
            let motes = if air.room.has_sun() { 8192 } else { 2048 };
            pass.draw(0..6, 0..motes);
        }
        if burning {
            let count = air.room.plumes.len().min(MAX_PLUMES) as u32;
            pass.draw(0..6, 8192..8192 + count * 256);
        }
        drop(pass);
        crate::marks::mark(enc, "dust and flames");
    }
}

impl WgpuDevice {
    pub(super) fn draw_air(&mut self, air: &Frame, view: &WorldView) {
        self.flush();
        // A frame that announced its lights gets them before DLSS enlarges it. Any other picture is finished first and
        // lit in its full size.
        let small = self.dlss.as_ref().is_some_and(|st| st.held && st.pending);
        if !small {
            self.flush_all();
        }
        let past = self
            .dlss
            .as_mut()
            .filter(|_| small)
            .and_then(|st| st.past(view, air));
        let surfaces = self
            .surface_views()
            .filter(|_| self.options.rt_debug.is_none());
        let depth = self.scene_depth().0;
        let mut gpu = self
            .atmosphere
            .take()
            .filter(|a| a.depth == depth)
            .unwrap_or_else(|| AirGpu::new(&self.device, &self.queue, depth, self.fast_lighting));
        let mut stage = self.stage(view, air.quality, small);
        if self.fast_lighting {
            // Only volume integration uses this grid. Geometry and direct light stay full size.
            stage.cell = stage.cell.max(5);
        }
        let mut enc = gpu.light(self, air, view, &stage, (surfaces, past));
        if small {
            enc = self.dlss_evaluate(enc);
            gpu.picture.smooth_darks(self, view, &mut enc);
        }
        gpu.particles(self, air, view, &mut enc);
        self.submit(enc);
        self.msaa_stale = self.msaa.is_some();
        self.atmosphere = Some(gpu);
    }
}

#[test]
fn the_light_passes_are_valid() {
    use wgpu::naga::{front::wgsl, valid};
    for depth in [Depth::Drawn, Depth::Samples, Depth::Fine] {
        for files in [&SHADERS[..], &DRESSED[..]] {
            let text = shader(depth, files, false);
            let module =
                wgsl::parse_str(&text).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&text)));
            let checked =
                valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::empty())
                    .validate(&module);
            if let Err(e) = checked {
                panic!("{}", e.emit_to_string(&text));
            }
        }
    }
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn room_pipeline_variants() {
    let d = WgpuDevice::new_offscreen(127, 75, Default::default()).unwrap();
    for depth in [Depth::Drawn, Depth::Samples, Depth::Fine] {
        let scope = d.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let _gpu = AirGpu::new(&d.device, &d.queue, depth, false);
        if let Some(error) = super::block_on(scope.pop()) {
            panic!("Window pipeline ({depth:?} depth): {error}");
        }
    }
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn window_shadow_and_depth() {
    use crate::device::{Argb, ClearFlags, RenderDevice};
    use crate::world3d::{
        fog::SceneFog,
        projection::{CameraFrame, CameraRect, Lens},
    };
    // Look straight down. A beam from +Y, 45 degrees above the horizontal,
    // lands at the origin. A panel halfway along the beam casts a shadow
    // there without itself being in the camera's central ray.
    let mut device = WgpuDevice::new_offscreen(193, 129, Default::default()).unwrap();
    let lens = Lens {
        fov_deg: 90.,
        near: 10.,
        far: 1600.,
    };
    let view = WorldView {
        rect: CameraRect::from_size(0, 0, 193, 129),
        lens,
        camera: CameraFrame {
            pos: [0., 0., 320.],
            forward: [0., 0., -1.],
            right: [1., 0., 0.],
            up: [0., 1., 0.],
        },
        fog: SceneFog {
            mode: 0,
            near: 0.,
            far: 1000.,
            colour: [0; 3],
        },
        sky: None,
    };
    let panel = |x: f32, y: f32, z: f32, w: f32, h: f32| {
        let p = [
            [x - w, y, z - h],
            [x - w, y, z + h],
            [x + w, y, z + h],
            [x + w, y, z - h],
        ];
        [0, 1, 2, 0, 2, 3].map(|i| p[i]).to_vec()
    };
    let room = Interior {
        triangles: panel(0., 160., 160., 40., 55.),
        aperture_vertices: 6,
        plane: [160., -256., 336., 640.],
        extent: [512., 400.],
        bounds: [[-200., -200., -5.], [200., 161., 345.]],
        ..Default::default()
    };
    let mut frame = Frame {
        room: Arc::new(room),
        actors: vec![],
        contacts: vec![],
        moving_flame: None,
        sight: [0.; 4],
        horizon: [4096.; 256],
        calm: 0.,
        carried: [None; 4],
        event_light: None,
        moving: Vec::new(),
        veils: Vec::new(),
        time: 1.,
        bearing: 0.,
        elevation: 45.,
        intensity: 2.,
        softness: 1.,
        density: 0.,
        shafts: 2.,
        low_mist: 1.,
        fire: 0.,
        exposure: 1.,
        turned: [1.; 3],
        air_turned: [1.; 3],
        occlusion: 1.,
        cloud_cover: 0.,
        wetness: 0.,
        warmth: 1.,
        night: false,
        dust: false,
        quality: 1,
        finish: Default::default(),
        weather: Default::default(),
    };
    let mut red = |air: &Frame, distance: f32| {
        let d = lens.q() as f32 * (1. - lens.near / distance);
        device.clear(
            None,
            ClearFlags {
                target: true,
                zbuffer: true,
                stencil: false,
            },
            Argb {
                a: 255,
                r: 36,
                g: 36,
                b: 36,
            },
            d,
            0,
        );
        device.draw_air(air, &view);
        let img = device.read_back_buffer().unwrap();
        i32::from(img.rgb[((img.height / 2 * img.width + img.width / 2) * 3) as usize])
    };
    let lit = red(&frame, 320.);
    frame.actors = panel(0., 80., 80., 22., 32.);
    let shadow = red(&frame, 320.);
    frame.actors = panel(86., 80., 80., 22., 32.);
    let moved = red(&frame, 320.);
    frame.bearing = 33.;
    let steered = red(&frame, 320.);
    assert!(
        lit - shadow > 60 && (lit - moved).abs() <= 2 && (shadow - steered).abs() <= 2,
        "beam {lit}, blocked {shadow}, moved {moved}, turned {steered}"
    );
    frame.bearing = 0.;
    frame.density = 1.;
    let near = red(&frame, 45.);
    let shaft = red(&frame, 320.);
    frame.shafts = 0.;
    let near_off = red(&frame, 45.);
    let flat = red(&frame, 320.);
    println!(
        "Open {lit}, blocked {shadow}, moved {moved}, steered {steered}. In front of volume {near}/{near_off}, through volume {shaft}/{flat}."
    );
    assert!((near - near_off).abs() <= 2 && shaft - flat > 3);

    // The same scene with a sky instead of glazing must accept an
    // unobstructed ray anywhere, and reject it behind the moving panel.
    frame.density = 0.;
    let outside = Arc::make_mut(&mut frame.room);
    outside.source = Source::Sun;
    outside.palette.classic = false;
    outside.aperture_vertices = 0;
    outside.triangles.clear();
    let sky = red(&frame, 320.);
    frame.actors = panel(0., 80., 80., 22., 32.);
    let shade = red(&frame, 320.);
    frame.bearing = 180.;
    let south = red(&frame, 320.);
    assert!(
        sky - shade > 30 && (sky - south).abs() < 3,
        "{sky} {shade} {south}"
    );
    println!("Outdoor sun {sky}, wall {shade}, rotated {south}.");

    // Exercise every face of the lamp atlas. A blocker on the light ray
    // must switch off direct light, even when it is on another cube face
    // from the camera, and vice versa when it is moved away.
    frame.bearing = 0.;
    frame.fire = 1.;
    frame.shafts = 1.;
    frame.intensity = 1.;
    Arc::make_mut(&mut frame.room).source = Source::Enclosed;
    for axis in 0..3 {
        for sign in [-1., 1.] {
            // Rotate the blocking plane along with the source.
            let rotate = |mut p: [f32; 3]| {
                p.swap(1, axis);
                p
            };
            let lamp = crate::atmosphere::Lamp {
                cone: None,
                wick: false,
                enclosed: false,
                at: rotate([23., sign * 127., 51.]),
                radius: 400.,
                colour: [1., 0.35, 0.07],
                power: 2.4,
            };
            frame.actors.clear();
            frame.moving_flame = None;
            let dark = red(&frame, 320.);
            frame.moving_flame = Some(lamp);
            let fire = red(&frame, 320.);
            let len = lamp.at.iter().map(|c| c * c).sum::<f32>().sqrt();
            let spot = |sign| crate::atmosphere::Lamp {
                cone: Some(crate::atmosphere::Cone {
                    direction: lamp.at.map(|c| c * sign / len),
                    outer_cos: 0.71,
                    inner_cos: 0.94,
                    spill: 0.,
                    gain: 1.,
                }),
                ..lamp
            };
            frame.moving_flame = Some(spot(-1.));
            let aimed = red(&frame, 320.);
            frame.moving_flame = Some(spot(1.));
            let away = red(&frame, 320.);
            assert!(
                (aimed - fire).abs() <= 3 && (away - dark).abs() <= 3,
                "Cone toward {aimed} vs point {fire}, away {away} vs unlit {dark}"
            );
            frame.moving_flame = Some(lamp);
            frame.actors = panel(11.5, sign * 63.5, 25.5, 24., 27.)
                .into_iter()
                .map(rotate)
                .collect();
            let block = red(&frame, 320.);
            for p in &mut frame.actors {
                p[(axis + 1) % 3] += 90.;
            }
            let again = red(&frame, 320.);
            println!(
                "Lamp axis {axis} sign {sign} off {dark}, lit {fire}, shielded {block}, moved {again}"
            );
            assert!(fire - dark > 8 && (dark - block).abs() <= 3 && (fire - again).abs() <= 3);
        }
    }

    super::picture::tests::verify_order(&view, &frame);
    verify_contacts(device, view, frame);
}

#[cfg(test)]
fn verify_contacts(mut device: WgpuDevice, view: WorldView, mut frame: Frame) {
    use crate::device::{Argb, ClearFlags, RenderDevice};
    let lens = view.lens;
    // Depth-only regression fixture. A block stands 12 world units proud
    // of a flat plane. Only the plane on the near side of the join should
    // darken. Moving the block out of range must immediately clear contact.
    frame.room = Arc::new(Interior {
        source: Source::Enclosed,
        bounds: [[-600.; 3], [600.; 3]],
        ..Default::default()
    });
    frame.actors.clear();
    frame.fire = 0.;
    frame.moving_flame = None;
    frame.density = 0.;
    frame.intensity = 1.;
    let clear = ClearFlags {
        target: true,
        zbuffer: true,
        stencil: false,
    };
    let colour = Argb {
        a: 255,
        r: 145,
        g: 145,
        b: 145,
    };
    let depth = |distance: f32| lens.q() as f32 * (1. - lens.near / distance);
    let mut surface = |strength: f32, block_x: i32, block_z: f32, plane: f32| {
        device.clear(None, clear, colour, depth(plane), 0);
        device.clear(
            Some(&[[block_x, 0, 193, 129]]),
            clear,
            colour,
            depth(block_z),
            0,
        );
        frame.occlusion = strength;
        device.draw_air(&frame, &view);
        device.read_back_buffer().unwrap().rgb
    };
    let off = surface(0., 100, 308., 320.);
    let flat = surface(1., 100, 320., 320.);
    let on = surface(1., 100, 308., 320.);
    let max = surface(2., 100, 308., 320.);
    let moved = surface(1., 157, 308., 320.);
    let gap = surface(1., 100, 176., 320.);
    let sky = surface(1., 100, 1586., 1600.);
    let sky_off = surface(0., 100, 1586., 1600.);
    let again = surface(0., 100, 308., 320.);
    let sample = |pixels: &[u8], x: usize| {
        let total: u32 = (24..105)
            .map(|y| u32::from(pixels[(193 * y + x) * 3]))
            .sum();
        total as f32 / 81.
    };
    let baseline = sample(&off, 98);
    let join = sample(&on, 98);
    let strong = sample(&max, 98);
    println!(
        "Contact at x98 off {baseline:.1}, on {join:.1}, double {strong:.1}, gap {:.1}, moved {:.1}",
        sample(&gap, 98),
        sample(&moved, 98)
    );
    assert!(join < baseline - 7. && strong < join - 5.);
    for (a, b, x) in [
        (&off, &flat, 98),
        (&off, &moved, 98),
        (&off, &gap, 98),
        (&off, &on, 55),
        (&off, &on, 101),
        (&sky, &sky_off, 98),
    ] {
        assert!(
            (sample(a, x) - sample(b, x)).abs() < 1.25,
            "edge leak at {x}"
        );
    }
    assert!(off == again, "stale contact history after switching AO off");

    // A continuous receding plane has affine hardware depth. D16 rounding
    // must not introduce alternating bands under an oblique camera.
    for (near, far) in [(170., 790.), (610., 1390.)] {
        let mut tilted = |strength| {
            for x in 0..193 {
                let z = depth(near) + (depth(far) - depth(near)) * x as f32 / 192.;
                device.clear(Some(&[[x, 0, x + 1, 129]]), clear, colour, z, 0);
            }
            frame.occlusion = strength;
            device.draw_air(&frame, &view);
            device.read_back_buffer().unwrap().rgb
        };
        let base = tilted(0.);
        let shaded = tilted(1.);
        let band = (6..186)
            .map(|x| (sample(&base, x) - sample(&shaded, x)).abs())
            .fold(0., f32::max);
        println!("Maximum darkening of sloped plane {near}–{far} was {band:.2}");
        assert!(band < 1.25, "False occlusion on an open slope");
    }

    // Zero base colour isolates the direct light. AO must not shadow the
    // lamp a second time, even at the join and at maximum strength.
    frame.fire = 1.;
    frame.moving_flame = Some(crate::atmosphere::Lamp {
        cone: None,
        wick: false,
        enclosed: false,
        at: [0., 0., 80.],
        radius: 200.,
        colour: [1., 0.6, 0.12],
        power: 2.,
    });
    let mut lamp = |strength| {
        let black = Argb {
            a: 255,
            r: 0,
            g: 0,
            b: 0,
        };
        device.clear(None, clear, black, depth(320.), 0);
        device.clear(Some(&[[100, 0, 193, 129]]), clear, black, depth(308.), 0);
        frame.occlusion = strength;
        device.draw_air(&frame, &view);
        device.read_back_buffer().unwrap().rgb
    };
    let direct = lamp(0.);
    let direct_max = lamp(2.);
    let max_difference = direct
        .iter()
        .zip(&direct_max)
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap();
    let under_lamp = direct[(64 * 193 + 97) * 3];
    println!(
        "Lamp alone at x97 {under_lamp}, column mean {:.2}, maximum byte difference {max_difference}",
        sample(&direct, 98)
    );
    assert_eq!(max_difference, 0, "Ambient control altered direct light");
    assert!(under_lamp >= 20, "The lamp must illuminate the join");
}
