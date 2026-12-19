//! Ray tracing's self-test: a synthetic scene traced by the GPU and by the CPU
//! from the same triangles. It runs at start-up wherever ray tracing could be available (a failure makes it
//! unavailable, the failing check logged) and as `vtm rt-selftest`.
//!
//! The scene: a floor (z = 0, −2 .. 2), a box on it (−0.5 .. 0.5 × −0.5 .. 0.5 × 0 .. 1), the same box placed by its
//! instance transform at (+1.2, −1.0, 0) (the transforms of §8.3), and a strip of two bones whose second half is turned
//! 30° about the joint (skinned on the CPU, as the engine's characters are). Over a 64 × 64 grid of the floor, one
//! shadow ray (towards (0.4, 0.3, 1)) and one occlusion ray (straight up, 1.5 long) per cell.

use std::time::Instant;

const N: usize = 64;
const SHADER: &str = include_str!("../shaders/rt_selftest.wgsl");

/// The shadow ray's direction (normalised in both places).
const SHADOW_DIR: [f64; 3] = [0.4, 0.3, 1.0];
/// The occlusion ray's length.
const AO_LEN: f64 = 1.5;
/// The second box's instance translation.
const BOX2_AT: [f64; 3] = [1.2, -1.0, 0.0];

/// What the self-test found.
#[derive(Clone, Debug)]
pub struct Report {
    pub adapter: String,
    pub vendor: u32,
    pub driver: String,
    pub backend: String,
    /// Cells whose shadow and occlusion answers equal the CPU's, of [`Report::cells`].
    pub shadow_equal: usize,
    pub ao_equal: usize,
    pub cells: usize,
    pub build_ms: f64,
    pub trace_ms: f64,
    /// The device's colour attachment limits (count, bytes per sample) and what the scene pass with the G-buffer needs
    /// of them (`super::attachments_fit`).
    pub attachments: (u32, u32),
    pub attachments_needed: (u32, u32),
}

impl Report {
    /// At least 99 % of the cells equal for both rays (edges may differ by the hardware's tie rule).
    pub fn passed(&self) -> bool {
        let need = self.cells * 99 / 100;
        self.shadow_equal >= need && self.ao_equal >= need
    }

    pub fn lines(&self) -> Vec<String> {
        vec![
            format!(
                "adapter: {} (vendor id 0x{:04x})",
                self.adapter, self.vendor
            ),
            format!("driver: {}", self.driver),
            format!("backend: {}", self.backend),
            format!(
                "shadow rays: {} of {} equal to the CPU",
                self.shadow_equal, self.cells
            ),
            format!(
                "occlusion rays: {} of {} equal to the CPU",
                self.ao_equal, self.cells
            ),
            format!(
                "build {:.2} ms, trace and read back {:.2} ms",
                self.build_ms, self.trace_ms
            ),
            format!(
                "colour attachments: {} targets of {} bytes per sample needed, the device allows {} of {}",
                self.attachments_needed.0,
                self.attachments_needed.1,
                self.attachments.0,
                self.attachments.1
            ),
            format!("result: {}", if self.passed() { "pass" } else { "FAIL" }),
        ]
    }
}

type Tri = [[f64; 3]; 3];

fn quad(a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]) -> [Tri; 2] {
    [[a, b, c], [a, c, d]]
}

/// The floor's triangles.
fn floor() -> Vec<Tri> {
    quad(
        [-2.0, -2.0, 0.0],
        [2.0, -2.0, 0.0],
        [2.0, 2.0, 0.0],
        [-2.0, 2.0, 0.0],
    )
    .to_vec()
}

/// The box's 12 triangles.
fn unit_box() -> Vec<Tri> {
    let (x0, x1, y0, y1, z0, z1) = (-0.5, 0.5, -0.5, 0.5, 0.0, 1.0);
    let p = |x, y, z| [x, y, z];
    let mut out = Vec::new();
    for q in [
        quad(p(x0, y0, z0), p(x1, y0, z0), p(x1, y1, z0), p(x0, y1, z0)),
        quad(p(x0, y0, z1), p(x1, y0, z1), p(x1, y1, z1), p(x0, y1, z1)),
        quad(p(x0, y0, z0), p(x1, y0, z0), p(x1, y0, z1), p(x0, y0, z1)),
        quad(p(x0, y1, z0), p(x1, y1, z0), p(x1, y1, z1), p(x0, y1, z1)),
        quad(p(x0, y0, z0), p(x0, y1, z0), p(x0, y1, z1), p(x0, y0, z1)),
        quad(p(x1, y0, z0), p(x1, y1, z0), p(x1, y1, z1), p(x1, y0, z1)),
    ] {
        out.extend(q);
    }
    out
}

