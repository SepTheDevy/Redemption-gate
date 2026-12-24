//! `vtm-hd`: the HD texture generator.
//!
//! It reads the material textures and interface art of an installed game from its archives, upscales each one with an external
//! upscaler program run once per work folder (or the built-in Lanczos resize), and writes PNG files named by key
//! into a separate HD folder, with a manifest. The engine reads that folder by itself when it holds PNG files.
//!
//! * [`generate`]: §9.1 `generate` and §9.2, with the manifest, re-run and exclusion rules of §9.3.
//! * [`review::review`]: §9.1 `review`.
//! * [`clean`]: §9.1 `clean`.
//! * [`verify::verify`]: a check of a finished HD folder against the install, for tests and the
//!   acceptance run.
//!
//! Safety: every file written is inside the HD folder (its PNGs, `manifest.tsv`, the work folder
//! [`WORK_DIR`] and the review pages). The install is only read.

pub mod find;
pub mod image;
pub mod manifest;
pub mod pngio;
pub mod review;
pub mod source;
pub mod verify;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use vtm_formats::archive::zip::crc32;
use vtm_formats::tga::{Header, decode_rgba};

use image::{
    Img, crop, cubic_resize, edge_alpha, is_binary, lanczos_resize, nearest, off_black, on_black,
    pad, padded_lanczos, threshold, wrap_margins,
};
use manifest::{Excludes, Row, Status};
use pngio::{Compression, read_png, write_png};
use source::{Member, Source, hd_rel_path, is_cutout, is_ui, key_dir, normalize_prefix};

/// The default external upscaler, looked up on `PATH` when no path is given.
pub const DEFAULT_UPSCALER: &str = "realesrgan-ncnn-vulkan";
/// The default model of the external upscaler.
pub const DEFAULT_MODEL: &str = "realesrgan-x4plus";
/// The default scale.
pub const DEFAULT_SCALE: u32 = 4;
/// The `--upscaler` value that selects the built-in Lanczos resize.
pub const BUILTIN: &str = "builtin";
/// The model column of the built-in resize (it has no model; `--model` does not apply to it). Named default: the
/// spec does not say what the model column holds for `builtin`.
pub const BUILTIN_MODEL: &str = "lanczos3";
/// The upscaler and model columns of the nearest-neighbour stand-in used by the tests.
pub const NEAREST: &str = "nearest";
/// The work folder inside the HD folder. Named default: the spec names no place for it; it is
/// deleted again at the end of every batch.
pub const WORK_DIR: &str = ".work";
/// The file in the HD folder a run holds locked: two runs would delete each other's work folder.
pub const LOCK: &str = ".lock";
/// Images per work folder, i.e. per run of the external upscaler. Named default: the spec says the upscaler runs once
/// per folder, not once per image; batches bound the disk space the work folder takes (its outputs are the upscaled
/// padded images) and let an interrupted run keep the finished batches.
pub const BATCH: usize = 256;
/// Images per run of the external upscaler from the command line: a neural one takes about a second an image, so
/// small batches show progress and lose little when interrupted.
pub const EXTERNAL_BATCH: usize = 32;
/// The largest HD side the engine uses.
pub const MAX_HD_SIDE: usize = 2048;

/// The upscaler of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Upscaler {
    /// The built-in Lanczos-3 resize (`--upscaler builtin`).
    Builtin,
    /// An external program with the command line of `realesrgan-ncnn-vulkan`:
    /// `-i <in folder> -o <out folder> -n <model> -s <scale> -f png [-m <models folder>]`.
    External {
        program: String,
        model: String,
        models_dir: Option<PathBuf>,
    },
    /// Nearest-neighbour enlargement in process (a stand-in for tests: it makes padding and crop exactly visible).
    Nearest,
}

