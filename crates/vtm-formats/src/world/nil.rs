//! Level files `.nil`.
//!
//! The file has no tags or section sizes; [`parse`] walks every record in order: header with the level light
//! and ambient floor, material names, sectors, path graph and lightmaps.
//!
//! Load behaviour: the magic is not checked; a version other than 27, a sector count of 0, a portal that names
//! a missing sector or counterpart, or a file that ends before the end of the sector section refuse the level
//! ([`Error::Refused`]). A short path or lightmap section does not refuse it: the records read so far are kept and
//! [`Level::paths_complete`] / [`Level::lightmaps_complete`] are false; a file that ends before the lightmap count
//! has no lightmaps. A lightmap run that would pass the last cell is clipped ([`Lightmap::clipped`]).
//!
//! Errata of the earlier notes are applied: the sector's first word is its flags, the vec3 after it its
//! ambient colour, the header block is the level light, the 8-byte records are collision tree nodes, the `u8`-counted
//! 96-byte records are portals and the `u16`-counted 72-byte records lights, the node section is the path graph, and
//! the run-length grids are RGB565 lightmaps.

use super::Error;
use super::bytes::{Accounting, Reader, Short};

/// The only version the game loads.
pub const VERSION: u32 = 27;
/// Size of a light record.
pub const LIGHT_LEN: usize = 72;
/// Size of the header.
pub const HEADER_LEN: usize = 92;
/// Load limits of the game.
pub const MAX_VERTICES: u16 = 16384;
pub const MAX_SURFACE_VERTICES: u16 = 16384;
pub const MAX_SURFACES: u32 = 4096;
pub const MAX_GROUPS: u16 = 512;
/// Largest lightmap reference count of a group.
pub const MAX_LIGHTMAP_REFS: u8 = 4;

/// Sector flag: the sector has collision data.
pub const SECTOR_COLLISION: u32 = 0x1;
/// Sector flag: reserved.
pub const SECTOR_RESERVED_4: u32 = 0x4;
/// Sector flag: the level light also lights the things in this sector.
pub const SECTOR_LEVEL_LIGHT: u32 = 0x10000;

/// Group flag: walkable surfaces.
pub const GROUP_WALKABLE: u32 = 0x1000;
/// Group flag: reflective group.
pub const GROUP_REFLECTIVE: u32 = 0x8000;

/// Labels of the reserved fields in the accounting.
pub mod label {
    pub const LIGHT_WORD: &str = "nil light word";
    pub const LIGHT_INTENSITY_COPY: &str = "nil light intensity copy";
    pub const TREE_RESERVED: &str = "nil tree node reserved byte";
    pub const SURFACE_VERTEX_RESERVED: &str = "nil surface vertex reserved u16";
    pub const LIGHTMAP_REF_RESERVED: &str = "nil lightmap reference reserved u16";
    pub const PORTAL_FLAGS: &str = "nil portal flags";
    pub const PORTAL_STALE: &str = "nil portal stale bytes";
}

/// A light record: the level light and the sector lights.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Light {
    /// Reserved light word (offset 0): preserved, no meaning.
    pub word: u32,
    /// 0 point (linear), 1 cone, 2 directional (level light only), 3 point (inverse square).
    pub light_type: i32,
    /// 0 steady, 1..16 a flicker/pulse pattern.
    pub animation: i32,
    pub colour: [f32; 3],
    /// Copy of the intensity (offset 24): preserved, not used.
    pub intensity_copy: f32,
    pub intensity: f32,
    pub direction: [f32; 3],
    pub position: [f32; 3],
    pub inner_cos: f32,
    pub outer_cos: f32,
    pub range: f32,
    pub falloff: f32,
}

impl Light {
    fn read(r: &mut Reader<'_>) -> Result<Light, Short> {
        Ok(Light {
            word: r.reserved_u32(label::LIGHT_WORD)?,
            light_type: r.i32("light type")?,
            animation: r.i32("light animation")?,
            colour: r.vec3("light colour")?,
            intensity_copy: r.reserved_f32(label::LIGHT_INTENSITY_COPY)?,
            intensity: r.f32("light intensity")?,
            direction: r.vec3("light direction")?,
            position: r.vec3("light position")?,
            inner_cos: r.f32("light inner cone")?,
            outer_cos: r.f32("light outer cone")?,
            range: r.f32("light range")?,
            falloff: r.f32("light falloff")?,
        })
    }
}

