//! Entity tables: thing templates, characters, effects, clans,
//! disciplines, particles, treasure, stores, foley sets, AI classes and explosion scripts.
//!
//! * [`common`]: lines, white space, numbers, names, scanned tables and the summary shapes (ent_common §2–§6, §8).
//! * One module per file kind: [`templates`] (`.not`), [`npc`], [`effects`] (`.ned`), [`clans`] (`.ncd`),
//!   [`disciplines`] (`.ndg`, `.ndd`), [`particles`] (`.npd`), [`treasure`] (`.ntt`), [`stores`] (`.nbs`),
//!   [`foley`] (`.nag`), [`ai`] (`.nai`), [`explosions`] (`.nex`).
//! * [`Tables`]: the start-up tables read in the order of ent_common §7; [`Loader`]: the on-demand kinds, each read
//!   once and kept.
//!
//! Every parser reads a member through the member view of archive_lookup §7 ([`common::member_lines`]). A loose copy
//! (archive_lookup §7.3) is read with the C runtime's mode first and its delivered bytes are then cut into lines the
//! same way, which gives the same result for every file with CR LF line ends and no 0x1A byte (ent_common §2).

pub mod ai;

pub mod clans;
pub mod common;
pub mod disciplines;
pub mod effects;
pub mod explosions;
pub mod foley;
pub mod npc;
pub mod particles;
pub mod stores;
pub mod templates;
pub mod treasure;

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;

use sha2::{Digest, Sha256};
use vtm_platform::fs::GameFs;
use vtm_platform::fs::roots::AssetKind;

use crate::archive::ext::{append, cut, replace, strip};
use crate::archive::{Found, Request, ResStream, Resource, Resources, RulesFile};

pub use common::{SumValue, Summary, Unknown};

/// The entity-table kinds (file extensions) of ent_common's table, `txt` aside (out of scope, npc §9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntKind {
    Not,
    Npc,
    Ned,
    Ncd,
    Ndd,
    Ndg,
    Npd,
    Ntt,
    Nbs,
    Nag,
    Nai,
    Nex,
}

impl EntKind {
    pub const ALL: [EntKind; 12] = [
        EntKind::Not,
        EntKind::Npc,
        EntKind::Ned,
        EntKind::Ncd,
        EntKind::Ndd,
        EntKind::Ndg,
        EntKind::Npd,
        EntKind::Ntt,
        EntKind::Nbs,
        EntKind::Nag,
        EntKind::Nai,
        EntKind::Nex,
    ];

    /// The kind as the `loaded` records write it.
    pub fn name(self) -> &'static str {
        match self {
            EntKind::Not => "not",
            EntKind::Npc => "npc",
            EntKind::Ned => "ned",
            EntKind::Ncd => "ncd",
            EntKind::Ndd => "ndd",
            EntKind::Ndg => "ndg",
            EntKind::Npd => "npd",
            EntKind::Ntt => "ntt",
            EntKind::Nbs => "nbs",
            EntKind::Nag => "nag",
            EntKind::Nai => "nai",
            EntKind::Nex => "nex",
        }
    }

    /// The kind of a file name: the extension of its last component, case-folded (loaded_data §3 item 6).
    pub fn of_name(name: &[u8]) -> Option<EntKind> {
        let last = name
            .rsplit(|&b| b == b'/' || b == b'\\')
            .next()
            .unwrap_or(name);
        let dot = last.iter().rposition(|&b| b == b'.')?;
        let ext = last[dot + 1..].to_ascii_lowercase();
        EntKind::ALL
            .into_iter()
            .find(|k| k.name().as_bytes() == ext.as_slice())
    }
}

/// The summary of a `txt` table: the
/// named shape of §4.8 over the data lines, each record named by its first token.
pub fn txt_summary(bytes: &[u8]) -> Summary {
    use common::{LineRule, NamedShape, Ws, is_scanned_data_line, member_lines, tokens};
    let mut shape = NamedShape::new();
    for line in member_lines(bytes, LineRule::L510) {
        if !is_scanned_data_line(&line) {
            continue;
        }
        let toks = tokens(&line, Ws::Ws6);
        shape.line(&toks);
        if let Some(first) = toks.first() {
            shape.record(&first.to_ascii_lowercase());
        }
    }
    shape.finish(false)
}

