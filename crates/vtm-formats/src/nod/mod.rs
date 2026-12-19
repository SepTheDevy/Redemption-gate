//! Skinned model files `.nod`.
//!
//! [`parse`] reads a file exactly by the layout of §4 (version 7) and §7.1 (the 54-byte bone record of every other
//! accepted version), rejecting versions of 5 or less and every truncated file (§7.2: a clean reader rejects a file
//! that is short anywhere). It reports the bytes left after the last group record. [`summary`] gives the `nod`
//! loaded-data summary.

pub mod summary;

use crate::archive::request::NAME_MAX;

/// A 3x4 matrix: the images of the x, y and z unit vectors, then the translation.
pub type Mat34 = [f32; 12];

/// The identity [`Mat34`].
pub const IDENTITY: Mat34 = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

/// A bone record.
#[derive(Clone, Debug, PartialEq)]
pub struct Bone {
    pub rest_translation: [f32; 3],
    /// Maps a model-space point of the rest pose into the bone's local space; the identity for versions other than 7.
    pub inverse_rest: Mat34,
    pub next_sibling: i16,
    pub first_child: i16,
    pub parent: i16,
}

/// A vertex record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub weight: f32,
    pub bone: u8,
}

impl Vertex {
    /// Blended with the parent bone: a weight below 1.0, or NaN.
    pub fn is_blended(&self) -> bool {
        self.weight.partial_cmp(&1.0).is_none_or(|o| o.is_lt())
    }
}

/// A group record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    pub material: i32,
    pub faces: u16,
    pub vertices: u16,
    /// The LOD floor; meaningless without the LOD block.
    pub min_vertices: u16,
    /// The unused group word at offset 22.
    pub word: u16,
    /// The unused group bone byte.
    pub bone: u8,
    pub mesh: u8,
}

/// A model.
#[derive(Clone, Debug, PartialEq)]
pub struct Nod {
    pub version: u32,
    pub materials: Vec<Vec<u8>>,
    pub flags: u32,
    pub bounds: [f32; 6],
    pub bones: Vec<Bone>,
    pub mesh_names: Vec<Vec<u8>>,
    pub vertices: Vec<Vertex>,
    /// The LOD block, present when model flags bit 0 is set.
    pub lod: Option<Vec<u16>>,
    pub faces: Vec<[u16; 3]>,
    pub groups: Vec<Group>,
}

/// Why a file does not load.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NodError {
    #[error("version {0} (5 or less) is not accepted")]
    Version(u32),
    #[error("truncated in {0}")]
    Truncated(&'static str),
}

/// A parsed file and the bytes left after the last group record.
#[derive(Clone, Debug, PartialEq)]
pub struct Parsed {
    pub nod: Nod,
    pub leftover: usize,
}

/// A little-endian reader over a byte slice that fails on short reads.
pub(crate) struct Cursor<'a> {
    pub b: &'a [u8],
    pub pos: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Cursor { b, pos: 0 }
    }

    pub fn take(&mut self, n: usize, what: &'static str) -> Result<&'a [u8], &'static str> {
        let end = self.pos.checked_add(n).ok_or(what)?;
        let s = self.b.get(self.pos..end).ok_or(what)?;
        self.pos = end;
        Ok(s)
    }

    pub fn remaining(&self) -> usize {
        self.b.len() - self.pos
    }
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn i16_at(b: &[u8], i: usize) -> i16 {
    i16::from_le_bytes([b[i], b[i + 1]])
}

pub(crate) fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

