//! Loaded-data records: the kinds in scope, the summary fields of every
//! kind with their types, validation of a [`Loaded`] record, and the summary value conventions a producer computes
//! summaries with (case folding, CP1252 text, quantised reals, line hashes).
//!
//! The record type itself is [`crate::dump::Loaded`]; its `summary` is a map from field name to JSON value, checked
//! here against the per-kind table ([`Loaded::check`], and [`Loaded::check_complete`] for the engine, which
//! MUST write every field of the kind when `status` is `ok`, §6). The writer rounds `real` fields to 1/1000.

use std::fmt::Write as _;

use serde_json::{Number, Value};
use sha2::{Digest, Sha256};

use crate::dump::Loaded;
use crate::json::{cmp_value, round_dec};

/// The type of a summary field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldType {
    /// `ok` or `rejected`.
    Status,
    /// Integer ≥ 0.
    Count,
    /// Integer.
    Int,
    /// Integer or `null`.
    IntOrNull,
    Bool,
    /// `real`: a 32-bit float of the file, written rounded to 1/1000.
    Real,
    /// `real[3]`.
    Real3,
    /// `real[6]`.
    Real6,
    /// `real[6]` or `null`.
    Real6OrNull,
    /// Three counts.
    Int3,
    /// A line hash or payload hash: 64 lowercase hex digits.
    Hash,
    /// A line hash or `null`.
    HashOrNull,
    /// Type `name`: case-folded, `/` separators.
    Name,
    NameOrNull,
    /// Type `exact`.
    Exact,
    ExactOrNull,
    /// List of `name`, file order.
    Names,
    /// List of `name`, sorted, distinct.
    NamesSorted,
    /// List of `exact`, file order.
    Exacts,
    /// List of `exact`, sorted, distinct.
    ExactsSorted,
    /// List of counts (index-aligned with a sorted list, §4.7).
    Counts,
    /// List of integers, sorted, distinct.
    IntsSorted,
    /// `tga` `origin`: `bottom_left`, `bottom_right`, `top_left` or `top_right`.
    Origin,
    /// `mp3` `mpeg`: the number 1, 2 or 2.5.
    Mpeg,
}

impl FieldType {
    /// True for the `real` fields that §6 compares within 0.001.
    pub fn is_real(self) -> bool {
        matches!(
            self,
            FieldType::Real | FieldType::Real3 | FieldType::Real6 | FieldType::Real6OrNull
        )
    }
}

use FieldType::*;

/// Every kind in scope, in the order of its table.
pub const KINDS: [&str; 38] = [
    "nob", "nil", "nsd", "ncp", "nod", "nad", "nms", "tga", "nam", "not", "npc", "ned", "ncd",
    "ndd", "ndg", "npd", "ntt", "nbs", "nag", "nai", "nex", "txt", "nsc", "nmf", "nss", "nst",
    "nco", "nqd", "nls", "ntx", "nvo", "nui", "nfd", "wav", "mp3", "nlp", "sfk", "bik",
];

/// The shape of a text kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// No common shape (binary kinds and the text kinds with their own fields only).
    Own,
    /// Keyword table: `records`, `keywords`, `keyword_counts`, `lines_sha256`.
    Keyword,
    /// Named table: `records`, `names_sha256`, `duplicates`, `lines_sha256`.
    Named,
}

const KEYWORD: &[(&str, FieldType)] = &[
    ("records", Count),
    ("keywords", NamesSorted),
    ("keyword_counts", Counts),
    ("lines_sha256", Hash),
];
const NAMED: &[(&str, FieldType)] = &[
    ("records", Count),
    ("names_sha256", Hash),
    ("duplicates", Count),
    ("lines_sha256", Hash),
];