impl Upscaler {
    /// The manifest's upscaler column.
    pub fn label(&self) -> String {
        match self {
            Upscaler::Builtin => BUILTIN.to_string(),
            // The file name alone: moving the program must not make every image again.
            Upscaler::External { program, .. } => Path::new(program)
                .file_stem()
                .map_or_else(|| program.clone(), |s| s.to_string_lossy().into_owned()),
            Upscaler::Nearest => NEAREST.to_string(),
        }
    }

    /// The manifest's model column.
    pub fn model(&self) -> String {
        match self {
            Upscaler::Builtin => BUILTIN_MODEL.to_string(),
            Upscaler::External { model, .. } => model.clone(),
            Upscaler::Nearest => NEAREST.to_string(),
        }
    }
}

/// The options of `generate`.
#[derive(Clone, Debug)]
pub struct GenerateOptions {
    pub install: PathBuf,
    pub out: PathBuf,
    pub upscaler: Upscaler,
    pub scale: u32,
    /// Key prefixes (`--only`); empty means every key.
    pub only: Vec<String>,
    /// Worker threads for decoding, the in-process resizes and PNG encoding.
    pub threads: usize,
    /// Images per work folder ([`BATCH`]).
    pub batch: usize,
    /// Keep every finished image of an unchanged original, whatever upscaler made it (the built-in resize standing in
    /// for a missing upscaler must not replace better images).
    pub keep_finished: bool,
    /// Print progress and per-key problems to standard output.
    pub verbose: bool,
}

impl GenerateOptions {
    /// Options with the defaults of §9.1 for an install and an HD folder.
    pub fn new(install: &Path, out: &Path, upscaler: Upscaler) -> GenerateOptions {
        GenerateOptions {
            install: install.to_path_buf(),
            out: out.to_path_buf(),
            upscaler,
            scale: DEFAULT_SCALE,
            only: Vec::new(),
            threads: default_threads(),
            batch: BATCH,
            keep_finished: false,
            verbose: false,
        }
    }
}

/// The number of worker threads: the available parallelism.
pub fn default_threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// Counts of one directory of keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirCount {
    /// PNG files written by this run.
    pub written: usize,
    /// Keys with status `ok` after this run (written or skipped).
    pub ok: usize,
    pub excluded: usize,
    pub failed: usize,
}

/// What a `generate` run did.
#[derive(Clone, Debug, Default)]
pub struct Summary {
    /// Keys in scope (after `--only`).
    pub keys: usize,
    pub written: usize,
    /// Keys skipped by the re-run rule.
    pub skipped: usize,
    pub excluded: usize,
    /// Existing PNG files deleted (excluded or failed keys).
    pub deleted: usize,
    pub failures: Vec<(String, String)>,
    pub per_dir: BTreeMap<String, DirCount>,
}

/// Added to the model column of cut-out pictures: their images made before their edges were smoothed are not current.
const EDGES: &str = "+edges";

/// What a 32-bit or 24-bit original becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Rgb,
    Rgba,
}

/// The kind of an original, `None` for files the generator does not handle. Named default: only uncompressed
/// true-colour files (image type 2) of depth 24 or 32 are generated; every other file (the one shipped case is the
/// 8-bit grey `materials/General/thornedRing2.tga` of `tga use` §8, which the engine reads as 32-bit pixels
/// built from its grey bytes and footer) gets status `excluded`, so the engine keeps building the original.
fn kind(h: &Header) -> Option<Kind> {
    match (h.image_type, h.depth) {
        (2, 24) => Some(Kind::Rgb),
        (2, 32) => Some(Kind::Rgba),
        _ => None,
    }
}

/// The reason logged for a file [`kind`] does not handle.
fn unsupported_reason(h: &Header) -> String {
    format!(
        "unsupported image type {} depth {} (only 24- and 32-bit true colour is generated)",
        h.image_type, h.depth
    )
}

struct Job {
    member: Member,
    kind: Kind,
    file: PathBuf,
    /// The manifest row of the finished image. Until then the manifest keeps the old one, so an interrupted run
    /// never passes an old image off as this one's.
    row: Row,
}

