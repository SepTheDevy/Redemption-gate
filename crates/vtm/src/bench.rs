//! `vtm bench`: one benchmark for every machine (`bench`, `rules` phase 0; a developer
//! tool, never the player's, rules R8).
//!
//! Each scene of [`SCENES`] runs in a child process of its own (the script runtime can be created once per process):
//! a developer start into the level as a scenario run does it (pinned clock and seed of test mode, no input, no
//! videos), the settings of the `masquerade.ini` `vtm play` uses (or `--config`), offscreen at the configured game
//! resolution (`--window`: in a window, presenting without vsync). After the level has settled, one untimed frame
//! (picture 1), the measured frames, one untimed frame (picture 2). Bench mode ([`render::perf`]) is on in the child:
//! the CPU time per step, the GPU time (a wait after every submission), the exact counters and the stream checksum
//! of the measured frames. The parent writes the report (`bench.txt` next to the executable, or `--out`) and prints it;
//! `--baseline FILE` compares the gated lines ([`GATED`]) with a recorded report and fails on a difference (the
//! merge gate, rules R7: counters and checksums gate, timings inform); `--alloc-ceiling FILE` (a `bench-alloc` build)
//! fails when a scene's exact allocation count over its measured frames is above the recorded one (performance phase
//! 1c: the gate holds the allocations per level frame).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use vtm_trace::scenario::Scenario;
use vtm_trace::writer::{encode_png_rgb, sha256_hex};

use render::perf::{self, COUNTERS, Counter, FrameNumbers, Step, StepSums};

use crate::driver::{Flow, ScenarioDriver};
use crate::run::{ConfigStore, DlssSetup, HookSetup, build_hooks, run_options, test_engine};

/// Usage text of `vtm bench`.
pub const USAGE: &str = "usage: vtm bench [--scene otdy|hhx2|mon2]... [--frames N] [--settle N] [--window] [--dlss 0..4]
                 [--rt 0..4] [--aa 0..3] [--hd 0|1] [--res WxH] [--path fast|exact] [--config DIR|shipped] [--game DIR]
                 [--out FILE] [--pictures DIR] [--baseline FILE] [--alloc-ceiling FILE]
  (a developer tool: the three bench scenes at the settings of vtm play, report in bench.txt next to vtm)";

/// One bench scene: a level and its scene file, started directly as a scenario's `level` start does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BenchScene {
    /// The short name `--scene` takes.
    pub id: &'static str,
    pub level: &'static str,
    pub scene: &'static str,
}

impl BenchScene {
    /// The scene's title in the report: `LEVEL/SCENE` without the file extensions.
    pub fn title(&self) -> String {
        let stem = |s: &str| s.rsplit_once('.').map_or(s, |(a, _)| a).to_string();
        format!("{}/{}", stem(self.level), stem(self.scene))
    }
}

/// The three scenes of `rules` §0, in report order.
pub const SCENES: [BenchScene; 3] = [
    BenchScene {
        id: "otdy",
        level: "P1_OTDY.nil",
        scene: "OTDY_4_1.nsd",
    },
    BenchScene {
        id: "hhx2",
        level: "V1_HHX2.nil",
        scene: "HHX2_23_1.nsd",
    },
    BenchScene {
        id: "mon2",
        level: "P1_MON2.nil",
        scene: "MON2_8_2.nsd",
    },
];

/// Where the settings come from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ConfigSource {
    /// The per-user settings directory of `vtm play` ([`crate::paths::config_dir`]).
    #[default]
    User,
    /// The shipped `masquerade.ini` (as a scenario run starts).
    Shipped,
    /// The `masquerade.ini` (and `vtmreg.ini`, when present) of this folder.
    Dir(PathBuf),
}

/// Options of `vtm bench`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BenchArgs {
    /// `--scene` ids, in the order given; empty: all of [`SCENES`].
    pub scenes: Vec<String>,
    /// Measured frames per scene.
    pub frames: u64,
    /// Frames from the location start to the level's settled state (the scenario's `level_settle_frames`).
    pub settle: u64,
    /// Present in a window (vsync off) instead of offscreen.
    pub window: bool,
    /// `--dlss`: the DLSS step instead of the stored one.
    pub dlss: Option<u32>,
    /// `--rt`: the ray-tracing step instead of the stored one; the device asks for ray
    /// queries only with a step above 0 (with `--rt 0`, as the gate passes it, it is made as without ray tracing).
    pub rt: Option<u32>,
    /// `--aa`: the anti-aliasing step instead of the stored one.
    pub aa: Option<u32>,
    /// `--hd`: HD textures on or off (default: as `vtm play`, on when the game folder's `HD` holds images).
    pub hd: Option<bool>,
    /// `--path fast|exact`: the world drawn with the fast path (`vtm play`'s, `fast path`) or the exact path
    /// (default; the gate's counters and stream checksum are the exact path's).
    pub fast_path: bool,
    /// `--res`: the game resolution instead of the stored one.
    pub res: Option<(u32, u32)>,
    pub config: ConfigSource,
    /// `--game`: the install (default: the executable's folder, as `vtm play`).
    pub game: Option<PathBuf>,
    /// `--out`: the report file (default: `bench.txt` next to the executable).
    pub out: Option<PathBuf>,
    /// `--pictures`: a folder for the PNG pictures of the picture frames.
    pub pictures: Option<PathBuf>,
    /// `--baseline`: a recorded report whose gated lines must be equal.
    pub baseline: Option<PathBuf>,
    /// `--alloc-ceiling`: the recorded allocation counts ([`ALLOC_TOTAL`] lines) no scene may exceed.
    pub alloc_ceiling: Option<PathBuf>,
    /// `--child ID --section FILE` (internal): run one scene and write its section.
    pub child: Option<String>,
    pub section: Option<PathBuf>,
    pub help: bool,
}

