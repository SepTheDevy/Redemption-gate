//! Scene files `.nsd`.
//!
//! [`parse`] walks the file in order: header with the template file list, the things, the sound
//! section, the entrance places, interest points and conversation places and the trailer.
//!
//! Load behaviour: the magic is not checked; a version below 8 refuses the scene ([`Error::Refused`]). Every
//! thing record is parsed completely whether or not the thing could be built; a modifier count outside 1..128, a
//! modifier id of 250 or more, a colour count above 10,000, a sound count of 2000 or more and a template file count
//! above 8 are reported as [`Error::Malformed`].
//!
//! Errata of the earlier notes are applied: 44- and 64-byte sound records each with their own sector list,
//! the first sound word a presence word, the header strings a template file list, the mesh flag a presence flag (not
//! a size), the mesh header's fourth word the model flags and its last array the hull planes, the lists after the mesh
//! the region sectors and the per-vertex colours, the three tables entrance places / interest points / conversation
//! places, modifier 92 an integer and modifier 3 a sector index only.

use super::Error;
use super::bytes::{Accounting, Reader, Short};
use super::nil::Plane;

/// The lowest version the game loads.
pub const MIN_VERSION: u32 = 8;
/// Largest template file count the game supports.
pub const MAX_TEMPLATE_FILES: u32 = 8;
/// Modifier count limits.
pub const MAX_MODIFIERS: u32 = 128;
/// Modifier ids are below this.
pub const MODIFIER_IDS: u32 = 250;
/// Colour count limit.
pub const MAX_COLOURS: u32 = 10_000;
/// Sound count limit, exclusive.
pub const MAX_SOUNDS: u32 = 2000;
/// Size of the trailer.
pub const TRAILER_LEN: usize = 176;

/// Modifier ids with a known payload.
pub mod id {
    pub const BASE_TEMPLATE: u32 = 0;
    pub const ORIENTATION: u32 = 1;
    pub const POSITION: u32 = 2;
    pub const SECTOR: u32 = 3;
    pub const CLASS: u32 = 11;
    pub const DESCRIPTION: u32 = 82;
    pub const TREASURE: u32 = 92;
}

/// Labels of the reserved fields in the accounting.
pub mod label {
    pub const HEADER_NAMES: &str = "nsd header name fields";
    pub const HEADER_RESERVED: &str = "nsd header reserved word";
    pub const MODIFIER_RESIDUE: &str = "nsd modifier payload residue";
    pub const MESH_VERTEX_PAD: &str = "nsd mesh vertex pad";
    pub const MESH_GROUP_ZERO: &str = "nsd mesh group zero bytes";
    pub const MESH_GROUP_RESERVED: &str = "nsd mesh group reserved u16";
    pub const INTEREST_RESERVED: &str = "nsd interest point reserved";
    pub const TRAILER_RESERVED: &str = "nsd trailer reserved words";
}

/// The interpreted leading bytes of a modifier payload.
#[derive(Clone, Debug, PartialEq)]
pub enum ModifierValue {
    /// Id 0: base template name.
    BaseTemplate(Vec<u8>),
    /// Id 1: Euler angles in degrees.
    Orientation([f32; 3]),
    /// Id 2.
    Position([f32; 3]),
    /// Id 3: start sector index.
    Sector(u32),
    /// Id 11: script class name.
    Class(Vec<u8>),
    /// Id 82: description string key.
    Description(Vec<u8>),
    /// Id 92: treasure class number.
    Treasure(i32),
    /// Any other id: the 32 payload bytes as stored (no payload layout is defined for it).
    Other(Vec<u8>),
}

/// A modifier record.
#[derive(Clone, Debug, PartialEq)]
pub struct Modifier {
    pub id: u32,
    pub value: ModifierValue,
}

/// A frame record.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub angles: [f32; 3],
    pub position: [f32; 3],
}