/// The two-bone strip: a vertical strip from (−1.5, 1.0, 0.2) to (−1.5, 1.0, 1.2), its upper half turned 30° about
/// the joint at z 0.7 (about the x axis), as a CPU skinning gives it.
fn strip() -> Vec<Tri> {
    let (x0, x1, y) = (-1.8, -1.2, 1.0);
    let joint = 0.7;
    let (s, c) = (30f64.to_radians().sin(), 30f64.to_radians().cos());
    let turn = |x: f64, z: f64| [x, y - s * (z - joint), joint + c * (z - joint)];
    let lower = quad([x0, y, 0.2], [x1, y, 0.2], [x1, y, joint], [x0, y, joint]);
    let upper = quad(
        turn(x0, joint),
        turn(x1, joint),
        turn(x1, 1.2),
        turn(x0, 1.2),
    );
    lower.into_iter().chain(upper).collect()
}

fn moved(tris: &[Tri], t: [f64; 3]) -> Vec<Tri> {
    tris.iter()
        .map(|tri| tri.map(|v| [v[0] + t[0], v[1] + t[1], v[2] + t[2]]))
        .collect()
}

/// Möller–Trumbore: the ray's distance to the triangle, both faces.
fn ray_tri(o: [f64; 3], d: [f64; 3], t: &Tri) -> Option<f64> {
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let e1 = sub(t[1], t[0]);
    let e2 = sub(t[2], t[0]);
    let pv = cross(d, e2);
    let det = dot(e1, pv);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let tv = sub(o, t[0]);
    let u = dot(tv, pv) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qv = cross(tv, e1);
    let v = dot(d, qv) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let dist = dot(e2, qv) * inv;
    (dist > 0.0).then_some(dist)
}

fn cell(i: usize, j: usize) -> [f64; 3] {
    let f = |k: usize| -2.0 + 4.0 * (k as f64 + 0.5) / N as f64;
    [f(i), f(j), 0.01]
}

fn normalised(d: [f64; 3]) -> [f64; 3] {
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    d.map(|c| c / l)
}

/// The CPU's answers: per cell, bit 0 the shadow ray hits, bit 1 the occlusion ray does.
pub fn cpu_answers() -> Vec<u32> {
    let mut all = floor();
    all.extend(unit_box());
    all.extend(moved(&unit_box(), BOX2_AT));
    all.extend(strip());
    let sd = normalised(SHADOW_DIR);
    let up = [0.0, 0.0, 1.0];
    let mut out = vec![0u32; N * N];
    for j in 0..N {
        for i in 0..N {
            let o = cell(i, j);
            let shadow = all
                .iter()
                .any(|t| ray_tri(o, sd, t).is_some_and(|d| d <= 100.0));
            let ao = all
                .iter()
                .any(|t| ray_tri(o, up, t).is_some_and(|d| d <= AO_LEN));
            out[j * N + i] = u32::from(shadow) | (u32::from(ao) << 1);
        }
    }
    out
}

fn blas_of(
    device: &wgpu::Device,
    label: &str,
    tris: &[Tri],
) -> (
    wgpu::Blas,
    wgpu::Buffer,
    wgpu::BlasTriangleGeometrySizeDescriptor,
) {
    let pos: Vec<f32> = tris
        .iter()
        .flat_map(|t| t.iter().flat_map(|v| v.map(|c| c as f32)))
        .collect();
    let buf = wgpu::util::DeviceExt::create_buffer_init(
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::cast_slice(&pos),
            usage: wgpu::BufferUsages::BLAS_INPUT,
        },
    );
    let size = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count: (tris.len() * 3) as u32,
        index_format: None,
        index_count: None,
        flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
    };
    let blas = device.create_blas(
        &wgpu::CreateBlasDescriptor {
            label: Some(label),
            flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
        },
        wgpu::BlasGeometrySizeDescriptors::Triangles {
            descriptors: vec![size.clone()],
        },
    );
    (blas, buf, size)
}

/// `vtm rt-selftest`: a Vulkan device of its own with ray queries on the
/// high-performance adapter that has them, the self-test run on it. `Err`: no such adapter, or the GPU could not run
/// it (the reason).
pub fn standalone() -> Result<Report, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapters =
        crate::wgpu_device::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
    if adapters.is_empty() {
        return Err("no Vulkan adapter".into());
    }
    let mut why = Vec::new();
    // Discrete GPUs first, then integrated ones, then the rest (the device choice of play is wgpu's own).
    let rank = |a: &wgpu::Adapter| match a.get_info().device_type {
        wgpu::DeviceType::DiscreteGpu => 0,
        wgpu::DeviceType::IntegratedGpu => 1,
        _ => 2,
    };
    let mut adapters = adapters;
    adapters.sort_by_key(rank);
    for adapter in adapters {
        let info = adapter.get_info();
        if let Err(e) = super::adapter_supports(&adapter) {
            why.push(format!("{} (vendor 0x{:04x}): {e}", info.name, info.vendor));
            continue;
        }
        let desc = wgpu::DeviceDescriptor {
            label: Some("vtm rt-selftest"),
            required_features: super::FEATURES,
            required_limits: super::device_limits(wgpu::Limits::default(), &adapter.limits()),
            experimental_features: super::experimental_token(),
            ..Default::default()
        };
        let (device, queue) = crate::wgpu_device::block_on(adapter.request_device(&desc))
            .map_err(|e| format!("{}: device request failed: {e}", info.name))?;
        return run(&device, &queue, &info);
    }
    Err(format!("no adapter with ray queries: {}", why.join("; ")))
}

