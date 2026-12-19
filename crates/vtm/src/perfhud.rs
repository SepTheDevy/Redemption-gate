//! The performance overlay of F12 (engine extension, `perf hud` rev 4; the original has none): five
//! lines at the top-left of the game picture, refreshed every 500 ms: the presented frames per second with the mean
//! frame time, that frame time split into the main thread's own work and its wait on the display, the busy percentage
//! of the GPU the game renders on with the engine's own GPU time per frame, its device memory with the game's own
//! share, and the CPU work of the frame by step. A sixth line shows GPU stage
//! timings when ray tracing is on.
//!
//! The steps are timed by the bench's timers (`render::perf`, turned on alone while the overlay is on, and summed and
//! averaged by the bench's own [`render::perf::StepSums`]); the GPU time comes from the device's timestamp queries,
//! read back frames later without waiting ([`render::device::RenderDevice::gpu_times`]).
//!
//! Only `vtm play` has the overlay ([`PerfHud`] on the presenter, the overlay key on the input); it is off at every
//! start (`--perf-hud` starts it on) and its state is written nowhere. It is drawn by the window's output pass
//! only ([`render::device::OutputOverlay`]), never into the back buffer, so shots, golden captures and checkpoints do
//! not contain it.
//!
//! The GPU figures come from NVML for NVIDIA adapters (loaded at run time with `libloading`, §4) and from the DRM
//! card's sysfs files for the others on Linux; elsewhere they read `n/a`. The queries run on a worker thread of the
//! overlay, one per refresh, so a slow driver call never holds a frame; the thread, and with it the library, ends
//! when the overlay is turned off.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Instant;

use render::device::{GpuTimes, OutputOverlay, TexelFormat};
use render::perf::{CPU_SPLIT, FrameNumbers, StepSums};
use render::r2d::image::{UiImage, UiMode};
use render::r2d::text::{ColourTables, draw_text};
use vtm_formats::nfd::Font;

/// The refresh period of the lines and of the GPU queries.
pub const REFRESH_MS: f64 = 500.0;
/// The font of the lines: one the presenter already loads for the game's screen messages.
pub const HUD_FONT: &[u8] = b"defaultFont15";
/// The font used when [`HUD_FONT`] is missing.
pub const HUD_FONT_FALLBACK: &[u8] = b"defaultFont";
/// The distance of the box from the picture's top-left corner, in window pixels.
pub const MARGIN: u32 = 8;
/// The box's padding around the lines, in font pixels.
const PAD: i32 = 4;
/// The text colour (the game's default text colour, `2d` §7.3) and the box's opacity.
const TEXT: [u8; 3] = [240, 240, 240];
const BOX_ALPHA: u32 = 176;
/// The PCI vendor id of NVIDIA.
const NVIDIA: u32 = 0x10de;
/// What a value not yet measured reads (before the first refresh, Q641).
const PENDING: &str = "--";

// ---- the frames-per-second window

/// The engine's own GPU time per frame over a window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum GpuTime {
    /// Timed, but no frame's timestamps came back in the window (`--`, Q1784).
    #[default]
    Pending,
    /// The device cannot time its work (no timestamp queries): `n/a`.
    Unavailable,
    /// The mean GPU time of the frames whose timestamps came back in the window, ms.
    Ms(f64),
}

/// The frame figures of one 500 ms window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fps {
    /// Presented frames per second over the window.
    pub per_second: f64,
    /// The mean frame time of the window in ms.
    pub frame_ms: f64,
    /// The mean time per frame the main thread was blocked on the display (getting the next surface texture and the
    /// present call), in ms; never more than `frame_ms`.
    pub wait_ms: f64,
    /// The mean time per frame of each step of [`CPU_SPLIT`], ms (rev 4, fifth line).
    pub split_ms: [f64; CPU_SPLIT.len()],
    /// The engine's own GPU time per frame (rev 4).
    pub gpu: GpuTime,
    #[cfg(feature = "raytracing")]
    pub rt_ms: Option<[f64; 5]>,
}

impl Fps {
    /// The rest of the frame: the frame time minus the wait.
    pub fn cpu_ms(&self) -> f64 {
        self.frame_ms - self.wait_ms
    }
}

/// Counts presented frames in windows of [`REFRESH_MS`]: the window starts at its first frame and ends with the
/// first frame at least 500 ms later, which starts the next window. The display waits and step times of the frames
/// ending in the window are summed with them, and the GPU times that came back during the window.
#[derive(Clone, Debug, Default)]
pub struct FpsWindow {
    start_ms: Option<f64>,
    frames: u32,
    wait_ms: f64,
    steps: StepSums,
    gpu: GpuTimes,
    /// A frame of the window had no GPU time to give (`n/a`).
    gpu_unavailable: bool,
}