/// The summary of a file of a kind from its bytes (loaded_data §5.4). `assets` is used by the `nag` summary only
/// (`sounds_distinct` counts entries whose sound is found).
pub fn summary(kind: EntKind, bytes: &[u8], assets: &dyn Assets) -> Summary {
    match kind {
        EntKind::Not => templates::summary(bytes),
        EntKind::Npc => npc::summary(bytes),
        EntKind::Ned => effects::summary(bytes),
        EntKind::Ncd => clans::summary(bytes),
        EntKind::Ndd => disciplines::disciplines_summary(bytes),
        EntKind::Ndg => disciplines::groups_summary(bytes),
        EntKind::Npd => particles::summary(bytes),
        EntKind::Ntt => treasure::summary(bytes),
        EntKind::Nbs => stores::summary(bytes),
        EntKind::Nag => foley::summary(bytes, assets),
        EntKind::Nai => ai::summary(bytes),
        EntKind::Nex => explosions::summary(bytes),
    }
}

/// The game resources the tables check for existence: images (icons) and sounds.
pub trait Assets {
    /// A UI image: `.tga` appended when the file-name part has no extension, kind "user interface,
    /// fonts".
    fn ui_image(&self, name: &[u8]) -> bool;
    /// A sound that is not streamed (archive_lookup §6).
    fn sound(&self, name: &[u8]) -> bool;
}

/// Every image and sound exists (for tests without an install).
pub struct AllAssets;

impl Assets for AllAssets {
    fn ui_image(&self, _: &[u8]) -> bool {
        true
    }
    fn sound(&self, _: &[u8]) -> bool {
        true
    }
}

/// The images and sounds of an install, found through the resource lookup (results cached).
pub struct InstallAssets<'a> {
    fs: &'a GameFs,
    res: &'a Resources,
    cache: RefCell<HashMap<(bool, Vec<u8>), bool>>,
}

impl<'a> InstallAssets<'a> {
    pub fn new(fs: &'a GameFs, res: &'a Resources) -> InstallAssets<'a> {
        InstallAssets {
            fs,
            res,
            cache: RefCell::new(HashMap::new()),
        }
    }

    fn cached(&self, sound: bool, name: &[u8], f: impl FnOnce() -> bool) -> bool {
        let key = (sound, name.to_ascii_lowercase());
        if let Some(&v) = self.cache.borrow().get(&key) {
            return v;
        }
        let v = f();
        self.cache.borrow_mut().insert(key, v);
        v
    }
}

impl Assets for InstallAssets<'_> {
    fn ui_image(&self, name: &[u8]) -> bool {
        self.cached(false, name, || {
            let n = append(name, b"tga");
            self.res
                .lookup(self.fs, Some(AssetKind::Interface), &n)
                .found
                .is_some()
        })
    }

    fn sound(&self, name: &[u8]) -> bool {
        self.cached(true, name, || {
            sound_requests(name)
                .iter()
                .any(|(kind, n)| self.res.lookup(self.fs, Some(*kind), n).found.is_some())
        })
    }
}

/// The lookups of a sound that is not streamed, as foley §3 states their outcome: n = the name lower-cased, cut to
/// 31 bytes, extension stripped; then n with `WAV` **appended** (archive_lookup §6.1) in the sound-effect directories,
/// then n with the extension replaced by `MP3` in the streamed-audio directories.
///
/// For every name whose stripped form has no extension this is the request of archive_lookup §6 ("`+.WAV`"). For a
/// doubled extension foley §3 states that `golem_fs_03.wav.wav` finds `golem_fs_03.wav`, which only the "append"
/// reading gives (open point of this batch's report).
pub fn sound_requests(name: &[u8]) -> [(AssetKind, Vec<u8>); 2] {
    let base = strip(&cut(name, crate::archive::request::NAME_MAX).to_ascii_lowercase());
    [
        (AssetKind::SoundEffects, append(&base, b"WAV")),
        (AssetKind::StreamedAudio, replace(&base, b"MP3")),
    ]
}

/// One file read by a loader: what a `loaded` record states (loaded_data §2, §3).
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedFile {
    /// The resource locator (loaded_data §3).
    pub res: String,
    pub kind: EntKind,
    /// Size and SHA-256 of the file as stored.
    pub bytes: u64,
    pub sha256: String,
    pub summary: Summary,
}

/// SHA-256 as 64 lowercase hex digits.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// A resource read in full: its locator, its stored bytes, and the bytes the loader's reads deliver (the same for a
/// member; for a loose file those of the C runtime stream in the request's mode).
pub struct ReadFile {
    pub res: String,
    pub stored: Vec<u8>,
    pub content: Vec<u8>,
}

