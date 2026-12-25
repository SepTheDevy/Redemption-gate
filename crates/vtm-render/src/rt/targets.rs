//! Textures owned by an active quality step.

use super::*;

/// A texture and its view.
#[derive(Clone)]
pub(super) struct Tv {
    pub(super) v: wgpu::TextureView,
}

/// The G-buffer of one frame.
pub struct GBuffer {
    pub(super) normal: Tv,
    pub(super) depth: Tv,
    pub(super) albedo: Tv,
    pub(super) id: Tv,
}

impl GBuffer {
    /// The views in the order of the pass's attachments (`fast::RT_GBUFFER_FORMATS`).
    pub fn views(&self) -> [&wgpu::TextureView; 4] {
        [&self.normal.v, &self.depth.v, &self.albedo.v, &self.id.v]
    }
}

pub(super) struct Targets {
    pub(super) size: (u32, u32),
    /// The current frame's G-buffer and the previous one's (swapped each frame).
    pub(super) gb: [GBuffer; 2],
    pub(super) step: RayTracing,
    pub(super) raw_r: Tv,
    /// The temporal pass's output of the current frame and the previous one's (its history).
    pub(super) hist: [[Tv; 2]; 2],
    /// The denoiser's result and the traced terms.
    pub(super) tmp: [[Tv; 2]; 2],
    /// What the denoiser compares, packed, for every pixel and for every cell of its grid.
    pub(super) guide: Tv,
    pub(super) cell_guide: Tv,
}

fn tex(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> Tv {
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size.0.max(1),
            height: size.1.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let v = t.create_view(&Default::default());
    Tv { v }
}

impl Targets {
    pub(super) fn new(device: &wgpu::Device, size: (u32, u32), step: RayTracing) -> Targets {
        let albedo = tex(
            device,
            "rt albedo",
            size,
            RT_ALBEDO_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let gbuf = |k: usize| {
            let a = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            GBuffer {
                normal: tex(device, &format!("rt normal {k}"), size, RT_NORMAL_FORMAT, a),
                depth: tex(device, &format!("rt depth {k}"), size, RT_DEPTH_FORMAT, a),
                albedo: albedo.clone(),
                id: tex(device, &format!("rt id {k}"), size, RT_ID_FORMAT, a),
            }
        };
        let written = |label: &str, size, format| {
            tex(
                device,
                label,
                size,
                format,
                wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            )
        };
        // A disabled output has a unique 1x1 binding and is never accessed by the shader.
        let term = |label: &str, format, active| {
            written(label, if active { size } else { (1, 1) }, format)
        };
        let pair = |label| {
            [
                term(label, FACTOR_FORMAT, true),
                term(label, TERM_FORMAT, step.lights()),
            ]
        };
        Targets {
            step,
            size,
            gb: [gbuf(0), gbuf(1)],
            raw_r: term("rt reflection", TERM_FORMAT, step.reflections()),
            hist: [pair("rt history 0"), pair("rt history 1")],
            // Trace writes tmp[1]. After temporal consumes it the denoiser's cells reuse it, and the old history too.
            tmp: [pair("rt filter 0"), pair("rt filter 1")],
            guide: written("rt guide", size, GUIDE_FORMAT),
            cell_guide: written(
                "rt cell guide",
                (size.0.div_ceil(2), size.1.div_ceil(2)),
                GUIDE_FORMAT,
            ),
        }
    }
}

impl RtGpu {
    /// Makes the targets for a scene of `size` (made anew when the size changes; the history is lost).
    pub fn ensure_targets(&mut self, device: &wgpu::Device, size: (u32, u32), step: RayTracing) {
        if self.targets.as_ref().is_none_or(|t| {
            t.size != size
                || t.step.lights() != step.lights()
                || t.step.reflections() != step.reflections()
        }) {
            self.targets = Some(Targets::new(device, size, step));
            self.prev = None;
        }
    }

    /// The denoiser's last pass stores shadow and ambient visibility in RG.
    /// The world resolve reads this before the next trace can reuse it.
    pub(crate) fn visibility(&self) -> Option<&wgpu::TextureView> {
        self.targets.as_ref().map(|t| &t.tmp[0][0].v)
    }

    /// The G-buffer the current frame's passes write (`None` before [`RtGpu::ensure_targets`]).
    pub fn gbuffer(&self) -> Option<&GBuffer> {
        self.targets.as_ref().map(|t| &t.gb[self.cur])
    }
}