/// The shape and the own fields (besides `status` and the shape's fields) of a kind.
pub fn kind_fields(kind: &str) -> Option<(Shape, &'static [(&'static str, FieldType)])> {
    Some(match kind {
        "nob" => (
            Shape::Own,
            &[
                ("entries", Count),
                ("files", Count),
                ("dirs", Count),
                ("stored", Count),
                ("data_bytes", Count),
                ("names_sha256", Hash),
                ("exts", NamesSorted),
                ("ext_counts", Counts),
                ("collisions", Count),
            ],
        ),
        "nil" => (
            Shape::Own,
            &[
                ("version", Int),
                ("materials", Count),
                ("material_names", Names),
                ("sectors", Count),
                ("vertices", Count),
                ("surface_vertices", Count),
                ("surfaces", Count),
                ("groups", Count),
                ("planes", Count),
                ("hull_planes", Count),
                ("tree_nodes", Count),
                ("portals", Count),
                ("lights", Count),
                ("level_light", Bool),
                ("path_nodes", Count),
                ("path_links", Count),
                ("path_planes", Count),
                ("lightmaps", Count),
                ("lightmap_cells_nonzero", Count),
                ("ambient_floor", Real3),
                ("bbox", Real6OrNull),
                ("vertices_sha256", Hash),
                ("lightmaps_sha256", Hash),
            ],
        ),
        "nsd" => (
            Shape::Own,
            &[
                ("version", Int),
                ("things", Count),
                ("template_files", Count),
                ("templates_distinct", Count),
                ("classes", ExactsSorted),
                ("modifier_ids", IntsSorted),
                ("things_sha256", Hash),
                ("params_sha256", Hash),
                ("meshes", Count),
                ("mesh_vertices", Count),
                ("mesh_faces", Count),
                ("mesh_textures_sha256", Hash),
                ("sector_sounds", Count),
                ("point_sounds", Count),
                ("sounds_sha256", Hash),
                ("entrance_places", Count),
                ("interest_points", Count),
                ("conversation_places", Count),
                ("music", NameOrNull),
                ("ambient", NameOrNull),
                ("music_volume", Int),
                ("ambient_volume", Int),
                ("room_type", Int),
                ("fog_mode", Int),
                ("fog_colour", Real3),
                ("fog_near", Real),
                ("fog_far", Real),
                ("far_clip", Real),
                ("sky_model", NameOrNull),
                ("sky_anim", NameOrNull),
            ],
        ),
        "ncp" => (
            Shape::Own,
            &[
                ("keys", Count),
                ("end_time", Real),
                ("bbox", Real6OrNull),
                ("keys_sha256", Hash),
            ],
        ),
        "nod" => (
            Shape::Own,
            &[
                ("version", Int),
                ("materials", Count),
                ("material_names", Names),
                ("bones", Count),
                ("meshes", Count),
                ("mesh_names", Names),
                ("vertices", Count),
                ("faces", Count),
                ("groups", Count),
                ("flags", Int),
                ("bounds", Real6),
                ("bbox", Real6OrNull),
                ("positions_sha256", Hash),
                ("normals_sha256", Hash),
                ("uvs_sha256", Hash),
                ("skin_sha256", Hash),
                ("faces_sha256", Hash),
                ("groups_sha256", Hash),
                ("bones_sha256", Hash),
                ("lod_sha256", HashOrNull),
            ],
        ),
        "nad" => (
            Shape::Own,
            &[
                ("version", Int),
                ("tracks", Count),
                ("keys", Count),
                ("flags", Int),
                ("duration", Real),
                ("tags", Count),
                ("tags_present", Bool),
                ("track_types", Int3),
                ("track_types_other", Count),
                ("bones_max", IntOrNull),
                ("keys_sha256", Hash),
                ("tags_sha256", Hash),
            ],
        ),
        "nms" => (
            Shape::Keyword,
            &[
                ("motions", Count),
                ("tag_rows", Count),
                ("mouth_rows", Count),
                ("motions_sha256", Hash),
                ("mouths_sha256", Hash),
            ],
        ),
        "tga" => (
            Shape::Own,
            &[
                ("width", Count),
                ("height", Count),
                ("image_type", Int),
                ("bpp", Int),
                ("alpha_bits", Int),
                ("origin", Origin),
                ("id_length", Count),
                ("colormap", Bool),
                ("footer", Bool),
                ("rgba_sha256", Hash),
                ("alpha_min", IntOrNull),
                ("alpha_max", IntOrNull),
            ],
        ),
        "nam" => (
            Shape::Keyword,
            &[
                ("textures", Names),
                ("passes", Count),
                ("flags", NamesSorted),
                ("sound", NameOrNull),
            ],
        ),
        "not" => (
            Shape::Own,
            &[
                ("templates", Count),
                ("modifiers", Count),
                ("names_sha256", Hash),
                ("modifier_ids", IntsSorted),
                ("duplicates", Count),
            ],
        ),
        "npc" => (Shape::Keyword, &[("name", NameOrNull)]),
        "ned" | "ndd" | "txt" | "nst" => (Shape::Named, &[]),
        "ncd" | "ndg" => (Shape::Named, &[("names", Names)]),
        "npd" => (
            Shape::Keyword,
            &[("particles", Count), ("particle_names_sha256", Hash)],
        ),
        "ntt" | "nbs" | "nai" | "nss" => (Shape::Keyword, &[]),
        "nag" => (Shape::Keyword, &[("sounds_distinct", Count)]),
        "nex" => (
            Shape::Keyword,
            &[("ops", NamesSorted), ("op_counts", Counts)],
        ),
        "nsc" => (
            Shape::Keyword,
            &[
                ("locations", Count),
                ("exits", Count),
                ("location_names", Names),
                ("locations_sha256", Hash),
                ("exits_sha256", Hash),
                ("script", ExactOrNull),
                ("metafile", NameOrNull),
                ("portal_location", Name),
                ("revive_location", Name),
                ("portal_entry", Int),
                ("revive_entry", Int),
                ("flags", Int),
            ],
        ),
        "nmf" => (
            Shape::Keyword,
            &[
                ("player", NameOrNull),
                ("speaker", NameOrNull),
                ("nvo", Names),
                ("nls", Names),
                ("ntx", Names),
                ("not", Names),
                ("nss", Names),
                ("nst", Names),
                ("cash", Names),
            ],
        ),
        "nco" => (
            Shape::Keyword,
            &[
                ("name", NameOrNull),
                ("events", Count),
                ("event_names_sha256", Hash),
            ],
        ),
        "nqd" => (
            Shape::Keyword,
            &[
                ("num_items", IntOrNull),
                ("quest_flags", IntOrNull),
                ("short_key", NameOrNull),
                ("long_key", NameOrNull),
                ("icon", NameOrNull),
                ("value", IntOrNull),
                ("items", Count),
            ],
        ),
        "nls" => (
            Shape::Own,
            &[
                ("entries", Count),
                ("keys_distinct", Count),
                ("duplicates", Count),
                ("entries_sha256", Hash),
            ],
        ),
        "ntx" => (
            Shape::Own,
            &[
                ("texts", Count),
                ("names_sha256", Hash),
                ("lines_sha256", Hash),
            ],
        ),
        "nvo" => (
            Shape::Own,
            &[
                ("rows", Count),
                ("duplicates", Count),
                ("entries_sha256", Hash),
            ],
        ),
        "nui" => (
            Shape::Keyword,
            &[
                ("name", NameOrNull),
                ("quads", Count),
                ("elements", Count),
                ("element_types", NamesSorted),
                ("element_type_counts", Counts),
            ],
        ),
        "nfd" => (
            Shape::Own,
            &[
                ("glyphs", Count),
                ("atlas_width", Count),
                ("atlas_height", Count),
                ("atlas_sha256", Hash),
                ("metrics_sha256", Hash),
            ],
        ),
        "wav" => (
            Shape::Own,
            &[
                ("format_tag", Int),
                ("channels", Count),
                ("rate", Count),
                ("bits", Count),
                ("block_align", Count),
                ("frames", Count),
                ("pcm_sha256", Hash),
                ("chunks", Exacts),
            ],
        ),
        "mp3" => (
            Shape::Own,
            &[
                ("mpeg", Mpeg),
                ("layer", Count),
                ("rate", Count),
                ("channels", Count),
                ("kbps", Count),
                ("frames", Count),
                ("samples_per_frame", Count),
                ("truncated_last", Bool),
                ("pcm_frames", Count),
            ],
        ),
        "nlp" => (
            Shape::Own,
            &[
                ("rows", Count),
                ("last_frame", IntOrNull),
                ("shapes_sha256", Hash),
            ],
        ),
        "sfk" => (Shape::Own, &[]),
        "bik" => (
            Shape::Own,
            &[
                ("width", Count),
                ("height", Count),
                ("frames", Count),
                ("rate_num", Count),
                ("rate_den", Count),
                ("audio_tracks", Count),
                ("audio_rate", Count),
                ("audio_channels", Count),
            ],
        ),
        _ => return None,
    })
}

