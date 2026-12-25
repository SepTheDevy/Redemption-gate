//! Everything in a level that shines: the lit windows, lamps, signs and screens painted on its walls, the wedges of
//! light painted into its air, and the lamps, flames and signs that stand in it as things. The game draws them bright
//! and lets most of them light nothing. This module finds them while a level loads, so that each can become a light.
//!
//! It reads the level, its materials and their pictures and needs no graphics card. The same level always gives the
//! same list, the light that matters most first. [`table`] decides which pictures are lights, [`picture`] measures how
//! much light they give, [`cluster`] finds the faces that make up one light, [`boxes`] leaves out what is shut in behind
//! a window, and [`beams`] does for the wedges what `cluster` does for the walls. [`mod@things`] finds the lights that
//! stand in the level, and [`effects`] measures their flames.

mod beams;
mod boxes;
mod cluster;
mod effects;
mod files;
mod picture;
#[cfg(test)]
mod survey;
mod table;
#[cfg(test)]
mod tests;
mod things;

use std::collections::HashMap;
use std::rc::Rc;

use vtm_formats::archive::Resource;
use vtm_formats::nam::{self, ImageRef, LayerSource, MODE_NAMES, Material};
use vtm_formats::text::read_lines;
use vtm_formats::tga::{self, PixelFormat, TextureOptions};
use vtm_formats::world::nil::{Group, Level, Lightmap, Sector, Surface, SurfaceVertex};
use vtm_game::world::{Install, World};

use super::{
    GROUP_NO_BACKFACE, GROUP_NOT_NORMAL, GROUP_REFLECTIVE, GROUP_SKY_WINDOW, dot, f64v, len,
    lightmap, sub,
};
use crate::data::read_all;
use crate::game::Assets;
use beams::Wedges;
use boxes::Boxes;
use cluster::{Cells, Face, Floor, cross};
use files::Files;
use picture::Picture;
use table::Entry;

pub(crate) use things::things;

/// Game units in a metre.
const METRE: f64 = 55.0;

/// A face that is drawn darker than this has its light switched off. Linear: about 16 of the 255 steps of a picture.
const DIM: f64 = 0.004;

/// A light next to one of the same material is only an echo of it if it shows less than this share of its light.
const ECHO: f64 = 0.25;

/// A face without baked light is drawn as bright as its picture if its corners are at least this white, of 255.
const WHITE: f64 = 200.0;

/// This far from the nearest floor a light matters half as much as next to it.
const HIGH: f64 = 10.0 * METRE;

/// How brightly the light of a room shows a part of a thing, about as brightly as it shows the walls.
const ROOM_LIGHT: f64 = 0.25;

/// Which kind of light a glowing surface is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum PanelKind {
    Lamp,
    Flame,
    Neon,
    Screen,
    Window,
    StainedGlass,
    Lava,
    Blood,
    Alchemy,
    /// Runes, seals and pulsing ornaments that glow by magic.
    Sigil,
    /// A wedge of light in the air. It is no lamp by itself: it tells where light falls into a room. The ray of a laser
    /// that stands in a level as a thing has this kind too.
    Beam,
    Other,
}

/// One light that a level shows. Lengths are in game units.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Panel {
    /// The middle of the light, weighted by brightness. It can lie in the dark wall between the windows of a row, or
    /// inside the body of a sign that shines to all sides: whoever puts a lamp there must not let that wall or that body
    /// shade it. For a wedge of light in the air, the middle of the opening it comes from.
    pub centre: [f64; 3],
    /// The way it shines, of length 1. If it is `round`, only the direction in which it is thinnest.
    pub normal: [f64; 3],
    /// It shines to all sides: a bulb, a flame or a sign that is seen from both sides.
    pub round: bool,
    /// The direction of its longer side, of length 1 and across `normal`.
    pub axis: [f64; 3],
    /// Half its size along `axis`, and across it in the plane of the light.
    pub half: [f64; 2],
    /// The part of the surface that really shines, in square metres. All sides of a `round` light count.
    pub area: f64,
    /// The colour that the game shows, linear, with the brightest channel at 1: that of the picture in the light that is
    /// baked into the level. A part of a thing that only the light of the room shows has the colour of its picture.
    pub colour: [f32; 3],
    /// How bright the shining part of the picture is, linear, 0 to 1.
    pub power: f32,
    /// How brightly the game draws it, linear: 1 with its own light, less with light baked into the level. 0 for a part
    /// of a thing that only the light of the room shows.
    pub drawn: f32,
    /// How far a wedge of light in the air runs along `normal`; 0 for all others, also for a laser.
    pub reach: f64,
    /// How far it is from the nearest floor that people walk on; 0 in a level without any.
    pub floor: f64,
    /// The style of the material, which makes the light pulse or flicker. A flame has none.
    pub style: Option<u8>,
    pub kind: PanelKind,
    /// The material in lower case, or the particle effect or halo of a thing.
    pub material: String,
    pub sector: usize,
}

