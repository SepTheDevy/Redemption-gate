//! The light passes for places with a look of their own: the painted light in the tint of the
//! look, every lamp with the shadows of walls and people, light that walls throw on, and wet
//! ground. The sums are in `relight.wgsl`.
use wgpu::BindingResource as Binding;

use super::{
    SurfaceViews, air::Air, atmosphere::group_at, bounce::Bounced, lamps::Lamps, shadows::Shadows,
    weather::Weather, windows::Windows,
};
use crate::world3d::scene::WorldView;
use crate::{atmosphere::Frame, magic};

pub(super) struct Relight {
    lamps: Lamps,
    bounced: Bounced,
    windows: Windows,
    veils: wgpu::Buffer,
    pub shadows: Shadows,
    pub weather: Weather,
    pub pipes: Pipes,
}

/// The passes that ask how far a lamp shines.
pub(super) struct Pipes {
    pub lamp_contacts: Option<wgpu::RenderPipeline>,
    pub light: wgpu::RenderPipeline,
    pub dust: wgpu::RenderPipeline,
}

impl Relight {
    pub fn new(
        dev: &wgpu::Device,
        queue: &wgpu::Queue,
        module: &wgpu::ShaderModule,
        pipes: Pipes,
    ) -> Self {
        let veils = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Veils of magic"),
            size: magic::BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            veils,
            lamps: Lamps::new(dev, queue),
            bounced: Bounced::new(dev, queue),
            windows: Windows::new(dev),
            shadows: Shadows::new(dev, module),
            weather: Weather::new(dev, queue, module),
            pipes,
        }
    }

    /// Brings lamps, bounced light, shadows and look up to this frame. Returns colour and
    /// density of the even air of the look.
    pub fn update(
        &mut self,
        dev: &wgpu::Device,
        queue: &wgpu::Queue,
        air: &Frame,
        view: &WorldView,
    ) -> [f32; 4] {
        let veils = magic::pack(&air.veils);
        queue.write_buffer(&self.veils, 0, bytemuck::cast_slice(&veils));
        let thrown = self.bounced.update(dev, queue, air);
        self.weather.update(dev, queue, air);
        self.windows.enter(dev, &air.room);
        let table = self.lamps.enter(dev, queue, air);
        // The camera counts from the hero while the walls before him are cut away.
        let lens = view.camera.pos.map(|c| c as f32);
        let hero = std::array::from_fn(|k| lens[k] + air.sight[k]);
        self.shadows.plan(dev, queue, air, table, [lens, hero]);
        self.lamps
            .update(queue, air, &thrown, |lamp| self.shadows.slot(lamp))
    }

    /// Lamps, look and bounced light, each with its slot. The air reads them too.
    pub fn own(&self) -> [(u32, Binding<'_>); 8] {
        [
            (13, self.lamps.list.as_entire_binding()),
            (14, Binding::TextureView(&self.lamps.cells)),
            (15, self.lamps.manner.as_entire_binding()),
            (18, Binding::TextureView(&self.bounced.lamps)),
            (19, self.bounced.list.as_entire_binding()),
            (20, Binding::TextureView(&self.bounced.index)),
            (21, Binding::TextureView(&self.bounced.sight)),
            (22, Binding::Sampler(&self.bounced.smooth)),
        ]
    }

    /// Number of the lamp at a place in the list of the shader, and how long that list is.
    pub fn lamp_at(&self, air: &Frame, at: [f32; 3]) -> Option<usize> {
        self.lamps.find(&air.moving, at)
    }
    pub fn lamp_count(&self, air: &Frame) -> u32 {
        self.lamps.count(&air.moving)
    }

    /// The local light and contact pass reads depth, water heights, normals and lamp shadows.
    pub fn lamp_bindings(
        &self,
        dev: &wgpu::Device,
        pipe: &wgpu::RenderPipeline,
        inputs: &[Binding<'_>],
        surfaces: &SurfaceViews,
    ) -> wgpu::BindGroup {
        let surface = [
            (0, inputs[0].clone()),
            (1, inputs[1].clone()),
            (6, inputs[6].clone()),
            (16, Binding::TextureView(&surfaces.normal)),
        ];
        let lamps = self
            .own()
            .into_iter()
            .filter(|(k, _)| matches!(k, 13 | 14 | 18));
        group_at(
            dev,
            pipe,
            surface
                .into_iter()
                .chain(lamps)
                .chain(self.shadows.bindings()),
        )
    }

    /// `inputs` are those of the other passes. The old lamp shadows and the heights under the
    /// mist are not among what this one reads. `surfaces` have one texel for each pixel of the
    /// light pass, and `mist` has the shafts and beams that fall on them.
    pub fn bindings(
        &self,
        dev: &wgpu::Device,
        inputs: &[Binding<'_>],
        surfaces: &SurfaceViews,
        mist: &Air,
    ) -> wgpu::BindGroup {
        let shared = (0..)
            .zip(inputs.iter().cloned())
            .filter(|(slot, _)| !matches!(slot, 4 | 5));
        let seen = [
            (16, Binding::TextureView(&surfaces.normal)),
            (17, Binding::TextureView(&surfaces.albedo)),
            (26, mist.block.as_entire_binding()),
            (29, Binding::TextureView(&mist.ends)),
            (42, Binding::TextureView(&self.bounced.edges)),
            (56, self.weather.block.as_entire_binding()),
            (57, self.weather.roofs.as_entire_binding()),
            (52, self.veils.as_entire_binding()),
        ];
        let own = self.own().into_iter().chain(seen).chain(self.windows.own());
        let moving = self.shadows.bindings();
        // With local lighting in the contact image the final pass only needs the sun,
        // fog, surfaces, colour grading, foot shadows and spells.
        let bindings = shared.chain(own).chain(moving).filter(|(slot, _)| {
            self.pipes.lamp_contacts.is_none()
                || matches!(slot, 0..=3 | 6..=9 | 11 | 15..=17 | 22 | 26 | 29 | 44 | 52)
        });
        group_at(dev, &self.pipes.light, bindings)
    }

    /// The same for dust, which asks only for the lamps.
    pub fn bindings_in_air(
        &self,
        dev: &wgpu::Device,
        pipe: &wgpu::RenderPipeline,
        inputs: &[Binding<'_>],
    ) -> wgpu::BindGroup {
        let shared = (0..)
            .zip(inputs.iter().cloned())
            .filter(|(slot, _)| *slot != 4);
        group_at(dev, pipe, shared.chain(self.open()))
    }

    /// What the light at a point in the air is made of, for whatever falls there: the camera, the
    /// depth, sun or moon, the lamps and all their shadows, and the shafts and beams of `mist`.
    pub fn around<'a>(
        &'a self,
        inputs: &[Binding<'a>],
        mist: &'a Air,
    ) -> impl Iterator<Item = (u32, Binding<'a>)> {
        let shared: Vec<_> = (0..).zip(inputs.iter().take(4).cloned()).collect();
        let shafts = [
            (22, Binding::Sampler(&self.bounced.smooth)),
            (26, mist.block.as_entire_binding()),
            (29, Binding::TextureView(&mist.ends)),
        ];
        shared
            .into_iter()
            .chain(self.own().into_iter().take(4))
            .chain(shafts)
            .chain(self.shadows.bindings())
    }

    /// What `lamp_open_air` in movers.wgsl reads.
    fn open(&self) -> impl Iterator<Item = (u32, Binding<'_>)> {
        [
            (13, self.lamps.list.as_entire_binding()),
            (18, Binding::TextureView(&self.bounced.lamps)),
        ]
        .into_iter()
        .chain(self.shadows.bindings())
    }
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn materials_in_front_and_back_light() {
    use crate::surface::SurfaceKind::*;
    let device = super::WgpuDevice::new_offscreen(32, 32, Default::default()).unwrap();
    let shader = format!(
        "{}{}
        fn answer(p:vec4f)->vec4f {{
            let kind=u32(p.x);
            let traits=surface_traits(kind);
            let n=vec3f(0.,0.,1.);
            let through=transmission(kind,traits.w,p.y);
            let grain=surface_grain(traits,true,p.w);
            if traits.y>0. {{return vec4f(metal_colour(kind,vec3f(p.y)),grain);}}
            return vec4f(scattered(n,n,n*p.z,through),grain);
        }}",
        crate::surface::wgsl(),
        include_str!("../shaders/materials.wgsl"),
    );
    let mut points = Vec::new();
    for kind in [
        Skin, Flesh, Wax, Paper, Foliage, Cloth, Leather, Stone, Glass, Gold, Steel,
    ] {
        let k = kind as u8 as f32;
        points.extend([[k, 0.8, 1., 0.], [k, 0.8, -1., 1.], [k, 0.1, -1., 0.]]);
    }
    let samples = super::ask::ask(&device, &shader, &points, &[]);
    assert!(samples.iter().flatten().all(|v| v.is_finite()));
    for (i, chunk) in samples.chunks_exact(3).enumerate() {
        let [front, back, dark] = chunk else {
            unreachable!()
        };
        // Painted parts of a figure stay matte, even on an armour texture.
        assert!(front[3] > 0.9);
        if i < 9 {
            assert_eq!(front[..3], [0.; 3]);
            if i < 6 {
                assert!(back[0] > dark[0] && dark[0] > 0.);
            } else {
                assert_eq!(back[..3], [0.; 3]);
            }
        } else {
            assert!(back[3] < 0.5);
        }
    }
    let skin = samples[1];
    let gold = samples[27];
    let steel = samples[30];
    assert!(skin[0] > 2. * skin[1]);
    assert!(gold[0] > gold[1] && gold[1] > 2. * gold[2]);
    assert!(steel[2] >= steel[0] && steel[2] < 1.);
}
