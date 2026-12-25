//! Lets a test run a piece of shader on the graphics card and read what it found.
use super::WgpuDevice;
use wgpu::util::DeviceExt;

/// Runs `text` once for each point and returns what it wrote to `found`. The caller's bindings
/// follow after the points (0) and the results (1).
pub fn ask(
    device: &WgpuDevice,
    text: &str,
    points: &[[f32; 4]],
    bindings: &[wgpu::BindingResource],
) -> Vec<[f32; 4]> {
    let (dev, queue) = (&device.device, &device.queue);
    let buffer = |data: &[[f32; 4]], usage| {
        dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(data),
            usage,
        })
    };
    let nothing = vec![[0.; 4]; points.len()];
    let storage = wgpu::BufferUsages::STORAGE;
    let input = buffer(points, storage);
    let output = buffer(&nothing, storage | wgpu::BufferUsages::COPY_SRC);
    let read = buffer(
        &nothing,
        wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
    );
    let text = format!(
        "@group(0) @binding(0) var<storage,read> points: array<vec4f>;
        @group(0) @binding(1) var<storage,read_write> found: array<vec4f>;
        @compute @workgroup_size(8) fn main(@builtin(global_invocation_id) id:vec3u) {{
            if id.x<arrayLength(&points) {{found[id.x]=answer(points[id.x]);}}
        }}
        {text}"
    );
    let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(text.into()),
    });
    let pipeline = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let entries: Vec<_> = [input.as_entire_binding(), output.as_entire_binding()]
        .into_iter()
        .chain(bindings.iter().cloned())
        .zip(0..)
        .map(|(resource, binding)| wgpu::BindGroupEntry { binding, resource })
        .collect();
    let group = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    let mut encoder = dev.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(points.len().div_ceil(8) as u32, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &read, 0, output.size());
    queue.submit([encoder.finish()]);
    read.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
    dev.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let bytes = read.get_mapped_range(..).unwrap();
    bytemuck::cast_slice(&bytes).to_vec()
}