impl Default for BenchArgs {
    fn default() -> BenchArgs {
        BenchArgs {
            scenes: Vec::new(),
            // `rules` §0 measured 2000 level frames after a settle of 30.
            frames: 2000,
            settle: 30,
            window: false,
            dlss: None,
            rt: None,
            aa: None,
            hd: None,
            fast_path: false,
            res: None,
            config: ConfigSource::User,
            game: None,
            out: None,
            pictures: None,
            baseline: None,
            alloc_ceiling: None,
            child: None,
            section: None,
            help: false,
        }
    }
}

/// Parses the arguments after `bench`.
pub fn parse_args<S: AsRef<str>>(args: &[S]) -> Result<BenchArgs, String> {
    let mut r = BenchArgs::default();
    let mut it = args.iter().map(AsRef::as_ref);
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .map(str::to_string)
                .ok_or_else(|| format!("{name} needs a value"))
        };
        let number =
            |name: &str, v: String| v.parse::<u64>().map_err(|_| format!("bad {name} {v:?}"));
        match a {
            "--scene" => {
                let v = value(a)?;
                if !SCENES.iter().any(|s| s.id == v) {
                    return Err(format!("unknown scene {v:?} (otdy, hhx2, mon2)"));
                }
                r.scenes.push(v);
            }
            "--frames" => {
                r.frames = number(a, value(a)?)?;
                if r.frames == 0 {
                    return Err("--frames must be at least 1".into());
                }
            }
            "--settle" => r.settle = number(a, value(a)?)?,
            "--window" => r.window = true,
            "--path" => r.fast_path = crate::run::parse_path(&value(a)?)?,
            "--dlss" => r.dlss = Some(crate::run::parse_dlss(&value(a)?)?),
            "--rt" => r.rt = Some(crate::run::parse_rt(&value(a)?)?),
            "--aa" => {
                let v = value(a)?;
                r.aa = Some(match v.parse::<u32>() {
                    Ok(n) if n <= 3 => n,
                    _ => return Err(format!("bad --aa {v:?} (0 off, 1 2x, 2 4x, 3 8x)")),
                });
            }
            "--hd" => {
                let v = value(a)?;
                r.hd = Some(match v.as_str() {
                    "0" => false,
                    "1" => true,
                    _ => return Err(format!("bad --hd {v:?} (0 or 1)")),
                });
            }
            "--res" => {
                let v = value(a)?;
                r.res = Some(crate::run::parse_res(&v).ok_or_else(|| format!("bad --res {v:?}"))?);
            }
            "--config" => {
                let v = value(a)?;
                r.config = if v == "shipped" {
                    ConfigSource::Shipped
                } else {
                    ConfigSource::Dir(PathBuf::from(v))
                };
            }
            "--game" => r.game = Some(PathBuf::from(value(a)?)),
            "--out" => r.out = Some(PathBuf::from(value(a)?)),
            "--pictures" => r.pictures = Some(PathBuf::from(value(a)?)),
            "--baseline" => r.baseline = Some(PathBuf::from(value(a)?)),
            "--alloc-ceiling" => r.alloc_ceiling = Some(PathBuf::from(value(a)?)),
            "--child" => {
                let v = value(a)?;
                if !SCENES.iter().any(|s| s.id == v) {
                    return Err(format!("unknown scene {v:?}"));
                }
                r.child = Some(v);
            }
            "--section" => r.section = Some(PathBuf::from(value(a)?)),
            "--help" | "-h" => r.help = true,
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    Ok(r)
}

