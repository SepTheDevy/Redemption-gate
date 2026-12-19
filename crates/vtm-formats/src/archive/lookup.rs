//! Resource lookup: the archives of every data root, the loose-versus-archive
//! precedence, resolved paths, opening for reading and writing, and the start-up listings.
//!
//! Precedence: for each candidate (`<d>\N` for every sub-directory d of the kind, then the bare N), for each
//! root that may be searched (user, install, CD; fs §10.3 via [`DataRoots::probes`]): the loose file, then the root's
//! archives in archive order. The first place where the file or member exists wins.

use vtm_platform::fs::roots::{self, AssetKind, DataRoots, RootKind};
use vtm_platform::fs::{CMode, CStream, FsError, GameFs};

use super::member::MemberStream;
use super::request::{Request, Resource};
use super::zip::Archive;

/// An archive mounted from a data root.
#[derive(Debug)]
pub struct Mounted {
    /// The archive's file name as stored (e.g. `Resource.nob`).
    pub file_name: Vec<u8>,
    /// The archive's path as the root forms it (`Resource.nob` for the install root, `U\Mod.nob` for a user root).
    pub path: Vec<u8>,
    pub archive: Archive,
}

/// Where a lookup found its result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// A loose file; `path` is the path that was opened (the resolved path, §5.2).
    Loose { path: Vec<u8> },
    /// An archive member: archive `archive` of root `root`, central-directory index `index`; `candidate` is the
    /// candidate as the request spelled it (the resolved path, §5.2).
    Member {
        root: usize,
        archive: usize,
        index: usize,
        candidate: Vec<u8>,
    },
}

impl Found {
    /// The resolved path.
    pub fn resolved_path(&self) -> &[u8] {
        match self {
            Found::Loose { path } => path,
            Found::Member { candidate, .. } => candidate,
        }
    }

    pub fn is_loose(&self) -> bool {
        matches!(self, Found::Loose { .. })
    }
}

/// The outcome of a lookup: the result (if any) and every loose open attempt made, in order (§5.1: the loose places
/// that precede the result, and the result itself when it is loose).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lookup {
    pub found: Option<Found>,
    pub attempts: Vec<Vec<u8>>,
}

/// An open resource: a loose file with the C runtime semantics of the platform, or an archive member with the member
/// view of §7. The two are never mixed.
#[derive(Debug)]
pub enum ResStream {
    Loose(CStream),
    Member(MemberStream),
}

impl ResStream {
    /// Block read of `count` elements of `size` bytes; the number of whole elements delivered.
    pub fn read(&mut self, out: &mut [u8], size: usize, count: usize) -> usize {
        match self {
            ResStream::Loose(s) => s.read(out, size, count),
            ResStream::Member(s) => s.read(out, size, count),
        }
    }

    /// Line read with a buffer of `buf.len()` bytes; the number of bytes stored before the NUL, `None` for no line.
    pub fn read_line(&mut self, buf: &mut [u8]) -> Option<usize> {
        match self {
            ResStream::Loose(s) => s.read_line(buf),
            ResStream::Member(s) => s.read_line(buf),
        }
    }

    /// Seek; 1 on success, 0 otherwise (members) / the C runtime result (loose files).
    pub fn seek(&mut self, offset: i64, origin: i32) -> i32 {
        match self {
            ResStream::Loose(s) => s.seek(offset, origin),
            ResStream::Member(s) => s.seek(offset, origin),
        }
    }

    pub fn tell(&self) -> i64 {
        match self {
            ResStream::Loose(s) => s.tell(),
            ResStream::Member(s) => s.tell(),
        }
    }

    pub fn eof(&self) -> bool {
        match self {
            ResStream::Loose(s) => s.eof(),
            ResStream::Member(s) => s.eof(),
        }
    }

    pub fn write(&mut self, data: &[u8], size: usize, count: usize) -> usize {
        match self {
            ResStream::Loose(s) => s.write(data, size, count),
            ResStream::Member(s) => s.write(data, size, count),
        }
    }

