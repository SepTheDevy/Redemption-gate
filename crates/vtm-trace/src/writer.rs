//! Dump writer: canonical order, canonical JSON text, gzip members, the run directory layout and `meta.json`.
//!
//! A producer fills a [`RunData`] in any order and calls [`write_run`]. The writer sorts every record, list and event
//! into the order the spec defines (event ties by the canonical text without `src`; lines equal without `src` keep
//! the producer's order), renumbers sound instances to their canonical ordinals, fills the `cp` of every state
//! record from its checkpoint, rounds the `real` fields of `loaded` summaries, writes shots and save copies with
//! their digests, counts `end.records`, and writes `meta.json` with the file inventory.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use flate2::{Compression, GzBuilder};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::dump::*;
use crate::json::{NumStyle, canonical, cmp_f64, cmp_opt_str, pretty, round_dec, write_compact};

/// Errors of the writer.
#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
    #[error("invalid run data: {0}")]
    Invalid(String),
    #[error("png encoding failed: {0}")]
    Png(String),
}

/// The state and artefacts of one checkpoint.
#[derive(Clone, Debug)]
pub struct CheckpointData {
    pub checkpoint: Checkpoint,
    pub things: Vec<Thing>,
    pub party: Option<Party>,
    pub money: Option<Money>,
    pub shops: Vec<Shop>,
    pub quests: Vec<Quest>,
    /// Omitted at checkpoints without a world.
    pub camera: Option<Camera>,
    pub ui: Option<Ui>,
    /// The `shot` record. Filled by the writer when `shot_png` is given; give it yourself for `taken: false`.
    pub shot: Option<Shot>,
    /// The `save` record. Filled by the writer when `save_files` is non-empty.
    pub save: Option<Save>,
    /// PNG bytes of the checkpoint's screenshot (see [`encode_png_rgb`]); written to `shots/<cp>.png`.
    pub shot_png: Option<Vec<u8>>,
    /// Copy of the save directory at a save checkpoint: (path relative to `SaveGames/`, contents).
    pub save_files: Vec<(String, Vec<u8>)>,
}

impl CheckpointData {
    /// A checkpoint with no state records yet.
    pub fn new(checkpoint: Checkpoint) -> Self {
        CheckpointData {
            checkpoint,
            things: Vec::new(),
            party: None,
            money: None,
            shops: Vec::new(),
            quests: Vec::new(),
            camera: None,
            ui: None,
            shot: None,
            save: None,
            shot_png: None,
            save_files: Vec::new(),
        }
    }
}

/// Everything a run directory holds.
#[derive(Clone, Debug)]
pub struct RunData {
    pub header: Header,
    pub checkpoints: Vec<CheckpointData>,
    pub loaded: Vec<Loaded>,
    pub status: Status,
    /// `end.t`: the last tick.
    pub end_t: u64,
    /// Events of all enabled streams, in any order.
    pub events: Vec<Event>,
}

/// SHA-256 of bytes as lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    let mut s = String::with_capacity(64);
    for b in d {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// A single gzip member with MTIME 0 and no file name.
pub fn gzip(bytes: &[u8]) -> io::Result<Vec<u8>> {
    let mut enc = GzBuilder::new()
        .operating_system(3)
        .write(Vec::new(), Compression::best());
    enc.write_all(bytes)?;
    enc.finish()
}

/// Encodes an 8-bit RGB frame (`w*h*3` bytes, rows top to bottom) as a non-interlaced colour-type-2 PNG.
pub fn encode_png_rgb(w: u32, h: u32, rgb: &[u8]) -> Result<Vec<u8>, WriteError> {
    if rgb.len() != (w as usize) * (h as usize) * 3 {
        return Err(WriteError::Png(format!(
            "{} bytes for {w}x{h} RGB",
            rgb.len()
        )));
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc
            .write_header()
            .map_err(|e| WriteError::Png(e.to_string()))?;
        wr.write_image_data(rgb)
            .map_err(|e| WriteError::Png(e.to_string()))?;
    }
    Ok(out)
}

/// Width and height from a PNG's IHDR chunk.
pub fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    if png.len() < 24 || &png[..8] != b"\x89PNG\r\n\x1a\n" || &png[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(png[20..24].try_into().ok()?);
    Some((w, h))
}

fn line<T: Serialize>(rec: &T, style: NumStyle, out: &mut String) -> Result<(), WriteError> {
    let v = serde_json::to_value(rec).map_err(|e| WriteError::Invalid(e.to_string()))?;
    write_compact(&v, style, out);
    out.push('\n');
    Ok(())
}

fn cmp_opt_v3(a: &Option<[f64; 3]>, b: &Option<[f64; 3]>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(x), Some(y)) => cmp_v3(x, y),
    }
}