/// The arguments of the child process that runs `scene` and writes its section to `section`: every option of `a`
/// that bears on a scene run (not the scene list, the report file or the baseline).
pub fn child_args(a: &BenchArgs, scene: &str, section: &Path) -> Vec<String> {
    let mut v: Vec<String> = vec!["bench".into(), "--child".into(), scene.into()];
    let mut push = |k: &str, val: String| {
        v.push(k.into());
        v.push(val);
    };
    push("--section", section.display().to_string());
    push("--frames", a.frames.to_string());
    push("--settle", a.settle.to_string());
    if let Some(d) = a.dlss {
        push("--dlss", d.to_string());
    }
    if let Some(n) = a.rt {
        push("--rt", n.to_string());
    }
    if let Some(n) = a.aa {
        push("--aa", n.to_string());
    }
    if let Some(h) = a.hd {
        push("--hd", u8::from(h).to_string());
    }
    if let Some((w, h)) = a.res {
        push("--res", format!("{w}x{h}"));
    }
    if a.fast_path {
        push("--path", "fast".into());
    }
    match &a.config {
        ConfigSource::User => {}
        ConfigSource::Shipped => push("--config", "shipped".into()),
        ConfigSource::Dir(d) => push("--config", d.display().to_string()),
    }
    if let Some(g) = &a.game {
        push("--game", g.display().to_string());
    }
    if let Some(p) = &a.pictures {
        push("--pictures", p.display().to_string());
    }
    if a.window {
        v.push("--window".into());
    }
    v
}

// ---------------------------------------------------------------------------------------------------------------
// Statistics and the report.

/// Mean, 95th percentile (nearest rank) and maximum of a series.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub mean: f64,
    pub p95: f64,
    pub max: f64,
}

impl Stats {
    /// The statistics of `values` (all zero for none). The 95th percentile is the value of rank ⌈0.95 n⌉ in
    /// ascending order.
    pub fn of(values: &[f64]) -> Stats {
        if values.is_empty() {
            return Stats::default();
        }
        let mut v = values.to_vec();
        v.sort_by(f64::total_cmp);
        let n = v.len();
        let rank = (n * 95).div_ceil(100).max(1);
        Stats {
            mean: v.iter().sum::<f64>() / n as f64,
            p95: v[rank - 1],
            max: v[n - 1],
        }
    }

    fn text(&self) -> String {
        format!(
            "mean {:.2}, p95 {:.2}, max {:.2}",
            self.mean, self.p95, self.max
        )
    }
}

/// The measured frames of one scene.
#[derive(Clone, Debug, Default)]
pub struct Samples {
    /// Frame time (wall time of the frame without the bench's checksum work), ms.
    pub frame_ms: Vec<f64>,
    /// GPU time (the waits for submitted work), ms.
    pub gpu_ms: Vec<f64>,
    /// Each step's time summed over the frames (the CPU split, shared with the F12 overlay's fifth line).
    pub steps: StepSums,
    /// Sum of each counter over the frames.
    pub counters: [u64; COUNTERS],
    /// Allocations and allocated bytes over the frames (`bench-alloc` builds).
    pub allocs: Option<(u64, u64)>,
}

impl Samples {
    /// Adds one frame: its wall time, its numbers and its allocations.
    pub fn add(&mut self, wall: Duration, f: &FrameNumbers, allocs: Option<(u64, u64)>) {
        let checksum = f.step(Step::Checksum);
        let frame = wall.saturating_sub(checksum);
        self.frame_ms.push(frame.as_secs_f64() * 1000.0);
        self.gpu_ms
            .push(f.step(Step::GpuWait).as_secs_f64() * 1000.0);
        self.steps.add(f);
        for (sum, c) in self.counters.iter_mut().zip(f.counters) {
            *sum += c;
        }
        if let Some((a, b)) = allocs {
            let (x, y) = self.allocs.unwrap_or((0, 0));
            self.allocs = Some((x + a, y + b));
        }
    }

    /// The number of frames.
    pub fn frames(&self) -> usize {
        self.frame_ms.len()
    }

    /// The CPU time of each frame: its frame time minus its GPU time, ms.
    pub fn cpu_ms(&self) -> Vec<f64> {
        self.frame_ms
            .iter()
            .zip(&self.gpu_ms)
            .map(|(f, g)| (f - g).max(0.0))
            .collect()
    }
}

/// One scene's section of the report.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneReport {
    /// `LEVEL/SCENE`.
    pub title: String,
    /// The adapter and backend.
    pub device: String,
    /// The settings in effect.
    pub settings: String,
    pub frames: u64,
    pub frame_ms: Stats,
    pub cpu_ms: Stats,
    pub gpu_ms: Stats,
    /// Mean time per frame of each step, ms, in [`Step::ALL`] order.
    pub split_ms: Vec<(&'static str, f64)>,
    /// Allocations and bytes per frame (`None`: a build without the `bench-alloc` feature).
    pub allocs: Option<(f64, f64)>,
    /// Allocations and bytes over the measured frames (exact; `None` as `allocs`).
    pub alloc_total: Option<(u64, u64)>,
    /// Totals over the measured frames, in [`Counter::ALL`] order.
    pub counters: [u64; COUNTERS],
    /// SHA-256 of the stream of the measured frames (hex).
    pub stream: String,
    /// SHA-256 of the back buffer at the picture frames (hex); `None` with anti-aliasing or DLSS on.
    pub pictures: Option<Vec<String>>,
}

