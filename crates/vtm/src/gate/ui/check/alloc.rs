//! How much memory one frame of the interface asks for.
use super::stage::{self, Fill, Stage, WINDOWS};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

/// Counts for the calling thread only, so that tests beside it do not disturb.
struct Counter;
thread_local! {
    static COUNT: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
    /// Bytes this thread has asked for and not given back.
    static HELD: Cell<i64> = const { Cell::new(0) };
}
fn keep(size: usize, back: usize) {
    let _ = HELD.try_with(|h| h.set(h.get() + size as i64 - back as i64));
}
fn note(size: usize) {
    // A thread that is ending has no counter any more.
    let _ = COUNT.try_with(|c| {
        let (n, bytes) = c.get();
        c.set((n + 1, bytes + size as u64));
    });
}
// SAFETY: every call goes unchanged to the system allocator.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        keep(layout.size(), 0);
        // SAFETY: the caller's contract is passed on.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        keep(layout.size(), 0);
        // SAFETY: the caller's contract is passed on.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note(size);
        keep(size, layout.size());
        // SAFETY: the caller's contract is passed on.
        unsafe { System.realloc(p, layout, size) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        keep(0, layout.size());
        // SAFETY: the caller's contract is passed on.
        unsafe { System.dealloc(p, layout) }
    }
}
#[cfg(not(feature = "bench-alloc"))]
#[global_allocator]
static COUNTER: Counter = Counter;

/// Allocations and bytes of this thread while `work` runs.
pub(in crate::gate) fn spent(work: impl FnOnce()) -> (u64, u64) {
    let before = COUNT.get();
    work();
    let after = COUNT.get();
    (after.0 - before.0, after.1 - before.1)
}

/// Bytes this thread holds now, more or less than at another time.
pub(in crate::gate) fn held() -> i64 {
    HELD.get()
}

/// The second frame of a window, as play repeats it. The record of the test
/// build is part of the figures: one more buffer and the word list.
#[test]
fn one_frame_is_counted() {
    let mut stage = Stage::bare();
    for wanted in ["world", "world fight", "inventory", "sheet", "log"] {
        let (_, window) = WINDOWS.iter().find(|w| w.0 == wanted).expect(wanted);
        let (mut g, _) = stage::open(*window, (1280, 720), Fill::Full);
        drop(stage.draw(&mut g, stage::AWAY));
        let (n, bytes) = spent(|| drop(stage.draw(&mut g, stage::AWAY)));
        println!("{wanted}: {n} allocations, {} KiB", bytes / 1024);
        if cfg!(not(feature = "bench-alloc")) {
            assert!(n > 0);
        }
    }
}