/// A plane record: the signed distance of p is `normal · p − d`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plane {
    pub normal: [f32; 3],
    pub d: f32,
}

impl Plane {
    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Plane, Short> {
        Ok(Plane {
            normal: r.vec3("plane normal")?,
            d: r.f32("plane distance")?,
        })
    }
}

/// A collision tree node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreeNode {
    pub plane: u16,
    /// Bit 0 leaf, bit 1 solid; bits 2 and 3 reserved (preserved).
    pub flags: u8,
    /// Reserved byte (0 in all files).
    pub reserved: u8,
    pub front: u16,
    pub back: u16,
}

impl TreeNode {
    pub fn is_leaf(&self) -> bool {
        self.flags & 1 != 0
    }

    pub fn is_solid(&self) -> bool {
        self.flags & 2 != 0
    }
}

/// A surface vertex.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurfaceVertex {
    /// Index into the sector's vertices.
    pub vertex: u16,
    /// Reserved (preserved, §13).
    pub reserved: u16,
    /// Vertex colour, four 8-bit channels (top byte alpha-like).
    pub colour: u32,
    pub uv: [f32; 2],
    pub lightmap_uv: [f32; 2],
}

/// A lightmap reference of a group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LightmapRef {
    /// Lightmap index; negative = none.
    pub index: i32,
    /// Reserved (preserved, §13).
    pub reserved: u16,
}

/// A group record: a run of consecutive surfaces drawn with one material.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    pub surface_count: u16,
    /// Material index; negative = none.
    pub material: i32,
    pub flags: u32,
    pub vertex_count: u16,
    pub lightmaps: Vec<LightmapRef>,
}

/// A surface record: one convex polygon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Surface {
    pub plane: u16,
    pub vertex_count: u8,
    /// Path node of the walkable region; negative = none.
    pub path_node: i32,
}

/// A portal record.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Portal {
    /// Reserved flags (0 in all files).
    pub flags: u32,
    pub pair_id: u32,
    /// Index of the counterpart in the target sector's portal list.
    pub counterpart: i32,
    /// Target sector; negative = no target.
    pub target: i32,
    pub corners: [[f32; 3]; 4],
    pub normal: [f32; 3],
}

/// A sector record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sector {
    pub flags: u32,
    pub ambient: [f32; 3],
    pub hull_planes: Vec<Plane>,
    pub planes: Vec<Plane>,
    pub tree: Vec<TreeNode>,
    pub vertices: Vec<[f32; 3]>,
    pub surface_vertices: Vec<SurfaceVertex>,
    pub groups: Vec<Group>,
    pub surfaces: Vec<Surface>,
    pub portals: Vec<Portal>,
    pub lights: Vec<Light>,
    /// File offset and length of the record.
    pub offset: usize,
    pub len: usize,
}

impl Sector {
    /// Lightmap references over the groups.
    pub fn lightmap_refs(&self) -> usize {
        self.groups.iter().map(|g| g.lightmaps.len()).sum()
    }
}

/// A path link record.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PathLink {
    pub flags: u16,
    pub target: i32,
    pub length: f32,
    pub direction: [f32; 3],
    pub start: [f32; 3],
}

/// A path node: links and 2D boundary lines `(nx, ny, c)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathNode {
    pub links: Vec<PathLink>,
    pub planes: Vec<[f32; 3]>,
}

/// The path section.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathGraph {
    pub nodes: Vec<PathNode>,
    /// The stored totals (present only when the node count is > 0; 0 otherwise).
    pub link_total: u32,
    pub plane_total: u32,
}

impl PathGraph {
    pub fn links(&self) -> usize {
        self.nodes.iter().map(|n| n.links.len()).sum()
    }

    pub fn planes(&self) -> usize {
        self.nodes.iter().map(|n| n.planes.len()).sum()
    }
}

/// A lightmap: RGB565 cells in stream order (row after row).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lightmap {
    pub width: u16,
    pub height: u16,
    pub cells: Vec<u16>,
    /// Bytes of coded cell data.
    pub encoded_len: usize,
    /// True when a zero run had to be clipped at the last cell.
    pub clipped: bool,
}

