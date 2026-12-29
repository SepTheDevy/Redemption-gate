//! The shadows of people and of everything else that moves, in places with a look of their own.
//! `movers.rs` plans which lamps throw them, `movers.wgsl` draws and reads them.
use std::sync::Arc;

use wgpu::{BindingResource as Binding, TextureFormat, TextureUsages as Usage};

use super::atmosphere::group_at;
use crate::atmosphere::{Frame, Interior};
use crate::lights::Table;
use crate::movers::{self, ACROSS, BYTES, Block, DOWN, Memory, Plan, Scene};

/// Reciprocal distance and whether there is anything at all.
const SHEET: TextureFormat = TextureFormat::Rg16Float;
/// The sheet itself and its smaller copies.
const COPIES: u32 = 6;
/// Texels along a large tile for each step of quality.
const SIDES: [u32; 3] = [256, 512, 512];

pub(super) struct Shadows {
    memory: Memory,
    plan: Plan,
    room: Option<Arc<Interior>>,
    /// The walls of that place, for the lamps that are carried about.
    walls: Vec<Block>,
    /// `movers` in movers.wgsl.
    params: wgpu::Buffer,
    /// `mover_smooth` in movers.wgsl.
    smooth: wgpu::Sampler,
    cast: wgpu::RenderPipeline,
    casters: wgpu::BindGroup,
    shrink: wgpu::RenderPipeline,
    sheet: Sheet,
}

struct Sheet {
    /// Texels along a large tile, zero before the first frame.
    side: u32,
    /// `mover_sheet` in movers.wgsl.
    all: wgpu::TextureView,
    copies: Vec<wgpu::TextureView>,
    /// For each copy but the first the one it is made from.
    sources: Vec<wgpu::BindGroup>,
}

impl Shadows {
    pub fn new(dev: &wgpu::Device, module: &wgpu::ShaderModule) -> Self {
        let params = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Movers"),
            size: BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let smooth = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Movers"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let corners = [Some(wgpu::VertexBufferLayout {
            array_stride: 12,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3],
        })];
        let pipe = |vertex, fragment, buffers: &[_], blend| {
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: None,
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: SHEET,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        // The nearest thing has the largest reciprocal distance, so no depth map is needed.
        let nearest = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        let nearest = wgpu::BlendState {
            color: nearest,
            alpha: nearest,
        };
        let cast = pipe("mover", "mover_distance", &corners, Some(nearest));
        let shrink = pipe("mover_tile", "mover_shrink", &[], None);
        Self {
            memory: Memory::default(),
            plan: Plan::default(),
            room: None,
            walls: Vec::new(),
            casters: group_at(dev, &cast, [(44, params.as_entire_binding())]),
            sheet: Sheet::new(dev, &shrink, &smooth, 0),
            params,
            smooth,
            cast,
            shrink,
        }
    }

    /// Decides which lamps throw the shadows of this frame. `eyes` are the places of the lens
    /// and of the hero.
    pub fn plan(
        &mut self,
        dev: &wgpu::Device,
        queue: &wgpu::Queue,
        air: &Frame,
        table: &Table,
        eyes: [[f32; 3]; 2],
    ) {
        let side = SIDES[air.quality.min(2)];
        if self.sheet.side != side {
            self.sheet = Sheet::new(dev, &self.shrink, &self.smooth, side);
        }
        if !self
            .room
            .as_ref()
            .is_some_and(|room| Arc::ptr_eq(room, &air.room))
        {
            self.memory = Memory::default();
            self.walls = movers::walls(&air.room.triangles);
            self.room = Some(air.room.clone());
        }
        self.plan = self.memory.plan(&Scene {
            table,
            moving: &air.moving,
            sights: air.room.sights.get(),
            actors: &air.actors,
            walls: &self.walls,
            eyes,
            time: air.time,
            side: side as f32,
        });
        let rows = self.plan.rows(&air.contacts, eyes[0]);
        queue.write_buffer(&self.params, 0, bytemuck::cast_slice(&rows));
    }

    /// Place of a lamp among those with a shadow, see `Plan::slot`.
    pub fn slot(&self, lamp: usize) -> Option<f32> {
        self.plan.slot(lamp)
    }

    /// Fills the sheet. The vertices of the level come first in `casters`, those of people and
    /// things follow after `split`.
    pub fn draw(&self, enc: &mut wgpu::CommandEncoder, casters: &wgpu::Buffer, split: u32) {
        if self.plan.draws.is_empty() {
            return;
        }
        for (i, target) in self.sheet.copies.iter().enumerate() {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Shadows of movers"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if i > 0 {
                pass.set_pipeline(&self.shrink);
                pass.set_bind_group(0, &self.sheet.sources[i - 1], &[]);
                pass.draw(0..6, 0..self.plan.used as u32);
                continue;
            }
            pass.set_pipeline(&self.cast);
            pass.set_bind_group(0, &self.casters, &[]);
            pass.set_vertex_buffer(0, casters.slice(..));
            let mut index = None;
            for draw in &self.plan.draws {
                if index != Some(draw.index) {
                    index = Some(draw.index);
                    let ([x, y], side) = (draw.spot.at, draw.spot.side);
                    pass.set_viewport(x, y, side, side, 0., 1.);
                }
                let first = if draw.walls { 0 } else { split };
                let range = draw.range.start + first..draw.range.end + first;
                pass.draw(range, draw.index..draw.index + 1);
            }
        }
    }

    pub fn bindings(&self) -> [(u32, Binding<'_>); 3] {
        [
            (43, Binding::TextureView(&self.sheet.all)),
            (44, self.params.as_entire_binding()),
            (45, Binding::Sampler(&self.smooth)),
        ]
    }

    /// What a frame costs in numbers, for the lines beside the timings.
    pub fn note(&self) -> String {
        let vertices = |walls| -> u32 {
            let draws = self.plan.draws.iter().filter(|d| d.walls == walls);
            draws.map(|d| d.range.len() as u32).sum()
        };
        format!(
            "{} lamps {} draws, triangles of movers {} of walls {}",
            self.plan.slots.len(),
            self.plan.draws.len(),
            vertices(false) / 3,
            vertices(true) / 3
        )
    }
}