/// The index-aligned (sorted list, counts list) pairs of §4.7 present in a kind.
const ALIGNED: [(&str, &str); 4] = [
    ("keywords", "keyword_counts"),
    ("exts", "ext_counts"),
    ("ops", "op_counts"),
    ("element_types", "element_type_counts"),
];

/// Every summary field of a kind with its type, `status` first, then the shape's fields, then the kind's own.
pub fn summary_fields(kind: &str) -> Option<Vec<(&'static str, FieldType)>> {
    let (shape, own) = kind_fields(kind)?;
    let mut v = vec![("status", Status)];
    match shape {
        Shape::Keyword => v.extend_from_slice(KEYWORD),
        Shape::Named => v.extend_from_slice(NAMED),
        Shape::Own => {}
    }
    v.extend_from_slice(own);
    Some(v)
}

/// The type of one summary field of a kind.
pub fn field_type(kind: &str, field: &str) -> Option<FieldType> {
    summary_fields(kind)?
        .into_iter()
        .find(|(n, _)| *n == field)
        .map(|(_, t)| t)
}

/// The kind of a resource locator: the part of the last path component after its last `.`, if it is a
/// kind in scope.
pub fn kind_of_res(res: &str) -> Option<&'static str> {
    let last = res.rsplit('/').next()?;
    let (_, ext) = last.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    KINDS.iter().copied().find(|k| *k == ext)
}

