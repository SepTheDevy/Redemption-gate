//! Reuse a built mesh if the new draw is a rigid placement of it. Draws in
//! this layer have already been skinned and placed, so model identity alone
//! would incorrectly merge different poses, hidden groups or LODs.
use super::{FrameCpu, HashMap, ThingGeom};
use crate::world3d::projection::{cross, dot};

type Point = [f32; 3];
type Basis = [[f64; 3]; 3];
type Size = (usize, usize);
type Transform = [f32; 12];

// Bound reconstruction error relative to the original build, never against
// last frame's fit. This is 1/250 of the shader's ray origin offset.
const TOLERANCE: f32 = 0.002;

fn delta(p: Point, q: Point) -> [f64; 3] {
    std::array::from_fn(|i| f64::from(p[i]) - f64::from(q[i]))
}

// A draw can retain an unreferenced non-finite vertex after fan culling.
// Never let it become the translation for the rest of the model.
fn origin(g: &ThingGeom) -> Point {
    let point = g.positions[0];
    if point.into_iter().all(f32::is_finite) {
        point
    } else {
        [0.; 3]
    }
}

fn translated([x, y, z]: Point) -> Transform {
    [1., 0., 0., x, 0., 1., 0., y, 0., 0., 1., z]
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let len = dot(v, v).sqrt();
    (len > 1e-8).then(|| v.map(|x| x / len))
}

fn basis(points: &[Point], [a, b]: [usize; 2]) -> Option<Basis> {
    let x = unit(delta(points[a], points[0]))?;
    let z = unit(cross(x, delta(points[b], points[0])))?;
    Some([x, cross(z, x), z])
}

// Widely separated anchors keep the rotation well conditioned. Use the same
// vertex numbers in both poses even if several distances are equal.
fn anchors(points: &[Point]) -> [usize; 2] {
    let farthest = |axis: Option<[f64; 3]>| {
        let score = |p: Point| {
            let v = delta(p, points[0]);
            let v = axis.map_or(v, |a| cross(a, v));
            dot(v, v)
        };
        (0..points.len())
            .max_by(|&a, &b| score(points[a]).total_cmp(&score(points[b])))
            .unwrap()
    };
    let a = farthest(None);
    [a, farthest(Some(delta(points[a], points[0])))]
}

pub(super) struct Mesh {
    pub positions: Vec<Point>,
    pub indices: Vec<u32>,
    pub blas: Option<wgpu::Blas>,
    anchors: [usize; 2],
    used: bool,
}

impl Mesh {
    fn new(g: &ThingGeom) -> Self {
        let origin = origin(g);
        let positions = g
            .positions
            .iter()
            .map(|p| std::array::from_fn(|k| p[k] - origin[k]))
            .collect();
        Self {
            positions,
            indices: g.indices.clone(),
            anchors: anchors(&g.positions),
            used: true,
            blas: None,
        }
    }

    fn placement(&self, g: &ThingGeom) -> Option<Transform> {
        let origin = origin(g);
        let base = translated(origin);
        let matches = |m: Transform| {
            self.positions
                .iter()
                .zip(&g.positions)
                .all(|(&[x, y, z], q)| {
                    (0..3).all(|r| {
                        let i = 4 * r;
                        (m[i] * x + m[i + 1] * y + m[i + 2] * z + m[i + 3] - q[r]).abs()
                            <= TOLERANCE
                    })
                })
        };
        if matches(base) {
            return (self.indices == g.indices).then_some(base);
        }
        // A changed distance is sufficient to reject a pose without fitting
        // its rotation. Several characters can have the same topology.
        for anchor in self.anchors {
            let a = self.positions[anchor].map(f64::from);
            let b = delta(g.positions[anchor], origin);
            if (dot(a, a).sqrt() - dot(b, b).sqrt()).abs() > 2. * f64::from(TOLERANCE) {
                return None;
            }
        }
        let src = basis(&self.positions, self.anchors)?;
        let dst = basis(&g.positions, self.anchors)?;
        let mut m = base;
        for r in 0..3 {
            for c in 0..3 {
                m[4 * r + c] = (0..3).map(|k| dst[k][r] * src[k][c]).sum::<f64>() as f32;
            }
        }
        (matches(m) && self.indices == g.indices).then_some(m)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Instance {
    pub id: u32,
    pub transform: Transform,
    pub build: bool,
    size: Size,
    index: usize,
}

#[derive(Default)]
pub(in crate::rt) struct MeshCache(HashMap<Size, Vec<Mesh>>);

impl MeshCache {
    pub(in crate::rt) fn clear(&mut self) {
        self.0.clear();
    }

    // A reference uses its bucket index only until finish(). Do all matching
    // before recycling any unused allocation, since another instance may
    // still need the old pose later in the draw list.
    pub(super) fn plan(&mut self, frame: &FrameCpu) -> Vec<Instance> {
        let mut instances = Vec::with_capacity(frame.things.len());
        for &(id, ref g) in &frame.things {
            if g.positions.is_empty() || g.indices.len() < 3 {
                continue;
            }
            let size = (g.positions.len(), g.indices.len());
            let bucket = self.0.entry(size).or_default();
            let found = bucket
                .iter()
                .enumerate()
                .find_map(|(i, m)| m.placement(g).map(|t| (i, t)));
            let (index, transform) = found.unwrap_or_else(|| {
                bucket.push(Mesh::new(g));
                (bucket.len() - 1, translated(origin(g)))
            });
            bucket[index].used = true;
            instances.push(Instance {
                id,
                transform,
                build: found.is_none(),
                size,
                index,
            });
        }
        instances
    }

    pub(super) fn mesh(&self, i: Instance) -> &Mesh {
        &self.0[&i.size][i.index]
    }

    pub(super) fn allocate(&mut self, i: Instance, create: impl FnOnce() -> wgpu::Blas) {
        let bucket = self.0.get_mut(&i.size).unwrap();
        let reusable = bucket
            .iter_mut()
            .filter(|m| !m.used)
            .find_map(|m| m.blas.take());
        bucket[i.index].blas = Some(reusable.unwrap_or_else(create));
    }

    pub(super) fn finish(&mut self) {
        self.0.retain(|_, bucket| {
            bucket.retain_mut(|m| std::mem::take(&mut m.used));
            !bucket.is_empty()
        });
    }
}
