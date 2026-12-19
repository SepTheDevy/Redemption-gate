//! Bench instrumentation (`vtm bench`, `bench`; engine extension, no spec of the original applies).
//!
//! Off unless the thread that drives the engine turns it on with [`set_enabled`]; while off every entry point
//! returns after one thread-local flag test and changes nothing (no clock reading, no count, no hash, no wait).
//! Everything is per thread: the engine draws on one thread, and parallel tests never see each other's numbers.
//!
//! The F12 overlay turns on the step timers alone with
//! [`set_timing`]: the same [`scope`]s and [`take_frame`] as the bench, but no counter, no stream checksum and no wait
//! for the GPU (those stay bench mode's, [`enabled`]).
//!
//! While on it keeps, for the frame in progress:
//! * the CPU time of each [`Step`], exclusive: a [`scope`] opened inside another one books its time to its own
//!   step only, and the outer step continues when it ends (the time outside every scope is [`Step::Other`]);
//! * the exact [`Counter`]s;
//! * while a stream is open ([`stream_begin`]), a SHA-256 over the triangle records, parameters and commands of
//!   every flush of the device, each part framed by a tag and its length ([`frame_part`]).
//!
//! [`take_frame`] hands out the frame's numbers and starts the next frame.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

/// The steps of a frame whose CPU time the bench reports (plus the GPU wait).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Everything outside the other steps (the frame's start, the host's events, the end-of-frame requests).
    Other = 0,
    /// The game update: input step, things, scripts, sound, menus.
    Update,
    /// Building the frame's scene (the game side of the scene pass).
    SceneBuild,
    /// Drawing the scene into the device (projection, clipping, passes), without the device's own work.
    SceneRender,
    /// The device's CPU work on requests: triangle setup of draws, clears, texel conversion of uploads.
    DeviceSetup,
    /// The 2D pass (panes, messages, cursor), without the device's own work.
    Ui,
    /// Executing recorded requests: command encoding, buffer writes, queue submissions, the output pass.
    Submit,
    /// Waiting for the GPU to finish submitted work (bench mode waits after every submission): the GPU time.
    GpuWait,
    /// Hashing flushes into the stream checksum: the bench's own work, left out of the frame time.
    Checksum,
}

/// Number of [`Step`]s.
pub const STEPS: usize = 9;

/// The steps of the CPU split of a frame in report order: the CPU part of the bench's split without "other", the
/// overlay's fifth line.
pub const CPU_SPLIT: [Step; 6] = [
    Step::Update,
    Step::SceneBuild,
    Step::SceneRender,
    Step::DeviceSetup,
    Step::Ui,
    Step::Submit,
];

impl Step {
    /// Every step in report order.
    pub const ALL: [Step; STEPS] = [
        Step::Update,
        Step::SceneBuild,
        Step::SceneRender,
        Step::DeviceSetup,
        Step::Ui,
        Step::Submit,
        Step::Other,
        Step::GpuWait,
        Step::Checksum,
    ];

    /// The step's name in the bench report.
    pub fn name(self) -> &'static str {
        match self {
            Step::Other => "other",
            Step::Update => "update",
            Step::SceneBuild => "scene build",
            Step::SceneRender => "scene render",
            Step::DeviceSetup => "device setup",
            Step::Ui => "ui",
            Step::Submit => "submit",
            Step::GpuWait => "gpu wait",
            Step::Checksum => "checksum",
        }
    }

    /// The step's name on the F12 overlay's fifth line (one word, `perf hud` rev 4 §3).
    pub fn short_name(self) -> &'static str {
        match self {
            Step::Other => "other",
            Step::Update => "update",
            Step::SceneBuild => "build",
            Step::SceneRender => "render",
            Step::DeviceSetup => "device",
            Step::Ui => "ui",
            Step::Submit => "submit",
            Step::GpuWait => "gpu",
            Step::Checksum => "checksum",
        }
    }
}

/// The exact per-frame counts of the bench report (equal on every machine for the same settings, `rules` R7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counter {
    /// `RenderDevice::draw` requests.
    Draws = 0,
    /// Scene polygons handed to projection and clipping.
    Polygons,
    /// Triangle records the device set up (after culling).
    Triangles,
    /// Bytes written into GPU buffers.
    BufferBytes,
    /// Bytes written into GPU textures.
    TextureBytes,
    /// Render passes begun.
    RenderPasses,
    /// Texture writes (one per written texture region).
    TextureUploads,
}

/// Number of [`Counter`]s.
pub const COUNTERS: usize = 7;

impl Counter {
    /// Every counter in report order.
    pub const ALL: [Counter; COUNTERS] = [
        Counter::Draws,
        Counter::Polygons,
        Counter::Triangles,
        Counter::BufferBytes,
        Counter::TextureBytes,
        Counter::RenderPasses,
        Counter::TextureUploads,
    ];

