use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use vtm_formats::chronicle::manifest::{Manifest, Record};
use vtm_formats::chronicle::storyteller::{SceneList, ThingList};
use vtm_formats::chronicle::{Chronicle, NoLocation};
use vtm_formats::conv::ConversationFile;
use vtm_formats::quest::QuestFile;
use vtm_formats::story_text::{DataLines, Overflow, PIECE_510, PIECE_1023, PIECE_2046, key31};
use vtm_formats::strings::ntx::NtxFile;
use vtm_formats::strings::{Entry, parse_table};
use vtm_formats::voice::{self, Row};
use vtm_trace::loaded::{LhField, LineHash, cp1252_to_string, fold_name};
/// The story kinds.
pub const STORY_KINDS: [&str; 9] = [
    "nsc", "nmf", "nss", "nst", "nco", "nqd", "nls", "ntx", "nvo",
];

/// Piece length and overflow rule of a story kind's line reader.
pub fn line_rule(kind: &str) -> (usize, Overflow) {
    match kind {
        "nco" | "nls" | "nvo" => (PIECE_1023, Overflow::Discard),
        "ntx" => (PIECE_2046, Overflow::Split),
        _ => (PIECE_510, Overflow::Split),
    }
}

/// A story file of the install.
pub struct StoryFile {
    /// Resource locator.
    pub res: String,
    pub kind: &'static str,
    /// `sp`, `mp` or `script` (the vectors' scope column).
    pub scope: &'static str,
    /// The file name as stored (no directory).
    pub name: Vec<u8>,
    /// The whole file.
    pub bytes: Vec<u8>,
    /// The line pieces as the game's reader delivers them.
    pub lines: Vec<Vec<u8>>,
}

/// A parsed story file.
pub enum Parsed {
    Nsc(Result<Chronicle, NoLocation>),
    Nmf(Manifest),
    Nss(SceneList),
    Nst(ThingList),
    Nco(ConversationFile),
    Nqd(QuestFile),
    Nls(Vec<Entry>),
    Ntx(NtxFile),
    Nvo(Vec<Row>),
}

impl StoryFile {
    pub fn parse(&self) -> Parsed {
        let l = &self.lines;
        match self.kind {
            "nsc" => Parsed::Nsc(Chronicle::parse(l)),
            "nmf" => Parsed::Nmf(Manifest::parse(l)),
            "nss" => Parsed::Nss(SceneList::parse(l)),
            "nst" => Parsed::Nst(ThingList::parse(l)),
            "nco" => Parsed::Nco(ConversationFile::parse(l)),
            "nqd" => Parsed::Nqd(QuestFile::parse(l)),
            "nls" => Parsed::Nls(parse_table(l)),
            "ntx" => Parsed::Ntx(NtxFile::parse(l)),
            _ => Parsed::Nvo(voice::parse_table(l)),
        }
    }
}

/// CP1252 text.
pub fn text(b: &[u8]) -> String {
    cp1252_to_string(b)
}

/// Type `name`.
pub fn name(b: &[u8]) -> String {
    fold_name(&text(b))
}

fn names(v: &[&[u8]]) -> Value {
    Value::Array(v.iter().map(|b| Value::String(name(b))).collect())
}

fn opt_name(b: Option<&[u8]>) -> Value {
    b.map_or(Value::Null, |b| Value::String(name(b)))
}

type Summary = BTreeMap<String, Value>;

fn put(s: &mut Summary, k: &str, v: impl Into<Value>) {
    s.insert(k.to_string(), v.into());
}

/// The keyword-table fields: data lines, sorted distinct first tokens (case-folded, mapped by `keyword`) with
/// their counts, and the line hash over the tokens (case-folded; the first token mapped by `keyword` too).
fn keyword_table(s: &mut Summary, data: &DataLines, keyword: impl Fn(String) -> String) {
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut lh = LineHash::new();
    for line in &data.lines {
        let mut toks: Vec<String> = line.iter().map(|t| name(t)).collect();
        if let Some(first) = toks.first_mut() {
            *first = keyword(std::mem::take(first));
            *counts.entry(first.clone()).or_default() += 1;
        }
        let fields: Vec<LhField<'_>> = toks.iter().map(|t| LhField::Str(t)).collect();
        lh.item(&fields);
    }
    put(s, "records", data.lines.len());
    put(
        s,
        "keywords",
        Value::Array(counts.keys().map(|k| Value::String(k.clone())).collect()),
    );
    put(
        s,
        "keyword_counts",
        Value::Array(counts.values().map(|&c| c.into()).collect()),
    );
    put(s, "lines_sha256", lh.finish());
}