/// The value of a parameter record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParamValue {
    /// The four payload bytes of types 1–5 and 8–11 as a `u32` (type 2: the bits of an `f32`).
    Word(u32),
    /// Type 7: the L stored bytes (in the shipped files they end with one NUL).
    Str(Vec<u8>),
    /// Types 0, 6 and ≥ 12: no payload.
    None,
}

/// A parameter record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    pub ty: u32,
    pub value: ParamValue,
}

impl Param {
    /// The string of a type-7 parameter: its bytes up to the first NUL.
    pub fn string(&self) -> Option<&[u8]> {
        match &self.value {
            ParamValue::Str(b) => Some(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]),
            _ => None,
        }
    }
}

/// A vertex of an inline mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub weight: f32,
    pub bone: u8,
}

/// A group of an inline mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MeshGroup {
    pub texture: i32,
    pub face_count: u16,
    pub vertex_count: u16,
    /// Reserved (equal to the vertex count in all shipped groups; preserved).
    pub reserved: u16,
    pub flags: u16,
    pub bone: u8,
    pub mesh: u8,
}

/// An inline mesh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub textures: Vec<Vec<u8>>,
    pub flags: u32,
    pub vertices: Vec<MeshVertex>,
    pub faces: Vec<[u16; 3]>,
    pub groups: Vec<MeshGroup>,
    pub bounds: [f32; 6],
    pub hull_planes: Vec<Plane>,
}

/// A thing record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    pub modifiers: Vec<Modifier>,
    pub frames: Vec<Frame>,
    pub params: Vec<Param>,
    /// The stored mesh flag (non-zero = an inline mesh follows; 1 in all shipped meshes).
    pub mesh_flag: u32,
    pub mesh: Option<Mesh>,
    pub region_sectors: Vec<u32>,
    pub colours: Vec<u32>,
    /// File offset and length of the record.
    pub offset: usize,
    pub len: usize,
    /// File offset of the record's mesh flag word (step 7): the position a save's scene-file model refers to.
    pub mesh_offset: usize,
}

impl Thing {
    /// The base template (modifier 0). The shipped things have exactly one, as their first modifier; with several,
    /// the first is taken.
    pub fn base_template(&self) -> Option<&[u8]> {
        self.modifiers.iter().find_map(|m| match &m.value {
            ModifierValue::BaseTemplate(n) => Some(n.as_slice()),
            _ => None,
        })
    }

    fn last<T>(&self, f: impl Fn(&ModifierValue) -> Option<T>) -> Option<T> {
        self.modifiers.iter().rev().find_map(|m| f(&m.value))
    }

    /// Orientation (modifier 1; a later modifier with the same id replaces an earlier one).
    pub fn orientation(&self) -> Option<[f32; 3]> {
        self.last(|v| match v {
            ModifierValue::Orientation(a) => Some(*a),
            _ => None,
        })
    }

    /// Position (modifier 2).
    pub fn position(&self) -> Option<[f32; 3]> {
        self.last(|v| match v {
            ModifierValue::Position(p) => Some(*p),
            _ => None,
        })
    }

    /// Start sector (modifier 3).
    pub fn sector(&self) -> Option<u32> {
        self.last(|v| match v {
            ModifierValue::Sector(s) => Some(*s),
            _ => None,
        })
    }

    /// Script class (modifier 11).
    pub fn class(&self) -> Option<&[u8]> {
        self.modifiers.iter().rev().find_map(|m| match &m.value {
            ModifierValue::Class(n) => Some(n.as_slice()),
            _ => None,
        })
    }
}

/// A sector sound.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectorSound {
    pub name: Vec<u8>,
    pub volume: u32,
    pub scale: i32,
    pub value: u32,
    pub sectors: Vec<u32>,
}

/// A point sound.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PointSound {
    pub name: Vec<u8>,
    pub volume: u32,
    pub scale: i32,
    pub word: u32,
    pub position: [f32; 3],
    pub min_distance: f32,
    pub max_distance: f32,
    pub sectors: Vec<u32>,
}

