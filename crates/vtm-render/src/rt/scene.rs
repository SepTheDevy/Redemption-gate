//! Typed uploads shared by tracing, reprojection and composition.
use super::*;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Params {
    inv: [[f32; 4]; 4],
    view: [[f32; 4]; 4],
    prev: [[f32; 4]; 4],
    size: [f32; 4],
    zmap: [f32; 4],
    counts: [u32; 4],
    fog: [f32; 4],
    misc: [f32; 4],
    flags: [u32; 4],
    ranks: [[u32; 4]; 16],
}
const _: () = assert!(size_of::<Params>() == 544);

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Shadow {
    light: [f32; 3],
    caster: u32,
    dir: [f32; 3],
    fade: f32,
    center: [f32; 3],
    reach: f32,
    axis_a: [f32; 3],
    radius: f32,
    axis_c: [f32; 3],
    height: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Light {
    pos: [f32; 3],
    intensity: f32,
    colour: [f32; 3],
    mask: u32,
}
const _: () = assert!(size_of::<Light>() == 32);

fn columns(m: [[f64; 4]; 4]) -> [[f32; 4]; 4] {
    std::array::from_fn(|c| std::array::from_fn(|r| m[r][c] as f32))
}

// Same homogeneous offset as fast_vertex. This also makes mirrored hits project
// to the same sample as the surface in the current G-buffer.
fn jittered(mut m: [[f64; 4]; 4], size: (u32, u32), jitter: [f32; 2]) -> [[f64; 4]; 4] {
    let offsets = [
        2.0 * f64::from(jitter[0]) / f64::from(size.0.max(1)),
        -2.0 * f64::from(jitter[1]) / f64::from(size.1.max(1)),
    ];
    for (r, offset) in offsets.into_iter().enumerate() {
        let w = m[3];
        for (v, scale) in m[r].iter_mut().zip(w) {
            *v += scale * offset;
        }
    }
    m
}

// Progressive blue-noise ranks on a torus. Fill the largest Gaussian void,
// breaking ties with a permutation so the first few samples do not form rows.
// Pack four ranks per word to keep the uniform small.
pub(super) fn blue_noise() -> [[u32; 4]; 16] {
    let mut density = [0.0f32; 256];
    let mut ranks = [[0u32; 4]; 16];
    let kernel: [f32; 129] = std::array::from_fn(|r| (-(r as f32) / 4.5).exp());
    for rank in 0..256 {
        let i = (0..256)
            .map(|k| (k * 157 + 37) % 256)
            .min_by(|&a, &b| density[a].total_cmp(&density[b]))
            .unwrap();
        ranks[i / 16][i % 16 / 4] |= rank << (8 * (i % 4));
        density[i] = f32::INFINITY;
        for (j, d) in density.iter_mut().enumerate() {
            let dist = |a: usize, b: usize| {
                let v = a.abs_diff(b);
                v.min(16 - v)
            };
            let x = dist(i % 16, j % 16);
            let y = dist(i / 16, j / 16);
            *d += kernel[x * x + y * y];
        }
    }
    ranks
}

impl RtGpu {
    pub(super) fn upload(
        &mut self,
        queue: &wgpu::Queue,
        frame: &FrameCpu,
        scene: &SceneTarget<'_>,
        step: RayTracing,
        debug: Option<RtDebug>,
    ) {
        let (w, h) = scene.size;
        let view = jittered(frame.transform, scene.size, scene.jitter);
        let reset = frame.reset || self.prev.is_none();
        let (prev, delta) = match &self.prev {
            Some((pm, pe, j)) if !reset => (
                mat_mul(
                    pm,
                    &translation(std::array::from_fn(|k| frame.eye[k] - pe[k])),
                ),
                [j[0] - scene.jitter[0], j[1] - scene.jitter[1]],
            ),
            _ => (view, [0.; 2]),
        };
        let z = zmap(&view);
        let mut shadows = [bytemuck::Zeroable::zeroed(); MAX_SHADOWS];
        let mut lights = [bytemuck::Zeroable::zeroed(); MAX_LIGHTS];
        let ns = frame.shadows.len().min(MAX_SHADOWS);
        let nl = if step.lights() {
            frame.lights.len().min(MAX_LIGHTS)
        } else {
            0
        };
        let rel = |p: [f64; 3]| std::array::from_fn(|k| (p[k] - frame.eye[k]) as f32);
        for (out, s) in shadows.iter_mut().zip(&frame.shadows) {
            let [x, y, z] = s.dir;
            let l = x.hypot(y);
            let (a, c) = if l < 1e-6 {
                ([1., 0., 0.], [0., -z, y])
            } else {
                ([y / l, -x / l, 0.], [-x * z / l, -y * z / l, l])
            };
            *out = Shadow {
                light: rel(s.light_point),
                caster: s.thing & 0x00ff_ffff,
                dir: s.dir.map(|x| x as f32),
                fade: (s.fade / 255.) as f32,
                center: rel(s.p),
                reach: s.reach as f32,
                axis_a: a.map(|v| v as f32),
                radius: s.radius as f32,
                axis_c: c.map(|v| v as f32),
                height: 1.5 * s.height as f32,
            };
        }
        let carrier = frame.light_carrier();
        for (out, l) in lights.iter_mut().zip(frame.lights.iter().take(nl)) {
            *out = Light {
                pos: rel(l.pos),
                intensity: l.intensity as f32,
                colour: l.colour.map(|x| x as f32),
                mask: light_mask(l, carrier),
            };
        }
        let params = Params {
            inv: columns(mat_inverse(&view).unwrap_or(translation([0.; 3]))),
            view: columns(view),
            prev: columns(prev),
            size: [
                w as f32,
                h as f32,
                1. / w.max(1) as f32,
                1. / h.max(1) as f32,
            ],
            zmap: [z[0] as f32, z[1] as f32, delta[0], delta[1]],
            counts: [ns as u32, nl as u32, step.step(), self.frame_no],
            fog: [frame.fog[0], frame.fog[1], frame.fog[2], f32::from(reset)],
            misc: [
                AO_LENGTH,
                AO_STRENGTH,
                SHADOW_CONE.tan(),
                // Mirror strength is a pipeline blend constant. The fourth
                // lane is available for routing AO to the world resolve.
                f32::from(frame.defer_occlusion),
            ],
            flags: [
                debug.map_or(0, RtDebug::code),
                step.shadow_rays(),
                u32::from(self.world.as_ref().is_some_and(|w| w.any)),
                self.hits.opaque_count,
            ],
            ranks: self.ranks,
        };
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        if ns > 0 {
            queue.write_buffer(&self.shadows, 0, bytemuck::cast_slice(&shadows[..ns]));
        }
        if nl > 0 {
            queue.write_buffer(&self.lights, 0, bytemuck::cast_slice(&lights[..nl]));
        }
        self.prev = Some((view, frame.eye, scene.jitter));
    }
}