/// Runs `f` over `items` on `threads` threads; results in item order.
pub fn par_map<T: Sync, R: Send>(
    items: &[T],
    threads: usize,
    f: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let n = items.len();
    let next = AtomicUsize::new(0);
    let threads = threads.clamp(1, n.max(1));
    let parts: Vec<Vec<(usize, R)>> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut v = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= n {
                            break;
                        }
                        v.push((i, f(&items[i])));
                    }
                    v
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("worker thread panicked"))
            .collect()
    });
    let mut out: Vec<Option<R>> = (0..n).map(|_| None).collect();
    for (i, r) in parts.into_iter().flatten() {
        out[i] = Some(r);
    }
    out.into_iter()
        .map(|r| r.expect("every item mapped"))
        .collect()
}

/// The canonical form of a path that may not exist yet: its nearest existing ancestor canonicalized, the rest
/// appended.
fn canonical_lenient(p: &Path) -> PathBuf {
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    let mut rest = Vec::new();
    let mut cur = abs.as_path();
    loop {
        if let Ok(c) = cur.canonicalize() {
            let mut c = c;
            for r in rest.iter().rev() {
                c.push(r);
            }
            return c;
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                cur = parent;
            }
            _ => return abs,
        }
    }
}

/// Whether `dir` directly holds a `.nob` archive (it would be a game folder).
fn holds_archives(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|rd| {
        rd.filter_map(Result::ok).any(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.to_ascii_lowercase().ends_with(".nob"))
        })
    })
}

/// Checks that `out` may serve as the HD folder of `install`. Named defaults (safety rules the spec does not
/// spell out): the HD folder is neither the game folder nor one of its ancestors and holds no `.nob` archive; a
/// folder without a vtm-hd manifest is used only when it is empty or holds only `exclude.txt`, so that `clean` can
/// never delete files vtm-hd did not write.
fn check_out(install: &Path, out: &Path) -> Result<bool, String> {
    let inst = install
        .canonicalize()
        .map_err(|e| format!("game folder {}: {e}", install.display()))?;
    let o = canonical_lenient(out);
    if inst.starts_with(&o) {
        return Err(format!(
            "refusing --out {}: it is the game folder or contains it",
            out.display()
        ));
    }
    if !o.exists() {
        return Ok(false);
    }
    if !o.is_dir() {
        return Err(format!("--out {} is not a folder", out.display()));
    }
    if holds_archives(&o) {
        return Err(format!(
            "refusing --out {}: it holds game archives",
            out.display()
        ));
    }
    if manifest::is_ours(&o) {
        return Ok(true);
    }
    if o.join(manifest::MANIFEST).exists() {
        return Err(format!(
            "refusing --out {}: its {} was not written by vtm-hd",
            out.display(),
            manifest::MANIFEST
        ));
    }
    let foreign = std::fs::read_dir(&o)
        .map_err(|e| format!("read {}: {e}", o.display()))?
        .filter_map(Result::ok)
        .any(|e| e.file_name() != manifest::EXCLUDE);
    if foreign {
        return Err(format!(
            "refusing --out {}: the folder is not empty and has no {} written by vtm-hd",
            out.display(),
            manifest::MANIFEST
        ));
    }
    Ok(false)
}

/// Locks the HD folder until the file is dropped (or the process ends, however it does).
fn lock(out: &Path) -> Result<std::fs::File, String> {
    let path = out.join(LOCK);
    let f = std::fs::File::create(&path).map_err(|e| format!("create {}: {e}", path.display()))?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(std::fs::TryLockError::WouldBlock) => Err(format!(
            "another vtm-hd is already working in {}; wait for it or stop it first",
            out.display()
        )),
        // A file system without locks: work without one.
        Err(std::fs::TryLockError::Error(_)) => Ok(f),
    }
}

/// Removes a file; true when it existed.
fn remove_if_present(p: &Path) -> Result<bool, String> {
    match std::fs::remove_file(p) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("delete {}: {e}", p.display())),
    }
}

