//! Game-relative path roots (spec platform/fs §10.1-§10.4): the data roots, the asset candidate order, the archive
//! scan of each root and the start-up name listings.
//!
//! Archive contents are the archive format's business: callers pass closures that open an archive or look a name up
//! in the archives of one root.

use super::{CMode, CStream, GameFs};

/// The asset kinds and their sub-directories, in search order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AssetKind {
    Ai,
    /// Both chronicle kinds (the second one is not used by this build, §10.3).
    Chronicles,
    Conversations,
    /// Not used by any request of this build.
    Crypt,
    Explosions,
    KeyframeAnims,
    Levels,
    /// Materials and textures.
    Materials,
    Models,
    Motions,
    Quests,
    /// Clans, disciplines, effects.
    RulesData,
    Scenes,
    SoundEffects,
    Stores,
    StreamedAudio,
    StringTables,
    Templates,
    TreasureTables,
    /// User interface and fonts.
    Interface,
    Video,
    /// Voice tables and one further string kind (the latter not used by this build, §10.3).
    VoiceTables,
}

impl AssetKind {
    /// The sub-directories searched for this kind, in order.
    pub fn subdirs(self) -> &'static [&'static str] {
        match self {
            AssetKind::Ai => &["Misc\\AI"],
            AssetKind::Chronicles => &["Chronicles"],
            AssetKind::Conversations => &["Conversations"],
            AssetKind::Crypt => &["Crypt"],
            AssetKind::Explosions => &["Misc\\Explosions"],
            AssetKind::KeyframeAnims => &["3D\\Anims"],
            AssetKind::Levels => &["Levels"],
            AssetKind::Materials => &[
                "Ui\\Materials",
                "Ui\\Icons",
                "Materials",
                "3D\\Materials",
                "Materials\\General",
                "Materials\\Prague",
                "Materials\\Vienna",
                "Materials\\London",
                "Materials\\New_York",
            ],
            AssetKind::Models => &["3D\\Models"],
            AssetKind::Motions => &["3D\\Motions"],
            AssetKind::Quests => &["Quests"],
            AssetKind::RulesData | AssetKind::TreasureTables => &["Misc"],
            AssetKind::Scenes => &["Scenes"],
            AssetKind::SoundEffects => &[
                "Sounds\\Objects",
                "Sounds\\Actors",
                "Sounds\\Voice",
                "Sounds\\Environment",
                "Sounds\\Gameplay",
                "Misc\\Foley",
            ],
            AssetKind::Stores => &["Stores"],
            AssetKind::StreamedAudio => {
                &["Sounds\\Dialog", "Sounds\\StereoAmbient", "Sounds\\Music"]
            }
            AssetKind::StringTables => &["Strings", "Misc"],
            AssetKind::Templates => &["Misc\\Templates"],
            AssetKind::Interface => &["Ui", "Ui\\Materials", "Ui\\Icons"],
            AssetKind::Video => &["Video"],
            AssetKind::VoiceTables => &["Strings"],
        }
    }

    /// Whether the CD root is searched for this kind (levels, video, streamed audio).
    pub fn uses_cd_root(self) -> bool {
        matches!(
            self,
            AssetKind::Levels | AssetKind::Video | AssetKind::StreamedAudio
        )
    }
}

/// Which data root a [`Root`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootKind {
    User,
    Install,
    Cd,
}

/// A configured data root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub kind: RootKind,
    /// The root's path as the game forms it (`.` for the install root).
    pub path: Vec<u8>,
}

impl Root {
    /// `<root>\<rel>`, or `rel` as is for the install root.
    pub fn join(&self, rel: &[u8]) -> Vec<u8> {
        if self.kind == RootKind::Install {
            return rel.to_vec();
        }
        let mut out = self.path.clone();
        out.push(b'\\');
        out.extend_from_slice(rel);
        out
    }
}