/// The lines of a scene section that the gate compares (rules R7: exact on every machine).
pub const GATED: [&str; 3] = ["settings:", "counters total:", "stream sha256:"];

impl SceneReport {
    /// The section of `samples`.
    pub fn of(samples: &Samples) -> SceneReport {
        let n = samples.frames().max(1) as f64;
        SceneReport {
            frames: samples.frames() as u64,
            frame_ms: Stats::of(&samples.frame_ms),
            cpu_ms: Stats::of(&samples.cpu_ms()),
            gpu_ms: Stats::of(&samples.gpu_ms),
            split_ms: Step::ALL
                .iter()
                .map(|&s| (s.name(), samples.steps.mean_ms(s)))
                .collect(),
            allocs: samples.allocs.map(|(a, b)| (a as f64 / n, b as f64 / n)),
            alloc_total: samples.allocs,
            counters: samples.counters,
            ..SceneReport::default()
        }
    }

    /// The section's text.
    pub fn text(&self) -> String {
        let n = self.frames.max(1) as f64;
        let mut s = format!("scene {}\n", self.title);
        s += &format!("  device: {}\n", self.device);
        s += &format!("  settings: {}\n", self.settings);
        s += &format!("  frames: {}\n", self.frames);
        s += &format!("  frame ms: {}\n", self.frame_ms.text());
        s += &format!("  cpu ms: {}\n", self.cpu_ms.text());
        s += &format!("  gpu ms: {}\n", self.gpu_ms.text());
        let split: Vec<String> = self
            .split_ms
            .iter()
            .map(|(name, v)| format!("{name} {v:.2}"))
            .collect();
        s += &format!("  split ms per frame: {}\n", split.join(", "));
        s += &match self.allocs {
            Some((a, b)) => format!("  allocations per frame: {:.0} ({:.0} bytes)\n", a, b),
            None => "  allocations per frame: n/a (build without the bench-alloc feature)\n".into(),
        };
        if let Some((a, b)) = self.alloc_total {
            s += &format!("  {ALLOC_TOTAL} {a} ({b} bytes)\n");
        }
        let per: Vec<String> = Counter::ALL
            .iter()
            .map(|&c| format!("{} {:.1}", c.name(), self.counters[c as usize] as f64 / n))
            .collect();
        s += &format!("  counters per frame: {}\n", per.join(", "));
        let total: Vec<String> = Counter::ALL
            .iter()
            .map(|&c| format!("{} {}", c.name(), self.counters[c as usize]))
            .collect();
        s += &format!("  counters total: {}\n", total.join(", "));
        s += &format!("  stream sha256: {}\n", self.stream);
        s += &match &self.pictures {
            Some(p) => format!("  picture sha256: {}\n", p.join(" ")),
            None => "  picture sha256: - (anti-aliasing or DLSS on)\n".into(),
        };
        s
    }
}

/// The scene sections of a report: title → its lines (trimmed), in order.
fn sections(report: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for line in report.lines() {
        if let Some(title) = line.strip_prefix("scene ") {
            out.push((title.trim().to_string(), Vec::new()));
        } else if let Some((_, lines)) = out.last_mut()
            && line.starts_with(' ')
        {
            lines.push(line.trim().to_string());
        }
    }
    out
}

/// The report line of the exact allocation count over the measured frames (`bench-alloc` builds).
pub const ALLOC_TOTAL: &str = "allocations total:";

/// The allocation count of a scene section's [`ALLOC_TOTAL`] line.
fn alloc_total(lines: &[String]) -> Option<u64> {
    lines
        .iter()
        .find_map(|l| l.strip_prefix(ALLOC_TOTAL))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse().ok())
}

/// Compares every scene's exact allocation count in `report` with the ceiling recorded in `ceiling` (its
/// [`ALLOC_TOTAL`] lines, rules R7); returns the failures (none: every scene at or below its ceiling) and, apart, the
/// scenes now below their ceiling (the ceiling can be lowered). A scene without a count (a build without the
/// `bench-alloc` feature, a failed scene) is a failure; so is a ceiling file without a scene.
pub fn compare_alloc_ceiling(report: &str, ceiling: &str) -> (Vec<String>, Vec<String>) {
    let want = sections(ceiling);
    let got = sections(report);
    if want.is_empty() {
        return (vec!["the ceiling file holds no scene".into()], Vec::new());
    }
    let (mut over, mut under) = (Vec::new(), Vec::new());
    for (title, lines) in &want {
        let Some(max) = alloc_total(lines) else {
            over.push(format!(
                "scene {title}: the ceiling file has no {ALLOC_TOTAL} line"
            ));
            continue;
        };
        let now = got
            .iter()
            .find(|(t, _)| t == title)
            .and_then(|(_, l)| alloc_total(l));
        match now {
            None => over.push(format!(
                "scene {title}: no allocation count (a build without the bench-alloc feature, or the scene failed)"
            )),
            Some(n) if n > max => over.push(format!(
                "scene {title}: {n} allocations over the measured frames, the ceiling is {max}"
            )),
            Some(n) if n < max => under.push(format!(
                "scene {title}: {n} allocations, below the ceiling {max}"
            )),
            Some(_) => {}
        }
    }
    (over, under)
}