impl FpsWindow {
    /// A frame presented at `now_ms` whose interval since the previous frame held `wait_ms` of display wait (no step
    /// times, GPU timed with nothing back); the figures of the window that ends with it, if one does.
    pub fn frame(&mut self, now_ms: f64, wait_ms: f64) -> Option<Fps> {
        self.frame_with(
            now_ms,
            wait_ms,
            &FrameNumbers::default(),
            Some(GpuTimes::default()),
        )
    }

    /// A frame presented at `now_ms` whose interval since the previous frame held `wait_ms` of display wait and the
    /// step times `steps`, with the GPU times that came back since the previous frame (`None`: the device cannot
    /// time); the figures of the window that ends with it, if one does. The first frame only starts the window.
    pub fn frame_with(
        &mut self,
        now_ms: f64,
        wait_ms: f64,
        steps: &FrameNumbers,
        gpu: Option<GpuTimes>,
    ) -> Option<Fps> {
        let Some(start) = self.start_ms else {
            self.start_ms = Some(now_ms);
            return None;
        };
        self.frames += 1;
        self.wait_ms += wait_ms.max(0.0);
        self.steps.add(steps);
        match gpu {
            Some(g) => self.gpu.add(&g),
            None => self.gpu_unavailable = true,
        }
        let elapsed = now_ms - start;
        if elapsed < REFRESH_MS {
            return None;
        }
        let n = f64::from(self.frames);
        let frame_ms = elapsed / n;
        let wait = (self.wait_ms / n).min(frame_ms);
        let split_ms = CPU_SPLIT.map(|s| self.steps.mean_ms(s));
        let gpu = if self.gpu_unavailable {
            GpuTime::Unavailable
        } else if self.gpu.frames > 0 {
            GpuTime::Ms(self.gpu.busy_ms / f64::from(self.gpu.frames))
        } else {
            GpuTime::Pending
        };
        if let GpuTime::Ms(ms) = gpu {
            log::trace!(
                "performance overlay: GPU {ms:.2} ms per frame over {} frames (whole span {:.2} ms)",
                self.gpu.frames,
                self.gpu.span_ms / f64::from(self.gpu.frames)
            );
        }
        #[cfg(feature = "raytracing")]
        let rt_ms = self.gpu.rt.means();
        *self = FpsWindow {
            start_ms: Some(now_ms),
            ..FpsWindow::default()
        };
        Some(Fps {
            per_second: n * 1000.0 / elapsed,
            frame_ms,
            wait_ms: wait,
            split_ms,
            gpu,
            #[cfg(feature = "raytracing")]
            rt_ms,
        })
    }
}

// ---- the lines

/// Device memory of the GPU in bytes, whole-device, with the game process's own share where the source tells it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vram {
    pub used: u64,
    pub total: u64,
    pub game: Option<u64>,
}

/// One answer of a GPU source: `None` for a value the platform cannot give.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GpuSample {
    pub busy: Option<u32>,
    pub vram: Option<Vram>,
}

/// Bytes per GB and per MB on the VRAM line: binary units, as the drivers count device memory.
const GB: f64 = (1u64 << 30) as f64;
const MB: f64 = (1u64 << 20) as f64;

/// The number of always-present lines.
pub const LINES: usize = 5;

#[cfg(feature = "raytracing")]
fn rt_line(fps: Option<Fps>) -> String {
    if matches!(fps.map(|f| f.gpu), Some(GpuTime::Unavailable)) {
        return "RT n/a".to_string();
    }
    let Some(stages) = fps.and_then(|f| f.rt_ms) else {
        return format!("RT {PENDING}");
    };
    let total = stages.iter().sum::<f64>();
    let [build, trace, temporal, spatial, composite] = stages;
    format!(
        "RT {total:.2} ms  AS {build:.2} trace {trace:.2} temporal {temporal:.2} spatial {spatial:.2} blend {composite:.2}"
    )
}