fn cmp_v3(x: &[f64; 3], y: &[f64; 3]) -> Ordering {
    (0..3)
        .map(|i| cmp_f64(round_dec(x[i], 3), round_dec(y[i], 3)))
        .find(|o| *o != Ordering::Equal)
        .unwrap_or(Ordering::Equal)
}

/// Sorts the run's records and lists into canonical order and fills `cp` fields.
pub fn canonicalise_dump(run: &mut RunData) {
    sort_strings_streams(&mut run.header.streams);
    run.checkpoints.sort_by_key(|c| c.checkpoint.t); // stable: scenario order among equal ticks
    for c in &mut run.checkpoints {
        let cp = c.checkpoint.cp.clone();
        for t in &mut c.things {
            t.cp = Some(cp.clone());
            t.canonicalise();
        }
        c.things.sort_by(|a, b| a.key.cmp(&b.key));
        if let Some(p) = &mut c.party {
            p.cp = cp.clone();
            for m in &mut p.members {
                m.cp = None;
                m.canonicalise();
            }
        }
        if let Some(m) = &mut c.money {
            m.cp = cp.clone();
        }
        for s in &mut c.shops {
            s.cp = cp.clone();
            s.canonicalise();
        }
        c.shops.sort_by(|a, b| {
            a.store
                .as_bytes()
                .cmp(b.store.as_bytes())
                .then_with(|| cmp_opt_key(&a.owner, &b.owner))
        });
        for q in &mut c.quests {
            q.cp = cp.clone();
        }
        c.quests
            .sort_by(|a, b| a.quest.as_bytes().cmp(b.quest.as_bytes()));
        if let Some(cam) = &mut c.camera {
            cam.cp = cp.clone();
        }
        if let Some(u) = &mut c.ui {
            u.cp = cp.clone();
            sort_strings(&mut u.panes);
        }
        if let Some(s) = &mut c.shot {
            s.cp = cp.clone();
        }
        if let Some(s) = &mut c.save {
            s.cp = cp.clone();
            s.files
                .sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
        }
    }
    for l in &mut run.loaded {
        l.canonicalise();
    }
    run.loaded
        .sort_by(|a, b| a.res.as_bytes().cmp(b.res.as_bytes()));
}

fn sort_strings_streams(v: &mut Vec<StreamName>) {
    v.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    v.dedup();
}

/// Renders `dump.jsonl` (uncompressed) after [`canonicalise_dump`].
pub fn render_dump(run: &mut RunData) -> Result<String, WriteError> {
    canonicalise_dump(run);
    let mut lines = Vec::<DumpLine>::new();
    lines.push(DumpLine::Header(run.header.clone()));
    for c in &run.checkpoints {
        lines.push(DumpLine::Checkpoint(c.checkpoint.clone()));
        lines.extend(c.things.iter().cloned().map(DumpLine::Thing));
        lines.extend(c.party.iter().cloned().map(DumpLine::Party));
        lines.extend(c.money.iter().cloned().map(DumpLine::Money));
        lines.extend(c.shops.iter().cloned().map(DumpLine::Shop));
        lines.extend(c.quests.iter().cloned().map(DumpLine::Quest));
        lines.extend(c.camera.iter().cloned().map(DumpLine::Camera));
        lines.extend(c.ui.iter().cloned().map(DumpLine::Ui));
        lines.extend(c.shot.iter().cloned().map(DumpLine::Shot));
        lines.extend(c.save.iter().cloned().map(DumpLine::Save));
    }
    for w in run.loaded.windows(2) {
        if w[0].res == w[1].res {
            return Err(WriteError::Invalid(format!(
                "two loaded records for {} (one per file per run)",
                w[0].res
            )));
        }
    }
    lines.extend(run.loaded.iter().cloned().map(DumpLine::Loaded));
    let records = lines.len() as u64 + 1;
    lines.push(DumpLine::End(End {
        status: run.status,
        t: run.end_t,
        records,
    }));
    let mut out = String::new();
    for l in &lines {
        match l {
            DumpLine::Thing(t) => t.check().map_err(WriteError::Invalid)?,
            DumpLine::Loaded(r) => r.check().map_err(WriteError::Invalid)?,
            _ => {}
        }
        line(l, NumStyle::Plain, &mut out)?;
    }
    Ok(out)
}

