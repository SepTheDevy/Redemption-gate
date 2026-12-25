//! The furniture of a level: what it tells about a room, how large it is, and how much of a picture it hides.
use super::Pos;
use super::plan::{along, cross, dot, sub};
use crate::game::{Assets, scene_record};
use crate::scene3d::{RENDER_DONTRENDER, mesh_model, template_render_flags};
use render::cast::Walls;
use std::collections::HashMap;
use std::rc::Rc;
use vtm_formats::{
    archive::Resource,
    nam::{self, LookupImages},
    nod::Nod,
    text::read_lines,
    tga::{self, TextureMode},
};
use vtm_game::services::codex::thing_type::{CONTAINER, PROP};
use vtm_game::world::{Install, Thing, World};

/// Parts of names with the word for the thing, and how much a picture gains by it.
const TELLING: &[(&str, &str, f32)] = &[
    ("altar", "altar", 2.),
    ("savecross", "cross", 1.),
    ("crossstand", "cross", 1.),
    ("reliquary", "altar", 1.5),
    ("saveankh", "ankh", 1.5),
    ("pew", "pews", 0.4),
    ("anvil", "anvil", 1.5),
    ("bellow", "anvil", 1.),
    ("smithytable", "anvil", 1.),
    ("stoker", "stove", 1.),
    ("coffin", "coffin", 1.),
    ("sarcophagus", "coffin", 1.),
    ("statue", "statue", 1.),
    ("gargoyle", "statue", 0.8),
    ("sculpture", "statue", 1.),
    ("sphinx", "statue", 1.5),
    ("suitofarmor", "armour", 0.6),
    ("armordisplay", "armour", 0.6),
    ("corpsecolumn", "column", 1.5),
    ("cfcolumn", "column", 0.4),
    ("bed", "bed", 1.),
    ("mattress", "bed", 0.6),
    ("barbench", "bar", 0.4),
    ("bartable", "bar", 0.6),
    ("keg", "bar", 0.4),
    ("cashregister", "counter", 1.),
    ("hbottles", "bar", 0.8),
    ("bench1", "bench", 0.2),
    ("bookstand", "books", 0.8),
    ("bookcase", "books", 0.3),
    ("disciplinetomestand", "books", 0.8),
    ("globe", "globe", 0.6),
    ("tapestry", "tapestry", 0.8),
    ("magiccurtain", "curtain", 1.),
    ("coatofarms", "arms", 0.4),
    ("boarhead", "trophy", 0.4),
    ("staghead", "trophy", 0.4),
    ("wolfhead", "trophy", 0.4),
    ("clock", "clock", 0.6),
    ("sofa", "sofa", 0.5),
    ("loveseat", "sofa", 0.5),
    ("desk", "desk", 0.8),
    ("snakecauldron", "cauldron", 1.5),
    ("guillotine", "rack", 1.5),
    ("hangingcage", "cage", 0.4),
    ("judascradle", "rack", 0.8),
    ("pillory", "rack", 0.8),
    ("torturetable", "rack", 0.8),
    ("bloodvats", "vats", 1.5),
    ("bloodanalyzer", "machine", 0.8),
    ("celseparater", "machine", 0.8),
    ("computerbox", "machine", 0.4),
    ("devnullrack", "screens", 1.5),
    ("labworkstation", "machine", 0.8),
    ("x_ray", "machine", 0.8),
    ("protonscreen", "screens", 0.8),
    ("crusher", "machine", 0.5),
    ("orsicube", "cube", 1.),
    ("vault", "vault", 1.),
    ("apparatus", "machine", 1.5),
    ("tree", "tree", 0.3),
    ("mushroom", "mushrooms", 0.8),
    ("cartempty", "cart", 0.5),
    ("cartfull", "cart", 0.5),
    ("mine_cart", "cart", 0.5),
    ("bus", "bus", 1.),
    ("car", "car", 1.),
    ("tractortrailer", "truck", 1.),
    ("skiff", "boat", 1.),
    ("phonebooth", "phone", 0.6),
    ("sign", "sign", 0.6),
];
/// Things that share a part of their name with something better, and pieces of broken ones.
const OTHERS: [&str; 11] = [
    "card",
    "_lid",
    "_wheel",
    "_axel",
    "desklamp",
    "streetlight",
    "sarcophagusbase",
    "tapestryrack",
    "toolcart",
    "labcart",
    "shoppingcart",
];

/// Things without a shape, which only the scripts use.
pub(super) fn unseen(name: &str) -> bool {
    name.starts_with("tracker_thing")
}

