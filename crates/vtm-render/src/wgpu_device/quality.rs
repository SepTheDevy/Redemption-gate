//! Optional world resolve. Keep the output back buffer and its UI depth
//! separate from the scaled world. The regular scene path, including
//! ray queries and motion, sees the actual scene dimensions throughout.
use super::*;
use vtm_formats::config::ImageQuality;

pub(super) struct WorldImage {
    scaled: Option<Targets>,
    copy: Option<wgpu::Texture>,
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    params: wgpu::Buffer,
    scale: [f32; 2],
}

fn extent((w, h): (u32, u32), step: u32, limit: u32) -> (u32, u32) {
    let factor = match step {
        1 => std::f64::consts::SQRT_2,
        2 => 2.,
        _ => return (w, h),
    };
    let factor = factor.min(f64::from(limit) / f64::from(w.max(h))).max(1.);
    (
        (f64::from(w) * factor).round() as u32,
        (f64::from(h) * factor).round() as u32,
    )
}

impl WorldImage {
    /// The depth of the world at the resolution used to draw it.
    pub(super) fn scaled_depth(&self) -> Option<&wgpu::TextureView> {
        self.scaled.as_ref().map(|t| &t.depth_view)
    }

    fn new(dev: &WgpuDevice) -> Self {
        let device = &dev.device;
        let size = dev.size();
        let (w, h) = if dev.dlss.is_some() {
            size
        } else {
            dev.world_resolution.unwrap_or_else(|| {
                extent(
                    size,
                    dev.quality.supersampling,
                    device.limits().max_texture_dimension_2d,
                )
            })
        };
        let scaled =
            ((w, h) != size).then(|| Targets::new(device, w, h, dev.options.motion_vectors));
        let copy = scaled.is_none().then(|| {
            Targets::texture(
                device,
                w,
                h,
                "world sharpening source",
                TARGET_FORMAT,
                wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            )
        });
        let source = scaled
            .as_ref()
            .map(|t| t.target_view.clone())
            .unwrap_or_else(|| copy.as_ref().unwrap().create_view(&Default::default()));
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("world resolve"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/quality.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("world resolve"),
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
                compilation_options: Default::default(),
                targets: &[Some(TARGET_FORMAT.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("world resolve"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("world resolve"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&source),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: params.as_entire_binding(),
                },
            ],
        });
        Self {
            scaled,
            copy,
            pipeline,
            group,
            params,
            scale: [w as f32 / size.0 as f32, h as f32 / size.1 as f32],
        }
    }
}

impl WgpuDevice {
    pub(super) fn scaled_world(&self) -> bool {
        self.world_resolution.is_some() || self.quality.supersampling > 0
    }

    pub(super) fn anisotropy(&self) -> u16 {
        self.quality.anisotropy(self.aa.anisotropic())
    }

    pub(super) fn configure_image(&mut self, settings: ImageQuality) {
        if self.quality == settings {
            return;
        }
        self.flush_all();
        let old = self.quality;
        self.quality = settings;
        if old.supersampling != settings.supersampling {
            self.rt_reset_next = true;
            #[cfg(feature = "raytracing")]
            {
                self.rt_motion = None;
                self.rt_backup = None;
            }
            self.set_anti_alias(self.aa);
        }
        if old.supersampling != settings.supersampling
            || settings.sharpening == 0 && !self.scaled_world()
        {
            self.world_image = None;
        }
    }

    fn exchange_image(&mut self) {
        let Some(t) = self.world_image.as_mut().and_then(|i| i.scaled.as_mut()) else {
            return;
        };
        debug_assert!(self.msaa.is_none() && self.dlss.is_none());
        std::mem::swap(&mut self.target, &mut t.target);
        std::mem::swap(&mut self.target_view, &mut t.target_view);
        std::mem::swap(&mut self.depth, &mut t.depth);
        std::mem::swap(&mut self.depth_view, &mut t.depth_view);
        std::mem::swap(&mut self.motion, &mut t.motion);
        self.width = self.target.width();
        self.height = self.target.height();
        self.write_globals();
    }

    pub(super) fn begin_image(&mut self) {
        if self.quality.sharpening == 0 && (!self.scaled_world() || self.dlss.is_some()) {
            self.world_image = None;
            return;
        }
        self.flush_all();
        if self.world_image.is_none() {
            self.world_image = Some(WorldImage::new(self));
        }
        self.exchange_image();
    }

    pub(super) fn finish_image(&mut self, [x, y, w, h]: [u32; 4]) {
        if self.world_image.is_none() {
            return;
        }
        self.flush_all();
        let src = self.viewport_rect();
        self.exchange_image();
        let image = self.world_image.as_ref().unwrap();
        let Some([sx, sy, sw, sh]) = src else { return };
        if w == 0 || h == 0 || x + w > self.width || y + h > self.height {
            return;
        }
        let mut enc = self.device.create_command_encoder(&Default::default());
        crate::marks::mark(&mut enc, "idle");
        if let Some(copy) = &image.copy {
            enc.copy_texture_to_texture(
                self.target.as_image_copy(),
                copy.as_image_copy(),
                self.target.size(),
            );
        }
        self.write_buf(
            &image.params,
            0,
            f32s_to_bytes(&[
                image.scale[0],
                image.scale[1],
                self.quality.sharpening as f32 * 0.1,
                0.,
                sx as f32 + 0.5,
                sy as f32 + 0.5,
                (sx + sw) as f32 - 0.5,
                (sy + sh) as f32 - 0.5,
            ]),
        );
        {
            perf::count(perf::Counter::RenderPasses, 1);
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world resolve"),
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
            pass.set_pipeline(&image.pipeline);
            pass.set_bind_group(0, &image.group, &[]);
            pass.set_scissor_rect(x, y, w, h);
            pass.draw(0..3, 0..1);
        }
        crate::marks::mark(&mut enc, "final image");
        self.submit(enc);
        self.msaa_stale = self.msaa.is_some();
    }
}
