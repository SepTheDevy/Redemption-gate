//! Straight lines through the walls of a level, worked out on the processor. They tell once on
//! arrival what a lamp or a point in the air can see, so the graphics card never has to ask.

/// Where a line meets a wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub distance: f32,
    /// Points to the side the line came from.
    pub normal: [f32; 3],
    /// Place of the triangle in the list the walls were made from.
    pub triangle: u32,
    /// Walls have one side. A line from behind sees the back.
    pub front: bool,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    lo: [f32; 3],
    hi: [f32; 3],
    /// First triangle of a leaf, or the first of two children.
    first: u32,
    /// Triangles in a leaf. None for a node with children.
    count: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Walls {
    nodes: Vec<Node>,
    triangles: Vec<[[f32; 3]; 3]>,
    /// Place of each sorted triangle in the original list.
    origin: Vec<u32>,
}

const LEAF: usize = 4;
const BINS: usize = 12;

impl Walls {
    /// `corners` holds three points for each triangle.
    pub fn new(corners: &[[f32; 3]]) -> Self {
        let mut all: Vec<_> = corners
            .as_chunks::<3>()
            .0
            .iter()
            .zip(0_u32..)
            .filter(|(t, _)| {
                let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
                dot(n, n) > 1e-6
            })
            .map(|(t, i)| (*t, i))
            .collect();
        if all.is_empty() {
            return Self::default();
        }
        let mut nodes = vec![leaf(&all, 0)];
        let mut open = vec![(0_usize, 0_usize, all.len())];
        while let Some((node, from, to)) = open.pop() {
            let part = &mut all[from..to];
            let Some(split) = (part.len() > LEAF).then(|| split(part)).flatten() else {
                continue;
            };
            let children = nodes.len();
            nodes.push(leaf(&part[..split], from));
            nodes.push(leaf(&part[split..], from + split));
            nodes[node].first = children as u32;
            nodes[node].count = 0;
            open.push((children, from, from + split));
            open.push((children + 1, from + split, to));
        }
        let (triangles, origin) = all.into_iter().unzip();
        Self {
            nodes,
            triangles,
            origin,
        }
    }

    /// The first wall within `far` along `dir`, a unit vector.
    pub fn hit(&self, from: [f32; 3], dir: [f32; 3], far: f32) -> Option<Hit> {
        let mut best = None;
        self.walk(from, dir, far, |i, far| {
            let distance = meets(&self.triangles[i], from, dir, far)?;
            best = Some((i, distance));
            Some(distance)
        });
        best.map(|(i, distance)| {
            let [a, b, c] = self.triangles[i];
            let n = cross(sub(b, a), sub(c, a));
            let long = dot(n, n).sqrt();
            let front = dot(n, dir) < 0.;
            Hit {
                distance,
                normal: n.map(|v| if front { v } else { -v } / long),
                triangle: self.origin[i],
                front,
            }
        })
    }

    /// Whether nothing stands between two points.
    pub fn open(&self, a: [f32; 3], b: [f32; 3]) -> bool {
        let d = sub(b, a);
        let long = dot(d, d).sqrt();
        if long < 1e-3 {
            return true;
        }
        let dir = d.map(|v| v / long);
        let mut open = true;
        self.walk(a, dir, long, |i, far| {
            meets(&self.triangles[i], a, dir, far).map(|_| {
                open = false;
                // Nothing is nearer than nothing, so the walk ends.
                -1.
            })
        });
        open
    }