/// True when `res` is in the normal form of §3: case-folded (no `A`–`Z`), `/` separators (no `\`), no leading `/`,
/// no empty, `.` or `..` components, no trailing `/`, no control characters.
pub fn is_normal_res(res: &str) -> bool {
    !res.is_empty()
        && !res
            .chars()
            .any(|c| c.is_ascii_uppercase() || c == '\\' || (c as u32) < 0x20)
        && res
            .split('/')
            .all(|c| !c.is_empty() && c != "." && c != "..")
}

/// The locator of an archive member: `<archive file name>/<member path>`, `\` replaced by `/`, folded.
pub fn member_res(archive: &str, member: &str) -> String {
    format!("{}/{}", fold_name(archive), fold_name(member))
}

/// Case folding of type `name` and of locators: ASCII `A`–`Z` to `a`–`z`, `\` to `/`, every other
/// character kept.
pub fn fold_name(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\\' => '/',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// A fixed-size name field of a binary file: its bytes up to the first NUL.
pub fn fixed_name(bytes: &[u8]) -> &[u8] {
    let n = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    &bytes[..n]
}

/// CP1252 bytes to text: the WHATWG `windows-1252` mapping, the five undefined bytes (0x81, 0x8D, 0x8F, 0x90,
/// 0x9D) to the code points of the same value.
pub fn cp1252_to_string(bytes: &[u8]) -> String {
    const HIGH: [u16; 32] = [
        0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160,
        0x2039, 0x0152, 0x008D, 0x017D, 0x008F, 0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022,
        0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x009D, 0x017E, 0x0178,
    ];
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9F => char::from_u32(HIGH[(b - 0x80) as usize] as u32).unwrap_or('\u{fffd}'),
            b => b as char,
        })
        .collect()
}

/// A quantised real: q(v) = the integer nearest to v · 1024, ties to even, or a special value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quant {
    Int(i64),
    Nan,
    Inf,
    NegInf,
    /// |v · 1024| > 2^53.
    Big,
    NegBig,
}

impl Quant {
    /// The field text of §4.5.
    pub fn text(self) -> String {
        match self {
            Quant::Int(i) => i.to_string(),
            Quant::Nan => "nan".into(),
            Quant::Inf => "inf".into(),
            Quant::NegInf => "-inf".into(),
            Quant::Big => "big".into(),
            Quant::NegBig => "-big".into(),
        }
    }
}

/// q(v) of §4.3. Scaling by 1024 is exact in binary floating point, so a 32-bit float input (widened) is exact.
pub fn q(v: f64) -> Quant {
    if v.is_nan() {
        return Quant::Nan;
    }
    if v.is_infinite() {
        return if v > 0.0 { Quant::Inf } else { Quant::NegInf };
    }
    let p = v * 1024.0;
    const LIMIT: f64 = 9_007_199_254_740_992.0; // 2^53
    if p.abs() > LIMIT {
        return if p > 0.0 { Quant::Big } else { Quant::NegBig };
    }
    let r = p.round_ties_even();
    Quant::Int(if r == 0.0 { 0 } else { r as i64 })
}