/// Opens a request and reads it in full; `None` when the lookup finds nothing.
pub fn read_request(fs: &GameFs, res: &Resources, request: &Request) -> Option<ReadFile> {
    let mut opened = res.open(fs, request)?;
    let locator = res.locator(&opened.found)?;
    let (stored, content) = match &mut opened.stream {
        ResStream::Member(m) => (m.bytes().to_vec(), m.bytes().to_vec()),
        stream @ ResStream::Loose(_) => {
            let mut content = Vec::new();
            let mut buf = vec![0u8; 1 << 16];
            loop {
                let n = buf.len();
                let k = stream.read(&mut buf, 1, n);
                if k == 0 {
                    break;
                }
                content.extend_from_slice(&buf[..k]);
            }
            let stored = match &opened.found {
                Found::Loose { path } => fs
                    .open_read(path)
                    .ok()
                    .and_then(|mut f| {
                        let mut v = Vec::new();
                        std::io::Read::read_to_end(&mut f, &mut v).ok().map(|_| v)
                    })
                    .unwrap_or_else(|| content.clone()),
                Found::Member { .. } => content.clone(),
            };
            (stored, content)
        }
    };
    Some(ReadFile {
        res: locator,
        stored,
        content,
    })
}

/// Reads the first request of a resource that is found.
pub fn read_resource(fs: &GameFs, res: &Resources, resource: &Resource<'_>) -> Option<ReadFile> {
    resource
        .requests()
        .iter()
        .find_map(|r| read_request(fs, res, r))
}

fn loaded(kind: EntKind, f: &ReadFile, assets: &dyn Assets) -> LoadedFile {
    LoadedFile {
        res: f.res.clone(),
        kind,
        bytes: f.stored.len() as u64,
        sha256: sha256_hex(&f.stored),
        summary: summary(kind, &f.content, assets),
    }
}

/// The start-up tables (ent_common §7), read once per run in an order that meets the reference constraints:
/// templates, `game.npd`, `effects.ned`, `game.ndg`, `game.ndd`, `game.ntt`, `game.ncd`.
#[derive(Debug, Default)]
pub struct Tables {
    pub templates: templates::TemplateTable,
    pub particles: particles::Particles,
    pub effects: effects::Effects,
    pub groups: disciplines::Groups,
    pub disciplines: disciplines::Disciplines,
    pub treasure: treasure::Treasure,
    pub clans: clans::Clans,
    /// The files read, in reading order.
    pub loaded: Vec<LoadedFile>,
}

impl Tables {
    /// Reads every start-up table from the install. A missing file leaves its table empty (ent_common §7).
    pub fn load(fs: &GameFs, res: &Resources, assets: &dyn Assets) -> Tables {
        let mut t = Tables::default();
        let mut names: Vec<Vec<u8>> = templates::STARTUP_FILES
            .iter()
            .map(|n| n.to_vec())
            .collect();
        // Further files of the templates listing whose name begins with `_`, in listing order.
        names.extend(
            res.list(fs, b"Misc\\Templates", b"not")
                .into_iter()
                .filter(|n| n.first() == Some(&b'_')),
        );
        for n in names {
            t.load_template_file(fs, res, assets, &n);
        }
        if let Some(f) = read_resource(fs, res, &Resource::Rules(RulesFile::Particles)) {
            t.particles = particles::Particles::parse(&f.content, &t.templates);
            t.loaded.push(loaded(EntKind::Npd, &f, assets));
        }
        if let Some(f) = read_resource(fs, res, &Resource::Rules(RulesFile::Effects)) {
            t.effects = effects::Effects::parse(&f.content, assets);
            t.loaded.push(loaded(EntKind::Ned, &f, assets));
        }
        if let Some(f) = read_resource(fs, res, &Resource::Rules(RulesFile::DisciplineGroups)) {
            t.groups = disciplines::Groups::parse(&f.content, assets);
            t.loaded.push(loaded(EntKind::Ndg, &f, assets));
        }
        if !t.groups.groups.is_empty()
            && let Some(f) = read_resource(fs, res, &Resource::Rules(RulesFile::Disciplines))
        {
            t.disciplines = disciplines::Disciplines::parse(&f.content, &t.groups, assets);
            t.loaded.push(loaded(EntKind::Ndd, &f, assets));
        }
        if let Some(f) = read_resource(fs, res, &Resource::TreasureTables) {
            t.treasure = treasure::Treasure::parse(&f.content, &t.effects, &t.templates);
            t.loaded.push(loaded(EntKind::Ntt, &f, assets));
        }
        if let Some(f) = read_resource(fs, res, &Resource::Rules(RulesFile::Clans)) {
            t.clans = clans::Clans::parse(&f.content, &t.templates, &t.groups, assets);
            t.loaded.push(loaded(EntKind::Ncd, &f, assets));
        }
        t
    }