fn sound_rank(e: &Event) -> u8 {
    match e {
        Event::Start(_) => 0,
        Event::Set(_) => 1,
        Event::Stop(_) => 2,
        Event::End(_) => 3,
        _ => 4,
    }
}

fn cmp_start(a: &SoundStart, b: &SoundStart) -> Ordering {
    a.t.cmp(&b.t)
        .then_with(|| a.ch.as_str().cmp(b.ch.as_str()))
        .then_with(|| a.name.as_bytes().cmp(b.name.as_bytes()))
        .then_with(|| cmp_opt_v3(&a.pos, &b.pos))
        .then_with(|| cmp_opt_key(&a.by, &b.by))
}

fn inst_of(e: &Event) -> u64 {
    match e {
        Event::Start(s) => s.inst,
        Event::Set(s) => s.inst,
        Event::Stop(s) | Event::End(s) => s.inst,
        _ => 0,
    }
}

fn cmp_sound(a: &Event, b: &Event) -> Ordering {
    a.t()
        .cmp(&b.t())
        .then(sound_rank(a).cmp(&sound_rank(b)))
        .then_with(|| match (a, b) {
            (Event::Start(x), Event::Start(y)) => cmp_start(x, y),
            (Event::Listener(x), Event::Listener(y)) => cmp_v3(&x.pos, &y.pos)
                .then_with(|| cmp_v3(&x.fwd, &y.fwd))
                .then_with(|| cmp_v3(&x.up, &y.up)),
            _ => inst_of(a).cmp(&inst_of(b)),
        })
}

/// Canonical JSON text of an event line without the fields named in `drop` (`src` for the tie rule of §6;
/// `inst` and `src` for the instance order of §6.1).
fn text_without(e: &Event, drop: &[&str], style: NumStyle) -> String {
    let mut v = serde_json::to_value(e).unwrap_or_default();
    if let Some(m) = v.as_object_mut() {
        for k in drop {
            m.remove(*k);
        }
    }
    canonical(&v, style)
}

/// Renumbers sound instances to their ordinals: the 1-based number of the start among all starts, counted by
/// `t`, then the start sort key, then the canonical text of the start without `inst` and `src`. Twin starts (equal
/// in every other field) take consecutive ordinals in the order of the producer's own instance numbers (the spec
/// leaves that order open; comparators treat twins as interchangeable).
fn renumber_sound(events: &mut [Event]) -> Result<(), WriteError> {
    let mut starts: Vec<(usize, String)> = (0..events.len())
        .filter(|&i| matches!(events[i], Event::Start(_)))
        .map(|i| {
            (
                i,
                text_without(&events[i], &["inst", "src"], NumStyle::Plain),
            )
        })
        .collect();
    starts.sort_by(|(i, ti), (j, tj)| match (&events[*i], &events[*j]) {
        (Event::Start(a), Event::Start(b)) => cmp_start(a, b)
            .then_with(|| ti.as_bytes().cmp(tj.as_bytes()))
            .then(a.inst.cmp(&b.inst)),
        _ => Ordering::Equal,
    });
    let starts: Vec<usize> = starts.into_iter().map(|(i, _)| i).collect();
    let mut map = HashMap::new();
    for (n, &i) in starts.iter().enumerate() {
        if map.insert(inst_of(&events[i]), n as u64 + 1).is_some() {
            return Err(WriteError::Invalid(format!(
                "sound instance {} started twice",
                inst_of(&events[i])
            )));
        }
    }
    for e in events.iter_mut() {
        let slot = match e {
            Event::Start(s) => &mut s.inst,
            Event::Set(s) => &mut s.inst,
            Event::Stop(s) | Event::End(s) => &mut s.inst,
            _ => continue,
        };
        *slot = *map
            .get(slot)
            .ok_or_else(|| WriteError::Invalid(format!("sound instance {slot} never started")))?;
    }
    Ok(())
}

fn style_of(name: StreamName) -> NumStyle {
    if name == StreamName::Natives {
        NumStyle::General
    } else {
        NumStyle::Plain
    }
}

