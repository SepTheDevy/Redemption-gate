//! The census of the model family over an install (`census.tsv`): every `.nod`, `.nad`,
//! `.nms`, `.tga` and `.nam` member of the install's archives, parsed by its module, with the counts of the census
//! rows plus the parse status and byte accounting of every format.

use std::collections::{BTreeMap, HashSet};

use vtm_platform::fs::GameFs;
use vtm_platform::fs::roots::DataRoots;

use crate::archive::{Resource, Resources};
use crate::nam::{self, KEYWORDS, LookupImages};
use crate::nms;
use crate::nod;
use crate::text::member_lines;
use crate::tga::{self, Header, TextureMode};
use crate::{nad, summary};

/// The model-family kinds (lowercase extensions).
pub const KINDS: [&str; 5] = ["nod", "nad", "nms", "tga", "nam"];

/// One archive member of a model-family kind.
pub struct Member<'a> {
    /// The archive file name as stored (e.g. `Resource.nob`).
    pub archive: &'a str,
    /// The member path as stored.
    pub path: String,
    /// The resource locator.
    pub res: String,
    /// The lowercase extension.
    pub kind: &'static str,
    pub bytes: Vec<u8>,
}

/// The install's data roots with their archives mounted.
pub fn mount(fs: &GameFs) -> Resources {
    Resources::mount(fs, DataRoots::configure(fs, None, None))
}

fn kind_of(path: &str) -> Option<&'static str> {
    let last = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let ext = last.rsplit_once('.')?.1.to_ascii_lowercase();
    KINDS.iter().copied().find(|k| *k == ext)
}

/// Visits every model-family member of the install root's archives, in archive order and central-directory order.
pub fn for_each_member(res: &Resources, mut f: impl FnMut(Member<'_>)) -> Result<(), String> {
    for (root, m) in res.all_archives() {
        if !res.is_install_root(root) {
            continue;
        }
        let archive = String::from_utf8_lossy(&m.file_name).into_owned();
        for (i, e) in m.archive.entries().iter().enumerate() {
            if e.is_dir() {
                continue;
            }
            let path = vtm_platform::cp1252::decode(&e.name);
            let Some(kind) = kind_of(&path) else { continue };
            let bytes = m
                .archive
                .member_bytes(i)
                .map_err(|err| format!("{archive}/{path}: {err}"))?;
            let res_name = vtm_trace::loaded::member_res(&archive, &path);
            f(Member {
                archive: &archive,
                path,
                res: res_name,
                kind,
                bytes,
            });
        }
    }
    Ok(())
}

/// A census row: format, item, value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub format: String,
    pub item: String,
    pub value: String,
}

impl Row {
    pub fn tsv(&self) -> String {
        format!("{}\t{}\t{}", self.format, self.item, self.value)
    }
}

#[derive(Default)]
struct NodStats {
    files: u64,
    bytes: u64,
    ok: u64,
    rejected: u64,
    leftover: u64,
    versions: BTreeMap<u32, u64>,
    flags: BTreeMap<u32, u64>,
    material_names: u64,
    distinct: HashSet<Vec<u8>>,
    bones: u64,
    max_bones: usize,
    single_bone: u64,
    meshes: u64,
    vertices: u64,
    max_vertices: usize,
    faces: u64,
    groups: u64,
    max_groups: usize,
    max_group_vertices: u16,
    blended: u64,
    words: BTreeMap<u16, u64>,
}

#[derive(Default)]
struct NadStats {
    files: u64,
    bytes: u64,
    ok: u64,
    rejected: u64,
    leftover: u64,
    unaccounted_files: u64,
    versions: BTreeMap<u32, u64>,
    header_flags: BTreeMap<u32, u64>,
    tracks: u64,
    kinds: BTreeMap<u32, u64>,
    keys: u64,
    no_tags: u64,
    zero_tags: u64,
    tag_types: BTreeMap<u32, u64>,
    tags_outside: u64,
}

#[derive(Default)]
struct NmsStats {
    files: u64,
    bytes: u64,
    entries: u64,
    attach: u64,
    mouth: u64,
    mouth_vectors: u64,
    unknown: u64,
    missing_clips: u64,
    no_extension: u64,
}

#[derive(Default)]
struct TgaStats {
    files: u64,
    ok: u64,
    rejected: u64,
    per_archive: BTreeMap<String, u64>,
    variants: BTreeMap<(String, u8, u8, u8), u64>,
    top_left: u64,
    colormap: u64,
    id_field: u64,
    rle: u64,
    trailing: BTreeMap<usize, u64>,
    unaccounted: u64,
    max_w: u16,
    max_h: u16,
    over_256: u64,
    non_pow2: u64,
    odd: u64,
}

