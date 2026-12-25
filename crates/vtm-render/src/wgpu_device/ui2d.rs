//! Draws the interface lists of [`crate::ui2d`] straight into the back buffer, after DLSS and the world's resolve.
//! Everything here is made at the first use. Without a list the device does what it always did.
use super::{DlssState, Msaa, TARGET_FORMAT, Targets, WgpuDevice};
use crate::device::{Layer, Viewport};
use crate::perf;
use crate::ui2d::{Clip, Corner, UiFrame, UiTexture, UiTextureId, UiTextures, changed_range};
use std::collections::HashMap;
use std::sync::Weak;
use wgpu::{BufferUsages as Usage, TextureUsages};

/// Lists whose buffers are kept. More at the same time only cost a new upload.
const LISTS: usize = 8;

pub(super) struct UiGpu {
    pipeline: wgpu::RenderPipeline,
    tables: wgpu::BindGroupLayout,
    sheet: wgpu::BindGroupLayout,
    /// Clamped and repeating.
    samplers: [wgpu::Sampler; 2],
    /// One transparent pixel for plain batches and for textures that do not exist.
    nothing: wgpu::BindGroup,
    lists: Vec<List>,
    draws: u64,
    /// The stores seen, how long they live and the change they were last read at.
    stores: HashMap<u64, (Weak<()>, u64)>,
    textures: HashMap<UiTextureId, Texture>,
    open: Option<Open>,
}

struct Texture {
    store: u64,
    revision: u64,
    texture: wgpu::Texture,
    /// By [`UiGpu::samplers`].
    groups: [wgpu::BindGroup; 2],
    kind: Kind,
}

enum Kind {
    Sheet,
    /// With the depth it is drawn with. `None` while it is the output.
    Target {
        targets: Option<Targets>,
        ready: bool,
    },
}

/// What the device looked like before a texture became its output.
struct Open {
    id: UiTextureId,
    targets: Targets,
    viewport: Viewport,
    layer: Layer,
    msaa: Option<Msaa>,
    msaa_stale: bool,
    samples: u32,
    dlss: Option<DlssState>,
}

/// The buffers of one [`UiFrame`].
struct List {
    id: u64,
    used: u64,
    globals: wgpu::Buffer,
    size: (u32, u32),
    corners: Stream,
    indices: Stream,
    shapes: Stream,
    rounds: Stream,
    group: Option<wgpu::BindGroup>,
}

/// A buffer and a copy of what it holds, so that only changes travel.
struct Stream {
    label: &'static str,
    usage: Usage,
    buffer: Option<wgpu::Buffer>,
    held: Vec<u8>,
}

impl Stream {
    fn new(label: &'static str, usage: Usage) -> Self {
        Self {
            label,
            usage,
            buffer: None,
            held: Vec::new(),
        }
    }

    /// Whether the buffer is a new one.
    fn update(&mut self, dev: &WgpuDevice, bytes: &[u8]) -> bool {
        let need = bytes.len() as u64;
        let new = self.buffer.as_ref().is_none_or(|b| b.size() < need);
        if new {
            self.held.clear();
            self.buffer = Some(dev.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size: need.next_power_of_two().max(4096),
                usage: self.usage | Usage::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let (Some(range), Some(buffer)) = (changed_range(&self.held, bytes), &self.buffer) {
            dev.write_buf(buffer, range.start as u64, &bytes[range.clone()]);
            let known = self.held.len().max(bytes.len());
            self.held.resize(known, 0);
            self.held[range.clone()].copy_from_slice(&bytes[range]);
        }
        new
    }
}

impl List {
    fn new(dev: &WgpuDevice, id: u64) -> Self {
        Self {
            id,
            used: 0,
            globals: dev.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("interface size"),
                size: 16,
                usage: Usage::UNIFORM | Usage::COPY_DST,
                mapped_at_creation: false,
            }),
            size: (0, 0),
            corners: Stream::new("interface corners", Usage::VERTEX),
            indices: Stream::new("interface indices", Usage::INDEX),
            shapes: Stream::new("interface shapes", Usage::STORAGE),
            rounds: Stream::new("interface clips", Usage::STORAGE),
            group: None,
        }
    }