/// Compares the gated lines ([`GATED`]) of every scene of `baseline` with `report`; returns the differences (none:
/// equal). A baseline without a scene is a difference.
pub fn compare_baseline(report: &str, baseline: &str) -> Vec<String> {
    let want = sections(baseline);
    let got = sections(report);
    if want.is_empty() {
        return vec!["the baseline holds no scene".into()];
    }
    let gated = |lines: &[String], key: &str| lines.iter().find(|l| l.starts_with(key)).cloned();
    let mut diffs = Vec::new();
    for (title, lines) in &want {
        let Some((_, have)) = got.iter().find(|(t, _)| t == title) else {
            diffs.push(format!("scene {title}: not in the report"));
            continue;
        };
        for key in GATED {
            let (w, h) = (gated(lines, key), gated(have, key));
            if w != h {
                diffs.push(format!(
                    "scene {title}: {key}\n    baseline {}\n    now      {}",
                    w.as_deref().unwrap_or("(none)"),
                    h.as_deref().unwrap_or("(none)")
                ));
            }
        }
    }
    diffs
}

// ---------------------------------------------------------------------------------------------------------------
// The allocation counter (`bench-alloc`).

/// A counting wrapper around the system allocator: allocations (a `realloc` counts as one) and bytes asked for.
/// The `bench-alloc` feature makes one the global allocator ([`alloc_totals`]); developer builds only, never packaged.
pub struct CountingAlloc {
    allocs: std::sync::atomic::AtomicU64,
    bytes: std::sync::atomic::AtomicU64,
}

impl CountingAlloc {
    pub const fn new() -> CountingAlloc {
        CountingAlloc {
            allocs: std::sync::atomic::AtomicU64::new(0),
            bytes: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Allocations and bytes so far.
    pub fn totals(&self) -> (u64, u64) {
        use std::sync::atomic::Ordering::Relaxed;
        (self.allocs.load(Relaxed), self.bytes.load(Relaxed))
    }

    fn note(&self, size: usize) {
        use std::sync::atomic::Ordering::Relaxed;
        self.allocs.fetch_add(1, Relaxed);
        self.bytes.fetch_add(size as u64, Relaxed);
    }
}

impl Default for CountingAlloc {
    fn default() -> CountingAlloc {
        CountingAlloc::new()
    }
}

// SAFETY: every call is passed on unchanged to the system allocator; only counters are added.
unsafe impl std::alloc::GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        self.note(layout.size());
        // SAFETY: the caller's contract is passed on.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        self.note(layout.size());
        // SAFETY: the caller's contract is passed on.
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        // SAFETY: the caller's contract is passed on.
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
        self.note(new_size);
        // SAFETY: the caller's contract is passed on.
        unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
    }
}

#[cfg(feature = "bench-alloc")]
#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc::new();