/// Runs the self-test on `device` (opened with [`super::FEATURES`]); `Err` when the GPU could not run it.
pub fn run(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    info: &wgpu::AdapterInfo,
) -> Result<Report, String> {
    let start = Instant::now();
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let meshes = [
        blas_of(device, "selftest floor", &floor()),
        blas_of(device, "selftest box", &unit_box()),
        blas_of(device, "selftest strip", &strip()),
    ];
    let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("selftest scene"),
        max_instances: 4,
        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    });
    let id = [
        1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
    ];
    let b = BOX2_AT.map(|c| c as f32);
    let moved_box = [
        1.0f32, 0.0, 0.0, b[0], 0.0, 1.0, 0.0, b[1], 0.0, 0.0, 1.0, b[2],
    ];
    let none = wgpu::AccelerationStructureInstanceFlags::empty();
    tlas[0] = Some(wgpu::TlasInstance::new(&meshes[0].0, id, 0, 0xff, 0, none));
    tlas[1] = Some(wgpu::TlasInstance::new(&meshes[1].0, id, 1, 0xff, 0, none));
    tlas[2] = Some(wgpu::TlasInstance::new(
        &meshes[1].0,
        moved_box,
        2,
        0xff,
        0,
        none,
    ));
    tlas[3] = Some(wgpu::TlasInstance::new(&meshes[2].0, id, 3, 0xff, 0, none));
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("rt selftest"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("rt selftest"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::AccelerationStructure {
                    vertex_return: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("rt selftest"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("rt selftest"),
        layout: Some(&layout),
        module: &module,
        entry_point: Some("cs_selftest"),
        compilation_options: Default::default(),
        cache: None,
    });
    let bytes = (N * N * 4) as u64;
    let result = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rt selftest result"),
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rt selftest read-back"),
        size: bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let entries: Vec<wgpu::BlasBuildEntry<'_>> = meshes
            .iter()
            .map(|(blas, buf, size)| wgpu::BlasBuildEntry {
                blas,
                geometry: wgpu::BlasGeometries::TriangleGeometries(vec![
                    wgpu::BlasTriangleGeometry {
                        size,
                        vertex_buffer: buf,
                        first_vertex: 0,
                        vertex_stride: 12,
                        index_buffer: None,
                        first_index: None,
                        transform_buffer: None,
                        transform_buffer_offset: None,
                    },
                ]),
            })
            .collect();
        enc.build_acceleration_structures(entries.iter(), std::iter::once(&tlas));
    }
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rt selftest"),
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: tlas.as_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: result.as_entire_binding(),
            },
        ],
    });
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("rt selftest"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups((N as u32).div_ceil(8), (N as u32).div_ceil(8), 1);
    }
    enc.copy_buffer_to_buffer(&result, 0, &readback, 0, bytes);
    let build_ms = start.elapsed().as_secs_f64() * 1e3;
    let trace_start = Instant::now();
    queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| format!("waiting for the GPU: {e}"))?;
    if let Some(e) = crate::wgpu_device::block_on(scope.pop()) {
        return Err(format!("validation: {e}"));
    }
    rx.recv()
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("read-back: {e}"))?;
    let gpu: Vec<u32> = {
        let view = readback
            .slice(..)
            .get_mapped_range()
            .map_err(|e| format!("read-back: {e:?}"))?;
        bytemuck::cast_slice(&view).to_vec()
    };
    readback.unmap();
    let trace_ms = trace_start.elapsed().as_secs_f64() * 1e3;
    let cpu = cpu_answers();
    let shadow_equal = gpu
        .iter()
        .zip(&cpu)
        .filter(|(g, c)| (*g & 1) == (*c & 1))
        .count();
    let ao_equal = gpu
        .iter()
        .zip(&cpu)
        .filter(|(g, c)| (*g & 2) == (*c & 2))
        .count();
    Ok(Report {
        adapter: info.name.clone(),
        vendor: info.vendor,
        driver: format!("{} {}", info.driver, info.driver_info),
        backend: format!("{:?}", info.backend),
        shadow_equal,
        ao_equal,
        cells: N * N,
        build_ms,
        trace_ms,
        attachments: (
            device.limits().max_color_attachments,
            device.limits().max_color_attachment_bytes_per_sample,
        ),
        attachments_needed: {
            let formats = super::scene_pass_formats();
            (
                formats.len() as u32,
                super::color_bytes_per_sample(&formats),
            )
        },
    })
}