/// The stream's sort key comparison, after `t`.
fn cmp_in_stream(name: StreamName, a: &Event, b: &Event) -> Ordering {
    let ord = a.t().cmp(&b.t());
    if ord != Ordering::Equal {
        return ord;
    }
    match (a, b) {
        _ if name == StreamName::Sound => cmp_sound(a, b),
        (Event::Line(x), Event::Line(y)) => cmp_opt_str(&x.conv, &y.conv)
            .then_with(|| cmp_opt_str(&x.event, &y.event))
            .then_with(|| x.kind.as_str().cmp(y.kind.as_str()))
            .then_with(|| x.key.as_bytes().cmp(y.key.as_bytes())),
        (Event::Pane(x), Event::Pane(y)) => x
            .pane
            .as_bytes()
            .cmp(y.pane.as_bytes())
            .then_with(|| x.op.as_str().cmp(y.op.as_str())),
        (Event::Video(x), Event::Video(y)) => x
            .file
            .as_bytes()
            .cmp(y.file.as_bytes())
            .then_with(|| x.op.as_str().cmp(y.op.as_str())),
        (Event::Open(x), Event::Open(y)) => x
            .res
            .as_bytes()
            .cmp(y.res.as_bytes())
            .then_with(|| x.mode.as_str().cmp(y.mode.as_str())),
        _ => Ordering::Equal,
    }
}

/// Sort parts of a native call after `t`: `cls`, `m`, then `self`, `args`, `ret`, `out` as canonical JSON text.
fn call_key(c: &Call) -> [String; 6] {
    let text = |v: serde_json::Value| canonical(&v, NumStyle::General);
    [
        c.cls.clone(),
        c.m.clone(),
        text(serde_json::to_value(&c.this).unwrap_or_default()),
        text(serde_json::to_value(&c.args).unwrap_or_default()),
        text(c.ret.to_value()),
        text(serde_json::to_value(&c.out).unwrap_or_default()),
    ]
}

/// Sorts one stream's events into canonical order: by `t`, then by the stream's sort key. Events with equal
/// sort keys are ordered by the canonical JSON text (byte-wise) of the line without `src`; lines whose
/// texts without `src` are equal are interchangeable and keep the producer's order.
pub fn canonicalise_stream(name: StreamName, events: &mut Vec<Event>) -> Result<(), WriteError> {
    if let Some(e) = events.iter().find(|e| e.stream() != name) {
        return Err(WriteError::Invalid(format!(
            "{} event in the {name} stream",
            e.stream()
        )));
    }
    if name == StreamName::Sound {
        renumber_sound(events)?;
    }
    let style = style_of(name);
    let mut keyed: Vec<(Event, Option<[String; 6]>, String)> = events
        .drain(..)
        .map(|e| {
            let ck = if let Event::Call(c) = &e {
                Some(call_key(c))
            } else {
                None
            };
            let tie = text_without(&e, &["src"], style);
            (e, ck, tie)
        })
        .collect();
    keyed.sort_by(|a, b| {
        let primary = match (&a.1, &b.1) {
            (Some(x), Some(y)) => a.0.t().cmp(&b.0.t()).then_with(|| x.cmp(y)),
            _ => cmp_in_stream(name, &a.0, &b.0),
        };
        primary.then_with(|| a.2.as_bytes().cmp(b.2.as_bytes()))
    });
    events.extend(keyed.into_iter().map(|k| k.0));
    Ok(())
}

/// Renders one stream file (uncompressed) after [`canonicalise_stream`].
pub fn render_stream(name: StreamName, events: &mut Vec<Event>) -> Result<String, WriteError> {
    canonicalise_stream(name, events)?;
    let mut out = String::new();
    line(
        &serde_json::json!({"k": "stream", "name": name, "version": VERSION}),
        NumStyle::Plain,
        &mut out,
    )?;
    let style = style_of(name);
    for e in events.iter() {
        line(e, style, &mut out)?;
    }
    Ok(out)
}

/// Splits events by stream; every event must belong to an enabled stream.
pub fn split_streams(
    header: &Header,
    events: &[Event],
) -> Result<BTreeMap<StreamName, Vec<Event>>, WriteError> {
    let mut m: BTreeMap<StreamName, Vec<Event>> =
        header.streams.iter().map(|s| (*s, Vec::new())).collect();
    for e in events {
        m.get_mut(&e.stream())
            .ok_or_else(|| {
                WriteError::Invalid(format!("event for disabled stream {}", e.stream()))
            })?
            .push(e.clone());
    }
    Ok(m)
}

