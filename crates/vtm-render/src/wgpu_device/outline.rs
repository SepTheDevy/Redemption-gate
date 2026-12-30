//! Draws [`OutlineFrame`]: the objects into a small mask, then the line around
//! the mask into the finished picture. Everything here is made at the first
//! use, and the scaler's pictures are only read.
use super::*;
use crate::outline::{Corner, OutlineFrame};

const SAMPLES: u32 = 4;
/// The mask grows in steps, so a moving object seldom needs a new one.
const STEP: u32 = 128;

#[derive(Default)]
pub(super) enum State {
    #[default]
    Unused,
    /// The graphics card did not take it: the caller keeps its other mark.
    Refused,
    Ready(Box<OutlineGpu>),
}

struct Mask {
    size: (u32, u32),
    drawn: wgpu::TextureView,
    flat: wgpu::TextureView,
    line_group: wgpu::BindGroup,
}

pub(super) struct OutlineGpu {
    /// For scene depth with one sample and with several.
    mask_pipes: [wgpu::RenderPipeline; 2],
    line_pipe: wgpu::RenderPipeline,
    line_layout: wgpu::BindGroupLayout,
    params: wgpu::Buffer,
    corners: wgpu::Buffer,
    areas: wgpu::Buffer,
    mask: Option<Mask>,
}

fn buffer(device: &wgpu::Device, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("outline"),
        size,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

struct Pipe<'a> {
    multi_depth: bool,
    entries: [&'a str; 2],
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    primitive: wgpu::PrimitiveTopology,
    samples: u32,
    format: wgpu::TextureFormat,
    blend: wgpu::BlendState,
}

fn pipeline(device: &wgpu::Device, p: Pipe) -> wgpu::RenderPipeline {
    let wgsl = include_str!("../shaders/outline.wgsl");
    let wgsl = if p.multi_depth {
        wgsl.replace("texture_depth_2d", "texture_depth_multisampled_2d")
    } else {
        wgsl.to_owned()
    };
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("outline"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(p.entries[0]),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some(p.entries[0]),
            compilation_options: Default::default(),
            buffers: p.buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: p.primitive,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: p.samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(p.entries[1]),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: p.format,
                blend: Some(p.blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn mask_pipeline(device: &wgpu::Device, multi_depth: bool) -> wgpu::RenderPipeline {
    let max = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Max,
    };
    pipeline(
        device,
        Pipe {
            multi_depth,
            entries: ["vs_mask", "fs_mask"],
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Corner>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Uint32],
            })],
            primitive: wgpu::PrimitiveTopology::TriangleList,
            samples: SAMPLES,
            format: wgpu::TextureFormat::Rgba8Unorm,
            blend: wgpu::BlendState {
                color: max,
                alpha: max,
            },
        },
    )
}

