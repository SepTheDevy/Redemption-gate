//! What a thread beside the game works out for a place, on the graphics card: the probes of the
//! bounced light and how far every lamp sees. Both fade in once they are there.
use std::sync::Arc;

use wgpu::{Extent3d, TextureFormat, TextureUsages as Usage};

use crate::atmosphere::{Frame, Interior};
use crate::bounce::{Probes, SIDE};
use crate::lights::Thrown;
use crate::sight::Sights;
use crate::style::mood::half;

/// Distance maps next to each other in the sight texture.
const COLUMNS: u32 = 192;
/// Seconds until probes that were not ready on arrival are in full.
const FADE: f32 = 1.5;

pub(super) struct Bounced {
    /// `bounce` in bounce.wgsl.
    pub list: wgpu::Buffer,
    /// `bounce_index` in bounce.wgsl.
    pub index: wgpu::TextureView,
    /// `bounce_sight` in bounce.wgsl.
    pub sight: wgpu::TextureView,
    /// `bounce_smooth` in bounce.wgsl.
    pub smooth: wgpu::Sampler,
    /// `lamp_sight` and `lamp_edges` in sight.wgsl.
    pub lamps: wgpu::TextureView,
    pub edges: wgpu::TextureView,
    room: Option<Arc<Interior>>,
    /// Times at which its probes and its sights were there. Before all time when they were
    /// there on arrival.
    since: [Option<f32>; 2],
    shape: [f32; 2],
}

impl Bounced {
    pub fn new(dev: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let (list, index, sight) = upload(dev, queue, &Probes::default());
        let [lamps, edges] = sheets(dev, queue, &Sights::default());
        Self {
            list,
            index,
            sight,
            smooth: dev.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Bounce"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            lamps,
            edges,
            room: None,
            since: [None; 2],
            shape: [0.; 2],
        }
    }

    /// Takes over what is new and tells how much of it to show.
    pub fn update(&mut self, dev: &wgpu::Device, queue: &wgpu::Queue, f: &Frame) -> Thrown {
        let arrived = !self
            .room
            .as_ref()
            .is_some_and(|room| Arc::ptr_eq(room, &f.room));
        if arrived {
            self.room = Some(f.room.clone());
            if self.since[0].take().is_some() {
                (self.list, self.index, self.sight) = upload(dev, queue, &Probes::default());
            }
            self.since[1] = None;
            self.shape = [0.; 2];
        }
        let now = Some(if arrived { f32::NEG_INFINITY } else { f.time });
        if self.since[0].is_none()
            && let Some(probes) = f.room.bounce.get()
        {
            (self.list, self.index, self.sight) = upload(dev, queue, probes);
            self.since[0] = now;
        }
        if self.since[1].is_none()
            && let Some(sights) = f.room.sights.get()
        {
            [self.lamps, self.edges] = sheets(dev, queue, sights);
            self.shape = [sights.side as f32, sights.across as f32];
            self.since[1] = now;
        }
        let [bounce, sight] = self
            .since
            .map(|t| t.map_or(0., |since| ((f.time - since) / FADE).clamp(0., 1.)));
        Thrown {
            side: self.shape[0],
            across: self.shape[1],
            sight,
            bounce,
        }
    }
}

pub(super) fn sheets(
    dev: &wgpu::Device,
    queue: &wgpu::Queue,
    sights: &Sights,
) -> [wgpu::TextureView; 2] {
    let size = Extent3d {
        width: (sights.across * sights.side).max(1) as u32,
        height: (sights.down * sights.side).max(1) as u32,
        depth_or_array_layers: 1,
    };
    let sheet = |label, format, texels: &[u8]| {
        let texture = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: Usage::COPY_DST | Usage::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        if !texels.is_empty() {
            queue.write_texture(
                texture.as_image_copy(),
                texels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size.width * 8),
                    rows_per_image: Some(size.height),
                },
                size,
            );
        }
        texture.create_view(&Default::default())
    };
    [
        sheet(
            "Lamp sights",
            TextureFormat::Rgba16Float,
            bytemuck::cast_slice(&sights.walls),
        ),
        sheet(
            "Lamp edges",
            TextureFormat::Rg32Uint,
            bytemuck::cast_slice(&sights.edges),
        ),
    ]
}