impl Panel {
    /// How much light it gives: area in square metres times brightness.
    pub(crate) fn strength(&self) -> f64 {
        self.area * f64::from(self.power)
    }

    /// How much it matters to the picture: the light that the game shows of it, less the farther it is from the floor.
    pub(crate) fn weight(&self) -> f64 {
        let drawn = if self.drawn > 0.0 {
            f64::from(self.drawn)
        } else {
            ROOM_LIGHT
        };
        self.strength() * drawn / (1.0 + (self.floor / HIGH).powi(2))
    }

    /// The colour that the game shows, as bright as it shows it.
    fn seen(&self) -> [f64; 3] {
        let bright = f64::from(self.power) * f64::from(self.drawn);
        self.colour.map(|c| f64::from(c) * bright)
    }

    /// Takes the colour and the brightness that lava has over its bed. It only strengthens the light that is there: each
    /// of its two layers adds its picture times what lies below. The game multiplies stored colours, which behave like
    /// the square root of light, and shows nothing brighter than white.
    fn strengthen(&mut self, bed: &Panel) {
        let (own, bed) = (self.seen(), bed.seen());
        let seen: [f64; 3] = std::array::from_fn(|i| {
            let stored = bed[i].sqrt() * (1.0 + own[i].sqrt()).powi(2);
            stored.min(1.0).powi(2)
        });
        let bright = brightest(seen);
        self.colour = seen.map(|c| (c / bright.max(f64::MIN_POSITIVE)) as f32);
        self.power = bright as f32;
    }

    /// How far a point is from the nearest point of the light.
    pub(crate) fn distance(&self, at: [f64; 3]) -> f64 {
        let to = sub(at, self.centre);
        let across = cross(self.normal, self.axis);
        let [a, b] = [(self.axis, self.half[0]), (across, self.half[1])]
            .map(|(side, half)| (dot(to, side).abs() - half).max(0.0));
        len([a, b, dot(to, self.normal)])
    }
}

/// A light that stands in the level as a thing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Glowing {
    /// Its index in [`World::things`], and its template.
    pub thing: usize,
    pub template: String,
    /// How many things this light stands for: the candles of a chandelier are one.
    pub count: usize,
    pub panel: Panel,
}

/// A light of a level, and what the looks call it: its material, or the template of the thing it stands in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shining {
    pub name: String,
    pub panel: Panel,
}

/// Everything in a level that shines, on its walls and as things. What matters most of each comes first.
pub(crate) fn shining(install: &Install, assets: &mut Assets, world: &World) -> Vec<Shining> {
    let walls = panels(install, world).into_iter().map(|panel| Shining {
        name: panel.material.clone(),
        panel,
    });
    let standing = things(install, assets, world).into_iter().map(|t| Shining {
        name: t.template.to_ascii_lowercase(),
        panel: t.panel,
    });
    walls.chain(standing).collect()
}

/// The mean colour of every material of a level as linear light, in the order of its list. `None` for one without a
/// picture.
pub(crate) fn paint(install: &Install, world: &World) -> Vec<Option<[f32; 3]>> {
    let mut reader = Reader::new(install);
    let materials = world.level.materials.iter();
    materials
        .map(|name| reader.paint(&name.to_ascii_lowercase()))
        .collect()
}

