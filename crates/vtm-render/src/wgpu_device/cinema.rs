//! The lens and the film of a conversation: what is out of focus is blurred in the light of the scene, before its
//! glow and its colours are worked out. Grain and slightly darker corners come last, on the finished image.
use super::{
    TARGET_FORMAT, Targets, WgpuDevice,
    atmosphere::group_at,
    f32s_to_bytes,
    picture::{RADIANCE, Stage},
};
use crate::atmosphere::{Focus, Frame};
use wgpu::{BindingResource as Binding, TextureFormat, TextureUsages as Usage};

pub(super) const WGSL: &str = include_str!("../shaders/cinema.wgsl");

/// Blur of a point far behind a close face, and the largest one there is, as shares of the height of the picture.
const BLUR: f32 = 0.0105;
const LARGEST: f32 = 0.015;
/// Half the depth of a head with both its shoulders, in world units, and what each unit of distance adds to it.
const SHARP: f32 = 26.;
const DEEPER: f32 = 0.04;
/// Rows of the blurred picture at most. More would cost much and show nothing.
const ROWS: u32 = 720;
/// Samples per side of a tile, as in cinema.wgsl.
const TILE: u32 = 8;
const REACH: TextureFormat = TextureFormat::R16Float;
const WIDEST: TextureFormat = TextureFormat::Rg16Float;

pub(super) struct Cinema {
    split: wgpu::RenderPipeline,
    tiles: wgpu::RenderPipeline,
    spread: wgpu::RenderPipeline,
    gather: wgpu::RenderPipeline,
    fill: wgpu::RenderPipeline,
    join: wgpu::RenderPipeline,
    film: wgpu::RenderPipeline,
    smooth: wgpu::Sampler,
    rows: wgpu::Buffer,
    images: Option<Images>,
    /// Whether the frame that is being drawn is filmed, and whether it has a blur.
    filmed: bool,
    blurred: bool,
}

struct Images {
    size: (u32, u32),
    light: wgpu::TextureView,
    reach: wgpu::TextureView,
    tiles: [wgpu::TextureView; 2],
    /// Behind, in front and the light in front that glows by itself, before the gaps are filled and after it.
    blurred: [[wgpu::TextureView; 3]; 2],
    joined: wgpu::TextureView,
}

/// The four rows of `Cinema` in cinema.wgsl.
type Rows = [[f32; 4]; 4];

