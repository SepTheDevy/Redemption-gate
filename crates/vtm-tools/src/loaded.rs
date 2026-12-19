//! The `loaded` record of one resource locator: the file the locator names in
//! the install (an archive, an archive member or a loose file), its size and SHA-256, and the summary of its kind by
//! the resource parsers. The engine uses it for the `loaded` records of a run.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};
use vtm_audio::info::FileKind;
use vtm_formats::archive::{MemberStream, Mounted, ResStream, Resources};
use vtm_formats::ent::{EntKind, InstallAssets};
use vtm_formats::lipsync;
use vtm_formats::model_census::{Member, member_summary};
use vtm_formats::nfd;
use vtm_formats::nui::{self, AcceptAll, Variant};
use vtm_platform::fs::roots::DataRoots;
use vtm_platform::fs::{CMode, GameFs};
use vtm_trace::dump::Loaded;
use vtm_trace::loaded::{kind_of_res, member_res, payload_hash};

use crate::story::{self, STORY_KINDS, StoryFile, line_rule};

/// The install's files by resource locator.
pub struct Producer {
    fs: GameFs,
    res: Resources,
    /// Member locator -> (index into the install root's archives, entry index).
    members: HashMap<String, (usize, usize)>,
}

/// Where a locator points.
enum Place<'a> {
    Archive(&'a Mounted),
    Member(&'a Mounted, usize),
    Loose(Vec<u8>),
}

impl Producer {
    /// The install at `dir`, install root only (a test run has no user or CD root).
    pub fn new(dir: &Path) -> Option<Producer> {
        let fs = GameFs::new(dir).ok()?;
        let res = Resources::mount(&fs, DataRoots::configure(&fs, None, None));
        let mut members = HashMap::new();
        for (ai, m) in install_archives(&res).enumerate() {
            let archive = String::from_utf8_lossy(&m.file_name).into_owned();
            for (i, e) in m.archive.entries().iter().enumerate() {
                if e.is_dir() {
                    continue;
                }
                let path = vtm_platform::cp1252::decode(&e.name);
                members
                    .entry(member_res(&archive, &path))
                    .or_insert((ai, i));
            }
        }
        Some(Producer { fs, res, members })
    }

    fn place(&self, locator: &str) -> Option<Place<'_>> {
        if let Some(&(ai, i)) = self.members.get(locator) {
            return Some(Place::Member(install_archives(&self.res).nth(ai)?, i));
        }
        if let Some(m) =
            install_archives(&self.res).find(|m| self.res.archive_locator(m) == locator)
        {
            return Some(Place::Archive(m));
        }
        Some(Place::Loose(locator.replace('/', "\\").into_bytes()))
    }

    /// The record of `locator` with `first_cp`; `None` when the locator names no kind in scope or no file.
    pub fn record(&self, locator: &str, first_cp: Option<String>) -> Option<Loaded> {
        let kind = kind_of_res(locator)?;
        let place = self.place(locator)?;
        let mut rec = match place {
            Place::Archive(m) => {
                let mut f = self.fs.open_read(&m.path).ok()?;
                let mut h = Sha256::new();
                let mut buf = vec![0u8; 1 << 20];
                let mut bytes = 0u64;
                loop {
                    let n = f.read(&mut buf).ok()?;
                    if n == 0 {
                        break;
                    }
                    bytes += n as u64;
                    h.update(&buf[..n]);
                }
                let sha: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
                Loaded::for_res(locator, bytes, sha, None, crate::arch::nob_summary(m))?
            }
            Place::Member(m, i) => {
                let bytes = m.archive.member_bytes(i).ok()?;
                let archive = String::from_utf8_lossy(&m.file_name).into_owned();
                let path = vtm_platform::cp1252::decode(&m.archive.entries()[i].name);
                let lines = |piece, ov| {
                    vtm_formats::story_text::stream_pieces(
                        &mut ResStream::Member(MemberStream::new(bytes.clone())),
                        piece,
                        ov,
                    )
                };
                self.summarise(locator, kind, &archive, &path, &bytes, lines)?
            }
            Place::Loose(path) => {
                let host = self.fs.host_path(&path).ok()?;
                let bytes = std::fs::read(host).ok()?;
                let text = kind == "nst";
                let lines = |piece, ov| {
                    let mode = CMode { write: false, text };
                    match self.fs.open_stream(&path, mode) {
                        Ok(s) => vtm_formats::story_text::stream_pieces(
                            &mut ResStream::Loose(s),
                            piece,
                            ov,
                        ),
                        Err(_) => Vec::new(),
                    }
                };
                let p = vtm_platform::cp1252::decode(&path);
                self.summarise(locator, kind, "", &p, &bytes, lines)?
            }
        };
        rec.first_cp = first_cp;
        rec.canonicalise();
        Some(rec)
    }

    /// The record of a file's bytes by its kind; `lines` reads the line pieces of a story file.
    fn summarise(
        &self,
        locator: &str,
        kind: &'static str,
        archive: &str,
        path: &str,
        bytes: &[u8],
        lines: impl Fn(usize, vtm_formats::story_text::Overflow) -> Vec<Vec<u8>>,
    ) -> Option<Loaded> {
        let with = |summary| {
            Loaded::for_res(
                locator,
                bytes.len() as u64,
                payload_hash(bytes),
                None,
                summary,
            )
        };
        match kind {
            "nil" | "nsd" | "ncp" => {
                vtm_formats::world::summary::loaded_record(locator, bytes).ok()
            }
            "nod" | "nad" | "nms" | "tga" | "nam" => {
                let m = Member {
                    archive,
                    path: path.to_string(),
                    res: locator.to_string(),
                    kind,
                    bytes: bytes.to_vec(),
                };
                with(member_summary(&self.fs, &self.res, &m))
            }
            "nui" => {
                let lines = vtm_formats::text::member_lines_max(bytes, nui::LINE_BYTES);
                with(nui::summary(&nui::parse(
                    &lines,
                    Variant::Normal,
                    &mut AcceptAll,
                )))
            }
            "nfd" => with(nfd::summary(bytes)),
            "wav" => with(vtm_audio::assets::summary(bytes, FileKind::Wav)),
            "mp3" => with(vtm_audio::assets::summary(bytes, FileKind::Mp3)),
            "bik" => with(bik_summary(bytes)),
            "nlp" => {
                let mut s = ResStream::Member(MemberStream::new(bytes.to_vec()));
                let (_, track) = lipsync::read(&mut s);
                with(lipsync::summary(&track))
            }
            k if STORY_KINDS.contains(&k) => {
                let (piece, ov) = line_rule(k);
                let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
                let f = StoryFile {
                    res: locator.to_string(),
                    kind: STORY_KINDS.iter().copied().find(|s| *s == k)?,
                    scope: "sp",
                    name: name.as_bytes().to_vec(),
                    bytes: bytes.to_vec(),
                    lines: lines(piece, ov),
                };
                with(story::summary(&f.parse()))
            }
            // `loaded data` §5.4: the `txt` table (the multiplayer model list).
            "txt" => with(crate::ent::summary_json(&vtm_formats::ent::txt_summary(
                bytes,
            ))),
            _ => {
                let ek = EntKind::of_name(locator.as_bytes())?;
                let assets = InstallAssets::new(&self.fs, &self.res);
                let s = vtm_formats::ent::summary(ek, bytes, &assets);
                with(crate::ent::summary_json(&s))
            }
        }
    }
}

/// The summary of a `.bik` file; `rejected` when the
/// header does not parse.
fn bik_summary(bytes: &[u8]) -> std::collections::BTreeMap<String, serde_json::Value> {
    let mut s = std::collections::BTreeMap::new();
    let Ok(h) = vtm_video::bik::BinkHeader::parse(bytes) else {
        s.insert("status".into(), "rejected".into());
        return s;
    };
    s.insert("status".into(), "ok".into());
    for (k, v) in [
        ("width", h.width),
        ("height", h.height),
        ("frames", h.frames),
        ("rate_num", h.rate_num),
        ("rate_den", h.rate_den),
        ("audio_tracks", h.tracks.len() as u32),
        ("audio_rate", h.tracks.first().map_or(0, |t| t.rate)),
        (
            "audio_channels",
            h.tracks.first().map_or(0, |t| u32::from(t.channels())),
        ),
    ] {
        s.insert(k.into(), v.into());
    }
    s
}

fn install_archives(res: &Resources) -> impl Iterator<Item = &Mounted> {
    res.all_archives()
        .filter(|(root, _)| res.is_install_root(*root))
        .map(|(_, m)| m)
}