pub(crate) fn f32_at(b: &[u8], i: usize) -> f32 {
    f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn f32s<const N: usize>(b: &[u8], at: usize) -> [f32; N] {
    std::array::from_fn(|k| f32_at(b, at + 4 * k))
}

/// A `name32` field: the bytes up to the first zero byte, or all 32.
pub fn name32(b: &[u8]) -> Vec<u8> {
    b.iter()
        .position(|&c| c == 0)
        .map_or(b, |i| &b[..i])
        .to_vec()
}

/// Reads a `.nod` file.
pub fn parse(bytes: &[u8]) -> Result<Parsed, NodError> {
    let t = NodError::Truncated;
    let mut c = Cursor::new(bytes);
    let head = c.take(8, "header").map_err(t)?;
    let version = u32_at(head, 0);
    if version <= 5 {
        return Err(NodError::Version(version));
    }
    let m = u32_at(head, 4) as usize;
    let names = c
        .take(
            m.checked_mul(32).ok_or(t("material names"))?,
            "material names",
        )
        .map_err(t)?;
    let materials = names.chunks_exact(32).map(name32).collect();
    let counts = c.take(42, "counts and bounds").map_err(t)?;
    let nb = usize::from(u16_at(counts, 0));
    let nh = usize::from(u16_at(counts, 2));
    let nv = u32_at(counts, 4) as usize;
    let nf = u32_at(counts, 8) as usize;
    let ng = usize::from(u16_at(counts, 12));
    let flags = u32_at(counts, 14);
    let bounds = f32s::<6>(counts, 18);

    let bone_len = if version == 7 { 66 } else { 54 };
    let raw = c.take(bone_len * nb, "bone records").map_err(t)?;
    let bones = raw
        .chunks_exact(bone_len)
        .map(|r| {
            if version == 7 {
                Bone {
                    rest_translation: f32s::<3>(r, 0),
                    inverse_rest: f32s::<12>(r, 12),
                    next_sibling: i16_at(r, 60),
                    first_child: i16_at(r, 62),
                    parent: i16_at(r, 64),
                }
            } else {
                Bone {
                    rest_translation: f32s::<3>(r, 36),
                    inverse_rest: IDENTITY,
                    next_sibling: i16_at(r, 48),
                    first_child: i16_at(r, 50),
                    parent: i16_at(r, 52),
                }
            }
        })
        .collect();
    let mesh_names = c
        .take(32 * nh, "mesh names")
        .map_err(t)?
        .chunks_exact(32)
        .map(name32)
        .collect();
    let raw = c
        .take(
            nv.checked_mul(40).ok_or(t("vertex records"))?,
            "vertex records",
        )
        .map_err(t)?;
    let vertices = raw
        .chunks_exact(40)
        .map(|r| Vertex {
            position: f32s::<3>(r, 0),
            normal: f32s::<3>(r, 12),
            uv: f32s::<2>(r, 24),
            weight: f32_at(r, 32),
            bone: r[36],
        })
        .collect();
    let lod = if flags & 1 != 0 {
        let raw = c.take(2 * nv, "LOD block").map_err(t)?;
        Some(raw.chunks_exact(2).map(|p| u16_at(p, 0)).collect())
    } else {
        None
    };
    let raw = c
        .take(nf.checked_mul(6).ok_or(t("triangles"))?, "triangles")
        .map_err(t)?;
    let faces = raw
        .chunks_exact(6)
        .map(|r| [u16_at(r, 0), u16_at(r, 2), u16_at(r, 4)])
        .collect();
    let raw = c.take(28 * ng, "group records").map_err(t)?;
    let groups = raw
        .chunks_exact(28)
        .map(|r| Group {
            material: u32_at(r, 0) as i32,
            faces: u16_at(r, 16),
            vertices: u16_at(r, 18),
            min_vertices: u16_at(r, 20),
            word: u16_at(r, 22),
            bone: r[24],
            mesh: r[25],
        })
        .collect();
    Ok(Parsed {
        leftover: c.remaining(),
        nod: Nod {
            version,
            materials,
            flags,
            bounds,
            bones,
            mesh_names,
            vertices,
            lod,
            faces,
            groups,
        },
    })
}

impl Nod {
    /// The first vertex of every group: the sum of the vertex counts of the groups before it.
    pub fn first_vertices(&self) -> Vec<u32> {
        let mut at = 0u32;
        self.groups
            .iter()
            .map(|g| {
                let first = at;
                at += u32::from(g.vertices);
                first
            })
            .collect()
    }

    /// The first triangle of every group.
    pub fn first_faces(&self) -> Vec<u32> {
        let mut at = 0u32;
        self.groups
            .iter()
            .map(|g| {
                let first = at;
                at += u32::from(g.faces);
                first
            })
            .collect()
    }

    /// A bone's parent: `None` for the root or a parent index not below the bone count.
    pub fn parent_of(&self, bone: usize) -> Option<usize> {
        let p = self.bones.get(bone)?.parent;
        usize::try_from(p).ok().filter(|&p| p < self.bones.len())
    }

    /// The material index of a group when it is usable (§7.2: a negative index or one not below M draws with the
    /// default material).
    pub fn group_material(&self, group: &Group) -> Option<usize> {
        usize::try_from(group.material)
            .ok()
            .filter(|&m| m < self.materials.len())
    }

    /// The triangles of group `g` at detail level `level`: every index at or above the level is replaced by
    /// its collapse target until it is below the level; triangles are taken in file order and the list stops at the
    /// first degenerate triangle. Without the LOD block the group's triangles are returned unchanged.
    pub fn lod_faces(&self, g: usize, level: u16) -> Vec<[u16; 3]> {
        let group = self.groups[g];
        let f0 = self.first_faces()[g] as usize;
        let tris = &self.faces[f0..f0 + usize::from(group.faces)];
        let Some(lod) = &self.lod else {
            return tris.to_vec();
        };
        let v0 = self.first_vertices()[g] as usize;
        let collapse = |mut i: u16| {
            let mut steps = 0;
            while i >= level && steps <= usize::from(group.vertices) {
                i = lod.get(v0 + usize::from(i)).copied().unwrap_or(0);
                steps += 1;
            }
            i
        };
        let mut out = Vec::new();
        for t in tris {
            let t = t.map(collapse);
            // Two equal indices make the triangle degenerate.
            let degenerate = t.iter().enumerate().any(|(k, x)| t[k + 1..].contains(x));
            if degenerate {
                break;
            }
            out.push(t);
        }
        out
    }

    /// The detail level of group `g` for a detail value d in [0, 1]: `min + (count − min)·d`, truncated.
    pub fn lod_level(&self, g: usize, d: f32) -> u16 {
        let group = self.groups[g];
        let (min, count) = (f32::from(group.min_vertices), f32::from(group.vertices));
        (min + (count - min) * d.clamp(0.0, 1.0)) as u16
    }
}

/// The key a loaded model is cached under: the file-name part of the requested name (without directory), at
/// most 31 characters, folded for the case-insensitive comparison.
pub fn cache_key(requested: &[u8]) -> Vec<u8> {
    let file = requested
        .rsplit(|&b| b == b'\\' || b == b'/')
        .next()
        .unwrap_or(requested);
    file[..file.len().min(NAME_MAX)].to_ascii_lowercase()
}

/// Whether a request can find a cached model: a request with a directory part or a name longer than 31
/// characters never matches the cached entry and reads the file again.
pub fn can_hit_cache(requested: &[u8]) -> bool {
    !requested.contains(&b'\\') && !requested.contains(&b'/') && requested.len() <= NAME_MAX
}