/// The sound section.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sounds {
    /// The presence word (0 = no sounds follow).
    pub word: u32,
    pub sector: Vec<SectorSound>,
    pub point: Vec<PointSound>,
}

/// An entrance place or conversation place. The game's look-up of (key, n) (rev 2: the first record of order n
/// anywhere, else the n-th record of order 0, else the last record of order 0, else none) is location-load behaviour
/// (`vtm-game` `world::load::find_place`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub sector: u32,
    pub rotation: [f32; 9],
    pub position: [f32; 3],
    pub key: i32,
    pub order: u32,
}

/// An interest point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InterestPoint {
    pub sector: u32,
    pub rotation: [f32; 9],
    pub position: [f32; 3],
    pub group: i32,
    /// Reserved real (128.0 in all records; preserved).
    pub reserved: f32,
}

/// The trailer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trailer {
    pub music: Vec<u8>,
    pub ambient: Vec<u8>,
    pub music_volume: u32,
    pub ambient_volume: u32,
    pub room_type: u32,
    pub fog_mode: u32,
    pub fog_colour: [f32; 3],
    pub fog_near: f32,
    pub fog_far: f32,
    pub far_clip: f32,
    pub sky_model: Vec<u8>,
    pub sky_anim: Vec<u8>,
}

/// Byte lengths of the sections (`nsd_files.tsv` `b_*` columns).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sections {
    /// §3 field 1.
    pub header: usize,
    /// §3 fields 2–3.
    pub things: usize,
    /// §3 field 4.
    pub sounds: usize,
    /// §3 fields 5–7.
    pub tables: usize,
    /// §3 field 8.
    pub trailer: usize,
}

/// A parsed scene file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub magic: [u8; 4],
    pub version: u32,
    pub template_files: Vec<Vec<u8>>,
    pub things: Vec<Thing>,
    pub sounds: Sounds,
    pub entrance_places: Vec<Place>,
    pub interest_points: Vec<InterestPoint>,
    pub conversation_places: Vec<Place>,
    pub trailer: Trailer,
    pub sections: Sections,
    pub accounting: Accounting,
}

fn read_modifier(r: &mut Reader<'_>, at: usize) -> Result<Modifier, Error> {
    let id = r.u32("modifier id")?;
    if id >= MODIFIER_IDS {
        return Err(Error::Malformed(format!("thing at {at}: modifier id {id}")));
    }
    let mut lead = |n: usize| -> Result<&[u8], Short> {
        let b = r.bytes(n, "modifier payload")?;
        r.reserved(32 - n, label::MODIFIER_RESIDUE)?;
        Ok(b)
    };
    let value = match id {
        id::BASE_TEMPLATE => ModifierValue::BaseTemplate(r.name32("base template")?),
        id::CLASS => ModifierValue::Class(r.name32("class name")?),
        id::DESCRIPTION => ModifierValue::Description(r.name32("description key")?),
        id::ORIENTATION => ModifierValue::Orientation(super::bytes::vec3_at(lead(12)?, 0)),
        id::POSITION => ModifierValue::Position(super::bytes::vec3_at(lead(12)?, 0)),
        id::SECTOR => ModifierValue::Sector(super::bytes::le_u32(lead(4)?)),
        id::TREASURE => ModifierValue::Treasure(super::bytes::le_u32(lead(4)?) as i32),
        _ => ModifierValue::Other(r.bytes(32, "modifier payload")?.to_vec()),
    };
    Ok(Modifier { id, value })
}