    /// Shows the triangles along a line, nearest boxes first. `test` returns a new, shorter
    /// range when it hits.
    fn walk(
        &self,
        from: [f32; 3],
        dir: [f32; 3],
        mut far: f32,
        mut test: impl FnMut(usize, f32) -> Option<f32>,
    ) {
        if self.nodes.is_empty() {
            return;
        }
        let inverse = dir.map(|d| {
            1. / if d.abs() < 1e-9 {
                1e-9_f32.copysign(d)
            } else {
                d
            }
        });
        let mut stack = Vec::with_capacity(48);
        if let Some(near) = enters(&self.nodes[0], from, inverse, far) {
            stack.push((0_usize, near));
        }
        while let Some((at, near)) = stack.pop() {
            if near > far {
                continue;
            }
            let node = self.nodes[at];
            let first = node.first as usize;
            if node.count > 0 {
                for i in first..first + node.count as usize {
                    if let Some(shorter) = test(i, far) {
                        far = shorter;
                    }
                }
                continue;
            }
            let [a, b] = [first, first + 1]
                .map(|c| enters(&self.nodes[c], from, inverse, far).map(|near| (c, near)));
            match (a, b) {
                (Some(a), Some(b)) => {
                    let (sooner, later) = if a.1 <= b.1 { (a, b) } else { (b, a) };
                    stack.push(later);
                    stack.push(sooner);
                }
                (one, other) => stack.extend(one.or(other)),
            }
        }
    }
}

type Entry = ([[f32; 3]; 3], u32);

