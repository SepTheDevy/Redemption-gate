//! The walls of a level together with the light that was painted on them.
use super::{Point, World, probe};
use render::cast::{Hit, Walls};
use vtm_formats::world::nil::Lightmap;

pub(crate) struct Painted {
    pub walls: Walls,
    pub corners: Vec<Point>,
    pub faces: Vec<Face>,
    pub groups: Vec<Group>,
    maps: Vec<Lightmap>,
}
pub(crate) struct Face {
    /// Place in `groups`.
    pub group: u32,
    uv: [[f32; 2]; 3],
}
pub(crate) struct Group {
    /// Place in the level's list of materials.
    pub material: u32,
    /// Places in `maps`. Their light adds up.
    maps: Vec<u32>,
}

impl Painted {
    pub fn new(w: &World) -> Self {
        let level = &w.level;
        let solid = level
            .materials
            .iter()
            .map(|m| {
                let name = m.to_ascii_lowercase();
                let name = name.rsplit(|c| matches!(c, b'/' | b'\\')).next();
                !matches!(
                    name,
                    Some(b"lightvolume" | b"cobwebs" | b"hangingmoss" | b"judithwater")
                )
            })
            .collect::<Vec<_>>();
        let (mut corners, mut faces, mut groups) = (Vec::new(), Vec::new(), Vec::new());
        for s in &level.sectors {
            let (mut vertex, mut surface) = (0, 0);
            for g in &s.groups {
                let drawn = g.flags & (0x200 | 0x0800_0000) == 0
                    && solid.get(g.material as usize).is_some_and(|s| *s);
                // Patterns ten to fifteen and from twenty-four on leave their light switched off.
                let maps = g.lightmaps.iter().filter_map(|l| {
                    let shown = matches!(l.reserved, 0..10 | 16..24);
                    let index = u32::try_from(l.index).ok().filter(|_| shown)?;
                    ((index as usize) < level.lightmaps.len()).then_some(index)
                });
                groups.push(Group {
                    material: g.material as u32,
                    maps: maps.collect(),
                });
                for face in &s.surfaces[surface..surface + usize::from(g.surface_count)] {
                    let v = &s.surface_vertices[vertex..vertex + usize::from(face.vertex_count)];
                    vertex += v.len();
                    if !drawn {
                        continue;
                    }
                    for k in 2..v.len() {
                        let fan = [v[0], v[k - 1], v[k]];
                        corners.extend(fan.map(|v| s.vertices[usize::from(v.vertex)]));
                        faces.push(Face {
                            group: groups.len() as u32 - 1,
                            uv: fan.map(|v| v.lightmap_uv),
                        });
                    }
                }
                surface += usize::from(g.surface_count);
            }
        }
        Self {
            walls: Walls::new(&corners),
            corners,
            faces,
            groups,
            maps: level.lightmaps.clone(),
        }
    }

    /// Walls of one material without any light on them.
    #[cfg(test)]
    pub fn bare(corners: Vec<Point>) -> Self {
        let face = |_| Face {
            group: 0,
            uv: [[0.; 2]; 3],
        };
        Self {
            walls: Walls::new(&corners),
            faces: corners.as_chunks::<3>().0.iter().map(face).collect(),
            corners,
            groups: vec![Group {
                material: 0,
                maps: Vec::new(),
            }],
            maps: Vec::new(),
        }
    }

    /// Light painted at a point of a wall, as light and not as a colour on the screen.
    pub fn light(&self, hit: &Hit, at: Point) -> Point {
        let i = hit.triangle as usize;
        let [a, b, c] = std::array::from_fn(|k| self.corners[i * 3 + k]);
        let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(at, a));
        let (bb, bc, cc) = (dot(ab, ab), dot(ab, ac), dot(ac, ac));
        let (pb, pc) = (dot(ap, ab), dot(ap, ac));
        let area = (bb * cc - bc * bc).max(1e-9);
        let v = ((cc * pb - bc * pc) / area).clamp(0., 1.);
        let w = ((bb * pc - bc * pb) / area).clamp(0., 1. - v);
        let face = &self.faces[i];
        let uv = std::array::from_fn(|k| {
            face.uv[0][k] * (1. - v - w) + face.uv[1][k] * v + face.uv[2][k] * w
        });
        let mut sum = [0.; 3];
        for map in &self.groups[face.group as usize].maps {
            let map = &self.maps[*map as usize];
            for (s, c) in sum.iter_mut().zip(probe::sample(map, uv)) {
                *s += c / 255.;
            }
        }
        sum.map(|c| c.min(1.) * c.min(1.))
    }
}

fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A floor of ten metres with one lightmap, dark on the left and white on the right.
    fn floor(map: Lightmap) -> Painted {
        let corners = vec![
            [0., 0., 0.],
            [550., 0., 0.],
            [550., 550., 0.],
            [0., 0., 0.],
            [550., 550., 0.],
            [0., 550., 0.],
        ];
        let uv = |p: &Point| [p[0] / 550., p[1] / 550.];
        Painted {
            walls: Walls::new(&corners),
            faces: corners
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| Face {
                    group: 0,
                    uv: [uv(&t[0]), uv(&t[1]), uv(&t[2])],
                })
                .collect(),
            corners,
            groups: vec![Group {
                material: 0,
                maps: vec![0],
            }],
            maps: vec![map],
        }
    }

    #[test]
    fn paint_is_read_as_light() {
        let map = Lightmap {
            width: 2,
            height: 1,
            cells: vec![0, 0xffff],
            ..Default::default()
        };
        let floor = floor(map);
        // Half way along the paint is half as bright on the screen and a quarter as light.
        let hit = floor
            .walls
            .hit([275., 100., 50.], [0., 0., -1.], 90.)
            .unwrap();
        let [r, ..] = floor.light(&hit, [275., 100., 0.]);
        assert!((r - 0.25).abs() < 0.01, "{r}");
    }
}