fn read_mesh(r: &mut Reader<'_>) -> Result<Mesh, Short> {
    let tm = r.u32("mesh texture count")?;
    let textures = (0..tm)
        .map(|_| r.name32("mesh texture"))
        .collect::<Result<_, _>>()?;
    let vm = r.u32("mesh vertex count")?;
    let fm = r.u32("mesh face count")?;
    let gm = r.u16("mesh group count")?;
    let flags = r.u32("mesh flags")?;
    let mut vertices = Vec::new();
    for _ in 0..vm {
        let position = r.vec3("mesh vertex position")?;
        let normal = r.vec3("mesh vertex normal")?;
        let uv = [r.f32("mesh vertex u")?, r.f32("mesh vertex v")?];
        let weight = r.f32("mesh vertex weight")?;
        let bone = r.u8("mesh vertex bone")?;
        r.reserved(3, label::MESH_VERTEX_PAD)?;
        vertices.push(MeshVertex {
            position,
            normal,
            uv,
            weight,
            bone,
        });
    }
    let mut faces = Vec::new();
    for _ in 0..fm {
        faces.push([r.u16("face")?, r.u16("face")?, r.u16("face")?]);
    }
    let mut groups = Vec::with_capacity(usize::from(gm));
    for _ in 0..gm {
        let texture = r.i32("mesh group texture")?;
        r.reserved(12, label::MESH_GROUP_ZERO)?;
        let face_count = r.u16("mesh group faces")?;
        let vertex_count = r.u16("mesh group vertices")?;
        let reserved = r.reserved_u16(label::MESH_GROUP_RESERVED)?;
        let flags = r.u16("mesh group flags")?;
        let bone = r.u8("mesh group bone")?;
        let mesh = r.u8("mesh group mesh index")?;
        r.reserved(2, label::MESH_GROUP_ZERO)?;
        groups.push(MeshGroup {
            texture,
            face_count,
            vertex_count,
            reserved,
            flags,
            bone,
            mesh,
        });
    }
    let lo = r.vec3("mesh bounds")?;
    let hi = r.vec3("mesh bounds")?;
    let nh = r.u32("mesh hull plane count")?;
    let hull_planes = (0..nh).map(|_| Plane::read(r)).collect::<Result<_, _>>()?;
    Ok(Mesh {
        textures,
        flags,
        vertices,
        faces,
        groups,
        bounds: [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]],
        hull_planes,
    })
}

fn read_thing(r: &mut Reader<'_>) -> Result<Thing, Error> {
    let offset = r.pos();
    let n = r.u32("modifier count")?;
    if n == 0 || n > MAX_MODIFIERS {
        return Err(Error::Malformed(format!(
            "thing at {offset}: modifier count {n}"
        )));
    }
    let modifiers = (0..n)
        .map(|_| read_modifier(r, offset))
        .collect::<Result<_, _>>()?;
    let nf = r.u32("frame count")?;
    let mut frames = Vec::new();
    for _ in 0..nf {
        frames.push(Frame {
            angles: r.vec3("frame angles")?,
            position: r.vec3("frame position")?,
        });
    }
    let np = r.u32("parameter count")?;
    let mut params = Vec::new();
    for _ in 0..np {
        let ty = r.u32("parameter type")?;
        let value = match ty {
            1..=5 | 8..=11 => ParamValue::Word(r.u32("parameter value")?),
            7 => {
                let len = r.u32("string length")? as usize;
                ParamValue::Str(r.bytes(len, "string parameter")?.to_vec())
            }
            _ => ParamValue::None,
        };
        params.push(Param { ty, value });
    }
    let mesh_offset = r.pos();
    let mesh_flag = r.u32("mesh flag")?;
    let mesh = if mesh_flag != 0 {
        Some(read_mesh(r)?)
    } else {
        None
    };
    let nr = r.u32("region sector count")?;
    let region_sectors = (0..nr)
        .map(|_| r.u32("region sector"))
        .collect::<Result<_, _>>()?;
    let nc = r.u32("colour count")?;
    if nc > MAX_COLOURS {
        return Err(Error::Malformed(format!(
            "thing at {offset}: colour count {nc}"
        )));
    }
    let colours = (0..nc)
        .map(|_| r.u32("colour value"))
        .collect::<Result<_, _>>()?;
    Ok(Thing {
        modifiers,
        frames,
        params,
        mesh_flag,
        mesh,
        region_sectors,
        colours,
        offset,
        mesh_offset,
        len: r.pos() - offset,
    })
}