fn grow(lo: &mut [f32; 3], hi: &mut [f32; 3], t: &[[f32; 3]; 3]) {
    for p in t {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
}

fn leaf(part: &[Entry], first: usize) -> Node {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for (t, _) in part {
        grow(&mut lo, &mut hi, t);
    }
    Node {
        lo,
        hi,
        first: first as u32,
        count: part.len() as u32,
    }
}

/// Sorts the triangles into two groups that lines rarely both cross. Gives the size of the
/// first.
fn split(part: &mut [Entry]) -> Option<usize> {
    let centre = |t: &[[f32; 3]; 3], i: usize| (t[0][i] + t[1][i] + t[2][i]) / 3.;
    let mut best = (f32::MAX, 0, 0.);
    for axis in 0..3 {
        let (lo, hi) = part.iter().fold((f32::MAX, f32::MIN), |(lo, hi), (t, _)| {
            let c = centre(t, axis);
            (lo.min(c), hi.max(c))
        });
        if hi - lo < 1e-3 {
            continue;
        }
        let mut bins = [([f32::MAX; 3], [f32::MIN; 3], 0_usize); BINS];
        let bin = |c: f32| (((c - lo) / (hi - lo) * BINS as f32) as usize).min(BINS - 1);
        for (t, _) in part.iter() {
            let b = &mut bins[bin(centre(t, axis))];
            grow(&mut b.0, &mut b.1, t);
            b.2 += 1;
        }
        let cost = |bins: &[([f32; 3], [f32; 3], usize)]| {
            let (mut lo, mut hi, mut n) = ([f32::MAX; 3], [f32::MIN; 3], 0);
            for b in bins.iter().filter(|b| b.2 > 0) {
                for i in 0..3 {
                    lo[i] = lo[i].min(b.0[i]);
                    hi[i] = hi[i].max(b.1[i]);
                }
                n += b.2;
            }
            let [x, y, z]: [f32; 3] = std::array::from_fn(|i| (hi[i] - lo[i]).max(0.));
            (n > 0).then_some((x * y + y * z + z * x) * n as f32)
        };
        for k in 1..BINS {
            if let (Some(a), Some(b)) = (cost(&bins[..k]), cost(&bins[k..]))
                && a + b < best.0
            {
                best = (a + b, axis, lo + (hi - lo) * k as f32 / BINS as f32);
            }
        }
    }
    let (cost, axis, at) = best;
    if cost == f32::MAX {
        return None;
    }
    let mut first = 0;
    for i in 0..part.len() {
        if centre(&part[i].0, axis) < at {
            part.swap(first, i);
            first += 1;
        }
    }
    (first > 0 && first < part.len()).then_some(first)
}

fn enters(node: &Node, from: [f32; 3], inverse: [f32; 3], far: f32) -> Option<f32> {
    let (mut near, mut leave) = (0_f32, far);
    for i in 0..3 {
        let a = (node.lo[i] - from[i]) * inverse[i];
        let b = (node.hi[i] - from[i]) * inverse[i];
        near = near.max(a.min(b));
        leave = leave.min(a.max(b));
    }
    // Flat boxes need some room for rounding.
    (near <= leave * 1.000_001 + 1e-4).then_some(near)
}

/// Distance to one triangle from either side.
pub(crate) fn meets(t: &[[f32; 3]; 3], from: [f32; 3], dir: [f32; 3], far: f32) -> Option<f32> {
    let (ab, ac) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let p = cross(dir, ac);
    let det = dot(ab, p);
    if det.abs() < 1e-7 {
        return None;
    }
    let s = sub(from, t[0]);
    let u = dot(s, p) / det;
    let q = cross(s, ab);
    let v = dot(dir, q) / det;
    let distance = dot(ac, q) / det;
    (u >= -1e-5 && v >= -1e-5 && u + v <= 1.000_01 && distance > 1e-3 && distance < far)
        .then_some(distance)
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Directions spread evenly over the whole sphere.
pub fn directions(count: usize) -> impl Iterator<Item = [f32; 3]> {
    (0..count).map(move |i| {
        let z = 1. - (2. * i as f32 + 1.) / count as f32;
        let around = i as f32 * 2.399_963;
        let flat = (1. - z * z).max(0.).sqrt();
        [flat * around.cos(), flat * around.sin(), z]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heap(n: usize) -> Vec<[f32; 3]> {
        (0..n)
            .flat_map(|i| {
                let r = |k: f32| (i as f32 * k).fract();
                let at = [r(0.754_88), r(0.569_84), r(0.430_16)].map(|v| v * 900. - 450.);
                let size = 10. + 90. * r(0.213_7);
                [
                    at,
                    [at[0] + size, at[1] + size * r(0.31), at[2]],
                    [at[0], at[1] + size * r(0.17), at[2] + size],
                ]
            })
            .collect()
    }

    #[test]
    fn finds_the_same_wall_as_trying_every_one() {
        let soup = heap(700);
        let walls = Walls::new(&soup);
        let mut met = 0;
        for (k, dir) in directions(3000).enumerate() {
            let from = [(k % 37) as f32 * 9. - 160., (k % 11) as f32 * 20. - 90., 5.];
            let slow = soup
                .chunks(3)
                .filter_map(|t| meets(&[t[0], t[1], t[2]], from, dir, 600.))
                .fold(f32::MAX, f32::min);
            let fast = walls.hit(from, dir, 600.);
            assert_eq!(fast.map_or(f32::MAX, |h| h.distance), slow);
            let end: [f32; 3] = std::array::from_fn(|i| from[i] + dir[i] * 600.);
            assert_eq!(walls.open(from, end), slow >= 599.99);
            if let Some(h) = fast {
                met += 1;
                assert!(dot(h.normal, dir) <= 0. && (dot(h.normal, h.normal) - 1.).abs() < 1e-3);
            }
        }
        assert!(met > 1000, "only {met} lines met a wall");
    }

    #[test]
    fn a_wall_has_a_front_and_a_back() {
        let walls = Walls::new(&[[0., 0., 0.], [100., 0., 0.], [0., 100., 0.]]);
        let above = walls.hit([20., 20., 50.], [0., 0., -1.], 100.).unwrap();
        let below = walls.hit([20., 20., -50.], [0., 0., 1.], 100.).unwrap();
        assert!(above.front && above.normal == [0., 0., 1.] && above.distance == 50.);
        assert!(!below.front && below.normal == [0., 0., -1.] && below.triangle == 0);
        assert!(walls.hit([90., 90., 50.], [0., 0., -1.], 100.).is_none());
        assert!(Walls::new(&[]).open([0.; 3], [1.; 3]));
    }

    #[test]
    fn directions_cancel_out() {
        let sum = directions(128).fold([0.; 3], |s: [f32; 3], d| {
            assert!((dot(d, d) - 1.).abs() < 1e-4);
            std::array::from_fn(|i| s[i] + d[i])
        });
        assert!(dot(sum, sum).sqrt() < 1.);
    }
}