    /// The counter's name in the bench report (one word).
    pub fn name(self) -> &'static str {
        match self {
            Counter::Draws => "draws",
            Counter::Polygons => "polygons",
            Counter::Triangles => "triangles",
            Counter::BufferBytes => "buffer_bytes",
            Counter::TextureBytes => "texture_bytes",
            Counter::RenderPasses => "render_passes",
            Counter::TextureUploads => "texture_uploads",
        }
    }
}

/// The numbers of one frame ([`take_frame`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameNumbers {
    /// Time per [`Step`] (index `Step as usize`).
    pub steps: [Duration; STEPS],
    /// Count per [`Counter`] (index `Counter as usize`).
    pub counters: [u64; COUNTERS],
}

impl FrameNumbers {
    /// The time of `step`.
    pub fn step(&self, step: Step) -> Duration {
        self.steps[step as usize]
    }

    /// The count of `c`.
    pub fn counter(&self, c: Counter) -> u64 {
        self.counters[c as usize]
    }
}

/// The step times of a run of frames summed, and their means per frame: the CPU split of the bench report and of the
/// F12 overlay's fifth line (one computation for both, `perf hud` rev 4 §3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepSums {
    /// Time per [`Step`] summed over the frames (index `Step as usize`).
    pub steps: [Duration; STEPS],
    /// The frames added.
    pub frames: u64,
}

impl StepSums {
    /// Adds one frame's step times.
    pub fn add(&mut self, f: &FrameNumbers) {
        for (sum, d) in self.steps.iter_mut().zip(f.steps) {
            *sum += d;
        }
        self.frames += 1;
    }

    /// The summed time of `step`.
    pub fn total(&self, step: Step) -> Duration {
        self.steps[step as usize]
    }

    /// The mean time per frame of `step` in ms (the sum when no frame was added).
    pub fn mean_ms(&self, step: Step) -> f64 {
        self.total(step).as_secs_f64() * 1000.0 / self.frames.max(1) as f64
    }
}

struct State {
    /// The step the time since `since` belongs to.
    current: Step,
    since: Option<Instant>,
    frame: FrameNumbers,
    stream: Option<Sha256>,
    /// The commands of the flush being hashed (kept, so that hashing allocates nothing once it has grown).
    scratch: Vec<u8>,
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    /// The step timers alone (the F12 overlay, [`set_timing`]).
    static TIMING: Cell<bool> = const { Cell::new(false) };
    static STATE: RefCell<State> = const {
        RefCell::new(State {
            current: Step::Other,
            since: None,
            frame: FrameNumbers {
                steps: [Duration::ZERO; STEPS],
                counters: [0; COUNTERS],
            },
            stream: None,
            scratch: Vec::new(),
        })
    };
}

/// Whether bench mode is on for this thread.
#[inline]
pub fn enabled() -> bool {
    ON.with(Cell::get)
}

/// Whether the step timers run on this thread: in bench mode or for the F12 overlay ([`set_timing`]).
#[inline]
pub fn timing() -> bool {
    enabled() || TIMING.with(Cell::get)
}

/// Starts the numbers from zero (the clock running when `timed`), with no stream open.
fn reset(timed: bool) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.current = Step::Other;
        s.since = timed.then(Instant::now);
        s.frame = FrameNumbers::default();
        s.stream = None;
    });
}

/// Turns bench mode on or off for this thread; either way the numbers start from zero and no stream is open.
pub fn set_enabled(on: bool) {
    ON.with(|c| c.set(on));
    reset(timing());
}

/// Turns the step timers alone on or off for this thread (the F12 overlay's fifth line, `perf hud` rev 4
/// §3): [`scope`] and [`take_frame`] work as in bench mode, while counters, the stream checksum and the GPU waits stay
/// off. The numbers start from zero; in bench mode nothing changes.
pub fn set_timing(on: bool) {
    let was = TIMING.with(|c| c.replace(on));
    if was != on && !enabled() {
        reset(on);
    }
}

/// Books the time since the last switch to the current step and makes `next` current; returns the step left.
fn switch(next: Step) -> Step {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let now = Instant::now();
        if let Some(t) = s.since {
            let i = s.current as usize;
            s.frame.steps[i] += now - t;
        }
        s.since = Some(now);
        std::mem::replace(&mut s.current, next)
    })
}

/// An open [`scope`]: its step ends when it is dropped.
#[must_use = "the step ends when the scope is dropped"]
pub struct Scope(Option<Step>);

impl Drop for Scope {
    fn drop(&mut self) {
        if let Some(outer) = self.0 {
            switch(outer);
        }
    }
}

/// Books the time until the returned scope is dropped to `step` (nothing while the timers are off, [`timing`]).
#[inline]
pub fn scope(step: Step) -> Scope {
    if !timing() {
        return Scope(None);
    }
    Scope(Some(switch(step)))
}

