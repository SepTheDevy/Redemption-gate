//! Pipeline layouts, fixed buffers and shader compilation.

use super::*;

fn storage_tex_entry(binding: u32, format: wgpu::TextureFormat) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format,
            view_dimension: wgpu::TextureViewDimension::D2,
        },
        count: None,
    }
}

fn texture_entry(
    binding: u32,
    vis: wgpu::ShaderStages,
    sample: wgpu::TextureSampleType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Texture {
            sample_type: sample,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn buffer_entry(
    binding: u32,
    vis: wgpu::ShaderStages,
    ty: wgpu::BufferBindingType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

const UNFILTERED: wgpu::TextureSampleType = wgpu::TextureSampleType::Float { filterable: false };
const UINT: wgpu::TextureSampleType = wgpu::TextureSampleType::Uint;

pub(super) fn res(b: &wgpu::Buffer) -> wgpu::BindingResource<'_> {
    b.as_entire_binding()
}

pub(super) fn tv(binding: u32, v: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(v),
    }
}

impl RtGpu {
    /// The pipelines and buffers (the targets and structures are made at the first frame).
    pub fn new(device: &wgpu::Device, scene_format: wgpu::TextureFormat) -> RtGpu {
        let cs = wgpu::ShaderStages::COMPUTE;
        let fs = wgpu::ShaderStages::FRAGMENT;
        let uniform = wgpu::BufferBindingType::Uniform;
        let storage = wgpu::BufferBindingType::Storage { read_only: true };
        let trace_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rt trace"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: cs,
                    ty: wgpu::BindingType::AccelerationStructure {
                        vertex_return: false,
                    },
                    count: None,
                },
                texture_entry(1, cs, UNFILTERED),
                texture_entry(2, cs, UNFILTERED),
                texture_entry(3, cs, UINT),
                storage_tex_entry(4, FACTOR_FORMAT),
                storage_tex_entry(5, TERM_FORMAT),
                storage_tex_entry(6, TERM_FORMAT),
                buffer_entry(7, cs, uniform),
                buffer_entry(8, cs, storage),
                buffer_entry(9, cs, storage),
                texture_entry(10, cs, wgpu::TextureSampleType::Float { filterable: true }),
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: cs,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture_entry(12, cs, UNFILTERED),
                texture_entry(13, cs, UNFILTERED),
                buffer_entry(14, cs, storage),
                buffer_entry(15, cs, storage),
            ],
        });
        let trace_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rt trace"),
            source: wgpu::ShaderSource::Wgsl(TRACE.into()),
        });
        let layout = |label, bgls: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: bgls,
                immediate_size: 0,
            })
        };
        let compute = |label, module: &wgpu::ShaderModule, entry, layout: &wgpu::PipelineLayout| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let trace = compute(
            "rt trace",
            &trace_module,
            "cs_trace",
            &layout("rt trace", &[Some(&trace_bgl)]),
        );
        let comp_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rt composite"),
            entries: &[
                buffer_entry(0, fs, uniform),
                texture_entry(1, fs, UNFILTERED),
                texture_entry(2, fs, UNFILTERED),
                texture_entry(3, fs, UINT),
                texture_entry(4, fs, UNFILTERED),
                texture_entry(5, fs, UNFILTERED),
                texture_entry(6, fs, UNFILTERED),
                texture_entry(7, fs, UNFILTERED),
            ],
        });
        let comp_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rt composite"),
            source: wgpu::ShaderSource::Wgsl(COMPOSITE.into()),
        });
        let comp_layout = layout("rt composite", &[Some(&comp_bgl)]);
        let blend = |src, dst| {
            Some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: src,
                    dst_factor: dst,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Zero,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
            })
        };
        use wgpu::BlendFactor as F;
        let modes = [
            blend(F::One, F::One),
            blend(F::Zero, F::Src),
            blend(F::Constant, F::OneMinusConstant),
            None,
        ];
        let composite = std::array::from_fn(|k| {
            let constants = [("MODE", k as f64)];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("rt composite"),
                layout: Some(&comp_layout),
                vertex: wgpu::VertexState {
                    module: &comp_module,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &comp_module,
                    entry_point: Some("fs_composite"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        ..Default::default()
                    },
                    targets: &[Some(wgpu::ColorTargetState {
                        format: scene_format,
                        blend: modes[k],
                        // As the scene's own draws: only R, G, B (ffp §3).
                        write_mask: wgpu::ColorWrites::COLOR,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        let samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("rt splat"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let buf = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let params = buf("rt params", PARAM_BYTES, wgpu::BufferUsages::UNIFORM);
        let shadows = buf(
            "rt shadows",
            (MAX_SHADOWS * size_of::<scene::Shadow>()) as u64,
            wgpu::BufferUsages::STORAGE,
        );
        let lights = buf(
            "rt lights",
            (MAX_LIGHTS * size_of::<scene::Light>()) as u64,
            wgpu::BufferUsages::STORAGE,
        );
        RtGpu {
            trace_bgl,
            trace,
            denoiser: denoise::Denoiser::new(device),
            comp_bgl,
            composite,
            samp,
            hits: Default::default(),
            ranks: scene::blue_noise(),
            params,
            shadows,
            lights,
            targets: None,
            cur: 0,
            world: None,
            kinds: None,
            things: MeshCache::default(),
            thing_pos: None,
            thing_idx: None,
            tlas: None,
            prev: None,
            frame_no: 0,
        }
    }
}