/// The lines: `fps` `None` before the first window ended, `gpu` `None` before the first answer (both shown
/// as `--`, Q641; the CPU / wait line as `CPU --, wait --`, Q651; the GPU time's bracket and each step of the fifth
/// line as `--`, Q1784).
pub fn lines(fps: Option<Fps>, gpu: Option<&GpuSample>) -> [String; LINES] {
    let (split, fps_line) = match fps {
        Some(f) => (
            format!("CPU {:.1} ms, wait {:.1} ms", f.cpu_ms(), f.wait_ms),
            format!("FPS {} ({:.1} ms)", f.per_second.round(), f.frame_ms),
        ),
        None => (
            format!("CPU {PENDING}, wait {PENDING}"),
            format!("FPS {PENDING}"),
        ),
    };
    let gpu_time = match fps.map(|f| f.gpu) {
        None | Some(GpuTime::Pending) => PENDING.to_string(),
        Some(GpuTime::Unavailable) => "n/a".to_string(),
        Some(GpuTime::Ms(ms)) => format!("{ms:.1} ms"),
    };
    let steps: Vec<String> = CPU_SPLIT
        .iter()
        .enumerate()
        .map(|(i, s)| match fps {
            Some(f) => format!("{} {:.1}", s.short_name(), f.split_ms[i]),
            None => format!("{} {PENDING}", s.short_name()),
        })
        .collect();
    let (busy, vram) = match gpu {
        None => (format!("GPU {PENDING}"), format!("VRAM {PENDING}")),
        Some(g) => (
            match g.busy {
                Some(p) => format!("GPU {p}%"),
                None => "GPU n/a".to_string(),
            },
            match g.vram {
                Some(v) => {
                    let mut s = format!(
                        "VRAM {:.1} / {:.1} GB",
                        v.used as f64 / GB,
                        v.total as f64 / GB
                    );
                    if let Some(game) = v.game {
                        s.push_str(&format!(" (game {} MB)", (game as f64 / MB).round()));
                    }
                    s
                }
                None => "VRAM n/a".to_string(),
            },
        ),
    };
    [
        fps_line,
        split,
        format!("{busy} ({gpu_time})"),
        vram,
        steps.join(" "),
    ]
}

// ---- the picture of the lines

/// The scale of the lines in a window `surface_height` pixels high: one font pixel per window pixel up to 1079 rows,
/// then one more per 720 rows (2 at 1440, 3 at 2160; Q642).
pub fn scale_for(surface_height: u32) -> u32 {
    ((surface_height + 360) / 720).max(1)
}

/// The box with the lines: premultiplied `R, G, B, A` rows top first, each font pixel `scale × scale` window pixels.
/// Returns (width, height, bytes).
pub fn picture(font: &Font, lines: &[String], scale: u32) -> (u32, u32, Vec<u8>) {
    // The rows the glyphs of the lines cover around the base line (y up), and the line pitch.
    let (mut top, mut bottom) = (0i32, 0i32);
    for l in lines {
        for &c in l.as_bytes() {
            let g = font.glyph(c);
            if font.draws(c) && g.height > 0 {
                top = top.max(g.y_offset + g.height);
                bottom = bottom.min(g.y_offset);
            }
        }
    }
    let pitch = font.line_height().max(top - bottom).max(1);
    let width = lines
        .iter()
        .map(|l| font.text_width(l.as_bytes()) as i32)
        .max()
        .unwrap_or(0)
        .max(0)
        + 2 * PAD;
    let height = lines.len() as i32 * pitch + 2 * PAD;
    let (w, h) = (width as u32, height as u32);
    // The coverage of the text, drawn in white into a 32-bit image (y up).
    let mut img = UiImage::new(TexelFormat::A8R8G8B8, w, h);
    let mut tables = ColourTables::new(UiMode::Bits32);
    for (i, l) in lines.iter().enumerate() {
        let base = height - PAD - i as i32 * pitch - top;
        draw_text(
            &mut img,
            font,
            l.as_bytes(),
            (PAD, base),
            [255, 255, 255],
            &mut tables,
        );
    }
    let (sw, sh) = (w * scale, h * scale);
    let mut out = vec![0u8; (sw as usize) * (sh as usize) * 4];
    for y in 0..sh {
        // Output rows are top first; image rows count from the bottom.
        let iy = (h - 1 - y / scale) as i32;
        for x in 0..sw {
            let word = img.get((x / scale) as i32, iy).unwrap_or(0);
            // A written pixel has alpha 255 and the scaled coverage in each channel.
            let cov = if word >> 24 != 0 { word & 0xff } else { 0 };
            let a = BOX_ALPHA + (255 - BOX_ALPHA) * cov / 255;
            let k = ((y * sw + x) * 4) as usize;
            for (c, &t) in TEXT.iter().enumerate() {
                out[k + c] = (u32::from(t) * cov / 255) as u8;
            }
            out[k + 3] = a as u8;
        }
    }
    (sw, sh, out)
}

// ---- the GPU the game renders on

/// The adapter wgpu chose: PCI vendor and device ids and, where wgpu reports it, the PCI bus id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuId {
    pub vendor: u32,
    pub device: u32,
    pub pci_bus_id: Option<String>,
}

/// A PCI address (domain, bus, device, function) from `domain:bus:device.function` or `bus:device.function` in
/// hexadecimal, as wgpu, NVML and sysfs write it (domains of 4 or 8 digits).
pub fn parse_pci_address(s: &str) -> Option<(u32, u32, u32, u32)> {
    let s = s.trim().trim_end_matches('\0');
    let (head, func) = s.rsplit_once('.')?;
    let parts: Vec<&str> = head.split(':').collect();
    let hex = |p: &str| u32::from_str_radix(p, 16).ok();
    let (domain, bus, dev) = match parts.as_slice() {
        [d, b, v] => (hex(d)?, hex(b)?, hex(v)?),
        [b, v] => (0, hex(b)?, hex(v)?),
        _ => return None,
    };
    Some((domain, bus, dev, hex(func)?))
}

