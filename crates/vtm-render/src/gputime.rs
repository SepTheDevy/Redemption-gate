//! The engine's own GPU time per frame for the F12 overlay (engine extension, `perf hud` rev 4 §3 "GPU"
//! bracket; the original has no overlay).
//!
//! wgpu's timestamp queries, the same calls on every backend: before each of the frame's submissions a small command
//! buffer writes a start timestamp, and the submission's own last command writes an end timestamp (each the GPU's
//! time once all work submitted before it is done). An NVIDIA DLSS evaluation, whose NGX submissions the device does
//! not record, is held in one span: its start is written before the submissions of the evaluation, its end after
//! the copy that follows them ([`GpuTimer::open_span`]). After the frame's last submission one more command buffer
//! writes the frame's end and resolves the frame's timestamps into its read-back buffer, which is then mapped
//! asynchronously; the device is polled without waiting once per frame, and a frame's times are taken in the first
//! frame after its map is done. Nothing ever waits for the GPU.
//!
//! A small ring ([`RING`] frames in flight) of query sets and read-back buffers holds the frames whose timestamps
//! have not come back; a frame that finds its slot still in use is not timed (it is left out of the mean, never
//! waited for). The timer is made when the overlay is turned on and dropped when it is turned off, so with the overlay
//! off no query set, buffer or command exists.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::device::GpuTimes;

/// Frames in flight: the slots of the ring.
pub const RING: usize = 4;
/// Timestamps per frame. Index 0 holds the frame end. Span pairs and any RT
/// marks are allocated in the remainder.
pub const QUERIES: u32 = 128;

/// Consecutive boundaries in one traced view. A boundary ends the previous
/// stage and starts the next, so adjacent stages share a timestamp.
#[cfg(feature = "raytracing")]
#[derive(Clone, Copy)]
#[repr(u32)]
pub enum RtMark {
    Start,
    Trace,
    Temporal,
    Spatial,
    Composite,
    End,
}

#[cfg(feature = "raytracing")]
const RT_QUERIES: u32 = RtMark::End as u32 + 1;

/// Empty unless this frame has a free F12 slot with room for all six marks.
#[cfg(feature = "raytracing")]
#[derive(Clone, Copy, Default)]
pub struct RtTimer<'a>(Option<(&'a wgpu::QuerySet, u32)>);

#[cfg(feature = "raytracing")]
impl RtTimer<'_> {
    pub fn stamp(&self, enc: &mut wgpu::CommandEncoder, mark: RtMark) {
        crate::marks::mark(
            enc,
            [
                "idle",
                "rt scene build",
                "rt trace",
                "rt temporal",
                "rt spatial",
                "rt composite",
            ][mark as usize],
        );
        if let Some((set, first)) = self.0 {
            stamp(enc, set, first + mark as u32, true);
        }
    }
}

/// What a slot of the ring is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotState {
    /// Free for the next frame.
    Free,
    /// The frame being recorded writes its timestamps into it.
    Recording,
    /// The frame ended; its timestamps are on their way back.
    Reading,
}

/// The timestamps a frame wrote into its slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameRec {
    /// The slot.
    pub slot: usize,
    /// Timestamps written (index 0, the frame's end, counted from the start: it is written at the frame's end).
    pub used: u32,
    /// A span's start was written and its end not yet.
    pub open: bool,
    /// More spans than fit: the time after the last full span, to the frame's end, counts as one span.
    pub overflow: bool,
    /// Marks inside the RT submission, allocated immediately before its span pair.
    #[cfg(feature = "raytracing")]
    rt_first: Option<u32>,
}

impl FrameRec {
    #[cfg(feature = "raytracing")]
    fn reserve_rt(&mut self) -> Option<u32> {
        // Keep space for the enclosing submission. The ordinary frame timer
        // has priority when the query set is nearly full.
        if self.open
            || self.overflow
            || self.rt_first.is_some()
            || self.used + RT_QUERIES + 2 > QUERIES
        {
            return None;
        }
        self.rt_first = Some(self.used);
        self.used += RT_QUERIES;
        self.rt_first
    }

