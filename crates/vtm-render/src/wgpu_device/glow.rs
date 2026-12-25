//! What the eye adds to a picture: the glow around flames, signs and the moon, and the moment it needs to get used to
//! a dark room or a bright street. Both are read from a row of pictures, each half the size of the one before.
use super::{Targets, WgpuDevice, atmosphere::group_at, f32s_to_bytes, picture::RADIANCE};
use crate::{
    atmosphere::{Frame, Interior},
    style::mood::Mood,
};
use std::sync::Arc;
use wgpu::{BindingResource as Binding, TextureFormat, TextureUsages as Usage};

pub(super) const WGSL: &str = include_str!("../shaders/glow.wgsl");

/// What each step adds to the glow, from the rim of a flame to its shine over a good part of the picture.
const STEPS: [f32; 6] = [0.12, 0.14, 0.17, 0.19, 0.19, 0.19];
/// How far each step takes the hue of the look. A rim keeps the colour of its flame.
const TINTED: [f32; 6] = [0.2, 0.35, 0.55, 0.75, 0.9, 1.];
/// Glow of the whole row for a strength of one.
const POWER: f32 = 2.7;
/// Share of the hue that a bright flame keeps, see `flame_colour` in picture.wgsl.
const KEPT_HUE: f32 = 0.55;

/// Seconds until the eyes are used to a new place, for the most part, and to a fire that comes near.
const QUICK: f32 = 0.35;
const SLOW: f32 = 1.5;
/// Seconds over which they learn how bright a place is as a whole.
const PATIENT: f32 = 20.;
/// How long after a door the eyes may still show it, in seconds: fully, and at all.
const DOOR: [f32; 2] = [1.1, 1.9];

pub(super) struct Glow {
    first: wgpu::RenderPipeline,
    shrink: wgpu::RenderPipeline,
    grow: wgpu::RenderPipeline,
    get_used: wgpu::RenderPipeline,
    smooth: wgpu::Sampler,
    rows: wgpu::Buffer,
    chain: Option<Chain>,
    /// One pixel each: the state of the eyes in the last two frames.
    eyes: [wgpu::TextureView; 2],
    newest: usize,
    visit: Option<Visit>,
}

/// The row of pictures of one size, and what each pass reads of it.
struct Chain {
    /// The finished light it is made from, and its size.
    source: (wgpu::TextureView, (u32, u32)),
    steps: Vec<wgpu::TextureView>,
    down: Vec<wgpu::BindGroup>,
    up: Vec<wgpu::BindGroup>,
    /// One for each of the two places the state of the eyes can lie in.
    used: [wgpu::BindGroup; 2],
}

/// How long the party has been in a place.
struct Visit {
    room: Arc<Interior>,
    since: f32,
    time: f32,
}

/// The four rows of `Finish` in glow.wgsl.
type Rows = [[f32; 4]; 4];

impl Glow {
    pub fn new(dev: &wgpu::Device, module: &wgpu::ShaderModule) -> Self {
        let pipe = |frag, target: wgpu::ColorTargetState| {
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(frag),
                layout: None,
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("everywhere"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(frag),
                    compilation_options: Default::default(),
                    targets: &[Some(target)],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        // The larger picture counts by a constant, the smaller one comes on top. The fourth channel stays as it is.
        let added = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::Constant,
            operation: wgpu::BlendOperation::Add,
        };
        let eye = || {
            Targets::texture(
                dev,
                1,
                1,
                "Eyes",
                EYES,
                Usage::RENDER_ATTACHMENT | Usage::TEXTURE_BINDING,
            )
            .create_view(&Default::default())
        };
        Self {
            first: pipe("glow_first", RADIANCE.into()),
            shrink: pipe("glow_shrink", RADIANCE.into()),
            grow: pipe(
                "glow_grow",
                wgpu::ColorTargetState {
                    format: RADIANCE,
                    blend: Some(wgpu::BlendState {
                        color: added,
                        alpha: added,
                    }),
                    write_mask: wgpu::ColorWrites::COLOR,
                },
            ),
            get_used: pipe("get_used", EYES.into()),
            smooth: dev.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Glow"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            rows: dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Finish"),
                size: size_of::<Rows>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            chain: None,
            eyes: [eye(), eye()],
            newest: 0,
            visit: None,
        }
    }