/// What a source can give.
pub trait GpuSource {
    fn sample(&mut self) -> GpuSample;
}

/// A source that gives nothing (macOS, unknown drivers, a library that did not load).
pub struct NoSource;

impl GpuSource for NoSource {
    fn sample(&mut self) -> GpuSample {
        GpuSample::default()
    }
}

/// Makes the source of a session; runs on the worker thread.
pub type SourceOpener = Arc<dyn Fn() -> Box<dyn GpuSource> + Send + Sync>;

/// The source of the GPU `id` on this platform: NVML for NVIDIA on Linux and Windows, the DRM sysfs files for the
/// others on Linux, none elsewhere. A source that cannot start logs one line and gives `n/a`.
pub fn opener(id: GpuId) -> SourceOpener {
    Arc::new(move || -> Box<dyn GpuSource> {
        if id.vendor == NVIDIA && (cfg!(target_os = "linux") || cfg!(windows)) {
            return match nvml::Nvml::open(&id) {
                Ok(n) => Box::new(n),
                Err(e) => {
                    log::warn!("performance overlay: NVML: {e}; GPU figures n/a");
                    Box::new(NoSource)
                }
            };
        }
        if cfg!(target_os = "linux") {
            return match SysfsSource::find(Path::new(DRM_ROOT), &id) {
                Some(s) => Box::new(s),
                None => {
                    log::warn!(
                        "performance overlay: no DRM card for GPU {:04x}:{:04x}; GPU figures n/a",
                        id.vendor,
                        id.device
                    );
                    Box::new(NoSource)
                }
            };
        }
        Box::new(NoSource)
    })
}

// ---- Linux DRM sysfs

/// Where the DRM cards are.
pub const DRM_ROOT: &str = "/sys/class/drm";

/// A number in a sysfs file: decimal, or hexadecimal with `0x`.
fn sysfs_number(path: &Path) -> Option<u64> {
    let s = std::fs::read_to_string(path).ok()?;
    let s = s.trim();
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => u64::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

/// A DRM card's `device` directory: `device/gpu_busy_percent`, `device/mem_info_vram_used`,
/// `device/mem_info_vram_total`. A file that cannot be read gives `n/a`, one log line, and is not read again in
/// this session.
pub struct SysfsSource {
    device: PathBuf,
    busy_failed: bool,
    vram_failed: bool,
}

impl SysfsSource {
    /// The card under `root` (`card<N>` entries) whose PCI address (the name of its `device` link's target) matches
    /// the adapter's bus id, or, without one, whose `device/vendor` and `device/device` ids match.
    pub fn find(root: &Path, id: &GpuId) -> Option<SysfsSource> {
        let want = id.pci_bus_id.as_deref().and_then(parse_pci_address);
        let mut cards: Vec<PathBuf> = std::fs::read_dir(root)
            .ok()?
            .filter_map(Result::ok)
            .filter(|e| {
                let n = e.file_name();
                let n = n.to_string_lossy();
                n.strip_prefix("card")
                    .is_some_and(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()))
            })
            .map(|e| e.path())
            .collect();
        cards.sort();
        cards.into_iter().find_map(|card| {
            let device = card.join("device");
            let matches = match want {
                Some(addr) => {
                    std::fs::canonicalize(&device)
                        .ok()
                        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                        .and_then(|n| parse_pci_address(&n))
                        == Some(addr)
                }
                None => {
                    sysfs_number(&device.join("vendor")) == Some(u64::from(id.vendor))
                        && sysfs_number(&device.join("device")) == Some(u64::from(id.device))
                }
            };
            matches.then_some(SysfsSource {
                device,
                busy_failed: false,
                vram_failed: false,
            })
        })
    }

    pub fn device_dir(&self) -> &Path {
        &self.device
    }
}

impl GpuSource for SysfsSource {
    fn sample(&mut self) -> GpuSample {
        let mut s = GpuSample::default();
        if !self.busy_failed {
            match sysfs_number(&self.device.join("gpu_busy_percent")) {
                Some(p) => s.busy = Some(p.min(100) as u32),
                None => {
                    self.busy_failed = true;
                    log::warn!(
                        "performance overlay: {} has no readable gpu_busy_percent; GPU n/a",
                        self.device.display()
                    );
                }
            }
        }
        if !self.vram_failed {
            let used = sysfs_number(&self.device.join("mem_info_vram_used"));
            let total = sysfs_number(&self.device.join("mem_info_vram_total"));
            match (used, total) {
                (Some(used), Some(total)) => {
                    s.vram = Some(Vram {
                        used,
                        total,
                        game: None,
                    })
                }
                _ => {
                    self.vram_failed = true;
                    log::warn!(
                        "performance overlay: {} has no readable mem_info_vram_used / _total; VRAM n/a",
                        self.device.display()
                    );
                }
            }
        }
        s
    }
}