/// Byte lengths of the five sections of §3 (they add up to the file size for a complete file).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sections {
    pub header: usize,
    pub materials: usize,
    pub sectors: usize,
    pub paths: usize,
    pub lightmaps: usize,
}

/// A parsed level file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Level {
    pub magic: [u8; 4],
    pub version: u32,
    pub level_light: Light,
    /// True when the 72 bytes of the level light are not all zero.
    pub has_level_light: bool,
    pub ambient_floor: [f32; 3],
    /// Material names (Name32, up to the NUL).
    pub materials: Vec<Vec<u8>>,
    pub sectors: Vec<Sector>,
    pub paths: PathGraph,
    pub lightmaps: Vec<Lightmap>,
    pub paths_complete: bool,
    pub lightmaps_complete: bool,
    pub sections: Sections,
    pub accounting: Accounting,
}

fn refused_short(e: Short) -> Error {
    Error::Refused(format!(
        "file ends before the end of the sector section ({e})"
    ))
}

fn read_sector(r: &mut Reader<'_>) -> Result<Sector, Error> {
    let offset = r.pos();
    let flags = r.u32("sector flags")?;
    let ambient = r.vec3("sector ambient")?;
    let h = r.u8("hull plane count")?;
    let hull_planes = (0..h).map(|_| Plane::read(r)).collect::<Result<_, _>>()?;
    let p = r.u16("plane count")?;
    let planes = (0..p).map(|_| Plane::read(r)).collect::<Result<_, _>>()?;
    let b = r.u16("tree node count")?;
    let mut tree = Vec::with_capacity(usize::from(b));
    for _ in 0..b {
        tree.push(TreeNode {
            plane: r.u16("tree plane")?,
            flags: r.u8("tree flags")?,
            reserved: r.reserved_u8(label::TREE_RESERVED)?,
            front: r.u16("tree front")?,
            back: r.u16("tree back")?,
        });
    }
    let v = r.u16("vertex count")?;
    if v >= MAX_VERTICES {
        return Err(Error::Malformed(format!(
            "sector at {offset}: {v} vertices (limit {MAX_VERTICES})"
        )));
    }
    let vertices = (0..v).map(|_| r.vec3("vertex")).collect::<Result<_, _>>()?;
    let w = r.u16("surface vertex count")?;
    if w >= MAX_SURFACE_VERTICES {
        return Err(Error::Malformed(format!(
            "sector at {offset}: {w} surface vertices (limit {MAX_SURFACE_VERTICES})"
        )));
    }
    let mut surface_vertices = Vec::with_capacity(usize::from(w));
    for _ in 0..w {
        surface_vertices.push(SurfaceVertex {
            vertex: r.u16("surface vertex index")?,
            reserved: r.reserved_u16(label::SURFACE_VERTEX_RESERVED)?,
            colour: r.u32("surface vertex colour")?,
            uv: [r.f32("surface vertex u")?, r.f32("surface vertex v")?],
            lightmap_uv: [r.f32("lightmap u")?, r.f32("lightmap v")?],
        });
    }
    let f = r.u32("surface count")?;
    if f >= MAX_SURFACES {
        return Err(Error::Malformed(format!(
            "sector at {offset}: {f} surfaces (limit {MAX_SURFACES})"
        )));
    }
    let g = r.u16("group count")?;
    if g >= MAX_GROUPS {
        return Err(Error::Malformed(format!(
            "sector at {offset}: {g} groups (limit {MAX_GROUPS})"
        )));
    }
    let mut groups = Vec::with_capacity(usize::from(g));
    for _ in 0..g {
        let surface_count = r.u16("group surface count")?;
        let material = r.i32("group material")?;
        let refs = r.u8("group lightmap reference count")?;
        if refs > MAX_LIGHTMAP_REFS {
            return Err(Error::Malformed(format!(
                "sector at {offset}: group with {refs} lightmap references (limit {MAX_LIGHTMAP_REFS})"
            )));
        }
        let flags = r.u32("group flags")?;
        let vertex_count = r.u16("group vertex count")?;
        let mut lightmaps = Vec::with_capacity(usize::from(refs));
        for _ in 0..refs {
            lightmaps.push(LightmapRef {
                index: r.i32("lightmap reference")?,
                reserved: r.reserved_u16(label::LIGHTMAP_REF_RESERVED)?,
            });
        }
        groups.push(Group {
            surface_count,
            material,
            flags,
            vertex_count,
            lightmaps,
        });
    }
    let owned: u64 = groups.iter().map(|g| u64::from(g.surface_count)).sum();
    if owned != u64::from(f) {
        return Err(Error::Malformed(format!(
            "sector at {offset}: group surface counts add up to {owned}, surface count {f}"
        )));
    }
    let mut surfaces = Vec::with_capacity(f as usize);
    for _ in 0..f {
        surfaces.push(Surface {
            plane: r.u16("surface plane")?,
            vertex_count: r.u8("surface vertex count")?,
            path_node: r.i32("surface path node")?,
        });
    }
    let n = r.u8("portal count")?;
    let mut portals = Vec::with_capacity(usize::from(n));
    for _ in 0..n {
        let flags = r.reserved_u32(label::PORTAL_FLAGS)?;
        let pair_id = r.u32("portal pair id")?;
        let counterpart = r.i32("portal counterpart")?;
        let target = r.i32("portal target")?;
        let mut corners = [[0f32; 3]; 4];
        for c in &mut corners {
            *c = r.vec3("portal corner")?;
        }
        let normal = r.vec3("portal normal")?;
        r.reserved(20, label::PORTAL_STALE)?;
        portals.push(Portal {
            flags,
            pair_id,
            counterpart,
            target,
            corners,
            normal,
        });
    }
    let l = r.u16("light count")?;
    let lights = (0..l).map(|_| Light::read(r)).collect::<Result<_, _>>()?;
    Ok(Sector {
        flags,
        ambient,
        hull_planes,
        planes,
        tree,
        vertices,
        surface_vertices,
        groups,
        surfaces,
        portals,
        lights,
        offset,
        len: r.pos() - offset,
    })
}