/// `generate`: writes the HD files of every texture member in scope that is not excluded and not
/// already up to date, and the manifest. Per-key problems are rows with status `failed: <reason>`; an error is
/// returned only for problems of the whole run (no archives, an unusable HD folder, a manifest that cannot be
/// written).
pub fn generate(o: &GenerateOptions) -> Result<Summary, String> {
    if !matches!(o.scale, 2 | 4) {
        return Err(format!("--scale {} is not 2 or 4", o.scale));
    }
    let existed = check_out(&o.install, &o.out)?;
    let src = Source::open(&o.install)?;
    std::fs::create_dir_all(&o.out).map_err(|e| format!("create {}: {e}", o.out.display()))?;
    let _lock = lock(&o.out)?;
    let mut rows = if existed {
        manifest::read(&o.out)?.unwrap_or_default()
    } else {
        BTreeMap::new()
    };
    // The manifest goes first, so the folder is marked as vtm-hd's before any image is in it.
    manifest::write(&o.out, &rows)?;
    let excludes = Excludes::read(&o.out)?;
    let only: Vec<String> = o.only.iter().map(|p| normalize_prefix(p)).collect();
    let (label, model) = (o.upscaler.label(), o.upscaler.model());
    let s = o.scale as usize;

    let mut sum = Summary::default();
    let mut pending = Vec::new();
    for m in &src.members {
        if !only.is_empty() && !only.iter().any(|p| m.key.starts_with(p.as_str())) {
            continue;
        }
        sum.keys += 1;
        let dir = sum.per_dir.entry(key_dir(&m.key).to_string()).or_default();
        let mut row = Row {
            key: m.key.clone(),
            crc32: 0,
            width: 0,
            height: 0,
            scale: o.scale,
            upscaler: label.clone(),
            model: model.clone(),
            status: Status::Ok,
        };
        let Some(rel) = hd_rel_path(&m.key) else {
            row.status = Status::Failed("key is not a safe file name".into());
            dir.failed += 1;
            sum.failures
                .push((m.key.clone(), "key is not a safe file name".into()));
            rows.insert(m.key.clone(), row);
            continue;
        };
        let file = o.out.join(&rel);
        let checked = src.bytes(m).and_then(|b| {
            row.crc32 = crc32(&b);
            let h = Header::parse(&b).ok_or_else(|| "shorter than a TGA header".to_string())?;
            row.width = u32::from(h.width);
            row.height = u32::from(h.height);
            Ok(h)
        });
        let fail = |row: &mut Row,
                    dir: &mut DirCount,
                    sum_fail: &mut Vec<(String, String)>,
                    why: String| {
            row.status = Status::Failed(why.clone());
            dir.failed += 1;
            sum_fail.push((row.key.clone(), why));
        };
        let h = match checked {
            Ok(h) => h,
            Err(e) => {
                fail(&mut row, dir, &mut sum.failures, e);
                sum.deleted += usize::from(remove_if_present(&file)?);
                rows.insert(m.key.clone(), row);
                continue;
            }
        };
        let k = kind(&h);
        if excludes.matches(&m.key) || k.is_none() {
            if let Some(why) = k.is_none().then(|| unsupported_reason(&h))
                && o.verbose
            {
                println!("excluded {}: {why}", m.key);
            }
            row.status = Status::Excluded;
            dir.excluded += 1;
            sum.excluded += 1;
            sum.deleted += usize::from(remove_if_present(&file)?);
            rows.insert(m.key.clone(), row);
            continue;
        }
        if is_cutout(&m.key) && k == Some(Kind::Rgba) {
            row.model.push_str(EDGES);
        }
        let (w, ht) = (usize::from(h.width), usize::from(h.height));
        if w == 0 || ht == 0 {
            fail(&mut row, dir, &mut sum.failures, "empty image".into());
            sum.deleted += usize::from(remove_if_present(&file)?);
            rows.insert(m.key.clone(), row);
            continue;
        }
        if w * s > MAX_HD_SIDE || ht * s > MAX_HD_SIDE {
            fail(
                &mut row,
                dir,
                &mut sum.failures,
                format!("HD sides {}x{} exceed {MAX_HD_SIDE}", w * s, ht * s),
            );
            sum.deleted += usize::from(remove_if_present(&file)?);
            rows.insert(m.key.clone(), row);
            continue;
        }
        let up_to_date = rows.get(&m.key).is_some_and(|old| {
            old.status == Status::Ok
                && old.crc32 == row.crc32
                && ((o.keep_finished && old.upscaler != BUILTIN)
                    || (old.scale == row.scale
                        && old.upscaler == row.upscaler
                        && old.model == row.model))
        }) && file.is_file();
        if up_to_date {
            sum.skipped += 1;
            dir.ok += 1;
            continue;
        }
        pending.push(Job {
            member: m.clone(),
            kind: k.expect("checked above"),
            file,
            row,
        });
    }
    manifest::write(&o.out, &rows)?;
    if o.verbose {
        println!(
            "generate: {} keys in scope, {} up to date, {} excluded, {} to generate ({}, model {}, scale {})",
            sum.keys,
            sum.skipped,
            sum.excluded,
            pending.len(),
            label,
            model,
            o.scale
        );
    }

    let mut done = 0;
    for batch in pending.chunks(o.batch.max(1)) {
        let results = run_batch(&src, batch, o)?;
        for (job, r) in batch.iter().zip(results) {
            let mut row = job.row.clone();
            let dir = sum
                .per_dir
                .entry(key_dir(&job.member.key).to_string())
                .or_default();
            match r {
                Ok(()) => {
                    dir.written += 1;
                    dir.ok += 1;
                    sum.written += 1;
                }
                Err(e) => {
                    if o.verbose {
                        println!("failed {}: {e}", job.member.key);
                    }
                    dir.failed += 1;
                    sum.failures.push((job.member.key.clone(), e.clone()));
                    // A finished image of another upscaler stays, with its row, until a new one replaces it.
                    let keeps = |old: &Row| old.status == Status::Ok && old.crc32 == row.crc32;
                    if rows.get(&job.member.key).is_some_and(keeps) && job.file.is_file() {
                        continue;
                    }
                    row.status = Status::Failed(e);
                    sum.deleted += usize::from(remove_if_present(&job.file)?);
                }
            }
            rows.insert(job.member.key.clone(), row);
        }
        manifest::write(&o.out, &rows)?;
        done += batch.len();
        if o.verbose {
            println!("generate: {done}/{} done", pending.len());
        }
    }
    Ok(sum)
}