    fn upload(&mut self, dev: &WgpuDevice, layout: &wgpu::BindGroupLayout, f: &UiFrame) {
        let size = (dev.width, dev.height);
        if self.size != size {
            self.size = size;
            let size = [size.0 as f32, size.1 as f32, 0., 0.];
            dev.write_buf(&self.globals, 0, bytemuck::cast_slice(&size));
        }
        self.corners.update(dev, bytemuck::cast_slice(f.corners()));
        self.indices.update(dev, bytemuck::cast_slice(f.indices()));
        let shapes = self.shapes.update(dev, bytemuck::cast_slice(f.shapes()));
        let rounds = self.rounds.update(dev, bytemuck::cast_slice(f.rounds()));
        if shapes || rounds || self.group.is_none() {
            let (Some(shapes), Some(rounds)) = (&self.shapes.buffer, &self.rounds.buffer) else {
                return;
            };
            self.group = Some(dev.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("interface tables"),
                layout,
                entries: &[entry(0, &self.globals), entry(1, shapes), entry(2, rounds)],
            }));
        }
    }
}

fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

fn texture(dev: &wgpu::Device, (w, h): (u32, u32)) -> wgpu::Texture {
    let usage = TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING;
    Targets::texture(dev, w, h, "interface sheet", TARGET_FORMAT, usage)
}