/// The lights painted on the walls of a level and into its air. Those that matter most come first.
pub(crate) fn panels(install: &Install, world: &World) -> Vec<Panel> {
    let level = &world.level;
    let mut reader = Reader::new(install);
    let day = super::atmosphere::Place::at(world).prague_day();
    walls(level, day, &mut |material, unlit| {
        reader.source(&level.materials[material], unlit)
    })
}

/// What a material gives to all lights made of it.
#[derive(Clone, Debug, PartialEq)]
struct Light {
    kind: PanelKind,
    style: Option<u8>,
    material: String,
}

/// A material that gives off light.
struct Source {
    light: Rc<Light>,
    picture: Picture,
    gate: Gate,
    /// A part of a thing that is made of it is as bright as its picture, whatever the light of the room.
    own: bool,
    /// Its faces are seen from both sides.
    open: bool,
}

/// What decides how brightly the game draws a glowing face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gate {
    /// Nothing: always as bright as its picture.
    Full,
    /// The light that the level has baked into its lightmaps, or into its corners if it has none.
    Baked,
    /// The colour of its corners.
    Corners,
    /// The alpha of its corners.
    Alpha,
}

impl Gate {
    /// How much of the red, green and blue light of its picture a face with these lightmaps and corners shows, linear.
    fn drawn(self, maps: &[&Lightmap], corners: &[SurfaceVertex]) -> [f64; 3] {
        let share = |light: [f64; 3]| light.map(|c| (c / 255.0).min(1.0).powi(2));
        match self {
            Gate::Full => [1.0; 3],
            Gate::Baked if !maps.is_empty() => {
                let spots = spots(corners);
                let mut sum = [0.0; 3];
                for &at in &spots {
                    for (sum, c) in sum.iter_mut().zip(share(lit(maps, at))) {
                        *sum += c;
                    }
                }
                sum.map(|c| c / spots.len() as f64)
            }
            Gate::Baked | Gate::Corners => share(baked(corners)),
            Gate::Alpha => share([channel(corners, 24); 3]),
        }
    }
}

/// Places spread over a face, in its lightmaps: the middle, and two on the way to each corner.
fn spots(corners: &[SurfaceVertex]) -> Vec<[f64; 2]> {
    let corners: Vec<_> = corners
        .iter()
        .map(|c| c.lightmap_uv.map(f64::from))
        .collect();
    let count = corners.len().max(1) as f64;
    let middle: [f64; 2] =
        std::array::from_fn(|i| corners.iter().map(|c| c[i]).sum::<f64>() / count);
    let part =
        |c: &[f64; 2], part: f64| std::array::from_fn(|i| middle[i] + (c[i] - middle[i]) * part);
    std::iter::once(middle)
        .chain(corners.iter().flat_map(|c| [part(c, 0.4), part(c, 0.8)]))
        .collect()
}

/// The light that lightmaps give together at one place, in steps of 255.
fn lit(maps: &[&Lightmap], at: [f64; 2]) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for map in maps {
        let [x, y] = [(at[0], map.width), (at[1], map.height)].map(|(at, size)| {
            ((at * f64::from(size)) as usize).min(usize::from(size).saturating_sub(1))
        });
        let cell = map.cells.get(x + y * usize::from(map.width));
        let light = lightmap::expand(cell.copied().unwrap_or_default());
        for (sum, light) in sum.iter_mut().zip(light) {
            *sum += f64::from(light);
        }
    }
    sum
}

/// The mean of one channel over the corners of a face.
fn channel(corners: &[SurfaceVertex], shift: u32) -> f64 {
    let sum: u32 = corners.iter().map(|c| c.colour >> shift & 255).sum();
    f64::from(sum) / corners.len().max(1) as f64
}

fn baked(corners: &[SurfaceVertex]) -> [f64; 3] {
    [16, 8, 0].map(|shift| channel(corners, shift))
}

fn brightest(colour: [f64; 3]) -> f64 {
    colour.into_iter().fold(0.0, f64::max)
}

/// Walls of a group with one of these flags are not drawn as they are: the sky, mirrors and plain volumes.
pub(super) const HIDDEN: u32 = GROUP_SKY_WINDOW | GROUP_REFLECTIVE | GROUP_NOT_NORMAL;