    /// The size of the resource: seeks to the end, tells, and seeks back (a member reports S, §7.2). For a member
    /// this sets the end flag as any seek to the end does.
    pub fn size_by_seek(&mut self) -> i64 {
        let here = self.tell();
        self.seek(0, 2);
        let n = self.tell();
        self.seek(here, 0);
        n
    }
}

/// An opened resource with where it was found.
#[derive(Debug)]
pub struct Opened {
    pub stream: ResStream,
    pub found: Found,
    pub attempts: Vec<Vec<u8>>,
}

/// A search result: where it was found, and the loose stream when the search opened one.
type Hit = (Found, Option<CStream>);

/// The data roots with their archives: the game's file lookup.
#[derive(Debug)]
pub struct Resources {
    roots: DataRoots,
    /// Per root (index of [`DataRoots::roots`]), its archives in archive order.
    archives: Vec<Vec<Mounted>>,
}

/// Case-folded CP1252 text with `/` for `\\`.
fn fold_bytes(text: &[u8]) -> String {
    text.iter()
        .map(|&b| {
            if b == b'\\' {
                '/'
            } else {
                vtm_platform::cp1252::byte_to_char(b.to_ascii_lowercase())
            }
        })
        .collect()
}

/// The run's load log: every archive mounted and every resource opened for reading, by resource
/// locator, with the frame of its first load. Off unless a run turns it on; process-wide, because every subsystem
/// mounts its own view of the data roots.
pub mod load_log {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct Log {
        /// The frame running now; `None` before the first frame.
        frame: Option<u64>,
        /// Locator -> frame of its first load.
        first: HashMap<String, Option<u64>>,
    }

    static ON: AtomicBool = AtomicBool::new(false);
    static LOG: Mutex<Option<Log>> = Mutex::new(None);

    /// Turns the log on (empty, before the first frame).
    pub fn enable() {
        if let Ok(mut l) = LOG.lock() {
            *l = Some(Log {
                frame: None,
                first: HashMap::new(),
            });
            ON.store(true, Ordering::SeqCst);
        }
    }

    /// Whether the log is on.
    pub fn enabled() -> bool {
        ON.load(Ordering::Relaxed)
    }

    /// The frame that runs from now on.
    pub fn set_frame(frame: u64) {
        if let Ok(mut l) = LOG.lock()
            && let Some(l) = l.as_mut()
        {
            l.frame = Some(frame);
        }
    }

    /// A load of `locator` (the first one per locator counts).
    pub fn note(locator: String) {
        if let Ok(mut l) = LOG.lock()
            && let Some(l) = l.as_mut()
        {
            let f = l.frame;
            l.first.entry(locator).or_insert(f);
        }
    }

    /// Turns the log off and returns its loads: (locator, frame of the first load), sorted by locator.
    pub fn take() -> Vec<(String, Option<u64>)> {
        ON.store(false, Ordering::SeqCst);
        let Ok(mut l) = LOG.lock() else {
            return Vec::new();
        };
        let mut v: Vec<_> = l
            .take()
            .map(|l| l.first.into_iter().collect())
            .unwrap_or_default();
        v.sort();
        v
    }
}

/// `VTM_LOG_MISSING` set: every resource that cannot be opened for reading is logged once per name (a developer
/// diagnostic; a resource that is tried under several requests is logged by its first request when none is found).
mod missing {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};

    use super::super::request::Request;

    pub fn note(request: &Request) {
        static ON: OnceLock<bool> = OnceLock::new();
        static SEEN: Mutex<Option<HashSet<Vec<u8>>>> = Mutex::new(None);
        if !*ON.get_or_init(|| std::env::var_os("VTM_LOG_MISSING").is_some()) {
            return;
        }
        if let Ok(mut seen) = SEEN.lock()
            && seen
                .get_or_insert_with(HashSet::new)
                .insert(request.name.clone())
        {
            log::warn!(
                "resource not found: {} (kind {:?})",
                String::from_utf8_lossy(&request.name),
                request.kind
            );
        }
    }
}

fn file_name_part(path: &[u8]) -> &[u8] {
    path.rsplit(|&b| b == b'\\' || b == b'/')
        .next()
        .unwrap_or(path)
}