    /// Reads a template file by name (the start-up files, or a file a scene names) unless a file of that requested
    /// name was read already. Returns whether the file is in the table afterwards.
    pub fn load_template_file(
        &mut self,
        fs: &GameFs,
        res: &Resources,
        assets: &dyn Assets,
        name: &[u8],
    ) -> bool {
        let requested = append(name, b"NOT");
        if self.templates.has_file(&requested) {
            return true;
        }
        let Some(f) = read_resource(fs, res, &Resource::Templates(name)) else {
            return false;
        };
        self.loaded.push(loaded(EntKind::Not, &f, assets));
        match templates::parse(&f.content) {
            Ok(file) => {
                self.templates.add_file(&requested, file);
                true
            }
            Err(_) => false,
        }
    }
}

/// The on-demand kinds (ent_common §7): each file is read once and kept; later requests share the result.
pub struct Loader<'a> {
    fs: &'a GameFs,
    res: &'a Resources,
    assets: &'a dyn Assets,
    pub tables: &'a Tables,
    /// Every file read, in reading order (one per locator).
    pub loaded: Vec<LoadedFile>,
    characters: HashMap<Vec<u8>, Option<npc::CharacterFile>>,
    foley: HashMap<Vec<u8>, Option<foley::FoleySet>>,
    ai: HashMap<Vec<u8>, Option<ai::AiClass>>,
    explosions: HashMap<Vec<u8>, explosions::Script>,
    stores: HashMap<Vec<u8>, Option<stores::Store>>,
}

impl<'a> Loader<'a> {
    pub fn new(
        fs: &'a GameFs,
        res: &'a Resources,
        assets: &'a dyn Assets,
        tables: &'a Tables,
    ) -> Loader<'a> {
        Loader {
            fs,
            res,
            assets,
            tables,
            loaded: Vec::new(),
            characters: HashMap::new(),
            foley: HashMap::new(),
            ai: HashMap::new(),
            explosions: HashMap::new(),
            stores: HashMap::new(),
        }
    }

    fn read(&mut self, kind: EntKind, resource: &Resource<'_>) -> Option<ReadFile> {
        let f = read_resource(self.fs, self.res, resource)?;
        if !self.loaded.iter().any(|l| l.res == f.res) {
            self.loaded.push(loaded(kind, &f, self.assets));
        }
        Some(f)
    }

    /// A character file, by the template's id-59 payload.
    pub fn character(&mut self, name: &[u8]) -> Option<&npc::CharacterFile> {
        let key = name.to_ascii_lowercase();
        if !self.characters.contains_key(&key) {
            let v = self
                .read(EntKind::Npc, &Resource::Character(name))
                .map(|f| npc::parse(&f.content, self.tables));
            self.characters.insert(key.clone(), v);
        }
        self.characters.get(&key)?.as_ref()
    }

    /// A foley set, by file name.
    pub fn foley(&mut self, name: &[u8]) -> Option<&foley::FoleySet> {
        let key = name.to_ascii_lowercase();
        if !self.foley.contains_key(&key) {
            let v = self
                .read(EntKind::Nag, &Resource::Foley(name))
                .map(|f| foley::FoleySet::parse(&f.content, self.assets));
            self.foley.insert(key.clone(), v);
        }
        self.foley.get(&key)?.as_ref()
    }

    /// An AI class, by file name.
    pub fn ai(&mut self, name: &[u8]) -> Option<&ai::AiClass> {
        let key = name.to_ascii_lowercase();
        if !self.ai.contains_key(&key) {
            let v = self
                .read(EntKind::Nai, &Resource::Ai(name))
                .map(|f| ai::AiClass::parse(&f.content, &self.tables.disciplines));
            self.ai.insert(key.clone(), v);
        }
        self.ai.get(&key)?.as_ref()
    }

    /// An explosion script. A script without an accepted command is not kept: the request yields
    /// nothing and the next request reads the file again.
    pub fn explosion(&mut self, name: &[u8]) -> Option<&explosions::Script> {
        let key = name.to_ascii_lowercase();
        if !self.explosions.contains_key(&key) {
            let f = self.read(EntKind::Nex, &Resource::Explosion(name))?;
            let s = explosions::Script::parse(&f.content, &self.tables.templates);
            if !s.is_kept() {
                return None;
            }
            self.explosions.insert(key.clone(), s);
        }
        self.explosions.get(&key)
    }

    /// A store file, by name as given.
    pub fn store(&mut self, name: &[u8]) -> Option<&stores::Store> {
        let key = name.to_ascii_lowercase();
        if !self.stores.contains_key(&key) {
            let v = self
                .read(EntKind::Nbs, &Resource::Store(name))
                .map(|f| stores::Store::parse(&f.content, &self.tables.templates));
            self.stores.insert(key.clone(), v);
        }
        self.stores.get(&key)?.as_ref()
    }
}