/// The polygons of a level, each with the number of its sector.
pub(super) fn faces(
    level: &Level,
) -> impl Iterator<Item = (usize, &Sector, &Group, &Surface, &[SurfaceVertex])> {
    level.sectors.iter().enumerate().flat_map(|(i, s)| {
        let groups = s
            .groups
            .iter()
            .flat_map(|g| std::iter::repeat_n(g, usize::from(g.surface_count)));
        let mut first = 0;
        s.surfaces.iter().zip(groups).filter_map(move |(face, g)| {
            let end = first + usize::from(face.vertex_count);
            let corners = s.surface_vertices.get(first..end);
            first = end;
            corners.map(|corners| (i, s, g, face, corners))
        })
    })
}

/// The floors of a level that people walk on.
fn floors(level: &Level) -> Vec<Floor> {
    faces(level)
        .filter(|(.., face, _)| face.path_node >= 0)
        .map(|(_, s, _, _, corners)| Floor::new(corners.iter().filter_map(|c| place(s, c))))
        .collect()
}

/// The lights on the faces of a level. `source` gives the light of a material by its index and is told whether the
/// level shows it somewhere as bright as its picture.
fn walls(
    level: &Level,
    day: bool,
    source: &mut dyn FnMut(usize, bool) -> Option<Rc<Source>>,
) -> Vec<Panel> {
    // `None` for a material that no face uses.
    let mut used = vec![None; level.materials.len()];
    for (_, _, g, _, corners) in faces(level) {
        if g.flags & HIDDEN != 0 {
            continue;
        }
        if let Some(unlit) = usize::try_from(g.material)
            .ok()
            .and_then(|m| used.get_mut(m))
        {
            let white = g.lightmaps.is_empty()
                && baked(corners).into_iter().fold(f64::MAX, f64::min) >= WHITE;
            *unlit = Some(white || *unlit == Some(true));
        }
    }
    let sources: Vec<_> = used
        .into_iter()
        .enumerate()
        .map(|(m, unlit)| source(m, unlit?))
        .collect();
    let mut cells = Cells::default();
    let mut wedges = Wedges::default();
    let mut boxes = Boxes::default();
    for (sector, s, g, face, corners) in faces(level) {
        let Ok(material) = usize::try_from(g.material) else {
            continue;
        };
        let Some(source) = sources.get(material).and_then(Option::as_deref) else {
            continue;
        };
        let kind = source.light.kind;
        // By day a street window is only a picture of a lit room.
        let picture_only = day && matches!(kind, PanelKind::Window | PanelKind::StainedGlass);
        if picture_only || g.flags & HIDDEN != 0 {
            continue;
        }
        let points: Option<Vec<_>> = corners.iter().map(|c| place(s, c)).collect();
        let (Some(points), Some(plane)) = (points, s.planes.get(usize::from(face.plane))) else {
            continue;
        };
        let normal = f64v(plane.normal);
        if kind.flat() {
            boxes.add(&source.light, &points, normal);
        }
        let maps = g.lightmaps.iter().filter_map(|l| {
            let index = usize::try_from(l.index).ok()?;
            level.lightmaps.get(index)
        });
        let drawn = source.gate.drawn(&maps.collect::<Vec<_>>(), corners);
        let picture = source.picture.all();
        let seen = std::array::from_fn(|i| f64::from(picture.rgb[i] / picture.flow) * drawn[i]);
        if brightest(seen) < DIM {
            continue;
        }
        let uv: Vec<_> = corners.iter().map(|c| c.uv.map(f64::from)).collect();
        let face = Face {
            points: &points,
            uv: &uv,
            normal,
            drawn,
            open: source.open || g.flags & GROUP_NO_BACKFACE != 0,
            sector,
        };
        if kind == PanelKind::Beam {
            wedges.add(material, &face, baked(corners));
        } else {
            cells.add(material, source, &face);
        }
    }
    let floors = floors(level);
    let mut out: Vec<Panel> = cells
        .lights(&sources, &floors)
        .iter()
        .filter_map(|(light, blob)| blob.panel(light))
        .filter(|p| !(p.kind.flat() && boxes.shut(p)))
        .chain(wedges.panels(&sources))
        .collect();
    for p in &mut out {
        p.floor = cluster::nearest(&floors, p.centre);
    }
    drop_beds(&mut out);
    out.sort_by(foremost);
    drop_echoes(&mut out);
    out
}