/// Reads the path section; `Ok(false)` when the file ends inside it (the nodes read so far are kept).
fn read_paths(r: &mut Reader<'_>, g: &mut PathGraph) -> Result<bool, Error> {
    let Ok(q) = r.u32("path node count") else {
        return Ok(false);
    };
    if q == 0 {
        return Ok(true);
    }
    let (Ok(lt), Ok(pt)) = (r.u32("path link total"), r.u32("path plane total")) else {
        return Ok(false);
    };
    g.link_total = lt;
    g.plane_total = pt;
    for _ in 0..q {
        let node = (|| -> Result<PathNode, Short> {
            let nl = r.u8("path link count")?;
            let mut links = Vec::with_capacity(usize::from(nl));
            for _ in 0..nl {
                links.push(PathLink {
                    flags: r.u16("path link flags")?,
                    target: r.i32("path link target")?,
                    length: r.f32("path link length")?,
                    direction: r.vec3("path link direction")?,
                    start: r.vec3("path link start")?,
                });
            }
            let np = r.u8("path plane count")?;
            let planes = (0..np)
                .map(|_| r.vec3("path plane"))
                .collect::<Result<_, _>>()?;
            Ok(PathNode { links, planes })
        })();
        match node {
            Ok(n) => g.nodes.push(n),
            Err(_) => return Ok(false),
        }
    }
    if g.links() != lt as usize || g.planes() != pt as usize {
        return Err(Error::Malformed(format!(
            "path totals {lt} links / {pt} planes, the nodes hold {} / {}",
            g.links(),
            g.planes()
        )));
    }
    Ok(true)
}

/// Decodes one lightmap's cells; `None` when the file ends inside it.
fn read_lightmap(r: &mut Reader<'_>) -> Option<Lightmap> {
    let width = r.u16("lightmap width").ok()?;
    let height = r.u16("lightmap height").ok()?;
    let total = usize::from(width) * usize::from(height);
    let start = r.pos();
    let mut cells = Vec::with_capacity(total);
    let mut clipped = false;
    while cells.len() < total {
        let v = r.u16("lightmap cell").ok()?;
        cells.push(v);
        if v == 0 {
            let n = usize::from(r.u16("lightmap zero run").ok()?);
            let room = total - cells.len();
            if n > room {
                clipped = true;
            }
            cells.resize(cells.len() + n.min(room), 0);
        }
    }
    Some(Lightmap {
        width,
        height,
        cells,
        encoded_len: r.pos() - start,
        clipped,
    })
}

