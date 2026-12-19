//! Blend the active effects into the scene before upscaling.
use super::*;
impl RtGpu {
    pub(super) fn composite_pass(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        scene: &SceneTarget<'_>,
        t: &Targets,
        step: RayTracing,
        debug: Option<RtDebug>,
    ) {
        scene.timing.stamp(enc, RtMark::Composite);
        let gb = &t.gb[self.cur];
        // The composite over the scene colour: the filtered terms are in `tmp[0]`.
        let comp_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rt composite"),
            layout: &self.comp_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: res(&self.params),
                },
                tv(1, &gb.normal.v),
                tv(2, &gb.depth.v),
                tv(3, &gb.id.v),
                tv(4, &gb.albedo.v),
                tv(5, &t.tmp[0][0].v),
                tv(6, &t.tmp[0][1].v),
                tv(7, &t.raw_r.v),
            ],
        });
        {
            crate::perf::count(crate::perf::Counter::RenderPasses, 1);
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rt composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: scene.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_bind_group(0, &comp_bg, &[]);
            if step.lights() {
                pass.set_pipeline(&self.composite[0]);
                pass.draw(0..3, 0..1);
            }
            pass.set_pipeline(&self.composite[1]);
            pass.draw(0..3, 0..1);
            if step.reflections() {
                pass.set_blend_constant(wgpu::Color {
                    r: MIRROR_STRENGTH,
                    g: MIRROR_STRENGTH,
                    b: MIRROR_STRENGTH,
                    a: MIRROR_STRENGTH,
                });
                pass.set_pipeline(&self.composite[2]);
                pass.draw(0..3, 0..1);
            }
            if debug.is_some() {
                pass.set_pipeline(&self.composite[3]);
                pass.draw(0..3, 0..1);
            }
        }
    }
}