/// Allocations and bytes of the process so far; `None` without the `bench-alloc` feature.
pub fn alloc_totals() -> Option<(u64, u64)> {
    #[cfg(feature = "bench-alloc")]
    {
        Some(GLOBAL.totals())
    }
    #[cfg(not(feature = "bench-alloc"))]
    {
        None
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Facts the run notes for the report.

thread_local! {
    static FACTS: RefCell<BTreeMap<&'static str, String>> = const { RefCell::new(BTreeMap::new()) };
}

/// Notes a fact for the report (the adapter, the samples in effect, the DLSS mode drawn); nothing outside bench mode.
pub fn note(key: &'static str, value: impl FnOnce() -> String) {
    if perf::enabled() {
        FACTS.with(|f| f.borrow_mut().insert(key, value()));
    }
}

fn fact(key: &str) -> Option<String> {
    FACTS.with(|f| f.borrow().get(key).cloned())
}

// ---------------------------------------------------------------------------------------------------------------
// The command.

/// The game folder: `--game`, else the executable's folder (as `vtm play`).
fn game_folder(a: &BenchArgs) -> Result<PathBuf, String> {
    match &a.game {
        Some(g) => crate::play::check_install(g),
        None => crate::play::game_folder(crate::play::exe_folder().as_deref())
            .map_err(|e| format!("{e}\n(or name the install with --game DIR)")),
    }
}

/// The settings files of `source`: the folder whose `masquerade.ini` (and `vtmreg.ini`) the run copies, or `None`
/// for the shipped values.
fn settings_folder(source: &ConfigSource) -> Option<PathBuf> {
    match source {
        ConfigSource::User => crate::paths::config_dir(),
        ConfigSource::Shipped => None,
        ConfigSource::Dir(d) => Some(d.clone()),
    }
}

/// The scenario of a bench scene: the level start of the `lv_*` scenarios with the bench's settle and length.
fn scenario(s: &BenchScene, a: &BenchArgs, res: (u32, u32)) -> Result<Scenario, String> {
    let text = format!(
        r#"{{
  "format": "vtm-scenario",
  "format_version": 1,
  "name": "bench_{id}",
  "summary": "vtm bench scene {id}",
  "setup": {{
    "start": {{"mode": "level", "level": "{level}", "scene": "{scene}"}},
    "videos": false,
    "extra_args": [],
    "display": {{"width": {w}, "height": {h}, "windowed": true}},
    "save_dir": "empty",
    "menu_ready_delay_frames": 5,
    "level_settle_frames": {settle}
  }},
  "test_mode": {{
    "clock": {{"pinned": true, "step_ms": 33, "ms_base": 1000000, "local_time": "2000-06-30T12:00:00", "weekday": "Friday"}},
    "java_clock": "pinned",
    "rand_seed": 1,
    "keep_active": true,
    "real_input": false
  }},
  "checkpoints": {{"every_frames": 0}},
  "end": {{"after_level_frames": {end}, "wall_timeout_ms": 3600000}},
  "outcome_intervals": [{{"from": 1}}],
  "steps": []
}}"#,
        id = s.id,
        level = s.level,
        scene = s.scene,
        w = res.0,
        h = res.1,
        settle = a.settle,
        end = a.frames + 10,
    );
    Scenario::parse(&text).map_err(|e| format!("bench scenario: {e}"))
}