/// Parses a level file.
pub fn parse(data: &[u8]) -> Result<Level, Error> {
    let mut r = Reader::new(data);
    let mut lv = Level::default();

    let magic = r.bytes(4, "magic").map_err(refused_short)?;
    lv.magic.copy_from_slice(magic);
    lv.version = r.u32("version").map_err(refused_short)?;
    if lv.version != VERSION {
        return Err(Error::Refused(format!(
            "version {} (only {VERSION} is loaded)",
            lv.version
        )));
    }
    lv.has_level_light = r
        .peek_at(r.pos(), LIGHT_LEN)
        .is_some_and(|b| b.iter().any(|&x| x != 0));
    lv.level_light = Light::read(&mut r).map_err(refused_short)?;
    lv.ambient_floor = r.vec3("ambient floor").map_err(refused_short)?;
    lv.sections.header = r.pos();

    let m = r.u32("material count").map_err(refused_short)?;
    for _ in 0..m {
        lv.materials
            .push(r.name32("material name").map_err(refused_short)?);
    }
    lv.sections.materials = r.pos() - lv.sections.header;

    let start = r.pos();
    let s = r.u32("sector count").map_err(refused_short)?;
    if s == 0 {
        return Err(Error::Refused("sector count 0".into()));
    }
    for _ in 0..s {
        let sector = read_sector(&mut r).map_err(|e| match e {
            Error::Truncated(s) => refused_short(s),
            e => e,
        })?;
        lv.sectors.push(sector);
    }
    lv.sections.sectors = r.pos() - start;
    check_portal_targets(&lv.sectors)?;

    let start = r.pos();
    lv.paths_complete = read_paths(&mut r, &mut lv.paths)?;
    lv.sections.paths = r.pos() - start;

    let start = r.pos();
    lv.lightmaps_complete = true;
    if lv.paths_complete {
        if let Ok(count) = r.u32("lightmap count") {
            for _ in 0..count {
                match read_lightmap(&mut r) {
                    Some(l) => lv.lightmaps.push(l),
                    None => {
                        lv.lightmaps_complete = false;
                        break;
                    }
                }
            }
        }
    } else {
        lv.lightmaps_complete = false;
    }
    lv.sections.lightmaps = r.pos() - start;
    lv.accounting = r.finish();
    Ok(lv)
}

/// §6.7, §10: every portal target sector exists and its counterpart index is inside the target's portal list;
/// otherwise the game refuses the level. A negative target means "no target".
fn check_portal_targets(sectors: &[Sector]) -> Result<(), Error> {
    for (si, s) in sectors.iter().enumerate() {
        for (pi, p) in s.portals.iter().enumerate() {
            if p.target < 0 {
                continue;
            }
            let Some(t) = sectors.get(p.target as usize) else {
                return Err(Error::Refused(format!(
                    "sector {si} portal {pi}: target sector {} of {}",
                    p.target,
                    sectors.len()
                )));
            };
            if p.counterpart < 0 || p.counterpart as usize >= t.portals.len() {
                return Err(Error::Refused(format!(
                    "sector {si} portal {pi}: counterpart {} of {} in sector {}",
                    p.counterpart,
                    t.portals.len(),
                    p.target
                )));
            }
        }
    }
    Ok(())
}

impl Level {
    /// Sum of a per-sector count.
    pub fn sum(&self, f: impl Fn(&Sector) -> usize) -> usize {
        self.sectors.iter().map(f).sum()
    }

    /// Bounding box of all sector vertex positions.
    pub fn vertex_bbox(&self) -> Option<[f32; 6]> {
        super::bbox(self.sectors.iter().flat_map(|s| s.vertices.iter()))
    }