impl OutlineGpu {
    fn new(device: &wgpu::Device) -> Self {
        let line_pipe = pipeline(
            device,
            Pipe {
                multi_depth: false,
                entries: ["vs_line", "fs_line"],
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4],
                })],
                primitive: wgpu::PrimitiveTopology::TriangleStrip,
                samples: 1,
                format: TARGET_FORMAT,
                blend: wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            },
        );
        Self {
            mask_pipes: [false, true].map(|multi| mask_pipeline(device, multi)),
            line_layout: line_pipe.get_bind_group_layout(0),
            line_pipe,
            params: buffer(device, 128, wgpu::BufferUsages::UNIFORM),
            corners: buffer(device, 1 << 16, wgpu::BufferUsages::VERTEX),
            areas: buffer(device, 1024, wgpu::BufferUsages::VERTEX),
            mask: None,
        }
    }

    /// A mask of at least this size.
    fn fit(&mut self, device: &wgpu::Device, (w, h): (u32, u32)) {
        let old = self.mask.as_ref().map_or((0, 0), |m| m.size);
        if old.0 >= w && old.1 >= h {
            return;
        }
        let grown = |a: u32, b: u32| a.max(b).next_multiple_of(STEP);
        let size = (grown(w, old.0), grown(h, old.1));
        let view = |samples, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("outline mask"),
                    size: wgpu::Extent3d {
                        width: size.0,
                        height: size.1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default())
        };
        let flat = view(1, wgpu::TextureUsages::TEXTURE_BINDING);
        let line_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("outline line"),
            layout: &self.line_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&flat),
                },
            ],
        });
        self.mask = Some(Mask {
            size,
            drawn: view(SAMPLES, wgpu::TextureUsages::empty()),
            flat,
            line_group,
        });
    }

    fn write(&mut self, dev: &WgpuDevice, frame: &OutlineFrame, areas: &[[f32; 4]]) {
        let room = |old: &mut wgpu::Buffer, bytes: u64| {
            if old.size() < bytes {
                *old = buffer(
                    &dev.device,
                    bytes.next_power_of_two(),
                    wgpu::BufferUsages::VERTEX,
                );
            }
        };
        let corners: &[u8] = bytemuck::cast_slice(&frame.corners);
        let areas: &[u8] = bytemuck::cast_slice(areas);
        room(&mut self.corners, corners.len() as u64);
        room(&mut self.areas, areas.len() as u64);
        dev.write_buf(&self.corners, 0, corners);
        dev.write_buf(&self.areas, 0, areas);
        let size = self.mask.as_ref().map_or((1, 1), |m| m.size);
        let v = frame.viewport;
        let [left, top, ..] = frame.region();
        let mut p = vec![v.x as f32, v.y as f32, v.w as f32, v.h as f32];
        p.extend([left as f32, top as f32, size.0 as f32, size.1 as f32]);
        p.extend([frame.near, frame.q, frame.look.width, frame.reach() as f32]);
        p.extend([dev.width as f32, dev.height as f32, 0., 0.]);
        for color in frame.look.colors {
            p.extend([16, 8, 0, 24].map(|s| (color >> s & 255) as f32 / 255.));
        }
        dev.write_buf(&self.params, 0, f32s_to_bytes(&p));
    }

    fn encode(&self, dev: &WgpuDevice, frame: &OutlineFrame, areas: u32) {
        let Some(mask) = &self.mask else { return };
        let (depth, multi) = dev.world_depth();
        let pipe = &self.mask_pipes[usize::from(multi)];
        let group = dev.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("outline mask"),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
            ],
        });
        let mut enc = dev.device.create_command_encoder(&Default::default());
        perf::count(perf::Counter::RenderPasses, 2);
        {
            let mut pass = begin(
                &mut enc,
                &mask.drawn,
                Some(&mask.flat),
                wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Discard,
                },
            );
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &group, &[]);
            pass.set_vertex_buffer(0, self.corners.slice(..));
            pass.draw(0..frame.corners.len() as u32, 0..1);
        }
        {
            let keep = wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            };
            let mut pass = begin(&mut enc, &dev.target_view, None, keep);
            pass.set_pipeline(&self.line_pipe);
            pass.set_bind_group(0, &mask.line_group, &[]);
            pass.set_vertex_buffer(0, self.areas.slice(..));
            let v = frame.viewport;
            pass.set_scissor_rect(v.x, v.y, v.w, v.h);
            pass.draw(0..4, 0..areas);
        }
        dev.submit(enc);
    }
}

fn begin<'a>(
    enc: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    resolve_target: Option<&wgpu::TextureView>,
    ops: wgpu::Operations<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("outline"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target,
            ops,
        })],
        ..Default::default()
    })
}

impl WgpuDevice {
    /// The depth of the world as it was drawn, and whether it is multisampled.
    fn world_depth(&self) -> (&wgpu::TextureView, bool) {
        let scaled = self.world_image.as_ref().and_then(|i| i.scaled_depth());
        match (&self.dlss, &self.msaa) {
            (Some(d), _) => (&d.targets.depth_view, false),
            (_, Some(ms)) => (&ms.depth, true),
            _ => (scaled.unwrap_or(&self.depth_view), false),
        }
    }

    pub(super) fn paint_outlines(&mut self, frame: &OutlineFrame) -> bool {
        if matches!(self.outline, State::Refused) {
            return false;
        }
        let v = frame.viewport;
        if frame.is_empty() || v.x + v.w > self.width || v.y + v.h > self.height {
            return true;
        }
        // The scaler has its say first: the line belongs into its result.
        self.flush_all();
        let _setup = perf::scope(perf::Step::DeviceSetup);
        let (mut gpu, scope) = match std::mem::take(&mut self.outline) {
            State::Ready(gpu) => (gpu, None),
            _ => {
                let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
                (Box::new(OutlineGpu::new(&self.device)), Some(scope))
            }
        };
        let areas = frame.areas();
        let [l, t, r, b] = frame.region();
        gpu.fit(&self.device, ((r - l) as u32, (b - t) as u32));
        gpu.write(self, frame, &areas);
        gpu.encode(self, frame, areas.len() as u32);
        self.msaa_stale = self.msaa.is_some();
        if let Some(error) = scope.and_then(|s| block_on(s.pop())) {
            log::warn!("vtm-render: no outlines on this graphics card: {error}");
            self.outline = State::Refused;
            return false;
        }
        self.outline = State::Ready(gpu);
        true
    }
}

#[cfg(test)]
mod tests;