#[derive(Default)]
struct NamStats {
    files: u64,
    bytes: u64,
    per_archive: BTreeMap<String, u64>,
    keywords: [u64; KEYWORDS.len()],
    skipped: u64,
    fails: u64,
    faults: u64,
}

/// The trailing bytes of a `.tga` after its pixels, counted with the file's own depth; `None` when the file is
/// shorter than its pixels.
pub fn tga_trailing(bytes: &[u8], h: &Header) -> Option<usize> {
    let pixels = h.pixels() * usize::from(h.depth).div_ceil(8);
    bytes.len().checked_sub(h.pixel_offset() + pixels)
}

/// The census rows of an install.
pub fn census(fs: &GameFs) -> Result<Vec<Row>, String> {
    let res = mount(fs);
    let mut nod_s = NodStats::default();
    let mut nad_s = NadStats::default();
    let mut nms_s = NmsStats::default();
    let mut tga_s = TgaStats::default();
    let mut nam_s = NamStats::default();
    for_each_member(&res, |m| match m.kind {
        "nod" => {
            let s = &mut nod_s;
            s.files += 1;
            s.bytes += m.bytes.len() as u64;
            match nod::parse(&m.bytes) {
                Err(_) => s.rejected += 1,
                Ok(p) => {
                    let n = &p.nod;
                    s.ok += 1;
                    s.leftover += p.leftover as u64;
                    *s.versions.entry(n.version).or_default() += 1;
                    *s.flags.entry(n.flags).or_default() += 1;
                    s.material_names += n.materials.len() as u64;
                    for name in &n.materials {
                        s.distinct.insert(name.to_ascii_lowercase());
                    }
                    s.bones += n.bones.len() as u64;
                    s.max_bones = s.max_bones.max(n.bones.len());
                    s.single_bone += u64::from(n.bones.len() == 1);
                    s.meshes += n.mesh_names.len() as u64;
                    s.vertices += n.vertices.len() as u64;
                    s.max_vertices = s.max_vertices.max(n.vertices.len());
                    s.faces += n.faces.len() as u64;
                    s.groups += n.groups.len() as u64;
                    s.max_groups = s.max_groups.max(n.groups.len());
                    for g in &n.groups {
                        s.max_group_vertices = s.max_group_vertices.max(g.vertices);
                        *s.words.entry(g.word).or_default() += 1;
                    }
                    s.blended += n.vertices.iter().filter(|v| v.is_blended()).count() as u64;
                }
            }
        }
        "nad" => {
            let s = &mut nad_s;
            s.files += 1;
            s.bytes += m.bytes.len() as u64;
            if m.bytes.len() >= 12 {
                *s.versions.entry(nod::u32_at(&m.bytes, 0)).or_default() += 1;
                *s.header_flags.entry(nod::u32_at(&m.bytes, 8)).or_default() += 1;
            }
            match nad::byte_accounting(&m.bytes) {
                Some(l) => s.leftover += l as u64,
                None => s.unaccounted_files += 1,
            }
            match nad::parse(&m.bytes) {
                Err(_) => s.rejected += 1,
                Ok(p) => {
                    let n = &p.nad;
                    s.ok += 1;
                    s.tracks += n.tracks.len() as u64;
                    for t in &n.tracks {
                        *s.kinds.entry(t.kind).or_default() += 1;
                        s.keys += t.keys.len() as u64;
                    }
                    match &n.tags {
                        None => s.no_tags += 1,
                        Some(t) if t.is_empty() => s.zero_tags += 1,
                        Some(_) => {}
                    }
                    for t in n.tag_list() {
                        *s.tag_types.entry(t.kind).or_default() += 1;
                        if !(t.frame >= 0.0 && t.frame <= n.duration) {
                            s.tags_outside += 1;
                        }
                    }
                }
            }
        }
        "nms" => {
            let s = &mut nms_s;
            s.files += 1;
            s.bytes += m.bytes.len() as u64;
            let set = nms::parse(&member_lines(&m.bytes));
            s.entries += set.entries.len() as u64;
            s.attach += set.attach.len() as u64;
            s.mouth += set.mouth_rows as u64;
            s.mouth_vectors += set.mouth_vectors as u64;
            s.unknown += set.unknown_lines as u64;
            for e in &set.entries {
                if crate::archive::ext::extension(&e.animation).is_none() {
                    s.no_extension += 1;
                }
                let exists = Resource::KeyframeAnim(&e.animation)
                    .requests()
                    .iter()
                    .any(|r| res.lookup(fs, r.kind, &r.name).found.is_some());
                if !exists {
                    s.missing_clips += 1;
                }
            }
        }
        "tga" => {
            let s = &mut tga_s;
            s.files += 1;
            *s.per_archive.entry(m.archive.to_string()).or_default() += 1;
            let Some(h) = Header::parse(&m.bytes) else {
                s.rejected += 1;
                return;
            };
            s.ok += 1;
            *s.variants
                .entry((m.archive.to_string(), h.image_type, h.depth, h.descriptor))
                .or_default() += 1;
            s.top_left += u64::from(h.top_first());
            s.colormap += u64::from(h.colormap_type != 0);
            s.id_field += u64::from(h.id_length != 0);
            s.rle += u64::from((9..=11).contains(&h.image_type));
            match tga_trailing(&m.bytes, &h) {
                Some(t) => {
                    *s.trailing.entry(t).or_default() += 1;
                    let footer = tga::summary::has_footer(&m.bytes);
                    if !(t == 0 || (footer && (t == 26 || t == 521))) {
                        s.unaccounted += t as u64;
                    }
                }
                None => s.unaccounted += 1,
            }
            s.max_w = s.max_w.max(h.width);
            s.max_h = s.max_h.max(h.height);
            s.over_256 += u64::from(h.width > 256 || h.height > 256);
            s.non_pow2 += u64::from(!h.width.is_power_of_two() || !h.height.is_power_of_two());
            s.odd += u64::from(h.width % 2 == 1 || h.height % 2 == 1);
        }
        "nam" => {
            let s = &mut nam_s;
            s.files += 1;
            s.bytes += m.bytes.len() as u64;
            *s.per_archive.entry(m.archive.to_string()).or_default() += 1;
            let mut images = LookupImages::new(fs, &res, TextureMode::Bits16);
            let script = nam::parse(&member_lines(&m.bytes), &mut images);
            for (k, c) in script.keyword_counts.iter().enumerate() {
                s.keywords[k] += *c as u64;
            }
            s.skipped += script.skipped_words as u64;
            if script.faults > 0 {
                s.faults += 1;
            } else if !script.material.is_valid() {
                s.fails += 1;
            }
        }
        _ => {}
    })?;

    let mut rows = Vec::new();
    let mut row = |f: &str, item: &str, v: String| {
        rows.push(Row {
            format: f.into(),
            item: item.into(),
            value: v,
        })
    };
    let get = |m: &BTreeMap<u32, u64>, k: u32| m.get(&k).copied().unwrap_or(0);

    let s = &nod_s;
    row("nod", "files", s.files.to_string());
    row("nod", "bytes", s.bytes.to_string());
    for (v, c) in &s.versions {
        row("nod", &format!("version {v}"), c.to_string());
    }
    row(
        "nod",
        "model flags 1 (LOD block present)",
        get(&s.flags, 1).to_string(),
    );
    row("nod", "model flags 0", get(&s.flags, 0).to_string());
    row("nod", "material names", s.material_names.to_string());
    row(
        "nod",
        "distinct material names (case-folded)",
        s.distinct.len().to_string(),
    );
    row("nod", "bones", s.bones.to_string());
    row("nod", "max bones", s.max_bones.to_string());
    row("nod", "single-bone models", s.single_bone.to_string());
    row("nod", "meshes", s.meshes.to_string());
    row("nod", "vertices", s.vertices.to_string());
    row("nod", "max vertices per file", s.max_vertices.to_string());
    row("nod", "faces", s.faces.to_string());
    row("nod", "groups", s.groups.to_string());
    row("nod", "max groups per file", s.max_groups.to_string());
    row(
        "nod",
        "max vertices per group",
        s.max_group_vertices.to_string(),
    );
    row("nod", "vertices with weight < 1", s.blended.to_string());
    row(
        "nod",
        "vertices with weight >= 1",
        (s.vertices - s.blended).to_string(),
    );
    for (w, c) in &s.words {
        row(
            "nod",
            &format!("group word at +22 = 0x{w:04x}"),
            c.to_string(),
        );
    }
    row("nod", "parsed", s.ok.to_string());
    row("nod", "rejected", s.rejected.to_string());
    row("nod", "leftover bytes", s.leftover.to_string());

    let s = &nad_s;
    row("nad", "files", s.files.to_string());
    row("nad", "bytes", s.bytes.to_string());
    for v in [3, 2] {
        row(
            "nad",
            &format!("version {v}"),
            get(&s.versions, v).to_string(),
        );
    }
    for (f, c) in &s.header_flags {
        row("nad", &format!("header flags {f}"), c.to_string());
    }
    row("nad", "tracks (v3)", s.tracks.to_string());
    row("nad", "rotation tracks", get(&s.kinds, 0).to_string());
    row("nad", "translation tracks", get(&s.kinds, 1).to_string());
    row(
        "nad",
        "tracks of any other type",
        s.kinds
            .iter()
            .filter(|(k, _)| **k > 1)
            .map(|(_, c)| c)
            .sum::<u64>()
            .to_string(),
    );
    row("nad", "keys (v3)", s.keys.to_string());
    row("nad", "files without tag block", s.no_tags.to_string());
    row("nad", "files with tag count 0", s.zero_tags.to_string());
    for (t, c) in &s.tag_types {
        row("nad", &format!("tag type {t}"), c.to_string());
    }
    row(
        "nad",
        "tags with frame outside [0, duration]",
        s.tags_outside.to_string(),
    );
    row("nad", "parsed", s.ok.to_string());
    row("nad", "rejected", s.rejected.to_string());
    row(
        "nad",
        "files outside the layout",
        s.unaccounted_files.to_string(),
    );
    row("nad", "leftover bytes", s.leftover.to_string());

    let s = &nms_s;
    row("nms", "files", s.files.to_string());
    row("nms", "bytes", s.bytes.to_string());
    row("nms", "motion entries stored", s.entries.to_string());
    row("nms", "attach-point lines stored", s.attach.to_string());
    row("nms", "mouth lines", s.mouth.to_string());
    row(
        "nms",
        "mouth lines whose vector is stored",
        s.mouth_vectors.to_string(),
    );
    row(
        "nms",
        "lines with an unknown first word",
        s.unknown.to_string(),
    );
    row(
        "nms",
        "entries naming a .nad that is not shipped",
        s.missing_clips.to_string(),
    );
    row(
        "nms",
        "entries whose animation name has no extension",
        s.no_extension.to_string(),
    );
    row("nms", "parsed", s.files.to_string());

    let s = &tga_s;
    row("tga", "files", s.files.to_string());
    for (a, c) in &s.per_archive {
        row("tga", &format!("files in {a}"), c.to_string());
    }
    for ((a, t, d, desc), c) in &s.variants {
        row(
            "tga",
            &format!("{a} type {t} depth {d} descriptor 0x{desc:02x}"),
            c.to_string(),
        );
    }
    row(
        "tga",
        "files with top-left origin (descriptor bit 5)",
        s.top_left.to_string(),
    );
    row("tga", "files with a colour map", s.colormap.to_string());
    row("tga", "files with an id field", s.id_field.to_string());
    row(
        "tga",
        "files with run-length encoding (types 9-11)",
        s.rle.to_string(),
    );
    let trail = |n: usize| s.trailing.get(&n).copied().unwrap_or(0).to_string();
    row("tga", "trailing bytes: none", trail(0));
    row("tga", "trailing bytes: 26 (TGA 2.0 footer)", trail(26));
    row(
        "tga",
        "trailing bytes: 521 (extension area + footer)",
        trail(521),
    );
    row("tga", "max width", s.max_w.to_string());
    row("tga", "max height", s.max_h.to_string());
    row(
        "tga",
        "files wider or higher than 256",
        s.over_256.to_string(),
    );
    row(
        "tga",
        "files with a non-power-of-two side",
        s.non_pow2.to_string(),
    );
    row("tga", "files with an odd side", s.odd.to_string());
    row("tga", "parsed", s.ok.to_string());
    row("tga", "rejected", s.rejected.to_string());
    row("tga", "leftover bytes", s.unaccounted.to_string());

    let s = &nam_s;
    row("nam", "files", s.files.to_string());
    for (a, c) in &s.per_archive {
        row("nam", &format!("files in {a}"), c.to_string());
    }
    row("nam", "bytes", s.bytes.to_string());
    let mut used: Vec<(usize, u64)> = s
        .keywords
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, c)| *c > 0)
        .collect();
    used.sort_by_key(|u| std::cmp::Reverse(u.1));
    for (k, c) in &used {
        row(
            "nam",
            &format!("keyword occurrences: {}", KEYWORDS[*k]),
            c.to_string(),
        );
    }
    let unused: Vec<&str> = KEYWORDS
        .iter()
        .zip(s.keywords.iter())
        .filter(|(_, c)| **c == 0)
        .map(|(k, _)| *k)
        .collect();
    row("nam", "keywords never used", unused.join(" "));
    row("nam", "unrecognised words", s.skipped.to_string());
    row(
        "nam",
        "files whose material fails (texture missing)",
        s.fails.to_string(),
    );
    row(
        "nam",
        "files with a pass word outside the mode table",
        s.faults.to_string(),
    );
    row("nam", "parsed", s.files.to_string());
    Ok(rows)
}

/// The loaded-data summary of a member by its kind (lines of text kinds read with the member view).
pub fn member_summary(fs: &GameFs, res: &Resources, m: &Member<'_>) -> summary::Summary {
    match m.kind {
        "nod" => nod::summary::summary(&m.bytes),
        "nad" => nad::summary::summary(&m.bytes),
        "nms" => nms::summary::summary(&member_lines(&m.bytes)),
        "tga" => tga::summary::summary(&m.bytes),
        _ => {
            let mut images = LookupImages::new(fs, res, TextureMode::Bits16);
            nam::summary::summary(&nam::parse(&member_lines(&m.bytes), &mut images))
        }
    }
}