/// A glowing liquid is painted over a bright bed. Both are one light.
fn drop_beds(panels: &mut Vec<Panel>) {
    let (mut liquids, mut others): (Vec<_>, Vec<_>) =
        panels.drain(..).partition(|p| p.kind.liquid());
    let below = |bed: &Panel, l: &Panel| {
        bed.normal[2] >= 0.9
            && (0.0..METRE).contains(&(l.centre[2] - bed.centre[2]))
            && l.distance(bed.centre) < METRE
    };
    for l in liquids.iter_mut().filter(|l| l.kind == PanelKind::Lava) {
        if let Some(bed) = others.iter().find(|bed| below(bed, l)) {
            l.strengthen(bed);
        }
    }
    others.retain(|bed| !liquids.iter().any(|l| below(bed, l)));
    panels.append(&mut liquids);
    panels.append(&mut others);
}

/// Many windows are flat boxes on the wall whose narrow sides and dark back show the same picture. They belong to the
/// light of the front.
fn drop_echoes(panels: &mut Vec<Panel>) {
    let seen = |p: &Panel| p.strength() * f64::from(p.drawn);
    let mut kept: Vec<Panel> = Vec::with_capacity(panels.len());
    for p in panels.drain(..) {
        let echo = p.kind.flat()
            && kept.iter().any(|k| {
                k.material == p.material
                    && seen(&p) < ECHO * seen(k)
                    && k.distance(p.centre) < 0.5 * METRE
            });
        if !echo {
            kept.push(p);
        }
    }
    *panels = kept;
}

impl PanelKind {
    fn liquid(self) -> bool {
        matches!(self, Self::Lava | Self::Blood | Self::Alchemy)
    }
}

/// The place of a corner in the level.
fn place(sector: &Sector, corner: &SurfaceVertex) -> Option<[f64; 3]> {
    let at = sector.vertices.get(usize::from(corner.vertex))?;
    Some(f64v(*at))
}

/// The order of the lists: what matters most first, and by place among equals.
fn foremost(a: &Panel, b: &Panel) -> std::cmp::Ordering {
    let place = |p: &Panel, i: usize| p.centre[i];
    b.weight()
        .total_cmp(&a.weight())
        .then_with(|| {
            (0..3).fold(std::cmp::Ordering::Equal, |o, i| {
                o.then(place(a, i).total_cmp(&place(b, i)))
            })
        })
        .then_with(|| a.material.cmp(&b.material))
}

/// Reads materials and measures their pictures, each of them once.
struct Reader<'a> {
    files: Files<'a>,
    known: HashMap<(Vec<u8>, bool), Option<Rc<Source>>>,
}

impl<'a> Reader<'a> {
    fn new(install: &'a Install) -> Self {
        Self {
            files: Files::new(install),
            known: HashMap::new(),
        }
    }

    /// The light of a material, if it gives any. `unlit` says that the level draws it as bright as its picture, which
    /// marks a light that nothing else gives away.
    fn source(&mut self, name: &[u8], unlit: bool) -> Option<Rc<Source>> {
        let key = (name.to_ascii_lowercase(), unlit);
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        let found = self.read(&key.0, unlit).map(Rc::new);
        self.known.insert(key, found.clone());
        found
    }

    fn material(&mut self, name: &[u8]) -> Option<Material> {
        let mut scripts = |script: &[u8]| {
            let mut file = self.files.open(&Resource::Material(script))?;
            Some(read_lines(&mut file))
        };
        Some(nam::resolve(name, &mut scripts, &mut Named)?.material)
    }

    /// The head and the texels of a picture.
    fn pixels(&mut self, image: &ImageRef) -> Option<(tga::Header, Vec<u8>)> {
        let mut file = self.files.open(&Resource::Texture(&image.name))?;
        tga::decode_rgba(&read_all(&mut file))
    }