impl Resources {
    /// Mounts the archives of every root (§4: the `*.nob` scan of fs §10.2; an archive that cannot be opened or has
    /// no end record in its last 22 bytes is skipped and does not count, §2.4).
    pub fn mount(fs: &GameFs, roots: DataRoots) -> Resources {
        let archives = roots
            .roots()
            .iter()
            .map(|root| {
                roots::open_archives(fs, root, |path| {
                    let file = fs.open_read(path).ok()?;
                    let archive = Archive::from_file(file).ok()?;
                    let file_name = file_name_part(path).to_vec();
                    Some(Mounted {
                        path: root.join(&file_name),
                        file_name,
                        archive,
                    })
                })
            })
            .collect();
        let res = Resources { roots, archives };
        if load_log::enabled() {
            for (_, m) in res.all_archives() {
                load_log::note(res.archive_locator(m));
            }
        }
        res
    }

    /// The resource locator of a mounted archive.
    pub fn archive_locator(&self, m: &Mounted) -> String {
        fold_bytes(&m.file_name)
    }

    /// The data roots.
    pub fn roots(&self) -> &DataRoots {
        &self.roots
    }

    /// The archives of root `root`, in archive order.
    pub fn archives(&self, root: usize) -> &[Mounted] {
        self.archives.get(root).map_or(&[], Vec::as_slice)
    }

    /// Every mounted archive: (root index, archive) in root order, then archive order.
    pub fn all_archives(&self) -> impl Iterator<Item = (usize, &Mounted)> {
        self.archives
            .iter()
            .enumerate()
            .flat_map(|(r, list)| list.iter().map(move |a| (r, a)))
    }

    /// The mounted archive a member result lies in.
    pub fn archive_of(&self, found: &Found) -> Option<&Mounted> {
        match found {
            Found::Member { root, archive, .. } => self.archives.get(*root)?.get(*archive),
            Found::Loose { .. } => None,
        }
    }

    fn search(
        &self,
        fs: &GameFs,
        kind: Option<AssetKind>,
        name: &[u8],
        mode: Option<CMode>,
    ) -> (Option<Hit>, Vec<Vec<u8>>) {
        let mut attempts = Vec::new();
        if name.is_empty() {
            return (None, attempts);
        }
        for probe in self.roots.probes(kind, name) {
            attempts.push(probe.loose_path.clone());
            let loose = match mode {
                Some(m) => fs.open_stream(&probe.loose_path, m).ok().map(Some),
                None => fs.open_read(&probe.loose_path).ok().map(|_| None),
            };
            if let Some(stream) = loose {
                let found = Found::Loose {
                    path: probe.loose_path,
                };
                return (Some((found, stream)), attempts);
            }
            for (ai, a) in self.archives(probe.root).iter().enumerate() {
                if let Some(index) = a.archive.find(&probe.candidate) {
                    let found = Found::Member {
                        root: probe.root,
                        archive: ai,
                        index,
                        candidate: probe.candidate,
                    };
                    return (Some((found, None)), attempts);
                }
            }
        }
        (None, attempts)
    }

    /// Looks up a request of kind `kind` (`None` = direct) named `name` without opening it.
    pub fn lookup(&self, fs: &GameFs, kind: Option<AssetKind>, name: &[u8]) -> Lookup {
        let (found, attempts) = self.search(fs, kind, name, None);
        Lookup {
            found: found.map(|(f, _)| f),
            attempts,
        }
    }

    /// Opens a request for reading: a loose file with the request's mode, or the member view of §7.
    pub fn open(&self, fs: &GameFs, request: &Request) -> Option<Opened> {
        let r = self.open_quiet(fs, request);
        if r.is_none() {
            missing::note(request);
        }
        r
    }

    fn open_quiet(&self, fs: &GameFs, request: &Request) -> Option<Opened> {
        let mode = CMode {
            write: false,
            text: request.mode.text,
        };
        let (found, attempts) = self.search(fs, request.kind, &request.name, Some(mode));
        let (found, stream) = found?;
        let stream = match stream {
            Some(s) => ResStream::Loose(s),
            None => {
                let m = self.archive_of(&found)?;
                let Found::Member { index, .. } = found else {
                    return None;
                };
                match m.archive.member_bytes(index) {
                    Ok(bytes) => ResStream::Member(MemberStream::new(bytes)),
                    Err(e) => {
                        log::warn!(
                            "archive {}: reading member {index}: {e}",
                            String::from_utf8_lossy(&m.path)
                        );
                        return None;
                    }
                }
            }
        };
        if load_log::enabled()
            && let Some(loc) = self.locator(&found)
        {
            load_log::note(loc);
        }
        Some(Opened {
            stream,
            found,
            attempts,
        })
    }