/// Sends the part `[left, top, width, height]` of a whole picture.
fn send(dev: &WgpuDevice, to: &wgpu::Texture, pixels: &[u8], [x, y, w, h]: [u32; 4]) {
    let stride = to.width() * 4;
    let first = y as usize * stride as usize + x as usize * 4;
    let len = (h as usize - 1) * stride as usize + w as usize * 4;
    dev.write_tex(
        wgpu::TexelCopyTextureInfo {
            texture: to,
            mip_level: 0,
            origin: wgpu::Origin3d { x, y, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        &pixels[first..first + len],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(stride),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
}

impl UiGpu {
    fn new(dev: &WgpuDevice) -> Self {
        let device = &dev.device;
        let buffer = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let (vs, fs) = (wgpu::ShaderStages::VERTEX, wgpu::ShaderStages::FRAGMENT);
        let table = wgpu::BufferBindingType::Storage { read_only: true };
        let tables = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("interface tables"),
            entries: &[
                buffer(0, vs, wgpu::BufferBindingType::Uniform),
                buffer(1, fs, table),
                buffer(2, fs, table),
            ],
        });
        let sheet = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("interface sheet"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: fs,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: fs,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let samplers = [wgpu::AddressMode::ClampToEdge, wgpu::AddressMode::Repeat].map(|mode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("interface"),
                address_mode_u: mode,
                address_mode_v: mode,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            })
        });
        // Textures start out as zeros.
        let nothing = Self::group(device, &sheet, &texture(device, (1, 1)), &samplers[0]);
        Self {
            pipeline: Self::pipeline(device, &tables, &sheet),
            tables,
            sheet,
            samplers,
            nothing,
            lists: Vec::new(),
            draws: 0,
            stores: HashMap::new(),
            textures: HashMap::new(),
            open: None,
        }
    }

    fn pipeline(
        device: &wgpu::Device,
        tables: &wgpu::BindGroupLayout,
        sheet: &wgpu::BindGroupLayout,
    ) -> wgpu::RenderPipeline {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("interface"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/ui2d.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("interface"),
            bind_group_layouts: &[Some(tables), Some(sheet)],
            immediate_size: 0,
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("interface"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_ui"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Corner>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Unorm8x4, 4 => Uint32
                    ],
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_ui"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: TARGET_FORMAT,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    fn group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        texture: &wgpu::Texture,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("interface sheet"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &texture.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    /// Takes over what changed in a store and lets go of what no longer exists.
    fn sync(&mut self, dev: &WgpuDevice, store: &UiTextures) {
        let before = self.stores.len();
        self.stores.retain(|_, (life, _)| life.strong_count() > 0);
        if self.stores.len() < before {
            let stores = &self.stores;
            self.textures.retain(|_, t| stores.contains_key(&t.store));
        }
        let seen = self.stores.get(&store.id()).map(|(_, r)| *r);
        if seen == Some(store.revision()) {
            return;
        }
        self.stores
            .insert(store.id(), (store.life(), store.revision()));
        self.textures
            .retain(|id, t| t.store != store.id() || store.items().contains_key(id));
        let limit = dev.device.limits().max_texture_dimension_2d;
        for (&id, item) in store.items() {
            let whole = [0, 0, item.size.0, item.size.1];
            let known = self.textures.get_mut(&id).filter(|t| {
                (t.texture.width(), t.texture.height()) == item.size
                    && matches!(t.kind, Kind::Target { .. }) == item.target
            });
            if let Some(t) = known {
                if t.revision == item.revision || item.target {
                    continue;
                }
                match item.changes_since(t.revision) {
                    Some(parts) => parts.for_each(|p| send(dev, &t.texture, &item.pixels, p)),
                    None => send(dev, &t.texture, &item.pixels, whole),
                }
                t.revision = item.revision;
                continue;
            }
            if item.size.0.max(item.size.1) > limit {
                log::warn!("vtm-render: interface texture {:?} is too large", item.size);
                continue;
            }
            let new = self.make(dev, store.id(), item.revision, item.size, item.target);
            if !item.target {
                send(dev, &new.texture, &item.pixels, whole);
            }
            self.textures.insert(id, new);
        }
    }

    fn make(
        &self,
        dev: &WgpuDevice,
        store: u64,
        revision: u64,
        size: (u32, u32),
        target: bool,
    ) -> Texture {
        let (texture, kind) = if target {
            let t = Targets::new(&dev.device, size.0, size.1, dev.options.motion_vectors);
            let picture = t.target.clone();
            let kind = Kind::Target {
                targets: Some(t),
                ready: false,
            };
            (picture, kind)
        } else {
            (texture(&dev.device, size), Kind::Sheet)
        };
        let group = |s| Self::group(&dev.device, &self.sheet, &texture, s);
        let groups = [group(&self.samplers[0]), group(&self.samplers[1])];
        Texture {
            store,
            revision,
            texture,
            groups,
            kind,
        }
    }

    /// The buffers of a list, the longest unused ones for a new list.
    fn list(&mut self, dev: &WgpuDevice, frame: &UiFrame) -> usize {
        self.draws += 1;
        let at = self.lists.iter().position(|l| l.id == frame.id());
        let at = at.unwrap_or_else(|| {
            if self.lists.len() < LISTS {
                self.lists.push(List::new(dev, frame.id()));
                return self.lists.len() - 1;
            }
            let oldest = (0..LISTS).min_by_key(|&i| self.lists[i].used).unwrap_or(0);
            self.lists[oldest].id = frame.id();
            oldest
        });
        self.lists[at].used = self.draws;
        self.lists[at].upload(dev, &self.tables, frame);
        at
    }

    fn draw(&self, dev: &WgpuDevice, list: &List, frame: &UiFrame, enc: &mut wgpu::CommandEncoder) {
        let (Some(corners), Some(indices)) = (&list.corners.buffer, &list.indices.buffer) else {
            return;
        };
        perf::count(perf::Counter::RenderPasses, 1);
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("interface"),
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
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &list.group, &[]);
        pass.set_vertex_buffer(0, corners.slice(..));
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
        let open = self.open.as_ref().map(|o| o.id);
        for b in frame.batches() {
            let Clip { bounds, round } = b.clip;
            let [x0, y0] = [bounds[0], bounds[1]];
            let [x1, y1] = [bounds[2].min(dev.width), bounds[3].min(dev.height)];
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            // A picture cannot be read while it is being drawn.
            let texture = b.texture.filter(|id| Some(*id) != open);
            let group = texture
                .and_then(|id| self.textures.get(&id))
                .map_or(&self.nothing, |t| &t.groups[usize::from(b.repeat)]);
            pass.set_bind_group(1, group, &[]);
            pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
            pass.draw_indexed(b.first..b.first + b.count, 0, round..round + 1);
        }
    }
}

