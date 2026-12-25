//! Slice nearby walls at head height into a polar depth buffer. One
//! buffer per observer, independent of orbit, zoom and rendering scale.
use super::{Vec3, Walls, lerp, sub};
use std::f32::consts::TAU;

const RAYS: usize = 256;
const STEP: f32 = TAU / RAYS as f32;
static DIRECTIONS: std::sync::LazyLock<[[f32; 2]; RAYS]> = std::sync::LazyLock::new(|| {
    std::array::from_fn(|i| {
        let (s, c) = (i as f32 * STEP).sin_cos();
        [c, s]
    })
});

fn edge(out: &mut [f32; RAYS], a: Vec3, b: Vec3) {
    let start = a[1].atan2(a[0]) / STEP;
    let mut end = b[1].atan2(b[0]) / STEP;
    if end - start > 128. {
        end -= 256.;
    }
    if start - end > 128. {
        end += 256.;
    }
    let d = sub(b, a);
    let cross = a[0] * b[1] - a[1] * b[0];
    for bin in start.min(end).ceil() as i32..=start.max(end).floor() as i32 {
        let i = bin.rem_euclid(RAYS as i32) as usize;
        let [x, y] = DIRECTIONS[i];
        let t = cross / (x * d[1] - y * d[0]);
        if t >= 1. && t < out[i] {
            out[i] = t;
        }
    }
}

/// Thin pillars and gaps between jambs can create long spokes in a
/// top-down view. Work on the circular silhouette, never on creatures'
/// actual vision or the door slabs, which stay precise.
fn soften(depth: &mut [f32; RAYS]) {
    const WIDTH: usize = 9;
    let sweep = |v: &[f32; RAYS], op: fn(f32, f32) -> f32| -> [f32; RAYS] {
        std::array::from_fn(|i| {
            (1..=WIDTH).fold(v[i], |a, j| {
                op(op(a, v[(i + j) % RAYS]), v[(i + RAYS - j) % RAYS])
            })
        })
    };
    let solid = sweep(depth, f32::min);
    let joined = sweep(&solid, f32::max);
    for (i, d) in depth.iter_mut().enumerate() {
        // Retain broad openings. Restrict narrow slits to a short
        // glimpse beyond the edge instead of extending across the map.
        if *d > joined[i] + 95. {
            *d = joined[i] + 16.;
        }
    }
}

impl Walls {
    /// Nearest upright wall or shut gate in each azimuth. Ignore
    /// floors, stair treads and rooms above/below this observer.
    pub fn horizon(&self, eye: Vec3, doors: &[(Vec3, Vec3)]) -> [f32; RAYS] {
        let mut out = [4096.; RAYS];
        let mut i = 0;
        while i < self.nodes.len() {
            let node = &self.nodes[i];
            if eye[2] < node.lo[2]
                || eye[2] > node.hi[2]
                || (0..2).any(|k| node.lo[k] > eye[k] + 2450. || node.hi[k] < eye[k] - 2450.)
            {
                i = node.skip;
                continue;
            }
            if node.skip == i + 1 {
                for tri in &self.triangles[node.first..node.end] {
                    if tri.normal[2].abs() > 0.58 {
                        continue;
                    }
                    let v = tri.points.map(|p| sub(p, eye));
                    let mut first = None;
                    for k in 0..3 {
                        let (a, b) = (v[k], v[(k + 1) % 3]);
                        if (a[2] < 0.) == (b[2] < 0.) {
                            continue;
                        }
                        let p = lerp(a, b, a[2] / (a[2] - b[2]));
                        if let Some(q) = first {
                            edge(&mut out, q, p);
                            break;
                        }
                        first = Some(p);
                    }
                }
            }
            i += 1;
        }
        soften(&mut out);
        for &(lo, hi) in doors {
            if eye[2] < lo[2] || eye[2] > hi[2] {
                continue;
            }
            let [l, b, _] = sub(lo, eye);
            let [r, t, _] = sub(hi, eye);
            let points = [[l, b, 0.], [r, b, 0.], [r, t, 0.], [l, t, 0.]];
            for i in 0..4 {
                edge(&mut out, points[i], points[(i + 1) % 4]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_archway_keeps_its_floor_but_a_crack_cannot_reveal_the_next_room() {
        let mut ring = [405.; RAYS];
        ring[12..15].fill(4096.);
        ring[90..120].fill(1000.);
        soften(&mut ring);
        assert!(ring[13] < 450.);
        assert_eq!(ring[105], 1000.);
    }
    #[test]
    fn same_sector_hides_a_room_behind_a_gate_only_on_its_floor() {
        let w = Walls::default();
        let door = ([20., -50., 0.], [25., 50., 150.]);
        let floor = w.horizon([0., 0., 48.], &[door]);
        assert_eq!(floor[0], 20.);
        assert!(floor[255] < 21. && floor[1] < 21.);
        assert_eq!(floor[64], 4096.);
        assert_eq!(w.horizon([0., 0., 158.], &[door])[0], 4096.);
        assert_eq!(w.horizon([0., 0., 48.], &[])[0], 4096.);
        let back = w.horizon([50., 0., 48.], &[door]);
        assert!(back[127] < 26. && back[129] < 26.);
        assert_eq!(back[0], 4096.);
    }
}