    fn times(self, ticks: &mut [u64], period_ns: f64) -> Option<GpuTimes> {
        let mut result = GpuTimes {
            frames: 1,
            ..Default::default()
        };
        #[cfg(feature = "raytracing")]
        let ticks = if let Some(first) = self.rt_first {
            // These ticks are nested in the following span. Remove them before
            // summing submission times, even when the RT sample is invalid.
            let start = first as usize;
            let end = start + RT_QUERIES as usize;
            let marks = ticks.get(start..end)?;
            if marks.is_sorted()
                && ticks.get(end).is_some_and(|&a| a <= marks[0])
                && ticks
                    .get(end + 1)
                    .is_some_and(|&b| b >= marks[marks.len() - 1])
            {
                result.rt.views = 1;
                result.rt.stages_ms =
                    std::array::from_fn(|i| (marks[i + 1] - marks[i]) as f64 * period_ns / 1e6);
            }
            ticks.copy_within(end.., start);
            &ticks[..ticks.len() - RT_QUERIES as usize]
        } else {
            &ticks[..]
        };
        (result.busy_ms, result.span_ms) = frame_times(ticks, self.overflow, period_ns)?;
        Some(result)
    }
}

/// The bookkeeping of the ring, without GPU objects (testable alone): which slot a frame writes, which query index
/// each timestamp takes, and which slots wait for their read-back. No call waits.
#[derive(Clone, Debug)]
pub struct Ring {
    states: [SlotState; RING],
    next: usize,
    frame: Option<FrameRec>,
    /// The frame in progress found its slot in use: none of its work is timed.
    skipped: bool,
    /// Frames left out because their slot was in use (for the log).
    pub skipped_frames: u64,
}

impl Default for Ring {
    fn default() -> Ring {
        Ring {
            states: [SlotState::Free; RING],
            next: 0,
            frame: None,
            skipped: false,
            skipped_frames: 0,
        }
    }
}

impl Ring {
    /// The state of `slot`.
    pub fn state(&self, slot: usize) -> SlotState {
        self.states[slot]
    }

    /// The frame being recorded, if one is.
    pub fn frame(&self) -> Option<FrameRec> {
        self.frame
    }

    /// A span starts (before a submission): the slot and query index of its start timestamp. `None`: nothing to
    /// write (a span is already open, the frame is not timed, or its slot is full, which makes the rest of the frame
    /// one span). The frame's first span takes the next slot of the ring when it is free; when it is not, the frame
    /// is not timed.
    pub fn start(&mut self) -> Option<(usize, u32)> {
        if self.skipped {
            return None;
        }
        if self.frame.is_none() {
            let slot = self.next;
            if self.states[slot] != SlotState::Free {
                self.skipped = true;
                self.skipped_frames += 1;
                return None;
            }
            self.next = (slot + 1) % RING;
            self.states[slot] = SlotState::Recording;
            self.frame = Some(FrameRec {
                slot,
                used: 1,
                open: false,
                overflow: false,
                #[cfg(feature = "raytracing")]
                rt_first: None,
            });
        }
        let f = self.frame.as_mut()?;
        if f.open || f.overflow {
            return None;
        }
        if f.used + 2 > QUERIES {
            f.overflow = true;
            return None;
        }
        let i = f.used;
        f.used += 1;
        f.open = true;
        Some((f.slot, i))
    }

    /// The open span ends (the last command of a submission): the slot and query index of its end timestamp.
    pub fn end(&mut self) -> Option<(usize, u32)> {
        let f = self.frame.as_mut()?;
        if !f.open {
            return None;
        }
        let i = f.used;
        f.used += 1;
        f.open = false;
        Some((f.slot, i))
    }

    /// The frame ends: the timestamps it wrote, its slot now waiting for the read-back; `None` when it wrote none.
    pub fn end_frame(&mut self) -> Option<FrameRec> {
        self.skipped = false;
        let f = self.frame.take()?;
        self.states[f.slot] = SlotState::Reading;
        Some(f)
    }