/// The original of a job as 8-bit RGBA in viewer order.
fn load(src: &Source, m: &Member) -> Result<Img, String> {
    let bytes = src.bytes(m)?;
    let (h, rgba) = decode_rgba(&bytes).ok_or("shorter than a TGA header")?;
    Ok(Img::new(
        usize::from(h.width),
        usize::from(h.height),
        4,
        rgba,
    ))
}

/// Whether an image is a cut-out picture with an on-or-off alpha: its edges are smoothed ([`edge_alpha`]).
fn has_soft_edges(orig: &Img, key: &str) -> bool {
    let a = || orig.data.chunks_exact(4).map(|p| p[3]);
    is_cutout(key) && a().all(|v| v == 0 || v == 255) && a().any(|v| v == 0)
}

/// The padded colour image the upscaler gets.
fn padded_rgb(orig: &Img, key: &str) -> Img {
    let (px, py) = wrap_margins(orig.width, orig.height);
    let colour = if has_soft_edges(orig, key) {
        on_black(orig)
    } else {
        orig.first_channels(3)
    };
    pad(&colour, px, py, !is_ui(key))
}

/// Steps 4 to 6 of §9.2 for one image: crop the upscaled padded colour image, add the alpha for 32-bit originals,
/// write the PNG.
fn finish(job: &Job, orig: &Img, up: Img, s: usize) -> Result<(), String> {
    let (w, h) = (orig.width, orig.height);
    let (px, py) = wrap_margins(w, h);
    let (ew, eh) = ((w + 2 * px) * s, (h + 2 * py) * s);
    if (up.width, up.height) != (ew, eh) {
        return Err(format!(
            "upscaler output is {}x{}, expected {ew}x{eh}",
            up.width, up.height
        ));
    }
    let up = match up.channels {
        3 => up,
        4 => up.first_channels(3),
        n => return Err(format!("upscaler output has {n} channels")),
    };
    let colour = crop(&up, px * s, py * s, w * s, h * s);
    let img = match job.kind {
        Kind::Rgb => colour,
        Kind::Rgba if has_soft_edges(orig, &job.member.key) => {
            let alpha = pad(&edge_alpha(orig), px, py, false);
            let alpha = cubic_resize(&alpha, alpha.width * s, alpha.height * s);
            let alpha = crop(&alpha, px * s, py * s, w * s, h * s);
            let mut colour = colour;
            off_black(&mut colour, &alpha);
            colour.with_alpha(&alpha)
        }
        Kind::Rgba => {
            let a = orig.channel(3);
            let mut hd_alpha = padded_lanczos(&a, s, !is_ui(&job.member.key));
            if is_binary(&a.data) {
                threshold(&mut hd_alpha.data);
            }
            colour.with_alpha(&hd_alpha)
        }
    };
    if let Some(parent) = job.file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    write_png(&job.file, &img, Compression::Balanced)
}

