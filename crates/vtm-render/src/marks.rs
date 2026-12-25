//! Test-only stopwatch for single GPU steps. Every mark books the time since
//! the mark before it. Marks are sorted by time before they are added up, so
//! the order in which they were recorded does not matter.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Set by the lighting bench around the frames that count.
pub static ON: AtomicBool = AtomicBool::new(false);
/// The bench frame that is being recorded.
pub static FRAME: AtomicU32 = AtomicU32::new(0);
const COUNT: u32 = 4096;

struct Marks {
    device: wgpu::Device,
    queue: wgpu::Queue,
    set: wgpu::QuerySet,
    names: Vec<(&'static str, u32)>,
    note: String,
}
static MARKS: Mutex<Option<Marks>> = Mutex::new(None);

pub fn open(device: &wgpu::Device, queue: &wgpu::Queue) {
    if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
        return;
    }
    *MARKS.lock().unwrap() = Some(Marks {
        device: device.clone(),
        queue: queue.clone(),
        set: device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("marks"),
            ty: wgpu::QueryType::Timestamp,
            count: COUNT,
        }),
        names: Vec::new(),
        note: String::new(),
    });
}

pub fn mark(enc: &mut wgpu::CommandEncoder, name: &'static str) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    let mut guard = MARKS.lock().unwrap();
    let Some(m) = guard.as_mut() else { return };
    let i = m.names.len() as u32;
    if i >= COUNT {
        return;
    }
    m.names.push((name, FRAME.load(Ordering::Relaxed)));
    let _pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some("mark"),
        timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
            query_set: &m.set,
            beginning_of_pass_write_index: None,
            end_of_pass_write_index: Some(i),
        }),
    });
}

pub fn note(text: impl FnOnce() -> String) {
    if ON.load(Ordering::Relaxed)
        && let Some(m) = MARKS.lock().unwrap().as_mut()
    {
        m.note = text();
    }
}

/// Waits until the card has finished everything handed to it so far.
pub fn wait() {
    if let Some(m) = MARKS.lock().unwrap().as_ref() {
        let _ = m.device.poll(wgpu::PollType::wait_indefinitely());
    }
}

fn at(v: &mut [f64], share: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(((v.len() as f64 - 1.) * share).round() as usize)
        .copied()
        .unwrap_or(0.)
}

/// Reads everything back and prints the typical (median) frame and a calm one
/// (a fifth of the frames were faster) as JSON.
pub fn report() {
    ON.store(false, Ordering::Relaxed);
    let mut guard = MARKS.lock().unwrap();
    let Some(m) = guard.as_mut() else { return };
    let names = std::mem::take(&mut m.names);
    if names.is_empty() {
        return;
    }
    let bytes = names.len() as u64 * 8;
    let buffer = |usage| {
        m.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("marks"),
            size: bytes,
            usage,
            mapped_at_creation: false,
        })
    };
    let resolve = buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
    let read = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let mut enc = m.device.create_command_encoder(&Default::default());
    enc.resolve_query_set(&m.set, 0..names.len() as u32, &resolve, 0);
    enc.copy_buffer_to_buffer(&resolve, 0, &read, 0, bytes);
    m.queue.submit([enc.finish()]);
    read.map_async(wgpu::MapMode::Read, .., |_| {});
    if m.device.poll(wgpu::PollType::wait_indefinitely()).is_err() {
        return;
    }
    let Ok(data) = read.get_mapped_range(..) else {
        return;
    };
    let mut order: Vec<(u64, (&str, u32))> = data
        .chunks_exact(8)
        .map(|b| u64::from_le_bytes(b.try_into().unwrap()))
        .zip(names.iter().copied())
        .collect();
    order.sort_by_key(|x| x.0);
    let ms = f64::from(m.queue.get_timestamp_period()) / 1e6;
    let first = names.iter().map(|n| n.1).min().unwrap_or(0);
    let last = names.iter().map(|n| n.1).max().unwrap_or(0);
    let len = (last - first + 1) as usize;
    let mut rows: Vec<(&str, Vec<f64>)> = Vec::new();
    let mut busy = vec![0.; len];
    for pair in order.windows(2) {
        let dt = (pair[1].0 - pair[0].0) as f64 * ms;
        let (name, frame) = pair[1].1;
        let f = (frame - first) as usize;
        if name != "idle" {
            busy[f] += dt;
        }
        match rows.iter_mut().find(|r| r.0 == name) {
            Some(r) => r.1[f] += dt,
            None => {
                let mut v = vec![0.; len];
                v[f] = dt;
                rows.push((name, v));
            }
        }
    }
    // The first and last frame are cut off by the switch.
    let inner = |v: &[f64]| v[1..len.max(2) - 1].to_vec();
    let mut b = inner(&busy);
    print!(
        "Steps {{\"note\":\"{}\",\"frames\":{},\"busy\":[{:.3},{:.3}],\"steps\":{{",
        m.note,
        b.len(),
        at(&mut b, 0.5),
        at(&mut b, 0.2)
    );
    for (i, (name, v)) in rows.iter().enumerate() {
        let mut v = inner(v);
        print!(
            "{}\"{name}\":[{:.3},{:.3}]",
            if i == 0 { "" } else { "," },
            at(&mut v, 0.5),
            at(&mut v, 0.2)
        );
    }
    println!("}}}}");
}