    /// The read-back of `slot` is done (or failed): the slot is free again.
    pub fn free(&mut self, slot: usize) {
        self.states[slot] = SlotState::Free;
    }
}

/// The GPU time and the whole span of one frame in ms from its timestamps: `ticks[0]` the frame's end, then the
/// spans' start and end pairs in order (a last start without its end ends at the frame's end); with `overflow`, the
/// time from the last span's end to the frame's end is one more span. `period_ns` is the length of a tick
/// (`Queue::get_timestamp_period`). `None` for timestamps that cannot be a frame's (zero, or out of order).
pub fn frame_times(ticks: &[u64], overflow: bool, period_ns: f64) -> Option<(f64, f64)> {
    let (&end, spans) = ticks.split_first()?;
    if end == 0 {
        return None;
    }
    let Some(&first) = spans.first() else {
        return Some((0.0, 0.0));
    };
    let mut busy = 0u64;
    let mut last_end = first;
    for pair in spans.chunks(2) {
        let s = pair[0];
        let e = pair.get(1).copied().unwrap_or(end);
        if s == 0 || e < s || s < last_end || e > end {
            return None;
        }
        busy += e - s;
        last_end = e;
    }
    if overflow {
        busy += end - last_end;
    }
    let ms = |t: u64| t as f64 * period_ns / 1e6;
    Some((ms(busy), ms(end - first)))
}

/// A slot's read-back state, set by the map callback.
const MAP_PENDING: u8 = 0;
const MAP_OK: u8 = 1;
const MAP_FAILED: u8 = 2;

/// The GPU objects of one slot.
struct Slot {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    /// The frame whose timestamps are on their way back.
    rec: Option<FrameRec>,
    mapped: Arc<AtomicU8>,
}

/// The timer of a device while the overlay is on.
pub struct GpuTimer {
    ring: Ring,
    slots: Vec<Slot>,
    period_ns: f64,
    got: GpuTimes,
    bad_logged: bool,
}

/// An empty pass uses the portable timestamp feature even between an AS
/// build and a compute dispatch. It never requires timestamps inside passes.
fn stamp(enc: &mut wgpu::CommandEncoder, set: &wgpu::QuerySet, index: u32, at_end: bool) {
    let _pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some("gpu time"),
        timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
            query_set: set,
            beginning_of_pass_write_index: (!at_end).then_some(index),
            end_of_pass_write_index: at_end.then_some(index),
        }),
    });
}

impl GpuTimer {
    /// The features the device is opened with so that a timer can be made (when the adapter has them).
    pub const FEATURES: wgpu::Features = wgpu::Features::TIMESTAMP_QUERY;