/// What a thing tells about its room, and how much a picture gains by it.
pub(super) fn telling(name: &str) -> Option<(&'static str, f32)> {
    if OTHERS.iter().any(|o| name.contains(o)) {
        return None;
    }
    let found = TELLING.iter().find(|(part, ..)| name.contains(part));
    found.map(|&(_, word, gain)| (word, gain))
}

/// Tables, statues, doors and chests, and no people or things to pick up.
pub(super) fn is_furniture(t: &Thing) -> bool {
    matches!(t.thing_type, PROP | CONTAINER)
}

pub(super) struct Prop {
    pub name: String,
    /// Width, depth and height along its own axes.
    pub size: Pos,
    /// Box around it as it stands in the level.
    pub lo: Pos,
    pub hi: Pos,
    /// Its outline from above, turned with it.
    pub corners: [[f32; 2]; 4],
}
impl Prop {
    /// `turn` holds the axes of the thing. The points are its own and do not know where it stands.
    fn new(name: &str, at: Pos, turn: [Pos; 3], points: &[Pos]) -> Option<Self> {
        let own = around(points.iter().copied())?;
        let [lo, hi] = around(points.iter().map(|p| stand(at, turn, *p)))?;
        let corners = [[0, 0], [1, 0], [1, 1], [0, 1]].map(|end| {
            // Of a thing on its side only the box around it is of use on a map.
            if turn[2][2].abs() < 0.9 {
                return [0, 1].map(|k| [lo, hi][end[k]][k]);
            }
            let p = stand(at, turn, [own[end[0]][0], own[end[1]][1], 0.]);
            [p[0], p[1]]
        });
        Some(Self {
            name: name.into(),
            size: sub(own[1], own[0]),
            lo,
            hi,
            corners,
        })
    }
    pub fn middle(&self) -> Pos {
        std::array::from_fn(|k| 0.5 * (self.lo[k] + self.hi[k]))
    }
    /// The middle of its underside.
    pub fn foot(&self) -> Pos {
        let [x, y, _] = self.middle();
        [x, y, self.lo[2]]
    }
}

/// A point of a thing where the thing stands.
fn stand(at: Pos, turn: [Pos; 3], p: Pos) -> Pos {
    (0..3).fold(at, |to, k| along(to, turn[k], p[k]))
}
/// The lowest and the highest corner of the box around some points.
fn around(mut points: impl Iterator<Item = Pos>) -> Option<[Pos; 2]> {
    let first = points.next()?;
    let ends = points.fold([first; 2], |[lo, hi], p| {
        [
            std::array::from_fn(|k| lo[k].min(p[k])),
            std::array::from_fn(|k| hi[k].max(p[k])),
        ]
    });
    ends.as_flattened()
        .iter()
        .all(|v| v.is_finite())
        .then_some(ends)
}

/// How a face hides what is behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Skin {
    /// Leaves and chains are mostly air. Halos and beams of light hide nothing.
    cover: f32,
    /// Drawn from behind as well.
    both: bool,
}
impl Skin {
    const SOLID: Self = Self {
        cover: 1.,
        both: false,
    };
}

/// Everything with a shape that the game draws and that no person is.
#[derive(Default)]
pub(super) struct Furniture {
    pub props: Vec<Prop>,
    shapes: Walls,
    /// One for every triangle of the shapes.
    skins: Vec<Skin>,
}

impl Furniture {
    pub fn load(install: &Install, assets: &mut Assets, world: &World) -> Self {
        let mut images = LookupImages::new(&install.fs, &install.res, TextureMode::Bits16);
        let mut known = HashMap::<Vec<u8>, Skin>::new();
        let (mut props, mut corners, mut skins) = (Vec::new(), Vec::new(), Vec::new());
        for t in world.things.iter().filter(|t| is_furniture(t)) {
            let hidden = template_render_flags(t) & RENDER_DONTRENDER != 0;
            if t.sector.is_none() || hidden || unseen(&t.tmpl) {
                continue;
            }
            let model = match &t.model {
                Some(name) => assets.model(install, name),
                None => {
                    let mesh = scene_record(world, t).and_then(|r| r.mesh.as_ref());
                    mesh.map(|m| Rc::new(mesh_model(m)))
                }
            };
            let Some(model) = model else { continue };
            let mut own = |m: usize| {
                model.materials.get(m).map_or(Skin::SOLID, |name| {
                    let skin = known.entry(name.to_ascii_lowercase());
                    *skin.or_insert_with(|| skin_of(install, &mut images, name))
                })
            };
            let faces = triangles(&model);
            let faces = faces.iter().map(|(m, t)| (own(*m), t)).collect::<Vec<_>>();
            let solid = faces.iter().filter(|(skin, _)| skin.cover > 0.);
            let mut points = solid.flat_map(|(_, t)| **t).collect::<Vec<_>>();
            if points.is_empty() {
                points = faces.iter().flat_map(|(_, t)| **t).collect();
            }
            props.extend(Prop::new(&t.tmpl, t.position, t.rotation, &points));
            for (skin, face) in faces.iter().filter(|(skin, _)| skin.cover > 0.) {
                corners.extend(face.map(|p| stand(t.position, t.rotation, p)));
                skins.push(*skin);
            }
        }
        Self {
            props,
            shapes: Walls::new(&corners),
            skins,
        }
    }