/// Upscales and writes one batch; one result per job.
fn run_batch(
    src: &Source,
    jobs: &[Job],
    o: &GenerateOptions,
) -> Result<Vec<Result<(), String>>, String> {
    let s = o.scale as usize;
    match &o.upscaler {
        Upscaler::External {
            program,
            model,
            models_dir,
        } => run_external(src, jobs, o, program, model, models_dir.as_deref()),
        up => Ok(par_map(jobs, o.threads, |job| {
            let orig = load(src, &job.member)?;
            let padded = padded_rgb(&orig, &job.member.key);
            let big = if *up == Upscaler::Nearest {
                nearest(&padded, s)
            } else if has_soft_edges(&orig, &job.member.key) {
                cubic_resize(&padded, padded.width * s, padded.height * s)
            } else {
                lanczos_resize(&padded, padded.width * s, padded.height * s)
            };
            finish(job, &orig, big, s)
        })),
    }
}

/// The last non-empty line of a program's output, for error messages.
fn last_line(b: &[u8]) -> String {
    String::from_utf8_lossy(b)
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// One batch through an external upscaler: the padded images are written as `<n>.png` to `<work>/in`, the program
/// runs once with `-i <work>/in -o <work>/out`, and `<work>/out/<n>.png` is read back. A run that does not start, exits
/// with a non-zero status or writes nothing is an error of the whole run: no finished image is touched.
fn run_external(
    src: &Source,
    jobs: &[Job],
    o: &GenerateOptions,
    program: &str,
    model: &str,
    models_dir: Option<&Path>,
) -> Result<Vec<Result<(), String>>, String> {
    let s = o.scale as usize;
    let work = o.out.join(WORK_DIR);
    if work.exists() {
        std::fs::remove_dir_all(&work).map_err(|e| format!("delete {}: {e}", work.display()))?;
    }
    let (win, wout) = (work.join("in"), work.join("out"));
    for d in [&win, &wout] {
        std::fs::create_dir_all(d).map_err(|e| format!("create {}: {e}", d.display()))?;
    }
    let indexed: Vec<(usize, &Job)> = jobs.iter().enumerate().collect();
    let name = |i: usize| format!("{i:05}.png");
    let inputs = par_map(&indexed, o.threads, |(i, job)| {
        let orig = load(src, &job.member)?;
        write_png(
            &win.join(name(*i)),
            &padded_rgb(&orig, &job.member.key),
            Compression::Fast,
        )
    });
    let mut cmd = Command::new(program);
    cmd.arg("-i")
        .arg(&win)
        .arg("-o")
        .arg(&wout)
        .arg("-n")
        .arg(model)
        .arg("-s")
        .arg(o.scale.to_string())
        .arg("-f")
        .arg("png");
    if let Some(m) = models_dir {
        cmd.arg("-m").arg(m);
    }
    cmd.stdin(Stdio::null());
    if o.verbose {
        println!("generate: running {program} on {} images", jobs.len());
    }
    let empty = |d: &Path| std::fs::read_dir(d).is_ok_and(|mut rd| rd.next().is_none());
    let ran: Result<(), String> = match cmd.output() {
        Err(e) => Err(format!("upscaler {program} did not start: {e}")),
        Ok(out) if !out.status.success() => Err(format!(
            "upscaler exited with {}: {}",
            out.status,
            last_line(&out.stderr)
        )),
        Ok(out) if !empty(&win) && empty(&wout) => Err(format!(
            "upscaler {program} wrote no image: {}",
            last_line(&out.stderr)
        )),
        Ok(_) => Ok(()),
    };
    if let Err(e) = ran {
        let _ = std::fs::remove_dir_all(&work);
        return Err(e);
    }
    let results = par_map(&indexed, o.threads, |(i, job)| {
        inputs[*i].clone()?;
        let orig = load(src, &job.member)?;
        let (_, img) =
            read_png(&wout.join(name(*i))).map_err(|e| format!("no upscaler output: {e}"))?;
        let up = img.ok_or("upscaler output is not an 8-bit RGB or RGBA PNG")?;
        finish(job, &orig, up, s)
    });
    std::fs::remove_dir_all(&work).map_err(|e| format!("delete {}: {e}", work.display()))?;
    Ok(results)
}

/// `clean`: deletes the HD folder, only when it holds a `manifest.tsv` written by vtm-hd (and, as a named
/// safety default, no `.nob` archive).
pub fn clean(out: &Path) -> Result<(), String> {
    if !out.is_dir() {
        return Err(format!("{} is not a folder", out.display()));
    }
    if !manifest::is_ours(out) {
        return Err(format!(
            "refusing to delete {}: it has no {} written by vtm-hd",
            out.display(),
            manifest::MANIFEST
        ));
    }
    if holds_archives(out) {
        return Err(format!(
            "refusing to delete {}: it holds game archives",
            out.display()
        ));
    }
    // Windows does not delete an open file, so the lock is only tried.
    drop(lock(out)?);
    std::fs::remove_dir_all(out).map_err(|e| format!("delete {}: {e}", out.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    /// A stored (uncompressed) ZIP of `files`.
    fn archive(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        let le16 = |v: usize| (v as u16).to_le_bytes();
        let le32 = |v: usize| (v as u32).to_le_bytes();
        for (name, data) in files {
            let at = out.len();
            let mut common = Vec::new();
            common.extend([10, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            common.extend(crc32(data).to_le_bytes());
            common.extend(le32(data.len()));
            common.extend(le32(data.len()));
            common.extend(le16(name.len()));
            common.extend(le16(0));
            out.extend(b"PK\x03\x04");
            out.extend(&common);
            out.extend(name.as_bytes());
            out.extend(data);
            dir.extend(b"PK\x01\x02\x0a\x00");
            dir.extend(&common);
            dir.extend([0; 10]);
            dir.extend(le32(at));
            dir.extend(name.as_bytes());
        }
        let at = out.len();
        out.extend(&dir);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend(le16(files.len()));
        out.extend(le16(files.len()));
        out.extend(le32(dir.len()));
        out.extend(le32(at));
        out.extend(le16(0));
        out
    }

    /// A game folder with one world texture and one interface image, deleted when dropped.
    /// One exists at a time: a program started by one test holds, until it runs, the locks another test has open.
    struct Game(PathBuf, #[allow(dead_code)] MutexGuard<'static, ()>);

    static ONE_GAME: Mutex<()> = Mutex::new(());

    impl Game {
        fn new() -> Game {
            let guard = ONE_GAME.lock().unwrap_or_else(PoisonError::into_inner);
            static N: AtomicU32 = AtomicU32::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("vtm-hd-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let mut tga = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 4, 0, 24, 0];
            tga.extend((0..48u8).map(|v| v * 5));
            let put = |name: &str, member: &str| {
                std::fs::write(dir.join(name), archive(&[(member, tga.clone())])).unwrap();
            };
            put("Resource.nob", "3d/other/a.tga");
            put("LMaterials.nob", "materials/a.tga");
            put("Local_Eng.nob", "ui/materials/b.tga");
            Game(dir, guard)
        }

        fn options(&self, up: Upscaler) -> GenerateOptions {
            GenerateOptions::new(&self.0, &self.0.join("HD"), up)
        }
    }

    impl Drop for Game {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn external(program: &str) -> Upscaler {
        Upscaler::External {
            program: program.into(),
            model: DEFAULT_MODEL.into(),
            models_dir: None,
        }
    }

    #[test]
    fn world_and_interface_images_are_made_once() {
        let g = Game::new();
        let o = g.options(Upscaler::Builtin);
        assert_eq!(generate(&o).unwrap().written, 2);
        assert!(o.out.join("materials/a.png").is_file());
        assert!(o.out.join("ui/materials/b.png").is_file());
        let again = generate(&o).unwrap();
        assert_eq!((again.written, again.skipped), (0, 2));
        // Another upscaler makes them again; the built-in resize standing in for it does not.
        assert_eq!(generate(&g.options(Upscaler::Nearest)).unwrap().written, 2);
        let mut stand_in = g.options(Upscaler::Builtin);
        stand_in.keep_finished = true;
        assert_eq!(generate(&stand_in).unwrap().skipped, 2);
    }

    #[test]
    fn a_failing_upscaler_leaves_finished_images_alone() {
        let g = Game::new();
        let o = g.options(Upscaler::Builtin);
        generate(&o).unwrap();
        let before = manifest::read(&o.out).unwrap();
        assert!(generate(&g.options(external("/no/such/upscaler"))).is_err());
        assert_eq!(manifest::read(&o.out).unwrap(), before);
        assert!(o.out.join("materials/a.png").is_file());
        assert!(!o.out.join(WORK_DIR).exists());
        assert_eq!(generate(&o).unwrap().skipped, 2);
    }

    #[test]
    fn a_second_run_is_refused() {
        let g = Game::new();
        let o = g.options(Upscaler::Builtin);
        generate(&o).unwrap();
        let held = lock(&o.out).unwrap();
        assert!(generate(&o).unwrap_err().contains("already working"));
        assert!(clean(&o.out).is_err());
        drop(held);
        generate(&o).unwrap();
        clean(&o.out).unwrap();
        assert!(!o.out.exists());
    }

    /// An upscaler that writes none of the images it was asked for.
    #[cfg(unix)]
    #[test]
    fn an_image_that_fails_keeps_its_old_version() {
        use std::os::unix::fs::PermissionsExt;
        let g = Game::new();
        generate(&g.options(Upscaler::Builtin)).unwrap();
        let sh = g.0.join("half");
        std::fs::write(&sh, "#!/bin/sh\ncp \"$2/00000.png\" \"$4/00009.png\"\n").unwrap();
        std::fs::set_permissions(&sh, std::fs::Permissions::from_mode(0o755)).unwrap();
        let o = g.options(external(sh.to_str().unwrap()));
        assert_eq!(generate(&o).unwrap().failures.len(), 2);
        assert!(o.out.join("materials/a.png").is_file());
        assert_eq!(generate(&g.options(Upscaler::Builtin)).unwrap().skipped, 2);
    }

    #[test]
    fn the_label_is_the_program_name() {
        assert_eq!(
            external("/a/b/realesrgan-ncnn-vulkan").label(),
            DEFAULT_UPSCALER
        );
        assert_eq!(external(DEFAULT_UPSCALER).label(), DEFAULT_UPSCALER);
    }
}
