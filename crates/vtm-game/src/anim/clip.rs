//! Clips: requested by name, read the first time they are played or their duration is asked for, cached under
//! the requested name without regard to case; a clip that fails to load fails every later request at once.

use std::collections::HashMap;
use std::sync::Arc;

use vtm_formats::archive::Resources;
use vtm_formats::archive::ext::append;
use vtm_formats::archive::request::Resource;
use vtm_formats::nad::{self, Nad, NadError, Tag};
use vtm_formats::nms::{self, MotionSet};
use vtm_formats::nod::{self, Nod};
use vtm_formats::text::read_lines;
use vtm_platform::fs::GameFs;

/// A loaded clip.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    /// The requested name with `.nad` appended when its file-name part had no extension.
    pub name: Vec<u8>,
    pub nad: Nad,
}

impl Clip {
    pub fn new(name: &[u8], nad: Nad) -> Clip {
        Clip {
            name: append(name, b"nad"),
            nad,
        }
    }

    /// The duration D in frames.
    pub fn duration(&self) -> f32 {
        self.nad.duration
    }

    /// The length the dump shows: the duration, rounded to the nearest integer when it is fractional (halves away
    /// from zero; only `vozhd_death.nad`, 333.995, is fractional).
    pub fn dump_len(&self) -> u32 {
        let d = self.nad.duration;
        if d.is_finite() && d > 0.0 {
            d.round().min(u32::MAX as f32) as u32
        } else {
            0
        }
    }

    pub fn tags(&self) -> &[Tag] {
        self.nad.tag_list()
    }

    /// Whether two clips are the same file.
    pub fn same_file(&self, other: &Clip) -> bool {
        self.name.eq_ignore_ascii_case(&other.name)
    }

    /// The clip's `.nad` file name as the dump writes it: the file-name part, ASCII lower case.
    pub fn dump_name(&self) -> String {
        let part = self
            .name
            .rsplit(|&b| b == b'\\' || b == b'/')
            .next()
            .unwrap_or(&self.name);
        String::from_utf8_lossy(&part.to_ascii_lowercase()).into_owned()
    }
}

/// Why a clip cannot be played.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ClipError {
    #[error("clip file not found")]
    NotFound,
    #[error("clip does not load: {0}")]
    Load(NadError),
}

/// Where clip files come from.
pub trait ClipSource {
    /// The bytes of the clip file requested under `name` (with `.nad` appended when it has no extension), or `None`.
    fn read_clip(&mut self, name: &[u8]) -> Option<Vec<u8>>;
}

impl<T: ClipSource + ?Sized> ClipSource for Box<T> {
    fn read_clip(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        (**self).read_clip(name)
    }
}

/// Clip files in memory, keyed by ASCII-lower-case name.
#[derive(Clone, Debug, Default)]
pub struct MemoryClips(pub HashMap<Vec<u8>, Vec<u8>>);

impl MemoryClips {
    pub fn insert(&mut self, name: &[u8], bytes: Vec<u8>) {
        self.0
            .insert(append(name, b"nad").to_ascii_lowercase(), bytes);
    }
}

impl ClipSource for MemoryClips {
    fn read_clip(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        self.0.get(&name.to_ascii_lowercase()).cloned()
    }
}

/// Reads a whole resource.
pub fn read_resource(fs: &GameFs, res: &Resources, resource: &Resource<'_>) -> Option<Vec<u8>> {
    let mut o = res.open_resource(fs, resource)?;
    let mut out = Vec::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let len = buf.len();
        let n = o.stream.read(&mut buf, 1, len);
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
    }
    Some(out)
}

/// Clip files from the install (the keyframe-animation request family of `archive lookup` §6).
pub struct ResourceClips<'a> {
    pub fs: &'a GameFs,
    pub res: &'a Resources,
}

impl ClipSource for ResourceClips<'_> {
    fn read_clip(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        read_resource(self.fs, self.res, &Resource::KeyframeAnim(name))
    }
}

/// Loads a motion set from the install; `None` when the file cannot be opened.
pub fn load_motion_set(fs: &GameFs, res: &Resources, name: &[u8]) -> Option<MotionSet> {
    let mut o = res.open_resource(fs, &Resource::MotionSet(name))?;
    let mut set = nms::parse(&read_lines(&mut o.stream));
    if name.to_ascii_lowercase().starts_with(b"princerudolf") {
        point_at_the_head(&mut set);
    }
    Some(set)
}

/// The list of Prince Brandl names bones 10 to 12 as head, helmet and jaw. In his model these are flaps of the coat. The
/// mouth shapes of the same list turn the real jaw, and the head and the crown are the two bones before it.
fn point_at_the_head(set: &mut MotionSet) {
    let Some(jaw) = set
        .mouths
        .iter()
        .flatten()
        .next()
        .map(|m| i32::from(m.value))
    else {
        return;
    };
    for (name, before) in [(&b"Head"[..], 2), (b"Helmet", 1), (b"Jaw", 0)] {
        let id = nms::attach_id(name);
        for a in set.attach.iter_mut().filter(|a| Some(a.id) == id) {
            a.bone = jaw - before;
        }
    }
}

/// Loads a model from the install; `None` when it cannot be opened or does not load.
pub fn load_model(fs: &GameFs, res: &Resources, name: &[u8]) -> Option<Nod> {
    let bytes = read_resource(fs, res, &Resource::Model(name))?;
    nod::parse(&bytes).ok().map(|p| p.nod)
}

/// The clip cache.
pub struct ClipLibrary<S> {
    pub source: S,
    cache: HashMap<Vec<u8>, Result<Arc<Clip>, ClipError>>,
}

impl<S: ClipSource> ClipLibrary<S> {
    pub fn new(source: S) -> ClipLibrary<S> {
        ClipLibrary {
            source,
            cache: HashMap::new(),
        }
    }

    /// The clip requested under `name`, reading it on the first request; a failed load is remembered.
    pub fn get(&mut self, name: &[u8]) -> Result<Arc<Clip>, ClipError> {
        let key = nad::cache_key(name);
        if let Some(r) = self.cache.get(&key) {
            return r.clone();
        }
        let file = append(name, b"nad");
        let r = match self.source.read_clip(&file) {
            None => Err(ClipError::NotFound),
            Some(bytes) => match nad::parse(&bytes) {
                Ok(p) => Ok(Arc::new(Clip::new(name, p.nad))),
                Err(e) => Err(ClipError::Load(e)),
            },
        };
        self.cache.insert(key, r.clone());
        r
    }

    /// Whether a clip was requested under `name` (read, or its failed read remembered).
    pub fn is_loaded(&self, name: &[u8]) -> bool {
        self.cache.contains_key(&nad::cache_key(name))
    }

    /// Adds an already loaded clip under its name (tests, tools).
    pub fn insert(&mut self, clip: Clip) -> Arc<Clip> {
        let c = Arc::new(clip);
        self.cache.insert(nad::cache_key(&c.name), Ok(c.clone()));
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_that_names_the_coat_as_the_head_is_put_right() {
        let line = |t: &str| t.as_bytes().to_vec();
        let mut set = nms::parse(&[
            line("tag Head 10"),
            line("tag Helmet 11"),
            line("tag Jaw 12"),
            line("tag Weapon 30"),
            line("mouth a 20 (0.0,0.0,0.0)"),
        ]);
        point_at_the_head(&mut set);
        let bones: Vec<i32> = set.attach.iter().map(|a| a.bone).collect();
        assert_eq!(bones, [18, 19, 20, 30]);
    }
}
