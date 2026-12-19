//! Skeletal animation files `.nad`.
//!
//! [`parse`] reads a clip as the game loads it: versions 2 and 3 pass the header check, version-2 keys are
//! not read (a version-2 file with tracks fails), a short read anywhere in the header or the tracks fails, a short
//! tag count means "no tags". [`byte_accounting`] measures every file, the refused version-2 layout included,
//! for the census. [`Track::value_at`] evaluates a track.

pub mod summary;

use crate::nod::{Cursor, f32_at, u32_at};

/// Track type 0 (rotation, Euler degrees); every other value acts as a translation track.
pub const ROTATION: u32 = 0;

/// A key record: the segment start, its frame scale, the value and the first-, second- and third-order
/// coefficients.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub frame: f32,
    pub scale: f32,
    pub value: [f32; 3],
    pub c1: [f32; 3],
    pub c2: [f32; 3],
    pub c3: [f32; 3],
}

impl Key {
    /// The fourteen reals of the record in file order.
    pub fn reals(&self) -> [f32; 14] {
        let mut r = [0.0; 14];
        r[0] = self.frame;
        r[1] = self.scale;
        r[2..5].copy_from_slice(&self.value);
        r[5..8].copy_from_slice(&self.c1);
        r[8..11].copy_from_slice(&self.c2);
        r[11..14].copy_from_slice(&self.c3);
        r
    }
}

/// A track.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub bone: u32,
    pub kind: u32,
    pub keys: Vec<Key>,
}

impl Track {
    pub fn is_rotation(&self) -> bool {
        self.kind == ROTATION
    }

    /// The track value at play position `f` (frames, §6.2): the last key whose frame is <= f (the first key before
    /// all keys), s = (f − frame)·scale, value + s·c1 + s²·c2 + s³·c3 per component; after the last key the same
    /// formula extrapolates. A track without keys gives zero.
    pub fn value_at(&self, f: f32) -> [f32; 3] {
        let Some(first) = self.keys.first() else {
            return [0.0; 3];
        };
        let k = self
            .keys
            .iter()
            .rev()
            .find(|k| k.frame <= f)
            .unwrap_or(first);
        if f == k.frame {
            return k.value;
        }
        let s = (f - k.frame) * k.scale;
        std::array::from_fn(|i| k.value[i] + s * k.c1[i] + s * s * k.c2[i] + s * s * s * k.c3[i])
    }
}

/// A tag: a frame and the event type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tag {
    pub frame: f32,
    pub kind: u32,
}

/// A clip.
#[derive(Clone, Debug, PartialEq)]
pub struct Nad {
    pub version: u32,
    pub tracks: Vec<Track>,
    /// The header flags word.
    pub flags: u32,
    pub duration: f32,
    /// The tag block, `None` when the file ends after its tracks (or its tag count is short).
    pub tags: Option<Vec<Tag>>,
}

impl Nad {
    /// The tags (none when the block is absent).
    pub fn tag_list(&self) -> &[Tag] {
        self.tags.as_deref().unwrap_or(&[])
    }
}

/// Why a clip does not load.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NadError {
    #[error("version {0} is not accepted")]
    Version(u32),
    #[error("version-2 keys are not read")]
    Version2Keys,
    #[error("truncated in {0}")]
    Truncated(&'static str),
}

/// A loaded clip and the bytes left after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Parsed {
    pub nad: Nad,
    pub leftover: usize,
}

fn f3(b: &[u8], at: usize) -> [f32; 3] {
    std::array::from_fn(|k| f32_at(b, at + 4 * k))
}

/// Reads tracks with keys of `key_len` bytes (56 for version 3; 28 for the version-2 layout, which keeps only the
/// frame of each key) and the optional tag block.
fn read_body(c: &mut Cursor<'_>, count: u32, key_len: usize) -> Result<Parsed, NadError> {
    let t = NadError::Truncated;
    let mut tracks = Vec::new();
    for _ in 0..count {
        let h = c.take(12, "track header").map_err(t)?;
        let n = u32_at(h, 0) as usize;
        let raw = c
            .take(n.checked_mul(key_len).ok_or(t("keys"))?, "keys")
            .map_err(t)?;
        let keys = raw
            .chunks_exact(key_len)
            .map(|r| {
                if key_len == 56 {
                    Key {
                        frame: f32_at(r, 0),
                        scale: f32_at(r, 4),
                        value: f3(r, 8),
                        c1: f3(r, 20),
                        c2: f3(r, 32),
                        c3: f3(r, 44),
                    }
                } else {
                    Key {
                        frame: f32_at(r, 0),
                        scale: 0.0,
                        value: [0.0; 3],
                        c1: [0.0; 3],
                        c2: [0.0; 3],
                        c3: [0.0; 3],
                    }
                }
            })
            .collect();
        tracks.push(Track {
            bone: u32_at(h, 4),
            kind: u32_at(h, 8),
            keys,
        });
    }
    let tags = match c.take(4, "tag count") {
        Err(_) => None,
        Ok(g) => {
            let g = u32_at(g, 0) as usize;
            let raw = c
                .take(g.checked_mul(8).ok_or(t("tags"))?, "tags")
                .map_err(t)?;
            Some(
                raw.chunks_exact(8)
                    .map(|r| Tag {
                        frame: f32_at(r, 0),
                        kind: u32_at(r, 4),
                    })
                    .collect(),
            )
        }
    };
    Ok(Parsed {
        leftover: c.remaining(),
        nad: Nad {
            version: 0,
            tracks,
            flags: 0,
            duration: 0.0,
            tags,
        },
    })
}

/// Reads a clip as the game loads it.
pub fn parse(bytes: &[u8]) -> Result<Parsed, NadError> {
    let mut c = Cursor::new(bytes);
    let h = c.take(16, "header").map_err(NadError::Truncated)?;
    let version = u32_at(h, 0);
    let count = u32_at(h, 4);
    if version != 2 && version != 3 {
        return Err(NadError::Version(version));
    }
    if version == 2 && count > 0 {
        return Err(NadError::Version2Keys);
    }
    let mut p = read_body(&mut c, count, 56)?;
    p.nad.version = version;
    p.nad.flags = u32_at(h, 8);
    p.nad.duration = f32_at(h, 12);
    Ok(p)
}

/// The bytes left over after the layout of §4 (and §7.1 for version 2: 28-byte keys), `None` when the file does not
/// fit the layout.
pub fn byte_accounting(bytes: &[u8]) -> Option<usize> {
    let mut c = Cursor::new(bytes);
    let h = c.take(16, "header").ok()?;
    let key_len = match u32_at(h, 0) {
        2 => 28,
        3 => 56,
        _ => return None,
    };
    read_body(&mut c, u32_at(h, 4), key_len)
        .ok()
        .map(|p| p.leftover)
}

/// The cache key of a clip request: the requested name, compared without regard to case.
pub fn cache_key(requested: &[u8]) -> Vec<u8> {
    requested.to_ascii_lowercase()
}