    /// The cross-record rules of §9 (and the index rules of §6.3–§6.7); every violation as a message.
    pub fn check_rules(&self) -> Vec<String> {
        let mut out = Vec::new();
        let m = self.materials.len();
        let q = self.paths.nodes.len();
        let nl = self.lightmaps.len();
        let mut node_refs = vec![0u32; q];
        let mut pair_ids = Vec::new();
        for (si, s) in self.sectors.iter().enumerate() {
            let at = |what: &str| format!("sector {si}: {what}");
            let p = s.planes.len();
            let b = s.tree.len();
            let v = s.vertices.len();
            for (ni, n) in s.tree.iter().enumerate() {
                if !n.is_leaf()
                    && (usize::from(n.plane) >= p
                        || usize::from(n.front) >= b
                        || usize::from(n.back) >= b
                        || usize::from(n.front) <= ni
                        || usize::from(n.back) <= ni)
                {
                    out.push(at(&format!("tree node {ni} out of range")));
                }
            }
            for (i, sv) in s.surface_vertices.iter().enumerate() {
                if usize::from(sv.vertex) >= v {
                    out.push(at(&format!("surface vertex {i}: vertex {}", sv.vertex)));
                }
            }
            for (gi, g) in s.groups.iter().enumerate() {
                if g.material >= 0 && g.material as usize >= m {
                    out.push(at(&format!("group {gi}: material {}", g.material)));
                }
                for l in &g.lightmaps {
                    if l.index >= 0 && l.index as usize >= nl {
                        out.push(at(&format!("group {gi}: lightmap {}", l.index)));
                    }
                }
            }
            let mut k_sum = 0usize;
            for (fi, f) in s.surfaces.iter().enumerate() {
                if usize::from(f.plane) >= p {
                    out.push(at(&format!("surface {fi}: plane {}", f.plane)));
                }
                if f.path_node >= 0 {
                    match node_refs.get_mut(f.path_node as usize) {
                        Some(c) => *c += 1,
                        None => out.push(at(&format!("surface {fi}: path node {}", f.path_node))),
                    }
                }
                k_sum += usize::from(f.vertex_count);
            }
            if k_sum != s.surface_vertices.len() {
                out.push(at(&format!(
                    "surface vertex counts {k_sum}, surface vertices {}",
                    s.surface_vertices.len()
                )));
            }
            let mut first = 0usize;
            for (gi, g) in s.groups.iter().enumerate() {
                let end = first + usize::from(g.surface_count);
                let k: usize = s
                    .surfaces
                    .get(first..end)
                    .unwrap_or_default()
                    .iter()
                    .map(|f| usize::from(f.vertex_count))
                    .sum();
                if k != usize::from(g.vertex_count) {
                    out.push(at(&format!(
                        "group {gi}: vertex count {}, its surfaces {k}",
                        g.vertex_count
                    )));
                }
                first = end;
            }
            for (pi, pt) in s.portals.iter().enumerate() {
                pair_ids.push(pt.pair_id);
                if pt.target < 0 {
                    continue;
                }
                let back = self
                    .sectors
                    .get(pt.target as usize)
                    .and_then(|t| t.portals.get(pt.counterpart as usize));
                match back {
                    Some(c)
                        if c.target as usize == si
                            && c.counterpart as usize == pi
                            && c.pair_id ^ 1 == pt.pair_id => {}
                    _ => out.push(at(&format!("portal {pi}: counterpart does not pair"))),
                }
            }
            let collision = s.flags & SECTOR_COLLISION != 0;
            if collision != (p > 0 && b > 0) {
                out.push(at(&format!(
                    "flags {:#x} with {p} planes, {b} nodes",
                    s.flags
                )));
            }
        }
        pair_ids.sort_unstable();
        if pair_ids.iter().enumerate().any(|(i, &id)| id as usize != i) {
            out.push("portal pair ids are not a permutation of 0..n".into());
        }
        for (ni, n) in self.paths.nodes.iter().enumerate() {
            for l in &n.links {
                if l.target < 0 || l.target as usize >= q {
                    out.push(format!("path node {ni}: link target {}", l.target));
                }
            }
        }
        if q > 0
            && (self.paths.links() != self.paths.link_total as usize
                || self.paths.planes() != self.paths.plane_total as usize)
        {
            out.push("path totals differ from the nodes".into());
        }
        for (ni, &c) in node_refs.iter().enumerate() {
            if c != 1 {
                out.push(format!("path node {ni}: referenced by {c} surfaces"));
            }
        }
        let flagged = self
            .sectors
            .iter()
            .any(|s| s.flags & SECTOR_LEVEL_LIGHT != 0);
        if flagged != self.has_level_light {
            out.push(format!(
                "level light {} but sector flag 0x10000 {}",
                self.has_level_light, flagged
            ));
        }
        out
    }
}