/// The CD root's path: `<drive>\Setup`, or the root-relative `\Setup` when no drive is known.
pub fn cd_root_path(drive: Option<&[u8]>) -> Vec<u8> {
    let mut out = drive.unwrap_or_default().to_vec();
    out.extend_from_slice(b"\\Setup");
    out
}

/// The data roots in search order: user (optional), install, CD (optional).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataRoots {
    roots: Vec<Root>,
}

impl DataRoots {
    /// Configure the roots. `user_dir` (from `-user <dir>`) is kept only when an existence test of it succeeds.
    /// `cd_root` is the CD root's path ([`cd_root_path`]) when the CD root is configured at all.
    pub fn configure(fs: &GameFs, user_dir: Option<&[u8]>, cd_root: Option<Vec<u8>>) -> DataRoots {
        let mut roots = Vec::new();
        if let Some(u) = user_dir.filter(|u| fs.exists(u)) {
            roots.push(Root {
                kind: RootKind::User,
                path: u.to_vec(),
            });
        }
        roots.push(Root {
            kind: RootKind::Install,
            path: b".".to_vec(),
        });
        if let Some(cd) = cd_root {
            roots.push(Root {
                kind: RootKind::Cd,
                path: cd,
            });
        }
        DataRoots { roots }
    }

    pub fn roots(&self) -> &[Root] {
        &self.roots
    }

    /// The probes for an asset, in order: for each candidate (`<sub>\<name>` per sub-directory, then `name`),
    /// each root that may be searched. `kind = None` is a request that bypasses the kind lists (it consults every root,
    /// with `name` as the only candidate).
    pub fn probes(&self, kind: Option<AssetKind>, name: &[u8]) -> Vec<Probe> {
        let mut candidates: Vec<Vec<u8>> = Vec::new();
        for sub in kind.map(AssetKind::subdirs).unwrap_or_default() {
            let mut c = sub.as_bytes().to_vec();
            c.push(b'\\');
            c.extend_from_slice(name);
            candidates.push(c);
        }
        candidates.push(name.to_vec());
        let cd_ok = kind.is_none_or(AssetKind::uses_cd_root);
        let mut out = Vec::new();
        for candidate in candidates {
            for (root, r) in self.roots.iter().enumerate() {
                if r.kind == RootKind::Cd && !cd_ok {
                    continue;
                }
                out.push(Probe {
                    root,
                    loose_path: r.join(&candidate),
                    candidate: candidate.clone(),
                });
            }
        }
        out
    }
}

/// The C runtime mode the game opens a file for reading with, by its extension (ASCII case-insensitive): text
/// (`rt`) for conversations `.nco`, characters `.npc`, treasure tables `.ntt`, voice tables `.nvo`, explosions `.nex`
/// and string tables `.nls`; text (`r`, the same as `rt`) for UI layouts `.nui` and storyteller lists `.nst`; binary
/// (`rb`) for everything else (saves, worlds, camera paths, levels, models, textures, sounds, ...). The game's
/// existence test of the next free screenshot name uses mode `r` and only checks that the open succeeds.
pub fn read_mode_for(name: &[u8]) -> CMode {
    const TEXT: [&[u8]; 8] = [
        b"nco", b"npc", b"ntt", b"nvo", b"nex", b"nls", b"nui", b"nst",
    ];
    let base = name
        .rsplit(|&b| b == b'\\' || b == b'/')
        .next()
        .unwrap_or_default();
    let text = base
        .iter()
        .rposition(|&b| b == b'.')
        .is_some_and(|dot| TEXT.iter().any(|e| base[dot + 1..].eq_ignore_ascii_case(e)));
    CMode { write: false, text }
}

/// One step of an asset search: the loose file first, then the archives of root `root` with `candidate`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probe {
    /// Index into [`DataRoots::roots`].
    pub root: usize,
    pub loose_path: Vec<u8>,
    /// The name looked up in the root's archives (the archive layer lower-cases it).
    pub candidate: Vec<u8>,
}