fn upload(
    dev: &wgpu::Device,
    queue: &wgpu::Queue,
    probes: &Probes,
) -> (wgpu::Buffer, wgpu::TextureView, wgpu::TextureView) {
    use wgpu::util::DeviceExt;
    let count = probes.list.len();
    let mut data = vec![0.; 8 + count.max(1) * 16];
    data[..3].copy_from_slice(&probes.corner);
    data[3] = probes.cell.max(1.);
    for (d, s) in data[4..].iter_mut().zip(probes.size) {
        *d = s as f32;
    }
    data[7] = COLUMNS as f32;
    if count > 0 {
        data[8..].copy_from_slice(probes.list.as_flattened().as_flattened());
    }
    let list = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Bounce"),
        contents: bytemuck::cast_slice(&data),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let texture = |label, size: Extent3d, dimension, format, bytes: &[u8]| {
        let texture = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension,
            format,
            usage: Usage::COPY_DST | Usage::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        if !bytes.is_empty() {
            let rows = size.height * size.depth_or_array_layers;
            queue.write_texture(
                texture.as_image_copy(),
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes.len() as u32 / rows),
                    rows_per_image: Some(size.height),
                },
                size,
            );
        }
        texture.create_view(&Default::default())
    };
    let [width, height, depth_or_array_layers] = probes.size.map(|s| s.max(1));
    let index = texture(
        "Bounce index",
        Extent3d {
            width,
            height,
            depth_or_array_layers,
        },
        wgpu::TextureDimension::D3,
        TextureFormat::R16Uint,
        bytemuck::cast_slice(&probes.index),
    );
    // Rows of whole distance maps, each map a square of its own.
    let rows = (count as u32).div_ceil(COLUMNS).max(1);
    let width = COLUMNS as usize * SIDE;
    let mut sight = vec![[0_u16; 2]; width * rows as usize * SIDE];
    for (i, map) in probes.sight.iter().enumerate() {
        let corner = i / COLUMNS as usize * SIDE * width + i % COLUMNS as usize * SIDE;
        for (y, row) in map.as_chunks::<SIDE>().0.iter().enumerate() {
            for (x, seen) in row.iter().enumerate() {
                sight[corner + y * width + x] = seen.map(half);
            }
        }
    }
    let sight = texture(
        "Bounce sight",
        Extent3d {
            width: width as u32,
            height: rows * SIDE as u32,
            depth_or_array_layers: 1,
        },
        wgpu::TextureDimension::D2,
        TextureFormat::Rg16Float,
        bytemuck::cast_slice(&sight),
    );
    (list, index, sight)
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn the_card_finds_the_same_bounce() {
    use crate::bounce::WGSL;
    use crate::bounce::tests::two_rooms;

    let device = super::WgpuDevice::new_offscreen(64, 64, Default::default()).unwrap();
    let (probes, hi) = two_rooms();
    let (list, index, sight) = upload(&device.device, &device.queue, &probes);
    let smooth = Bounced::new(&device.device, &device.queue).smooth;
    // Which way a point faces is made from its number, here as in the shader.
    let points: Vec<[f32; 4]> = (1..=4000)
        .map(|i| {
            let share = |k: f32| (i as f32 * k).fract();
            [
                share(0.754_88) * hi[0],
                share(0.569_84) * hi[1],
                share(0.430_16) * hi[2],
                (i % 6) as f32,
            ]
        })
        .collect();
    let found = super::ask::ask(
        &device,
        &format!(
            "{WGSL}
            @group(0) @binding(2) var<storage,read> bounce: Bounce;
            @group(0) @binding(3) var bounce_index: texture_3d<u32>;
            @group(0) @binding(4) var bounce_sight: texture_2d<f32>;
            @group(0) @binding(5) var bounce_smooth: sampler;
            fn answer(p:vec4f)->vec4f {{
                var n=vec3f(0.);
                n[u32(p.w)%3u]=select(-1.,1.,p.w>2.5);
                return bounce_at(p.xyz,n,-n.yzx);
            }}"
        ),
        &points,
        &[
            list.as_entire_binding(),
            wgpu::BindingResource::TextureView(&index),
            wgpu::BindingResource::TextureView(&sight),
            wgpu::BindingResource::Sampler(&smooth),
        ],
    );
    let mut lit = 0;
    let mut apart = Vec::new();
    for ([x, y, z, side], found) in points.iter().zip(&found) {
        let mut n = [0.; 3];
        n[*side as usize % 3] = if *side > 2.5 { 1. } else { -1. };
        let ours = probes.at([*x, *y, *z], n, [-n[1], -n[2], -n[0]]);
        assert_eq!(ours.is_some(), found[3] > 0., "{x} {y} {z}");
        let ours = ours.unwrap_or_default();
        lit += usize::from(ours[0] > 0.01);
        let off = ours.iter().zip(found).map(|(a, b)| (a - b).abs());
        apart.push((off.fold(0., f32::max), [*x, *y, *z, *side], ours, found));
    }
    apart.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("{lit} points lit, furthest apart: {:?}", &apart[..5]);
    println!("one in a hundred: {}", apart[40].0);
    // The card blends between texels in 256 steps, which shows where a weight is tiny.
    let brightest = apart.iter().flat_map(|a| a.2).fold(0., f32::max);
    assert!(lit > 1000 && apart[40].0 < 0.005 * brightest && apart[0].0 < 0.05 * brightest);
}