// ---- NVML

mod nvml {
    //! The few NVML calls of the overlay (the public NVML API of the NVIDIA driver), loaded at run time.

    use std::ffi::{CString, c_char, c_uint, c_ulonglong, c_void};

    use libloading::Library;

    use super::{GpuId, GpuSample, GpuSource, Vram, parse_pci_address};

    type Ret = c_uint;
    type Device = *mut c_void;
    const SUCCESS: Ret = 0;
    const INSUFFICIENT_SIZE: Ret = 7;
    const NOT_SUPPORTED: Ret = 3;
    const FUNCTION_NOT_FOUND: Ret = 13;
    /// `NVML_VALUE_NOT_AVAILABLE` as an unsigned 64-bit field.
    const NOT_AVAILABLE: u64 = u64::MAX;

    #[repr(C)]
    #[derive(Default)]
    struct Utilization {
        gpu: c_uint,
        memory: c_uint,
    }

    #[repr(C)]
    #[derive(Default)]
    struct Memory {
        total: c_ulonglong,
        free: c_ulonglong,
        used: c_ulonglong,
    }

    /// `nvmlMemory_v2_t`: `used` leaves out the memory the driver reserves (as `nvidia-smi` shows it).
    #[repr(C)]
    #[derive(Default)]
    struct MemoryV2 {
        version: c_uint,
        total: c_ulonglong,
        reserved: c_ulonglong,
        free: c_ulonglong,
        used: c_ulonglong,
    }

    /// `nvmlMemory_v2`: the struct's size with format version 2 in the top byte.
    const MEMORY_V2_VERSION: c_uint = std::mem::size_of::<MemoryV2>() as c_uint | (2 << 24);

    #[repr(C)]
    struct PciInfo {
        bus_id_legacy: [c_char; 16],
        domain: c_uint,
        bus: c_uint,
        device: c_uint,
        pci_device_id: c_uint,
        pci_sub_system_id: c_uint,
        bus_id: [c_char; 32],
    }