    /// The share of a view along a unit vector that the furniture leaves free.
    pub fn clear(&self, from: Pos, dir: Pos, far: f32) -> f32 {
        let (mut left, mut gone) = (1., 0.);
        while left > 0.02 && gone < far {
            let Some(hit) = self.shapes.hit(along(from, dir, gone), dir, far - gone) else {
                break;
            };
            let skin = self.skins[hit.triangle as usize];
            if hit.front || skin.both {
                left *= 1. - skin.cover;
            }
            gone += hit.distance + 0.5;
        }
        left
    }
    /// Whether nothing at all stands in the way.
    pub fn open(&self, from: Pos, dir: Pos, far: f32) -> bool {
        self.shapes.hit(from, dir, far).is_none()
    }
}

/// The faces of a model with the place of their material. Every one turns its front to where its corners look.
fn triangles(model: &Nod) -> Vec<(usize, [Pos; 3])> {
    let mut out = Vec::new();
    let (mut vertex, mut face) = (0, 0);
    for g in &model.groups {
        let vertices = model.vertices.get(vertex..vertex + usize::from(g.vertices));
        let faces = model.faces.get(face..face + usize::from(g.faces));
        vertex += usize::from(g.vertices);
        face += usize::from(g.faces);
        let (Some(vertices), Some(faces)) = (vertices, faces) else {
            break;
        };
        for f in faces {
            let [Some(a), Some(b), Some(c)] = f.map(|i| vertices.get(usize::from(i))) else {
                continue;
            };
            let looks = along(along(a.normal, b.normal, 1.), c.normal, 1.);
            let [a, mut b, mut c] = [a, b, c].map(|v| v.position);
            if dot(cross(sub(b, a), sub(c, a)), looks) < 0. {
                std::mem::swap(&mut b, &mut c);
            }
            out.push((usize::try_from(g.material).unwrap_or(usize::MAX), [a, b, c]));
        }
    }
    out
}

