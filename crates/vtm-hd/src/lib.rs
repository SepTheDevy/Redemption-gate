//! `vtm-hd`: the HD texture generator.
//!
//! It reads the material textures of an installed game from its archives, upscales each one with an external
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
    Img, crop, is_binary, lanczos_resize, nearest, padded_lanczos, threshold, wrap_margins,
    wrap_pad,
};
use manifest::{Excludes, Row, Status};
use pngio::{Compression, read_png, write_png};
use source::{Member, Source, hd_rel_path, key_dir, normalize_prefix};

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
/// Images per work folder, i.e. per run of the external upscaler. Named default: the spec says the upscaler runs once
/// per folder, not once per image; batches bound the disk space the work folder takes (its outputs are the upscaled
/// padded images) and let an interrupted run keep the finished batches.
pub const BATCH: usize = 256;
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
            Upscaler::External { program, .. } => program.clone(),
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
                && old.scale == row.scale
                && old.upscaler == row.upscaler
                && old.model == row.model
        }) && file.is_file();
        if up_to_date {
            sum.skipped += 1;
            dir.ok += 1;
            continue;
        }
        rows.insert(m.key.clone(), row);
        pending.push(Job {
            member: m.clone(),
            kind: k.expect("checked above"),
            file,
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
            let row = rows
                .get_mut(&job.member.key)
                .expect("row inserted with the job");
            let dir = sum
                .per_dir
                .entry(key_dir(&job.member.key).to_string())
                .or_default();
            match r {
                Ok(()) => {
                    row.status = Status::Ok;
                    dir.written += 1;
                    dir.ok += 1;
                    sum.written += 1;
                }
                Err(e) => {
                    if o.verbose {
                        println!("failed {}: {e}", job.member.key);
                    }
                    row.status = Status::Failed(e.clone());
                    dir.failed += 1;
                    sum.failures.push((job.member.key.clone(), e));
                    sum.deleted += usize::from(remove_if_present(&job.file)?);
                }
            }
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

/// The padded colour image the upscaler gets.
fn padded_rgb(orig: &Img) -> Img {
    let (px, py) = wrap_margins(orig.width, orig.height);
    wrap_pad(&orig.first_channels(3), px, py)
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
        Kind::Rgba => {
            let a = orig.channel(3);
            let mut hd_alpha = padded_lanczos(&a, s);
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
            let padded = padded_rgb(&orig);
            let big = if *up == Upscaler::Nearest {
                nearest(&padded, s)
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
/// runs once with `-i <work>/in -o <work>/out`, and `<work>/out/<n>.png` is read back. Named default: a run that
/// does not start or exits with a non-zero status fails every image of the batch.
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
        write_png(&win.join(name(*i)), &padded_rgb(&orig), Compression::Fast)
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
    let ran: Result<(), String> = match cmd.output() {
        Err(e) => Err(format!("upscaler {program} did not start: {e}")),
        Ok(out) if !out.status.success() => Err(format!(
            "upscaler exited with {}: {}",
            out.status,
            last_line(&out.stderr)
        )),
        Ok(_) => Ok(()),
    };
    let results = par_map(&indexed, o.threads, |(i, job)| {
        inputs[*i].clone()?;
        ran.clone()?;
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
    std::fs::remove_dir_all(out).map_err(|e| format!("delete {}: {e}", out.display()))
}