/// Adds `n` to counter `c` (nothing while bench mode is off).
#[inline]
pub fn count(c: Counter, n: u64) {
    if !enabled() {
        return;
    }
    STATE.with(|s| s.borrow_mut().frame.counters[c as usize] += n);
}

/// The numbers since the last call (or since the timers were turned on); the next frame starts at zero. The time of
/// the step in progress is booked up to now.
pub fn take_frame() -> FrameNumbers {
    if !timing() {
        return FrameNumbers::default();
    }
    let current = switch(Step::Other);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.current = current;
        std::mem::take(&mut s.frame)
    })
}

/// Opens the stream checksum: every flush from now on is hashed (nothing while bench mode is off).
pub fn stream_begin() {
    if !enabled() {
        return;
    }
    STATE.with(|s| s.borrow_mut().stream = Some(Sha256::new()));
}

/// Whether a stream checksum is open (the device then calls [`stream_flush`] for every flush).
#[inline]
pub fn streaming() -> bool {
    enabled() && STATE.with(|s| s.borrow().stream.is_some())
}

/// Closes the stream checksum and returns its SHA-256 (`None` when none was open).
pub fn stream_end() -> Option<[u8; 32]> {
    STATE.with(|s| s.borrow_mut().stream.take().map(|h| h.finalize().into()))
}

/// The tags of the framed parts of a flush in the stream checksum.
pub mod tag {
    /// Starts a flush; its payload is the layer of the flush's first requests (0 scene, 1 UI).
    pub const FLUSH: u8 = b'F';
    /// The triangle records (32-bit words, little-endian).
    pub const TRIANGLES: u8 = b'T';
    /// The motion records of DLSS (32-bit words, little-endian; empty without DLSS).
    pub const MOTION: u8 = b'M';
    /// The draw parameters (32-bit words, little-endian).
    pub const PARAMS: u8 = b'P';
    /// The commands (the device's own encoding, `wgpu_device`).
    pub const COMMANDS: u8 = b'C';
}

/// Appends one framed part to `out`: the tag, the payload's length in bytes as a little-endian `u64`, the payload.
pub fn frame_part(out: &mut Vec<u8>, tag: u8, payload: &[u8]) {
    out.push(tag);
    out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    out.extend_from_slice(payload);
}

/// The little-endian bytes of 32-bit words.
pub fn word_bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// The framed bytes of one flush: [`tag::FLUSH`] with its first layer, then the triangle records, the motion
/// records, the parameters and the encoded commands.
pub fn flush_bytes(
    first_layer: u8,
    tris: &[u32],
    motion: &[u32],
    params: &[u32],
    commands: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 * (tris.len() + motion.len() + params.len()) + 64);
    frame_part(&mut out, tag::FLUSH, &[first_layer]);
    frame_part(&mut out, tag::TRIANGLES, &word_bytes(tris));
    frame_part(&mut out, tag::MOTION, &word_bytes(motion));
    frame_part(&mut out, tag::PARAMS, &word_bytes(params));
    frame_part(&mut out, tag::COMMANDS, commands);
    out
}

/// Adds one flush to the open stream checksum: the SHA-256 is updated with exactly the bytes of [`flush_bytes`],
/// where `encode` writes the commands' encoding into the buffer it is given (empty at the call). Nothing when no
/// stream is open. The time is booked to [`Step::Checksum`]; once the buffers have grown nothing is allocated.
pub fn stream_flush(
    first_layer: u8,
    tris: &[u32],
    motion: &[u32],
    params: &[u32],
    encode: impl FnOnce(&mut Vec<u8>),
) {
    if !streaming() {
        return;
    }
    let _hash = scope(Step::Checksum);
    STATE.with(|s| {
        let s = &mut *s.borrow_mut();
        let Some(h) = s.stream.as_mut() else {
            return;
        };
        s.scratch.clear();
        encode(&mut s.scratch);
        let header = |h: &mut Sha256, tag: u8, len: usize| {
            h.update([tag]);
            h.update((len as u64).to_le_bytes());
        };
        let words = |h: &mut Sha256, tag: u8, ws: &[u32]| {
            header(h, tag, ws.len() * 4);
            let mut buf = [0u8; 4096];
            for chunk in ws.chunks(buf.len() / 4) {
                for (b, w) in buf.chunks_exact_mut(4).zip(chunk) {
                    b.copy_from_slice(&w.to_le_bytes());
                }
                h.update(&buf[..chunk.len() * 4]);
            }
        };
        header(h, tag::FLUSH, 1);
        h.update([first_layer]);
        words(h, tag::TRIANGLES, tris);
        words(h, tag::MOTION, motion);
        words(h, tag::PARAMS, params);
        header(h, tag::COMMANDS, s.scratch.len());
        h.update(&s.scratch);
    });
}

/// Lower-case hexadecimal of bytes.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