impl Cinema {
    pub fn new(dev: &wgpu::Device, module: &wgpu::ShaderModule) -> Self {
        let pipe = |vert, frag, targets: &[wgpu::ColorTargetState]| {
            let targets: Vec<_> = targets.iter().cloned().map(Some).collect();
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(frag),
                layout: None,
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vert),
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
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let small = |frag, targets: &[TextureFormat]| {
            let targets: Vec<_> = targets.iter().map(|f| (*f).into()).collect();
            pipe("everywhere", frag, &targets)
        };
        // The image is multiplied with a value around one: the constant and what the pass adds to it.
        let times = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Dst,
            dst_factor: wgpu::BlendFactor::Constant,
            operation: wgpu::BlendOperation::Add,
        };
        let film = wgpu::ColorTargetState {
            format: TARGET_FORMAT,
            blend: Some(wgpu::BlendState {
                color: times,
                alpha: times,
            }),
            write_mask: wgpu::ColorWrites::COLOR,
        };
        Self {
            split: small("lens_split", &[RADIANCE, REACH]),
            tiles: small("lens_tiles", &[WIDEST]),
            spread: small("lens_spread", &[WIDEST]),
            gather: small("lens_gather", &[RADIANCE, RADIANCE, REACH]),
            fill: small("lens_fill", &[RADIANCE, RADIANCE, REACH]),
            join: pipe("screen", "lens_join", &[RADIANCE.into()]),
            film: pipe("everywhere", "lens_film", &[film]),
            smooth: dev.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Lens"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            rows: dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Lens"),
                size: size_of::<Rows>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            images: None,
            filmed: false,
            blurred: false,
        }
    }

    /// Sees the light in `radiance` through the lens of a filmed take. Without one it does nothing.
    pub fn draw(
        &mut self,
        dev: &WgpuDevice,
        enc: &mut wgpu::CommandEncoder,
        stage: &Stage<'_>,
        (params, radiance): (&wgpu::Buffer, &wgpu::TextureView),
        air: &Frame,
    ) {
        let focus = air.focus.filter(|_| air.quality > 0);
        self.filmed = focus.is_some_and(|f| f.softness > 0.);
        self.blurred = false;
        let Some(focus) = focus else {
            self.images = None;
            return;
        };
        if !self.filmed {
            return;
        }
        let side = side(stage.size.1);
        let rows = rows(focus, stage.scissor, side, (dev.height, air.finish.gentle));
        dev.write_buf(&self.rows, 0, f32s_to_bytes(rows.as_flattened()));
        // Less than a third of a pixel shows nowhere.
        if rows[0][2] < 0.33 {
            return;
        }
        self.blurred = true;
        let gpu = &dev.device;
        if self.images.as_ref().is_none_or(|i| i.size != stage.size) {
            self.images = Some(Images::new(gpu, stage.size, side));
        }
        let images = self.images.as_ref().unwrap();
        let view = Binding::TextureView;
        let rows = (60, self.rows.as_entire_binding());
        let scene = [
            (0, params.as_entire_binding()),
            (1, view(stage.depth)),
            rows.clone(),
            (61, view(radiance)),
        ];
        let smooth = (62, Binding::Sampler(&self.smooth));
        let reach = (64, view(&images.reach));
        let [first, last] = &images.blurred;
        let passes: [(&wgpu::RenderPipeline, Vec<&wgpu::TextureView>, Vec<_>); 6] = [
            (
                &self.split,
                vec![&images.light, &images.reach],
                scene.to_vec(),
            ),
            (&self.tiles, vec![&images.tiles[0]], vec![reach.clone()]),
            (
                &self.spread,
                vec![&images.tiles[1]],
                vec![rows.clone(), (65, view(&images.tiles[0]))],
            ),
            (
                &self.gather,
                first.iter().collect(),
                vec![
                    rows,
                    smooth.clone(),
                    (63, view(&images.light)),
                    reach,
                    (65, view(&images.tiles[1])),
                ],
            ),
            (
                &self.fill,
                last.iter().collect(),
                (66..)
                    .zip(first.iter().map(view))
                    .chain([smooth.clone()])
                    .collect(),
            ),
            (
                &self.join,
                vec![&images.joined],
                scene
                    .into_iter()
                    .chain((66..).zip(last.iter().map(view)))
                    .chain([smooth])
                    .collect(),
            ),
        ];
        for (pipe, targets, inputs) in passes {
            cover(enc, &targets, None, pipe, &group_at(gpu, pipe, inputs));
        }
        crate::marks::mark(enc, "lens");
    }

    /// The light behind the lens, if the last call of [`Self::draw`] had anything to blur.
    pub fn seen(&self) -> Option<&wgpu::TextureView> {
        let images = self.images.as_ref().filter(|_| self.blurred)?;
        Some(&images.joined)
    }

    /// Lays grain and darker corners over the finished image of a filmed take. `screen` describes this image.
    pub fn film(
        &self,
        dev: &WgpuDevice,
        enc: &mut wgpu::CommandEncoder,
        screen: &wgpu::Buffer,
        part: [u32; 4],
    ) {
        if !self.filmed {
            return;
        }
        let bindings = group_at(
            &dev.device,
            &self.film,
            [
                (0, screen.as_entire_binding()),
                (60, self.rows.as_entire_binding()),
            ],
        );
        cover(enc, &[&dev.target_view], Some(part), &self.film, &bindings);
        crate::marks::mark(enc, "film");
    }
}

impl Images {
    fn new(dev: &wgpu::Device, size: (u32, u32), side: u32) -> Self {
        let small = (size.0.div_ceil(side), size.1.div_ceil(side));
        let tiles = (small.0.div_ceil(TILE), small.1.div_ceil(TILE));
        let image = |(w, h), format| {
            let usage = Usage::RENDER_ATTACHMENT | Usage::TEXTURE_BINDING;
            Targets::texture(dev, w, h, "Lens", format, usage).create_view(&Default::default())
        };
        let blurred = || [RADIANCE, RADIANCE, REACH].map(|format| image(small, format));
        Self {
            size,
            light: image(small, RADIANCE),
            reach: image(small, REACH),
            tiles: [image(tiles, WIDEST), image(tiles, WIDEST)],
            blurred: [blurred(), blurred()],
            joined: image(size, RADIANCE),
        }
    }
}

/// Pixels per side of one sample of the blurred picture.
fn side(rows: u32) -> u32 {
    rows.div_ceil(ROWS).clamp(1, 4)
}

