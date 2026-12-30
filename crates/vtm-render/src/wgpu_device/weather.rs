//! Rain, snow, ash, sparks, dust, leaves, dripping water and breath. One draw call on the
//! finished picture makes them all from their numbers, and nothing is kept from one frame to the
//! next. The rest is in `weather.wgsl`.
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use wgpu::{BindingResource as Binding, BufferUsages as Usage};

use super::{TARGET_FORMAT, atmosphere::group_at};
use crate::atmosphere::{Frame, Interior};
use crate::style::{METRE, Sky, Weather as Falling};
use crate::weather::{Moment, Roofs};

/// How many of a kind there are at full strength.
const RAIN: f32 = 64_000.;
const SNOW: f32 = 48_000.;
const ASH: f32 = 14_000.;
const SPARKS: f32 = 2_400.;
const DUST: f32 = 12_000.;
const LEAVES: f32 = 1_200.;
/// Drops that burst on the ground at the same time.
const SPLASHES: f32 = 3_600.;
/// The wind repeats after this way, the longest box of the shader.
const ROUND: f64 = 2880.;
/// Mouths, and the puffs that each of them breathes out.
const MOUTHS: usize = 12;
const PUFFS: usize = 8;
const KINDS: usize = 10;
/// Seconds until rain that waited for the map of the roofs falls in full.
const FADE: f32 = 1.5;

/// The numbers of the shader for every kind.
const FALLS_RAIN: f32 = 0.;
const FALLS_SNOW: f32 = 1.;
const FALLS_ASH: f32 = 2.;
const FALLS_SPARKS: f32 = 3.;
const FALLS_DUST: f32 = 4.;
const FALLS_LEAVES: f32 = 5.;
const FALLS_DROPS: f32 = 6.;
const FALLS_SPLASH: f32 = 7.;
const FALLS_BREATH: f32 = 8.;

/// `FallKind` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Kind {
    moved: [f32; 2],
    wind: [f32; 2],
    colour: [f32; 3],
    kind: f32,
    first: f32,
    count: f32,
    roofed: f32,
    amount: f32,
}

/// `Falling` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Block {
    corner: [f32; 2],
    scale: f32,
    across: f32,
    down: f32,
    known: f32,
    clear: f32,
    rain: f32,
    kinds: [Kind; KINDS],
    breaths: [[f32; 4]; MOUTHS * 2],
}

impl Block {
    /// `known` tells how far the map of the roofs has faded in. The second result is the number
    /// of drops, flakes and puffs together.
    fn new(room: &Interior, moment: &Moment, time: f32, known: f32) -> (Self, u32) {
        let none = Roofs::default();
        let roofs = room.roofs.get().unwrap_or(&none);
        let across = roofs.across.max(1);
        let mut block = Self {
            corner: roofs.low,
            scale: 1. / roofs.cell.max(1.),
            across: roofs.across as f32,
            down: (roofs.heights.len() / across) as f32,
            known,
            clear: moment.clear,
            ..Self::zeroed()
        };
        let mut all = Vec::new();
        for w in &room.style.weather {
            let kind = Kind::new(w, time, moment.share, roofs);
            all.push(kind);
            if w.kind == Sky::Rain {
                block.rain = (w.amount * 2.2).min(1.) * known;
                let of = |number, count: f32, roofed| Kind {
                    kind: number,
                    count: count.floor(),
                    roofed,
                    ..kind
                };
                let splashes = SPLASHES * w.amount.min(1.) * moment.share;
                all.push(of(FALLS_SPLASH, splashes, 1.));
                all.push(of(FALLS_DROPS, roofs.drips.len() as f32, 0.));
            }
        }
        let mouths = moment.breaths.iter().take(MOUTHS);
        for (mouth, at) in mouths.clone().zip(block.breaths.chunks_exact_mut(2)) {
            let [x, y, z] = mouth.at;
            at[0] = [x, y, z, mouth.turn];
            at[1] = [mouth.way[0], mouth.way[1], mouth.size, mouth.share];
        }
        if mouths.len() > 0 {
            all.push(Kind {
                kind: FALLS_BREATH,
                count: (mouths.len() * PUFFS) as f32,
                ..Kind::zeroed()
            });
        }
        all.retain(|kind| kind.count > 0.);
        // The last one ends the search of the shader.
        let mut first = 0.;
        for (slot, kind) in block.kinds.iter_mut().zip(all) {
            *slot = Kind { first, ..kind };
            first += kind.count;
        }
        for slot in &mut block.kinds {
            if slot.count == 0. {
                slot.first = first;
            }
        }
        (block, first as u32)
    }
}

