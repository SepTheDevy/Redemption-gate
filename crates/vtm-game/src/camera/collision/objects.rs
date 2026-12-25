//! Moving props and camera-clip regions. Intersect the interval of the
//! requested motion with each expanded solid. Keep the entering normal for
//! sliding, or the nearest exit when a door closes around a standing lens.
use super::{Hit, Obstacles, Vec3, add, dot, length, normalise, scale, sub};
use crate::sim::walk::stub::ShapeKind;

struct Interval {
    first: Hit,
    last: f32,
    nearest: Hit, // signed distance to the closest face at the start
}
impl Interval {
    fn new() -> Self {
        let start = Hit {
            at: f32::NEG_INFINITY,
            normal: [0.; 3],
        };
        Self {
            first: start,
            last: 1.,
            nearest: start,
        }
    }
    fn near(&mut self, distance: f32, normal: Vec3) {
        if distance > self.nearest.at {
            self.nearest = Hit {
                at: distance,
                normal,
            };
        }
    }
    // Clip against n.(p + t*d) <= limit.
    fn plane(&mut self, p: Vec3, d: Vec3, n: Vec3, limit: f32) {
        let dist = dot(p, n) - limit;
        self.near(dist, n);
        let change = dot(n, d);
        if change.abs() < 1.0e-7 {
            if dist > 0. {
                self.last = -1.;
            }
        } else {
            let t = -dist / change;
            if change > 0. {
                self.last = self.last.min(t);
            } else if t > self.first.at {
                self.first = Hit { at: t, normal: n };
            }
        }
    }
    // A circular cylinder uses this same quadratic with Z zeroed. Its
    // caps are separate planes so a straight vertical zoom still hits.
    fn sphere(&mut self, p: Vec3, d: Vec3, r: f32) {
        let size = length(p);
        let n = if size > 0.0001 {
            scale(p, 1. / size)
        } else {
            [1., 0., 0.]
        };
        self.near(size - r, n);
        let a = dot(d, d);
        let b = dot(p, d);
        let c = dot(p, p) - r * r;
        let disc = b * b - a * c;
        if a < 1.0e-10 || disc <= 0. {
            if c >= 0. {
                self.last = -1.;
            }
            return;
        }
        let root = disc.sqrt();
        let start = if b < 0. {
            c / (root - b)
        } else {
            (-b - root) / a
        };
        if start > self.first.at {
            self.first = Hit {
                at: start,
                normal: normalise(add(p, scale(d, start))),
            };
        }
        self.last = self.last.min((root - b) / a);
    }
    fn finish(self, delta: Vec3, hit: &mut Hit, overlap: &mut Option<Hit>) {
        if !self.nearest.at.is_finite() {
            return;
        }
        if self.nearest.at <= 0. {
            if overlap.is_none_or(|h| h.at > self.nearest.at) {
                *overlap = Some(self.nearest);
            }
            if dot(self.nearest.normal, delta) < -1.0e-5 {
                hit.record(0., self.nearest.normal);
            }
        } else if self.first.at <= self.last {
            hit.record(self.first.at, self.first.normal);
        }
    }
}

fn point(p: [f64; 3]) -> Vec3 {
    p.map(|x| x as f32)
}
pub(super) fn query(objects: &Obstacles, p: Vec3, d: Vec3, r: f32, hit: &mut Hit) -> Option<Hit> {
    let mut overlap = None;
    for prop in objects.props.iter().filter(|v| v.camera_block) {
        let b = &prop.body;
        let pos = sub(p, point(b.pos));
        let mut v = Interval::new();
        match b.shape {
            ShapeKind::Sphere => v.sphere(pos, d, b.radius as f32 + r),
            ShapeKind::Cylinder => {
                v.sphere([pos[0], pos[1], 0.], [d[0], d[1], 0.], b.radius as f32 + r);
                v.plane(pos, d, [0., 0., -1.], r);
                v.plane(pos, d, [0., 0., 1.], b.height as f32 + r);
            }
            ShapeKind::Box => {
                let Some((lo, hi)) = b.bbox else { continue };
                for k in 0..3 {
                    let n = point(b.axes[k]);
                    v.plane(pos, d, n, hi[k] as f32 + r);
                    v.plane(pos, d, scale(n, -1.), r - lo[k] as f32);
                }
            }
            ShapeKind::None => continue,
        }
        v.finish(d, hit, &mut overlap);
    }
    for g in &objects.regions {
        let pos = sub(p, point(g.pos));
        let mut v = Interval::new();
        for plane in &g.hull {
            let mut n = [0.; 3];
            for (axis, w) in g.axes.iter().zip(plane.normal) {
                n = add(n, scale(point(*axis), w as f32));
            }
            let size = length(n);
            if size > 0.00001 {
                v.plane(pos, d, scale(n, 1. / size), plane.d as f32 / size + r);
            }
        }
        v.finish(d, hit, &mut overlap);
    }
    overlap
}