/// What a material hides. One that cannot be read hides everything.
fn skin_of(install: &Install, images: &mut LookupImages, name: &[u8]) -> Skin {
    let (fs, res) = (&install.fs, &install.res);
    let mut scripts = |s: &[u8]| {
        let mut file = res.open_resource(fs, &Resource::Material(s))?;
        Some(read_lines(&mut file.stream))
    };
    let Some(m) = nam::resolve(name, &mut scripts, images).map(|r| r.material) else {
        return Skin::SOLID;
    };
    let p = &m.props;
    let adds = |mode: u8| {
        let mode = nam::MODE_NAMES.get(usize::from(mode));
        mode.is_some_and(|m| matches!(*m, "rgb_add" | "full_add" | "lightvolume"))
    };
    let air = p.addblend || p.subblend || m.multi && adds(m.layers[0].mode);
    // The alpha of a metal tells where it shines.
    let holes = p.alpha && !p.specular && !p.envmap;
    let solid = || {
        let image = m.base.as_ref().or_else(|| m.frames.first())?;
        let mut file = res.open_resource(fs, &Resource::Texture(&image.name))?;
        let (_, dots) = tga::decode_rgba(&crate::data::read_all(&mut file.stream))?;
        let dots = dots.as_chunks::<4>().0;
        let solid = dots.iter().filter(|d| d[3] >= 128).count();
        Some(solid as f32 / dots.len().max(1) as f32)
    };
    Skin {
        cover: match (air, holes) {
            (true, _) => 0.,
            (_, true) => solid().unwrap_or(1.),
            _ => 1.,
        },
        both: p.twosided,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_tell_what_a_room_is_for() {
        let word = |name| telling(name).map(|(word, _)| word);
        assert_eq!(word("altar"), Some("altar"));
        assert_eq!(word("setitecoffinupright"), Some("coffin"));
        assert_eq!(word("policecarlondon"), Some("car"));
        assert_eq!(word("cartfull"), Some("cart"));
        assert_eq!(word("streetlightny"), None);
        assert_eq!(word("toolcart"), None);
        assert_eq!(word("labdesklamp2"), None);
        assert_eq!(word("coffin2_lid"), None);
        assert_eq!(word("barrel1"), None);
        assert_eq!(word("fourstagssign1"), Some("sign"));
    }

    #[test]
    fn a_turned_thing_keeps_its_size() {
        let points = [[0., 0., 0.], [20., 10., 0.], [0., 10., 30.]];
        // A quarter turn: what was along the first axis lies along the second one.
        let turn = [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]];
        let bed = Prop::new("bed", [100., 50., 5.], turn, &points).unwrap();
        assert_eq!(bed.size, [20., 10., 30.]);
        assert_eq!((bed.lo, bed.hi), ([90., 50., 5.], [100., 70., 35.]));
        assert_eq!(
            bed.corners,
            [[100., 50.], [100., 70.], [90., 70.], [90., 50.]]
        );
        assert_eq!(bed.foot(), [95., 60., 5.]);
        // On its side the outline is that of the box.
        let turn = [[0., 0., 1.], [0., 1., 0.], [-1., 0., 0.]];
        let fallen = Prop::new("bed", [0.; 3], turn, &points).unwrap();
        assert_eq!(fallen.size, [20., 10., 30.]);
        assert_eq!(
            fallen.corners,
            [[-30., 0.], [0., 0.], [0., 10.], [-30., 10.]]
        );
        assert!(Prop::new("nothing", [0.; 3], turn, &[]).is_none());
    }

    #[test]
    fn leaves_hide_a_part_of_the_view() {
        let across = |y: f32| [[-9., y, -9.], [9., y, -9.], [0., y, 9.]];
        let skins = vec![
            Skin {
                cover: 0.25,
                both: true,
            },
            Skin::SOLID,
        ];
        let things = Furniture {
            props: Vec::new(),
            shapes: Walls::new(&[across(10.), across(20.)].concat()),
            skins,
        };
        let there = [0., 1., 0.];
        assert_eq!(things.clear([0.; 3], there, 5.), 1.);
        assert_eq!(things.clear([0.; 3], there, 15.), 0.75);
        assert_eq!(things.clear([0.; 3], there, 30.), 0.);
        // The solid one is seen from the front only.
        assert_eq!(things.clear([0., 30., 0.], [0., -1., 0.], 30.), 0.75);
        assert!(things.open([0.; 3], there, 9.) && !things.open([0.; 3], there, 11.));
    }

    #[test]
    fn the_corners_of_a_model_tell_its_front() {
        let vertex = |x: f32, y: f32| vtm_formats::nod::Vertex {
            position: [x, y, 0.],
            normal: [0., 0., 1.],
            uv: [0.; 2],
            weight: 1.,
            bone: 0,
        };
        let group = |material| vtm_formats::nod::Group {
            material,
            faces: 1,
            vertices: 3,
            min_vertices: 0,
            word: 0,
            bone: 0,
            mesh: 0,
        };
        let model = Nod {
            version: 0,
            materials: Vec::new(),
            flags: 0,
            bounds: [0.; 6],
            bones: Vec::new(),
            mesh_names: Vec::new(),
            vertices: [0., 5., 0., 5.]
                .iter()
                .zip([0., 0., 5., 5.])
                .chain([1., 6.].iter().zip([1., 1.]))
                .map(|(x, y)| vertex(*x, y))
                .collect(),
            lod: None,
            // The numbers of a group begin at its own first corner. The first face is wound the wrong way.
            faces: vec![[0, 2, 1], [0, 2, 1]],
            groups: vec![group(4), group(-1)],
        };
        let faces = triangles(&model);
        assert_eq!(faces[0].0, 4);
        assert_eq!(faces[0].1, [[0., 0., 0.], [5., 0., 0.], [0., 5., 0.]]);
        assert_eq!(faces[1].0, usize::MAX);
        assert_eq!(faces[1].1[0], [5., 5., 0.]);
        for (_, [a, b, c]) in faces {
            assert!(cross(sub(b, a), sub(c, a))[2] > 0.);
        }
    }
}
