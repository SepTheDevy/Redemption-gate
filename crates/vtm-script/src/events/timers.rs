//! Script timers.
//!
//! * `SetTimer(id, delayMs, key, p0..p3)` queues a timer due at game time T + delayMs, T being the game time of the
//!   current frame; several timers with one key may be pending.
//! * `KillTimer(id, key)` removes every pending timer of the instance with that key, `KillAllTimers(id)` all of its
//!   timers; both report whether at least one was removed.
//! * Firing: every timer whose due time is at or before the frame's game time fires once, in order of due time;
//!   among equal due times the timer set later fires first. A timer leaves the queue before its callback runs, and a
//!   timer that becomes due while firing goes on (a delay 0 set inside a callback) fires in the same frame.
//! * Saving: all pending timers in firing order; a load queues them again in that order, which reverses the
//!   order among equal due times.

use crate::bridge::InstanceId;

/// One pending timer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timer {
    pub instance: InstanceId,
    pub key: i32,
    /// Absolute game time in ms at which the timer is due.
    pub due_ms: i64,
    pub params: [f32; 4],
    /// Order of setting (larger = set later).
    seq: u64,
}

/// A pending timer as a save stores it: instance id, key, absolute due time, the four values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavedTimer {
    pub instance: InstanceId,
    pub key: i32,
    pub due_ms: i64,
    pub params: [f32; 4],
}

/// The queue of pending timers.
#[derive(Clone, Debug, Default)]
pub struct TimerQueue {
    pending: Vec<Timer>,
    next_seq: u64,
}

impl TimerQueue {
    pub fn new() -> TimerQueue {
        TimerQueue::default()
    }

    /// Queue a timer due at `now_ms + delay_ms`.
    pub fn set(
        &mut self,
        instance: InstanceId,
        now_ms: i64,
        delay_ms: i32,
        key: i32,
        params: [f32; 4],
    ) {
        // Contract revision 3 §8.1: T + d is formed in unsigned 32-bit arithmetic (a negative delay wraps).
        let due_ms = i64::from((now_ms as u32).wrapping_add(delay_ms as u32));
        self.push(instance, key, due_ms, params);
    }

    fn push(&mut self, instance: InstanceId, key: i32, due_ms: i64, params: [f32; 4]) {
        self.next_seq += 1;
        self.pending.push(Timer {
            instance,
            key,
            due_ms,
            params,
            seq: self.next_seq,
        });
    }

    /// Queue a timer taken by [`TimerQueue::pop_due`] again as it was (its due time and its setting order kept): a
    /// network host's timer that waits for its location's own update.
    pub fn put_back(&mut self, t: Timer) {
        self.pending.push(t);
    }

    /// Remove the instance's timers with `key`; `true` when at least one was removed.
    pub fn kill(&mut self, instance: InstanceId, key: i32) -> bool {
        let before = self.pending.len();
        self.pending
            .retain(|t| !(t.instance == instance && t.key == key));
        self.pending.len() != before
    }

    /// Remove all of the instance's timers; `true` when at least one was removed. Also used when the instance is
    /// destroyed.
    pub fn kill_all(&mut self, instance: InstanceId) -> bool {
        let before = self.pending.len();
        self.pending.retain(|t| t.instance != instance);
        self.pending.len() != before
    }

    /// Take the next timer that is due at `now_ms` (earliest due time; among equal ones the latest set), if any.
    pub fn pop_due(&mut self, now_ms: i64) -> Option<Timer> {
        let i = self
            .pending
            .iter()
            .enumerate()
            // Revision 3 §8.3: due and frame time compared as unsigned 32-bit values.
            .filter(|(_, t)| t.due_ms <= i64::from(now_ms as u32))
            .min_by(|(_, a), (_, b)| a.due_ms.cmp(&b.due_ms).then(b.seq.cmp(&a.seq)))?
            .0;
        Some(self.pending.swap_remove(i))
    }

    /// The pending timers in firing order.
    pub fn pending(&self) -> Vec<Timer> {
        let mut v = self.pending.clone();
        v.sort_by(|a, b| a.due_ms.cmp(&b.due_ms).then(b.seq.cmp(&a.seq)));
        v
    }

    /// Whether the instance has a pending timer.
    pub fn has_timers(&self, instance: InstanceId) -> bool {
        self.pending.iter().any(|t| t.instance == instance)
    }

    /// The pending timers as a save stores them, in firing order.
    pub fn save(&self) -> Vec<SavedTimer> {
        self.pending()
            .into_iter()
            .map(|t| SavedTimer {
                instance: t.instance,
                key: t.key,
                due_ms: t.due_ms,
                params: t.params,
            })
            .collect()
    }

    /// Queue saved timers again, in their saved order, on the instances for which `exists` holds; the others are
    /// dropped. Pending timers are kept.
    pub fn load(&mut self, saved: &[SavedTimer], exists: impl Fn(InstanceId) -> bool) {
        for t in saved {
            if exists(t.instance) {
                self.push(t.instance, t.key, t.due_ms, t.params);
            }
        }
    }

    /// Drop every pending timer.
    pub fn clear(&mut self) {
        self.pending.clear();
    }
}

/// The frame in which a timer set during frame `t` with delay `delay_ms` fires under test mode (§8.3: 33 ms per
/// frame, no pause or location start in between): t + ⌈d / 33⌉, frame t itself for d ≤ 0.
pub fn predicted_fire_frame(t: u64, delay_ms: i32, step_ms: u32) -> u64 {
    let d = u64::try_from(delay_ms.max(0)).unwrap_or(0);
    t + d.div_ceil(u64::from(step_ms.max(1)))
}