fn read_sector_list(r: &mut Reader<'_>) -> Result<Vec<u32>, Short> {
    let k = r.u32("sound sector count")?;
    (0..k).map(|_| r.u32("sound sector")).collect()
}

fn read_sounds(r: &mut Reader<'_>) -> Result<Sounds, Error> {
    let mut s = Sounds {
        word: r.u32("sound word")?,
        ..Sounds::default()
    };
    if s.word == 0 {
        return Ok(s);
    }
    let n = r.u32("sector sound count")?;
    if n >= MAX_SOUNDS {
        return Err(Error::Malformed(format!("{n} sector sounds")));
    }
    for _ in 0..n {
        s.sector.push(SectorSound {
            name: r.name32("sound name")?,
            volume: r.u32("sound volume")?,
            scale: r.i32("sound scale")?,
            value: r.u32("sound value")?,
            sectors: read_sector_list(r)?,
        });
    }
    let n = r.u32("point sound count")?;
    if n >= MAX_SOUNDS {
        return Err(Error::Malformed(format!("{n} point sounds")));
    }
    for _ in 0..n {
        s.point.push(PointSound {
            name: r.name32("sound name")?,
            volume: r.u32("sound volume")?,
            scale: r.i32("sound scale")?,
            word: r.u32("sound word")?,
            position: r.vec3("sound position")?,
            min_distance: r.f32("sound minimum distance")?,
            max_distance: r.f32("sound maximum distance")?,
            sectors: read_sector_list(r)?,
        });
    }
    Ok(s)
}

fn read_rotation(r: &mut Reader<'_>) -> Result<[f32; 9], Short> {
    let mut m = [0f32; 9];
    for v in &mut m {
        *v = r.f32("rotation")?;
    }
    Ok(m)
}

fn read_places(r: &mut Reader<'_>) -> Result<Vec<Place>, Short> {
    let n = r.u32("place count")?;
    let mut out = Vec::new();
    for _ in 0..n {
        out.push(Place {
            sector: r.u32("place sector")?,
            rotation: read_rotation(r)?,
            position: r.vec3("place position")?,
            key: r.i32("place key")?,
            order: r.u32("place order")?,
        });
    }
    Ok(out)
}

fn read_interest_points(r: &mut Reader<'_>) -> Result<Vec<InterestPoint>, Short> {
    let n = r.u32("interest point count")?;
    let mut out = Vec::new();
    for _ in 0..n {
        let sector = r.u32("interest point sector")?;
        r.reserved(4, label::INTEREST_RESERVED)?;
        let rotation = read_rotation(r)?;
        let position = r.vec3("interest point position")?;
        let group = r.i32("interest point group")?;
        let reserved = r.reserved_f32(label::INTEREST_RESERVED)?;
        r.reserved(8, label::INTEREST_RESERVED)?;
        out.push(InterestPoint {
            sector,
            rotation,
            position,
            group,
            reserved,
        });
    }
    Ok(out)
}

fn read_trailer(r: &mut Reader<'_>) -> Result<Trailer, Short> {
    let music = r.name32("music")?;
    let ambient = r.name32("ambient")?;
    r.reserved(4, label::TRAILER_RESERVED)?;
    let music_volume = r.u32("music volume")?;
    let ambient_volume = r.u32("ambient volume")?;
    let room_type = r.u32("room type")?;
    let fog_mode = r.u32("fog mode")?;
    let fog_colour = r.vec3("fog colour")?;
    let fog_near = r.f32("fog near")?;
    let fog_far = r.f32("fog far")?;
    let far_clip = r.f32("far clip")?;
    r.reserved(4, label::TRAILER_RESERVED)?;
    Ok(Trailer {
        music,
        ambient,
        music_volume,
        ambient_volume,
        room_type,
        fog_mode,
        fog_colour,
        fog_near,
        fog_far,
        far_clip,
        sky_model: r.name32("sky model")?,
        sky_anim: r.name32("sky animation")?,
    })
}