impl Kind {
    fn new(w: &Falling, time: f32, share: f32, roofs: &Roofs) -> Self {
        // The wind freshens and drops again every nine seconds.
        let t = f64::from(time);
        let ways = w.wind.map(|v| f64::from(v * METRE));
        let on = t + 0.35 * (0.7 * t).sin() / 0.7;
        let now = 1. + 0.35 * (0.7 * t).cos();
        let (kind, full, colour) = match w.kind {
            Sky::Rain => (FALLS_RAIN, RAIN, [0.72, 0.84, 1.]),
            Sky::Snow => (FALLS_SNOW, SNOW, [0.9, 0.92, 1.]),
            Sky::Ash => (FALLS_ASH, ASH, [0.3, 0.28, 0.26]),
            Sky::Sparks => (FALLS_SPARKS, SPARKS, [1., 0.32, 0.05]),
            Sky::Dust => (FALLS_DUST, DUST, [0.8, 0.72, 0.6]),
            Sky::Leaves => (FALLS_LEAVES, LEAVES, [0.3, 0.17, 0.05]),
            Sky::Drops => (FALLS_DROPS, 0., [0.8, 0.88, 1.]),
        };
        let count = match w.kind {
            Sky::Drops => roofs.drips.len() as f32,
            _ => (full * w.amount * share).floor(),
        };
        // Rain and snow come from the sky everywhere. Under a roof the rest was there before.
        let roofed = match w.kind {
            Sky::Rain | Sky::Snow => true,
            Sky::Ash | Sky::Sparks | Sky::Leaves => roofs.open,
            Sky::Dust | Sky::Drops => false,
        };
        Self {
            moved: ways.map(|v| (v * on).rem_euclid(ROUND) as f32),
            wind: ways.map(|v| (v * now) as f32),
            colour: w.colour.unwrap_or(colour),
            kind,
            first: 0.,
            count,
            roofed: f32::from(roofed),
            amount: w.amount,
        }
    }
}

pub(super) struct Weather {
    /// `falling` in the shader.
    pub block: wgpu::Buffer,
    /// `roofs` in the shader.
    pub roofs: wgpu::Buffer,
    /// `drips` in the shader.
    drips: wgpu::Buffer,
    pipe: wgpu::RenderPipeline,
    room: Option<Arc<Interior>>,
    /// When its map of the roofs was there. Before all time when it was there on arrival.
    since: Option<f32>,
    count: u32,
}

impl Weather {
    pub fn new(dev: &wgpu::Device, queue: &wgpu::Queue, module: &wgpu::ShaderModule) -> Self {
        let [roofs, drips] = upload(dev, queue, &Roofs::default());
        Self {
            block: dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Weather"),
                size: size_of::<Block>() as u64,
                usage: Usage::UNIFORM | Usage::COPY_DST,
                mapped_at_creation: false,
            }),
            roofs,
            drips,
            pipe: pipe(dev, module),
            room: None,
            since: None,
            count: 0,
        }
    }

    pub fn update(&mut self, dev: &wgpu::Device, queue: &wgpu::Queue, f: &Frame) {
        let same = |room: &Arc<Interior>| Arc::ptr_eq(room, &f.room);
        let arrived = !self.room.as_ref().is_some_and(same);
        if arrived {
            self.room = Some(f.room.clone());
            self.since = None;
        }
        if self.since.is_none()
            && let Some(roofs) = f.room.roofs.get()
        {
            [self.roofs, self.drips] = upload(dev, queue, roofs);
            self.since = Some(if arrived { f32::NEG_INFINITY } else { f.time });
        }
        let known = self
            .since
            .map_or(0., |since| ((f.time - since) / FADE).clamp(0., 1.));
        let (block, count) = Block::new(&f.room, &f.weather, f.time, known);
        queue.write_buffer(&self.block, 0, bytemuck::bytes_of(&block));
        self.count = if f.dust { count } else { 0 };
    }

    /// `shared` are the inputs of the other passes that `fall_quad` and `fallen` read. `part` is
    /// the part of the target that shows the scene.
    pub fn draw<'a>(
        &'a self,
        dev: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        (target, part): (&wgpu::TextureView, [u32; 4]),
        shared: impl Iterator<Item = (u32, Binding<'a>)>,
    ) {
        if self.count == 0 {
            return;
        }
        let own = [
            (56, self.block.as_entire_binding()),
            (57, self.roofs.as_entire_binding()),
            (58, self.drips.as_entire_binding()),
        ];
        let bindings = group_at(dev, &self.pipe, shared.chain(own));
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("weather"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        let [x, y, w, h] = part;
        pass.set_scissor_rect(x, y, w, h);
        pass.set_pipeline(&self.pipe);
        pass.set_bind_group(0, &bindings, &[]);
        pass.draw(0..4, 0..self.count);
    }
}

