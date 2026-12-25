//! One level as the atlas sees it: the loaded world with its lights, the walk map, and every face with what it is
//! made of.
use super::things::{Furniture, is_furniture};
use super::{Job, METRE, Pos, distance, openings, openings::Opening, rooms, spots};
use crate::game::Assets;
use crate::gate::{chronicle, lighting, nav, places, prague};
use crate::scene3d::atmosphere::{self, Label, Look, Place};
use crate::scene3d::glow;
use render::{
    atmosphere::{Interior, Source},
    cast::Walls,
};
use std::sync::Arc;
use vtm_formats::world::nil::Level;
use vtm_game::world::{Install, Thing, World, orient};

/// What a face means for the light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Plain,
    /// The sky, or the black nothing behind a stage set.
    Void,
    Water,
    Glass,
    /// Shop fronts, signs and posters.
    Front,
    /// Glowing tubes and tiles of a ceiling or a wall.
    Panel,
}

/// Flags of a group of faces.
const SKY: u32 = 0x200;
/// Grates and panes that are seen from both sides. Light and camera pass them.
const THIN: u32 = 0x0800_0000;

impl Kind {
    pub fn of(material: &str, flags: u32) -> Self {
        let any = |parts: &[&str]| parts.iter().any(|p| material.contains(p));
        if flags & SKY != 0 || material == "black" || material.is_empty() {
            Self::Void
        } else if atmosphere::water_material(material) {
            Self::Water
        } else if any(&["hhlight", "oflight", "swlight1_", "ulamptrim", "oflava"])
            || any(&["sllight"]) && !any(&["switch"])
        {
            Self::Panel
        } else if any(&["trim", "keystone"]) {
            Self::Plain
        } else if any(&[
            "shop",
            "store",
            "front",
            "marquee",
            "ticket",
            "neon",
            "sign",
            "poster",
            "awning",
            "clockface",
            "logo",
            "xmas",
            "newmoon",
        ]) {
            Self::Front
        } else if any(&["win", "glass", "shutter", "utlights"]) {
            Self::Glass
        } else {
            Self::Plain
        }
    }
}

pub(super) struct Piece {
    pub corners: Vec<Pos>,
    /// Points into the room.
    pub normal: Pos,
    /// Place in the level's list of materials.
    pub material: usize,
    pub kind: Kind,
    /// The face of the walk map this is.
    pub floor: Option<usize>,
    pub thin: bool,
}

/// Where the party comes in or leaves.
pub(super) struct Way {
    pub key: i32,
    pub at: Pos,
    pub heading: f32,
    /// Names and numbers of the places behind it.
    pub to: Vec<String>,
}

pub(super) struct Plan {
    pub job: Job,
    /// What the player reads.
    pub name: String,
    pub world: World,
    pub place: Place,
    pub room: Arc<Interior>,
    /// What the looks call every light in the room's list.
    pub lamps: Vec<Label>,
    /// The part of a path after the last slash, in small letters.
    pub materials: Vec<String>,
    pub pieces: Vec<Piece>,
    /// Everything that stops an eye, the sky too, with the piece of every triangle.
    pub walls: Walls,
    pub behind: Vec<u32>,
    pub furniture: Furniture,
    pub walk: nav::Map,
    pub reached: Vec<bool>,
    pub ground: rooms::Ground,
    pub rooms: Vec<rooms::Room>,
    /// Room of every face of the walk map.
    pub home: Vec<Option<usize>>,
    /// Heights between the storeys.
    pub cuts: Vec<f32>,
    pub ways: Vec<Way>,
    /// Where the party stands after a load, and where the camera looks then.
    pub start: (Pos, f32),
    /// Windows, fronts and panels the party sees, and every window that lets the sky in.
    pub openings: Vec<Opening>,
    /// Kinds of the others.
    pub unseen: Vec<Kind>,
    pub views: Vec<spots::View>,
}