/// Where an asset was found. A loose file is a C runtime stream with the loose-file semantics of §6.3; an archive
/// member keeps the archive layer's own semantics, the two are never mixed.
#[derive(Debug)]
pub enum Asset<A> {
    Loose(CStream),
    Archive(A),
}

/// Open an asset for reading with the C runtime mode the game uses for its kind of file (§6.5: `rt`/`r` for
/// the text files, `rb` otherwise): the first success among the probes wins. `in_archives(root, candidate)` looks
/// the candidate up in that root's archives. A write `mode` is treated as `rb`.
pub fn open_asset<A>(
    fs: &GameFs,
    roots: &DataRoots,
    kind: Option<AssetKind>,
    name: &[u8],
    mode: CMode,
    mut in_archives: impl FnMut(usize, &[u8]) -> Option<A>,
) -> Option<Asset<A>> {
    let mode = CMode {
        write: false,
        text: mode.text && !mode.write,
    };
    for probe in roots.probes(kind, name) {
        if let Ok(f) = fs.open_stream(&probe.loose_path, mode) {
            return Some(Asset::Loose(f));
        }
        if let Some(a) = in_archives(probe.root, &probe.candidate) {
            return Some(Asset::Archive(a));
        }
    }
    None
}

/// At most this many archives are kept per root.
pub const MAX_ARCHIVES_PER_ROOT: usize = 64;

/// The archive scan of one root: `<root>\*.nob` in enumeration order, names starting with `.` skipped.
/// `open` receives each archive's path; every matching entry is tried (a directory whose name matches is one more
/// archive that fails to open); archives it cannot open are not kept and do not count; scanning stops once
/// [`MAX_ARCHIVES_PER_ROOT`] are kept or the enumeration ends.
pub fn open_archives<A>(
    fs: &GameFs,
    root: &Root,
    mut open: impl FnMut(&[u8]) -> Option<A>,
) -> Vec<A> {
    let mut kept = Vec::new();
    let Ok(search) = fs.find(join(&root.path, b"*.nob")) else {
        return kept;
    };
    for entry in search {
        if entry.name.first() == Some(&b'.') {
            continue;
        }
        if let Some(a) = open(&join(&root.path, &entry.name)) {
            kept.push(a);
            if kept.len() == MAX_ARCHIVES_PER_ROOT {
                break;
            }
        }
    }
    kept
}

fn join(dir: &[u8], name: &[u8]) -> Vec<u8> {
    let mut out = dir.to_vec();
    out.push(b'\\');
    out.extend_from_slice(name);
    out
}

/// "List all names with extension `ext` under directory `dir`". For each root in order: the loose
/// enumeration `dir\*.ext` relative to the current directory, then every entry name of that root's archives
/// (`archive_names(root)`) whose extension begins with `ext`. A name (the part after the last `\` or `/`) is added
/// only when no ASCII case-folded equal name is listed yet. The loose part takes every entry the enumeration returns,
/// directories included. No cap is imposed on the list.
pub fn list_names(
    fs: &GameFs,
    roots: &DataRoots,
    dir: &[u8],
    ext: &[u8],
    mut archive_names: impl FnMut(usize) -> Vec<Vec<u8>>,
) -> Vec<Vec<u8>> {
    let dir = if dir.is_empty() { &b"."[..] } else { dir };
    let mut pattern = join(dir, b"*.");
    pattern.extend_from_slice(ext);
    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut add = |name: &[u8]| {
        if !out.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            out.push(name.to_vec());
        }
    };
    for root in 0..roots.roots.len() {
        if let Ok(search) = fs.find(&pattern) {
            for e in search {
                add(&e.name);
            }
        }
        for entry in archive_names(root) {
            let base = entry
                .rsplit(|&b| b == b'\\' || b == b'/')
                .next()
                .unwrap_or_default();
            let Some(dot) = base.iter().rposition(|&b| b == b'.') else {
                continue;
            };
            let e = &base[dot + 1..];
            if e.len() >= ext.len() && e[..ext.len()].eq_ignore_ascii_case(ext) {
                add(base);
            }
        }
    }
    out
}