fn write_file(root: &Path, rel: &str, bytes: &[u8]) -> Result<(), WriteError> {
    let p = root.join(rel);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(p, bytes)?;
    Ok(())
}

fn valid_rel_path(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains('\\')
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

/// Writes the checkpoint artefacts (shots, save copies) and fills their records.
fn write_artefacts(dir: &Path, run: &mut RunData) -> Result<(), WriteError> {
    for c in &mut run.checkpoints {
        let cp = c.checkpoint.cp.clone();
        if let Some(png) = &c.shot_png {
            let (w, h) =
                png_size(png).ok_or_else(|| WriteError::Png(format!("{cp}: not a PNG")))?;
            let file = format!("shots/{cp}.png");
            write_file(dir, &file, png)?;
            c.shot = Some(Shot {
                cp: cp.clone(),
                file: Some(file),
                gamma_file: (),
                w,
                h,
                taken: true,
                sha256: Some(sha256_hex(png)),
            });
        }
        if !c.save_files.is_empty() {
            let dir_rel = format!("saves/{cp}/");
            let mut files = Vec::new();
            for (path, bytes) in &c.save_files {
                let path = path.replace('\\', "/").to_lowercase();
                if !valid_rel_path(&path) {
                    return Err(WriteError::Invalid(format!("save path {path:?}")));
                }
                write_file(dir, &format!("{dir_rel}{path}"), bytes)?;
                files.push(FileEntry {
                    path,
                    bytes: bytes.len() as u64,
                    sha256: sha256_hex(bytes),
                });
            }
            c.save = Some(Save {
                cp: cp.clone(),
                dir: dir_rel,
                files,
            });
        }
    }
    Ok(())
}

fn inventory(root: &Path, dir: &Path, out: &mut Vec<FileEntry>) -> io::Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        if e.file_type()?.is_dir() {
            inventory(root, &p, out)?;
        } else {
            let rel: PathBuf = p
                .strip_prefix(root)
                .map_err(io::Error::other)?
                .to_path_buf();
            let rel = rel.to_string_lossy().replace('\\', "/");
            if rel == "meta.json" {
                continue;
            }
            let bytes = fs::read(&p)?;
            out.push(FileEntry {
                path: rel,
                bytes: bytes.len() as u64,
                sha256: sha256_hex(&bytes),
            });
        }
    }
    Ok(())
}

/// Builds `meta.json` for a written run directory.
pub fn build_meta(dir: &Path, run: &RunData) -> Result<Meta, WriteError> {
    let mut files = Vec::new();
    inventory(dir, dir, &mut files)?;
    files.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    Ok(Meta {
        header: run.header.clone(),
        status: run.status,
        checkpoints: run
            .checkpoints
            .iter()
            .map(|c| CheckpointTick {
                cp: c.checkpoint.cp.clone(),
                t: c.checkpoint.t,
            })
            .collect(),
        files,
        golden_runs: None,
        noise: None,
    })
}

/// Renders `meta.json` text.
pub fn render_meta(meta: &Meta) -> Result<String, WriteError> {
    let v = serde_json::to_value(meta).map_err(|e| WriteError::Invalid(e.to_string()))?;
    Ok(pretty(&v))
}

/// Writes a complete run directory. `dir` must not exist or be empty.
pub fn write_run(dir: &Path, run: &mut RunData) -> Result<Meta, WriteError> {
    if dir.exists() && fs::read_dir(dir)?.next().is_some() {
        return Err(WriteError::Invalid(format!(
            "{} is not empty",
            dir.display()
        )));
    }
    fs::create_dir_all(dir)?;
    let mut streams = split_streams(&run.header, &run.events)?;
    write_artefacts(dir, run)?;
    let dump = render_dump(run)?;
    write_file(dir, "dump.jsonl.gz", &gzip(dump.as_bytes())?)?;
    for (name, events) in &mut streams {
        let text = render_stream(*name, events)?;
        write_file(
            dir,
            &format!("streams/{name}.jsonl.gz"),
            &gzip(text.as_bytes())?,
        )?;
    }
    let meta = build_meta(dir, run)?;
    write_file(dir, "meta.json", render_meta(&meta)?.as_bytes())?;
    Ok(meta)
}