/// Runs one scene in this process (the child): returns its section.
fn run_scene(a: &BenchArgs, s: &BenchScene) -> Result<SceneReport, String> {
    let game = game_folder(a)?;
    let store = ConfigStore::create().map_err(|e| format!("configuration store: {e}"))?;
    // The settings are copied into the run's own store: the bench never writes the user's files.
    let source = settings_folder(&a.config);
    let mut settings_file = "shipped values".to_string();
    if let Some(dir) = &source {
        let ini = dir.join("masquerade.ini");
        if ini.is_file() {
            std::fs::copy(&ini, store.dir().join("masquerade.ini"))
                .map_err(|e| format!("{}: {e}", ini.display()))?;
            let reg = dir.join("vtmreg.ini");
            if reg.is_file() {
                std::fs::copy(&reg, store.dir().join("vtmreg.ini"))
                    .map_err(|e| format!("{}: {e}", reg.display()))?;
            }
            settings_file = ini.display().to_string();
        } else {
            log::warn!(
                "{}: no masquerade.ini; the shipped values are used",
                dir.display()
            );
        }
    }
    let command_line = if a.window {
        "-nocutscenes -window"
    } else {
        "-nocutscenes"
    };
    let mut cfg = store.startup(command_line);
    if let Some(n) = a.aa {
        cfg.render.anti_alias = n;
    }
    if let Some(on) = a.hd {
        cfg.render.quality.disable_hd = !on;
    }
    let res = crate::play::window_size(a.res, &cfg);
    let options = run_options(&cfg, res);
    let sc = scenario(s, a, res)?;
    let hd = match a.hd {
        Some(false) => None,
        _ => crate::hd::startup_folder(&game),
    };
    if a.hd == Some(true) && hd.is_none() {
        return Err(format!(
            "--hd 1: no HD images in {}",
            game.join("HD").display()
        ));
    }
    let hd_on = hd.is_some() && !cfg.render.quality.disable_hd;
    let setup = HookSetup {
        vsync: false,
        hd_textures: hd,
        // DLSS where it is available, as in play; `--dlss` sets the step.
        dlss: DlssSetup {
            try_ngx: true,
            step: a.dlss,
        },
        // Ray tracing only with `--rt` above 0 (on the fast path, the only one it acts on).
        rt: crate::run::RtSetup {
            try_rt: a.rt.is_some_and(|n| n > 0),
            step: a.rt,
            debug: None,
        },
        config_dir: None,
        fast_path: a.fast_path,
        ..HookSetup::test(&sc)
    };
    let dlss_step = a.dlss.unwrap_or(cfg.render.dlss);
    let picture_frames = cfg.render.anti_alias == 0 && dlss_step == 0 && a.rt.unwrap_or(0) == 0;
    // `--pictures` writes the picture frames' PNGs with anti-aliasing or DLSS on too (to compare the two paths with the
    // shot rule, `fast path` §8); the report's picture checksums stay those of the frames without them.
    let capture = picture_frames || a.pictures.is_some();

    perf::set_enabled(true);
    let hooks = build_hooks(setup, &game, &cfg, &options, !a.window)?;
    let mut engine = test_engine(&sc, options, hooks)?;
    let mut driver = ScenarioDriver::new(sc, false, res);
    driver.wall_timeout = false;

    let n = a.frames;
    let mut level_at: Option<u64> = None;
    let mut samples = Samples::default();
    let mut stream = None;
    let mut pictures = Vec::new();
    loop {
        if driver.tick_point(&mut engine) == Flow::Stop {
            return Err(format!(
                "the run ended at t = {} before the measured frames ({:?})",
                engine.core.t,
                driver.status()
            ));
        }
        if level_at.is_none() && driver.level_loaded_count() > 0 {
            level_at = Some(engine.core.t);
        }
        let k = level_at.map(|l| engine.core.t - l);
        match k {
            Some(k) if k == 0 || k == n + 1 => {
                engine.core.want_capture = capture;
                if !engine.frame() {
                    return Err("the window was closed".into());
                }
                if let Some(cap) = engine.core.take_capture() {
                    pictures.push(sha256_hex(&cap.rgb));
                    if let Some(dir) = &a.pictures {
                        let file = dir.join(format!("{}_{}.png", s.id, pictures.len()));
                        let png = encode_png_rgb(cap.width, cap.height, &cap.rgb)
                            .map_err(|e| e.to_string())?;
                        std::fs::create_dir_all(dir)
                            .and_then(|()| std::fs::write(&file, png))
                            .map_err(|e| format!("{}: {e}", file.display()))?;
                    }
                }
                engine.core.want_capture = false;
                if k == n + 1 {
                    break;
                }
            }
            Some(k) => {
                if k == 1 {
                    perf::stream_begin();
                }
                let _ = perf::take_frame();
                let before = alloc_totals();
                let start = Instant::now();
                let ran = engine.frame();
                let wall = start.elapsed();
                let after = alloc_totals();
                let f = perf::take_frame();
                if !ran {
                    return Err("the window was closed".into());
                }
                let allocs = before
                    .zip(after)
                    .map(|((a0, b0), (a1, b1))| (a1 - a0, b1 - b0));
                samples.add(wall, &f, allocs);
                if k == n {
                    stream = perf::stream_end();
                }
            }
            None => {
                if !engine.frame() {
                    return Err("the window was closed".into());
                }
            }
        }
        driver.after_frame(&mut engine);
    }
    engine.shutdown();
    drop(engine);
    perf::set_enabled(false);
    drop(store);

    let mut r = SceneReport::of(&samples);
    r.title = s.title();
    r.device = fact("device").unwrap_or_else(|| "none".into());
    let v = &cfg.render.values;
    r.settings = format!(
        "{}x{}, detail {}, shadows {}, lights {}, anti-aliasing {} ({} samples), DLSS {}, HD textures {}, {}",
        res.0,
        res.1,
        cfg.render.cur_detail_level,
        v.max_thing_shadows,
        v.max_thing_lights,
        render::device::AntiAlias::new(cfg.render.anti_alias).label(),
        fact("samples").unwrap_or_else(|| "1".into()),
        fact("dlss").unwrap_or_else(|| "off".into()),
        if hd_on { "on" } else { "off" },
        if a.window {
            "window, vsync off"
        } else {
            "offscreen"
        },
    );
    // The fast path: named only when it is on, so the exact path's line (gated) is as before.
    if a.fast_path {
        r.settings.push_str(", fast path");
    }
    log::info!("bench {}: settings from {settings_file}", s.id);
    r.stream = stream.map(|h| perf::hex(&h)).unwrap_or_default();
    r.pictures = picture_frames.then_some(pictures);
    Ok(r)
}

/// The report's head: the build, the settings source and what was measured.
fn report_head(a: &BenchArgs) -> String {
    let settings = match settings_folder(&a.config) {
        Some(d) if d.join("masquerade.ini").is_file() => {
            d.join("masquerade.ini").display().to_string()
        }
        _ => "shipped values".into(),
    };
    let mut overrides = Vec::new();
    if let Some(n) = a.aa {
        overrides.push(format!("--aa {n}"));
    }
    if let Some(n) = a.dlss {
        overrides.push(format!("--dlss {n}"));
    }
    if let Some(n) = a.rt {
        overrides.push(format!("--rt {n}"));
    }
    if let Some(h) = a.hd {
        overrides.push(format!("--hd {}", u8::from(h)));
    }
    if let Some((w, h)) = a.res {
        overrides.push(format!("--res {w}x{h}"));
    }
    if a.fast_path {
        overrides.push("--path fast".into());
    }
    format!(
        "vtm bench {} ({} {}, {} build, allocation counter {})\nsettings file: {settings}{}\nmeasured: {} frames per scene after a settle of {} frames, {}\n",
        vtm_platform::release::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        if alloc_totals().is_some() {
            "on"
        } else {
            "off"
        },
        if overrides.is_empty() {
            String::new()
        } else {
            format!(" (overrides: {})", overrides.join(" "))
        },
        a.frames,
        a.settle,
        if a.window {
            "in a window without vsync"
        } else {
            "offscreen"
        },
    )
}

