//! Soft edges for the sights. A flame is not a point: where a wall hides one half of it the
//! other still shines. So a shadow fades over a strip, and the strip widens with the way from
//! the rim that throws it to the ground it falls on.
//!
//! Near every rim a few lines go from the surface to points spread over the flame. What they
//! find is kept as a soft step across the texel, which is all the card has to read.
use super::{OPEN, RISE, SUNK, Scene, Square, Texel, Vec3, breadth, cross, dot, long, scaled, sub};
use crate::lights::Light;

/// Light across a texel: `brightness(c + x * u + y * v)`, with u and v counted in texels from
/// its middle. The card has the same `brightness` in sight.wgsl.
pub(super) type Step = [f32; 3];
pub(super) const LIT: Step = [8., 0., 0.];
pub(super) const DARK: Step = [-8., 0., 0.];
/// Further from the middle of a step than this the card shows full light or none.
const FULL: f32 = 1.06;

/// Lines for a texel: a few to find out whether light and shadow meet there, then the rest.
const FEW: usize = 4;
const LINES: usize = 12;
/// A strip reaches at most this many texels to each side of its rim.
const WIDEST: f32 = 40.;
/// Texels around the strip that take part, for rims that run between two of them.
const MARGIN: f32 = 1.5;
/// How far a line found in a neighbour still counts, in texels.
const REACH: f32 = 1.1;

/// What a line from a surface to the flame runs into.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Seen {
    Flame,
    /// A wall, this far from the lamp.
    Wall(f32),
    /// The back of a wall: the line began inside of it and tells nothing.
    Back,
}

#[derive(Clone, Copy, Debug)]
struct Line {
    /// Where in the texel it began, counted from the middle.
    at: [f32; 2],
    /// The same place seen from the lamp.
    from: Vec3,
    seen: Seen,
}

/// A surface that a texel looks at: the first wall (0) or the next one behind it (1).
#[derive(Clone, Copy)]
struct Patch {
    texel: usize,
    layer: usize,
    plane: Vec3,
    lines: [Line; LINES],
    count: usize,
}

/// Fills in the steps of all texels that a strip touches.
pub(super) fn soften(scene: &Scene, lamp: &Light, square: &Square, texels: &mut [Texel]) {
    let marks = marks(lamp, square, texels);
    // Which patch belongs to a texel and layer, counted from one.
    let mut place = vec![[0_u32; 2]; texels.len()];
    let mut patches = Vec::new();
    for (i, texel) in texels.iter_mut().enumerate() {
        if marks[i] == 0 || texel.far >= OPEN {
            continue;
        }
        texel.steps = Some([LIT, DARK]);
        let mut planes = [Some(texel.plane), None];
        if marks[i] & 2 != 0
            && let Some(hit) = scene.next(lamp, square.ways[i], texel.far)
        {
            texel.next = hit.distance;
            planes[1] = Some(super::plane(
                hit.normal,
                scaled(square.ways[i], hit.distance),
            ));
        }
        for (layer, plane) in planes.into_iter().enumerate() {
            if let Some(plane) = plane.filter(|_| marks[i] >> layer & 1 != 0) {
                patches.push(Patch {
                    texel: i,
                    layer,
                    plane,
                    lines: [Line {
                        at: [0.; 2],
                        from: [0.; 3],
                        seen: Seen::Back,
                    }; LINES],
                    count: 0,
                });
                place[i][layer] = patches.len() as u32;
            }
        }
    }
    let mut last = None;
    let mut shoot = |patch: &mut Patch, count: usize| {
        for k in patch.count..count {
            patch.lines[k] = line(scene, lamp, square, texels, patch, k, &mut last);
        }
        patch.count = count;
    };
    patches.iter_mut().for_each(|p| shoot(p, FEW));
    let mixed: Vec<bool> = patches
        .iter()
        .map(|patch| {
            let (mut lit, mut dark) = (false, false);
            around(square, &patches, &place, patch, |_, line, _| {
                lit |= line.seen == Seen::Flame;
                dark |= matches!(line.seen, Seen::Wall(_));
            });
            lit && dark
        })
        .collect();
    for (patch, _) in patches.iter_mut().zip(&mixed).filter(|(_, mixed)| **mixed) {
        shoot(patch, LINES);
    }
    let mut found = Vec::new();
    for patch in &patches {
        found.clear();
        let (mut all, mut back, mut near, mut walls) = (0., 0., 0., 0.);
        around(square, &patches, &place, patch, |at, line, weight| {
            all += 1.;
            match line.seen {
                Seen::Flame => found.push((at, 1., weight)),
                Seen::Wall(far) => {
                    found.push((at, 0., weight));
                    near += 1. / far;
                    walls += 1.;
                }
                Seen::Back => back += 1.,
            }
        });
        let texel = &mut texels[patch.texel];
        let steps = texel.steps.as_mut().unwrap();
        if !found.is_empty() && back <= 0.8 * all {
            steps[patch.layer] = fit(&found);
        }
        if patch.layer == 0 && walls > 0. {
            texel.rim = (walls / near / texel.far).min(1.);
        }
    }
    // Where all turned out to be lit or dark the card need not look at the steps.
    for texel in texels {
        let Some([first, second]) = texel.steps else {
            continue;
        };
        if dark(second) {
            texel.next = 0.;
            if lit(first) {
                texel.steps = None;
            }
        }
    }
}