impl Sheet {
    fn new(
        dev: &wgpu::Device,
        shrink: &wgpu::RenderPipeline,
        smooth: &wgpu::Sampler,
        side: u32,
    ) -> Self {
        let texture = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("Shadows of movers"),
            size: wgpu::Extent3d {
                width: side.max(32) * ACROSS as u32,
                height: side.max(32) * DOWN as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: COPIES,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SHEET,
            usage: Usage::RENDER_ATTACHMENT | Usage::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let copies: Vec<_> = (0..COPIES)
            .map(|level| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let sources = copies[..copies.len() - 1]
            .iter()
            .map(|copy| {
                let inputs = [
                    (43, Binding::TextureView(copy)),
                    (45, Binding::Sampler(smooth)),
                ];
                group_at(dev, shrink, inputs)
            })
            .collect();
        Self {
            side,
            all: texture.create_view(&Default::default()),
            copies,
            sources,
        }
    }
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn the_card_sees_a_lamp_where_the_walls_leave_it_open() {
    use crate::cast::Walls;
    use crate::lights::{self, Light, Thrown};
    use crate::sight::{self, Sights, tests::hall};
    use wgpu::util::DeviceExt;

    let device = super::WgpuDevice::new_offscreen(64, 64, Default::default()).unwrap();
    let (dev, queue) = (&device.device, &device.queue);
    let corners = hall();
    let walls = Walls::new(&corners);
    let places = [
        [-300., 90., 120.],
        [500., -300., 200.],
        [130., 330., 60.],
        [-700., -500., 290.],
    ];
    let lamps = places.map(|at| Light {
        at,
        reach: 2500.,
        size: 6.,
        ..Light::default()
    });
    let sights = Sights::new(&lamps, &corners, &walls);
    let table = Table::new([[-900., -600., 0.], [900., 600., 330.]], lamps.to_vec());
    let thrown = Thrown {
        side: sights.side as f32,
        across: sights.across as f32,
        sight: 1.,
        bounce: 0.,
    };
    let list = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&table.pack(0., false, &[], &thrown, |_| None)),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let [sight, edges] = super::bounce::sheets(dev, queue, &sights);

    // Places all over the hall and the lamps that could light them, numbered with the way the
    // surface looks: minus x, y and z, then plus.
    let mut points = Vec::new();
    for i in 0..16_000 {
        let share = |k: f32| ((i + 1) as f32 * k).fract();
        let at = i % (corners.len() / 3) * 3;
        let [a, b, c] = [0, 1, 2].map(|k| corners[at + k]);
        let (s, t) = (share(0.754_88), share(0.569_84));
        let (s, t) = if s + t > 1. { (1. - s, 1. - t) } else { (s, t) };
        let p: [f32; 3] = std::array::from_fn(|k| a[k] + s * (b[k] - a[k]) + t * (c[k] - a[k]));
        let axis = (0..3).find(|k| a[*k] == b[*k] && a[*k] == c[*k]).unwrap();
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let front = (b[u] - a[u]) * (c[v] - a[v]) - (b[v] - a[v]) * (c[u] - a[u]);
        let lamp = i / 7 % places.len();
        // The floor goes on under the free wall and the post.
        let within = |lo: [f32; 2], hi: [f32; 2]| (0..2).all(|k| p[k] > lo[k] && p[k] < hi[k]);
        let buried = within([-20., -601.], [20., 150.]) || within([300., 200.], [360., 260.]);
        if !buried && (places[lamp][axis] - p[axis]) * front.signum() > 5. {
            let side = axis + if front > 0. { 3 } else { 0 };
            points.push([p[0], p[1], p[2], (lamp * 6 + side) as f32]);
        }
    }
    let found = super::ask::ask(
        &device,
        &format!(
            "{}{}
            @group(0) @binding(2) var<storage,read> lamps: Lamps;
            @group(0) @binding(3) var lamp_sight: texture_2d<f32>;
            @group(0) @binding(4) var lamp_edges: texture_2d<u32>;
            @group(0) @binding(5) var lamp_cells: texture_3d<u32>;
            fn answer(p:vec4f)->vec4f {{
                let k=u32(p.w);
                var n=vec3f(0.);
                n[k%3u]=select(-1.,1.,k%6u>2u);
                let j=i32(k/6u);
                return vec4f(lamp_sees(j,p.xyz,n).x,lamp_sees_air(j,p.xyz+n*20.),0.,0.);
            }}",
            lights::WGSL,
            sight::WGSL
        ),
        &points,
        &[
            list.as_entire_binding(),
            Binding::TextureView(&sight),
            Binding::TextureView(&edges),
        ],
    );

    let (mut open, mut shut, mut between) = (Vec::new(), Vec::new(), 0);
    let mut air = 0;
    for (point, found) in points.iter().zip(&found) {
        let [x, y, z, number] = *point;
        let (lamp, side) = (number as usize / 6, number as usize % 6);
        let off = |by: f32| {
            let mut p = [x, y, z];
            p[side % 3] += if side > 2 { by } else { -by };
            p
        };
        air += usize::from(sights.hides(lamp, places[lamp], off(20.)) != (found[1] < 0.5));
        // In the soft edge a ray tells nothing, so all rays to places around the lamp must agree.
        let seen = (0..6).filter(|k| {
            let mut from = places[lamp];
            from[k % 3] += if *k > 2 { 25. } else { -25. };
            walls.open(off(1.5), from)
        });
        match seen.count() {
            6 => open.push((found[0], point)),
            0 => shut.push((1. - found[0], point)),
            _ => between += 1,
        }
    }
    let wrong = |all: &mut Vec<(f32, &[f32; 4])>| {
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        println!("{} points, worst {:?}", all.len(), &all[..5]);
        let sum: f32 = all.iter().map(|(right, _)| 1. - right).sum();
        sum / all.len() as f32
    };
    let (dim, leak) = (wrong(&mut open), wrong(&mut shut));
    println!("light lost {dim}, leaked {leak}, {between} near an edge, {air} apart in the air");
    assert!(open.len() > 4000 && shut.len() > 2000);
    assert!(dim < 0.005 && leak < 0.01 && air < 10);
}