    /// `nvmlProcessInfo_t` of the `_v2` / `_v3` calls.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct ProcessInfo {
        pid: c_uint,
        used_gpu_memory: c_ulonglong,
        gpu_instance_id: c_uint,
        compute_instance_id: c_uint,
    }

    type Processes = unsafe extern "C" fn(Device, *mut c_uint, *mut ProcessInfo) -> Ret;

    struct Fns {
        shutdown: unsafe extern "C" fn() -> Ret,
        utilization: unsafe extern "C" fn(Device, *mut Utilization) -> Ret,
        /// `nvmlDeviceGetMemoryInfo_v2`; `None` when missing or not supported (then the first version).
        memory_v2: Option<unsafe extern "C" fn(Device, *mut MemoryV2) -> Ret>,
        memory: Option<unsafe extern "C" fn(Device, *mut Memory) -> Ret>,
        processes: Option<Processes>,
    }

    /// NVML on one device. Dropping it shuts NVML down and unloads the library.
    pub struct Nvml {
        fns: Fns,
        dev: Device,
        busy_failed: bool,
        vram_failed: bool,
        game_failed: bool,
        pid: u32,
        _lib: Library,
    }

    /// The symbol `name` of `lib` as a `T` (a function pointer type).
    ///
    /// # Safety
    /// `T` must be the symbol's public prototype.
    unsafe fn sym<T: Copy>(lib: &Library, name: &str) -> Result<T, String> {
        // SAFETY: the caller gives the prototype.
        unsafe { lib.get::<T>(name) }
            .map(|s| *s)
            .map_err(|e| format!("{name}: {e}"))
    }

    fn library_name() -> &'static str {
        if cfg!(windows) {
            "nvml.dll"
        } else {
            "libnvidia-ml.so.1"
        }
    }

    impl Nvml {
        /// Loads the library, initialises NVML and finds the adapter's device: by PCI bus id when wgpu reported one,
        /// else the first device with the adapter's vendor and device ids.
        pub fn open(id: &GpuId) -> Result<Nvml, String> {
            let name = library_name();
            // SAFETY: loading the driver's NVML library runs its constructors only, which have no preconditions.
            let lib = unsafe { Library::new(name) }.map_err(|e| format!("{name}: {e}"))?;
            // SAFETY: each symbol is looked up by its public NVML name and typed with its public prototype.
            unsafe {
                let init: unsafe extern "C" fn() -> Ret = sym(&lib, "nvmlInit_v2")?;
                let shutdown: unsafe extern "C" fn() -> Ret = sym(&lib, "nvmlShutdown")?;
                let by_bus: unsafe extern "C" fn(*const c_char, *mut Device) -> Ret =
                    sym(&lib, "nvmlDeviceGetHandleByPciBusId_v2")?;
                let count: unsafe extern "C" fn(*mut c_uint) -> Ret =
                    sym(&lib, "nvmlDeviceGetCount_v2")?;
                let by_index: unsafe extern "C" fn(c_uint, *mut Device) -> Ret =
                    sym(&lib, "nvmlDeviceGetHandleByIndex_v2")?;
                let pci_info: unsafe extern "C" fn(Device, *mut PciInfo) -> Ret =
                    sym(&lib, "nvmlDeviceGetPciInfo_v3")?;
                let utilization: unsafe extern "C" fn(Device, *mut Utilization) -> Ret =
                    sym(&lib, "nvmlDeviceGetUtilizationRates")?;
                let memory_v2: Option<unsafe extern "C" fn(Device, *mut MemoryV2) -> Ret> =
                    sym(&lib, "nvmlDeviceGetMemoryInfo_v2").ok();
                let memory: Option<unsafe extern "C" fn(Device, *mut Memory) -> Ret> =
                    sym(&lib, "nvmlDeviceGetMemoryInfo").ok();
                if memory_v2.is_none() && memory.is_none() {
                    return Err("nvmlDeviceGetMemoryInfo: missing".into());
                }
                let processes: Option<Processes> =
                    sym(&lib, "nvmlDeviceGetGraphicsRunningProcesses_v3")
                        .or_else(|_| sym(&lib, "nvmlDeviceGetGraphicsRunningProcesses_v2"))
                        .ok();
                let r = init();
                if r != SUCCESS {
                    return Err(format!("nvmlInit_v2 returned {r}"));
                }
                let fns = Fns {
                    shutdown,
                    utilization,
                    memory_v2,
                    memory,
                    processes,
                };
                let mut dev: Device = std::ptr::null_mut();
                let found = match id
                    .pci_bus_id
                    .as_deref()
                    .filter(|b| parse_pci_address(b).is_some())
                {
                    Some(bus) => {
                        let c = CString::new(bus).map_err(|e| e.to_string())?;
                        by_bus(c.as_ptr(), &mut dev) == SUCCESS
                    }
                    None => {
                        let mut n: c_uint = 0;
                        let want = (id.device << 16) | (id.vendor & 0xffff);
                        count(&mut n) == SUCCESS
                            && (0..n).any(|i| {
                                let mut d: Device = std::ptr::null_mut();
                                let mut info: PciInfo = std::mem::zeroed();
                                by_index(i, &mut d) == SUCCESS
                                    && pci_info(d, &mut info) == SUCCESS
                                    && info.pci_device_id == want
                                    && {
                                        dev = d;
                                        true
                                    }
                            })
                    }
                };
                if !found || dev.is_null() {
                    (fns.shutdown)();
                    return Err(format!(
                        "no NVML device for GPU {:04x}:{:04x} {}",
                        id.vendor,
                        id.device,
                        id.pci_bus_id.as_deref().unwrap_or("")
                    ));
                }
                Ok(Nvml {
                    fns,
                    dev,
                    busy_failed: false,
                    vram_failed: false,
                    game_failed: false,
                    pid: std::process::id(),
                    _lib: lib,
                })
            }
        }

        /// The device memory (status, used, total): `nvmlDeviceGetMemoryInfo_v2`, or the first version when that is
        /// missing or answers not supported / function not found (from then on in this session).
        fn memory_info(&mut self) -> (Ret, u64, u64) {
            if let Some(f) = self.fns.memory_v2 {
                let mut m = MemoryV2 {
                    version: MEMORY_V2_VERSION,
                    ..MemoryV2::default()
                };
                // SAFETY: a valid device handle and a writable struct of the call's layout with its version set.
                let r = unsafe { f(self.dev, &mut m) };
                if r != NOT_SUPPORTED && r != FUNCTION_NOT_FOUND {
                    return (r, m.used, m.total);
                }
                self.fns.memory_v2 = None;
            }
            let Some(f) = self.fns.memory else {
                return (FUNCTION_NOT_FOUND, 0, 0);
            };
            let mut m = Memory::default();
            // SAFETY: as above.
            let r = unsafe { f(self.dev, &mut m) };
            (r, m.used, m.total)
        }

        /// The game process's used device memory from the graphics processes list.
        fn game_memory(&mut self) -> Option<u64> {
            let f = self.fns.processes?;
            let mut list = vec![ProcessInfo::default(); 64];
            for _ in 0..2 {
                let mut n = list.len() as c_uint;
                // SAFETY: `list` holds `n` writable entries of the call's struct.
                let r = unsafe { f(self.dev, &mut n, list.as_mut_ptr()) };
                match r {
                    SUCCESS => {
                        return list[..(n as usize).min(list.len())]
                            .iter()
                            .find(|p| p.pid == self.pid)
                            .map(|p| p.used_gpu_memory)
                            .filter(|&m| m != NOT_AVAILABLE);
                    }
                    INSUFFICIENT_SIZE => list.resize(n as usize + 16, ProcessInfo::default()),
                    _ => break,
                }
            }
            self.game_failed = true;
            log::warn!("performance overlay: NVML graphics processes query failed; no game share");
            None
        }
    }

    impl GpuSource for Nvml {
        fn sample(&mut self) -> GpuSample {
            let mut s = GpuSample::default();
            if !self.busy_failed {
                let mut u = Utilization::default();
                // SAFETY: a valid device handle and a writable struct of the call's layout.
                let r = unsafe { (self.fns.utilization)(self.dev, &mut u) };
                if r == SUCCESS {
                    s.busy = Some(u.gpu.min(100));
                } else {
                    self.busy_failed = true;
                    log::warn!(
                        "performance overlay: nvmlDeviceGetUtilizationRates returned {r}; GPU n/a"
                    );
                }
            }
            if !self.vram_failed {
                let (r, used, total) = self.memory_info();
                if r == SUCCESS {
                    let game = if self.game_failed {
                        None
                    } else {
                        self.game_memory()
                    };
                    s.vram = Some(Vram { used, total, game });
                } else {
                    self.vram_failed = true;
                    log::warn!("performance overlay: NVML memory query returned {r}; VRAM n/a");
                }
            }
            s
        }
    }

    impl Drop for Nvml {
        fn drop(&mut self) {
            // SAFETY: NVML was initialised by `open`; the library is still loaded (dropped after this).
            unsafe {
                (self.fns.shutdown)();
            }
        }
    }
}