/// Whether a step leaves full light on its texel and as far as the middle of those around it.
pub(super) fn lit([c, u, v]: Step) -> bool {
    c - u.abs() - v.abs() > FULL
}
/// The same for a step that leaves none.
fn dark([c, u, v]: Step) -> bool {
    c + u.abs() + v.abs() < -FULL
}

/// Texels whose first wall (1) or the one behind it (2) lies in the strip of a rim.
fn marks(lamp: &Light, square: &Square, texels: &[Texel]) -> Vec<u8> {
    let n = square.inner as i32;
    let mut marks = vec![0; texels.len()];
    for (i, a) in texels.iter().enumerate() {
        let (u, v) = (i as i32 % n, i as i32 / n);
        for (du, dv) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
            let (other, _) = square.across(u + du, v + dv);
            let b = &texels[other];
            let (at, bt) = (
                scaled(square.ways[i], a.far),
                scaled(square.ways[other], b.far),
            );
            let (near, far) = if a.far >= OPEN && b.far >= OPEN {
                continue;
            } else if b.far >= OPEN || a.far < OPEN && hides(at, a.plane, bt, b.plane) {
                (a.far, b.far)
            } else if a.far >= OPEN || hides(bt, b.plane, at, a.plane) {
                (b.far, a.far)
            } else {
                continue;
            };
            let wide = lamp.size * (1. / near - 1. / far).max(0.);
            let radius = (wide / square.breadth(i) + MARGIN).min(WIDEST);
            let reach = radius.ceil() as i32;
            for dv in -reach..=reach {
                for du in -reach..=reach {
                    if (du * du + dv * dv) as f32 > radius * radius {
                        continue;
                    }
                    let (c, _) = square.across(u + du, v + dv);
                    // A rim shades what lies behind it, and past it what the nearer wall hides.
                    if texels[c].far > near * 0.97 {
                        marks[c] |= 1;
                    }
                    if texels[c].far < near * 1.1 + 2. {
                        marks[c] |= 2;
                    }
                }
            }
        }
    }
    marks
}

/// Whether a wall seen at `a` stands in front of a surface seen at `b`. Two sides of a corner
/// that opens towards the lamp do not hide each other.
fn hides(a: Vec3, at_a: Vec3, b: Vec3, at_b: Vec3) -> bool {
    dot(b, at_a) - 1. > 0.5 * long(at_a) && 1. - dot(a, at_b) > 0.5 * long(at_b)
}