    /// Works out the glow of the light in `radiance`, which has the given size, and what the eyes make of it.
    pub fn draw(
        &mut self,
        dev: &WgpuDevice,
        enc: &mut wgpu::CommandEncoder,
        (size, radiance): ((u32, u32), &wgpu::TextureView),
        air: &Frame,
        phase: f32,
    ) {
        let mood = &air.room.style.mood;
        let eyes = if air.finish.eyes {
            Some(self.wait(air))
        } else {
            self.visit = None;
            None
        };
        let rows = rows(mood, air, eyes.unwrap_or_default(), phase);
        dev.write_buf(&self.rows, 0, f32s_to_bytes(rows.as_flattened()));
        if self
            .chain
            .as_ref()
            .is_none_or(|c| c.source.0 != *radiance || c.source.1 != size)
        {
            self.chain = Some(self.chain(&dev.device, radiance, size));
        }
        let glows = rows[0][3] > 0.;
        if !glows && eyes.is_none() {
            return;
        }
        let chain = self.chain.as_ref().unwrap();
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        for (i, (to, read)) in chain.steps.iter().zip(&chain.down).enumerate() {
            let pipe = if i == 0 { &self.first } else { &self.shrink };
            pass(enc, to, clear, pipe, read, None);
        }
        if eyes.is_some() {
            // The newest state is written over the one before the last.
            self.newest = 1 - self.newest;
            let to = &self.eyes[self.newest];
            let read = &chain.used[1 - self.newest];
            pass(enc, to, clear, &self.get_used, read, None);
        }
        if glows {
            for (i, read) in chain.up.iter().enumerate().rev() {
                let share = Some(share(mood, i));
                pass(
                    enc,
                    &chain.steps[i],
                    wgpu::LoadOp::Load,
                    &self.grow,
                    read,
                    share,
                );
            }
        }
        crate::marks::mark(enc, "glow");
    }

    /// What the grade reads of it, each with its slot.
    pub fn finished(&self) -> Option<[(u32, Binding<'_>); 4]> {
        let steps = &self.chain.as_ref()?.steps;
        Some([
            (34, self.rows.as_entire_binding()),
            (36, Binding::Sampler(&self.smooth)),
            (37, Binding::TextureView(&steps[0])),
            (38, Binding::TextureView(&self.eyes[self.newest])),
        ])
    }

    pub fn rows(&self) -> Binding<'_> {
        self.rows.as_entire_binding()
    }

    fn chain(&self, dev: &wgpu::Device, radiance: &wgpu::TextureView, size: (u32, u32)) -> Chain {
        let (mut w, mut h) = size;
        let steps: Vec<_> = STEPS
            .iter()
            .map(|_| {
                (w, h) = (w.div_ceil(2), h.div_ceil(2));
                let usage = Usage::RENDER_ATTACHMENT | Usage::TEXTURE_BINDING;
                Targets::texture(dev, w, h, "Glow", RADIANCE, usage)
                    .create_view(&Default::default())
            })
            .collect();
        let source = |from| {
            [
                (35, Binding::TextureView(from)),
                (36, Binding::Sampler(&self.smooth)),
            ]
        };
        let rows = (34, self.rows.as_entire_binding());
        let first = group_at(
            dev,
            &self.first,
            source(radiance).into_iter().chain([rows.clone()]),
        );
        let (wide, last) = (&steps[..STEPS.len() - 1], &steps[STEPS.len() - 1]);
        let shrink = |from| group_at(dev, &self.shrink, source(from));
        Chain {
            source: (radiance.clone(), size),
            down: std::iter::once(first)
                .chain(wide.iter().map(shrink))
                .collect(),
            up: steps[1..]
                .iter()
                .map(|from| group_at(dev, &self.grow, source(from)))
                .collect(),
            used: std::array::from_fn(|i| {
                let former = (40, Binding::TextureView(&self.eyes[i]));
                group_at(
                    dev,
                    &self.get_used,
                    source(last).into_iter().chain([rows.clone(), former]),
                )
            }),
            steps,
        }
    }