fn pieces(level: &Level, materials: &[String]) -> Vec<Piece> {
    let mut out = Vec::new();
    for s in &level.sectors {
        let mut first = 0;
        let groups = s
            .groups
            .iter()
            .flat_map(|g| std::iter::repeat_n(g, usize::from(g.surface_count)));
        for (face, g) in s.surfaces.iter().zip(groups) {
            let end = first + usize::from(face.vertex_count);
            let vs = &s.surface_vertices[first..end];
            first = end;
            let material = usize::try_from(g.material).unwrap_or(usize::MAX);
            let name = materials.get(material).map_or("", String::as_str);
            if vs.len() < 3 || matches!(name, "lightvolume" | "cobwebs" | "hangingmoss") {
                continue;
            }
            out.push(Piece {
                corners: vs
                    .iter()
                    .map(|v| s.vertices[usize::from(v.vertex)])
                    .collect(),
                normal: s.planes[usize::from(face.plane)].normal,
                material,
                kind: Kind::of(name, g.flags),
                floor: usize::try_from(face.path_node).ok(),
                thin: g.flags & THIN != 0,
            });
        }
    }
    out
}

/// The walls for lines of sight. Every triangle turns its front to the room.
fn walls(pieces: &[Piece]) -> (Walls, Vec<u32>) {
    let (mut corners, mut behind) = (Vec::new(), Vec::new());
    for (p, i) in pieces.iter().zip(0_u32..) {
        if p.thin || p.kind == Kind::Water {
            continue;
        }
        for w in p.corners.windows(2).skip(1) {
            let (a, mut b, mut c) = (p.corners[0], w[0], w[1]);
            if dot(cross(sub(b, a), sub(c, a)), p.normal) < 0. {
                std::mem::swap(&mut b, &mut c);
            }
            corners.extend([a, b, c]);
            behind.push(i);
        }
    }
    (Walls::new(&corners), behind)
}

