//! The air of a place with a look of its own: even haze, mist and smoke in layers, boxes of smoke, shafts of light,
//! beams and the glow around every lamp. The sums are in `air.wgsl`, here is what they are fed with.
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use wgpu::{BindingResource as Binding, TextureFormat, TextureUsages as Usage};

use super::{
    Targets,
    atmosphere::{cover, group_at},
    relight::Relight,
};
use crate::{
    air::{Ends, OPEN, SIDE, aim, glass, opening, swing},
    atmosphere::{Frame, Interior, Lamp, TERRAIN},
    style::{self, METRE, flicker::Flicker},
};

const FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// The most the shader can hold. Of boxes, shafts and beams the ones next to the party are kept.
const LAYERS: usize = 3;
const ZONES: usize = 4;
const SHAFTS: usize = 8;
const BEAMS: usize = 8;

/// Nothing of the air is seen nearer to the eye than this share of the distance to the party.
const CLEAR: f32 = 0.35;
/// How high smoke hangs above the floor of a room that does not say where its ceiling is.
const CEILING: f32 = 4.4 * METRE;
/// Distance of the party from the eye when there is nobody to follow.
const USUAL: f32 = 475.;

// The inputs that each pass reads. The test below compares them with the shader.
const RAYS: &[u32] = &[0, 1, 2, 3, 5, 6, 13, 15, 18, 22, 26, 29, 43, 44, 45];
const SETTLE: &[u32] = &[0, 1, 22, 26, 27, 28];
const WEATHER: &[u32] = &[0, 1, 2, 3, 5, 6, 13, 14, 15, 18, 22, 26, 28];
const GLOW: &[u32] = &[0, 1, 13, 18, 22, 26];

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Layer {
    colour: [f32; 3],
    density: f32,
    level: f32,
    depth: f32,
    patches: f32,
    drift: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Zone {
    lo: [f32; 3],
    density: f32,
    hi: [f32; 3],
    edge: f32,
    colour: [f32; 3],
    spare: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Shaft {
    across: [f32; 4],
    up: [f32; 4],
    along: [f32; 4],
    light: [f32; 3],
    soft: f32,
    way: [f32; 3],
    length: f32,
    bars: [f32; 2],
    size: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Beam {
    at: [f32; 3],
    length: f32,
    axis: [f32; 3],
    spread: f32,
    light: [f32; 3],
    spare: f32,
    right: [f32; 3],
    spare_too: f32,
}

/// `PlaceAir` in air.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Block {
    layers: f32,
    zones: f32,
    shafts: f32,
    beams: f32,
    start: f32,
    party: f32,
    base: f32,
    grain: f32,
    thick: f32,
    shine: f32,
    low: f32,
    steps: f32,
    close: [f32; 2],
    kept: f32,
    spare: f32,
    before: [[f32; 4]; 5],
    layer: [Layer; LAYERS],
    zone: [Zone; ZONES],
    shaft: [Shaft; SHAFTS],
    beam: [Beam; BEAMS],
}

struct Images {
    size: (u32, u32),
    /// Light with shadows in it as the steps of one frame found it.
    steps: wgpu::TextureView,
    /// The same averaged over the frames before. The two take turns.
    kept: [wgpu::TextureView; 2],
}

/// What the average over the frames needs to know of the last one.
struct Before {
    room: Arc<Interior>,
    time: f32,
    rows: [[f32; 4]; 5],
}

/// How far the light of each shaft gets, side by side, and below them the same for the beams.
#[derive(PartialEq)]
struct Sheet(Vec<u8>);

impl Sheet {
    const WIDE: usize = SHAFTS * SIDE;

    fn new() -> Self {
        Self(vec![255; Self::WIDE * 2 * SIDE])
    }
    fn set(&mut self, column: usize, row: usize, ends: &Ends) {
        for (v, line) in ends.iter().enumerate() {
            let at = (row * SIDE + v) * Self::WIDE + column * SIDE;
            self.0[at..at + SIDE].copy_from_slice(line);
        }
    }
    fn write(&self, queue: &wgpu::Queue, view: &wgpu::TextureView) {
        queue.write_texture(
            view.texture().as_image_copy(),
            &self.0,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(Self::WIDE as u32),
                rows_per_image: None,
            },
            view.texture().size(),
        );
    }
}

pub(super) struct Air {
    rays: wgpu::RenderPipeline,
    settle: wgpu::RenderPipeline,
    weather: wgpu::RenderPipeline,
    glow: wgpu::RenderPipeline,
    /// `place_air` in air.wgsl.
    pub block: wgpu::Buffer,
    /// `air_ends` in air.wgsl, and what it holds.
    pub ends: wgpu::TextureView,
    sheet: Sheet,
    images: Option<Images>,
    before: Option<Before>,
    /// Frames drawn so far.
    count: u32,
    /// How many lamps may glow.
    lamps: u32,
}

impl Air {
    pub fn new(dev: &wgpu::Device, module: &wgpu::ShaderModule) -> Self {
        let pipe = |vert, frag, blend, topology| {
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(frag),
                layout: None,
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vert),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(frag),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let whole = |frag| pipe("screen", frag, None, wgpu::PrimitiveTopology::TriangleList);
        let added = |src_factor| wgpu::BlendComponent {
            src_factor,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        Self {
            rays: whole("rays"),
            settle: whole("settle"),
            weather: whole("weather"),
            glow: pipe(
                "glow_quad",
                "glow",
                Some(wgpu::BlendState {
                    color: added(wgpu::BlendFactor::One),
                    alpha: added(wgpu::BlendFactor::Zero),
                }),
                wgpu::PrimitiveTopology::TriangleStrip,
            ),
            block: dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Air of the place"),
                size: size_of::<Block>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            ends: Targets::texture(
                dev,
                Sheet::WIDE as u32,
                2 * SIDE as u32,
                "Ends of the light in the air",
                TextureFormat::R8Unorm,
                Usage::TEXTURE_BINDING | Usage::COPY_DST,
            )
            .create_view(&Default::default()),
            sheet: Sheet(Vec::new()),
            images: None,
            before: None,
            count: 0,
            lamps: 0,
        }
    }

    /// Forgets the last frames, whose light must not shine into the next one.
    pub fn forget(&mut self) {
        self.before = None;
    }

    /// Brings the air up to this frame. `rows` are the uniforms of the light pass, `size` is that of the fog, and
    /// `shaded` are the lamps with a shadow map of their own.
    pub fn update(
        &mut self,
        (dev, queue): (&wgpu::Device, &wgpu::Queue),
        air: &Frame,
        (relight, shaded): (&Relight, &[(Lamp, f32)]),
        rows: &[f32],
        size: (u32, u32),
    ) {
        self.count += 1;
        if self.images.as_ref().is_none_or(|i| i.size != size) {
            let image = |name| {
                Targets::texture(
                    dev,
                    size.0,
                    size.1,
                    name,
                    FORMAT,
                    Usage::RENDER_ATTACHMENT | Usage::TEXTURE_BINDING,
                )
                .create_view(&Default::default())
            };
            self.images = Some(Images {
                size,
                steps: image("Light in the air"),
                kept: [
                    image("Settled light in the air"),
                    image("Settled light before"),
                ],
            });
            self.before = None;
        }
        let view: [[f32; 4]; 5] = std::array::from_fn(|k| {
            let row = &rows[4 * k..];
            [row[0], row[1], row[2], row[3]]
        });
        let (mut block, sheet) = block(air, &view);
        if self.sheet != sheet {
            sheet.write(queue, &self.ends);
            self.sheet = sheet;
        }
        block.close = close(air, &view, shaded, |at| relight.lamp_at(air, at));
        block.grain = (self.count % 64) as f32;
        if let Some(before) = &self.before
            && Arc::ptr_eq(&before.room, &air.room)
            && (0. ..0.5).contains(&(air.time - before.time))
            && distance(xyz(before.rows[0]), xyz(view[0])) < 300.
            && dot(xyz(before.rows[1]), xyz(view[1])) > 0.9
        {
            block.kept = 1.;
            block.before = before.rows;
        }
        queue.write_buffer(&self.block, 0, bytemuck::bytes_of(&block));
        self.before = Some(Before {
            room: air.room.clone(),
            time: air.time,
            rows: view,
        });
        self.lamps = relight.lamp_count(air);
    }

    /// Draws the air into `target`. `inputs` are those of the other passes, each at its slot.
    pub fn draw(
        &self,
        dev: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        inputs: &[Binding<'_>],
        relight: &Relight,
        target: &wgpu::TextureView,
    ) {
        let Some(images) = &self.images else { return };
        let now = self.count as usize % 2;
        let bindings = |pipe, slots: &[u32], kept: &wgpu::TextureView| {
            let shared = (0..).zip(inputs.iter().cloned());
            let own = [
                (26, self.block.as_entire_binding()),
                (27, Binding::TextureView(&images.steps)),
                (28, Binding::TextureView(kept)),
                (29, Binding::TextureView(&self.ends)),
            ];
            let all = shared.chain(relight.own()).chain(own.clone());
            let all = all.chain(relight.shadows.bindings());
            group_at(dev, pipe, all.filter(|(slot, _)| slots.contains(slot)))
        };
        let (current, last) = (&images.kept[now], &images.kept[1 - now]);
        for (name, target, pipe, slots, kept) in [
            ("Light in the air", &images.steps, &self.rays, RAYS, last),
            ("Settled light", current, &self.settle, SETTLE, last),
            ("Mist and haze", target, &self.weather, WEATHER, current),
        ] {
            let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
            let bindings = bindings(pipe, slots, kept);
            cover(enc, name, target, clear, None, pipe, &bindings);
        }
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Glow of the lamps"),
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
        pass.set_pipeline(&self.glow);
        pass.set_bind_group(0, &bindings(&self.glow, GLOW, current), &[]);
        pass.draw(0..4, 0..self.lamps);
    }
}

/// Everything the shader is told about the air of a place, except for what depends on the frames before.
fn block(air: &Frame, view: &[[f32; 4]; 5]) -> (Block, Sheet) {
    let style = &air.room.style;
    // Until the walls are known, light and clouds go on as the look has them.
    let walls = air.room.air.get();
    let mut sheet = Sheet::new();
    let (eye, party) = party(air, view);
    let mut block = Block {
        party: distance(eye, party),
        base: floor_under(&air.room, party),
        thick: air.air_turned[0],
        shine: air.air_turned[1],
        low: air.air_turned[2],
        steps: [4., 6., 8.][air.quality.min(2)],
        close: [-1.; 2],
        ..Default::default()
    };
    block.start = CLEAR * block.party;
    for (own, layer) in block.layer.iter_mut().zip(&style.layers) {
        *own = Layer {
            colour: layer.colour,
            density: thickness(layer.density),
            level: match (layer.level, layer.ceiling) {
                (Some(level), _) => level,
                (None, true) => block.base + CEILING,
                (None, false) => -32768.,
            },
            depth: if layer.ceiling {
                -layer.depth
            } else {
                layer.depth
            },
            patches: layer.patches,
            drift: layer.drift * METRE,
        };
    }
    block.layers = style.layers.len().min(LAYERS) as f32;

    let near = nearest::<_, ZONES>(walls.map_or(&style.zones, |w| &w.clouds), |z| {
        distance(
            party,
            std::array::from_fn(|k| party[k].clamp(z.lo[k], z.hi[k])),
        )
    });
    block.zones = near.len() as f32;
    for (own, (_, zone, share)) in block.zone.iter_mut().zip(near) {
        *own = Zone {
            lo: zone.lo,
            density: thickness(zone.density) * share,
            hi: zone.hi,
            edge: zone.edge.max(1.),
            colour: zone.colour,
            spare: 0.,
        };
    }

    let near = nearest::<_, SHAFTS>(&style.shafts, |s| to_line(party, s.at, s.toward, s.length));
    let shafts = near
        .into_iter()
        .filter_map(|(at, s, share)| Some((at, shaft(s, share, air.time)?)));
    for (column, (at, shaft)) in shafts.enumerate() {
        block.shaft[column] = shaft;
        block.shafts += 1.;
        sheet.set(column, 0, &walls.map_or(OPEN, |w| w.shaft(at)));
    }

    let near = nearest::<_, BEAMS>(&style.beams, |b| to_line(party, b.at, b.toward, b.length));
    block.beams = near.len() as f32;
    for (column, (at, beam, share)) in near.into_iter().enumerate() {
        let swing = swing(beam, air.time);
        let axis = aim(beam, swing);
        sheet.set(column, 1, &walls.map_or(OPEN, |w| w.beam(at, swing)));
        block.beam[column] = Beam {
            at: beam.at,
            length: beam.length,
            axis,
            spread: beam.angle.to_radians().tan(),
            light: shining(
                beam.colour,
                beam.power * share,
                beam.flicker,
                beam.at,
                air.time,
            ),
            right: glass(axis)[0],
            ..Default::default()
        };
    }
    (block, sheet)
}

/// The two lamps by which people throw shadows into the mist: strong ones near the party that have a shadow map.
fn close(
    air: &Frame,
    view: &[[f32; 4]; 5],
    shaded: &[(Lamp, f32)],
    lamp_at: impl Fn([f32; 3]) -> Option<usize>,
) -> [f32; 2] {
    let (_, party) = party(air, view);
    let mut near: Vec<_> = shaded
        .iter()
        .map(|(lamp, share)| (distance(lamp.at, party), *share, lamp.at))
        .filter(|(far, share, _)| *far < 650. && *share > 0.)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut found = near.into_iter().filter_map(|(_, _, at)| lamp_at(at));
    std::array::from_fn(|_| found.next().map_or(-1., |j| j as f32))
}

/// Where the eye and the party are.
fn party(air: &Frame, view: &[[f32; 4]; 5]) -> ([f32; 3], [f32; 3]) {
    let eye = xyz(view[0]);
    let to = xyz(air.sight);
    let to = if dot(to, to) > 1. {
        to
    } else {
        xyz(view[1]).map(|c| c * USUAL)
    };
    (eye, std::array::from_fn(|k| eye[k] + to[k]))
}

/// Height of the floor someone stands on.
fn floor_under(room: &Interior, p: [f32; 3]) -> f32 {
    let [lo, hi] = room.bounds;
    let cell: [usize; 2] = std::array::from_fn(|k| {
        let share = (p[k] - lo[k]) / (hi[k] - lo[k]).max(1.);
        ((share * TERRAIN as f32).max(0.) as usize).min(TERRAIN - 1)
    });
    room.terrain
        .get(cell[1] * TERRAIN + cell[0])
        .and_then(|floors| {
            let below = |f: &&i16| **f != i16::MIN && f32::from(**f) <= p[2] + 14.;
            floors.iter().find(below).map(|f| f32::from(*f))
        })
        .unwrap_or(room.palette.floor)
}

/// Extinction per unit of air that hides this share of the view on one metre.
fn thickness(share: f32) -> f32 {
    -(1. - share.clamp(0., 0.99)).ln() / METRE
}

/// Strength of a light at this moment.
fn shining(colour: [f32; 3], power: f32, flicker: Flicker, at: [f32; 3], time: f32) -> [f32; 3] {
    let level = flicker.at(time, (at[0] * 0.0137 + at[1] * 0.0813).rem_euclid(97.));
    let tint = flicker.colour(level);
    std::array::from_fn(|k| colour[k] * tint[k] * power * level)
}

/// The rows that turn a point of the world into one of the shaft. `None` for light that only grazes its opening.
fn shaft(s: &style::Shaft, share: f32, time: f32) -> Option<Shaft> {
    let [right, up] = opening(s);
    let u = right.map(|c| c * s.size[0] * 0.5);
    let v = up.map(|c| c * s.size[1] * 0.5);
    let w = s.toward.map(|c| c * s.length);
    let volume = dot(u, cross(v, w));
    if volume.abs() < 1e-3 * s.length * s.size[0] * s.size[1] {
        return None;
    }
    let row = |a: [f32; 3], b: [f32; 3]| {
        let [x, y, z] = cross(a, b).map(|c| c / volume);
        [x, y, z, -dot([x, y, z], s.at)]
    };
    Some(Shaft {
        across: row(v, w),
        up: row(w, u),
        along: row(u, v),
        light: shining(s.colour, s.power * share, s.flicker, s.at, time),
        soft: s.soft.clamp(0.02, 1.),
        way: s.toward,
        length: s.length,
        bars: s.bars,
        size: s.size,
    })
}

/// The `N` nearest of some things, each with its place among them and its share, which falls to zero before another
/// one takes over.
fn nearest<T, const N: usize>(all: &[T], far: impl Fn(&T) -> f32) -> Vec<(usize, &T, f32)> {
    let mut near: Vec<_> = all
        .iter()
        .enumerate()
        .map(|(at, thing)| (far(thing), at, thing))
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let limit = near.get(N).map_or(f32::INFINITY, |(far, ..)| *far);
    near.truncate(N);
    near.into_iter()
        .map(|(far, at, thing)| (at, thing, ((limit - far) / (4. * METRE)).clamp(0., 1.)))
        .collect()
}

/// Distance of a point to a line that starts at `at`.
fn to_line(p: [f32; 3], at: [f32; 3], way: [f32; 3], long: f32) -> f32 {
    let along = dot(std::array::from_fn(|k| p[k] - at[k]), way).clamp(0., long);
    distance(p, std::array::from_fn(|k| at[k] + way[k] * along))
}

fn xyz([x, y, z, _]: [f32; 4]) -> [f32; 3] {
    [x, y, z]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = std::array::from_fn(|k| a[k] - b[k]);
    dot(d, d).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wgpu_device::atmosphere::{DRESSED, Depth, shader};

    // Twins of the sums in air.wgsl.
    fn layer_sum(z: f32, h: f32, under: f32) -> f32 {
        if z > 0. {
            h * (1. - (-z / h).exp())
        } else if under <= 0. {
            z
        } else {
            under * ((z / under).exp() - 1.)
        }
    }
    fn layer_height(sum: f32, h: f32, under: f32) -> f32 {
        if sum > 0. {
            -h * (1. - sum / h).max(1e-6).ln()
        } else if under <= 0. {
            sum
        } else {
            under * (1. + sum / under).max(1e-6).ln()
        }
    }
    fn layer_at(z: f32, slope: f32, long: f32, [h, under]: [f32; 2], part: f32) -> f32 {
        if (slope * long).abs() < 0.02 * h {
            return part * long;
        }
        let (a, b) = (
            layer_sum(z, h, under),
            layer_sum(z + slope * long, h, under),
        );
        ((layer_height(a + (b - a) * part, h, under) - z) / slope).clamp(0., long)
    }
    fn layer_path(z: f32, slope: f32, long: f32, [h, under]: [f32; 2]) -> f32 {
        let rise = slope * long;
        if rise.abs() >= 0.02 * h {
            return (layer_sum(z + rise, h, under) - layer_sum(z, h, under)) / slope;
        }
        long * dense(z + 0.5 * rise, h, under)
    }
    /// Share of the thickest part of a layer at a height above its level.
    fn dense(z: f32, h: f32, under: f32) -> f32 {
        if z > 0. {
            (-z / h).exp()
        } else if under <= 0. {
            1.
        } else {
            (z / under).exp()
        }
    }

    /// The same path in many small steps: all of it, and where the given part of it is reached.
    fn stepped(z: f32, slope: f32, long: f32, [h, under]: [f32; 2], part: f64) -> [f32; 2] {
        const STEPS: usize = 200_000;
        let ds = long / STEPS as f32;
        let parts = |k: usize| f64::from(dense(z + slope * (k as f32 + 0.5) * ds, h, under) * ds);
        let whole: f64 = (0..STEPS).map(parts).sum();
        let mut sum = 0.;
        let there = (0..STEPS)
            .find(|k| {
                sum += parts(*k);
                sum >= part * whole
            })
            .unwrap();
        [whole as f32, there as f32 * ds]
    }

    #[test]
    fn a_layer_adds_up_to_its_steps() {
        for (z, slope, long, shape) in [
            // Mist, from above into it, along it, out of it, and level at three heights.
            (420., -0.84, 500., [70., 0.]),
            (420., -0.2, 1900., [40., 0.]),
            (5., 0.03, 900., [88., 0.]),
            (-60., 0.7, 400., [120., 0.]),
            (30., -0.4, 700., [60., 0.]),
            (10., 0., 800., [55., 0.]),
            (-20., 1e-5, 800., [55., 0.]),
            (300., 0.00001, 800., [55., 0.]),
            // A band of smoke: through it both ways, along its upper side, and level in it.
            (-180., 0.84, 600., [90., 31.5]),
            (300., -0.7, 700., [90., 31.5]),
            (-40., 0.02, 900., [60., 21.]),
            (-12., 0., 500., [60., 21.]),
        ] {
            let case = format!("{z} {slope} {long} {shape:?}");
            let path = layer_path(z, slope, long, shape);
            for part in [0.15, 0.5] {
                let at = layer_at(z, slope, long, shape, part);
                let [whole, there] = stepped(z, slope, long, shape, f64::from(part));
                assert!(
                    (path - whole).abs() < 0.012 * long,
                    "{case}: {path} {whole}"
                );
                assert!((path / whole - 1.).abs() < 0.03, "{case}: {path} {whole}");
                assert!((at - there).abs() < 0.02 * long, "{case}: {at} {there}");
            }
        }
    }

    #[test]
    fn the_glow_of_a_lamp_adds_up_to_its_steps() {
        for (h, size, from, to) in [
            (80_f32, 6_f32, -300_f32, 500_f32),
            (0., 9., -40., 25.),
            (30., 2., 10., 900.),
        ] {
            let w = h.hypot(size);
            let sum = ((to / w).atan() - (from / w).atan()) / w;
            const STEPS: usize = 100_000;
            let ds = (to - from) / STEPS as f32;
            let steps: f32 = (0..STEPS)
                .map(|k| f64::from(ds / ((from + (k as f32 + 0.5) * ds).powi(2) + w * w)))
                .sum::<f64>() as f32;
            assert!(
                (sum / steps - 1.).abs() < 0.002,
                "{h} {size}: {sum} {steps}"
            );
        }
    }

    #[test]
    fn a_shaft_turns_its_corners_into_a_cube() {
        let authored = style::Shaft {
            at: [120., -340., 210.],
            toward: [0.6, 0., -0.8],
            length: 300.,
            size: [90., 160.],
            facing: Some(90.),
            colour: [1.; 3],
            power: 2.,
            bars: [2., 1.],
            soft: 0.2,
            flicker: Flicker::Steady,
        };
        let s = shaft(&authored, 0.5, 3.).unwrap();
        assert_eq!(s.light, [1.; 3]);
        let place = |p: [f32; 3]| [s.across, s.up, s.along].map(|row| dot(xyz(row), p) + row[3]);
        // Facing east, so the opening spreads along y and z.
        for (p, want) in [
            ([120., -340., 210.], [0., 0., 0.]),
            ([120., -385., 210.], [1., 0., 0.]),
            ([120., -340., 290.], [0., 1., 0.]),
            ([300., -340., -30.], [0., 0., 1.]),
        ] {
            assert!(distance(place(p), want) < 1e-3, "{p:?} {:?}", place(p));
        }
        // Light along the opening does not come through.
        let grazing = style::Shaft {
            toward: [0., 1., 0.],
            ..authored
        };
        assert!(shaft(&grazing, 1., 0.).is_none());
    }

    #[test]
    fn a_beam_swings_and_comes_back() {
        let beam = style::Beam {
            at: [0.; 3],
            toward: [0., 0.8, -0.6],
            angle: 8.,
            length: 500.,
            colour: [1.; 3],
            power: 1.,
            sweep: [30., 8., 0.],
            flicker: Flicker::Steady,
        };
        let bearing = |time| {
            let [x, y, z] = aim(&beam, swing(&beam, time));
            assert!((z + 0.6).abs() < 1e-6 && ((x * x + y * y).sqrt() - 0.8).abs() < 1e-5);
            (-x).atan2(y).to_degrees()
        };
        assert!(bearing(0.).abs() < 0.01 && bearing(4.).abs() < 0.01);
        assert!((bearing(2.) - 30.).abs() < 0.01 && (bearing(6.) + 30.).abs() < 0.01);
    }

    #[test]
    fn far_things_fade_before_another_takes_their_place() {
        let spots = [40., 900., 300., 420.];
        let near = nearest::<_, 2>(&spots, |far| *far);
        assert_eq!(near[0], (0, &40., 1.));
        let (at, spot, share) = near[1];
        assert!(at == 2 && *spot == 300. && (share - 120. / 220.).abs() < 1e-5);
        assert!(
            nearest::<_, 9>(&spots, |far| *far)
                .iter()
                .all(|(.., share)| *share == 1.)
        );
    }

    #[test]
    fn every_opening_has_its_square_in_the_sheet() {
        let mut sheet = Sheet::new();
        let mut ends = OPEN;
        ends[2][5] = 40;
        sheet.set(3, 1, &ends);
        // Beams lie below the shafts.
        let at = (SIDE + 2) * Sheet::WIDE + 3 * SIDE + 5;
        assert_eq!(sheet.0[at], 40);
        assert_eq!(sheet.0.iter().filter(|e| **e != 255).count(), 1);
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
            .find(|(_, t)| t.name.as_deref() == Some("PlaceAir"))
            .unwrap();
        assert_eq!(layout[block].size as usize, size_of::<Block>());

        let mut check =
            valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::empty());
        let info = check.validate(&module).unwrap();
        let reads = |name: &str| -> Vec<u32> {
            let index = module
                .entry_points
                .iter()
                .position(|e| e.name == name)
                .unwrap();
            let entry = info.get_entry_point(index);
            let used = module
                .global_variables
                .iter()
                .filter(|(h, _)| !entry[*h].is_empty());
            let mut slots: Vec<_> = used.filter_map(|(_, v)| Some(v.binding?.binding)).collect();
            slots.sort_unstable();
            slots
        };
        let mut glow = [reads("glow_quad"), reads("glow")].concat();
        glow.sort_unstable();
        glow.dedup();
        assert_eq!(
            [reads("rays"), reads("settle"), reads("weather"), glow],
            [RAYS, SETTLE, WEATHER, GLOW]
        );
    }
}