    /// A timer for `device`, or `None` when it was not opened with timestamp queries (`n/a`).
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<GpuTimer> {
        if !device.features().contains(Self::FEATURES) {
            return None;
        }
        let bytes = u64::from(QUERIES) * wgpu::QUERY_SIZE as u64;
        let slots = (0..RING)
            .map(|_| Slot {
                set: device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("gpu time"),
                    ty: wgpu::QueryType::Timestamp,
                    count: QUERIES,
                }),
                resolve: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("gpu time resolve"),
                    size: bytes,
                    usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                }),
                read: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("gpu time read-back"),
                    size: bytes,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                rec: None,
                mapped: Arc::new(AtomicU8::new(MAP_PENDING)),
            })
            .collect();
        Some(GpuTimer {
            ring: Ring::default(),
            slots,
            period_ns: f64::from(queue.get_timestamp_period()),
            got: GpuTimes::default(),
            bad_logged: false,
        })
    }

    /// The preceding raster submission already opened this frame's slot.
    #[cfg(feature = "raytracing")]
    pub fn rt_timer(&mut self) -> RtTimer<'_> {
        let Some(f) = self.ring.frame.as_mut() else {
            return RtTimer::default();
        };
        RtTimer(f.reserve_rt().map(|first| (&self.slots[f.slot].set, first)))
    }

    /// The command buffer that starts a span, to be submitted before the submission's own (`None`: nothing to time,
    /// [`Ring::start`]).
    pub fn start(&mut self, device: &wgpu::Device) -> Option<wgpu::CommandBuffer> {
        let (slot, index) = self.ring.start()?;
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("gpu time start"),
        });
        stamp(&mut enc, &self.slots[slot].set, index, false);
        Some(enc.finish())
    }

    /// Ends the open span with the last command of `enc` (nothing when none is open).
    pub fn end(&mut self, enc: &mut wgpu::CommandEncoder) {
        if let Some((slot, index)) = self.ring.end() {
            stamp(enc, &self.slots[slot].set, index, true);
        }
    }

    /// Opens a span that the following submissions share until one of the device's own closes it (the NVIDIA DLSS
    /// evaluation): its start is submitted now.
    pub fn open_span(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if let Some(cb) = self.start(device) {
            queue.submit([cb]);
        }
    }

    /// The frame's end, after its last submission: the frame's end timestamp is written, its timestamps are resolved
    /// into its read-back buffer and the buffer is mapped asynchronously; then the device is polled once without
    /// waiting and the frames whose read-backs are done are taken in.
    pub fn end_frame(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if let Some(rec) = self.ring.end_frame() {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("gpu time end"),
            });
            stamp(&mut enc, &self.slots[rec.slot].set, 0, true);
            let s = &mut self.slots[rec.slot];
            let bytes = u64::from(rec.used) * wgpu::QUERY_SIZE as u64;
            enc.resolve_query_set(&s.set, 0..rec.used, &s.resolve, 0);
            enc.copy_buffer_to_buffer(&s.resolve, 0, &s.read, 0, bytes);
            queue.submit([enc.finish()]);
            s.mapped.store(MAP_PENDING, Ordering::SeqCst);
            s.rec = Some(rec);
            let flag = Arc::clone(&s.mapped);
            s.read
                .slice(..bytes)
                .map_async(wgpu::MapMode::Read, move |r| {
                    flag.store(
                        if r.is_ok() { MAP_OK } else { MAP_FAILED },
                        Ordering::SeqCst,
                    );
                });
        }
        if let Err(e) = device.poll(wgpu::PollType::Poll) {
            log::debug!("performance overlay: GPU poll: {e}");
        }
        self.collect();
    }

    /// Takes in the frames whose read-backs are done and frees their slots.
    fn collect(&mut self) {
        for k in 0..RING {
            if self.ring.state(k) != SlotState::Reading {
                continue;
            }
            let s = &mut self.slots[k];
            let state = s.mapped.load(Ordering::SeqCst);
            if state == MAP_PENDING {
                continue;
            }
            let rec = s.rec.take();
            if state == MAP_OK
                && let Some(rec) = rec
            {
                let bytes = u64::from(rec.used) * wgpu::QUERY_SIZE as u64;
                let times = match s.read.slice(..bytes).get_mapped_range() {
                    Ok(view) => {
                        let mut ticks: Vec<u64> = view
                            .chunks_exact(8)
                            .map(|b| u64::from_le_bytes(b.try_into().expect("8 bytes")))
                            .collect();
                        rec.times(&mut ticks, self.period_ns)
                    }
                    Err(_) => None,
                };
                s.read.unmap();
                match times {
                    Some(times) => self.got.add(&times),
                    None if !self.bad_logged => {
                        self.bad_logged = true;
                        log::warn!(
                            "performance overlay: GPU timestamps out of order; such frames left out"
                        );
                    }
                    None => {}
                }
            }
            self.ring.free(k);
        }
    }

    /// The times of the frames taken in since the last call.
    pub fn take(&mut self) -> GpuTimes {
        std::mem::take(&mut self.got)
    }

    /// Frames left out because their slot was still in use.
    pub fn skipped_frames(&self) -> u64 {
        self.ring.skipped_frames
    }
}