/// Calls `each` for the lines on the plane of `patch` that began in it or right beside it, with
/// their place counted from its middle and a weight that falls off with the distance.
fn around(
    square: &Square,
    patches: &[Patch],
    place: &[[u32; 2]],
    patch: &Patch,
    mut each: impl FnMut([f32; 2], &Line, f32),
) {
    let n = square.inner;
    let (u, v) = ((patch.texel % n) as i32, (patch.texel / n) as i32);
    let steep = long(patch.plane);
    for (dv, du) in (-1..=1).flat_map(|dv| (-1..=1).map(move |du| (dv, du))) {
        let (texel, turned) = square.across(u + du, v + dv);
        for number in place[texel].into_iter().filter(|n| *n > 0) {
            let other = &patches[number as usize - 1];
            for line in &other.lines[..other.count] {
                let at = [(du, line.at[0]), (dv, line.at[1])]
                    .map(|(step, at)| step as f32 + if turned { -at } else { at });
                let weight = at.map(|c| (REACH - c.abs()).max(0.));
                let far = long(line.from);
                let off = (dot(line.from, patch.plane) - 1.).abs();
                if far > 0. && weight[0] * weight[1] > 0. && off <= (2. + 0.01 * far) * steep {
                    // A texel with few lines counts as much as one with many.
                    let share = LINES as f32 / other.count as f32;
                    each(at, line, weight[0] * weight[1] * share);
                }
            }
        }
    }
}

/// Line number `k` from a place in a patch to a place in the flame. Four neighbouring texels
/// take turns, so that together they cover both evenly.
fn line(
    scene: &Scene,
    lamp: &Light,
    square: &Square,
    texels: &[Texel],
    patch: &Patch,
    k: usize,
    last: &mut Option<u32>,
) -> Line {
    let (u, v) = (patch.texel % square.inner, patch.texel / square.inner);
    let number = (k * 4 + u % 2 + 2 * (v % 2)) as f32 + 1.;
    let q = [0.856_674_9, 0.733_891_85, 0.628_706_7, 0.538_597_2]
        .map(|turn: f32| (0.5 + turn * number).fract());
    let at = [q[0] - 0.5, q[1] - 0.5];
    let way = square.place(u as f32 + at[0], v as f32 + at[1]);
    let far = 1. / dot(way, patch.plane).max(1e-6);
    let mut line = Line {
        at,
        from: [0.; 3],
        seen: Seen::Back,
    };
    if far > lamp.reach * 1.5 {
        return line;
    }
    line.from = scaled(way, far);
    // The flame as it is seen from there: a disc across the way.
    let (right, up) = basis(square.ways[patch.texel]);
    let (sin, cos) = (q[3] * std::f32::consts::TAU).sin_cos();
    let out: Vec3 = std::array::from_fn(|c| right[c] * cos + up[c] * sin);
    // It ends at a wall right beside it.
    let free = texels[square.texel(out)].far * 0.9;
    let flame = scaled(out, (q[2].sqrt() * lamp.size).min(free));
    // Begin above the surface, where ground that bends no longer counts.
    let high = (1. - dot(flame, patch.plane)).max(1e-3) / long(patch.plane);
    let start = slack(high) / high * long(sub(flame, line.from));
    line.seen = scene.between(lamp, line.from, flame, start, last);
    line
}

/// Room for ground that bends on the way, less of it for a lamp that hangs low above it.
fn slack(high: f32) -> f32 {
    RISE.min(0.1 * high.max(0.))
}