/// For the world in the part `[x, y, w, h]` of its raster and a finished image of `height` rows.
fn rows(focus: Focus, part: [u32; 4], side: u32, (height, gentle): (u32, bool)) -> Rows {
    let [x, y, w, h] = part.map(|v| v as f32);
    let distance = focus.distance.max(1.);
    let largest = LARGEST * h;
    let tiles = (largest / (side * TILE) as f32).ceil() + 1.;
    [
        [
            distance,
            SHARP + DEEPER * distance,
            BLUR * focus.softness.min(1.5) * h,
            largest,
        ],
        [x, y, x + w - 1., y + h - 1.],
        [side as f32, tiles, 0., 0.],
        [
            // A track that eases into its focus also eases into its film.
            (focus.softness * 20.).min(1.),
            if gentle { 8. } else { 20. },
            if gentle { 0.03 } else { 0.05 },
            (height as f32 / 1080.).max(0.8) * 1.4,
        ],
    ]
}

/// One pass over all of these targets, or over the part `[x, y, w, h]` of them.
fn cover(
    enc: &mut wgpu::CommandEncoder,
    targets: &[&wgpu::TextureView],
    part: Option<[u32; 4]>,
    pipe: &wgpu::RenderPipeline,
    bindings: &wgpu::BindGroup,
) {
    let load = match part {
        Some(_) => wgpu::LoadOp::Load,
        None => wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
    };
    let targets: Vec<_> = targets
        .iter()
        .map(|view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })
        })
        .collect();
    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Lens"),
        color_attachments: &targets,
        ..Default::default()
    });
    if let Some([x, y, w, h]) = part {
        pass.set_scissor_rect(x, y, w, h);
        let c = 0.75;
        pass.set_blend_constant(wgpu::Color {
            r: c,
            g: c,
            b: c,
            a: 1.,
        });
    }
    pass.set_pipeline(pipe);
    pass.set_bind_group(0, bindings, &[]);
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atmosphere::Interior;
    use crate::device::{Argb, ClearFlags, RenderDevice};
    use crate::world3d::{
        fog::SceneFog,
        projection::{CameraFrame, CameraRect, Lens},
        scene::WorldView,
    };
    use std::sync::Arc;

    /// The numbers of a shot in a picture of 1920 by 1080.
    fn shot(distance: f32, softness: f32) -> Rows {
        let focus = Focus { distance, softness };
        rows(focus, [0, 0, 1920, 1080], 2, (1080, false))
    }

    /// Share of the picture's height over which a point at distance `z` spreads, as `blur_of` in cinema.wgsl finds it.
    fn blur(rows: &Rows, z: f32) -> f32 {
        let [distance, zone, far, largest] = rows[0];
        let out = ((z - distance).abs() - zone).max(0.);
        (far * out * out / ((out + 22.) * z)).min(largest) / 1080.
    }

    #[test]
    fn longer_shots_blur_less() {
        // Close, medium, two people, a wide view, each with a wall five metres behind the face.
        let walls = [(90., 1.), (140., 0.72), (230., 0.34), (420., 0.12)]
            .map(|(distance, softness)| 100. * blur(&shot(distance, softness), distance + 275.));
        assert!(walls.windows(2).all(|w| w[0] > w[1]), "{walls:?}");
        assert!(
            (0.5..1.05).contains(&walls[0]) && walls[3] < 0.05,
            "{walls:?}"
        );
        // A shoulder right before the lens stays within the largest blur.
        let shoulder = blur(&shot(170., 0.85), 45.);
        assert!((0.008..=LARGEST).contains(&shoulder), "{shoulder}");
    }

    #[test]
    fn a_head_and_its_shoulders_stay_sharp() {
        for distance in [60., 90., 170., 400.] {
            let shot = shot(distance, 1.15);
            for off in [-26., -10., 0., 15., 26.] {
                assert_eq!(blur(&shot, distance + off), 0.);
            }
        }
    }

    #[test]
    fn every_size_has_enough_samples_and_tiles() {
        let sides = [240, 720, 721, 1080, 1441, 2160, 4320].map(side);
        assert_eq!(sides, [1, 1, 2, 2, 3, 3, 4]);
        for h in [75, 240, 720, 1080, 1440, 2160, 4320] {
            let focus = Focus {
                distance: 90.,
                softness: 1.15,
            };
            let side = side(h);
            let rows = rows(focus, [0, 0, 2 * h, h], side, (h, false));
            // The widest blur never comes from a tile that `lens_spread` does not look at.
            assert!(rows[2][1] * (side * TILE) as f32 >= rows[0][3]);
        }
    }

    const LENS: Lens = Lens {
        fov_deg: 40.,
        near: 10.,
        far: 4000.,
    };

    fn world((w, h): (u32, u32)) -> WorldView {
        WorldView {
            rect: CameraRect::from_size(0, 0, w, h),
            lens: LENS,
            camera: CameraFrame {
                pos: [0.; 3],
                forward: [0., 1., 0.],
                right: [1., 0., 0.],
                up: [0., 0., 1.],
            },
            fog: SceneFog {
                mode: 0,
                near: 0.,
                far: 4000.,
                colour: [0; 3],
            },
            sky: None,
        }
    }

    fn filmed(focus: Option<Focus>, quality: usize) -> Frame {
        Frame {
            room: Arc::new(Interior::default()),
            actors: vec![],
            contacts: vec![],
            moving_flame: None,
            sight: [0.; 4],
            horizon: [4096.; 256],
            calm: 0.,
            carried: [None; 4],
            event_light: None,
            moving: Vec::new(),
            veils: Vec::new(),
            time: 1.,
            bearing: 0.,
            elevation: 45.,
            intensity: 0.,
            softness: 1.,
            density: 0.,
            shafts: 0.,
            low_mist: 0.,
            fire: 0.,
            exposure: 1.,
            turned: [1.; 3],
            air_turned: [1.; 3],
            occlusion: 0.,
            cloud_cover: 0.,
            wetness: 0.,
            warmth: 1.,
            night: false,
            dust: false,
            quality,
            finish: Default::default(),
            weather: Default::default(),
            focus,
        }
    }

    /// Boxes `[x0, y0, x1, y1]` of one grey at one distance, the later ones on top. The first one fills the picture.
    type Things<'a> = &'a [([i32; 4], u8, f32)];

    /// The green of every pixel of the finished image.
    fn picture(size: (u32, u32), things: Things<'_>, air: &Frame) -> Vec<Vec<i32>> {
        let mut device = WgpuDevice::new_offscreen(size.0, size.1, Default::default()).unwrap();
        for (i, (rect, grey, distance)) in things.iter().enumerate() {
            let everything = ClearFlags {
                target: true,
                zbuffer: true,
                stencil: false,
            };
            let depth = LENS.q() as f32 * (1. - LENS.near / distance);
            let rect = [*rect];
            let rects = (i > 0).then_some(&rect[..]);
            device.clear(
                rects,
                everything,
                Argb::new(255, *grey, *grey, *grey),
                depth,
                0,
            );
        }
        device.draw_air(air, &world(size));
        let image = device.read_back_buffer().unwrap();
        image
            .rgb
            .chunks(3 * image.width as usize)
            .map(|row| row.chunks(3).map(|p| i32::from(p[1])).collect())
            .collect()
    }

    /// The same things without any blur and through the lens. Both carry the same grain.
    fn compare(size: (u32, u32), things: Things<'_>, distance: f32) -> [Vec<Vec<i32>>; 2] {
        [0.05, 1.15].map(|softness| {
            let focus = Some(Focus { distance, softness });
            picture(size, things, &filmed(focus, 2))
        })
    }
    const SIZE: (u32, u32) = (1280, 720);

    #[test]
    #[ignore = "Requires a graphics adapter"]
    fn a_sharp_figure_leaves_no_halo_on_the_wall() {
        let things: Things<'_> = &[
            ([0; 4], 40, 700.),
            // A seam in the wall shows that there is a blur at all.
            ([0, 0, 200, 720], 90, 700.),
            ([500, 0, 800, 720], 230, 90.),
        ];
        let [plain, soft] = compare(SIZE, things, 90.);
        let (plain, soft) = (&plain[360], &soft[360]);
        for x in 502..798 {
            assert_eq!(plain[x], soft[x], "the figure changed at {x}");
        }
        for x in (300..498).chain(802..1200) {
            let off = (plain[x] - soft[x]).abs();
            assert!(off <= 2, "{off} of the figure on the wall at {x}");
        }
        let seam = (180..220).filter(|&x| (plain[x] - soft[x]).abs() > 4);
        assert!(seam.count() > 6, "{:?}", &soft[180..220]);
    }

    #[test]
    #[ignore = "Requires a graphics adapter"]
    fn a_shoulder_before_the_focus_has_no_sharp_edge() {
        let things: Things<'_> = &[([0; 4], 60, 170.), ([0, 0, 400, 720], 200, 45.)];
        let [plain, soft] = compare(SIZE, things, 170.);
        let (plain, soft) = (&plain[360], &soft[360]);
        let whole = plain[300] - plain[500];
        let steps = soft[370..430].windows(2).map(|p| p[0] - p[1]);
        let widest = steps.clone().max().unwrap();
        assert!(
            widest * 4 < whole,
            "a step of {widest} in {whole}: {:?}",
            &soft[380..420]
        );
        assert!(steps.min().unwrap() >= -4, "{:?}", &soft[380..420]);
        for x in (200..375).chain(425..700) {
            assert!(
                (plain[x] - soft[x]).abs() <= 3,
                "{x}: {} {}",
                plain[x],
                soft[x]
            );
        }
        // It fades to both sides of where it was.
        let half = (plain[300] + plain[500]) / 2;
        let middle = (370..430).find(|&x| soft[x] < half).unwrap();
        assert!((395..=406).contains(&middle), "{middle}");
    }

    #[test]
    #[ignore = "Requires a graphics adapter"]
    fn nothing_shines_through_what_is_little_out_of_focus() {
        // The edge of a dark table before the focus, a bright wall behind it and a post right before the lens. The
        // wide blur of the post is looked for as far as the wall.
        let things: Things<'_> = &[
            ([0; 4], 250, 700.),
            ([0, 0, 230, 720], 40, 110.),
            ([0, 0, 200, 720], 60, 20.),
        ];
        let [plain, soft] = compare(SIZE, things, 170.);
        let (plain, soft) = (&plain[360], &soft[360]);
        for x in 213..227 {
            let off = (plain[x] - soft[x]).abs();
            assert!(off <= 3, "{off} at {x}: {} {}", plain[x], soft[x]);
        }
    }

    #[test]
    #[ignore = "Requires a graphics adapter"]
    fn a_light_far_away_becomes_a_disc() {
        let things: Things<'_> = &[([0; 4], 20, 900.), ([638, 358, 642, 362], 255, 900.)];
        let [plain, soft] = compare(SIZE, things, 90.);
        let around = |image: &[Vec<i32>], r: f32| -> i32 {
            let ring = (0..32).map(|i| {
                let (sin, cos) = (i as f32 * std::f32::consts::TAU / 32.).sin_cos();
                image[(360. + r * sin) as usize][(640. + r * cos) as usize]
            });
            ring.sum::<i32>() / 32
        };
        let profile: Vec<_> = (0..16).map(|r| around(&soft, r as f32)).collect();
        let still = around(&plain, 14.);
        assert!(profile[5] > still + 10, "no disc: {profile:?} over {still}");
        assert!(profile[0] < plain[360][640], "{profile:?}");
        assert!((profile[14] - still).abs() <= 4, "{profile:?} over {still}");
    }

    #[test]
    #[ignore = "Requires a graphics adapter"]
    fn without_a_take_nothing_changes() {
        let things: Things<'_> = &[([0; 4], 60, 900.), ([30, 20, 70, 60], 200, 90.)];
        let focus = Some(Focus {
            distance: 90.,
            softness: 1.,
        });
        for size in [(127, 75), (193, 129), (641, 361)] {
            let plain = picture(size, things, &filmed(None, 0));
            assert!(plain == picture(size, things, &filmed(focus, 0)));
            let plain = picture(size, things, &filmed(None, 2));
            assert!(plain != picture(size, things, &filmed(focus, 2)));
        }
    }

    /// Prints the time of the lens and the film on this card in a close view with a figure and a shoulder.
    #[test]
    #[ignore = "Requires a graphics adapter"]
    fn the_time_of_the_lens() {
        use crate::marks;
        use std::sync::atomic::Ordering;
        for size in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
            let (w, h) = (size.0 as i32, size.1 as i32);
            let mut device = WgpuDevice::new_offscreen(size.0, size.1, Default::default()).unwrap();
            marks::open(&device.device, &device.queue);
            let focus = Some(Focus {
                distance: 90.,
                softness: 1.15,
            });
            let air = filmed(focus, 3);
            for frame in 0..80 {
                marks::FRAME.store(frame, Ordering::Relaxed);
                marks::ON.store(frame >= 20, Ordering::Relaxed);
                let boxes = [
                    ([0, 0, w, h], 60, 900.),
                    ([w / 3, h / 4, w * 2 / 3, h], 200, 90.),
                    ([0, h / 3, w / 4, h], 90, 30.),
                ];
                for (rect, grey, distance) in boxes {
                    let everything = ClearFlags {
                        target: true,
                        zbuffer: true,
                        stencil: false,
                    };
                    let depth = LENS.q() as f32 * (1. - LENS.near / distance);
                    device.clear(
                        Some(&[rect]),
                        everything,
                        Argb::new(255, grey, grey, grey),
                        depth,
                        0,
                    );
                }
                device.draw_air(&air, &world(size));
                marks::wait();
            }
            print!("{w}x{h}: ");
            marks::report();
        }
    }
}