/// One field of a line-hash item.
#[derive(Clone, Debug, PartialEq)]
pub enum LhField<'a> {
    Int(i64),
    Q(Quant),
    Bool(bool),
    /// A string after its type rule (fold it with [`fold_name`] first for type `name`).
    Str(&'a str),
    /// An absent value (`\N`).
    Absent,
}

/// The line hash `lh(items)` of §4.5: SHA-256 over one line per item, fields joined by TAB, each line ended by LF.
#[derive(Clone, Default)]
pub struct LineHash {
    h: Sha256,
}

impl LineHash {
    pub fn new() -> Self {
        LineHash { h: Sha256::new() }
    }

    /// Adds one item.
    pub fn item(&mut self, fields: &[LhField<'_>]) {
        let mut line = String::new();
        for (i, f) in fields.iter().enumerate() {
            if i > 0 {
                line.push('\t');
            }
            match f {
                LhField::Int(n) => {
                    let _ = write!(line, "{n}");
                }
                LhField::Q(x) => line.push_str(&x.text()),
                LhField::Bool(b) => line.push(if *b { '1' } else { '0' }),
                LhField::Str(s) => {
                    for c in s.chars() {
                        match c {
                            '\\' => line.push_str("\\\\"),
                            '\t' => line.push_str("\\t"),
                            '\n' => line.push_str("\\n"),
                            '\r' => line.push_str("\\r"),
                            c => line.push(c),
                        }
                    }
                }
                LhField::Absent => line.push_str("\\N"),
            }
        }
        line.push('\n');
        self.h.update(line.as_bytes());
    }

    /// The hash as 64 lowercase hex digits.
    pub fn finish(self) -> String {
        hex(&self.h.finalize())
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// A payload hash: SHA-256 of a byte sequence.
pub fn payload_hash(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn is_hash(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn is_name(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        s.chars().count() <= 260 && !s.chars().any(|c| c.is_ascii_uppercase() || c == '\\')
    })
}

fn is_exact(v: &Value) -> bool {
    v.as_str().is_some_and(|s| s.chars().count() <= 260)
}

fn is_count(v: &Value) -> bool {
    v.is_u64()
}

fn is_int(v: &Value) -> bool {
    v.is_i64() || v.is_u64()
}

fn list_of(v: &Value, n: Option<usize>, f: fn(&Value) -> bool) -> bool {
    v.as_array()
        .is_some_and(|a| n.is_none_or(|n| a.len() == n) && a.iter().all(f))
}

fn sorted_distinct(v: &Value) -> bool {
    v.as_array().is_some_and(|a| {
        a.windows(2)
            .all(|w| cmp_value(&w[0], &w[1]) == std::cmp::Ordering::Less)
    })
}

/// Checks one summary value against its type.
pub fn value_fits(t: FieldType, v: &Value) -> bool {
    match t {
        Status => matches!(v.as_str(), Some("ok" | "rejected")),
        Count => is_count(v),
        Int => is_int(v),
        IntOrNull => v.is_null() || is_int(v),
        Bool => v.is_boolean(),
        Real => v.is_number(),
        Real3 => list_of(v, Some(3), Value::is_number),
        Real6 => list_of(v, Some(6), Value::is_number),
        Real6OrNull => v.is_null() || list_of(v, Some(6), Value::is_number),
        Int3 => list_of(v, Some(3), is_count),
        Hash => is_hash(v),
        HashOrNull => v.is_null() || is_hash(v),
        Name => is_name(v),
        NameOrNull => v.is_null() || is_name(v),
        Exact => is_exact(v),
        ExactOrNull => v.is_null() || is_exact(v),
        Names => list_of(v, None, is_name),
        NamesSorted => list_of(v, None, is_name) && sorted_distinct(v),
        Exacts => list_of(v, None, is_exact),
        ExactsSorted => list_of(v, None, is_exact) && sorted_distinct(v),
        Counts => list_of(v, None, is_count),
        IntsSorted => list_of(v, None, is_int) && sorted_distinct(v),
        Origin => matches!(
            v.as_str(),
            Some("bottom_left" | "bottom_right" | "top_left" | "top_right")
        ),
        Mpeg => v.as_f64().is_some_and(|x| x == 1.0 || x == 2.0 || x == 2.5),
    }
}

impl Loaded {
    /// A record for `res` with the kind its locator gives; `None` when the locator names no kind in scope.
    pub fn for_res(
        res: &str,
        bytes: u64,
        sha256: String,
        first_cp: Option<String>,
        summary: std::collections::BTreeMap<String, Value>,
    ) -> Option<Loaded> {
        Some(Loaded {
            res: res.to_string(),
            kind: kind_of_res(res)?.to_string(),
            bytes,
            sha256,
            first_cp,
            summary,
        })
    }

    /// Checks the record against loaded data §2.4, §3, §4 and §5 (what the schema closes per kind): the kind is in
    /// scope and follows the locator, the locator is in normal form, `status` is present, a rejected summary has no
    /// other key, every key belongs to the kind with a value of its type, sorted lists are sorted and distinct, and
    /// the counts lists are index-aligned with their lists.
    pub fn check(&self) -> Result<(), String> {
        let at = &self.res;
        if !is_normal_res(&self.res) {
            return Err(format!("{at}: locator not in normal form"));
        }
        let kind = kind_of_res(&self.res).ok_or_else(|| format!("{at}: not a kind in scope"))?;
        if self.kind != kind {
            return Err(format!(
                "{at}: kind {:?}, locator gives {kind:?}",
                self.kind
            ));
        }
        if !is_hash(&Value::String(self.sha256.clone())) {
            return Err(format!("{at}: sha256 {:?}", self.sha256));
        }
        let status = self
            .summary
            .get("status")
            .ok_or_else(|| format!("{at}: summary without status"))?;
        if !value_fits(Status, status) {
            return Err(format!("{at}: status {status}"));
        }
        if status == "rejected" && self.summary.len() > 1 {
            return Err(format!("{at}: a rejected summary has only status"));
        }
        for (k, v) in &self.summary {
            let t = field_type(kind, k)
                .ok_or_else(|| format!("{at}: {kind} has no summary key {k:?}"))?;
            if !value_fits(t, v) {
                return Err(format!("{at}: summary {k} = {v} is not of type {t:?}"));
            }
        }
        for (list, counts) in ALIGNED {
            if let (Some(a), Some(b)) = (self.summary.get(list), self.summary.get(counts)) {
                let (la, lb) = (
                    a.as_array().map_or(0, Vec::len),
                    b.as_array().map_or(0, Vec::len),
                );
                if la != lb {
                    return Err(format!("{at}: {list} has {la} entries, {counts} {lb}"));
                }
            }
            if self.summary.contains_key(list) != self.summary.contains_key(counts) {
                return Err(format!("{at}: {list} and {counts} go together"));
            }
        }
        Ok(())
    }

    /// [`Loaded::check`], plus the engine's obligation of §6: with `status` `ok`, every field of the kind.
    pub fn check_complete(&self) -> Result<(), String> {
        self.check()?;
        if self.summary.get("status").and_then(Value::as_str) == Some("ok") {
            for (k, _) in summary_fields(&self.kind).unwrap_or_default() {
                if !self.summary.contains_key(k) {
                    return Err(format!("{}: summary key {k} missing", self.res));
                }
            }
        }
        Ok(())
    }

    /// Rounds the `real` fields of the summary to 1/1000.
    pub fn canonicalise(&mut self) {
        let kind = self.kind.clone();
        for (k, v) in self.summary.iter_mut() {
            if field_type(&kind, k).is_some_and(FieldType::is_real) {
                round_reals(v);
            }
        }
    }
}

fn round_reals(v: &mut Value) {
    match v {
        Value::Number(n) if !(n.is_i64() || n.is_u64()) => {
            let x = round_dec(n.as_f64().unwrap_or(0.0), 3);
            *v = if x.is_finite() && x == x.trunc() && x.abs() < 9e15 {
                Value::from(x as i64)
            } else {
                Number::from_f64(x).map_or(Value::Null, Value::Number)
            };
        }
        Value::Array(a) => a.iter_mut().for_each(round_reals),
        _ => {}
    }
}