pub(super) fn sub(a: Pos, b: Pos) -> Pos {
    std::array::from_fn(|i| a[i] - b[i])
}
pub(super) fn dot(a: Pos, b: Pos) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(super) fn cross(a: Pos, b: Pos) -> Pos {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
/// `a` moved along `d`.
pub(super) fn along(a: Pos, d: Pos, by: f32) -> Pos {
    std::array::from_fn(|i| a[i] + d[i] * by)
}

/// The scene the game would pick for a level nobody can visit.
fn first_scene(install: &Install, map: &str) -> String {
    let start = format!("{}_", map.split_once('_').map_or(map, |(_, stem)| stem));
    let scenes = install.res.list(&install.fs, b"Scenes", b"nsd");
    let names = scenes
        .iter()
        .map(|s| String::from_utf8_lossy(s).to_ascii_lowercase());
    names
        .filter(|s| s.starts_with(&start))
        .min()
        .unwrap_or_default()
}

/// Every door to somewhere else and every place where a party can appear.
fn ways(world: &World, job: &Job) -> Vec<Way> {
    let mut ways = Vec::<Way>::new();
    let heading = |p: &vtm_formats::world::nsd::Place| {
        orient::reported(&orient::matrix_of_rows(p.rotation))[2] as f32
    };
    for p in world.entrance_places().iter().filter(|p| p.order == 0) {
        ways.push(Way {
            key: p.key,
            at: p.position,
            heading: heading(p),
            to: Vec::new(),
        });
    }
    for &id in &job.numbers {
        let Some(room) = places::arrive(id).map(|c| c.journey.room) else {
            continue;
        };
        for (key, to, _) in room.exits() {
            let Some(at) = room.point(world, key) else {
                continue;
            };
            let i = match ways
                .iter()
                .position(|w| w.key == key && distance(w.at, at) < 60.)
            {
                Some(i) => i,
                None => {
                    ways.push(Way {
                        key,
                        at,
                        heading: 0.,
                        to: Vec::new(),
                    });
                    ways.len() - 1
                }
            };
            let name = target(to);
            if !ways[i].to.contains(&name) {
                ways[i].to.push(name);
            }
        }
    }
    ways.sort_by_key(|w| w.key);
    ways
}

/// The first place of every key. The companions have places of their own beside it, which lead nowhere.
fn leaders(ways: &[Way]) -> impl Iterator<Item = &Way> {
    let mut last = None;
    ways.iter().filter(move |w| {
        let beside = last.replace(w.key) == Some(w.key);
        !beside || !w.to.is_empty()
    })
}

/// A place with its number, as in `13 University`.
fn target(room: prague::Room) -> String {
    match places::number(room) {
        Some(id) => format!("{id} {}", title(id, room.name())),
        None => room.name().into(),
    }
}

/// The name the player reads. Places of the chronicle have their own list.
fn title(id: u8, other: &str) -> String {
    let name = chronicle::location(id).0;
    if name == "Unknown" { other } else { name }.to_owned()
}

impl Plan {
    pub fn load(install: &mut Install, job: Job) -> Result<Self, String> {
        let campaign = places::arrive(job.number).filter(|_| !job.numbers.is_empty());
        let (level, scene) = campaign.as_ref().map_or_else(
            || (format!("{}.nil", job.map), first_scene(install, &job.map)),
            |c| c.scene(),
        );
        let scene = Some(scene.as_bytes()).filter(|s| !s.is_empty());
        let world = install
            .developer_start(level.as_bytes(), scene, 0)
            .map_err(|e| format!("{}: {e:?}", job.map))?;
        let place = Place::at(&world);
        let mut assets = Assets::default();
        let shining = glow::shining(install, &mut assets, &world);
        let paint = glow::paint(install, &world);
        let (room, painted) = atmosphere::geometry(&world, place, &shining, &paint);
        let lamps = atmosphere::labels(&world, &room, &shining);
        let materials = world
            .level
            .materials
            .iter()
            .map(|m| {
                let text = String::from_utf8_lossy(m).to_ascii_lowercase();
                let name = text.rsplit(['/', '\\']).next();
                name.unwrap_or_default().to_owned()
            })
            .collect::<Vec<_>>();
        let pieces = pieces(&world.level, &materials);
        let (walls, behind) = walls(&pieces);
        let furniture = Furniture::load(install, &mut assets, &world);

        let hero = world.party.first().map(|&p| &world.things[p]);
        let spawn = campaign
            .as_ref()
            .and_then(|c| c.journey.spawn(&world))
            .or(hero.map(|t| t.position))
            .unwrap_or_default();
        let mut walk = nav::Map::new(&world.level, campaign.as_ref().map_or(0, |c| c.floor), true);
        if walk.faces.iter().all(|f| f.corners.is_empty()) {
            return Err(format!("{}: nothing to walk on", job.map));
        }
        walk.anchor(spawn);
        let heading = hero.map_or(0., |t| t.reported_orientation()[2] as f32) + lighting::TURN;
        let start = (walk.locate(spawn).1, heading.rem_euclid(360.));
        let ways = ways(&world, &job);
        let mut reached = vec![false; walk.faces.len()];
        for p in std::iter::once(start.0).chain(ways.iter().map(|w| w.at)) {
            for (r, cost) in reached.iter_mut().zip(walk.tree(p).cost) {
                *r |= cost != u32::MAX;
            }
        }

        let ground = rooms::Ground::new(&walk.faces);
        let (list, home) = rooms::rooms(&world.level, &walk, &reached, &ground, &painted);
        let cuts = rooms::cuts(&ground, &reached);
        let (openings, unseen) = openings::find(&pieces, &room, &walls)
            .into_iter()
            .partition::<Vec<_>, _>(|o| o.sky || o.seen(&ground, &reached, &walls));
        let unseen = unseen.iter().map(|o| o.kind).collect();
        let name = title(job.number, place.name());
        let mut plan = Self {
            job,
            name,
            world,
            place,
            room,
            lamps,
            materials,
            pieces,
            walls,
            behind,
            furniture,
            walk,
            reached,
            ground,
            rooms: list,
            home,
            cuts,
            ways,
            start,
            openings,
            unseen,
            views: Vec::new(),
        };
        plan.views = spots::choose(&plan);
        Ok(plan)
    }

    /// The way the light of sun or moon travels. None where no sky is.
    pub fn daylight(&self) -> Option<Pos> {
        let look = Look::for_place(self.place);
        let (bearing, height) = if self.room.palette.underground {
            (-88., 57_f32)
        } else {
            (look.bearing as f32, (look.elevation as f32).clamp(8., 85.))
        };
        let (s, c) = bearing.to_radians().sin_cos();
        let slope = height.to_radians().tan();
        // The same three ways in which the shaders measure from the wall with the windows.
        let to = match self.room.source {
            _ if !self.room.has_sun() => return None,
            Source::Enclosed => return None,
            Source::Window => [s / c, 1., slope / c.max(0.2)],
            Source::West => [-1., s / c, slope / c.max(0.2)],
            Source::Roof | Source::Sun => [s / slope, c / slope, 1.],
        };
        let long = dot(to, to).sqrt();
        Some(to.map(|v| -v / long))
    }
    /// Everybody but the party, and what lies about to be picked up.
    pub fn people(&self) -> impl Iterator<Item = &Thing> {
        let all = self.world.things.iter().enumerate();
        let own = |(i, t): &(usize, &Thing)| {
            !is_furniture(t) && t.model.is_some() && !self.world.party.contains(i)
        };
        all.filter(own).map(|(_, t)| t)
    }
    /// Every way in or out where the leader stands.
    pub fn gates(&self) -> impl Iterator<Item = &Way> {
        leaders(&self.ways)
    }
    /// The room a point is in, as `R3`.
    pub fn room_of(&self, p: Pos) -> Option<usize> {
        self.home[self.ground.under(p)?.1]
    }
    /// Square metres of floor the party can stand on.
    pub fn floor_area(&self) -> f32 {
        let reached = self.rooms.iter().filter(|r| r.reached);
        reached.map(|r| r.area).sum()
    }
    /// The storey of a height, the lowest is number nought.
    pub fn storey(&self, z: f32) -> usize {
        self.cuts.iter().filter(|c| **c < z).count()
    }
    /// Box around the floor the party can reach.
    pub fn extent(&self) -> [Pos; 2] {
        let mut faces = self
            .walk
            .faces
            .iter()
            .zip(&self.reached)
            .filter(|(f, r)| **r && !f.corners.is_empty())
            .flat_map(|(f, _)| &f.corners);
        let first = *faces.next().unwrap_or(&[0.; 3]);
        faces.fold([first; 2], |[lo, hi], p| {
            [
                std::array::from_fn(|i| lo[i].min(p[i])),
                std::array::from_fn(|i| hi[i].max(p[i])),
            ]
        })
    }
}

/// Metres with one digit after the point.
pub(super) fn metres(units: f32) -> f32 {
    (units / METRE * 10.).round() / 10.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_material_tells_what_a_face_is() {
        for (name, flags, kind) in [
            ("win_lrg_day_p", 0, Kind::Glass),
            ("win_trim_p", 0, Kind::Plain),
            ("black", 0, Kind::Void),
            ("floor1_p", 0x200, Kind::Void),
            ("hhlight2_ny", 0, Kind::Panel),
            ("sllight_switch", 0, Kind::Plain),
            ("shopfront3_l", 0, Kind::Front),
            ("sewerwater", 0, Kind::Water),
            ("wall4_p", 0, Kind::Plain),
        ] {
            assert_eq!(Kind::of(name, flags), kind, "{name}");
        }
    }

    #[test]
    fn companions_stand_beside_the_leader() {
        let way = |key, x, to: &[&str]| Way {
            key,
            at: [x, 0., 0.],
            heading: 0.,
            to: to.iter().map(|t| t.to_string()).collect(),
        };
        let ways = [
            way(0, 1., &["12 Old Town"]),
            way(0, 2., &[]),
            way(3, 3., &[]),
            way(3, 4., &["64 Uprising"]),
            way(3, 5., &[]),
        ];
        let found = leaders(&ways).map(|w| w.at[0]).collect::<Vec<_>>();
        assert_eq!(found, [1., 3., 4.]);
    }

    #[test]
    fn the_front_of_a_wall_faces_the_room() {
        let floor = |corners: Vec<Pos>| Piece {
            corners,
            normal: [0., 0., 1.],
            material: 0,
            kind: Kind::Plain,
            floor: None,
            thin: false,
        };
        let around = [[0., 0., 0.], [9., 0., 0.], [9., 9., 0.], [0., 9., 0.]];
        let back = around.iter().rev().copied().collect();
        for corners in [around.to_vec(), back] {
            let (walls, behind) = walls(&[floor(corners)]);
            assert_eq!(behind, [0, 0]);
            let down = walls.hit([5., 4., 3.], [0., 0., -1.], 9.).unwrap();
            assert!(down.front && (down.distance - 3.).abs() < 1e-3);
            assert!(!walls.hit([5., 4., -3.], [0., 0., 1.], 9.).unwrap().front);
        }
    }
}