    /// Notices a change of place and tells what this frame adds to the eyes.
    fn wait(&mut self, air: &Frame) -> [f32; 4] {
        let Some(visit) = &mut self.visit else {
            self.visit = Some(Visit {
                room: air.room.clone(),
                since: DOOR[1],
                time: air.time,
            });
            return [1., 1., 1., -1.];
        };
        let step = (air.time - visit.time).clamp(0., 0.1);
        visit.time = air.time;
        visit.since += step;
        if !Arc::ptr_eq(&visit.room, &air.room) {
            visit.room = air.room.clone();
            visit.since = 0.;
        }
        used(step, visit.since)
    }
}

/// State of the eyes, which changes by less than sixteen bits can hold.
const EYES: TextureFormat = TextureFormat::Rgba32Float;

/// How far the eyes go in one frame: shares of the way for the quick eye, the slow one and the mean of the place, and
/// how much of it a door shows, `since` seconds after it.
fn used(step: f32, since: f32) -> [f32; 4] {
    let share = |wait: f32| 1. - (-step / wait).exp();
    let door = 1. - ((since - DOOR[0]) / (DOOR[1] - DOOR[0])).clamp(0., 1.);
    let mean = if door > 0. { QUICK } else { PATIENT };
    [share(QUICK), share(SLOW), share(mean), door]
}

/// The strength of a step of the glow, red, green and blue.
fn step_light(mood: &Mood, i: usize) -> [f32; 3] {
    mood.glow_tint
        .map(|t| STEPS[i] * (1. + (t - 1.) * TINTED[i]).max(0.02))
}

/// How a step counts beside the smallest one, whose own strength comes in the grade.
fn share(mood: &Mood, i: usize) -> [f32; 3] {
    let last = step_light(mood, STEPS.len() - 1);
    let own = step_light(mood, i);
    std::array::from_fn(|c| own[c] / last[c])
}

fn rows(mood: &Mood, air: &Frame, eyes: [f32; 4], phase: f32) -> Rows {
    let finish = &air.finish;
    let [strength, start] = mood.glow;
    let strength = strength * finish.glow * POWER;
    let [r, g, b] = step_light(mood, STEPS.len() - 1).map(|v| v * strength);
    // The look says where on the screen a glow begins, the light is the square of that.
    let bound = |v: f32| (start + v).max(0.).powi(2);
    let kept = if mood.plain() {
        0.
    } else {
        KEPT_HUE * finish.colour
    };
    [
        [
            bound(-0.2),
            bound(0.2),
            kept,
            f32::from(u8::from(strength > 0.)),
        ],
        [r, g, b, mood.vignette * finish.colour],
        [finish.colour, f32::from(u8::from(finish.eyes)), phase, 0.],
        eyes,
    ]
}

fn pass(
    enc: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    pipe: &wgpu::RenderPipeline,
    bindings: &wgpu::BindGroup,
    share: Option<[f32; 3]>,
) {
    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Glow"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    pass.set_pipeline(pipe);
    pass.set_bind_group(0, bindings, &[]);
    if let Some([r, g, b]) = share.map(|c| c.map(f64::from)) {
        pass.set_blend_constant(wgpu::Color { r, g, b, a: 1. });
    }
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eyes_are_used_to_a_place_after_a_moment() {
        let (mut quick, mut since) = (0., 0.);
        for _ in 0..90 {
            since += 1. / 75.;
            quick += (1. - quick) * used(1. / 75., since)[0];
        }
        assert!(quick > 0.95, "{quick}");
        assert_eq!(used(1. / 75., 0.)[3], 1.);
        assert_eq!(used(1. / 75., 10.)[3], 0.);
        assert_eq!(used(0., 10.)[..3], [0.; 3]);
    }

    #[test]
    fn a_rim_keeps_more_of_its_colour_than_a_wide_shine() {
        let mood = Mood {
            glow: [0.5, 0.6],
            glow_tint: [1., 0.8, 0.5],
            ..Mood::default()
        };
        let blue = |i| step_light(&mood, i)[2] / step_light(&mood, i)[0];
        assert!(blue(0) > 0.85 && blue(5) < 0.55);
        let whole: f32 = STEPS.iter().sum();
        assert!((whole - 1.).abs() < 1e-4);
        let last = step_light(&mood, STEPS.len() - 1);
        for i in 0..STEPS.len() {
            let own = step_light(&mood, i);
            for (c, (part, wide)) in share(&mood, i).into_iter().zip(last).enumerate() {
                assert!((part * wide - own[c]).abs() < 1e-5);
            }
        }
    }
}