    /// The mean colour of a material, from its first picture.
    fn paint(&mut self, name: &[u8]) -> Option<[f32; 3]> {
        let m = self.material(name)?;
        let layers = m.layers.iter().take(m.layer_count);
        let mut layers = layers.filter_map(|l| match &l.source {
            LayerSource::Image(image) => Some(image),
            _ => None,
        });
        let image = m.base.as_ref().or_else(|| layers.next())?;
        let (_, rgba) = self.pixels(image)?;
        picture::mean(&rgba, m.props.masked)
    }

    fn read(&mut self, name: &[u8], unlit: bool) -> Option<Source> {
        let material = String::from_utf8_lossy(name).into_owned();
        let entry = table::entry(&material);
        if entry == Entry::Dark {
            return None;
        }
        let m = self.material(name)?;
        let shown = shown(&m)?;
        let (kind, part) = match entry {
            Entry::Lit(kind, part) => (kind, part),
            // An unlisted picture needs a hint that it is a light, and has to look like one.
            _ => {
                let kind = table::guess(&material);
                if !shown.marked && !(unlit && kind.is_some()) {
                    return None;
                }
                (kind.unwrap_or(PanelKind::Other), table::Part::Whole)
            }
        };
        let (header, rgba) = self.pixels(shown.image)?;
        let (width, height) = (header.width.into(), header.height.into());
        let picture = Picture::new(width, height, &rgba, part, shown.cut_out)
            .filter(|p| entry != Entry::Unlisted || p.looks_lit())?;
        Some(Source {
            light: Rc::new(Light {
                kind,
                style: m.glow_style.or((m.flicker != 0).then_some(m.flicker)),
                material,
            }),
            picture,
            gate: shown.gate,
            own: shines_on_things(&m, shown.gate, header.depth != 24),
            open: m.props.twosided,
        })
    }
}

/// Stands in for the pictures while a material is read: they are named, not opened, because only a few of them shine.
struct Named;

impl nam::Images for Named {
    fn request(&mut self, _: &[u8], _: TextureOptions) -> Option<PixelFormat> {
        Some(PixelFormat::Argb8888)
    }
}

/// The picture of a material that shines.
struct Shown<'a> {
    image: &'a ImageRef,
    gate: Gate,
    /// Its clear parts are not drawn. A picture without alpha has none.
    cut_out: bool,
    /// The material itself says that it shines.
    marked: bool,
}

/// Whether the game draws a part of a thing that is made of this material as bright as its picture. It draws a model in
/// one mode only, in which a mask or an `alpha` channel wins over the mark for full light: such a part is as bright as
/// the room makes it.
fn shines_on_things(m: &Material, gate: Gate, alpha: bool) -> bool {
    let mut m = m.clone();
    // The pictures were only named while the material was read, so this is not known before.
    m.props.alpha = alpha;
    match m.base_mode() {
        Some(mode) => MODE_NAMES.get(usize::from(mode)) == Some(&"fullbright"),
        None => gate == Gate::Full,
    }
}

/// Finds the picture that gives the light: the glow layer if there is one, else the picture that is added to the scene
/// or drawn without the light of the level, else the plain picture.
fn shown(m: &Material) -> Option<Shown<'_>> {
    if let Some(image) = &m.glow {
        return Some(Shown {
            image,
            gate: Gate::Full,
            cut_out: false,
            marked: true,
        });
    }
    if m.multi {
        return m.layers.iter().take(m.layer_count).find_map(|layer| {
            let LayerSource::Image(image) = &layer.source else {
                return None;
            };
            let gate = match *MODE_NAMES.get(usize::from(layer.mode))? {
                "fullbright" | "glow" | "solidglow" | "full_modplusdest" => Gate::Full,
                "rgb_add" => Gate::Corners,
                "full_add" | "lightvolume" => Gate::Alpha,
                _ => return None,
            };
            Some(Shown {
                image,
                gate,
                cut_out: false,
                marked: true,
            })
        });
    }
    let p = &m.props;
    Some(Shown {
        image: m.base.as_ref()?,
        gate: match (p.addblend, p.fullylit) {
            (true, _) => Gate::Corners,
            (_, true) => Gate::Full,
            _ => Gate::Baked,
        },
        cut_out: !p.addblend,
        marked: p.fullylit || p.addblend,
    })
}