/// Every drop and flake is one strip of two triangles. Light is added, and flakes also hide some
/// of what lies behind them.
fn pipe(dev: &wgpu::Device, module: &wgpu::ShaderModule) -> wgpu::RenderPipeline {
    let blend = |from, to| wgpu::BlendComponent {
        src_factor: from,
        dst_factor: to,
        operation: wgpu::BlendOperation::Add,
    };
    use wgpu::BlendFactor::{One, OneMinusSrcAlpha, Zero};
    dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("weather"),
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("fall_quad"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fallen"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: TARGET_FORMAT,
                blend: Some(wgpu::BlendState {
                    color: blend(One, OneMinusSrcAlpha),
                    alpha: blend(Zero, One),
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The heights and the dripping spots of a place. An empty list still needs one entry.
fn upload(dev: &wgpu::Device, queue: &wgpu::Queue, roofs: &Roofs) -> [wgpu::Buffer; 2] {
    let store = |label, bytes: &[u8]| {
        let buffer = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes.len().next_multiple_of(4).max(16) as u64,
            usage: Usage::STORAGE | Usage::COPY_DST,
            mapped_at_creation: false,
        });
        if !bytes.is_empty() {
            queue.write_buffer(&buffer, 0, bytes);
        }
        buffer
    };
    let mut heights = roofs.heights.clone();
    heights.resize(heights.len().next_multiple_of(2), crate::weather::NOTHING);
    [
        store("Roofs", bytemuck::cast_slice(&heights)),
        store("Dripping water", bytemuck::cast_slice(&roofs.drips)),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::atmosphere::{DRESSED, Depth, shader};
    use super::*;

    fn sky(kind: Sky, amount: f32) -> Falling {
        Falling {
            kind,
            amount,
            wind: [1., 0.],
            colour: None,
        }
    }

    #[test]
    fn every_kind_follows_the_one_before_it() {
        let style = crate::style::Style {
            weather: vec![sky(Sky::Rain, 0.5), sky(Sky::Dust, 0.1)],
            ..Default::default()
        };
        let room = Interior {
            style: Arc::new(style),
            ..Default::default()
        };
        let (block, count) = Block::new(&room, &Moment::default(), 7., 1.);
        let found: Vec<_> = block.kinds.iter().map(|k| (k.kind, k.first)).collect();
        // Nothing drips where no roof is known.
        let dust = (RAIN + SPLASHES) * 0.5;
        assert_eq!(found[0], (FALLS_RAIN, 0.));
        assert_eq!(found[1], (FALLS_SPLASH, RAIN * 0.5));
        assert_eq!(found[2], (FALLS_DUST, dust));
        assert_eq!(count as f32, dust + DUST * 0.1);
        assert!(found[3..].iter().all(|k| k.1 == count as f32));
        let fight = Moment {
            share: 0.5,
            ..Default::default()
        };
        let (block, half) = Block::new(&room, &fight, 7., 1.);
        assert_eq!(half * 2, count);
        assert_eq!(block.rain, 1.);
    }

    #[test]
    fn the_wind_never_loses_its_place() {
        let far = |time| Kind::new(&sky(Sky::Snow, 1.), time, 1., &Roofs::default()).moved[0];
        let day = 24. * 60. * 60.;
        let [a, b] = [far(day), far(day + 0.0625)];
        assert!((0. ..ROUND as f32).contains(&a));
        let step = (b - a).rem_euclid(ROUND as f32);
        assert!((2. ..5.).contains(&step), "{step}");
    }

    #[test]
    fn the_shader_has_the_same_numbers_and_inputs() {
        use wgpu::naga::{front::wgsl, proc::Layouter, valid};
        let module = wgsl::parse_str(&shader(Depth::Drawn, &DRESSED, false)).unwrap();
        let mut layout = Layouter::default();
        layout.update(module.to_ctx()).unwrap();
        let (block, _) = module
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some("Falling"))
            .unwrap();
        assert_eq!(layout[block].size as usize, size_of::<Block>());
        let mut check =
            valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::empty());
        let info = check.validate(&module).unwrap();
        let mut slots: Vec<u32> = Vec::new();
        for (index, _) in (module.entry_points.iter().enumerate())
            .filter(|(_, e)| ["fall_quad", "fallen"].contains(&e.name.as_str()))
        {
            let entry = info.get_entry_point(index);
            let used = module
                .global_variables
                .iter()
                .filter(|(h, _)| !entry[*h].is_empty());
            slots.extend(used.filter_map(|(_, v)| Some(v.binding?.binding)));
        }
        slots.sort_unstable();
        slots.dedup();
        let around = [0, 1, 2, 3, 13, 14, 15, 18, 22, 26, 29, 43, 44, 45];
        assert_eq!(slots, [around.as_slice(), &[56, 57, 58]].concat());
    }
}