// ---- the session of an overlay turned on

/// The worker thread of a session: a request per refresh, an answer per request.
struct Worker {
    ask: Sender<()>,
    answers: Receiver<GpuSample>,
}

impl Worker {
    fn spawn(open: SourceOpener) -> Option<Worker> {
        let (ask, requests) = channel::<()>();
        let (tell, answers) = channel();
        let spawned = std::thread::Builder::new()
            .name("vtm-perf-hud".into())
            .spawn(move || {
                let mut source = open();
                while requests.recv().is_ok() {
                    if tell.send(source.sample()).is_err() {
                        break;
                    }
                }
            });
        match spawned {
            Ok(_) => Some(Worker { ask, answers }),
            Err(e) => {
                log::warn!("performance overlay: no query thread ({e}); GPU figures n/a");
                None
            }
        }
    }
}

/// What a turned-on overlay keeps. While it lives the step timers run (`render::perf::set_timing`, §3 "Split").
struct Session {
    fps: FpsWindow,
    last_fps: Option<Fps>,
    worker: Option<Worker>,
    /// The latest answer; `n/a` throughout without a worker.
    sample: Option<GpuSample>,
    lines: [String; LINES],
}

impl Drop for Session {
    /// The overlay is turned off: the step timers stop.
    fn drop(&mut self) {
        render::perf::set_timing(false);
    }
}

/// The overlay of the presenter: the toggle, the session while it is on and the picture last handed to the device.
pub struct PerfHud {
    open: SourceOpener,
    session: Option<Session>,
    clock: Instant,
    /// The font of the lines, loaded by the presenter when the overlay is first turned on.
    pub font: Option<Rc<Font>>,
    /// The font was looked for (a missing one is logged once).
    pub font_tried: bool,
    /// The picture last handed to the device with its scale and lines, so an unchanged one is not sent again.
    shown: Option<(OutputOverlay, u32, Vec<String>)>,
}

/// What a presented frame hands the overlay ([`PerfHud::update`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HudFrame {
    /// The overlay's real time at the frame, ms ([`PerfHud::now_ms`]).
    pub now_ms: f64,
    /// The display wait in the interval since the previous frame, ms.
    pub wait_ms: f64,
    /// The step times of the interval (`render::perf::take_frame`).
    pub steps: FrameNumbers,
    /// The GPU times that came back in the interval; `None`: the device cannot time its work.
    pub gpu: Option<GpuTimes>,
    #[cfg(feature = "raytracing")]
    pub rt_on: bool,
}

impl HudFrame {
    /// A frame at `now_ms` with `wait_ms` of display wait, no step times, GPU timed with nothing back (tests).
    pub fn at(now_ms: f64, wait_ms: f64) -> HudFrame {
        HudFrame {
            now_ms,
            wait_ms,
            gpu: Some(GpuTimes::default()),
            ..HudFrame::default()
        }
    }
}

/// What the presenter does with the device's overlay after a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OverlayChange {
    /// Nothing changes.
    Keep,
    /// The overlay was turned off: take the image away.
    Remove,
    /// A new picture or place.
    Show(OutputOverlay),
}