/// `vtm bench`. Returns the process exit status: 0 when every scene ran (and the baseline, when given, is equal), 1
/// otherwise.
pub fn bench_command(a: &BenchArgs) -> i32 {
    if a.help {
        println!("{USAGE}");
        return 0;
    }
    if let Some(id) = &a.child {
        let s = SCENES.iter().find(|s| s.id == id).expect("checked");
        return match run_scene(a, s) {
            Ok(r) => {
                let text = r.text();
                match &a.section {
                    Some(p) => match std::fs::write(p, text) {
                        Ok(()) => 0,
                        Err(e) => {
                            eprintln!("vtm: {}: {e}", p.display());
                            1
                        }
                    },
                    None => {
                        print!("{text}");
                        0
                    }
                }
            }
            Err(e) => {
                eprintln!("vtm bench {id}: {e}");
                1
            }
        };
    }
    if let Err(e) = game_folder(a) {
        eprintln!("vtm: {e}");
        return 1;
    }
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("vtm: the vtm executable cannot be found: {e}");
            return 1;
        }
    };
    let ids: Vec<&str> = if a.scenes.is_empty() {
        SCENES.iter().map(|s| s.id).collect()
    } else {
        a.scenes.iter().map(String::as_str).collect()
    };
    let mut report = report_head(a);
    let mut status = 0;
    for id in ids {
        let section =
            std::env::temp_dir().join(format!("vtm-bench-{}-{id}.txt", std::process::id()));
        let _ = std::fs::remove_file(&section);
        eprintln!("vtm bench: scene {id} ...");
        let ran = std::process::Command::new(&exe)
            .args(child_args(a, id, &section))
            .status();
        report.push('\n');
        match (ran, std::fs::read_to_string(&section)) {
            (Ok(st), Ok(text)) if st.success() => report += &text,
            (ran, _) => {
                let title = SCENES
                    .iter()
                    .find(|s| s.id == id)
                    .map(BenchScene::title)
                    .unwrap_or_default();
                let why = match ran {
                    Ok(st) => format!("the scene's process ended with {st}"),
                    Err(e) => format!("the scene's process could not start: {e}"),
                };
                report += &format!("scene {title}\n  failed: {why}\n");
                status = 1;
            }
        }
        let _ = std::fs::remove_file(&section);
    }
    let out = a.out.clone().unwrap_or_else(|| {
        crate::play::exe_folder()
            .unwrap_or_default()
            .join("bench.txt")
    });
    print!("{report}");
    match std::fs::write(&out, &report) {
        Ok(()) => eprintln!("vtm bench: report written to {}", out.display()),
        Err(e) => {
            eprintln!("vtm: {}: {e}", out.display());
            status = 1;
        }
    }
    if let Some(b) = &a.baseline {
        match std::fs::read_to_string(b) {
            Ok(base) => {
                let diffs = compare_baseline(&report, &base);
                if diffs.is_empty() {
                    eprintln!(
                        "vtm bench: counters and stream checksum equal to {}",
                        b.display()
                    );
                } else {
                    eprintln!("vtm bench: differences from the baseline {}:", b.display());
                    for d in diffs {
                        eprintln!("  {d}");
                    }
                    status = 1;
                }
            }
            Err(e) => {
                eprintln!("vtm: baseline {}: {e}", b.display());
                status = 1;
            }
        }
    }
    if let Some(c) = &a.alloc_ceiling {
        match std::fs::read_to_string(c) {
            Ok(ceiling) => {
                let (over, under) = compare_alloc_ceiling(&report, &ceiling);
                for u in &under {
                    eprintln!("vtm bench: {u} (the ceiling can be lowered)");
                }
                if over.is_empty() {
                    eprintln!(
                        "vtm bench: allocations within the ceilings of {}",
                        c.display()
                    );
                } else {
                    eprintln!(
                        "vtm bench: allocations above the ceilings of {}:",
                        c.display()
                    );
                    for d in over {
                        eprintln!("  {d}");
                    }
                    status = 1;
                }
            }
            Err(e) => {
                eprintln!("vtm: allocation ceiling {}: {e}", c.display());
                status = 1;
            }
        }
    }
    status
}