    /// Opens a resource of §6: its requests are tried in order, the first that is found is opened.
    pub fn open_resource(&self, fs: &GameFs, resource: &Resource<'_>) -> Option<Opened> {
        let requests = resource.requests();
        let r = requests.iter().find_map(|r| self.open_quiet(fs, r));
        if r.is_none()
            && let Some(first) = requests.first()
        {
            missing::note(first);
        }
        r
    }

    /// Finds a resource that a player opens by its resolved path (videos, MP3 and streamed sounds, §5.2 item 1) and
    /// returns that path when it is a loose file. A resource found only as an archive member is found but cannot be
    /// opened by the player: `None` (the video is not playable, the sound is missing). For every other family the
    /// resolved path of the first request found is returned.
    pub fn media_path(&self, fs: &GameFs, resource: &Resource<'_>) -> Option<Vec<u8>> {
        for request in resource.requests() {
            if let Some(found) = self.lookup(fs, request.kind, &request.name).found {
                if resource.needs_loose_file(&request) && !found.is_loose() {
                    return None;
                }
                return Some(found.resolved_path().to_vec());
            }
        }
        None
    }

    /// Creates a file for writing through the same places: the create of `<root>\C` for every candidate and
    /// root in order; archive members count as absent (the review's choice). Returns the stream and its path.
    pub fn create(
        &self,
        fs: &GameFs,
        kind: Option<AssetKind>,
        name: &[u8],
        text: bool,
    ) -> Result<(CStream, Vec<u8>), FsError> {
        if name.is_empty() {
            return Err(FsError::FileNotFound);
        }
        let mode = CMode { write: true, text };
        let mut last = FsError::PathNotFound;
        for probe in self.roots.probes(kind, name) {
            match fs.open_stream(&probe.loose_path, mode) {
                Ok(s) => return Ok((s, probe.loose_path)),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// The start-up listing "names with extension `ext` under `dir`": per root, its loose directory,
    /// then its archives' members in archive and central-directory order (duplicates included), a member qualifying
    /// when the extension of the file-name part of its lookup key begins with `ext`; members add the lower-case
    /// file-name part of the key, loose names are added as stored; a name equal to an earlier one under ASCII folding
    /// is dropped.
    pub fn list(&self, fs: &GameFs, dir: &[u8], ext: &[u8]) -> Vec<Vec<u8>> {
        roots::list_names(fs, &self.roots, dir, ext, |root| {
            self.archives(root)
                .iter()
                .flat_map(|a| a.archive.entries().iter().map(|e| e.key()))
                .collect()
        })
    }

    /// The resource locator of a result: a loose file by its path relative to the install root
    /// with `/` separators, a member as `<archive file name>/<member path>`; both case-folded.
    pub fn locator(&self, found: &Found) -> Option<String> {
        let text = match found {
            Found::Loose { path } => {
                let mut p: &[u8] = path;
                while let Some(rest) = p.strip_prefix(b".\\").or_else(|| p.strip_prefix(b"./")) {
                    p = rest;
                }
                p.to_vec()
            }
            Found::Member { index, .. } => {
                let m = self.archive_of(found)?;
                let mut t = m.file_name.clone();
                t.push(b'/');
                t.extend_from_slice(&m.archive.entries().get(*index)?.name);
                t
            }
        };
        Some(
            text.iter()
                .map(|&b| {
                    if b == b'\\' {
                        '/'
                    } else {
                        vtm_platform::cp1252::byte_to_char(b.to_ascii_lowercase())
                    }
                })
                .collect(),
        )
    }

    /// Whether a root is the install root.
    pub fn is_install_root(&self, root: usize) -> bool {
        self.roots
            .roots()
            .get(root)
            .is_some_and(|r| r.kind == RootKind::Install)
    }
}