impl WgpuDevice {
    pub(super) fn paint_ui(&mut self, frame: &UiFrame, textures: &UiTextures) -> bool {
        if frame.is_empty() {
            return true;
        }
        // What was drawn before lies below, with DLSS done.
        self.flush_all();
        let _setup = perf::scope(perf::Step::DeviceSetup);
        let mut gpu = self.ui.take().unwrap_or_else(|| Box::new(UiGpu::new(self)));
        gpu.sync(self, textures);
        let list = gpu.list(self, frame);
        let mut enc = self.device.create_command_encoder(&Default::default());
        gpu.draw(self, &gpu.lists[list], frame, &mut enc);
        self.submit(enc);
        self.msaa_stale = self.msaa.is_some();
        self.ui = Some(gpu);
        true
    }

    /// Exchanges the output with `t`.
    fn swap_output(&mut self, t: &mut Targets) {
        std::mem::swap(&mut self.target, &mut t.target);
        std::mem::swap(&mut self.target_view, &mut t.target_view);
        std::mem::swap(&mut self.depth, &mut t.depth);
        std::mem::swap(&mut self.depth_view, &mut t.depth_view);
        std::mem::swap(&mut self.motion, &mut t.motion);
        self.width = self.target.width();
        self.height = self.target.height();
        // The picture behind the gamma pass has the size of the output.
        self.gamma_target = None;
        self.write_globals();
    }

    pub(super) fn open_ui_target(
        &mut self,
        texture: UiTexture,
        textures: &UiTextures,
        clear: u32,
    ) -> bool {
        if self.ui.as_ref().is_some_and(|gpu| gpu.open.is_some()) {
            return false;
        }
        self.flush_all();
        let mut gpu = self.ui.take().unwrap_or_else(|| Box::new(UiGpu::new(self)));
        gpu.sync(self, textures);
        let targets = match gpu.textures.get_mut(&texture.id()).map(|t| &mut t.kind) {
            Some(Kind::Target { targets, .. }) => targets.take(),
            _ => None,
        };
        let Some(mut targets) = targets else {
            self.ui = Some(gpu);
            return false;
        };
        let viewport = self.state.viewport;
        self.swap_output(&mut targets);
        self.state.viewport = Viewport {
            x: 0,
            y: 0,
            w: self.width,
            h: self.height,
            ..viewport
        };
        // The world's own pictures have the size of the screen: keep them out of it.
        gpu.open = Some(Open {
            id: texture.id(),
            targets,
            viewport,
            layer: self.layer,
            msaa: self.msaa.take(),
            msaa_stale: self.msaa_stale,
            samples: std::mem::replace(&mut self.samples, 1),
            dlss: self.dlss.take(),
        });
        self.layer = Layer::Ui;
        self.ui = Some(gpu);
        self.clear_ui_target(clear);
        true
    }

    fn clear_ui_target(&mut self, argb: u32) {
        let [a, r, g, b] = argb.to_be_bytes().map(|v| f64::from(v) / 255.);
        let colour = wgpu::Color {
            r: r * a,
            g: g * a,
            b: b * a,
            a,
        };
        let mut enc = self.device.create_command_encoder(&Default::default());
        perf::count(perf::Counter::RenderPasses, 1);
        enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("interface picture"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(colour),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        self.submit(enc);
    }

    /// Ends [`WgpuDevice::open_ui_target`]; without one it does nothing.
    pub(super) fn close_ui_target(&mut self) {
        let Some(open) = self.ui.as_mut().and_then(|gpu| gpu.open.take()) else {
            return;
        };
        self.flush();
        let mut own = open.targets;
        self.swap_output(&mut own);
        self.state.viewport = open.viewport;
        self.layer = open.layer;
        self.msaa = open.msaa;
        self.msaa_stale = open.msaa_stale;
        self.samples = open.samples;
        self.dlss = open.dlss;
        let texture = self
            .ui
            .as_mut()
            .and_then(|gpu| gpu.textures.get_mut(&open.id));
        if let Some(Kind::Target { targets, ready }) = texture.map(|t| &mut t.kind) {
            (*targets, *ready) = (Some(own), true);
        }
    }

    pub(super) fn ui_texture_ready(&self, texture: UiTexture) -> bool {
        self.ui
            .as_ref()
            .and_then(|gpu| gpu.textures.get(&texture.id()))
            .is_some_and(|t| matches!(t.kind, Kind::Sheet | Kind::Target { ready: true, .. }))
    }
}

#[cfg(test)]
mod tests;