impl Scene<'_> {
    /// What stands between a place and a point of the flame, both seen from the lamp. `last` is
    /// the wall that stood in the way before. It mostly does so again.
    fn between(
        &self,
        lamp: &Light,
        from: Vec3,
        flame: Vec3,
        start: f32,
        last: &mut Option<u32>,
    ) -> Seen {
        let d = sub(flame, from);
        let end = long(d);
        let dir = scaled(d, 1. / end.max(1e-6));
        let along = |far: f32| -> Vec3 { std::array::from_fn(|k| from[k] + dir[k] * far) };
        let begin = |far: f32| -> Vec3 { std::array::from_fn(|k| lamp.at[k] + along(far)[k]) };
        if let Some(triangle) = *last {
            let at = triangle as usize * 3;
            let wall = [0, 1, 2].map(|k| self.corners[at + k]);
            let normal = cross(sub(wall[1], wall[0]), sub(wall[2], wall[0]));
            if dot(normal, dir) < 0.
                && let Some(far) = crate::cast::meets(&wall, begin(0.), dir, end)
                && far > start
                && long(along(far)) >= SUNK
            {
                return Seen::Wall(long(along(far)));
            }
        }
        let mut far = start;
        let mut inside = false;
        for _ in 0..8 {
            if far >= end {
                break;
            }
            let Some(hit) = self.walls.hit(begin(far), dir, end - far) else {
                break;
            };
            far += hit.distance;
            let left = long(along(far));
            // The housing of the lamp lets the light out here as well.
            let passes = if hit.front {
                left < SUNK
            } else {
                left < super::HOUSING && breadth(self.corners, hit.triangle) < super::PART
            };
            if !passes && hit.front {
                *last = Some(hit.triangle);
                return Seen::Wall(left);
            }
            if !passes {
                // A board that carries the flame lets a line in as housing does. It comes to
                // light when the line leaves through the side that the lamp stands on.
                let carries = inside && dot(hit.normal, along(far)) > 0.;
                return if carries {
                    Seen::Wall(left)
                } else {
                    Seen::Back
                };
            }
            inside = hit.front;
            far += 0.5;
        }
        Seen::Flame
    }
}

/// The step that explains best what the lines found: place, light and weight of each.
fn fit(found: &[([f32; 2], f32, f32)]) -> Step {
    let all: f32 = found.iter().map(|f| f.2).sum();
    let lit = found.iter().map(|f| f.1 * f.2).sum::<f32>() / all.max(1e-9);
    if lit <= 0. {
        return DARK;
    }
    if lit >= 1. {
        return LIT;
    }
    // Newton's way down, held back a little so that a step between two lines stays finite.
    let hold = [0.002, 0.004, 0.004];
    let mut step = [(lit / (1. - lit)).ln() / 4., 0., 0.];
    for _ in 0..12 {
        let mut slope = [0_f32; 3];
        let mut bend = [[0_f32; 3]; 3];
        for (at, light, weight) in found {
            let x = [1., at[0], at[1]];
            let p = 1. / (1. + (-4. * dot(step, x)).exp());
            let miss = (light - p) * weight / all;
            let curve = (4. * p * (1. - p)).max(1e-4) * weight / all;
            for i in 0..3 {
                slope[i] += miss * x[i];
                for j in 0..3 {
                    bend[i][j] += curve * x[i] * x[j];
                }
            }
        }
        for i in 0..3 {
            slope[i] -= hold[i] * step[i];
            bend[i][i] += hold[i];
        }
        let change = solve(bend, slope);
        let much = long(change);
        let part = (1.5 / much.max(1e-6)).min(1.);
        for i in 0..3 {
            step[i] += change[i] * part;
        }
        if much < 0.01 {
            break;
        }
    }
    step
}

fn solve(m: [Vec3; 3], to: Vec3) -> Vec3 {
    let c = [cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])];
    let whole = dot(m[0], c[0]);
    let share = if whole.abs() < 1e-12 { 0. } else { 1. / whole };
    std::array::from_fn(|i| (c[0][i] * to[0] + c[1][i] * to[1] + c[2][i] * to[2]) * share)
}

/// Two directions square to a third and to each other.
fn basis(n: Vec3) -> (Vec3, Vec3) {
    let s = 1_f32.copysign(n[2]);
    let a = -1. / (s + n[2]);
    let b = n[0] * n[1] * a;
    (
        [1. + s * n[0] * n[0] * a, s * b, -s * n[0]],
        [b, s + n[1] * n[1] * a, -n[1]],
    )
}