impl PerfHud {
    /// An overlay for the GPU `id`, on at once with `on` (`--perf-hud`).
    pub fn new(id: GpuId, on: bool) -> PerfHud {
        PerfHud::with_source(opener(id), on)
    }

    /// An overlay whose GPU figures come from `open` (tests).
    pub fn with_source(open: SourceOpener, on: bool) -> PerfHud {
        let mut h = PerfHud {
            open,
            session: None,
            clock: Instant::now(),
            font: None,
            font_tried: false,
            shown: None,
        };
        if on {
            h.toggle();
        }
        h
    }

    pub fn is_on(&self) -> bool {
        self.session.is_some()
    }

    /// One press of F12: on turns off (the session, its thread and its library end), off turns on (a new session:
    /// a source that failed is tried again, §4).
    pub fn toggle(&mut self) {
        if self.session.take().is_some() {
            return;
        }
        render::perf::set_timing(true);
        let worker = Worker::spawn(Arc::clone(&self.open));
        // The first query at once, so the first refresh has GPU figures.
        if let Some(w) = &worker {
            let _ = w.ask.send(());
        }
        self.session = Some(Session {
            fps: FpsWindow::default(),
            last_fps: None,
            sample: if worker.is_some() {
                None
            } else {
                Some(GpuSample::default())
            },
            worker,
            lines: lines(None, None),
        });
    }

    /// `presses` presses of F12 since the last frame.
    pub fn presses(&mut self, presses: u32) {
        for _ in 0..presses {
            self.toggle();
        }
    }

    /// The real time of the overlay in ms.
    pub fn now_ms(&self) -> f64 {
        self.clock.elapsed().as_secs_f64() * 1000.0
    }

    /// A frame presented at `now_ms` whose interval since the previous frame held `wait_ms` of display wait (no
    /// step or GPU times, [`PerfHud::frame_with`]).
    pub fn frame(&mut self, now_ms: f64, wait_ms: f64) -> Option<&[String; LINES]> {
        self.frame_with(
            now_ms,
            wait_ms,
            &FrameNumbers::default(),
            Some(GpuTimes::default()),
        )
    }

    /// A frame presented at `now_ms` whose interval since the previous frame held `wait_ms` of display wait and the
    /// step times `steps`, with the GPU times that came back since the previous frame (`None`: not available); at
    /// the end of a 500 ms window the lines are made anew from the window's figures and the latest GPU answer, and
    /// the next query is asked for. Returns the current lines (`None` while off).
    pub fn frame_with(
        &mut self,
        now_ms: f64,
        wait_ms: f64,
        steps: &FrameNumbers,
        gpu: Option<GpuTimes>,
    ) -> Option<&[String; LINES]> {
        let s = self.session.as_mut()?;
        if let Some(f) = s.fps.frame_with(now_ms, wait_ms, steps, gpu) {
            s.last_fps = Some(f);
            if let Some(w) = &s.worker {
                loop {
                    match w.answers.try_recv() {
                        Ok(a) => s.sample = Some(a),
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            s.sample = Some(GpuSample::default());
                            break;
                        }
                    }
                }
                let _ = w.ask.send(());
            }
            s.lines = lines(s.last_fps, s.sample.as_ref());
            log::debug!("performance overlay: {}", s.lines.join(" | "));
        }
        Some(&s.lines)
    }

    /// The change of the device's overlay after a frame `f` ([`PerfHud::frame_with`]) in a window of `surface`
    /// pixels whose game picture lies at `image` (`[x, y, w, h]`).
    pub fn update(&mut self, f: &HudFrame, surface: (u32, u32), image: [u32; 4]) -> OverlayChange {
        let Some(lines) = self
            .frame_with(f.now_ms, f.wait_ms, &f.steps, f.gpu)
            .cloned()
        else {
            return match self.shown.take() {
                Some(_) => OverlayChange::Remove,
                None => OverlayChange::Keep,
            };
        };
        let Some(font) = self.font.clone() else {
            return OverlayChange::Keep;
        };
        let lines = Vec::from(lines);
        #[cfg(feature = "raytracing")]
        let lines = {
            let mut lines = lines;
            if f.rt_on {
                lines.push(rt_line(self.session.as_ref().and_then(|s| s.last_fps)));
            }
            lines
        };
        let scale = scale_for(surface.1);
        let (x, y) = (image[0] + MARGIN, image[1] + MARGIN);
        if let Some((o, sc, l)) = &self.shown
            && *sc == scale
            && *l == lines
            && (o.x, o.y) == (x, y)
        {
            return OverlayChange::Keep;
        }
        let (width, height, rgba) = picture(&font, &lines, scale);
        let o = OutputOverlay {
            x,
            y,
            width,
            height,
            rgba,
        };
        self.shown = Some((o.clone(), scale, lines));
        OverlayChange::Show(o)
    }
}