fn lh_one(items: impl IntoIterator<Item = String>) -> String {
    let mut lh = LineHash::new();
    for i in items {
        lh.item(&[LhField::Str(&i)]);
    }
    lh.finish()
}

/// Keys distinct and duplicates, keys compared ASCII case-insensitively on 31 bytes.
fn distinct_dups<'a>(keys: impl Iterator<Item = &'a [u8]>) -> (usize, usize) {
    let mut seen = HashSet::new();
    let mut dups = 0;
    for k in keys {
        if !seen.insert(key31(k)) {
            dups += 1;
        }
    }
    (seen.len(), dups)
}

/// The chronicle fields whose loaded value fills in a default and which the format spec's
/// vectors write as `null` when the file has no record.
pub const NSC_SETTINGS: [&str; 5] = [
    "portal_location",
    "portal_entry",
    "revive_location",
    "revive_entry",
    "flags",
];

/// The `loaded` summary of a story file.
pub fn summary(parsed: &Parsed) -> Summary {
    let mut s = Summary::new();
    put(&mut s, "status", "ok");
    match parsed {
        Parsed::Nsc(Err(NoLocation)) => {
            // A chronicle without an accepted location fails to load and has no summary fields.
            put(&mut s, "status", "rejected");
        }
        Parsed::Nsc(Ok(c)) => {
            keyword_table(&mut s, &c.data, |k| k);
            put(&mut s, "locations", c.locations.len());
            put(&mut s, "exits", c.exit_lines.len());
            put(
                &mut s,
                "location_names",
                names(
                    &c.locations
                        .iter()
                        .map(|l| l.name.as_slice())
                        .collect::<Vec<_>>(),
                ),
            );
            let mut lh = LineHash::new();
            for l in &c.locations {
                let f = [&l.name, &l.level, &l.scene, &l.map_pane, &l.map_marker].map(|b| name(b));
                lh.item(&[
                    LhField::Str(&f[0]),
                    LhField::Str(&f[1]),
                    LhField::Str(&f[2]),
                    LhField::Str(&f[3]),
                    LhField::Str(&f[4]),
                    LhField::Int(i64::from(l.flags)),
                ]);
            }
            put(&mut s, "locations_sha256", lh.finish());
            let mut lh = LineHash::new();
            for e in &c.exit_lines {
                let (a, b) = (name(&e.source_name), name(&e.target_name));
                lh.item(&[
                    LhField::Str(&a),
                    LhField::Int(i64::from(e.exit)),
                    LhField::Str(&b),
                    LhField::Int(i64::from(e.entry)),
                    LhField::Int(i64::from(e.flags)),
                ]);
            }
            put(&mut s, "exits_sha256", lh.finish());
            put(
                &mut s,
                "script",
                c.scripts
                    .first()
                    .map_or(Value::Null, |n| Value::String(text(n))),
            );
            put(&mut s, "metafile", opt_name(c.metafile.as_deref()));
            let (portal, revive) = (c.portal_place(), c.revive_place());
            put(
                &mut s,
                "portal_location",
                name(&c.locations[portal.location].name),
            );
            put(&mut s, "portal_entry", portal.entry);
            put(
                &mut s,
                "revive_location",
                name(&c.locations[revive.location].name),
            );
            put(&mut s, "revive_entry", revive.entry);
            put(&mut s, "flags", c.flag_word());
        }
        Parsed::Nmf(m) => {
            keyword_table(&mut s, &m.data, |k| k);
            put(&mut s, "player", opt_name(m.player()));
            put(&mut s, "speaker", opt_name(m.speaker()));
            let list = |f: fn(&Record) -> Option<&Vec<u8>>| names(&m.values(f));
            put(
                &mut s,
                "nvo",
                list(|r| {
                    if let Record::Nvo(v) = r {
                        Some(v)
                    } else {
                        None
                    }
                }),
            );
            put(
                &mut s,
                "nls",
                list(|r| {
                    if let Record::Nls(v) = r {
                        Some(v)
                    } else {
                        None
                    }
                }),
            );
            put(
                &mut s,
                "ntx",
                list(|r| {
                    if let Record::Ntx(v) = r {
                        Some(v)
                    } else {
                        None
                    }
                }),
            );
            put(
                &mut s,
                "not",
                list(|r| {
                    if let Record::Not(v) = r {
                        Some(v)
                    } else {
                        None
                    }
                }),
            );
            put(
                &mut s,
                "nss",
                list(|r| {
                    if let Record::Nss(v) = r {
                        Some(v)
                    } else {
                        None
                    }
                }),
            );
            put(
                &mut s,
                "nst",
                list(|r| {
                    if let Record::Nst(v) = r {
                        Some(v)
                    } else {
                        None
                    }
                }),
            );
            put(&mut s, "cash", names(&m.cash_names()));
        }
        Parsed::Nss(l) => keyword_table(&mut s, &l.data, |k| k),
        Parsed::Nst(t) => {
            let folded: Vec<String> = t.names.iter().map(|n| name(n)).collect();
            let mut seen = HashSet::new();
            let dups = folded.iter().filter(|n| !seen.insert(n.as_str())).count();
            let h = lh_one(folded.iter().cloned());
            put(&mut s, "records", folded.len());
            put(&mut s, "names_sha256", h.clone());
            put(&mut s, "duplicates", dups);
            put(&mut s, "lines_sha256", h);
        }
        Parsed::Nco(f) => {
            keyword_table(&mut s, &f.data, |k| {
                k.strip_suffix(':').map_or(k.clone(), str::to_string)
            });
            let first = f.conversations.first();
            put(&mut s, "name", opt_name(first.map(|c| c.name.as_slice())));
            put(&mut s, "events", first.map_or(0, |c| c.events.len()));
            put(
                &mut s,
                "event_names_sha256",
                lh_one(
                    first
                        .map(|c| c.events.iter().map(|e| name(&e.name)).collect::<Vec<_>>())
                        .unwrap_or_default(),
                ),
            );
        }
        Parsed::Nqd(q) => {
            keyword_table(&mut s, &q.data, |k| k);
            let f = q.quest.as_ref();
            put(
                &mut s,
                "num_items",
                f.map_or(Value::Null, |f| f.count.into()),
            );
            put(
                &mut s,
                "quest_flags",
                f.map_or(Value::Null, |f| f.flags.into()),
            );
            put(&mut s, "short_key", opt_name(f.map(|f| f.key1.as_slice())));
            put(&mut s, "long_key", opt_name(f.map(|f| f.key2.as_slice())));
            put(&mut s, "icon", opt_name(f.map(|f| f.icon.as_slice())));
            put(&mut s, "value", f.map_or(Value::Null, |f| f.value.into()));
            put(&mut s, "items", q.qitem_lines);
        }
        Parsed::Nls(entries) => {
            let (distinct, dups) = distinct_dups(entries.iter().map(|e| e.key.as_slice()));
            let mut lh = LineHash::new();
            for e in entries {
                let (k, t) = (text(&e.key), text(&e.text));
                lh.item(&[LhField::Str(&k), LhField::Str(&t)]);
            }
            put(&mut s, "entries", entries.len());
            put(&mut s, "keys_distinct", distinct);
            put(&mut s, "duplicates", dups);
            put(&mut s, "entries_sha256", lh.finish());
        }
        Parsed::Ntx(f) => {
            put(&mut s, "texts", f.blocks.len());
            put(
                &mut s,
                "names_sha256",
                lh_one(f.blocks.iter().map(|b| name(&b.name))),
            );
            let mut lh = LineHash::new();
            for line in &f.data.lines {
                let toks: Vec<String> = line.iter().map(|t| text(t)).collect();
                let fields: Vec<LhField<'_>> = toks.iter().map(|t| LhField::Str(t)).collect();
                lh.item(&fields);
            }
            put(&mut s, "lines_sha256", lh.finish());
        }
        Parsed::Nvo(rows) => {
            let (_, dups) = distinct_dups(rows.iter().map(|r| r.key.as_slice()));
            let mut lh = LineHash::new();
            for r in rows {
                let f = [&r.key, &r.sound, &r.text].map(|b| text(b));
                lh.item(&[
                    LhField::Str(&f[0]),
                    LhField::Str(&f[1]),
                    LhField::Str(&f[2]),
                ]);
            }
            put(&mut s, "rows", rows.len());
            put(&mut s, "duplicates", dups);
            put(&mut s, "entries_sha256", lh.finish());
        }
    }
    s
}
