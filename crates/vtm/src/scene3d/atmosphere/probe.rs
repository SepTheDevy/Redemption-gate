//! Sample indirect light from the same baked surface under a moving model.
//! Sector colours alone are often nearly uniform over a whole mine corridor.
use super::{Point, World};
use render::world3d::lightmap;
use vtm_formats::world::nil::{Lightmap, Sector};

pub(in crate::scene3d) fn sample(map: &Lightmap, uv: [f32; 2]) -> [f32; 3] {
    let size = [usize::from(map.width), usize::from(map.height)];
    if size.contains(&0) {
        return [0.; 3];
    }
    let [x, y]: [f32; 2] =
        std::array::from_fn(|i| (uv[i] * size[i] as f32 - 0.5).clamp(0., (size[i] - 1) as f32));
    let mut total = [0.; 3];
    for (i, u) in [(0, 1. - x.fract()), (1, x.fract())] {
        for (j, v) in [(0, 1. - y.fract()), (1, y.fract())] {
            let at =
                (x as usize + i).min(size[0] - 1) + size[0] * (y as usize + j).min(size[1] - 1);
            let texel = lightmap::expand(map.cells.get(at).copied().unwrap_or_default());
            for k in 0..3 {
                total[k] += u * v * f32::from(texel[k]);
            }
        }
    }
    total
}

fn sector_bounce(sec: &Sector, maps: &[Lightmap], pos: Point) -> Option<(f32, Point)> {
    let [x, y, z] = pos;
    let mut best = None;
    let mut height = f32::NEG_INFINITY;
    let (mut vertex, mut surface) = (0, 0);
    for group in &sec.groups {
        let map = group
            .lightmaps
            .iter()
            .filter(|l| l.index >= 0)
            .min_by_key(|l| l.reserved)
            .and_then(|l| maps.get(l.index as usize));
        for face in &sec.surfaces[surface..surface + usize::from(group.surface_count)] {
            let start = vertex;
            vertex += usize::from(face.vertex_count);
            let Some(map) = map else { continue };
            let plane = &sec.planes[usize::from(face.plane)];
            if plane.normal[2] < 0.46 || vertex - start < 3 {
                continue;
            }
            let [a, b, c] = plane.normal;
            let h = (plane.d - a * x - b * y) / c;
            if h > z + 16. || h < z - 192. || h <= height {
                continue;
            }
            let v = &sec.surface_vertices[start..vertex];
            let point = |k: usize| sec.vertices[usize::from(v[k].vertex)];
            let [ax, ay, _] = point(0);
            for k in 2..v.len() {
                let [bx, by, _] = point(k - 1);
                let [cx, cy, _] = point(k);
                let det = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay);
                if det.abs() < 0.001 {
                    continue;
                }
                let u = ((x - ax) * (cy - ay) - (y - ay) * (cx - ax)) / det;
                let t = ((y - ay) * (bx - ax) - (x - ax) * (by - ay)) / det;
                if u >= -0.001 && t >= -0.001 && u + t <= 1.001 {
                    let uv = std::array::from_fn(|j| {
                        (1. - u - t) * v[0].lightmap_uv[j]
                            + u * v[k - 1].lightmap_uv[j]
                            + t * v[k].lightmap_uv[j]
                    });
                    height = h;
                    best = Some((h, sample(map, uv)));
                    break;
                }
            }
        }
        surface += usize::from(group.surface_count);
    }
    best
}

pub(in crate::scene3d) fn bounce(
    world: &World,
    maps: &[Lightmap],
    sector: usize,
    pos: Point,
) -> Option<Point> {
    let sec = world.level.sectors.get(sector)?;
    sector_bounce(sec, maps, pos).map(|(_, light)| light)
}

/// The texel under the boots can be black even beside a well-lit wall.
/// Approximate the second bounce at torso height from lights in this sector
/// only. It is low-frequency, loses colour on reflection and has no constant
/// term. A sealed, unlit sector stays black.
pub(in crate::scene3d) fn reflected(sec: &Sector, at: Point, strength: f32) -> Point {
    let mut irradiance = [0.; 3];
    for l in &sec.lights {
        if !matches!(l.light_type, 0 | 1 | 3)
            || !(112.0..=1280.).contains(&l.range)
            || l.intensity < 90.
        {
            continue;
        }
        let d = [
            at[0] - l.position[0],
            at[1] - l.position[1],
            at[2] + 66. - l.position[2],
        ];
        let dist = d[0].hypot(d[1]).hypot(d[2]);
        let falloff = (1. - dist / (l.range * 1.82)).max(0.);
        if falloff <= 0. {
            continue;
        }
        let mut energy = falloff * falloff * (l.intensity / 360.).min(1.35);
        if l.light_type == 1 {
            let cosine = d.iter().zip(l.direction).map(|(a, b)| a * b).sum::<f32>() / dist.max(1.);
            energy *= ((cosine - l.outer_cos) * 1.6 + 0.69).clamp(0., 1.);
        }
        let mean = l.colour.iter().sum::<f32>() / 3.;
        for (sum, c) in irradiance.iter_mut().zip(l.colour) {
            *sum += energy * (0.62 * c + 0.38 * mean).clamp(0., 255.) / 255.;
        }
    }
    // Compress overlapping lights; additional lamps cannot bleach a model.
    let peak = irradiance.iter().copied().fold(0., f32::max);
    irradiance.map(|v| 41. * strength.clamp(0., 1.4) * v / (0.34 + peak))
}

#[cfg(test)]
mod tests {
    #[test]
    fn reflection_comes_from_local_lights_only() {
        use super::*;
        let mut sector = Sector::default();
        assert_eq!(reflected(&sector, [0.; 3], 1.), [0.; 3]);
        sector.lights.push(vtm_formats::world::nil::Light {
            position: [20., -50., 93.],
            range: 425.,
            intensity: 410.,
            colour: [255., 157., 54.],
            ..Default::default()
        });
        let [r, g, b] = reflected(&sector, [0.; 3], 1.);
        assert!(r > g && g > b && b > 0. && r < 41.);
        assert_eq!(reflected(&sector, [2000.; 3], 1.), [0.; 3]);
        assert_eq!(reflected(&sector, [0.; 3], 0.), [0.; 3]);
    }
    #[test]
    fn coloured_light_is_bilinear_and_clamped() {
        use super::*;
        let l = Lightmap {
            width: 2,
            height: 2,
            cells: vec![0xf800, 0x07e0, 0x001f, 0xffff],
            ..Default::default()
        };
        assert_eq!(sample(&l, [0., -1.]), [255., 0., 0.]);
        assert_eq!(sample(&l, [1., 1.]), [255.; 3]);
        assert_eq!(sample(&l, [0.5, 0.5]), [127.5; 3]);
    }
}
