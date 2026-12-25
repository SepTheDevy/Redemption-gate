//! Project the original ground materials onto the two tactical maps.
//! A walkable surface is planar, so its world XY to UV mapping is affine.
use super::{Install, Pos};
use render::r2d::image::{UiImage, word_bgra};
use vtm_formats::{
    archive::Resource,
    nam::{self, LookupImages},
    text::read_lines,
    tga::{self, MipSettings, TextureMode, TextureOptions},
    world::nil::{Level, SurfaceVertex},
};

#[derive(Default)]
pub(super) struct Terrain {
    tiles: Vec<Option<Tile>>,
    surfaces: Vec<Option<Surface>>,
}
struct Surface {
    material: usize,
    origin: Pos,
    uv: [f32; 2],
    dx: [f32; 2],
    dy: [f32; 2],
}
struct Tile {
    pixels: Vec<u8>,
    side: [usize; 2],
}
impl Tile {
    fn open(install: &Install, name: &[u8]) -> Option<Self> {
        let (fs, res) = (&install.fs, &install.res);
        let mut scripts = |s: &[u8]| {
            Some(read_lines(
                &mut res.open_resource(fs, &Resource::Material(s))?.stream,
            ))
        };
        let mut images = LookupImages::new(fs, res, TextureMode::Bits16);
        let m = nam::resolve(name, &mut scripts, &mut images)?.material;
        let img = m.base.as_ref().or_else(|| m.frames.first())?;
        let data = crate::data::read_all(
            &mut res.open_resource(fs, &Resource::Texture(&img.name))?.stream,
        );
        let texture = tga::decode_texture(
            &data,
            TextureOptions {
                alpha4: false,
                nomip: false,
            },
            TextureMode::Bits16,
            &MipSettings::default(),
        )?;
        let level = texture.levels.get(1).or_else(|| texture.levels.first())?;
        let raw = UiImage::from_tga(level);
        let mut pixels = Vec::with_capacity((raw.width * raw.height) as usize);
        for y in 0..raw.height as i32 {
            for x in 0..raw.width as i32 {
                let [b, g, r, _] = word_bgra(raw.format, raw.get(x, y)?);
                pixels.push(((u16::from(r) + 2 * u16::from(g) + u16::from(b)) / 4) as u8);
            }
        }
        let mean =
            pixels.iter().map(|&v| u32::from(v)).sum::<u32>() as f32 / pixels.len().max(1) as f32;
        for q in &mut pixels {
            *q = ((f32::from(*q) - mean) * 1.8 + 155.).clamp(50., 245.) as u8;
        }
        Some(Self {
            pixels,
            side: [raw.width as usize, raw.height as usize],
        })
    }
}
impl Surface {
    fn new(material: usize, vertices: &[Pos], v: &[SurfaceVertex]) -> Option<Self> {
        let origin = *vertices.first()?;
        let uv = v.first()?.uv;
        for (i, p) in vertices.windows(2).enumerate().skip(1) {
            let (x, y) = (p[0][0] - origin[0], p[0][1] - origin[1]);
            let (a, b) = (p[1][0] - origin[0], p[1][1] - origin[1]);
            let det = x * b - y * a;
            if det.abs() < 0.001 {
                continue;
            }
            let s = |k: usize| v[i].uv[k] - uv[k];
            let t = |k: usize| v[i + 1].uv[k] - uv[k];
            return Some(Self {
                material,
                origin,
                uv,
                dx: std::array::from_fn(|k| (s(k) * b - t(k) * y) / det),
                dy: std::array::from_fn(|k| (t(k) * x - s(k) * a) / det),
            });
        }
        None
    }
}
impl Terrain {
    pub fn from_level(level: &Level, install: &Install, faces: &[super::nav::Face]) -> Self {
        let mut surfaces: Vec<_> = (0..faces.len()).map(|_| None).collect();
        let mut used = vec![false; level.materials.len()];
        for sector in &level.sectors {
            let mut first = 0;
            let materials = sector
                .groups
                .iter()
                .flat_map(|g| std::iter::repeat_n(g.material as usize, g.surface_count as usize));
            for (s, m) in sector.surfaces.iter().zip(materials) {
                let end = first + s.vertex_count as usize;
                let id = s.path_node as usize;
                if let Some(face) = faces.get(id)
                    && m < used.len()
                {
                    surfaces[id] =
                        Surface::new(m, &face.corners, &sector.surface_vertices[first..end]);
                    used[m] = true;
                }
                first = end;
            }
        }
        let tiles: Vec<_> = level
            .materials
            .iter()
            .zip(used)
            .map(|(name, yes)| if yes { Tile::open(install, name) } else { None })
            .collect();
        log::info!("Map uses {} mine materials", tiles.iter().flatten().count());
        Self { tiles, surfaces }
    }
    pub fn light(&self, index: usize, x: f32, y: f32) -> f32 {
        let Some(s) = self.surfaces.get(index).and_then(Option::as_ref) else {
            return 1.;
        };
        let Some(t) = &self.tiles[s.material] else {
            return 1.;
        };
        let coord = |k: usize| {
            let v = s.uv[k] + s.dx[k] * (x - s.origin[0]) + s.dy[k] * (y - s.origin[1]);
            (v * t.side[k] as f32).floor() as i32 as usize % t.side[k]
        };
        let idx = coord(0) + coord(1) * t.side[0];
        0.32 + f32::from(t.pixels[idx]) / 230.
    }
}