/// Parses a scene file.
pub fn parse(data: &[u8]) -> Result<Scene, Error> {
    let mut r = Reader::new(data);
    let mut sc = Scene::default();
    sc.magic.copy_from_slice(r.bytes(4, "magic")?);
    sc.version = r.u32("version")?;
    if sc.version < MIN_VERSION {
        return Err(Error::Refused(format!(
            "version {} (below {MIN_VERSION})",
            sc.version
        )));
    }
    r.reserved(64, label::HEADER_NAMES)?;
    r.reserved(4, label::HEADER_RESERVED)?;
    let t = r.u32("template file count")?;
    if t > MAX_TEMPLATE_FILES {
        return Err(Error::Malformed(format!("{t} template files")));
    }
    for _ in 0..t {
        sc.template_files.push(r.name32("template file")?);
    }
    sc.sections.header = r.pos();

    let n = r.u32("thing count")?;
    for _ in 0..n {
        sc.things.push(read_thing(&mut r)?);
    }
    sc.sections.things = r.pos() - sc.sections.header;

    let start = r.pos();
    sc.sounds = read_sounds(&mut r)?;
    sc.sections.sounds = r.pos() - start;

    let start = r.pos();
    sc.entrance_places = read_places(&mut r)?;
    sc.interest_points = read_interest_points(&mut r)?;
    sc.conversation_places = read_places(&mut r)?;
    sc.sections.tables = r.pos() - start;

    let start = r.pos();
    sc.trailer = read_trailer(&mut r)?;
    sc.sections.trailer = r.pos() - start;
    sc.accounting = r.finish();
    Ok(sc)
}

/// Whether a parameter type is a thing-like reference.
pub fn is_thing_reference(ty: u32) -> bool {
    matches!(ty, 3 | 5 | 8..=11)
}

impl Scene {
    /// The cross-record rules of §9 that need no other file: thing-like parameter values are thing indices (type 3
    /// may be 0xFFFFFFFF = none), inline meshes are consistent, and the sound word equals the number of sound
    /// records. Every violation as a message.
    pub fn check_rules(&self) -> Vec<String> {
        let mut out = Vec::new();
        let n = self.things.len();
        for (ti, t) in self.things.iter().enumerate() {
            for (pi, p) in t.params.iter().enumerate() {
                if let ParamValue::Word(v) = p.value
                    && is_thing_reference(p.ty)
                    && !(p.ty == 3 && v == u32::MAX)
                    && v as usize >= n
                {
                    out.push(format!("thing {ti} parameter {pi}: thing {v} of {n}"));
                }
            }
            if let Some(m) = &t.mesh {
                let faces: usize = m.groups.iter().map(|g| usize::from(g.face_count)).sum();
                let verts: usize = m.groups.iter().map(|g| usize::from(g.vertex_count)).sum();
                if faces != m.faces.len() || verts != m.vertices.len() {
                    out.push(format!("thing {ti}: mesh group runs do not cover the mesh"));
                }
                if m.faces
                    .iter()
                    .flatten()
                    .any(|&i| usize::from(i) >= m.vertices.len())
                {
                    out.push(format!("thing {ti}: mesh face index out of range"));
                }
                if m.groups
                    .iter()
                    .any(|g| g.texture < 0 || g.texture as usize >= m.textures.len())
                {
                    out.push(format!("thing {ti}: mesh texture index out of range"));
                }
            }
            if t.modifiers.first().map(|m| m.id) != Some(id::BASE_TEMPLATE) {
                out.push(format!("thing {ti}: first modifier is not a base template"));
            }
        }
        let records = self.sounds.sector.len() + self.sounds.point.len();
        if self.sounds.word != 0 && self.sounds.word as usize != records {
            out.push(format!(
                "sound word {}, {records} sound records",
                self.sounds.word
            ));
        }
        out
    }
}
