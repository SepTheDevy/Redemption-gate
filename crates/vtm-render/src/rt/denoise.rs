//! Temporal reprojection and edge-aware spatial filtering.
use super::*;
impl RtGpu {
    pub(super) fn denoise(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        scene: &SceneTarget<'_>,
        t: &Targets,
    ) {
        let cur = self.cur;
        let gb = &t.gb[cur];
        let pgb = &t.gb[1 - cur];
        let groups = (t.size.0.div_ceil(8), t.size.1.div_ceil(8));
        let den0 = |input: &[Tv; 2], output: &[Tv; 2]| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rt denoise"),
                layout: &self.den0_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: res(&self.params),
                    },
                    tv(1, &gb.normal.v),
                    tv(2, &gb.depth.v),
                    tv(3, &gb.id.v),
                    tv(4, &input[0].v),
                    tv(5, &input[1].v),
                    tv(6, &output[0].v),
                    tv(7, &output[1].v),
                ],
            })
        };
        let raw_pair = den0(&t.tmp[1], &t.hist[cur]);
        let hist_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rt history"),
            layout: &self.den1_bgl,
            entries: &[
                tv(0, &t.hist[1 - cur][0].v),
                tv(1, &t.hist[1 - cur][1].v),
                tv(2, &pgb.normal.v),
                tv(3, &pgb.depth.v),
                tv(4, &pgb.id.v),
                tv(5, scene.motion),
            ],
        });
        let at0 = den0(&t.hist[cur], &t.tmp[0]);
        let at1 = den0(&t.tmp[0], &t.tmp[1]);
        let at2 = den0(&t.tmp[1], &t.tmp[0]);
        scene.timing.stamp(enc, RtMark::Temporal);
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("rt temporal"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.temporal);
            pass.set_bind_group(0, &raw_pair, &[]);
            pass.set_bind_group(1, &hist_bg, &[]);
            pass.dispatch_workgroups(groups.0, groups.1, 1);
        }
        scene.timing.stamp(enc, RtMark::Spatial);
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("rt spatial"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.atrous);
            pass.set_bind_group(1, &self.empty_bg, &[]);
            for (bg, step_bg) in [&at0, &at1, &at2].into_iter().zip(&self.step_bgs) {
                pass.set_bind_group(0, bg, &[]);
                pass.set_bind_group(2, step_bg, &[]);
                pass.dispatch_workgroups(groups.0, groups.1, 1);
            }
        }
    }
}
