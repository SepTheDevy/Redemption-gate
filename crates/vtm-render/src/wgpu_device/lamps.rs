//! The lamps of a place and the numbers of its look, kept on the graphics card.
use std::sync::Arc;

use wgpu::{Extent3d, TextureFormat, TextureUsages as Usage};

use crate::atmosphere::{Frame, Interior};
use crate::lights::{self, Light, MOVING, PER_CELL, Table, Thrown};
use crate::style::manner::{self, AIR, Plain};

/// Two lamps no farther from each other than this are the same one.
const SAME: f32 = 24.;

pub(super) struct Lamps {
    table: Table,
    /// `lamp_cells` in lamps.wgsl.
    pub cells: wgpu::TextureView,
    /// `lamps` in lamps.wgsl.
    pub list: wgpu::Buffer,
    /// `manner` in manner.wgsl.
    pub manner: wgpu::Buffer,
    /// The place the table was made for, and by how much its lamps reach further.
    built: Option<(Arc<Interior>, f32)>,
}

impl Lamps {
    pub fn new(dev: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let buffer = |label, size, usage| {
            dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let table = Table::new([[0.; 3], [1.; 3]], Vec::new());
        Self {
            cells: cells(dev, queue, &table),
            table,
            list: buffer("Lamps", lights::BYTES, wgpu::BufferUsages::STORAGE),
            manner: buffer("Look", manner::BYTES, wgpu::BufferUsages::UNIFORM),
            built: None,
        }
    }

    /// Brings the table up to the place and gives it out.
    pub fn enter(&mut self, dev: &wgpu::Device, queue: &wgpu::Queue, frame: &Frame) -> &Table {
        let reach = frame.lamp_reach();
        let fresh = !self
            .built
            .as_ref()
            .is_some_and(|(room, r)| Arc::ptr_eq(room, &frame.room) && *r == reach);
        if fresh {
            let mut lamps = frame.room.lights.clone();
            for lamp in &mut lamps {
                lamp.reach *= reach;
            }
            self.table = Table::new(frame.room.bounds, lamps);
            self.cells = cells(dev, queue, &self.table);
            self.built = Some((frame.room.clone(), reach));
        }
        &self.table
    }

    /// Lamps and look of this frame. `slot` tells where the shadow of a lamp is, by the number
    /// of the lamp. Returns colour and density of the even air.
    pub fn update(
        &self,
        queue: &wgpu::Queue,
        frame: &Frame,
        thrown: &Thrown,
        slot: impl Fn(usize) -> Option<f32>,
    ) -> [f32; 4] {
        let gentle = frame.finish.gentle;
        let list = self
            .table
            .pack(frame.time, gentle, &frame.moving, thrown, slot);
        queue.write_buffer(&self.list, 0, bytemuck::cast_slice(&list));
        let mut look = frame.room.style.manner(&Plain {
            haze: frame.room.palette.haze,
            density: frame.room.palette.density,
            fill: frame.room.fill,
        });
        for (own, turned) in look[7][1..].iter_mut().zip(frame.turned) {
            *own *= turned;
        }
        queue.write_buffer(&self.manner, 0, bytemuck::cast_slice(&look));
        look[AIR]
    }

    /// How many lamps the list of a frame with these moving ones has.
    pub fn count(&self, moving: &[Light]) -> u32 {
        (self.table.lights.len() + moving.len().min(MOVING)) as u32
    }

    /// The number of the lamp at a point, the moving ones behind the fixed.
    pub fn find(&self, moving: &[Light], at: [f32; 3]) -> Option<usize> {
        let far = |l: &Light| {
            let d: [f32; 3] = std::array::from_fn(|k| l.at[k] - at[k]);
            d.iter().map(|c| c * c).sum::<f32>()
        };
        let all = self.table.lights.iter().chain(moving.iter().take(MOVING));
        let nearest = all.enumerate().map(|(i, l)| (i, far(l)));
        let (number, far) = nearest.min_by(|a, b| a.1.total_cmp(&b.1))?;
        (far < SAME * SAME).then_some(number)
    }
}

fn cells(dev: &wgpu::Device, queue: &wgpu::Queue, table: &Table) -> wgpu::TextureView {
    // Two texels hold the sixteen numbers of a cell.
    let [cells, height, depth_or_array_layers] = table.size;
    let size = Extent3d {
        width: cells * 2,
        height,
        depth_or_array_layers,
    };
    let texture = dev.create_texture(&wgpu::TextureDescriptor {
        label: Some("Lamps near a cell"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: TextureFormat::Rgba32Uint,
        usage: Usage::COPY_DST | Usage::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    queue.write_texture(
        texture.as_image_copy(),
        bytemuck::cast_slice(table.cells.as_flattened()),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(cells * PER_CELL as u32 * 2),
            rows_per_image: Some(height),
        },
        size,
    );
    texture.create_view(&Default::default())
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn the_card_finds_the_same_lamps() {
    use super::WgpuDevice;
    use crate::lights::Light;
    use wgpu::util::DeviceExt;

    let device = WgpuDevice::new_offscreen(64, 64, Default::default()).unwrap();
    let (dev, queue) = (&device.device, &device.queue);
    let hall = [[-2000., -900., 0.], [2600., 1500., 500.]];
    let spread = |i: usize| -> [f32; 3] {
        std::array::from_fn(|k| {
            let share = (i as f32 * [0.754_88, 0.569_84, 0.430_16][k]).fract();
            hall[0][k] + share * (hall[1][k] - hall[0][k])
        })
    };
    // Enough lamps for empty cells, half filled ones and crowded ones.
    let fixed = (1..=400).map(|i| Light {
        at: spread(i).map(|c| if i > 250 { c * 0.3 } else { c }),
        reach: 200. + (i % 50) as f32 * 6.,
        power: 0.2 + (i % 9) as f32,
        colour: [1., (i % 3) as f32 * 0.5, (i % 5) as f32 * 0.25],
        ..Light::default()
    });
    let moving = [Light {
        at: [100., 40., 90.],
        reach: 700.,
        ..Light::default()
    }];
    let table = Table::new(hall, fixed.collect());
    let filled = |n: usize| table.cells.iter().filter(|c| c[n] > 0).count();
    assert!(filled(0) > filled(8) && filled(8) > filled(15) && filled(15) > 0);

    let points: Vec<_> = (1..=4000).map(|i| spread(i * 3 + 1)).collect();
    let list = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(
            &table.pack(0., false, &moving, &Thrown::default(), |_| None),
        ),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let view = cells(dev, queue, &table);
    let sums = super::ask::ask(
        &device,
        &format!(
            "{}
            @group(0) @binding(2) var<storage,read> lamps: Lamps;
            @group(0) @binding(3) var lamp_cells: texture_3d<u32>;
            fn answer(p:vec4f)->vec4f {{return vec4f(lamps_at(p.xyz),1.);}}",
            lights::WGSL
        ),
        &points
            .iter()
            .map(|p| [p[0], p[1], p[2], 0.])
            .collect::<Vec<_>>(),
        &[
            list.as_entire_binding(),
            wgpu::BindingResource::TextureView(&view),
        ],
    );

    let mut lit = 0;
    for (p, sum) in points.iter().zip(&sums) {
        let mut ours = [0.; 3];
        for lamp in table.near(*p).chain(&moving) {
            let d: [f32; 3] = std::array::from_fn(|k| p[k] - lamp.at[k]);
            let light = lamp.strength() * lamp.fade(d.iter().map(|c| c * c).sum::<f32>().sqrt());
            for (sum, c) in ours.iter_mut().zip(lamp.colour) {
                *sum += c * light;
            }
        }
        lit += usize::from(ours[0] > 0.);
        for k in 0..3 {
            assert!(
                (ours[k] - sum[k]).abs() < 1e-3 * ours[k].max(1.),
                "{p:?}: {ours:?} here, {sum:?} on the card"
            );
        }
    }
    assert!(lit > 2000, "only {lit} points were lit");
}
