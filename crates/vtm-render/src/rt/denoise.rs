//! Temporal reprojection and edge-aware spatial filtering (`shaders/rt_denoise.wgsl`). The filter works on a grid of
//! half the frame's size.
use super::*;

/// A pass of the denoiser and the bindings its entry point uses.
struct Pass {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

/// The denoiser's passes in the order of a frame.
pub(super) struct Denoiser {
    temporal: Pass,
    gather: Pass,
    /// The two iterations between the cells, the second with holes.
    wide: [Pass; 2],
    fill: Pass,
}

impl Denoiser {
    pub(super) fn new(device: &wgpu::Device) -> Denoiser {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rt denoise"),
            source: wgpu::ShaderSource::Wgsl(DENOISE.into()),
        });
        let pass = |label, entry, constants: &[(&str, f64)]| {
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants,
                    // The passes fill their shared memory before they read it.
                    zero_initialize_workgroup_memory: false,
                },
                cache: None,
            });
            let layout = pipeline.get_bind_group_layout(0);
            Pass { pipeline, layout }
        };
        Denoiser {
            temporal: pass("rt temporal", "cs_temporal", &[]),
            gather: pass("rt gather", "cs_gather", &[]),
            wide: [
                pass("rt wide", "cs_wide", &[]),
                pass("rt wide with holes", "cs_wide", &[("HOLES", 1.0)]),
            ],
            fill: pass("rt fill", "cs_fill", &[]),
        }
    }

    /// Filters what the trace of the frame `cur` left in `t.tmp[1]` into `t.tmp[0]`.
    pub(super) fn encode(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        params: &wgpu::Buffer,
        scene: &SceneTarget<'_>,
        t: &Targets,
        cur: usize,
    ) {
        let (gb, old_gb) = (&t.gb[cur], &t.gb[1 - cur]);
        let (now, old) = (&t.hist[cur], &t.hist[1 - cur]);
        let [filtered, traced] = &t.tmp;
        let bind = |pass: &Pass, input: &[Tv; 2], output: &[Tv; 2], more: &[_]| {
            let mut entries = vec![
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: res(params),
                },
                tv(1, &input[0].v),
                tv(2, &input[1].v),
                tv(3, &output[0].v),
                tv(4, &output[1].v),
            ];
            entries.extend_from_slice(more);
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rt denoise"),
                layout: &pass.layout,
                entries: &entries,
            })
        };
        let temporal = bind(
            &self.temporal,
            traced,
            now,
            &[
                tv(6, &t.guide.v),
                tv(10, &gb.normal.v),
                tv(11, &gb.depth.v),
                tv(12, &gb.id.v),
                tv(13, &old[0].v),
                tv(14, &old[1].v),
                tv(15, &old_gb.normal.v),
                tv(16, &old_gb.depth.v),
                tv(17, &old_gb.id.v),
                tv(18, scene.motion),
            ],
        );
        // Nothing reads the old history and the traced terms after the temporal pass, and the next frame writes both
        // anew. In between they hold the cells.
        let gather = bind(
            &self.gather,
            now,
            old,
            &[tv(5, &t.guide.v), tv(6, &t.cell_guide.v)],
        );
        let near = bind(&self.wide[0], old, traced, &[tv(5, &t.cell_guide.v)]);
        let far = bind(&self.wide[1], traced, old, &[tv(5, &t.cell_guide.v)]);
        let fill = bind(
            &self.fill,
            now,
            filtered,
            &[
                tv(5, &t.guide.v),
                tv(7, &t.cell_guide.v),
                tv(8, &old[0].v),
                tv(9, &old[1].v),
            ],
        );
        // Workgroups of 8 × 8 pixels, or of 8 × 8 cells.
        let pixels = (t.size.0.div_ceil(8), t.size.1.div_ceil(8));
        let cells = (t.size.0.div_ceil(16), t.size.1.div_ceil(16));
        let run = |enc: &mut wgpu::CommandEncoder, label, steps: &[(&Pass, _, (u32, u32))]| {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(label),
                timestamp_writes: None,
            });
            for (step, bg, groups) in steps {
                pass.set_pipeline(&step.pipeline);
                pass.set_bind_group(0, *bg, &[]);
                pass.dispatch_workgroups(groups.0, groups.1, 1);
            }
        };
        scene.timing.stamp(enc, RtMark::Temporal);
        run(enc, "rt temporal", &[(&self.temporal, &temporal, pixels)]);
        scene.timing.stamp(enc, RtMark::Spatial);
        run(
            enc,
            "rt spatial",
            &[
                (&self.gather, &gather, cells),
                (&self.wide[0], &near, cells),
                (&self.wide[1], &far, cells),
                (&self.fill, &fill, pixels),
            ],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wgpu_device::block_on;
    use wgpu::util::DeviceExt;

    const WALL: u32 = 1 << 24;
    const THING: u32 = 2 << 24;

    /// Filters a flat scene without history. `pixel` gives the G-buffer word of a pixel, its shadow and AO, and its
    /// light: a grey, as a half. The terms and the light come back.
    fn filter(
        size: (u32, u32),
        pixel: impl Fn(u32, u32) -> (u32, [u8; 2], u16),
    ) -> Vec<([u8; 2], u16)> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) = block_on(adapter.request_device(&Default::default())).unwrap();
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let texture = |format, data: &[u8]| {
            device.create_texture_with_data(
                &queue,
                &wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d {
                        width: size.0,
                        height: size.1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::STORAGE_BINDING
                        | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                },
                Default::default(),
                data,
            )
        };
        let view = |t: &wgpu::Texture| Tv {
            v: t.create_view(&Default::default()),
        };
        let given: Vec<_> = (0..size.0 * size.1)
            .map(|i| pixel(i % size.0, i / size.0))
            .collect();
        let ids: Vec<u32> = given.iter().map(|g| g.0).collect();
        let terms: Vec<u8> = given.iter().flat_map(|g| [g.1[0], g.1[1], 0, 0]).collect();
        let light: Vec<u16> = given.iter().flat_map(|g| [g.2, g.2, g.2, 0]).collect();
        let light: &[u8] = bytemuck::cast_slice(&light);
        // Every surface faces the viewer from the same distance: a normal of (0, 0, 1) in halves.
        let normals = [0u16, 0, 0x3c00, 0].repeat(given.len());
        let depths = vec![100f32; given.len()];
        // The lowest step that has light to smooth.
        let step = RayTracing::new(2);
        let mut t = Targets::new(&device, size, step);
        t.gb[0].normal = view(&texture(RT_NORMAL_FORMAT, bytemuck::cast_slice(&normals)));
        t.gb[0].depth = view(&texture(RT_DEPTH_FORMAT, bytemuck::cast_slice(&depths)));
        t.gb[0].id = view(&texture(RT_ID_FORMAT, bytemuck::cast_slice(&ids)));
        t.tmp[1] = [
            view(&texture(FACTOR_FORMAT, &terms)),
            view(&texture(TERM_FORMAT, light)),
        ];
        let out = [texture(FACTOR_FORMAT, &terms), texture(TERM_FORMAT, light)];
        t.tmp[0] = [view(&out[0]), view(&out[1])];
        // The size, the step and the mark of a frame without history (`scene::Params`).
        let mut params = [0u32; PARAM_BYTES as usize / 4];
        params[48] = (size.0 as f32).to_bits();
        params[49] = (size.1 as f32).to_bits();
        params[58] = step.step();
        params[63] = 1f32.to_bits();
        let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let mut enc = device.create_command_encoder(&Default::default());
        let scene = SceneTarget {
            timing: Default::default(),
            jitter: [0.; 2],
            motion: &t.gb[0].normal.v,
            textures: &HashMap::new(),
            view: &t.gb[0].normal.v,
            size,
        };
        Denoiser::new(&device).encode(&device, &mut enc, &params, &scene, &t, 0);
        // Both textures' rows have the length that the wider texel, eight bytes, needs.
        let row = (size.0 * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let read = out.map(|texture| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(row * size.1),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            enc.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row),
                        rows_per_image: None,
                    },
                },
                texture.size(),
            );
            buffer
        });
        queue.submit([enc.finish()]);
        for buffer in &read {
            buffer.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
        }
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        if let Some(error) = block_on(scope.pop()) {
            panic!("{error}");
        }
        let [terms, light] = read.map(|b| b.slice(..).get_mapped_range().unwrap().to_vec());
        let texel = |x: u32, y: u32, bytes: u32| (y * row + x * bytes) as usize;
        (0..size.0 * size.1)
            .map(|i| {
                let (x, y) = (i % size.0, i / size.0);
                let (t, l) = (texel(x, y, 4), texel(x, y, 8));
                (
                    [terms[t], terms[t + 1]],
                    u16::from_le_bytes([light[l], light[l + 1]]),
                )
            })
            .collect()
    }

    #[test]
    #[ignore = "Requires a graphics adapter"]
    fn edges_and_thin_things_keep_their_terms() {
        // Odd columns hold no cell, so a thing one pixel wide there has none.
        let pixel = |x: u32, y: u32| match x {
            5 | 21 => (THING | 1, [255, 40], 0),
            _ if y < 4 => (0, [7, 7], 0),
            _ if x > 24 => (THING | 2, [0, 200], 0),
            _ => (WALL, [90, 160], 0),
        };
        for size in [(1, 1), (7, 5), (22, 9), (33, 17), (64, 48)] {
            for (i, (got, _)) in filter(size, pixel).into_iter().enumerate() {
                let (x, y) = (i as u32 % size.0, i as u32 / size.0);
                let want = pixel(x, y).1;
                assert!(
                    got[0].abs_diff(want[0]) <= 1 && got[1].abs_diff(want[1]) <= 1,
                    "{size:?} at {x},{y}: {got:?}, not {want:?}"
                );
            }
        }
    }

    /// Half of the pixels, picked without a pattern, are dark.
    fn noise(x: u32, y: u32) -> [u8; 2] {
        let h = x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663);
        let dark = h.wrapping_mul(0x9e37_79b1) >> 31 == 0;
        [if dark { 0 } else { 255 }; 2]
    }

    /// Mean and deviation of the ambient occlusion.
    fn stats(terms: impl Iterator<Item = [u8; 2]>) -> (f64, f64) {
        let v: Vec<_> = terms.map(|t| f64::from(t[1])).collect();
        let n = v.len() as f64;
        let mean = v.iter().sum::<f64>() / n;
        let square = v.iter().map(|x| (x - mean).powi(2));
        (mean, (square.sum::<f64>() / n).sqrt())
    }

    #[test]
    #[ignore = "Requires a graphics adapter"]
    fn noise_is_smoothed_to_its_mean() {
        let size = (128, 96);
        let got = filter(size, |x, y| (WALL, noise(x, y), 0));
        let raw = (0..size.0 * size.1).map(|i| noise(i % size.0, i / size.0));
        let (before, after) = (stats(raw), stats(got.into_iter().map(|g| g.0)));
        println!("mean and deviation {before:?} -> {after:?}");
        assert!((after.0 - before.0).abs() < 12.);
        assert!(after.1 * 5. < before.1);
    }

    #[test]
    #[ignore = "Requires a graphics adapter"]
    fn noise_is_smoothed_on_both_sides_of_an_opening_wall() {
        let size = (128, 96);
        for open in [0.1, 0.5, 0.9] {
            // A wall that opens to show who stands behind it does so in these dots (`fast.wgsl`).
            let behind = |x: u32, y: u32| {
                let dots = (x as f32 * 0.067_110_56 + y as f32 * 0.005_837_15).fract();
                (dots * 52.982).fract() < open
            };
            let got = filter(size, |x, y| {
                let thing = if behind(x, y) { THING | 1 } else { WALL };
                (thing, noise(x, y), 0)
            });
            for (side, share) in [(true, open), (false, 1. - open)] {
                let of = |i: &u32| behind(i % size.0, i / size.0) == side;
                let pixels: Vec<_> = (0..size.0 * size.1).filter(of).collect();
                let before = stats(pixels.iter().map(|i| noise(i % size.0, i / size.0)));
                let after = stats(pixels.iter().map(|&i| got[i as usize].0));
                println!("{open} open, behind {side}: {before:?} -> {after:?}");
                assert!((after.0 - before.0).abs() < 12.);
                // The more pixels a side has, the more of them there are to take the mean of.
                assert!(after.1 * 7. * f64::from(share) < before.1);
            }
        }
    }

    #[test]
    #[ignore = "Requires a graphics adapter"]
    fn light_keeps_a_dark_line_where_two_surfaces_meet() {
        // One half, three eighths and an eighth. Halves of positive numbers are in order as whole numbers too.
        let (bright, still_bright, dark) = (0x3800, 0x3600, 0x3000);
        let size = (64, 32);
        // The line lies on the pixels of the cells once, and once between them.
        for line in [40, 41] {
            let got = filter(size, |x, _| match x {
                _ if x < line => (WALL, [255; 2], bright),
                _ if x == line => (WALL, [255; 2], 0),
                _ => (THING | 1, [255; 2], 0),
            });
            for (i, (_, light)) in got.into_iter().enumerate() {
                let (x, y) = (i as u32 % size.0, i as u32 / size.0);
                if x < line {
                    assert!(light > still_bright, "{light:#x} at {x},{y}");
                } else if x == line {
                    assert!(light < dark, "{light:#x} at {x},{y}");
                }
            }
        }
    }
}
